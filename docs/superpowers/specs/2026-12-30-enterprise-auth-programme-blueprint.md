# EGHIL Enterprise Auth Programme — Blueprint

**Document class:** Programme design blueprint
**Date:** 2026-12-30
**Status:** DESIGN — approved for specification; implementation not started
**Scope:** Multi-tenant, multi-role identity, authorization, credentials, APIs, federation, and enterprise isolation for EGHIL as an API-only enterprise application backend.
**First implementation spec:** [`2026-12-30-api-foundation-guards-design.md`](2026-12-30-api-foundation-guards-design.md) (workstream A0)

---

## 1. Purpose

Define the target architecture, bounded contexts, plug-in boundaries, guard stack, and delivery order for production-grade authentication, authorization, and tenant management in EGHIL. There is no admin UI in this programme; every capability is exposed as an API, callable by an external UI, CLI, or service.

### 1.1 Positioning

All three identity positions are in scope:

1. **B2B tenant SSO** — each customer tenant configures its own identity provider; employees authenticate at the tenant IdP (OIDC, SAML 2.0, or directory sync).
2. **B2C self-service** — end users sign up directly, verify email, enrol MFA, and can create their own tenant.
3. **EGHIL as IdP for applications** — customer applications authenticate through EGHIL using an asymmetric OIDC issuer with per-tenant path issuer URLs.

### 1.2 Federation and provisioning protocols

- OIDC Relying Party with discovery, authorization code + PKCE (S256), state/nonce, remote JWKS refresh, RP-initiated logout.
- SAML 2.0 Service Provider.
- SCIM 2.0 provisioning (Users, Groups, PATCH, Bulk, filtering, ETags, discovery endpoints).
- LDAP/AD directory sync.

### 1.3 Persistence backends

- PostgreSQL, MySQL, and Redis are the supported backends and already have production adapters.
- SQLite is **dev/edge single-tenant only**. It has no row-level security; its isolation ceiling is documented and it must never be offered as a multi-tenant backend.
- No MongoDB or SQL Server adapter is in this programme.

---

## 2. Decision log

Every decision below was resolved during design research; specs must not silently change one.

| Area | Decision |
|---|---|
| Positioning | All three: B2B tenant SSO, B2C self-service, EGHIL as IdP for apps |
| Protocols | OIDC RP, SAML 2.0 SP, SCIM 2.0, LDAP/AD sync |
| Administration | HTTP JSON API with OpenAPI and CLI parity; no admin UI |
| First-operator bootstrap | Offline `eghil bootstrap` CLI; no HTTP bootstrap endpoint |
| Enrollment | Invitations, B2C signup with self-service org creation, domain join requests, existing-principal multi-tenant invite acceptance |
| Email verification | Required for password signup; invitation acceptance and IdP-verified claims satisfy it |
| Roles | Built-in tenant role templates (`owner`, `admin`, `member`, `viewer`) plus custom roles |
| Authorization model | Hybrid RBAC + ABAC + ReBAC in one revision-pinned decision |
| ReBAC storage | Platform-defined relation schema declared in module manifests; relation tuples stored in existing tenant-scoped SQL tables |
| MFA authenticators | TOTP, WebAuthn/passkeys, email OTP, recovery codes |
| MFA policy | Tenant policy `optional \| privileged \| required`; step-up on sensitive identity actions only (default TTL 600 seconds) |
| Credential invalidation | Per-principal `auth_epoch` bumped in the same transaction as credential changes |
| Assurance | NIST 800-63-4 AAL2 baseline; AAL3 profile available for privileged roles |
| Machine credentials | Scoped PATs, API keys, and service accounts with ability scopes, expiry, rotation, revocation |
| Token security | OIDC asymmetric JWKS (EdDSA/PS256/ES256); DPoP/mTLS sender-constrained tokens; RFC 8693 token exchange with actor/`act` claims |
| Issuer URLs | Per-tenant path issuer |
| Architecture cut | Bounded-context crates with ports; existing stores and pools reused as driven adapters |
| Plug-in boundary | Compile-time adapter crates behind ports; sandboxed WASM only for tenant-defined extensions with no credential/storage access |
| Tenant isolation | Pooled PostgreSQL RLS default; dedicated schema/database tier; region pinning; BYOK/HYOK; per-tenant backup/restore/offboarding |
| Change-based CI | Nx-style affected build/test graph over the Cargo workspace |
| Delivery | Programme blueprint plus A0 API foundation spec first; A1 identity core next |

---

## 3. Research basis

External practice applied in this blueprint:

- **Deny by default, least privilege, server-side per-object and per-action checks, ABAC/ReBAC preferred over pure RBAC for multi-tenant fine-grained decisions** — [OWASP Authorization Cheat Sheet](https://cheatsheetseries.owasp.org/cheatsheets/Authorization_Cheat_Sheet.html).
- **API risks**: object-level authorization (BOLA, API1), broken authentication (API2), property-level authorization (API3), unrestricted resource consumption (API4), function-level authorization (API5), sensitive business flows (API6) — [OWASP API Security Top 10 2023](https://api-security.owasp.org/editions/2023/en/0x11-t10).
- **Relationship-based authorization**: tuples `(user, relation, object)`, usersets, CEL conditions, store-level isolation, explicit consistency — [OpenFGA concepts](https://openfga.dev/docs/concepts).
- **Authenticator assurance**: AAL1/AAL2/AAL3 requirements and reauthentication timeouts (AAL2 ≤24 h overall / ≤1 h inactivity; AAL3 ≤12 h / ≤15 min, hardware non-exportable keys, syncable authenticators prohibited) — [NIST SP 800-63-4](https://pages.nist.gov/800-63-4/sp800-63b.html).
- **OAuth 2.1**: PKCE mandatory, implicit and password grants removed, exact redirect URI matching, sender-constrained tokens recommended — [OAuth 2.1 draft](https://datatracker.ietf.org/doc/draft-ietf-oauth-v2-1/).
- **FAPI 2.0**: PAR mandatory, PKCE S256, authorization codes ≤60 s, `private_key_jwt` or mTLS client authentication, only sender-constrained access tokens, PS256/ES256/EdDSA — [FAPI 2.0 Security Profile](https://openid.net/specs/fapi-security-profile-2_0-final.html).
- **Delegation**: RFC 8693 token exchange with `subject_token`/`actor_token`, `act` claim and delegation chains; access control uses top-level claims and the current actor — [RFC 8693](https://www.rfc-editor.org/rfc/rfc8693.html).
- **Provisioning**: SCIM 2.0 protocol, PATCH, Bulk, filtering, ETag/If-Match, discovery — [RFC 7644](https://www.rfc-editor.org/rfc/rfc7644.html).
- **Hexagonal architecture**: domain core isolated behind purposeful ports; substitutable driving and driven adapters; dependency inversion — [Alistair Cockburn, Hexagonal Architecture](https://alistair.cockburn.us/hexagonal-architecture/).
- **Affected/delta CI**: change-based project/task selection with declared inputs/outputs and caching — [Nx affected](https://nx.dev/features/ci-features/affected).
- **Multi-tenant data isolation**: shared database with tenant key/RLS versus schemas versus dedicated databases; deployment stamps, noisy-neighbor considerations, data residency, BYOK and crypto-agility, per-tenant backup/restore/offboarding; table-per-tenant and per-tenant column customization are antipatterns — [Azure multitenant storage approaches](https://learn.microsoft.com/en-us/azure/architecture/guide/multitenant/approaches/storage-data), [AWS SaaS Architecture Fundamentals](https://docs.aws.amazon.com/whitepapers/latest/saas-architecture-fundamentals/saas-architecture-fundamentals.html).

---

## 4. Current repository state

What the programme builds on (source anchors verified in this tree):

| Area | Existing anchors | Gap |
|---|---|---|
| Tenancy | `platform/eghil-tenancy/src/lib.rs` (`TenantService::authorize_execution`, `TenantStore`, `PlanPolicy`, `TenantScope`); `docs/refactor/P1/TENANCY-ALL-TO-ALL-MASTER-PLAN.md` T-01..T-20; PG RLS in `database/rls/`, `database/roles.sql`, `TenantGuardedPool` in `crates/adapters/src/database/postgres/mod.rs`; MySQL schema pools | Master plan execution marked `NOT_RUN`; no placement/tier, region, BYOK, offboarding |
| Identity | `platform/eghil-identity/src/lib.rs` (principals, memberships, Argon2, `generate_otp_code` at `:232`, `otp_matches`); `platform/eghil-identity/src/store.rs` (`PrincipalStore`, `CredentialStore`, `MembershipStore`); `platform/eghil-identity/src/authorization.rs:259` (`AuthorizationGrantStore`) | No invitations, MFA factors, auth epoch, bootstrap, admin routes |
| Sessions | `platform/eghil-sessions/src/lib.rs` (opaque IDs, CSRF, rotate, durable adapters) | No MFA/step-up binding, no auth-epoch check |
| Tokens | `platform/eghil-tokens/src/lib.rs` (`TokenPurpose`, single-use consumption, PKCE S256); `jwt_revocation.rs`, `seal.rs`, `reset.rs` | No `Invitation`/`Bootstrap` purposes; HS256-only host JWT |
| Authorization | `platform/eghil-policies/src/lib.rs:116,233` (`PolicyEngine::decide`); `crates/platform-services/src/identity/authorization.rs:19-21` (`identity.roles.manage`, `identity.capabilities.grant`, `identity.roles.assign`); `platform/eghil-elevation/src/lib.rs`; `eghil-scopes` | No relationship tuples, no object/field-level checks, no decision API |
| Federation | `crates/platform-services/src/identity/federation.rs` (local Ed25519 compact-JWS verifier and group mapping) | No OIDC/SAML/SCIM/LDAP flows |
| OAuth2 server | `examples/app-oauth2/src/lib.rs` (clients, authorize/token/revoke, PKCE, refresh) | Example only; no asymmetric OIDC issuer |
| Delegation | `crates/platform-services/src/identity/delegation.rs` (attenuated, tenant-scoped grant chains) | No verified issuer API or actor-claim bridge |
| API edge | `platform/eghil-registry/src/lib.rs:261` (`RouteSpec` with capability/version/deprecated/sunset/middleware); `platform/eghil-http/src/error_render.rs` (problem+json, opt-in at `platform/eghil-configuration/src/lib.rs:474`); `platform/eghil-http/src/pagination.rs`; `platform/eghil-engine/src/idempotency.rs`; KF11 ETag/CAS; `automation/eghil-codegen/src/openapi.rs:253` | No unified contract metadata, boot gate, or foundation for all APIs |
| Guards | `scripts/kf09_identity_guard.py`, `scripts/kf11_ingress_guard.py`, `scripts/kf10_tenant_guard.py`, `scripts/kf23_source_guard.py`, `xtask` dep-rules | No manifest security-metadata gate, no API foundation guard, no affected graph |
| Known blockers | `docs/engineering/KF09_IDENTITY_AUTH_DELEGATION_CLOSURE.md` §3 (bootstrap, enrollment, federation login, atomic reset, MFA policy, revocation retention, live qualification) | Addressed by workstreams below |

---

## 5. Architecture

### 5.1 Bounded contexts (hexagonal)

| Context | Domain (pure, no I/O) | Ports (owned by application) | Driven adapters | Driving adapters | Workstream |
|---|---|---|---|---|---|
| Identity | Principal, Credential, Authenticator, Session, AuthEpoch, AssuranceLevel, RecoveryCode | `PrincipalRepository`, `CredentialStore`, `AuthenticatorPort`, `SessionStore`, `AuthEpochRepository` | PG/MySQL/Redis stores, WebAuthn verifier (`webauthn-rs`), TOTP, SMTP OTP, existing `eghil-identity` hash primitives | HTTP identity module, CLI | A1, A3 |
| Tenancy | Tenant, Membership, Invitation, JoinRequest, SecurityPolicy, PlacementTier, Region, KeyRef | `TenantRepository`, `MembershipRepository`, `InvitationStore`, `JoinRequestStore`, `PlacementPort`, `TenantKeyPort` | PG/MySQL tenant pools, dedicated DB/schema router, KMS/BYOK envelope keys, `eghil-tenancy` | HTTP tenancy/admin module, bootstrap CLI | A1, D |
| Authorization | Role, CapabilityGrant, Condition, RelationshipTuple, RelationSchema, Decision, Elevation, Delegation | `AuthorizationGrantStore`, `RelationshipStore`, `PolicyDecisionPort`, `AuthorizationRevisionPort` | Existing durable grant stores, new tenant-scoped tuple tables, `PolicyEngine` hybrid evaluator | HTTP authz/admin modules, `authz.check` callers | A2 |
| Federation | IdPConnection, ExternalIdentity, GroupMapping, ScimResource | `IdentityProviderPort`, `ScimProvisioningPort`, `DirectorySyncPort` | OIDC RP, SAML 2.0 SP, SCIM 2.0, LDAP/AD adapters | HTTP federation endpoints, SCIM endpoints | B |
| Issuer | OauthClient, Grant, Consent, SigningKey | `TokenIssuerPort`, `SigningKeyPort`, `ClientRegistry` | Asymmetric JWKS signers (EdDSA/PS256/ES256), OIDC discovery, PAR, introspection | `/oauth/*` and discovery endpoints | C |
| Audit | AuditEvent, DeltaRecord | `AuditSink`, `OutboxPort` | Append-only PG/MySQL tables, outbox, SIEM/webhook sinks | Engine commit path | A0, F |
| API edge | Operation metadata, Problem, Page, Precondition | `OperationHandler`, `ManifestGate`, `DecisionPort` | HTTP module routes, `eghil call` CLI, OpenAPI emitter | Manifest loader, boot gate | A0 |

Shared kernel identifiers (`TenantId`, `PrincipalId`) live in kernel types; contexts communicate through explicit ports and events, not shared mutable tables. Tenant context is carried only by the sealed `ExecutionContext` and verified host attestation; request metadata never becomes authority.

### 5.2 Plug-in rule

- Security-critical adapters are **compile-time crates behind port traits**, selected at the composition root via configuration/features. No dynamic library loading and no runtime plugin code on authentication, authorization, token, or storage paths.
- Each port grants only capability-scoped operations (no raw database, no raw credential access).
- Sandboxed WASM extensions are permitted **only** for tenant-defined customization (attribute mappings, condition helpers) with fuel/memory/timeout budgets matching the existing `eghil-wasm` manifest fields (`max_memory_mb`, `max_fuel`, `execution_timeout_ms`), and with no access to credentials, tokens, or storage.
- New provider = new adapter crate implementing an existing port, wired in the composition root; no fork of the identity module.

### 5.3 Tenant isolation model

| Tier | Mechanism | Use |
|---|---|---|
| Pooled (default) | Shared PostgreSQL database, `tenant_id` column, `FORCE ROW LEVEL SECURITY`, restrictive policies, `TenantGuardedPool` GUC verification, DB roles without `BYPASSRLS`; MySQL per-tenant schema + predicates | Standard tenants |
| Dedicated | Tenant placement row routes to dedicated PostgreSQL schema or dedicated database; migration fan-out and per-tenant migration version tracking | Enterprise compliance, noisy-neighbor, per-tenant restore |
| Region | Tenant pinned to a region/deployment stamp; regional endpoints and issuer; no cross-region movement | Data residency |
| BYOK/HYOK | Per-tenant envelope data-encryption key wrapped by a tenant-controlled KEK; rotation rewraps DEKs without re-encrypting business data; algorithm inventory | Customer-managed keys, crypto-agility |
| Lifecycle | Per-tenant backup/restore, retention/purge, export/DSAR, offboarding with audit | Enterprise lifecycle |

No table-per-tenant and no per-tenant column customization. SQLite remains dev/edge single-tenant only.

---

## 6. Workstreams

| ID | Workstream | Scope | Depends on | Primary evidence |
|---|---|---|---|---|
| **A0** | Enterprise API foundation + guard stack | Operation metadata and boot gate; RFC 9457 errors; list/cursor contract; versioning/deprecation; idempotency; ETag/If-Match; bulk and async operation resource; credential-class declarations; authorization decision API contract; observability; runtime OpenAPI; G0–G6 guard scaffolding; first vertical proof | — | Boot-gate tests, negative guard tests, guard script, spec acceptance list |
| **A1** | Identity core + authorization admin APIs | Offline bootstrap; invitations; B2C signup + self-service org; domain join requests; existing-user multi-tenant invite; email verification; TOTP/WebAuthn/email OTP/recovery codes; tenant MFA policy; step-up; per-principal auth epoch; role templates + custom roles; member/role/grant admin APIs; session list/revoke | A0 | Unit/race tests, RLS cross-tenant tests, live PG/MySQL/Redis suites |
| **A2** | Hybrid authorization | Platform-declared relation schema in module manifests; tenant-scoped tuple tables with RLS/tenant predicates; object-level and field-level decisions; `authz.check`/`batch`/`explain`/`effective`/`permissions`; revision-pinned evaluation and cache invalidation | A1 | Policy property tests, relation-graph tests, decision API conformance |
| **A3** | Credentials and assurance | Scoped PAT/API keys, service accounts, rotation/revocation; AAL2 baseline and AAL3 profile enforcement per tenant/role; DPoP and mTLS sender-constrained token binding; RFC 8693 token exchange with `act` claims | A0–A2 | Binding tests, assurance policy tests, token exchange tests |
| **B** | Federation | OIDC RP with discovery/code+PKCE/state+nonce/JWKS rotation/logout; SAML 2.0 SP; SCIM 2.0; LDAP/AD sync; account linking, JIT provisioning, group→role mapping, federated logout, assurance from IdP claims | A1–A2 | Conformance fixtures, signed-token tests, SCIM protocol tests |
| **C** | EGHIL as OIDC Provider | Promote `examples/app-oauth2`; asymmetric JWKS issuer per-tenant path; discovery, authorize, token, userinfo, introspection, revocation; PAR; PKCE; client credentials; DPoP/mTLS; consent; client registry | A1–A3 | OIDC conformance, token tests, JWKS rotation |
| **D** | Enterprise persistence tiers | Placement/routing, dedicated schema/DB tier, migration fan-out, region pinning, BYOK/HYOK envelope encryption, per-tenant backup/restore/export/offboarding; SQLite dev/edge ceiling documented | A1 | Placement routing tests, key rotation tests, migration parity, restore/offboarding runbooks |
| **E** | Nx-style affected graph | `cargo metadata` crate/module graph with declared inputs/outputs, git diff selection, caching; `xtask affected` runs fmt/clippy/test/guards for affected packages and dependents; fail-closed on stale graph | parallel after A0 | Affected-selection unit tests, CI gate proof |
| **F** | Qualification and guard matrix | Live PG/MySQL/Redis suites, race/fuzz/property tests, SCIM/OIDC/SAML conformance, load/rate-limit qualification, compliance evidence (SOC 2/ISO 27001-ready audit and retention), guard→test→evidence matrix | all | Recorded qualification runs |
| **G** | App-facing integration | Framework auth middleware/helpers for EGHIL apps, generated typed OpenAPI clients, token introspection client, identity event/webhook subscriptions (signed delivery, retries, dead-letter) | A0–C | Integration tests, client generation checks |

Delivery order: **A0 → A1 → A2 → A3 → B → C → D → F**, with **E** parallel after A0 and **G** after A0/C as needed.

---

## 7. Guard architecture

Guards are enforced mechanically, not by convention. Every guard has an enforcement point and a fail-closed outcome.

| Layer | Guard | Enforcement point | Failure |
|---|---|---|---|
| **G0 compile-time** | Unforgeable authority types; capability newtype; compile-fail tests for forged `Deserialize`/`Default`; crate dependency rules via `cargo xtask dep-rules`; port traits expose only capability-scoped APIs | Rust type system, workspace rules | Compile/lint failure |
| **G1 boot-time** | Every route declares operation, capability (or closed public allowlist), tenant binding, allowed credential classes, step-up level, idempotency, audit class, response schema; capability exists in catalogue; security middleware cannot be excluded; relation schemas valid; plugin registrations complete | Manifest loader / composition root | Process refuses to boot (`GRAPH-*`) |
| **G2 request pipeline** | Fixed order: correlation → HTTP admission → authentication (live principal, membership, auth epoch) → verified tenant binding → hybrid authorization (capability + condition + relationship; deny on error/stale) → object-level check → field-level allowlist → step-up freshness → CSRF/origin for cookies → rate limit + quota → validation budgets → idempotency claim → handler in tenant transaction → audit + outbox commit → response render | HTTP edge + engine + module handlers | 401/403/404/412/428/429/503 fail closed |
| **G3 data** | `FORCE ROW LEVEL SECURITY`, restrictive + permissive policies, tenant-composite foreign keys, CHECK constraints, partial unique indexes, immutability triggers, roles without `BYPASSRLS`, `TenantGuardedPool` GUC verification, MySQL schema + predicate parity, placement pin check, key-reference check, reversible migration-pair parity | Database DDL, migrations, guarded pools | Transaction abort; migration refusal |
| **G4 credentials** | Argon2 parameters; auth epoch bump in credential transaction; hashed-only tokens; atomic single-use redemption; constant-time compare; anti-enumeration responses; dummy-hash timing equalisation; Redis lockout/throttle; session fixation rotation; cookie flags; CSRF; TOTP replay guard; WebAuthn sign-counter check; recovery-code single use; DPoP/mTLS binding; `act` top-level rules; AAL2/AAL3 reauth timeouts | Auth services, middleware, stores | Deny/invalidate |
| **G5 static/CI** | Extend `kf09_identity_guard.py`; new API foundation guard for manifest metadata, public allowlist, OpenAPI/manifest agreement, migration parity and RLS coverage, no tenant-from-header, step-up/audit declarations, forbidden middleware exclusions; compile-fail suites; affected-graph gate | CI / `justfile` / `xtask` | CI red, no merge |
| **G6 test/qualification** | One negative test per guard; policy property tests; race tests (reset-vs-login, invite double-accept); fuzz parsers; cross-tenant leak tests; live PG/MySQL/Redis suites; SCIM/OIDC/SAML conformance; guard→test→evidence matrix | Test suites, qualification runs | Release blocked |

G1-G6 are specified concretely in the A0 spec; each later workstream adds its own controls to the same matrix.

---

## 8. Credentials and assurance

- **Interactive:** sessions with server-side state; passkeys/WebAuthn, TOTP, email OTP, recovery codes; password + Argon2; auth epoch; session listing/revocation.
- **Machine:** PATs and API keys with ability scopes, expiry, prefix identification, rotation, revocation; service accounts using client-credentials-style tokens bound to tenant scope and operation allowlists.
- **Binding:** DPoP and/or mTLS sender-constrained tokens per OAuth 2.1/FAPI 2.0; `client_secret_jwt`/`private_key_jwt` client authentication; authorization codes ≤60 seconds; PAR for the issuer.
- **Delegation:** RFC 8693 token exchange with `subject_token`/`actor_token`; `act` claim and nested chains; access control uses top-level claims and the current actor; existing tenant-scoped delegation grant chains bind to these claims.
- **Assurance:** AAL2 baseline (phishing-resistant option offered, replay resistance, ≤24 h overall / ≤1 h inactivity reauth). AAL3 profile for privileged roles (hardware-backed non-exportable keys, phishing- and replay-resistant authenticators, ≤12 h / ≤15 min reauth, syncable authenticators refused). Tenant policy selects the required assurance per role or capability; step-up freshness defaults to 600 seconds for sensitive identity actions.

---

## 9. API surface principles

All APIs (identity, authorization, tenancy, federation, issuer, app integration) are built on the A0 foundation:

- API-only; no HTML views; CORS allowlist for SPA/mobile clients; cookie-session + CSRF or bearer credentials.
- Machine-readable operation metadata in module manifests; OpenAPI generated at build and served at runtime.
- RFC 9457 `application/problem+json` with stable type URIs and machine codes for the API plane.
- Cursor-first list contract with bounded limits and allowlisted filters/sorts.
- Required `Idempotency-Key` on unsafe creates/state transitions, replay of original responses, fingerprint conflict detection.
- ETag/`If-Match` optimistic concurrency on mutable resources (412/428).
- Bounded bulk endpoints and `202` async operation resources with status/cancel/expiry backed by durable jobs/outbox.
- Authorization decision API (`check`, `batch`, `explain`, `effective`, `permissions`) carrying the authorization revision.
- Correlation/trace IDs, rate-limit headers, structured audit events through the outbox.

---

## 10. Non-goals and deferred items

- Admin UI, server-rendered views, or console UX in this programme; the console remains a thin client of the API.
- MongoDB and SQL Server persistence adapters.
- Multi-tenant use of SQLite.
- Runtime dynamic loading of native auth plugins (only sandboxed WASM tenant extensions).
- Table-per-tenant or per-tenant schema column customization.
- Exactly-once delivery of external side effects (outbox + idempotent consumers only).

---

## 11. Acceptance of the programme

A workstream is accepted when its spec's acceptance criteria are met, its guard additions appear in the guard matrix with a negative test, and the relevant live-backend qualification is recorded. Static guard success alone is not acceptance (`docs/engineering/KF09_IDENTITY_AUTH_DELEGATION_CLOSURE.md` §5).

Open risk register for the programme:

| Risk | Mitigation |
|---|---|
| Legacy routes use the envelope, not problem+json | New API plane uses problem+json; migration of legacy routes is separate and not a hidden requirement of A0 |
| Idempotency replay happens after model binding (KF11 gap) | A0 spec requires replay-before-binding resolution for new operations |
| RLS/tenant isolation depends on every new table carrying policy | G3 migration gate refuses a tenant table without RLS/tenant predicate |
| `auth_epoch` is only useful if read in the same transaction as credential verification | A1 spec requires epoch check on every hydration and atomic bump |
| ReBAC and RBAC drift into two sources of truth | A2 evaluates both inside one `PolicyEngine` decision at one revision |
| Compile-time plug-ins require rebuilding for new providers | Accepted trade-off; out-of-process adapters are a later, separately guarded addition |
| Nx-style affected selection can miss implicit dependencies | Declared inputs/outputs are validated; unknown dependency = run everything |

---

## 12. References

- [OWASP Authorization Cheat Sheet](https://cheatsheetseries.owasp.org/cheatsheets/Authorization_Cheat_Sheet.html)
- [OWASP API Security Top 10 2023](https://api-security.owasp.org/editions/2023/en/0x11-t10)
- [OpenFGA concepts](https://openfga.dev/docs/concepts)
- [NIST SP 800-63-4](https://pages.nist.gov/800-63-4/sp800-63b.html)
- [OAuth 2.1 draft](https://datatracker.ietf.org/doc/draft-ietf-oauth-v2-1/)
- [FAPI 2.0 Security Profile](https://openid.net/specs/fapi-security-profile-2_0-final.html)
- [RFC 8693 OAuth 2.0 Token Exchange](https://www.rfc-editor.org/rfc/rfc8693.html)
- [RFC 7644 SCIM 2.0 Protocol](https://www.rfc-editor.org/rfc/rfc7644.html)
- [Alistair Cockburn, Hexagonal Architecture](https://alistair.cockburn.us/hexagonal-architecture/)
- [Nx affected](https://nx.dev/features/ci-features/affected)
- [Azure multitenant storage approaches](https://learn.microsoft.com/en-us/azure/architecture/guide/multitenant/approaches/storage-data)
- [AWS SaaS Architecture Fundamentals](https://docs.aws.amazon.com/whitepapers/latest/saas-architecture-fundamentals/saas-architecture-fundamentals.html)

**Next document:** [`2026-12-30-api-foundation-guards-design.md`](2026-12-30-api-foundation-guards-design.md)
