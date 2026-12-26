//! Conformance tests for Durable Job Queue, Worker Leasing, and Stale Fencing (JOB-001).

use kernel::identity::TenantId;
use platform_services::jobs::{JobDefinition, JobQueue};
use serde_json::json;
use time::Duration;
use uuid::Uuid;

#[test]
fn test_job_queue_enqueue_and_claim() {
    let queue = JobQueue::new();
    let tenant = TenantId::new();

    let job = JobDefinition::new("send_welcome_email", tenant, json!({"user_id": "u-1"}));
    let job_id = job.id;

    queue.push(job).expect("Push should succeed");
    assert_eq!(queue.pending_count(), 1);

    let claimed = queue.claim_batch(5, Duration::seconds(30));
    assert_eq!(claimed.len(), 1);
    assert_eq!(claimed[0].job.id, job_id);
    assert_eq!(queue.pending_count(), 0);

    // Acknowledge with correct lease token succeeds
    let ack_res = queue.acknowledge(job_id, claimed[0].lease_token);
    assert!(ack_res.is_ok(), "Acknowledge with valid lease must succeed");
}

#[test]
fn test_stale_worker_fencing_on_expired_lease() {
    let queue = JobQueue::new();
    let tenant = TenantId::new();

    let job = JobDefinition::new("process_payroll", tenant, json!({"payroll_id": "p-100"}));
    let job_id = job.id;

    queue.push(job).unwrap();

    // Claim with negative/expired duration to simulate worker lease expiration
    let claimed = queue.claim_batch(1, Duration::seconds(-10));
    assert_eq!(claimed.len(), 1);

    // Stale worker attempts to acknowledge after lease expiry -> Fencing Violation (JOB-001)
    let err = queue
        .acknowledge(job_id, claimed[0].lease_token)
        .unwrap_err();
    assert!(
        err.message.contains("worker lease has expired"),
        "Must reject acknowledgment with expired lease: {}",
        err.message
    );
}

#[test]
fn test_stale_worker_fencing_on_mismatched_token() {
    let queue = JobQueue::new();
    let tenant = TenantId::new();

    let job = JobDefinition::new("generate_report", tenant, json!({"report": "quarterly"}));
    let job_id = job.id;

    queue.push(job).unwrap();
    let claimed = queue.claim_batch(1, Duration::seconds(60));
    assert_eq!(claimed.len(), 1);

    // Attempt to acknowledge with wrong lease token
    let fake_token = Uuid::new_v4();
    let err = queue.acknowledge(job_id, fake_token).unwrap_err();
    assert!(
        err.message.contains("lease token does not match"),
        "Must reject acknowledgment with mismatched lease token: {}",
        err.message
    );
}

#[test]
fn test_job_idempotency_key_duplicate_rejection() {
    let queue = JobQueue::new();
    let tenant = TenantId::new();

    let job1 = JobDefinition::new("sync_stripe_charges", tenant, json!({"date": "2026-11-14"}))
        .with_idempotency_key("sync-stripe-2026-11-14");

    let job2 = JobDefinition::new("sync_stripe_charges", tenant, json!({"date": "2026-11-14"}))
        .with_idempotency_key("sync-stripe-2026-11-14");

    queue.push(job1).expect("First push should succeed");
    let err = queue.push(job2).unwrap_err();
    assert!(
        err.message.contains("Duplicate job with idempotency key"),
        "Duplicate idempotency key must be rejected: {}",
        err.message
    );
}

#[test]
fn test_job_dead_letter_tracking() {
    let queue = JobQueue::new();
    let tenant = TenantId::new();

    let job = JobDefinition::new("flaky_service_call", tenant, json!({"attempt": 1}));
    let job_id = job.id;

    queue.push(job).unwrap();
    let claimed = queue.claim_batch(1, Duration::seconds(30));
    assert_eq!(claimed.len(), 1);

    // Fail permanently to dead letter with the active lease token
    queue
        .dead_letter(
            job_id,
            claimed[0].lease_token,
            "Max retries exceeded: 500 Internal Server Error",
            3,
        )
        .expect("Fenced dead-letter with active lease must succeed");

    let dls = queue.dead_letters();
    assert_eq!(dls.len(), 1);
    assert_eq!(dls[0].job_id, job_id);
    assert_eq!(dls[0].attempts, 3);
    assert!(dls[0].failure_reason.contains("500 Internal Server Error"));
}

#[test]
fn test_job_queue_reclaims_expired_lease_and_fences_dead_letter() {
    let queue = JobQueue::new();
    let tenant = TenantId::new();
    let job = JobDefinition::new("stuck_job", tenant, json!({"n": 1}));
    let job_id = job.id;
    queue.push(job).unwrap();

    let first = queue.claim_batch(1, Duration::seconds(-5));
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].attempts, 1);
    let stale_token = first[0].lease_token;

    // Expired lease is reclaimed with a fresh fencing token and attempt count.
    let second = queue.claim_batch(1, Duration::seconds(60));
    assert_eq!(second.len(), 1);
    assert_eq!(second[0].job.id, job_id);
    assert_ne!(second[0].lease_token, stale_token);
    assert_eq!(second[0].attempts, 2);

    // Stale worker cannot dead-letter or acknowledge the reclaimed job.
    assert!(queue
        .dead_letter(job_id, stale_token, "stale failure", 1)
        .is_err());
    assert!(queue.acknowledge(job_id, stale_token).is_err());
    assert!(queue.dead_letters().is_empty());

    queue
        .dead_letter_fenced(job_id, second[0].lease_token, "fenced failure", 2)
        .unwrap();
    assert_eq!(queue.dead_letters().len(), 1);
}
