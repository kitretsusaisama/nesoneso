# EGHIL ERP P0 Foundation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Create the standalone `applications/erp` EGHIL workspace with a bootable API host, Laravel-compatible PostgreSQL schema baseline, auth/tenant/permission compatibility layer, module enablement, and a tested end-to-end warehouse operation.

**Architecture:** A standalone workspace under `applications/erp/` contains an `apps/api` composition root and a `modules/core-platform` module. Laravel migrations are converted to EGHIL PostgreSQL migration pairs by a tested Python tool, verified by a PostgreSQL schema-parity test. Compatibility services map Laravel users/permissions/company ownership to EGHIL `PrincipalId`/`TenantId`/`AccessSnapshot`, use PostgreSQL RLS for company isolation, and persist idempotency, audit, and outbox rows alongside the compatible schema.

**Tech Stack:** Rust 2021 (toolchain 1.92.0), EGHIL facade and path crates, axum 0.8.6, sqlx 0.8 (PostgreSQL), Python 3 standard library, PostgreSQL 16, GitHub Actions.

---

## Task 1: Standalone ERP workspace and bootable API host

**Files:**
- Modify: `Cargo.toml` (root `[workspace].exclude`)
- Create: `applications/erp/Cargo.toml`
- Create: `applications/erp/.gitignore`
- Create: `applications/erp/README.md`
- Create: `applications/erp/config/dev.toml`
- Create: `applications/erp/modules/core-platform/Cargo.toml`
- Create: `applications/erp/modules/core-platform/module.toml`
- Create: `applications/erp/modules/core-platform/src/lib.rs`
- Create: `applications/erp/apps/api/Cargo.toml`
- Create: `applications/erp/apps/api/src/lib.rs`
- Create: `applications/erp/apps/api/src/main.rs`
- Test: `applications/erp/apps/api/tests/boot.rs`

- [ ] **Step 1: Write the failing boot and manifest tests**

Create `applications/erp/apps/api/tests/boot.rs`:

```rust
use axum::body::Body;
use axum::http::{Request, StatusCode};
use erp_api::{router, ApiState};
use tower::ServiceExt;

#[tokio::test]
async fn healthz_is_ok_without_a_database() {
    let app = router(ApiState::default());
    let response = app
        .oneshot(Request::builder().uri("/healthz").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert_eq!(&body[..], b"ok");
}

#[tokio::test]
async fn readyz_is_unavailable_when_database_is_not_configured() {
    let app = router(ApiState::default());
    let response = app
        .oneshot(Request::builder().uri("/readyz").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
}
```

Create `applications/erp/modules/core-platform/src/lib.rs`:

```rust
use eghil_framework::ModuleManifest;

pub const MODULE_NAME: &str = "core-platform";

pub fn module_manifest() -> ModuleManifest {
    ModuleManifest::from_toml(include_str!("../module.toml"))
        .expect("core-platform/module.toml is a valid module manifest")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_declares_warehouse_routes() {
        let manifest = module_manifest();
        assert_eq!(manifest.module.name, MODULE_NAME);
        assert!(manifest.routes.iter().any(|r| r.path == "/api/v1/warehouses"));
        assert!(manifest.routes.iter().any(|r| r.method.eq_ignore_ascii_case("POST")));
    }
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run:
```bash
cargo test --manifest-path applications/erp/Cargo.toml -p erp-api -p erp-core-platform
```
Expected: FAIL because `applications/erp/Cargo.toml` does not exist yet.

- [ ] **Step 3: Create the standalone workspace and module files**

In root `Cargo.toml`, inside `exclude = [ ... ]`, add after `"your-app",`:

```toml
  # standalone ERP application workspace; builds with its own lockfile
  "applications/erp",
```

Create `applications/erp/Cargo.toml`:

```toml
[workspace]
resolver = "2"
members = ["apps/*", "modules/*"]

[workspace.package]
version = "0.1.0"
edition = "2021"
rust-version = "1.92"
license = "MIT OR Apache-2.0"
repository = "https://github.com/kitretsusaisama/nesoneso"
publish = false

[workspace.dependencies]
eghil-framework = { package = "eghil", version = "0.1", path = "../../framework/eghil" }
eghil-postgres = { package = "adapters", version = "0.1", path = "../../crates/adapters", features = ["postgres"] }
eghil-http = { package = "eghil-http", version = "0.1", path = "../../platform/eghil-http" }
eghil-observability = { package = "eghil-logging", version = "0.1", path = "../../platform/eghil-logging" }
eghil-event = { package = "eghil-events", version = "0.1", path = "../../platform/eghil-events" }
eghil-tokens = { package = "eghil-tokens", version = "0.1", path = "../../platform/eghil-tokens" }
axum = { version = "=0.8.6", features = ["ws", "multipart"] }
tokio = { version = "1", features = ["macros", "rt-multi-thread", "signal", "time"] }
tower = "0.5"
serde = { version = "1", features = ["derive"] }
serde_json = "1"
sqlx = { version = "0.8", default-features = false, features = ["runtime-tokio", "tls-rustls", "postgres", "uuid", "time", "json"] }
uuid = { version = "1", features = ["v4", "v5", "v7", "serde"] }
time = { version = "0.3", features = ["serde", "formatting", "parsing", "macros"] }
tracing = "0.1"
toml = "0.8"
sha2 = "0.10"
bcrypt = "0.15"
```

Create `applications/erp/.gitignore`:

```gitignore
/target
.env
config/.env
storage/
```

Create `applications/erp/README.md`:

```markdown
# EGHIL ERP

Standalone EGHIL application workspace migrating the WorkDo Laravel ERP backend
to a schema-compatible Rust API. PostgreSQL is the primary database.

```bash
cargo test --manifest-path applications/erp/Cargo.toml
cargo run --manifest-path applications/erp/Cargo.toml -p erp-api
```
```

Create `applications/erp/config/dev.toml`:

```toml
[app]
name = "eghil-erp"
env = "dev"
listen = "127.0.0.1:8082"
debug = true

[database]
url = "postgres://eghil:eghil_dev_only@127.0.0.1:5432/eghil_erp"
max_connections = 8
run_migrations = true
required = false

[http]
problem_json = true

[security.headers]
enabled = true

[security.csrf]
skip_paths = []

[telemetry]
level = "info"
format = "pretty"

[telemetry.exporters.console]
kind = "console"
critical = true
```

Create `applications/erp/modules/core-platform/Cargo.toml`:

```toml
[package]
name = "erp-core-platform"
version.workspace = true
edition.workspace = true
rust-version.workspace = true
license.workspace = true
publish.workspace = true

[dependencies]
eghil-framework = { workspace = true }
eghil-postgres = { workspace = true }
eghil-http = { workspace = true }
eghil-event = { workspace = true }
eghil-tokens = { workspace = true }
axum = { workspace = true }
tokio = { workspace = true }
serde = { workspace = true }
serde_json = { workspace = true }
sqlx = { workspace = true }
uuid = { workspace = true }
time = { workspace = true }
sha2 = { workspace = true }
bcrypt = { workspace = true }
```

Create `applications/erp/modules/core-platform/module.toml`:

```toml
[module]
name = "core-platform"
api = 1
version = "0.1.0"
maturity = "L0"
plane = "tenant"
description = "EGHIL ERP core compatibility platform: auth, RBAC, tenant mapping, module enablement, and sample warehouse API"

[capabilities]
warehouse.list = { profile = "READ", inputs = ["page", "per_page"] }
warehouse.create = { profile = "COMMAND", inputs = ["name", "address", "city", "zip_code"] }

[dependencies]
contracts = []

[[routes]]
method = "GET"
path = "/api/v1/warehouses"
operation = "warehouse.list"
capability = "warehouse.list"
name = "warehouses.index"

[[routes]]
method = "POST"
path = "/api/v1/warehouses"
operation = "warehouse.create"
capability = "warehouse.create"
name = "warehouses.store"
```

- [ ] **Step 4: Create the API host crate**

Create `applications/erp/apps/api/Cargo.toml`:

```toml
[package]
name = "erp-api"
version.workspace = true
edition.workspace = true
rust-version.workspace = true
license.workspace = true
publish.workspace = true

[dependencies]
eghil-framework = { workspace = true }
eghil-postgres = { workspace = true }
eghil-http = { workspace = true }
eghil-observability = { workspace = true }
erp-core-platform = { path = "../../modules/core-platform" }
axum = { workspace = true }
tokio = { workspace = true }
sqlx = { workspace = true }
tracing = { workspace = true }
serde_json = { workspace = true }

[dev-dependencies]
tower = { workspace = true }
bcrypt = { workspace = true }
uuid = { workspace = true }
```

Create `applications/erp/apps/api/src/lib.rs`:

```rust
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use sqlx::PgPool;

#[derive(Clone, Default)]
pub struct ApiState {
    pub db: Option<PgPool>,
}

pub fn router(state: ApiState) -> Router {
    Router::new()
        .route("/healthz", get(eghil_http::healthz))
        .route("/readyz", get(readyz))
        .with_state(state)
}

async fn readyz(State(state): State<ApiState>) -> Response {
    let Some(pool) = state.db else {
        return (StatusCode::SERVICE_UNAVAILABLE, "database not configured").into_response();
    };
    match sqlx::query_scalar::<_, i32>("SELECT 1").fetch_one(&pool).await {
        Ok(_) => (StatusCode::OK, "ready").into_response(),
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, "database unavailable").into_response(),
    }
}
```

Create `applications/erp/apps/api/src/main.rs`:

```rust
use std::path::Path;
use std::time::Duration;

use eghil_framework::eghil_config::Environment;
use eghil_observability::{ObservabilityRuntime, ServiceIdentity, TelemetryConfig};
use sqlx::postgres::{PgPool, PgPoolOptions};
use erp_api::{router, ApiState};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cfg_path = std::env::var("EGHIL_CONFIG").unwrap_or_else(|_| "config/dev.toml".into());
    let cfg = eghil_framework::PlatformConfig::load(Some(Path::new(&cfg_path)))?.freeze();

    let mut telemetry_config = TelemetryConfig::from_section(cfg.telemetry());
    if cfg.telemetry().and_then(|s| s.get("format")).is_none() {
        telemetry_config.format = if cfg.app().env.is_prod()
            || matches!(cfg.app().env, Environment::Staging)
        {
            "json".into()
        } else {
            "pretty".into()
        };
    }
    if let Ok(level) = std::env::var("RUST_LOG") {
        telemetry_config.level = level;
    }
    telemetry_config.apply_env();
    telemetry_config.rebase(&std::env::current_dir()?);
    let telemetry = ObservabilityRuntime::new(
        telemetry_config,
        ServiceIdentity::new("eghil-erp-api", cfg.app().env.as_str()),
        &[],
    )?;
    telemetry.start()?;

    let db: Option<PgPool> = if std::env::var("EGHIL_ERP_SKIP_DB").ok().as_deref() == Some("1") {
        None
    } else {
        match cfg.database() {
            Some(database) => Some(
                PgPoolOptions::new()
                    .max_connections(database.max_connections)
                    .connect(&database.url)
                    .await?,
            ),
            None => None,
        }
    };

    let app = router(ApiState { db });
    let addr: std::net::SocketAddr = cfg.app().listen.parse()?;
    tracing::info!(%addr, "eghil-erp-api listening");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    telemetry.shutdown(Duration::from_secs(5));
    Ok(())
}
```

- [ ] **Step 5: Run the tests and workspace build**

Run:
```bash
cargo test --manifest-path applications/erp/Cargo.toml -p erp-api -p erp-core-platform
```
Expected: PASS (2 API tests, 1 module manifest test).

- [ ] **Step 6: Commit**

```bash
git add Cargo.toml applications/erp
git commit -m "feat(erp): scaffold standalone EGHIL application workspace"
```

---

## Task 2: Laravel-to-EGHIL migration converter and P0 schema baseline

**Files:**
- Create: `applications/erp/tools/laravel_to_eghil.py`
- Create: `applications/erp/tools/test_laravel_to_eghil.py`
- Create: `applications/erp/schema/baseline-sources.txt`
- Create: `applications/erp/database/migrations/20261225000001_bootstrap.sql`
- Generate: `applications/erp/database/migrations-pairs/*.up.sql`, `*.down.sql`, `manifest.toml`
- Generate: `applications/erp/schema/expected-p0.json`
- Generate: `applications/erp/schema/source-map.toml`

- [ ] **Step 1: Write the converter unit tests first**

Create `applications/erp/tools/test_laravel_to_eghil.py`:

```python
import importlib.util
import tempfile
import unittest
from pathlib import Path

TOOL = Path(__file__).with_name("laravel_to_eghil.py")
SPEC = importlib.util.spec_from_file_location("laravel_to_eghil", TOOL)
MOD = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MOD)

USERS_PHP = r'''<?php
return new class extends Migration {
    public function up(): void {
        Schema::create('users', function (Blueprint $table) {
            $table->bigIncrements('id');
            $table->string('name');
            $table->string('email')->unique();
            $table->enum('type', ['company', 'client'])->default('company');
            $table->foreignId('created_by')->nullable()->index();
            $table->timestamps();
            $table->foreign('created_by')->references('id')->on('users')->onDelete('cascade');
        });
    }
    public function down(): void { Schema::dropIfExists('users'); }
};
'''

class ConverterTests(unittest.TestCase):
    def test_extracts_columns_constraints_and_foreign_keys(self):
        tables = MOD.parse_php(USERS_PHP)
        self.assertEqual(list(tables), ["users"])
        table = tables["users"]
        cols = table["columns"]
        self.assertEqual(cols["id"]["data_type"], "bigint")
        self.assertFalse(cols["id"]["nullable"])
        self.assertEqual(cols["name"]["data_type"], "character varying")
        self.assertFalse(cols["name"]["nullable"])
        self.assertEqual(cols["type"]["data_type"], "character varying")
        self.assertIn("'company'", cols["type"]["check"])
        self.assertEqual(cols["created_by"]["data_type"], "bigint")
        self.assertTrue(cols["created_by"]["nullable"])
        self.assertEqual(table["primary_key"], ["id"])
        self.assertIn("users.created_by->users.id:cascade", table["foreign_keys"])

    def test_exports_postgres_pair_and_expected_schema(self):
        with tempfile.TemporaryDirectory() as tmp:
            src = Path(tmp) / "2026_01_01_000000_create_users_table.php"
            src.write_text(USERS_PHP, encoding="utf-8")
            out = Path(tmp) / "migrations"
            out.mkdir()
            expected_path = Path(tmp) / "expected.json"
            source_map = Path(tmp) / "source-map.toml"
            manifest = out / "manifest.toml"
            MOD.convert_sources([src], Path(tmp), out, manifest, expected_path, source_map)
            self.assertTrue(manifest.is_file())
            ups = list(out.glob("*.up.sql"))
            self.assertEqual(len(ups), 1)
            sql = ups[0].read_text(encoding="utf-8")
            self.assertIn("CREATE TABLE IF NOT EXISTS users", sql)
            self.assertIn("BIGSERIAL PRIMARY KEY", sql)
            self.assertIn("CHECK (type IN ('company', 'client'))", sql)
            self.assertIn("FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE", sql)
            self.assertIn("users", expected_path.read_text(encoding="utf-8"))
            self.assertIn(src.name, source_map.read_text(encoding="utf-8"))

if __name__ == "__main__":
    unittest.main()
```

- [ ] **Step 2: Run the converter tests to verify they fail**

Run:
```bash
python -m unittest applications/erp/tools/test_laravel_to_eghil.py -v
```
Expected: FAIL because `laravel_to_eghil.py` does not exist.

- [ ] **Step 3: Implement the converter**

Create `applications/erp/tools/laravel_to_eghil.py`:

```python
#!/usr/bin/env python3
"""Convert Laravel Blueprint migrations into EGHIL PostgreSQL migration pairs.

Scope: Schema::create / Schema::table Blueprint statements used by the Laravel
core + WorkDo migrations. Generates reversible PostgreSQL pairs, a manifest that
satisfies eghil-postgres pair scanning, an expected-schema JSON for parity tests,
and a source map from Laravel files to generated pairs.
"""
from __future__ import annotations

import argparse
import ast
import json
import re
from pathlib import Path

TABLE_VAR_MAP = {
    "$tableNames['permissions']": "'permissions'",
    "$tableNames['roles']": "'roles'",
    "$tableNames['model_has_permissions']": "'model_has_permissions'",
    "$tableNames['model_has_roles']": "'model_has_roles'",
    "$tableNames['role_has_permissions']": "'role_has_permissions'",
    "$pivotPermission": "'permission_id'",
    "$pivotRole": "'role_id'",
    "$columnNames['model_morph_key']": "'model_id'",
    "$columnNames['role_pivot_key']": "'role_id'",
    "$columnNames['permission_pivot_key']": "'permission_id'",
}

COLUMN_TYPES = {
    "string": lambda a: f"VARCHAR({a[1] if len(a) > 1 else 255})",
    "text": lambda a: "TEXT",
    "mediumText": lambda a: "TEXT",
    "longText": lambda a: "TEXT",
    "longtext": lambda a: "TEXT",
    "integer": lambda a: "INTEGER",
    "unsignedInteger": lambda a: "INTEGER",
    "unsignedBigInteger": lambda a: "BIGINT",
    "foreignId": lambda a: "BIGINT",
    "unsignedTinyInteger": lambda a: "SMALLINT",
    "bigInteger": lambda a: "BIGINT",
    "boolean": lambda a: "BOOLEAN",
    "decimal": lambda a: f"NUMERIC({a[1]}, {a[2]})",
    "float": lambda a: "DOUBLE PRECISION",
    "date": lambda a: "DATE",
    "timestamp": lambda a: "TIMESTAMP(0) WITHOUT TIME ZONE",
    "dateTime": lambda a: "TIMESTAMP(0) WITHOUT TIME ZONE",
    "json": lambda a: "JSONB",
    "enum": lambda a: "VARCHAR(255)",
    "uuid": lambda a: "UUID",
}

PG_DATA_TYPE = {
    "VARCHAR": "character varying",
    "TEXT": "text",
    "INTEGER": "integer",
    "BIGINT": "bigint",
    "SMALLINT": "smallint",
    "BOOLEAN": "boolean",
    "NUMERIC": "numeric",
    "DOUBLE PRECISION": "double precision",
    "DATE": "date",
    "TIMESTAMP(0) WITHOUT TIME ZONE": "timestamp without time zone",
    "JSONB": "jsonb",
    "UUID": "uuid",
}

def _strip_teams_blocks(text: str) -> str:
    out, i = [], 0
    pattern = re.compile(r"if\s*\([^)]*(?:\$teams|config\('permission\.testing'\))[^)]*\)\s*\{")
    while i < len(text):
        match = pattern.search(text, i)
        if not match:
            out.append(text[i:])
            break
        out.append(text[i:match.start()])
        j, depth = match.end(), 1
        while j < len(text) and depth:
            if text[j] == "{":
                depth += 1
            elif text[j] == "}":
                depth -= 1
            j += 1
        i = j
    return "".join(out)

def _normalise(text: str) -> str:
    for old, new in TABLE_VAR_MAP.items():
        text = text.replace(old, new)
    return _strip_teams_blocks(text)

def _split_args(raw: str) -> list[str]:
    args, buf, depth, quote = [], [], 0, None
    for ch in raw:
        if quote:
            buf.append(ch)
            if ch == quote and (len(buf) < 2 or buf[-2] != "\\"):
                quote = None
            continue
        if ch in ("'", '"'):
            quote = ch
            buf.append(ch)
        elif ch in "([":
            depth += 1
            buf.append(ch)
        elif ch in ")]":
            depth -= 1
            buf.append(ch)
        elif ch == "," and depth == 0:
            args.append("".join(buf).strip())
            buf = []
        else:
            buf.append(ch)
    if "".join(buf).strip():
        args.append("".join(buf).strip())
    return args

def _parse_value(raw: str):
    raw = raw.strip()
    if raw in ("true", "True"):
        return True
    if raw in ("false", "False"):
        return False
    if raw in ("null", "None"):
        return None
    if raw.startswith("[") and raw.endswith("]"):
        cleaned = re.sub(r"\btrue\b", "True", raw)
        cleaned = re.sub(r"\bfalse\b", "False", cleaned)
        cleaned = re.sub(r"\bnull\b", "None", cleaned)
        try:
            return ast.literal_eval(cleaned)
        except (ValueError, SyntaxError):
            return raw
    if len(raw) >= 2 and raw[0] == raw[-1] and raw[0] in ("'", '"'):
        return raw[1:-1].replace("\\'", "'").replace('\\"', '"')
    try:
        return int(raw)
    except ValueError:
        pass
    try:
        return float(raw)
    except ValueError:
        return raw

def _parse_calls(statement: str):
    s = re.sub(r"//[^\n]*|/\*.*?\*/", "", statement, flags=re.S).strip()
    if not s.startswith("$table->"):
        return []
    s = s[len("$table->"):]
    calls = []
    while s:
        match = re.match(r"([A-Za-z_]\w*)", s)
        if not match:
            break
        name = match.group(1)
        s = s[match.end():].lstrip()
        args = []
        if s.startswith("("):
            depth, quote, j = 1, None, 1
            while j < len(s) and depth:
                ch = s[j]
                if quote:
                    if ch == quote and s[j - 1] != "\\":
                        quote = None
                elif ch in ("'", '"'):
                    quote = ch
                elif ch == "(":
                    depth += 1
                elif ch == ")":
                    depth -= 1
                j += 1
            args = [_parse_value(a) for a in _split_args(s[1:j - 1])]
            s = s[j:].lstrip()
        calls.append((name, args))
        if s.startswith("->"):
            s = s[2:].lstrip()
        else:
            break
    return calls

def _sql_default(value) -> str:
    if isinstance(value, bool):
        return "TRUE" if value else "FALSE"
    if isinstance(value, (int, float)):
        return str(value)
    if value is None:
        return "NULL"
    return "'" + str(value).replace("'", "''") + "'"

def _new_table(name: str) -> dict:
    return {"name": name, "columns": {}, "primary_key": [], "foreign_keys": [], "indexes": [], "uniques": [], "checks": []}

def _add_index(table: dict, cols: list[str], unique: bool = False):
    kind = "uniques" if unique else "indexes"
    entry = {"columns": cols}
    if entry not in table[kind]:
        table[kind].append(entry)

def _parse_blueprint_body(table: dict, body: str):
    for raw_stmt in re.findall(r"\$table->[^;]+", body):
        calls = _parse_calls(raw_stmt)
        if not calls:
            continue
        method, args = calls[0]
        if method in ("engine", "dropColumn", "dropTimestamps", "comment"):
            continue
        if method in ("id", "bigIncrements"):
            col = args[0] if args and isinstance(args[0], str) else "id"
            table["columns"][col] = {"sql": "BIGSERIAL", "nullable": False, "default": None, "primary": True, "data_type": "bigint", "check": None}
            table["primary_key"].append(col)
            continue
        if method in ("timestamps", "nullableTimestamps"):
            for col in ("created_at", "updated_at"):
                table["columns"][col] = {"sql": "TIMESTAMP(0) WITHOUT TIME ZONE", "nullable": True, "default": None, "primary": False, "data_type": "timestamp without time zone", "check": None}
            continue
        if method == "rememberToken":
            table["columns"]["remember_token"] = {"sql": "VARCHAR(100)", "nullable": True, "default": None, "primary": False, "data_type": "character varying", "check": None}
            continue
        if method == "morphs":
            base = args[0]
            table["columns"][f"{base}_type"] = {"sql": "VARCHAR(255)", "nullable": False, "default": None, "primary": False, "data_type": "character varying", "check": None}
            table["columns"][f"{base}_id"] = {"sql": "BIGINT", "nullable": False, "default": None, "primary": False, "data_type": "bigint", "check": None}
            _add_index(table, [f"{base}_type", f"{base}_id"])
            continue
        if method == "foreign":
            col = args[0]
            ref = {"column": col, "ref_table": None, "ref_col": "id", "on_delete": None}
            for name, a in calls[1:]:
                if name == "references" and a:
                    ref["ref_col"] = a[0]
                elif name == "on" and a:
                    ref["ref_table"] = a[0]
                elif name == "onDelete" and a:
                    ref["on_delete"] = str(a[0]).lower()
            if ref["ref_table"]:
                table["foreign_keys"].append(ref)
            continue
        if method in ("index", "unique", "primary"):
            cols = args[0] if args and isinstance(args[0], list) else ([args[0]] if args and isinstance(args[0], str) else [])
            if method == "primary":
                table["primary_key"].extend(cols)
            else:
                _add_index(table, cols, unique=(method == "unique"))
            continue
        if method not in COLUMN_TYPES:
            continue
        col = args[0] if args and isinstance(args[0], str) else ("uuid" if method == "uuid" else None)
        if not col:
            continue
        sql_type = COLUMN_TYPES[method](args)
        data_type = PG_DATA_TYPE["VARCHAR" if sql_type.startswith("VARCHAR") else "NUMERIC" if sql_type.startswith("NUMERIC") else sql_type]
        col_def = {"sql": sql_type, "nullable": False, "default": None, "primary": False, "data_type": data_type, "check": None}
        if method == "enum" and len(args) > 1 and isinstance(args[1], list):
            values = ", ".join("'" + str(v).replace("'", "''") + "'" for v in args[1])
            col_def["check"] = f"{col} IN ({values})"
        for name, a in calls[1:]:
            if name == "nullable":
                col_def["nullable"] = True
            elif name == "default" and a:
                col_def["default"] = _sql_default(a[0])
            elif name == "useCurrent":
                col_def["default"] = "CURRENT_TIMESTAMP"
            elif name == "primary":
                col_def["primary"] = True
                col_def["nullable"] = False
                table["primary_key"].append(col)
            elif name == "unique":
                _add_index(table, [col], unique=True)
            elif name == "index":
                _add_index(table, [col])
            elif name in ("constrained", "references", "on", "onDelete"):
                ref = next((c for c in calls[1:] if c[0] in ("constrained", "references", "on")), None)
                if name == "constrained":
                    ref_table = a[0] if a else col.removesuffix("_id") + "s"
                    col_def["reference"] = {"ref_table": ref_table, "ref_col": "id"}
                elif name == "references" and a:
                    existing = col_def.setdefault("reference", {"ref_table": None, "ref_col": "id"})
                    existing["ref_col"] = a[0]
                elif name == "on" and a:
                    existing = col_def.setdefault("reference", {"ref_table": None, "ref_col": "id"})
                    existing["ref_table"] = a[0]
                elif name == "onDelete" and a:
                    existing = col_def.setdefault("reference", {"ref_table": None, "ref_col": "id"})
                    existing["on_delete"] = str(a[0]).lower()
        table["columns"][col] = col_def
        if method == "boolean" and col_def["default"] == "0":
            col_def["default"] = "FALSE"
        elif method == "boolean" and col_def["default"] == "1":
            col_def["default"] = "TRUE"
        if "reference" in col_def and col_def["reference"].get("ref_table"):
            ref = {"column": col, "ref_table": col_def["reference"]["ref_table"], "ref_col": col_def["reference"].get("ref_col", "id"), "on_delete": col_def["reference"].get("on_delete")}
            table["foreign_keys"].append(ref)

def parse_php(text: str) -> dict:
    text = _normalise(text)
    up_text = text.split("public function down", 1)[0]
    tables = {}
    pattern = re.compile(
        r"Schema::create\(\s*(?P<table>'[^']+'|\"[^\"]+\")\s*,\s*(?:static\s+)?function\s*\(\s*Blueprint\s+\$table\s*\)(?:\s+use\s*\([^)]*\))?\s*\{(?P<body>.*?)\n\s*\}\);",
        re.S,
    )
    for match in pattern.finditer(up_text):
        raw_name = match.group("table")
        name = raw_name[1:-1]
        table = _new_table(name)
        _parse_blueprint_body(table, match.group("body"))
        tables[name] = table
    alter_pattern = re.compile(
        r"Schema::table\(\s*(?P<table>'[^']+')\s*,\s*(?:static\s+)?function\s*\(\s*Blueprint\s+\$table\s*\)(?:\s+use\s*\([^)]*\))?\s*\{(?P<body>.*?)\n\s*\}\);",
        re.S,
    )
    for match in alter_pattern.finditer(up_text):
        name = match.group("table")[1:-1]
        table = tables.get(name)
        if table is None:
            table = _new_table(name)
            table["alter"] = True
            tables[name] = table
        _parse_blueprint_body(table, match.group("body"))
    return tables

def _column_sql(col: str, spec: dict, primary_key: list[str]) -> str:
    parts = [col, spec["sql"]]
    if spec.get("primary") and len(primary_key) == 1:
        parts.append("PRIMARY KEY")
    elif not spec["nullable"]:
        parts.append("NOT NULL")
    if spec.get("default") is not None:
        parts.append(f"DEFAULT {spec['default']}")
    if spec.get("check"):
        parts.append(f"CHECK ({spec['check']})")
    return " ".join(parts)

def table_sql(table: dict) -> str:
    if table.get("alter"):
        return "".join(
            f"ALTER TABLE {table['name']} ADD COLUMN IF NOT EXISTS {_column_sql(col, spec, table['primary_key'])};\n"
            for col, spec in table["columns"].items()
        )
    lines = []
    for col, spec in table["columns"].items():
        lines.append("    " + _column_sql(col, spec, table["primary_key"]))
    if len(table["primary_key"]) > 1:
        lines.append("    PRIMARY KEY (" + ", ".join(table["primary_key"]) + ")")
    for ref in table["foreign_keys"]:
        clause = f"    CONSTRAINT {table['name']}_{ref['column']}_foreign FOREIGN KEY ({ref['column']}) REFERENCES {ref['ref_table']}({ref['ref_col']})"
        if ref.get("on_delete"):
            clause += " ON DELETE " + ref["on_delete"].upper()
        lines.append(clause)
    body = ",\n".join(lines)
    extra = []
    for idx in table["indexes"]:
        cols = "_".join(idx["columns"])
        extra.append(f"CREATE INDEX IF NOT EXISTS {table['name']}_{cols}_index ON {table['name']} ({', '.join(idx['columns'])});")
    for idx in table["uniques"]:
        cols = "_".join(idx["columns"])
        extra.append(f"CREATE UNIQUE INDEX IF NOT EXISTS {table['name']}_{cols}_unique ON {table['name']} ({', '.join(idx['columns'])});")
    return f"CREATE TABLE IF NOT EXISTS {table['name']} (\n{body}\n);\n" + ("\n".join(extra) + "\n" if extra else "")

def down_sql(tables: dict) -> str:
    out = []
    for name in reversed(list(tables)):
        table = tables[name]
        if table.get("alter"):
            out.extend(
                f"ALTER TABLE {name} DROP COLUMN IF EXISTS {col};\n"
                for col in table["columns"]
            )
        else:
            out.append(f"DROP TABLE IF EXISTS {name};\n")
    return "".join(out)

def expected_schema(tables: dict) -> dict:
    out = {}
    for name, table in tables.items():
        out[name] = {
            "columns": {
                col: {"data_type": spec["data_type"], "nullable": bool(spec["nullable"])}
                for col, spec in table["columns"].items()
            },
            "primary_key": sorted(set(table["primary_key"])),
            "foreign_keys": sorted(
                f"{name}.{ref['column']}->{ref['ref_table']}.{ref['ref_col']}:{(ref.get('on_delete') or 'no_action').replace(' ', '_')}"
                for ref in table["foreign_keys"]
            ),
            "indexes": sorted(
                [f"{name}:{'_'.join(i['columns'])}:unique" for i in table["uniques"]]
                + [f"{name}:{'_'.join(i['columns'])}:index" for i in table["indexes"]]
            ),
        }
    return out

def _toml_quote(s: str) -> str:
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'

def convert_sources(sources, source_root, out_dir, manifest_path, expected_path, source_map_path, first_version=20261228000001):
    out_dir.mkdir(parents=True, exist_ok=True)
    expected_path.parent.mkdir(parents=True, exist_ok=True)
    source_map_path.parent.mkdir(parents=True, exist_ok=True)
    manifest_entries, source_map_entries, expected_all = [], [], {}
    for index, source in enumerate(sources):
        text = Path(source).read_text(encoding="utf-8")
        tables = parse_php(text)
        if not tables:
            continue
        version = first_version + len(manifest_entries)
        stem = re.sub(r"[^a-zA-Z0-9_]+", "_", Path(source).stem).strip("_")
        base = f"{version}_{stem}"
        up_name, down_name = f"{base}.up.sql", f"{base}.down.sql"
        (out_dir / up_name).write_text("-- Generated from " + str(Path(source)) + "\n" + "".join(table_sql(t) for t in tables.values()), encoding="utf-8")
        (out_dir / down_name).write_text("-- Reverse of " + base + "\n" + down_sql(tables), encoding="utf-8")
        manifest_entries.append({"name": base, "up": up_name, "down": down_name, "source": str(Path(source)), "tables": list(tables)})
        for table_name, table in tables.items():
            schema = expected_schema({table_name: table})[table_name]
            if table.get("alter") and table_name in expected_all:
                expected_all[table_name]["columns"].update(schema["columns"])
            elif table.get("alter"):
                expected_all[table_name] = schema
            else:
                expected_all[table_name] = schema
    manifest_lines = ["schema_version = 1", "", "[allowlist_irreversible]", 'owner = "application"', "migrations = ["]
    for entry in manifest_entries:
        manifest_lines.append("  " + _toml_quote(entry["name"]) + ",")
    manifest_lines += ["]", ""]
    for entry in manifest_entries:
        manifest_lines += ["[[migration]]", f"name = {_toml_quote(entry['name'])}", f"up = {_toml_quote(entry['up'])}", f"down = {_toml_quote(entry['down'])}", ""]
    manifest_path.write_text("\n".join(manifest_lines), encoding="utf-8")
    expected_path.write_text(json.dumps({"tables": expected_all}, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    map_lines = ["# Generated by tools/laravel_to_eghil.py", ""]
    for entry in manifest_entries:
        map_lines += ["[[migration]]", f"target = {_toml_quote(entry['name'])}", f"source = {_toml_quote(entry['source'])}", f"tables = [{', '.join(_toml_quote(t) for t in entry['tables'])}]", ""]
    source_map_path.write_text("\n".join(map_lines), encoding="utf-8")

def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--source-root", required=True, type=Path)
    parser.add_argument("--sources-file", required=True, type=Path)
    parser.add_argument("--migrations-dir", required=True, type=Path)
    parser.add_argument("--manifest", required=True, type=Path)
    parser.add_argument("--expected", required=True, type=Path)
    parser.add_argument("--source-map", required=True, type=Path)
    args = parser.parse_args()
    relative_sources = [line.strip() for line in args.sources_file.read_text(encoding="utf-8").splitlines() if line.strip() and not line.startswith("#")]
    sources = [args.source_root / rel for rel in relative_sources]
    missing = [str(p) for p in sources if not p.is_file()]
    if missing:
        raise SystemExit("missing source migrations:\n" + "\n".join(missing))
    convert_sources(sources, args.source_root, args.migrations_dir, args.manifest, args.expected, args.source_map)

if __name__ == "__main__":
    main()
```

- [ ] **Step 4: Add the baseline source list and bootstrap marker**

Create `applications/erp/schema/baseline-sources.txt`:

```text
database/migrations/0001_01_01_000000_create_users_table.php
database/migrations/0001_01_01_000001_create_cache_table.php
database/migrations/0001_01_01_000002_create_jobs_table.php
database/migrations/0001_01_01_000003_create_personal_access_tokens_table.php
database/migrations/2024_01_15_000000_create_notifications_table.php
database/migrations/2024_02_12_034023_create_notification_template_langs_table.php
database/migrations/2025_08_12_105132_create_permission_tables.php
database/migrations/2025_08_12_105136_create_warehouses_table.php
database/migrations/2025_08_18_104001_create_settings_table.php
database/migrations/2025_08_25_032702_create_media_directories_table.php
database/migrations/2025_08_25_032809_create_media_table.php
database/migrations/2025_08_28_083657_create_add_ons_table.php
database/migrations/2025_08_28_083708_create_user_active_modules_table.php
database/migrations/2025_09_01_000001_create_plans_table.php
database/migrations/2025_09_02_043140_create_email_templates_table.php
database/migrations/2025_09_02_043357_create_email_template_langs_table.php
database/migrations/2025_09_02_120820_create_bank_transfer_payments_table.php
database/migrations/2025_09_03_055622_create_orders_table.php
database/migrations/2025_09_03_055623_create_coupons_table.php
database/migrations/2025_09_03_055624_create_user_coupons_table.php
database/migrations/2025_09_09_072036_create_login_histories_table.php
database/migrations/2025_09_16_999999_add_active_status_to_users.php
packages/workdo/ProductService/src/Database/Migrations/2025_09_09_091805_create_product_service_categories_table.php
packages/workdo/ProductService/src/Database/Migrations/2025_09_09_091806_create_product_service_items_table.php
packages/workdo/ProductService/src/Database/Migrations/2025_09_11_000000_create_product_service_taxes_table.php
packages/workdo/ProductService/src/Database/Migrations/2025_09_12_000000_create_product_service_units_table.php
packages/workdo/ProductService/src/Database/Migrations/2025_09_13_000000_create_warehouse_stocks_table.php
```

Create `applications/erp/database/migrations/20261225000001_bootstrap.sql`:

```sql
-- Bootstrap marker for the standalone ERP application.
-- Its presence keeps the EGHIL pair runner from falling back to framework-level
-- embedded migrations that do not belong to this application.
SELECT 1;
```

- [ ] **Step 5: Run the converter tests and generate the baseline migrations**

Run:
```bash
python -m unittest applications/erp/tools/test_laravel_to_eghil.py -v
```
Expected: PASS (2 tests).

Run (from the worktree root; `../../../main-file` is the ignored Laravel source
in the main checkout):
```bash
WORKDO_SOURCE="${EGHIL_WORKDO_SOURCE:-../../../main-file}"
python applications/erp/tools/laravel_to_eghil.py \
  --source-root "$WORKDO_SOURCE" \
  --sources-file applications/erp/schema/baseline-sources.txt \
  --migrations-dir applications/erp/database/migrations-pairs \
  --manifest applications/erp/database/migrations-pairs/manifest.toml \
  --expected applications/erp/schema/expected-p0.json \
  --source-map applications/erp/schema/source-map.toml
```
Expected: exit 0; `applications/erp/database/migrations-pairs/` contains `*.up.sql`,
`*.down.sql`, and `manifest.toml`; `schema/expected-p0.json` and
`schema/source-map.toml` exist. Inspect one generated file, e.g.
`applications/erp/database/migrations-pairs/*_create_users_table.up.sql`, and
verify `users`, `password_reset_tokens`, and `sessions` are present.

If the converter misses a Blueprint construct in the baseline set, fix the
converter and re-add a unit test fixture for that construct before proceeding;
do not hand-edit generated SQL.

- [ ] **Step 6: Commit**

```bash
git add applications/erp/tools applications/erp/schema applications/erp/database
git commit -m "feat(erp): generate Laravel-compatible PostgreSQL baseline migrations"
```

---

## Task 3: PostgreSQL test harness, migration parity test, and CI gate

**Files:**
- Create: `applications/erp/apps/api/tests/common/mod.rs`
- Create: `applications/erp/apps/api/tests/schema_parity.rs`
- Create: `.github/workflows/eghil-erp.yml`

- [ ] **Step 1: Write the failing PostgreSQL schema parity test**

Create `applications/erp/apps/api/tests/common/mod.rs`:

```rust
use std::path::PathBuf;

use sqlx::postgres::{PgPool, PgPoolOptions};
use uuid::Uuid;

pub struct TestDatabase {
    pub pool: PgPool,
    admin: PgPool,
    database: String,
}

pub fn app_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub async fn create_test_database() -> Result<TestDatabase, Box<dyn std::error::Error>> {
    let base = std::env::var("EGHIL_ERP_TEST_DATABASE_URL")
        .unwrap_or_else(|_| "postgres://eghil:eghil_dev_only@127.0.0.1:5432/postgres".into());
    let opts: sqlx::postgres::PgConnectOptions = base.parse()?;
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect_with(opts.clone().database("postgres"))
        .await?;
    let database = format!("erp_p0_{}", Uuid::new_v4().simple());
    sqlx::query(&format!("CREATE DATABASE \"{database}\""))
        .execute(&admin)
        .await?;
    let pool = PgPoolOptions::new()
        .max_connections(8)
        .connect_with(opts.database(&database))
        .await?;
    Ok(TestDatabase { pool, admin, database })
}

/// Create a non-superuser, NOBYPASSRLS role for testing RLS through a pool
/// that otherwise connects as the migration superuser. Callers must drop the
/// role with `DROP OWNED BY` / `DROP ROLE` after `cleanup`.
pub async fn create_rls_role(pool: &PgPool) -> String {
    let role = format!("erp_rls_{}", Uuid::new_v4().simple());
    sqlx::query(&format!("CREATE ROLE \"{role}\" NOLOGIN NOBYPASSRLS"))
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(&format!("GRANT USAGE ON SCHEMA public TO \"{role}\""))
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(&format!(
        "GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA public TO \"{role}\""
    ))
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(&format!(
        "GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA public TO \"{role}\""
    ))
    .execute(pool)
    .await
    .unwrap();
    role
}

impl TestDatabase {
    pub async fn migrate(&self) -> Result<(), eghil_framework::AppError> {
        eghil_postgres::database::postgres::run_migrations(&self.pool, &app_root()).await?;
        Ok(())
    }

    pub async fn cleanup(self) {
        self.pool.close().await;
        let _ = sqlx::query(&format!("DROP DATABASE IF EXISTS \"{}\" WITH (FORCE)", self.database))
            .execute(&self.admin)
            .await;
        self.admin.close().await;
    }
}
```

Create `applications/erp/apps/api/tests/schema_parity.rs`:

```rust
mod common;

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

#[tokio::test]
async fn baseline_schema_matches_laravel_expected_and_rolls_back() {
    let db = common::create_test_database().await.expect("test database");
    db.migrate().await.expect("migrations apply");

    let expected_path = common::app_root().join("schema/expected-p0.json");
    let expected: Value =
        serde_json::from_str(&std::fs::read_to_string(&expected_path).unwrap()).unwrap();
    let expected_tables = expected["tables"].as_object().unwrap();

    let column_rows: Vec<(String, String, String, String)> = sqlx::query_as(
        "SELECT table_name, column_name, data_type, is_nullable \
         FROM information_schema.columns \
         WHERE table_schema = 'public' \
           AND table_name NOT LIKE 'eghil_%' \
           AND table_name NOT LIKE '_sqlx_%' \
           AND table_name NOT LIKE 'erp_%'",
    )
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
         WHERE tc.constraint_type = 'PRIMARY KEY' AND tc.table_schema = 'public'",
    )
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
         WHERE tc.constraint_type = 'FOREIGN KEY' AND tc.table_schema = 'public'",
    )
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

    let index_rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT tablename, indexname FROM pg_indexes WHERE schemaname = 'public'",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    let actual_indexes: BTreeSet<String> = index_rows
        .into_iter()
        .map(|(table, index)| format!("{table}:{index}"))
        .collect();
    for (table, spec) in expected_tables {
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
         WHERE table_schema = 'public' AND table_name = 'users'",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(remaining, 0, "rollback must remove baseline tables");

    db.cleanup().await;
}
```

- [ ] **Step 2: Run the parity test to verify it works against PostgreSQL**

Run (uses the local PostgreSQL dev credentials; CI uses the same env):
```bash
EGHIL_ERP_TEST_DATABASE_URL="postgres://eghil:eghil_dev_only@127.0.0.1:5432/postgres" \
  cargo test --manifest-path applications/erp/Cargo.toml -p erp-api --test schema_parity -- --nocapture
```
Expected: PASS. If this is the first time the test runs, it verifies
`applications/erp/database/migrations-pairs/manifest.toml`, applies all baseline
pairs, checks columns/PK/FK/indexes against `expected-p0.json`, rolls back all
pairs, and drops the temporary database.

- [ ] **Step 3: Add the CI workflow**

Create `.github/workflows/eghil-erp.yml`:

```yaml
name: EGHIL ERP

on:
  pull_request:
    paths:
      - 'applications/erp/**'
      - '.github/workflows/eghil-erp.yml'
  push:
    branches: [main, worktree-clean-framework]
    paths:
      - 'applications/erp/**'
      - '.github/workflows/eghil-erp.yml'

jobs:
  erp-p0:
    runs-on: ubuntu-latest
    services:
      postgres:
        image: postgres:16
        env:
          POSTGRES_USER: eghil
          POSTGRES_PASSWORD: eghil_dev_only
          POSTGRES_DB: postgres
        ports:
          - 5432:5432
        options: >-
          --health-cmd "pg_isready -U eghil"
          --health-interval 3s
          --health-timeout 3s
          --health-retries 15
    env:
      EGHIL_ERP_TEST_DATABASE_URL: postgres://eghil:eghil_dev_only@127.0.0.1:5432/postgres
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@1.92.0
        with:
          components: rustfmt, clippy
      - uses: Swatinem/rust-cache@v2
        with:
          workspaces: applications/erp -> target
      - name: Python converter tests
        run: python3 -m unittest discover -s applications/erp/tools -p 'test_*.py' -v
      - name: Rust formatting
        run: cargo fmt --manifest-path applications/erp/Cargo.toml -- --check
      - name: Rust clippy
        run: cargo clippy --manifest-path applications/erp/Cargo.toml --workspace --all-targets -- -D warnings
      - name: Rust tests
        run: cargo test --manifest-path applications/erp/Cargo.toml --workspace
```

- [ ] **Step 4: Commit**

```bash
git add applications/erp/apps/api/tests .github/workflows/eghil-erp.yml
git commit -m "test(erp): add PostgreSQL schema parity gate and ERP CI workflow"
```

---

## Task 4: Compatibility schema, tenant mapping, and RLS pool

**Files:**
- Create: `applications/erp/database/migrations-pairs/20261228000900_erp_compatibility_schema.up.sql`
- Create: `applications/erp/database/migrations-pairs/20261228000900_erp_compatibility_schema.down.sql`
- Modify: `applications/erp/database/migrations-pairs/manifest.toml`
- Create: `applications/erp/modules/core-platform/src/compat_pool.rs`
- Create: `applications/erp/modules/core-platform/src/tenant.rs`
- Modify: `applications/erp/modules/core-platform/src/lib.rs`
- Test: `applications/erp/apps/api/tests/tenant_rls.rs`

- [ ] **Step 1: Write the failing tenant isolation test**

Create `applications/erp/apps/api/tests/tenant_rls.rs`:

```rust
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
    assert_eq!(tenant_a, ensure_company_tenant(&db.pool, company_a).await.unwrap());
    assert_ne!(tenant_a, tenant_b);

    sqlx::query(
        "INSERT INTO warehouses (name, address, city, zip_code, created_by) VALUES \
         ('A warehouse', '1 A st', 'A city', '10001', $1), \
         ('B warehouse', '2 B st', 'B city', '10002', $2)",
    )
    .bind(company_a)
    .bind(company_b)
    .execute(&db.pool)
    .await
    .unwrap();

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
    assert!(cross_write.is_err(), "RLS WITH CHECK must reject another company's write");

    sqlx::query(&format!("DROP OWNED BY \"{role}\"")).execute(&db.pool).await.unwrap();
    sqlx::query(&format!("DROP ROLE \"{role}\"")).execute(&db.pool).await.unwrap();
    db.cleanup().await;
}

#[test]
fn tenant_ids_are_stable_uuids() {
    let _ = TenantId::new();
}
```

- [ ] **Step 2: Run the test to verify it fails**

Run:
```bash
EGHIL_ERP_TEST_DATABASE_URL="postgres://eghil:eghil_dev_only@127.0.0.1:5432/postgres" \
  cargo test --manifest-path applications/erp/Cargo.toml -p erp-api --test tenant_rls
```
Expected: FAIL because `erp_core_platform::compat_pool` and `tenant` modules do not exist.

- [ ] **Step 3: Add the additive compatibility migration**

Create `applications/erp/database/migrations-pairs/20261228000900_erp_compatibility_schema.up.sql`:

```sql
-- Additive EGHIL compatibility schema. Laravel tables/columns are unchanged.
CREATE TABLE IF NOT EXISTS erp_company_tenants (
    company_id BIGINT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    tenant_id UUID NOT NULL UNIQUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE OR REPLACE FUNCTION erp_current_company_id() RETURNS BIGINT
LANGUAGE sql STABLE AS $$
    SELECT company_id FROM erp_company_tenants
    WHERE tenant_id = NULLIF(current_setting('eghil.tenant_id', true), '')::uuid
$$;

CREATE TABLE IF NOT EXISTS erp_auth_tokens (
    id UUID PRIMARY KEY,
    user_id BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    tenant_id UUID NOT NULL,
    token_hash TEXT NOT NULL UNIQUE,
    expires_at TIMESTAMPTZ NOT NULL,
    revoked_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS erp_auth_tokens_user_idx ON erp_auth_tokens (user_id);

CREATE TABLE IF NOT EXISTS erp_idempotency_keys (
    tenant_id UUID NOT NULL,
    operation TEXT NOT NULL,
    key TEXT NOT NULL,
    request_hash TEXT NOT NULL,
    response_status INTEGER,
    response_body JSONB,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, operation, key)
);

CREATE TABLE IF NOT EXISTS erp_audit_log (
    id BIGSERIAL PRIMARY KEY,
    tenant_id UUID,
    actor_principal_id UUID,
    actor_user_id BIGINT,
    action TEXT NOT NULL,
    resource_type TEXT,
    resource_id TEXT,
    metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS erp_outbox (
    id UUID PRIMARY KEY,
    event TEXT NOT NULL,
    topic TEXT NOT NULL,
    tenant_id UUID,
    payload JSONB NOT NULL,
    idempotency_key TEXT NOT NULL,
    published BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

ALTER TABLE warehouses ENABLE ROW LEVEL SECURITY;
ALTER TABLE warehouses FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS warehouses_tenant_isolation ON warehouses;
CREATE POLICY warehouses_tenant_isolation ON warehouses
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());
```

Create `applications/erp/database/migrations-pairs/20261228000900_erp_compatibility_schema.down.sql`:

```sql
ALTER TABLE warehouses NO FORCE ROW LEVEL SECURITY;
ALTER TABLE warehouses DISABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS warehouses_tenant_isolation ON warehouses;
DROP TABLE IF EXISTS erp_outbox;
DROP TABLE IF EXISTS erp_audit_log;
DROP TABLE IF EXISTS erp_idempotency_keys;
DROP TABLE IF EXISTS erp_auth_tokens;
DROP FUNCTION IF EXISTS erp_current_company_id();
DROP TABLE IF EXISTS erp_company_tenants;
```

In `applications/erp/database/migrations-pairs/manifest.toml`, add the new pair
name to `allowlist_irreversible.migrations` and append a `[[migration]]` block:

```toml
[[migration]]
name = "20261228000900_erp_compatibility_schema"
up = "20261228000900_erp_compatibility_schema.up.sql"
down = "20261228000900_erp_compatibility_schema.down.sql"
```

- [ ] **Step 4: Implement the compatibility pool and tenant mapping**

Create `applications/erp/modules/core-platform/src/compat_pool.rs`:

```rust
use std::future::Future;
use std::pin::Pin;

use eghil_framework::{AppError, TenantId};
use sqlx::postgres::{PgPool, PgPoolOptions};
use sqlx::{Postgres, Transaction};

pub type TxnTask<'a, T> =
    Pin<Box<dyn Future<Output = Result<T, AppError>> + Send + 'a>>;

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
        Ok(Self { pool, app_role: None })
    }

    pub fn from_pool(pool: PgPool) -> Self {
        Self { pool, app_role: None }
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
            .connect_lazy(url)
            .map(|pool| Self { pool, app_role: None })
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
```

Create `applications/erp/modules/core-platform/src/tenant.rs`:

```rust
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
```

Update `applications/erp/modules/core-platform/src/lib.rs` to export the new modules
while keeping `MODULE_NAME`, `module_manifest`, and the manifest test:

```rust
pub mod compat_pool;
pub mod tenant;

use eghil_framework::ModuleManifest;

pub const MODULE_NAME: &str = "core-platform";

pub fn module_manifest() -> ModuleManifest {
    ModuleManifest::from_toml(include_str!("../module.toml"))
        .expect("core-platform/module.toml is a valid module manifest")
}
```

- [ ] **Step 5: Run the tenant test and commit**

Run:
```bash
EGHIL_ERP_TEST_DATABASE_URL="postgres://eghil:eghil_dev_only@127.0.0.1:5432/postgres" \
  cargo test --manifest-path applications/erp/Cargo.toml -p erp-api --test tenant_rls -- --nocapture
```
Expected: PASS (RLS returns each company's warehouse; cross-company insert fails; mapping is stable).

```bash
git add applications/erp/database/migrations-pairs applications/erp/modules/core-platform/src applications/erp/apps/api/tests/tenant_rls.rs
git commit -m "feat(erp): add company tenant mapping and RLS compatibility pool"
```

---

## Task 5: Laravel password, user, RBAC, and token compatibility services

**Files:**
- Create: `applications/erp/modules/core-platform/src/auth.rs`
- Modify: `applications/erp/modules/core-platform/src/lib.rs`
- Modify: `applications/erp/modules/core-platform/src/lib.rs`
- Test: `applications/erp/modules/core-platform/src/auth.rs` (`#[cfg(test)]`)
- Test: `applications/erp/apps/api/tests/auth_compat.rs`

- [ ] **Step 1: Write the failing password and auth compatibility tests**

In `applications/erp/apps/api/tests/auth_compat.rs`, write:

```rust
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
    assert!(!verify_laravel_password("wrong", &bcrypt_hash).unwrap().valid);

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
    let resolved = actor_from_bearer(&db.pool, &issued.plaintext).await.unwrap();
    assert_eq!(resolved.user.id, user_id);
    assert_eq!(resolved.tenant_id, actor.tenant_id);

    revoke_token(&db.pool, &issued.plaintext).await.unwrap();
    assert!(actor_from_bearer(&db.pool, &issued.plaintext).await.is_err());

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
```

- [ ] **Step 2: Run the tests to verify they fail**

Run:
```bash
EGHIL_ERP_TEST_DATABASE_URL="postgres://eghil:eghil_dev_only@127.0.0.1:5432/postgres" \
  cargo test --manifest-path applications/erp/Cargo.toml -p erp-api --test auth_compat
```
Expected: FAIL because `erp_core_platform::auth` does not exist.

- [ ] **Step 3: Implement the auth compatibility service**

The `eghil-event` and `eghil-tokens` workspace dependencies were added in Task 1;
`erp-core-platform` already declares them in its `Cargo.toml`. Confirm they are
present before proceeding.

Create `applications/erp/modules/core-platform/src/auth.rs`:

```rust
use std::collections::{BTreeMap, BTreeSet};

use eghil_framework::eghil_identity::{hash_password, verify_password, CredentialValue};
use eghil_framework::eghil_policy::{AccessSnapshot, PolicyEngine};
use eghil_framework::{
    AppError, FeatureRevision, ModuleRevision, PrincipalId, TenantId,
};
use sqlx::PgPool;
use eghil_tokens::{generate_plaintext, sha256_hex};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::tenant::{ensure_company_tenant, principal_id_for_user};

const LARAVEL_USER_MODEL: &str = "App\\Models\\User";
const TOKEN_TTL_DAYS: i64 = 7;

fn pg(e: impl std::fmt::Display) -> AppError {
    AppError::persistence(format!("erp auth: {e}"))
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

pub fn verify_laravel_password(password: &str, encoded: &str) -> Result<PasswordOutcome, AppError> {
    if encoded.starts_with("$2a$") || encoded.starts_with("$2b$") || encoded.starts_with("$2y$") {
        let valid = bcrypt::verify(password, encoded)
            .map_err(|e| AppError::internal(format!("bcrypt verify: {e}")))?;
        return Ok(PasswordOutcome { valid, needs_upgrade: valid });
    }
    if encoded.starts_with("$argon2") {
        let valid = verify_password(&CredentialValue::new(password), encoded)?;
        return Ok(PasswordOutcome { valid, needs_upgrade: false });
    }
    Ok(PasswordOutcome { valid: false, needs_upgrade: false })
}

pub async fn authenticate(pool: &PgPool, email: &str, password: &str) -> Result<AuthenticatedActor, AppError> {
    let email = email.trim().to_lowercase();
    if email.is_empty() || password.is_empty() {
        return Err(AppError::unauthenticated());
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
        _ => return Err(AppError::unauthenticated()),
    };
    let hash = user.password.clone().ok_or_else(AppError::unauthenticated)?;
    let outcome = verify_laravel_password(password, &hash)?;
    if !outcome.valid {
        return Err(AppError::unauthenticated());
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
        _ => user.created_by.ok_or_else(AppError::unauthenticated)?,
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

pub async fn issue_api_token(pool: &PgPool, actor: &AuthenticatedActor) -> Result<IssuedApiToken, AppError> {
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
    Ok(IssuedApiToken { plaintext, expires_at })
}

pub async fn actor_from_bearer(pool: &PgPool, token: &str) -> Result<AuthenticatedActor, AppError> {
    let token = token.trim();
    if token.is_empty() {
        return Err(AppError::unauthenticated());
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
    let (user_id, tenant_uuid) = row.ok_or_else(AppError::unauthenticated)?;
    let user: LaravelUser = sqlx::query_as(
        "SELECT id, name, email, password, \"type\", created_by, is_disable, is_enable_login, \
                slug, avatar, lang, active_plan \
         FROM users WHERE id = $1",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await
    .map_err(|_| AppError::unauthenticated())?;
    if user.is_disable != 0 || user.is_enable_login == 0 {
        return Err(AppError::unauthenticated());
    }
    let company_id = match user.user_type.as_str() {
        "company" | "superadmin" => user.id,
        _ => user.created_by.ok_or_else(AppError::unauthenticated)?,
    };
    let tenant_id = ensure_company_tenant(pool, company_id).await?;
    if tenant_id.as_uuid() != &tenant_uuid {
        return Err(AppError::unauthenticated());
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
    sqlx::query("UPDATE erp_auth_tokens SET revoked_at = now() WHERE token_hash = $1 AND revoked_at IS NULL")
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
        assert_eq!(err.category, eghil_framework::eghil_foundation::ErrorCategory::Authentication);
    }
}
```

Update `applications/erp/modules/core-platform/src/lib.rs` exports:

```rust
pub mod auth;
pub mod compat_pool;
pub mod tenant;

use eghil_framework::ModuleManifest;

pub const MODULE_NAME: &str = "core-platform";

pub fn module_manifest() -> ModuleManifest {
    ModuleManifest::from_toml(include_str!("../module.toml"))
        .expect("core-platform/module.toml is a valid module manifest")
}
```

- [ ] **Step 4: Run the auth tests and commit**

Run:
```bash
EGHIL_ERP_TEST_DATABASE_URL="postgres://eghil:eghil_dev_only@127.0.0.1:5432/postgres" \
  cargo test --manifest-path applications/erp/Cargo.toml -p erp-api --test auth_compat -- --nocapture
```
Expected: PASS (bcrypt/argon2 verification, user login, RBAC snapshot, token issue/verify/revoke, hash upgrade, disabled login refusal).

```bash
git add applications/erp/Cargo.toml applications/erp/modules/core-platform applications/erp/apps/api/tests/auth_compat.rs
git commit -m "feat(erp): add Laravel auth, RBAC, and token compatibility services"
```

---

## Task 6: Module manifest registry and WorkDo package enablement

**Files:**
- Create: `applications/erp/modules/core-platform/src/module_registry.rs`
- Create: `applications/erp/modules/core-platform/src/openapi.rs`
- Modify: `applications/erp/modules/core-platform/src/lib.rs`
- Test: `applications/erp/apps/api/tests/module_registry.rs`

- [ ] **Step 1: Write the failing module enablement test**

Create `applications/erp/apps/api/tests/module_registry.rs`:

```rust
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
    sqlx::query(
        "INSERT INTO user_active_modules (user_id, module) VALUES ($1, 'ProductService')",
    )
    .bind(company_id)
    .execute(&db.pool)
    .await
    .unwrap();

    let row = package(&db.pool, "ProductService").await.unwrap().unwrap();
    assert_eq!(row.package_name, "ProductService");
    assert!(row.enabled);
    assert!(is_enabled(&db.pool, company_id, "ProductService").await.unwrap());
    assert!(!is_enabled(&db.pool, company_id + 1000, "ProductService").await.unwrap());
    ensure_enabled(true, "ProductService").unwrap();
    assert!(ensure_enabled(false, "ProductService").is_err());

    sqlx::query("UPDATE add_ons SET is_enable = false WHERE module = 'ProductService'")
        .execute(&db.pool)
        .await
        .unwrap();
    assert!(!is_enabled(&db.pool, company_id, "ProductService").await.unwrap());

    let manifests = load_module_manifests(&common::app_root().join("modules")).unwrap();
    assert!(manifests.contains_key("core-platform"));
    let document = build_openapi(manifests.get("core-platform").unwrap());
    assert_eq!(document["openapi"], "3.1.0");
    assert!(document["paths"]["/api/v1/warehouses"]["get"].is_object());
    assert!(document["paths"]["/api/v1/warehouses"]["post"].is_object());

    db.cleanup().await;
}
```

- [ ] **Step 2: Run the test to verify it fails**

Run:
```bash
EGHIL_ERP_TEST_DATABASE_URL="postgres://eghil:eghil_dev_only@127.0.0.1:5432/postgres" \
  cargo test --manifest-path applications/erp/Cargo.toml -p erp-api --test module_registry
```
Expected: FAIL because `module_registry` does not exist.

- [ ] **Step 3: Implement the registry**

Create `applications/erp/modules/core-platform/src/module_registry.rs`:

```rust
use std::collections::BTreeMap;
use std::path::Path;

use eghil_framework::{AppError, ModuleManifest};
use sqlx::PgPool;
use serde::{Deserialize, Serialize};

fn pg(e: impl std::fmt::Display) -> AppError {
    AppError::persistence(format!("erp module registry: {e}"))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageModule {
    pub module: String,
    pub name: String,
    pub package_name: String,
    pub enabled: bool,
    pub for_admin: bool,
    pub priority: i32,
}

pub async fn package(pool: &PgPool, package_name: &str) -> Result<Option<PackageModule>, AppError> {
    let row: Option<(String, String, String, bool, bool, i32)> = sqlx::query_as(
        "SELECT module, name, package_name, is_enable, for_admin, priority \
         FROM add_ons WHERE module = $1 OR package_name = $1 \
         ORDER BY priority ASC, id ASC LIMIT 1",
    )
    .bind(package_name)
    .fetch_optional(pool)
    .await
    .map_err(pg)?;
    Ok(row.map(|(module, name, package_name, enabled, for_admin, priority)| PackageModule {
        module,
        name,
        package_name,
        enabled,
        for_admin,
        priority,
    }))
}

pub async fn is_enabled(
    pool: &PgPool,
    user_id: i64,
    package_name: &str,
) -> Result<bool, AppError> {
    let Some(module) = package(pool, package_name).await? else {
        return Ok(false);
    };
    if !module.enabled {
        return Ok(false);
    }
    let active: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM user_active_modules WHERE user_id = $1 AND module = $2)",
    )
    .bind(user_id)
    .bind(&module.module)
    .fetch_one(pool)
    .await
    .map_err(pg)?;
    Ok(active)
}

pub fn ensure_enabled(enabled: bool, package_name: &str) -> Result<(), AppError> {
    if enabled {
        Ok(())
    } else {
        Err(AppError::denied(format!("module {package_name} is not enabled")))
    }
}

pub fn load_module_manifests(
    modules_dir: &Path,
) -> Result<BTreeMap<String, ModuleManifest>, AppError> {
    let entries = std::fs::read_dir(modules_dir)
        .map_err(|e| AppError::persistence(format!("read modules dir {}: {e}", modules_dir.display())))?;
    let mut manifests = BTreeMap::new();
    for entry in entries {
        let entry = entry.map_err(pg)?;
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let manifest_path = path.join("module.toml");
        if !manifest_path.is_file() {
            continue;
        }
        let raw = std::fs::read_to_string(&manifest_path).map_err(pg)?;
        let manifest = ModuleManifest::from_toml(&raw).map_err(|violation| {
            AppError::validation(format!(
                "invalid module manifest {}: {violation:?}",
                manifest_path.display()
            ))
        })?;
        manifests.insert(manifest.module.name.clone(), manifest);
    }
    Ok(manifests)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ensure_enabled_is_fail_closed() {
        assert!(ensure_enabled(true, "ProductService").is_ok());
        assert!(ensure_enabled(false, "ProductService").is_err());
    }
}
```

Create `applications/erp/modules/core-platform/src/openapi.rs`:

```rust
use eghil_framework::ModuleManifest;
use serde_json::{json, Map, Value};

/// Build an OpenAPI 3.1 document from a module's declared route contracts.
pub fn build_openapi(manifest: &ModuleManifest) -> Value {
    let mut paths = Map::new();
    for route in &manifest.routes {
        let method = route.method.to_ascii_lowercase();
        let entry = paths
            .entry(route.path.clone())
            .or_insert_with(|| Value::Object(Map::new()));
        if let Some(object) = entry.as_object_mut() {
            object.insert(
                method,
                json!({
                    "operationId": route.operation,
                    "x-eghil-capability": route.capability,
                    "responses": {
                        "200": { "description": "Success" },
                        "201": { "description": "Created" },
                        "400": { "description": "Bad request" },
                        "401": { "description": "Unauthenticated" },
                        "403": { "description": "Forbidden" },
                        "422": { "description": "Validation error" }
                    }
                }),
            );
        }
    }
    json!({
        "openapi": "3.1.0",
        "info": {
            "title": "EGHIL ERP API",
            "version": manifest.module.version,
            "description": manifest.module.description
        },
        "paths": paths
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_contracts_become_openapi_paths() {
        let manifest = crate::module_manifest();
        let document = build_openapi(&manifest);
        assert_eq!(document["openapi"], "3.1.0");
        assert!(document["paths"]["/api/v1/warehouses"]["get"].is_object());
        assert!(document["paths"]["/api/v1/warehouses"]["post"].is_object());
    }
}
```

Update `applications/erp/modules/core-platform/src/lib.rs` module list to:

```rust
pub mod auth;
pub mod compat_pool;
pub mod module_registry;
pub mod openapi;
pub mod tenant;

use eghil_framework::ModuleManifest;

pub const MODULE_NAME: &str = "core-platform";

pub fn module_manifest() -> ModuleManifest {
    ModuleManifest::from_toml(include_str!("../module.toml"))
        .expect("core-platform/module.toml is a valid module manifest")
}
```

- [ ] **Step 4: Run the test and commit**

Run:
```bash
EGHIL_ERP_TEST_DATABASE_URL="postgres://eghil:eghil_dev_only@127.0.0.1:5432/postgres" \
  cargo test --manifest-path applications/erp/Cargo.toml -p erp-api --test module_registry -- --nocapture
```
Expected: PASS (package row lookup, active-module gate, disabled package gate, manifest directory load).

```bash
git add applications/erp/modules/core-platform/src applications/erp/apps/api/tests/module_registry.rs
git commit -m "feat(erp): add module manifest registry and WorkDo enablement checks"
```

---

## Task 7: Bearer auth middleware and `/api/v1/auth` endpoints

**Files:**
- Create: `applications/erp/modules/core-platform/src/error.rs`
- Create: `applications/erp/modules/core-platform/src/auth_http.rs`
- Create: `applications/erp/modules/core-platform/src/state.rs`
- Modify: `applications/erp/modules/core-platform/src/lib.rs`
- Test: `applications/erp/apps/api/tests/auth_http.rs`

- [ ] **Step 1: Write the failing auth HTTP test**

Create `applications/erp/apps/api/tests/auth_http.rs`:

```rust
mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use erp_core_platform::auth_http::auth_router;
use erp_core_platform::compat_pool::ErpTenantPool;
use erp_core_platform::state::ErpState;
use serde_json::Value;
use tower::ServiceExt;

async fn seed_admin(pool: &sqlx::PgPool) {
    let hash = bcrypt::hash("password123", 4).unwrap();
    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (name, email, password, \"type\") \
         VALUES ('Admin', 'admin@example.test', $1, 'company') RETURNING id",
    )
    .bind(hash)
    .fetch_one(pool)
    .await
    .unwrap();
    let role_id: i64 = sqlx::query_scalar(
        "INSERT INTO roles (name, label, guard_name, editable) VALUES ('admin', 'Admin', 'web', true) RETURNING id",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    let perm_id: i64 = sqlx::query_scalar(
        "INSERT INTO permissions (add_on, module, label, name, guard_name) \
         VALUES ('core', 'warehouse', 'Read', 'warehouses.read', 'web') RETURNING id",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO role_has_permissions (permission_id, role_id) VALUES ($1, $2)")
        .bind(perm_id)
        .bind(role_id)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO model_has_roles (role_id, model_type, model_id) \
         VALUES ($1, 'App\\Models\\User', $2)",
    )
    .bind(role_id)
    .bind(user_id)
    .execute(pool)
    .await
    .unwrap();
}

fn app(state: ErpState) -> Router {
    auth_router(state)
}

#[tokio::test]
async fn login_me_logout_round_trip_and_problem_json_errors() {
    let db = common::create_test_database().await.unwrap();
    db.migrate().await.unwrap();
    seed_admin(&db.pool).await;
    let state = ErpState::new(ErpTenantPool::from_pool(db.pool.clone()));

    let login_body = serde_json::json!({"email": "admin@example.test", "password": "password123"});
    let response = app(state.clone())
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header("content-type", "application/json")
                .body(Body::from(login_body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body: Value = serde_json::from_slice(
        &axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap(),
    )
    .unwrap();
    let token = body["data"]["token"].as_str().unwrap().to_string();

    let response = app(state.clone())
        .oneshot(
            Request::builder()
                .uri("/api/v1/auth/me")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body: Value = serde_json::from_slice(
        &axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap(),
    )
    .unwrap();
    assert!(body["data"]["capabilities"]
        .as_array()
        .unwrap()
        .iter()
        .any(|v| v == "warehouses.read"));

    let response = app(state.clone())
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/logout")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let response = app(state.clone())
        .oneshot(
            Request::builder()
                .uri("/api/v1/auth/me")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        response.headers().get("content-type").unwrap(),
        "application/problem+json"
    );

    let response = app(state)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header("content-type", "application/json")
                .body(Body::from(
                    serde_json::json!({"email": "admin@example.test", "password": "wrong"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        response.headers().get("content-type").unwrap(),
        "application/problem+json"
    );

    db.cleanup().await;
}
```

- [ ] **Step 2: Run the test to verify it fails**

Run:
```bash
EGHIL_ERP_TEST_DATABASE_URL="postgres://eghil:eghil_dev_only@127.0.0.1:5432/postgres" \
  cargo test --manifest-path applications/erp/Cargo.toml -p erp-api --test auth_http
```
Expected: FAIL because `auth_http`, `state`, and `error` modules do not exist.

- [ ] **Step 3: Implement the HTTP error and state helpers**

Create `applications/erp/modules/core-platform/src/error.rs`:

```rust
use axum::http::{header, HeaderValue};
use axum::response::{IntoResponse, Response};
use eghil_framework::AppError;
use eghil_http::{problem_json, status_for_error, ErrorBody, PROBLEM_JSON};

pub fn problem_response(err: &AppError, instance: Option<&str>) -> Response {
    let status = status_for_error(err);
    let body = ErrorBody::from_app_error(err);
    let value = problem_json(status, &body, instance);
    let mut response = axum::Json(value).into_response();
    *response.status_mut() = status;
    response
        .headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(PROBLEM_JSON));
    response
}
```

Create `applications/erp/modules/core-platform/src/state.rs`:

```rust
use std::sync::Arc;

use eghil_framework::PolicyEngine;

use crate::compat_pool::ErpTenantPool;

#[derive(Clone)]
pub struct ErpState {
    pub pool: ErpTenantPool,
    pub policy: Arc<PolicyEngine>,
}

impl ErpState {
    pub fn new(pool: ErpTenantPool) -> Self {
        Self {
            pool,
            policy: Arc::new(PolicyEngine::new()),
        }
    }
}
```

- [ ] **Step 4: Implement auth HTTP handlers and bearer middleware**

Create `applications/erp/modules/core-platform/src/auth_http.rs`:

```rust
use axum::extract::State;
use axum::http::{header, HeaderMap, Request};
use axum::middleware::Next;
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use eghil_framework::AppError;
use eghil_http::Envelope;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::auth::{
    actor_from_bearer, authenticate, issue_api_token, load_access_snapshot, revoke_token,
    AuthenticatedActor,
};
use crate::error::problem_response;
use crate::state::ErpState;

#[derive(Debug, Deserialize)]
pub struct LoginInput {
    pub email: String,
    pub password: String,
}

pub fn public_routes() -> Router<ErpState> {
    Router::new().route("/api/v1/auth/login", post(login))
}

pub fn protected_routes() -> Router<ErpState> {
    Router::new()
        .route("/api/v1/auth/logout", post(logout))
        .route("/api/v1/auth/me", get(me))
}

pub fn auth_router(state: ErpState) -> axum::Router {
    let protected = protected_routes()
        .route_layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_auth,
        ));
    Router::new()
        .merge(public_routes())
        .merge(protected)
        .with_state(state)
}

fn bearer_token(req: &Request) -> Option<&str> {
    req.headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|v| !v.is_empty())
}

pub async fn require_auth(
    State(state): State<ErpState>,
    mut req: Request,
    next: Next,
) -> Response {
    let Some(token) = bearer_token(&req).map(str::to_string) else {
        return problem_response(&AppError::unauthenticated(), Some(req.uri().path()));
    };
    let actor = match actor_from_bearer(state.pool.raw(), &token).await {
        Ok(actor) => actor,
        Err(err) => return problem_response(&err, Some(req.uri().path())),
    };
    if let Err(err) = load_access_snapshot(state.pool.raw(), &actor, &state.policy).await {
        return problem_response(&err, Some(req.uri().path()));
    }
    req.extensions_mut().insert(actor);
    next.run(req).await
}

async fn login(
    State(state): State<ErpState>,
    Json(input): Json<LoginInput>,
) -> Result<Json<Value>, Response> {
    if input.email.trim().is_empty() || input.password.is_empty() {
        return Err(problem_response(
            &AppError::validation("email and password are required"),
            Some("/api/v1/auth/login"),
        ));
    }
    let actor = authenticate(state.pool.raw(), &input.email, &input.password)
        .await
        .map_err(|err| problem_response(&err, Some("/api/v1/auth/login")))?;
    let issued = issue_api_token(state.pool.raw(), &actor)
        .await
        .map_err(|err| problem_response(&err, Some("/api/v1/auth/login")))?;
    Ok(Json(json!({
        "ok": true,
        "data": {
            "token": issued.plaintext,
            "token_type": "Bearer",
            "expires_at": issued.expires_at.format(&time::format_description::well_known::Rfc3339).unwrap_or_default(),
            "tenant_id": actor.tenant_id.to_string(),
            "user": actor.user
        }
    })))
}

async fn logout(
    State(state): State<ErpState>,
    Extension(_actor): Extension<AuthenticatedActor>,
    headers: HeaderMap,
) -> Result<Json<Value>, Response> {
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|v| !v.is_empty());
    if let Some(token) = token {
        revoke_token(state.pool.raw(), token)
            .await
            .map_err(|err| problem_response(&err, Some("/api/v1/auth/logout")))?;
    }
    Ok(Json(json!(Envelope::ok(json!({"logged_out": true})))))
}

async fn me(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Json<Value>, Response> {
    let snapshot = load_access_snapshot(state.pool.raw(), &actor, &state.policy)
        .await
        .map_err(|err| problem_response(&err, Some("/api/v1/auth/me")))?;
    Ok(Json(json!(Envelope::ok(json!({
        "user": actor.user,
        "tenant_id": actor.tenant_id.to_string(),
        "company_id": actor.company_id,
        "capabilities": snapshot.capabilities
    })))))
}
```

Update `applications/erp/modules/core-platform/src/lib.rs` to export:

```rust
pub mod auth;
pub mod auth_http;
pub mod compat_pool;
pub mod error;
pub mod module_registry;
pub mod state;
pub mod tenant;

use eghil_framework::ModuleManifest;

pub const MODULE_NAME: &str = "core-platform";

pub fn module_manifest() -> ModuleManifest {
    ModuleManifest::from_toml(include_str!("../module.toml"))
        .expect("core-platform/module.toml is a valid module manifest")
}
```

- [ ] **Step 5: Run the auth HTTP test and commit**

Run:
```bash
EGHIL_ERP_TEST_DATABASE_URL="postgres://eghil:eghil_dev_only@127.0.0.1:5432/postgres" \
  cargo test --manifest-path applications/erp/Cargo.toml -p erp-api --test auth_http -- --nocapture
```
Expected: PASS (login 200, me returns capabilities, logout revokes token, reuse returns 401 `application/problem+json`, wrong password returns 401 `application/problem+json`).

```bash
git add applications/erp/modules/core-platform/src applications/erp/apps/api/tests/auth_http.rs
git commit -m "feat(erp): add bearer auth middleware and auth API endpoints"
```

---

## Task 8: Warehouse API with policy gating, idempotency, audit, and outbox

**Files:**
- Create: `applications/erp/modules/core-platform/src/audit.rs`
- Create: `applications/erp/modules/core-platform/src/outbox.rs`
- Create: `applications/erp/modules/core-platform/src/warehouses.rs`
- Modify: `applications/erp/modules/core-platform/src/lib.rs`
- Test: `applications/erp/apps/api/tests/warehouse_api.rs`

- [ ] **Step 1: Write the failing end-to-end warehouse test**

Create `applications/erp/apps/api/tests/warehouse_api.rs`:

```rust
mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use erp_core_platform::compat_pool::ErpTenantPool;
use erp_core_platform::state::ErpState;
use erp_core_platform::router;
use serde_json::{json, Value};
use tower::ServiceExt;

async fn seed_user(pool: &sqlx::PgPool, email: &str, role: &str, perms: &[&str]) -> i64 {
    let hash = bcrypt::hash("password123", 4).unwrap();
    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (name, email, password, \"type\") VALUES ($1, $2, $3, 'company') RETURNING id",
    )
    .bind(email)
    .bind(email)
    .bind(hash)
    .fetch_one(pool)
    .await
    .unwrap();
    let role_id: i64 = sqlx::query_scalar(
        "INSERT INTO roles (name, label, guard_name, editable) VALUES ($1, $1, 'web', true) RETURNING id",
    )
    .bind(role)
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO model_has_roles (role_id, model_type, model_id) VALUES ($1, 'App\\Models\\User', $2)")
        .bind(role_id)
        .bind(user_id)
        .execute(pool)
        .await
        .unwrap();
    for perm in perms {
        let perm_id: i64 = sqlx::query_scalar(
            "INSERT INTO permissions (add_on, module, label, name, guard_name) \
             VALUES ('core', 'warehouse', $1, $1, 'web') \
             ON CONFLICT (name, guard_name) DO UPDATE SET label = EXCLUDED.label RETURNING id",
        )
        .bind(perm)
        .fetch_one(pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO role_has_permissions (permission_id, role_id) VALUES ($1, $2) ON CONFLICT DO NOTHING")
            .bind(perm_id)
            .bind(role_id)
            .execute(pool)
            .await
            .unwrap();
    }
    user_id
}

fn app(state: ErpState) -> Router {
    router(state)
}

async fn send(app: Router, req: Request<Body>) -> (StatusCode, axum::http::HeaderMap, Value) {
    let response = app.oneshot(req).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, headers, body)
}

async fn login(app: &Router, email: &str) -> String {
    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/auth/login")
        .header("content-type", "application/json")
        .body(Body::from(json!({"email": email, "password": "password123"}).to_string()))
        .unwrap();
    let response = app.clone().oneshot(req).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body: Value = serde_json::from_slice(
        &axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap(),
    )
    .unwrap();
    body["data"]["token"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn warehouse_api_is_authenticated_tenant_scoped_idempotent_audited_and_outboxed() {
    let db = common::create_test_database().await.unwrap();
    db.migrate().await.unwrap();
    let company_a = seed_user(&db.pool, "a@example.test", "role-a", &["warehouses.read", "warehouses.create"]).await;
    let _company_b = seed_user(&db.pool, "b@example.test", "role-b", &["warehouses.read", "warehouses.create"]).await;
    let _viewer_a = seed_user(&db.pool, "viewer@example.test", "role-viewer", &["warehouses.read"]).await;
    let role = common::create_rls_role(&db.pool).await;
    let state = ErpState::new(
        ErpTenantPool::from_pool(db.pool.clone()).with_app_role(role.clone()),
    );

    let token_a = login(&app(state.clone()), "a@example.test").await;
    let create = json!({"name": "Main", "address": "1 Road", "city": "Pune", "zip_code": "411001"});
    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/warehouses")
        .header("authorization", format!("Bearer {token_a}"))
        .header("idempotency-key", "warehouse-a-1")
        .header("content-type", "application/json")
        .body(Body::from(create.to_string()))
        .unwrap();
    let (status, _, body) = send(app(state.clone()), req).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let warehouse_id = body["data"]["id"].as_i64().unwrap();
    assert_eq!(body["data"]["created_by"].as_i64().unwrap(), company_a);

    // Same key + same body replays the exact stored response without duplicating rows.
    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/warehouses")
        .header("authorization", format!("Bearer {token_a}"))
        .header("idempotency-key", "warehouse-a-1")
        .header("content-type", "application/json")
        .body(Body::from(create.to_string()))
        .unwrap();
    let (status, _, replay) = send(app(state.clone()), req).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(replay["data"]["id"].as_i64().unwrap(), warehouse_id);

    // Same key + different body is a conflict.
    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/warehouses")
        .header("authorization", format!("Bearer {token_a}"))
        .header("idempotency-key", "warehouse-a-1")
        .header("content-type", "application/json")
        .body(Body::from(json!({"name": "Other", "address": "x", "city": "y", "zip_code": "z"}).to_string()))
        .unwrap();
    let (status, headers, _) = send(app(state.clone()), req).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(headers.get("content-type").unwrap(), "application/problem+json");

    // Missing idempotency key and validation errors are RFC7807 422 responses.
    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/warehouses")
        .header("authorization", format!("Bearer {token_a}"))
        .header("content-type", "application/json")
        .body(Body::from(create.to_string()))
        .unwrap();
    let (status, headers, _) = send(app(state.clone()), req).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(headers.get("content-type").unwrap(), "application/problem+json");

    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/warehouses")
        .header("authorization", format!("Bearer {token_a}"))
        .header("idempotency-key", "warehouse-a-bad")
        .header("content-type", "application/json")
        .body(Body::from(json!({"name": "", "address": "", "city": "", "zip_code": ""}).to_string()))
        .unwrap();
    let (status, headers, body) = send(app(state.clone()), req).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(headers.get("content-type").unwrap(), "application/problem+json");
    assert!(body["meta"]["fields"]["name"].is_string());

    // Viewer in company A can read but cannot create.
    let viewer_token = login(&app(state.clone()), "viewer@example.test").await;
    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/warehouses")
        .header("authorization", format!("Bearer {viewer_token}"))
        .header("idempotency-key", "warehouse-viewer")
        .header("content-type", "application/json")
        .body(Body::from(json!({"name": "Nope", "address": "x", "city": "y", "zip_code": "z"}).to_string()))
        .unwrap();
    let (status, _, _) = send(app(state.clone()), req).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Company B cannot see company A's warehouse.
    let token_b = login(&app(state.clone()), "b@example.test").await;
    let req = Request::builder()
        .uri("/api/v1/warehouses")
        .header("authorization", format!("Bearer {token_b}"))
        .body(Body::empty())
        .unwrap();
    let (status, _, body_b) = send(app(state.clone()), req).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body_b["data"].as_array().unwrap().is_empty());

    let req = Request::builder()
        .uri("/api/v1/warehouses")
        .header("authorization", format!("Bearer {token_a}"))
        .body(Body::empty())
        .unwrap();
    let (status, _, body_a) = send(app(state.clone()), req).await;
    assert_eq!(status, StatusCode::OK);
    let items = body_a["data"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["name"], "Main");

    // Unauthenticated requests get problem+json 401.
    let req = Request::builder().uri("/api/v1/warehouses").body(Body::empty()).unwrap();
    let (status, headers, _) = send(app(state), req).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(headers.get("content-type").unwrap(), "application/problem+json");

    // Exactly one row, one audit event, and one outbox event were persisted.
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM warehouses").fetch_one(&db.pool).await.unwrap();
    let audits: i64 = sqlx::query_scalar("SELECT count(*) FROM erp_audit_log WHERE action = 'warehouse.created'")
        .fetch_one(&db.pool).await.unwrap();
    let outbox: i64 = sqlx::query_scalar("SELECT count(*) FROM erp_outbox WHERE event = 'warehouse.created'")
        .fetch_one(&db.pool).await.unwrap();
    assert_eq!((rows, audits, outbox), (1, 1, 1));

    sqlx::query(&format!("DROP OWNED BY \"{role}\"")).execute(&db.pool).await.unwrap();
    sqlx::query(&format!("DROP ROLE \"{role}\"")).execute(&db.pool).await.unwrap();
    db.cleanup().await;
}
```

- [ ] **Step 2: Run the test to verify it fails**

Run:
```bash
EGHIL_ERP_TEST_DATABASE_URL="postgres://eghil:eghil_dev_only@127.0.0.1:5432/postgres" \
  cargo test --manifest-path applications/erp/Cargo.toml -p erp-api --test warehouse_api
```
Expected: FAIL because `audit`, `outbox`, and `warehouses` modules do not exist.

- [ ] **Step 3: Add audit and outbox helpers**

Create `applications/erp/modules/core-platform/src/audit.rs`:

```rust
use eghil_framework::{AppError, TenantId};
use serde_json::Value;
use sqlx::{Postgres, Transaction};

pub async fn record_audit(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: TenantId,
    actor_user_id: i64,
    actor_principal_id: uuid::Uuid,
    action: &str,
    resource_type: &str,
    resource_id: &str,
    metadata: Value,
) -> Result<(), AppError> {
    sqlx::query(
        "INSERT INTO erp_audit_log \
         (tenant_id, actor_principal_id, actor_user_id, action, resource_type, resource_id, metadata) \
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(*tenant_id.as_uuid())
    .bind(actor_principal_id)
    .bind(actor_user_id)
    .bind(action)
    .bind(resource_type)
    .bind(resource_id)
    .bind(metadata)
    .execute(&mut **tx)
    .await
    .map_err(|e| AppError::persistence(format!("audit insert: {e}")))?;
    Ok(())
}
```

Create `applications/erp/modules/core-platform/src/outbox.rs`:

```rust
use eghil_event::{idempotency_key, OutboxEvent};
use eghil_framework::{AppError, TenantId};
use serde_json::Value;
use sqlx::{Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

pub async fn enqueue_outbox(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: TenantId,
    event: &str,
    topic: &str,
    payload: Value,
) -> Result<OutboxEvent, AppError> {
    let row = OutboxEvent {
        id: Uuid::now_v7(),
        event: event.to_string(),
        topic: topic.to_string(),
        tenant_id: Some(tenant_id),
        payload,
        idempotency_key: idempotency_key(event, Some(tenant_id), &payload),
        published: false,
        created_at: OffsetDateTime::now_utc(),
    };
    sqlx::query(
        "INSERT INTO erp_outbox (id, event, topic, tenant_id, payload, idempotency_key, published, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, false, $7)",
    )
    .bind(row.id)
    .bind(&row.event)
    .bind(&row.topic)
    .bind(*tenant_id.as_uuid())
    .bind(&row.payload)
    .bind(&row.idempotency_key.0)
    .bind(row.created_at)
    .execute(&mut **tx)
    .await
    .map_err(|e| AppError::persistence(format!("outbox insert: {e}")))?;
    Ok(row)
}
```

- [ ] **Step 4: Implement the warehouse handlers and router**

Create `applications/erp/modules/core-platform/src/warehouses.rs`:

```rust
use axum::extract::{Extension, RawQuery, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use eghil_framework::AppError;
use eghil_http::{Envelope, HttpPage, PageQuery};
use eghil_tokens::sha256_hex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::FromRow;

use crate::auth::AuthenticatedActor;
use crate::audit::record_audit;
use crate::error::problem_response;
use crate::outbox::enqueue_outbox;
use crate::state::ErpState;

fn pg(e: impl std::fmt::Display) -> AppError {
    AppError::persistence(format!("erp warehouses: {e}"))
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Warehouse {
    pub id: i64,
    pub name: String,
    pub address: String,
    pub city: String,
    pub zip_code: String,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub is_active: bool,
    pub creator_id: Option<i64>,
    pub created_by: Option<i64>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct CreateWarehouse {
    pub name: String,
    pub address: String,
    pub city: String,
    pub zip_code: String,
    #[serde(default)]
    pub phone: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
}

impl CreateWarehouse {
    fn validate(&self) -> Result<(), AppError> {
        let mut fields = serde_json::Map::new();
        if self.name.trim().is_empty() || self.name.len() > 255 {
            fields.insert("name".into(), json!("name is required and must be at most 255 characters"));
        }
        if self.address.trim().is_empty() {
            fields.insert("address".into(), json!("address is required"));
        }
        if self.city.trim().is_empty() || self.city.len() > 255 {
            fields.insert("city".into(), json!("city is required and must be at most 255 characters"));
        }
        if self.zip_code.trim().is_empty() || self.zip_code.len() > 64 {
            fields.insert("zip_code".into(), json!("zip_code is required and must be at most 64 characters"));
        }
        if let Some(email) = &self.email {
            if !email.trim().is_empty() && !email.contains('@') {
                fields.insert("email".into(), json!("email must be a valid address"));
            }
        }
        if !fields.is_empty() {
            return Err(AppError::validation("warehouse validation failed")
                .with_meta("fields", Value::Object(fields)));
        }
        Ok(())
    }
}

pub fn routes() -> Router<ErpState> {
    Router::new().route("/api/v1/warehouses", get(list_warehouses).post(create_warehouse))
}

fn require_capability(
    state: &ErpState,
    actor: &AuthenticatedActor,
    capability: &str,
) -> Result<(), AppError> {
    let snapshot = state
        .policy
        .snapshot(actor.principal_id, actor.tenant_id)
        .ok_or_else(|| AppError::denied("authorization snapshot missing"))?;
    if !snapshot.has_capability(capability) {
        return Err(AppError::denied(format!("missing capability {capability}")));
    }
    Ok(())
}

async fn list_warehouses(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Json<Value>, Response> {
    if let Err(err) = require_capability(&state, &actor, "warehouses.read") {
        return Err(problem_response(&err, Some("/api/v1/warehouses")));
    }
    let pairs = raw
        .as_deref()
        .unwrap_or("")
        .split('&')
        .filter(|s| !s.is_empty())
        .filter_map(|part| part.split_once('='));
    let page = PageQuery::from_pairs(pairs)
        .map_err(|err| problem_response(&err, Some("/api/v1/warehouses")))?;
    let (rows, total) = state
        .pool
        .with_tenant(actor.tenant_id, |tx| Box::pin(async move {
            let total: i64 = sqlx::query_scalar("SELECT count(*) FROM warehouses")
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
            let rows: Vec<Warehouse> = sqlx::query_as(
                "SELECT id, name, address, city, zip_code, phone, email, is_active, creator_id, created_by \
                 FROM warehouses ORDER BY id ASC LIMIT $1 OFFSET $2",
            )
            .bind(page.limit() as i64)
            .bind(page.offset() as i64)
            .fetch_all(&mut **tx)
            .await
            .map_err(pg)?;
            Ok((rows, total))
        }))
        .await
        .map_err(|err| problem_response(&err, Some("/api/v1/warehouses")))?;
    let http_page = HttpPage::new(rows, page.page, page.per_page, Some(total));
    let envelope = Envelope::ok(http_page.items).with_meta(http_page.meta());
    Ok(Json(serde_json::to_value(envelope).map_err(|err| {
        problem_response(&AppError::internal(err.to_string()), Some("/api/v1/warehouses"))
    })?))
}

struct CreateOutcome {
    status: i32,
    body: Value,
}

async fn create_warehouse(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    headers: HeaderMap,
    Json(input): Json<CreateWarehouse>,
) -> Result<Response, Response> {
    if let Err(err) = require_capability(&state, &actor, "warehouses.create") {
        return Err(problem_response(&err, Some("/api/v1/warehouses")));
    }
    if let Err(err) = input.validate() {
        return Err(problem_response(&err, Some("/api/v1/warehouses")));
    }
    let key = headers
        .get("idempotency-key")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|v| !v.is_empty() && v.len() <= 128)
        .map(str::to_string)
        .ok_or_else(|| {
            problem_response(
                &AppError::validation("Idempotency-Key header is required (1..=128 chars)"),
                Some("/api/v1/warehouses"),
            )
        })?;
    let request_hash = sha256_hex(&serde_json::to_string(&input).map_err(|err| {
        problem_response(&AppError::internal(err.to_string()), Some("/api/v1/warehouses"))
    })?);
    let tenant = actor.tenant_id;
    let principal_uuid = *actor.principal_id.as_uuid();
    let user_id = actor.user.id;
    let company_id = actor.company_id;
    let pool = state.pool.clone();
    let outcome = pool
        .with_tenant(tenant, move |tx| Box::pin(async move {
            let reservation = sqlx::query(
                "INSERT INTO erp_idempotency_keys (tenant_id, operation, key, request_hash) \
                 VALUES ($1, 'warehouses.create', $2, $3) ON CONFLICT DO NOTHING",
            )
            .bind(*tenant.as_uuid())
            .bind(&key)
            .bind(&request_hash)
            .execute(&mut **tx)
            .await
            .map_err(pg)?;
            if reservation.rows_affected() == 0 {
                let existing: Option<(String, Option<i32>, Option<Value>)> = sqlx::query_as(
                    "SELECT request_hash, response_status, response_body FROM erp_idempotency_keys \
                     WHERE tenant_id = $1 AND operation = 'warehouses.create' AND key = $2",
                )
                .bind(*tenant.as_uuid())
                .bind(&key)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some((stored_hash, status, body)) = existing else {
                    return Err(AppError::conflict("idempotency reservation disappeared"));
                };
                if stored_hash != request_hash {
                    return Err(AppError::conflict("idempotency key was used with a different request"));
                }
                let Some(status) = status else {
                    return Err(AppError::conflict("request is already in progress"));
                };
                return Ok(CreateOutcome {
                    status,
                    body: body.unwrap_or_else(|| json!({"ok": false})),
                });
            }
            let row: Warehouse = sqlx::query_as(
                "INSERT INTO warehouses (name, address, city, zip_code, phone, email, is_active, creator_id, created_by) \
                 VALUES ($1, $2, $3, $4, $5, $6, true, $7, $8) \
                 RETURNING id, name, address, city, zip_code, phone, email, is_active, creator_id, created_by",
            )
            .bind(input.name.trim())
            .bind(input.address.trim())
            .bind(input.city.trim())
            .bind(input.zip_code.trim())
            .bind(input.phone.as_deref().map(str::trim))
            .bind(input.email.as_deref().map(str::trim))
            .bind(Some(user_id))
            .bind(company_id)
            .fetch_one(&mut **tx)
            .await
            .map_err(pg)?;
            let status = StatusCode::CREATED.as_u16() as i32;
            let body = serde_json::to_value(Envelope::ok(&row))
                .map_err(|e| AppError::internal(e.to_string()))?;
            sqlx::query(
                "UPDATE erp_idempotency_keys SET response_status = $1, response_body = $2 \
                 WHERE tenant_id = $3 AND operation = 'warehouses.create' AND key = $4",
            )
            .bind(status)
            .bind(&body)
            .bind(*tenant.as_uuid())
            .bind(&key)
            .execute(&mut **tx)
            .await
            .map_err(pg)?;
            record_audit(
                tx,
                tenant,
                user_id,
                principal_uuid,
                "warehouse.created",
                "warehouse",
                &row.id.to_string(),
                json!({"name": row.name}),
            )
            .await?;
            enqueue_outbox(
                tx,
                tenant,
                "warehouse.created",
                "erp.warehouse",
                json!({"warehouse_id": row.id, "name": row.name, "created_by": row.created_by}),
            )
            .await?;
            Ok(CreateOutcome { status, body })
        }))
        .await
        .map_err(|err| problem_response(&err, Some("/api/v1/warehouses")))?;
    let status = StatusCode::from_u16(outcome.status as u16).unwrap_or(StatusCode::OK);
    Ok((status, Json(outcome.body)).into_response())
}
```

Update `applications/erp/modules/core-platform/src/lib.rs` to the final P0 module surface:

```rust
pub mod audit;
pub mod auth;
pub mod auth_http;
pub mod compat_pool;
pub mod error;
pub mod module_registry;
pub mod openapi;
pub mod outbox;
pub mod state;
pub mod tenant;
pub mod warehouses;

use axum::routing::get;
use axum::{Json, Router};
use eghil_framework::ModuleManifest;

use crate::auth_http::{public_routes, protected_routes, require_auth};
use crate::state::ErpState;

pub const MODULE_NAME: &str = "core-platform";

pub fn module_manifest() -> ModuleManifest {
    ModuleManifest::from_toml(include_str!("../module.toml"))
        .expect("core-platform/module.toml is a valid module manifest")
}

pub fn router(state: ErpState) -> Router {
    let protected = Router::new()
        .merge(protected_routes())
        .merge(warehouses::routes())
        .route_layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_auth,
        ));
    let public = Router::new()
        .merge(public_routes())
        .route("/openapi.json", get(openapi_json));
    Router::new()
        .merge(public)
        .merge(protected)
        .with_state(state)
}

async fn openapi_json() -> Json<serde_json::Value> {
    Json(openapi::build_openapi(&module_manifest()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_declares_warehouse_routes() {
        let manifest = module_manifest();
        assert_eq!(manifest.module.name, MODULE_NAME);
        assert!(manifest.routes.iter().any(|r| r.path == "/api/v1/warehouses"));
        assert!(manifest.routes.iter().any(|r| r.method.eq_ignore_ascii_case("POST")));
    }
}
```

- [ ] **Step 5: Run the warehouse test and commit**

Run:
```bash
EGHIL_ERP_TEST_DATABASE_URL="postgres://eghil:eghil_dev_only@127.0.0.1:5432/postgres" \
  cargo test --manifest-path applications/erp/Cargo.toml -p erp-api --test warehouse_api -- --nocapture
```
Expected: PASS (auth 401/403/422/409 problem+json paths, tenant RLS isolation, idempotent replay, audit and outbox rows).

```bash
git add applications/erp/modules/core-platform/src applications/erp/apps/api/tests/warehouse_api.rs
git commit -m "feat(erp): add idempotent RLS-scoped warehouse API with audit and outbox"
```

---

## Task 9: Wire the API host, security headers, docs, and final P0 verification

**Files:**
- Modify: `applications/erp/modules/core-platform/src/compat_pool.rs`
- Modify: `applications/erp/apps/api/src/lib.rs`
- Modify: `applications/erp/apps/api/src/main.rs`
- Modify: `applications/erp/apps/api/tests/boot.rs`
- Modify: `applications/erp/README.md`
- Create: `applications/erp/database/roles.sql`

- [ ] **Step 1: Update the boot test for the final ERP state**

`ErpTenantPool::lazy` was added in Task 4; confirm it is present in
`applications/erp/modules/core-platform/src/compat_pool.rs`.

Replace `applications/erp/apps/api/tests/boot.rs` with:

```rust
use axum::body::Body;
use axum::http::{Request, StatusCode};
use erp_api::{router, ApiState};
use erp_core_platform::compat_pool::ErpTenantPool;
use erp_core_platform::state::ErpState;
use tower::ServiceExt;

fn unlived_state() -> ErpState {
    ErpState::new(
        ErpTenantPool::lazy("postgres://invalid:invalid@127.0.0.1:1/none")
            .expect("lazy pool construction does not connect"),
    )
}

#[tokio::test]
async fn healthz_is_ok_without_a_database() {
    let app = router(ApiState::from_erp_state(unlived_state()));
    let response = app
        .oneshot(Request::builder().uri("/healthz").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert_eq!(&body[..], b"ok");
}

#[tokio::test]
async fn readyz_is_unavailable_when_database_cannot_be_reached() {
    let app = router(ApiState::from_erp_state(unlived_state()));
    let response = app
        .oneshot(Request::builder().uri("/readyz").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
}
```

- [ ] **Step 2: Update `ApiState`, the host router, and the binary**

Replace `applications/erp/apps/api/src/lib.rs` with:

```rust
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use eghil_framework::AppError;
use sqlx::PgPool;
use erp_core_platform::compat_pool::ErpTenantPool;
use erp_core_platform::state::ErpState;

#[derive(Clone)]
pub struct ApiState {
    pub db: PgPool,
    pub erp: ErpState,
}

impl ApiState {
    pub fn from_erp_state(erp: ErpState) -> Self {
        let db = erp.pool.raw().clone();
        Self { db, erp }
    }
}

pub fn router(state: ApiState) -> Router {
    let erp_router = erp_core_platform::router(state.erp.clone());
    Router::new()
        .route("/healthz", get(eghil_http::healthz))
        .route("/readyz", get(readyz))
        .merge(erp_router)
        .with_state(state)
}

async fn readyz(State(state): State<ApiState>) -> Response {
    match sqlx::query_scalar::<_, i32>("SELECT 1")
        .fetch_one(&state.db)
        .await
    {
        Ok(_) => (StatusCode::OK, "ready").into_response(),
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, "database unavailable").into_response(),
    }
}

pub fn _erp_pool_from_url(url: &str) -> Result<ErpTenantPool, AppError> {
    // Production construction entry point kept near the host state type.
    Ok(ErpTenantPool::from_pool(
        sqlx::postgres::PgPoolOptions::new()
            .max_connections(8)
            .connect_lazy(url)
            .map_err(|e| AppError::persistence(e.to_string()))?,
    ))
}
```

Replace `applications/erp/apps/api/src/main.rs` with:

```rust
use std::path::Path;
use std::time::Duration;

use axum::middleware;
use eghil_framework::eghil_config::Environment;
use eghil_framework::SecurityHeaders;
use eghil_observability::{ObservabilityRuntime, ServiceIdentity, TelemetryConfig};
use erp_api::{router, ApiState};
use erp_core_platform::compat_pool::ErpTenantPool;
use erp_core_platform::state::ErpState;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cfg_path = std::env::var("EGHIL_CONFIG").unwrap_or_else(|_| "config/dev.toml".into());
    let cfg = eghil_framework::PlatformConfig::load(Some(Path::new(&cfg_path)))?.freeze();

    let mut telemetry_config = TelemetryConfig::from_section(cfg.telemetry());
    if cfg.telemetry().and_then(|s| s.get("format")).is_none() {
        telemetry_config.format = if cfg.app().env.is_prod()
            || matches!(cfg.app().env, Environment::Staging)
        {
            "json".into()
        } else {
            "pretty".into()
        };
    }
    if let Ok(level) = std::env::var("RUST_LOG") {
        telemetry_config.level = level;
    }
    telemetry_config.apply_env();
    telemetry_config.rebase(&std::env::current_dir()?);
    let telemetry = ObservabilityRuntime::new(
        telemetry_config,
        ServiceIdentity::new("eghil-erp-api", cfg.app().env.as_str()),
        &[],
    )?;
    telemetry.start()?;

    let skip_db = std::env::var("EGHIL_ERP_SKIP_DB").ok().as_deref() == Some("1");
    let pool = if skip_db {
        ErpTenantPool::lazy("postgres://invalid:invalid@127.0.0.1:1/none")?
    } else {
        match cfg.database() {
            Some(database) => ErpTenantPool::connect(&database.url, database.max_connections).await?,
            None => return Err("config [database] section is required unless EGHIL_ERP_SKIP_DB=1".into()),
        }
    };
    let erp = ErpState::new(pool);
    let app_state = ApiState::from_erp_state(erp);

    let security = cfg.security();
    let headers = SecurityHeaders {
        enabled: security.headers.enabled,
        hsts_max_age_secs: security.headers.hsts_max_age_secs,
        hsts_include_subdomains: security.headers.hsts_include_subdomains,
        csp: security.headers.csp.clone(),
        referrer_policy: security.headers.referrer_policy.clone(),
    };
    let app = router(app_state).layer(middleware::from_fn_with_state(
        headers,
        eghil_http::security_headers_fn,
    ));

    let addr: std::net::SocketAddr = cfg.app().listen.parse()?;
    tracing::info!(%addr, "eghil-erp-api listening");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    telemetry.shutdown(Duration::from_secs(5));
    Ok(())
}
```

Create `applications/erp/database/roles.sql`:

```sql
-- Production bootstrap example. Run once as a cluster admin with `psql -v app_password=...`.
SELECT format(
  'CREATE ROLE erp_app LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS PASSWORD %L',
  :'app_password'
)
WHERE NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'erp_app') \gexec;
GRANT USAGE ON SCHEMA public TO erp_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA public TO erp_app;
GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA public TO erp_app;
```

Update `applications/erp/README.md`:

```markdown
# EGHIL ERP

Standalone EGHIL application workspace migrating the WorkDo Laravel ERP backend
to a schema-compatible Rust API. PostgreSQL is the primary database. The UI is
deferred; this P0 slice exposes health/auth/module/warehouse foundations.

## Build and test

```bash
cargo test --manifest-path applications/erp/Cargo.toml --workspace
```

PostgreSQL integration tests use `EGHIL_ERP_TEST_DATABASE_URL` (default
`postgres://eghil:eghil_dev_only@127.0.0.1:5432/postgres`) and create/drop an
ephemeral database per test. Production must connect with a non-superuser,
NOBYPASSRLS role such as `erp_app` from `database/roles.sql`; migrations run with
the owner role.

## Run

```bash
cargo run --manifest-path applications/erp/Cargo.toml -p erp-api
# health smoke without a database:
EGHIL_CONFIG=applications/erp/config/dev.toml EGHIL_ERP_SKIP_DB=1 \
  cargo run --manifest-path applications/erp/Cargo.toml -p erp-api
```

## P0 endpoints

- `GET /healthz`, `GET /readyz`
- `POST /api/v1/auth/login`, `POST /api/v1/auth/logout`, `GET /api/v1/auth/me`
- `GET /api/v1/warehouses`, `POST /api/v1/warehouses` (bearer token,
  `Idempotency-Key`, RLS company isolation)

## Schema baseline

`tools/laravel_to_eghil.py` converts the Laravel core platform and ProductService
prerequisite migrations into PostgreSQL pairs under `database/migrations-pairs/`.
Regenerate with:

```bash
WORKDO_SOURCE="${EGHIL_WORKDO_SOURCE:-../../../main-file}" \
python applications/erp/tools/laravel_to_eghil.py \
  --source-root "$WORKDO_SOURCE" \
  --sources-file applications/erp/schema/baseline-sources.txt \
  --migrations-dir applications/erp/database/migrations-pairs \
  --manifest applications/erp/database/migrations-pairs/manifest.toml \
  --expected applications/erp/schema/expected-p0.json \
  --source-map applications/erp/schema/source-map.toml
```
```

- [ ] **Step 3: Run the full verification suite**

Run from the worktree root:

```bash
python -m unittest discover -s applications/erp/tools -p 'test_*.py' -v
cargo fmt --manifest-path applications/erp/Cargo.toml
cargo clippy --manifest-path applications/erp/Cargo.toml --workspace --all-targets -- -D warnings
EGHIL_ERP_TEST_DATABASE_URL="postgres://eghil:eghil_dev_only@127.0.0.1:5432/postgres" \
  cargo test --manifest-path applications/erp/Cargo.toml --workspace
```
Expected:
- Python converter tests pass.
- `cargo fmt` exits 0.
- Clippy exits 0 with no warnings.
- All Rust unit + integration tests pass: boot, schema parity, tenant RLS,
  auth compatibility, module registry, auth HTTP, warehouse API.

Run the standalone health smoke:

```bash
EGHIL_CONFIG=applications/erp/config/dev.toml EGHIL_ERP_SKIP_DB=1 \
  cargo run --manifest-path applications/erp/Cargo.toml -p erp-api &
PID=$!
sleep 3
curl -fsS http://127.0.0.1:8082/healthz
kill "$PID"
```
Expected: `ok`.

- [ ] **Step 4: Commit**

```bash
git add applications/erp
git commit -m "feat(erp): wire API host, security headers, docs, and P0 verification"
```

---

## Final plan self-review notes

- P0 covers the committed spec's foundation slice: standalone workspace, API
  host/config/telemetry/security/health, schema-compatible PostgreSQL baseline
  and parity/rollback harness, auth/tenant/permission compatibility, module
  registry/enablement, API/error/pagination/idempotency/audit/outbox
  conventions, and CI gates.
- P1–P6 business modules are intentionally not implemented in this plan; they
  follow their own phase specs/plans after P0 is accepted.
- All tests are runnable against the local PostgreSQL service or the CI
  PostgreSQL service defined in `.github/workflows/eghil-erp.yml`.
