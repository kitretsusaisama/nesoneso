// Compile-fail fixture PLACEHOLDER — not currently executed (suite is #[ignore]d).
// This is a bare `compile_error!`, not a real host-import/read-only-grant
// violation; replace it with an actual write-capability call once the P2/P9a
// read-only guest type-state exists.
fn main() {
    compile_error!("host_import_not_granted: awaiting P2/P9a read-only guest type-state");
}

