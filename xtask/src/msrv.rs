//! MSRV / toolchain drift gate (`GOV-02` / L-01):
//! Ensures `Cargo.toml` `workspace.package.rust-version`, `rust-toolchain.toml`
//! `channel`, and any in-repo `.github/workflows/*.yml` toolchain pins agree.

use std::path::Path;
use std::process::ExitCode;

pub fn run(root: &Path) -> ExitCode {
    match check(root) {
        Ok(ver) => {
            println!("msrv-check: clean (MSRV == channel == {ver})");
            ExitCode::SUCCESS
        }
        Err(e) => {
            println!("msrv-check [!!]: {e}");
            ExitCode::FAILURE
        }
    }
}

pub fn check(root: &Path) -> Result<String, String> {
    let ws_rust_version = read_workspace_rust_version(root)?;
    let toolchain_channel = read_rust_toolchain_channel(root)?;
    let mut errs = Vec::new();

    if !channel_matches_msrv(&ws_rust_version, &toolchain_channel) {
        errs.push(format!(
            "MSRV drift: Cargo.toml rust-version '{ws_rust_version}' != rust-toolchain.toml channel '{toolchain_channel}'"
        ));
    }

    let wf_dir = root.join(".github").join("workflows");
    if wf_dir.is_dir() {
        let entries = std::fs::read_dir(&wf_dir)
            .map_err(|e| format!("cannot read {}: {e}", wf_dir.display()))?;
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) == Some("yml") {
                if let Some(pin) = extract_toolchain_pin(&p)? {
                    if !channel_matches_msrv(&ws_rust_version, &pin) {
                        errs.push(format!(
                            "{}: toolchain pin '{pin}' != '{ws_rust_version}'",
                            p.display()
                        ));
                    }
                }
            }
        }
    }

    if errs.is_empty() {
        Ok(ws_rust_version)
    } else {
        Err(errs.join("\n"))
    }
}

fn channel_matches_msrv(msrv: &str, channel: &str) -> bool {
    let norm_channel = channel.strip_suffix(".0").unwrap_or(channel);
    let norm_msrv = msrv.strip_suffix(".0").unwrap_or(msrv);
    norm_channel == norm_msrv
}

fn read_workspace_rust_version(root: &Path) -> Result<String, String> {
    let raw = std::fs::read_to_string(root.join("Cargo.toml"))
        .map_err(|e| format!("cannot read Cargo.toml: {e}"))?;
    let val: toml::Value = raw.parse().map_err(|e| format!("Cargo.toml parse: {e}"))?;
    val.get("workspace")
        .and_then(|w| w.get("package"))
        .and_then(|p| p.get("rust-version"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| "Cargo.toml missing workspace.package.rust-version".to_string())
}

fn read_rust_toolchain_channel(root: &Path) -> Result<String, String> {
    let raw = std::fs::read_to_string(root.join("rust-toolchain.toml"))
        .map_err(|e| format!("cannot read rust-toolchain.toml: {e}"))?;
    let val: toml::Value = raw
        .parse()
        .map_err(|e| format!("rust-toolchain.toml parse: {e}"))?;
    val.get("toolchain")
        .and_then(|t| t.get("channel"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| "rust-toolchain.toml missing toolchain.channel".to_string())
}

fn extract_toolchain_pin(wf: &Path) -> Result<Option<String>, String> {
    let raw =
        std::fs::read_to_string(wf).map_err(|e| format!("cannot read {}: {e}", wf.display()))?;
    for line in raw.lines() {
        if let Some(pin) = toolchain_pin_in_line(line) {
            return Ok(Some(pin));
        }
    }
    Ok(None)
}

/// Extract a numeric toolchain pin from one workflow line. Covers the shapes
/// the workflows actually use: a `toolchain:` key, `dtolnay/rust-toolchain@<ver>`,
/// `rustup toolchain install <ver>`, and `RUSTUP_TOOLCHAIN: <ver>` / `= <ver>`.
fn toolchain_pin_in_line(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if let Some(rest) = trimmed.strip_prefix("toolchain:") {
        if let Some(pin) = numeric_pin(rest) {
            return Some(pin);
        }
    }
    if let Some((_, rest)) = trimmed.split_once("dtolnay/rust-toolchain@") {
        if let Some(pin) = rest.split_whitespace().next().and_then(numeric_pin) {
            return Some(pin);
        }
    }
    if let Some(pos) = trimmed.find("rustup toolchain install") {
        let rest = &trimmed[pos + "rustup toolchain install".len()..];
        if let Some(pin) = rest.split_whitespace().find_map(numeric_pin) {
            return Some(pin);
        }
    }
    if let Some(pos) = trimmed.find("RUSTUP_TOOLCHAIN") {
        let rest = trimmed[pos + "RUSTUP_TOOLCHAIN".len()..].trim_start();
        if let Some(rest) = rest.strip_prefix(':').or_else(|| rest.strip_prefix('=')) {
            if let Some(pin) = numeric_pin(rest) {
                return Some(pin);
            }
        }
    }
    None
}

fn numeric_pin(raw: &str) -> Option<String> {
    let token = raw.split_whitespace().next()?;
    let token = token.trim_matches(|c| matches!(c, '"' | '\'' | ',' | ';'));
    if token.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        Some(token.to_string())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matching_msrv_passes() {
        let dir = std::env::temp_dir().join(format!("eghil_msrv_ok_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("Cargo.toml"),
            "[workspace.package]\nrust-version = \"1.92\"\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("rust-toolchain.toml"),
            "[toolchain]\nchannel = \"1.92.0\"\n",
        )
        .unwrap();
        assert_eq!(check(&dir).unwrap(), "1.92");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mismatched_msrv_fails() {
        let dir = std::env::temp_dir().join(format!("eghil_msrv_bad_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("Cargo.toml"),
            "[workspace.package]\nrust-version = \"1.89\"\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("rust-toolchain.toml"),
            "[toolchain]\nchannel = \"1.92.0\"\n",
        )
        .unwrap();
        let err = check(&dir).unwrap_err();
        assert!(err.contains("MSRV drift"), "unexpected err: {err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn pin_of(tag: &str, workflow: &str) -> Option<String> {
        let dir = std::env::temp_dir().join(format!(
            "eghil_msrv_pin_{tag}_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("workflow.yml");
        std::fs::write(&path, workflow).unwrap();
        let pin = extract_toolchain_pin(&path).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        pin
    }

    #[test]
    fn extract_toolchain_pin_reads_every_workflow_pin_shape() {
        assert_eq!(
            pin_of("key", "with:\n  toolchain: \"1.92.0\"\n"),
            Some("1.92.0".to_string())
        );
        assert_eq!(
            pin_of("dtolnay", "      - uses: dtolnay/rust-toolchain@1.92.0\n"),
            Some("1.92.0".to_string())
        );
        assert_eq!(
            pin_of(
                "rustup",
                "          rustup toolchain install 1.92.0 --profile minimal --component clippy\n"
            ),
            Some("1.92.0".to_string())
        );
        assert_eq!(
            pin_of("env_yaml", "    env:\n      RUSTUP_TOOLCHAIN: 1.92.0\n"),
            Some("1.92.0".to_string())
        );
        assert_eq!(
            pin_of("env_assign", "export RUSTUP_TOOLCHAIN=1.92.0\n"),
            Some("1.92.0".to_string())
        );
        assert_eq!(
            pin_of("non_numeric", "      - uses: dtolnay/rust-toolchain@stable\n"),
            None
        );
    }

    #[test]
    fn a_mismatched_workflow_pin_fails_the_msrv_check() {
        let dir = std::env::temp_dir().join(format!(
            "eghil_msrv_workflow_bad_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".github/workflows")).unwrap();
        std::fs::write(
            dir.join("Cargo.toml"),
            "[workspace.package]\nrust-version = \"1.92\"\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("rust-toolchain.toml"),
            "[toolchain]\nchannel = \"1.92.0\"\n",
        )
        .unwrap();
        std::fs::write(
            dir.join(".github/workflows/ci.yml"),
            "jobs:\n  build:\n    steps:\n      - uses: dtolnay/rust-toolchain@1.89.0\n",
        )
        .unwrap();
        let err = check(&dir).unwrap_err();
        assert!(err.contains("1.89.0"), "unexpected err: {err}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
