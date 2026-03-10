use anandclaw_core::session::SessionRegistry;
use anandclaw_core::traits::tool::Tool;
use anandclaw_tools::DelegateTool;

#[tokio::test]
async fn test_delegate_sessions_lifecycle() {
    let registry = SessionRegistry::new();
    let tool = DelegateTool::new(registry);

    // List empty
    let result = tool
        .execute(serde_json::json!({"action": "sessions_list"}))
        .await
        .unwrap();
    assert!(result.success);
    assert!(result.output.contains("No active"));

    // Create
    let result = tool
        .execute(serde_json::json!({
            "action": "sessions_create",
            "channel": "test",
            "sender": "bot"
        }))
        .await
        .unwrap();
    assert!(result.success);
    let session_id = result
        .data
        .as_ref()
        .unwrap()
        .get("session_id")
        .unwrap()
        .as_str()
        .unwrap()
        .to_string();

    // List non-empty
    let result = tool
        .execute(serde_json::json!({"action": "sessions_list"}))
        .await
        .unwrap();
    assert!(result.success);
    assert!(result.output.contains("test:bot"));

    // History (empty)
    let result = tool
        .execute(serde_json::json!({
            "action": "sessions_history",
            "session_id": session_id
        }))
        .await
        .unwrap();
    assert!(result.success);
    assert!(result.output.contains("No messages"));

    // Remove
    let result = tool
        .execute(serde_json::json!({
            "action": "sessions_remove",
            "session_id": session_id
        }))
        .await
        .unwrap();
    assert!(result.success);
    assert!(result.output.contains("removed"));

    // List empty again
    let result = tool
        .execute(serde_json::json!({"action": "sessions_list"}))
        .await
        .unwrap();
    assert!(result.output.contains("No active"));
}

#[tokio::test]
async fn test_delegate_unknown_action() {
    let registry = SessionRegistry::new();
    let tool = DelegateTool::new(registry);

    let result = tool
        .execute(serde_json::json!({"action": "unknown"}))
        .await
        .unwrap();
    assert!(!result.success);
    assert!(result.output.contains("Unknown"));
}

#[tokio::test]
async fn test_delegate_session_not_found() {
    let registry = SessionRegistry::new();
    let tool = DelegateTool::new(registry);

    let result = tool
        .execute(serde_json::json!({
            "action": "sessions_history",
            "session_id": "00000000-0000-0000-0000-000000000000"
        }))
        .await
        .unwrap();
    assert!(!result.success);
    assert!(result.output.contains("not found"));
}
