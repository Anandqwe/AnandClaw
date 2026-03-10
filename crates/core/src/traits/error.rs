use std::fmt;

/// Categorized provider errors, inspired by OpenClaw's FailoverReason
/// and ZeroClaw's error classification system.
///
/// This enables intelligent retry/failover decisions:
/// - RateLimit → backoff + retry, honour Retry-After
/// - Overloaded → backoff + retry same provider
/// - Auth → skip provider, try next
/// - ContextOverflow → compact session or abort
/// - ModelNotFound → skip model, try fallback
/// - Billing → skip provider entirely
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderErrorKind {
    /// 429 — rate limited, may have Retry-After
    RateLimit,
    /// 529/503 — provider temporarily overloaded
    Overloaded,
    /// 401/403 — authentication failure
    Auth,
    /// Permanent auth failure (revoked token, expired subscription)
    AuthPermanent,
    /// Request exceeded context window
    ContextOverflow,
    /// Model not found / not available
    ModelNotFound,
    /// Billing / quota exhausted (non-retryable 429)
    Billing,
    /// Network timeout (ETIMEDOUT, ECONNRESET)
    Timeout,
    /// Invalid request format
    Format,
    /// Generic / unclassifiable error
    Other,
}

/// A structured error from a provider, carrying classification metadata.
#[derive(Debug)]
pub struct ProviderError {
    pub kind: ProviderErrorKind,
    pub message: String,
    pub status_code: Option<u16>,
    /// Provider-suggested retry delay in milliseconds
    pub retry_after_ms: Option<u64>,
    /// The underlying error
    pub source: Option<anyhow::Error>,
}

impl fmt::Display for ProviderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{:?}] {}", self.kind, self.message)
    }
}

impl std::error::Error for ProviderError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.source.as_ref().map(|e| e.as_ref() as &(dyn std::error::Error + 'static))
    }
}

impl ProviderError {
    pub fn new(kind: ProviderErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            status_code: None,
            retry_after_ms: None,
            source: None,
        }
    }

    pub fn with_status(mut self, status: u16) -> Self {
        self.status_code = Some(status);
        self
    }

    pub fn with_retry_after(mut self, ms: u64) -> Self {
        self.retry_after_ms = Some(ms);
        self
    }

    pub fn with_source(mut self, source: anyhow::Error) -> Self {
        self.source = Some(source);
        self
    }

    /// Whether this error should trigger a retry on the same provider.
    pub fn is_retryable(&self) -> bool {
        matches!(
            self.kind,
            ProviderErrorKind::RateLimit
                | ProviderErrorKind::Overloaded
                | ProviderErrorKind::Timeout
        )
    }

    /// Whether this error should trigger failover to a different provider.
    pub fn should_failover(&self) -> bool {
        matches!(
            self.kind,
            ProviderErrorKind::Auth
                | ProviderErrorKind::AuthPermanent
                | ProviderErrorKind::Billing
                | ProviderErrorKind::ModelNotFound
        )
    }

    /// Whether this error should abort all retries immediately.
    pub fn is_fatal(&self) -> bool {
        matches!(
            self.kind,
            ProviderErrorKind::ContextOverflow
                | ProviderErrorKind::AuthPermanent
                | ProviderErrorKind::Format
        )
    }
}

/// Classify an HTTP status code and error body into a `ProviderErrorKind`.
pub fn classify_error(status: u16, body: &str) -> ProviderErrorKind {
    match status {
        401 | 403 => {
            let lower = body.to_lowercase();
            if lower.contains("expired") || lower.contains("revoked") || lower.contains("subscription") {
                ProviderErrorKind::AuthPermanent
            } else {
                ProviderErrorKind::Auth
            }
        }
        402 => ProviderErrorKind::Billing,
        404 => {
            let lower = body.to_lowercase();
            if lower.contains("model") {
                ProviderErrorKind::ModelNotFound
            } else {
                ProviderErrorKind::Other
            }
        }
        429 => {
            let lower = body.to_lowercase();
            if lower.contains("quota") || lower.contains("billing") || lower.contains("limit exceeded") {
                ProviderErrorKind::Billing
            } else {
                ProviderErrorKind::RateLimit
            }
        }
        503 | 529 => ProviderErrorKind::Overloaded,
        408 => ProviderErrorKind::Timeout,
        400 | 422 => {
            let lower = body.to_lowercase();
            if lower.contains("context") && (lower.contains("length") || lower.contains("window") || lower.contains("exceed")) {
                ProviderErrorKind::ContextOverflow
            } else if lower.contains("model") && lower.contains("not") {
                ProviderErrorKind::ModelNotFound
            } else {
                ProviderErrorKind::Format
            }
        }
        _ => ProviderErrorKind::Other,
    }
}

/// Parse a Retry-After header value into milliseconds.
pub fn parse_retry_after(value: &str) -> Option<u64> {
    // Try as seconds first
    if let Ok(secs) = value.trim().parse::<u64>() {
        return Some(secs.min(30) * 1000);
    }
    // Could parse HTTP-date here but seconds is the common case
    None
}
