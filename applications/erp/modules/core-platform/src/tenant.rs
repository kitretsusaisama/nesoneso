use eghil_framework::{AppError, PrincipalId, TenantId};
use sqlx::PgPool;
use uuid::Uuid;

fn pg(e: impl std::fmt::Display) -> AppError {
    AppError::persistence(format!("erp tenant: {e}"))
}

pub fn principal_id_for_user(user_id: i64) -> PrincipalId {
    PrincipalId::from_uuid(Uuid::new_v5(
        &Uuid::NAMESPACE_URL,
        format!("eghil-erp:user:{user_id}").as_bytes(),
    ))
}

pub async fn ensure_company_tenant(pool: &PgPool, company_id: i64) -> Result<TenantId, AppError> {
    let deterministic = Uuid::new_v5(
        &Uuid::NAMESPACE_URL,
        format!("eghil-erp:company:{company_id}").as_bytes(),
    );
    sqlx::query(
        "INSERT INTO erp_company_tenants (company_id, tenant_id) VALUES ($1, $2) \
         ON CONFLICT (company_id) DO NOTHING",
    )
    .bind(company_id)
    .bind(deterministic)
    .execute(pool)
    .await
    .map_err(pg)?;
    let stored: Uuid =
        sqlx::query_scalar("SELECT tenant_id FROM erp_company_tenants WHERE company_id = $1")
            .bind(company_id)
            .fetch_one(pool)
            .await
            .map_err(pg)?;
    Ok(TenantId::from_uuid(stored))
}
