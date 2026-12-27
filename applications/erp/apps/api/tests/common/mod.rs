use std::path::PathBuf;

use sqlx::postgres::{PgPool, PgPoolOptions};
use uuid::Uuid;

pub struct TestDatabase {
    pub pool: PgPool,
    admin: PgPool,
    database: String,
    schema: String,
    ephemeral_database: bool,
}

pub fn app_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn is_permission_denied(error: &sqlx::Error) -> bool {
    matches!(error, sqlx::Error::Database(db) if db.code().as_deref() == Some("42501"))
}

pub async fn create_test_database() -> Result<TestDatabase, Box<dyn std::error::Error>> {
    let base = std::env::var("EGHIL_ERP_TEST_DATABASE_URL")
        .unwrap_or_else(|_| "postgres://eghil:eghil_dev_only@127.0.0.1:5432/postgres".into());
    let opts: sqlx::postgres::PgConnectOptions = base.parse()?;
    let database = format!("erp_p0_{}", Uuid::new_v4().simple());
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect_with(opts.clone().database("postgres"))
        .await?;

    match sqlx::query(&format!("CREATE DATABASE \"{database}\""))
        .execute(&admin)
        .await
    {
        Ok(_) => {
            let pool = PgPoolOptions::new()
                .max_connections(8)
                .connect_with(opts.database(&database))
                .await?;
            Ok(TestDatabase {
                pool,
                admin,
                database,
                schema: "public".into(),
                ephemeral_database: true,
            })
        }
        Err(error) if is_permission_denied(&error) => {
            // Local dev roles may lack CREATEDB; isolate tests in a fresh
            // schema of an existing role-owned database instead.
            admin.close().await;
            let schema = format!("erp_p0_{}", Uuid::new_v4().simple());
            let candidates = [
                opts.get_database().unwrap_or("postgres").to_string(),
                "eghil".to_string(),
            ];
            let mut last_error: Option<sqlx::Error> = None;
            for candidate in candidates {
                let admin = PgPoolOptions::new()
                    .max_connections(1)
                    .connect_with(opts.clone().database(&candidate))
                    .await?;
                match sqlx::query(&format!("CREATE SCHEMA \"{schema}\""))
                    .execute(&admin)
                    .await
                {
                    Ok(_) => {
                        let search_path = format!("SET search_path TO \"{schema}\"");
                        let pool = PgPoolOptions::new()
                            .max_connections(8)
                            .after_connect(move |conn, _| {
                                let sql = search_path.clone();
                                Box::pin(async move {
                                    sqlx::query(&sql).execute(&mut *conn).await?;
                                    Ok(())
                                })
                            })
                            .connect_with(opts.database(&candidate))
                            .await?;
                        return Ok(TestDatabase {
                            pool,
                            admin,
                            database: candidate,
                            schema,
                            ephemeral_database: false,
                        });
                    }
                    Err(error) if is_permission_denied(&error) => {
                        last_error = Some(error);
                        admin.close().await;
                    }
                    Err(error) => return Err(error.into()),
                }
            }
            Err(last_error
                .unwrap_or_else(|| sqlx::Error::Protocol("no test database available".into()))
                .into())
        }
        Err(error) => Err(error.into()),
    }
}

/// Create a non-superuser, NOBYPASSRLS role for testing RLS through a pool
/// that otherwise connects as the migration superuser. Callers must drop the
/// role with `DROP OWNED BY` / `DROP ROLE` after `cleanup`.
#[allow(dead_code)]
pub async fn create_rls_role(pool: &PgPool) -> String {
    let role = format!("erp_rls_{}", Uuid::new_v4().simple());
    let mut conn = pool.acquire().await.unwrap();
    sqlx::query(&format!("CREATE ROLE \"{role}\" NOLOGIN NOBYPASSRLS"))
        .execute(&mut *conn)
        .await
        .unwrap();
    let schema: String = sqlx::query_scalar("SELECT current_schema()")
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    sqlx::query(&format!("GRANT USAGE ON SCHEMA \"{schema}\" TO \"{role}\""))
        .execute(&mut *conn)
        .await
        .unwrap();
    sqlx::query(&format!(
        "GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA \"{schema}\" TO \"{role}\""
    ))
    .execute(&mut *conn)
    .await
    .unwrap();
    sqlx::query(&format!(
        "GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA \"{schema}\" TO \"{role}\""
    ))
    .execute(&mut *conn)
    .await
    .unwrap();
    role
}

impl TestDatabase {
    pub fn schema(&self) -> &str {
        &self.schema
    }

    pub async fn migrate(&self) -> Result<(), eghil_framework::AppError> {
        eghil_postgres::database::postgres::run_migrations(&self.pool, &app_root()).await?;
        Ok(())
    }

    pub async fn cleanup(self) {
        self.pool.close().await;
        if self.ephemeral_database {
            let _ = sqlx::query(&format!(
                "DROP DATABASE IF EXISTS \"{}\" WITH (FORCE)",
                self.database
            ))
            .execute(&self.admin)
            .await;
        } else {
            let _ = sqlx::query(&format!(
                "DROP SCHEMA IF EXISTS \"{}\" CASCADE",
                self.schema
            ))
            .execute(&self.admin)
            .await;
        }
        self.admin.close().await;
    }
}
