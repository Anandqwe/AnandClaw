use std::time::Duration;
use tracing::{debug, warn};

/// Configurable backoff policy with exponential growth and jitter.
/// Inspired by OpenClaw's `BackoffPolicy` and ZeroClaw's retry infrastructure.
#[derive(Debug, Clone)]
pub struct BackoffPolicy {
    /// Initial delay in milliseconds
    pub initial_ms: u64,
    /// Maximum delay in milliseconds
    pub max_ms: u64,
    /// Multiplicative growth factor per attempt
    pub factor: f64,
    /// Random jitter factor (0.0 = none, 1.0 = full randomization)
    pub jitter: f64,
}

impl Default for BackoffPolicy {
    fn default() -> Self {
        Self {
            initial_ms: 500,
            max_ms: 10_000,
            factor: 2.0,
            jitter: 0.25,
        }
    }
}

impl BackoffPolicy {
    /// Compute the delay for the given attempt number (0-based).
    pub fn delay_for(&self, attempt: u32) -> Duration {
        let base = self.initial_ms as f64 * self.factor.powi(attempt as i32);
        let capped = base.min(self.max_ms as f64);
        let jitter_amount = capped * self.jitter * rand::random::<f64>();
        let final_ms = (capped + jitter_amount) as u64;
        Duration::from_millis(final_ms.min(self.max_ms))
    }

    /// Aggressive backoff for overloaded providers.
    pub fn overloaded() -> Self {
        Self {
            initial_ms: 1_000,
            max_ms: 30_000,
            factor: 2.0,
            jitter: 0.5,
        }
    }

    /// Gentle backoff for rate limits.
    pub fn rate_limit() -> Self {
        Self {
            initial_ms: 500,
            max_ms: 15_000,
            factor: 2.0,
            jitter: 0.25,
        }
    }
}

/// Retry configuration.
#[derive(Debug, Clone)]
pub struct RetryConfig {
    /// Maximum number of retry attempts (0 = no retries)
    pub max_retries: u32,
    /// Backoff policy for computing delays
    pub backoff: BackoffPolicy,
}

impl Default for RetryConfig {
    fn default() -> Self {
        Self {
            max_retries: 2,
            backoff: BackoffPolicy::default(),
        }
    }
}

/// Execute an async function with retries and exponential backoff.
///
/// The `should_retry` closure decides whether to retry based on the error.
/// The function respects optional `retry_after_ms` hints from the error.
pub async fn retry_async<T, E, F, Fut, R>(
    config: &RetryConfig,
    mut should_retry: R,
    mut f: F,
) -> Result<T, E>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<T, E>>,
    R: FnMut(&E) -> (bool, Option<u64>), // (should_retry, optional_retry_after_ms)
    E: std::fmt::Debug,
{
    let mut attempt = 0u32;

    loop {
        match f().await {
            Ok(val) => return Ok(val),
            Err(err) => {
                if attempt >= config.max_retries {
                    debug!(attempt, "Max retries exceeded");
                    return Err(err);
                }

                let (retry, retry_after_ms) = should_retry(&err);
                if !retry {
                    return Err(err);
                }

                // Use provider's suggested delay if available, otherwise use backoff policy
                let delay = if let Some(ms) = retry_after_ms {
                    Duration::from_millis(ms)
                } else {
                    config.backoff.delay_for(attempt)
                };

                warn!(
                    attempt,
                    delay_ms = delay.as_millis() as u64,
                    error = ?err,
                    "Retrying after error"
                );

                tokio::time::sleep(delay).await;
                attempt += 1;
            }
        }
    }
}
