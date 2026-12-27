//! Outbound delivery port for OTP codes, magic links and security notices.

use std::sync::{Arc, Mutex};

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
