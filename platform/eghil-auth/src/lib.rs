//! # eghil-auth
//! Native authentication subsystem for EGHIL.
//!
//! It composes the framework's existing security primitives (`eghil-identity`,
//! `eghil-tokens`, `eghil-session`, `eghil-policy`, `eghil-http`) into a
//! production-grade auth service: accounts and passwords, email/phone
//! verification, OTP/magic links, TOTP and passkeys/WebAuthn, refresh-token
//! families with reuse detection, OIDC/OAuth 2.1 provider and relying party,
//! SAML 2.0 SP, SCIM 2.0 provisioning, deterministic risk assessment, and the
//! admin/wiring surface.
//!
//! The standalone `completeauthwithsso` package was a scaffold (mock tokens,
//! stub SAML/SCIM, placeholder password hashing and policy evaluation); this
//! crate implements the capabilities natively without importing its broken
//! implementations or its eleven duplicate dependency crates.

pub mod admin;
pub mod audit;
pub mod cache;
pub mod compliance;
pub mod config;
pub mod console;
pub mod enterprise;
pub mod error;
pub mod extensions;
pub mod flow;
pub mod jwt;
pub mod mfa;
pub mod mfa_service;
pub mod notifier;
pub mod oidc;
pub mod password_policy;
pub mod provider;
pub mod resilience;
pub mod risk;
pub mod routes;
pub mod saml;
pub mod scim;
pub mod service;
pub mod sharding;
pub mod store;
pub mod xml;

pub use admin::{OrganizationView, RoleView, SessionFamilyView, SubscriptionView};
pub use audit::{AuthAuditEvent, AuthAuditSink, InMemoryAuditSink, TracingAuditSink};
pub use cache::{AuthCache, CacheBackend};
pub use config::AuthConfig;
pub use enterprise::{AbacPolicy, PolicyCondition, TenantSettings, TenantView};
pub use error::{
    error_json, invalid_credentials, invalid_token, locked, rate_limited, status_for,
    AUTH_ACCOUNT_LOCKED, AUTH_RATE_LIMITED,
};
pub use extensions::{eval_expression, eval_simple, hmac_sha256_hex};
pub use jwt::{JwtAudience, JwtClaims, JwtEngine};
pub use mfa_service::{
    PasskeyDescriptor, PasskeyLoginOptions, PasskeyRegistrationOptions, PasskeyView, TotpConfirm,
    TotpSetup,
};
pub use notifier::{
    AuthNotifier, ChannelNotifier, CircuitBreaker, CircuitBreakerConfig, CircuitBreakerNotifier,
    HttpEmailProvider, HttpProviderConfig, HttpSmsProvider, MemoryNotifier, OutboundMessage,
    TracingNotifier,
};
pub use oidc::{verify_external_jwt, AuthorizeRequest, OidcClientView, TokenRequest};
pub use password_policy::PasswordPolicy;
pub use provider::{AuthProvider, AUTH_SERVICE_NAME};
pub use resilience::{retry_async, RetryConfig};
pub use risk::{LoginHistoryEntry, RiskAssessment, RiskContext, RiskEngine, RiskFactor, RiskLevel};
pub use service::{
    AuthComponents, AuthService, IssuedTokens, LoginOutcome, OtpRequestOutcome, OtpVerifyOutcome,
    PasswordResetRequestOutcome, RefreshedTokens, RegisterOutcome, RequestMeta, UserView,
};
pub use sharding::{ShardConfig, ShardManager};
pub use store::{AuthRecord, AuthStore, InMemoryAuthStore};
