use chrono::{DateTime, Utc};
use rand::Rng;
use std::collections::HashMap;
use tokio::sync::RwLock;

/// A pairing code entry.
struct PairingEntry {
    client_name: String,
    created_at: DateTime<Utc>,
}

/// In-memory store for pairing codes with expiration.
pub struct PairingStore {
    entries: RwLock<HashMap<String, PairingEntry>>,
}

impl Default for PairingStore {
    fn default() -> Self {
        Self::new()
    }
}

impl PairingStore {
    pub fn new() -> Self {
        Self {
            entries: RwLock::new(HashMap::new()),
        }
    }

    /// Generate a 6-digit pairing code for a client.
    pub async fn generate(&self, client_name: &str) -> String {
        let code: String = {
            let mut rng = rand::thread_rng();
            (0..6).map(|_| rng.gen_range(0..10).to_string()).collect()
        };

        let entry = PairingEntry {
            client_name: client_name.to_string(),
            created_at: Utc::now(),
        };

        self.entries.write().await.insert(code.clone(), entry);
        self.cleanup().await;
        code
    }

    /// Verify a pairing code. Returns the client name if valid.
    /// Consumes the code (one-time use).
    pub async fn verify(&self, code: &str) -> Option<String> {
        let mut entries = self.entries.write().await;
        if let Some(entry) = entries.remove(code) {
            // Check expiration (5 minutes)
            let age = Utc::now() - entry.created_at;
            if age.num_seconds() <= 300 {
                return Some(entry.client_name);
            }
        }
        None
    }

    /// Remove expired entries.
    async fn cleanup(&self) {
        let now = Utc::now();
        let mut entries = self.entries.write().await;
        entries.retain(|_, entry| {
            let age = now - entry.created_at;
            age.num_seconds() <= 300
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_pairing_flow() {
        let store = PairingStore::new();

        let code = store.generate("test-client").await;
        assert_eq!(code.len(), 6);

        // Verify succeeds
        let result = store.verify(&code).await;
        assert_eq!(result, Some("test-client".to_string()));

        // Second verify fails (consumed)
        let result = store.verify(&code).await;
        assert!(result.is_none());
    }

    #[tokio::test]
    async fn test_invalid_code() {
        let store = PairingStore::new();
        let result = store.verify("999999").await;
        assert!(result.is_none());
    }
}
