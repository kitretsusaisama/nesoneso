//! Job queue interface with worker lease fencing and idempotency.

use super::dead_letter::DeadLetterEntry;
use super::job_definition::JobDefinition;
use kernel::error::AppError;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Mutex;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

/// A claimed job with an associated fencing lease token and expiry (JOB-001).
#[derive(Debug, Clone)]
pub struct ClaimedJob {
    pub job: JobDefinition,
    pub lease_token: Uuid,
    pub lease_expires_at: OffsetDateTime,
    /// Claim attempt number (1 for the first delivery, incremented on reclaim).
    pub attempts: u32,
}

struct PendingJob {
    job: JobDefinition,
    attempts: u32,
}

struct LeaseState {
    job: JobDefinition,
    lease_token: Uuid,
    expires_at: OffsetDateTime,
    attempts: u32,
}

#[derive(Default)]
struct QueueState {
    pending: VecDeque<PendingJob>,
    active_leases: HashMap<Uuid, LeaseState>,
    seen_idempotency_keys: HashSet<String>,
    dead_letters: Vec<DeadLetterEntry>,
}

#[derive(Default)]
pub struct JobQueue {
    state: Mutex<QueueState>,
}

impl JobQueue {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(QueueState::default()),
        }
    }

    /// Enqueue a job, rejecting duplicates if idempotency_key was already enqueued.
    pub fn push(&self, job: JobDefinition) -> Result<(), AppError> {
        let mut guard = self.state.lock().unwrap();
        if let Some(ref key) = job.idempotency_key {
            if guard.seen_idempotency_keys.contains(key) {
                return Err(AppError::conflict(format!(
                    "Duplicate job with idempotency key '{key}' rejected"
                )));
            }
            guard.seen_idempotency_keys.insert(key.clone());
        }
        guard.pending.push_back(PendingJob { job, attempts: 0 });
        Ok(())
    }

    /// Reclaims expired active leases back to pending, preserving attempt
    /// counts. The next claim issues a fresh fencing token.
    pub fn reclaim_expired_leases(&self) -> usize {
        let mut guard = self.state.lock().unwrap();
        let now = OffsetDateTime::now_utc();
        reclaim_expired_locked(&mut guard, now)
    }

    /// Alias for [`Self::reclaim_expired_leases`].
    pub fn reclaim_expired(&self) -> usize {
        self.reclaim_expired_leases()
    }

    /// Claim up to `limit` jobs with a lease duration (JOB-001).
    ///
    /// Expired active leases are reclaimed before new work is selected, so a
    /// crashed worker's job becomes claimable again with a strictly newer
    /// fencing token and incremented attempt count.
    pub fn claim_batch(&self, limit: usize, lease_duration: Duration) -> Vec<ClaimedJob> {
        let mut guard = self.state.lock().unwrap();
        let now = OffsetDateTime::now_utc();
        reclaim_expired_locked(&mut guard, now);
        let mut claimed = Vec::new();

        while claimed.len() < limit && !guard.pending.is_empty() {
            if let Some(item) = guard.pending.pop_front() {
                let attempts = item.attempts.saturating_add(1);
                let lease_token = Uuid::new_v4();
                let lease_expires_at = now + lease_duration;
                guard.active_leases.insert(
                    item.job.id,
                    LeaseState {
                        job: item.job.clone(),
                        lease_token,
                        expires_at: lease_expires_at,
                        attempts,
                    },
                );
                claimed.push(ClaimedJob {
                    job: item.job,
                    lease_token,
                    lease_expires_at,
                    attempts,
                });
            }
        }
        claimed
    }

    /// Acknowledge completion of a claimed job. Fails if the lease token does not match
    /// or if the lease has expired (stale worker fencing - JOB-001).
    pub fn acknowledge(&self, job_id: Uuid, lease_token: Uuid) -> Result<(), AppError> {
        let mut guard = self.state.lock().unwrap();
        let now = OffsetDateTime::now_utc();

        match guard.active_leases.get(&job_id) {
            Some(lease) => {
                if lease.lease_token != lease_token {
                    return Err(AppError::conflict(
                        "Fencing violation: active lease token does not match worker lease",
                    ));
                }
                if now >= lease.expires_at {
                    // Leave the expired lease in place so the next claim can
                    // reclaim the job instead of dropping it.
                    return Err(AppError::conflict(
                        "Fencing violation: worker lease has expired; job may be reclaimed",
                    ));
                }
                guard.active_leases.remove(&job_id);
                Ok(())
            }
            None => Err(AppError::not_found(format!(
                "No active lease found for job {job_id}"
            ))),
        }
    }

    /// Move a permanently failed job to the dead letter queue.
    ///
    /// The caller must present the active lease token; stale, mismatched, or
    /// expired workers are fenced out and cannot dead-letter a job they no
    /// longer own.
    pub fn dead_letter(
        &self,
        job_id: Uuid,
        lease_token: Uuid,
        reason: impl Into<String>,
        attempts: u32,
    ) -> Result<(), AppError> {
        let mut guard = self.state.lock().unwrap();
        let now = OffsetDateTime::now_utc();

        let lease = match guard.active_leases.get(&job_id) {
            Some(lease) => lease,
            None => {
                return Err(AppError::not_found(format!(
                    "No active lease found for job {job_id}"
                )));
            }
        };
        if lease.lease_token != lease_token {
            return Err(AppError::conflict(
                "Fencing violation: active lease token does not match worker lease",
            ));
        }
        if now >= lease.expires_at {
            return Err(AppError::conflict(
                "Fencing violation: worker lease has expired; job cannot be dead-lettered",
            ));
        }
        guard.active_leases.remove(&job_id);
        guard
            .dead_letters
            .push(DeadLetterEntry::new(job_id, reason, attempts));
        Ok(())
    }

    /// Explicitly named alias for fenced dead-lettering.
    pub fn dead_letter_fenced(
        &self,
        job_id: Uuid,
        lease_token: Uuid,
        reason: impl Into<String>,
        attempts: u32,
    ) -> Result<(), AppError> {
        self.dead_letter(job_id, lease_token, reason, attempts)
    }

    pub fn dead_letters(&self) -> Vec<DeadLetterEntry> {
        let guard = self.state.lock().unwrap();
        guard.dead_letters.clone()
    }

    pub fn pending_count(&self) -> usize {
        let mut guard = self.state.lock().unwrap();
        let now = OffsetDateTime::now_utc();
        reclaim_expired_locked(&mut guard, now);
        guard.pending.len()
    }
}

fn reclaim_expired_locked(guard: &mut QueueState, now: OffsetDateTime) -> usize {
    let expired: Vec<Uuid> = guard
        .active_leases
        .iter()
        .filter(|(_, lease)| now >= lease.expires_at)
        .map(|(job_id, _)| *job_id)
        .collect();
    let mut count = 0;
    for job_id in expired {
        if let Some(lease) = guard.active_leases.remove(&job_id) {
            guard.pending.push_back(PendingJob {
                job: lease.job,
                attempts: lease.attempts,
            });
            count += 1;
        }
    }
    count
}
