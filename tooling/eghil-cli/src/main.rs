//! `eghil` — standalone EGHIL product CLI (L-11, RFC §9.2, RFC §9.6).
//!
//! This is a `clap` derive front end. It replaced a hand-rolled
//! `match args.first()` over 48 string literals that had three problems worth
//! naming, because each one is a regression test in `tests/cli_tests.rs`:
//!
//! 1. **Usage errors exited 0.** `--help` and every unknown command fell into a
//!    `_` arm that printed the usage line and returned `SUCCESS`. `eghil bogus`
//!    therefore passed any CI step that only checks the exit code.
//! 2. **`--json` was a lie.** It appeared in the usage string and was never
//!    parsed, so output was unconditionally pretty JSON.
//! 3. **`--no-interaction` did not exist**, although the RFC requires it.
//!
//! Exit codes now come from [`eghil_cli::exit`] and are documented in
//! `CLI-REFERENCE.md`. Command `implementation_status` comes from
//! [`eghil_cli::catalog`], which is also the source the reference doc is
//! generated from.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};

use eghil_cli::appname::validate_app_id;
use eghil_cli::catalog;
use eghil_cli::exit as codes;
use eghil_cli::status::ImplementationStatus;
use eghil_cli::{
    cmd_about, cmd_agent_list, cmd_check, cmd_config_show, cmd_data_catalog, cmd_data_products,
    cmd_dev_classes, cmd_doctor, cmd_edge_list, cmd_event_replay, cmd_explain,
    cmd_extension_inspect, cmd_extension_list, cmd_extension_permissions, cmd_generation_list,
    cmd_infra_inventory, cmd_infra_providers, cmd_lineage_trace, cmd_migrate,
    cmd_migrate_rollback, cmd_migrate_status, cmd_new_with, cmd_placement_explain,
    cmd_query_explain, cmd_release_inspect, cmd_release_verify, cmd_rollout_rollback,
    cmd_rollout_status, cmd_route_list, cmd_tool_list, cmd_worker_drain, cmd_workflow_list,
    doctor_report,
    generate_agent, generate_contract, generate_controller, generate_event, generate_form,
    generate_job, generate_mcp, generate_middleware, generate_migration, generate_model,
    generate_module, generate_policy, generate_seeder, generate_test, generate_tool, CliDiagnostic,
    CliOutput, NewOptions,
};

const ABOUT: &str = "\
Standalone EGHIL product CLI.

Every command reads or mutates real state: the resolved configuration, the
selected database, the module graph, or the application files. Run
`eghil <command> --help` for one command.";

const AFTER_HELP: &str = "\
Exit codes:
  0  success
  2  usage error (unknown command, missing argument, bad flag)
  3  not implemented, or the named thing was not found
  4  refused (unsafe name, destination escaping the parent, would clobber)
  5  a required dependency is missing (toolchain, wasm target, config, env)
  6  verification failed (signature, digest, trust root)

Every JSON body carries `implementation_status`; see CLI-REFERENCE.md.";

/// Global flags accepted before or after the subcommand.
#[derive(Debug, Args)]
pub struct GlobalArgs {
    /// Emit machine-readable JSON (this is the default).
    ///
    /// Accepted for compatibility and to make the intent explicit; human output
    /// is not yet implemented, so both forms print the same JSON document.
    #[arg(long, global = true)]
    pub json: bool,

    /// Never prompt for confirmation. Fail instead.
    ///
    /// No command prompts today, so this is currently a no-op that is accepted
    /// so scripts written against the documented interface keep working. It
    /// becomes meaningful the moment a command gains a prompt, and it must then
    /// make the prompt a refusal rather than a default.
    #[arg(long, global = true)]
    pub no_interaction: bool,

    /// Plan only: report what would be done and write zero bytes.
    #[arg(long, global = true)]
    pub dry_run: bool,
}

#[derive(Debug, Parser)]
#[command(
    name = "eghil",
    bin_name = "eghil",
    version,
    about = ABOUT,
    after_help = AFTER_HELP,
    disable_help_subcommand = true,
    propagate_version = true
)]
pub struct Cli {
    #[command(flatten)]
    pub global: GlobalArgs,

    #[command(subcommand)]
    pub command: Command,
}

// Subcommands whose names contain a colon.
//
// `clap` accepts `#[command(name = "make:module")]`, which keeps every existing
// spelling working. The names are written out rather than derived so that a
// rename cannot silently change the documented interface: a test asserts this
// enum matches `catalog::COMMANDS` in both directions.
//
// This is a `//` comment, not a `///` doc comment, on purpose: clap derives the
// command's long about from the enum's doc comment, which would replace the
// curated ABOUT text below.
#[derive(Debug, Subcommand)]
pub enum Command {
    // ---- project creation -------------------------------------------------
    /// Create a new EGHIL application from a starter profile.
    New(NewArgs),

    // ---- code generation --------------------------------------------------
    /// Generate a controller, optionally a resource controller.
    #[command(name = "make:controller", about = "Generate a controller.")]
    MakeController(MakeControllerArgs),
    /// Generate a model and, with --migration, its migration.
    #[command(name = "make:model", about = "Generate a model.")]
    MakeModel(MakeModelArgs),
    /// Generate a module crate tree.
    #[command(name = "make:module", about = "Generate a module crate tree.")]
    MakeModule(MakeArgs),
    /// Generate a SQL migration pair.
    #[command(name = "make:migration", about = "Generate a SQL migration pair.")]
    MakeMigration(MakeArgs),
    /// Generate a queue job.
    #[command(name = "make:job", about = "Generate a queue job.")]
    MakeJob(MakeArgs),
    /// Generate a domain event.
    #[command(name = "make:event", about = "Generate a domain event.")]
    MakeEvent(MakeArgs),
    /// Generate an authorization policy.
    #[command(name = "make:policy", about = "Generate an authorization policy.")]
    MakePolicy(MakePolicyArgs),
    /// Generate a form.
    #[command(name = "make:form", about = "Generate a form.")]
    MakeForm(MakeFormArgs),
    /// Generate a test.
    #[command(name = "make:test", about = "Generate a test.")]
    MakeTest(MakeTestArgs),
    /// Generate a synchronised Rust + TypeScript contract.
    #[command(
        name = "make:contract",
        about = "Generate a Rust + TypeScript contract."
    )]
    MakeContract(MakeArgs),
    /// Generate an autonomous agent.
    #[command(name = "make:agent", about = "Generate an autonomous agent.")]
    MakeAgent(MakeAgentArgs),
    /// Generate an agent tool.
    #[command(name = "make:tool", about = "Generate an agent tool.")]
    MakeTool(MakeToolArgs),
    /// Generate an MCP server manifest.
    #[command(name = "make:mcp", about = "Generate an MCP server manifest.")]
    MakeMcp(MakeForceArgs),
    /// Generate an HTTP middleware.
    #[command(name = "make:middleware", about = "Generate an HTTP middleware.")]
    MakeMiddleware(MakeArgs),
    /// Generate a database seeder.
    #[command(name = "make:seeder", about = "Generate a database seeder.")]
    MakeSeeder(MakeArgs),

    // ---- measurement ------------------------------------------------------
    /// Validate application.toml and resolve its capability graph.
    Check,
    /// Check the toolchain, wasm target, application.toml and env shape.
    Doctor,
    /// Look up an ADR or gate by id.
    Explain(ExplainArgs),
    /// Read application.toml with secrets redacted.
    #[command(
        name = "config:show",
        about = "Read application.toml with secrets redacted."
    )]
    ConfigShow,
    /// Verify an install manifest's signatures against the trust root.
    Release(ReleaseArgs),

    // ---- runtime-backed measurements and actions ---------------------------
    /// Report the framework version, manifest and resolved runtime configuration.
    About,
    /// Report which classes are hot-reloadable.
    Dev,
    /// List routes declared by module manifests and routes/*.toml.
    #[command(
        name = "route:list",
        about = "List routes declared by module manifests and routes/*.toml."
    )]
    RouteList,
    /// Apply pending database migrations.
    #[command(name = "migrate", about = "Apply pending database migrations.")]
    Migrate,
    /// Show applied and pending migrations from the configured database.
    #[command(
        name = "migrate:status",
        about = "Show applied and pending migrations from the configured database."
    )]
    MigrateStatus,
    /// List the compiled module graph and workflow-profile operations.
    #[command(
        name = "agent:list",
        about = "List the compiled module graph and workflow-profile operations."
    )]
    AgentList,
    /// List every operation in the compiled module graph as a tool.
    #[command(
        name = "tool:list",
        about = "List every operation in the compiled module graph as a tool."
    )]
    ToolList,
    /// List durable workflow instances from the configured database.
    #[command(
        name = "workflow:list",
        about = "List durable workflow instances from the configured database."
    )]
    WorkflowList,
    /// List runtime activation heads from the configured database.
    #[command(
        name = "generation:list",
        about = "List runtime activation heads from the configured database."
    )]
    GenerationList,
    /// Show activation heads and serving nodes from the configured database.
    #[command(
        name = "rollout:status",
        about = "Show activation heads and serving nodes from the configured database."
    )]
    RolloutStatus,
    /// List configured providers and the probed database capability set.
    #[command(
        name = "infra:providers",
        about = "List configured providers and the probed database capability set."
    )]
    InfraProviders,
    /// Summarise observed database resources and configured services.
    #[command(
        name = "infra:inventory",
        about = "Summarise observed database resources and configured services."
    )]
    InfraInventory,
    /// Explain why a workload lands on the configured engine and host.
    #[command(
        name = "placement:explain",
        about = "Explain why a workload lands on the configured engine and host."
    )]
    PlacementExplain(PositionalArg),
    /// List registered serving nodes from the configured database.
    #[command(
        name = "edge:list",
        about = "List registered serving nodes from the configured database."
    )]
    EdgeList,
    /// List base tables observed in the configured database.
    #[command(
        name = "data:catalog",
        about = "List base tables observed in the configured database."
    )]
    DataCatalog,
    /// List views observed in the configured database.
    #[command(
        name = "data:products",
        about = "List views observed in the configured database."
    )]
    DataProducts,
    /// Run the database EXPLAIN plan for a table or SELECT statement.
    #[command(
        name = "query:explain",
        about = "Run the database EXPLAIN plan for a table or SELECT statement."
    )]
    QueryExplain(PositionalArg),
    /// Trace audit and delta records referencing an artifact id.
    #[command(
        name = "lineage:trace",
        about = "Trace audit and delta records referencing an artifact id."
    )]
    LineageTrace(PositionalArg),
    /// List packages and WASM plugins indexed in packages.toml.
    #[command(
        name = "extension:list",
        about = "List packages and WASM plugins indexed in packages.toml."
    )]
    ExtensionList,
    /// Inspect one indexed extension's manifest and digest.
    #[command(
        name = "extension:inspect",
        about = "Inspect one indexed extension's manifest and digest."
    )]
    ExtensionInspect(PositionalArg),
    /// Show the capabilities an indexed extension declares.
    #[command(
        name = "extension:permissions",
        about = "Show the capabilities an indexed extension declares."
    )]
    ExtensionPermissions(PositionalArg),

    // ---- runtime-backed long-running and mutating actions ------------------
    /// Start the application HTTP server and wait until the listener is bound.
    #[command(
        about = "Start the application HTTP server and wait until the listener is bound."
    )]
    Serve(ServeArgs),
    /// Run the durable job worker process against the configured database.
    #[command(
        name = "queue:work",
        about = "Run the durable job worker process against the configured database."
    )]
    QueueWork(QueueArgs),
    /// Revert the last migration batches in the configured database.
    #[command(
        name = "migrate:rollback",
        about = "Revert the last migration batches in the configured database."
    )]
    MigrateRollback(RollbackArgs),
    /// Requeue dead-letter/retrying outbox events (or unpublish all with --mode all).
    #[command(
        name = "event:replay",
        about = "Requeue dead-letter/retrying outbox events (or unpublish all with --mode all)."
    )]
    EventReplay(EventReplayArgs),
    /// Release the jobs a worker holds under its claim back to pending.
    #[command(
        name = "worker:drain",
        about = "Release the jobs a worker holds under its claim back to pending."
    )]
    WorkerDrain(WorkerDrainArgs),
    /// Validate and report the promotion checkpoint for a rollback.
    #[command(
        name = "rollout:rollback",
        about = "Validate and report the promotion checkpoint for a rollback."
    )]
    RolloutRollback(RolloutRollbackArgs),

    /// Open a release manifest and report what is actually in it.
    #[command(
        name = "release:inspect",
        about = "Open a release manifest and report what is actually in it."
    )]
    ReleaseInspect(ReleaseInspectArgs),
}

/// A required positional name, defaulted so `eghil make:controller` alone works
/// exactly as it did before.
#[derive(Debug, Args)]
pub struct MakeControllerArgs {
    pub name: Option<String>,
    /// Generate a resource controller (index/show/store/update/destroy).
    #[arg(long)]
    pub resource: bool,
}

#[derive(Debug, Args)]
pub struct MakeArgs {
    /// Artifact name. Defaults to the generator's historical default.
    pub name: Option<String>,
}

#[derive(Debug, Args)]
pub struct NewArgs {
    /// Application name: lowercase letters, digits and hyphens.
    pub name: Option<String>,
    /// Composition profile.
    ///
    /// RFC-DX-001 §10 names `minimal / modular / enterprise / worker / api-only`;
    /// this CLI shipped `starter / saas / business / enterprise` first, so both
    /// spellings are accepted. The closed `value_parser` list that used to sit
    /// here rejected the RFC names *at the parser*, before any of the command's
    /// own validation could see them or explain the choice — a `--profile minimal`
    /// exited 2 with a clap usage error rather than an `ERR_UNKNOWN_PROFILE`
    /// diagnostic with remediation. Validation now lives in `starter::Profile::parse`,
    /// which accepts both families and refuses everything else with a diagnostic.
    #[arg(long, default_value = "starter")]
    pub profile: String,
    /// Starter reference, `name@channel`. Defaults to the profile's own starter.
    #[arg(long)]
    pub starter: Option<String>,
    /// Overwrite the destination when it is the same application.
    #[arg(long)]
    pub force: bool,
    /// Generate a self-contained project pinned to the published framework
    /// version (works outside a repository checkout).
    #[arg(long)]
    pub standalone: bool,
    /// Explicit local fused `eghil` package (or repository checkout) to link
    /// in standalone mode; requires --standalone.
    #[arg(long, requires = "standalone")]
    pub deps_root: Option<String>,
}

#[derive(Debug, Args)]
pub struct MakeModelArgs {
    pub name: Option<String>,
    /// Also generate the migration.
    #[arg(long, short = 'm')]
    pub migration: bool,
}

#[derive(Debug, Args)]
pub struct MakePolicyArgs {
    pub name: Option<String>,
    #[arg(long)]
    pub model: Option<String>,
    #[arg(long)]
    pub resource: Option<String>,
}

#[derive(Debug, Args)]
pub struct MakeFormArgs {
    pub name: Option<String>,
    #[arg(long)]
    pub model: Option<String>,
    #[arg(long)]
    pub api: bool,
}

#[derive(Debug, Args)]
pub struct MakeTestArgs {
    pub name: Option<String>,
    #[arg(long = "type", default_value = "unit")]
    pub test_type: String,
}

#[derive(Debug, Args)]
pub struct MakeAgentArgs {
    pub name: Option<String>,
    #[arg(long)]
    pub model: Option<String>,
    #[arg(long)]
    pub force: bool,
}

#[derive(Debug, Args)]
pub struct MakeToolArgs {
    pub name: Option<String>,
    #[arg(long)]
    pub operation: Option<String>,
    #[arg(long)]
    pub capability: Option<String>,
    #[arg(long)]
    pub force: bool,
}

#[derive(Debug, Args)]
pub struct MakeForceArgs {
    pub name: Option<String>,
    #[arg(long)]
    pub force: bool,
}

#[derive(Debug, Args)]
pub struct ExplainArgs {
    pub id: Option<String>,
}

#[derive(Debug, Args)]
pub struct ReleaseArgs {
    #[command(subcommand)]
    pub action: ReleaseAction,
}

#[derive(Debug, Subcommand)]
pub enum ReleaseAction {
    /// Verify an install manifest's signatures against the trust root.
    Verify(ReleaseVerifyArgs),
}

#[derive(Debug, Args)]
pub struct ReleaseVerifyArgs {
    pub manifest: PathBuf,
}

#[derive(Debug, Args)]
pub struct ServeArgs {
    #[arg(long, default_value = "127.0.0.1")]
    pub host: String,
    #[arg(long, default_value_t = 8000)]
    pub port: u16,
}

#[derive(Debug, Args)]
pub struct QueueArgs {
    #[arg(long, default_value = "default")]
    pub queue: String,
}

#[derive(Debug, Args)]
pub struct RollbackArgs {
    #[arg(long, default_value_t = 1)]
    pub step: u32,
}

#[derive(Debug, Args)]
pub struct EventReplayArgs {
    #[arg(long, default_value = "rebuild")]
    pub mode: String,
    #[arg(long)]
    pub tenant: Option<String>,
}

#[derive(Debug, Args)]
pub struct WorkerDrainArgs {
    #[arg(long, default_value = "relay-worker-1")]
    pub worker: String,
}

#[derive(Debug, Args)]
pub struct RolloutRollbackArgs {
    #[arg(long, default_value = "production")]
    pub environment: String,
}

#[derive(Debug, Args)]
pub struct ReleaseInspectArgs {
    pub manifest: Option<String>,
}

/// A command that takes one optional positional and uses a historical default.
#[derive(Debug, Args)]
pub struct PositionalArg {
    pub value: Option<String>,
}

fn main() -> ExitCode {
    // `clap` handles `--help`, `--version` and every usage error, exiting 0 for
    // help/version and 2 for a usage error. Parsing therefore never returns a
    // code we have to invent.
    let cli = Cli::parse();

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let dry_run = cli.global.dry_run;

    match cli.command {
        Command::New(args) => {
            let name = args.name.as_deref().unwrap_or("my-app");
            // Validate before doing anything: clap only knows the argument is
            // present, not that it is a safe single path component.
            if let Err(diag) = validate_app_id(name) {
                return fail(diag);
            }
            let options = NewOptions {
                profile: &args.profile,
                starter_ref: args.starter.as_deref().unwrap_or(""),
                dry_run,
                force: args.force,
                standalone: args.standalone,
                deps_root: args.deps_root.as_deref(),
            };
            emit(cmd_new_with(&cwd, name, options))
        }

        Command::MakeController(args) => {
            let name = args.name.as_deref().unwrap_or("AppController");
            emit(generate_controller(&cwd, name, args.resource, dry_run))
        }
        Command::MakeModel(args) => {
            let name = args.name.as_deref().unwrap_or("Item");
            emit(generate_model(&cwd, name, args.migration, dry_run))
        }
        Command::MakeModule(args) => {
            let name = args.name.as_deref().unwrap_or("Orders");
            emit(generate_module(&cwd, name, dry_run))
        }
        Command::MakeMigration(args) => {
            let name = args.name.as_deref().unwrap_or("create_table");
            emit(generate_migration(&cwd, name, dry_run))
        }
        Command::MakeJob(args) => {
            let name = args.name.as_deref().unwrap_or("SendNotificationJob");
            emit(generate_job(&cwd, name, dry_run))
        }
        Command::MakeEvent(args) => {
            let name = args.name.as_deref().unwrap_or("UserRegisteredEvent");
            emit(generate_event(&cwd, name, dry_run))
        }
        Command::MakePolicy(args) => {
            let name = args.name.as_deref().unwrap_or("PostPolicy");
            emit(generate_policy(
                &cwd,
                name,
                args.model.as_deref(),
                args.resource.as_deref(),
                dry_run,
            ))
        }
        Command::MakeForm(args) => {
            let name = args.name.as_deref().unwrap_or("CreatePostForm");
            emit(generate_form(
                &cwd,
                name,
                args.model.as_deref(),
                args.api,
                dry_run,
            ))
        }
        Command::MakeTest(args) => {
            let name = args.name.as_deref().unwrap_or("PostServiceTest");
            emit(generate_test(&cwd, name, &args.test_type, dry_run))
        }
        Command::MakeContract(args) => {
            let name = args.name.as_deref().unwrap_or("Order");
            emit(generate_contract(&cwd, name, dry_run))
        }
        Command::MakeAgent(args) => {
            let name = args.name.as_deref().unwrap_or("AssistantAgent");
            emit(generate_agent(
                &cwd,
                name,
                args.model.as_deref(),
                &[],
                dry_run,
                args.force,
            ))
        }
        Command::MakeTool(args) => {
            let name = args.name.as_deref().unwrap_or("LookupPatientTool");
            emit(generate_tool(
                &cwd,
                name,
                args.operation.as_deref(),
                args.capability.as_deref(),
                dry_run,
                args.force,
            ))
        }
        Command::MakeMcp(args) => {
            let name = args.name.as_deref().unwrap_or("ClinicMcpServer");
            emit(generate_mcp(&cwd, name, dry_run, args.force))
        }
        Command::MakeMiddleware(args) => {
            let name = args.name.as_deref().unwrap_or("Authenticate");
            emit(generate_middleware(&cwd, name, dry_run))
        }
        Command::MakeSeeder(args) => {
            let name = args.name.as_deref().unwrap_or("DatabaseSeeder");
            emit(generate_seeder(&cwd, name, dry_run))
        }

        Command::Check => emit(cmd_check(&cwd, &cwd)),
        Command::Doctor => {
            // `doctor` is the one command whose exit code depends on what it
            // found: 5 when a required dependency is missing, 0 when not.
            let report = doctor_report(&cwd);
            let out = cmd_doctor(&cwd);
            println!("{}", pretty(&out));
            if report.is_ok() {
                codes::code(codes::OK)
            } else {
                eprintln!(
                    "{}",
                    pretty(&serde_json::json!({
                        "schema": eghil_cli::CLI_OUTPUT_SCHEMA,
                        "ok": false,
                        "failures": report.failures(),
                    }))
                );
                codes::code(codes::DEPENDENCY_MISSING)
            }
        }
        Command::Explain(args) => {
            let id = args.id.as_deref().unwrap_or("0034");
            emit(cmd_explain(&cwd, id))
        }
        Command::ConfigShow => emit(cmd_config_show(&cwd)),
        Command::Release(args) => match args.action {
            ReleaseAction::Verify(args) => emit(cmd_release_verify(&cwd, &args.manifest)),
        },

        // ---- runtime-backed measurements and actions ----------------------
        Command::About => emit(cmd_about(&cwd)),
        Command::Dev => emit_ok(cmd_dev_classes()),
        Command::RouteList => emit(cmd_route_list(&cwd)),
        Command::Migrate => emit(cmd_migrate(&cwd, dry_run)),
        Command::MigrateStatus => emit(cmd_migrate_status(&cwd)),
        Command::AgentList => emit(cmd_agent_list(&cwd)),
        Command::ToolList => emit(cmd_tool_list(&cwd)),
        Command::WorkflowList => emit(cmd_workflow_list(&cwd)),
        Command::GenerationList => emit(cmd_generation_list(&cwd)),
        Command::RolloutStatus => emit(cmd_rollout_status(&cwd)),
        Command::InfraProviders => emit(cmd_infra_providers(&cwd)),
        Command::InfraInventory => emit(cmd_infra_inventory(&cwd)),
        Command::PlacementExplain(args) => emit(cmd_placement_explain(
            &cwd,
            args.value.as_deref().unwrap_or("app-workload"),
        )),
        Command::EdgeList => emit(cmd_edge_list(&cwd)),
        Command::DataCatalog => emit(cmd_data_catalog(&cwd)),
        Command::DataProducts => emit(cmd_data_products(&cwd)),
        Command::QueryExplain(args) => emit(cmd_query_explain(
            &cwd,
            args.value.as_deref().unwrap_or("federated_analytics_query"),
        )),
        Command::LineageTrace(args) => emit(cmd_lineage_trace(
            &cwd,
            args.value.as_deref().unwrap_or("core_dataset"),
        )),
        Command::ExtensionList => emit(cmd_extension_list(&cwd)),
        Command::ExtensionInspect(args) => emit(cmd_extension_inspect(
            &cwd,
            args.value.as_deref().unwrap_or("eghil.auth.saml"),
        )),
        Command::ExtensionPermissions(args) => emit(cmd_extension_permissions(
            &cwd,
            args.value.as_deref().unwrap_or("eghil.auth.saml"),
        )),

        // ---- long-running runtime commands --------------------------------
        Command::Serve(args) => {
            match eghil_cli::runtime::serve_command(&cwd, &args.host, args.port, dry_run) {
                Ok(code) => code,
                Err(diag) => fail(diag),
            }
        }
        Command::QueueWork(args) => {
            match eghil_cli::runtime::queue_work_command(&cwd, &args.queue, dry_run) {
                Ok(code) => code,
                Err(diag) => fail(diag),
            }
        }
        Command::MigrateRollback(args) => emit(cmd_migrate_rollback(&cwd, args.step, dry_run)),
        Command::EventReplay(args) => emit(cmd_event_replay(
            &cwd,
            &args.mode,
            args.tenant.as_deref(),
            dry_run,
        )),
        Command::WorkerDrain(args) => emit(cmd_worker_drain(&cwd, &args.worker, dry_run)),
        Command::RolloutRollback(args) => emit(cmd_rollout_rollback(&cwd, &args.environment, dry_run)),
        Command::ReleaseInspect(args) => emit(cmd_release_inspect(
            &cwd,
            args.manifest.as_deref().unwrap_or("release-manifest.json"),
        )),
    }
}

/// Serialize a document. The schema writer is in one place so pretty output and
/// the `--json` claim cannot diverge.
fn pretty<T: serde::Serialize>(out: &T) -> String {
    serde_json::to_string_pretty(out).unwrap_or_else(|_| "{}".to_string())
}

/// Print a successful document and choose the exit code from the command's
/// `implementation_status`, not from the fact that a document was produced.
fn emit_ok<T: serde::Serialize>(out: CliOutput<T>) -> ExitCode {
    let status = out.implementation_status;
    println!("{}", pretty(&out));
    if status.implies_not_implemented() || status == ImplementationStatus::StaticDemo {
        // Tell the operator on stderr too, so an interactive user is not left
        // reading a fixture as if it were an answer.
        if let Some(spec) = catalog::find(&out.command) {
            eprintln!(
                "eghil: {} is {} — this output is not a measurement",
                spec.name,
                status.as_str()
            );
        }
        return codes::code(codes::NOT_IMPLEMENTED_OR_NOT_FOUND);
    }
    codes::code(codes::OK)
}

/// Print a result, mapping the diagnostic's evidence code to a documented exit
/// code so a script can branch on *why* a command failed.
fn emit<T: serde::Serialize>(res: Result<CliOutput<T>, CliDiagnostic>) -> ExitCode {
    match res {
        Ok(out) => emit_ok(out),
        Err(diag) => fail(diag),
    }
}

/// Print a structured diagnostic on stderr and return the exit code its evidence
/// code maps to.
fn fail(diag: CliDiagnostic) -> ExitCode {
    let code = code_for_evidence(&diag.evidence);
    eprintln!("{}", pretty(&diag));
    codes::code(code)
}

/// Map an evidence code to the documented exit code.
///
/// Keeping the map here rather than at each call site means a new diagnostic
/// cannot silently default to "usage error": unknown codes are treated as
/// dependency-missing, which is the safe reading of "something it needed was not
/// there".
pub fn code_for_evidence(evidence: &str) -> u8 {
    if evidence.starts_with("KSN_ATTESTATION_") {
        return codes::VERIFICATION_FAILED;
    }
    match evidence {
        // Bad input from the user.
        "ERR_INVALID_NAME" | "ERR_UNKNOWN_PROFILE" | "ERR_UNKNOWN_STARTER"
        | "ERR_INVALID_MANIFEST" | "ERR_UNKNOWN_ARGUMENT" | "ERR_INVALID_ARGUMENT" => {
            codes::USAGE
        }
        // Refusals: the command would destroy or escape something.
        "ERR_UNSAFE_NAME"
        | "ERR_PATH_TRAVERSAL"
        | "ERR_UNSAFE_DESTINATION"
        | "ERR_FILE_EXISTS"
        | "ERR_FOREIGN_MANIFEST"
        | "ERR_RESERVED_NAME" => codes::REFUSED,
        // The thing named was not found.
        "ERR_NOT_FOUND" | "ERR_UNRESOLVABLE_CWD" => codes::NOT_IMPLEMENTED_OR_NOT_FOUND,
        // Verification ran and failed.
        "ERR_SIGNATURE"
        | "ERR_TRUST_ROOT"
        | "ERR_DIGEST_MISMATCH"
        | "ERR_VERIFICATION_FAILED"
        | "verify_install_release" => codes::VERIFICATION_FAILED,
        // Everything else is a missing prerequisite.
        _ => codes::DEPENDENCY_MISSING,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn every_catalog_command_is_a_clap_subcommand() {
        let clap_names = leaf_subcommand_names();
        for spec in catalog::COMMANDS {
            assert!(
                clap_names.iter().any(|n| n == spec.name),
                "catalog lists {:?} but clap has no such subcommand; clap knows {clap_names:?}",
                spec.name
            );
        }
    }

    #[test]
    fn no_clap_subcommand_is_missing_from_the_catalog() {
        for name in leaf_subcommand_names() {
            assert!(
                catalog::find(&name).is_some(),
                "clap has subcommand {name:?} that the catalog does not list, so its status and \
                 exit code would be undefined"
            );
        }
    }

    /// The invocable spellings, one per leaf command.
    ///
    /// A subcommand with children (`release`) is a namespace, not something a
    /// user can run, so it is not a catalogue row. Its leaves (`release verify`)
    /// are. Namespaces are therefore descended into and never reported.
    fn leaf_subcommand_names() -> Vec<String> {
        fn walk(cmd: &clap::Command, prefix: Option<String>, out: &mut Vec<String>) {
            for sub in cmd.get_subcommands() {
                let name = match &prefix {
                    Some(parent) => format!("{parent} {}", sub.get_name()),
                    None => sub.get_name().to_string(),
                };
                if sub.get_subcommands().next().is_some() {
                    walk(sub, Some(name), out);
                } else {
                    out.push(name);
                }
            }
        }
        let cmd = Cli::command();
        let mut out = Vec::new();
        walk(&cmd, None, &mut out);
        out
    }

    #[test]
    fn colons_survive_into_the_subcommand_names() {
        // This is the whole reason clap was chosen over a hand-rolled parser:
        // `make:module` and `route:list` must keep working verbatim.
        let cmd = Cli::command();
        let names: Vec<&str> = cmd.get_subcommands().map(|s| s.get_name()).collect();
        for required in [
            "make:module",
            "route:list",
            "config:show",
            "release:inspect",
        ] {
            assert!(
                names.contains(&required),
                "subcommand {required:?} missing; clap has {names:?}"
            );
        }
    }

    #[test]
    fn release_verify_keeps_its_two_word_spelling() {
        let cmd = Cli::command();
        let release = cmd
            .get_subcommands()
            .find(|s| s.get_name() == "release")
            .expect("release subcommand");
        let names: Vec<&str> = release.get_subcommands().map(|s| s.get_name()).collect();
        assert!(names.contains(&"verify"), "release has {names:?}");
    }

    #[test]
    fn an_unknown_command_is_a_usage_error() {
        // `try_parse_from` is what the real parser runs; assert the error kind
        // rather than only that it failed, because "failed" is not the contract.
        let err = Cli::try_parse_from(["eghil", "bogus"]).expect_err("bogus must not parse");
        assert_eq!(err.kind(), clap::error::ErrorKind::InvalidSubcommand);
        assert_eq!(err.exit_code(), i32::from(codes::USAGE));
    }

    #[test]
    fn missing_required_value_is_a_usage_error() {
        let err = Cli::try_parse_from(["eghil", "release"]).expect_err("release needs a verb");
        assert_eq!(err.exit_code(), i32::from(codes::USAGE));
    }

    #[test]
    fn global_flags_parse_before_and_after_the_subcommand() {
        for argv in [
            vec!["eghil", "--json", "--dry-run", "about"],
            vec!["eghil", "about", "--json", "--dry-run"],
        ] {
            let cli = Cli::try_parse_from(&argv).expect("global flags are global");
            assert!(cli.global.json);
            assert!(cli.global.dry_run);
        }
    }

    #[test]
    fn help_and_version_are_success() {
        for argv in [vec!["eghil", "--help"], vec!["eghil", "--version"]] {
            let err = Cli::try_parse_from(&argv).expect_err("help/version stop parsing");
            assert!(
                matches!(
                    err.kind(),
                    clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
                ),
                "{} produced {:?}",
                argv.join(" "),
                err.kind()
            );
            assert_eq!(err.exit_code(), 0, "help/version must exit 0");
        }
    }

    #[test]
    fn evidence_codes_map_to_distinct_documented_exits() {
        assert_eq!(code_for_evidence("ERR_INVALID_NAME"), codes::USAGE);
        assert_eq!(code_for_evidence("ERR_UNKNOWN_STARTER"), codes::USAGE);
        assert_eq!(code_for_evidence("ERR_INVALID_MANIFEST"), codes::USAGE);
        assert_eq!(code_for_evidence("ERR_UNKNOWN_ARGUMENT"), codes::USAGE);
        assert_eq!(code_for_evidence("ERR_FILE_EXISTS"), codes::REFUSED);
        assert_eq!(code_for_evidence("ERR_PATH_TRAVERSAL"), codes::REFUSED);
        assert_eq!(
            code_for_evidence("ERR_NOT_FOUND"),
            codes::NOT_IMPLEMENTED_OR_NOT_FOUND
        );
        assert_eq!(
            code_for_evidence("ERR_VERIFICATION_FAILED"),
            codes::VERIFICATION_FAILED
        );
        assert_eq!(
            code_for_evidence("ERR_TRUST_ROOT"),
            codes::VERIFICATION_FAILED
        );
        assert_eq!(
            code_for_evidence("KSN_ATTESTATION_SIGNATURE_INVALID"),
            codes::VERIFICATION_FAILED
        );
        assert_eq!(
            code_for_evidence("something-else"),
            codes::DEPENDENCY_MISSING
        );
    }

    #[test]
    fn make_controller_accepts_the_resource_flag() {
        let cli = Cli::try_parse_from(["eghil", "make:controller", "OrderController", "--resource"])
            .expect("--resource parses");
        match cli.command {
            Command::MakeController(args) => {
                assert_eq!(args.name.as_deref(), Some("OrderController"));
                assert!(args.resource);
            }
            other => panic!("unexpected command: {other:?}"),
        }
    }

    #[test]
    fn new_has_no_default_starter_flag() {
        let cli = Cli::try_parse_from(["eghil", "new", "my-app"]).expect("new parses");
        match cli.command {
            Command::New(args) => assert_eq!(args.starter, None),
            other => panic!("unexpected command: {other:?}"),
        }
    }
}
