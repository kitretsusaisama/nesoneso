//! Lifecycle provider publishing the native auth service to a framework host.
//!
//! Applications built with `Eghil::with_provider(AuthProvider::new(service))`
//! can resolve the same `AuthService` from the booted `ServiceRegistry`:
//! `host.registry().get::<AuthService>()`.

use std::sync::Arc;

use eghil_lifecycle::{BootError, Phase, Provider, ServiceRegistry};

use crate::service::AuthService;

/// Registry name under which the service is published.
pub const AUTH_SERVICE_NAME: &str = "platform.auth";

/// Lifecycle provider for `eghil-auth`.
#[derive(Clone)]
pub struct AuthProvider {
    service: AuthService,
}

impl AuthProvider {
    pub fn new(service: AuthService) -> Self {
        Self { service }
    }

    pub fn service(&self) -> &AuthService {
        &self.service
    }
}

impl Provider for AuthProvider {
    fn name(&self) -> &str {
        AUTH_SERVICE_NAME
    }

    fn phase(&self) -> Phase {
        Phase::Platform
    }

    fn init(&self, registry: &mut ServiceRegistry) -> Result<(), BootError> {
        registry
            .insert(AUTH_SERVICE_NAME, Arc::new(self.service.clone()))
            .map_err(|error| BootError::ProviderFailed {
                provider: AUTH_SERVICE_NAME.to_string(),
                source: error.to_string(),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AuthComponents, AuthConfig, InMemoryAuthStore};
    use eghil_foundation::TenantId;
    use eghil_identity::{
        InMemoryCredentialStore, InMemoryMembershipStore, InMemoryPrincipalStore,
    };
    use eghil_tokens::{InMemoryTokenStore, TokenService};

    #[test]
    fn provider_publishes_the_auth_service() {
        let service = AuthService::new(AuthComponents::new(
            AuthConfig::default(),
            InMemoryAuthStore::shared(),
            Arc::new(InMemoryPrincipalStore::new()),
            Arc::new(InMemoryCredentialStore::new()),
            Arc::new(InMemoryMembershipStore::new()),
            Arc::new(TokenService::new(Arc::new(InMemoryTokenStore::new()))),
        ))
        .expect("auth service builds");
        let provider = AuthProvider::new(service.clone());
        assert_eq!(provider.name(), AUTH_SERVICE_NAME);
        assert_eq!(provider.phase(), Phase::Platform);
        let mut registry = ServiceRegistry::new();
        provider.init(&mut registry).expect("provider initializes");
        let resolved = registry.get::<AuthService>().expect("service is published");
        assert_eq!(resolved.config().issuer, service.config().issuer);
        let _ = TenantId::new();
        assert_eq!(
            registry.lifetime_of::<AuthService>().unwrap(),
            eghil_lifecycle::ServiceLifetime::Application
        );
    }
}
