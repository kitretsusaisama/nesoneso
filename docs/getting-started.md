# Getting started with EGHIL

EGHIL is a Rust backend framework distributed as one facade crate (`eghil`,
imported as `eghil_framework`) plus a single CLI binary. An application generated
by the scaffold depends on that facade and nothing else at the framework layer.

## Requirements

- Rust 1.92+ (`rust-toolchain.toml` pins 1.92.0)
- [`mitts`](https://github.com/kelson/mitts), the Cargo-compatible build tool used by this repository
- Docker (optional, for the local PostgreSQL/MySQL development fabric)

If you are working inside the repository checkout, use `mitts run -p ...` to
run the CLIs directly. If you installed a release, use `eghil` directly.

## Create a runnable application

From an installed `eghil` binary outside the framework checkout:

```bash
eghil new my-app
cd my-app
eghil serve
```

`eghil serve` defaults to `http://127.0.0.1:8000` and waits for the listener
before reporting the running server.

From a source checkout, use either the product CLI or the fused binary's
runnable scaffold:

```bash
mitts run -p eghil-cli -- new my-app
# or:
mitts run -p eghil-console -- new my-app --standalone --deps-root .
cd my-app
mitts test
mitts run          # http://127.0.0.1:8080
# or, with the installed CLI: eghil serve  (http://127.0.0.1:8000)
```

Open `http://127.0.0.1:8080/` with `mitts run` (or `http://127.0.0.1:8000/`
with `eghil serve`). The generated project contains:

- `Cargo.toml` — one dependency on the `eghil` facade, aliased as `eghil_framework`
- `src/main.rs` — boots through `Eghil::app("my-app")`
- `src/routes.rs` — your route table (`/` and `/health` initially)
- `tests/smoke.rs` — boots a real prepared application and checks configuration
- `config/app.toml` — schema-checked configuration
- `config/.env.example` — environment override template
- `database/migrations*` and `database/migrations-pairs/` — application migrations
- `application.toml` and `.eghil/starter.lock` — application identity and starter digest

### Out-of-repo generation

Use `--standalone` to generate a self-contained project whose manifest does not
reference a checkout-relative path. By default it pins the published framework
version; pass `--deps-root` to link a local fused package or repository checkout:

```bash
# Published version (eghil = "=0.1.0")
eghil new my-app --standalone

# Local fused package or repository checkout
eghil new my-app --standalone --deps-root /path/to/fused/eghil
eghil new my-app --standalone --deps-root /path/to/eghil/checkout
```

Outside the framework workspace, `eghil new my-app` uses the runnable scaffold by
default. Pass `--modular` (or `--with-starter`) to generate the modular
`module.toml` project template instead.

## Configure and migrate

The generated application reads `config/app.toml`. Environment variables
override the file. The default PostgreSQL URL is development-only; replace it
for any shared environment.

```bash
export EGHIL_DATABASE_DRIVER=postgres
export EGHIL_DATABASE_URL=postgres://eghil:eghil_dev_only@127.0.0.1:5432/eghil
eghil migrate
eghil migrate:status
```

MySQL is selected with `EGHIL_DATABASE_DRIVER=mysql` and a MySQL URL.

For the repository's own database fabric, run `docker compose up -d` and follow
the bootstrap notes in the repository `README.md`.

## Build and test

```bash
mitts check
mitts test
```

The generated `tests/smoke.rs` asserts that the application prepares, loads its
configuration, and composes the host routes. A malformed `config/app.toml` is
refused at boot rather than silently ignored.

## Run

```bash
eghil serve                              # http://127.0.0.1:8000
eghil serve --host 127.0.0.1 --port 19090
eghil serve --dry-run                    # print the launch plan only

# Direct binary run (also works):
mitts run                                # http://127.0.0.1:8080
EGHIL_APP_LISTEN=127.0.0.1:19080 mitts run
```

Useful endpoints:

| Path | Purpose |
|---|---|
| `/` | Sample application route |
| `/health` | Application liveness |
| `/healthz` | Host process health |
| `/readyz` | 200 when tracked modules are serving, else 503 |
| `/_host/plan` | Compiled application plan |
| `/_host/modules` | Module serving state |

## From the installed CLI

The fused `eghil` binary exposes the same project workflow:

```bash
eghil new my-app        # runnable scaffold outside the framework workspace
cd my-app
eghil serve             # starts the generated application
eghil migrate           # run application migrations once a database is configured
eghil doctor
eghil check
eghil about
```

For a modular project (`eghil new my-app --modular --standalone`), the project
carries `module.toml`, `src/lib.rs`, `eghil.toml` and dev configuration; run
`mitts check` and `mitts test` inside it, then `eghil up` to bring up its dev
database.

## Clean-machine acceptance

The distribution is accepted only if a fresh directory outside the checkout can
be generated, built and tested against the fused package:

```bash
mitts run -p xtask -- fuse
mitts build --manifest-path target/fuse/eghil/Cargo.toml --release
mitts run -p xtask -- sdk-clean-machine
```

The lane is also exposed as `just clean-machine`. It proves the generated
manifest has its own `[workspace]`, exactly one `eghil` dependency, no path
dependency escaping the project, an offline test pass, and a valid
`eghil up --dry-run` plan.

## Next steps

- [`installation.md`](installation.md) — release installers and trust verification
- [`README.md`](README.md) — documentation index
- [`../platform/eghil-auth/README.md`](../platform/eghil-auth/README.md) — native auth/SSO capabilities
