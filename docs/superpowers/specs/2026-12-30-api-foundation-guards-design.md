# EGHIL Enterprise API Foundation and Guard Stack (Workstream A0) — Design Spec

**Document class:** Implementation design spec
**Date:** 2026-12-30
**Status:** DESIGN — approved for planning; implementation not started
**Programme blueprint:** [`2026-12-30-enterprise-auth-programme-blueprint.md`](2026-12-30-enterprise-auth-programme-blueprint.md)
**Scope:** Workstream A0 — the API contract layer and guard stack every EGHIL enterprise API inherits.

---

## 1. Purpose

A0 makes "enterprise API" a mechanical contract rather than per-handler convention. Every route in the new API plane declares its security and wire metadata in the module manifest; a boot-time gate refuses mis-declared routes; requests traverse one fixed guard pipeline; and static, migration, and test guards enforce the same rules in CI.

A0 is API-only. There is no HTML view, admin UI, or presentation layer in this workstream.

### 1.1 In scope

1. Operation metadata and the boot-time manifest gate (G1).
2. Error contract using RFC 9457 `application/problem+json`.
3. Response/list contract with cursor pagination and allowlisted filter/sort.
4. Versioning and deprecation/sunset contract.
5. Idempotency contract, including replay-before-binding.
6. Optimistic concurrency with ETag/`If-Match`.
7. Bounded bulk operations and the `202` async operation resource.
8. Credential-class declarations and enforcement hooks.
9. Authorization decision API contract for the existing `PolicyEngine`.
10. Observability contract.
11. Runtime OpenAPI and `eghil call` parity.
12. Guard scaffolding G0-G6 with the first vertical proof.

### 1.2 Explicitly out of scope

- Identity bootstrap, invitations, signup, MFA, auth epoch, role/member/role-grant CRUD beyond the A0 proof route (workstream A1).
- ReBAC relation schema, tuple storage, or hybrid relation evaluation (A2).
- Federation (OIDC/SAML/SCIM/LDAP), the OIDC issuer, persistence tier routing/BYOK, affected-graph tooling, app SDKs, and the admin UI (B, C, D, E, G).
- Migrating legacy routes from the existing envelope to `problem+json`. Legacy routes keep their current envelope; the new API plane adopts `problem+json`.

---

## 2. Existing anchors

| Piece | Anchor | A0 treatment |
|---|---|---|
| Route manifest | `platform/eghil-registry/src/lib.rs:261` `RouteSpec` | Extend with required security/wire metadata; boot gate validates |
| Problem rendering | `platform/eghil-http/src/error_render.rs`; opt-in config `platform/eghil-configuration/src/lib.rs:474` | API plane always renders `problem+json`; legacy opt-in unchanged |
| Pagination | `platform/eghil-http/src/pagination.rs` (`MAX_PER_PAGE = 100`, signed `Cursor`) | Adopt as the list contract; add cursor binding and filter/sort allowlist |
| Idempotency | `platform/eghil-engine/src/idempotency.rs`, `engine.rs` | Required on mutating operations; resolve the KF11 replay-before-binding gap |
| Conditional requests | KF11 ETag/CAS path (`platform/eghil-http/src/cache.rs`, `docs/engineering/KF11_HTTP_API_INGRESS_IMPLEMENTATION.md`) | Generalise to all versioned resources |
| OpenAPI | `automation/eghil-codegen/src/openapi.rs:253` `emit_openapi` | Include new metadata and problem schemas; runtime endpoint |
| Authorization | `platform/eghil-policies/src/lib.rs:116,233` (`PolicyEngine::decide`), `PolicyAuthz`; `platform/eghil-identity/src/authorization.rs:259` | Decision API wraps this engine; A2 adds relation terms |
| Admin service | `crates/platform-services/src/identity/authorization.rs:19-23` (`AuthorizationAdministrationService`, capabilities `identity.roles.manage`, `identity.capabilities.grant`, `identity.roles.assign`) | Read-only proof route in A0 |
| Guards | `scripts/kf09_identity_guard.py`, `scripts/kf10_tenant_guard.py`, `scripts/kf11_ingress_guard.py`, `scripts/kf23_source_guard.py`, `xtask` dep-rules | Extend existing guards; add the API foundation guard |
| Tenant data | `database/migrations/20260819000001_foundation.sql`, `database/migrations/20261122000004_kf09_authorization_grants.sql`, `database/rls/`, `database/roles.sql` | New migration gate rule set; no new tenant tables in A0 unless required by a proof |

---

## 3. Contract layer

### 3.1 Operation metadata

Every route in a module manifest on the API plane declares the existing fields plus:

| Field | Values | Meaning |
|---|---|---|
| `effect` | `read \| create \| update \| delete \| transition` | State effect; `read` routes are safe and non-mutating |
| `tenant_binding` | `required \| platform \| none` | `required` means the operation executes under a verified tenant context; `platform` means the platform plane; `none` only for public allowlisted operations |
| `credential_classes` | subset of `session, pat, service_account, jwt_bearer` | Classes allowed to call the operation; empty only when `tenant_binding = none` |
| `step_up` | `none \| sensitive` | `sensitive` requires a fresh MFA assertion from an interactive session |
| `audit` | `none \| mutation \| security` | `mutation` required for every non-read effect; `security` for credential/role/grant/session events |
| `idempotency` | `required \| optional \| none` | `required` for every `create`/`transition` that is not naturally idempotent by key; `none` allowed for `read` |
| `request_schema` / `response_schema` | schema reference | Declared JSON schema used for validation and OpenAPI generation; responses are allowlisted |
| `object_relation` | optional relation descriptor | Reserved for A2 ReBAC object-level checks; A0 validates the syntax and passes it through |
| `rate_limit` | named bucket from the middleware catalog | Existing `throttle:<group>` middleware remains, but the named bucket is also declared here |

`response_schema` is mandatory for the API plane. Unknown metadata values, missing required fields, or capability names not present in the declared capability catalogue are boot errors.

### 3.2 Boot gate rules (G1)

The process refuses to start when any of the following holds; each maps to a stable boot error code:

| Code | Condition |
|---|---|
| `GRAPH-SEC-METADATA` | A non-public API-plane route is missing `capability`, `tenant_binding`, `credential_classes`, `step_up`, `audit`, `effect`, or `response_schema` |
| `GRAPH-SEC-PUBLIC` | `public = true` on a route whose operation is not in the closed anonymous allowlist |
| `GRAPH-SEC-CAPABILITY` | Declared capability is not in the manifest capability catalogue or fails the capability pattern (`^[a-z][a-z0-9._:-]{0,127}$`, must contain `.`) |
| `GRAPH-SEC-MW-EXCLUDE` | `excluded_middleware` names `auth`, `verified`, `tenant`, `csrf`, `step-up`, `throttle`, or `idempotency` |
| `GRAPH-SEC-STEPUP` | `step_up = sensitive` without `tenant_binding = required` and `credential_classes` limited to `session` |
| `GRAPH-SEC-AUDIT` | Non-read effect with `audit = none` |
| `GRAPH-SEC-IDEM` | `create`/`transition` effect with `idempotency = none` |
| `GRAPH-SEC-SCHEMA` | Missing or invalid request/response schema reference |
| `GRAPH-SEC-PLUGIN` | A composition-root plugin registration is incomplete or targets an unknown port |

The closed anonymous allowlist for the API plane is: login, password reset request/complete, signup, email verification request/complete, invitation acceptance, JWKS discovery, health, and the OpenAPI document when explicitly configured public. OAuth2 issuer endpoints (`/oauth/token`, `/oauth/revoke`, `/oauth/introspect`) are **not** anonymous: they are client-authenticated with their own dedicated credential check and are not covered by session/PAT metadata. Every allowlist entry has a fixed operation name and an owning module; adding an entry is a reviewed code change.

### 3.3 Error contract

- Content type: `application/problem+json` on every API-plane error, independent of the legacy `http.problem_json` setting.
- Body fields: `type` (stable URI `urn:eghil:problem:<code>`), `title`, `status`, `detail` (safe, human-readable, no internal identifiers or stack traces), `instance` (request path), `code` (machine code matching the type suffix), `trace_id`, and `errors` (array of `{pointer, code, detail}`) for validation failures.
- Status and code mapping is deterministic from `AppError` variants. Fixed semantics:

| Status | Code family | Rule |
|---|---|---|
| 400 | `malformed_request`, `invalid_cursor`, `unsupported_media_type` | Syntax/contract failures |
| 401 | `unauthenticated`, `session_stale`, `token_invalid` | Missing/invalid/stale credential |
| 403 | `forbidden`, `step_up_required`, `credential_class_not_allowed` | Authenticated caller lacks the capability, step-up freshness, or credential class |
| 404 | `not_found` | Missing resource or resource outside the caller's tenant/relation scope; existence is never disclosed across tenants |
| 409 | `idempotency_conflict`, `idempotency_in_progress`, `state_conflict` | Key reuse with a different payload or concurrent claim |
| 412 / 428 | `precondition_failed` / `precondition_required` | `If-Match` stale / missing on a versioned mutation |
| 422 | `validation_failed` | Payload validation with `errors[].pointer` |
| 429 | `rate_limited` | Includes a `Retry-After` header |
| 503 | `service_unavailable` | Dependency failure, fail-closed |

- Deny-on-evaluation-error: any authorization/policy/tenant evaluation error returns 403/401/503, never allow.
- Errors never leak whether an email, principal, or tenant exists: enumeration-sensitive operations return identical bodies and statuses for "does not exist" and "no permission" and use the existing dummy-hash timing equalisation.

### 3.4 Envelope, list, filter, and sort contract

- Single resource: `{ "data": <resource>, "meta": { "request_id": "..." } }`.
- List: `{ "data": [ ... ], "meta": { "next_cursor": "..." | null, "has_more": bool, "total": <int, only when requested and allowed> }, "links": { "self": "...", "next": "..." | null } }`.
- Query parameters: `limit` (1..=100, default 25), `cursor` (opaque signed token from `pagination::Cursor`), `total` (`true` only when declared), `sort` (comma-separated allowlisted fields, `-field` descending), and `filter.<field>` whose value grammar is `<op>:<value>` with `<op>` one of `eq`, `gt`, `gte`, `lt`, `lte`, `in` (comma-separated values for `in`); omitting the op defaults to `eq` (for example `filter.status=eq:active`). Unknown field, unknown operator, or malformed value = 400 `validation_failed`.
- Cursors are bound to tenant, principal, operation, filter digest, sort, and the deterministic tie-breaker `(created_at, id)`. A cursor with a mismatched binding or invalid signature returns 400 `invalid_cursor`.
- `total` is opt-in and only computed for operations declaring it; it is never a default expensive count.
- Response DTOs are explicit allowlists (`response_schema`); unexpected internal fields are not serialisable.

### 3.5 Versioning and lifecycle

- Every API-plane route declares `version` (initial `v1`).
- Within a major version changes are additive only: new optional response fields, new endpoints, new optional query parameters. Clients must ignore unknown response fields.
- A breaking change requires a new route version; both versions coexist until the old one is retired.
- Deprecation requires `deprecated = true` with an RFC 8594 `Sunset` HTTP-date (existing manifest rule). Responses carry `Deprecation: true` and `Sunset: <date>`; operations remain functional until the sunset date.

### 3.6 Idempotency contract

- `Idempotency-Key` header: 1..=128 characters from `[A-Za-z0-9._:-]`; required on operations with `idempotency = required`; missing or malformed → 400 `validation_failed` with pointer `header/Idempotency-Key`.
- Scope: `(tenant_id, authenticated_principal_id, operation, key)`. Fingerprint: SHA-256 over canonical JSON of body, path parameters, query parameters, and the server-validated `If-Match` precondition; volatile host-resolved bindings are excluded.
- Completed replay returns the original status, body, and contract headers with `Idempotent-Replayed: true`.
- Same key with a different fingerprint → 409 `idempotency_conflict`.
- A concurrent claim still in progress → 409 `idempotency_in_progress` with `Retry-After`.
- Failed transactions roll back with the business transaction; a separate token-fenced abandon removes only the still-reserved claim owned by the attempt.
- Receipt retention: 24 hours by default, bounded cleanup; cleanup never removes a claim still within its lease.
- **Replay-before-binding:** the idempotency lookup and completed-receipt replay happen before resource/model binding so that a same-key retry whose resource was hard-deleted still receives the original response instead of 404. Binding occurs only after the gate decides to execute fresh work.
- Existing SQL transactional receipt semantics (KF11) are reused; no second idempotency store is introduced.

### 3.7 Preconditions and concurrency

- Versioned resources return a strong `ETag` in the existing `"kr1.<revision>.<digest>"` family; the digest binds model, resource identity, and revision.
- `PUT`, `PATCH`, and `DELETE` on versioned resources require exactly one strong `If-Match` tag. Missing → 428 `precondition_required`; stale → 412 `precondition_failed`; weak/multiple/malformed → 400.
- The handler passes the original revision into the atomic store update (`ModelRuntime::update_if_version` or the operation's repository CAS). The store predicate is the final authority; no read-modify-write without a revision predicate.
- Same-key replay is served by the idempotency gate before precondition evaluation, so a retry after a successful mutation returns the original response rather than 412.
- `GET` may accept `If-None-Match` and return 304 without a body.

### 3.8 Bulk and async operations

**Bulk**
- Bulk operations are opt-in per operation via manifest metadata `bulk: { max_items }`, capped at 100 items.
- Non-atomic batch: items are processed independently; response is 200 with `data: [{index, status, data? , error?}]` where each error is an inline problem object. A failed item does not roll back other items.
- Atomic mode is available only when the operation declares `atomic_supported = true` and the request sets `mode=atomic`; the whole batch commits in one tenant transaction and the response is all-or-nothing.
- Each item inherits the parent request's authentication, tenant binding, capability, credential class, and audit; per-item capability checks still run for object-level checks.

**Async operation resource**
- Operations declaring `async_supported = true` accept `Prefer: respond-async` (or are always async). A successful acceptance returns `202 Accepted` with `Location: /operations/{id}` and body `{ "data": { "id", "status", "operation", "created_at", "expires_at", "links": { "self", "result"? } } }`.
- `GET /operations/{id}` returns the operation state: `queued | running | succeeded | failed | cancelled | expired`, optional `progress`, `result` link when succeeded, and a problem object when failed. The route declares capability `core.operations.read` (seeded into built-in role templates in A1; no implicit membership grant).
- `DELETE /operations/{id}` requests cancellation when the operation declares `cancellable = true`; otherwise 409 `state_conflict`. It declares capability `core.operations.cancel`.
- Operation creation uses the idempotency contract: the same key returns the same operation resource.
- Work is executed by the existing durable jobs/outbox machinery with fenced claims; terminal states are written in a fenced transaction.
- An operation is visible only to the tenant and principal that created it unless the caller holds an administrative capability declared for that operation.
- Terminal operation records expire after `expires_at` (default 24 hours) and are purged by a scheduled sweep.

### 3.9 Credential classes

- Every API-plane operation declares its allowed `credential_classes`; the pipeline rejects a disallowed class with 403 `credential_class_not_allowed`.
- `session` is the interactive cookie session and is the only class allowed the step-up assertion.
- `pat` and `service_account` carry ability scopes; their effective abilities intersect the operation's required capability. They can never satisfy a `step_up = sensitive` operation.
- `jwt_bearer` is the existing inbound JWT profile (later replaced/extended by asymmetric issuer profiles in A3/C).
- Unknown credential class names in a manifest are boot errors (`GRAPH-SEC-METADATA`).
- Revoked, expired, or wrong-tenant credentials fail at authentication, before authorization.

### 3.10 Authorization decision API

Endpoints in the authorization module (API plane, authenticated, tenant-bound):

| Operation | Contract |
|---|---|
| `POST /authz/check` | Body: `{ "principal_id"?: id, "capability", "resource"?: { "type", "id" }, "context"?: object }`. Defaults to the caller; another principal requires `identity.permissions.read`. Returns `{ "allowed": bool, "revision": u64 }`. |
| `POST /authz/batch` | Up to 100 checks; returns per-item `{ index, allowed, revision }` evaluated against the same snapshot revision. |
| `POST /authz/explain` | Returns the decision plus matched roles, direct/role grants, conditions, relations (from A2 onward), the deny reason, `revision`, and snapshot age. Self or `identity.permissions.read`. |
| `GET /authz/effective` | Effective capabilities for the caller in the tenant, with scope paths and earliest expiry; another principal requires `identity.permissions.read`. |
| `GET /authz/permissions` | Permission catalogue derived from module manifest capabilities and reserved `identity.*` capabilities. |

- All responses include `X-Authz-Revision: <revision>` and an `ETag` derived from the revision; clients may cache decisions only against that revision.
- Manifest capabilities: self-scoped endpoints declare `identity.authz.read` (seeded into built-in role templates in A1; no implicit membership grant); reading or explaining another principal additionally requires `identity.permissions.read`.
- Decisions fail closed on evaluation error or stale snapshot (`stale_snapshot_error`); `explain` never returns allow with an error state.
- A0 implements these over the existing `PolicyEngine::decide` and hydrated `AccessSnapshot`; A2 extends the same contract with relationship terms without changing wire shapes.

### 3.11 Observability

- Accept `X-Request-Id` when it matches `^[A-Za-z0-9._:-]{1,128}$`; otherwise generate one. Echo it on every response and include it in `meta.request_id`, problems (`trace_id`), audit records, and logs.
- Propagate W3C `traceparent` when present; never trust client-supplied tenant/principal metadata.
- Rate-limited responses include `Retry-After`; throttling responses also expose `RateLimit-Limit`, `RateLimit-Remaining`, and `RateLimit-Reset` headers on the API plane.
- Per-operation counters for requests, status classes, authorization denials by code, latency, and idempotent replays. No credentials, raw tokens, emails, or request bodies in logs.
- Audit events for mutations carry request id, actor, tenant, operation, target, and outcome.

### 3.12 Discovery and CLI parity

- Runtime OpenAPI: `GET /openapi.json` (aggregate) and `GET /openapi/<module>.json`. Public only when `http.openapi_public` is enabled (default off in staging/production); otherwise requires an authenticated member.
- The emitted document must include operation metadata, problem schemas, pagination, idempotency headers, ETag/`If-Match`, 401/403/404/409/412/428/429 responses, and deprecation metadata; it must match the manifest route inventory exactly.
- `eghil call <operation>` invokes the same handler through the same boot-validated metadata, capability checks, credential-class checks, and tenant binding. Step-up-sensitive operations return `step_up_required` unless invoked with a valid interactive step-up assertion; the CLI cannot bypass step-up.

---

## 4. Guard stack

### 4.1 G0 — compile-time

- Authority types are unforgeable: private fields, crate-private mint/constructors, no public `Deserialize` or `Default`. This includes the verified execution context, verified tenant/principal projections, capability grants, and decision results. `DEEP-R5-AUTH.md` records `VerifiedPrincipal` as having public fields (`crates/runtime/src/serving/mod.rs`); A0 seals it behind accessors and adds compile-fail suites covering serde forging, struct literal construction, and default construction.
- Capability names are a validated newtype enforcing the existing pattern and requiring a `.` separator.
- New bounded-context crates are added to the explicit workspace `members` list (governance rule) and covered by `cargo xtask dep-rules`; context crates may depend on kernel and their own ports only.
- Port traits exposed to plug-ins grant capability-scoped operations only; no raw storage or credential handles cross a port.

### 4.2 G1 — boot-time manifest gate

Enforces every rule in §3.2 plus:

- Validation runs for every module before the service registry is marked ready; one violation aborts startup.
- `excluded_middleware` is matched against the resolved chain; security middleware is forbidden regardless of alias or group expansion.
- Declared `rate_limit` bucket must exist in the middleware catalog; declared `object_relation` syntax is validated now and evaluated in A2.
- Plugin registrations in the composition root are checked for completeness: every required port has exactly one adapter, and unknown port identifiers refuse boot.

### 4.3 G2 — request pipeline

The pipeline for API-plane routes is assembled by the runtime in a fixed order. Route middleware may add non-security concerns after the fixed prefix; it cannot reorder, remove, or bypass these steps.

| # | Step | Guard / failure |
|---|---|---|
| 1 | Correlation | Assign/accept request id; reject malformed `X-Request-Id` with 400; attach trace context |
| 2 | HTTP admission | Size caps, duplicate security-sensitive headers, content-type, API version metadata; reject with 400/413/415 |
| 3 | Authentication | Authenticate session/PAT/service account/JWT; verify principal status, live membership, credential class, expiry, revocation; return 401 |
| 4 | Auth epoch | Reject stale-epoch sessions/tokens with 401 `session_stale` |
| 5 | Tenant binding | Resolve tenant from verified authority/session membership; `tenant_binding = required` failing to resolve a tenant → 401 `unauthenticated`; authenticated session belonging to a different tenant than the route's tenant → 404 `not_found` (existence is not disclosed); forged headers/body tenant fields are ignored; `platform` routes use platform context |
| 6 | Capability authorization | `PolicyEngine::decide` with capability, scope, attributes, credential abilities, revision freshness; deny on error/stale; 403/401/503 |
| 7 | Object-level authorization | Relation/object check when declared; cross-tenant object → 404; missing relation → 403 |
| 8 | Field-level authorization | Request body fields filtered against the operation's writable schema (mass-assignment denial); response schema allowlist enforced; disallowed field → 422/400 |
| 9 | Step-up | For `step_up = sensitive`, require a fresh MFA assertion in the session bag within tenant TTL; machine credentials always refused; 403 `step_up_required` |
| 10 | CSRF / origin | Cookie-authenticated unsafe requests require CSRF token and allowed origin; bearer credentials skip CSRF but still enforce CORS allowlist; 403 |
| 11 | Rate limit and quota | Multi-dimensional token buckets (tenant, principal/client, source, route bucket); 429 with `Retry-After` or 503 when backend unavailable, never a local fallback |
| 12 | Validation | Bounded schema validation (depth, nodes, width, bytes); 422 with pointers |
| 13 | Idempotency | Gate lookup/replay before binding, reserve, validate claim inside the transaction; 409/400 |
| 14 | Preconditions | Parse `If-Match`; 428/412; pass revision to CAS |
| 15 | Handler | Execute inside tenant-scoped transaction with `TenantGuardedPool` binding verification |
| 16 | Commit and audit | Write audit/outbox row in the same transaction; complete idempotency receipt in the same transaction |
| 17 | Response | Render envelope or problem; add `request_id`, `ETag`, replay, rate-limit, deprecation, and audit headers |

### 4.4 G3 — data guard migration gate

Every migration touching tenant data must satisfy all of the following; the gate refuses the migration otherwise:

- Tenant-anchored tables have `tenant_id NOT NULL`, a tenant-composite primary key or unique constraint where applicable, and tenant-composite foreign keys to parent tenant tables.
- PostgreSQL: every tenant table has RLS enabled **and** forced (`ENABLE` + `FORCE`), restrictive policies plus permissive policy gated on the tenant GUC; the tenant GUC function reads `current_setting` with the existing fail-closed behavior; an unset GUC matches nothing.
- MySQL: every tenant table is created in the tenant schema pattern or carries an explicit tenant predicate on every access path; the mirror migration exists.
- Both backends have paired up/down migrations (`database/migrations-pairs/*.up.sql` / `.down.sql`) and the sqlx mirror is in sync; the gate checks parity.
- Immutability triggers exist for append-only/immutable tables (grants, audit, roles identity columns) following the existing KF09 trigger pattern.
- CHECK constraints exist for enum-like columns and expiry/revocation ordering.
- Database roles retain `NOBYPASSRLS`; no new `SECURITY DEFINER` function without an explicit review marker and guard allowlist entry.
- Existing `scripts/kf10_tenant_guard.py` expectations are updated for any new schema and the migration gate runs in CI.

### 4.5 G4 — credential guard hooks

A0 provides the contract points; A1 implements the credential flows against them:

- Every session/token hydration reads `auth_epoch` and compares in the same transaction as credential verification.
- Single-use secrets are consumed by an atomic conditional update; a second redemption fails.
- Comparisons of secrets/hashes/tokens are constant-time.
- Authentication failures are uniform and timing-equalised with a dummy hash.
- Step-up assertions live server-side on the session and carry factor id, timestamp, and assurance level; machine credentials cannot carry them.
- Session rotation on login and privilege change prevents fixation; cookies are `HttpOnly`, `Secure`, `SameSite=Lax` (or stricter), with CSRF binding.
- WebAuthn assertions enforce challenge single-use, origin/RP ID, and sign-counter regression; TOTP accepts exactly one step once (replay guard); recovery codes are single-use.
- Sender-constrained tokens (DPoP/mTLS) and RFC 8693 `act` claims are validated at authentication when A3/C land; A0 reserves the credential-class metadata field and the pipeline step.

### 4.6 G5 — static and CI guards

- Extend `scripts/kf09_identity_guard.py` where its assertions touch changed code; never weaken an existing assertion.
- New `scripts/kf24_api_foundation_guard.py` asserts:
  1. every API-plane route in module manifests carries the §3.1 metadata;
  2. public routes are a subset of the closed allowlist;
  3. declared capabilities match the pattern and exist in the catalogue;
  4. no `excluded_middleware` entry names a security step;
  5. `effect != read` routes declare `audit != none` and required idempotency where applicable;
  6. `step_up = sensitive` routes allow only `session`;
  7. tenant migrations carry RLS/tenant predicates and paired mirrors;
  8. generated OpenAPI matches the manifest route inventory and includes the contract responses;
  9. compile-fail fixtures for authority-type forging exist;
  10. no handler resolves tenant identity from headers, query parameters, or body fields (verified by a guard registry test that injects forged tenant hints and observes rejection/ignoring).
- Guards run through the established `justfile`/CI path and, once workstream E lands, through the affected graph.

### 4.7 G6 — test and qualification guards

Required test classes in A0:

| Test | Proves |
|---|---|
| Boot-gate fixture per `GRAPH-SEC-*` code | Mis-declared route refuses startup |
| Unauthenticated / wrong-credential-class / missing-capability / cross-tenant / step-up-required / stale-epoch requests | 401/403/404/403/401 and no data leak |
| Same-key replay, different-payload conflict, concurrent-in-progress, replay before hard-deleted binding | Idempotency contract |
| Missing/stale/weak/multiple `If-Match`; GET `If-None-Match` | 428/412/400/304 and CAS authority |
| Cursor tamper, cross-tenant cursor reuse, invalid filter/sort field, limit bounds | List contract |
| Bulk partial failure and atomic rollback; async accept, poll, cancel, expiry, cross-principal visibility | Bulk/async contract |
| Decision API check/batch/explain consistency, revision header, stale snapshot denial, forged tenant claim | Authorization API contract |
| Forged tenant header/body/query attempts on a tenant-bound route | Boundary ignores request metadata |
| Property-based cursor/signature round-trip and filter grammar; fuzz manifest/cursor/problem parsers | Parser robustness |
| Guard script runs green against the tree and red against a mutated fixture | Guard effectiveness |
| Live PostgreSQL/MySQL/Redis suites (environment-gated) for any new SQL path | Real-backend qualification |

---

## 5. First vertical proof

A0 lands the contract and guards against real existing surfaces before A1 builds identity APIs:

1. **New API-plane module `authz`** with `POST /authz/check`, `POST /authz/batch`, `POST /authz/explain`, `GET /authz/effective`, and `GET /authz/permissions`, backed by the existing `PolicyEngine::decide` / `PolicyAuthz` and manifest capability catalogue. Safe-query POST operations declare `effect = read`, `idempotency = none`, `tenant_binding = required`, `credential_classes = [session, pat, service_account]`.
2. **Read-only identity admin proof:** `GET /identity/roles` behind capability `identity.roles.manage`, backed by the existing durable `AuthorizationGrantStore` with a new read-only tenant-scoped `list_roles` port method (no roles listing exists in the store today); proves boot metadata, capability, tenant binding, problem errors, and envelope/list contract without depending on A1's step-up assertion yet.
3. **Retrofitted existing appointment mutation route** (the KF11 proof path) declares the new metadata and passes idempotency/ETag/binding tests through the shared pipeline.
4. **Boot-gate negative fixtures** and the new guard script, wired into the CI gate path.

Everything else identity-related (mutations, invitations, MFA, step-up issuance, auth epoch) is A1 and is deliberately absent here.

---

## 6. Acceptance criteria

A0 is accepted when all of the following are demonstrated:

1. All §3 contracts are implemented for the API plane: metadata validation, problem errors, envelope/lists/cursors/filters/sorts, version deprecation/sunset, idempotency including replay-before-binding, ETag/`If-Match`, bulk and async operation resource, credential-class enforcement, decision API, observability headers, runtime OpenAPI, and CLI parity.
2. The boot gate refuses every `GRAPH-SEC-*` fixture and boots valid manifests.
3. The fixed pipeline order is exercised end to end on the vertical proof routes, including forged-tenant rejection and step-up refusal for machine credentials.
4. G0 compile-fail suites, G3 migration gate, G5 guard script, and G6 negative tests exist and pass; the guard matrix lists each guard with its test and evidence.
5. Legacy routes are unchanged except the explicit appointment retrofit; the legacy envelope and opt-in `problem_json` behavior remain intact.
6. Live-backend suites for any new SQL path are present and marked environment-gated; the acceptance record states which were actually run versus source-only.

---

## 7. Risks and edge cases

| Risk | Handling |
|---|---|
| Route binding currently resolves before idempotency (KF11 gap) | Contract requires gate lookup before binding; the shared pipeline implements it and the replay-on-deleted-resource test proves it |
| Two error formats coexist while legacy routes exist | API-plane metadata selects `problem+json`; legacy behavior untouched; migration is a separate decision |
| `problem_json` is opt-in by default | API-plane renderer does not depend on the global flag; config flag continues to affect legacy routes only |
| OpenAPI emitter drift | Guard compares generated document against manifest inventory and response contract |
| Middleware reordering by module authors | Pipeline prefix is runtime-assembled; excluded security middleware is a boot error |
| Idempotency receipt leakage across principals | Key scope includes tenant + principal + operation + key; replay lookup requires matching fingerprint |
| Async jobs orphaned or duplicated | Fenced job claims; terminal state in fenced transaction; idempotent create returns same operation |
| Cursor used to probe other tenants | Cursor binds tenant/principal/operation/filter/sort and is signed; mismatch is 400 |
| Bulk endpoints become amplification vector | Hard cap 100 items, same rate-limit buckets, per-item validation budgets |
| Step-up fields exist before MFA issuance | A0 has no step-up-sensitive routes in production; the guard hook rejects all machine credentials and lacking assertions |

---

## 8. References

- Programme blueprint: [`2026-12-30-enterprise-auth-programme-blueprint.md`](2026-12-30-enterprise-auth-programme-blueprint.md)
- `docs/engineering/KF09_IDENTITY_AUTH_DELEGATION_CLOSURE.md`
- `docs/engineering/KF11_HTTP_API_INGRESS_IMPLEMENTATION.md`
- `docs/refactor/P1/TENANCY-ALL-TO-ALL-MASTER-PLAN.md`
- [RFC 9457 Problem Details for HTTP APIs](https://www.rfc-editor.org/rfc/rfc9457.html)
- [RFC 8594 The Sunset HTTP Header Field](https://www.rfc-editor.org/rfc/rfc8594.html)
- [OWASP API Security Top 10 2023](https://api-security.owasp.org/editions/2023/en/0x11-t10)
- [OWASP Authorization Cheat Sheet](https://cheatsheetseries.owasp.org/cheatsheets/Authorization_Cheat_Sheet.html)
