//! Retry/backoff helpers for outbound auth dependencies (SMS, email, webhooks).

use std::future::Future;
use std::time::Duration;

use eghil_foundation::AppError;

#[derive(Debug, Clone)]
pub struct RetryConfig {
    pub max_attempts: u32,
    pub base_delay: Duration,
    pub max_delay: Duration,
    pub multiplier: f64,
}

impl Default for RetryConfig {
    fn default() -> Self {
        Self {
            max_attempts: 3,
            base_delay: Duration::from_millis(100),
            max_delay: Duration::from_secs(5),
            multiplier: 2.0,
        }
    }
}

impl RetryConfig {
    pub fn validate(&self) -> Result<(), AppError> {
        if self.max_attempts == 0
            || self.max_attempts > 10
            || !self.multiplier.is_finite()
            || self.multiplier < 1.0
            || self.max_delay.is_zero()
        {
            return Err(AppError::validation("retry configuration is invalid"));
        }
        Ok(())
    }

    /// Exponential backoff delay for a 1-based attempt number, with small
    /// deterministic jitter derived from the attempt (no RNG needed).
    pub fn delay_for_attempt(&self, attempt: u32) -> Duration {
        let exponent = attempt.saturating_sub(1).min(16) as i32;
        let millis = self.base_delay.as_millis() as f64 * self.multiplier.powi(exponent);
        let capped = millis.min(self.max_delay.as_millis() as f64);
        let jitter = 1.0 + ((attempt as f64 * 0.13).sin().abs() * 0.1);
        Duration::from_millis((capped * jitter) as u64)
    }
}

/// Execute an async fallible operation with bounded exponential backoff.
/// The final error is returned once attempts are exhausted.
pub async fn retry_async<T, E, F, Fut>(config: &RetryConfig, mut operation: F) -> Result<T, E>
where
    F: FnMut(u32) -> Fut,
    Fut: Future<Output = Result<T, E>>,
    E: std::fmt::Display,
{
    let max_attempts = config.max_attempts.max(1);
    let mut last_error: Option<E> = None;
    for attempt in 1..=max_attempts {
        match operation(attempt).await {
            Ok(value) => return Ok(value),
            Err(error) => {
                last_error = Some(error);
                if attempt < max_attempts {
                    tokio::time::sleep(config.delay_for_attempt(attempt)).await;
                }
            }
        }
    }
    Err(last_error.expect("at least one attempt runs"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;

    #[tokio::test]
    async fn retries_until_success_and_respects_attempt_count() {
        let attempts = Arc::new(AtomicU32::new(0));
        let config = RetryConfig {
            max_attempts: 3,
            base_delay: Duration::from_millis(1),
            max_delay: Duration::from_millis(5),
            multiplier: 2.0,
        };
        let result = retry_async(&config, |attempt| {
            let attempts = attempts.clone();
            async move {
                assert_eq!(attempt, attempts.load(Ordering::SeqCst) + 1);
                attempts.fetch_add(1, Ordering::SeqCst);
                if attempt < 3 {
                    Err("transient failure".to_string())
                } else {
                    Ok(42)
                }
            }
        })
        .await;
        assert_eq!(result, Ok(42));
        assert_eq!(attempts.load(Ordering::SeqCst), 3);

        let always_fails =
            retry_async::<(), String, _, _>(&config, |_| async { Err("nope".into()) }).await;
        assert!(always_fails.is_err());
    }

    #[test]
    fn backoff_is_bounded_and_monotonic() {
        let config = RetryConfig::default();
        let first = config.delay_for_attempt(1);
        let second = config.delay_for_attempt(2);
        let tenth = config.delay_for_attempt(10);
        assert!(first < second);
        assert!(tenth <= config.max_delay.mul_f64(1.2));
        assert!(RetryConfig {
            max_attempts: 0,
            ..RetryConfig::default()
        }
        .validate()
        .is_err());
    }
}
