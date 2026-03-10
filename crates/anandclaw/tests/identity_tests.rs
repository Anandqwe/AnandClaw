use anandclaw_core::identity::Identity;
use std::fs;

#[test]
fn test_identity_load_empty_dir() {
    let dir = std::env::temp_dir().join("anandclaw_test_identity_empty");
    fs::create_dir_all(&dir).ok();

    let config = anandclaw_core::config::IdentityConfig {
        workspace_dir: Some(dir.clone()),
        files: vec!["IDENTITY.md".to_string()],
    };

    let identity = Identity::load(&config, &dir).unwrap();
    // No files exist, so prompt should be minimal
    let prompt = identity.build_system_prompt(None);
    assert!(!prompt.is_empty());

    fs::remove_dir_all(&dir).ok();
}

#[test]
fn test_identity_load_with_files() {
    let dir = std::env::temp_dir().join("anandclaw_test_identity_files");
    let ws = dir.join("workspace");
    fs::create_dir_all(&ws).ok();

    fs::write(
        ws.join("IDENTITY.md"),
        "You are a helpful assistant named TestBot.",
    )
    .unwrap();
    fs::write(ws.join("SOUL.md"), "Be kind and concise.").unwrap();

    let config = anandclaw_core::config::IdentityConfig {
        workspace_dir: Some(ws),
        files: vec!["IDENTITY.md".to_string(), "SOUL.md".to_string()],
    };

    let identity = Identity::load(&config, &dir).unwrap();
    let prompt = identity.build_system_prompt(None);
    assert!(prompt.contains("TestBot"));
    assert!(prompt.contains("kind"));

    fs::remove_dir_all(&dir).ok();
}
