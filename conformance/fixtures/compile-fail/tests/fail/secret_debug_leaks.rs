// Compile-fail fixture PLACEHOLDER — not currently executed (suite is #[ignore]d).
// `eghil::Secret` does not exist on the facade yet (P2.2.1 lands Secret with no
// Debug impl and a gated expose), so this fails for the wrong reason (unresolved
// import). Replace with the real assertion once P2.2.1 lands.
use eghil::Secret;

fn main() {
    let s = Secret::from(vec![1u8, 2, 3]);
    println!("{:?}", s);
}

