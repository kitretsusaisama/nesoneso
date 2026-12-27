use eghil_framework::{AppError, TenantId};
use serde_json::Value;
use sqlx::{Postgres, Transaction};

#[allow(clippy::too_many_arguments)]
pub async fn record_audit(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: TenantId,
    actor_user_id: i64,
    actor_principal_id: uuid::Uuid,
    action: &str,
    resource_type: &str,
    resource_id: &str,
    metadata: Value,
) -> Result<(), AppError> {
    sqlx::query(
        "INSERT INTO erp_audit_log \
         (tenant_id, actor_principal_id, actor_user_id, action, resource_type, resource_id, metadata) \
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(*tenant_id.as_uuid())
    .bind(actor_principal_id)
    .bind(actor_user_id)
    .bind(action)
    .bind(resource_type)
    .bind(resource_id)
    .bind(metadata)
    .execute(&mut **tx)
    .await
    .map_err(|e| AppError::persistence(format!("audit insert: {e}")))?;
    Ok(())
}
