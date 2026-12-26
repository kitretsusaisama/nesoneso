//! Historical event replay engine with side-effect classification (P14.11).

use serde::{Deserialize, Serialize};

use crate::events::EventEnvelope;

/// Classification of handler side effects during replay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SideEffectClassification {
    /// Safe deterministic state re-calculation or read model projection.
    InternalDeterministicMutation,
    /// Safe idempotent read.
    IdempotentRead,
    /// Non-idempotent external side effect (payment charges, external SMS/emails, webhooks).
    ExternalNonIdempotentSideEffect,
}

pub struct SideEffectClassifier;

impl SideEffectClassifier {
    /// Classifies an event based on whether its default handler produces external side effects.
    pub fn classify(event_type: &str) -> SideEffectClassification {
        if event_type.starts_with("external.")
            || event_type.ends_with(".charge")
            || event_type.ends_with(".dispatched")
            || event_type.contains("payment.executed")
            || event_type.contains("notification.sms")
            || event_type.contains("webhook.post")
        {
            SideEffectClassification::ExternalNonIdempotentSideEffect
        } else if event_type.starts_with("query.") || event_type.contains(".viewed") {
            SideEffectClassification::IdempotentRead
        } else {
            SideEffectClassification::InternalDeterministicMutation
        }
    }
}

/// Operational mode for historical replay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReplayMode {
    /// Validates events and computes report without executing any handler.
    DryRun,
    /// Re-executes internal deterministic mutations, suppressing all external side effects.
    ProjectionRebuild,
    /// Executes all handlers (only permitted in isolated staging/testing environments).
    LiveReplay,
}

#[derive(Debug, Clone, Default)]
pub struct ReplayFilter {
    pub tenant_id: Option<String>,
    pub event_types: Option<Vec<String>>,
    pub from_epoch_ms: Option<u64>,
    pub to_epoch_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayReport {
    pub events_scanned: usize,
    pub events_replayed: usize,
    pub side_effects_skipped: usize,
    pub mode: ReplayMode,
}

/// Engine executing historical event replays safely without duplicate side effects.
pub struct HistoricalReplayEngine;

impl HistoricalReplayEngine {
    /// Executes a controlled replay over a slice of historical event envelopes.
    pub async fn replay_events<H, Fut>(
        events: &[EventEnvelope],
        filter: &ReplayFilter,
        mode: ReplayMode,
        handler: H,
    ) -> ReplayReport
    where
        H: Fn(EventEnvelope, SideEffectClassification) -> Fut,
        Fut: std::future::Future<Output = ()>,
    {
        let mut scanned = 0usize;
        let mut replayed = 0usize;
        let mut skipped = 0usize;

        for envelope in events {
            // Apply tenant filter
            if let Some(ref t_filter) = filter.tenant_id {
                if envelope.tenant_id.to_string() != *t_filter {
                    continue;
                }
            }

            // Apply event type filter
            if let Some(ref types) = filter.event_types {
                if !types.iter().any(|t| t == &envelope.event_type) {
                    continue;
                }
            }

            // Apply time-window filters with checked epoch-millisecond
            // conversion; unrepresentable timestamps fail closed.
            if filter.from_epoch_ms.is_some() || filter.to_epoch_ms.is_some() {
                let Some(timestamp_ms) = event_epoch_millis(envelope) else {
                    continue;
                };
                if let Some(from) = filter.from_epoch_ms {
                    if timestamp_ms < from {
                        continue;
                    }
                }
                if let Some(to) = filter.to_epoch_ms {
                    if timestamp_ms > to {
                        continue;
                    }
                }
            }

            scanned += 1;

            // Classify side effect
            let classification = SideEffectClassifier::classify(&envelope.event_type);

            match mode {
                ReplayMode::DryRun => {
                    // Dry run: count what would execute without invoking handler
                    if classification == SideEffectClassification::ExternalNonIdempotentSideEffect {
                        skipped += 1;
                    } else {
                        replayed += 1;
                    }
                }
                ReplayMode::ProjectionRebuild => {
                    // Suppress external non-idempotent side effects
                    if classification == SideEffectClassification::ExternalNonIdempotentSideEffect {
                        skipped += 1;
                        // Skip handler execution!
                    } else {
                        handler(envelope.clone(), classification).await;
                        replayed += 1;
                    }
                }
                ReplayMode::LiveReplay => {
                    // Execute all handlers
                    handler(envelope.clone(), classification).await;
                    replayed += 1;
                }
            }
        }

        ReplayReport {
            events_scanned: scanned,
            events_replayed: replayed,
            side_effects_skipped: skipped,
            mode,
        }
    }
}

fn event_epoch_millis(envelope: &EventEnvelope) -> Option<u64> {
    let nanos = envelope.timestamp.unix_timestamp_nanos();
    let millis = nanos.div_euclid(1_000_000);
    if millis < 0 {
        return None;
    }
    u64::try_from(millis).ok()
}
