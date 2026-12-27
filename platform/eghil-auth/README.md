# eghil-auth

Native EGHIL authentication, authorization, SSO, provisioning, compliance and
extension subsystem. It replaces the standalone `completeauthwithsso` scaffold
with real implementations on top of the framework's shared security primitives
(`eghil-identity`, `eghil-tokens`, `eghil-session`, `eghil-policy`, `eghil-http`,
`ring`, `sha2`, `reqwest`) — no parallel mock stack or extra crypto library.

## Capability matrix

| Area | Implemented |
| --- | --- |
| Accounts | Argon2id passwords, email/phone verification, profile/lazy registration, magic links, OTP (email/SMS), REST and stateful `/auth/flow/*` engine (with lazy `set_password` upgrade) |
| Password policy | Tenant overrides, max/min length, character classes, common/custom dictionary, personal info, repeated/sequential rejection, strength meter, history, min/max age, lockout, presets (`basic`, `enterprise`, `high_security`, `compliance`) |
| MFA | TOTP (RFC 6238) + recovery codes, passkeys/WebAuthn registration & assertions, adaptive risk-step-up, MFA tickets |
| OIDC/OAuth 2.1 | Discovery, JWKS, authorization code + PKCE, implicit/hybrid (`token`, `id_token`, `id_token token`), client credentials, refresh, revocation, RFC 7662 introspection, dynamic client registration, RP login/callback |
| SAML 2.0 | SP metadata, AuthnRequest, ACS XMLDSig verification, SP-initiated and opt-in IdP-initiated SSO, SLO start/response, replay and clock-skew protection |
| SCIM 2.0 | Users/Groups CRUD, filtering, PATCH, pagination, schema/service-provider/resource-type discovery, bounded Bulk with `bulkId` and `failOnErrors`, tenant-scoped bearer tokens |
| Sessions | Rotated refresh-token families with reuse detection, session fingerprints/IP/UA/device metadata, concurrent-session caps, own-session management, login activity, trusted devices, sudo mode |
| Tenant/RBAC/ABAC | Tenant lifecycle (create/suspend/activate/delete), settings/branding/email templates, custom domains + TXT verification, orgs/subscriptions, RBAC roles with hierarchy/expiry/dynamic domain assignment, ABAC policy engine + simulation |
| Security/observability | ES256 JWT key rotation with retained JWKS keys, global token-bucket rate gate + auth-flow attempt guards, request IDs + security headers, L1/L2 multi-level cache with admin diagnostics/invalidation, retry/backoff helper, deterministic risk engine, rolling Z-score anomaly detector, counters/gauges (JSON + Prometheus), security posture, consistent-hash shard router |
| Compliance | Hash-chained immutable audit events, chain verification, retention purge, PII masking, JSON/NDJSON/CSV/CEF export, GDPR export and sudo-gated erasure |
| Extensions | Safe expression hooks (pre/post login/register/password change), per-tenant HMAC-signed webhooks with retries + delivery log, GraphQL endpoint with introspection and complexity limits |
| DX | OpenAPI 3.0 document (`/api-docs/openapi.json`), Swagger UI (`/swagger-ui`), server-rendered admin console (`/admin/*`, session-guarded, prefix-aware), TypeScript SDK (`sdk/typescript`) |
| Delivery | HTTP SMS/email relay providers, channel router, failure-count circuit breaker with cooldown |

## Host wiring

The host demo mounts the native router under `/v1` (`examples/eghil-host-demo/src/auth_routes.rs`),
persists records through the Postgres/MySQL `AuthStore` adapters when a database
is configured, and falls back to the in-memory store in degraded boots.
Every router handler shares the host's `PrincipalStore`, `CredentialStore`,
`MembershipStore`, `TokenService`, sessions and policy engine.

## Tests

- `cargo test -p eghil-auth-contract -p eghil-auth` — unit + HTTP integration
  suites (`http_auth`, `http_flows`, `admin_scim_oidc`, `passkey`, `parity`).
- `cargo test -p eghil-host-demo --test native_auth_wiring` — host `/v1` wiring,
  discovery, sessions, SCIM, OpenAPI and prefixed admin console.
- `target/debug/xtask.exe dep-rules`, `surface`, `unsafe-inventory` — dependency
  class, facade surface and unsafe gates.
