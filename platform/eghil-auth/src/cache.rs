//! Multi-level cache for auth hot paths (tenant settings, policy lookups).
//!
//! L1 is a bounded in-process TTL map; L2 is any pluggable backend (for
//! example the host's Redis adapter) implementing [`CacheBackend`]. L1 hits
//! never touch L2; L2 hits repopulate L1 with a bounded TTL.

use std::collections::HashMap;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use eghil_foundation::AppError;

pub trait CacheBackend: Send + Sync {
    fn get(&self, key: &str) -> Result<Option<String>, AppError>;
    fn set(&self, key: &str, value: &str, ttl: Duration) -> Result<(), AppError>;
    fn delete(&self, key: &str) -> Result<(), AppError>;
}

#[derive(Debug, Clone)]
struct Entry {
    value: String,
    expires_at: Instant,
}

#[derive(Debug, Default)]
struct Stats {
    hits: u64,
    misses: u64,
    l2_hits: u64,
    evictions: u64,
    sets: u64,
    deletes: u64,
}

#[derive(Clone)]
pub struct AuthCache {
    l1: Arc<RwLock<HashMap<String, Entry>>>,
    l2: Option<Arc<dyn CacheBackend>>,
    max_entries: usize,
    l1_ttl_cap: Duration,
    stats: Arc<RwLock<Stats>>,
}

impl std::fmt::Debug for AuthCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AuthCache")
            .field("max_entries", &self.max_entries)
            .field("has_l2", &self.l2.is_some())
            .finish()
    }
}

impl Default for AuthCache {
    fn default() -> Self {
        Self::new(None)
    }
}

impl AuthCache {
    pub fn new(l2: Option<Arc<dyn CacheBackend>>) -> Self {
        Self {
            l1: Arc::new(RwLock::new(HashMap::new())),
            l2,
            max_entries: 4096,
            l1_ttl_cap: Duration::from_secs(60),
            stats: Arc::new(RwLock::new(Stats::default())),
        }
    }

    pub fn with_max_entries(mut self, max_entries: usize) -> Self {
        self.max_entries = max_entries.clamp(16, 65_536);
        self
    }

    pub fn get(&self, key: &str) -> Option<String> {
        if key.is_empty() || key.len() > 512 {
            return None;
        }
        let now = Instant::now();
        {
            let map = self.l1.read().unwrap();
            if let Some(entry) = map.get(key) {
                if entry.expires_at > now {
                    self.stats.write().unwrap().hits += 1;
                    return Some(entry.value.clone());
                }
            }
        }
        self.l1.write().unwrap().remove(key);
        if let Some(backend) = &self.l2 {
            if let Ok(Some(value)) = backend.get(key) {
                self.stats.write().unwrap().l2_hits += 1;
                self.insert_l1(key, value.clone(), self.l1_ttl_cap);
                return Some(value);
            }
        }
        self.stats.write().unwrap().misses += 1;
        None
    }

    pub fn set(&self, key: &str, value: &str, ttl: Duration) {
        if key.is_empty() || key.len() > 512 || ttl.is_zero() {
            return;
        }
        if let Some(backend) = &self.l2 {
            let _ = backend.set(key, value, ttl);
        }
        self.insert_l1(key, value.to_string(), ttl);
    }

    fn insert_l1(&self, key: &str, value: String, ttl: Duration) {
        let now = Instant::now();
        let ttl = ttl.min(self.l1_ttl_cap);
        let mut map = self.l1.write().unwrap();
        if map.len() >= self.max_entries && !map.contains_key(key) {
            // Evict expired entries first, then the earliest-expiring live entry.
            map.retain(|_, entry| entry.expires_at > now);
            if map.len() >= self.max_entries {
                if let Some(oldest) = map
                    .iter()
                    .min_by_key(|(_, entry)| entry.expires_at)
                    .map(|(key, _)| key.clone())
                {
                    map.remove(&oldest);
                    self.stats.write().unwrap().evictions += 1;
                }
            }
        }
        map.insert(
            key.to_string(),
            Entry {
                value,
                expires_at: now + ttl,
            },
        );
        self.stats.write().unwrap().sets += 1;
    }

    pub fn delete(&self, key: &str) {
        self.invalidate_l1(key);
        if let Some(backend) = &self.l2 {
            let _ = backend.delete(key);
        }
        self.stats.write().unwrap().deletes += 1;
    }

    /// Remove only the local L1 copy (used after a peer invalidation event).
    pub fn invalidate_l1(&self, key: &str) {
        self.l1.write().unwrap().remove(key);
    }

    pub fn clear(&self) {
        self.l1.write().unwrap().clear();
    }

    pub fn snapshot(&self) -> serde_json::Value {
        let now = Instant::now();
        let live = self
            .l1
            .read()
            .unwrap()
            .values()
            .filter(|entry| entry.expires_at > now)
            .count();
        let stats = self.stats.read().unwrap();
        serde_json::json!({
            "enabled": true,
            "l1_entries": live,
            "max_entries": self.max_entries,
            "l2_enabled": self.l2.is_some(),
            "l1_ttl_cap_seconds": self.l1_ttl_cap.as_secs(),
            "hits": stats.hits,
            "misses": stats.misses,
            "l2_hits": stats.l2_hits,
            "evictions": stats.evictions,
            "sets": stats.sets,
            "deletes": stats.deletes,
        })
    }
}

/// Explainable cache statistics counter exposed for diagnostics.
pub fn cache_hit_ratio(hits: u64, misses: u64) -> f64 {
    if hits + misses == 0 {
        0.0
    } else {
        hits as f64 / (hits + misses) as f64
    }
}

#[allow(dead_code)]
static CACHE_COUNTER: AtomicU64 = AtomicU64::new(0);

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap as StdHashMap;
    use std::sync::Mutex;

    #[derive(Default)]
    struct FakeL2 {
        map: Mutex<StdHashMap<String, String>>,
    }

    impl CacheBackend for FakeL2 {
        fn get(&self, key: &str) -> Result<Option<String>, AppError> {
            Ok(self.map.lock().unwrap().get(key).cloned())
        }
        fn set(&self, key: &str, value: &str, _ttl: Duration) -> Result<(), AppError> {
            self.map
                .lock()
                .unwrap()
                .insert(key.to_string(), value.to_string());
            Ok(())
        }
        fn delete(&self, key: &str) -> Result<(), AppError> {
            self.map.lock().unwrap().remove(key);
            Ok(())
        }
    }

    #[test]
    fn l1_hit_and_l2_promotion_and_invalidation() {
        let l2 = Arc::new(FakeL2::default());
        l2.set("k", "from-l2", Duration::from_secs(60)).unwrap();
        let cache = AuthCache::new(Some(l2.clone()));
        assert_eq!(cache.get("k").as_deref(), Some("from-l2"));
        let stats = cache.snapshot();
        assert_eq!(stats["l2_hits"], 1);
        assert_eq!(stats["l1_entries"], 1);
        // Second lookup is served from L1.
        assert_eq!(cache.get("k").as_deref(), Some("from-l2"));
        assert_eq!(cache.snapshot()["hits"], 1);
        cache.delete("k");
        assert!(cache.get("k").is_none());
        assert!(cache.get("k").is_none());
    }

    #[test]
    fn bounded_eviction_keeps_entry_count_bounded() {
        let cache = AuthCache::new(None).with_max_entries(16);
        for i in 0..64 {
            cache.set(&format!("k{i}"), "v", Duration::from_secs(60));
        }
        assert!(cache.snapshot()["l1_entries"].as_u64().unwrap() <= 16);
        assert!(cache.snapshot()["evictions"].as_u64().unwrap() >= 1);
    }
}
