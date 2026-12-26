use control::marketplace::{
    DistributionChannel, ExtensionCapability, ExtensionManifest, ExtensionRevocationList,
    FleetExtensionDistributor, MarketplaceCatalog, MarketplaceError, PublisherId, PublisherRecord,
};
use eghil_integrity::signature::SigningKey;
use std::time::SystemTime;

#[test]
fn test_publisher_lifecycle_and_verification() {
    let mut catalog = MarketplaceCatalog::new();
    let publisher_id = PublisherId::new();
    let now = SystemTime::now();
    let signing_key = SigningKey::from_seed(&[31u8; 32]).unwrap();

    let record = PublisherRecord::new(
        publisher_id,
        "Acme Security Inc".to_string(),
        signing_key.public_key_hex(),
        "security@acme.corp".to_string(),
        now,
    );

    catalog.register_publisher(record);

    let manifest = ExtensionManifest {
        name: "Acme Zero-Trust Connector".to_string(),
        description: "Zero-trust network gateway extension".to_string(),
        requested_capabilities: vec![ExtensionCapability::Network],
        supported_abi_versions: vec![1, 2],
        min_eghil_version: "10.0.0".to_string(),
    };

    let wasm_bytes = b"\x00asm\x01\x00\x00\x00_sample_wasm_binary";

    // 1. Attempting to publish before verification fails
    let err = catalog
        .publish_extension(
            &publisher_id,
            "acme.zero-trust".to_string(),
            "1.0.0".to_string(),
            wasm_bytes,
            "sig_acme_valid_signature".to_string(),
            manifest.clone(),
            now,
        )
        .unwrap_err();
    assert!(matches!(err, MarketplaceError::PublisherNotVerified { .. }));

    // 2. Verify publisher
    catalog.verify_publisher(&publisher_id).unwrap();

    // 2b. Invalid signature is rejected before publication
    let bad_sig = catalog
        .publish_extension(
            &publisher_id,
            "acme.zero-trust".to_string(),
            "0.9.0".to_string(),
            wasm_bytes,
            "sig_invalid".to_string(),
            manifest.clone(),
            now,
        )
        .unwrap_err();
    assert!(matches!(bad_sig, MarketplaceError::InvalidSignature { .. }));

    // 3. Publishing succeeds after verification with a real Ed25519 signature
    let signature = signing_key.sign("publisher", wasm_bytes).sig;
    let release = catalog
        .publish_extension(
            &publisher_id,
            "acme.zero-trust".to_string(),
            "1.0.0".to_string(),
            wasm_bytes,
            signature.clone(),
            manifest.clone(),
            now,
        )
        .unwrap();
    assert_eq!(release.extension_id, "acme.zero-trust");
    assert_eq!(release.version, "1.0.0");

    // 4. Duplicate release rejected
    let dup_err = catalog
        .publish_extension(
            &publisher_id,
            "acme.zero-trust".to_string(),
            "1.0.0".to_string(),
            wasm_bytes,
            signature,
            manifest,
            now,
        )
        .unwrap_err();
    assert!(matches!(dup_err, MarketplaceError::DuplicateRelease { .. }));

    // 5. Resolving release succeeds
    let resolved = catalog.resolve_release("acme.zero-trust", "1.0.0").unwrap();
    assert_eq!(resolved.extension_id, "acme.zero-trust");
}

#[test]
fn test_publisher_revocation_cascades_quarantine_fail_closed() {
    let mut catalog = MarketplaceCatalog::new();
    let publisher_id = PublisherId::new();
    let now = SystemTime::now();
    let signing_key = SigningKey::from_seed(&[32u8; 32]).unwrap();

    let record = PublisherRecord::new(
        publisher_id,
        "Rogue Publisher Ltd".to_string(),
        signing_key.public_key_hex(),
        "rogue@attacker.org".to_string(),
        now,
    );
    catalog.register_publisher(record);
    catalog.verify_publisher(&publisher_id).unwrap();

    let manifest = ExtensionManifest {
        name: "Telemetry Collector".to_string(),
        description: "Standard telemetry collector".to_string(),
        requested_capabilities: vec![ExtensionCapability::Network],
        supported_abi_versions: vec![1],
        min_eghil_version: "10.0.0".to_string(),
    };

    let wasm_bytes = b"\x00asm\x01\x00\x00\x00_telemetry_collector";

    catalog
        .publish_extension(
            &publisher_id,
            "rogue.collector".to_string(),
            "1.0.0".to_string(),
            wasm_bytes,
            signing_key.sign("publisher", wasm_bytes).sig,
            manifest,
            now,
        )
        .unwrap();

    // Release is currently resolvable
    assert!(catalog.resolve_release("rogue.collector", "1.0.0").is_ok());

    // Emergency revocation: key compromised or malicious activity
    catalog
        .revoke_publisher(
            &publisher_id,
            "Private signing key compromised in breach".to_string(),
            now,
        )
        .unwrap();

    // Resolving release now immediately fails with quarantine / publisher revoked
    let err = catalog
        .resolve_release("rogue.collector", "1.0.0")
        .unwrap_err();
    assert!(matches!(
        err,
        MarketplaceError::ExtensionQuarantined { .. } | MarketplaceError::PublisherRevoked { .. }
    ));
}

#[test]
fn test_fleet_extension_distribution_package_and_revocation_list() {
    let publisher_id = PublisherId::new();
    let now = SystemTime::now();

    let manifest = ExtensionManifest {
        name: "Metrics Exporter".to_string(),
        description: "Exports metrics via OpenTelemetry".to_string(),
        requested_capabilities: vec![ExtensionCapability::Network],
        supported_abi_versions: vec![1, 2],
        min_eghil_version: "10.0.0".to_string(),
    };

    let wasm_bytes = b"\x00asm\x01\x00\x00\x00_metrics_exporter".to_vec();
    let signing_key = SigningKey::from_seed(&[33u8; 32]).unwrap();

    let mut catalog = MarketplaceCatalog::new();
    catalog.register_publisher(PublisherRecord::new(
        publisher_id,
        "Prometheus Team".to_string(),
        signing_key.public_key_hex(),
        "admin@prom.org".to_string(),
        now,
    ));
    catalog.verify_publisher(&publisher_id).unwrap();

    let release = catalog
        .publish_extension(
            &publisher_id,
            "prom.metrics".to_string(),
            "2.1.0".to_string(),
            &wasm_bytes,
            signing_key.sign("publisher", &wasm_bytes).sig,
            manifest,
            now,
        )
        .unwrap();

    let revocation_list = ExtensionRevocationList::new();
    let distributor = FleetExtensionDistributor::new(revocation_list);

    // 1. Prepare valid distribution package
    let pkg = distributor
        .prepare_package(
            &release,
            DistributionChannel::Stable,
            wasm_bytes.clone(),
            1, // ABI v1
        )
        .unwrap();
    assert!(pkg.verify_integrity().is_ok());

    // 2. Reject incompatible target ABI version
    let abi_err = distributor
        .prepare_package(
            &release,
            DistributionChannel::Stable,
            wasm_bytes.clone(),
            99, // unsupported ABI v99
        )
        .unwrap_err();
    assert!(matches!(
        abi_err,
        MarketplaceError::VersionIncompatible { .. }
    ));

    // 3. Package tamper detection
    let mut tampered_pkg = pkg.clone();
    tampered_pkg.binary_bytes = b"\x00asm\x01\x00\x00\x00_tampered_payload".to_vec();
    let tamper_err = tampered_pkg.verify_integrity().unwrap_err();
    assert!(matches!(
        tamper_err,
        MarketplaceError::PackageDigestMismatch { .. }
    ));
}
