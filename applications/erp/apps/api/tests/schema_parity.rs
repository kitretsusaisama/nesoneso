mod common;

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

#[tokio::test]
async fn baseline_schema_matches_laravel_expected_and_rolls_back() {
    let db = common::create_test_database().await.expect("test database");
    db.migrate().await.expect("migrations apply");
    let schema = db.schema().to_string();

    let expected_path = common::app_root().join("schema/expected-p0.json");
    let expected: Value =
        serde_json::from_str(&std::fs::read_to_string(&expected_path).unwrap()).unwrap();
    let expected_tables = expected["tables"].as_object().unwrap();

    let column_rows: Vec<(String, String, String, String)> = sqlx::query_as(
        "SELECT table_name, column_name, data_type, is_nullable \
         FROM information_schema.columns \
         WHERE table_schema = $1 \
           AND table_name NOT LIKE 'eghil_%' \
           AND table_name NOT LIKE '_sqlx_%' \
           AND table_name NOT LIKE 'erp_%'",
    )
    .bind(&schema)
    .fetch_all(&db.pool)
    .await
    .unwrap();

    let mut actual: BTreeMap<String, BTreeMap<String, (String, bool)>> = BTreeMap::new();
    for (table, column, data_type, nullable) in column_rows {
        actual
            .entry(table)
            .or_default()
            .insert(column, (data_type, nullable == "YES"));
    }

    for (table, spec) in expected_tables {
        let cols = actual
            .get(table)
            .unwrap_or_else(|| panic!("missing table {table}"));
        let expected_cols = spec["columns"].as_object().unwrap();
        assert_eq!(
            cols.keys().collect::<BTreeSet<_>>(),
            expected_cols.keys().collect::<BTreeSet<_>>(),
            "column set mismatch for {table}"
        );
        for (col, col_spec) in expected_cols {
            let (data_type, nullable) = &cols[col];
            assert_eq!(
                data_type,
                col_spec["data_type"].as_str().unwrap(),
                "data type mismatch for {table}.{col}"
            );
            assert_eq!(
                *nullable,
                col_spec["nullable"].as_bool().unwrap(),
                "nullability mismatch for {table}.{col}"
            );
        }
    }

    let pk_rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT tc.table_name, kcu.column_name \
         FROM information_schema.table_constraints tc \
         JOIN information_schema.key_column_usage kcu \
           ON kcu.constraint_name = tc.constraint_name \
          AND kcu.table_schema = tc.table_schema \
          AND kcu.table_name = tc.table_name \
         WHERE tc.constraint_type = 'PRIMARY KEY' AND tc.table_schema = $1",
    )
    .bind(&schema)
    .fetch_all(&db.pool)
    .await
    .unwrap();
    let mut actual_pk: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (table, column) in pk_rows {
        if table.starts_with("eghil_") || table.starts_with("_sqlx_") || table.starts_with("erp_") {
            continue;
        }
        actual_pk.entry(table).or_default().insert(column);
    }
    for (table, spec) in expected_tables {
        let expected_pk: BTreeSet<String> = spec["primary_key"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        assert_eq!(
            actual_pk.get(table).cloned().unwrap_or_default(),
            expected_pk,
            "primary key mismatch for {table}"
        );
    }

    let fk_rows: Vec<(String, String, String, String, String)> = sqlx::query_as(
        "SELECT tc.table_name, kcu.column_name, ccu.table_name, ccu.column_name, rc.delete_rule \
         FROM information_schema.table_constraints tc \
         JOIN information_schema.key_column_usage kcu \
           ON kcu.constraint_name = tc.constraint_name AND kcu.table_schema = tc.table_schema \
         JOIN information_schema.constraint_column_usage ccu \
           ON ccu.constraint_name = tc.constraint_name AND ccu.constraint_schema = tc.constraint_schema \
         JOIN information_schema.referential_constraints rc \
           ON rc.constraint_name = tc.constraint_name AND rc.constraint_schema = tc.constraint_schema \
         WHERE tc.constraint_type = 'FOREIGN KEY' AND tc.table_schema = $1",
    )
    .bind(&schema)
    .fetch_all(&db.pool)
    .await
    .unwrap();
    let mut actual_fk: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (table, col, ref_table, ref_col, rule) in fk_rows {
        if table.starts_with("erp_") || table.starts_with("eghil_") {
            continue;
        }
        let rule = rule.to_lowercase().replace(' ', "_");
        actual_fk
            .entry(table.clone())
            .or_default()
            .insert(format!("{table}.{col}->{ref_table}.{ref_col}:{rule}"));
    }
    for (table, spec) in expected_tables {
        let expected_fk: BTreeSet<String> = spec["foreign_keys"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        assert_eq!(
            actual_fk.get(table).cloned().unwrap_or_default(),
            expected_fk,
            "foreign key mismatch for {table}"
        );
    }

    let index_rows: Vec<(String, String)> =
        sqlx::query_as("SELECT tablename, indexname FROM pg_indexes WHERE schemaname = $1")
            .bind(&schema)
            .fetch_all(&db.pool)
            .await
            .unwrap();
    let actual_indexes: BTreeSet<String> = index_rows
        .into_iter()
        .map(|(table, index)| format!("{table}:{index}"))
        .collect();
    for (_table, spec) in expected_tables {
        for idx in spec["indexes"].as_array().unwrap() {
            let raw = idx.as_str().unwrap();
            let mut parts = raw.split(':');
            let t = parts.next().unwrap();
            let cols = parts.next().unwrap();
            let kind = parts.next().unwrap();
            let expected_name = if kind == "unique" {
                format!("{t}_{cols}_unique")
            } else {
                format!("{t}_{cols}_index")
            };
            assert!(
                actual_indexes.contains(&format!("{t}:{expected_name}")),
                "missing index {t}:{expected_name} (from {raw})"
            );
        }
    }

    let rolled_back = eghil_postgres::database::postgres::pairs::rollback(
        &db.pool,
        &common::app_root(),
        u32::MAX,
    )
    .await
    .expect("rollback succeeds");
    assert!(!rolled_back.is_empty());
    let remaining: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM information_schema.tables \
         WHERE table_schema = $1 AND table_name = 'users'",
    )
    .bind(&schema)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(remaining, 0, "rollback must remove baseline tables");

    db.cleanup().await;
}
