//! WebAssembly engine abstraction backed by Wasmtime.

use super::resource_limits::WasmResourceLimits;
use kernel::error::AppError;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use wasmtime::{Config, Engine};

/// Central WebAssembly engine managing compilation and execution configurations.
pub struct WasmEngine {
    engine: Engine,
    limits: WasmResourceLimits,
    /// Background epoch ticker that makes the per-store wall-clock budget real.
    _ticker: Option<EpochTicker>,
}

impl WasmEngine {
    /// Creates a new sandboxed WasmEngine with security-hardened defaults.
    pub fn new(limits: WasmResourceLimits) -> Result<Self, AppError> {
        let mut config = Config::new();
        config.cranelift_opt_level(wasmtime::OptLevel::Speed);
        config.consume_fuel(true);
        // Wall-clock execution limits are enforced via wasmtime epochs; the
        // ticker below advances the engine epoch once per elapsed millisecond.
        config.epoch_interruption(true);
        // Per-store memory/table/instance ceilings are installed as
        // `StoreLimits` by the sandbox when each store is created.

        let engine = Engine::new(&config).map_err(|e| {
            AppError::internal(format!("Failed to initialize Wasmtime engine: {e}"))
        })?;

        let ticker = if limits.max_execution_ms > 0 {
            Some(EpochTicker::start(engine.clone())?)
        } else {
            None
        };

        Ok(Self {
            engine,
            limits,
            _ticker: ticker,
        })
    }

    /// Access to the underlying wasmtime Engine.
    pub fn inner(&self) -> &Engine {
        &self.engine
    }

    /// Limits configured for this engine.
    pub fn limits(&self) -> &WasmResourceLimits {
        &self.limits
    }
}

/// Advances the engine epoch once per elapsed millisecond so
/// `Store::set_epoch_deadline` bounds wall-clock execution time. The epoch is
/// caught up from a monotonic clock rather than counted per sleep call, so OS
/// timer coalescing cannot make deadlines fire late by a multiple.
struct EpochTicker {
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl EpochTicker {
    fn start(engine: Engine) -> Result<Self, AppError> {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let handle = std::thread::Builder::new()
            .name("wasm-epoch-ticker".into())
            .spawn(move || {
                let started = Instant::now();
                let mut advanced_ms: u128 = 0;
                while !flag.load(Ordering::Relaxed) {
                    let elapsed_ms = started.elapsed().as_millis();
                    while advanced_ms < elapsed_ms {
                        engine.increment_epoch();
                        advanced_ms += 1;
                    }
                    std::thread::sleep(Duration::from_millis(1));
                }
            })
            .map_err(|e| AppError::internal(format!("Failed to start Wasm epoch ticker: {e}")))?;
        Ok(Self {
            stop,
            handle: Some(handle),
        })
    }
}

impl Drop for EpochTicker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}
