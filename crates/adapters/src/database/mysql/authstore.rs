//! Persistent `AuthStore` on MySQL 8 (`auth_records` table).

use std::sync::Mutex;

use eghil_auth_contract::{AuthRecord, AuthStore};
use eghil_foundation::{AppError, PrincipalId, TenantId};
use sqlx::mysql::MySqlPool;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::bridge::block_on;

pub struct MySqlAuthStore {
    pool: MySqlPool,
    write_lock: Mutex<()>,
}

impl MySqlAuthStore {
    pub fn new(pool: MySqlPool) -> Self {
        Self {
            pool,
            write_lock: Mutex::new(()),
        }
    }
}

fn my(e: impl std::fmt::Display) -> AppError {
    AppError::persistence(format!("auth_records: {e}"))
}

fn record_from_row(row: sqlx::mysql::MySqlRow) -> Result<AuthRecord, AppError> {
    use sqlx::Row;
    let id: Uuid = row.try_get("id").map_err(my)?;
    let tenant: Option<Uuid> = row.try_get("tenant_id").map_err(my)?;
    let principal: Option<Uuid> = row.try_get("principal_id").map_err(my)?;
    Ok(AuthRecord {
        id,
        kind: row.try_get("kind").map_err(my)?,
        key: row.try_get("record_key").map_err(my)?,
        tenant_id: tenant.map(TenantId::from_uuid),
        principal_id: principal.map(PrincipalId::from_uuid),
        data: row.try_get("data").map_err(my)?,
        expires_at: row.try_get("expires_at").map_err(my)?,
        created_at: row.try_get("created_at").map_err(my)?,
        updated_at: row.try_get("updated_at").map_err(my)?,
    })
}

impl AuthStore for MySqlAuthStore {
    fn insert(&self, record: AuthRecord) -> Result<AuthRecord, AppError> {
        if record.key.is_empty() || record.key.len() > 255 || record.kind.len() > 64 {
            return Err(AppError::validation("auth record key/kind exceeds limits"));
        }
        let pool = self.pool.clone();
        block_on(async move {
            let result = sqlx::query(
                "INSERT INTO auth_records (id, kind, record_key, tenant_id, principal_id, data, expires_at, created_at, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(record.id)
            .bind(&record.kind)
            .bind(&record.key)
            .bind(record.tenant_id.map(|t| *t.as_uuid()))
            .bind(record.principal_id.map(|p| *p.as_uuid()))
            .bind(&record.data)
            .bind(record.expires_at)
            .bind(record.created_at)
            .bind(record.updated_at)
            .execute(&pool)
            .await;
            match result {
                Ok(_) => Ok(record),
                Err(sqlx::Error::Database(db)) if db.is_unique_violation() => {
                    Err(AppError::conflict("auth record already exists"))
                }
                Err(error) => Err(my(error)),
            }
        })
    }

    fn get(&self, kind: &str, key: &str) -> Result<Option<AuthRecord>, AppError> {
        let kind = kind.to_string();
        let key = key.to_string();
        let pool = self.pool.clone();
        block_on(async move {
            let row: Option<sqlx::mysql::MySqlRow> =
                sqlx::query("SELECT * FROM auth_records WHERE kind = ? AND record_key = ?")
                    .bind(&kind)
                    .bind(&key)
                    .fetch_optional(&pool)
                    .await
                    .map_err(my)?;
            row.map(record_from_row).transpose()
        })
    }

    fn get_by_id(&self, id: Uuid) -> Result<Option<AuthRecord>, AppError> {
        let pool = self.pool.clone();
        block_on(async move {
            let row: Option<sqlx::mysql::MySqlRow> =
                sqlx::query("SELECT * FROM auth_records WHERE id = ?")
                    .bind(id)
                    .fetch_optional(&pool)
                    .await
                    .map_err(my)?;
            row.map(record_from_row).transpose()
        })
    }

    fn update(&self, mut record: AuthRecord) -> Result<AuthRecord, AppError> {
        let pool = self.pool.clone();
        record.updated_at = OffsetDateTime::now_utc();
        block_on(async move {
            let result = sqlx::query(
                "UPDATE auth_records
                 SET tenant_id = ?, principal_id = ?, data = ?, expires_at = ?, updated_at = ?
                 WHERE id = ? AND kind = ? AND record_key = ?",
            )
            .bind(record.tenant_id.map(|t| *t.as_uuid()))
            .bind(record.principal_id.map(|p| *p.as_uuid()))
            .bind(&record.data)
            .bind(record.expires_at)
            .bind(record.updated_at)
            .bind(record.id)
            .bind(&record.kind)
            .bind(&record.key)
            .execute(&pool)
            .await
            .map_err(my)?;
            if result.rows_affected() == 0 {
                return Err(AppError::not_found("auth record"));
            }
            Ok(record)
        })
    }

    fn update_with(
        &self,
        kind: &str,
        key: &str,
        update: &mut dyn FnMut(&mut AuthRecord) -> Result<(), AppError>,
    ) -> Result<AuthRecord, AppError> {
        // Optimistic compare-and-swap on `updated_at`; a concurrent writer
        // invalidates the predicate and we re-apply the closure to fresh state.
        let _guard = self.write_lock.lock().unwrap();
        for _ in 0..4 {
            let mut record = self
                .get(kind, key)?
                .ok_or_else(|| AppError::not_found("auth record"))?;
            let previous_updated_at = record.updated_at;
            update(&mut record)?;
            record.updated_at = std::cmp::max(
                OffsetDateTime::now_utc(),
                previous_updated_at + Duration::microseconds(1),
            );
            let pool = self.pool.clone();
            let record_for_write = record.clone();
            let written = block_on(async move {
                let result = sqlx::query(
                    "UPDATE auth_records SET data = ?, expires_at = ?, updated_at = ?
                     WHERE id = ? AND kind = ? AND record_key = ? AND updated_at = ?",
                )
                .bind(&record_for_write.data)
                .bind(record_for_write.expires_at)
                .bind(record_for_write.updated_at)
                .bind(record_for_write.id)
                .bind(&record_for_write.kind)
                .bind(&record_for_write.key)
                .bind(previous_updated_at)
                .execute(&pool)
                .await
                .map_err(my)?;
                Ok::<bool, AppError>(result.rows_affected() == 1)
            })?;
            if written {
                return Ok(record);
            }
        }
        Err(AppError::conflict("auth record changed concurrently"))
    }

    fn delete(&self, kind: &str, key: &str) -> Result<(), AppError> {
        let kind = kind.to_string();
        let key = key.to_string();
        let pool = self.pool.clone();
        block_on(async move {
            sqlx::query("DELETE FROM auth_records WHERE kind = ? AND record_key = ?")
                .bind(&kind)
                .bind(&key)
                .execute(&pool)
                .await
                .map_err(my)?;
            Ok(())
        })
    }

    fn list(
        &self,
        kind: &str,
        tenant: Option<TenantId>,
        principal: Option<PrincipalId>,
    ) -> Result<Vec<AuthRecord>, AppError> {
        let kind = kind.to_string();
        let tenant = tenant.map(|t| *t.as_uuid());
        let principal = principal.map(|p| *p.as_uuid());
        let pool = self.pool.clone();
        block_on(async move {
            let sql = match (tenant.is_some(), principal.is_some()) {
                (false, false) => "SELECT * FROM auth_records WHERE kind = ? ORDER BY created_at, id",
                (true, false) => "SELECT * FROM auth_records WHERE kind = ? AND tenant_id = ? ORDER BY created_at, id",
                (false, true) => "SELECT * FROM auth_records WHERE kind = ? AND principal_id = ? ORDER BY created_at, id",
                (true, true) => "SELECT * FROM auth_records WHERE kind = ? AND tenant_id = ? AND principal_id = ? ORDER BY created_at, id",
            };
            let mut query = sqlx::query(sql).bind(&kind);
            if let Some(tenant) = tenant {
                query = query.bind(tenant);
            }
            if let Some(principal) = principal {
                query = query.bind(principal);
            }
            let rows: Vec<sqlx::mysql::MySqlRow> = query.fetch_all(&pool).await.map_err(my)?;
            rows.into_iter().map(record_from_row).collect()
        })
    }

    fn purge_expired(&self, now: OffsetDateTime) -> Result<usize, AppError> {
        let pool = self.pool.clone();
        block_on(async move {
            let done = sqlx::query(
                "DELETE FROM auth_records WHERE expires_at IS NOT NULL AND expires_at <= ?",
            )
            .bind(now)
            .execute(&pool)
            .await
            .map_err(my)?;
            Ok(done.rows_affected() as usize)
        })
    }
}
