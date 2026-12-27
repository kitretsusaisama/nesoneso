use std::sync::Arc;

use eghil_framework::PolicyEngine;

use crate::compat_pool::ErpTenantPool;

#[derive(Clone)]
pub struct ErpState {
    pub pool: ErpTenantPool,
    pub policy: Arc<PolicyEngine>,
}

impl ErpState {
    pub fn new(pool: ErpTenantPool) -> Self {
        Self {
            pool,
            policy: Arc::new(PolicyEngine::new()),
        }
    }
}
