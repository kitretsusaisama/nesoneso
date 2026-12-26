//! Consumer Inbox and Idempotent Execution Gate (P4.7 / P14.2).
//!
//! Enforces:
//! - Exact-once side-effect execution guarantees via inbox idempotency keys.
//! - Conflicting duplicate detection: rejects deliveries with altered payload for same event ID.
//! - Safe replay detection: duplicates are acknowledged without re-executing side effects.
//! - External side-effect isolation: generates deterministic external idempotency tokens.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock};

use kernel::digest::content::ContentDigest;
use kernel::error::AppError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConsumerOutcome {
    /// Handler executed and state committed for the first time.
    Processed,
    /// Duplicate delivery detected; handler execution skipped.
    SkippedDuplicate,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum InboxError {
    #[error("Conflicting duplicate delivery detected for consumer '{consumer_name}', event '{event_id}': payload digest mismatch (expected {recorded_digest}, got {incoming_digest})")]
    ConflictingDuplicate {
        consumer_name: String,
        event_id: Uuid,
        recorded_digest: String,
        incoming_digest: String,
    },
    #[error("Handler execution failed: {0}")]
    HandlerFailed(String),
    #[error("Invalid durable inbox request: {0}")]
    InvalidRequest(String),
    #[error("Durable inbox persistence failed: {0}")]
    Persistence(String),
    #[error("Out-of-order event for consumer '{consumer_name}' and aggregate '{aggregate_type}/{aggregate_id}': expected sequence {expected_sequence}, received {received_sequence}")]
    SequenceViolation {
        consumer_name: String,
        aggregate_type: String,
        aggregate_id: String,
        expected_sequence: u64,
        received_sequence: u64,
    },
}

/// Durable inbox record tracking execution metadata and payload digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InboxRecord {
    pub consumer_name: String,
    pub event_id: Uuid,
    pub payload_digest: ContentDigest,
    pub processed_at_epoch_ms: u64,
    pub response_payload: Option<serde_json::Value>,
}

#[derive(Default)]
struct DurableInboxState {
    records: HashMap<String, InboxRecord>,
    in_progress: HashMap<String, ContentDigest>,
}

/// Enhanced durable consumer inbox with payload integrity verification.
#[derive(Default, Clone)]
pub struct DurableConsumerInbox {
    state: Arc<RwLock<DurableInboxState>>,
}

impl DurableConsumerInbox {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn deduplication_key(consumer_name: &str, event_id: Uuid) -> String {
        format!("{}:{}", consumer_name, event_id)
    }

    /// Executes consumer handler with idempotent gate protection and payload digest verification.
    /// If identical duplicate arrives: returns `(SkippedDuplicate, cached_response)`.
    /// If duplicate with DIFFERENT payload arrives: returns `Err(InboxError::ConflictingDuplicate)`.
    ///
    /// The key is reserved atomically under the state lock before the handler
    /// runs, preventing concurrent deliveries from executing twice. A failed
    /// handler releases the reservation without recording completion.
    pub async fn execute_verified<F, Fut>(
        &self,
        consumer_name: &str,
        event_id: Uuid,
        payload_bytes: &[u8],
        now_epoch_ms: u64,
        handler: F,
    ) -> Result<(ConsumerOutcome, Option<serde_json::Value>), InboxError>
    where
        F: FnOnce() -> Fut,
        Fut: std::future::Future<Output = Result<Option<serde_json::Value>, String>>,
    {
        let key = Self::deduplication_key(consumer_name, event_id);
        let incoming_digest = ContentDigest::of_bytes(payload_bytes);

        // 1. Atomically check completion or in-flight work, then reserve.
        {
            let mut guard = self.state.write().unwrap();
            if let Some(record) = guard.records.get(&key) {
                if record.payload_digest != incoming_digest {
                    return Err(InboxError::ConflictingDuplicate {
                        consumer_name: consumer_name.to_string(),
                        event_id,
                        recorded_digest: record.payload_digest.to_hex(),
                        incoming_digest: incoming_digest.to_hex(),
                    });
                }
                return Ok((
                    ConsumerOutcome::SkippedDuplicate,
                    record.response_payload.clone(),
                ));
            }
            if let Some(pending_digest) = guard.in_progress.get(&key) {
                if *pending_digest != incoming_digest {
                    return Err(InboxError::ConflictingDuplicate {
                        consumer_name: consumer_name.to_string(),
                        event_id,
                        recorded_digest: pending_digest.to_hex(),
                        incoming_digest: incoming_digest.to_hex(),
                    });
                }
                return Ok((ConsumerOutcome::SkippedDuplicate, None));
            }
            guard
                .in_progress
                .insert(key.clone(), incoming_digest.clone());
        }

        // 2. Execute business handler; release reservation on failure.
        let response = match handler().await {
            Ok(response) => response,
            Err(error) => {
                let mut guard = self.state.write().unwrap();
                guard.in_progress.remove(&key);
                return Err(InboxError::HandlerFailed(error));
            }
        };

        // 3. Atomically commit processed status and cached response.
        {
            let mut guard = self.state.write().unwrap();
            guard.in_progress.remove(&key);
            guard.records.insert(
                key,
                InboxRecord {
                    consumer_name: consumer_name.to_string(),
                    event_id,
                    payload_digest: incoming_digest,
                    processed_at_epoch_ms: now_epoch_ms,
                    response_payload: response.clone(),
                },
            );
        }

        Ok((ConsumerOutcome::Processed, response))
    }

    pub fn is_processed(&self, consumer_name: &str, event_id: Uuid) -> bool {
        let key = Self::deduplication_key(consumer_name, event_id);
        let guard = self.state.read().unwrap();
        guard.records.contains_key(&key)
    }

    pub fn get_record(&self, consumer_name: &str, event_id: Uuid) -> Option<InboxRecord> {
        let key = Self::deduplication_key(consumer_name, event_id);
        let guard = self.state.read().unwrap();
        guard.records.get(&key).cloned()
    }

    pub fn clear(&self) {
        let mut guard = self.state.write().unwrap();
        guard.records.clear();
        guard.in_progress.clear();
    }
}

#[derive(Default)]
struct LegacyInboxState {
    processed: HashSet<String>,
    in_progress: HashSet<String>,
}

/// Thread-safe in-memory consumer inbox tracking processed event IDs per consumer (Legacy compatibility).
#[derive(Default, Clone)]
pub struct ConsumerInbox {
    state: Arc<RwLock<LegacyInboxState>>,
}

impl ConsumerInbox {
    pub fn new() -> Self {
        Self::default()
    }

    /// Formats deterministic deduplication key for (consumer, event_id).
    pub fn deduplication_key(consumer_name: &str, event_id: Uuid) -> String {
        format!("{}:{}", consumer_name, event_id)
    }

    /// Generates external provider idempotency key for third-party operations (Stripe, SendGrid).
    pub fn external_idempotency_token(consumer_name: &str, event_id: Uuid) -> String {
        format!("ext:{}:{}", consumer_name, event_id)
    }

    /// Executes consumer handler with idempotent gate protection.
    /// If event was already processed by this consumer, execution is skipped and returns `SkippedDuplicate`.
    ///
    /// The key is atomically reserved before the handler runs and released on
    /// failure so concurrent deliveries cannot execute twice and retries are
    /// not poisoned.
    pub async fn execute_idempotent<F, Fut>(
        &self,
        consumer_name: &str,
        event_id: Uuid,
        handler: F,
    ) -> Result<ConsumerOutcome, AppError>
    where
        F: FnOnce() -> Fut,
        Fut: std::future::Future<Output = Result<(), AppError>>,
    {
        let key = Self::deduplication_key(consumer_name, event_id);

        // 1. Atomically check completion / in-flight work, then reserve.
        {
            let mut guard = self.state.write().unwrap();
            if guard.processed.contains(&key) || guard.in_progress.contains(&key) {
                return Ok(ConsumerOutcome::SkippedDuplicate);
            }
            guard.in_progress.insert(key.clone());
        }

        // 2. Execute business handler; release reservation on failure.
        if let Err(error) = handler().await {
            let mut guard = self.state.write().unwrap();
            guard.in_progress.remove(&key);
            return Err(error);
        }

        // 3. Commit processed status.
        {
            let mut guard = self.state.write().unwrap();
            guard.in_progress.remove(&key);
            guard.processed.insert(key);
        }

        Ok(ConsumerOutcome::Processed)
    }

    /// Checks if a message was already processed.
    pub fn is_processed(&self, consumer_name: &str, event_id: Uuid) -> bool {
        let key = Self::deduplication_key(consumer_name, event_id);
        let guard = self.state.read().unwrap();
        guard.processed.contains(&key)
    }

    /// Clears processed state for governed replay.
    pub fn clear(&self) {
        let mut guard = self.state.write().unwrap();
        guard.processed.clear();
        guard.in_progress.clear();
    }
}
