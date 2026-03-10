use anandclaw_core::traits::tool::Tool;
use anandclaw_tools::{FileTool, ShellTool};
use std::fs;

#[tokio::test]
async fn test_shell_tool_echo() {
    let tool = ShellTool::new(10, vec![]);
    let result = tool
        .execute(serde_json::json!({
            "command": "echo hello_anandclaw_test"
        }))
        .await
        .unwrap();
    assert!(result.success);
    assert!(result.output.contains("hello_anandclaw_test"));
}

#[tokio::test]
async fn test_shell_tool_denied_command() {
    let tool = ShellTool::new(10, vec!["rm -rf /".to_string()]);
    let result = tool
        .execute(serde_json::json!({
            "command": "rm -rf /"
        }))
        .await
        .unwrap();
    assert!(!result.success);
    assert!(
        result.output.to_lowercase().contains("denied")
            || result.output.to_lowercase().contains("blocked")
    );
}

#[tokio::test]
async fn test_file_tool_read_write() {
    let dir = std::env::temp_dir().join("anandclaw_test_file_tool");
    fs::create_dir_all(&dir).ok();
    let path = dir.join("test.txt");

    let tool = FileTool::new(vec![]);

    // Write
    let result = tool
        .execute(serde_json::json!({
            "operation": "write",
            "path": path.to_string_lossy(),
            "content": "hello from test"
        }))
        .await
        .unwrap();
    assert!(result.success);

    // Read
    let result = tool
        .execute(serde_json::json!({
            "operation": "read",
            "path": path.to_string_lossy()
        }))
        .await
        .unwrap();
    assert!(result.success);
    assert!(result.output.contains("hello from test"));

    // List
    let result = tool
        .execute(serde_json::json!({
            "operation": "list",
            "path": dir.to_string_lossy()
        }))
        .await
        .unwrap();
    assert!(result.success);
    assert!(result.output.contains("test.txt"));

    fs::remove_dir_all(&dir).ok();
}

#[tokio::test]
async fn test_file_tool_denied_path() {
    let tool = FileTool::new(vec![std::path::PathBuf::from("/etc/shadow")]);
    let result = tool
        .execute(serde_json::json!({
            "operation": "read",
            "path": "/etc/shadow"
        }))
        .await
        .unwrap();
    assert!(!result.success);
}

#[tokio::test]
async fn test_tool_metadata() {
    let shell = ShellTool::new(30, vec![]);
    assert_eq!(shell.name(), "shell");
    assert!(!shell.description().is_empty());

    let schema = shell.parameters_schema();
    assert!(schema.get("properties").is_some());

    let file = FileTool::new(vec![]);
    assert_eq!(file.name(), "file");
}
