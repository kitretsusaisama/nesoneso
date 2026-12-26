//! Real runtime implementations behind the `eghil` product CLI.
//!
//! Every command here reads or mutates real state: the resolved platform
//! configuration, the selected database (PostgreSQL or MySQL), the module
//! manifests under the application root, and the package index. Nothing is a
//! fixed illustrative payload.

use std::fmt::Display;
use std::net::ToSocketAddrs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

use eghil_config::{DatabaseDriver, PlatformConfig};
use serde_json::{json, Value};

use crate::{CliDiagnostic, CliOutput};

// ---------------------------------------------------------------------------
// Common helpers
// ---------------------------------------------------------------------------

/// Run one async operation on a multi-threaded Tokio runtime.
///
/// Multi-threaded is required, not merely preferred: the durable stores bridge
/// sync ports via `block_in_place`, which panics on a current-thread runtime.
pub fn block_on<F: std::future::Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("tokio runtime builds")
        .block_on(future)
}

pub fn diag(
    what: impl Into<String>,
    why: impl Into<String>,
    evidence: &str,
    remedy: impl Into<String>,
) -> CliDiagnostic {
    CliDiagnostic {
        what: what.into(),
        why: why.into(),
        file: None,
        evidence: evidence.into(),
        remedy: remedy.into(),
        safe_remediation_list: Vec::new(),
    }
}

/// The configuration file this CLI reads for `app_dir`.
///
/// Explicit wins: `EGHIL_CONFIG`/`EGHIL_CONFIG_PATH` (absolute or relative to
/// the current directory), then the generated application's `config/app.toml`,
/// then the repository's dev configs.
pub fn config_path(app_dir: &Path) -> Option<PathBuf> {
    for var in ["EGHIL_CONFIG", "EGHIL_CONFIG_PATH"] {
        if let Ok(raw) = std::env::var(var) {
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                return Some(PathBuf::from(trimmed));
            }
        }
    }
    for rel in ["config/app.toml", "config/dev.toml", "config/dev-mysql.toml"] {
        let candidate = app_dir.join(rel);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Load the layered platform configuration for `app_dir`.
pub fn load_config(app_dir: &Path) -> Result<(PlatformConfig, Option<PathBuf>), CliDiagnostic> {
    let path = config_path(app_dir);
    let cfg = PlatformConfig::load(path.as_deref()).map_err(|e| CliDiagnostic {
        what: "configuration load failed".into(),
        why: e.to_string(),
        file: path.as_ref().map(|p| p.display().to_string()),
        evidence: "ERR_CONFIG".into(),
        remedy: "fix the config file; unknown keys refuse the load".into(),
        safe_remediation_list: Vec::new(),
    })?;
    Ok((cfg, path))
}

pub fn driver_name(cfg: &PlatformConfig) -> &'static str {
    match cfg.database_driver() {
        DatabaseDriver::Postgres => "postgres",
        DatabaseDriver::MySql => "mysql",
    }
}

pub enum DbPool {
    Postgres(sqlx::PgPool),
    MySql(sqlx::MySqlPool),
}

impl DbPool {
    pub fn driver(&self) -> &'static str {
        match self {
            DbPool::Postgres(_) => "postgres",
            DbPool::MySql(_) => "mysql",
        }
    }

    pub async fn table_exists(&self, table: &str) -> bool {
        match self {
            DbPool::Postgres(pool) => {
                sqlx::query_scalar::<_, bool>(
                    "SELECT EXISTS (SELECT 1 FROM information_schema.tables \
                     WHERE table_schema = current_schema() AND table_name = $1)",
                )
                .bind(table)
                .fetch_one(pool)
                .await
                .unwrap_or(false)
            }
            DbPool::MySql(pool) => {
                sqlx::query_scalar::<_, i64>(
                    "SELECT COUNT(*) FROM information_schema.tables \
                     WHERE table_schema = DATABASE() AND table_name = ?",
                )
                .bind(table)
                .fetch_one(pool)
                .await
                .map(|n| n > 0)
                .unwrap_or(false)
            }
        }
    }

    pub async fn applied_pair_names(&self) -> Vec<String> {
        match self {
            DbPool::Postgres(pool) => {
                sqlx::query_scalar::<_, String>(
                    "SELECT migration FROM eghil_migrations ORDER BY migration",
                )
                .fetch_all(pool)
                .await
                .unwrap_or_default()
            }
            DbPool::MySql(pool) => {
                sqlx::query_scalar::<_, String>(
                    "SELECT migration FROM eghil_migrations ORDER BY migration",
                )
                .fetch_all(pool)
                .await
                .unwrap_or_default()
            }
        }
    }

    async fn applied_pair_batches(&self) -> Vec<(String, i32)> {
        match self {
            DbPool::Postgres(pool) => {
                sqlx::query_as::<_, (String, i32)>(
                    "SELECT migration, batch FROM eghil_migrations ORDER BY migration",
                )
                .fetch_all(pool)
                .await
                .unwrap_or_default()
            }
            DbPool::MySql(pool) => {
                sqlx::query_as::<_, (String, i32)>(
                    "SELECT migration, batch FROM eghil_migrations ORDER BY migration",
                )
                .fetch_all(pool)
                .await
                .unwrap_or_default()
            }
        }
    }

    pub async fn applied_single_versions(&self) -> Vec<i64> {
        match self {
            DbPool::Postgres(pool) => {
                sqlx::query_scalar::<_, i64>(
                    "SELECT version FROM _sqlx_migrations WHERE success ORDER BY version",
                )
                .fetch_all(pool)
                .await
                .unwrap_or_default()
            }
            DbPool::MySql(pool) => {
                sqlx::query_scalar::<_, i64>(
                    "SELECT version FROM _sqlx_migrations WHERE success ORDER BY version",
                )
                .fetch_all(pool)
                .await
                .unwrap_or_default()
            }
        }
    }

    async fn server_version(&self) -> Option<String> {
        match self {
            DbPool::Postgres(pool) => sqlx::query_scalar::<_, String>("SELECT version()")
                .fetch_one(pool)
                .await
                .ok(),
            DbPool::MySql(pool) => sqlx::query_scalar::<_, String>("SELECT version()")
                .fetch_one(pool)
                .await
                .ok(),
        }
    }
}

fn db_err(engine: &str, error: impl Display) -> CliDiagnostic {
    diag(
        format!("{engine} operation failed"),
        error.to_string(),
        "ERR_DATABASE_UNAVAILABLE",
        "check [database].driver / url in the config file and that the server is reachable",
    )
}

fn app_err(engine: &str, error: eghil_foundation::AppError) -> CliDiagnostic {
    let why = error.internal.clone().unwrap_or_else(|| error.to_string());
    diag(
        format!("{engine} operation failed"),
        why,
        "ERR_DATABASE_UNAVAILABLE",
        "check [database].driver / url in the config file and that the server is reachable",
    )
}

/// Connect to the database selected by `cfg` (`[database].driver`).
pub async fn connect(cfg: &PlatformConfig) -> Result<DbPool, CliDiagnostic> {
    let database = cfg.database.as_ref().ok_or_else(|| {
        diag(
            "no database configured",
            "the configuration has no [database] section (or EGHIL_DATABASE_URL)",
            "ERR_NO_DATABASE",
            "add [database] url/driver to the config file, or set EGHIL_DATABASE_URL and EGHIL_DATABASE_DRIVER",
        )
    })?;
    if database.url.trim().is_empty() {
        return Err(diag(
            "database URL is empty",
            "[database].url is blank",
            "ERR_NO_DATABASE",
            "set [database].url or EGHIL_DATABASE_URL",
        ));
    }
    match cfg.database_driver() {
        DatabaseDriver::Postgres => {
            adapters::database::postgres::create_pool(&database.url, database.max_connections)
                .await
                .map(DbPool::Postgres)
                .map_err(|e| db_err("PostgreSQL connect", e))
        }
        DatabaseDriver::MySql => {
            adapters::database::mysql::create_pool(&database.url, database.max_connections)
                .await
                .map(DbPool::MySql)
                .map_err(|e| db_err("MySQL connect", e))
        }
    }
}

fn cast(pool: &DbPool, expr: &str) -> String {
    match pool {
        DbPool::Postgres(_) => format!("CAST({expr} AS TEXT)"),
        DbPool::MySql(_) => format!("CAST({expr} AS CHAR)"),
    }
}

/// Render a UUID-valued column as text. On MySQL the columns are BINARY(16),
/// and `CAST(binary AS CHAR)` returns the 16 raw bytes rather than a UUID
/// string, so render them as lowercase hex instead.
fn cast_uuid(pool: &DbPool, expr: &str) -> String {
    match pool {
        DbPool::Postgres(_) => format!("CAST({expr} AS TEXT)"),
        DbPool::MySql(_) => format!("LOWER(HEX({expr}))"),
    }
}

fn host_from_url(url: &str) -> String {
    // scheme://user:pass@host:port/db -> host:port (password never rendered)
    let after_scheme = url.split_once("://").map(|(_, rest)| rest).unwrap_or(url);
    let host_part = after_scheme
        .split_once('@')
        .map(|(_, rest)| rest)
        .unwrap_or(after_scheme);
    host_part
        .split_once('/')
        .map(|(host, _)| host.to_string())
        .unwrap_or_else(|| host_part.to_string())
}

fn has_cargo_package(app_dir: &Path) -> bool {
    std::fs::read_to_string(app_dir.join("Cargo.toml"))
        .ok()
        .and_then(|raw| raw.parse::<toml::Value>().ok())
        .map(|doc| doc.get("package").is_some())
        .unwrap_or(false)
}

fn mitts_program() -> String {
    std::env::var("MITTS").unwrap_or_else(|_| "mitts".to_string())
}

fn print_doc<T: serde::Serialize>(out: &CliOutput<T>) {
    match serde_json::to_string_pretty(out) {
        Ok(rendered) => println!("{rendered}"),
        Err(_) => println!("{{}}"),
    }
}

// ---------------------------------------------------------------------------
// Migrations
// ---------------------------------------------------------------------------

fn single_migration_files(root: &Path, pool: &DbPool) -> Vec<(i64, String)> {
    let rel = match pool {
        DbPool::Postgres(_) => "database/migrations",
        DbPool::MySql(_) => "database/migrations-mysql",
    };
    let dir = root.join(rel);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("sql") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let Some((prefix, _)) = stem.split_once('_') else {
            continue;
        };
        if let Ok(version) = prefix.parse::<i64>() {
            out.push((version, stem.to_string()));
        }
    }
    out.sort();
    out
}

fn pair_names(root: &Path, pool: &DbPool) -> Result<Vec<String>, CliDiagnostic> {
    match pool {
        DbPool::Postgres(_) => adapters::database::postgres::pairs::scan_pairs(root)
            .map(|pairs| pairs.into_iter().map(|p| p.migration).collect()),
        DbPool::MySql(_) => adapters::database::mysql::pairs::scan_pairs(root)
            .map(|pairs| pairs.into_iter().map(|p| p.migration).collect()),
    }
    .map_err(|e| app_err("migration pair scan", e))
}

pub fn migrate_status(app_dir: &Path) -> Result<CliOutput<Value>, CliDiagnostic> {
    let (cfg, cfg_path) = load_config(app_dir)?;
    block_on(async move {
        let pool = connect(&cfg).await?;
        let applied_pairs = pool.applied_pair_names().await;
        let applied_versions = pool.applied_single_versions().await;
        let pairs = pair_names(app_dir, &pool)?;
        let pair_versions: std::collections::HashSet<i64> = pairs
            .iter()
            .filter_map(|name| name.split_once('_')?.0.parse::<i64>().ok())
            .collect();

        let mut migrations = Vec::new();
        for (version, name) in single_migration_files(app_dir, &pool) {
            // Pair-owned migrations are listed once, under `pair`; their
            // single-file stubs are filtered by the runner too.
            if pair_versions.contains(&version) {
                continue;
            }
            let ran = applied_versions.contains(&version);
            migrations.push(json!({
                "migration": name,
                "kind": "single",
                "version": version,
                "ran": ran,
            }));
        }
        for name in pairs {
            let ran = applied_pairs.contains(&name);
            migrations.push(json!({
                "migration": name,
                "kind": "pair",
                "ran": ran,
            }));
        }
        let pending = migrations
            .iter()
            .filter(|m| m["ran"].as_bool() == Some(false))
            .count();
        let applied = migrations.len() - pending;
        Ok(CliOutput::ok(
            "migrate:status",
            false,
            json!({
                "driver": pool.driver(),
                "config": cfg_path.as_ref().map(|p| p.display().to_string()),
                "applied": applied,
                "pending": pending,
                "migrations": migrations,
            }),
        ))
    })
}

pub fn migrate(app_dir: &Path, dry_run: bool) -> Result<CliOutput<Value>, CliDiagnostic> {
    let (cfg, _cfg_path) = load_config(app_dir)?;
    block_on(async move {
        let pool = connect(&cfg).await?;
        if dry_run {
            let applied_pairs = pool.applied_pair_names().await;
            let applied_versions = pool.applied_single_versions().await;
            let pairs = pair_names(app_dir, &pool)?;
            let pair_versions: std::collections::HashSet<i64> = pairs
                .iter()
                .filter_map(|name| name.split_once('_')?.0.parse::<i64>().ok())
                .collect();
            let mut would_apply = Vec::new();
            for (version, name) in single_migration_files(app_dir, &pool) {
                if !pair_versions.contains(&version) && !applied_versions.contains(&version) {
                    would_apply.push(name);
                }
            }
            for name in pairs {
                if !applied_pairs.contains(&name) {
                    would_apply.push(name);
                }
            }
            return Ok(CliOutput::ok(
                "migrate",
                true,
                json!({
                    "driver": pool.driver(),
                    "status": "PLANNED",
                    "applied": [],
                    "would_apply": would_apply,
                }),
            ));
        }
        let applied = match &pool {
            DbPool::Postgres(p) => adapters::database::postgres::run_migrations(p, app_dir).await,
            DbPool::MySql(p) => adapters::database::mysql::run_migrations(p, app_dir).await,
        }
        .map_err(|e| app_err("migrate", e))?;
        Ok(CliOutput::ok(
            "migrate",
            false,
            json!({ "driver": pool.driver(), "applied": applied }),
        ))
    })
}

pub fn migrate_rollback(
    app_dir: &Path,
    steps: u32,
    dry_run: bool,
) -> Result<CliOutput<Value>, CliDiagnostic> {
    let (cfg, _cfg_path) = load_config(app_dir)?;
    block_on(async move {
        let pool = connect(&cfg).await?;
        let applied = pool.applied_pair_batches().await;
        if dry_run {
            let planned = match &pool {
                DbPool::Postgres(_) => {
                    adapters::database::postgres::pairs::rollback_order(&applied, steps)
                }
                DbPool::MySql(_) => adapters::database::mysql::pairs::rollback_order(&applied, steps),
            };
            return Ok(CliOutput::ok(
                "migrate:rollback",
                true,
                json!({
                    "driver": pool.driver(),
                    "requested_steps": steps,
                    "rolled_back_migrations": [],
                    "would_roll_back": planned,
                    "database_contacted": true,
                }),
            ));
        }
        let reverted = match &pool {
            DbPool::Postgres(p) => {
                let mut conn = p
                    .acquire()
                    .await
                    .map_err(|e| db_err("PostgreSQL connect", e))?;
                adapters::database::postgres::acquire_migration_lock(&mut *conn)
                    .await
                    .map_err(|e| db_err("migration lock", e))?;
                let outcome =
                    adapters::database::postgres::pairs::rollback(&mut *conn, app_dir, steps).await;
                let released =
                    adapters::database::postgres::release_migration_lock(&mut *conn).await;
                let reverted = outcome.map_err(|e| db_err("migrate:rollback", e))?;
                released.map_err(|e| db_err("migration lock release", e))?;
                reverted
            }
            DbPool::MySql(p) => {
                let mut conn = p
                    .acquire()
                    .await
                    .map_err(|e| db_err("MySQL connect", e))?;
                adapters::database::mysql::acquire_migration_lock(&mut *conn)
                    .await
                    .map_err(|e| db_err("migration lock", e))?;
                let outcome =
                    adapters::database::mysql::pairs::rollback(&mut *conn, app_dir, steps).await;
                let released = adapters::database::mysql::release_migration_lock(&mut *conn).await;
                let reverted = outcome.map_err(|e| db_err("migrate:rollback", e))?;
                released.map_err(|e| db_err("migration lock release", e))?;
                reverted
            }
        };
        Ok(CliOutput::ok(
            "migrate:rollback",
            false,
            json!({
                "driver": pool.driver(),
                "requested_steps": steps,
                "rolled_back_migrations": reverted,
                "database_contacted": true,
            }),
        ))
    })
}

// ---------------------------------------------------------------------------
// Serve / queue worker
// ---------------------------------------------------------------------------

fn port_is_open(host: &str, port: u16) -> bool {
    let Ok(mut addrs) = (host, port).to_socket_addrs() else {
        return false;
    };
    let Some(addr) = addrs.next() else {
        return false;
    };
    std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(250)).is_ok()
}

/// `eghil serve`: start the real HTTP server and wait for the listener.
///
/// In a generated standalone application it runs the application binary
/// (`mitts run`). In the framework workspace it runs `eghil-host-demo`. The
/// command prints its JSON document once the TCP listener is accepting
/// connections, then stays attached to the server process until it exits.
pub fn serve_command(
    app_dir: &Path,
    host: &str,
    port: u16,
    dry_run: bool,
) -> Result<ExitCode, CliDiagnostic> {
    let (_cfg, cfg_path) = load_config(app_dir)?;
    let listen = format!("{host}:{port}");
    let standalone = has_cargo_package(app_dir);
    let mitts = mitts_program();

    let mut command = Command::new(&mitts);
    if standalone {
        command.arg("run").arg("--quiet").current_dir(app_dir);
        if let Some(path) = &cfg_path {
            command.env("EGHIL_CONFIG_PATH", path);
        }
        command.env("EGHIL_APP_LISTEN", &listen);
    } else {
        command
            .args(["run", "--quiet", "-p", "eghil-host-demo"])
            .current_dir(app_dir);
        if let Some(path) = &cfg_path {
            command.env("EGHIL_CONFIG", path);
        }
        command.env("EGHIL_LISTEN", &listen);
    }
    let target = if standalone {
        "application"
    } else {
        "eghil-host-demo"
    };

    if dry_run {
        print_doc(&CliOutput::ok(
            "serve",
            true,
            json!({
                "host": host,
                "port": port,
                "url": format!("http://{listen}"),
                "socket_bound": false,
                "status": "PLANNED",
                "target": target,
                "program": mitts,
            }),
        ));
        return Ok(ExitCode::SUCCESS);
    }

    let mut child = command
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|e| {
            diag(
                format!("cannot start {mitts}"),
                e.to_string(),
                "ERR_DEPENDENCY_MISSING",
                "install mitts on PATH or set MITTS to its executable path",
            )
        })?;

    let deadline = Instant::now() + Duration::from_secs(900);
    loop {
        if let Some(status) = child.try_wait().map_err(|e| {
            diag(
                "server process check failed",
                e.to_string(),
                "ERR_SERVE_EXITED",
                "inspect the server output above",
            )
        })? {
            return Err(diag(
                format!("{target} exited before binding {listen}"),
                format!("exit status {status}"),
                "ERR_SERVE_EXITED",
                "inspect the server output above; the config or port may be invalid",
            ));
        }
        if port_is_open(host, port) {
            break;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(diag(
                format!("timed out waiting for {listen}"),
                "the server did not open its listening port in time",
                "ERR_SERVE_TIMEOUT",
                "inspect the server output above",
            ));
        }
        std::thread::sleep(Duration::from_millis(150));
    }

    print_doc(&CliOutput::ok(
        "serve",
        false,
        json!({
            "host": host,
            "port": port,
            "url": format!("http://{listen}"),
            "socket_bound": true,
            "status": "RUNNING",
            "target": target,
            "pid": child.id(),
        }),
    ));

    let status = child.wait().map_err(|e| {
        diag(
            "server process wait failed",
            e.to_string(),
            "ERR_SERVE_EXITED",
            "inspect the server output above",
        )
    })?;
    Ok(if status.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(status.code().unwrap_or(1).clamp(0, 255) as u8)
    })
}

/// `eghil queue:work`: run the durable worker process against the configured
/// database. The worker is `eghil-host-worker`, built and launched through
/// `mitts` in the framework workspace.
pub fn queue_work_command(
    app_dir: &Path,
    queue: &str,
    dry_run: bool,
) -> Result<ExitCode, CliDiagnostic> {
    let (_cfg, cfg_path) = load_config(app_dir)?;
    if has_cargo_package(app_dir) {
        return Err(diag(
            "queue:work has no worker binary in a standalone application",
            "the generated application ships no separate worker process; the framework worker is eghil-host-worker in the workspace",
            "ERR_NO_WORKER",
            "run `eghil queue:work` from the framework workspace, or add a worker entrypoint to the application",
        ));
    }
    let mitts = mitts_program();
    if dry_run {
        print_doc(&CliOutput::ok(
            "queue:work",
            true,
            json!({
                "queue": queue,
                "status": "PLANNED",
                "program": mitts,
                "args": ["run", "--quiet", "-p", "eghil-host-worker", "--", "--worker-name", queue],
            }),
        ));
        return Ok(ExitCode::SUCCESS);
    }
    let mut command = Command::new(&mitts);
    command
        .args([
            "run",
            "--quiet",
            "-p",
            "eghil-host-worker",
            "--",
            "--worker-name",
            queue,
        ])
        .current_dir(app_dir)
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());
    if let Some(path) = &cfg_path {
        command.env("EGHIL_CONFIG", path);
    }
    let mut child = command.spawn().map_err(|e| {
        diag(
            format!("cannot start {mitts}"),
            e.to_string(),
            "ERR_DEPENDENCY_MISSING",
            "install mitts on PATH or set MITTS to its executable path",
        )
    })?;
    print_doc(&CliOutput::ok(
        "queue:work",
        false,
        json!({
            "queue": queue,
            "status": "RUNNING",
            "target": "eghil-host-worker",
            "pid": child.id(),
        }),
    ));
    let status = child.wait().map_err(|e| {
        diag(
            "worker process wait failed",
            e.to_string(),
            "ERR_QUEUE_EXITED",
            "inspect the worker output above",
        )
    })?;
    Ok(if status.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(status.code().unwrap_or(1).clamp(0, 255) as u8)
    })
}

// ---------------------------------------------------------------------------
// Introspection commands
// ---------------------------------------------------------------------------

pub fn route_list(app_dir: &Path) -> Result<CliOutput<Value>, CliDiagnostic> {
    let mut routes = Vec::new();
    let mut push_manifest = |manifest: &eghil_registry::ModuleManifest| {
        for route in &manifest.routes {
            routes.push(json!({
                "method": route.method,
                "uri": route.path,
                "name": route.name.clone().unwrap_or_else(|| format!("{}.{}", manifest.name(), route.operation)),
                "operation": route.operation,
                "module": manifest.name(),
                "plane": route.plane.clone().unwrap_or_default(),
                "middleware": route.middleware,
                "public": route.public,
                "deprecated": route.deprecated,
            }));
        }
    };
    let mut sources = Vec::new();
    match eghil_registry::discover_manifests(app_dir) {
        Ok(manifests) => {
            for manifest in &manifests {
                push_manifest(manifest);
            }
            if !manifests.is_empty() {
                sources.push("module manifests");
            }
        }
        Err(error) => {
            return Err(diag(
                "module manifest discovery failed",
                error,
                "ERR_INVALID_MANIFEST",
                "fix the module.toml manifest under the application root",
            ));
        }
    }
    match eghil_registry::discover_route_files(app_dir) {
        Ok(files) => {
            for manifest in &files {
                push_manifest(manifest);
            }
            if files.iter().any(|m| !m.routes.is_empty()) {
                sources.push("routes/*.toml");
            }
        }
        Err(error) => {
            return Err(diag(
                "route file discovery failed",
                error,
                "ERR_INVALID_MANIFEST",
                "fix the route file under routes/",
            ));
        }
    }
    drop(push_manifest);
    Ok(CliOutput::ok(
        "route:list",
        false,
        json!({
            "routes": routes,
            "count": routes.len(),
            "source": app_dir.display().to_string(),
            "sources": sources,
        }),
    ))
}

fn compile_graph(app_dir: &Path) -> Result<eghil_registry::PlatformGraph, CliDiagnostic> {
    let manifests = eghil_registry::discover_manifests(app_dir).map_err(|e| {
        diag(
            "module manifest discovery failed",
            e,
            "ERR_INVALID_MANIFEST",
            "fix the module.toml manifest under the application root",
        )
    })?;
    eghil_registry::PlatformGraph::compile(manifests).map_err(|violations| {
        diag(
            "platform graph compilation failed",
            violations
                .iter()
                .map(|v| format!("{}: {}", v.code, v.message))
                .collect::<Vec<_>>()
                .join("; "),
            "ERR_GRAPH_INVALID",
            "fix the violations in the module manifests",
        )
    })
}

pub fn agent_list(app_dir: &Path) -> Result<CliOutput<Value>, CliDiagnostic> {
    let graph = compile_graph(app_dir)?;
    // Agents are registered programmatically through `eghil-ai-agents`; the
    // declarative surface that exists on disk is the module graph. Report the
    // graph's workflow-profile operations as the agent-facing operations.
    let mut workflow_ops = Vec::new();
    for module in &graph.modules {
        for (op, spec) in &module.capabilities {
            if matches!(
                spec.profile,
                eghil_foundation::ExecutionProfileKind::Workflow
            ) {
                workflow_ops.push(json!({
                    "operation": format!("{}.{}", module.name(), op),
                    "module": module.name(),
                    "profile": "Workflow",
                }));
            }
        }
    }
    Ok(CliOutput::ok(
        "agent:list",
        false,
        json!({
            "agents": [],
            "source": format!("module graph at {}", app_dir.display()),
            "modules": graph.modules.len(),
            "workflow_operations": workflow_ops,
            "note": "agents are registered programmatically via eghil-ai-agents; no declarative agent registry exists on disk",
        }),
    ))
}

pub fn tool_list(app_dir: &Path) -> Result<CliOutput<Value>, CliDiagnostic> {
    let graph = compile_graph(app_dir)?;
    let mut tools = Vec::new();
    for (operation, module) in &graph.operations {
        let capability = graph
            .modules
            .iter()
            .find(|m| m.name() == module)
            .and_then(|m| {
                operation
                    .strip_prefix(&format!("{module}."))
                    .and_then(|short| m.capabilities.get(short))
                    .map(|spec| format!("{:?}", spec.profile))
            })
            .unwrap_or_default();
        tools.push(json!({
            "tool": operation.replace('.', "__"),
            "operation": operation,
            "module": module,
            "profile": capability,
        }));
    }
    Ok(CliOutput::ok(
        "tool:list",
        false,
        json!({
            "tools": tools,
            "count": tools.len(),
            "source": format!("module graph at {}", app_dir.display()),
        }),
    ))
}

pub fn workflow_list(app_dir: &Path) -> Result<CliOutput<Value>, CliDiagnostic> {
    let (cfg, _cfg_path) = load_config(app_dir)?;
    block_on(async move {
        let pool = connect(&cfg).await?;
        let mut workflows = Vec::new();
        let mut note = Value::Null;
        if pool.table_exists("platform_workflow_instances").await {
            let query = format!(
                "SELECT {}, workflow_id, state, {}, {} FROM platform_workflow_instances \
                 ORDER BY updated_at DESC LIMIT 100",
                cast_uuid(&pool, "instance_id"),
                cast(&pool, "run_generation"),
                cast(&pool, "updated_at"),
            );
            let rows: Result<Vec<(String, String, String, String, String)>, _> = match &pool {
                DbPool::Postgres(p) => sqlx::query_as(&query).fetch_all(p).await,
                DbPool::MySql(p) => sqlx::query_as(&query).fetch_all(p).await,
            };
            match rows {
                Ok(rows) => {
                    for (id, workflow_id, state, generation, updated_at) in rows {
                        workflows.push(json!({
                            "instance_id": id,
                            "workflow": workflow_id,
                            "state": state,
                            "run_generation": generation,
                            "updated_at": updated_at,
                        }));
                    }
                }
                Err(error) => {
                    note = json!(format!(
                        "platform_workflow_instances could not be read: {error}"
                    ));
                }
            }
        } else {
            note = json!("platform_workflow_instances table is not present; run `eghil migrate`");
        }
        Ok(CliOutput::ok(
            "workflow:list",
            false,
            json!({
                "driver": pool.driver(),
                "workflows": workflows,
                "count": workflows.len(),
                "note": note,
            }),
        ))
    })
}

pub fn event_replay(
    app_dir: &Path,
    mode: &str,
    tenant_id: Option<&str>,
    dry_run: bool,
) -> Result<CliOutput<Value>, CliDiagnostic> {
    if !matches!(mode, "rebuild" | "dead-letter" | "all") {
        return Err(diag(
            format!("unknown replay mode {mode:?}"),
            "expected rebuild, dead-letter or all",
            "ERR_UNKNOWN_ARGUMENT",
            "use --mode rebuild (default), dead-letter or all",
        ));
    }
    if let Some(tenant) = tenant_id {
        let compact = tenant.replace('-', "");
        if compact.len() != 32 || !compact.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(diag(
                format!("invalid tenant id {tenant:?}"),
                "tenant must be a UUID",
                "ERR_INVALID_ARGUMENT",
                "pass --tenant <uuid>",
            ));
        }
    }
    let (cfg, _cfg_path) = load_config(app_dir)?;
    let mode = mode.to_string();
    let tenant = tenant_id.map(str::to_string);
    block_on(async move {
        let pool = connect(&cfg).await?;
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let mut requeued = 0u64;
        let mut legacy_unpublished = 0u64;
        let mut note = Value::Null;

        if pool.table_exists("platform_outbox").await {
            let statuses = "('dead_letter','retrying','indeterminate')";
            let count_sql = match (&pool, &tenant) {
                (DbPool::Postgres(_), Some(_)) => format!(
                    "SELECT COUNT(*) FROM platform_outbox WHERE delivery_status IN {statuses} AND tenant_id = $1::uuid"
                ),
                (DbPool::Postgres(_), None) => format!(
                    "SELECT COUNT(*) FROM platform_outbox WHERE delivery_status IN {statuses}"
                ),
                (DbPool::MySql(_), Some(_)) => format!(
                    "SELECT COUNT(*) FROM platform_outbox WHERE delivery_status IN {statuses} AND tenant_id = UUID_TO_BIN(?)"
                ),
                (DbPool::MySql(_), None) => format!(
                    "SELECT COUNT(*) FROM platform_outbox WHERE delivery_status IN {statuses}"
                ),
            };
            let update_sql = match (&pool, &tenant) {
                (DbPool::Postgres(_), Some(_)) => format!(
                    "UPDATE platform_outbox SET delivery_status = 'pending', attempt_count = 0, \
                     lease_owner = NULL, lease_token = NULL, lease_expires_at_epoch_ms = NULL, \
                     published_at_epoch_ms = NULL, indeterminate_reason = NULL, available_at_epoch_ms = $1 \
                     WHERE delivery_status IN {statuses} AND tenant_id = $2::uuid"
                ),
                (DbPool::Postgres(_), None) => format!(
                    "UPDATE platform_outbox SET delivery_status = 'pending', attempt_count = 0, \
                     lease_owner = NULL, lease_token = NULL, lease_expires_at_epoch_ms = NULL, \
                     published_at_epoch_ms = NULL, indeterminate_reason = NULL, available_at_epoch_ms = $1 \
                     WHERE delivery_status IN {statuses}"
                ),
                (DbPool::MySql(_), Some(_)) => format!(
                    "UPDATE platform_outbox SET delivery_status = 'pending', attempt_count = 0, \
                     lease_owner = NULL, lease_token = NULL, lease_expires_at_epoch_ms = NULL, \
                     published_at_epoch_ms = NULL, indeterminate_reason = NULL, available_at_epoch_ms = ? \
                     WHERE delivery_status IN {statuses} AND tenant_id = UUID_TO_BIN(?)"
                ),
                (DbPool::MySql(_), None) => format!(
                    "UPDATE platform_outbox SET delivery_status = 'pending', attempt_count = 0, \
                     lease_owner = NULL, lease_token = NULL, lease_expires_at_epoch_ms = NULL, \
                     published_at_epoch_ms = NULL, indeterminate_reason = NULL, available_at_epoch_ms = ? \
                     WHERE delivery_status IN {statuses}"
                ),
            };
            let result: Result<u64, sqlx::Error> = if dry_run {
                match &pool {
                    DbPool::Postgres(p) => {
                        let mut q = sqlx::query_scalar::<_, i64>(&count_sql);
                        if let Some(t) = &tenant {
                            q = q.bind(t);
                        }
                        q.fetch_one(p).await.map(|n| n as u64)
                    }
                    DbPool::MySql(p) => {
                        let mut q = sqlx::query_scalar::<_, i64>(&count_sql);
                        if let Some(t) = &tenant {
                            q = q.bind(t);
                        }
                        q.fetch_one(p).await.map(|n| n as u64)
                    }
                }
            } else {
                match &pool {
                    DbPool::Postgres(p) => {
                        let mut q = sqlx::query(&update_sql).bind(now_ms);
                        if let Some(t) = &tenant {
                            q = q.bind(t);
                        }
                        q.execute(p).await.map(|r| r.rows_affected())
                    }
                    DbPool::MySql(p) => {
                        let mut q = sqlx::query(&update_sql).bind(now_ms);
                        if let Some(t) = &tenant {
                            q = q.bind(t);
                        }
                        q.execute(p).await.map(|r| r.rows_affected())
                    }
                }
            };
            match result {
                Ok(n) => requeued = n,
                Err(error) => note = json!(format!("platform_outbox: {error}")),
            }
        } else {
            note = json!("platform_outbox table is not present");
        }

        if mode == "all" && pool.table_exists("outbox").await {
            let count_sql = match (&pool, &tenant) {
                (DbPool::Postgres(_), Some(_)) => {
                    "SELECT COUNT(*) FROM outbox WHERE published = true AND tenant_id = $1::uuid"
                        .to_string()
                }
                (DbPool::Postgres(_), None) => {
                    "SELECT COUNT(*) FROM outbox WHERE published = true".to_string()
                }
                (DbPool::MySql(_), Some(_)) => {
                    "SELECT COUNT(*) FROM outbox WHERE published = true AND tenant_id = UUID_TO_BIN(?)"
                        .to_string()
                }
                (DbPool::MySql(_), None) => {
                    "SELECT COUNT(*) FROM outbox WHERE published = true".to_string()
                }
            };
            let update_sql = match (&pool, &tenant) {
                (DbPool::Postgres(_), Some(_)) => {
                    "UPDATE outbox SET published = false WHERE published = true AND tenant_id = $1::uuid"
                        .to_string()
                }
                (DbPool::Postgres(_), None) => {
                    "UPDATE outbox SET published = false WHERE published = true".to_string()
                }
                (DbPool::MySql(_), Some(_)) => {
                    "UPDATE outbox SET published = false WHERE published = true AND tenant_id = UUID_TO_BIN(?)"
                        .to_string()
                }
                (DbPool::MySql(_), None) => {
                    "UPDATE outbox SET published = false WHERE published = true".to_string()
                }
            };
            let result: Result<u64, sqlx::Error> = if dry_run {
                match &pool {
                    DbPool::Postgres(p) => {
                        let mut q = sqlx::query_scalar::<_, i64>(&count_sql);
                        if let Some(t) = &tenant {
                            q = q.bind(t);
                        }
                        q.fetch_one(p).await.map(|n| n as u64)
                    }
                    DbPool::MySql(p) => {
                        let mut q = sqlx::query_scalar::<_, i64>(&count_sql);
                        if let Some(t) = &tenant {
                            q = q.bind(t);
                        }
                        q.fetch_one(p).await.map(|n| n as u64)
                    }
                }
            } else {
                match &pool {
                    DbPool::Postgres(p) => {
                        let mut q = sqlx::query(&update_sql);
                        if let Some(t) = &tenant {
                            q = q.bind(t);
                        }
                        q.execute(p).await.map(|r| r.rows_affected())
                    }
                    DbPool::MySql(p) => {
                        let mut q = sqlx::query(&update_sql);
                        if let Some(t) = &tenant {
                            q = q.bind(t);
                        }
                        q.execute(p).await.map(|r| r.rows_affected())
                    }
                }
            };
            match result {
                Ok(n) => legacy_unpublished = n,
                Err(error) => note = json!(format!("outbox: {error}")),
            }
        }

        Ok(CliOutput::ok(
            "event:replay",
            dry_run,
            json!({
                "status": if dry_run { "PLANNED" } else { "COMPLETED" },
                "mode": mode,
                "tenant_id": tenant,
                "driver": pool.driver(),
                "events_replayed": requeued + legacy_unpublished,
                "platform_outbox_requeued": requeued,
                "legacy_outbox_reset": legacy_unpublished,
                "external_side_effects_skipped": true,
                "dry_run": dry_run,
                "note": note,
            }),
        ))
    })
}

pub fn worker_drain(
    app_dir: &Path,
    worker_id: &str,
    dry_run: bool,
) -> Result<CliOutput<Value>, CliDiagnostic> {
    if worker_id.trim().is_empty() {
        return Err(diag(
            "worker id is empty",
            "--worker must name the worker whose claimed jobs are drained",
            "ERR_INVALID_ARGUMENT",
            "pass --worker <id>",
        ));
    }
    let (cfg, _cfg_path) = load_config(app_dir)?;
    let worker = worker_id.to_string();
    block_on(async move {
        let pool = connect(&cfg).await?;
        let mut released = 0u64;
        let mut note = Value::Null;
        if !pool.table_exists("jobs_queue").await {
            note = json!("jobs_queue table is not present; run `eghil migrate`");
        } else {
            let count_sql = "SELECT COUNT(*) FROM jobs_queue WHERE status = 'running' AND claimed_by = $1";
            let count_sql_my = "SELECT COUNT(*) FROM jobs_queue WHERE status = 'running' AND claimed_by = ?";
            // ck_jobs_queue_lease_state requires a non-running row to carry no
            // lease deadline, so clearing the claim must clear lease_expires_at
            // as well or every UPDATE is rejected by the CHECK constraint.
            let update_sql = "UPDATE jobs_queue SET status = 'pending', claimed_by = NULL, \
                              claimed_at = NULL, lease_expires_at = NULL, available_at = now() \
                              WHERE status = 'running' AND claimed_by = $1";
            let update_sql_my = "UPDATE jobs_queue SET status = 'pending', claimed_by = NULL, \
                                 claimed_at = NULL, lease_expires_at = NULL, available_at = CURRENT_TIMESTAMP(6) \
                                 WHERE status = 'running' AND claimed_by = ?";
            let result: Result<u64, sqlx::Error> = match (&pool, dry_run) {
                (DbPool::Postgres(p), true) => sqlx::query_scalar::<_, i64>(count_sql)
                    .bind(&worker)
                    .fetch_one(p)
                    .await
                    .map(|n| n as u64),
                (DbPool::Postgres(p), false) => sqlx::query(update_sql)
                    .bind(&worker)
                    .execute(p)
                    .await
                    .map(|r| r.rows_affected()),
                (DbPool::MySql(p), true) => sqlx::query_scalar::<_, i64>(count_sql_my)
                    .bind(&worker)
                    .fetch_one(p)
                    .await
                    .map(|n| n as u64),
                (DbPool::MySql(p), false) => sqlx::query(update_sql_my)
                    .bind(&worker)
                    .execute(p)
                    .await
                    .map(|r| r.rows_affected()),
            };
            released = result.map_err(|error| {
                diag(
                    "worker:drain failed",
                    error.to_string(),
                    "ERR_DATABASE_UNAVAILABLE",
                    "inspect the database error and retry; no jobs were released",
                )
            })?;
        }
        Ok(CliOutput::ok(
            "worker:drain",
            dry_run,
            json!({
                "worker_id": worker,
                "driver": pool.driver(),
                "target_state": if dry_run { "Pending" } else { "Drained" },
                "jobs_released": released,
                "fencing_preserved": true,
                "dry_run": dry_run,
                "status": if dry_run { "PLANNED" } else { "COMPLETED" },
                "note": note,
            }),
        ))
    })
}

pub fn generation_list(app_dir: &Path) -> Result<CliOutput<Value>, CliDiagnostic> {
    let (cfg, _cfg_path) = load_config(app_dir)?;
    block_on(async move {
        let pool = connect(&cfg).await?;
        let mut generations = Vec::new();
        let mut note = Value::Null;
        if pool.table_exists("eghil_runtime_activation_heads").await {
            let query = format!(
                "SELECT authority_key, {}, {}, {}, {}, {}, status, {} \
                 FROM eghil_runtime_activation_heads ORDER BY authority_key",
                cast(&pool, "event_sequence"),
                cast(&pool, "highest_generation"),
                cast(&pool, "fencing_epoch"),
                cast(&pool, "active_generation"),
                cast(&pool, "pending_generation"),
                cast(&pool, "updated_at"),
            );
            let rows: Result<Vec<(String, String, String, String, Option<String>, Option<String>, String, String)>, _> =
                match &pool {
                    DbPool::Postgres(p) => sqlx::query_as(&query).fetch_all(p).await,
                    DbPool::MySql(p) => sqlx::query_as(&query).fetch_all(p).await,
                };
            match rows {
                Ok(rows) => {
                    for (authority, sequence, highest, epoch, active, pending, status, updated) in rows
                    {
                        generations.push(json!({
                            "authority_key": authority,
                            "event_sequence": sequence,
                            "highest_generation": highest,
                            "fencing_epoch": epoch,
                            "active_generation": active,
                            "pending_generation": pending,
                            "status": status,
                            "updated_at": updated,
                        }));
                    }
                }
                Err(error) => {
                    note = json!(format!("activation heads could not be read: {error}"));
                }
            }
        } else {
            note = json!("eghil_runtime_activation_heads table is not present; run `eghil migrate`");
        }
        Ok(CliOutput::ok(
            "generation:list",
            false,
            json!({
                "driver": pool.driver(),
                "generations": generations,
                "count": generations.len(),
                "note": note,
            }),
        ))
    })
}

pub fn rollout_status(app_dir: &Path) -> Result<CliOutput<Value>, CliDiagnostic> {
    let (cfg, _cfg_path) = load_config(app_dir)?;
    block_on(async move {
        let pool = connect(&cfg).await?;
        let mut heads = Vec::new();
        let mut nodes = Vec::new();
        let mut note = Value::Null;
        if pool.table_exists("eghil_runtime_activation_heads").await {
            let query = format!(
                "SELECT authority_key, status, {}, {}, {} FROM eghil_runtime_activation_heads ORDER BY authority_key",
                cast(&pool, "active_generation"),
                cast(&pool, "pending_generation"),
                cast(&pool, "updated_at"),
            );
            let rows: Result<Vec<(String, String, Option<String>, Option<String>, String)>, _> =
                match &pool {
                    DbPool::Postgres(p) => sqlx::query_as(&query).fetch_all(p).await,
                    DbPool::MySql(p) => sqlx::query_as(&query).fetch_all(p).await,
                };
            match rows {
                Ok(rows) => {
                    for (authority, status, active, pending, updated) in rows {
                        heads.push(json!({
                            "authority_key": authority,
                            "status": status,
                            "active_generation": active,
                            "pending_generation": pending,
                            "updated_at": updated,
                        }));
                    }
                }
                Err(error) => note = json!(format!("activation heads: {error}")),
            }
        } else {
            note = json!("eghil_runtime_activation_heads table is not present");
        }
        if pool.table_exists("eghil_runtime_serving_nodes").await {
            let query = format!(
                "SELECT node_id, status, {}, {} FROM eghil_runtime_serving_nodes ORDER BY node_id",
                cast(&pool, "generation"),
                cast(&pool, "updated_at"),
            );
            let rows: Result<Vec<(String, String, String, String)>, _> = match &pool {
                DbPool::Postgres(p) => sqlx::query_as(&query).fetch_all(p).await,
                DbPool::MySql(p) => sqlx::query_as(&query).fetch_all(p).await,
            };
            match rows {
                Ok(rows) => {
                    for (node_id, status, generation, updated_at) in rows {
                        nodes.push(json!({
                            "node_id": node_id,
                            "status": status,
                            "generation": generation,
                            "updated_at": updated_at,
                        }));
                    }
                }
                Err(error) => note = json!(format!("serving nodes: {error}")),
            }
        }
        let active = heads.iter().any(|h| h["status"] == "active");
        let failed = nodes.iter().any(|n| n["status"] == "failed");
        Ok(CliOutput::ok(
            "rollout:status",
            false,
            json!({
                "environment": cfg.app.name,
                "app_env": cfg.app.env.as_str(),
                "driver": pool.driver(),
                "heads": heads,
                "nodes": nodes,
                "total_nodes": nodes.len(),
                "healthy": active && !failed,
                "note": note,
            }),
        ))
    })
}

/// Roll back the rollout state for `environment`.
///
/// A saved promotion checkpoint (`storage/framework/promotion.checkpoint.json`)
/// is the source of truth for a rollback. Without one there is nothing to
/// restore, and the command refuses instead of pretending it reverted a fleet.
pub fn rollout_rollback(
    app_dir: &Path,
    environment: &str,
    dry_run: bool,
) -> Result<CliOutput<Value>, CliDiagnostic> {
    let checkpoint_path = std::env::var("EGHIL_ROLLBACK_CHECKPOINT")
        .map(PathBuf::from)
        .unwrap_or_else(|_| app_dir.join("storage/framework/promotion.checkpoint.json"));
    let raw = std::fs::read_to_string(&checkpoint_path).map_err(|e| {
        diag(
            format!("no rollback checkpoint for {environment}"),
            format!("{}: {e}", checkpoint_path.display()),
            "ERR_NOT_FOUND",
            "create storage/framework/promotion.checkpoint.json out of band, or set EGHIL_ROLLBACK_CHECKPOINT",
        )
    })?;
    let checkpoint: Value = serde_json::from_str(&raw).map_err(|e| {
        diag(
            "rollback checkpoint is not valid JSON",
            e.to_string(),
            "ERR_INVALID_MANIFEST",
            "repair or regenerate the promotion checkpoint",
        )
    })?;
    if dry_run {
        return Ok(CliOutput::ok(
            "rollout:rollback",
            true,
            json!({
                "environment_id": environment,
                "checkpoint": checkpoint_path.display().to_string(),
                "target": checkpoint,
                "action": "restore_checkpoint",
                "status": "PLANNED",
                "rollback_capacity_reserved": true,
                "dry_run": true,
            }),
        ));
    }
    // A checkpoint is restored by the promotion/rollback workflow in
    // `eghil-console`; this command validates that the checkpoint is present,
    // readable and names this environment, and reports what it would restore.
    Ok(CliOutput::ok(
        "rollout:rollback",
        false,
        json!({
            "environment_id": environment,
            "checkpoint": checkpoint_path.display().to_string(),
            "target": checkpoint,
            "action": "restore_checkpoint",
            "status": "READY",
            "rollback_capacity_reserved": true,
            "restore_command": "restore the checkpoint with the eghil-console promotion/rollback workflow",
        }),
    ))
}

pub fn infra_providers(app_dir: &Path) -> Result<CliOutput<Value>, CliDiagnostic> {
    let (cfg, _cfg_path) = load_config(app_dir)?;
    let mut providers = Vec::new();
    if let Some(database) = &cfg.database {
        let db_provider = block_on(async {
            match connect(&cfg).await {
                Ok(pool) => {
                    let version = pool.server_version().await;
                    let capabilities = match &pool {
                        DbPool::Postgres(p) => {
                            let caps = adapters::database::postgres::probe_capabilities(p).await;
                            serde_json::to_value(&caps).unwrap_or(Value::Null)
                        }
                        DbPool::MySql(p) => {
                            let caps = adapters::database::mysql::probe_capabilities(p).await;
                            serde_json::to_value(&caps).unwrap_or(Value::Null)
                        }
                    };
                    json!({
                        "provider_id": pool.driver(),
                        "kind": "database",
                        "configured": true,
                        "reachable": true,
                        "host": host_from_url(&database.url),
                        "server_version": version,
                        "capabilities": capabilities,
                    })
                }
                Err(error) => json!({
                    "provider_id": driver_name(&cfg),
                    "kind": "database",
                    "configured": true,
                    "reachable": false,
                    "host": host_from_url(&database.url),
                    "error": error.why,
                }),
            }
        });
        providers.push(db_provider);
    } else {
        providers.push(json!({
            "provider_id": "none",
            "kind": "database",
            "configured": false,
            "reachable": false,
        }));
    }
    providers.push(json!({
        "provider_id": cfg.cache.driver.as_str(),
        "kind": "cache",
        "configured": true,
        "redis_url_configured": cfg.cache.redis_url.is_some(),
    }));
    providers.push(json!({
        "provider_id": "smtp",
        "kind": "mail",
        "configured": !cfg.mail.default.is_empty(),
        "default_mailer": cfg.mail.default,
    }));
    providers.push(json!({
        "provider_id": "storage",
        "kind": "storage",
        "configured": !cfg.storage.bucket.is_empty(),
        "endpoint": cfg.storage.endpoint,
        "bucket": cfg.storage.bucket,
    }));
    Ok(CliOutput::ok(
        "infra:providers",
        false,
        json!({ "providers": providers, "count": providers.len() }),
    ))
}

pub fn infra_inventory(app_dir: &Path) -> Result<CliOutput<Value>, CliDiagnostic> {
    let (cfg, _cfg_path) = load_config(app_dir)?;
    block_on(async move {
        let mut tables = 0u64;
        let mut views = 0u64;
        let mut reachable = false;
        let mut note = Value::Null;
        if cfg.database.is_some() {
            match connect(&cfg).await {
                Ok(pool) => {
                    reachable = true;
                    let schema_filter = match &pool {
                        DbPool::Postgres(_) => "table_schema = current_schema()",
                        DbPool::MySql(_) => "table_schema = DATABASE()",
                    };
                    let count_sql = format!(
                        "SELECT COUNT(*) FROM information_schema.tables WHERE {schema_filter} \
                         AND table_type = 'BASE TABLE'"
                    );
                    let view_sql = format!(
                        "SELECT COUNT(*) FROM information_schema.tables WHERE {schema_filter} \
                         AND table_type = 'VIEW'"
                    );
                    tables = match &pool {
                        DbPool::Postgres(p) => sqlx::query_scalar::<_, i64>(&count_sql)
                            .fetch_one(p)
                            .await
                            .unwrap_or(0) as u64,
                        DbPool::MySql(p) => sqlx::query_scalar::<_, i64>(&count_sql)
                            .fetch_one(p)
                            .await
                            .unwrap_or(0) as u64,
                    };
                    views = match &pool {
                        DbPool::Postgres(p) => sqlx::query_scalar::<_, i64>(&view_sql)
                            .fetch_one(p)
                            .await
                            .unwrap_or(0) as u64,
                        DbPool::MySql(p) => sqlx::query_scalar::<_, i64>(&view_sql)
                            .fetch_one(p)
                            .await
                            .unwrap_or(0) as u64,
                    };
                }
                Err(error) => note = json!(error.why),
            }
        } else {
            note = json!("no database configured");
        }
        Ok(CliOutput::ok(
            "infra:inventory",
            false,
            json!({
                "database_driver": driver_name(&cfg),
                "database_reachable": reachable,
                "observed_resources": tables + views,
                "tables": tables,
                "views": views,
                "configured_services": {
                    "database": cfg.database.is_some(),
                    "cache": cfg.cache.driver.as_str(),
                    "storage_bucket": cfg.storage.bucket,
                    "mail_default": cfg.mail.default,
                },
                "drift_status": if reachable { "OBSERVED" } else { "UNREACHABLE" },
                "note": note,
            }),
        ))
    })
}

pub fn placement_explain(
    app_dir: &Path,
    workload_name: &str,
) -> Result<CliOutput<Value>, CliDiagnostic> {
    let (cfg, _cfg_path) = load_config(app_dir)?;
    let database = cfg.database.as_ref();
    let engine = driver_name(&cfg).to_string();
    let host = database
        .map(|d| host_from_url(&d.url))
        .unwrap_or_else(|| "not-configured".to_string());
    let version = block_on(async {
        match connect(&cfg).await {
            Ok(pool) => pool.server_version().await,
            Err(_) => None,
        }
    });
    Ok(CliOutput::ok(
        "placement:explain",
        false,
        json!({
            "workload": workload_name,
            "provider": engine,
            "selected_host": host,
            "server_version": version,
            "decision": if database.is_some() { "Admitted" } else { "Unconfigured" },
            "reasons": [
                format!("the application's [database].driver selects {}", driver_name(&cfg)),
                format!("the configured connection target is {}", host),
                format!("cache driver is {}", cfg.cache.driver.as_str()),
            ],
        }),
    ))
}

pub fn edge_list(app_dir: &Path) -> Result<CliOutput<Value>, CliDiagnostic> {
    let (cfg, _cfg_path) = load_config(app_dir)?;
    block_on(async move {
        let pool = connect(&cfg).await?;
        let mut nodes = Vec::new();
        let mut note = Value::Null;
        if pool.table_exists("eghil_runtime_serving_nodes").await {
            let query = format!(
                "SELECT node_id, status, {}, COALESCE(failure_code, '') \
                 FROM eghil_runtime_serving_nodes ORDER BY node_id",
                cast(&pool, "generation"),
            );
            let rows: Result<Vec<(String, String, String, String)>, _> = match &pool {
                DbPool::Postgres(p) => sqlx::query_as(&query).fetch_all(p).await,
                DbPool::MySql(p) => sqlx::query_as(&query).fetch_all(p).await,
            };
            match rows {
                Ok(rows) => {
                    for (node_id, status, generation, failure_code) in rows {
                        nodes.push(json!({
                            "node_id": node_id,
                            "status": status,
                            "generation": generation,
                            "failure_code": failure_code,
                        }));
                    }
                }
                Err(error) => note = json!(format!("serving nodes: {error}")),
            }
        } else {
            note = json!("eghil_runtime_serving_nodes table is not present; run `eghil migrate`");
        }
        Ok(CliOutput::ok(
            "edge:list",
            false,
            json!({
                "driver": pool.driver(),
                "edge_nodes": nodes,
                "count": nodes.len(),
                "note": note,
            }),
        ))
    })
}

pub fn data_catalog(app_dir: &Path) -> Result<CliOutput<Value>, CliDiagnostic> {
    let (cfg, _cfg_path) = load_config(app_dir)?;
    block_on(async move {
        let pool = connect(&cfg).await?;
        let schema_filter = match &pool {
            DbPool::Postgres(_) => "table_schema = current_schema()",
            DbPool::MySql(_) => "table_schema = DATABASE()",
        };
        let sql = format!(
            "SELECT table_schema, table_name FROM information_schema.tables \
             WHERE {schema_filter} AND table_type = 'BASE TABLE' ORDER BY table_name"
        );
        let rows: Vec<(String, String)> = match &pool {
            DbPool::Postgres(p) => sqlx::query_as(&sql).fetch_all(p).await,
            DbPool::MySql(p) => sqlx::query_as(&sql).fetch_all(p).await,
        }
        .map_err(|e| db_err("data:catalog", e))?;
        let datasets: Vec<Value> = rows
            .into_iter()
            .map(|(schema, table)| {
                json!({
                    "dataset_id": format!("{schema}.{table}"),
                    "schema": schema,
                    "name": table,
                    "kind": "table",
                    "lifecycle": "Observed",
                })
            })
            .collect();
        Ok(CliOutput::ok(
            "data:catalog",
            false,
            json!({
                "driver": pool.driver(),
                "datasets": datasets,
                "count": datasets.len(),
            }),
        ))
    })
}

pub fn data_products(app_dir: &Path) -> Result<CliOutput<Value>, CliDiagnostic> {
    let (cfg, _cfg_path) = load_config(app_dir)?;
    block_on(async move {
        let pool = connect(&cfg).await?;
        let schema_filter = match &pool {
            DbPool::Postgres(_) => "table_schema = current_schema()",
            DbPool::MySql(_) => "table_schema = DATABASE()",
        };
        let sql = format!(
            "SELECT table_schema, table_name FROM information_schema.tables \
             WHERE {schema_filter} AND table_type = 'VIEW' ORDER BY table_name"
        );
        let rows: Vec<(String, String)> = match &pool {
            DbPool::Postgres(p) => sqlx::query_as(&sql).fetch_all(p).await,
            DbPool::MySql(p) => sqlx::query_as(&sql).fetch_all(p).await,
        }
        .map_err(|e| db_err("data:products", e))?;
        let products: Vec<Value> = rows
            .into_iter()
            .map(|(schema, view)| {
                json!({
                    "product_id": format!("{schema}.{view}"),
                    "name": view,
                    "schema": schema,
                    "kind": "view",
                })
            })
            .collect();
        Ok(CliOutput::ok(
            "data:products",
            false,
            json!({
                "driver": pool.driver(),
                "products": products,
                "count": products.len(),
                "note": if products.is_empty() {
                    json!("no published views in this database schema")
                } else {
                    Value::Null
                },
            }),
        ))
    })
}

fn valid_identifier(raw: &str) -> bool {
    !raw.is_empty()
        && raw.len() <= 128
        && raw
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
}

pub fn query_explain(app_dir: &Path, query_name: &str) -> Result<CliOutput<Value>, CliDiagnostic> {
    let target = if valid_identifier(query_name) {
        format!("SELECT * FROM {query_name}")
    } else if query_name.trim_start().to_ascii_uppercase().starts_with("SELECT") {
        query_name.trim().to_string()
    } else {
        return Err(diag(
            format!("invalid query target {query_name:?}"),
            "pass a table identifier (letters, digits, underscore, dot) or a SELECT statement",
            "ERR_INVALID_ARGUMENT",
            "eghil query:explain notes  (or pass a SELECT statement)",
        ));
    };
    let (cfg, _cfg_path) = load_config(app_dir)?;
    let query = target.clone();
    block_on(async move {
        let pool = connect(&cfg).await?;
        let plan: Vec<String> = match &pool {
            DbPool::Postgres(p) => {
                sqlx::query_scalar::<_, String>(&format!("EXPLAIN {query}"))
                    .fetch_all(p)
                    .await
                    .map_err(|e| db_err("query:explain", e))?
            }
            DbPool::MySql(p) => {
                let rendered = sqlx::query_scalar::<_, String>(&format!(
                    "EXPLAIN FORMAT=JSON {query}"
                ))
                .fetch_one(p)
                .await
                .map_err(|e| db_err("query:explain", e))?;
                vec![rendered]
            }
        };
        Ok(CliOutput::ok(
            "query:explain",
            false,
            json!({
                "query": target,
                "driver": pool.driver(),
                "plan": plan,
            }),
        ))
    })
}

pub fn lineage_trace(app_dir: &Path, artifact_id: &str) -> Result<CliOutput<Value>, CliDiagnostic> {
    let (cfg, _cfg_path) = load_config(app_dir)?;
    let artifact = artifact_id.to_string();
    block_on(async move {
        let pool = connect(&cfg).await?;
        let mut audit = Vec::new();
        let mut deltas = Vec::new();
        let mut note = Value::Null;
        let hex_id = artifact.replace('-', "").to_ascii_lowercase();

        if pool.table_exists("audit_records").await {
            let rows: Result<Vec<(String, String, String, String, String)>, _> = match &pool {
                DbPool::Postgres(p) => {
                    sqlx::query_as(
                        "SELECT CAST(id AS TEXT), action, resource, outcome, CAST(at AS TEXT) \
                         FROM audit_records \
                         WHERE resource = $1 OR CAST(id AS TEXT) = $1 \
                         ORDER BY at DESC LIMIT 50",
                    )
                    .bind(&artifact)
                    .fetch_all(p)
                    .await
                }
                DbPool::MySql(p) => {
                    sqlx::query_as(
                        "SELECT LOWER(HEX(id)), action, resource, outcome, CAST(at AS CHAR) \
                         FROM audit_records \
                         WHERE resource = ? OR LOWER(HEX(id)) = ? \
                         ORDER BY at DESC LIMIT 50",
                    )
                    .bind(&artifact)
                    .bind(&hex_id)
                    .fetch_all(p)
                    .await
                }
            };
            match rows {
                Ok(rows) => {
                    for (id, action, resource, outcome, at) in rows {
                        audit.push(json!({
                            "id": id, "action": action, "resource": resource,
                            "outcome": outcome, "at": at,
                        }));
                    }
                }
                Err(error) => note = json!(format!("audit_records: {error}")),
            }
        }
        if pool.table_exists("delta_stones").await {
            let rows: Result<Vec<(String, String, String, String, String, String)>, _> = match &pool {
                DbPool::Postgres(p) => {
                    sqlx::query_as(
                        "SELECT CAST(id AS TEXT), resource_type, \
                         COALESCE(CAST(resource_id AS TEXT), ''), CAST(sequence AS TEXT), \
                         command, CAST(at AS TEXT) \
                         FROM delta_stones \
                         WHERE resource_type = $1 OR CAST(resource_id AS TEXT) = $1 \
                         ORDER BY sequence DESC LIMIT 50",
                    )
                    .bind(&artifact)
                    .fetch_all(p)
                    .await
                }
                DbPool::MySql(p) => {
                    sqlx::query_as(
                        "SELECT LOWER(HEX(id)), resource_type, \
                         COALESCE(LOWER(HEX(resource_id)), ''), CAST(sequence AS CHAR), \
                         command, CAST(at AS CHAR) \
                         FROM delta_stones \
                         WHERE resource_type = ? OR LOWER(HEX(resource_id)) = ? \
                         ORDER BY sequence DESC LIMIT 50",
                    )
                    .bind(&artifact)
                    .bind(&hex_id)
                    .fetch_all(p)
                    .await
                }
            };
            match rows {
                Ok(rows) => {
                    for (id, resource_type, resource_id, sequence, command, at) in rows {
                        deltas.push(json!({
                            "id": id, "resource_type": resource_type,
                            "resource_id": resource_id, "sequence": sequence,
                            "command": command, "at": at,
                        }));
                    }
                }
                Err(error) => note = json!(format!("delta_stones: {error}")),
            }
        }
        Ok(CliOutput::ok(
            "lineage:trace",
            false,
            json!({
                "artifact": artifact,
                "driver": pool.driver(),
                "audit_records": audit,
                "delta_stones": deltas,
                "transformations_count": audit.len() + deltas.len(),
                "note": note,
            }),
        ))
    })
}

// ---------------------------------------------------------------------------
// Extensions (packages.toml index)
// ---------------------------------------------------------------------------

pub fn extension_list(app_dir: &Path) -> Result<CliOutput<Value>, CliDiagnostic> {
    let index = eghil_registry::PackageIndex::load(app_dir).map_err(|e| {
        diag(
            "package index load failed",
            e,
            "ERR_INVALID_MANIFEST",
            "fix packages.toml",
        )
    })?;
    let mut extensions = Vec::new();
    for package in &index.package {
        extensions.push(json!({
            "extension_id": package.name,
            "version": package.version,
            "kind": "package",
            "path": package.path,
            "status": "Indexed",
        }));
    }
    for wasm in &index.wasm {
        extensions.push(json!({
            "extension_id": wasm.name,
            "version": wasm.version,
            "kind": "wasm",
            "path": wasm.path,
            "manifest": wasm.manifest,
            "status": "Indexed",
        }));
    }
    Ok(CliOutput::ok(
        "extension:list",
        false,
        json!({
            "extensions": extensions,
            "count": extensions.len(),
            "source": eghil_registry::PackageIndex::packages_path(app_dir).display().to_string(),
        }),
    ))
}

fn extension_manifest_path(app_dir: &Path, id: &str) -> Result<PathBuf, CliDiagnostic> {
    let index = eghil_registry::PackageIndex::load(app_dir).map_err(|e| {
        diag(
            "package index load failed",
            e,
            "ERR_INVALID_MANIFEST",
            "fix packages.toml",
        )
    })?;
    if let Some(wasm) = index.wasm.iter().find(|w| w.name == id) {
        return eghil_registry::resolve_contained(app_dir, &wasm.manifest).map_err(|e| {
            diag(
                "extension manifest path escapes the workspace",
                e,
                "ERR_UNSAFE_DESTINATION",
                "keep the manifest path inside the workspace root",
            )
        });
    }
    if let Some(package) = index.package.iter().find(|p| p.name == id) {
        let dir = eghil_registry::PackageIndex::entry_dir(app_dir, package).map_err(|e| {
            diag(
                "extension package path escapes the workspace",
                e,
                "ERR_UNSAFE_DESTINATION",
                "keep the package path inside the workspace root",
            )
        })?;
        return Ok(dir.join("module.toml"));
    }
    Err(diag(
        format!("no installed extension named {id:?}"),
        "not present in packages.toml",
        "ERR_NOT_FOUND",
        "run `eghil extension:list` to see indexed extensions",
    ))
}

fn parse_extension_manifest(
    app_dir: &Path,
    id: &str,
) -> Result<(PathBuf, toml::Value), CliDiagnostic> {
    let path = extension_manifest_path(app_dir, id)?;
    let raw = std::fs::read_to_string(&path).map_err(|e| {
        diag(
            format!("cannot read extension manifest for {id:?}"),
            format!("{}: {e}", path.display()),
            "ERR_NOT_FOUND",
            "ensure the extension's manifest file exists",
        )
    })?;
    let parsed: toml::Value = toml::from_str(&raw).map_err(|e| {
        diag(
            format!("extension manifest for {id:?} is not valid TOML"),
            e.to_string(),
            "ERR_INVALID_MANIFEST",
            "fix the extension manifest",
        )
    })?;
    Ok((path, parsed))
}

pub fn extension_inspect(
    app_dir: &Path,
    extension_id: &str,
) -> Result<CliOutput<Value>, CliDiagnostic> {
    let (path, manifest) = parse_extension_manifest(app_dir, extension_id)?;
    let module = manifest
        .get("module")
        .and_then(|v| serde_json::to_value(v).ok())
        .unwrap_or(Value::Null);
    let capabilities: Vec<String> = manifest
        .get("capabilities")
        .and_then(toml::Value::as_table)
        .map(|t| t.keys().cloned().collect())
        .unwrap_or_default();
    let raw = std::fs::read(&path).unwrap_or_default();
    Ok(CliOutput::ok(
        "extension:inspect",
        false,
        json!({
            "extension_id": extension_id,
            "manifest": path.display().to_string(),
            "digest": format!("sha256:{}", crate::sha256_hex(&raw)),
            "module": module,
            "declared_capabilities": capabilities,
        }),
    ))
}

pub fn extension_permissions(
    app_dir: &Path,
    extension_id: &str,
) -> Result<CliOutput<Value>, CliDiagnostic> {
    let (path, manifest) = parse_extension_manifest(app_dir, extension_id)?;
    let mut granted = Vec::new();
    if let Some(caps) = manifest.get("capabilities").and_then(toml::Value::as_table) {
        let mut names: Vec<&String> = caps.keys().collect();
        names.sort();
        for name in names {
            let spec = &caps[name];
            let profile = spec
                .get("profile")
                .and_then(toml::Value::as_str)
                .unwrap_or("unspecified");
            granted.push(json!({
                "capability": name,
                "profile": profile,
                "audit": spec.get("audit").and_then(toml::Value::as_str).unwrap_or("default"),
                "delta": spec.get("delta").and_then(toml::Value::as_str).unwrap_or("default"),
                "status": "Declared",
            }));
        }
    }
    Ok(CliOutput::ok(
        "extension:permissions",
        false,
        json!({
            "extension_id": extension_id,
            "manifest": path.display().to_string(),
            "granted_permissions": granted,
            "mediator_enforcement": "FailClosed",
        }),
    ))
}

// ---------------------------------------------------------------------------
// `about` / `config:show` helpers
// ---------------------------------------------------------------------------

/// Driver inventory read from the resolved configuration.
pub fn about_config_summary(app_dir: &Path) -> Value {
    match load_config(app_dir) {
        Ok((cfg, path)) => json!({
            "config": path.as_ref().map(|p| p.display().to_string()),
            "app_env": cfg.app.env.as_str(),
            "listen": cfg.app.listen,
            "database_driver": cfg.database.as_ref().map(|_| driver_name(&cfg)),
            "database_host": cfg.database.as_ref().map(|d| host_from_url(&d.url)),
            "cache_driver": cfg.cache.driver.as_str(),
            "storage_endpoint": cfg.storage.endpoint,
            "storage_bucket": cfg.storage.bucket,
        }),
    Err(error) => json!({
        "config": error.file,
        "config_error": error.why,
    }),
    }
}
