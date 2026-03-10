use std::sync::atomic::AtomicUsize;
use std::sync::Arc;

use async_trait::async_trait;
use tokio::sync::RwLock;
use tracing::{info, warn};

use anandclaw_core::config::AppConfig;
use anandclaw_core::retry::{retry_async, RetryConfig};
use anandclaw_core::traits::error::ProviderError;
use anandclaw_core::traits::provider::*;

/// A resilient provider wrapper that adds retry, backoff, and model failover.
///
/// Inspired by ZeroClaw's `ReliableProvider` with a 3-level failover strategy:
///
/// ```text
///   Level 1: Model failover  (original model → fallback_models list)
///     Level 2: Retry loop    (max_retries with exponential backoff)
///       Level 3: API key rotation (round-robin on rate limit)
/// ```
///
/// And OpenClaw's error classification driving retry decisions.
pub struct ReliableProvider {
    /// The underlying provider implementation
    inner: Arc<RwLock<Box<dyn Provider>>>,
    /// Fallback model chain
    fallback_models: Vec<String>,
    /// Retry configuration
    retry_config: RetryConfig,
    /// Current API key index for rotation (if multiple keys available)
    _key_index: AtomicUsize,
}

impl ReliableProvider {
    pub fn new(
        inner: Box<dyn Provider>,
        fallback_models: Vec<String>,
        retry_config: RetryConfig,
    ) -> Self {
        Self {
            inner: Arc::new(RwLock::new(inner)),
            fallback_models,
            retry_config,
            _key_index: AtomicUsize::new(0),
        }
    }

    /// Wrap a provider with default retry settings.
    pub fn wrap(inner: Box<dyn Provider>, config: &AppConfig) -> Self {
        Self::new(
            inner,
            config.agent.fallback_models.clone(),
            RetryConfig::default(),
        )
    }

    /// Execute a completion with retry + model failover.
    async fn complete_with_failover(
        &self,
        request: &CompletionRequest,
    ) -> anyhow::Result<CompletionResponse> {
        // Build model chain: requested model + fallbacks
        let mut models_to_try = vec![request.model.clone()];
        for fallback in &self.fallback_models {
            if !models_to_try.contains(fallback) {
                models_to_try.push(fallback.clone());
            }
        }

        let mut last_error: Option<anyhow::Error> = None;

        for (model_idx, model) in models_to_try.iter().enumerate() {
            if model_idx > 0 {
                info!(
                    model = model.as_str(),
                    "Failing over to fallback model"
                );
            }

            // Build request with this model
            let mut try_request = request.clone();
            try_request.model = model.clone();

            // Retry loop for this model
            let inner = self.inner.clone();
            let result = retry_async(
                &self.retry_config,
                |err: &anyhow::Error| {
                    // Classify the error to decide retry strategy
                    let err_str = err.to_string();

                    // Try to extract status code from error message
                    let (is_retryable, retry_after) = if let Some(pe) =
                        err.downcast_ref::<ProviderError>()
                    {
                        (pe.is_retryable(), pe.retry_after_ms)
                    } else {
                        // Heuristic classification from error message
                        let lower = err_str.to_lowercase();
                        if lower.contains("429") || lower.contains("rate") {
                            (true, Some(1000))
                        } else if lower.contains("503") || lower.contains("overloaded") {
                            (true, Some(2000))
                        } else if lower.contains("timeout") || lower.contains("timed out") {
                            (true, None)
                        } else {
                            (false, None)
                        }
                    };

                    (is_retryable, retry_after)
                },
                || {
                    let inner = inner.clone();
                    let req = try_request.clone();
                    async move {
                        let provider = inner.read().await;
                        provider.complete(&req).await
                    }
                },
            )
            .await;

            match result {
                Ok(response) => return Ok(response),
                Err(err) => {
                    // Check if we should try the next model
                    let should_try_next = if let Some(pe) = err.downcast_ref::<ProviderError>() {
                        pe.should_failover() || !pe.is_fatal()
                    } else {
                        true // Unknown errors → try next model
                    };

                    if should_try_next && model_idx + 1 < models_to_try.len() {
                        warn!(
                            model = model.as_str(),
                            error = %err,
                            "Model failed, trying next fallback"
                        );
                        last_error = Some(err);
                        continue;
                    } else {
                        return Err(err);
                    }
                }
            }
        }

        Err(last_error.unwrap_or_else(|| anyhow::anyhow!("All models exhausted")))
    }
}

#[async_trait]
impl Provider for ReliableProvider {
    fn id(&self) -> &str {
        // We'll delegate to inner but can't hold the lock in a sync method.
        // Use a static string combining "reliable+" prefix.
        "reliable"
    }

    fn name(&self) -> &str {
        "Reliable Provider"
    }

    fn api_mode(&self) -> ModelApi {
        // Default; actual mode comes from inner provider
        ModelApi::OpenAICompletions
    }

    fn capabilities(&self) -> ProviderCapabilities {
        // Default; actual capabilities come from inner provider
        ProviderCapabilities::default()
    }

    async fn is_ready(&self) -> bool {
        self.inner.read().await.is_ready().await
    }

    async fn authenticate(&mut self) -> anyhow::Result<AuthKind> {
        self.inner.write().await.authenticate().await
    }

    async fn list_models(&self) -> anyhow::Result<Vec<ModelInfo>> {
        self.inner.read().await.list_models().await
    }

    async fn complete(&self, request: &CompletionRequest) -> anyhow::Result<CompletionResponse> {
        self.complete_with_failover(request).await
    }

    async fn stream(&self, request: &CompletionRequest) -> anyhow::Result<StreamResult> {
        // Streaming uses best-effort retry (retry on connection failure, not mid-stream)
        let inner = self.inner.clone();
        let result = retry_async(
            &RetryConfig {
                max_retries: 1, // Only 1 retry for stream setup
                ..self.retry_config.clone()
            },
            |err: &anyhow::Error| {
                let lower = err.to_string().to_lowercase();
                let retryable = lower.contains("timeout")
                    || lower.contains("connection")
                    || lower.contains("503");
                (retryable, None)
            },
            || {
                let inner = inner.clone();
                let req = request.clone();
                async move {
                    let provider = inner.read().await;
                    provider.stream(&req).await
                }
            },
        )
        .await;

        result
    }
}
