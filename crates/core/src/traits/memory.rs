use async_trait::async_trait;
use serde::{Deserialize, Serialize};

/// A memory entry stored by the backend.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryEntry {
    pub id: String,
    pub content: String,
    pub tags: Vec<String>,
    pub source: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
    /// Relevance score (only set on search results).
    pub score: Option<f32>,
}

/// Core trait for memory backends (SQLite, Markdown, Hybrid).
#[async_trait]
pub trait MemoryBackend: Send + Sync {
    /// Store a memory entry.
    async fn store(&self, content: &str, tags: &[&str], source: &str) -> anyhow::Result<String>;

    /// Recall a specific memory by ID.
    async fn recall(&self, id: &str) -> anyhow::Result<Option<MemoryEntry>>;

    /// Search memories by query string.
    async fn search(&self, query: &str, limit: usize) -> anyhow::Result<Vec<MemoryEntry>>;

    /// Delete a memory by ID.
    async fn delete(&self, id: &str) -> anyhow::Result<bool>;

    /// List recent memories.
    async fn recent(&self, limit: usize) -> anyhow::Result<Vec<MemoryEntry>>;
}
