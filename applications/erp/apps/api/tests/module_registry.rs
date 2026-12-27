mod common;

use erp_core_platform::module_registry::{
    ensure_enabled, is_enabled, load_module_manifests, package,
};
use erp_core_platform::openapi::build_openapi;

#[tokio::test]
async fn workdo_package_enablement_uses_add_ons_and_active_modules() {
    let db = common::create_test_database().await.unwrap();
    db.migrate().await.unwrap();

    let company_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (name, email, \"type\") VALUES ('Company', 'm@example.test', 'company') RETURNING id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO add_ons (module, name, monthly_price, yearly_price, is_enable, for_admin, package_name, priority) \
         VALUES ('ProductService', 'Product Service', 0, 0, true, false, 'ProductService', 1)",
    )
    .execute(&db.pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO user_active_modules (user_id, module) VALUES ($1, 'ProductService')")
        .bind(company_id)
        .execute(&db.pool)
        .await
        .unwrap();

    let row = package(&db.pool, "ProductService").await.unwrap().unwrap();
    assert_eq!(row.package_name, "ProductService");
    assert!(row.enabled);
    assert!(is_enabled(&db.pool, company_id, "ProductService")
        .await
        .unwrap());
    assert!(!is_enabled(&db.pool, company_id + 1000, "ProductService")
        .await
        .unwrap());
    ensure_enabled(true, "ProductService").unwrap();
    assert!(ensure_enabled(false, "ProductService").is_err());

    sqlx::query("UPDATE add_ons SET is_enable = false WHERE module = 'ProductService'")
        .execute(&db.pool)
        .await
        .unwrap();
    assert!(!is_enabled(&db.pool, company_id, "ProductService")
        .await
        .unwrap());

    let manifests = load_module_manifests(&common::app_root().join("modules")).unwrap();
    assert!(manifests.contains_key("core-platform"));
    let document = build_openapi(manifests.get("core-platform").unwrap());
    assert_eq!(document["openapi"], "3.1.0");
    assert!(document["paths"]["/api/v1/warehouses"]["get"].is_object());
    assert!(document["paths"]["/api/v1/warehouses"]["post"].is_object());

    db.cleanup().await;
}
