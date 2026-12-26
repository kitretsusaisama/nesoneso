//! Multi-provider infrastructure economics, cost attribution, and budget governance (P16.12).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

/// Record of infrastructure compute, storage, and networking consumption.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InfrastructureCostRecord {
    pub tenant_id: String,
    pub provider_id: String,
    pub resource_id: String,
    pub cpu_core_hours: f64,
    pub memory_gb_hours: f64,
    pub cost_micros: u64,
}

/// Engine managing multi-cloud cost allocation, quota limits, and budget assertions.
#[derive(Debug, Default, Clone)]
pub struct InfrastructureCostEngine {
    records: Arc<RwLock<Vec<InfrastructureCostRecord>>>,
    hard_caps: Arc<RwLock<HashMap<String, u64>>>,
}

impl InfrastructureCostEngine {
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets a hard infrastructure spending cap in micro-dollars for a tenant.
    pub fn set_tenant_budget_cap(&self, tenant_id: impl Into<String>, cap_micros: u64) {
        let mut map = self.hard_caps.write().unwrap();
        map.insert(tenant_id.into(), cap_micros);
    }

    /// Records resource consumption and asserts budget headroom.
    ///
    /// Prospective spend is checked for arithmetic overflow and budget cap
    /// *before* the record is stored; rejected usage is rolled back (never
    /// persisted) so it cannot poison later calculations.
    pub fn record_usage(&self, record: InfrastructureCostRecord) -> Result<u64, String> {
        let tenant = record.tenant_id.clone();
        let mut list = self.records.write().unwrap();
        let mut current_spend = 0u64;
        for existing in list.iter().filter(|r| r.tenant_id == tenant) {
            current_spend = current_spend
                .checked_add(existing.cost_micros)
                .ok_or_else(|| format!("Tenant '{}' infrastructure spend overflow", tenant))?;
        }
        let total_spend = current_spend
            .checked_add(record.cost_micros)
            .ok_or_else(|| format!("Tenant '{}' infrastructure spend overflow", tenant))?;

        // Check hard cap
        let caps = self.hard_caps.read().unwrap();
        if let Some(&cap) = caps.get(&tenant) {
            if total_spend > cap {
                return Err(format!(
                    "Tenant '{}' breached infrastructure budget hard cap: spent {} micros > cap {} micros",
                    tenant, total_spend, cap
                ));
            }
        }
        list.push(record);

        Ok(total_spend)
    }

    /// Calculates total spend across all providers for a tenant.
    pub fn calculate_tenant_spend_micros(&self, tenant_id: &str) -> u64 {
        let list = self.records.read().unwrap();
        list.iter()
            .filter(|r| r.tenant_id == tenant_id)
            .fold(0u64, |total, r| total.saturating_add(r.cost_micros))
    }

    /// Calculates total spend for a specific infrastructure provider.
    pub fn calculate_provider_spend_micros(&self, provider_id: &str) -> u64 {
        let list = self.records.read().unwrap();
        list.iter()
            .filter(|r| r.provider_id == provider_id)
            .fold(0u64, |total, r| total.saturating_add(r.cost_micros))
    }
}
