use async_trait::async_trait;
use chrono::Utc;
use rusqlite::Connection;
use std::path::Path;
use std::sync::{Arc, Mutex};
use tracing::{debug, info, warn};
use uuid::Uuid;

use anandclaw_core::traits::embedding::{cosine_similarity, EmbeddingProvider};
use anandclaw_core::traits::memory::{MemoryBackend, MemoryEntry};

/// SQLite-backed memory with FTS5 full-text search and optional vector embeddings.
pub struct SqliteMemory {
    conn: Mutex<Connection>,
    embedder: Option<Arc<dyn EmbeddingProvider>>,
}

/// Serialize an embedding to a BLOB (little-endian f32s).
fn embedding_to_blob(embedding: &[f32]) -> Vec<u8> {
    let mut buf = Vec::with_capacity(embedding.len() * 4);
    for &v in embedding {
        buf.extend_from_slice(&v.to_le_bytes());
    }
    buf
}

/// Deserialize a BLOB back into an embedding.
fn blob_to_embedding(blob: &[u8]) -> Vec<f32> {
    blob.chunks_exact(4)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect()
}

impl SqliteMemory {
    pub fn new(path: &Path) -> anyhow::Result<Self> {
        Self::with_embedder(path, None)
    }

    pub fn with_embedder(
        path: &Path,
        embedder: Option<Arc<dyn EmbeddingProvider>>,
    ) -> anyhow::Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let conn = Connection::open(path)?;

        // Create tables — includes optional embedding BLOB column
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS memories (
                id TEXT PRIMARY KEY,
                content TEXT NOT NULL,
                tags TEXT NOT NULL DEFAULT '',
                source TEXT NOT NULL DEFAULT '',
                embedding BLOB,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE VIRTUAL TABLE IF NOT EXISTS memories_fts USING fts5(
                content,
                tags,
                content=memories,
                content_rowid=rowid
            );

            CREATE TRIGGER IF NOT EXISTS memories_ai AFTER INSERT ON memories BEGIN
                INSERT INTO memories_fts(rowid, content, tags)
                VALUES (new.rowid, new.content, new.tags);
            END;

            CREATE TRIGGER IF NOT EXISTS memories_ad AFTER DELETE ON memories BEGIN
                INSERT INTO memories_fts(memories_fts, rowid, content, tags)
                VALUES ('delete', old.rowid, old.content, old.tags);
            END;

            CREATE TRIGGER IF NOT EXISTS memories_au AFTER UPDATE ON memories BEGIN
                INSERT INTO memories_fts(memories_fts, rowid, content, tags)
                VALUES ('delete', old.rowid, old.content, old.tags);
                INSERT INTO memories_fts(rowid, content, tags)
                VALUES (new.rowid, new.content, new.tags);
            END;",
        )?;

        // Migration: add embedding column if missing (for existing DBs)
        let has_embedding: bool = conn
            .prepare("SELECT COUNT(*) FROM pragma_table_info('memories') WHERE name='embedding'")?
            .query_row([], |row| row.get::<_, i64>(0))
            .map(|c| c > 0)
            .unwrap_or(false);
        if !has_embedding {
            conn.execute_batch("ALTER TABLE memories ADD COLUMN embedding BLOB")?;
        }

        info!("SQLite memory initialized at {}", path.display());

        Ok(Self {
            conn: Mutex::new(conn),
            embedder,
        })
    }

    /// Perform a vector similarity search, returning up to `limit` results above `threshold`.
    pub async fn vector_search(
        &self,
        query: &str,
        limit: usize,
        threshold: f32,
    ) -> anyhow::Result<Vec<MemoryEntry>> {
        let embedder = self
            .embedder
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("No embedding provider configured"))?;

        let query_emb = embedder.embed(query).await?;

        let conn = self
            .conn
            .lock()
            .map_err(|e| anyhow::anyhow!("Lock error: {}", e))?;

        let mut stmt = conn.prepare(
            "SELECT id, content, tags, source, embedding, created_at, updated_at
             FROM memories WHERE embedding IS NOT NULL",
        )?;

        let mut scored: Vec<(f32, MemoryEntry)> = stmt
            .query_map([], |row| {
                let emb_blob: Vec<u8> = row.get(4)?;
                Ok((
                    emb_blob,
                    MemoryEntry {
                        id: row.get(0)?,
                        content: row.get(1)?,
                        tags: row
                            .get::<_, String>(2)?
                            .split(',')
                            .filter(|s| !s.is_empty())
                            .map(String::from)
                            .collect(),
                        source: row.get(3)?,
                        created_at: row
                            .get::<_, String>(5)?
                            .parse()
                            .unwrap_or_else(|_| Utc::now()),
                        updated_at: row
                            .get::<_, String>(6)?
                            .parse()
                            .unwrap_or_else(|_| Utc::now()),
                        score: None,
                    },
                ))
            })?
            .filter_map(|r| r.ok())
            .filter_map(|(blob, mut entry)| {
                let stored_emb = blob_to_embedding(&blob);
                let sim = cosine_similarity(&query_emb, &stored_emb);
                if sim >= threshold {
                    entry.score = Some(sim);
                    Some((sim, entry))
                } else {
                    None
                }
            })
            .collect();

        // Sort descending by similarity
        scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        scored.truncate(limit);

        Ok(scored.into_iter().map(|(_, e)| e).collect())
    }
}

#[async_trait]
impl MemoryBackend for SqliteMemory {
    async fn store(&self, content: &str, tags: &[&str], source: &str) -> anyhow::Result<String> {
        let id = Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        let tags_str = tags.join(",");

        // Compute embedding if provider available
        let emb_blob: Option<Vec<u8>> = if let Some(ref embedder) = self.embedder {
            match embedder.embed(content).await {
                Ok(emb) => Some(embedding_to_blob(&emb)),
                Err(e) => {
                    warn!("Failed to compute embedding, storing without: {}", e);
                    None
                }
            }
        } else {
            None
        };

        let conn = self
            .conn
            .lock()
            .map_err(|e| anyhow::anyhow!("Lock error: {}", e))?;
        conn.execute(
            "INSERT INTO memories (id, content, tags, source, embedding, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            rusqlite::params![id, content, tags_str, source, emb_blob, now, now],
        )?;

        debug!(id = %id, "Stored memory");
        Ok(id)
    }

    async fn recall(&self, id: &str) -> anyhow::Result<Option<MemoryEntry>> {
        let conn = self
            .conn
            .lock()
            .map_err(|e| anyhow::anyhow!("Lock error: {}", e))?;
        let mut stmt = conn.prepare(
            "SELECT id, content, tags, source, created_at, updated_at FROM memories WHERE id = ?1",
        )?;

        let result = stmt
            .query_row(rusqlite::params![id], |row| {
                Ok(MemoryEntry {
                    id: row.get(0)?,
                    content: row.get(1)?,
                    tags: row
                        .get::<_, String>(2)?
                        .split(',')
                        .filter(|s| !s.is_empty())
                        .map(String::from)
                        .collect(),
                    source: row.get(3)?,
                    created_at: row
                        .get::<_, String>(4)?
                        .parse()
                        .unwrap_or_else(|_| Utc::now()),
                    updated_at: row
                        .get::<_, String>(5)?
                        .parse()
                        .unwrap_or_else(|_| Utc::now()),
                    score: None,
                })
            })
            .ok();

        Ok(result)
    }

    async fn search(&self, query: &str, limit: usize) -> anyhow::Result<Vec<MemoryEntry>> {
        let conn = self
            .conn
            .lock()
            .map_err(|e| anyhow::anyhow!("Lock error: {}", e))?;
        let mut stmt = conn.prepare(
            "SELECT m.id, m.content, m.tags, m.source, m.created_at, m.updated_at,
                    bm25(memories_fts) as rank
             FROM memories_fts f
             JOIN memories m ON m.rowid = f.rowid
             WHERE memories_fts MATCH ?1
             ORDER BY rank
             LIMIT ?2",
        )?;

        let results = stmt
            .query_map(rusqlite::params![query, limit as i64], |row| {
                Ok(MemoryEntry {
                    id: row.get(0)?,
                    content: row.get(1)?,
                    tags: row
                        .get::<_, String>(2)?
                        .split(',')
                        .filter(|s| !s.is_empty())
                        .map(String::from)
                        .collect(),
                    source: row.get(3)?,
                    created_at: row
                        .get::<_, String>(4)?
                        .parse()
                        .unwrap_or_else(|_| Utc::now()),
                    updated_at: row
                        .get::<_, String>(5)?
                        .parse()
                        .unwrap_or_else(|_| Utc::now()),
                    score: row.get::<_, f64>(6).ok().map(|r| r as f32),
                })
            })?
            .filter_map(|r| r.ok())
            .collect();

        Ok(results)
    }

    async fn delete(&self, id: &str) -> anyhow::Result<bool> {
        let conn = self
            .conn
            .lock()
            .map_err(|e| anyhow::anyhow!("Lock error: {}", e))?;
        let rows = conn.execute("DELETE FROM memories WHERE id = ?1", rusqlite::params![id])?;
        Ok(rows > 0)
    }

    async fn recent(&self, limit: usize) -> anyhow::Result<Vec<MemoryEntry>> {
        let conn = self
            .conn
            .lock()
            .map_err(|e| anyhow::anyhow!("Lock error: {}", e))?;
        let mut stmt = conn.prepare(
            "SELECT id, content, tags, source, created_at, updated_at
             FROM memories
             ORDER BY updated_at DESC
             LIMIT ?1",
        )?;

        let results = stmt
            .query_map(rusqlite::params![limit as i64], |row| {
                Ok(MemoryEntry {
                    id: row.get(0)?,
                    content: row.get(1)?,
                    tags: row
                        .get::<_, String>(2)?
                        .split(',')
                        .filter(|s| !s.is_empty())
                        .map(String::from)
                        .collect(),
                    source: row.get(3)?,
                    created_at: row
                        .get::<_, String>(4)?
                        .parse()
                        .unwrap_or_else(|_| Utc::now()),
                    updated_at: row
                        .get::<_, String>(5)?
                        .parse()
                        .unwrap_or_else(|_| Utc::now()),
                    score: None,
                })
            })?
            .filter_map(|r| r.ok())
            .collect();

        Ok(results)
    }
}
