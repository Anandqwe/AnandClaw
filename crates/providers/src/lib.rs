pub mod codex;
pub mod codex_oauth;
pub mod common;
pub mod copilot;
pub mod copilot_token;
pub mod custom;
pub mod opencode_zen;
pub mod reliable;

use anandclaw_core::traits::provider::Provider;

/// Create a raw provider by name (no retry/failover wrapping).
pub fn create_provider_raw(
    name: &str,
    config: &anandclaw_core::config::AppConfig,
) -> Option<Box<dyn Provider>> {
    match name {
        "codex" | "openai-codex" => {
            let cfg = config.providers.codex.clone().unwrap_or_default();
            Some(Box::new(codex::CodexProvider::new(cfg)))
        }
        "copilot" | "github-copilot" => {
            let cfg = config.providers.copilot.clone().unwrap_or_default();
            Some(Box::new(copilot::CopilotProvider::new(cfg)))
        }
        "opencode" | "opencode-zen" => {
            let cfg = config.providers.opencode.clone().unwrap_or_default();
            Some(Box::new(opencode_zen::OpencodeZenProvider::new(cfg)))
        }
        "custom" => {
            let cfg = config.providers.custom.clone()?;
            Some(Box::new(custom::CustomProvider::new(cfg)))
        }
        _ => None,
    }
}

/// Create a provider by name, wrapped in a `ReliableProvider` for
/// automatic retry, exponential backoff, and model failover.
///
/// This is the recommended entry point — inspired by ZeroClaw's
/// `create_resilient_provider()` pattern.
pub fn create_provider(
    name: &str,
    config: &anandclaw_core::config::AppConfig,
) -> Option<Box<dyn Provider>> {
    let raw = create_provider_raw(name, config)?;
    Some(Box::new(reliable::ReliableProvider::wrap(raw, config)))
}

/// List available provider names.
pub fn available_providers() -> &'static [&'static str] {
    &["codex", "copilot", "opencode", "custom"]
}
