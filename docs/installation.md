# EGHIL installation

This guide covers installing the `eghil` binary from a release. For working
inside the source checkout, use `mitts` instead (see
[`getting-started.md`](getting-started.md)).

## Release installers

Both installers resolve a release `install-manifest.json`, verify its signature
and provenance, download the archive for the host target, verify its SHA-256,
and install the `eghil` binary into:

- Linux/macOS: `~/.eghil/bin`
- Windows: `%USERPROFILE%\.eghil\bin`

The installers do not require admin rights and do not silently ignore a
checksum or signature mismatch.

### Linux / macOS

```bash
curl -fsSLO https://raw.githubusercontent.com/kitretsusaisama/nesoneso/main/install/install.sh
bash install.sh --dry-run
bash install.sh
```

Options:

```bash
bash install.sh --version 0.1.0
bash install.sh --install-dir "$HOME/.local/bin"
bash install.sh --base-url https://github.com/OWNER/REPO/releases/latest/download
```

### Windows

```powershell
Invoke-WebRequest `
  https://raw.githubusercontent.com/kitretsusaisama/nesoneso/main/install/install.ps1 `
  -OutFile install.ps1
powershell -ExecutionPolicy Bypass -File .\install.ps1 -DryRun
powershell -ExecutionPolicy Bypass -File .\install.ps1
```

Options:

```powershell
powershell -ExecutionPolicy Bypass -File .\install.ps1 -Version 0.1.0
powershell -ExecutionPolicy Bypass -File .\install.ps1 -InstallDir "$HOME\bin"
powershell -ExecutionPolicy Bypass -File .\install.ps1 -BaseUrl "https://github.com/OWNER/REPO/releases/latest/download"
```

## Verify the installation

Open a new shell after the installer updates `PATH`, then run:

```bash
eghil --version
eghil doctor
```

## Release trust requirements

Production installs require:

- a signed `install-manifest.json`
- a signed in-toto/SLSA provenance statement binding the manifest, SBOM and archives
- archive SHA-256 equality with the manifest

`EGHIL_RELEASE_TRUST_DIR` can point at an out-of-band directory of `<key-id>.pem`
release-role keys. Disabling provenance with `EGHIL_REQUIRE_PROVENANCE=0` is
intended only for non-HTTPS staging and is refused for HTTPS origins.

Use `EGHIL_REPOSITORY=owner/repo` when installing from a fork or staging release.

## Publishing a release

The `EGHIL Release Publish` workflow (`.github/workflows/eghil-publish.yml`)
runs on tags matching `eghil/platform-v*` or manually via `workflow_dispatch`.
It builds the fused `eghil` binary for all seven supported targets, creates the
release archives, generates the CycloneDX SBOM and install manifest, signs the
provenance statement and manifest, and uploads them to the GitHub release. Tag
pushes (or a manual run with `publish_registry` enabled) also publish the fused
crate with `xtask publish`.

Configure these repository secrets before publishing:

- `EGHIL_RELEASE_SIGN_KEY` — base64-encoded PKCS#8 DER release signing key
- `EGHIL_RELEASE_KEY_ID` — matching trust-root key id
- `CARGO_REGISTRY_TOKEN` — crates.io token for the `eghil` crate

Bump the fused package version and create the matching tag before pushing.

## If no release is published yet

Until the GitHub release and registry publication are live, build the fused
distribution from a checkout:

```bash
mitts run -p xtask -- fuse
mitts build --manifest-path target/fuse/eghil/Cargo.toml --release
```

The resulting `eghil` binary is the same standalone distribution artifact the
installer ships. Run the clean-machine acceptance lane with:

```bash
mitts run -p xtask -- sdk-clean-machine
```
