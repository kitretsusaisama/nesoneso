mod common;

use eghil_framework::{AppError, TenantId};
use erp_core_platform::compat_pool::ErpTenantPool;
use erp_core_platform::tenant::ensure_company_tenant;

#[tokio::test]
async fn tenant_pool_enforces_company_rls_and_mapping_is_deterministic() {
    let db = common::create_test_database().await.unwrap();
    db.migrate().await.unwrap();

    let company_a: i64 = sqlx::query_scalar(
        "INSERT INTO users (name, email, \"type\") VALUES ('Company A', 'a@example.test', 'company') RETURNING id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let company_b: i64 = sqlx::query_scalar(
        "INSERT INTO users (name, email, \"type\") VALUES ('Company B', 'b@example.test', 'company') RETURNING id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let tenant_a = ensure_company_tenant(&db.pool, company_a).await.unwrap();
    let tenant_b = ensure_company_tenant(&db.pool, company_b).await.unwrap();
    assert_eq!(
        tenant_a,
        ensure_company_tenant(&db.pool, company_a).await.unwrap()
    );
    assert_ne!(tenant_a, tenant_b);

    // RLS is forced on warehouses, so even the table owner seeds through the
    // tenant-scoped transaction with the matching company GUC.
    let seed_pool = ErpTenantPool::from_pool(db.pool.clone());
    for (tenant, company, name, address, city, zip) in [
        (
            tenant_a,
            company_a,
            "A warehouse",
            "1 A st",
            "A city",
            "10001",
        ),
        (
            tenant_b,
            company_b,
            "B warehouse",
            "2 B st",
            "B city",
            "10002",
        ),
    ] {
        seed_pool
            .with_tenant(tenant, move |tx| {
                Box::pin(async move {
                    sqlx::query(
                        "INSERT INTO warehouses (name, address, city, zip_code, created_by) \
                         VALUES ($1, $2, $3, $4, $5)",
                    )
                    .bind(name)
                    .bind(address)
                    .bind(city)
                    .bind(zip)
                    .bind(company)
                    .execute(&mut **tx)
                    .await
                    .map_err(|e| AppError::persistence(e.to_string()))?;
                    Ok(())
                })
            })
            .await
            .unwrap();
    }

    let role = common::create_rls_role(&db.pool).await;
    let tenant_pool = ErpTenantPool::from_pool(db.pool.clone()).with_app_role(role.clone());

    let names_a: Vec<String> = tenant_pool
        .with_tenant(tenant_a, |tx| {
            Box::pin(async move {
                sqlx::query_scalar("SELECT name FROM warehouses ORDER BY id")
                    .fetch_all(&mut **tx)
                    .await
                    .map_err(|e| AppError::persistence(e.to_string()))
            })
        })
        .await
        .unwrap();
    assert_eq!(names_a, vec!["A warehouse".to_string()]);

    let names_b: Vec<String> = tenant_pool
        .with_tenant(tenant_b, |tx| {
            Box::pin(async move {
                sqlx::query_scalar("SELECT name FROM warehouses ORDER BY id")
                    .fetch_all(&mut **tx)
                    .await
                    .map_err(|e| AppError::persistence(e.to_string()))
            })
        })
        .await
        .unwrap();
    assert_eq!(names_b, vec!["B warehouse".to_string()]);

    let cross_write = tenant_pool
        .with_tenant(tenant_a, |tx| {
            Box::pin(async move {
                sqlx::query(
                    "INSERT INTO warehouses (name, address, city, zip_code, created_by) \
                     VALUES ('hijack', 'x', 'x', 'x', $1)",
                )
                .bind(company_b)
                .execute(&mut **tx)
                .await
                .map_err(|e| AppError::persistence(e.to_string()))?;
                Ok(())
            })
        })
        .await;
    assert!(
        cross_write.is_err(),
        "RLS WITH CHECK must reject another company's write"
    );

    if role.starts_with("erp_rls_") {
        sqlx::query(&format!("DROP OWNED BY \"{role}\""))
            .execute(&db.pool)
            .await
            .unwrap();
        sqlx::query(&format!("DROP ROLE \"{role}\""))
            .execute(&db.pool)
            .await
            .unwrap();
    }
    db.cleanup().await;
}

#[test]
fn tenant_ids_are_stable_uuids() {
    let first = TenantId::new();
    let second = TenantId::new();
    assert_ne!(first, second);
}
