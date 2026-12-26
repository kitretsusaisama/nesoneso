//! Tests for Extension Upgrade, Canary Rollout, and Rollback Safety (P18.12).

use control::extension::{ExtensionUpgradeCoordinator, UpgradePhase};
use kernel::extension::{ExtensionId, ExtensionVersion};

#[test]
fn test_staged_canary_rollout_and_safe_rollback() {
    let ext_id = ExtensionId::new("eghil.billing.core").unwrap();
    let v1 = ExtensionVersion::new(1, 0, 0);
    let v2 = ExtensionVersion::new(1, 1, 0);

    let mut plan = ExtensionUpgradeCoordinator::plan_upgrade(ext_id, v1, v2).unwrap();
    assert_eq!(plan.phase, UpgradePhase::Canary10Percent);
    assert!(!plan.health_checks_passed);

    // Advancement must fail until health checks pass
    assert!(ExtensionUpgradeCoordinator::advance_rollout(&mut plan).is_err());

    // Advance 10% -> 50% after health checks pass
    plan.health_checks_passed = true;
    assert!(ExtensionUpgradeCoordinator::advance_rollout(&mut plan).is_ok());
    assert_eq!(plan.phase, UpgradePhase::Canary50Percent);

    // Advance 50% -> FullPromotion
    assert!(ExtensionUpgradeCoordinator::advance_rollout(&mut plan).is_ok());
    assert_eq!(plan.phase, UpgradePhase::FullPromotion);

    // Advancing an already fully promoted plan is rejected
    assert!(ExtensionUpgradeCoordinator::advance_rollout(&mut plan).is_err());

    // Major version bumps require explicit migration validation
    assert!(ExtensionUpgradeCoordinator::plan_upgrade(
        ExtensionId::new("eghil.billing.major").unwrap(),
        v1,
        ExtensionVersion::new(2, 0, 0),
    )
    .is_err());

    // Rollback test: If health checks fail during a canary, safe rollback takes effect
    let mut canary_plan = ExtensionUpgradeCoordinator::plan_upgrade(
        ExtensionId::new("eghil.failing.addon").unwrap(),
        v1,
        v2,
    )
    .unwrap();
    canary_plan.health_checks_passed = false;

    // Advancement must fail when health checks are failing
    assert!(ExtensionUpgradeCoordinator::advance_rollout(&mut canary_plan).is_err());

    // Rollback sets state to RolledBack cleanly
    assert!(ExtensionUpgradeCoordinator::rollback(&mut canary_plan).is_ok());
    assert_eq!(canary_plan.phase, UpgradePhase::RolledBack);
}
