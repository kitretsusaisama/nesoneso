use eghil_event::{idempotency_key, OutboxEvent};
use eghil_framework::{AppError, TenantId};
use serde_json::Value;
use sqlx::{Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

pub async fn enqueue_outbox(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: TenantId,
    event: &str,
    topic: &str,
    payload: Value,
) -> Result<OutboxEvent, AppError> {
    let key = idempotency_key(event, Some(tenant_id), &payload);
    let row = OutboxEvent {
        id: Uuid::now_v7(),
        event: event.to_string(),
        topic: topic.to_string(),
        tenant_id: Some(tenant_id),
        payload,
        idempotency_key: key,
        published: false,
        created_at: OffsetDateTime::now_utc(),
    };
    sqlx::query(
        "INSERT INTO erp_outbox (id, event, topic, tenant_id, payload, idempotency_key, published, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, false, $7)",
    )
    .bind(row.id)
    .bind(&row.event)
    .bind(&row.topic)
    .bind(*tenant_id.as_uuid())
    .bind(&row.payload)
    .bind(&row.idempotency_key.0)
    .bind(row.created_at)
    .execute(&mut **tx)
    .await
    .map_err(|e| AppError::persistence(format!("outbox insert: {e}")))?;
    Ok(row)
}
