//! Counter module: increment, decrement, get with storage and notifications.
//!
//! Phase 5 complex module: exercises the ADR 0020 seam more thoroughly than
//! the echo module. Uses HostModelStore for persistence, record_notification
//! for change notifications, and record_write for mutation records.

use std::sync::Arc;

use eghil_context::ExecutionContext;
use eghil_execution::{BoxFuture, ExecutionPlan, ExecutionUnit, MutationRecord, OperationHandler};
use eghil_foundation::{AppError, ExecutionProfileKind, OperationId, TenantId};
use eghil_models::{
    FieldDef, FieldFilter, FieldType, FilterOp, ListOpts, ModelDef, ModelStore, Record,
};
use eghil_module_sdk::{self, HostModelStore};
use serde_json::{json, Value};
use uuid::Uuid;

pub const OP_GET: &str = "counter.get";
pub const OP_INCREMENT: &str = "counter.increment";
pub const OP_DECREMENT: &str = "counter.decrement";
pub const OP_RESET: &str = "counter.reset";

pub const EVENT_CHANGED: &str = "counter.changed";

/// Model name for the counter store.
pub const COUNTER_MODEL: &str = "Counter";

/// Build the counter model definition.
pub fn counter_model() -> ModelDef {
    ModelDef::new(COUNTER_MODEL, "counters")
        .tenant_scoped()
        .field(FieldDef::new("id", FieldType::Uuid).required())
        .field(FieldDef::new("tenant_id", FieldType::Uuid).required())
        .field(FieldDef::new("key", FieldType::Text).required())
        .field(FieldDef::new("value", FieldType::Int64).required())
}

/// Helper: extract a text field from input.
fn text_field(input: &Value, key: &str) -> String {
    input
        .get(key)
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string()
}

/// Helper: extract an i64 field from input.
fn int_field(input: &Value, key: &str) -> i64 {
    input.get(key).and_then(|v| v.as_i64()).unwrap_or(1)
}

/// Helper: require tenant from context.
fn require_tenant(ctx: &ExecutionContext) -> Result<TenantId, AppError> {
    ctx.tenant
        .as_ref()
        .map(|t| t.id)
        .ok_or_else(|| AppError::denied("tenant required"))
}

/// Find the tenant-scoped counter row for `key`, if it exists.
fn find_counter(
    store: &HostModelStore,
    tenant: TenantId,
    key: &str,
) -> Result<Option<Record>, AppError> {
    let filters = vec![FieldFilter::Cmp {
        field: "key".into(),
        op: FilterOp::Eq,
        value: serde_json::json!(key),
    }];
    let page = store.list(
        &counter_model(),
        Some(tenant),
        &filters,
        &ListOpts::default(),
    )?;
    Ok(page.items.into_iter().next())
}

/// Parse the row's `id` field, refusing a malformed stored row instead of
/// silently addressing `Uuid::nil()`.
fn row_id(row: &Record) -> Result<Uuid, AppError> {
    row.get("id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::internal("counter row is missing its id"))?
        .parse::<Uuid>()
        .map_err(|_| AppError::internal("counter row id is not a uuid"))
}

fn new_counter_record(id: Uuid, tenant: TenantId, key: &str, value: i64) -> Record {
    let mut record = Record::new();
    record.insert("id".into(), serde_json::json!(id.to_string()));
    record.insert(
        "tenant_id".into(),
        serde_json::json!(tenant.as_uuid().to_string()),
    );
    record.insert("key".into(), serde_json::json!(key));
    record.insert("value".into(), serde_json::json!(value));
    record
}

/// Update the counter value in place. A missing row is an error, not a silent
/// drop: the row was just discovered, so `None` means a concurrent removal or
/// a cross-tenant write.
fn update_counter_value(
    store: &HostModelStore,
    tenant: TenantId,
    id: Uuid,
    value: i64,
) -> Result<Record, AppError> {
    let mut changes = Record::new();
    changes.insert("value".into(), serde_json::json!(value));
    store
        .update(&counter_model(), id, Some(tenant), &changes)?
        .ok_or_else(|| AppError::not_found("counter not found"))
}

/// Declare the change notification and treat a host refusal as a handler
/// failure rather than a silent drop.
fn notify_changed(key: &str, old_value: Value, new_value: i64) -> Result<(), AppError> {
    if !eghil_module_sdk::record_notification(&json!({
        "event": EVENT_CHANGED,
        "payload": {
            "key": key,
            "old_value": old_value,
            "new_value": new_value,
        },
    })) {
        return Err(AppError::internal(
            "the host refused the counter.changed notification this update produced",
        ));
    }
    Ok(())
}

/// Get handler: read the current counter value.
pub struct GetHandler {
    plan: ExecutionPlan,
    store: Arc<HostModelStore>,
}

impl GetHandler {
    pub fn new(store: Arc<HostModelStore>) -> Self {
        let mut plan =
            ExecutionPlan::new(OperationId::from_static(OP_GET), ExecutionProfileKind::Read)
                .with_capability(OP_GET);
        plan.authorization.required = false;
        Self { plan, store }
    }
}

impl OperationHandler for GetHandler {
    fn plan(&self) -> &ExecutionPlan {
        &self.plan
    }

    fn handle(
        &self,
        ctx: Arc<ExecutionContext>,
        input: Value,
        _unit: &mut dyn ExecutionUnit,
    ) -> BoxFuture<'static, Result<Value, AppError>> {
        let outcome = (|| -> Result<Value, AppError> {
            let tenant = require_tenant(&ctx)?;
            let key = text_field(&input, "key");
            if key.is_empty() {
                return Err(AppError::validation("key is required"));
            }
            let value = find_counter(self.store.as_ref(), tenant, &key)?
                .and_then(|row| row.get("value").and_then(|v| v.as_i64()))
                .unwrap_or(0);
            Ok(json!({ "key": key, "value": value }))
        })();
        Box::pin(async move { outcome })
    }
}

/// Increment handler: add to the counter value.
pub struct IncrementHandler {
    plan: ExecutionPlan,
    store: Arc<HostModelStore>,
}

impl IncrementHandler {
    pub fn new(store: Arc<HostModelStore>) -> Self {
        let plan = ExecutionPlan::new(
            OperationId::from_static(OP_INCREMENT),
            ExecutionProfileKind::Command,
        )
        .with_capability(OP_INCREMENT);
        Self { plan, store }
    }
}

impl OperationHandler for IncrementHandler {
    fn plan(&self) -> &ExecutionPlan {
        &self.plan
    }

    fn handle(
        &self,
        ctx: Arc<ExecutionContext>,
        input: Value,
        unit: &mut dyn ExecutionUnit,
    ) -> BoxFuture<'static, Result<Value, AppError>> {
        let outcome = (|| -> Result<Value, AppError> {
            let tenant = require_tenant(&ctx)?;
            let key = text_field(&input, "key");
            if key.is_empty() {
                return Err(AppError::validation("key is required"));
            }
            let amount = int_field(&input, "amount");
            let existing = find_counter(self.store.as_ref(), tenant, &key)?;
            let (id, current, new_value) = match existing {
                Some(row) => {
                    let id = row_id(&row)?;
                    let current = row.get("value").and_then(|v| v.as_i64()).unwrap_or(0);
                    let new_value = current + amount;
                    update_counter_value(self.store.as_ref(), tenant, id, new_value)?;
                    (id, current, new_value)
                }
                None => {
                    let id = Uuid::now_v7();
                    self.store.insert(
                        &counter_model(),
                        &new_counter_record(id, tenant, &key, amount),
                    )?;
                    (id, 0, amount)
                }
            };

            unit.record_mutation(MutationRecord {
                resource_type: "counter".into(),
                resource_id: Some(id),
                resource_version: 1,
                before: Some(json!({ "value": current })),
                after: json!({ "value": new_value }),
                stream: None,
            });
            notify_changed(&key, json!(current), new_value)?;

            Ok(json!({ "key": key, "value": new_value }))
        })();
        Box::pin(async move { outcome })
    }
}

/// Decrement handler.
pub struct DecrementHandler {
    plan: ExecutionPlan,
    store: Arc<HostModelStore>,
}

impl DecrementHandler {
    pub fn new(store: Arc<HostModelStore>) -> Self {
        let plan = ExecutionPlan::new(
            OperationId::from_static(OP_DECREMENT),
            ExecutionProfileKind::Command,
        )
        .with_capability(OP_DECREMENT);
        Self { plan, store }
    }
}

impl OperationHandler for DecrementHandler {
    fn plan(&self) -> &ExecutionPlan {
        &self.plan
    }

    fn handle(
        &self,
        ctx: Arc<ExecutionContext>,
        input: Value,
        unit: &mut dyn ExecutionUnit,
    ) -> BoxFuture<'static, Result<Value, AppError>> {
        let outcome = (|| -> Result<Value, AppError> {
            let tenant = require_tenant(&ctx)?;
            let key = text_field(&input, "key");
            if key.is_empty() {
                return Err(AppError::validation("key is required"));
            }
            let amount = int_field(&input, "amount");
            let row = find_counter(self.store.as_ref(), tenant, &key)?
                .ok_or_else(|| AppError::not_found("counter not found"))?;
            let id = row_id(&row)?;
            let current = row.get("value").and_then(|v| v.as_i64()).unwrap_or(0);
            let new_value = current - amount;
            update_counter_value(self.store.as_ref(), tenant, id, new_value)?;

            unit.record_mutation(MutationRecord {
                resource_type: "counter".into(),
                resource_id: Some(id),
                resource_version: 1,
                before: Some(json!({ "value": current })),
                after: json!({ "value": new_value }),
                stream: None,
            });
            notify_changed(&key, json!(current), new_value)?;

            Ok(json!({ "key": key, "value": new_value }))
        })();
        Box::pin(async move { outcome })
    }
}

/// Reset handler: reset counter to 0.
pub struct ResetHandler {
    plan: ExecutionPlan,
    store: Arc<HostModelStore>,
}

impl ResetHandler {
    pub fn new(store: Arc<HostModelStore>) -> Self {
        let plan = ExecutionPlan::new(
            OperationId::from_static(OP_RESET),
            ExecutionProfileKind::Command,
        )
        .with_capability(OP_RESET);
        Self { plan, store }
    }
}

impl OperationHandler for ResetHandler {
    fn plan(&self) -> &ExecutionPlan {
        &self.plan
    }

    fn handle(
        &self,
        ctx: Arc<ExecutionContext>,
        input: Value,
        unit: &mut dyn ExecutionUnit,
    ) -> BoxFuture<'static, Result<Value, AppError>> {
        let outcome = (|| -> Result<Value, AppError> {
            let tenant = require_tenant(&ctx)?;
            let key = text_field(&input, "key");
            if key.is_empty() {
                return Err(AppError::validation("key is required"));
            }

            match find_counter(self.store.as_ref(), tenant, &key)? {
                Some(row) => {
                    let id = row_id(&row)?;
                    let current = row.get("value").and_then(|v| v.as_i64()).unwrap_or(0);
                    update_counter_value(self.store.as_ref(), tenant, id, 0)?;
                    unit.record_mutation(MutationRecord {
                        resource_type: "counter".into(),
                        resource_id: Some(id),
                        resource_version: 1,
                        before: Some(json!({ "value": current })),
                        after: json!({ "value": 0 }),
                        stream: None,
                    });
                    notify_changed(&key, json!(current), 0)?;
                }
                None => {
                    let id = Uuid::now_v7();
                    self.store.insert(
                        &counter_model(),
                        &new_counter_record(id, tenant, &key, 0),
                    )?;
                    unit.record_mutation(MutationRecord {
                        resource_type: "counter".into(),
                        resource_id: Some(id),
                        resource_version: 1,
                        before: None,
                        after: json!({ "value": 0 }),
                        stream: None,
                    });
                    notify_changed(&key, Value::Null, 0)?;
                }
            }

            Ok(json!({ "key": key, "value": 0 }))
        })();
        Box::pin(async move { outcome })
    }
}

/// All operation handlers of this module.
fn build_handlers() -> Vec<Arc<dyn OperationHandler>> {
    let store = Arc::new(HostModelStore::new());
    vec![
        Arc::new(GetHandler::new(store.clone())),
        Arc::new(IncrementHandler::new(store.clone())),
        Arc::new(DecrementHandler::new(store.clone())),
        Arc::new(ResetHandler::new(store)),
    ]
}

/// The manifest this guest declares.
const MANIFEST_JSON: &str = r#"{"module":{"name":"counter","version":"0.1.0","maturity":"L0","plane":"tenant","description":"Counter module: increment, decrement, get with storage and notifications","api":1},"capabilities":{"decrement":{"profile":"COMMAND","delta":"required","audit":"required","idempotency":"required","inputs":["key","amount"]},"get":{"profile":"READ","delta":"required","audit":"required","idempotency":"required","inputs":["key"]},"increment":{"profile":"COMMAND","delta":"required","audit":"required","idempotency":"required","inputs":["key","amount"]},"reset":{"profile":"COMMAND","delta":"required","audit":"required","idempotency":"required","inputs":["key"]}},"dependencies":{"contracts":[]},"routes":[{"method":"GET","path":"/api/v1/counter","operation":"get","capability":"get","name":"get","public":true},{"method":"POST","path":"/api/v1/counter/increment","operation":"increment","capability":"increment","name":"increment"},{"method":"POST","path":"/api/v1/counter/decrement","operation":"decrement","capability":"decrement","name":"decrement"},{"method":"POST","path":"/api/v1/counter/reset","operation":"reset","capability":"reset","name":"reset"}],"events":[{"name":"counter.changed","stream":"data"}],"workflows":[],"validation":[],"route_groups":[],"console_commands":[],"channels":[],"url":{"defaults":{}},"config":null,"budget":{"max_memory_mb":null,"max_fuel":null,"max_concurrency":null,"execution_timeout_ms":null},"envelope_context":true}"#;

eghil_module_sdk::guest_entry! {
    manifest: MANIFEST_JSON,
    handlers: build_handlers
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_handler_plan() {
        let h = GetHandler::new(Arc::new(HostModelStore::new()));
        assert_eq!(h.plan.operation.as_str(), "counter.get");
        assert_eq!(h.plan.authorization.capability.as_deref(), Some(OP_GET));
        assert!(
            !h.plan.authorization.required,
            "the public get route stays relaxed"
        );
    }

    #[test]
    fn increment_handler_plan() {
        let h = IncrementHandler::new(Arc::new(HostModelStore::new()));
        assert_eq!(h.plan.operation.as_str(), "counter.increment");
        assert_eq!(
            h.plan.authorization.capability.as_deref(),
            Some(OP_INCREMENT)
        );
        assert!(
            h.plan.authorization.required,
            "non-public commands must require authorization"
        );
    }

    #[test]
    fn decrement_handler_plan() {
        let h = DecrementHandler::new(Arc::new(HostModelStore::new()));
        assert_eq!(h.plan.operation.as_str(), "counter.decrement");
        assert_eq!(
            h.plan.authorization.capability.as_deref(),
            Some(OP_DECREMENT)
        );
        assert!(
            h.plan.authorization.required,
            "non-public commands must require authorization"
        );
    }

    #[test]
    fn reset_handler_plan() {
        let h = ResetHandler::new(Arc::new(HostModelStore::new()));
        assert_eq!(h.plan.operation.as_str(), "counter.reset");
        assert_eq!(h.plan.authorization.capability.as_deref(), Some(OP_RESET));
        assert!(
            h.plan.authorization.required,
            "non-public commands must require authorization"
        );
    }

    #[test]
    fn build_handlers_returns_four() {
        let handlers = build_handlers();
        assert_eq!(handlers.len(), 4);
    }

    #[test]
    fn manifest_json_parses() {
        let v: serde_json::Value = serde_json::from_str(MANIFEST_JSON).unwrap();
        assert_eq!(v["module"]["name"], "counter");
        assert_eq!(v["module"]["version"], "0.1.0");
        assert_eq!(v["capabilities"].as_object().unwrap().len(), 4);
        assert_eq!(v["envelope_context"], true);
        assert!(
            v["module"].get("envelope_context").is_none(),
            "envelope_context is top-level host review state, not module header"
        );
    }

    #[test]
    fn declared_manifest_matches_the_sidecar() {
        let sidecar = eghil_registry::ModuleManifest::from_toml(include_str!("../module.toml"))
            .expect("sidecar parses");
        let declared = eghil_registry::ModuleManifest::from_json(MANIFEST_JSON)
            .expect("manifest parses");
        assert_eq!(
            serde_json::to_value(&sidecar).unwrap(),
            serde_json::to_value(&declared).unwrap(),
            "guest manifest drifted from the reviewed sidecar"
        );
    }

    #[test]
    fn counter_model_has_fields() {
        let m = counter_model();
        assert_eq!(m.name, "Counter");
        assert_eq!(m.table, "counters");
    }
}
