//! Persistence contract re-exported from `eghil-auth-contract`.
//!
//! The contract lives in its own data-class crate so adapters can implement
//! `AuthStore` without depending on HTTP/routes or the enterprise auth crate.

pub use eghil_auth_contract::{AuthRecord, AuthStore, InMemoryAuthStore};
