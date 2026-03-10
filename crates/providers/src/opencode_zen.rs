use async_trait::async_trait;
use reqwest::Client;
use tracing::info;

use anandclaw_core::config::OpencodeProviderConfig;
use anandclaw_core::traits::provider::*;

use crate::common;

/// OpencodeZen provider — API key auth, OpenAI-compatible multi-model proxy.
pub struct OpencodeZenProvider {
    config: OpencodeProviderConfig,
    client: Client,
    api_key: Option<String>,
    base_url: String,
}

impl OpencodeZenProvider {
    pub fn new(config: OpencodeProviderConfig) -> Self {
        let base_url = config
            .base_url
            .clone()
            .unwrap_or_else(|| "https://api.opencode.ai/v1".to_string());
        Self {
            config,
            client: common::build_http_client().expect("Failed to build HTTP client"),
            api_key: None,
            base_url,
        }
    }
}

#[async_trait]
impl Provider for OpencodeZenProvider {
    fn id(&self) -> &str {
        "opencode"
    }

    fn name(&self) -> &str {
        "OpencodeZen"
    }

    fn api_mode(&self) -> ModelApi {
        ModelApi::OpenAICompletions
    }

    async fn is_ready(&self) -> bool {
        self.api_key.is_some()
    }

    async fn authenticate(&mut self) -> anyhow::Result<AuthKind> {
        // Check env vars for API key
        let key = std::env::var("ANANDCLAW_OPENCODE_API_KEY")
            .or_else(|_| std::env::var("OPENCODE_API_KEY"))
            .or_else(|_| std::env::var("OPENCODE_ZEN_API_KEY"))
            .map_err(|_| {
                anyhow::anyhow!(
                    "No OpencodeZen API key found. Set ANANDCLAW_OPENCODE_API_KEY, \
                     OPENCODE_API_KEY, or OPENCODE_ZEN_API_KEY."
                )
            })?;

        self.api_key = Some(key.clone());
        info!("OpencodeZen authenticated via API key");
        Ok(AuthKind::ApiKey { key })
    }

    async fn list_models(&self) -> anyhow::Result<Vec<ModelInfo>> {
        Ok(self
            .config
            .models
            .iter()
            .map(|id| ModelInfo {
                id: id.clone(),
                name: id.clone(),
                provider: "opencode".to_string(),
                context_window: Some(200_000),
                supports_tools: true,
                supports_streaming: true,
            })
            .collect())
    }

    async fn complete(&self, request: &CompletionRequest) -> anyhow::Result<CompletionResponse> {
        let key = self
            .api_key
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Not authenticated"))?;

        let body = common::build_openai_request(request);

        let response = self
            .client
            .post(format!("{}/chat/completions", self.base_url))
            .header("Authorization", format!("Bearer {}", key))
            .json(&body)
            .send()
            .await?;

        let response = common::check_response(response).await?;
        let response_body: serde_json::Value = response.json().await?;
        common::parse_openai_response(&response_body)
    }

    async fn stream(&self, request: &CompletionRequest) -> anyhow::Result<StreamResult> {
        let key = self
            .api_key
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Not authenticated"))?;

        let mut streaming_request = request.clone();
        streaming_request.stream = true;
        let body = common::build_openai_request(&streaming_request);

        let response = self
            .client
            .post(format!("{}/chat/completions", self.base_url))
            .header("Authorization", format!("Bearer {}", key))
            .json(&body)
            .send()
            .await?;

        let response = common::check_response(response).await?;
        Ok(common::parse_sse_stream(response))
    }
}
