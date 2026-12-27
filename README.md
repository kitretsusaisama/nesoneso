# EGHIL

EGHIL is a Rust application framework: one public facade crate (`eghil`,
imported as `eghil_framework`), a workspace of private implementation packages,
an `eghil` CLI, and a host/worker pair. The repository builds and runs with
[`mitts`](https://github.com/kelson/mitts) — a cargo-compatible Rust build tool —
instead of `cargo`. Every `mitts` command takes the same flags as the matching
`cargo` command (`mitts run`, `mitts build`, `mitts test`, `mitts check`,
`mitts clippy`, `mitts fmt`).

## Quick start

See [`docs/getting-started.md`](docs/getting-started.md) for the full first-run
guide and [`docs/installation.md`](docs/installation.md) for release installers.

### Run the repository host

```bash
# 1. Database: dedicated local PostgreSQL 16 + MySQL 8 databases
#    (docker compose provisions both and runs the bootstrap below)
#    PostgreSQL: postgres://eghil:eghil_dev_only@127.0.0.1:5432/eghil
#    MySQL:      mysql://eghil:eghil_dev_only@127.0.0.1:3306/eghil
docker compose up -d
mitts run -p eghil-cli -- migrate                    # PostgreSQL (config/dev.toml)
mitts run -p eghil-cli -- migrate:status
EGHIL_CONFIG=config/dev-mysql.toml mitts run -p eghil-cli -- migrate   # MySQL
EGHIL_CONFIG=config/dev-mysql.toml mitts run -p eghil-cli -- migrate:status

# 2. Start the API host
mitts run -p eghil-cli -- serve --host 127.0.0.1 --port 8180
```

### Create and run a new application

From an installed `eghil` binary:

```bash
eghil new my-app
cd my-app
eghil serve          # http://127.0.0.1:8000
```

From this checkout, the same runnable scaffold is available through either CLI:

```bash
mitts run -p eghil-cli -- new my-app
# or through the fused binary's runnable scaffold:
mitts run -p eghil-console -- new my-app --standalone --deps-root .
cd my-app
mitts test
mitts run          # http://127.0.0.1:8080
# or, with the installed CLI: eghil serve  (http://127.0.0.1:8000)
```

The generated application depends on exactly one crate (`eghil`, aliased as
`eghil_framework`), boots through `Eghil::app(..)`, serves `/`, `/health` and the
host endpoints (`/healthz`, `/readyz`, `/_host/plan`, `/_host/modules`), and
carries its own migration set (`database/migrations*` and
`database/migrations-pairs`).

To generate a self-contained project outside any workspace checkout:

```bash
eghil new my-app --standalone
eghil new my-app --standalone --deps-root /path/to/fused/eghil
```

Use `--modular` (or `--with-starter`) for the modular `module.toml` project
template; inside the framework repository, `eghil new` continues to create
`applications/<name>` workspace members by default.

### Database bootstrap

`docker compose up -d` provisions both databases, the PostgreSQL separated
roles (via `database/roles.sql`) and enables the dev-only MySQL trigger flag.

For existing local servers, run once as an administrator:

```bash
# PostgreSQL: create separated roles, then let the app/migration user assume them
psql "$ADMIN_URL" -v owner_password=dev_owner_pw -v platform_password=dev_platform_pw \
  -v report_password=dev_report_pw -v trust_verifier_password=dev_trust_verifier_pw \
  -v key_agent_password=dev_key_agent_pw -f database/roles.sql
psql "$ADMIN_URL" -c "GRANT eghil_owner, eghil_platform, eghil_tenant TO eghil"

# MySQL: the migrations create SIGNAL triggers under binary logging
mysql -u root -p -e "SET PERSIST log_bin_trust_function_creators = 1"
```

## CLI

There are two command-line surfaces:

- `tooling/eghil-cli` — the standalone product CLI (`mitts run -p eghil-cli -- <command>`):
  `new`, `make:*`, `check`, `doctor`, `config:show`, `migrate`, `migrate:status`,
  `migrate:rollback`, `serve`, `queue:work`, `route:list`, `event:replay`,
  `worker:drain`, `about`, `dev`, `release verify`, `release:inspect`,
  `rollout:*`, `infra:*`, `data:*`, `query:explain`, `lineage:trace`,
  `extension:*`, and the database-backed runtime listings. Every command reads or
  mutates real state; nothing returns a fixed demo payload.
- `tooling/eghil-console` — the operator console and fused-package entry point
  (`eghil` binary), with the repository-level administration surface
  (`promote`, `rollback`, `queue:*`, `schedule:*`, `pkg:*`, `db:*`, …).

The product CLI selects its database from `[database]` in the config file, or
from `EGHIL_DATABASE_DRIVER` / `EGHIL_DATABASE_URL`:

| Driver | Config | URL |
|---|---|---|
| PostgreSQL (default) | `config/dev.toml` | `postgres://eghil:eghil_dev_only@127.0.0.1:5432/eghil` |
| MySQL | `config/dev-mysql.toml` | `mysql://eghil:eghil_dev_only@127.0.0.1:3306/eghil` |

## Verification

```bash
mitts check --workspace
mitts test  --workspace
mitts clippy --workspace -- -D warnings
mitts fmt   --all -- --check
mitts run -p xtask -- dep-rules
mitts run -p xtask -- sdk-clean-machine    # full clean-machine acceptance
```

## Documentation

- [`docs/installation.md`](docs/installation.md) — one-line installers and release verification
- [`docs/getting-started.md`](docs/getting-started.md) — first application, configuration, migrations, serving and testing
- [`tooling/eghil-cli/CLI-REFERENCE.md`](tooling/eghil-cli/CLI-REFERENCE.md) — product CLI command reference
- [`platform/eghil-auth/README.md`](platform/eghil-auth/README.md) — native auth capability matrix

## Layout

| Path | Responsibility |
|---|---|
| `framework/eghil` | Public application-facing facade (`eghil_framework`) |
| `crates/*` | Umbrella integration packages (kernel, runtime, application, adapters, control, release, build, testkit) |
| `platform/*` | Framework capabilities and implementation packages |
| `tooling/eghil-cli` | Standalone product CLI |
| `tooling/eghil-console` | Operator console / fused `eghil` binary |
| `examples/*` | Host demo and example applications |
| `database/` | Migrations (PostgreSQL + MySQL) and rollback-capable migration pairs |
| `config/` | `dev.toml` (PostgreSQL) and `dev-mysql.toml` (MySQL) |
| `conformance/` | Contract fixtures and JSON schemas used by tests |
| `xtask/` | Repository automation (`mitts run -p xtask -- <task>`) |

## Notes

- Rust is pinned to `1.92.0` by `rust-toolchain.toml` (MSRV `1.92`).
- The committed dev credentials (`eghil` / `eghil_dev_only`) are local
  development values only; never reuse them in staging or production.
- `docker-compose.yml` provides containerised PostgreSQL/MySQL/MinIO as an
  alternative to local servers.
