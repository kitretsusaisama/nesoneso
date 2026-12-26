//! Metering engine for resource tracking and fail-closed budget enforcement (P10.15).

use crate::metering::budget::{BudgetStatus, TenantBudget};
use crate::metering::error::MeteringError;
use crate::metering::resource::{MeteredResource, MeteringRecord};
use kernel::identity::TenantId;
use std::collections::HashMap;
use std::time::SystemTime;

/// In-memory metering engine tracking tenant resource consumption and enforce budgets.
#[derive(Default)]
pub struct MeteringEngine {
    records: Vec<MeteringRecord>,
    budgets: HashMap<TenantId, TenantBudget>,
}

impl MeteringEngine {
    pub fn new() -> Self {
        Self {
            records: Vec::new(),
            budgets: HashMap::new(),
        }
    }

    /// Sets or updates the budget definition for a tenant.
    pub fn set_tenant_budget(&mut self, budget: TenantBudget) {
        self.budgets.insert(budget.tenant_id, budget);
    }

    /// Records resource consumption and validates budget headroom.
    ///
    /// Prospective spend is validated with checked arithmetic *before* the
    /// record is persisted, so a rejected usage never inflates tenant spend.
    pub fn record_usage(
        &mut self,
        tenant_id: TenantId,
        resource: MeteredResource,
        now: SystemTime,
    ) -> Result<BudgetStatus, MeteringError> {
        let record = MeteringRecord::new(tenant_id, resource, now);
        let current_spend = self.try_tenant_spend_micros(&tenant_id)?;
        let prospective_spend = current_spend
            .checked_add(record.cost_micros)
            .ok_or_else(|| MeteringError::UsageOverflow {
                tenant_id: tenant_id.to_string(),
            })?;
        let status = self.budget_status_for(&tenant_id, prospective_spend)?;
        self.records.push(record);
        Ok(status)
    }

    /// Calculates total spend in micro-dollars for a tenant across all records.
    pub fn calculate_tenant_spend_micros(&self, tenant_id: &TenantId) -> u64 {
        self.records
            .iter()
            .filter(|r| &r.tenant_id == tenant_id)
            .fold(0u64, |total, r| total.saturating_add(r.cost_micros))
    }

    fn try_tenant_spend_micros(&self, tenant_id: &TenantId) -> Result<u64, MeteringError> {
        let mut total = 0u64;
        for record in self.records.iter().filter(|r| &r.tenant_id == tenant_id) {
            total = total.checked_add(record.cost_micros).ok_or_else(|| {
                MeteringError::UsageOverflow {
                    tenant_id: tenant_id.to_string(),
                }
            })?;
        }
        Ok(total)
    }

    /// Asserts that the tenant has not breached their hard budget cap.
    pub fn assert_budget_headroom(
        &self,
        tenant_id: &TenantId,
    ) -> Result<BudgetStatus, MeteringError> {
        let usage_micros = self.try_tenant_spend_micros(tenant_id)?;
        self.budget_status_for(tenant_id, usage_micros)
    }

    fn budget_status_for(
        &self,
        tenant_id: &TenantId,
        usage_micros: u64,
    ) -> Result<BudgetStatus, MeteringError> {
        if let Some(budget) = self.budgets.get(tenant_id) {
            let status = budget.evaluate(usage_micros);
            if let BudgetStatus::HardCapExceeded { cap_micros, .. } = status {
                return Err(MeteringError::HardBudgetCapExceeded {
                    tenant_id: tenant_id.to_string(),
                    usage_micros,
                    cap_micros,
                });
            }
            Ok(status)
        } else {
            // Unbounded budget
            Ok(BudgetStatus::WithinBudget {
                usage_micros,
                budget_micros: u64::MAX,
                percentage: 0.0,
            })
        }
    }
}
