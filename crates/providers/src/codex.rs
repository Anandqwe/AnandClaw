use async_trait::async_trait;
use reqwest::Client;
use tracing::info;

use anandclaw_core::config::CodexProviderConfig;
use anandclaw_core::traits::provider::*;

use crate::codex_oauth;
use crate::common;

/// OpenAI Codex provider — OAuth PKCE, Codex Responses API.
pub struct CodexProvider {
    config: CodexProviderConfig,
    client: Client,
    access_token: Option<String>,
    account_id: Option<String>,
}

impl CodexProvider {
    pub fn new(config: CodexProviderConfig) -> Self {
        Self {
            config,
            client: common::build_http_client().expect("Failed to build HTTP client"),
            access_token: None,
            account_id: None,
        }
    }
}

#[async_trait]
impl Provider for CodexProvider {
    fn id(&self) -> &str {
        "codex"
    }

    fn name(&self) -> &str {
        "OpenAI Codex"
    }

    fn api_mode(&self) -> ModelApi {
        ModelApi::CodexResponses
    }

    async fn is_ready(&self) -> bool {
        self.access_token.is_some()
    }

    async fn authenticate(&mut self) -> anyhow::Result<AuthKind> {
        let tokens = codex_oauth::perform_oauth_flow().await?;
        self.access_token = Some(tokens.access_token.clone());
        self.account_id = tokens.account_id.clone();
        info!("OpenAI Codex authenticated via OAuth PKCE");
        Ok(AuthKind::OAuth {
            access_token: tokens.access_token,
            refresh_token: tokens.refresh_token,
            expires_at: tokens.expires_at,
            account_id: tokens.account_id,
        })
    }

    async fn list_models(&self) -> anyhow::Result<Vec<ModelInfo>> {
        Ok(self
            .config
            .models
            .iter()
            .map(|id| ModelInfo {
                id: id.clone(),
                name: id.clone(),
                provider: "codex".to_string(),
                context_window: Some(128_000),
                supports_tools: true,
                supports_streaming: true,
            })
            .collect())
    }

    async fn complete(&self, request: &CompletionRequest) -> anyhow::Result<CompletionResponse> {
        let token = self
            .access_token
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Not authenticated"))?;

        let body = common::build_openai_request(request);

        let mut req_builder = self
            .client
            .post(format!("{}/v1/chat/completions", self.config.base_url))
            .header("Authorization", format!("Bearer {}", token));

        if let Some(ref acct) = self.account_id {
            req_builder = req_builder.header("ChatGPT-Account-Id", acct);
        }

        let response = req_builder.json(&body).send().await?;
        let response = common::check_response(response).await?;

        let response_body: serde_json::Value = response.json().await?;
        common::parse_openai_response(&response_body)
    }

    async fn stream(&self, request: &CompletionRequest) -> anyhow::Result<StreamResult> {
        let token = self
            .access_token
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Not authenticated"))?;

        let mut streaming_request = request.clone();
        streaming_request.stream = true;
        let body = common::build_openai_request(&streaming_request);

        let mut req_builder = self
            .client
            .post(format!("{}/v1/chat/completions", self.config.base_url))
            .header("Authorization", format!("Bearer {}", token));

        if let Some(ref acct) = self.account_id {
            req_builder = req_builder.header("ChatGPT-Account-Id", acct);
        }

        let response = req_builder.json(&body).send().await?;
        let response = common::check_response(response).await?;

        Ok(common::parse_sse_stream(response))
    }
}
