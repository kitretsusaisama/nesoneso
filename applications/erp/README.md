# EGHIL ERP

Standalone EGHIL application workspace migrating the WorkDo Laravel ERP backend
to a schema-compatible Rust API. PostgreSQL is the primary database. The UI is
deferred; this P0 slice exposes health/auth/module/warehouse foundations.

## Build and test

```bash
python -m unittest discover -s applications/erp/tools -p 'test_*.py' -v
cargo fmt --manifest-path applications/erp/Cargo.toml --all
cargo clippy --manifest-path applications/erp/Cargo.toml --workspace --all-targets -- -D warnings
cargo test --manifest-path applications/erp/Cargo.toml --workspace
```

PostgreSQL integration tests use `EGHIL_ERP_TEST_DATABASE_URL` (default
`postgres://eghil:eghil_dev_only@127.0.0.1:5432/postgres`). When the configured
role has `CREATEDB`, each test creates and drops an ephemeral database; otherwise
it falls back to an isolated schema in a role-owned database and drops it after
the test. Production must connect with a non-superuser, NOBYPASSRLS role such
as `erp_app` from `database/roles.sql`; migrations run with the owner role.

## Run

```bash
cargo run --manifest-path applications/erp/Cargo.toml -p erp-api
# health smoke without a database:
EGHIL_CONFIG=applications/erp/config/dev.toml EGHIL_ERP_SKIP_DB=1 \
  cargo run --manifest-path applications/erp/Cargo.toml -p erp-api
```

## P0 endpoints

- `GET /healthz`, `GET /readyz`, `GET /openapi.json`
- `POST /api/v1/auth/login`, `POST /api/v1/auth/logout`, `GET /api/v1/auth/me`
- `GET /api/v1/warehouses`, `POST /api/v1/warehouses` (bearer token,
  `Idempotency-Key`, RLS company isolation)

## Schema baseline

`tools/laravel_to_eghil.py` converts the Laravel core platform and ProductService
prerequisite migrations into PostgreSQL pairs under `database/migrations-pairs/`.
It also emits MySQL companion pairs required by the shared EGHIL migration-pair
manifest validator. Regenerate with:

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
