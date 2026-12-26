//! In-memory and distributed event bus.

use super::event_envelope::EventEnvelope;
use super::publisher::EventPublisher;
use super::subscriber::EventHandlerFn;
use kernel::error::AppError;
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, RwLock};

#[derive(Default)]
struct DedupState {
    processed: HashSet<String>,
    in_progress: HashSet<String>,
}

#[derive(Default)]
pub struct EventBus {
    subscribers: RwLock<HashMap<String, Vec<Arc<EventHandlerFn>>>>,
    dedup: Mutex<DedupState>,
}

impl EventBus {
    pub fn new() -> Self {
        Self {
            subscribers: RwLock::new(HashMap::new()),
            dedup: Mutex::new(DedupState::default()),
        }
    }

    pub fn subscribe<F>(&self, event_type: impl Into<String>, handler: F)
    where
        F: Fn(EventEnvelope) -> super::subscriber::EventHandlerFuture + Send + Sync + 'static,
    {
        let mut write = self.subscribers.write().unwrap();
        write
            .entry(event_type.into())
            .or_default()
            .push(Arc::new(Box::new(handler)));
    }

    /// Publishes event with consumer inbox deduplication (EVT-002).
    /// Returns Ok(true) if event was processed; Ok(false) if duplicate delivery was suppressed.
    ///
    /// The idempotency key is reserved atomically before handlers run, so two
    /// concurrent deliveries cannot both execute. The reservation is released
    /// on failure so a later retry can process the event.
    pub async fn publish_deduplicated(&self, event: EventEnvelope) -> Result<bool, AppError> {
        let key = event.idempotency_key();
        {
            let mut guard = self.dedup.lock().unwrap();
            if guard.processed.contains(&key) || guard.in_progress.contains(&key) {
                return Ok(false);
            }
            guard.in_progress.insert(key.clone());
        }

        let handlers = {
            let read = self.subscribers.read().unwrap();
            read.get(&event.event_type).cloned().unwrap_or_default()
        };

        for handler in handlers {
            if let Err(error) = handler(event.clone()).await {
                let mut guard = self.dedup.lock().unwrap();
                guard.in_progress.remove(&key);
                return Err(error);
            }
        }

        let mut guard = self.dedup.lock().unwrap();
        guard.in_progress.remove(&key);
        guard.processed.insert(key);
        Ok(true)
    }

    pub fn is_event_processed(&self, idempotency_key: &str) -> bool {
        let guard = self.dedup.lock().unwrap();
        guard.processed.contains(idempotency_key)
    }
}

impl EventPublisher for EventBus {
    fn publish(
        &self,
        event: EventEnvelope,
    ) -> Pin<Box<dyn Future<Output = Result<(), AppError>> + Send>> {
        let handlers = {
            let read = self.subscribers.read().unwrap();
            read.get(&event.event_type).cloned().unwrap_or_default()
        };

        Box::pin(async move {
            for handler in handlers {
                handler(event.clone()).await?;
            }
            Ok(())
        })
    }
}
