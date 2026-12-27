use std::collections::{BTreeMap, BTreeSet};

use eghil_framework::eghil_foundation::ModuleRevision;
use eghil_framework::eghil_identity::{hash_password, verify_password, CredentialValue};
use eghil_framework::eghil_policy::{AccessSnapshot, PolicyEngine};
use eghil_framework::{AppError, FeatureRevision, PrincipalId, TenantId};
use eghil_tokens::{generate_plaintext, sha256_hex};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::tenant::{ensure_company_tenant, principal_id_for_user};

const LARAVEL_USER_MODEL: &str = "App\\Models\\User";
const TOKEN_TTL_DAYS: i64 = 7;

fn pg(e: impl std::fmt::Display) -> AppError {
    AppError::persistence(format!("erp auth: {e}"))
}

fn unauthenticated() -> AppError {
    AppError::unauthorized("invalid credentials")
}

#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct LaravelUser {
    pub id: i64,
    pub name: String,
    pub email: String,
    #[serde(skip_serializing)]
    pub password: Option<String>,
    #[sqlx(rename = "type")]
    #[serde(rename = "type")]
    pub user_type: String,
    pub created_by: Option<i64>,
    pub is_disable: i32,
    pub is_enable_login: i32,
    pub slug: Option<String>,
    pub avatar: String,
    pub lang: String,
    pub active_plan: i32,
}

#[derive(Debug, Clone)]
pub struct AuthenticatedActor {
    pub user: LaravelUser,
    pub company_id: i64,
    pub tenant_id: TenantId,
    pub principal_id: PrincipalId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PasswordOutcome {
    pub valid: bool,
    pub needs_upgrade: bool,
}

#[allow(clippy::result_large_err)]
pub fn verify_laravel_password(password: &str, encoded: &str) -> Result<PasswordOutcome, AppError> {
    if encoded.starts_with("$2a$") || encoded.starts_with("$2b$") || encoded.starts_with("$2y$") {
        let valid = bcrypt::verify(password, encoded)
            .map_err(|e| AppError::internal(format!("bcrypt verify: {e}")))?;
        return Ok(PasswordOutcome {
            valid,
            needs_upgrade: valid,
        });
    }
    if encoded.starts_with("$argon2") {
        let valid = verify_password(&CredentialValue::new(password), encoded)?;
        return Ok(PasswordOutcome {
            valid,
            needs_upgrade: false,
        });
    }
    Ok(PasswordOutcome {
        valid: false,
        needs_upgrade: false,
    })
}

pub async fn authenticate(
    pool: &PgPool,
    email: &str,
    password: &str,
) -> Result<AuthenticatedActor, AppError> {
    let email = email.trim().to_lowercase();
    if email.is_empty() || password.is_empty() {
        return Err(unauthenticated());
    }
    let user: Option<LaravelUser> = sqlx::query_as(
        "SELECT id, name, email, password, \"type\", created_by, is_disable, is_enable_login, \
                slug, avatar, lang, active_plan \
         FROM users WHERE lower(email) = $1 ORDER BY id ASC LIMIT 1",
    )
    .bind(&email)
    .fetch_optional(pool)
    .await
    .map_err(pg)?;
    let mut user = match user {
        Some(user) if user.is_disable == 0 && user.is_enable_login != 0 => user,
        _ => return Err(unauthenticated()),
    };
    let hash = user.password.clone().ok_or_else(unauthenticated)?;
    let outcome = verify_laravel_password(password, &hash)?;
    if !outcome.valid {
        return Err(unauthenticated());
    }
    if outcome.needs_upgrade {
        let upgraded = hash_password(&CredentialValue::new(password))?;
        sqlx::query("UPDATE users SET password = $1 WHERE id = $2")
            .bind(&upgraded)
            .bind(user.id)
            .execute(pool)
            .await
            .map_err(pg)?;
        user.password = Some(upgraded);
    }
    let company_id = match user.user_type.as_str() {
        "company" | "superadmin" => user.id,
        _ => user.created_by.ok_or_else(unauthenticated)?,
    };
    let tenant_id = ensure_company_tenant(pool, company_id).await?;
    Ok(AuthenticatedActor {
        principal_id: principal_id_for_user(user.id),
        user,
        company_id,
        tenant_id,
    })
}

#[derive(Debug, Clone)]
pub struct IssuedApiToken {
    pub plaintext: String,
    pub expires_at: OffsetDateTime,
}

pub async fn issue_api_token(
    pool: &PgPool,
    actor: &AuthenticatedActor,
) -> Result<IssuedApiToken, AppError> {
    let plaintext = generate_plaintext();
    let token_hash = sha256_hex(&plaintext);
    let expires_at = OffsetDateTime::now_utc() + Duration::days(TOKEN_TTL_DAYS);
    sqlx::query(
        "INSERT INTO erp_auth_tokens (id, user_id, tenant_id, token_hash, expires_at) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(Uuid::now_v7())
    .bind(actor.user.id)
    .bind(*actor.tenant_id.as_uuid())
    .bind(token_hash)
    .bind(expires_at)
    .execute(pool)
    .await
    .map_err(pg)?;
    Ok(IssuedApiToken {
        plaintext,
        expires_at,
    })
}

pub async fn actor_from_bearer(pool: &PgPool, token: &str) -> Result<AuthenticatedActor, AppError> {
    let token = token.trim();
    if token.is_empty() {
        return Err(unauthenticated());
    }
    let token_hash = sha256_hex(token);
    let row: Option<(i64, Uuid)> = sqlx::query_as(
        "SELECT user_id, tenant_id FROM erp_auth_tokens \
         WHERE token_hash = $1 AND revoked_at IS NULL AND expires_at > now()",
    )
    .bind(token_hash)
    .fetch_optional(pool)
    .await
    .map_err(pg)?;
    let (user_id, tenant_uuid) = row.ok_or_else(unauthenticated)?;
    let user: LaravelUser = sqlx::query_as(
        "SELECT id, name, email, password, \"type\", created_by, is_disable, is_enable_login, \
                slug, avatar, lang, active_plan \
         FROM users WHERE id = $1",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await
    .map_err(|_| unauthenticated())?;
    if user.is_disable != 0 || user.is_enable_login == 0 {
        return Err(unauthenticated());
    }
    let company_id = match user.user_type.as_str() {
        "company" | "superadmin" => user.id,
        _ => user.created_by.ok_or_else(unauthenticated)?,
    };
    let tenant_id = ensure_company_tenant(pool, company_id).await?;
    if tenant_id.as_uuid() != &tenant_uuid {
        return Err(unauthenticated());
    }
    Ok(AuthenticatedActor {
        principal_id: principal_id_for_user(user.id),
        user,
        company_id,
        tenant_id,
    })
}

pub async fn revoke_token(pool: &PgPool, token: &str) -> Result<(), AppError> {
    let hash = sha256_hex(token.trim());
    sqlx::query(
        "UPDATE erp_auth_tokens SET revoked_at = now() WHERE token_hash = $1 AND revoked_at IS NULL",
    )
    .bind(hash)
    .execute(pool)
    .await
    .map_err(pg)?;
    Ok(())
}

pub async fn load_access_snapshot(
    pool: &PgPool,
    actor: &AuthenticatedActor,
    policy: &PolicyEngine,
) -> Result<AccessSnapshot, AppError> {
    let capabilities: Vec<String> = sqlx::query_scalar(
        r#"SELECT DISTINCT p.name
           FROM permissions p
           JOIN role_has_permissions rp ON rp.permission_id = p.id
           JOIN model_has_roles mr ON mr.role_id = rp.role_id
           WHERE mr.model_id = $1 AND mr.model_type = $2
           UNION
           SELECT DISTINCT p.name
           FROM permissions p
           JOIN model_has_permissions mp ON mp.permission_id = p.id
           WHERE mp.model_id = $1 AND mp.model_type = $2"#,
    )
    .bind(actor.user.id)
    .bind(LARAVEL_USER_MODEL)
    .fetch_all(pool)
    .await
    .map_err(pg)?;
    let snapshot = AccessSnapshot {
        principal_id: actor.principal_id,
        tenant_id: actor.tenant_id,
        membership_active: true,
        capabilities: capabilities.into_iter().collect::<BTreeSet<_>>(),
        capability_condition_sets: BTreeMap::new(),
        valid_until: None,
        scope_paths: ["/".to_string()].into_iter().collect(),
        authorization_revision: policy.revision(),
        feature_revision: FeatureRevision(1),
        module_revision: ModuleRevision(1),
        computed_at: OffsetDateTime::now_utc(),
    };
    policy.install_snapshot(snapshot.clone());
    Ok(snapshot)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_password_hash_format_is_rejected() {
        let outcome = verify_laravel_password("x", "plaintext").unwrap();
        assert!(!outcome.valid);
    }

    #[test]
    fn empty_token_is_unauthenticated() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let pool = rt.block_on(async {
            sqlx::postgres::PgPoolOptions::new()
                .max_connections(1)
                .connect_lazy("postgres://invalid:invalid@127.0.0.1:1/none")
                .unwrap()
        });
        let err = rt.block_on(actor_from_bearer(&pool, "")).unwrap_err();
        assert_eq!(
            err.category,
            eghil_framework::eghil_foundation::ErrorCategory::Authentication
        );
    }
}
