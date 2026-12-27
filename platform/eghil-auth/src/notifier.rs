//! Outbound delivery port for OTP codes, magic links and security notices.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use eghil_foundation::AppError;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "channel", rename_all = "snake_case")]
pub enum OutboundMessage {
    Email {
        to: String,
        subject: String,
        body: String,
    },
    Sms {
        to: String,
        body: String,
    },
}

impl OutboundMessage {
    pub fn recipient(&self) -> &str {
        match self {
            Self::Email { to, .. } | Self::Sms { to, .. } => to,
        }
    }
}

/// Delivery port. Implementations must not log the message body (it contains
/// one-time credentials).
pub trait AuthNotifier: Send + Sync {
    fn send(&self, message: OutboundMessage) -> Result<(), AppError>;
}

/// Logs the envelope only; the body is never logged. Development fallback.
pub struct TracingNotifier;

impl AuthNotifier for TracingNotifier {
    fn send(&self, message: OutboundMessage) -> Result<(), AppError> {
        tracing::info!(
            target: "eghil::auth::notify",
            channel = match message {
                OutboundMessage::Email { .. } => "email",
                OutboundMessage::Sms { .. } => "sms",
            },
            "auth message queued (body redacted)"
        );
        Ok(())
    }
}

/// Captures messages for tests and dev harnesses.
#[derive(Default)]
pub struct MemoryNotifier {
    messages: Mutex<Vec<OutboundMessage>>,
}

impl MemoryNotifier {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn shared() -> Arc<Self> {
        Arc::new(Self::new())
    }

    pub fn messages(&self) -> Vec<OutboundMessage> {
        self.messages.lock().unwrap().clone()
    }

    pub fn last_body(&self) -> Option<String> {
        self.messages
            .lock()
            .unwrap()
            .last()
            .map(|message| match message {
                OutboundMessage::Email { body, .. } | OutboundMessage::Sms { body, .. } => {
                    body.clone()
                }
            })
    }

    pub fn clear(&self) {
        self.messages.lock().unwrap().clear();
    }
}

impl AuthNotifier for MemoryNotifier {
    fn send(&self, message: OutboundMessage) -> Result<(), AppError> {
        let mut messages = self.messages.lock().unwrap();
        if messages.len() >= 10_000 {
            messages.remove(0);
        }
        messages.push(message);
        Ok(())
    }
}

impl<T: AuthNotifier + ?Sized> AuthNotifier for Arc<T> {
    fn send(&self, message: OutboundMessage) -> Result<(), AppError> {
        (**self).send(message)
    }
}

// ------------------------------------------------------------ HTTP providers

/// Configuration shared by HTTP OTP/email relay providers.
#[derive(Debug, Clone)]
pub struct HttpProviderConfig {
    pub endpoint: String,
    pub bearer_token: Option<String>,
    pub timeout_secs: u64,
}

impl HttpProviderConfig {
    pub fn new(
        endpoint: impl Into<String>,
        bearer_token: Option<String>,
    ) -> Result<Self, AppError> {
        let endpoint = endpoint.into();
        crate::oidc::validate_external_url(&endpoint)?;
        if bearer_token.as_deref().is_some_and(|token| {
            token.is_empty() || token.len() > 4096 || token.chars().any(char::is_control)
        }) {
            return Err(AppError::validation(
                "HTTP provider bearer token is invalid",
            ));
        }
        Ok(Self {
            endpoint,
            bearer_token,
            timeout_secs: 10,
        })
    }
}

fn provider_client(timeout_secs: u64) -> Result<reqwest::blocking::Client, AppError> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(timeout_secs.clamp(1, 60)))
        .build()
        .map_err(|_| AppError::internal("HTTP notifier client initialization failed"))
}

fn post_provider(
    client: &reqwest::blocking::Client,
    config: &HttpProviderConfig,
    payload: &serde_json::Value,
    service: &'static str,
) -> Result<(), AppError> {
    let mut request = client
        .post(&config.endpoint)
        .header("User-Agent", "eghil-auth-otp/1.0")
        .json(payload);
    if let Some(token) = &config.bearer_token {
        request = request.header("Authorization", format!("Bearer {token}"));
    }
    let response = request
        .send()
        .map_err(|error| AppError::external(service, error.to_string()))?;
    if !response.status().is_success() {
        return Err(AppError::external(
            service,
            format!("provider returned HTTP {}", response.status().as_u16()),
        ));
    }
    Ok(())
}

/// Generic HTTPS SMS gateway (Firebase/MessageBird-style JSON gateway).
pub struct HttpSmsProvider {
    config: HttpProviderConfig,
    client: reqwest::blocking::Client,
}

impl HttpSmsProvider {
    pub fn new(config: HttpProviderConfig) -> Result<Self, AppError> {
        let client = provider_client(config.timeout_secs)?;
        Ok(Self { config, client })
    }
}

impl AuthNotifier for HttpSmsProvider {
    fn send(&self, message: OutboundMessage) -> Result<(), AppError> {
        let OutboundMessage::Sms { to, body } = message else {
            return Err(AppError::validation(
                "SMS provider only accepts SMS messages",
            ));
        };
        post_provider(
            &self.client,
            &self.config,
            &serde_json::json!({ "to": to, "message": body }),
            "sms",
        )
    }
}

/// Generic HTTPS transactional email relay. No message body is logged here;
/// the gateway is responsible for delivery and retention controls.
pub struct HttpEmailProvider {
    config: HttpProviderConfig,
    from: String,
    client: reqwest::blocking::Client,
}

impl HttpEmailProvider {
    pub fn new(config: HttpProviderConfig, from: impl Into<String>) -> Result<Self, AppError> {
        let from = from.into();
        if from.trim().is_empty() || from.len() > 320 || from.chars().any(char::is_control) {
            return Err(AppError::validation(
                "email provider from address is invalid",
            ));
        }
        let client = provider_client(config.timeout_secs)?;
        Ok(Self {
            config,
            from,
            client,
        })
    }
}

impl AuthNotifier for HttpEmailProvider {
    fn send(&self, message: OutboundMessage) -> Result<(), AppError> {
        let OutboundMessage::Email { to, subject, body } = message else {
            return Err(AppError::validation(
                "email provider only accepts email messages",
            ));
        };
        post_provider(
            &self.client,
            &self.config,
            &serde_json::json!({ "from": self.from, "to": to, "subject": subject, "body": body }),
            "email",
        )
    }
}

// ----------------------------------------------------------- circuit breaker

#[derive(Debug, Clone)]
pub struct CircuitBreakerConfig {
    pub failure_threshold: u32,
    pub cooldown: Duration,
}

impl Default for CircuitBreakerConfig {
    fn default() -> Self {
        Self {
            failure_threshold: 5,
            cooldown: Duration::from_secs(30),
        }
    }
}

#[derive(Debug)]
struct BreakerState {
    consecutive_failures: u32,
    open_until: Option<std::time::Instant>,
    total_failures: u64,
    total_successes: u64,
}

/// Classic failure-count circuit breaker protecting the OTP/SMS/email path
/// from cascading provider outages. Opens after N consecutive failures and
/// allows a probe half-open after the cooldown.
pub struct CircuitBreaker {
    config: CircuitBreakerConfig,
    state: Mutex<BreakerState>,
}

impl CircuitBreaker {
    pub fn new(config: CircuitBreakerConfig) -> Self {
        if config.failure_threshold == 0 {
            return Self {
                config: CircuitBreakerConfig {
                    failure_threshold: 1,
                    ..config
                },
                state: Mutex::new(BreakerState {
                    consecutive_failures: 0,
                    open_until: None,
                    total_failures: 0,
                    total_successes: 0,
                }),
            };
        }
        Self {
            config,
            state: Mutex::new(BreakerState {
                consecutive_failures: 0,
                open_until: None,
                total_failures: 0,
                total_successes: 0,
            }),
        }
    }

    pub fn allow_request(&self) -> bool {
        let state = self.state.lock().unwrap();
        match state.open_until {
            Some(until) => std::time::Instant::now() >= until,
            None => true,
        }
    }

    pub fn record_success(&self) {
        let mut state = self.state.lock().unwrap();
        state.consecutive_failures = 0;
        state.open_until = None;
        state.total_successes = state.total_successes.saturating_add(1);
    }

    pub fn record_failure(&self) {
        let mut state = self.state.lock().unwrap();
        state.consecutive_failures = state.consecutive_failures.saturating_add(1);
        state.total_failures = state.total_failures.saturating_add(1);
        if state.consecutive_failures >= self.config.failure_threshold {
            state.open_until = Some(std::time::Instant::now() + self.config.cooldown);
        }
    }

    pub fn is_open(&self) -> bool {
        self.state
            .lock()
            .unwrap()
            .open_until
            .is_some_and(|until| std::time::Instant::now() < until)
    }

    pub fn snapshot(&self) -> serde_json::Value {
        let state = self.state.lock().unwrap();
        serde_json::json!({
            "open": state.open_until.is_some_and(|until| std::time::Instant::now() < until),
            "consecutive_failures": state.consecutive_failures,
            "total_failures": state.total_failures,
            "total_successes": state.total_successes,
            "failure_threshold": self.config.failure_threshold,
            "cooldown_secs": self.config.cooldown.as_secs(),
        })
    }
}

/// Wraps any notifier with a circuit breaker. When open, calls fail fast with
/// a retryable external error instead of hammering the provider.
pub struct CircuitBreakerNotifier {
    inner: Arc<dyn AuthNotifier>,
    breaker: Arc<CircuitBreaker>,
}

impl CircuitBreakerNotifier {
    pub fn new(inner: Arc<dyn AuthNotifier>, breaker: Arc<CircuitBreaker>) -> Self {
        Self { inner, breaker }
    }

    pub fn breaker(&self) -> &Arc<CircuitBreaker> {
        &self.breaker
    }
}

impl AuthNotifier for CircuitBreakerNotifier {
    fn send(&self, message: OutboundMessage) -> Result<(), AppError> {
        if !self.breaker.allow_request() {
            return Err(AppError::external(
                "auth-otp",
                "circuit breaker open for OTP delivery provider",
            ));
        }
        match self.inner.send(message) {
            Ok(()) => {
                self.breaker.record_success();
                Ok(())
            }
            Err(error) => {
                self.breaker.record_failure();
                Err(error)
            }
        }
    }
}

/// Routes email and SMS to independent providers.
pub struct ChannelNotifier {
    email: Option<Arc<dyn AuthNotifier>>,
    sms: Option<Arc<dyn AuthNotifier>>,
}

impl ChannelNotifier {
    pub fn new(email: Option<Arc<dyn AuthNotifier>>, sms: Option<Arc<dyn AuthNotifier>>) -> Self {
        Self { email, sms }
    }
}

impl AuthNotifier for ChannelNotifier {
    fn send(&self, message: OutboundMessage) -> Result<(), AppError> {
        match &message {
            OutboundMessage::Email { .. } => match &self.email {
                Some(provider) => provider.send(message),
                None => Err(AppError::external("email", "email provider not configured")),
            },
            OutboundMessage::Sms { .. } => match &self.sms {
                Some(provider) => provider.send(message),
                None => Err(AppError::external("sms", "SMS provider not configured")),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Failing;
    impl AuthNotifier for Failing {
        fn send(&self, _message: OutboundMessage) -> Result<(), AppError> {
            Err(AppError::external("test", "provider down"))
        }
    }

    #[test]
    fn circuit_breaker_opens_and_fails_fast() {
        let breaker = Arc::new(CircuitBreaker::new(CircuitBreakerConfig {
            failure_threshold: 2,
            cooldown: Duration::from_secs(60),
        }));
        let notifier = CircuitBreakerNotifier::new(Arc::new(Failing), breaker.clone());
        let message = || OutboundMessage::Sms {
            to: "+15551234567".into(),
            body: "123456".into(),
        };
        assert!(notifier.send(message()).is_err());
        assert!(!breaker.is_open());
        assert!(notifier.send(message()).is_err());
        assert!(breaker.is_open());
        assert!(!breaker.allow_request());
        let snapshot = breaker.snapshot();
        assert_eq!(snapshot["total_failures"], 2);
    }

    #[test]
    fn http_sms_provider_posts_signed_request() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buffer = [0u8; 8192];
            let size = stream.read(&mut buffer).unwrap_or(0);
            let request = String::from_utf8_lossy(&buffer[..size]).to_string();
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}")
                .unwrap();
            request
        });
        let config =
            HttpProviderConfig::new(format!("http://{addr}/send"), Some("provider-token".into()))
                .unwrap();
        let provider = HttpSmsProvider::new(config).unwrap();
        provider
            .send(OutboundMessage::Sms {
                to: "+15551234567".into(),
                body: "Your code is 123456".into(),
            })
            .unwrap();
        let request = server.join().unwrap();
        assert!(request.contains("POST /send"), "{request}");
        assert!(request.contains("Bearer provider-token"), "{request}");
        assert!(request.contains("+15551234567"), "{request}");
    }

    #[test]
    fn provider_config_validation() {
        assert!(
            HttpProviderConfig::new("https://sms.example.com/send", Some("tok".into())).is_ok()
        );
        assert!(HttpProviderConfig::new("http://sms.example.com/send", None).is_err());
        assert!(
            HttpProviderConfig::new("https://sms.example.com/send", Some("bad\ntoken".into()))
                .is_err()
        );
    }
}
