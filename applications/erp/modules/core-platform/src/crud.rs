use std::collections::HashMap;

use axum::extract::{Extension, Path, RawQuery, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use eghil_framework::eghil_policy::AccessSnapshot;
use eghil_framework::{AppError, PolicyEngine};
use eghil_http::{Envelope, HttpPage, PageQuery};
use serde_json::{json, Map, Value};
use sqlx::{Postgres, QueryBuilder, Transaction};

use crate::audit::record_audit;
use crate::auth::AuthenticatedActor;
use crate::error::problem_response;
use crate::outbox::enqueue_outbox;
use crate::state::ErpState;

pub fn snapshot(
    policy: &PolicyEngine,
    actor: &AuthenticatedActor,
) -> Result<AccessSnapshot, AppError> {
    policy
        .snapshot(actor.principal_id, actor.tenant_id)
        .ok_or_else(|| AppError::denied("authorization snapshot missing"))
}

pub fn require(
    state: &ErpState,
    actor: &AuthenticatedActor,
    capability: &str,
) -> Result<AccessSnapshot, AppError> {
    let snap = snapshot(&state.policy, actor)?;
    if !snap.has_capability(capability) {
        return Err(AppError::denied(format!("missing capability {capability}")));
    }
    Ok(snap)
}

pub fn require_any(
    state: &ErpState,
    actor: &AuthenticatedActor,
    capabilities: &[&str],
) -> Result<AccessSnapshot, AppError> {
    let snap = snapshot(&state.policy, actor)?;
    if capabilities
        .iter()
        .any(|capability| snap.has_capability(capability))
    {
        Ok(snap)
    } else {
        Err(AppError::denied(format!(
            "missing one of capabilities {}",
            capabilities.join(", ")
        )))
    }
}

pub fn validation_error(message: &str, fields: Map<String, Value>) -> AppError {
    AppError::validation(message).with_details(json!({ "fields": Value::Object(fields) }))
}

pub fn pg(e: sqlx::Error) -> AppError {
    if let sqlx::Error::Database(db) = &e {
        match db.code().as_deref() {
            Some("23505") => {
                return AppError::conflict(format!(
                    "a record with this unique value already exists ({})",
                    db.constraint().unwrap_or("unique")
                ));
            }
            Some("23503") => {
                let mut fields = Map::new();
                fields.insert(
                    "reference".into(),
                    json!(format!(
                        "referenced record does not exist ({})",
                        db.constraint().unwrap_or("foreign key")
                    )),
                );
                return validation_error("validation failed", fields);
            }
            Some("23502") => {
                return AppError::validation("a required value is missing");
            }
            Some("23514") => {
                return AppError::validation("a value violates a database constraint");
            }
            Some("22P02") | Some("22007") | Some("22008") => {
                return AppError::validation("a value has an invalid format");
            }
            _ => {}
        }
    }
    AppError::persistence(format!("erp database: {e}"))
}

pub async fn emit(
    tx: &mut Transaction<'_, Postgres>,
    actor: &AuthenticatedActor,
    action: &str,
    resource_type: &str,
    resource_id: &str,
    metadata: &Value,
) -> Result<(), AppError> {
    record_audit(
        tx,
        actor.tenant_id,
        actor.user.id,
        *actor.principal_id.as_uuid(),
        action,
        resource_type,
        resource_id,
        metadata.clone(),
    )
    .await?;
    enqueue_outbox(
        tx,
        actor.tenant_id,
        action,
        "erp.account",
        json!({
            "resource_type": resource_type,
            "resource_id": resource_id,
            "metadata": metadata,
        }),
    )
    .await?;
    Ok(())
}

#[derive(Debug, Clone, Copy)]
pub enum FieldKind {
    Text { max: usize },
    OptText { max: usize },
    Email,
    OptEmail,
    Int,
    OptInt,
    Float,
    OptFloat,
    Bool,
    OptBool,
    Json,
    OptJson,
    Date,
    OptDate,
    Timestamp,
    OptTimestamp,
    BoolText,
    OptBoolText,
}

pub struct Field {
    pub name: &'static str,
    pub kind: FieldKind,
}

pub struct AutoCode {
    pub column: &'static str,
    pub prefix: &'static str,
    pub width: usize,
}

pub struct CrudSpec {
    pub path: &'static str,
    pub table: &'static str,
    /// Permission suffix, e.g. "vendors" for manage-vendors / create-vendors.
    pub permission_base: &'static str,
    /// Resource name used in audit and outbox events.
    pub resource_type: &'static str,
    pub fields: &'static [Field],
    pub filterable: &'static [&'static str],
    pub sortable: &'static [&'static str],
    pub searchable: &'static [&'static str],
    pub default_sort: &'static str,
    pub auto_code: Option<AutoCode>,
}

impl CrudSpec {
    fn field(&self, name: &str) -> Option<&Field> {
        self.fields.iter().find(|f| f.name == name)
    }
}

fn quote_ident(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn map_db(e: sqlx::Error) -> AppError {
    pg(e)
}

fn fields_error(fields: Map<String, Value>) -> AppError {
    validation_error("validation failed", fields)
}

enum BindValue {
    Text(String),
    NullText,
    Int(i64),
    NullInt,
    Float(f64),
    NullFloat,
    Bool(bool),
    NullBool,
    Json(Value),
    NullJson,
    Date(String),
    NullDate,
    Timestamp(String),
    NullTimestamp,
}

fn parse_bool(value: &Value) -> Option<bool> {
    match value {
        Value::Bool(b) => Some(*b),
        Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "on" | "yes" => Some(true),
            "0" | "false" | "off" | "no" => Some(false),
            _ => None,
        },
        Value::Number(n) => n.as_i64().map(|x| x != 0),
        _ => None,
    }
}

fn parse_field(field: &Field, value: &Value) -> Result<BindValue, String> {
    use FieldKind::*;
    let optional = matches!(
        field.kind,
        OptText { .. }
            | OptEmail
            | OptInt
            | OptFloat
            | OptBool
            | OptJson
            | OptDate
            | OptTimestamp
            | OptBoolText
    );
    if value.is_null() {
        if optional {
            return Ok(match field.kind {
                OptText { .. } | OptEmail => BindValue::NullText,
                OptInt => BindValue::NullInt,
                OptFloat => BindValue::NullFloat,
                OptBool => BindValue::NullBool,
                OptJson => BindValue::NullJson,
                OptDate => BindValue::NullDate,
                OptTimestamp => BindValue::NullTimestamp,
                OptBoolText => BindValue::NullText,
                _ => unreachable!(),
            });
        }
        return Err(format!("{} is required", field.name));
    }
    match field.kind {
        Text { max } | OptText { max } => {
            let Some(s) = value.as_str() else {
                return Err(format!("{} must be a string", field.name));
            };
            let s = s.trim().to_string();
            if !optional && s.is_empty() {
                return Err(format!("{} is required", field.name));
            }
            if s.chars().count() > max {
                return Err(format!("{} must be at most {max} characters", field.name));
            }
            if s.is_empty() && optional {
                Ok(BindValue::NullText)
            } else {
                Ok(BindValue::Text(s))
            }
        }
        Email | OptEmail => {
            let Some(s) = value.as_str() else {
                return Err(format!("{} must be a string", field.name));
            };
            let s = s.trim().to_string();
            if !optional && s.is_empty() {
                return Err(format!("{} is required", field.name));
            }
            if !s.is_empty()
                && (s.len() > 255 || !s.contains('@') || s.chars().any(char::is_whitespace))
            {
                return Err(format!("{} must be a valid email", field.name));
            }
            if s.is_empty() && optional {
                Ok(BindValue::NullText)
            } else {
                Ok(BindValue::Text(s))
            }
        }
        Int | OptInt => {
            let parsed = value
                .as_i64()
                .or_else(|| value.as_str().and_then(|s| s.trim().parse::<i64>().ok()));
            match parsed {
                Some(n) => Ok(BindValue::Int(n)),
                None => Err(format!("{} must be an integer", field.name)),
            }
        }
        Float | OptFloat => {
            let parsed = value
                .as_f64()
                .or_else(|| value.as_str().and_then(|s| s.trim().parse::<f64>().ok()));
            match parsed {
                Some(n) if n.is_finite() && n >= 0.0 => Ok(BindValue::Float(n)),
                Some(_) => Err(format!("{} must be >= 0", field.name)),
                None => Err(format!("{} must be a number", field.name)),
            }
        }
        Bool | OptBool => {
            let parsed = parse_bool(value);
            match parsed {
                Some(b) => Ok(BindValue::Bool(b)),
                None => Err(format!("{} must be a boolean", field.name)),
            }
        }
        BoolText | OptBoolText => {
            let parsed = parse_bool(value);
            match parsed {
                Some(b) => Ok(BindValue::Text(if b { "1" } else { "0" }.to_string())),
                None => Err(format!("{} must be a boolean", field.name)),
            }
        }
        Json | OptJson => Ok(BindValue::Json(value.clone())),
        Timestamp | OptTimestamp => {
            let Some(s) = value.as_str() else {
                return Err(format!("{} must be a timestamp string", field.name));
            };
            let s = s.trim().to_string();
            if s.is_empty() && optional {
                return Ok(BindValue::NullDate);
            }
            Ok(BindValue::Timestamp(s))
        }
        Date | OptDate => {
            let Some(s) = value.as_str() else {
                return Err(format!("{} must be a YYYY-MM-DD date", field.name));
            };
            let s = s.trim().to_string();
            if s.is_empty() && optional {
                return Ok(BindValue::NullDate);
            }
            let parts: Vec<&str> = s.split('-').collect();
            let ok = parts.len() == 3
                && parts[0].len() == 4
                && parts[1].len() == 2
                && parts[2].len() == 2
                && parts.iter().all(|p| p.chars().all(|c| c.is_ascii_digit()));
            if !ok {
                return Err(format!("{} must be a YYYY-MM-DD date", field.name));
            }
            if let (Ok(y), Ok(m), Ok(d)) = (
                parts[0].parse::<i32>(),
                parts[1].parse::<u8>(),
                parts[2].parse::<u8>(),
            ) {
                if let Ok(month) = time::Month::try_from(m) {
                    if time::Date::from_calendar_date(y, month, d).is_ok() {
                        return Ok(BindValue::Date(s));
                    }
                }
            }
            Err(format!("{} must be a valid date", field.name))
        }
    }
}

fn validate_payload(
    spec: &CrudSpec,
    body: &Value,
    require_all: bool,
) -> Result<Vec<(&'static str, BindValue)>, AppError> {
    let Some(obj) = body.as_object() else {
        return Err(validation_error(
            "request body must be a JSON object",
            Map::new(),
        ));
    };
    let mut errors = Map::new();
    let mut values = Vec::new();
    for field in spec.fields {
        match obj.get(field.name) {
            Some(value) => match parse_field(field, value) {
                Ok(v) => values.push((field.name, v)),
                Err(message) => {
                    errors.insert(field.name.into(), json!(message));
                }
            },
            None if require_all => {
                if spec.auto_code.as_ref().map(|c| c.column == field.name).unwrap_or(false) {
                    continue;
                }
                if matches!(
                    field.kind,
                    FieldKind::Text { .. }
                        | FieldKind::Email
                        | FieldKind::Int
                        | FieldKind::Float
                        | FieldKind::Bool
                        | FieldKind::Json
                        | FieldKind::Date
                        | FieldKind::Timestamp
                        | FieldKind::BoolText
                ) {
                    errors.insert(field.name.into(), json!(format!("{} is required", field.name)));
                }
            }
            None => {}
        }
    }
    if !errors.is_empty() {
        return Err(fields_error(errors));
    }
    Ok(values)
}

fn push_bind(qb: &mut QueryBuilder<'_, Postgres>, value: &BindValue) {
    match value {
        BindValue::Text(s) => {
            qb.push_bind(s.clone());
        }
        BindValue::NullText => {
            qb.push("NULL");
        }
        BindValue::Int(n) => {
            qb.push_bind(*n);
        }
        BindValue::NullInt => {
            qb.push("NULL");
        }
        BindValue::Float(f) => {
            qb.push_bind(*f);
            qb.push("::float8::numeric");
        }
        BindValue::NullFloat => {
            qb.push("NULL");
        }
        BindValue::Bool(b) => {
            qb.push_bind(*b);
        }
        BindValue::NullBool => {
            qb.push("NULL");
        }
        BindValue::Json(v) => {
            qb.push_bind(v.clone());
            qb.push("::jsonb");
        }
        BindValue::NullJson => {
            qb.push("NULL");
        }
        BindValue::Date(s) => {
            qb.push_bind(s.clone());
            qb.push("::date");
        }
        BindValue::NullDate => {
            qb.push("NULL");
        }
        BindValue::Timestamp(s) => {
            qb.push_bind(s.clone());
            qb.push("::timestamp");
        }
        BindValue::NullTimestamp => {
            qb.push("NULL");
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    Any,
    Own,
    None,
}

pub fn visibility(snap: &AccessSnapshot, base: &str) -> Visibility {
    if snap.has_capability(&format!("manage-any-{base}")) {
        Visibility::Any
    } else if snap.has_capability(&format!("manage-own-{base}")) {
        Visibility::Own
    } else {
        Visibility::None
    }
}

struct ListQuery {
    page: PageQuery,
    filters: HashMap<String, String>,
    search: Option<String>,
    sort: String,
    direction: String,
}

fn parse_list(spec: &CrudSpec, raw: Option<&str>) -> Result<ListQuery, AppError> {
    let pairs: Vec<(&str, &str)> = raw
        .unwrap_or("")
        .split('&')
        .filter(|s| !s.is_empty())
        .filter_map(|part| part.split_once('='))
        .collect();
    let page = PageQuery::from_pairs(pairs.iter().copied())?;
    let mut filters = HashMap::new();
    let mut search = None;
    for (k, v) in &pairs {
        if *k == "search" || *k == "q" {
            let decoded = v.replace('+', " ").replace("%20", " ");
            if !decoded.is_empty() {
                search = Some(decoded);
            }
        } else if spec.filterable.contains(k) && !v.is_empty() {
            filters.insert((*k).to_string(), (*v).to_string());
        }
    }
    let requested_sort = pairs
        .iter()
        .find(|(k, _)| *k == "sort")
        .map(|(_, v)| *v)
        .filter(|v| spec.sortable.contains(v))
        .unwrap_or(spec.default_sort);
    let direction = match pairs
        .iter()
        .find(|(k, _)| *k == "direction")
        .map(|(_, v)| v.to_ascii_lowercase())
        .as_deref()
    {
        Some("asc") => "ASC",
        _ => "DESC",
    };
    Ok(ListQuery {
        page,
        filters,
        search,
        sort: requested_sort.to_string(),
        direction: direction.to_string(),
    })
}

fn push_scope(
    qb: &mut QueryBuilder<'_, Postgres>,
    spec: &CrudSpec,
    actor: &AuthenticatedActor,
    vis: Visibility,
    params: &ListQuery,
) {
    qb.push(" created_by = ");
    qb.push_bind(actor.company_id);
    if vis == Visibility::Own {
        qb.push(" AND creator_id = ");
        qb.push_bind(actor.user.id);
    }
    for (name, value) in &params.filters {
        if spec.field(name).is_some() {
            qb.push(" AND ");
            qb.push(quote_ident(name));
            qb.push("::text = ");
            qb.push_bind(value.clone());
        }
    }
    if let Some(term) = &params.search {
        if !spec.searchable.is_empty() {
            qb.push(" AND (");
            for (i, column) in spec.searchable.iter().enumerate() {
                if i > 0 {
                    qb.push(" OR ");
                }
                qb.push(quote_ident(column));
                qb.push("::text ILIKE ");
                qb.push_bind(format!("%{term}%"));
            }
            qb.push(")");
        }
    }
}

fn route_path(spec: &CrudSpec, id: bool) -> String {
    if id {
        format!("{}/{{id}}", spec.path)
    } else {
        spec.path.to_string()
    }
}

pub fn routes(spec: &'static CrudSpec) -> Router<ErpState> {
    Router::new()
        .route(&route_path(spec, false), get(list).post(create))
        .route(
            &route_path(spec, true),
            get(show).put(update).delete(destroy),
        )
        .layer(Extension(spec))
}

async fn list(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Extension(spec): Extension<&'static CrudSpec>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let err_uri = spec.path;
    let snap = require_any(
        &state,
        &actor,
        &[
            &format!("manage-{}", spec.permission_base),
            &format!("view-{}", spec.permission_base),
        ],
    )
    .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let vis = match visibility(&snap, spec.permission_base) {
        Visibility::Any => Visibility::Any,
        Visibility::Own => Visibility::Own,
        Visibility::None => {
            if snap.has_capability(&format!("manage-{}", spec.permission_base)) {
                Visibility::Any
            } else {
                Visibility::None
            }
        }
    };
    if vis == Visibility::None {
        return Ok(Json(json!(Envelope::ok(Vec::<Value>::new()))).into_response());
    }
    let params = parse_list(spec, raw.as_deref())
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let spec_copy = spec;
    let params2 = ListQuery {
        page: params.page.clone(),
        filters: params.filters.clone(),
        search: params.search.clone(),
        sort: params.sort.clone(),
        direction: params.direction.clone(),
    };
    let outcome = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let mut cq = QueryBuilder::new("SELECT COUNT(*) FROM ");
                cq.push(quote_ident(spec_copy.table));
                cq.push(" WHERE");
                push_scope(&mut cq, spec_copy, &actor, vis, &params);
                let total: i64 = cq
                    .build_query_scalar()
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(map_db)?;

                let mut qb = QueryBuilder::new("SELECT row_to_json(t) AS row FROM (SELECT * FROM ");
                qb.push(quote_ident(spec_copy.table));
                qb.push(" WHERE");
                push_scope(&mut qb, spec_copy, &actor, vis, &params2);
                qb.push(" ORDER BY ");
                qb.push(quote_ident(&params2.sort));
                qb.push(" ");
                qb.push(&params2.direction);
                qb.push(" NULLS LAST, id DESC LIMIT ");
                qb.push_bind(params2.page.limit() as i64);
                qb.push(" OFFSET ");
                qb.push_bind(params2.page.offset() as i64);
                qb.push(") t");
                let rows: Vec<Value> = qb
                    .build_query_scalar()
                    .fetch_all(&mut **tx)
                    .await
                    .map_err(map_db)?;
                Ok((rows, total, params2.page))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let (rows, total, page) = outcome;
    let p = HttpPage::new(rows, page.page, page.per_page, Some(total as u64));
    let meta = p.meta();
    let envelope = Envelope::ok(p.items).with_meta(meta);
    Ok(Json(json!(envelope)).into_response())
}

async fn fetch_one(
    tx: &mut Transaction<'_, Postgres>,
    spec: &CrudSpec,
    actor: &AuthenticatedActor,
    vis: Visibility,
    id: i64,
) -> Result<Option<Value>, AppError> {
    let mut qb = QueryBuilder::new("SELECT row_to_json(t) AS row FROM (SELECT * FROM ");
    qb.push(quote_ident(spec.table));
    qb.push(" WHERE id = ");
    qb.push_bind(id);
    qb.push(" AND created_by = ");
    qb.push_bind(actor.company_id);
    if vis == Visibility::Own {
        qb.push(" AND creator_id = ");
        qb.push_bind(actor.user.id);
    }
    qb.push(") t");
    qb.build_query_scalar()
        .fetch_optional(&mut **tx)
        .await
        .map_err(map_db)
}

async fn show(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Extension(spec): Extension<&'static CrudSpec>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = spec.path;
    let snap = require_any(
        &state,
        &actor,
        &[
            &format!("manage-{}", spec.permission_base),
            &format!("view-{}", spec.permission_base),
        ],
    )
    .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let vis = match visibility(&snap, spec.permission_base) {
        Visibility::None => Visibility::Any,
        v => v,
    };
    let spec_copy = spec;
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move { fetch_one(tx, spec_copy, &actor, vis, id).await })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    match row {
        Some(row) => Ok(Json(json!(Envelope::ok(row))).into_response()),
        None => {
            let err = AppError::not_found("record");
            Err(problem_response(&err, Some(err_uri)))
        }
    }
}

async fn create(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Extension(spec): Extension<&'static CrudSpec>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = spec.path;
    require(
        &state,
        &actor,
        &format!("create-{}", spec.permission_base),
    )
    .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let values = validate_payload(spec, &body, true)
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let spec_copy = spec;
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let mut values = values;
                if let Some(code) = &spec_copy.auto_code {
                    if !values.iter().any(|(name, _)| *name == code.column) {
                        let sql = format!(
                            "SELECT COALESCE(MAX(substring({col} from {start})::int), 0) + 1 FROM {table} WHERE created_by = $1 AND {col} LIKE $2",
                            col = quote_ident(code.column),
                            start = code.prefix.len() + 1,
                            table = quote_ident(spec_copy.table)
                        );
                        let next: i32 = sqlx::query_scalar(&sql)
                            .bind(actor.company_id)
                            .bind(format!("{}-%", code.prefix.trim_end_matches('-')))
                            .fetch_one(&mut **tx)
                            .await
                            .map_err(map_db)?;
                        let generated = format!(
                            "{}{:0width$}",
                            code.prefix,
                            next,
                            width = code.width
                        );
                        values.push((code.column, BindValue::Text(generated)));
                    }
                }
                let has_creator_id: bool = sqlx::query_scalar(
                    "SELECT EXISTS(SELECT 1 FROM information_schema.columns \
                     WHERE table_schema = current_schema() AND table_name = $1 AND column_name = 'creator_id')",
                )
                .bind(spec_copy.table)
                .fetch_one(&mut **tx)
                .await
                .map_err(map_db)?;
                let mut qb = QueryBuilder::new("INSERT INTO ");
                qb.push(quote_ident(spec_copy.table));
                qb.push(" (");
                for (i, (name, _)) in values.iter().enumerate() {
                    if i > 0 {
                        qb.push(", ");
                    }
                    qb.push(quote_ident(name));
                }
                if has_creator_id {
                    qb.push(", created_by, creator_id, created_at, updated_at) VALUES (");
                } else {
                    qb.push(", created_by, created_at, updated_at) VALUES (");
                }
                for (i, (_, value)) in values.iter().enumerate() {
                    if i > 0 {
                        qb.push(", ");
                    }
                    push_bind(&mut qb, value);
                }
                qb.push(", ");
                qb.push_bind(actor.company_id);
                if has_creator_id {
                    qb.push(", ");
                    qb.push_bind(actor.user.id);
                }
                qb.push(", now(), now()) RETURNING id");
                let id: i64 = qb
                    .build_query_scalar()
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(map_db)?;
                let row = fetch_one(tx, spec_copy, &actor, Visibility::Any, id)
                    .await?
                    .ok_or_else(|| AppError::persistence("inserted row missing"))?;
                emit(
                    tx,
                    &actor,
                    &format!("{}.created", spec_copy.resource_type),
                    spec_copy.resource_type,
                    &id.to_string(),
                    &json!({"id": id}),
                )
                .await?;
                Ok(row)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn update(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Extension(spec): Extension<&'static CrudSpec>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = spec.path;
    let snap = require(
        &state,
        &actor,
        &format!("edit-{}", spec.permission_base),
    )
    .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let vis = match visibility(&snap, spec.permission_base) {
        Visibility::None => Visibility::Any,
        v => v,
    };
    let values = validate_payload(spec, &body, false)
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    if values.is_empty() {
        return Err(problem_response(
            &AppError::validation("no fields to update"),
            Some(err_uri),
        ));
    }
    let spec_copy = spec;
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let existing = fetch_one(tx, spec_copy, &actor, vis, id).await?;
                if existing.is_none() {
                    return Err(AppError::not_found("record"));
                }
                let mut qb = QueryBuilder::new("UPDATE ");
                qb.push(quote_ident(spec_copy.table));
                qb.push(" SET ");
                for (i, (name, value)) in values.iter().enumerate() {
                    if i > 0 {
                        qb.push(", ");
                    }
                    qb.push(quote_ident(name));
                    qb.push(" = ");
                    push_bind(&mut qb, value);
                }
                qb.push(", updated_at = now() WHERE id = ");
                qb.push_bind(id);
                qb.push(" AND created_by = ");
                qb.push_bind(actor.company_id);
                if vis == Visibility::Own {
                    qb.push(" AND creator_id = ");
                    qb.push_bind(actor.user.id);
                }
                qb.push(" RETURNING id");
                let updated: Option<i64> = qb
                    .build_query_scalar()
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(map_db)?;
                if updated.is_none() {
                    return Err(AppError::not_found("record"));
                }
                let row = fetch_one(tx, spec_copy, &actor, Visibility::Any, id)
                    .await?
                    .ok_or_else(|| AppError::persistence("updated row missing"))?;
                emit(
                    tx,
                    &actor,
                    &format!("{}.updated", spec_copy.resource_type),
                    spec_copy.resource_type,
                    &id.to_string(),
                    &json!({"id": id}),
                )
                .await?;
                Ok(row)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn destroy(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Extension(spec): Extension<&'static CrudSpec>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = spec.path;
    let snap = require(
        &state,
        &actor,
        &format!("delete-{}", spec.permission_base),
    )
    .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let vis = match visibility(&snap, spec.permission_base) {
        Visibility::None => Visibility::Any,
        v => v,
    };
    let spec_copy = spec;
    state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let mut qb = QueryBuilder::new("DELETE FROM ");
                qb.push(quote_ident(spec_copy.table));
                qb.push(" WHERE id = ");
                qb.push_bind(id);
                qb.push(" AND created_by = ");
                qb.push_bind(actor.company_id);
                if vis == Visibility::Own {
                    qb.push(" AND creator_id = ");
                    qb.push_bind(actor.user.id);
                }
                qb.push(" RETURNING id");
                let deleted: Option<i64> = qb
                    .build_query_scalar()
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(map_db)?;
                if deleted.is_none() {
                    return Err(AppError::not_found("record"));
                }
                emit(
                    tx,
                    &actor,
                    &format!("{}.deleted", spec_copy.resource_type),
                    spec_copy.resource_type,
                    &id.to_string(),
                    &json!({"id": id}),
                )
                .await?;
                Ok(())
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok((StatusCode::OK, Json(json!(Envelope::ok(json!({"id": id}))))).into_response())
}
