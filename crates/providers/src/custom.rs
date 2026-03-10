use async_trait::async_trait;
use reqwest::Client;
use tracing::info;

use anandclaw_core::config::CustomProviderConfig;
use anandclaw_core::traits::provider::*;

use crate::common;

/// Custom provider — any OpenAI-compatible endpoint.
pub struct CustomProvider {
    config: CustomProviderConfig,
    client: Client,
    api_key: Option<String>,
}

impl CustomProvider {
    pub fn new(config: CustomProviderConfig) -> Self {
        Self {
            config,
            client: common::build_http_client().expect("Failed to build HTTP client"),
            api_key: None,
        }
    }
}

#[async_trait]
impl Provider for CustomProvider {
    fn id(&self) -> &str {
        "custom"
    }

    fn name(&self) -> &str {
        "Custom Provider"
    }

    fn api_mode(&self) -> ModelApi {
        match self.config.api_mode.as_str() {
            "openai-responses" => ModelApi::OpenAIResponses,
            _ => ModelApi::OpenAICompletions,
        }
    }

    async fn is_ready(&self) -> bool {
        // Custom providers may not require auth
        !self.config.base_url.is_empty()
    }

    async fn authenticate(&mut self) -> anyhow::Result<AuthKind> {
        if let Some(ref env_var) = self.config.api_key_env {
            let key = std::env::var(env_var).map_err(|_| {
                anyhow::anyhow!("API key env var '{}' not set for custom provider", env_var)
            })?;
            self.api_key = Some(key.clone());
            info!("Custom provider authenticated via API key");
            Ok(AuthKind::ApiKey { key })
        } else {
            Ok(AuthKind::None)
        }
    }

    async fn list_models(&self) -> anyhow::Result<Vec<ModelInfo>> {
        Ok(self
            .config
            .models
            .iter()
            .map(|id| ModelInfo {
                id: id.clone(),
                name: id.clone(),
                provider: "custom".to_string(),
                context_window: None,
                supports_tools: true,
                supports_streaming: true,
            })
            .collect())
    }

    async fn complete(&self, request: &CompletionRequest) -> anyhow::Result<CompletionResponse> {
        let body = common::build_openai_request(request);

        let mut req_builder = self
            .client
            .post(format!("{}/chat/completions", self.config.base_url))
            .json(&body);

        if let Some(ref key) = self.api_key {
            req_builder = req_builder.header("Authorization", format!("Bearer {}", key));
        }

        let response = req_builder.send().await?;
        let response = common::check_response(response).await?;

        let response_body: serde_json::Value = response.json().await?;
        common::parse_openai_response(&response_body)
    }

    async fn stream(&self, request: &CompletionRequest) -> anyhow::Result<StreamResult> {
        let mut streaming_request = request.clone();
        streaming_request.stream = true;
        let body = common::build_openai_request(&streaming_request);

        let mut req_builder = self
            .client
            .post(format!("{}/chat/completions", self.config.base_url))
            .json(&body);

        if let Some(ref key) = self.api_key {
            req_builder = req_builder.header("Authorization", format!("Bearer {}", key));
        }

        let response = req_builder.send().await?;
        let response = common::check_response(response).await?;

        Ok(common::parse_sse_stream(response))
    }
}
