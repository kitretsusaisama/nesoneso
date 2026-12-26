//! WebAssembly isolation sandbox enforcing resource and capability boundaries.

use super::engine::WasmEngine;
use kernel::error::AppError;
use kernel::identity::TenantId;
use std::collections::HashSet;
use std::sync::Arc;
use wasmtime::{Module, Store, StoreLimits, StoreLimitsBuilder};

/// Sandboxed guest context held inside each wasm execution store.
#[derive(Debug, Clone)]
pub struct WasmGuestContext {
    pub tenant_id: TenantId,
    pub allowed_capabilities: HashSet<String>,
    /// Store-level resource limiter installed by [`WasmSandbox::create_store`].
    limits: StoreLimits,
}

impl WasmGuestContext {
    pub fn new(tenant_id: TenantId) -> Self {
        Self {
            tenant_id,
            allowed_capabilities: HashSet::new(),
            limits: StoreLimits::default(),
        }
    }

    pub fn with_capability(mut self, capability: impl Into<String>) -> Self {
        self.allowed_capabilities.insert(capability.into());
        self
    }

    pub fn check_capability(&self, capability: &str) -> Result<(), AppError> {
        if self.allowed_capabilities.contains(capability) {
            Ok(())
        } else {
            Err(AppError::unauthorized(format!(
                "Guest component denied capability '{}' under default-zero capability policy",
                capability
            )))
        }
    }
}

/// Sandboxed execution context for WebAssembly components.
pub struct WasmSandbox {
    engine: Arc<WasmEngine>,
}

impl WasmSandbox {
    pub fn new(engine: Arc<WasmEngine>) -> Self {
        Self { engine }
    }

    pub fn engine(&self) -> &Arc<WasmEngine> {
        &self.engine
    }

    /// Validates and compiles WebAssembly module bytes or WAT source.
    pub fn compile_module(&self, bytes: &[u8]) -> Result<Module, AppError> {
        Module::new(self.engine.inner(), bytes)
            .map_err(|e| AppError::validation(format!("Invalid WebAssembly binary: {e}")))
    }

    /// Creates an isolated wasm store provisioned with StoreLimits, fuel
    /// metering, wall-clock epochs, and tenant boundaries.
    ///
    /// `initial_fuel` is capped at the engine's configured `max_fuel`, so a
    /// caller cannot grant a guest more execution budget than the engine allows.
    pub fn create_store(
        &self,
        mut context: WasmGuestContext,
        initial_fuel: u64,
    ) -> Result<Store<WasmGuestContext>, AppError> {
        let limits = *self.engine.limits();
        let effective_fuel = initial_fuel.min(limits.max_fuel);

        context.limits = StoreLimitsBuilder::new()
            .memory_size(limits.max_memory_bytes)
            .table_elements(limits.max_table_elements as usize)
            .instances(limits.max_instances)
            .tables(limits.max_tables)
            .memories(limits.max_memories)
            .build();

        let mut store = Store::new(self.engine.inner(), context);
        store.limiter(|state| &mut state.limits);
        store.set_fuel(effective_fuel).map_err(|e| {
            AppError::internal(format!("Failed to configure Wasm execution fuel: {e}"))
        })?;
        store.set_epoch_deadline(limits.max_execution_ms);
        Ok(store)
    }
}
