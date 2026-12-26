//! Streaming CDC Ingestion, Watermarking, and Incremental Materialization (P17.13).

use kernel::data::{DataError, DataValue, DatasetId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Change Data Capture (CDC) event operation kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CdcOperation {
    Insert,
    Update,
    Delete,
}

/// A single CDC event emitted by a data source.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CdcEvent {
    pub sequence_id: u64,
    pub dataset_id: DatasetId,
    pub op: CdcOperation,
    pub primary_key: String,
    pub payload: BTreeMap<String, DataValue>,
    pub timestamp_epoch_s: u64,
}

/// Incremental materializer ensuring deduplication and per-dataset watermarked projections.
pub struct IncrementalMaterializer {
    high_watermarks: HashMap<DatasetId, u64>,
    materialized_views: HashMap<DatasetId, HashMap<String, BTreeMap<String, DataValue>>>,
    seen_sequences: HashMap<DatasetId, HashSet<u64>>,
    key_sequences: HashMap<DatasetId, HashMap<String, u64>>,
}

impl IncrementalMaterializer {
    pub fn new() -> Self {
        Self {
            high_watermarks: HashMap::new(),
            materialized_views: HashMap::new(),
            seen_sequences: HashMap::new(),
            key_sequences: HashMap::new(),
        }
    }

    /// Process a stream of CDC events idempotently.
    ///
    /// Sequence numbers and materialized views are isolated per dataset so a
    /// high sequence on one dataset can never suppress events from another.
    /// Exact duplicate sequences are skipped, and out-of-order events for a
    /// different primary key are still applied; an older event for a key whose
    /// newer state was already materialized is skipped rather than reverting it.
    pub fn process_event(&mut self, event: CdcEvent) -> Result<(), DataError> {
        {
            let seen = self
                .seen_sequences
                .entry(event.dataset_id.clone())
                .or_default();
            if !seen.insert(event.sequence_id) {
                // Already processed duplicate event -> idempotent skip
                return Ok(());
            }
        }

        let stale_for_key = {
            let key_sequences = self
                .key_sequences
                .entry(event.dataset_id.clone())
                .or_default();
            key_sequences
                .get(&event.primary_key)
                .map(|seen_seq| *seen_seq > event.sequence_id)
                .unwrap_or(false)
        };

        if stale_for_key {
            // A newer state for this key has already been materialized; do not
            // let an out-of-order older event overwrite or resurrect it.
            return Ok(());
        }

        {
            let view = self
                .materialized_views
                .entry(event.dataset_id.clone())
                .or_default();
            match event.op {
                CdcOperation::Insert | CdcOperation::Update => {
                    view.insert(event.primary_key.clone(), event.payload);
                }
                CdcOperation::Delete => {
                    view.remove(&event.primary_key);
                }
            }
        }

        self.key_sequences
            .entry(event.dataset_id.clone())
            .or_default()
            .insert(event.primary_key, event.sequence_id);

        let watermark = self.high_watermarks.entry(event.dataset_id).or_insert(0);
        if event.sequence_id > *watermark {
            *watermark = event.sequence_id;
        }
        Ok(())
    }

    /// Highest sequence observed across all datasets.
    pub fn high_watermark(&self) -> u64 {
        self.high_watermarks.values().copied().max().unwrap_or(0)
    }

    /// Highest sequence observed for one dataset.
    pub fn high_watermark_for(&self, dataset_id: &DatasetId) -> u64 {
        self.high_watermarks.get(dataset_id).copied().unwrap_or(0)
    }

    /// Looks up a record by key across datasets (legacy single-dataset accessor).
    pub fn get_record(&self, key: &str) -> Option<&BTreeMap<String, DataValue>> {
        let mut dataset_ids: Vec<&DatasetId> = self.materialized_views.keys().collect();
        dataset_ids.sort();
        dataset_ids
            .into_iter()
            .find_map(|dataset_id| self.get_record_for(dataset_id, key))
    }

    /// Looks up a record by dataset and primary key.
    pub fn get_record_for(
        &self,
        dataset_id: &DatasetId,
        key: &str,
    ) -> Option<&BTreeMap<String, DataValue>> {
        self.materialized_views
            .get(dataset_id)
            .and_then(|view| view.get(key))
    }

    /// Total materialized rows across all datasets.
    pub fn row_count(&self) -> usize {
        self.materialized_views.values().map(HashMap::len).sum()
    }

    /// Materialized row count for one dataset.
    pub fn row_count_for(&self, dataset_id: &DatasetId) -> usize {
        self.materialized_views
            .get(dataset_id)
            .map(HashMap::len)
            .unwrap_or(0)
    }
}

impl Default for IncrementalMaterializer {
    fn default() -> Self {
        Self::new()
    }
}
