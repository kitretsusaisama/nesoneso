//! Standalone (`--standalone`) scaffold acceptance.
//!
//! The installed/distribution CLI must be able to create a project outside any
//! repository checkout. The generated manifest must carry its own `[workspace]`
//! table and exactly one dependency on the `eghil` framework: either pinned to
//! the published version (`--standalone`) or linked to a fused/checkout package
//! (`--standalone --deps-root`).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use eghil_cli::{cmd_new_with, NewOptions};

static SEQ: AtomicUsize = AtomicUsize::new(0);

fn scratch(tag: &str) -> PathBuf {
    let base = std::env::temp_dir().join(format!(
        "eghil-cli-standalone-{tag}-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).expect("scratch dir");
    base
}

fn manifest_of(app: &Path) -> String {
    fs::read_to_string(app.join("Cargo.toml")).expect("generated Cargo.toml")
}

#[test]
fn standalone_is_version_pinned_and_pathless() {
    let base = scratch("version");
    let out = cmd_new_with(
        &base,
        "clinic-app",
        NewOptions {
            standalone: true,
            ..Default::default()
        },
    )
    .expect("standalone scaffold");
    let app = base.join("clinic-app");
    assert!(out.data.files_written.iter().any(|f| f == "Cargo.toml"));

    let manifest = manifest_of(&app);
    assert!(
        manifest.contains("[workspace]"),
        "standalone manifest must be its own workspace root:\n{manifest}"
    );
    assert!(
        manifest.contains(&format!(
            r#"eghil_framework = {{ package = "eghil", version = "={}" }}"#,
            env!("CARGO_PKG_VERSION")
        )),
        "standalone manifest must pin the framework version:\n{manifest}"
    );
    assert!(
        !manifest.contains("path ="),
        "standalone manifest must not leak a checkout path:\n{manifest}"
    );
    assert!(app.join("src/main.rs").is_file());
    assert!(app.join("tests/smoke.rs").is_file());

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn deps_root_links_the_fused_package_absolutely() {
    let base = scratch("fused");
    let fused = base.join("dist").join("eghil");
    fs::create_dir_all(&fused).unwrap();
    fs::write(
        fused.join("Cargo.toml"),
        "[package]\nname = \"eghil\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
         [package.metadata.eghil]\nfused = true\n",
    )
    .unwrap();

    cmd_new_with(
        &base,
        "fused-app",
        NewOptions {
            standalone: true,
            deps_root: Some(fused.to_str().expect("utf-8 path")),
            ..Default::default()
        },
    )
    .expect("deps-root scaffold");
    let manifest = manifest_of(&base.join("fused-app"));

    let canonical = fs::canonicalize(&fused).expect("canonical fused path");
    let raw = canonical.to_string_lossy();
    let unverbalized = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
    let expected = unverbalized.replace('\\', "/");
    assert!(
        manifest.contains(&format!(
            r#"eghil_framework = {{ package = "eghil", path = "{expected}" }}"#
        )),
        "deps-root must be an absolute TOML-safe path to the fused package:\n{manifest}"
    );
    assert!(manifest.contains("[workspace]"));
    assert!(
        !manifest.contains("../../../framework/eghil"),
        "deps-root must not fall back to a checkout-relative path:\n{manifest}"
    );

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn deps_root_accepts_a_repository_checkout_root() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("repository root");
    let base = scratch("checkout");
    cmd_new_with(
        &base,
        "checkout-app",
        NewOptions {
            standalone: true,
            deps_root: Some(repo.to_str().expect("utf-8 repo path")),
            ..Default::default()
        },
    )
    .expect("checkout root supplies framework/eghil");
    let manifest = manifest_of(&base.join("checkout-app"));
    let expected = fs::canonicalize(repo.join("framework").join("eghil")).unwrap();
    let raw = expected.to_string_lossy();
    let unverbalized = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
    let expected = unverbalized.replace('\\', "/");
    assert!(
        manifest.contains(&format!(
            r#"eghil_framework = {{ package = "eghil", path = "{expected}" }}"#
        )),
        "checkout deps-root must resolve to framework/eghil:\n{manifest}"
    );
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn deps_root_rejects_unrelated_packages_and_requires_standalone() {
    let base = scratch("invalid");
    let unrelated = base.join("not-eghil");
    fs::create_dir_all(&unrelated).unwrap();
    fs::write(
        unrelated.join("Cargo.toml"),
        "[package]\nname = \"unrelated\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();

    let err = cmd_new_with(
        &base,
        "bad-app",
        NewOptions {
            standalone: true,
            deps_root: Some(unrelated.to_str().unwrap()),
            ..Default::default()
        },
    )
    .expect_err("unrelated package must be refused");
    assert_eq!(err.evidence, "ERR_INVALID_DEPS_ROOT");

    let err = cmd_new_with(
        &base,
        "no-standalone",
        NewOptions {
            deps_root: Some(unrelated.to_str().unwrap()),
            ..Default::default()
        },
    )
    .expect_err("deps-root without standalone must be refused");
    assert_eq!(err.evidence, "ERR_DEPS_ROOT_REQUIRES_STANDALONE");

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn standalone_dry_run_writes_zero_bytes() {
    let base = scratch("dry");
    let out = cmd_new_with(
        &base,
        "planned-standalone",
        NewOptions {
            standalone: true,
            dry_run: true,
            ..Default::default()
        },
    )
    .expect("dry-run standalone scaffold");
    assert!(out.data.files_written.is_empty());
    assert!(
        out.data.files_planned.iter().any(|f| f == "Cargo.toml"),
        "dry run must still plan the manifest"
    );
    assert!(!base.join("planned-standalone").exists());
    let _ = fs::remove_dir_all(&base);
}
