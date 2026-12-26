//! Fleet-wide desired state reconciliation, staged canary progression, and automated rollback (P15.3).

use super::node_registry::NodeRegistry;
use crate::rollout::{CanaryEvaluator, CanaryMetrics, CanaryThresholds};
use kernel::identity::GenerationId;
use serde::{Deserialize, Serialize};

/// Target desired generation state for a fleet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesiredFleetState {
    pub target_generation: GenerationId,
    pub target_sequence: u64,
    pub baseline_generation: GenerationId,
    pub canary_percentage: u8,
}

/// The observable execution status of a fleet rollout cycle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FleetRolloutStatus {
    /// Fleet is fully converged to the target generation.
    Converged {
        generation: GenerationId,
        node_count: usize,
    },
    /// Canary stage is active and healthy.
    CanaryActive {
        canary_nodes: usize,
        total_nodes: usize,
    },
    /// Staged promotion is progressing across the fleet.
    RolloutProgress {
        percentage: u8,
        converged_nodes: usize,
        total_nodes: usize,
    },
    /// Canary failed metrics evaluation; all nodes were safely rolled back to baseline.
    AbortedRollback {
        reason: String,
        rollback_generation: GenerationId,
    },
    /// Promotion rejected because target sequence does not exceed current sequence.
    RejectedStaleSequence { desired_seq: u64, current_seq: u64 },
}

/// Reconciler that drives observed node states toward the desired fleet generation.
pub struct FleetReconciler;

impl FleetReconciler {
    /// Executes a reconciliation step for the fleet given current observed nodes and telemetry.
    pub fn reconcile_step(
        registry: &mut NodeRegistry,
        desired: &DesiredFleetState,
        current_active_sequence: u64,
        metrics: Option<&CanaryMetrics>,
        thresholds: &CanaryThresholds,
    ) -> FleetRolloutStatus {
        // Monotonic fencing check
        if desired.target_sequence <= current_active_sequence {
            return FleetRolloutStatus::RejectedStaleSequence {
                desired_seq: desired.target_sequence,
                current_seq: current_active_sequence,
            };
        }

        let healthy_nodes = registry.healthy_nodes();
        let total_healthy = healthy_nodes.len();

        if total_healthy == 0 {
            return FleetRolloutStatus::RolloutProgress {
                percentage: 0,
                converged_nodes: 0,
                total_nodes: 0,
            };
        }

        // Count how many healthy nodes are already on target generation
        let converged_count = healthy_nodes
            .iter()
            .filter(|n| n.active_generation == desired.target_generation)
            .count();
        let healthy_ids: Vec<String> = healthy_nodes.iter().map(|n| n.node_id.clone()).collect();
        let pending_healthy_ids: Vec<String> = healthy_nodes
            .iter()
            .filter(|n| n.active_generation != desired.target_generation)
            .map(|n| n.node_id.clone())
            .collect();
        drop(healthy_nodes);

        // If canary nodes are currently deployed, telemetry must be present and
        // healthy before the rollout can converge or expand.
        if converged_count > 0 {
            let Some(m) = metrics else {
                return FleetRolloutStatus::CanaryActive {
                    canary_nodes: converged_count,
                    total_nodes: total_healthy,
                };
            };
            if !CanaryEvaluator::is_healthy(m, thresholds) {
                let node_ids = registry.all_node_ids();
                let rollback_count = node_ids.len();
                for node_id in node_ids {
                    registry.update_generation(&node_id, desired.baseline_generation);
                }
                return FleetRolloutStatus::AbortedRollback {
                    reason: format!(
                        "Canary metrics breached thresholds (error_rate={:.4}, p99={}ms) across {} nodes",
                        m.error_rate(),
                        m.p99_latency_ms,
                        rollback_count
                    ),
                    rollback_generation: desired.baseline_generation,
                };
            }

            if converged_count == total_healthy {
                return FleetRolloutStatus::Converged {
                    generation: desired.target_generation,
                    node_count: total_healthy,
                };
            }

            // Advance remaining healthy nodes to target generation only after
            // healthy canary telemetry has been observed.
            for id in &pending_healthy_ids {
                registry.update_generation(id, desired.target_generation);
            }

            return FleetRolloutStatus::Converged {
                generation: desired.target_generation,
                node_count: total_healthy,
            };
        }

        // Initial canary batch (e.g. at least 1 node or canary_percentage).
        // Wait for telemetry on the next cycle instead of declaring convergence
        // immediately.
        let canary_count = ((total_healthy as f64 * (desired.canary_percentage as f64 / 100.0))
            .ceil() as usize)
            .max(1)
            .min(total_healthy);

        let node_ids_to_update: Vec<String> = healthy_ids
            .into_iter()
            .take(canary_count)
            .collect();

        for id in &node_ids_to_update {
            registry.update_generation(id, desired.target_generation);
        }

        FleetRolloutStatus::CanaryActive {
            canary_nodes: canary_count,
            total_nodes: total_healthy,
        }
    }
}
