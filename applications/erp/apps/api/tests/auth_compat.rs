mod common;

use eghil_framework::eghil_policy::PolicyEngine;
use erp_core_platform::auth::{
    actor_from_bearer, authenticate, issue_api_token, load_access_snapshot, revoke_token,
    verify_laravel_password,
};

#[test]
fn bcrypt_and_argon2_hashes_verify_and_bcrypt_requests_upgrade() {
    let bcrypt_hash = bcrypt::hash("s3cret!", 4).unwrap();
    let outcome = verify_laravel_password("s3cret!", &bcrypt_hash).unwrap();
    assert!(outcome.valid && outcome.needs_upgrade);
    assert!(
        !verify_laravel_password("wrong", &bcrypt_hash)
            .unwrap()
            .valid
    );

    let argon = eghil_framework::eghil_identity::hash_password(
        &eghil_framework::eghil_identity::CredentialValue::new("s3cret!"),
    )
    .unwrap();
    let outcome = verify_laravel_password("s3cret!", &argon).unwrap();
    assert!(outcome.valid && !outcome.needs_upgrade);
}

#[tokio::test]
async fn laravel_user_authentication_rbac_snapshot_and_token_lifecycle() {
    let db = common::create_test_database().await.unwrap();
    db.migrate().await.unwrap();

    let hash = bcrypt::hash("password123", 4).unwrap();
    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (name, email, password, \"type\") \
         VALUES ('Company Admin', 'admin@example.test', $1, 'company') RETURNING id",
    )
    .bind(&hash)
    .fetch_one(&db.pool)
    .await
    .unwrap();

    let role_id: i64 = sqlx::query_scalar(
        "INSERT INTO roles (name, label, guard_name, editable) \
         VALUES ('admin', 'Admin', 'web', true) RETURNING id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    for permission in ["warehouses.read", "warehouses.create"] {
        let perm_id: i64 = sqlx::query_scalar(
            "INSERT INTO permissions (add_on, module, label, name, guard_name) \
             VALUES ('core', 'warehouse', $1, $1, 'web') RETURNING id",
        )
        .bind(permission)
        .fetch_one(&db.pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO role_has_permissions (permission_id, role_id) VALUES ($1, $2)")
            .bind(perm_id)
            .bind(role_id)
            .execute(&db.pool)
            .await
            .unwrap();
    }
    sqlx::query(
        "INSERT INTO model_has_roles (role_id, model_type, model_id) \
         VALUES ($1, 'App\\Models\\User', $2)",
    )
    .bind(role_id)
    .bind(user_id)
    .execute(&db.pool)
    .await
    .unwrap();

    let actor = authenticate(&db.pool, "admin@example.test", "password123")
        .await
        .unwrap();
    assert_eq!(actor.user.id, user_id);
    assert_eq!(actor.company_id, user_id);
    assert!(actor.tenant_id.to_string().len() > 10);

    let policy = PolicyEngine::new();
    let snapshot = load_access_snapshot(&db.pool, &actor, &policy)
        .await
        .unwrap();
    assert!(snapshot.has_capability("warehouses.read"));
    assert!(snapshot.has_capability("warehouses.create"));

    let issued = issue_api_token(&db.pool, &actor).await.unwrap();
    let resolved = actor_from_bearer(&db.pool, &issued.plaintext)
        .await
        .unwrap();
    assert_eq!(resolved.user.id, user_id);
    assert_eq!(resolved.tenant_id, actor.tenant_id);

    revoke_token(&db.pool, &issued.plaintext).await.unwrap();
    assert!(actor_from_bearer(&db.pool, &issued.plaintext)
        .await
        .is_err());

    // Re-authentication upgrade: the stored bcrypt hash was replaced by argon2.
    let stored: String = sqlx::query_scalar("SELECT password FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert!(stored.starts_with("$argon2"));

    // Disabled login is rejected uniformly.
    sqlx::query("UPDATE users SET is_enable_login = 0 WHERE id = $1")
        .bind(user_id)
        .execute(&db.pool)
        .await
        .unwrap();
    assert!(authenticate(&db.pool, "admin@example.test", "password123")
        .await
        .is_err());

    db.cleanup().await;
}
