//! Deterministic consistent-hash shard router for horizontal auth storage.
//! Matches the source `ShardConfig`/`ShardManager` semantics: weighted virtual
//! nodes on a ring, stable tenant/key mapping, no external dependency.

use eghil_foundation::{AppError, TenantId};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const VIRTUAL_NODES_PER_WEIGHT: usize = 100;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ShardConfig {
    pub shard_id: String,
    pub database_url: String,
    #[serde(default = "default_weight")]
    pub weight: u32,
}

fn default_weight() -> u32 {
    1
}

impl ShardConfig {
    pub fn validate(&self) -> Result<(), AppError> {
        if self.shard_id.trim().is_empty()
            || self.shard_id.len() > 64
            || !self
                .shard_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        {
            return Err(AppError::validation("shard_id is invalid"));
        }
        if self.database_url.trim().is_empty()
            || self.database_url.len() > 2048
            || self.database_url.chars().any(char::is_whitespace)
        {
            return Err(AppError::validation("shard database_url is invalid"));
        }
        if self.weight == 0 || self.weight > 1000 {
            return Err(AppError::validation("shard weight must be 1..=1000"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct ShardManager {
    shards: Vec<ShardConfig>,
    ring: Vec<(u64, usize)>,
}

impl ShardManager {
    pub fn new(shards: Vec<ShardConfig>) -> Result<Self, AppError> {
        if shards.is_empty() || shards.len() > 64 {
            return Err(AppError::validation(
                "shard configuration requires between 1 and 64 shards",
            ));
        }
        let mut seen = std::collections::BTreeSet::new();
        for shard in &shards {
            shard.validate()?;
            if !seen.insert(shard.shard_id.clone()) {
                return Err(AppError::validation("duplicate shard_id"));
            }
        }
        let mut ring = Vec::new();
        for (index, shard) in shards.iter().enumerate() {
            let virtual_nodes = (shard.weight as usize).saturating_mul(VIRTUAL_NODES_PER_WEIGHT);
            for replica in 0..virtual_nodes {
                let key = format!("{}#{}", shard.shard_id, replica);
                ring.push((hash64(key.as_bytes()), index));
            }
        }
        ring.sort_by_key(|(hash, _)| *hash);
        Ok(Self { shards, ring })
    }

    pub fn shards(&self) -> &[ShardConfig] {
        &self.shards
    }

    pub fn shard_count(&self) -> usize {
        self.shards.len()
    }

    pub fn determine_shard_id(&self, key: &str) -> Result<&str, AppError> {
        if key.is_empty() || key.len() > 512 {
            return Err(AppError::validation("shard key is invalid"));
        }
        let hash = hash64(key.as_bytes());
        let position = self
            .ring
            .binary_search_by_key(&hash, |(ring_hash, _)| *ring_hash)
            .unwrap_or_else(|index| index % self.ring.len());
        let (_, shard_index) = self.ring[position];
        Ok(&self.shards[shard_index].shard_id)
    }

    pub fn shard_for_tenant(&self, tenant: TenantId) -> Result<&str, AppError> {
        self.determine_shard_id(&tenant.to_string())
    }

    pub fn shard_config(&self, shard_id: &str) -> Option<&ShardConfig> {
        self.shards.iter().find(|shard| shard.shard_id == shard_id)
    }

    /// Distribution helper used by admin diagnostics/tests.
    pub fn distribution(&self, keys: &[String]) -> std::collections::BTreeMap<String, usize> {
        let mut counts = std::collections::BTreeMap::new();
        for key in keys {
            if let Ok(shard) = self.determine_shard_id(key) {
                *counts.entry(shard.to_string()).or_insert(0) += 1;
            }
        }
        counts
    }

    pub fn status(&self) -> serde_json::Value {
        serde_json::json!({
            "shards": self.shards.iter().map(|shard| serde_json::json!({
                "shard_id": shard.shard_id,
                "weight": shard.weight,
                "virtual_nodes": (shard.weight as usize).saturating_mul(VIRTUAL_NODES_PER_WEIGHT),
            })).collect::<Vec<_>>(),
            "ring_size": self.ring.len(),
            "algorithm": "sha256-consistent-hash",
        })
    }
}

fn hash64(bytes: &[u8]) -> u64 {
    let digest = Sha256::digest(bytes);
    u64::from_be_bytes([
        digest[0], digest[1], digest[2], digest[3], digest[4], digest[5], digest[6], digest[7],
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manager() -> ShardManager {
        ShardManager::new(vec![
            ShardConfig {
                shard_id: "shard-a".into(),
                database_url: "postgres://a/db".into(),
                weight: 1,
            },
            ShardConfig {
                shard_id: "shard-b".into(),
                database_url: "postgres://b/db".into(),
                weight: 2,
            },
        ])
        .unwrap()
    }

    #[test]
    fn deterministic_and_weighted_routing() {
        let manager = manager();
        let keys: Vec<String> = (0..600).map(|i| format!("tenant-{i}")).collect();
        for key in &keys {
            assert_eq!(
                manager.determine_shard_id(key).unwrap(),
                manager.determine_shard_id(key).unwrap()
            );
        }
        let counts = manager.distribution(&keys);
        let a = *counts.get("shard-a").unwrap_or(&0);
        let b = *counts.get("shard-b").unwrap_or(&0);
        assert_eq!(a + b, 600);
        // Weight 2 should receive clearly more keys than weight 1.
        assert!(b > a, "expected weighted shard-b to dominate: a={a} b={b}");
    }

    #[test]
    fn rejects_bad_configuration() {
        assert!(ShardManager::new(vec![]).is_err());
        assert!(ShardManager::new(vec![ShardConfig {
            shard_id: "bad id".into(),
            database_url: "postgres://x".into(),
            weight: 1,
        }])
        .is_err());
        let manager = manager();
        assert!(manager.determine_shard_id("").is_err());
    }
}
