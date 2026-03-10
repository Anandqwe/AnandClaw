use async_trait::async_trait;
use reqwest::Client;
use tracing::info;

use anandclaw_core::config::CopilotProviderConfig;
use anandclaw_core::traits::provider::*;

use crate::common;
use crate::copilot_token;

/// GitHub Copilot provider — accesses models via the Copilot proxy.
pub struct CopilotProvider {
    config: CopilotProviderConfig,
    client: Client,
    token: Option<String>,
    api_base: String,
}

impl CopilotProvider {
    pub fn new(config: CopilotProviderConfig) -> Self {
        Self {
            config,
            client: common::build_http_client().expect("Failed to build HTTP client"),
            token: None,
            api_base: "https://api.githubcopilot.com".to_string(),
        }
    }
}

#[async_trait]
impl Provider for CopilotProvider {
    fn id(&self) -> &str {
        "copilot"
    }

    fn name(&self) -> &str {
        "GitHub Copilot"
    }

    fn api_mode(&self) -> ModelApi {
        ModelApi::OpenAIResponses
    }

    async fn is_ready(&self) -> bool {
        self.token.is_some()
    }

    async fn authenticate(&mut self) -> anyhow::Result<AuthKind> {
        let token = copilot_token::resolve_copilot_token().await?;
        self.token = Some(token.clone());
        info!("GitHub Copilot authenticated");
        Ok(AuthKind::Token { token })
    }

    async fn list_models(&self) -> anyhow::Result<Vec<ModelInfo>> {
        Ok(self
            .config
            .models
            .iter()
            .map(|id| ModelInfo {
                id: id.clone(),
                name: id.clone(),
                provider: "copilot".to_string(),
                context_window: Some(128_000),
                supports_tools: true,
                supports_streaming: true,
            })
            .collect())
    }

    async fn complete(&self, request: &CompletionRequest) -> anyhow::Result<CompletionResponse> {
        let token = self
            .token
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Not authenticated"))?;

        let body = common::build_openai_request(request);

        let response = self
            .client
            .post(format!("{}/chat/completions", self.api_base))
            .header("Authorization", format!("Bearer {}", token))
            .header("Editor-Version", "AnandClaw/0.1.0")
            .header("Copilot-Integration-Id", "anandclaw")
            .json(&body)
            .send()
            .await?;

        let response = common::check_response(response).await?;
        let response_body: serde_json::Value = response.json().await?;
        common::parse_openai_response(&response_body)
    }

    async fn stream(&self, request: &CompletionRequest) -> anyhow::Result<StreamResult> {
        let token = self
            .token
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Not authenticated"))?;

        let mut streaming_request = request.clone();
        streaming_request.stream = true;
        let body = common::build_openai_request(&streaming_request);

        let response = self
            .client
            .post(format!("{}/chat/completions", self.api_base))
            .header("Authorization", format!("Bearer {}", token))
            .header("Editor-Version", "AnandClaw/0.1.0")
            .header("Copilot-Integration-Id", "anandclaw")
            .json(&body)
            .send()
            .await?;

        let response = common::check_response(response).await?;
        Ok(common::parse_sse_stream(response))
    }
}
