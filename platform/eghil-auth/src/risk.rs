//! Deterministic, explainable risk assessment for login attempts.
//!
//! The source package described "ML-powered fraud detection", but its engine
//! only inspected a new-IP signal. This implementation keeps the honest part
//! and makes every factor inspectable: no opaque model, no external service.

use eghil_foundation::{PrincipalId, TenantId};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoginHistoryEntry {
    #[serde(with = "time::serde::iso8601")]
    pub at: OffsetDateTime,
    #[serde(default)]
    pub ip: Option<String>,
    #[serde(default)]
    pub user_agent: Option<String>,
    #[serde(default)]
    pub device: Option<String>,
    #[serde(default)]
    pub geolocation: Option<String>,
    pub success: bool,
}

#[derive(Debug, Clone)]
pub struct RiskContext {
    pub principal_id: Option<PrincipalId>,
    pub tenant_id: Option<TenantId>,
    pub ip: Option<String>,
    pub user_agent: Option<String>,
    pub device: Option<String>,
    pub geolocation: Option<String>,
    pub history: Vec<LoginHistoryEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RiskLevel {
    Low,
    Medium,
    High,
    Critical,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskFactor {
    pub name: String,
    pub weight: f32,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskAssessment {
    pub score: f32,
    pub level: RiskLevel,
    pub factors: Vec<RiskFactor>,
    pub recommendations: Vec<String>,
    pub requires_mfa: bool,
    pub block: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct RiskEngine {
    pub mfa_threshold: f32,
    pub block_threshold: f32,
}

impl Default for RiskEngine {
    fn default() -> Self {
        Self {
            mfa_threshold: 0.30,
            block_threshold: 0.85,
        }
    }
}

impl RiskEngine {
    pub fn validate(&self) -> Result<(), eghil_foundation::AppError> {
        if !(0.0..=1.0).contains(&self.mfa_threshold)
            || !(0.0..=1.0).contains(&self.block_threshold)
            || self.mfa_threshold > self.block_threshold
        {
            return Err(eghil_foundation::AppError::validation(
                "risk thresholds must satisfy 0 <= mfa_threshold <= block_threshold <= 1",
            ));
        }
        Ok(())
    }

    pub fn assess(&self, context: &RiskContext, now: OffsetDateTime) -> RiskAssessment {
        let mut score = 0.0f32;
        let mut factors = Vec::new();
        let known: Vec<&LoginHistoryEntry> = context.history.iter().filter(|e| e.success).collect();

        let normalize = |value: &str| value.trim().to_lowercase();
        if let Some(ip) = context
            .ip
            .as_deref()
            .map(normalize)
            .filter(|v| !v.is_empty())
        {
            let seen = known
                .iter()
                .any(|e| e.ip.as_deref().map(normalize).as_deref() == Some(ip.as_str()));
            if !known.is_empty() && !seen {
                score += 0.30;
                factors.push(RiskFactor {
                    name: "new_ip".into(),
                    weight: 0.30,
                    description: "Login from an IP address not seen in successful history".into(),
                });
            }
        }
        if let Some(device) = context
            .device
            .as_deref()
            .map(normalize)
            .filter(|v| !v.is_empty())
        {
            let seen = known
                .iter()
                .any(|e| e.device.as_deref().map(normalize).as_deref() == Some(device.as_str()));
            if !known.is_empty() && !seen {
                score += 0.25;
                factors.push(RiskFactor {
                    name: "new_device".into(),
                    weight: 0.25,
                    description: "Unrecognized device fingerprint".into(),
                });
            }
        }
        if let Some(ua) = context
            .user_agent
            .as_deref()
            .map(normalize)
            .filter(|v| !v.is_empty())
        {
            let seen = known
                .iter()
                .any(|e| e.user_agent.as_deref().map(normalize).as_deref() == Some(ua.as_str()));
            if !known.is_empty() && !seen {
                score += 0.15;
                factors.push(RiskFactor {
                    name: "new_user_agent".into(),
                    weight: 0.15,
                    description: "Unrecognized user agent".into(),
                });
            }
        }
        if let Some(geo) = context
            .geolocation
            .as_deref()
            .map(normalize)
            .filter(|v| !v.is_empty())
        {
            let seen = known
                .iter()
                .any(|e| e.geolocation.as_deref().map(normalize).as_deref() == Some(geo.as_str()));
            if !known.is_empty() && !seen {
                score += 0.20;
                factors.push(RiskFactor {
                    name: "new_geolocation".into(),
                    weight: 0.20,
                    description: "Login from a previously unseen geolocation".into(),
                });
            }
        }
        let window_start = now - time::Duration::minutes(15);
        let recent_failures = context
            .history
            .iter()
            .filter(|entry| !entry.success && entry.at >= window_start && entry.at <= now)
            .count();
        if recent_failures >= 3 {
            score += 0.35;
            factors.push(RiskFactor {
                name: "recent_failures".into(),
                weight: 0.35,
                description: format!(
                    "{recent_failures} failed login attempts in the last 15 minutes"
                ),
            });
        } else if recent_failures >= 1 {
            score += 0.10;
            factors.push(RiskFactor {
                name: "recent_failures".into(),
                weight: 0.10,
                description: format!(
                    "{recent_failures} failed login attempt(s) in the last 15 minutes"
                ),
            });
        }
        // Repeated rapid success attempts from a different IP in the last minute
        // is a weak account-takeover signal.
        let recent_from_new_ip = known
            .iter()
            .filter(|e| {
                e.at >= now - time::Duration::seconds(60)
                    && context.ip.is_some()
                    && e.ip != context.ip
            })
            .count();
        if recent_from_new_ip >= 2 {
            score += 0.15;
            factors.push(RiskFactor {
                name: "ip_velocity".into(),
                weight: 0.15,
                description: "Multiple recent logins from different IP addresses".into(),
            });
        }

        let score = score.min(1.0);
        let level = if score >= self.block_threshold {
            RiskLevel::Critical
        } else if score >= 0.60 {
            RiskLevel::High
        } else if score >= self.mfa_threshold {
            RiskLevel::Medium
        } else {
            RiskLevel::Low
        };
        let mut recommendations = Vec::new();
        if score >= self.mfa_threshold {
            recommendations.push("require_mfa".to_string());
        }
        if score >= self.block_threshold {
            recommendations.push("block_and_notify".to_string());
        }
        RiskAssessment {
            score,
            level,
            factors,
            recommendations,
            requires_mfa: score >= self.mfa_threshold,
            block: score >= self.block_threshold,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_context_is_low_risk() {
        let now = OffsetDateTime::now_utc();
        let history = vec![LoginHistoryEntry {
            at: now - time::Duration::hours(1),
            ip: Some("203.0.113.1".into()),
            user_agent: Some("browser".into()),
            device: Some("dev-1".into()),
            geolocation: Some("IN".into()),
            success: true,
        }];
        let context = RiskContext {
            principal_id: None,
            tenant_id: None,
            ip: Some("203.0.113.1".into()),
            user_agent: Some("browser".into()),
            device: Some("dev-1".into()),
            geolocation: Some("IN".into()),
            history,
        };
        let assessment = RiskEngine::default().assess(&context, now);
        assert_eq!(assessment.level, RiskLevel::Low);
        assert!(!assessment.requires_mfa);
    }

    #[test]
    fn new_device_and_failures_raise_risk() {
        let now = OffsetDateTime::now_utc();
        let mut history = vec![LoginHistoryEntry {
            at: now - time::Duration::hours(1),
            ip: Some("203.0.113.1".into()),
            user_agent: Some("browser".into()),
            device: Some("dev-1".into()),
            geolocation: None,
            success: true,
        }];
        for i in 0..3 {
            history.push(LoginHistoryEntry {
                at: now - time::Duration::minutes(5 + i),
                ip: Some("198.51.100.9".into()),
                user_agent: Some("other".into()),
                device: Some("dev-2".into()),
                geolocation: None,
                success: false,
            });
        }
        let context = RiskContext {
            principal_id: None,
            tenant_id: None,
            ip: Some("198.51.100.9".into()),
            user_agent: Some("browser".into()),
            device: Some("dev-2".into()),
            geolocation: None,
            history,
        };
        let assessment = RiskEngine::default().assess(&context, now);
        assert!(assessment.requires_mfa);
        assert_eq!(assessment.level, RiskLevel::Critical);
        assert!(assessment.block);
        assert!(assessment.factors.iter().any(|f| f.name == "new_device"));
        assert!(assessment
            .factors
            .iter()
            .any(|f| f.name == "recent_failures"));
    }
}

/// Rolling-window anomaly detector from the source telemetry package. Values
/// are compared against mean/std-dev in a bounded window; at least
/// `min_samples` points are required before a value can be classified as
/// anomalous (prevents false positives during warm-up).
pub struct AnomalyDetector {
    window_size: usize,
    threshold: f64,
    min_samples: usize,
    samples: std::sync::Mutex<std::collections::HashMap<String, std::collections::VecDeque<f64>>>,
}

impl Default for AnomalyDetector {
    fn default() -> Self {
        Self::new(50, 3.0)
    }
}

impl AnomalyDetector {
    pub fn new(window_size: usize, threshold: f64) -> Self {
        Self {
            window_size: window_size.clamp(2, 10_000),
            threshold: if threshold.is_finite() && threshold > 0.0 {
                threshold
            } else {
                3.0
            },
            min_samples: 10,
            samples: std::sync::Mutex::new(std::collections::HashMap::new()),
        }
    }

    /// Record a sample and return true when it is anomalous relative to the
    /// samples already in the window. The window is size-bounded; old values
    /// fall off so the detector adapts to baseline drift.
    pub fn record(&self, metric: &str, value: f64) -> bool {
        if !value.is_finite() {
            return false;
        }
        let mut guard = self.samples.lock().unwrap();
        let window = guard
            .entry(metric.to_string())
            .or_insert_with(|| std::collections::VecDeque::with_capacity(self.window_size));
        let mut anomalous = false;
        if window.len() >= self.min_samples {
            let n = window.len() as f64;
            let mean = window.iter().sum::<f64>() / n;
            let variance = window
                .iter()
                .map(|sample| (sample - mean).powi(2))
                .sum::<f64>()
                / n;
            let std_dev = variance.sqrt();
            if std_dev > 0.0 {
                anomalous = (value - mean).abs() > self.threshold * std_dev;
            } else {
                anomalous = (value - mean).abs() > 1e-9;
            }
        }
        window.push_back(value);
        while window.len() > self.window_size {
            window.pop_front();
        }
        anomalous
    }

    pub fn samples(&self, metric: &str) -> Vec<f64> {
        self.samples
            .lock()
            .unwrap()
            .get(metric)
            .map(|window| window.iter().copied().collect())
            .unwrap_or_default()
    }

    pub fn reset(&self, metric: Option<&str>) {
        let mut guard = self.samples.lock().unwrap();
        match metric {
            Some(metric) => {
                guard.remove(metric);
            }
            None => guard.clear(),
        }
    }
}

#[cfg(test)]
mod anomaly_tests {
    use super::*;

    #[test]
    fn spike_is_anomalous_and_baseline_recovers() {
        let detector = AnomalyDetector::new(50, 3.0);
        for _ in 0..10 {
            assert!(!detector.record("login_latency_ms", 10.0));
        }
        assert!(detector.record("login_latency_ms", 50.0));
        for _ in 0..15 {
            assert!(!detector.record("login_latency_ms", 10.0));
        }
    }
}
