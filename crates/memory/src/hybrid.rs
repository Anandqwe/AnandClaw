use async_trait::async_trait;
use std::collections::HashMap;
use tracing::debug;

use crate::sqlite::SqliteMemory;
use anandclaw_core::traits::memory::{MemoryBackend, MemoryEntry};

/// Hybrid memory backend that merges FTS5 keyword search (BM25) with
/// vector cosine similarity using weighted scoring.
///
/// final_score = keyword_weight * bm25_score_normalized + vector_weight * cosine_similarity
pub struct HybridMemory {
    sqlite: SqliteMemory,
    keyword_weight: f32,
    vector_weight: f32,
    vector_threshold: f32,
}

impl HybridMemory {
    pub fn new(sqlite: SqliteMemory) -> Self {
        Self {
            sqlite,
            keyword_weight: 0.4,
            vector_weight: 0.6,
            vector_threshold: 0.3,
        }
    }

    pub fn with_weights(mut self, keyword_weight: f32, vector_weight: f32) -> Self {
        self.keyword_weight = keyword_weight;
        self.vector_weight = vector_weight;
        self
    }

    pub fn with_vector_threshold(mut self, threshold: f32) -> Self {
        self.vector_threshold = threshold;
        self
    }

    /// Merge FTS5 and vector search results using weighted scoring.
    async fn hybrid_search(&self, query: &str, limit: usize) -> anyhow::Result<Vec<MemoryEntry>> {
        // FTS5 keyword search
        let keyword_results = self.sqlite.search(query, limit * 2).await?;

        // Vector similarity search (may fail if no embedder)
        let vector_results = match self
            .sqlite
            .vector_search(query, limit * 2, self.vector_threshold)
            .await
        {
            Ok(results) => results,
            Err(_) => {
                debug!("Vector search unavailable, falling back to keyword-only");
                return Ok(keyword_results.into_iter().take(limit).collect());
            }
        };

        if vector_results.is_empty() {
            return Ok(keyword_results.into_iter().take(limit).collect());
        }

        // Normalize BM25 scores (BM25 returns negative scores, lower = better)
        let bm25_min = keyword_results
            .iter()
            .filter_map(|e| e.score)
            .fold(f32::INFINITY, f32::min);
        let bm25_max = keyword_results
            .iter()
            .filter_map(|e| e.score)
            .fold(f32::NEG_INFINITY, f32::max);
        let bm25_range = (bm25_max - bm25_min).abs().max(1e-6);

        // Build score maps: id -> normalized_score
        let mut merged: HashMap<String, (f32, MemoryEntry)> = HashMap::new();

        for entry in &keyword_results {
            let raw = entry.score.unwrap_or(0.0);
            // BM25: more negative = more relevant, so invert for normalization
            let normalized = 1.0 - ((raw - bm25_min) / bm25_range);
            let weighted = self.keyword_weight * normalized;
            merged.insert(entry.id.clone(), (weighted, entry.clone()));
        }

        for entry in &vector_results {
            let cosine = entry.score.unwrap_or(0.0); // already 0..1 range
            let weighted = self.vector_weight * cosine;
            merged
                .entry(entry.id.clone())
                .and_modify(|(score, _)| *score += weighted)
                .or_insert((weighted, entry.clone()));
        }

        // Sort by combined score descending
        let mut results: Vec<(f32, MemoryEntry)> = merged.into_values().collect();
        results.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        results.truncate(limit);

        Ok(results
            .into_iter()
            .map(|(score, mut entry)| {
                entry.score = Some(score);
                entry
            })
            .collect())
    }
}

#[async_trait]
impl MemoryBackend for HybridMemory {
    async fn store(&self, content: &str, tags: &[&str], source: &str) -> anyhow::Result<String> {
        self.sqlite.store(content, tags, source).await
    }

    async fn recall(&self, id: &str) -> anyhow::Result<Option<MemoryEntry>> {
        self.sqlite.recall(id).await
    }

    async fn search(&self, query: &str, limit: usize) -> anyhow::Result<Vec<MemoryEntry>> {
        self.hybrid_search(query, limit).await
    }

    async fn delete(&self, id: &str) -> anyhow::Result<bool> {
        self.sqlite.delete(id).await
    }

    async fn recent(&self, limit: usize) -> anyhow::Result<Vec<MemoryEntry>> {
        self.sqlite.recent(limit).await
    }
}
