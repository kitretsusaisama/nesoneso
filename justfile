# EGHIL framework — developer commands (mitts)

set windows-shell := ["powershell.exe", "-NoLogo", "-Command"]

# Built by just rather than the shell, so the expansion is identical under
# PowerShell and sh (a `${VAR:-default}` here breaks on the Windows shell).
fuse-target := env_var_or_default("EGHIL_FUSE_TARGET", home_directory() / ".cache" / "eghil" / "fuse-verify")

default: check

# one-command dev environment (requires local PostgreSQL/MySQL, or docker compose)
dev:
    docker compose up -d
    mitts run -p eghil-host-demo

check:
    mitts check --workspace
    mitts run -p xtask -- dep-rules

fmt:
    mitts fmt --all

lint:
    mitts clippy --workspace -- -D warnings

test:
    mitts test --workspace

verify:
    mitts check --workspace
    mitts test --workspace --exclude xtask
    mitts run -p xtask -- dep-rules
    mitts run -p xtask -- graph-coverage

db-up:
    docker compose up -d

db-down:
    docker compose down

# database (default: config/dev.toml -> PostgreSQL; override with EGHIL_CONFIG)
migrate:
    mitts run -p eghil-cli -- migrate

# MySQL migrations; each shell needs its own env-assignment syntax.
[unix]
migrate-mysql:
    EGHIL_CONFIG=config/dev-mysql.toml mitts run -p eghil-cli -- migrate

[windows]
migrate-mysql:
    $env:EGHIL_CONFIG = 'config/dev-mysql.toml'; mitts run -p eghil-cli -- migrate

migrate-status:
    mitts run -p eghil-cli -- migrate:status

serve:
    mitts run -p eghil-cli -- serve

# --- release engineering ---

# one-crate distribution: flatten the publishable closure into the single
# `eghil` package under target/fuse/eghil
fuse:
    mitts run --manifest-path Cargo.toml -p xtask -- fuse

# the fusion drift gate: a fresh fuse must match the staged package byte-for-byte
fuse-check:
    mitts run --manifest-path Cargo.toml -p xtask -- fuse --check

# compile the staged fused crate
fuse-verify: fuse
    mitts check --config 'profile.dev.debug=0' --target-dir "{{fuse-target}}" --manifest-path target/fuse/eghil/Cargo.toml

fuse-verify-all: fuse
    mitts check --all-features --config 'profile.dev.debug=0' --target-dir "{{fuse-target}}" --manifest-path target/fuse/eghil/Cargo.toml

# clean-machine acceptance: generate, build and test a fresh project outside the
# checkout from the fused package and the built `eghil` binary
clean-machine:
    mitts run --manifest-path Cargo.toml -p xtask -- sdk-clean-machine

# validate the single crate without uploading
fuse-publish-dry: fuse
    mitts publish --dry-run --no-verify --manifest-path target/fuse/eghil/Cargo.toml

# installers against a local HTTP release fixture
install-test:
    bash install/tests/run.sh

publish-dry:
    mitts run -p xtask -- publish --dry-run

publish:
    mitts run -p xtask -- publish

bump VERSION:
    mitts run -p xtask -- bump {{VERSION}}
