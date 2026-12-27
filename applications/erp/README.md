# EGHIL ERP

Standalone EGHIL application workspace migrating the WorkDo Laravel ERP backend
to a schema-compatible Rust API. PostgreSQL is the primary database.

```bash
cargo test --manifest-path applications/erp/Cargo.toml
cargo run --manifest-path applications/erp/Cargo.toml -p erp-api
```
