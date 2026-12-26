//! Tests for Streaming CDC Ingestion and Materialization (P17.13).

use kernel::data::{DataValue, DatasetId};
use platform_services::data::{CdcEvent, CdcOperation, IncrementalMaterializer};
use std::collections::BTreeMap;

#[test]
fn test_incremental_materialization_and_deduplication() {
    let mut materializer = IncrementalMaterializer::new();
    let dataset = DatasetId::new("cdc.users").unwrap();

    let mut payload = BTreeMap::new();
    payload.insert(
        "username".to_string(),
        DataValue::String("alice".to_string()),
    );

    let e1 = CdcEvent {
        sequence_id: 1,
        dataset_id: dataset.clone(),
        op: CdcOperation::Insert,
        primary_key: "user-1".to_string(),
        payload: payload.clone(),
        timestamp_epoch_s: 100,
    };

    assert!(materializer.process_event(e1).is_ok());
    assert_eq!(materializer.high_watermark(), 1);
    assert_eq!(materializer.row_count(), 1);

    // Replay of obsolete/duplicate sequence 1 must be skipped idempotently
    let mut duplicate = payload.clone();
    duplicate.insert(
        "username".to_string(),
        DataValue::String("stale_alice".to_string()),
    );
    let e1_dup = CdcEvent {
        sequence_id: 1,
        dataset_id: dataset.clone(),
        op: CdcOperation::Update,
        primary_key: "user-1".to_string(),
        payload: duplicate,
        timestamp_epoch_s: 90,
    };
    assert!(materializer.process_event(e1_dup).is_ok());
    assert_eq!(
        materializer.get_record("user-1").unwrap().get("username"),
        Some(&DataValue::String("alice".to_string()))
    );

    // Sequence 2: Update username
    let mut updated = payload.clone();
    updated.insert(
        "username".to_string(),
        DataValue::String("alice_v2".to_string()),
    );
    let e2 = CdcEvent {
        sequence_id: 2,
        dataset_id: dataset.clone(),
        op: CdcOperation::Update,
        primary_key: "user-1".to_string(),
        payload: updated,
        timestamp_epoch_s: 110,
    };
    assert!(materializer.process_event(e2).is_ok());
    assert_eq!(materializer.high_watermark(), 2);
    assert_eq!(
        materializer.get_record("user-1").unwrap().get("username"),
        Some(&DataValue::String("alice_v2".to_string()))
    );

    // Sequence 3: Delete
    let e3 = CdcEvent {
        sequence_id: 3,
        dataset_id: dataset,
        op: CdcOperation::Delete,
        primary_key: "user-1".to_string(),
        payload: BTreeMap::new(),
        timestamp_epoch_s: 120,
    };
    assert!(materializer.process_event(e3).is_ok());
    assert_eq!(materializer.row_count(), 0);
}

#[test]
fn test_per_dataset_watermarks_and_out_of_order_events() {
    let mut materializer = IncrementalMaterializer::new();
    let dataset_a = DatasetId::new("cdc.users").unwrap();
    let dataset_b = DatasetId::new("cdc.orders").unwrap();

    let mut payload = BTreeMap::new();
    payload.insert("v".to_string(), DataValue::String("a-10".to_string()));
    materializer
        .process_event(CdcEvent {
            sequence_id: 10,
            dataset_id: dataset_a.clone(),
            op: CdcOperation::Insert,
            primary_key: "a-key".to_string(),
            payload,
            timestamp_epoch_s: 100,
        })
        .unwrap();

    // Dataset B with lower sequence must not be dropped due to dataset A's watermark.
    let mut b_payload = BTreeMap::new();
    b_payload.insert("v".to_string(), DataValue::String("b-1".to_string()));
    materializer
        .process_event(CdcEvent {
            sequence_id: 1,
            dataset_id: dataset_b.clone(),
            op: CdcOperation::Insert,
            primary_key: "b-key".to_string(),
            payload: b_payload,
            timestamp_epoch_s: 101,
        })
        .unwrap();

    assert_eq!(materializer.high_watermark_for(&dataset_a), 10);
    assert_eq!(materializer.high_watermark_for(&dataset_b), 1);
    assert!(materializer.get_record_for(&dataset_b, "b-key").is_some());
    assert!(materializer.get_record_for(&dataset_a, "b-key").is_none());
    assert_eq!(materializer.row_count(), 2);

    // Out-of-order event for a different key in dataset A is still applied.
    let mut late_payload = BTreeMap::new();
    late_payload.insert("v".to_string(), DataValue::String("a-5".to_string()));
    materializer
        .process_event(CdcEvent {
            sequence_id: 5,
            dataset_id: dataset_a.clone(),
            op: CdcOperation::Insert,
            primary_key: "a-other".to_string(),
            payload: late_payload,
            timestamp_epoch_s: 90,
        })
        .unwrap();
    assert!(materializer.get_record_for(&dataset_a, "a-other").is_some());
    assert_eq!(materializer.high_watermark_for(&dataset_a), 10);
    assert_eq!(materializer.row_count(), 3);

    // Out-of-order older update for the same key must not overwrite newer state.
    let mut stale = BTreeMap::new();
    stale.insert("v".to_string(), DataValue::String("stale".to_string()));
    materializer
        .process_event(CdcEvent {
            sequence_id: 7,
            dataset_id: dataset_a.clone(),
            op: CdcOperation::Update,
            primary_key: "a-key".to_string(),
            payload: stale,
            timestamp_epoch_s: 95,
        })
        .unwrap();
    assert_eq!(
        materializer
            .get_record_for(&dataset_a, "a-key")
            .unwrap()
            .get("v"),
        Some(&DataValue::String("a-10".to_string()))
    );
}
