# EGHIL ERP migration programme design

- **Date:** 2026-12-28
- **Status:** Draft for user review
- **Source application:** `main-file/` (Laravel 12 + WorkDo ERP)
- **Target:** `applications/erp/` in the EGHIL repository

## 1. Context and goal

`main-file/` is a Laravel 12 + WorkDo-style SaaS ERP. Its core application contains
38 controllers, 38 models, 44 migrations and about 16,000 lines of PHP. The
repository also ships 54 WorkDo packages:

- 28 payment gateway packages (`Aamarpay`, `AuthorizeNet`, `Benefit`, `Cashfree`,
  `CinetPay`, `Coingate`, `Easebuzz`, `Fedapay`, `Flutterwave`, `Iyzipay`,
  `Khalti`, `Mercado`, `Midtrans`, `Mollie`, `Ozow`, `PaiementPro`, `Payfast`,
  `PayHere`, `PayTR`, `PayTab`, `Paypal`, `Paystack`, `Razorpay`, `Stripe`,
  `Tap`, `Toyyibpay`, `Xendit`, `YooKassa`)
- 26 non-payment packages (`AIAssistant`, `Account`, `BudgetPlanner`, `Calendar`,
  `Contract`, `DoubleEntry`, `FormBuilder`, `Goal`, `GoogleCaptcha`, `Hrm`,
  `LandingPage`, `Lead`, `Performance`, `Pos`, `ProductService`, `Quotation`,
  `Recruitment`, `Slack`, `SupportTicket`, `Taskly`, `Telegram`, `Timesheet`,
  `Training`, `Twilio`, `Webhook`, `ZoomMeeting`)

Across those packages there are roughly 2,426 PHP files (~151,000 lines), 196
migrations, 244 controllers, 201 models, 463 events and 271 seeders. The
repository also contains a React/TypeScript + Inertia UI (~1,200 files).

The goal is a 100% API-backend rewrite of this application in Rust using EGHIL.
The UI is explicitly deferred and will be a later frontend workstream. The full
programme covers the core application and all 54 WorkDo packages, delivered as
separate phased specs and implementation plans.

## 2. Goals

- Build a standalone EGHIL application workspace at `applications/erp/` with an
  API host and bounded-context modules.
- Preserve WorkDo package boundaries and module enablement/pricing semantics.
- Preserve the Laravel database schema: table names, column names, defaults,
  indexes, unique constraints, and foreign keys are compatible with the source
  migrations, with PostgreSQL as the primary database.
- Expose an EGHIL-native REST API under `/api/v1` with typed JSON resources,
  pagination/filtering, RFC7807 errors, idempotent mutations, and OpenAPI 3.1
  contracts.
- Port every core controller action, WorkDo package controller action, model,
  migration, event/listener, and seeder to Rust/EGHIL with tests and a parity
  matrix.
- Deliver a production-grade service: authentication, authorization, tenant
  isolation, audit logging, structured telemetry, health/readiness checks,
  security headers, CSRF where cookies are used, rate limits, gracefully
  handled jobs/outbox events, and secret-safe configuration.
- Implement external integrations as real production adapters configured through
  environment/secret settings, backed by deterministic mock/contract tests.

## 3. Non-goals

- Porting the React/TypeScript/Inertia frontend in this programme. The backend
  exposes the API and contracts that a later frontend workstream will consume.
- Preserving Laravel/Sanctum response shapes or Inertia page payloads. The new
  API is EGHIL-native REST under `/api/v1`.
- Bulk ETL/data import from an existing Laravel database. Schema compatibility
  keeps the data layer attachable; a separate importer can be planned later.
- Live sandbox verification against third-party providers during default test
  runs. Those tests are optional and environment-gated when credentials exist.
- MySQL or SQLite as primary targets. PostgreSQL is the required database for
  this programme; Laravel-specific type details are normalized where
  PostgreSQL requires it.

## 4. Source inventory

### 4.1 Core application

Core migrations cover:

- users, password reset tokens, sessions, cache, jobs, personal access tokens,
  notifications, login histories;
- Spatie permission tables (`permissions`, `roles`, `model_has_*`,
  `role_has_permissions`);
- settings, media directories/media, add-ons, user active modules, plans,
  coupons, user coupons, orders, bank transfer payments;
- email/notification templates and language rows;
- warehouses, transfers, purchase invoices/returns and line-item/tax tables,
  sales invoices/returns and line-item/tax tables, sales proposals and
  line-item/tax tables;
- helpdesk categories/tickets/replies, chat messages/favorites/pinned, and
  add-on schema for the WorkDo module registry.

Core routes cover authentication, profile, users (including password change,
impersonation, login history), roles, warehouses, transfers, purchase
invoices/returns, sales invoices/returns, helpdesk, plans/subscriptions,
coupons, orders, add-ons/modules, settings (brand/system/currency/cache/cookie/
SEO/storage/email/pusher/bank-transfer), bank transfer payments, language and
translation management, email/notification templates, sales proposals,
messenger, media library, installer, updater, dashboard, and consent logging.

### 4.2 WorkDo packages

The 54 packages are grouped by bounded context while each package keeps its
exact WorkDo name as a module capability/manifest identity:

| Group | WorkDo packages |
|---|---|
| Core platform | core app modules + `LandingPage` |
| Product/service | `ProductService` |
| Accounting | `Account`, `DoubleEntry`, `BudgetPlanner` |
| Inventory | core application inventory domain |
| Commerce | `Quotation`, `Pos`, `Contract` |
| HR | `Hrm`, `Performance`, `Recruitment`, `Training`, `Timesheet` |
| CRM/work | `Lead`, `Taskly`, `Goal`, `Calendar`, `FormBuilder`, `SupportTicket` |
| Payments | 28 payment gateway packages listed in Section 1 |
| Integrations | `AIAssistant`, `GoogleCaptcha`, `Slack`, `Telegram`, `Twilio`, `ZoomMeeting`, `Webhook` |

`Performance` declares a dependency on `Hrm`; foreign-key and event/listener
relationships across packages are resolved when ordering migrations and
building modules. `ProductService` must be available before core inventory
migrations that reference `product_service_items`.

## 5. Programme architecture

### 5.1 Workspace layout

Create a standalone workspace at `applications/erp/`, explicitly excluded from
the EGHIL root workspace (like `your-app/`):

```text
applications/erp/
  Cargo.toml                 # standalone workspace and shared dependencies
  config/dev.toml            # development configuration
  database/
    migrations/              # PostgreSQL migrations where forward-only is needed
    migrations-pairs/        # rollback-capable up/down SQL migration pairs
    roles.sql                # PostgreSQL role/bootstrap policy
  apps/
    api/                     # composition root: config, telemetry, pool, auth,
                             # security middleware, module router merge, health
  modules/
    core-platform/           # auth, users, roles, settings, media, notifications,
                             # i18n, templates, plans/orders/coupons, add-ons,
                             # messenger, helpdesk, dashboard, installer/updater,
                             # landing page integration
    product-service/         # ProductService domain
    accounting/              # Account, DoubleEntry, BudgetPlanner domains
    inventory/               # warehouses, transfers, purchase/sales/returns/proposals
    commerce/                # Quotation, Pos, Contract domains
    hr/                      # Hrm, Performance, Recruitment, Training, Timesheet
    crm-work/                # Lead, Taskly, Goal, Calendar, FormBuilder, SupportTicket
    payments-core/           # payment port, provider registry, webhooks, retries
    payments/                # thin provider adapter modules (one per gateway)
    integrations/            # AIAssistant, GoogleCaptcha, Slack, Telegram,
                             # Twilio, ZoomMeeting, Webhook
  tests/                     # cross-module integration/parity harnesses
```

Each domain group is a workspace crate. Inside a group crate, each WorkDo
package has a dedicated source submodule carrying its exact package name plus
route/capability manifest entries. Payment gateways are split into thin adapter
modules because each gateway is independently enabled, configured, and priced
in `add_ons`. The module registry resolves WorkDo package names to capability
sets so existing `add_ons` and `user_active_modules` rows remain meaningful.

The API host boots through EGHIL's normal composition path: layered config
load/freeze, telemetry runtime, tenant-guarded database pool, auth/permission
stage, module router merge, security headers/CSRF, health/readiness, and
graceful shutdown.

### 5.2 Module boundaries

Each module owns its tables, repositories/queries, domain services, route
contracts, validators, permissions, events, and tests. Handlers do not write
another module's tables directly; cross-module side effects go through the
domain-event/outbox mechanism.

The core platform module owns:

- authentication and session/token lifecycle, user profiles, user type
  (`super admin`, `company`, `client`, `vendor`, etc.), login history,
  impersonation rules;
- spatie-compatible roles and permissions;
- settings, locales/translations, email/notification templates;
- media storage and library metadata;
- notifications, messenger, helpdesk, dashboard aggregation;
- plans, subscriptions, coupons, orders, bank transfer payments, add-on/module
  registry, user active modules;
- installer/updater surfaces and global consent logging.

### 5.3 Source-of-truth rules

- Laravel behavior is the behavioral reference; the Rust implementation is the
  source of truth after each module's parity gate passes.
- No generated placeholder handlers are accepted as done. A source controller
  action is either implemented and tested or explicitly marked as deferred in
  the parity matrix with user approval.
- Existing WorkDo package names, table names, route domains, permission names,
  module enablement rules, and status values remain recognizable in the new
  system.

## 6. Data, schema, auth, and tenancy

### 6.1 Schema-compatible PostgreSQL migrations

Convert every Laravel migration (44 core + 196 package migrations) to explicit
PostgreSQL migration pairs under `database/migrations-pairs/` as its phase is
implemented, preserving:

- table names and column names;
- column defaults and nullability;
- primary keys and auto-increment behavior (`bigint` / identity where Laravel
  used `id`/`bigIncrements`);
- foreign keys and delete behavior;
- unique constraints and indexes;
- enum value sets, represented as `varchar` with check constraints where
  appropriate;
- JSON/JSONB and timestamp semantics needed by the source models.

Each EGHIL migration records the source Laravel migration path and timestamp.
Conditional Laravel constructs (`Schema::hasTable`, config-driven table names)
are resolved explicitly at conversion time and covered by tests.

Migration ordering follows the foreign-key dependency graph, not only Laravel
timestamps. Where a core table references a package table (for example
`transfers.product_id -> product_service_items.id`), the dependency migration
runs first or is split into prerequisite tables before the referencing table.
Up and down migrations are verified against a clean PostgreSQL database.

Existing Laravel tables and columns are never renamed or removed. Additive
EGHIL operational tables are allowed where EGHIL needs metadata that the
Laravel schema does not carry, such as company-to-tenant mapping or native
auth/session metadata. Those additions are named and documented separately
from the compatibility schema.

### 6.2 Authentication compatibility

The new API uses EGHIL authentication, session, token, authorization, and
tenant primitives, but the identity source remains the Laravel-compatible
`users` table:

- login accepts existing user emails/credentials and verifies Laravel-compatible
  password hashes (bcrypt `$2y$`/`$2a$` and argon2 where present), upgrading
  hashes on successful login when the new implementation supports it;
- the existing `users` columns for email verification, active/disabled login,
  language, user type, plan, storage, creator/company ownership, and profile
  fields remain authoritative;
- existing spatie-compatible `roles`, `permissions`, `model_has_roles`,
  `model_has_permissions`, and `role_has_permissions` rows drive authorization;
  package permission seeders become idempotent Rust seed commands/fixtures;
- token and session storage may use additive EGHIL metadata; any compatibility
  tables remain intact and are tested;
- authentication endpoints are under `/api/v1/auth/*`; cookies are supported for
  browser clients with CSRF protection, bearer tokens for API clients.

### 6.3 Multi-company tenancy

WorkDo scopes most records through company ownership (`created_by`,
`creator_id`, user `type`, and company user context). EGHIL requires a
`TenantId` for tenant-guarded pools.

- Add an additive mapping between company user/company id and an EGHIL
  `TenantId` UUID.
- Resolve tenant identity only from a verified credential; never from an
  unauthenticated request header.
- Apply PostgreSQL row-level security policies to tenant-owned tables using the
  mapped company ownership while preserving the Laravel `created_by`/
  `creator_id` columns.
- Platform/superadmin access uses a separate platform path/pool with explicit
  authorization; global reference tables and superadmin-only configuration
  remain protected.
- Cross-tenant reads/writes are denied by default and covered by negative
  integration tests.

### 6.4 Module enablement and plans

Preserve `add_ons`, `user_active_modules`, plan module lists, and package
pricing metadata. Each WorkDo package route declares its module/package
capability in the EGHIL module contract; authorization middleware rejects calls
for disabled/unsubscribed modules unless the actor is allowed platform admin
behavior. Module enable/disable, install, user active modules, add-on pricing,
trial/subscription/plan changes, coupons, orders, and bank-transfer verification
are ported as domain operations with audit and idempotency tests.

## 7. API, domain events, integrations, and operations

### 7.1 REST API conventions

- All endpoints live under `/api/v1`.
- Domain resource names follow the Laravel domain naming (`/purchase-invoices`,
  `/sales-invoices`, `/sales-proposals`, `/purchase-returns`, `/sales-returns`,
  `/warehouses`, `/transfers`, `/helpdesk-tickets`, `/users`, `/roles`,
  `/plans`, `/coupons`, `/orders`, etc.).
- Actions are explicit sub-resources/commands (`POST /purchase-invoices/{id}/post`,
  `/sales-proposals/{id}/convert-to-invoice`, `/sales-returns/{id}/approve`,
  `/sales-returns/{id}/complete`, `/messenger/send`, `/settings/cache/clear`,
  etc.) and return the updated resource or action result.
- Responses use consistent JSON resource envelopes with `data`, pagination
  metadata (`meta`/`links` or EGHIL's standard resource document), filtering,
  sorting, and sparse relation loading where useful.
- Validation returns HTTP 422 with field-level details; all other errors use
  RFC7807 `application/problem+json` with stable problem types and no internal
  secrets.
- State-changing endpoints accept idempotency keys and write an audit record;
  duplicate requests return the same outcome rather than double-applying stock,
  accounting, notification, or payment side effects.
- OpenAPI 3.1 contracts are generated from module route/capability manifests
  and checked in CI.

### 7.2 Domain logic and events

Controllers are rewritten as typed use cases with transactional SQLx
repositories and EGHIL authorization/validation hooks. Laravel FormRequest
rules, model relationships, controller calculations, and event/listener
side effects are ported with tests.

The 463 source package events plus core events/listeners become domain events
dispatched through the EGHIL event/outbox infrastructure. Examples include:

- purchase/sales invoice posting, return approval/completion, proposal
  conversion;
- stock and warehouse updates;
- accounting journal/balance effects;
- notifications, email/chat dispatch, webhooks;
- calendar/task/HR side effects when packages are enabled.

Handlers are idempotent and execute with transaction boundaries that preserve
the source invariants. Seeder data (permissions, marketplace settings, demo
fixtures) is represented by idempotent seeding commands and test fixtures.

### 7.3 External integrations

Define provider ports and adapters for:

- payment gateways (all 28 WorkDo packages): create payment/checkout, capture,
  refund, verify webhook signature, status reconciliation; provider-specific
  config is environment/secret-driven;
- email/SMS/chat: SMTP/API email, Twilio, Slack, Telegram;
- calendar: Google/Zoom integrations;
- storage: local and S3-compatible storage;
- captcha (`GoogleCaptcha`), AI Assistant, and outbound `Webhook` delivery.

Every provider adapter has a deterministic mock/contract implementation used by
default CI. Real HTTP adapters are exercised only in opt-in live tests when
credentials are provided. Outbound webhooks go through a durable outbox with
retries, signing, and dead-letter handling; inbound webhooks verify signatures
and replay/idempotency protection.

### 7.4 Security and operations

- EGHIL security headers, CSRF for cookie sessions, CORS policy, rate limiting
  on auth and webhook routes, request size limits, and upload validation.
- Authorization middleware on every protected route plus permission/capability
  checks; superadmin/platform actions are separately audited.
- No secret values in logs/responses; structured tracing/metrics with
  correlation IDs; health/readiness endpoints; graceful shutdown and drain.
- All migrations and configuration are deployable through EGHIL's operational
  tooling; tests cover boot on a clean PostgreSQL database.

## 8. Delivery phases

Phases are ordered by dependency. Each phase gets its own spec and
implementation plan, and must pass its parity gate before the next phase
starts. The full programme covers every package in Section 1.

### P0 — Foundation

- Create `applications/erp/` standalone workspace, `apps/api` host boot,
  config/telemetry/security middleware, health/readiness, and test harness.
- Implement EGHIL auth/tenant/permission compatibility adapters and additive
  metadata.
- Build the Laravel-migration conversion/parity harness and PostgreSQL migration
  pairs for the core schema baseline and prerequisite tables.
- Define module manifest/registry format, module enablement checks, API
  response/error/pagination/idempotency conventions, domain-event/outbox
  skeleton, and OpenAPI generation.
- Establish CI gates: clean PostgreSQL migration up/down, schema parity,
  auth/tenant/authorization tests, fmt/clippy, and service boot smoke.

### P1 — Core platform, ProductService, Account, LandingPage

- Core platform: auth/user/profile, roles/permissions, settings, languages/
  translations, email/notification templates, media, notifications/webhooks
  foundation, messenger, helpdesk, plans/subscriptions/coupons/orders/bank
  transfer, add-ons/module registry, installer/updater, dashboard, consent
  logging, and all core auth/API routes.
- WorkDo packages: `ProductService`, `Account`, `LandingPage`.
- Convert their migrations/models/events/seeders and implement all controller
  actions with tests and the phase parity gate.

### P2 — Inventory, Quotation, Pos

- Core inventory module: warehouses, transfers, purchase invoices/returns,
  sales invoices/returns, sales proposals (including tax/discount/total,
  posting, approval/completion, conversion, stock effects, numbering, and
  print-data endpoints).
- WorkDo packages: `Quotation`, `Pos`.
- Complete migrations/events/seeders/API parity for this phase.

### P3 — Finance and Contracts

- WorkDo packages: `DoubleEntry`, `BudgetPlanner`, `Contract`.
- Accounting reports/journal/ledger/balance-sheet/trial-balance/profit-loss,
  budget periods/allocations/monitoring, contract lifecycle/attachments/
  signatures/renewals.
- Complete parity gates and cross-module event tests.

### P4 — HR suite

- WorkDo packages: `Hrm`, `Performance`, `Recruitment`, `Training`, `Timesheet`.
- Employee records, attendance/leave/holidays, documents, announcements/events,
  awards/promotions/resignations/terminations/warnings/complaints, performance
  reviews/indicators/goals (including `Performance -> Hrm` dependency),
  recruitment, training, and timesheets.

### P5 — CRM and Work Management

- WorkDo packages: `Lead`, `Taskly`, `Goal`, `Calendar`, `FormBuilder`,
  `SupportTicket`.
- Pipelines/leads/deals/client portals, projects/tasks/bugs/milestones/files,
  goals/contributions/tracking, calendar/meetings/events, form definitions/
  submissions, and support tickets.

### P6 — Payments and Integrations

- All 28 WorkDo payment gateway packages with shared `payments-core` ports,
  provider registry, checkout/refund/status/webhook handling, and config
  validation.
- WorkDo packages: `AIAssistant`, `GoogleCaptcha`, `Slack`, `Telegram`,
  `Twilio`, `ZoomMeeting`, `Webhook`.
- Production adapters + deterministic mock/contract tests; optional live sandbox
  tests when credentials are provided.

### Phase definition of done

A phase is complete only when:

1. Every source migration/model/controller action/route/event/seeder assigned to
   the phase is implemented or explicitly listed in the parity matrix as an
   approved deferral.
2. Schema parity and clean PostgreSQL up/down migration tests pass.
3. All module/API/auth/tenant/idempotency/event/security tests pass.
4. OpenAPI contracts validate and docs are updated.
5. `cargo fmt --check`, `cargo clippy -D warnings`, and the phase test suite
   pass in CI.
6. No placeholder handlers, fake success responses, or unapproved stubs ship.

## 9. Testing and parity gates

- **Schema parity harness:** compare generated PostgreSQL schema metadata
  against a committed extraction of Laravel migrations (tables, columns, types,
  defaults, nullability, indexes, unique keys, foreign keys).
- **Migration tests:** apply from clean PostgreSQL, verify rollback paths, and
  run smoke queries for every schema phase.
- **Module tests:** unit tests for calculations/services/state machines;
  repository integration tests against PostgreSQL; HTTP handler tests for
  validation, auth, permissions, pagination, errors, and idempotency.
- **Cross-module tests:** verify domain events/outbox side effects and
  cross-module queries across package dependencies (for example `Performance`
  with `Hrm`, ProductService with inventory transfers, Account with
  purchase/sales workflows).
- **Tenant security tests:** positive company-scoped access, cross-tenant
  denial for reads/writes, superadmin platform paths, disabled module denial,
  and unauthenticated/wrong-role denial.
- **Integration contract tests:** mock provider contracts for all 28 payment
  gateways and communication/calendar/storage/AI adapters; opt-in live sandbox
  tests when credentials exist.
- **Parity matrix gate:** every source controller action, route, model,
  migration, event/listener, and seeder is accounted for; CI fails on missing
  entries unless explicitly approved as deferred.

## 10. Risks and mitigations

- **Programme size:** ~151k PHP lines across 54 packages is a multi-phase
  programme. Splitting into P0–P6 with per-phase specs/plans and parity gates
  keeps it reviewable.
- **Schema conversion edge cases:** Laravel dynamic/conditional migrations and
  type differences require conversion tests and explicit dependency ordering.
- **Tenant mapping:** WorkDo company scoping is not identical to EGHIL tenant
  UUIDs; the additive mapping and policy tests are required before business
  modules.
- **Dynamic Laravel behavior:** model events, middleware, helper functions, and
  framework magic are ported and verified manually; code generation is not used
  as a substitute for verification.
- **External providers:** live credentials may be unavailable; default CI uses
  deterministic contract mocks, with live tests environment-gated.
- **UI deferral:** existing React/Inertia screens are not part of this
  programme; the API contracts and resource models are designed so a later
  frontend rewrite can consume them.

## 11. First implementation slice

The first implementation plan covers **P0 Foundation** only. It creates the
workspace and compatibility layer, proves the auth/tenant/API/migration
pipeline with tests, and establishes the phase gates used by P1–P6. No WorkDo
business package is marked complete in P0; P1 starts after P0 is reviewed and
accepted.

P0 acceptance criteria:

- `applications/erp/` builds and boots the API host on a clean PostgreSQL
  database with health/readiness responses.
- Core-compatible migrations and schema parity harness run in CI, including
  rollback verification.
- At least one authenticated, permission-gated, tenant-scoped sample domain
  operation is implemented end to end through EGHIL auth, RLS, RFC7807 errors,
  idempotency, and audit/outbox conventions.
- Module manifest/registry loading and WorkDo package-name enablement lookup are
  tested.
- The EGHIL root workspace remains green; the new application is isolated as a
  standalone workspace and does not alter the existing framework crates.
