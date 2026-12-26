//! Persistent scheduler contract (KF13.04).
//!
//! The registry is configuration; this port owns schedule revisions, the next-fire
//! cursor, unique occurrences, claims, and fencing. Implementations must use their
//! database clock and must never infer ownership from a worker name alone.
use crate::ScheduleItem;
use serde::{Deserialize, Serialize};
use std::{future::Future, pin::Pin};
use uuid::Uuid;

pub type ScheduleFuture<'a, T> =
    Pin<Box<dyn Future<Output = Result<T, ScheduleStoreError>> + Send + 'a>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum MisfirePolicy {
    /// Ignore occurrences older than the grace window; occurrences inside it fire.
    Skip { grace_ms: u64 },
    /// Coalesce an arbitrarily long outage into the latest due occurrence.
    #[default]
    FireOnce,
    /// Replay at most `max_occurrences` oldest missed occurrences per scan.
    CatchUp { max_occurrences: u16 },
}

impl MisfirePolicy {
    pub fn validate(self) -> Result<(), ScheduleStoreError> {
        match self {
            Self::Skip { grace_ms } if grace_ms > 86_400_000 => {
                Err(ScheduleStoreError::new("misfire grace exceeds 24 hours"))
            }
            Self::CatchUp { max_occurrences } if max_occurrences == 0 || max_occurrences > 1024 => {
                Err(ScheduleStoreError::new(
                    "catch-up limit must be between 1 and 1024",
                ))
            }
            _ => Ok(()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScheduleOccurrenceClaim {
    pub occurrence_id: Uuid,
    pub job_id: Uuid,
    pub schedule_key: String,
    pub schedule_version: u64,
    pub definition_digest: String,
    pub scheduled_for_epoch_ms: u64,
    pub item: ScheduleItem,
    pub claim_token: Uuid,
    pub fence_epoch: u64,
    pub lease_expires_at_epoch_ms: u64,
    pub attempt_count: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScheduleRegistration {
    pub schedule_key: String,
    pub schedule_version: u64,
    pub definition_digest: String,
    pub next_fire_at_epoch_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScheduleStoreError {
    pub message: String,
}

impl ScheduleStoreError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}
impl std::fmt::Display for ScheduleStoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for ScheduleStoreError {}

/// Database-backed scheduling. `register` is idempotent for an identical
/// definition. A changed definition increments an immutable revision and resets
/// only the revision's next-fire cursor; prior occurrence rows remain replayable.
pub trait DurableScheduleStore: Send + Sync {
    fn register<'a>(&'a self, item: ScheduleItem) -> ScheduleFuture<'a, ScheduleRegistration>;
    fn claim_due<'a>(
        &'a self,
        worker_id: &'a str,
        limit: u16,
        lease_ms: u64,
    ) -> ScheduleFuture<'a, Vec<ScheduleOccurrenceClaim>>;
    fn renew<'a>(
        &'a self,
        claim: &'a ScheduleOccurrenceClaim,
        lease_ms: u64,
    ) -> ScheduleFuture<'a, ScheduleOccurrenceClaim>;
    fn mark_published<'a>(&'a self, claim: &'a ScheduleOccurrenceClaim) -> ScheduleFuture<'a, ()>;
    fn mark_failed<'a>(
        &'a self,
        claim: &'a ScheduleOccurrenceClaim,
        retry_after_ms: u64,
        error: &'a str,
    ) -> ScheduleFuture<'a, ()>;
}

/// Deterministic bounded materialization policy shared by the SQL adapters.
/// Returns occurrence timestamps to insert and the next cursor. Cursor progress
/// is bounded so pathological outages cannot monopolize one scheduler transaction.
pub fn materialize_due(
    item: &ScheduleItem,
    first_due_ms: u64,
    now_ms: u64,
) -> Result<(Vec<u64>, u64), ScheduleStoreError> {
    item.misfire_policy.validate()?;
    if first_due_ms > now_ms {
        return Ok((Vec::new(), first_due_ms));
    }
    let mut due = Vec::new();
    let mut cursor = first_due_ms;
    for _ in 0..10_000 {
        if cursor > now_ms {
            break;
        }
        due.push(cursor);
        cursor = next_occurrence_ms(item, cursor)?;
    }
    // The loop only stops early when the cursor has advanced past `now`.
    // Otherwise the 10k safety cap was reached with due occurrences remaining.
    let cap_hit = cursor <= now_ms;
    let mut emit: Vec<u64> = match item.misfire_policy {
        MisfirePolicy::Skip { grace_ms } if cap_hit => {
            let latest = latest_due_ms(item, cursor, now_ms)?;
            cursor = next_occurrence_ms(item, latest)?;
            occurrences_in_grace(item, latest, now_ms, grace_ms)?
        }
        MisfirePolicy::Skip { grace_ms } => due
            .into_iter()
            .filter(|at| now_ms.saturating_sub(*at) <= grace_ms)
            .collect(),
        MisfirePolicy::FireOnce if cap_hit => {
            let latest = latest_due_ms(item, cursor, now_ms)?;
            cursor = next_occurrence_ms(item, latest)?;
            vec![latest]
        }
        MisfirePolicy::FireOnce => due.last().copied().into_iter().collect(),
        MisfirePolicy::CatchUp { max_occurrences } => {
            let emit: Vec<u64> = due.into_iter().take(max_occurrences as usize).collect();
            // If we hit the per-scan emission limit, resume right after the
            // last emitted occurrence. Otherwise keep the cursor already
            // computed by the scan (next occurrence after the scanned window
            // or the first unmaterialized occurrence when the 10k cap hit).
            if emit.len() >= max_occurrences as usize {
                if let Some(last) = emit.last() {
                    cursor = next_occurrence_ms(item, *last)?;
                }
            }
            emit
        }
    };
    emit.sort_unstable();
    emit.dedup();
    Ok((emit, cursor))
}

/// The fixed millisecond step of a plain interval schedule anchored at its
/// first occurrence, or `None` for wall-clock/cron schedules whose
/// occurrences are absolute (independent of the previous cursor).
fn interval_step_ms(item: &ScheduleItem) -> Result<Option<u64>, ScheduleStoreError> {
    match (&item.cron, &item.spec) {
        (None, crate::ScheduleSpec::Interval { secs }) => {
            let step = secs
                .checked_mul(1000)
                .ok_or_else(|| ScheduleStoreError::new("schedule interval overflow"))?;
            if step == 0 {
                return Err(ScheduleStoreError::new(
                    "schedule next-run function did not advance",
                ));
            }
            Ok(Some(step))
        }
        _ => Ok(None),
    }
}

/// First schedule occurrence strictly after `at_ms`.
fn next_after_ms(item: &ScheduleItem, at_ms: u64) -> Result<u64, ScheduleStoreError> {
    let seconds = i64::try_from(at_ms / 1000)
        .map_err(|_| ScheduleStoreError::new("schedule timestamp overflow"))?;
    let from = time::OffsetDateTime::from_unix_timestamp(seconds).map_err(|_| {
        ScheduleStoreError::new("schedule timestamp is outside supported range")
    })?;
    let next = item
        .next_run(from)
        .map_err(|error| ScheduleStoreError::new(error.public_message))?;
    u64::try_from(next.unix_timestamp())
        .ok()
        .and_then(|s| s.checked_mul(1000))
        .ok_or_else(|| ScheduleStoreError::new("next schedule timestamp overflow"))
}

/// Next occurrence after an existing occurrence `at_ms`; rejects a schedule
/// transition that fails to advance.
fn next_occurrence_ms(item: &ScheduleItem, at_ms: u64) -> Result<u64, ScheduleStoreError> {
    let next_ms = next_after_ms(item, at_ms)?;
    if next_ms <= at_ms {
        return Err(ScheduleStoreError::new(
            "schedule next-run function did not advance",
        ));
    }
    Ok(next_ms)
}

/// Latest occurrence at or before `now_ms`, given a known occurrence
/// `known_ms <= now_ms`. Finds it without walking the whole outage: interval
/// schedules step arithmetically; wall-clock/cron schedules binary-search the
/// monotone `next_run` grid.
fn latest_due_ms(
    item: &ScheduleItem,
    known_ms: u64,
    now_ms: u64,
) -> Result<u64, ScheduleStoreError> {
    if let Some(step_ms) = interval_step_ms(item)? {
        let steps = (now_ms - known_ms) / step_ms;
        let delta = steps
            .checked_mul(step_ms)
            .ok_or_else(|| ScheduleStoreError::new("next schedule timestamp overflow"))?;
        return known_ms
            .checked_add(delta)
            .ok_or_else(|| ScheduleStoreError::new("next schedule timestamp overflow"));
    }
    let next = next_after_ms(item, known_ms)?;
    if next > now_ms {
        return Ok(known_ms);
    }
    // For an absolute grid, `next_run(s)` is the first occurrence strictly
    // after second `s`; it is <= now iff some occurrence lies in (s, now].
    // That predicate is monotone, so the largest true `s` is one second
    // before the last due occurrence.
    let mut lo = known_ms / 1000;
    let mut hi = now_ms / 1000;
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        if next_after_ms(item, mid * 1000)? <= now_ms {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let latest = next_after_ms(item, lo * 1000)?;
    if latest > now_ms {
        return Err(ScheduleStoreError::new(
            "schedule latest-occurrence search failed",
        ));
    }
    Ok(latest)
}

/// Occurrences within the Skip grace window `[now_ms - grace_ms, now_ms]`.
/// Used when the 10k scan cap was hit, so the grace window lies beyond the
/// scanned prefix.
fn occurrences_in_grace(
    item: &ScheduleItem,
    latest_ms: u64,
    now_ms: u64,
    grace_ms: u64,
) -> Result<Vec<u64>, ScheduleStoreError> {
    let threshold_ms = now_ms.saturating_sub(grace_ms);
    if let Some(step_ms) = interval_step_ms(item)? {
        if latest_ms < threshold_ms {
            return Ok(Vec::new());
        }
        let back = (latest_ms - threshold_ms) / step_ms;
        let start = latest_ms
            .checked_sub(
                back.checked_mul(step_ms)
                    .ok_or_else(|| ScheduleStoreError::new("next schedule timestamp overflow"))?,
            )
            .ok_or_else(|| ScheduleStoreError::new("next schedule timestamp overflow"))?;
        let mut out = Vec::with_capacity(back as usize + 1);
        let mut at = start;
        loop {
            out.push(at);
            if at == latest_ms {
                break;
            }
            at = at
                .checked_add(step_ms)
                .ok_or_else(|| ScheduleStoreError::new("next schedule timestamp overflow"))?;
        }
        return Ok(out);
    }
    // Absolute grid: first candidate >= threshold (occurrences are second
    // aligned), then walk forward through the grace window.
    let ceil_sec = threshold_ms / 1000 + u64::from(threshold_ms % 1000 != 0);
    let from_ms = ceil_sec
        .saturating_sub(1)
        .checked_mul(1000)
        .ok_or_else(|| ScheduleStoreError::new("next schedule timestamp overflow"))?;
    let mut at = next_after_ms(item, from_ms)?;
    let mut out = Vec::new();
    while at <= now_ms {
        if at >= threshold_ms {
            out.push(at);
        }
        at = next_occurrence_ms(item, at)?;
    }
    Ok(out)
}

pub fn occurrence_identity(
    schedule_key: &str,
    version: u64,
    scheduled_for_ms: u64,
) -> (Uuid, Uuid) {
    let identity =
        format!("eghil.schedule.occurrence.v1|{schedule_key}|{version}|{scheduled_for_ms}");
    let occurrence = Uuid::new_v5(&Uuid::NAMESPACE_URL, identity.as_bytes());
    let job = Uuid::new_v5(&Uuid::NAMESPACE_OID, format!("{identity}|job").as_bytes());
    (occurrence, job)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ScheduleSpec;

    fn item(policy: MisfirePolicy) -> ScheduleItem {
        ScheduleItem {
            name: "billing-close".into(),
            operation: "billing.close-day".into(),
            spec: ScheduleSpec::Interval { secs: 10 },
            enabled: true,
            misfire_policy: policy,
            ..ScheduleItem::default()
        }
    }

    #[test]
    fn fire_once_coalesces_missed_occurrences_and_advances_cursor() {
        let (emit, next) = materialize_due(&item(MisfirePolicy::FireOnce), 1_000, 35_000).unwrap();
        assert_eq!(emit, vec![31_000]);
        assert_eq!(next, 41_000);
    }

    #[test]
    fn catch_up_is_bounded_and_leaves_the_first_unprocessed_cursor() {
        let (emit, next) = materialize_due(
            &item(MisfirePolicy::CatchUp { max_occurrences: 2 }),
            1_000,
            35_000,
        )
        .unwrap();
        assert_eq!(emit, vec![1_000, 11_000]);
        assert_eq!(next, 21_000);
    }

    #[test]
    fn skip_policy_only_emits_occurrences_inside_grace_window() {
        let (emit, next) = materialize_due(
            &item(MisfirePolicy::Skip { grace_ms: 15_000 }),
            1_000,
            35_000,
        )
        .unwrap();
        assert_eq!(emit, vec![21_000, 31_000]);
        assert_eq!(next, 41_000);
    }

    #[test]
    fn fire_once_cap_jumps_cursor_to_latest_due_occurrence() {
        // 10,001 occurrences (0..=100_000_000 by 10s) exceed the 10k scan cap.
        let (emit, next) =
            materialize_due(&item(MisfirePolicy::FireOnce), 0, 100_000_000).unwrap();
        assert_eq!(emit, vec![100_000_000], "must not emit a stale capped occurrence");
        assert_eq!(next, 100_010_000, "cursor must jump past the outage");
    }

    #[test]
    fn skip_cap_emits_grace_window_including_post_cap_occurrences() {
        let (emit, next) = materialize_due(
            &item(MisfirePolicy::Skip { grace_ms: 15_000 }),
            0,
            100_000_000,
        )
        .unwrap();
        // Both the newest scanned occurrence and the cap-reaching occurrence
        // fall inside [now - 15s, now].
        assert_eq!(emit, vec![99_990_000, 100_000_000]);
        assert_eq!(next, 100_010_000);
    }

    #[test]
    fn fire_once_cap_jumps_on_an_absolute_daily_grid() {
        let mut daily = item(MisfirePolicy::FireOnce);
        daily.spec = ScheduleSpec::Daily { hour: 0, minute: 0 };
        let day_ms = 86_400_000u64;
        let now = 10_500 * day_ms;
        let (emit, next) = materialize_due(&daily, 0, now).unwrap();
        assert_eq!(emit, vec![now]);
        assert_eq!(next, 10_501 * day_ms);
    }

    #[test]
    fn occurrence_and_job_identity_are_stable_but_revision_sensitive() {
        let first = occurrence_identity("billing-close", 1, 123_000);
        assert_eq!(first, occurrence_identity("billing-close", 1, 123_000));
        assert_ne!(first, occurrence_identity("billing-close", 2, 123_000));
        assert_ne!(first.1, occurrence_identity("billing-close", 1, 124_000).1);
    }

    #[test]
    fn invalid_misfire_limits_are_rejected() {
        assert!(MisfirePolicy::CatchUp { max_occurrences: 0 }
            .validate()
            .is_err());
        assert!(MisfirePolicy::Skip {
            grace_ms: 86_400_001
        }
        .validate()
        .is_err());
    }
}
