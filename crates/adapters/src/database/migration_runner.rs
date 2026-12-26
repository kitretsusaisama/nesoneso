use std::collections::BTreeSet;
use std::sync::Arc;
use tokio::sync::Mutex;

use kernel::error::AppError;
#[cfg(feature = "postgres")]
use sqlx::Executor;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationScript {
    pub version: i64,
    pub name: String,
    pub sql_up: String,
    pub sql_down: String,
}

impl MigrationScript {
    pub fn new(
        version: i64,
        name: impl Into<String>,
        sql_up: impl Into<String>,
        sql_down: impl Into<String>,
    ) -> Self {
        Self {
            version,
            name: name.into(),
            sql_up: sql_up.into(),
            sql_down: sql_down.into(),
        }
    }
}

pub trait MigrationRunner: Send + Sync {
    fn applied_versions(
        &self,
    ) -> impl std::future::Future<Output = Result<Vec<i64>, AppError>> + Send;
    fn apply_migration(
        &self,
        migration: &MigrationScript,
    ) -> impl std::future::Future<Output = Result<(), AppError>> + Send;
    fn revert_migration(
        &self,
        migration: &MigrationScript,
    ) -> impl std::future::Future<Output = Result<(), AppError>> + Send;
}

/// In-memory migration runner tracking applied versions in order with mutex locking.
pub struct InMemoryMigrationRunner {
    applied: Arc<Mutex<BTreeSet<i64>>>,
    locked: Arc<Mutex<bool>>,
}

impl Default for InMemoryMigrationRunner {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryMigrationRunner {
    pub fn new() -> Self {
        Self {
            applied: Arc::new(Mutex::new(BTreeSet::new())),
            locked: Arc::new(Mutex::new(false)),
        }
    }

    /// Try to acquire exclusive migration lock.
    pub async fn acquire_lock(&self) -> Result<(), AppError> {
        let mut lock = self.locked.lock().await;
        if *lock {
            return Err(AppError::conflict(
                "Migration lock is currently held by another runner",
            ));
        }
        *lock = true;
        Ok(())
    }

    /// Release exclusive migration lock.
    pub async fn release_lock(&self) -> Result<(), AppError> {
        let mut lock = self.locked.lock().await;
        *lock = false;
        Ok(())
    }

    /// Check if migration lock is held.
    pub async fn is_locked(&self) -> bool {
        *self.locked.lock().await
    }
}

impl MigrationRunner for InMemoryMigrationRunner {
    async fn applied_versions(&self) -> Result<Vec<i64>, AppError> {
        let lock = self.applied.lock().await;
        Ok(lock.iter().copied().collect())
    }

    async fn apply_migration(&self, migration: &MigrationScript) -> Result<(), AppError> {
        let mut lock = self.applied.lock().await;
        if lock.contains(&migration.version) {
            return Err(AppError::conflict(format!(
                "Migration {} is already applied",
                migration.version
            )));
        }
        lock.insert(migration.version);
        Ok(())
    }

    async fn revert_migration(&self, migration: &MigrationScript) -> Result<(), AppError> {
        let mut lock = self.applied.lock().await;
        if !lock.contains(&migration.version) {
            return Err(AppError::conflict(format!(
                "Migration {} has not been applied",
                migration.version
            )));
        }
        lock.remove(&migration.version);
        Ok(())
    }
}

#[cfg(feature = "postgres")]
pub struct PostgresMigrationRunner {
    pool: sqlx::PgPool,
    table_name: String,
}

#[cfg(feature = "postgres")]
impl PostgresMigrationRunner {
    pub fn new(pool: sqlx::PgPool) -> Self {
        Self {
            pool,
            table_name: "_eghil_migrations".to_string(),
        }
    }

    pub fn with_table_name(mut self, name: impl Into<String>) -> Self {
        self.table_name = name.into();
        self
    }

    /// Validate and quote the bookkeeping table identifier.
    fn quoted_table(&self) -> Result<String, AppError> {
        let name = self.table_name.as_str();
        let mut bytes = name.bytes();
        let valid = matches!(bytes.next(), Some(b'A'..=b'Z' | b'a'..=b'z' | b'_'))
            && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
            && name.len() <= 63;
        if !valid {
            return Err(AppError::validation(format!(
                "invalid migration bookkeeping table name: {name}"
            )));
        }
        Ok(format!("\"{name}\""))
    }

    pub async fn ensure_table(&self) -> Result<(), AppError> {
        let table = self.quoted_table()?;
        let query = format!(
            "CREATE TABLE IF NOT EXISTS {table} (version BIGINT PRIMARY KEY, name TEXT NOT NULL, applied_at TIMESTAMPTZ NOT NULL DEFAULT NOW())"
        );
        sqlx::query(&query).execute(&self.pool).await.map_err(|e| {
            AppError::persistence(format!("Failed to create migrations table: {e}"))
        })?;
        Ok(())
    }
}

#[cfg(feature = "postgres")]
impl MigrationRunner for PostgresMigrationRunner {
    async fn applied_versions(&self) -> Result<Vec<i64>, AppError> {
        self.ensure_table().await?;
        let table = self.quoted_table()?;
        let query = format!("SELECT version FROM {table} ORDER BY version ASC");
        let rows = sqlx::query_as::<_, (i64,)>(&query)
            .fetch_all(&self.pool)
            .await
            .map_err(|e| AppError::persistence(format!("Failed to query migrations: {e}")))?;
        Ok(rows.into_iter().map(|(v,)| v).collect())
    }

    async fn apply_migration(&self, migration: &MigrationScript) -> Result<(), AppError> {
        self.ensure_table().await?;
        let table = self.quoted_table()?;
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| AppError::persistence(format!("Failed to begin migration: {e}")))?;

        if !migration.sql_up.trim().is_empty() {
            (&mut *tx)
                .execute(sqlx::raw_sql(&migration.sql_up))
                .await
                .map_err(|e| {
                    AppError::persistence(format!(
                        "Failed executing migration up script {}: {e}",
                        migration.version
                    ))
                })?;
        }

        let insert_query = format!("INSERT INTO {table} (version, name) VALUES ($1, $2)");
        sqlx::query(&insert_query)
            .bind(migration.version)
            .bind(&migration.name)
            .execute(&mut *tx)
            .await
            .map_err(|e| {
                AppError::persistence(format!("Failed to record migration version: {e}"))
            })?;

        tx.commit()
            .await
            .map_err(|e| AppError::persistence(format!("Failed to commit migration: {e}")))?;
        Ok(())
    }

    async fn revert_migration(&self, migration: &MigrationScript) -> Result<(), AppError> {
        self.ensure_table().await?;
        let table = self.quoted_table()?;
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| AppError::persistence(format!("Failed to begin migration revert: {e}")))?;

        if !migration.sql_down.trim().is_empty() {
            (&mut *tx)
                .execute(sqlx::raw_sql(&migration.sql_down))
                .await
                .map_err(|e| {
                    AppError::persistence(format!(
                        "Failed executing migration down script {}: {e}",
                        migration.version
                    ))
                })?;
        }

        let delete_query = format!("DELETE FROM {table} WHERE version = $1");
        sqlx::query(&delete_query)
            .bind(migration.version)
            .execute(&mut *tx)
            .await
            .map_err(|e| {
                AppError::persistence(format!("Failed to remove migration version: {e}"))
            })?;

        tx.commit().await.map_err(|e| {
            AppError::persistence(format!("Failed to commit migration revert: {e}"))
        })?;
        Ok(())
    }
}
