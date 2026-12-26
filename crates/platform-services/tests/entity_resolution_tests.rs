//! Tests for Entity Resolution, Reconciliation, and Conflict Records (P17.8).

use kernel::data::{DataClassification, DataValue, SemanticEntityId};
use platform_services::knowledge::{EntityResolutionEngine, KnowledgeEntity};

#[test]
fn test_entity_resolution_and_conflict_handling() {
    let engine = EntityResolutionEngine::new(0.60);

    let e1 = KnowledgeEntity::new(SemanticEntityId::new("cust-101").unwrap(), "Customer")
        .with_property("email", DataValue::String("alice@example.com".to_string()))
        .with_property("country", DataValue::String("US".to_string()))
        .with_property("status", DataValue::String("ACTIVE".to_string()))
        .with_classification(DataClassification::Internal);

    let e2 = KnowledgeEntity::new(SemanticEntityId::new("cust-102").unwrap(), "Customer")
        .with_property("email", DataValue::String("alice@example.com".to_string()))
        .with_property("country", DataValue::String("US".to_string()))
        .with_property("status", DataValue::String("SUSPENDED".to_string())) // Conflict!
        .with_classification(DataClassification::Internal);

    let score = engine.calculate_match_score(&e1, &e2);
    assert!((score - (2.0 / 3.0)).abs() < 0.01);

    let merge_res = engine
        .reconcile_and_merge(&e1, &e2)
        .expect("reconciliation succeeds");
    assert_eq!(merge_res.conflicts.len(), 1);
    assert_eq!(merge_res.conflicts[0].property_name, "status");
    assert!(merge_res.conflicts[0].requires_manual_review);
    assert_eq!(
        merge_res.merged_entity.classification,
        DataClassification::Internal
    );
    assert!(merge_res.is_reversible);
}

#[test]
fn test_entity_resolution_rejects_cross_tenant_and_incompatible_merges() {
    use kernel::identity::TenantId;

    let engine = EntityResolutionEngine::new(0.0);
    let tenant_a = TenantId::new();
    let tenant_b = TenantId::new();

    let a = KnowledgeEntity::new(SemanticEntityId::new("cust-a").unwrap(), "Customer")
        .with_property("email", DataValue::String("alice@example.com".to_string()))
        .with_classification(DataClassification::Internal)
        .with_tenant(tenant_a);

    let cross_tenant = KnowledgeEntity::new(SemanticEntityId::new("cust-b").unwrap(), "Customer")
        .with_property("email", DataValue::String("alice@example.com".to_string()))
        .with_classification(DataClassification::Internal)
        .with_tenant(tenant_b);
    assert!(engine.reconcile_and_merge(&a, &cross_tenant).is_err());

    let different_type = KnowledgeEntity::new(SemanticEntityId::new("order-a").unwrap(), "Order")
        .with_property("email", DataValue::String("alice@example.com".to_string()))
        .with_classification(DataClassification::Internal)
        .with_tenant(tenant_a);
    assert!(engine.reconcile_and_merge(&a, &different_type).is_err());

    let different_classification =
        KnowledgeEntity::new(SemanticEntityId::new("cust-c").unwrap(), "Customer")
            .with_property("email", DataValue::String("alice@example.com".to_string()))
            .with_classification(DataClassification::Confidential)
            .with_tenant(tenant_a);
    assert!(engine
        .reconcile_and_merge(&a, &different_classification)
        .is_err());
}
