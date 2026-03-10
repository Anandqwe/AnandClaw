use anandclaw_core::traits::memory::MemoryBackend;
use anandclaw_memory::SqliteMemory;

#[tokio::test]
async fn test_sqlite_memory_store_and_search() {
    let dir = std::env::temp_dir().join("anandclaw_test_memory");
    std::fs::create_dir_all(&dir).ok();
    let db_path = dir.join("test_memory.db");

    let mem = SqliteMemory::new(&db_path).expect("create db");

    let id = mem
        .store("The capital of France is Paris", &["geography"], "test")
        .await
        .expect("store");
    assert!(!id.is_empty());

    let results = mem.search("capital France", 5).await.expect("search");
    assert!(!results.is_empty());
    assert!(results.iter().any(|r| r.content.contains("Paris")));

    let recalled = mem.recall(&id).await.expect("recall");
    assert!(recalled.is_some());
    assert!(recalled.unwrap().content.contains("Paris"));

    std::fs::remove_dir_all(&dir).ok();
}

#[tokio::test]
async fn test_sqlite_memory_delete() {
    let dir = std::env::temp_dir().join("anandclaw_test_memory_del");
    std::fs::create_dir_all(&dir).ok();
    let db_path = dir.join("test_del.db");

    let mem = SqliteMemory::new(&db_path).expect("create db");

    let id = mem.store("delete me", &[], "test").await.expect("store");
    let recalled = mem.recall(&id).await.expect("recall");
    assert!(recalled.is_some());

    mem.delete(&id).await.expect("delete");
    let recalled = mem.recall(&id).await.expect("recall after delete");
    assert!(recalled.is_none());

    std::fs::remove_dir_all(&dir).ok();
}
