//! Web console surface: OpenAPI/Swagger documentation, HTML admin UI and
//! operational metrics. All admin pages are session-guarded and render live
//! service data with strict HTML escaping.

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use eghil_foundation::{AppError, PrincipalId, TenantId};
use eghil_http::{CookieJar, SESSION_COOKIE};
use serde_json::{json, Value};

use crate::routes::{parse_form, request_meta, with_cookie};
use crate::service::{AuthService, KIND_AUDIT_EVENT, KIND_REFRESH_FAMILY};

pub fn router() -> Router<AuthService> {
    Router::new()
        .route("/api-docs/openapi.json", get(openapi_json))
        .route("/auth/openapi.json", get(openapi_json))
        .route("/swagger-ui", get(swagger_ui))
        .route("/swagger-ui/", get(swagger_ui))
        .route("/admin", get(admin_root))
        .route("/admin/", get(admin_root))
        .route(
            "/admin/login",
            get(admin_login_page).post(admin_login_submit),
        )
        .route(
            "/admin/register",
            get(admin_register_page).post(admin_register_submit),
        )
        .route("/admin/logout", get(admin_logout).post(admin_logout))
        .route("/admin/dashboard", get(admin_dashboard))
        .route("/admin/users", get(admin_users_page))
        .route("/admin/users/{id}/ban", post(admin_user_ban))
        .route("/admin/users/{id}/activate", post(admin_user_activate))
        .route("/admin/roles", get(admin_roles_page))
        .route("/admin/roles/create", post(admin_role_create))
        .route(
            "/admin/settings",
            get(admin_settings_page).post(admin_settings_submit),
        )
        .route("/auth/admin/metrics", get(admin_metrics))
        .route(
            "/auth/admin/metrics/prometheus",
            get(admin_metrics_prometheus),
        )
}

pub fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn html_response(status: StatusCode, body: String) -> Response {
    let mut response = (status, body).into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    response.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    response
        .headers_mut()
        .insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    response.headers_mut().insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    response
}

fn admin_prefix(service: &AuthService) -> String {
    let base = service.config().base_url.trim_end_matches('/');
    reqwest::Url::parse(base)
        .ok()
        .map(|url| {
            let path = url.path().trim_end_matches('/').to_string();
            if path == "/" {
                String::new()
            } else {
                path
            }
        })
        .unwrap_or_default()
}

fn admin_url(service: &AuthService, path: &str) -> String {
    format!("{}{}", admin_prefix(service), path)
}

fn scope_admin_html(service: &AuthService, html: String) -> String {
    let prefix = admin_prefix(service);
    if prefix.is_empty() {
        return html;
    }
    html.replace("\"/admin/", &format!("\"{prefix}/admin/"))
        .replace("'/admin/", &format!("'{prefix}/admin/"))
}

fn page_response(service: &AuthService, status: StatusCode, body: String) -> Response {
    html_response(status, scope_admin_html(service, body))
}

fn redirect(location: &str, cookie: Option<String>) -> Response {
    let response = (StatusCode::FOUND, [(header::LOCATION, location)]).into_response();
    with_cookie(response, cookie)
}

fn layout(title: &str, heading: &str, body: &str) -> String {
    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{title}</title><style>body{{font-family:system-ui,-apple-system,Segoe UI,Roboto,sans-serif;margin:0;background:#f8fafc;color:#0f172a}}header{{background:#0f172a;color:#fff;padding:12px 24px;display:flex;gap:18px;align-items:center}}header a{{color:#e2e8f0;text-decoration:none}}main{{max-width:1080px;margin:24px auto;padding:0 16px}}section{{background:#fff;border:1px solid #e2e8f0;border-radius:8px;padding:18px;margin-bottom:18px}}table{{border-collapse:collapse;width:100%}}th,td{{text-align:left;padding:8px;border-bottom:1px solid #e2e8f0;font-size:14px}}input,button{{font:inherit;padding:6px 10px;margin:2px 0}}label{{display:block;font-size:13px;color:#475569;margin-top:8px}}button{{background:#2563eb;color:#fff;border:0;border-radius:6px;cursor:pointer}}form.inline{{display:inline}}code{{font-size:12px;background:#f1f5f9;padding:2px 5px;border-radius:4px}}.error{{color:#b91c1c;background:#fef2f2;padding:10px;border-radius:6px}}.muted{{color:#64748b;font-size:13px}}</style></head><body><header><strong>Eghil Auth</strong><a href=\"/admin/dashboard\">Dashboard</a><a href=\"/admin/users\">Users</a><a href=\"/admin/roles\">Roles</a><a href=\"/admin/settings\">Settings</a><span style=\"flex:1\"></span><form class=\"inline\" method=\"post\" action=\"/admin/logout\"><button type=\"submit\">Logout</button></form></header><main><h1>{heading}</h1>{body}</main></body></html>",
        title = escape_html(title),
        heading = escape_html(heading),
        body = body
    )
}

struct HtmlAuth {
    principal_id: PrincipalId,
    tenant_id: TenantId,
}

fn html_context(service: &AuthService, headers: &HeaderMap) -> Result<HtmlAuth, Response> {
    let mut principal: Option<PrincipalId> = None;
    let mut tenant: Option<TenantId> = None;
    if let Some(token) = eghil_http::bearer_token(headers) {
        if let Ok(claims) = service.verify_bearer_or_pat(token) {
            if let Ok(uuid) = uuid::Uuid::parse_str(&claims.sub) {
                principal = Some(PrincipalId::from_uuid(uuid));
            }
            tenant = claims
                .tenant
                .as_deref()
                .and_then(|value| uuid::Uuid::parse_str(value).ok())
                .map(TenantId::from_uuid);
        }
    }
    if principal.is_none() {
        let jar = CookieJar::from_headers(headers);
        if let Some(raw) = jar.get(SESSION_COOKIE) {
            if let Ok(Some(session)) = service.resolve_session_cookie(raw) {
                principal = Some(session.principal);
                tenant = session.tenant;
            }
        }
    }
    let Some(principal_id) = principal else {
        return Err(redirect(&admin_url(&service, "/admin/login"), None));
    };
    let tenant_id = tenant.or_else(|| service.default_tenant()).ok_or_else(|| {
        html_response(
            StatusCode::FORBIDDEN,
            layout(
                "Forbidden",
                "Tenant required",
                "<p class=\"error\">A tenant context is required.</p>",
            ),
        )
    })?;
    if !service.is_admin(tenant_id, principal_id) {
        return Err(html_response(
            StatusCode::FORBIDDEN,
            layout(
                "Forbidden",
                "Administrator access required",
                "<p class=\"error\">Your account does not have administrator permissions for this tenant.</p>",
            ),
        ));
    }
    Ok(HtmlAuth {
        principal_id,
        tenant_id,
    })
}

async fn admin_root(State(service): State<AuthService>) -> Response {
    redirect(&admin_url(&service, "/admin/dashboard"), None)
}

async fn admin_login_page(State(service): State<AuthService>) -> Response {
    let body = "<section><form method=\"post\" action=\"/admin/login\"><label>Email<input name=\"email\" type=\"email\" required style=\"width:100%\"></label><label>Password<input name=\"password\" type=\"password\" required style=\"width:100%\"></label><label>Tenant (optional)<input name=\"tenant\" style=\"width:100%\"></label><button type=\"submit\">Sign in</button></form><p class=\"muted\">Need an account? <a href=\"/admin/register\">Register</a></p></section>";
    page_response(&service, StatusCode::OK, layout("Login", "Sign in", body))
}

async fn admin_login_submit(
    State(service): State<AuthService>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let form = match parse_form(&body) {
        Ok(form) => form,
        Err(_) => {
            return html_response(
                StatusCode::BAD_REQUEST,
                layout(
                    "Login",
                    "Sign in",
                    "<p class=\"error\">Invalid form submission.</p>",
                ),
            )
        }
    };
    let email = form.get("email").map(String::as_str).unwrap_or("").trim();
    let password = form.get("password").map(String::as_str).unwrap_or("");
    let tenant = form
        .get("tenant")
        .map(String::as_str)
        .filter(|v| !v.trim().is_empty());
    if email.is_empty() || password.is_empty() {
        return html_response(
            StatusCode::BAD_REQUEST,
            layout(
                "Login",
                "Sign in",
                "<p class=\"error\">Email and password are required.</p>",
            ),
        );
    }
    let meta = request_meta(&headers, None, None, None);
    let policy = service
        .resolve_tenant(tenant)
        .map(|tenant_id| service.password_policy(Some(tenant_id)))
        .unwrap_or_else(|_| service.password_policy(None));
    let _ = policy;
    let tenant_id = match service.resolve_tenant(tenant) {
        Ok(tenant) => tenant,
        Err(error) => {
            return html_response(
                StatusCode::BAD_REQUEST,
                layout(
                    "Login",
                    "Sign in",
                    &format!(
                        "<p class=\"error\">{}</p>",
                        escape_html(&error.public_message)
                    ),
                ),
            )
        }
    };
    // The console always requests a server session cookie (mode = session).
    match service.login(
        email,
        password,
        Some(&tenant_id.to_string()),
        Some("session"),
        false,
        &meta,
    ) {
        Ok(outcome) => {
            if outcome.requires_mfa {
                return html_response(
                    StatusCode::UNAUTHORIZED,
                    layout(
                        "Login",
                        "Sign in",
                        "<p class=\"error\">MFA is required. Complete the MFA challenge through the API first.</p>",
                    ),
                );
            }
            let Some(tokens) = outcome.tokens else {
                return html_response(
                    StatusCode::UNAUTHORIZED,
                    layout(
                        "Login",
                        "Sign in",
                        "<p class=\"error\">Login did not issue a session.</p>",
                    ),
                );
            };
            if !service.is_admin(tenant_id, outcome.user.id) {
                return html_response(
                    StatusCode::FORBIDDEN,
                    layout(
                        "Login",
                        "Sign in",
                        "<p class=\"error\">Administrator access required.</p>",
                    ),
                );
            }
            redirect(
                &admin_url(&service, "/admin/dashboard"),
                tokens.session_cookie,
            )
        }
        Err(error) => html_response(
            StatusCode::UNAUTHORIZED,
            layout(
                "Login",
                "Sign in",
                &format!(
                    "<p class=\"error\">{}</p>",
                    escape_html(&error.public_message)
                ),
            ),
        ),
    }
}

async fn admin_register_page(State(service): State<AuthService>) -> Response {
    let body = "<section><form method=\"post\" action=\"/admin/register\"><label>Email<input name=\"email\" type=\"email\" required style=\"width:100%\"></label><label>Password<input name=\"password\" type=\"password\" required style=\"width:100%\"></label><label>Tenant (optional)<input name=\"tenant\" style=\"width:100%\"></label><button type=\"submit\">Register</button></form></section>";
    page_response(
        &service,
        StatusCode::OK,
        layout("Register", "Register", body),
    )
}

async fn admin_register_submit(State(service): State<AuthService>, body: Bytes) -> Response {
    let form = match parse_form(&body) {
        Ok(form) => form,
        Err(_) => {
            return html_response(
                StatusCode::BAD_REQUEST,
                layout(
                    "Register",
                    "Register",
                    "<p class=\"error\">Invalid form submission.</p>",
                ),
            )
        }
    };
    let email = form.get("email").map(String::as_str).unwrap_or("").trim();
    let password = form.get("password").map(String::as_str).unwrap_or("");
    let tenant = form
        .get("tenant")
        .map(String::as_str)
        .filter(|v| !v.trim().is_empty());
    match service.register(Some(email), None, Some(password), tenant, json!({})) {
        Ok(_) => redirect(&admin_url(&service, "/admin/login?registered=1"), None),
        Err(error) => html_response(
            StatusCode::BAD_REQUEST,
            layout(
                "Register",
                "Register",
                &format!(
                    "<p class=\"error\">{}</p>",
                    escape_html(&error.public_message)
                ),
            ),
        ),
    }
}

async fn admin_logout(State(service): State<AuthService>) -> Response {
    let cookie = service.clear_session_cookie().ok().flatten();
    redirect(&admin_url(&service, "/admin/login"), cookie)
}

async fn admin_dashboard(State(service): State<AuthService>, headers: HeaderMap) -> Response {
    let context = match html_context(&service, &headers) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let tenant = context.tenant_id;
    let users = service.list_users(tenant).unwrap_or_default();
    let roles = service.list_roles(tenant).unwrap_or_default();
    let sessions = service
        .store()
        .list(KIND_REFRESH_FAMILY, Some(tenant), None)
        .unwrap_or_default();
    let active_sessions = sessions
        .iter()
        .filter(|record| record.data.get("revoked_at").is_none_or(Value::is_null))
        .count();
    let mut audit = service
        .list_audit_events(Some(tenant), 10)
        .unwrap_or_default();
    audit.truncate(10);
    let branding = service.tenant_branding(tenant);
    let name = branding
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("Eghil Auth")
        .to_string();
    let mut rows = String::new();
    for event in audit {
        rows.push_str(&format!(
            "<tr><td>{}</td><td>{}</td><td>{}</td></tr>",
            escape_html(event.get("event").and_then(Value::as_str).unwrap_or("")),
            escape_html(
                event
                    .get("occurred_at")
                    .and_then(Value::as_str)
                    .unwrap_or("")
            ),
            if event
                .get("success")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                "success"
            } else {
                "failure"
            }
        ));
    }
    let body = format!(
        "<section><p class=\"muted\">Principal <code>{principal}</code> &middot; Tenant <code>{tenant}</code></p><h2>{name}</h2><p>Users: <strong>{users}</strong> &middot; Roles: <strong>{roles}</strong> &middot; Active sessions: <strong>{sessions}</strong></p></section><section><h2>Recent audit events</h2><table><thead><tr><th>Event</th><th>Occurred</th><th>Outcome</th></tr></thead><tbody>{rows}</tbody></table></section>",
        principal = escape_html(&context.principal_id.to_string()),
        tenant = escape_html(&tenant.to_string()),
        name = escape_html(&name),
        users = users.len(),
        roles = roles.len(),
        sessions = active_sessions,
    );
    page_response(
        &service,
        StatusCode::OK,
        layout("Dashboard", "Dashboard", &body),
    )
}

async fn admin_users_page(State(service): State<AuthService>, headers: HeaderMap) -> Response {
    let context = match html_context(&service, &headers) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let users = service.list_users(context.tenant_id).unwrap_or_default();
    let mut rows = String::new();
    for user in users {
        let id = user.id.to_string();
        let active = matches!(user.status, eghil_identity::PrincipalStatus::Active);
        rows.push_str(&format!(
            "<tr><td><code>{id}</code></td><td>{email}</td><td>{status:?}</td><td>{verified}</td><td><form class=\"inline\" method=\"post\" action=\"/admin/users/{id}/{action}\"><button type=\"submit\">{label}</button></form></td></tr>",
            id = escape_html(&id),
            email = escape_html(user.email.as_deref().unwrap_or("-")),
            status = user.status,
            verified = if user.email_verified { "yes" } else { "no" },
            action = if active { "ban" } else { "activate" },
            label = if active { "Ban" } else { "Activate" },
        ));
    }
    let body = format!(
        "<section><table><thead><tr><th>ID</th><th>Email</th><th>Status</th><th>Verified</th><th>Action</th></tr></thead><tbody>{rows}</tbody></table></section>"
    );
    page_response(&service, StatusCode::OK, layout("Users", "Users", &body))
}

async fn admin_user_action(
    service: AuthService,
    headers: HeaderMap,
    id: String,
    ban: bool,
) -> Response {
    let context = match html_context(&service, &headers) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let Ok(uuid) = uuid::Uuid::parse_str(id.trim()) else {
        return html_response(
            StatusCode::BAD_REQUEST,
            layout("Users", "Users", "<p class=\"error\">Invalid user id.</p>"),
        );
    };
    let principal = PrincipalId::from_uuid(uuid);
    let result = if ban {
        service.ban_user(context.tenant_id, principal)
    } else {
        service.activate_user(context.tenant_id, principal)
    };
    match result {
        Ok(_) => redirect(&admin_url(&service, "/admin/users"), None),
        Err(error) => html_response(
            StatusCode::BAD_REQUEST,
            layout(
                "Users",
                "Users",
                &format!(
                    "<p class=\"error\">{}</p>",
                    escape_html(&error.public_message)
                ),
            ),
        ),
    }
}

async fn admin_user_ban(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    admin_user_action(service, headers, id, true).await
}

async fn admin_user_activate(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    admin_user_action(service, headers, id, false).await
}

async fn admin_roles_page(State(service): State<AuthService>, headers: HeaderMap) -> Response {
    let context = match html_context(&service, &headers) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let roles = service.list_roles(context.tenant_id).unwrap_or_default();
    let mut rows = String::new();
    for role in roles {
        rows.push_str(&format!(
            "<tr><td>{key}</td><td>{name}</td><td>{perm}</td><td>{active}</td></tr>",
            key = escape_html(&role.role_key),
            name = escape_html(&role.display_name),
            perm = escape_html(&role.permissions.join(", ")),
            active = if role.active { "yes" } else { "no" },
        ));
    }
    let body = format!(
        "<section><table><thead><tr><th>Key</th><th>Name</th><th>Permissions</th><th>Active</th></tr></thead><tbody>{rows}</tbody></table></section><section><h2>Create role</h2><form method=\"post\" action=\"/admin/roles/create\"><label>Role key<input name=\"role_key\" required></label><label>Display name<input name=\"display_name\"></label><label>Permissions (comma separated)<input name=\"permissions\" placeholder=\"auth.admin, identity.roles.manage\" style=\"width:100%\"></label><button type=\"submit\">Create role</button></form></section>"
    );
    page_response(&service, StatusCode::OK, layout("Roles", "Roles", &body))
}

async fn admin_role_create(
    State(service): State<AuthService>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let context = match html_context(&service, &headers) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let form = match parse_form(&body) {
        Ok(form) => form,
        Err(_) => {
            return html_response(
                StatusCode::BAD_REQUEST,
                layout(
                    "Roles",
                    "Roles",
                    "<p class=\"error\">Invalid form submission.</p>",
                ),
            )
        }
    };
    let role_key = form
        .get("role_key")
        .map(String::as_str)
        .unwrap_or("")
        .trim();
    let display_name = form
        .get("display_name")
        .map(String::as_str)
        .filter(|v| !v.trim().is_empty())
        .unwrap_or(role_key);
    let permissions: Vec<String> = form
        .get("permissions")
        .map(|value| {
            value
                .split(',')
                .map(str::trim)
                .filter(|item| !item.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    match service.create_role(context.tenant_id, role_key, display_name, permissions) {
        Ok(_) => redirect(&admin_url(&service, "/admin/roles"), None),
        Err(error) => html_response(
            StatusCode::BAD_REQUEST,
            layout(
                "Roles",
                "Roles",
                &format!(
                    "<p class=\"error\">{}</p>",
                    escape_html(&error.public_message)
                ),
            ),
        ),
    }
}

async fn admin_settings_page(State(service): State<AuthService>, headers: HeaderMap) -> Response {
    let context = match html_context(&service, &headers) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let settings = service.get_tenant_settings(context.tenant_id);
    let body = format!(
        "<section><form method=\"post\" action=\"/admin/settings\"><label>Display name<input name=\"display_name\" value=\"{}\" style=\"width:100%\"></label><label>Logo URL<input name=\"logo_url\" value=\"{}\" style=\"width:100%\"></label><label>Primary color<input name=\"primary_color\" value=\"{}\"></label><label>Secondary color<input name=\"secondary_color\" value=\"{}\"></label><label>Accent color<input name=\"accent_color\" value=\"{}\"></label><label>Support email<input name=\"support_email\" value=\"{}\" style=\"width:100%\"></label><button type=\"submit\">Save settings</button></form></section>",
        escape_html(settings.display_name.as_deref().unwrap_or("")),
        escape_html(settings.logo_url.as_deref().unwrap_or("")),
        escape_html(&settings.primary_color),
        escape_html(&settings.secondary_color),
        escape_html(&settings.accent_color),
        escape_html(settings.support_email.as_deref().unwrap_or("")),
    );
    page_response(
        &service,
        StatusCode::OK,
        layout("Settings", "Tenant settings", &body),
    )
}

async fn admin_settings_submit(
    State(service): State<AuthService>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let context = match html_context(&service, &headers) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let form = match parse_form(&body) {
        Ok(form) => form,
        Err(_) => {
            return html_response(
                StatusCode::BAD_REQUEST,
                layout(
                    "Settings",
                    "Tenant settings",
                    "<p class=\"error\">Invalid form submission.</p>",
                ),
            )
        }
    };
    let mut patch = serde_json::Map::new();
    for key in ["display_name", "logo_url", "support_email"] {
        if let Some(value) = form.get(key) {
            patch.insert(
                key.to_string(),
                if value.trim().is_empty() {
                    Value::Null
                } else {
                    json!(value.trim())
                },
            );
        }
    }
    for key in ["primary_color", "secondary_color", "accent_color"] {
        if let Some(value) = form.get(key).filter(|value| !value.trim().is_empty()) {
            patch.insert(key.to_string(), json!(value.trim()));
        }
    }
    match service.update_tenant_settings(context.tenant_id, &Value::Object(patch)) {
        Ok(_) => redirect(&admin_url(&service, "/admin/settings"), None),
        Err(error) => html_response(
            StatusCode::BAD_REQUEST,
            layout(
                "Settings",
                "Tenant settings",
                &format!(
                    "<p class=\"error\">{}</p>",
                    escape_html(&error.public_message)
                ),
            ),
        ),
    }
}

// --------------------------------------------------------------- OpenAPI

fn operation(summary: &str, tag: &str) -> Value {
    json!({
        "summary": summary,
        "tags": [tag],
        "responses": {
            "200": { "description": "OK" },
            "400": { "description": "Validation error", "content": { "application/json": { "schema": { "$ref": "#/components/schemas/Error" } } } },
            "401": { "description": "Unauthenticated" }
        }
    })
}

fn path_operation(method: &str, summary: &str, tag: &str) -> Value {
    let mut object = serde_json::Map::new();
    object.insert(method.to_string(), operation(summary, tag));
    Value::Object(object)
}

pub fn openapi_spec(service: &AuthService) -> Value {
    let base = service.config().base_url.trim_end_matches('/');
    let mut paths = serde_json::Map::new();
    let mut add = |path: &str, method: &str, summary: &str, tag: &str| {
        let entry = paths.entry(path.to_string()).or_insert_with(|| json!({}));
        if let (Some(map), Some(op)) = (
            entry.as_object_mut(),
            path_operation(method, summary, tag).as_object(),
        ) {
            for (key, value) in op {
                map.insert(key.clone(), value.clone());
            }
        }
    };
    // Auth core
    add("/auth/login", "post", "Password login", "Authentication");
    add(
        "/auth/register",
        "post",
        "Register account",
        "Authentication",
    );
    add(
        "/auth/register/lazy",
        "post",
        "Lazy registration",
        "Authentication",
    );
    add(
        "/auth/refresh",
        "post",
        "Rotate refresh token",
        "Authentication",
    );
    add(
        "/auth/logout",
        "post",
        "Logout current session",
        "Authentication",
    );
    add("/auth/me", "get", "Current principal", "Authentication");
    add(
        "/auth/confirm",
        "post",
        "Confirm password (sudo step-up)",
        "Authentication",
    );
    add(
        "/auth/password/change",
        "post",
        "Change password",
        "Authentication",
    );
    add(
        "/auth/password-reset/request",
        "post",
        "Request password reset",
        "Authentication",
    );
    add(
        "/auth/password-reset/complete",
        "post",
        "Complete password reset",
        "Authentication",
    );
    add(
        "/auth/password/strength",
        "post",
        "Password strength meter",
        "Authentication",
    );
    add(
        "/auth/password/status",
        "get",
        "Password age/expiry status",
        "Authentication",
    );
    add(
        "/auth/magic-link/request",
        "post",
        "Request magic link",
        "Authentication",
    );
    add(
        "/auth/magic-link/consume",
        "post",
        "Consume magic link",
        "Authentication",
    );
    add("/auth/otp/request", "post", "Request OTP", "MFA");
    add("/auth/otp/verify", "post", "Verify OTP", "MFA");
    add("/auth/login/otp", "post", "OTP login", "MFA");
    add("/auth/mfa/totp/setup", "post", "TOTP enrolment", "MFA");
    add("/auth/mfa/totp/confirm", "post", "Confirm TOTP", "MFA");
    add("/auth/mfa/totp/disable", "post", "Disable TOTP", "MFA");
    add("/auth/mfa/verify", "post", "Verify MFA ticket", "MFA");
    add("/auth/mfa/status", "get", "MFA status", "MFA");
    add("/auth/passkeys", "get", "List passkeys", "WebAuthn");
    add(
        "/auth/passkeys/register/begin",
        "post",
        "Begin passkey registration",
        "WebAuthn",
    );
    add(
        "/auth/passkeys/register/finish",
        "post",
        "Finish passkey registration",
        "WebAuthn",
    );
    add(
        "/auth/passkeys/login/begin",
        "post",
        "Begin passkey login",
        "WebAuthn",
    );
    add(
        "/auth/passkeys/login/finish",
        "post",
        "Finish passkey login",
        "WebAuthn",
    );
    add(
        "/auth/passkeys/{id}",
        "delete",
        "Delete passkey",
        "WebAuthn",
    );
    add("/auth/flow/start", "post", "Start auth flow", "Flows");
    add("/auth/flow/{id}", "get", "Get auth flow", "Flows");
    add(
        "/auth/flow/{id}/resume",
        "post",
        "Resume auth flow",
        "Flows",
    );
    add(
        "/auth/flow/{id}/submit",
        "post",
        "Submit auth flow step",
        "Flows",
    );
    add(
        "/auth/verify/email/send",
        "post",
        "Send email verification",
        "Verification",
    );
    add(
        "/auth/verify/email",
        "get",
        "Confirm email verification",
        "Verification",
    );
    add(
        "/auth/verify/phone/send",
        "post",
        "Send phone verification",
        "Verification",
    );
    add(
        "/auth/verify/phone/confirm",
        "post",
        "Confirm phone verification",
        "Verification",
    );
    add(
        "/auth/profile/complete",
        "post",
        "Complete profile",
        "Profile",
    );
    add("/auth/profile", "patch", "Update profile", "Profile");
    add("/auth/health", "get", "Health check", "System");
    add("/health", "get", "Health check", "System");
    // Sessions, sudo, devices
    add("/auth/sessions", "get", "List own sessions", "Sessions");
    add(
        "/auth/sessions/revoke-all",
        "post",
        "Revoke all own sessions",
        "Sessions",
    );
    add(
        "/auth/sessions/{family_id}",
        "delete",
        "Revoke own session",
        "Sessions",
    );
    add("/auth/activity", "get", "Login activity", "Sessions");
    add("/auth/devices", "get", "List trusted devices", "Devices");
    add(
        "/auth/devices/{device_id}/trust",
        "post",
        "Trust a device",
        "Devices",
    );
    add(
        "/auth/devices/{device_id}",
        "delete",
        "Revoke a device",
        "Devices",
    );
    add("/auth/sudo", "post", "Enter sudo mode", "Sessions");
    add("/auth/sudo/status", "get", "Sudo status", "Sessions");
    add("/auth/sudo/leave", "post", "Leave sudo mode", "Sessions");
    // OIDC/OAuth
    add(
        "/.well-known/openid-configuration",
        "get",
        "OIDC discovery",
        "OIDC",
    );
    add("/auth/certs", "get", "JWKS", "OIDC");
    add("/auth/authorize", "get", "Authorization endpoint", "OIDC");
    add("/auth/token", "post", "Token endpoint", "OIDC");
    add(
        "/auth/introspect",
        "post",
        "Token introspection (RFC 7662)",
        "OIDC",
    );
    add("/auth/userinfo", "get", "UserInfo endpoint", "OIDC");
    add("/auth/revoke", "post", "Token revocation", "OIDC");
    add(
        "/auth/register/client",
        "post",
        "Dynamic client registration",
        "OIDC",
    );
    add("/auth/oidc/login", "get", "Start OIDC RP login", "OIDC");
    add("/auth/oidc/callback", "get", "OIDC RP callback", "OIDC");
    // SAML
    add("/auth/saml/metadata", "get", "SAML SP metadata", "SAML");
    add(
        "/auth/saml/login",
        "get",
        "Start SP-initiated SAML login",
        "SAML",
    );
    add(
        "/auth/saml/acs",
        "post",
        "SAML assertion consumer service",
        "SAML",
    );
    add(
        "/auth/saml/logout",
        "post",
        "Start SAML single logout",
        "SAML",
    );
    add(
        "/auth/saml/slo",
        "post",
        "SAML single logout endpoint",
        "SAML",
    );
    // SCIM
    add(
        "/scim/v2/ServiceProviderConfig",
        "get",
        "SCIM service provider config",
        "SCIM",
    );
    add("/scim/v2/Schemas", "get", "SCIM schemas", "SCIM");
    add(
        "/scim/v2/ResourceTypes",
        "get",
        "SCIM resource types",
        "SCIM",
    );
    add("/scim/v2/Bulk", "post", "SCIM bulk operations", "SCIM");
    add("/scim/v2/Users", "get", "List SCIM users", "SCIM");
    add("/scim/v2/Users", "post", "Create SCIM user", "SCIM");
    add("/scim/v2/Users/{id}", "get", "Get SCIM user", "SCIM");
    add("/scim/v2/Users/{id}", "put", "Replace SCIM user", "SCIM");
    add("/scim/v2/Users/{id}", "patch", "Patch SCIM user", "SCIM");
    add("/scim/v2/Users/{id}", "delete", "Delete SCIM user", "SCIM");
    add("/scim/v2/Groups", "get", "List SCIM groups", "SCIM");
    add("/scim/v2/Groups", "post", "Create SCIM group", "SCIM");
    add("/scim/v2/Groups/{id}", "get", "Get SCIM group", "SCIM");
    add("/scim/v2/Groups/{id}", "put", "Replace SCIM group", "SCIM");
    add("/scim/v2/Groups/{id}", "patch", "Patch SCIM group", "SCIM");
    add(
        "/scim/v2/Groups/{id}",
        "delete",
        "Delete SCIM group",
        "SCIM",
    );
    // Admin
    add("/auth/admin/users", "get", "List users", "Admin");
    add("/auth/admin/users/{id}", "get", "Get user", "Admin");
    add(
        "/auth/admin/users/{id}/ban",
        "post",
        "Suspend user",
        "Admin",
    );
    add(
        "/auth/admin/users/{id}/activate",
        "post",
        "Activate user",
        "Admin",
    );
    add("/auth/admin/roles", "get", "List roles", "Admin");
    add("/auth/admin/roles", "post", "Create role", "Admin");
    add("/auth/admin/roles/{id}", "patch", "Update role", "Admin");
    add("/auth/admin/roles/{id}", "delete", "Delete role", "Admin");
    add(
        "/auth/admin/roles/{id}/assign",
        "post",
        "Assign role",
        "Admin",
    );
    add(
        "/auth/admin/roles/{id}/revoke",
        "post",
        "Revoke role",
        "Admin",
    );
    add(
        "/auth/admin/organizations",
        "get",
        "List organizations",
        "Admin",
    );
    add(
        "/auth/admin/organizations",
        "post",
        "Create organization",
        "Admin",
    );
    add(
        "/auth/admin/subscriptions",
        "get",
        "Get subscription",
        "Admin",
    );
    add(
        "/auth/admin/subscriptions",
        "post",
        "Assign subscription",
        "Admin",
    );
    add("/auth/admin/sessions", "get", "List sessions", "Admin");
    add(
        "/auth/admin/sessions/{family_id}",
        "delete",
        "Revoke session",
        "Admin",
    );
    add(
        "/auth/admin/audit",
        "get",
        "List audit events",
        "Compliance",
    );
    add(
        "/auth/admin/audit/export",
        "get",
        "Export audit events",
        "Compliance",
    );
    add(
        "/auth/admin/audit/verify-chain",
        "get",
        "Verify audit hash chain",
        "Compliance",
    );
    add(
        "/auth/admin/audit/purge",
        "post",
        "Purge audit events before cutoff",
        "Compliance",
    );
    add(
        "/auth/admin/audit/stream",
        "get",
        "Realtime audit stream (SSE/NDJSON)",
        "Compliance",
    );
    add(
        "/auth/admin/users/{id}/export",
        "get",
        "GDPR data export",
        "Compliance",
    );
    add(
        "/auth/admin/users/{id}/erase",
        "delete",
        "GDPR erasure",
        "Compliance",
    );
    add("/auth/admin/tenants", "get", "List tenants", "Tenants");
    add("/auth/admin/tenants", "post", "Create tenant", "Tenants");
    add("/auth/admin/tenants/{id}", "get", "Get tenant", "Tenants");
    add(
        "/auth/admin/tenants/{id}/suspend",
        "post",
        "Suspend tenant",
        "Tenants",
    );
    add(
        "/auth/admin/tenants/{id}/activate",
        "post",
        "Activate tenant",
        "Tenants",
    );
    add(
        "/auth/admin/tenants/{id}",
        "delete",
        "Delete tenant",
        "Tenants",
    );
    add(
        "/auth/admin/tenants/{id}/settings",
        "get",
        "Get tenant settings",
        "Tenants",
    );
    add(
        "/auth/admin/tenants/{id}/settings",
        "patch",
        "Update tenant settings",
        "Tenants",
    );
    add(
        "/auth/admin/tenants/{id}/domains",
        "get",
        "List custom domains",
        "Tenants",
    );
    add(
        "/auth/admin/tenants/{id}/domains",
        "post",
        "Claim custom domain",
        "Tenants",
    );
    add(
        "/auth/admin/tenants/{id}/domains/verify",
        "post",
        "Verify custom domain",
        "Tenants",
    );
    add(
        "/auth/admin/tenants/{id}/domains/{domain}",
        "delete",
        "Remove custom domain",
        "Tenants",
    );
    add(
        "/auth/admin/password-policy",
        "get",
        "Get tenant password policy",
        "Policy",
    );
    add(
        "/auth/admin/password-policy",
        "patch",
        "Update tenant password policy",
        "Policy",
    );
    add(
        "/auth/admin/policies",
        "get",
        "List ABAC policies",
        "Policy",
    );
    add(
        "/auth/admin/policies",
        "post",
        "Create ABAC policy",
        "Policy",
    );
    add(
        "/auth/admin/policies/{id}",
        "get",
        "Get ABAC policy",
        "Policy",
    );
    add(
        "/auth/admin/policies/{id}",
        "patch",
        "Update ABAC policy",
        "Policy",
    );
    add(
        "/auth/admin/policies/{id}",
        "delete",
        "Delete ABAC policy",
        "Policy",
    );
    add(
        "/auth/admin/policies/evaluate",
        "post",
        "Evaluate ABAC policies",
        "Policy",
    );
    add(
        "/auth/admin/policies/simulate",
        "post",
        "Simulate ABAC policy",
        "Policy",
    );
    add("/auth/admin/hooks", "get", "List hooks", "Extensions");
    add("/auth/admin/hooks", "post", "Create hook", "Extensions");
    add(
        "/auth/admin/hooks/{id}",
        "delete",
        "Delete hook",
        "Extensions",
    );
    add(
        "/auth/admin/hooks/evaluate",
        "post",
        "Evaluate hook expression",
        "Extensions",
    );
    add("/auth/admin/webhooks", "get", "List webhooks", "Extensions");
    add(
        "/auth/admin/webhooks",
        "post",
        "Create webhook",
        "Extensions",
    );
    add(
        "/auth/admin/webhooks/{id}",
        "patch",
        "Update webhook",
        "Extensions",
    );
    add(
        "/auth/admin/webhooks/{id}",
        "delete",
        "Delete webhook",
        "Extensions",
    );
    add(
        "/auth/admin/webhooks/{id}/test",
        "post",
        "Send webhook test event",
        "Extensions",
    );
    add(
        "/auth/admin/webhooks/deliveries",
        "get",
        "List webhook deliveries",
        "Extensions",
    );
    add(
        "/auth/admin/jwt/rotate",
        "post",
        "Rotate JWT signing key",
        "Security",
    );
    add(
        "/auth/admin/security/posture",
        "get",
        "Security posture snapshot",
        "Security",
    );
    add(
        "/auth/admin/anomalies",
        "get",
        "Anomaly detector snapshot",
        "Observability",
    );
    add(
        "/auth/admin/metrics",
        "get",
        "Metrics snapshot",
        "Observability",
    );
    add(
        "/auth/admin/metrics/prometheus",
        "get",
        "Prometheus metrics",
        "Observability",
    );
    add(
        "/auth/admin/shards",
        "get",
        "Shard routing status",
        "Observability",
    );
    add("/graphql", "post", "GraphQL endpoint", "GraphQL");
    add(
        "/api-docs/openapi.json",
        "get",
        "OpenAPI 3 document",
        "Docs",
    );
    add("/swagger-ui", "get", "Swagger UI", "Docs");
    add(
        "/admin/login",
        "get",
        "Admin console login page",
        "Admin Console",
    );
    add(
        "/admin/dashboard",
        "get",
        "Admin console dashboard",
        "Admin Console",
    );
    add(
        "/admin/users",
        "get",
        "Admin console users",
        "Admin Console",
    );
    add(
        "/admin/roles",
        "get",
        "Admin console roles",
        "Admin Console",
    );
    add(
        "/admin/settings",
        "get",
        "Admin console settings",
        "Admin Console",
    );
    json!({
        "openapi": "3.0.3",
        "info": {
            "title": "Eghil Auth API",
            "version": "1.0.0",
            "description": "Native EGHIL authentication, authorization, SSO, SCIM, compliance and extension API.",
        },
        "servers": [{ "url": base }],
        "tags": [
            { "name": "Authentication" }, { "name": "MFA" }, { "name": "WebAuthn" },
            { "name": "OIDC" }, { "name": "SAML" }, { "name": "SCIM" }, { "name": "Admin" },
            { "name": "Compliance" }, { "name": "Tenants" }, { "name": "Policy" },
            { "name": "Extensions" }, { "name": "GraphQL" }, { "name": "Observability" },
        ],
        "security": [{ "bearerAuth": [] }, { "sessionCookie": [] }],
        "paths": paths,
        "components": {
            "securitySchemes": {
                "bearerAuth": { "type": "http", "scheme": "bearer", "bearerFormat": "JWT" },
                "sessionCookie": { "type": "apiKey", "in": "cookie", "name": "eghil_session" },
            },
            "schemas": {
                "Error": {
                    "type": "object",
                    "properties": {
                        "type": { "type": "string" },
                        "title": { "type": "string" },
                        "status": { "type": "integer" },
                        "detail": { "type": "string" },
                        "message": { "type": "string" },
                        "error": { "type": "string" },
                        "code": { "type": "string" },
                    },
                },
                "User": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "string", "format": "uuid" },
                        "email": { "type": "string", "nullable": true },
                        "phone": { "type": "string", "nullable": true },
                        "status": { "type": "string" },
                        "email_verified": { "type": "boolean" },
                        "tenant_id": { "type": "string", "format": "uuid", "nullable": true },
                    },
                },
                "TokenResponse": {
                    "type": "object",
                    "properties": {
                        "access_token": { "type": "string" },
                        "refresh_token": { "type": "string" },
                        "token_type": { "type": "string" },
                        "expires_in": { "type": "integer" },
                        "scope": { "type": "string" },
                    },
                },
                "IntrospectionResponse": {
                    "type": "object",
                    "properties": {
                        "active": { "type": "boolean" },
                        "scope": { "type": "string" },
                        "client_id": { "type": "string", "nullable": true },
                        "username": { "type": "string", "nullable": true },
                        "token_type": { "type": "string" },
                        "exp": { "type": "integer" },
                        "iat": { "type": "integer" },
                        "sub": { "type": "string" },
                        "aud": { "type": "string" },
                        "iss": { "type": "string" },
                        "jti": { "type": "string" },
                    },
                },
            },
        },
    })
}

async fn openapi_json(State(service): State<AuthService>) -> Json<Value> {
    Json(openapi_spec(&service))
}

async fn swagger_ui(State(service): State<AuthService>) -> Response {
    let spec_url = format!(
        "{}/api-docs/openapi.json",
        service.config().base_url.trim_end_matches('/')
    );
    let html = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>Eghil Auth API Docs</title><link rel=\"stylesheet\" href=\"https://unpkg.com/swagger-ui-dist@5/swagger-ui.css\"></head><body><div id=\"swagger-ui\"></div><script src=\"https://unpkg.com/swagger-ui-dist@5/swagger-ui-bundle.js\"></script><script>window.onload=function(){{if(window.SwaggerUIBundle){{window.ui=SwaggerUIBundle({{url:\"{spec_url}\",dom_id:\"#swagger-ui\"}});}}else{{document.getElementById(\"swagger-ui\").innerHTML=\"<p>OpenAPI document: <a href=\\\"{spec_url}\\\">{spec_url}</a></p>\";}}}};</script></body></html>",
        spec_url = escape_html(&spec_url)
    );
    html_response(StatusCode::OK, html)
}

// ---------------------------------------------------------------- metrics

pub fn metrics_snapshot(service: &AuthService) -> Value {
    let counters = service.metric_counters();
    let users = service
        .principals()
        .list_all()
        .map(|p| p.len())
        .unwrap_or(0);
    let tenants = service.list_tenants().map(|t| t.len()).unwrap_or(0);
    let sessions = service
        .store()
        .list(KIND_REFRESH_FAMILY, None, None)
        .map(|rows| {
            rows.into_iter()
                .filter(|row| row.data.get("revoked_at").is_none_or(Value::is_null))
                .count()
        })
        .unwrap_or(0);
    let audit_events = service
        .store()
        .list(KIND_AUDIT_EVENT, None, None)
        .map(|rows| rows.len())
        .unwrap_or(0);
    json!({
        "counters": counters,
        "gauges": {
            "users": users,
            "tenants": tenants,
            "active_sessions": sessions,
            "audit_events": audit_events,
        },
        "audit_chain": service.verify_audit_chain().ok(),
        "anomaly_metrics": {
            "login_latency_ms": service.anomaly_samples("login_latency_ms"),
            "login_attempts": service.anomaly_samples("login_attempts"),
        },
    })
}

pub fn prometheus_text(service: &AuthService) -> String {
    let snapshot = metrics_snapshot(service);
    let mut out = String::new();
    out.push_str("# TYPE eghil_auth_events_total counter\n");
    if let Some(counters) = snapshot.get("counters").and_then(Value::as_object) {
        for (name, value) in counters {
            let sanitized: String = name
                .chars()
                .map(|ch| {
                    if ch.is_ascii_alphanumeric() || ch == '_' {
                        ch
                    } else {
                        '_'
                    }
                })
                .collect();
            let metric = if sanitized.starts_with("auth_") {
                format!("eghil_{sanitized}")
            } else {
                format!("eghil_auth_{sanitized}")
            };
            out.push_str(&format!("{metric} {}\n", value.as_i64().unwrap_or(0)));
        }
    }
    out.push_str(&format!(
        "# TYPE eghil_auth_users gauge\neghil_auth_users {}\n",
        snapshot["gauges"]["users"]
    ));
    out.push_str(&format!(
        "# TYPE eghil_auth_tenants gauge\neghil_auth_tenants {}\n",
        snapshot["gauges"]["tenants"]
    ));
    out.push_str(&format!(
        "# TYPE eghil_auth_active_sessions gauge\neghil_auth_active_sessions {}\n",
        snapshot["gauges"]["active_sessions"]
    ));
    out.push_str(&format!(
        "# TYPE eghil_auth_audit_events gauge\neghil_auth_audit_events {}\n",
        snapshot["gauges"]["audit_events"]
    ));
    out
}

async fn admin_metrics(State(service): State<AuthService>, headers: HeaderMap) -> Response {
    if let Err(_response) = html_context(&service, &headers) {
        // Metrics may also be requested by an administrator over bearer auth
        // without an admin console session; fall back to JSON API auth.
        let handler = |service: &AuthService| -> Result<Value, AppError> {
            let context = {
                let principal = resolve_api_principal(service, &headers)?;
                (principal.0, principal.1)
            };
            if !service.is_admin(context.1, context.0) {
                return Err(AppError::denied("administrator role is required"));
            }
            Ok(metrics_snapshot(service))
        };
        return match handler(&service) {
            Ok(value) => Json(value).into_response(),
            Err(error) => crate::error::error_json(&error).into_response(),
        };
    }
    Json(metrics_snapshot(&service)).into_response()
}

async fn admin_metrics_prometheus(
    State(service): State<AuthService>,
    headers: HeaderMap,
) -> Response {
    let allowed = {
        let context = match resolve_api_principal(&service, &headers) {
            Ok(context) => context,
            Err(error) => return crate::error::error_json(&error).into_response(),
        };
        service.is_admin(context.1, context.0)
    };
    if !allowed {
        return crate::error::error_json(&AppError::denied("administrator role is required"))
            .into_response();
    }
    let mut response = (StatusCode::OK, prometheus_text(&service)).into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; version=0.0.4; charset=utf-8"),
    );
    response
}

fn resolve_api_principal(
    service: &AuthService,
    headers: &HeaderMap,
) -> Result<(PrincipalId, TenantId), AppError> {
    if let Some(token) = eghil_http::bearer_token(headers) {
        let claims = service.verify_bearer_or_pat(token)?;
        let principal = uuid::Uuid::parse_str(&claims.sub)
            .map(PrincipalId::from_uuid)
            .map_err(|_| AppError::unauthenticated())?;
        let tenant = claims
            .tenant
            .as_deref()
            .and_then(|value| uuid::Uuid::parse_str(value).ok())
            .map(TenantId::from_uuid)
            .or_else(|| service.default_tenant())
            .ok_or_else(|| AppError::denied("tenant context is required"))?;
        return Ok((principal, tenant));
    }
    let jar = CookieJar::from_headers(headers);
    let raw = jar
        .get(SESSION_COOKIE)
        .ok_or_else(AppError::unauthenticated)?;
    let session = service
        .resolve_session_cookie(raw)?
        .ok_or_else(AppError::unauthenticated)?;
    let tenant = session
        .tenant
        .or_else(|| service.default_tenant())
        .ok_or_else(|| AppError::denied("tenant context is required"))?;
    Ok((session.principal, tenant))
}
