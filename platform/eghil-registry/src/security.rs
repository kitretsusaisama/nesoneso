//! A0 API foundation contract metadata and boot-gate rules.
//!
//! Modules opting into the A0 contract (`[module] api_foundation = true`)
//! must declare security/wire metadata on every API-plane route. Legacy
//! manifests are untouched: absent the opt-in, the existing GRAPH-* gates
//! continue to apply exactly as before.

use serde::{Deserialize, Serialize};

use crate::{GraphViolation, ModuleManifest, RouteSpec};

/// Stable pattern for qualified capability names (§3.2).
pub fn capability_is_valid(value: &str) -> bool {
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_lowercase() || value.len() > 128 || !value.contains('.') {
        return false;
    }
    chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | ':' | '-'))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    Read,
    Create,
    Update,
    Delete,
    Transition,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TenantBinding {
    Required,
    Platform,
    #[serde(rename = "none")]
    Unbound,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CredentialClass {
    Session,
    Pat,
    ServiceAccount,
    JwtBearer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepUp {
    None,
    Sensitive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditClass {
    None,
    Mutation,
    Security,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IdempotencyClass {
    Required,
    Optional,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectRelationSpec {
    pub relation: String,
    pub resource_type: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BulkSpec {
    pub max_items: u32,
}

/// The closed anonymous allowlist for the API plane (§3.2). Public routes
/// outside this list are a `GRAPH-SEC-PUBLIC` boot error.
pub const ANONYMOUS_ALLOWLIST: &[(&str, &str)] = &[
    ("POST", "/api/v1/auth/login"),
    ("POST", "/api/v1/auth/password/forgot"),
    ("POST", "/api/v1/auth/password/reset"),
    ("POST", "/api/v1/auth/signup"),
    ("POST", "/api/v1/auth/email/verify/request"),
    ("POST", "/api/v1/auth/email/verify/complete"),
    ("POST", "/api/v1/auth/invitations/accept"),
    ("GET", "/.well-known/jwks.json"),
    ("GET", "/healthz"),
    ("GET", "/openapi.json"),
    ("GET", "/openapi/{module}.json"),
];

pub fn anonymous_allowed(method: &str, path: &str) -> bool {
    let method = method.to_ascii_uppercase();
    ANONYMOUS_ALLOWLIST.iter().any(|(m, p)| {
        *m == method
            && (*p == path || {
                // `/openapi/{module}.json` is a single path parameter segment.
                p.strip_suffix("/{module}.json").is_some_and(|prefix| {
                    path.strip_prefix(prefix)
                        .is_some_and(|tail| tail.ends_with(".json") && !tail.contains('/'))
                })
            })
    })
}

const SECURITY_MIDDLEWARE: &[&str] = &[
    "auth",
    "verified",
    "tenant",
    "csrf",
    "step-up",
    "throttle",
    "idempotency",
];

fn schema_ref_is_valid(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 256
        && !value.chars().any(char::is_whitespace)
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/' | ':' | '#'))
}

fn relation_is_valid(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

fn is_api_route(route: &RouteSpec) -> bool {
    !matches!(route.plane.as_deref(), Some("web"))
}

fn effective_capability(route: &RouteSpec) -> Option<String> {
    route.capability.as_ref().map(|cap| {
        if cap.contains('.') {
            cap.clone()
        } else {
            format!("{}.{}", route.operation, cap)
        }
    })
}

/// Validate one A0-contract manifest. Collects every violation (never
/// fail-fast) in the same shape as the other GRAPH-* gates.
pub fn validate_api_foundation(m: &ModuleManifest) -> Vec<GraphViolation> {
    let mut violations = Vec::new();
    if !m.module.api_foundation {
        return violations;
    }
    let mut push = |code: &str, message: String| {
        violations.push(GraphViolation {
            code: code.into(),
            message,
        });
    };
    for r in m.routes.iter().filter(|r| is_api_route(r)) {
        let key = format!("{} {} ({})", r.method.to_ascii_uppercase(), r.path, r.name.as_deref().unwrap_or("-"));
        let owner = format!("module {}: route {key}", m.name());

        if r.public && !anonymous_allowed(&r.method, &r.path) {
            push(
                "GRAPH-SEC-PUBLIC",
                format!("{owner}: public route is not in the closed anonymous allowlist"),
            );
        }

        let missing: Vec<&str> = [
            (r.effect.is_none(), "effect"),
            (r.tenant_binding.is_none(), "tenant_binding"),
            (r.step_up.is_none(), "step_up"),
            (r.audit.is_none(), "audit"),
            (r.response_schema.is_none(), "response_schema"),
            (r.credential_classes.is_empty() && r.tenant_binding != Some(TenantBinding::Unbound), "credential_classes"),
            (!r.public && r.capability.is_none(), "capability"),
        ]
        .into_iter()
        .filter_map(|(absent, name)| absent.then_some(name))
        .collect();
        if !missing.is_empty() {
            push(
                "GRAPH-SEC-METADATA",
                format!("{owner}: missing A0 metadata: {}", missing.join(", ")),
            );
        }

        if let Some(cap) = effective_capability(r) {
            if !capability_is_valid(&cap) {
                push(
                    "GRAPH-SEC-CAPABILITY",
                    format!("{owner}: capability {cap:?} fails the qualified capability pattern"),
                );
            }
            let declared = m.capabilities.contains_key(r.capability.as_deref().unwrap_or(""))
                || m.capabilities.contains_key(&cap)
                || m.capabilities.keys().any(|c| {
                    let qualified = if c.contains('.') { c.clone() } else { format!("{}.{}", m.name(), c) };
                    qualified == cap
                });
            if !declared {
                push(
                    "GRAPH-SEC-CAPABILITY",
                    format!("{owner}: capability {cap:?} is not in module {}'s capability catalogue", m.name()),
                );
            }
        }

        if let Some(excluded) = r
            .excluded_middleware
            .iter()
            .find(|entry| SECURITY_MIDDLEWARE.contains(&entry.to_ascii_lowercase().as_str()))
        {
            push(
                "GRAPH-SEC-MW-EXCLUDE",
                format!("{owner}: security middleware {excluded:?} may not be excluded"),
            );
        }

        if r.step_up == Some(StepUp::Sensitive) {
            let session_only = r.credential_classes == [CredentialClass::Session];
            if r.tenant_binding != Some(TenantBinding::Required) || !session_only {
                push(
                    "GRAPH-SEC-STEPUP",
                    format!("{owner}: step_up = sensitive requires tenant_binding = required and session-only credentials"),
                );
            }
        }

        let effect = r.effect;
        let audit = r.audit;
        if effect.is_some_and(|e| e != Effect::Read) && audit == Some(AuditClass::None) {
            push(
                "GRAPH-SEC-AUDIT",
                format!("{owner}: non-read effect must not declare audit = none"),
            );
        }
        if matches!(effect, Some(Effect::Create | Effect::Transition))
            && r.idempotency.unwrap_or(IdempotencyClass::None) == IdempotencyClass::None
        {
            push(
                "GRAPH-SEC-IDEM",
                format!("{owner}: create/transition effect requires idempotency = required or optional"),
            );
        }

        if let Some(schema) = &r.response_schema {
            if !schema_ref_is_valid(schema) {
                push(
                    "GRAPH-SEC-SCHEMA",
                    format!("{owner}: invalid response_schema reference {schema:?}"),
                );
            }
        }
        if let Some(schema) = &r.request_schema {
            if !schema_ref_is_valid(schema) {
                push(
                    "GRAPH-SEC-SCHEMA",
                    format!("{owner}: invalid request_schema reference {schema:?}"),
                );
            }
        }
        if let Some(relation) = &r.object_relation {
            if !relation_is_valid(&relation.relation) || !relation_is_valid(&relation.resource_type) {
                push(
                    "GRAPH-SEC-SCHEMA",
                    format!("{owner}: invalid object_relation descriptor"),
                );
            }
        }
        if let Some(bulk) = &r.bulk {
            if bulk.max_items == 0 || bulk.max_items > 100 {
                push(
                    "GRAPH-SEC-SCHEMA",
                    format!("{owner}: bulk.max_items must be in 1..=100"),
                );
            }
        }
    }
    violations
}

/// Plugin composition guard (§3.2 `GRAPH-SEC-PLUGIN`): every required port
/// must have exactly one adapter, and unknown ports refuse boot.
pub fn validate_plugin_bindings(
    required_ports: &[&str],
    registered: &[(&str, &str)],
) -> Vec<GraphViolation> {
    let mut violations = Vec::new();
    for port in required_ports {
        let count = registered.iter().filter(|(p, _)| p == port).count();
        if count != 1 {
            violations.push(GraphViolation {
                code: "GRAPH-SEC-PLUGIN".into(),
                message: format!("required port {port:?} has {count} registered adapters (expected exactly 1)"),
            });
        }
    }
    for (port, _) in registered {
        if !required_ports.contains(port) {
            violations.push(GraphViolation {
                code: "GRAPH-SEC-PLUGIN".into(),
                message: format!("adapter targets unknown port {port:?}"),
            });
        }
    }
    violations
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PlatformGraph;

    fn base_manifest(route: &str) -> ModuleManifest {
        let raw = format!(
            r#"
[module]
name = "authz"
api = 1
api_foundation = true

[capabilities]
check = {{ profile = "READ", inputs = [] }}
create = {{ profile = "COMMAND", inputs = [] }}

[[routes]]
{route}
"#
        );
        ModuleManifest::from_toml(&raw).expect("manifest parses")
    }

    const VALID_READ: &str = r#"
method = "POST"
path = "/api/v1/authz/check"
operation = "check"
capability = "check"
effect = "read"
tenant_binding = "required"
credential_classes = ["session", "pat", "service_account"]
step_up = "none"
audit = "none"
idempotency = "none"
response_schema = "schema:authz.check.response"
"#;

    #[test]
    fn valid_a0_route_compiles() {
        let m = base_manifest(VALID_READ);
        assert!(validate_api_foundation(&m).is_empty());
        PlatformGraph::compile(vec![m]).expect("valid A0 manifest compiles");
    }

    #[test]
    fn missing_metadata_is_refused() {
        let m = base_manifest(
            r#"
method = "GET"
path = "/api/v1/authz/check"
operation = "check"
capability = "check"
"#,
        );
        let v = PlatformGraph::compile(vec![m]).unwrap_err();
        assert!(v.iter().any(|x| x.code == "GRAPH-SEC-METADATA"), "{v:?}");
    }

    #[test]
    fn public_route_must_be_allowlisted() {
        let mut m = base_manifest(VALID_READ);
        m.routes[0].public = true;
        let v = validate_api_foundation(&m);
        assert!(v.iter().any(|x| x.code == "GRAPH-SEC-PUBLIC"), "{v:?}");
        let allowed = base_manifest(
            r#"
method = "POST"
path = "/api/v1/auth/login"
operation = "check"
capability = "check"
effect = "read"
tenant_binding = "none"
step_up = "none"
audit = "none"
idempotency = "none"
response_schema = "schema:auth.login.response"
public = true
"#,
        );
        assert!(validate_api_foundation(&allowed).is_empty());
    }

    #[test]
    fn capability_pattern_and_catalogue_are_checked() {
        let mut m = base_manifest(VALID_READ);
        m.routes[0].capability = Some("Missing".into());
        let v = validate_api_foundation(&m);
        assert!(v.iter().any(|x| x.code == "GRAPH-SEC-CAPABILITY"), "{v:?}");
    }

    #[test]
    fn security_middleware_exclusion_is_refused() {
        let mut m = base_manifest(VALID_READ);
        m.routes[0].excluded_middleware.push("auth".into());
        let v = validate_api_foundation(&m);
        assert!(v.iter().any(|x| x.code == "GRAPH-SEC-MW-EXCLUDE"), "{v:?}");
    }

    #[test]
    fn step_up_requires_session_only() {
        let mut m = base_manifest(VALID_READ);
        m.routes[0].step_up = Some(StepUp::Sensitive);
        m.routes[0].credential_classes = vec![CredentialClass::Session, CredentialClass::Pat];
        let v = validate_api_foundation(&m);
        assert!(v.iter().any(|x| x.code == "GRAPH-SEC-STEPUP"), "{v:?}");
    }

    #[test]
    fn mutation_audit_and_idempotency_are_required() {
        let mut m = base_manifest(
            r#"
method = "POST"
path = "/api/v1/authz/check"
operation = "create"
capability = "create"
effect = "create"
tenant_binding = "required"
credential_classes = ["session"]
step_up = "none"
audit = "none"
idempotency = "none"
response_schema = "schema:authz.create.response"
"#,
        );
        let v = validate_api_foundation(&m);
        assert!(v.iter().any(|x| x.code == "GRAPH-SEC-AUDIT"), "{v:?}");
        assert!(v.iter().any(|x| x.code == "GRAPH-SEC-IDEM"), "{v:?}");
        m.routes[0].audit = Some(AuditClass::Mutation);
        m.routes[0].idempotency = Some(IdempotencyClass::Required);
        assert!(validate_api_foundation(&m).is_empty());
    }

    #[test]
    fn invalid_schema_reference_is_refused() {
        let mut m = base_manifest(VALID_READ);
        m.routes[0].response_schema = Some("not a schema".into());
        let v = validate_api_foundation(&m);
        assert!(v.iter().any(|x| x.code == "GRAPH-SEC-SCHEMA"), "{v:?}");
    }

    #[test]
    fn plugin_bindings_require_exactly_one_adapter() {
        let missing = validate_plugin_bindings(&["authz", "storage"], &[("authz", "local")]);
        assert!(missing.iter().any(|v| v.code == "GRAPH-SEC-PLUGIN"));
        let extra = validate_plugin_bindings(&["authz"], &[("authz", "local"), ("other", "local")]);
        assert!(extra.iter().any(|v| v.code == "GRAPH-SEC-PLUGIN"));
        assert!(validate_plugin_bindings(&["authz"], &[("authz", "local")]).is_empty());
    }
}
