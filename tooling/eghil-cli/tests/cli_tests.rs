//! P9b.1–P9b.5 CLI, dry-run non-mutation, RUN-003 runtime independence, upgrade ownership, and three-way starter tests.

use std::collections::BTreeMap;
use std::path::Path;

use eghil_application_host::ApplicationHost;
use eghil_cli::starter::{three_way_update, FileOwnership};
use eghil_cli::upgrade::{
    plan_upgrade, validate_edit_set, UpgradeChange, UPGRADE_HONESTY_DISCLAIMER,
};
use eghil_cli::{
    cmd_check, cmd_dev_classes, cmd_doctor, cmd_explain, cmd_new, generate_agent,
    generate_contract, generate_controller, generate_event, generate_form, generate_job,
    generate_mcp, generate_migration, generate_model, generate_module, generate_policy,
    generate_seeder, generate_test, generate_tool, CLI_OUTPUT_SCHEMA,
};

#[test]
fn mnc_p9b_1_dry_run_never_mutates_disk_and_apply_writes_starter_lock() {
    let base = std::env::temp_dir().join(format!("eghil-cli-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();

    let dry_dir = base.join("dry-app");
    let out = cmd_new(&dry_dir, "dry-app", "starter", "minimal@stable", true).expect("dry run");
    assert_eq!(out.schema, CLI_OUTPUT_SCHEMA);
    assert!(out.dry_run);
    assert!(out.data.files_written.is_empty());
    assert!(!dry_dir.exists(), "dry-run must leave target dir untouched");

    let real_dir = base.join("real-app");
    let out2 = cmd_new(&real_dir, "real-app", "starter", "minimal@stable", false).expect("apply");
    assert!(!out2.dry_run);
    assert!(real_dir.join("application.toml").exists());
    assert!(real_dir.join(".eghil/starter.lock").exists());

    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let check = cmd_check(&real_dir, root).expect("generated starter ACM resolves cleanly");
    assert_eq!(check.data["application_id"], "real-app");

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn mnc_p9b_3_upgrade_plan_enforces_honesty_notice_and_ownership_boundary() {
    let plan = plan_upgrade(
        "0.1.0",
        "0.2.0",
        vec![UpgradeChange {
            file: "application.toml".into(),
            reason: "bump framework version".into(),
            confidence: "high".into(),
            evidence: "delta-graph".into(),
        }],
        vec!["RUSTSEC-0000-0000".into()],
    );
    assert_eq!(plan.honesty_notice, UPGRADE_HONESTY_DISCLAIMER);
    assert!(!plan.pr_created);
    assert!(validate_edit_set(&plan, &["application.toml".into()]).is_ok());
    assert!(validate_edit_set(&plan, &["src/user_domain.rs".into()]).is_err());
}

#[test]
fn mnc_p9b_4_three_way_starter_update_preserves_user_modified_files() {
    let base = BTreeMap::from([
        ("src/main.rs".into(), "fn main() {}".into()),
        ("README.md".into(), "v1".into()),
    ]);
    let mut current = BTreeMap::from([
        ("src/main.rs".into(), "fn main() { /* user edit */ }".into()),
        ("README.md".into(), "v1".into()),
    ]);
    let target = BTreeMap::from([
        (
            "src/main.rs".into(),
            "fn main() { /* upstream v2 */ }".into(),
        ),
        ("README.md".into(), "v2".into()),
    ]);
    let ownership = BTreeMap::from([
        ("src/main.rs".into(), FileOwnership::UserOwned),
        ("README.md".into(), FileOwnership::StarterManaged),
    ]);

    let report = three_way_update(&base, &mut current, &target, &ownership);
    assert_eq!(current["src/main.rs"], "fn main() { /* user edit */ }");
    assert_eq!(current["README.md"], "v2");
    assert!(report
        .preserved_user_files
        .contains(&"src/main.rs".to_string()));
}

#[test]
fn cli_dev_doctor_and_explain_surfaces_work_offline() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let dev = cmd_dev_classes();
    assert_eq!(dev.schema, CLI_OUTPUT_SCHEMA);
    let doc = cmd_doctor(root);
    assert_eq!(doc.data["secret_echo"], "redacted");
    assert_eq!(doc.data["trust_root_present"], true);
    // The documentation corpus is gone from this cleaned repository, so no ADR
    // lookup can resolve: the miss is reported, never fabricated.
    let missing = cmd_explain(root, "0001").expect_err("no ADR corpus is present");
    assert!(missing.what.contains("no ADR or gate matched"));
    assert_eq!(missing.evidence, "ERR_NOT_FOUND");
    assert!(missing.why.contains("no ADR directory exists"));
}

#[tokio::test]
async fn run_003_runtime_boots_with_metadata_service_unreachable() {
    // MNC-P9b-2: ApplicationHost boots and serves without any network/metadata service.
    let mut builder = ApplicationHost::builder();
    let _host = builder.boot().await.expect("boots offline");
}

#[test]
fn test_cli_generators_controller_model_migration_job_event() {
    let base = std::env::temp_dir().join(format!("eghil-generators-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();

    // 1. Dry run generation writes no files
    let dry_ctrl = generate_controller(&base, "UserController", true, true).unwrap();
    assert!(dry_ctrl.dry_run);
    assert!(!base.join("controllers/usercontroller.rs").exists());

    let dry_migration = generate_migration(&base, "create_dry_run_table", true).unwrap();
    assert!(dry_migration.dry_run);
    assert!(!base.join("database/migrations-pairs").exists());

    // 2. Resource Controller generation
    let ctrl = generate_controller(&base, "UserController", true, false).unwrap();
    assert!(!ctrl.dry_run);
    let ctrl_file = base.join("controllers/usercontroller.rs");
    assert!(ctrl_file.exists());
    let ctrl_content = std::fs::read_to_string(&ctrl_file).unwrap();
    assert!(ctrl_content.contains("pub struct UserController;"));
    assert!(ctrl_content.contains("pub async fn index()"));
    assert!(ctrl_content.contains("pub async fn show(id: &str)"));

    // 3. Model generation with migration
    let model = generate_model(&base, "Invoice", true, false).unwrap();
    assert!(!model.dry_run);
    let model_file = base.join("models/invoice.rs");
    assert!(model_file.exists());
    let model_content = std::fs::read_to_string(&model_file).unwrap();
    assert!(model_content.contains("pub struct Invoice"));
    assert!(model_content.contains("pub trait InvoiceRepository: Send + Sync"));

    // 4. Direct migration generation
    let direct_mig = generate_migration(&base, "add_status_column", false).unwrap();
    assert!(!direct_mig.dry_run);
    assert!(direct_mig.data.path.contains("add_status_column.up.sql"));
    assert!(direct_mig.data.path.contains("add_status_column.mysql.up.sql"));

    // 5. Migration pair directory created, with the manifest the runtime reads
    let migrations_dir = base.join("database/migrations-pairs");
    assert!(migrations_dir.exists());
    assert!(migrations_dir.join("manifest.toml").exists());
    let manifest = std::fs::read_to_string(migrations_dir.join("manifest.toml")).unwrap();
    assert!(manifest.contains("schema_version = 1"));
    assert!(manifest.contains("add_status_column"));
    assert_eq!(
        std::fs::read_dir(&migrations_dir)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.path().extension().and_then(|ext| ext.to_str()) == Some("sql"))
            .count(),
        8,
        "two migrations x four SQL files each: postgres up/down and mysql up/down"
    );
    let pg_files: Vec<String> = std::fs::read_dir(&migrations_dir)
        .unwrap()
        .map(|e| std::fs::read_to_string(e.unwrap().path()).unwrap_or_default())
        .filter(|c| c.contains("CREATE TABLE IF NOT EXISTS"))
        .collect();
    assert!(pg_files
        .iter()
        .any(|c| c.contains("CREATE TABLE IF NOT EXISTS create_invoice_table")));
    let pg_up: Vec<String> = std::fs::read_dir(&migrations_dir)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            name.ends_with(".up.sql") && !name.ends_with(".mysql.up.sql")
        })
        .map(|e| std::fs::read_to_string(e.path()).unwrap())
        .collect();
    assert!(
        pg_up.iter().all(|c| c.contains("ROW LEVEL SECURITY")),
        "PostgreSQL up migrations keep the tenant RLS policy"
    );
    let mysql_up: Vec<String> = std::fs::read_dir(&migrations_dir)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().ends_with(".mysql.up.sql"))
        .map(|e| std::fs::read_to_string(e.path()).unwrap())
        .collect();
    assert!(
        mysql_up.iter().all(|c| !c.contains("ROW LEVEL SECURITY")),
        "MySQL up migrations must not carry PostgreSQL-only RLS SQL"
    );

    // 5. Job generation
    let job = generate_job(&base, "ProcessPayment", false).unwrap();
    assert!(!job.dry_run);
    let job_file = base.join("jobs/processpayment.rs");
    assert!(job_file.exists());
    let job_content = std::fs::read_to_string(&job_file).unwrap();
    assert!(job_content.contains("pub struct ProcessPayment"));
    assert!(job_content.contains("pub async fn execute(&self)"));

    // 6. Event generation
    let event = generate_event(&base, "InvoiceSettled", false).unwrap();
    assert!(!event.dry_run);
    let event_file = base.join("events/invoicesettled.rs");
    assert!(event_file.exists());
    let event_content = std::fs::read_to_string(&event_file).unwrap();
    assert!(event_content.contains("pub struct InvoiceSettled"));
    assert!(event_content.contains("pub idempotency_key: String"));

    // 7. Module generation (dry run)
    let dry_mod = generate_module(&base, "Orders", true).unwrap();
    assert!(dry_mod.dry_run);
    assert!(!base.join("orders").exists());
    assert!(!base.join("modules/orders").exists());

    // 8. Module generation (apply)
    let mod_res = generate_module(&base, "Orders", false).unwrap();
    assert!(!mod_res.dry_run);
    let mod_dir = base.join("orders");
    assert!(mod_dir.join("module.toml").exists());
    assert!(mod_dir.join("Cargo.toml").exists());
    assert!(mod_dir.join("src/lib.rs").exists());
    assert!(mod_dir.join("src/domain/mod.rs").exists());
    assert!(mod_dir.join("src/store/mod.rs").exists());

    let domain_code = std::fs::read_to_string(mod_dir.join("src/domain/mod.rs")).unwrap();
    assert!(domain_code.contains("pub struct OrdersAggregate"));
    assert!(domain_code.contains("impl AggregateRoot for OrdersAggregate"));
    assert!(domain_code.contains("fn pending_events(&self) -> &[Box<dyn DomainEvent>]"));
    assert!(domain_code.contains("fn occurred_at(&self) -> i64"));
    assert!(domain_code.contains("fn version(&self) -> u64"));

    let store_code = std::fs::read_to_string(mod_dir.join("src/store/mod.rs")).unwrap();
    assert!(store_code.contains("pub struct OrdersStore"));
    // The generator emits a formatted conflict message naming the entity and the
    // two versions. The previous assertion tracked a hardcoded literal, which the
    // DX-001 store rewrite replaced. Assert the shape, not one frozen sentence.
    assert!(
        store_code.contains("optimistic concurrency collision on orders: stored version"),
        "the generated store guards optimistic concurrency: {store_code}"
    );

    let lib_code = std::fs::read_to_string(mod_dir.join("src/lib.rs")).unwrap();
    // ModuleLifecycle does not exist anywhere in this tree: grepping
    // platform/eghil-lifecycle/src finds only Provider. The generated module is
    // wired as a plain router over the facade, not as a lifecycle trait impl, so
    // the old assertion tracked a symbol that could never have compiled.
    assert!(
        !lib_code.contains("ModuleLifecycle"),
        "the generated module must not name a trait that does not exist"
    );
    // eghil_postgres is not a crate (the workspace key is eghil-postgres, whose
    // package is dapters) and the facade deliberately excludes persistence
    // engines (ADR 0031), so a generated store cannot name a pool at all. The
    // persistence seam is a trait over facade types.
    // The persistence seam lives in the generated store module, not in
    // lib.rs: store/mod.rs declares the trait and the in-memory store, and
    // lib.rs wires the router over it.
    assert!(
        store_code.contains("pub trait OrdersRepository: Send + Sync"),
        "the generated store declares its persistence seam: {store_code}"
    );
    assert!(
        lib_code.contains("pub fn router(store: Arc<OrdersStore>) -> eghil_framework::axum::Router"),
        "the router takes the store, not a pool: {lib_code}"
    );
    // Negative guards: this exact regression class must not return.
    assert!(!lib_code.contains("kernel::"), "no bare kernel:: import");
    assert!(
        !lib_code.contains("eghil_postgres"),
        "no nonexistent crate"
    );

    // 9. Policy generation (dry run & apply)
    let dry_policy =
        generate_policy(&base, "PostPolicy", Some("Post"), Some("posts"), true).unwrap();
    assert!(dry_policy.dry_run);
    assert!(!base.join("policies/postpolicy.rs").exists());

    let policy_res =
        generate_policy(&base, "PostPolicy", Some("Post"), Some("posts"), false).unwrap();
    assert!(!policy_res.dry_run);
    let policy_file = base.join("policies/postpolicy.rs");
    assert!(policy_file.exists());
    let policy_content = std::fs::read_to_string(&policy_file).unwrap();
    assert!(policy_content.contains("pub struct PostPolicy;"));
    assert!(policy_content.contains("pub fn view_any(tenant: &TenantId, principal: &PrincipalId)"));
    assert!(policy_content
        .contains("pub fn view(tenant: &TenantId, principal: &PrincipalId, resource_id: &str)"));
    assert!(policy_content
        .contains("pub fn delete(tenant: &TenantId, principal: &PrincipalId, resource_id: &str)"));
    assert!(
        !policy_content.contains("Ok(true)"),
        "generated policies must deny by default:\n{policy_content}"
    );

    // 10. Form generation (HTML bridged & API)
    let html_form = generate_form(&base, "CreatePostForm", Some("Post"), false, false).unwrap();
    assert!(!html_form.dry_run);
    let html_form_file = base.join("forms/createpostform.rs");
    assert!(html_form_file.exists());
    let html_form_content = std::fs::read_to_string(&html_form_file).unwrap();
    assert!(html_form_content.contains("pub struct CreatePostForm;"));
    assert!(html_form_content.contains("BridgedForm::new"));
    assert!(html_form_content.contains("ValidationRule::MinLength(2)"));

    let api_form = generate_form(&base, "PostApiRequest", Some("Post"), true, false).unwrap();
    assert!(!api_form.dry_run);
    let api_form_file = base.join("forms/postapirequest.rs");
    assert!(api_form_file.exists());
    let api_form_content = std::fs::read_to_string(&api_form_file).unwrap();
    assert!(api_form_content.contains("pub struct PostApiRequest"));
    assert!(api_form_content.contains("pub fn validate(&self) -> Result<(), AppError>"));

    // 11. Test generation (unit, integration, e2e)
    let unit_test = generate_test(&base, "PostServiceTest", "unit", false).unwrap();
    assert!(!unit_test.dry_run);
    let unit_test_file = base.join("tests/postservicetest_unit.rs");
    assert!(unit_test_file.exists());
    let unit_content = std::fs::read_to_string(&unit_test_file).unwrap();
    assert!(unit_content.contains("fn test_postservicetest_unit()"));

    let integration_test =
        generate_test(&base, "PostRepositoryTest", "integration", false).unwrap();
    assert!(!integration_test.dry_run);
    let int_test_file = base.join("tests/postrepositorytest_integration.rs");
    assert!(int_test_file.exists());
    let int_content = std::fs::read_to_string(&int_test_file).unwrap();
    assert!(int_content.contains("async fn test_postrepositorytest_integration()"));

    let e2e_test = generate_test(&base, "PostBrowserTest", "e2e", false).unwrap();
    assert!(!e2e_test.dry_run);
    let e2e_test_file = base.join("tests/postbrowsertest_e2e.rs");
    assert!(e2e_test_file.exists());
    let e2e_content = std::fs::read_to_string(&e2e_test_file).unwrap();
    assert!(e2e_content.contains("async fn test_postbrowsertest_e2e_flow()"));

    let invalid_test = generate_test(&base, "PostServiceTest", "smoke", false).unwrap_err();
    assert_eq!(invalid_test.evidence, "ERR_UNKNOWN_ARGUMENT");

    // 12. Contract generation (synchronized Rust + TypeScript)
    let dry_contract = generate_contract(&base, "Order", true).unwrap();
    assert!(dry_contract.dry_run);
    assert!(!base.join("contracts/order.rs").exists());
    assert!(!base.join("contracts/order.ts").exists());

    let contract_res = generate_contract(&base, "Order", false).unwrap();
    assert!(!contract_res.dry_run);
    let rust_contract_file = base.join("contracts/order.rs");
    let ts_contract_file = base.join("contracts/order.ts");
    assert!(rust_contract_file.exists());
    assert!(ts_contract_file.exists());

    let rust_contract_code = std::fs::read_to_string(&rust_contract_file).unwrap();
    assert!(rust_contract_code.contains("pub struct OrderRequest"));
    assert!(rust_contract_code.contains("pub fn validate(&self) -> Result<(), AppError>"));
    assert!(rust_contract_code.contains("pub struct OrderResponse"));

    let ts_contract_code = std::fs::read_to_string(&ts_contract_file).unwrap();
    assert!(ts_contract_code.contains("export interface OrderRequest"));
    assert!(ts_contract_code.contains("export interface OrderResponse"));
    assert!(ts_contract_code.contains("validateOrderRequest"));
    assert!(ts_contract_code.contains("'/title'"));

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn test_p61_make_agent_generator_safety_and_conflict_handling() {
    let base = std::env::temp_dir().join(format!("eghil-agent-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();

    // 1. Dry run writes no file
    let dry_res = generate_agent(
        &base,
        "TriageAgent",
        Some("claude-3-7-sonnet"),
        &["lookup_patient"],
        true,
        false,
    )
    .unwrap();
    assert!(dry_res.dry_run);
    assert!(!base.join("agents/triageagent.rs").exists());

    // 2. Real generation creates agent file
    let res = generate_agent(
        &base,
        "TriageAgent",
        Some("claude-3-7-sonnet"),
        &["lookup_patient"],
        false,
        false,
    )
    .unwrap();
    assert!(!res.dry_run);
    let agent_file = base.join("agents/triageagent.rs");
    assert!(agent_file.exists());
    let code = std::fs::read_to_string(&agent_file).unwrap();
    assert!(code.contains("pub struct TriageAgent;"));
    assert!(code.contains("claude-3-7-sonnet"));
    assert!(code.contains("agent.execute.triageagent"));
    assert!(code.contains("ctx.tenant_id()"));
    assert!(
        !code.contains("has_capability"),
        "the generated handler must use the ExecutionContext API that exists"
    );

    // 3. Conflict detection: re-running without force fails closed
    let conflict_err = generate_agent(&base, "TriageAgent", None, &[], false, false).unwrap_err();
    assert_eq!(conflict_err.evidence, "ERR_FILE_EXISTS");

    // 4. Force overwrite succeeds
    let force_res = generate_agent(
        &base,
        "TriageAgent",
        Some("gemini-2.0-flash"),
        &[],
        false,
        true,
    )
    .unwrap();
    assert!(!force_res.dry_run);

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn test_p61_make_tool_and_mcp_generators() {
    let base = std::env::temp_dir().join(format!("eghil-tool-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();

    // 1. Tool generator
    let tool_res = generate_tool(
        &base,
        "LookupPatientTool",
        Some("clinic.lookup_patient"),
        Some("tool.execute.patient"),
        false,
        false,
    )
    .unwrap();
    assert!(!tool_res.dry_run);
    let tool_file = base.join("tools/lookuppatienttool.rs");
    assert!(tool_file.exists());
    let tool_code = std::fs::read_to_string(&tool_file).unwrap();
    assert!(tool_code.contains("pub struct LookupPatientTool;"));
    assert!(tool_code.contains("clinic.lookup_patient"));
    assert!(tool_code.contains("tool.execute.patient"));

    // 2. MCP generator
    let mcp_res = generate_mcp(&base, "ClinicMcpServer", false, false).unwrap();
    assert!(!mcp_res.dry_run);
    let mcp_file = base.join("mcp/clinicmcpserver.json");
    assert!(mcp_file.exists());
    let mcp_json = std::fs::read_to_string(&mcp_file).unwrap();
    assert!(mcp_json.contains("\"name\": \"clinicmcpserver\""));
    assert!(mcp_json.contains("\"protocolVersion\": \"2024-11-05\""));

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn test_p61_generator_path_traversal_refusal() {
    let base = std::env::temp_dir().join(format!("eghil-traversal-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();

    // Attempting to generate with a malicious path escaping target directory
    let traversal_err =
        generate_agent(&base, "../../malicious_agent", None, &[], false, false).unwrap_err();

    assert_eq!(traversal_err.evidence, "ERR_PATH_TRAVERSAL");
    assert!(traversal_err.what.contains("Path traversal rejected"));

    // Every generator validates the name, not only the two that used
    // write_artifact_safe, and no generator writes anything on refusal.
    for err in [
        generate_controller(&base, "../evil", false, false).unwrap_err(),
        generate_model(&base, "../evil", false, false).unwrap_err(),
        generate_module(&base, "../evil", false).unwrap_err(),
        generate_migration(&base, "../evil", false).unwrap_err(),
        generate_seeder(&base, "../evil", false).unwrap_err(),
        generate_test(&base, "../evil", "unit", false).unwrap_err(),
    ] {
        assert_eq!(err.evidence, "ERR_PATH_TRAVERSAL");
        assert!(err.what.contains("Path traversal rejected"));
    }
    assert_eq!(
        std::fs::read_dir(&base).unwrap().count(),
        0,
        "refused generators must not create anything"
    );

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn test_p14_cli_commands_are_runtime_backed() {
    let base = std::env::temp_dir().join(format!("eghil-p14-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();

    // No config or database in an empty directory: each database-backed
    // command reports the missing prerequisite instead of fabricating a payload.
    let wf = eghil_cli::cmd_workflow_list(&base).expect_err("no database configured");
    assert_eq!(wf.evidence, "ERR_NO_DATABASE");

    let replay = eghil_cli::cmd_event_replay(&base, "rebuild", Some("tenant-1"), true)
        .expect_err("tenant-1 is not a UUID");
    assert_eq!(replay.evidence, "ERR_INVALID_ARGUMENT");

    let replay_mode = eghil_cli::cmd_event_replay(&base, "bogus", None, true)
        .expect_err("unknown modes are refused");
    assert_eq!(replay_mode.evidence, "ERR_UNKNOWN_ARGUMENT");

    let drain = eghil_cli::cmd_worker_drain(&base, "worker-99", true)
        .expect_err("no database configured");
    assert_eq!(drain.evidence, "ERR_NO_DATABASE");

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn test_p15_cli_commands() {
    let base = std::env::temp_dir().join(format!("eghil-p15-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();

    // 1. Release inspection: an absent manifest is never approved.
    let inspect = eghil_cli::cmd_release_inspect(&base, "release-manifest.json");
    let err = inspect.expect_err("a manifest that does not exist must not be approved");
    assert_eq!(err.evidence, "ERR_NOT_FOUND");

    // 2. Runtime generation / rollout reads require a configured database.
    let gen_list = eghil_cli::cmd_generation_list(&base).expect_err("no database configured");
    assert_eq!(gen_list.evidence, "ERR_NO_DATABASE");

    let rollout_status =
        eghil_cli::cmd_rollout_status(&base).expect_err("no database configured");
    assert_eq!(rollout_status.evidence, "ERR_NO_DATABASE");

    // 3. Rollback needs a real promotion checkpoint; without one it refuses
    // rather than claiming a fleet was reverted.
    let rollback = eghil_cli::cmd_rollout_rollback(&base, "production-us-east", true)
        .expect_err("no checkpoint exists");
    assert_eq!(rollback.evidence, "ERR_NOT_FOUND");

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn test_p16_cli_commands() {
    let base = std::env::temp_dir().join(format!("eghil-p16-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();

    // Providers are read from the (default) configuration: no database here.
    let provs = eghil_cli::cmd_infra_providers(&base).expect("providers reads config defaults");
    assert_eq!(provs.command, "infra:providers");
    let prov_array = provs.data["providers"].as_array().unwrap();
    assert!(prov_array.iter().any(|p| p["kind"] == "database"));
    assert!(prov_array.iter().any(|p| p["kind"] == "cache"));
    assert!(prov_array
        .iter()
        .any(|p| p["kind"] == "database" && p["configured"] == false));

    // Inventory reports the unconfigured database honestly.
    let inv = eghil_cli::cmd_infra_inventory(&base).expect("inventory reads config defaults");
    assert_eq!(inv.command, "infra:inventory");
    assert_eq!(inv.data["drift_status"], "UNREACHABLE");
    assert_eq!(inv.data["database_reachable"], false);

    // Placement explains the absent configuration.
    let placement = eghil_cli::cmd_placement_explain(&base, "eu-payment-service")
        .expect("placement reads config defaults");
    assert_eq!(placement.command, "placement:explain");
    assert_eq!(placement.data["decision"], "Unconfigured");

    // Edge listing is database-backed.
    let edges = eghil_cli::cmd_edge_list(&base).expect_err("no database configured");
    assert_eq!(edges.evidence, "ERR_NO_DATABASE");

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn test_p17_cli_data_commands() {
    let base = std::env::temp_dir().join(format!("eghil-p17-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();

    let catalog = eghil_cli::cmd_data_catalog(&base).expect_err("no database configured");
    assert_eq!(catalog.evidence, "ERR_NO_DATABASE");

    let products = eghil_cli::cmd_data_products(&base).expect_err("no database configured");
    assert_eq!(products.evidence, "ERR_NO_DATABASE");

    let explain = eghil_cli::cmd_query_explain(&base, "notes").expect_err("no database configured");
    assert_eq!(explain.evidence, "ERR_NO_DATABASE");

    let invalid = eghil_cli::cmd_query_explain(&base, "notes; DROP TABLE notes")
        .expect_err("unsafe identifiers are refused before any connection");
    assert_eq!(invalid.evidence, "ERR_INVALID_ARGUMENT");

    let trace = eghil_cli::cmd_lineage_trace(&base, "raw_clickstream")
        .expect_err("no database configured");
    assert_eq!(trace.evidence, "ERR_NO_DATABASE");

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn test_p18_cli_extension_commands() {
    let base = std::env::temp_dir().join(format!("eghil-p18-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();

    // No packages.toml in an empty directory: an empty index, not fake rows.
    let list = eghil_cli::cmd_extension_list(&base).expect("empty package index reads");
    assert_eq!(list.command, "extension:list");
    assert_eq!(list.data["count"], 0);

    let inspect = eghil_cli::cmd_extension_inspect(&base, "eghil.auth.saml")
        .expect_err("not indexed");
    assert_eq!(inspect.evidence, "ERR_NOT_FOUND");

    let perms = eghil_cli::cmd_extension_permissions(&base, "eghil.auth.saml")
        .expect_err("not indexed");
    assert_eq!(perms.evidence, "ERR_NOT_FOUND");

    let _ = std::fs::remove_dir_all(&base);
}
