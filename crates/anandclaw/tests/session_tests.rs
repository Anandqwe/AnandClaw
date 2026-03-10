use anandclaw_core::session::SessionRegistry;

#[tokio::test]
async fn test_session_create_and_get() {
    let registry = SessionRegistry::new();
    let id = registry.create("cli", "user").await;
    assert!(!id.is_empty());

    let session = registry.get(&id).await.expect("session exists");
    assert_eq!(session.channel, "cli");
    assert_eq!(session.sender, "user");
    assert!(session.messages.is_empty());
    assert!(session.model.is_none());
}

#[tokio::test]
async fn test_session_find_or_create() {
    let registry = SessionRegistry::new();
    let id1 = registry.find_or_create("telegram", "alice").await;
    let id2 = registry.find_or_create("telegram", "alice").await;
    assert_eq!(id1, id2, "should return same session");

    let id3 = registry.find_or_create("telegram", "bob").await;
    assert_ne!(id1, id3, "different sender should get different session");
}

#[tokio::test]
async fn test_session_list_and_remove() {
    let registry = SessionRegistry::new();
    let id1 = registry.create("cli", "a").await;
    let id2 = registry.create("cli", "b").await;

    let ids = registry.list().await;
    assert_eq!(ids.len(), 2);

    let removed = registry.remove(&id1).await;
    assert!(removed.is_some());

    let ids = registry.list().await;
    assert_eq!(ids.len(), 1);
    assert_eq!(ids[0], id2);
}

#[tokio::test]
async fn test_session_update() {
    let registry = SessionRegistry::new();
    let id = registry.create("cli", "user").await;

    let mut session = registry.get(&id).await.unwrap();
    session.model = Some("gpt-4o".to_string());
    session.add_message(anandclaw_core::traits::provider::Message {
        role: anandclaw_core::traits::provider::MessageRole::User,
        content: "Hello".to_string(),
        name: None,
        tool_calls: None,
        tool_call_id: None,
    });
    registry.update(session).await;

    let updated = registry.get(&id).await.unwrap();
    assert_eq!(updated.model, Some("gpt-4o".to_string()));
    assert_eq!(updated.messages.len(), 1);
    assert_eq!(updated.messages[0].content, "Hello");
}
