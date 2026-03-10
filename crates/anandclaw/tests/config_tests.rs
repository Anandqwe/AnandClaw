use anandclaw_core::config::AppConfig;

#[test]
fn test_default_config_valid() {
    let config = AppConfig::default();
    assert_eq!(config.general.log_level, "info");
    assert_eq!(config.providers.default, "copilot");
    assert_eq!(config.agent.max_context_tokens, 128_000);
    assert_eq!(config.agent.max_tool_iterations, 25);
    assert_eq!(config.memory.backend, "sqlite");
    assert_eq!(config.gateway.port, 8420);
    assert!(!config.gateway.enabled);
    assert!(config.tools.shell.enabled);
    assert!(config.tools.file.enabled);
    assert!(!config.tools.browser.enabled);
    assert!(!config.tools.voice.enabled);
    assert!(!config.tools.skills.enabled);
    assert!(!config.tools.delegate.enabled);
}

#[test]
fn test_config_roundtrip_toml() {
    let config = AppConfig::default();
    let toml_str = toml::to_string_pretty(&config).expect("serialize");
    let config2: AppConfig = toml::from_str(&toml_str).expect("deserialize");
    assert_eq!(config.providers.default, config2.providers.default);
    assert_eq!(config.gateway.port, config2.gateway.port);
    assert_eq!(
        config.agent.max_context_tokens,
        config2.agent.max_context_tokens
    );
}

#[test]
fn test_config_load_nonexistent_returns_default() {
    let config = AppConfig::load(Some(std::path::Path::new(
        "/tmp/nonexistent_anandclaw_test_config.toml",
    )))
    .expect("should return default");
    assert_eq!(config.providers.default, "copilot");
}

#[test]
fn test_config_load_from_toml_file() {
    let dir = std::env::temp_dir().join("anandclaw_test_config_load");
    std::fs::create_dir_all(&dir).ok();
    let path = dir.join("config.toml");
    std::fs::write(
        &path,
        r#"
[general]
log_level = "debug"

[providers]
default = "codex"

[gateway]
port = 9999
"#,
    )
    .unwrap();

    let config = AppConfig::load(Some(&path)).expect("load");
    assert_eq!(config.general.log_level, "debug");
    assert_eq!(config.providers.default, "codex");
    assert_eq!(config.gateway.port, 9999);
    // Unset fields should be default
    assert_eq!(config.agent.max_context_tokens, 128_000);

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn test_data_dir_default() {
    let config = AppConfig::default();
    let data_dir = config.data_dir();
    assert!(data_dir.ends_with(".anandclaw"));
}

#[test]
fn test_env_overrides() {
    let mut config = AppConfig::default();
    std::env::set_var("ANANDCLAW_LOG_LEVEL", "trace");
    std::env::set_var("ANANDCLAW_DEFAULT_PROVIDER", "codex");
    std::env::set_var("ANANDCLAW_GATEWAY_PORT", "7777");
    config.apply_env_overrides();
    assert_eq!(config.general.log_level, "trace");
    assert_eq!(config.providers.default, "codex");
    assert_eq!(config.gateway.port, 7777);

    // Cleanup
    std::env::remove_var("ANANDCLAW_LOG_LEVEL");
    std::env::remove_var("ANANDCLAW_DEFAULT_PROVIDER");
    std::env::remove_var("ANANDCLAW_GATEWAY_PORT");
}
