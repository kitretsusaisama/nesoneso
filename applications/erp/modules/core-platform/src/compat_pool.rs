use std::future::Future;
use std::pin::Pin;

use eghil_framework::{AppError, TenantId};
use sqlx::postgres::{PgPool, PgPoolOptions};
use sqlx::{Postgres, Transaction};

pub type TxnTask<'a, T> = Pin<Box<dyn Future<Output = Result<T, AppError>> + Send + 'a>>;

#[derive(Clone)]
pub struct ErpTenantPool {
    pool: PgPool,
    app_role: Option<String>,
}

impl ErpTenantPool {
    pub async fn connect(url: &str, max_connections: u32) -> Result<Self, AppError> {
        let pool = PgPoolOptions::new()
            .max_connections(max_connections)
            .connect(url)
            .await
            .map_err(|e| AppError::persistence(format!("erp database connect: {e}")))?;
        Ok(Self {
            pool,
            app_role: None,
        })
    }

    pub fn from_pool(pool: PgPool) -> Self {
        Self {
            pool,
            app_role: None,
        }
    }

    pub fn with_app_role(mut self, role: impl Into<String>) -> Self {
        self.app_role = Some(role.into());
        self
    }

    pub fn raw(&self) -> &PgPool {
        &self.pool
    }

    pub fn lazy(url: &str) -> Result<Self, AppError> {
        PgPoolOptions::new()
            .max_connections(1)
            .acquire_timeout(std::time::Duration::from_secs(2))
            .connect_lazy(url)
            .map(|pool| Self {
                pool,
                app_role: None,
            })
            .map_err(|e| AppError::persistence(format!("erp lazy pool: {e}")))
    }

    /// Compatibility tenant transaction: sets the transaction-local EGHIL
    /// tenant GUC before invoking the handler. WorkDo maps many companies to
    /// one database role, so isolation is enforced by RLS on the mapped
    /// company ownership rather than a per-tenant login role.
    pub async fn with_tenant<T, F>(&self, tenant: TenantId, f: F) -> Result<T, AppError>
    where
        T: Send,
        F: for<'a, 'b> FnOnce(&'a mut Transaction<'b, Postgres>) -> TxnTask<'a, T> + Send,
    {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| AppError::persistence(format!("begin tenant tx: {e}")))?;
        if let Some(role) = &self.app_role {
            sqlx::query(&format!("SET LOCAL ROLE \"{role}\""))
                .execute(&mut *tx)
                .await
                .map_err(|e| AppError::persistence(format!("set local app role: {e}")))?;
        }
        sqlx::query("SELECT set_config('eghil.tenant_id', $1, true)")
            .bind(tenant.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| AppError::persistence(format!("set tenant guc: {e}")))?;
        let result = f(&mut tx).await?;
        tx.commit()
            .await
            .map_err(|e| AppError::persistence(format!("commit tenant tx: {e}")))?;
        Ok(result)
    }
}
