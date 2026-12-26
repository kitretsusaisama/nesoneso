//! Compile-fail conformance suite (TST-07 / ARCH-002 / MNC-P1-6).
//!
//! NOT WIRED INTO CI YET. The fixture crate is excluded from the workspace,
//! `tests/*.rs` in `fail/` are placeholders (see their header comments), and
//! no `.stderr` snapshots are committed. It stays ignored until P2.2.1
//! (`Secret` without `Debug`) and P2/P9a (read-only guest type-state) land and
//! the real negative cases can be captured with `TRYBUILD=overwrite`.

#[test]
#[ignore = "not wired: placeholder cases pending P2.2.1 Secret redaction and P2/P9a read-only guest type-state; no .stderr snapshots"]
fn compile_fail_fixtures() {
    let t = trybuild::TestCases::new();
    t.compile_fail("tests/fail/secret_debug_leaks.rs");
    t.compile_fail("tests/fail/host_import_not_granted.rs");
    t.pass("tests/pass/modelstore_requires_tenant_arg.rs");
}

