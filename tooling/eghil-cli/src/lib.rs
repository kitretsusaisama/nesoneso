//! Standalone `eghil` product CLI library (P9b.1, L-11).
//!
//! Enforces RFC §9.2 dry-run / read-only non-mutation (`MNC-P9b-1`),
//! RFC §12.2 structured diagnostics, and `eghil.cli.output/v1` JSON output.

pub mod appname;
pub mod catalog;
pub mod exit;
pub mod generator;
pub mod runtime;
pub mod scaffold;
pub mod starter;
pub mod status;
pub mod upgrade;

pub use generator::{
    generate_agent, generate_contract, generate_controller, generate_event, generate_form,
    generate_job, generate_mcp, generate_middleware, generate_migration, generate_model,
    generate_module, generate_policy, generate_seeder, generate_test, generate_tool,
    write_artifact_safe, GeneratorSummary,
};
pub use status::ImplementationStatus;

use std::fs;
use std::path::{Path, PathBuf};

use eghil_composition::{
    business_manifest, enterprise_manifest, resolve, saas_manifest, starter_manifest,
    ApplicationCompositionManifest, CapabilityCatalog, CompositionLock,
};
use eghil_deployment::install::{verify_install_release, InstallManifest};
use eghil_integrity::signature::TrustRoot;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const CLI_OUTPUT_SCHEMA: &str = "eghil.cli.output/v1";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliOutput<T> {
    pub schema: String,
    pub command: String,
    /// The RFC §4.4 / `docs/engineering/05` vocabulary token for what this
    /// command actually did. Every JSON body carries it, so a caller can tell a
    /// measured answer from a fixture without knowing the command list.
    pub implementation_status: ImplementationStatus,
    pub dry_run: bool,
    pub ok: bool,
    pub data: T,
}

impl<T> CliOutput<T> {
    pub fn ok(command: impl Into<String>, dry_run: bool, data: T) -> Self {
        Self {
            schema: CLI_OUTPUT_SCHEMA.to_string(),
            command: command.into(),
            implementation_status: status::IMPLEMENTED,
            dry_run,
            ok: true,
            data,
        }
    }

    /// Override the status. Used by the commands whose output is a fixed
    /// illustrative example rather than a measurement.
    /// Override the execution status.
    ///
    /// `ok` and `implementation_status` answer DIFFERENT questions and are
    /// deliberately independent:
    ///
    /// * `ok` — "did the command run and produce a well-formed document";
    /// * `implementation_status` — "is that document a measurement or a
    ///   fixture".
    ///
    /// A `StaticDemo` command legitimately reports `ok: true` with a demo
    /// status: it succeeded at what it claims to do. What a caller must never
    /// do is treat `ok` alone as proof of a measurement — the exit code maps
    /// `NOT_IMPLEMENTED`/`StaticDemo` to a non-zero code, and the status token
    /// is in the body precisely so a JSON consumer can check the same thing.
    /// Collapsing the two would break the documented `CLI-REFERENCE.md`
    /// contract that `cli_tests.rs` pins.
    pub fn with_status(mut self, implementation_status: ImplementationStatus) -> Self {
        self.implementation_status = implementation_status;
        self
    }

    /// True when the command produced a measurement rather than a fixture.
    pub fn is_measured(&self) -> bool {
        self.implementation_status.is_honest_report()
    }
}

/// RFC §12.2 structured diagnostic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliDiagnostic {
    pub what: String,
    pub why: String,
    pub file: Option<String>,
    pub evidence: String,
    pub remedy: String,
    pub safe_remediation_list: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewAppSummary {
    pub app_id: String,
    pub profile: String,
    pub starter: String,
    pub destination: String,
    pub destination_state: String,
    pub files_planned: Vec<String>,
    pub files_written: Vec<String>,
}

/// Options for `eghil new`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewOptions<'a> {
    pub profile: &'a str,
    pub starter_ref: &'a str,
    pub dry_run: bool,
    /// Overwrite the destination even though it is non-empty. Still refuses a
    /// foreign `Cargo.toml` and still refuses an unsafe name.
    pub force: bool,
    /// Generate a self-contained project pinned to the published framework
    /// version instead of a checkout-relative path dependency.
    pub standalone: bool,
    /// Explicit local fused `eghil` package or repository checkout to link in
    /// standalone mode. Only valid together with `standalone`.
    pub deps_root: Option<&'a str>,
}

impl Default for NewOptions<'_> {
    fn default() -> Self {
        Self {
            profile: "starter",
            starter_ref: "",
            dry_run: false,
            force: false,
            standalone: false,
            deps_root: None,
        }
    }
}

struct NewFrameworkDependency {
    version: Option<String>,
    path: Option<PathBuf>,
}

fn resolve_new_dependency(options: &NewOptions<'_>) -> Result<NewFrameworkDependency, CliDiagnostic> {
    if let Some(raw) = options.deps_root {
        if !options.standalone {
            return Err(CliDiagnostic {
                what: "--deps-root was passed without --standalone".into(),
                why: "--deps-root selects a local framework package for an out-of-repo project"
                    .into(),
                file: None,
                evidence: "ERR_DEPS_ROOT_REQUIRES_STANDALONE".into(),
                remedy: "pass --standalone together with --deps-root".into(),
                safe_remediation_list: vec![format!("eghil new my-app --standalone --deps-root {raw}")],
            });
        }
        let root = fs::canonicalize(raw).map_err(|e| CliDiagnostic {
            what: format!("cannot resolve --deps-root {raw:?}"),
            why: e.to_string(),
            file: Some(raw.to_string()),
            evidence: "ERR_INVALID_DEPS_ROOT".into(),
            remedy: "point --deps-root at a fused eghil package or a repository checkout".into(),
            safe_remediation_list: vec!["--deps-root target/fuse/eghil".into()],
        })?;
        let direct = root.join("Cargo.toml");
        let nested = root.join("framework").join("eghil").join("Cargo.toml");
        let candidates = [&direct, &nested];
        let mut existing: Option<PathBuf> = None;
        let mut last_name: Option<String> = None;
        for manifest in candidates {
            if !manifest.is_file() {
                continue;
            }
            let text = fs::read_to_string(manifest)
                .map_err(|e| io_diag(&manifest.display().to_string(), e))?;
            let parsed = text.parse::<toml::Value>().map_err(|e| CliDiagnostic {
                what: format!("{} is not valid TOML", manifest.display()),
                why: e.to_string(),
                file: Some(manifest.display().to_string()),
                evidence: "ERR_INVALID_DEPS_ROOT".into(),
                remedy: "fix the package manifest or point --deps-root elsewhere".into(),
                safe_remediation_list: vec![],
            })?;
            let name = parsed
                .get("package")
                .and_then(|p| p.get("name"))
                .and_then(|n| n.as_str())
                .map(str::to_string);
            if name.as_deref() == Some("eghil") {
                let package_dir = manifest.parent().unwrap_or(&root).to_path_buf();
                return Ok(NewFrameworkDependency {
                    version: None,
                    path: Some(package_dir),
                });
            }
            if existing.is_none() {
                existing = Some(manifest.clone());
                last_name = name;
            }
        }
        let Some(manifest) = existing else {
            return Err(CliDiagnostic {
                what: format!("{raw:?} has no Cargo.toml and no framework/eghil/Cargo.toml"),
                why: "--deps-root must name a fused eghil package or a repository checkout".into(),
                file: Some(root.display().to_string()),
                evidence: "ERR_INVALID_DEPS_ROOT".into(),
                remedy: "point --deps-root at target/fuse/eghil or the repository root".into(),
                safe_remediation_list: vec!["--deps-root target/fuse/eghil".into()],
            });
        };
        return Err(CliDiagnostic {
            what: format!("{} is not an eghil package", manifest.display()),
            why: format!("package name is {last_name:?}, expected \"eghil\""),
            file: Some(manifest.display().to_string()),
            evidence: "ERR_INVALID_DEPS_ROOT".into(),
            remedy: "point --deps-root at a fused eghil package or framework/eghil".into(),
            safe_remediation_list: vec!["--deps-root target/fuse/eghil".into()],
        });
    }
    if options.standalone {
        return Ok(NewFrameworkDependency {
            version: Some(env!("CARGO_PKG_VERSION").to_string()),
            path: None,
        });
    }
    Ok(NewFrameworkDependency {
        version: None,
        path: None,
    })
}

/// `eghil new <app>` (RFC §9.2, DX-005, DX-006): in `dry_run`, writes zero
/// bytes to disk (`MNC-P9b-1`).
///
/// `target_dir` is the application directory itself. This entry point keeps the
/// original calling convention — the target plus the name it should have — so
/// existing callers and tests keep their meaning. It derives the parent from
/// `target_dir` and then applies exactly the same containment and clobber rules
/// as [`cmd_new_with`]: the target's own last component must be `app_id`, and
/// its parent must be a real directory the target sits directly inside. A caller
/// that hands over a path whose last component disagrees with `app_id` is
/// refused rather than silently written to, which is what stops a mismatched
/// pair from writing somewhere the name never described.
pub fn cmd_new(
    target_dir: &Path,
    app_id: &str,
    profile: &str,
    starter_ref: &str,
    dry_run: bool,
) -> Result<CliOutput<NewAppSummary>, CliDiagnostic> {
    appname::validate_app_id(app_id)?;

    // The parent is what containment is measured against.
    let parent = target_dir.parent().ok_or_else(|| CliDiagnostic {
        what: format!("{} has no parent directory", target_dir.display()),
        why: "an application directory must sit inside a workspace or project directory".into(),
        file: Some(target_dir.display().to_string()),
        evidence: "ERR_UNSAFE_DESTINATION".into(),
        remedy: "create the project from the directory that should contain it".into(),
        safe_remediation_list: vec![format!("eghil new {app_id}")],
    })?;
    // Accept either an empty parent (`eghil new` from the current directory)
    // or, when the caller passed a bare relative name, the current directory.
    let parent = if parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        parent
    };

    cmd_new_at(
        parent,
        target_dir,
        app_id,
        profile,
        starter_ref,
        dry_run,
        false,
        None,
        None,
    )
}

/// `eghil new` with the full option set, taking the parent directory.
///
/// `parent_dir` is the directory the application is created *in*, not the
/// application directory itself. The original signature took only the final
/// target, which is what made `cwd.join(app)` look safe: the join happened at
/// the call site, so the callee had no way to notice that `app` was `../EVIL`.
/// Taking the parent here means containment is enforced once, for every caller.
pub fn cmd_new_with(
    parent_dir: &Path,
    app_id: &str,
    options: NewOptions<'_>,
) -> Result<CliOutput<NewAppSummary>, CliDiagnostic> {
    appname::validate_app_id(app_id)?;
    let dependency = resolve_new_dependency(&options)?;
    let target = appname::resolve_destination(parent_dir, app_id)?;
    cmd_new_at(
        parent_dir,
        &target,
        app_id,
        options.profile,
        options.starter_ref,
        options.dry_run,
        options.force,
        dependency.version.as_deref(),
        dependency.path.as_deref(),
    )
}

/// The shared body of both entry points.
fn cmd_new_at(
    parent_dir: &Path,
    target_dir: &Path,
    app_id: &str,
    profile: &str,
    starter_ref: &str,
    dry_run: bool,
    force: bool,
    eghil_version: Option<&str>,
    eghil_path: Option<&Path>,
) -> Result<CliOutput<NewAppSummary>, CliDiagnostic> {
    // The destination must be exactly one directory below the parent, and its
    // last component must be the name that was validated. The name is what the
    // containment check was performed on, so a target whose final component
    // disagrees with it is refused rather than written to.
    let matches_name = target_dir
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n == app_id);
    if !matches_name {
        return Err(CliDiagnostic {
            what: format!(
                "destination {} does not end with the validated name {app_id:?}",
                target_dir.display()
            ),
            why: "the containment check runs on the name, so writing to a path the name does \
                  not describe would bypass it"
                .into(),
            file: Some(target_dir.display().to_string()),
            evidence: "ERR_UNSAFE_DESTINATION".into(),
            remedy: "pass the name and let the command derive the destination".into(),
            safe_remediation_list: vec![format!("eghil new {app_id}")],
        });
    }
    // And the parent must be the directory containment was measured against.
    let real_parent = fs::canonicalize(parent_dir).map_err(|e| io_diag("parent directory", e))?;
    let real_target_parent = fs::canonicalize(target_dir.parent().unwrap_or(Path::new(".")))
        .map_err(|e| io_diag("parent directory", e))?;
    if real_parent != real_target_parent {
        return Err(CliDiagnostic {
            what: format!(
                "{} is not inside {}",
                target_dir.display(),
                parent_dir.display()
            ),
            why: "the destination must sit directly in the directory the command was run from"
                .into(),
            file: Some(target_dir.display().to_string()),
            evidence: "ERR_UNSAFE_DESTINATION".into(),
            remedy: "run the command from the directory that should contain the new project".into(),
            safe_remediation_list: vec![format!("eghil new {app_id}")],
        });
    }

    // Refuse to merge into an existing tree unless it is this same app and the
    // caller said --force.
    let state = appname::inspect_destination(target_dir, app_id);
    let usable = matches!(
        (&state, force),
        (appname::DestinationState::Absent, _)
            | (appname::DestinationState::Empty, _)
            | (appname::DestinationState::SameApplication, true)
    );
    if !usable {
        return Err(appname::refuse_destination(
            target_dir, &state, app_id, force,
        ));
    }

    // The profile is resolved below, through `starter::Profile::parse`. The
    // four-name `match` and its `acm_toml` serialisation that used to sit here
    // were duplicated by the DX-001 seam edit and became dead code that still
    // ran: it rejected `--profile minimal` before the RFC §10 vocabulary was
    // ever consulted. Removed rather than left to shadow the live path.

    // RFC-DX-001 §10: the five profile names, with the four spellings this CLI
    // shipped first kept as aliases. `starter::Profile::parse` is the one place
    // that vocabulary lives, so `main.rs` does not need a closed `value_parser`
    // (which rejected `--profile minimal` at the parser, before this code could
    // explain why). Option (A) of the seam: the composition manifests stay in
    // this file, where they already are, and the profile just selects one.
    let profile = starter::Profile::parse(profile).ok_or_else(|| CliDiagnostic {
        what: format!("unknown profile {profile:?}"),
        why: format!(
            "accepted profiles are {}",
            starter::Profile::accepted_spellings().join(", ")
        ),
        file: None,
        evidence: "ERR_UNKNOWN_PROFILE".into(),
        remedy: "use --profile minimal|modular|enterprise|worker|api-only \
                 (starter/saas/business are kept as aliases)"
            .into(),
        safe_remediation_list: vec!["eghil new my-app --profile minimal".into()],
    })?;

    let acm: ApplicationCompositionManifest = match profile {
        starter::Profile::Minimal => starter_manifest(app_id, app_id),
        starter::Profile::Modular => saas_manifest(app_id, app_id),
        starter::Profile::ApiOnly => business_manifest(app_id, app_id),
        starter::Profile::Worker | starter::Profile::Enterprise => {
            enterprise_manifest(app_id, app_id)
        }
    };

    let acm_toml = toml::to_string_pretty(&acm).map_err(|e| CliDiagnostic {
        what: "failed to serialize ACM".into(),
        why: e.to_string(),
        file: Some("application.toml".into()),
        evidence: "ERR_SERIALIZE".into(),
        remedy: "check the application id characters".into(),
        safe_remediation_list: vec![],
    })?;

    // The scaffold and the starter lock must agree about which template produced
    // the files. `--starter` used to be parsed and then discarded, so a project
    // generated with `--profile modular` still recorded `minimal@stable`; the
    // default starter now follows the profile, and an explicit `--starter` wins.
    //
    // Pass 1 renders the template so the starter selection can pin its digest;
    // pass 2 re-renders with the selected starter recorded in the README. The
    // README is excluded from the digest source (it reports the digest), so the
    // digest is identical across the two passes and is stable for the written
    // files.
    let base_files = scaffold::application_files_for(
        app_id,
        "0.1.0",
        &scaffold::ScaffoldOptions {
            profile,
            starter: None,
            eghil_path,
            eghil_version,
            destination: Some(target_dir),
        },
    );
    let digest_source = scaffold::template_digest_source(&base_files);
    let starter_flag = if starter_ref.trim().is_empty() {
        None
    } else {
        Some(starter_ref)
    };
    let selection = starter::resolve_starter_for_profile(
        starter_flag,
        profile,
        &digest_source,
    )
    .map_err(|refusal| CliDiagnostic {
        what: format!("unknown starter {:?}", refusal.raw),
        why: refusal.reason,
        file: Some(".eghil/starter.lock".into()),
        evidence: "ERR_UNKNOWN_STARTER".into(),
        remedy: format!("accepted starters are {}", refusal.accepted),
        safe_remediation_list: vec![format!(
            "eghil new my-app --starter {}",
            starter::default_starter_for(profile)
        )],
    })?;
    let lock = starter::StarterLock::from_selection(&selection);
    let lock_json = serde_json::to_string_pretty(&lock).expect("StarterLock serializes");
    let scaffold_files = scaffold::application_files_for(
        app_id,
        "0.1.0",
        &scaffold::ScaffoldOptions {
            profile,
            starter: Some(&selection),
            eghil_path,
            eghil_version,
            destination: Some(target_dir),
        },
    );

    let acm_rel = "application.toml".to_string();
    let lock_rel = ".eghil/starter.lock".to_string();

    // `scaffold_files` was computed above, from the same `ScaffoldOptions` whose
    // digest the starter lock records. Emitting it twice would re-derive the
    // files without the destination, producing a facade path that resolves
    // nowhere -- which is exactly the bug `tests/generated_app.rs` caught.

    let mut files_planned: Vec<String> = vec![acm_rel.clone(), lock_rel.clone()];
    files_planned.extend(scaffold_files.iter().map(|(path, _)| path.clone()));
    let mut files_written = Vec::new();

    if !dry_run {
        fs::create_dir_all(target_dir.join(".eghil")).map_err(|e| io_diag(&lock_rel, e))?;
        fs::write(target_dir.join(&acm_rel), &acm_toml).map_err(|e| io_diag(&acm_rel, e))?;
        fs::write(target_dir.join(&lock_rel), &lock_json).map_err(|e| io_diag(&lock_rel, e))?;

        for (rel, contents) in &scaffold_files {
            let dest = target_dir.join(rel);
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent).map_err(|e| io_diag(rel, e))?;
            }
            fs::write(&dest, contents).map_err(|e| io_diag(rel, e))?;
        }

        files_written = files_planned.clone();
    }

    Ok(CliOutput::ok(
        "new",
        dry_run,
        NewAppSummary {
            app_id: app_id.to_string(),
            profile: profile.as_str().to_string(),
            // The resolved selection, not the raw flag: `--starter` used to be
            // parsed and discarded, so this field reported `minimal@stable` for
            // a project generated with `--profile modular`.
            starter: format!("{}@{}", selection.name, selection.channel.as_str()),
            destination: target_dir.display().to_string(),
            destination_state: state.as_str().to_string(),
            files_planned,
            files_written,
        },
    ))
}

/// `eghil dev` hot-reload classes (RFC §12.4).
///
/// These are the framework's declared reload classes — a property of the
/// runtime architecture, not a probe of a running process — so the answer is
/// deterministic and states its own source.
pub fn cmd_dev_classes() -> CliOutput<serde_json::Value> {
    CliOutput::ok(
        "dev",
        false,
        serde_json::json!({
            "hot_reloadable": ["config", "templates", "wasm_modules"],
            "requires_rebuild_and_restart": ["native_rust_crates", "kernel_host"],
            "source": "declared runtime reload classes"
        }),
    )
}

/// `eghil check` validates `application.toml` against `eghil_composition::resolve` (read-only).
pub fn cmd_check(
    app_dir: &Path,
    workspace_root: &Path,
) -> Result<CliOutput<serde_json::Value>, CliDiagnostic> {
    let acm_path = app_dir.join("application.toml");
    let raw = fs::read_to_string(&acm_path).map_err(|e| io_diag("application.toml", e))?;
    let acm: ApplicationCompositionManifest = toml::from_str(&raw).map_err(|e| CliDiagnostic {
        what: "invalid application.toml".into(),
        why: e.to_string(),
        file: Some(acm_path.display().to_string()),
        evidence: "toml parse error".into(),
        remedy: "fix application.toml to match eghil.application/v1 schema".into(),
        safe_remediation_list: vec!["eghil new --dry-run".into()],
    })?;

    let catalog = CapabilityCatalog::standard();
    let manifests = eghil_composition::load_workspace_manifests_or_empty(workspace_root);
    let resolved =
        resolve(&acm, &catalog, &manifests, &CompositionLock::default()).map_err(|conflicts| {
            CliDiagnostic {
                what: "ACM resolution failed".into(),
                why: format!("{} conflict(s) detected", conflicts.len()),
                file: Some(acm_path.display().to_string()),
                evidence: serde_json::to_string(&conflicts).unwrap_or_default(),
                remedy: "resolve adapter/capability/security conflicts".into(),
                safe_remediation_list: vec![],
            }
        })?;

    Ok(CliOutput::ok(
        "check",
        true,
        serde_json::json!({
            "application_id": resolved.application_id,
            "graph_digest": resolved.lock.graph_digest,
            "adapters": resolved.adapters.len(),
        }),
    ))
}

/// One line of the `doctor` report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoctorCheck {
    /// Stable identifier a script can match on.
    pub id: String,
    /// `pass`, `warn` or `fail`.
    pub state: String,
    /// What was measured, with the value where it is not secret.
    pub detail: String,
    /// What to do about it. Empty when `state == "pass"`.
    pub remedy: String,
}

impl DoctorCheck {
    fn pass(id: &str, detail: impl Into<String>) -> Self {
        Self {
            id: id.to_string(),
            state: "pass".into(),
            detail: detail.into(),
            remedy: String::new(),
        }
    }

    fn warn(id: &str, detail: impl Into<String>, remedy: impl Into<String>) -> Self {
        Self {
            id: id.to_string(),
            state: "warn".into(),
            detail: detail.into(),
            remedy: remedy.into(),
        }
    }

    fn fail(id: &str, detail: impl Into<String>, remedy: impl Into<String>) -> Self {
        Self {
            id: id.to_string(),
            state: "fail".into(),
            detail: detail.into(),
            remedy: remedy.into(),
        }
    }

    pub fn is_failure(&self) -> bool {
        self.state == "fail"
    }
}

/// The result of a `doctor` run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoctorReport {
    pub checks: Vec<DoctorCheck>,
}

impl DoctorReport {
    pub fn failures(&self) -> Vec<&DoctorCheck> {
        self.checks.iter().filter(|c| c.is_failure()).collect()
    }

    pub fn is_ok(&self) -> bool {
        self.failures().is_empty()
    }
}

/// Run `rustc --version` / `cargo --version` and return the parsed version.
fn toolchain_version(program: &str) -> Option<String> {
    let output = std::process::Command::new(program)
        .arg("--version")
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    // "rustc 1.92.0 (ded5c06cf 2025-12-08)" -> "1.92.0"
    text.split_whitespace().nth(1).map(str::to_string)
}

/// Compare two dotted versions by their numeric components.
fn version_at_least(have: &str, want: &str) -> bool {
    fn parts(v: &str) -> Vec<u64> {
        v.split(['.', '-', '+'])
            .map(|p| p.parse::<u64>().unwrap_or(0))
            .collect()
    }
    let (have, want) = (parts(have), parts(want));
    for i in 0..have.len().max(want.len()) {
        let a = have.get(i).copied().unwrap_or(0);
        let b = want.get(i).copied().unwrap_or(0);
        if a != b {
            return a > b;
        }
    }
    true
}

/// The environment variables `doctor` inspects, and the minimum length that
/// makes a value plausibly a real secret rather than a placeholder.
const APP_KEY_MIN_LEN: usize = 32;

/// `eghil doctor` (DX-004): checks the things that actually break a first run.
///
/// The previous implementation did two `Path::exists()` calls and reported
/// nothing that could be wrong. This one parses the workspace manifest, asks the
/// toolchain for its version, asks `rustup` what targets are installed, parses
/// `application.toml`, and inspects the two environment variables that a
/// deployment cannot start without.
///
/// Severity: `fail` means the project cannot work as configured and the command
/// exits `5`. `warn` means something a deployment needs is absent or suspect but
/// a scaffolded project is in a legitimate pre-configuration state — a freshly
/// generated app has no `.env`, and that is not a defect of the scaffold.
pub fn doctor_report(root: &Path) -> DoctorReport {
    let mut checks = Vec::new();

    // 1. Is there a Cargo manifest here, and is it either this application's or
    //    the workspace's? A generated app is its own root with `[package]`.
    let app_manifest = root.join("Cargo.toml");
    let mut workspace: Option<WorkspaceMetadata> = None;
    match fs::read_to_string(&app_manifest) {
        Ok(raw) => {
            match raw.parse::<toml::Table>() {
                Ok(table) => {
                    if let Some(package) = table.get("package").and_then(|p| p.as_table()) {
                        checks.push(DoctorCheck::pass(
                            "cargo_manifest",
                            format!(
                                "{} declares package {:?}",
                                app_manifest.display(),
                                package
                                    .get("name")
                                    .and_then(toml::Value::as_str)
                                    .unwrap_or("?")
                            ),
                        ));
                    } else if table.get("workspace").is_some() {
                        checks.push(DoctorCheck::pass(
                            "cargo_manifest",
                            format!("{} is a workspace root", app_manifest.display()),
                        ));
                    } else {
                        checks.push(DoctorCheck::fail(
                        "cargo_manifest",
                        format!("{} has neither [package] nor [workspace]", app_manifest.display()),
                        "regenerate the project with `eghil new <name>`, or repair the manifest",
                    ));
                    }
                }
                Err(error) => checks.push(DoctorCheck::fail(
                    "cargo_manifest",
                    format!("{} does not parse: {error}", app_manifest.display()),
                    "fix the TOML syntax in Cargo.toml",
                )),
            }
        }
        Err(_) => {
            // Walk up: a source crate inside the workspace has no root manifest.
            workspace = Some(workspace_metadata(root));
            let found = workspace
                .as_ref()
                .map(|m| m.manifest.clone())
                .filter(|m| !m.is_empty());
            match found {
                Some(manifest) => checks.push(DoctorCheck::pass(
                    "cargo_manifest",
                    format!("no Cargo.toml here; workspace root is {manifest}"),
                )),
                None => checks.push(DoctorCheck::fail(
                    "cargo_manifest",
                    format!(
                        "no Cargo.toml in {} or any parent directory",
                        root.display()
                    ),
                    "run `eghil new <name>` to create a project, or run `eghil doctor` from \
                     inside the EGHIL workspace",
                )),
            }
        }
    }
    let workspace = workspace.unwrap_or_else(|| workspace_metadata(root));

    // 2. rustc against the manifest's `rust-version`.
    let declared = workspace.rust_version.clone();
    match toolchain_version("rustc") {
        Some(have) => match &declared {
            Some(want) if !version_at_least(&have, want) => checks.push(DoctorCheck::fail(
                "rustc_version",
                format!("rustc {have} is older than the required {want}"),
                format!("run `rustup update stable` (needs rustc {want} or newer)"),
            )),
            Some(want) => checks.push(DoctorCheck::pass(
                "rustc_version",
                format!("rustc {have} satisfies rust-version {want}"),
            )),
            None => checks.push(DoctorCheck::warn(
                "rustc_version",
                format!("rustc {have}; no rust-version declared in the manifest"),
                "declare `rust-version` in [workspace.package] or [package]",
            )),
        },
        None => checks.push(DoctorCheck::fail(
            "rustc_version",
            "`rustc --version` did not run",
            "install Rust from https://rustup.rs and make sure `rustc` is on PATH",
        )),
    }

    // 3. mitts (the build tool that replaces cargo in this workspace), same rule.
    match toolchain_version("mitts") {
        Some(have) => checks.push(DoctorCheck::pass("mitts_version", format!("mitts {have}"))),
        None => checks.push(DoctorCheck::fail(
            "mitts_version",
            "`mitts --version` did not run",
            "install mitts and make sure `mitts` is on PATH",
        )),
    }

    // 4. The wasm target the extension host needs.
    match std::process::Command::new("rustup")
        .args(["target", "list", "--installed"])
        .output()
    {
        Ok(output) if output.status.success() => {
            let installed = String::from_utf8_lossy(&output.stdout);
            if installed.split_whitespace().any(|t| t == "wasm32-wasip1") {
                checks.push(DoctorCheck::pass(
                    "wasm_target",
                    "wasm32-wasip1 is installed",
                ));
            } else {
                checks.push(DoctorCheck::fail(
                    "wasm_target",
                    "wasm32-wasip1 is not installed",
                    "run `rustup target add wasm32-wasip1`",
                ));
            }
        }
        _ => checks.push(DoctorCheck::warn(
            "wasm_target",
            "`rustup target list --installed` did not run, so the wasm target could not be checked",
            "install rustup, or run `rustup target add wasm32-wasip1` manually",
        )),
    }

    // 5. application.toml exists and parses as the composition manifest.
    let acm_path = root.join("application.toml");
    match fs::read_to_string(&acm_path) {
        Ok(raw) => match toml::from_str::<ApplicationCompositionManifest>(&raw) {
            Ok(acm) => checks.push(DoctorCheck::pass(
                "application_manifest",
                format!(
                    "{} parses; application.id {:?}, profile {:?}",
                    acm_path.display(),
                    acm.application.id,
                    acm.application.profile
                ),
            )),
            Err(error) => checks.push(DoctorCheck::fail(
                "application_manifest",
                format!("{} does not parse as eghil.application/v1: {error}", acm_path.display()),
                "run `eghil check` for the field-level diagnostic, or regenerate with `eghil new`",
            )),
        },
        Err(_) => checks.push(DoctorCheck::fail(
            "application_manifest",
            format!("{} is missing", acm_path.display()),
            "run `eghil new <name>` here, or `cd` into an application directory",
        )),
    }

    // 6. EGHIL_DATABASE_URL: present, a recognised scheme, and not a placeholder.
    checks.push(check_env(
        root,
        "database_url",
        &["EGHIL_DATABASE_URL"],
        |value| {
            let lower = value.to_ascii_lowercase();
            if !(lower.starts_with("postgres://")
                || lower.starts_with("postgresql://")
                || lower.starts_with("mysql://"))
            {
                return Err("is not a postgres:// or mysql:// URL".to_string());
            }
            if lower.contains("change-me") || lower.contains("user:pass@") {
                return Err("is still the scaffold placeholder".to_string());
            }
            Ok(())
        },
        "set EGHIL_DATABASE_URL in config/.env, for example \
         postgres://user:secret@localhost:5432/app",
    ));

    // 7. EGHIL_SECRET_APP_KEY: present, long enough, not a placeholder.
    checks.push(check_env(
        root,
        "app_key",
        &[
            "EGHIL_SECRET_APP_KEY",
            "EGHIL_APP_KEY",
            "KEEL_APP_KEY",
            "KELSON_APP_KEY",
        ],
        |value| {
            if value.len() < APP_KEY_MIN_LEN {
                return Err(format!(
                    "is {} bytes, below the {APP_KEY_MIN_LEN}-byte minimum",
                    value.len()
                ));
            }
            if value.to_ascii_lowercase().contains("change-me") {
                return Err("is still the scaffold placeholder".to_string());
            }
            Ok(())
        },
        "generate one with `openssl rand -base64 32` and set EGHIL_SECRET_APP_KEY in config/.env",
    ));

    // 8. Release furniture, retained because `release verify` reads it.
    let trust = root.join("trust/release-signing.toml");
    checks.push(if trust.exists() {
        DoctorCheck::pass("trust_root", format!("{} is present", trust.display()))
    } else {
        DoctorCheck::warn(
            "trust_root",
            format!("{} is absent", trust.display()),
            "only needed to run `eghil release verify`; provision it before releasing",
        )
    });
    let packages = root.join("packages.toml");
    checks.push(if packages.exists() {
        DoctorCheck::pass(
            "packages_index",
            format!("{} is present", packages.display()),
        )
    } else {
        DoctorCheck::warn(
            "packages_index",
            format!("{} is absent", packages.display()),
            "only needed for release packaging",
        )
    });

    DoctorReport { checks }
}

/// Check one environment variable (or its legacy alias / `.env` entry beside
/// the active config file) without ever echoing its value.
///
/// The names mirror what `PlatformConfig::load` actually reads: process env
/// first, then the `.env` file next to the config path (with the legacy
/// `KEEL_APP_KEY`/`KELSON_APP_KEY` aliases the config still accepts). Checking
/// bare `DATABASE_URL`/`APP_KEY` reported the wrong variables and a value that
/// the runtime ignored.
fn check_env(
    root: &Path,
    id: &str,
    names: &[&str],
    validate: impl Fn(&str) -> Result<(), String>,
    remedy: &str,
) -> DoctorCheck {
    let primary = names.first().copied().unwrap_or(id);
    let dotenv_path = runtime::config_path(root)
        .map(|path| eghil_config::dotenv::config_dir_of(&path).join(".env"))
        .unwrap_or_else(|| root.join("config").join(".env"));
    let dotenv = eghil_config::dotenv::load_dotenv_map(&dotenv_path).unwrap_or_default();
    let found = names.iter().find_map(|name| {
        std::env::var(name)
            .ok()
            .map(|value| (*name, value))
            .or_else(|| dotenv.get(*name).map(|value| (*name, value.clone())))
    });
    match found {
        Some((name, value)) if value.trim().is_empty() => {
            DoctorCheck::warn(id, format!("{name} is set but empty"), remedy)
        }
        Some((name, value)) => match validate(&value) {
            Ok(()) => DoctorCheck::pass(
                id,
                format!(
                    "{name} is set ({set_but_redacted})",
                    set_but_redacted = "value redacted"
                ),
            ),
            Err(problem) => {
                DoctorCheck::warn(id, format!("{name} {problem} (value redacted)"), remedy)
            }
        },
        None => DoctorCheck::warn(id, format!("{primary} is not set"), remedy),
    }
}

/// `eghil doctor` as a CLI output document.
///
/// The legacy keys `trust_root_present`, `packages_index_present` and
/// `secret_echo` are retained so existing consumers keep working; the new
/// `checks` array is the machine-readable report and `failed` is what the front
/// end maps to exit `5`.
///
/// The envelope's `ok` is the *check result*, not "a document was produced".
/// Leaving it `true` while `data.ok` was `false` would have been a second
/// version of the original bug: the outer field is what a consumer reads first.
pub fn cmd_doctor(root: &Path) -> CliOutput<serde_json::Value> {
    let report = doctor_report(root);
    let failed = report.failures().len();
    let warned = report.checks.iter().filter(|c| c.state == "warn").count();
    let mut out = CliOutput::ok(
        "doctor",
        true,
        serde_json::json!({
            "trust_root_present": root.join("trust/release-signing.toml").exists(),
            "packages_index_present": root.join("packages.toml").exists(),
            "secret_echo": "redacted",
            "ok": report.is_ok(),
            "failed": failed,
            "warned": warned,
            "checks": report.checks,
        }),
    )
    .with_status(ImplementationStatus::ImplementedUnverified);
    out.ok = report.is_ok();
    out
}

/// `eghil explain <id>` (DX-001).
///
/// Searches every ADR location the repository actually uses. `specs/ADR/` was
/// the only one consulted, and it does not exist — so `explain` answered "not
/// found" for every identifier, including ones whose decision record was
/// sitting in the tree. A lookup that only reads an empty directory is worse
/// than no lookup: it reports absence as if it were evidence.
pub fn cmd_explain(
    root: &Path,
    query: &str,
) -> Result<CliOutput<serde_json::Value>, CliDiagnostic> {
    // Ordered so the ratified register wins over archived material.
    const ADR_DIRS: &[&str] = &[
        "docs/architecture/adr",
        "docs/architecture/constitution/v2/ADRs",
        "specs/ADR",
    ];
    let mut corpus_present = false;
    for dir in ADR_DIRS {
        let adr_dir = root.join(dir);
        let Ok(entries) = fs::read_dir(&adr_dir) else {
            continue;
        };
        corpus_present = true;
        let mut names: Vec<String> = entries
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .filter(|name| name.ends_with(".md"))
            .collect();
        names.sort();
        for name in names {
            if !name.contains(query) {
                continue;
            }
            let first_line = fs::read_to_string(adr_dir.join(&name))
                .ok()
                .and_then(|s| s.lines().next().map(str::to_string))
                .unwrap_or_default();
            return Ok(CliOutput::ok(
                "explain",
                true,
                serde_json::json!({
                    "id": query,
                    "source": format!("{dir}/{name}"),
                    "title": first_line,
                }),
            ));
        }
    }
    Err(CliDiagnostic {
        what: format!("no ADR or gate matched {query:?}"),
        why: if corpus_present {
            format!(
                "identifier not found in any ADR location: {}",
                ADR_DIRS.join(", ")
            )
        } else {
            format!(
                "no ADR directory exists in this repository ({} are absent)",
                ADR_DIRS.join(", ")
            )
        },
        file: None,
        evidence: "ERR_NOT_FOUND".into(),
        remedy: "pass an ADR number such as 0001 when an ADR corpus is present".into(),
        safe_remediation_list: vec!["eghil explain 0001".into()],
    })
}

/// `eghil release verify <install-manifest-json>` using `eghil-deployment` + `eghil-integrity`.
pub fn cmd_release_verify(
    root: &Path,
    install_manifest_path: &Path,
) -> Result<CliOutput<serde_json::Value>, CliDiagnostic> {
    let trust = TrustRoot::load_workspace_explicit(root).map_err(|e| CliDiagnostic {
        what: "trust root verification failed".into(),
        why: e.to_string(),
        file: Some("trust/release-signing.toml".into()),
        evidence: e.code.to_string(),
        remedy: "provision trust/release-signing.toml".into(),
        safe_remediation_list: vec![],
    })?;
    let raw = fs::read_to_string(install_manifest_path)
        .map_err(|e| io_diag(&install_manifest_path.display().to_string(), e))?;
    let manifest: eghil_deployment::install::InstallManifest =
        serde_json::from_str(&raw).map_err(|e| CliDiagnostic {
            what: "invalid install manifest".into(),
            why: e.to_string(),
            file: Some(install_manifest_path.display().to_string()),
            evidence: "ERR_INVALID_MANIFEST".into(),
            remedy: "provide a valid InstallManifest JSON".into(),
            safe_remediation_list: vec![],
        })?;
    verify_install_release(root, install_manifest_path, &manifest, Some(&trust)).map_err(|e| {
        CliDiagnostic {
            what: "release verification failed".into(),
            why: e.to_string(),
            file: Some(install_manifest_path.display().to_string()),
            evidence: "ERR_VERIFICATION_FAILED".into(),
            remedy: "ensure release artifacts, sidecar signatures and digests match".into(),
            safe_remediation_list: vec![],
        }
    })?;

    Ok(CliOutput::ok(
        "release verify",
        true,
        serde_json::json!({
            "verified": true,
            "trust_keys": trust.len(),
            "release_version": manifest.version,
        }),
    ))
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    format!("{:x}", h.finalize())
}

fn io_diag(file: &str, err: std::io::Error) -> CliDiagnostic {
    let evidence = if err.kind() == std::io::ErrorKind::NotFound {
        "ERR_NOT_FOUND".to_string()
    } else {
        err.kind().to_string()
    };
    CliDiagnostic {
        what: format!("I/O failure on {file}"),
        why: err.to_string(),
        file: Some(file.to_string()),
        evidence,
        remedy: "check file path and permissions".into(),
        safe_remediation_list: vec![],
    }
}

/// `eghil route:list`: every route declared by the module manifests and
/// `routes/*.toml` files under the application root.
pub fn cmd_route_list(app_dir: &Path) -> Result<CliOutput<serde_json::Value>, CliDiagnostic> {
    runtime::route_list(app_dir)
}

/// Read `[workspace.package]` (or a standalone package's `[package]`)
/// version, edition and rust-version from the nearest manifest that declares
/// them, walking up from `start`.
///
/// `about` used to hardcode `"version": "0.1.0"`, which was true when it was
/// written and would have stayed "true" forever. A version that cannot go stale
/// is one that is read from the manifest that defines it. Generated standalone
/// applications declare `[package]` with an empty `[workspace]`, so reading
/// only `[workspace.package]` reported no version for a freshly generated app.
pub fn workspace_metadata(start: &Path) -> WorkspaceMetadata {
    for root in start.ancestors() {
        let manifest = root.join("Cargo.toml");
        let Ok(raw) = fs::read_to_string(&manifest) else {
            continue;
        };
        let Ok(parsed) = raw.parse::<toml::Table>() else {
            continue;
        };
        let package = parsed
            .get("workspace")
            .and_then(|w| w.get("package"))
            .and_then(|p| p.as_table())
            .or_else(|| {
                parsed
                    .get("package")
                    .and_then(|p| p.as_table())
                    // Workspace member manifests inherit `version.workspace = true`
                    // as a table; skip them so the walk reaches the workspace root.
                    .filter(|p| p.get("version").and_then(toml::Value::as_str).is_some())
            });
        let Some(package) = package else {
            continue;
        };
        let string = |key: &str| {
            package
                .get(key)
                .and_then(toml::Value::as_str)
                .map(str::to_string)
        };
        return WorkspaceMetadata {
            manifest: manifest.display().to_string(),
            version: string("version"),
            edition: string("edition"),
            rust_version: string("rust-version"),
        };
    }
    WorkspaceMetadata {
        manifest: String::new(),
        version: None,
        edition: None,
        rust_version: None,
    }
}

/// The facts `about` reports, read from the workspace manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceMetadata {
    pub manifest: String,
    pub version: Option<String>,
    pub edition: Option<String>,
    pub rust_version: Option<String>,
}

/// `eghil about` (L-12 / P11.2): platform overview and the versions actually in
/// the manifest.
///
/// The `database_adapters`, `cache_driver` and friends are the framework's
/// declared driver surface — they are inventory, not a measurement of this
/// particular process — so the command reports the real version and marks the
/// capability catalogue honestly.
pub fn cmd_about(app_dir: &Path) -> Result<CliOutput<serde_json::Value>, CliDiagnostic> {
    let meta = workspace_metadata(app_dir);
    let Some(version) = meta.version.clone() else {
        return Err(CliDiagnostic {
            what: "workspace version unavailable".into(),
            why: format!(
                "no `[workspace.package]` or `[package]` version was found starting from {}",
                app_dir.display()
            ),
            file: Some(meta.manifest.clone()),
            evidence: "ERR_NO_WORKSPACE_MANIFEST".into(),
            remedy: "run `eghil about` inside the EGHIL workspace, or generate an app with \
                     `eghil new` and run it there"
                .into(),
            safe_remediation_list: vec!["eghil doctor".into()],
        });
    };
    let summary = runtime::about_config_summary(app_dir);
    Ok(CliOutput::ok(
        "about",
        false,
        serde_json::json!({
            "framework": "EGHIL",
            "version": version,
            "rust_edition": meta.edition.clone(),
            "rust_version": meta.rust_version.clone(),
            "manifest": meta.manifest.clone(),
            "runtime": summary,
        }),
    ))
}

/// `eghil config:show` (P11.2): the resolved platform configuration with
/// secrets masked, plus the application composition manifest when present.
pub fn cmd_config_show(app_dir: &Path) -> Result<CliOutput<serde_json::Value>, CliDiagnostic> {
    let acm_path = app_dir.join("application.toml");
    let application = if acm_path.exists() {
        let raw = fs::read_to_string(&acm_path).map_err(|e| io_diag("application.toml", e))?;
        let mut parsed =
            toml::from_str::<serde_json::Value>(&raw).unwrap_or(serde_json::json!({}));
        redact_json_secrets(&mut parsed);
        Some(parsed)
    } else {
        None
    };

    let cfg_path = runtime::config_path(app_dir);
    let config = match cfg_path.as_ref() {
        Some(path) => {
            let cfg = eghil_config::PlatformConfig::load(Some(path)).map_err(|e| CliDiagnostic {
                what: "configuration load failed".to_string(),
                why: e.to_string(),
                file: Some(path.display().to_string()),
                evidence: "ERR_CONFIG".into(),
                remedy: "fix the config file; unknown keys refuse the load".to_string(),
                safe_remediation_list: vec![],
            })?;
            Some(cfg.redacted_json())
        }
        None => None,
    };

    if application.is_none() && config.is_none() {
        return Err(CliDiagnostic {
            what: "no configuration found".into(),
            why: format!(
                "neither application.toml nor a config file exists under {}",
                app_dir.display()
            ),
            file: None,
            evidence: "ERR_NOT_FOUND".into(),
            remedy: "run `eghil new <name>` to create an application, or pass EGHIL_CONFIG".into(),
            safe_remediation_list: vec!["eghil new my-app".into()],
        });
    }

    Ok(CliOutput::ok(
        "config:show",
        false,
        serde_json::json!({
            "application": application,
            "config": config,
            "config_path": cfg_path.map(|p| p.display().to_string()),
        }),
    ))
}

/// `eghil release:inspect` (P15.1): structural inspection of an install manifest.
pub fn cmd_release_inspect(
    app_dir: &Path,
    manifest_file: &str,
) -> Result<CliOutput<serde_json::Value>, CliDiagnostic> {
    let manifest_path = app_dir.join(manifest_file);
    let raw = fs::read_to_string(&manifest_path).map_err(|e| CliDiagnostic {
        what: format!("cannot open release manifest {manifest_file:?}"),
        why: e.to_string(),
        file: Some(manifest_path.display().to_string()),
        evidence: "ERR_NOT_FOUND".into(),
        remedy: "pass the path to an existing install manifest JSON".into(),
        safe_remediation_list: vec!["eghil release:inspect release-manifest.json".into()],
    })?;

    let manifest: InstallManifest = serde_json::from_str(&raw).map_err(|e| CliDiagnostic {
        what: format!("{manifest_file:?} is not an install manifest"),
        why: e.to_string(),
        file: Some(manifest_path.display().to_string()),
        evidence: "ERR_INVALID_MANIFEST".into(),
        remedy: "provide a JSON document matching the install manifest schema".into(),
        safe_remediation_list: vec![],
    })?;

    manifest.validate().map_err(|e| CliDiagnostic {
        what: format!("{manifest_file:?} failed structural validation"),
        why: e.to_string(),
        file: Some(manifest_path.display().to_string()),
        evidence: "ERR_INVALID_MANIFEST".into(),
        remedy: "fix the manifest identity, channel, asset URLs or digests".into(),
        safe_remediation_list: vec![],
    })?;

    let trust_path = app_dir.join("trust/release-signing.toml");
    let trust_root_valid = match TrustRoot::load_workspace_explicit(app_dir) {
        Ok(trust) => Some(trust.len()),
        Err(_) => None,
    };

    let digest = sha256_hex(raw.as_bytes());
    Ok(CliOutput::ok(
        "release:inspect",
        false,
        serde_json::json!({
            "manifest": manifest_file,
            "application_name": manifest.tag,
            "version": manifest.version,
            "channel": manifest.channel,
            "assets": manifest.assets.len(),
            "external_budget": manifest.external_budget.as_ref().map(|b| serde_json::json!({
                "used": b.used,
                "budget": b.budget,
            })),
            "sbom_present": manifest.sbom.is_some(),
            "manifest_sha256": digest,
            "structural_validation": "PASSED",
            "trust_keys": trust_root_valid,
            "trust_root_path": trust_path.display().to_string(),
            "signatures_verified": 0,
            "signature_verification": if trust_root_valid.is_some() {
                "NOT_PERFORMED — use `eghil release verify <install-manifest.json>` for signature acceptance"
            } else {
                "NOT_PERFORMED — no trust root at trust/release-signing.toml"
            },
        }),
    ))
}

fn redact_json_secrets(val: &mut serde_json::Value) {
    match val {
        serde_json::Value::Object(map) => {
            for (k, v) in map.iter_mut() {
                let lower = k.to_lowercase();
                if lower.contains("secret")
                    || lower.contains("password")
                    || lower.contains("key")
                    || lower.contains("token")
                    || lower.contains("credential")
                {
                    *v = serde_json::Value::String("[REDACTED]".to_string());
                } else {
                    redact_json_secrets(v);
                }
            }
        }
        serde_json::Value::Array(arr) => {
            for item in arr.iter_mut() {
                redact_json_secrets(item);
            }
        }
        _ => {}
    }
}

/// `eghil migrate:status`: applied and pending migrations for the database
/// selected by `[database].driver` / `EGHIL_DATABASE_DRIVER`.
pub fn cmd_migrate_status(
    app_dir: &Path,
) -> Result<CliOutput<serde_json::Value>, CliDiagnostic> {
    runtime::migrate_status(app_dir)
}

/// `eghil migrate`: apply all pending singles and pairs to the selected database,
/// or plan the pending set without writing when `dry_run` is set.
pub fn cmd_migrate(
    app_dir: &Path,
    dry_run: bool,
) -> Result<CliOutput<serde_json::Value>, CliDiagnostic> {
    runtime::migrate(app_dir, dry_run)
}

/// `eghil migrate:rollback`: revert the last `steps` migration batches.
pub fn cmd_migrate_rollback(
    app_dir: &Path,
    steps: u32,
    dry_run: bool,
) -> Result<CliOutput<serde_json::Value>, CliDiagnostic> {
    runtime::migrate_rollback(app_dir, steps, dry_run)
}

/// `eghil agent:list`: module graph and workflow-profile operations.
pub fn cmd_agent_list(app_dir: &Path) -> Result<CliOutput<serde_json::Value>, CliDiagnostic> {
    runtime::agent_list(app_dir)
}

/// `eghil tool:list`: every operation in the compiled module graph.
pub fn cmd_tool_list(app_dir: &Path) -> Result<CliOutput<serde_json::Value>, CliDiagnostic> {
    runtime::tool_list(app_dir)
}

/// `eghil workflow:list`: durable workflow instances from the database.
pub fn cmd_workflow_list(app_dir: &Path) -> Result<CliOutput<serde_json::Value>, CliDiagnostic> {
    runtime::workflow_list(app_dir)
}

/// `eghil event:replay`: requeue dead-letter/retrying outbox events.
pub fn cmd_event_replay(
    app_dir: &Path,
    mode: &str,
    tenant_id: Option<&str>,
    dry_run: bool,
) -> Result<CliOutput<serde_json::Value>, CliDiagnostic> {
    runtime::event_replay(app_dir, mode, tenant_id, dry_run)
}

/// `eghil worker:drain`: release the jobs a worker holds under its claim.
pub fn cmd_worker_drain(
    app_dir: &Path,
    worker_id: &str,
    dry_run: bool,
) -> Result<CliOutput<serde_json::Value>, CliDiagnostic> {
    runtime::worker_drain(app_dir, worker_id, dry_run)
}

/// `eghil generation:list`: runtime activation heads from the database.
pub fn cmd_generation_list(app_dir: &Path) -> Result<CliOutput<serde_json::Value>, CliDiagnostic> {
    runtime::generation_list(app_dir)
}

/// `eghil rollout:status`: activation heads and serving nodes from the database.
pub fn cmd_rollout_status(app_dir: &Path) -> Result<CliOutput<serde_json::Value>, CliDiagnostic> {
    runtime::rollout_status(app_dir)
}

/// `eghil rollout:rollback`: validate the promotion checkpoint for an environment.
pub fn cmd_rollout_rollback(
    app_dir: &Path,
    environment_id: &str,
    dry_run: bool,
) -> Result<CliOutput<serde_json::Value>, CliDiagnostic> {
    runtime::rollout_rollback(app_dir, environment_id, dry_run)
}

/// `eghil infra:providers`: configured providers and the probed database capabilities.
pub fn cmd_infra_providers(app_dir: &Path) -> Result<CliOutput<serde_json::Value>, CliDiagnostic> {
    runtime::infra_providers(app_dir)
}

/// `eghil infra:inventory`: observed database resources and configured services.
pub fn cmd_infra_inventory(app_dir: &Path) -> Result<CliOutput<serde_json::Value>, CliDiagnostic> {
    runtime::infra_inventory(app_dir)
}

/// `eghil placement:explain`: why a workload lands on the configured engine.
pub fn cmd_placement_explain(
    app_dir: &Path,
    workload_name: &str,
) -> Result<CliOutput<serde_json::Value>, CliDiagnostic> {
    runtime::placement_explain(app_dir, workload_name)
}

/// `eghil edge:list`: registered serving nodes from the database.
pub fn cmd_edge_list(app_dir: &Path) -> Result<CliOutput<serde_json::Value>, CliDiagnostic> {
    runtime::edge_list(app_dir)
}

/// `eghil data:catalog`: base tables observed in the configured database.
pub fn cmd_data_catalog(app_dir: &Path) -> Result<CliOutput<serde_json::Value>, CliDiagnostic> {
    runtime::data_catalog(app_dir)
}

/// `eghil data:products`: views observed in the configured database.
pub fn cmd_data_products(app_dir: &Path) -> Result<CliOutput<serde_json::Value>, CliDiagnostic> {
    runtime::data_products(app_dir)
}

/// `eghil query:explain`: the database's own EXPLAIN plan for a table or SELECT.
pub fn cmd_query_explain(
    app_dir: &Path,
    query_name: &str,
) -> Result<CliOutput<serde_json::Value>, CliDiagnostic> {
    runtime::query_explain(app_dir, query_name)
}

/// `eghil lineage:trace`: audit and delta records referencing an artifact.
pub fn cmd_lineage_trace(
    app_dir: &Path,
    artifact_id: &str,
) -> Result<CliOutput<serde_json::Value>, CliDiagnostic> {
    runtime::lineage_trace(app_dir, artifact_id)
}

/// `eghil extension:list`: packages and WASM plugins indexed in packages.toml.
pub fn cmd_extension_list(app_dir: &Path) -> Result<CliOutput<serde_json::Value>, CliDiagnostic> {
    runtime::extension_list(app_dir)
}

/// `eghil extension:inspect`: the manifest of one indexed extension.
pub fn cmd_extension_inspect(
    app_dir: &Path,
    extension_id: &str,
) -> Result<CliOutput<serde_json::Value>, CliDiagnostic> {
    runtime::extension_inspect(app_dir, extension_id)
}

/// `eghil extension:permissions`: the capabilities an indexed extension declares.
pub fn cmd_extension_permissions(
    app_dir: &Path,
    extension_id: &str,
) -> Result<CliOutput<serde_json::Value>, CliDiagnostic> {
    runtime::extension_permissions(app_dir, extension_id)
}
