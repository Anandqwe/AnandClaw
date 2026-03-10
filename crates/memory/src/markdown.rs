use async_trait::async_trait;
use chrono::Utc;
use std::path::{Path, PathBuf};
use tracing::{debug, info};
use uuid::Uuid;

use anandclaw_core::traits::memory::{MemoryBackend, MemoryEntry};

/// File-based memory backend that stores each entry as a Markdown file.
///
/// Directory layout:
/// ```text
/// <base_dir>/
///   <id>.md          — one file per memory
/// ```
///
/// Each file has YAML frontmatter with metadata, followed by the content.
pub struct MarkdownMemory {
    base_dir: PathBuf,
}

impl MarkdownMemory {
    pub fn new(base_dir: &Path) -> anyhow::Result<Self> {
        std::fs::create_dir_all(base_dir)?;
        info!("Markdown memory initialized at {}", base_dir.display());
        Ok(Self {
            base_dir: base_dir.to_path_buf(),
        })
    }

    fn entry_path(&self, id: &str) -> PathBuf {
        self.base_dir.join(format!("{}.md", id))
    }

    fn parse_entry(path: &Path) -> anyhow::Result<MemoryEntry> {
        let raw = std::fs::read_to_string(path)?;
        let id = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();

        // Parse YAML frontmatter between --- delimiters
        if let Some(rest) = raw.strip_prefix("---\n") {
            if let Some(idx) = rest.find("\n---\n") {
                let yaml = &rest[..idx];
                let content = rest[idx + 5..].trim().to_string();

                let mut tags = Vec::new();
                let mut source = String::new();
                let mut created_at = Utc::now();
                let mut updated_at = Utc::now();

                for line in yaml.lines() {
                    if let Some(val) = line.strip_prefix("tags: ") {
                        tags = val
                            .trim()
                            .split(',')
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect();
                    } else if let Some(val) = line.strip_prefix("source: ") {
                        source = val.trim().to_string();
                    } else if let Some(val) = line.strip_prefix("created_at: ") {
                        if let Ok(dt) = val.trim().parse() {
                            created_at = dt;
                        }
                    } else if let Some(val) = line.strip_prefix("updated_at: ") {
                        if let Ok(dt) = val.trim().parse() {
                            updated_at = dt;
                        }
                    }
                }

                return Ok(MemoryEntry {
                    id,
                    content,
                    tags,
                    source,
                    created_at,
                    updated_at,
                    score: None,
                });
            }
        }

        // Fallback: no frontmatter, whole file is content
        Ok(MemoryEntry {
            id,
            content: raw,
            tags: Vec::new(),
            source: String::new(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            score: None,
        })
    }

    fn write_entry(&self, entry: &MemoryEntry) -> anyhow::Result<()> {
        let path = self.entry_path(&entry.id);
        let tags_str = entry.tags.join(", ");
        let content = format!(
            "---\ntags: {}\nsource: {}\ncreated_at: {}\nupdated_at: {}\n---\n\n{}",
            tags_str,
            entry.source,
            entry.created_at.to_rfc3339(),
            entry.updated_at.to_rfc3339(),
            entry.content,
        );
        std::fs::write(&path, content)?;
        Ok(())
    }
}

#[async_trait]
impl MemoryBackend for MarkdownMemory {
    async fn store(&self, content: &str, tags: &[&str], source: &str) -> anyhow::Result<String> {
        let id = Uuid::new_v4().to_string();
        let now = Utc::now();
        let entry = MemoryEntry {
            id: id.clone(),
            content: content.to_string(),
            tags: tags.iter().map(|s| s.to_string()).collect(),
            source: source.to_string(),
            created_at: now,
            updated_at: now,
            score: None,
        };
        self.write_entry(&entry)?;
        debug!(id = %id, "Stored markdown memory");
        Ok(id)
    }

    async fn recall(&self, id: &str) -> anyhow::Result<Option<MemoryEntry>> {
        let path = self.entry_path(id);
        if path.exists() {
            Ok(Some(Self::parse_entry(&path)?))
        } else {
            Ok(None)
        }
    }

    async fn search(&self, query: &str, limit: usize) -> anyhow::Result<Vec<MemoryEntry>> {
        let query_lower = query.to_lowercase();
        let terms: Vec<&str> = query_lower.split_whitespace().collect();

        let mut matches = Vec::new();
        for entry in std::fs::read_dir(&self.base_dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("md") {
                continue;
            }
            if let Ok(mem) = Self::parse_entry(&path) {
                let haystack = format!(
                    "{} {}",
                    mem.content.to_lowercase(),
                    mem.tags.join(" ").to_lowercase()
                );
                let matched = terms.iter().filter(|t| haystack.contains(*t)).count();
                if matched > 0 {
                    let score = matched as f32 / terms.len().max(1) as f32;
                    let mut m = mem;
                    m.score = Some(score);
                    matches.push(m);
                }
            }
        }

        // Sort by score descending, then by updated_at descending
        matches.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(b.updated_at.cmp(&a.updated_at))
        });
        matches.truncate(limit);
        Ok(matches)
    }

    async fn delete(&self, id: &str) -> anyhow::Result<bool> {
        let path = self.entry_path(id);
        if path.exists() {
            std::fs::remove_file(&path)?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    async fn recent(&self, limit: usize) -> anyhow::Result<Vec<MemoryEntry>> {
        let mut entries = Vec::new();
        for entry in std::fs::read_dir(&self.base_dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("md") {
                continue;
            }
            if let Ok(mem) = Self::parse_entry(&path) {
                entries.push(mem);
            }
        }
        entries.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        entries.truncate(limit);
        Ok(entries)
    }
}
