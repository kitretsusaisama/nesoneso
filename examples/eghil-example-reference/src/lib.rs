//! Eghil reference application (S6 public ecosystem): a small clinic-appointments
//! domain that exercises the platform end-to-end, the way a real module would —
//! module manifest -> platform graph -> policy-gated execution -> delta + outbox
//! -> search -> MCP tool manifest. Everything runs on the in-memory reference
//! implementations; production swaps in postgres/pgvector adapters behind the
//! same ports.

use std::sync::{Arc, Mutex};

use eghil_command::CommandBus;
use eghil_context::{
    ContextIssuer, ContextReplayGuard, ContextTrustKey, ContextTrustRoot, ContextVerifier,
    ExecutionContext, InMemoryContextReplayGuard, PrincipalContext, ScopeSnapshot, TenantContext,
};
use eghil_execution::{
    BoxFuture, ExecutionPlan, ExecutionUnit, IdempotencyKey, InMemoryBackend, InMemoryIdempotency,
    MutationRecord, OperationHandler, OperationOutcome, OutboxMessage,
};
use eghil_foundation::{
    AppError, AuthorizationRevision, ExecutionProfileKind, FeatureRevision, ModuleRevision,
    OperationId, PrincipalId, TenantId,
};
use eghil_lifecycle::{BootError, LifecycleBoot, ModuleState, Phase, Provider, ServiceRegistry};
use eghil_policy::{AccessSnapshot, PolicyAuthz, PolicyEngine};
use eghil_registry::{ModuleManifest, PlatformGraph};
use eghil_search::{InMemorySearchEngine, Index, SearchDocument, SearchEngine, SearchQuery};
use serde_json::json;
use time::OffsetDateTime;

/// The appointments module manifest — the exact shape `eghil new` + `eghil make:module`
/// emit for real modules, validated by the same graph compiler (G05/G06).
pub const MANIFEST: &str = include_str!("../module.toml");

pub fn op_book() -> OperationId {
    OperationId::from_static("appointments.book")
}

pub fn op_list() -> OperationId {
    OperationId::from_static("appointments.list")
}

fn require_tenant(ctx: &ExecutionContext) -> Result<TenantId, AppError> {
    ctx.tenant
        .as_ref()
        .map(|t| t.id)
        .ok_or_else(|| AppError::validation("tenant context is required"))
}

/// The issuer/verifier pair the reference engine is pinned to, mirroring the
/// host boot: the engine only accepts a signed context verified against its
/// trust root, and raw-context dispatch is fail-closed by design.
const TEST_ISSUER_ID: &str = "reference-test-issuer";
const TEST_KEY_ID: &str = "reference-test-key";
const TEST_AUDIENCE: &str = "eghil-engine";
const TEST_TTL_MS: i64 = 30_000;

fn test_attestor() -> (ContextIssuer, Arc<ContextVerifier>) {
    // RFC 8410 Ed25519 PKCS#8 header plus a fixed 32-byte test seed.
    let mut pkcs8 = vec![
        0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04,
        0x20,
    ];
    pkcs8.extend_from_slice(&[0x42; 32]);
    let issuer = ContextIssuer::from_pkcs8_der(
        TEST_ISSUER_ID,
        TEST_KEY_ID,
        TEST_AUDIENCE,
        TEST_TTL_MS,
        &pkcs8,
    )
    .expect("test signing key");
    let trust = ContextTrustRoot {
        schema_version: ContextTrustRoot::VERSION,
        keys: vec![ContextTrustKey {
            issuer_id: TEST_ISSUER_ID.into(),
            key_id: TEST_KEY_ID.into(),
            public_key_hex: issuer.public_key_hex(),
            audiences: vec![TEST_AUDIENCE.into()],
            max_ttl_ms: TEST_TTL_MS,
            revoked: false,
        }],
    };
    let replay: Arc<dyn ContextReplayGuard> = Arc::new(InMemoryContextReplayGuard::default());
    let verifier = Arc::new(
        ContextVerifier::new_local_for_development(trust, TEST_AUDIENCE, 1_000, replay)
            .expect("test verifier"),
    );
    (issuer, verifier)
}

async fn dispatch_attested(
    bus: &CommandBus,
    issuer: &ContextIssuer,
    ctx: Arc<ExecutionContext>,
    operation: &OperationId,
    input: serde_json::Value,
    key: Option<IdempotencyKey>,
) -> Result<OperationOutcome, AppError> {
    let signed = issuer.sign_context(ctx.as_ref())?;
    let verified = bus.verify_context(signed).await?;
    bus.dispatch_verified(&verified, operation, input, key).await
}

/// Compile the platform graph from the embedded manifest.
pub fn compile_reference_graph() -> Result<PlatformGraph, String> {
    let manifest = ModuleManifest::from_toml(MANIFEST).map_err(|v| v.message)?;
    PlatformGraph::compile(vec![manifest]).map_err(|violations| {
        violations
            .iter()
            .map(|v| format!("{}: {}", v.code, v.message))
            .collect::<Vec<_>>()
            .join("; ")
    })
}

/// Process-local "appointments table" (stand-in for the data layer).
#[derive(Default)]
pub struct AppointmentStore(Mutex<Vec<serde_json::Value>>);

impl AppointmentStore {
    pub fn len(&self) -> usize {
        self.0.lock().expect("store poisoned").len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

struct BookAppointment {
    plan: ExecutionPlan,
    store: Arc<AppointmentStore>,
    search: Arc<InMemorySearchEngine>,
}

impl BookAppointment {
    fn new(store: Arc<AppointmentStore>, search: Arc<InMemorySearchEngine>) -> Self {
        Self {
            plan: ExecutionPlan::new(op_book(), ExecutionProfileKind::Command)
                .with_capability("appointments.book"),
            store,
            search,
        }
    }
}

impl OperationHandler for BookAppointment {
    fn plan(&self) -> &ExecutionPlan {
        &self.plan
    }

    fn handle(
        &self,
        ctx: Arc<ExecutionContext>,
        input: serde_json::Value,
        unit: &mut dyn ExecutionUnit,
    ) -> BoxFuture<'static, Result<serde_json::Value, AppError>> {
        let outcome = (|| -> Result<serde_json::Value, AppError> {
            let tenant = require_tenant(&ctx)?;
            let id = uuid::Uuid::now_v7();
            let appointment = json!({
                "id": id.to_string(),
                "tenant_id": tenant.as_uuid().to_string(),
                "patient": input.get("patient").cloned().unwrap_or(json!("")),
                "slot": input.get("slot").cloned().unwrap_or(json!("")),
                "status": "booked",
            });
            self.store
                .0
                .lock()
                .expect("store poisoned")
                .push(appointment.clone());
            // Index inside the same unit of work; production modules persist the
            // document through the data layer's transactional outbox.
            self.search.index(
                &Index("appointments".into()),
                SearchDocument {
                    id: id.to_string(),
                    tenant: tenant.id,
                    text: format!(
                        "appointment {} {}",
                        input.get("patient").and_then(|v| v.as_str()).unwrap_or(""),
                        input.get("slot").and_then(|v| v.as_str()).unwrap_or("")
                    ),
                    fields: [("status".to_string(), "booked".to_string())]
                        .into_iter()
                        .collect(),
                    vector: Vec::new(),
                },
            )?;
            unit.record_mutation(MutationRecord {
                resource_type: "appointment".into(),
                resource_id: Some(id),
                resource_version: 1,
                before: None,
                after: appointment,
                stream: None,
            });
            unit.queue_outbox(OutboxMessage {
                event: "appointment.booked".into(),
                topic: "appointments".into(),
                payload: json!({ "id": id.to_string() }),
            });
            Ok(json!({ "ok": true, "id": id.to_string() }))
        })();
        Box::pin(async move { outcome })
    }
}

struct ListAppointments {
    plan: ExecutionPlan,
    store: Arc<AppointmentStore>,
}

impl ListAppointments {
    fn new(store: Arc<AppointmentStore>) -> Self {
        Self {
            plan: ExecutionPlan::new(op_list(), ExecutionProfileKind::Read)
                .with_capability("appointments.list"),
            store,
        }
    }
}

impl OperationHandler for ListAppointments {
    fn plan(&self) -> &ExecutionPlan {
        &self.plan
    }

    fn handle(
        &self,
        ctx: Arc<ExecutionContext>,
        _input: serde_json::Value,
        _unit: &mut dyn ExecutionUnit,
    ) -> BoxFuture<'static, Result<serde_json::Value, AppError>> {
        let outcome = (|| -> Result<serde_json::Value, AppError> {
            let tenant = require_tenant(&ctx)?;
            let tenant_id = tenant.as_uuid().to_string();
            let appointments: Vec<_> = self
                .store
                .0
                .lock()
                .expect("store poisoned")
                .iter()
                .filter(|appointment| {
                    appointment.get("tenant_id").and_then(|v| v.as_str())
                        == Some(tenant_id.as_str())
                })
                .cloned()
                .collect();
            Ok(json!({ "appointments": appointments }))
        })();
        Box::pin(async move { outcome })
    }
}

struct KernelProvider {
    principal: PrincipalId,
    tenant: TenantId,
    verifier: Arc<ContextVerifier>,
}

impl Provider for KernelProvider {
    fn name(&self) -> &str {
        "kernel"
    }
    fn phase(&self) -> Phase {
        Phase::Kernel
    }
    fn init(&self, registry: &mut ServiceRegistry) -> Result<(), BootError> {
        let policy = Arc::new(PolicyEngine::new());
        // S-001c: the reference app grants its operator edge through the
        // same MembershipStore port a login uses, then derives the snapshot's
        // membership bit from the store instead of asserting it.
        let memberships = eghil_identity::InMemoryMembershipStore::new();
        eghil_identity::store::MembershipStore::grant(
            &memberships,
            eghil_identity::Membership {
                id: eghil_foundation::MembershipId::new(),
                principal_id: self.principal,
                tenant_id: self.tenant,
                status: eghil_identity::MembershipStatus::Active,
                joined_at: OffsetDateTime::now_utc(),
            },
        )
        .expect("the reference edge grants");
        let membership_active = eghil_identity::store::MembershipStore::active_for(
            &memberships,
            self.principal,
            self.tenant,
        )
        .expect("the store answers")
        .is_some();
        policy.install_snapshot(AccessSnapshot {
            principal_id: self.principal,
            tenant_id: self.tenant,
            membership_active,
            capabilities: [
                "appointments.book".to_string(),
                "appointments.list".to_string(),
            ]
            .into_iter()
            .collect(),
            capability_condition_sets: std::collections::BTreeMap::new(),
            valid_until: None,
            scope_paths: ["/".to_string()].into_iter().collect(),
            authorization_revision: policy.revision(),
            feature_revision: FeatureRevision(1),
            module_revision: ModuleRevision(1),
            computed_at: OffsetDateTime::now_utc(),
        });
        let engine = Arc::new(
            eghil_execution::Engine::new(
                Arc::new(PolicyAuthz {
                    engine: policy.clone(),
                }),
                Arc::new(InMemoryBackend::new()),
                Arc::new(InMemoryIdempotency::new()),
            )
            .with_context_verifier(self.verifier.clone()),
        );
        registry.insert("execution.engine", engine)
    }
}

/// Tracks the module's lifecycle state (Discovered -> Validated -> Registered
/// -> Initialized -> Ready -> Degraded/Disabled).
struct ModuleProvider {
    state: Mutex<ModuleState>,
}

impl ModuleProvider {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(ModuleState::Discovered),
        }
    }

    fn transition_to_validated(&self) {
        *self.state.lock().unwrap() = ModuleState::Validated;
    }

    #[allow(dead_code)]
    fn transition_to_registered(&self) {
        *self.state.lock().unwrap() = ModuleState::Registered;
    }

    #[allow(dead_code)]
    fn transition_to_ready(&self) {
        *self.state.lock().unwrap() = ModuleState::Ready;
    }
}

impl Provider for ModuleProvider {
    fn name(&self) -> &str {
        "module.appointments"
    }
    fn phase(&self) -> Phase {
        Phase::Modules
    }
    fn init(&self, registry: &mut ServiceRegistry) -> Result<(), BootError> {
        self.transition_to_validated();
        let engine = registry.get::<eghil_execution::Engine>()?;
        let store = Arc::new(AppointmentStore::default());
        let search = Arc::new(InMemorySearchEngine::new());
        let mut bus = CommandBus::new(engine);
        for handler in [
            Arc::new(BookAppointment::new(store.clone(), search.clone()))
                as Arc<dyn OperationHandler>,
            Arc::new(ListAppointments::new(store.clone())) as Arc<dyn OperationHandler>,
        ] {
            bus.register(handler)
                .map_err(|e| BootError::ProviderFailed {
                    provider: "module.appointments".into(),
                    source: e.to_string(),
                })?;
        }
        registry.insert("appointments.store", store)?;
        registry.insert("search.engine", search)?;
        registry.insert("command.bus", Arc::new(bus))
    }
}

/// One full pass over the reference application. Every field becomes an
/// assertion in `tests/reference.rs` — together they read as documentation.
pub struct Report {
    pub graph_operations: usize,
    pub graph_routes: usize,
    pub graph_events: usize,
    pub booked_id: String,
    pub delta_stones: usize,
    pub outbox_queued: usize,
    pub listed: usize,
    pub replayed: bool,
    pub denied_code: String,
    pub search_hits: usize,
    pub mcp_tools: usize,
}

/// Sentinel (S5): the reference application boots the telemetry runtime
/// through the provider lifecycle, exactly like production hosts do
/// (STAGE-SENTINEL-SPEC §18). Storage paths live in a per-run temp dir so
/// tests never touch the workspace `storage/`.
fn telemetry_provider() -> eghil_observability::ObservabilityProvider {
    let base = std::env::temp_dir().join(format!(
        "eghil-example-reference-telemetry-{}",
        uuid::Uuid::now_v7()
    ));
    let mut tcfg = eghil_observability::TelemetryConfig::default();
    tcfg.wal.dir = base.join("wal");
    tcfg.paths.incident_dir = base.join("control");
    tcfg.paths.cost_file = base.join("cost.json");
    tcfg.paths.health_dir = base.join("exporters");
    tcfg.exporters.insert(
        "file".into(),
        eghil_observability::ExporterConfig {
            kind: "file".into(),
            target: Some(base.join("events.jsonl").to_string_lossy().into_owned()),
            format: None,
            critical: true,
            partition_by_tenant: false,
            retry: None,
            breaker: None,
        },
    );
    eghil_observability::ObservabilityProvider::new(
        tcfg,
        eghil_observability::ServiceIdentity::new("eghil-example-reference", "test"),
    )
}

/// Boot the reference application and run the golden scenario.
pub async fn run() -> Result<Report, Box<dyn std::error::Error>> {
    let graph = compile_reference_graph()?;

    let principal = PrincipalId::new();
    let tenant = TenantId::new();
    let (issuer, verifier) = test_attestor();
    let mut host = LifecycleBoot::new();
    host.add_provider(Box::new(telemetry_provider()));
    host.add_provider(Box::new(KernelProvider {
        principal,
        tenant,
        verifier,
    }));
    host.add_provider(Box::new(ModuleProvider::new()));
    host.boot().await?;

    let bus = host.registry().get::<CommandBus>()?;
    let search = host.registry().get::<InMemorySearchEngine>()?;
    let ctx = ExecutionContext::builder(ExecutionProfileKind::Command, OffsetDateTime::now_utc())
        .principal(PrincipalContext {
            id: principal,
            display: Some("reference".into()),
        })
        .tenant(TenantContext {
            id: tenant,
            slug: "clinic".into(),
            plan: "standard".into(),
        })
        .scope(ScopeSnapshot {
            nodes: vec![],
            tenant_id: None,
            revision: AuthorizationRevision(1),
            computed_at: OffsetDateTime::now_utc(),
        })
        .build()?;

    // 1. Booking writes exactly one delta stone and queues one outbox event.
    let booked = dispatch_attested(
        &bus,
        &issuer,
        ctx.clone(),
        &op_book(),
        json!({ "patient": "A. Patient", "slot": "2026-09-01T10:00Z" }),
        Some(IdempotencyKey("booking-1".into())),
    )
    .await?;
    let booked_id = booked
        .result
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();

    // 2. The read path sees the booking.
    let listed = dispatch_attested(&bus, &issuer, ctx.clone(), &op_list(), json!({}), None).await?;
    let listed_count = listed
        .result
        .get("appointments")
        .and_then(|v| v.as_array())
        .map(|a| a.len())
        .unwrap_or(0);

    // 3. Replay under the same key returns the stored result, nothing new.
    let replay = dispatch_attested(
        &bus,
        &issuer,
        ctx.clone(),
        &op_book(),
        json!({ "patient": "A. Patient", "slot": "2026-09-01T10:00Z" }),
        Some(IdempotencyKey("booking-1".into())),
    )
    .await?;

    // 4. A stranger without an access snapshot is denied; nothing is written.
    let stranger =
        ExecutionContext::builder(ExecutionProfileKind::Command, OffsetDateTime::now_utc())
            .principal(PrincipalContext {
                id: PrincipalId::new(),
                display: None,
            })
            .tenant(TenantContext {
                id: tenant,
                slug: "clinic".into(),
                plan: "standard".into(),
            })
            .scope(ScopeSnapshot {
                nodes: vec![],
                tenant_id: None,
                revision: AuthorizationRevision(1),
                computed_at: OffsetDateTime::now_utc(),
            })
            .build()?;
    let denied = dispatch_attested(
        &bus,
        &issuer,
        stranger,
        &op_book(),
        json!({}),
        Some(IdempotencyKey("booking-2".into())),
    )
    .await
    .unwrap_err();

    // 5. Search finds the booking, scoped to the tenant.
    let hits = search.search(
        &Index("appointments".into()),
        &SearchQuery {
            tenant,
            text: "patient".into(),
            limit: 10,
            ..Default::default()
        },
    )?;

    // 6. The ecosystem surface is generated from the same graph.
    let tools = eghil_ai_mcp::tools_from_graph(&graph);

    Ok(Report {
        graph_operations: graph.operations.len(),
        graph_routes: graph.modules.iter().map(|m| m.routes.len()).sum(),
        graph_events: graph.events.len(),
        booked_id,
        delta_stones: booked.receipt.deltas_written,
        outbox_queued: booked.receipt.outbox_queued,
        listed: listed_count,
        replayed: replay.receipt.replayed,
        denied_code: denied.code,
        search_hits: hits.total,
        mcp_tools: tools.len(),
    })
}
