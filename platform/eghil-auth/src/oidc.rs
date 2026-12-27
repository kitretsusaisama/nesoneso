//! OIDC/OAuth 2.1 provider and OIDC relying-party support.
//!
//! Provider endpoints: discovery, JWKS, authorize, token, userinfo, revocation.
//! Relying-party login: discovery, PKCE S256, state/nonce validation, token
//! exchange, JWKS signature verification (RS256/384/512, ES256, EdDSA), account
//! linking and local session issuance.

use std::time::Duration as StdDuration;

use base64::Engine;
use eghil_foundation::{AppError, MembershipId, PrincipalId, TenantId};
use eghil_identity::{Membership, MembershipStatus, Principal, PrincipalStatus};
use eghil_tokens::{pkce_s256_challenge, valid_code_verifier};
use ring::signature::{
    UnparsedPublicKey, ECDSA_P256_SHA256_FIXED, RSA_PKCS1_2048_8192_SHA256,
    RSA_PKCS1_2048_8192_SHA384, RSA_PKCS1_2048_8192_SHA512,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::audit::AuthAuditEvent;
use crate::error::{invalid_credentials, invalid_token};
use crate::jwt::{JwtAudience, JwtClaims};
use crate::mfa::{
    b64url_decode, constant_time_eq, deserialize_sealed, open_secret, random_token, seal_secret,
    serialize_sealed, sha256_hex,
};
use crate::service::{
    AuthService, LoginOutcome, RequestMeta, KIND_FEDERATED_IDENTITY, KIND_OAUTH_CLIENT,
    KIND_OIDC_CODE, KIND_OIDC_STATE, KIND_PROFILE, KIND_REFRESH, KIND_REFRESH_FAMILY,
    KIND_SSO_CONNECTION,
};
use crate::store::AuthRecord;

const B64: base64::engine::general_purpose::GeneralPurpose =
    base64::engine::general_purpose::URL_SAFE_NO_PAD;
const MAX_HTTP_BODY: usize = 512 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OidcClientView {
    pub id: Uuid,
    pub name: String,
    pub client_id: String,
    pub public_client: bool,
    pub redirect_uris: Vec<String>,
    pub scopes: Vec<String>,
    #[serde(with = "time::serde::iso8601")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OidcClientRow {
    id: Uuid,
    name: String,
    client_id: String,
    public_client: bool,
    client_secret_hash: Option<String>,
    redirect_uris: Vec<String>,
    scopes: Vec<String>,
    created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthorizeRequest {
    pub client_id: String,
    pub redirect_uri: String,
    pub response_type: String,
    pub scope: String,
    pub state: Option<String>,
    pub nonce: Option<String>,
    pub code_challenge: String,
    pub code_challenge_method: String,
}

#[derive(Debug, Clone, Default)]
pub struct TokenRequest {
    pub grant_type: String,
    pub code: Option<String>,
    pub redirect_uri: Option<String>,
    pub code_verifier: Option<String>,
    pub refresh_token: Option<String>,
    pub client_id: String,
    pub client_secret: Option<String>,
    pub scope: Option<String>,
}

impl AuthService {
    // ---------------------------------------------------------- client registry

    pub fn register_oauth_client(
        &self,
        name: &str,
        redirect_uris: Vec<String>,
        scopes: Vec<String>,
        public_client: bool,
    ) -> Result<(OidcClientView, Option<String>), AppError> {
        let name = name.trim();
        if name.is_empty() || name.len() > 160 || name.chars().any(char::is_control) {
            return Err(AppError::validation("client name is invalid"));
        }
        if redirect_uris.is_empty() || redirect_uris.len() > 32 {
            return Err(AppError::validation(
                "between 1 and 32 redirect URIs are required",
            ));
        }
        for uri in &redirect_uris {
            validate_redirect_uri(uri)?;
        }
        let mut scopes = if scopes.is_empty() {
            vec![
                "openid".to_string(),
                "profile".to_string(),
                "email".to_string(),
                "offline_access".to_string(),
                "api".to_string(),
            ]
        } else {
            scopes
        };
        scopes.sort();
        scopes.dedup();
        for scope in &scopes {
            validate_scope_token(scope)?;
        }
        let client_id = Uuid::now_v7().to_string();
        let secret = if public_client {
            None
        } else {
            Some(random_token(32))
        };
        let secret_hash = match &secret {
            Some(secret) => Some(self.hash_password_value(secret)?),
            None => None,
        };
        let now = self.now();
        let row = OidcClientRow {
            id: Uuid::now_v7(),
            name: name.to_string(),
            client_id: client_id.clone(),
            public_client,
            client_secret_hash: secret_hash,
            redirect_uris: redirect_uris.clone(),
            scopes: scopes.clone(),
            created_at: now,
        };
        let data = serde_json::to_value(&row)
            .map_err(|_| AppError::internal("oauth client serialization failed"))?;
        // The client registry is global, like the framework `oauth_clients` table.
        self.store().insert(AuthRecord::new(
            KIND_OAUTH_CLIENT,
            client_id.clone(),
            data,
            now,
        ))?;
        let view = OidcClientView {
            id: row.id,
            name: row.name,
            client_id,
            public_client,
            redirect_uris,
            scopes,
            created_at: now,
        };
        Ok((view, secret))
    }

    pub fn list_oauth_clients(&self) -> Result<Vec<OidcClientView>, AppError> {
        let mut out = Vec::new();
        for record in self.store().list(KIND_OAUTH_CLIENT, None, None)? {
            let row: OidcClientRow = serde_json::from_value(record.data)
                .map_err(|_| AppError::internal("oauth client record is corrupt"))?;
            out.push(OidcClientView {
                id: row.id,
                name: row.name,
                client_id: row.client_id,
                public_client: row.public_client,
                redirect_uris: row.redirect_uris,
                scopes: row.scopes,
                created_at: row.created_at,
            });
        }
        Ok(out)
    }

    fn oauth_client_row(&self, client_id: &str) -> Result<Option<OidcClientRow>, AppError> {
        let Some(record) = self.store().get(KIND_OAUTH_CLIENT, client_id)? else {
            return Ok(None);
        };
        let row: OidcClientRow = serde_json::from_value(record.data)
            .map_err(|_| AppError::internal("oauth client record is corrupt"))?;
        Ok(Some(row))
    }

    fn authenticate_oauth_client(
        &self,
        client_id: &str,
        client_secret: Option<&str>,
    ) -> Result<OidcClientRow, AppError> {
        let row = self
            .oauth_client_row(client_id)?
            .ok_or_else(invalid_credentials)?;
        if row.public_client {
            if client_secret.is_some_and(|value| !value.is_empty()) {
                return Err(invalid_credentials());
            }
            return Ok(row);
        }
        let Some(secret) = client_secret.filter(|s| !s.is_empty()) else {
            return Err(invalid_credentials());
        };
        let stored = row.client_secret_hash.as_deref().unwrap_or("");
        if stored.is_empty() || !self.verify_password_hash(stored, secret) {
            return Err(invalid_credentials());
        }
        Ok(row)
    }

    // ------------------------------------------------------------- provider

    pub fn oidc_discovery(&self) -> Value {
        let base = self.config().base_url.trim_end_matches('/');
        json!({
            "issuer": self.config().issuer,
            "authorization_endpoint": format!("{base}/auth/authorize"),
            "token_endpoint": format!("{base}/auth/token"),
            "userinfo_endpoint": format!("{base}/auth/userinfo"),
            "jwks_uri": format!("{base}/auth/certs"),
            "revocation_endpoint": format!("{base}/auth/revoke"),
            "introspection_endpoint": format!("{base}/auth/introspect"),
            "registration_endpoint": format!("{base}/auth/register/client"),
            "response_types_supported": ["code", "token", "id_token", "id_token token"],
            "grant_types_supported": ["authorization_code", "client_credentials", "refresh_token"],
            "subject_types_supported": ["public"],
            "id_token_signing_alg_values_supported": ["ES256"],
            "scopes_supported": ["openid", "profile", "email", "phone", "offline_access", "api"],
            "token_endpoint_auth_methods_supported": ["client_secret_basic", "client_secret_post", "none"],
            "introspection_endpoint_auth_methods_supported": ["client_secret_basic", "client_secret_post"],
            "code_challenge_methods_supported": ["S256"],
            "claims_supported": ["sub", "iss", "aud", "exp", "iat", "nbf", "jti", "nonce", "email", "email_verified", "name", "preferred_username", "tenant", "scope", "client_id", "token_use"],
        })
    }

    pub fn oidc_jwks(&self) -> Value {
        self.jwt().jwks()
    }

    pub fn oidc_authorize(
        &self,
        req: &AuthorizeRequest,
        principal_id: PrincipalId,
        tenant: TenantId,
    ) -> Result<String, AppError> {
        let row = self
            .oauth_client_row(&req.client_id)?
            .ok_or_else(|| AppError::validation("unknown oauth client"))?;
        let response_type = req.response_type.trim();
        let is_code = response_type == "code";
        let is_id_token = response_type == "id_token" || response_type == "id_token token";
        let is_access_token = response_type == "token" || response_type == "id_token token";
        if !is_code && !is_id_token && !is_access_token {
            return Err(AppError::validation(
                "response_type must be code, token, id_token or id_token token",
            ));
        }
        if !row.redirect_uris.iter().any(|uri| uri == &req.redirect_uri) {
            return Err(AppError::validation("redirect_uri is not registered"));
        }
        if req
            .state
            .as_deref()
            .is_some_and(|state| state.len() > 1024 || state.chars().any(char::is_control))
        {
            return Err(AppError::validation("state is invalid"));
        }
        let scopes: Vec<&str> = req.scope.split_whitespace().collect();
        if scopes.is_empty() || !scopes.contains(&"openid") {
            return Err(AppError::validation("openid scope is required"));
        }
        for scope in &scopes {
            validate_scope_token(scope)?;
            if !row.scopes.iter().any(|allowed| allowed == scope) {
                return Err(AppError::validation(format!(
                    "scope is not registered for this client: {scope}"
                )));
            }
        }
        if is_code {
            if req.code_challenge_method != "S256" {
                return Err(AppError::validation("code_challenge_method must be S256"));
            }
            if req.code_challenge.len() < 43 || req.code_challenge.len() > 128 {
                return Err(AppError::validation("code_challenge is invalid"));
            }
        } else if is_id_token {
            let nonce_ok = req
                .nonce
                .as_deref()
                .is_some_and(|nonce| !nonce.is_empty() && nonce.len() <= 512);
            if !nonce_ok {
                return Err(AppError::validation(
                    "nonce is required for implicit id_token responses",
                ));
            }
        }
        let principal = self
            .principals()
            .by_id(principal_id)?
            .ok_or_else(invalid_token)?;
        if principal.status != PrincipalStatus::Active
            || self
                .memberships()
                .active_for(principal_id, tenant)?
                .is_none()
        {
            return Err(AppError::denied("no active membership for this tenant"));
        }
        let now = self.now();
        if !is_code {
            let scope = scopes.join(" ");
            let family_id = Uuid::now_v7().to_string();
            let mut redirect = req.redirect_uri.clone();
            let mut implicit_access_token: Option<String> = None;
            if is_access_token {
                let token = self.sign_access_for(
                    &principal,
                    tenant,
                    &family_id,
                    &scope,
                    &req.client_id,
                    "oidc",
                )?;
                redirect = append_fragment(&redirect, "access_token", &token);
                redirect = append_fragment(&redirect, "token_type", "Bearer");
                redirect = append_fragment(
                    &redirect,
                    "expires_in",
                    &self.config().access_ttl_secs.to_string(),
                );
                implicit_access_token = Some(token);
            }
            if is_id_token {
                let at_hash = implicit_access_token.as_ref().map(|token| {
                    let digest = Sha256::digest(token.as_bytes());
                    B64.encode(&digest[..16])
                });
                let claims = JwtClaims {
                    iss: self.config().issuer.clone(),
                    sub: principal.id.to_string(),
                    aud: JwtAudience::One(req.client_id.clone()),
                    exp: now.unix_timestamp() + self.config().access_ttl_secs,
                    iat: now.unix_timestamp(),
                    nbf: None,
                    jti: Uuid::now_v7().to_string(),
                    tenant: Some(tenant.to_string()),
                    scope: Some(scope.clone()),
                    sid: Some(family_id.clone()),
                    nonce: req.nonce.clone(),
                    azp: Some(req.client_id.clone()),
                    at_hash,
                    auth_time: Some(now.unix_timestamp()),
                    amr: Some(vec!["pwd".into()]),
                    email: principal.email.clone(),
                    email_verified: Some(principal.email_verified_at.is_some()),
                    name: None,
                    preferred_username: principal.email.clone().or(principal.phone.clone()),
                    token_use: Some("id".into()),
                    extra: Default::default(),
                };
                let id_token = self.jwt().sign(&claims)?;
                redirect = append_fragment(&redirect, "id_token", &id_token);
            }
            if let Some(state) = &req.state {
                redirect = append_fragment(&redirect, "state", state);
            }
            self.record_audit(
                AuthAuditEvent::new("auth.oidc.authorize", true)
                    .principal(principal_id)
                    .tenant(tenant)
                    .meta(json!({ "client_id": req.client_id, "response_type": response_type })),
            );
            return Ok(redirect);
        }
        let code = random_token(32);
        let code_key = sha256_hex(&code);
        let record = AuthRecord::new(
            KIND_OIDC_CODE,
            code_key,
            json!({
                "client_id": req.client_id,
                "redirect_uri": req.redirect_uri,
                "scope": scopes.join(" "),
                "nonce": req.nonce,
                "code_challenge": req.code_challenge,
                "principal_id": principal_id,
                "tenant_id": tenant,
                "auth_time": now.unix_timestamp(),
                "consumed_at": Value::Null,
            }),
            now,
        )
        .tenant(tenant)
        .principal(principal_id)
        .expires(now + Duration::minutes(5));
        self.store().insert(record)?;
        let mut redirect = append_query(&req.redirect_uri, "code", &code);
        if let Some(state) = &req.state {
            redirect = append_query(&redirect, "state", state);
        }
        self.record_audit(
            AuthAuditEvent::new("auth.oidc.authorize", true)
                .principal(principal_id)
                .tenant(tenant)
                .meta(json!({ "client_id": req.client_id })),
        );
        Ok(redirect)
    }

    pub fn oidc_token(&self, req: &TokenRequest) -> Result<Value, AppError> {
        match req.grant_type.as_str() {
            "authorization_code" => self.oidc_exchange_code(req),
            "refresh_token" => self.oidc_refresh_grant(req),
            "client_credentials" => self.oidc_client_credentials_grant(req),
            other => Err(AppError::validation(format!(
                "unsupported grant_type: {other}"
            ))),
        }
    }

    fn oidc_exchange_code(&self, req: &TokenRequest) -> Result<Value, AppError> {
        let client =
            self.authenticate_oauth_client(&req.client_id, req.client_secret.as_deref())?;
        let code = req
            .code
            .as_deref()
            .filter(|value| !value.is_empty() && value.len() <= 512)
            .ok_or_else(invalid_token)?;
        let verifier = req
            .code_verifier
            .as_deref()
            .filter(|value| valid_code_verifier(value))
            .ok_or_else(invalid_token)?;
        let redirect_uri = req.redirect_uri.as_deref().ok_or_else(invalid_token)?;
        let key = sha256_hex(code);
        let now = self.now();
        let record = self.store().update_with(KIND_OIDC_CODE, &key, &mut |row| {
            if row.expired(now)
                || row
                    .data
                    .get("consumed_at")
                    .is_some_and(|value| !value.is_null())
            {
                return Err(invalid_token());
            }
            if row.data.get("client_id").and_then(Value::as_str) != Some(client.client_id.as_str())
            {
                return Err(invalid_token());
            }
            if row.data.get("redirect_uri").and_then(Value::as_str) != Some(redirect_uri) {
                return Err(invalid_token());
            }
            let expected_challenge = row
                .data
                .get("code_challenge")
                .and_then(Value::as_str)
                .unwrap_or("");
            let computed = pkce_s256_challenge(verifier);
            if !constant_time_eq(expected_challenge.as_bytes(), computed.as_bytes()) {
                return Err(invalid_token());
            }
            row.data["consumed_at"] = json!(now.unix_timestamp());
            Ok(())
        })?;
        let principal_id: PrincipalId = serde_json::from_value(
            record
                .data
                .get("principal_id")
                .cloned()
                .ok_or_else(invalid_token)?,
        )
        .map_err(|_| invalid_token())?;
        let tenant: TenantId = serde_json::from_value(
            record
                .data
                .get("tenant_id")
                .cloned()
                .ok_or_else(invalid_token)?,
        )
        .map_err(|_| invalid_token())?;
        let scope = record
            .data
            .get("scope")
            .and_then(Value::as_str)
            .unwrap_or("openid")
            .to_string();
        let nonce = record
            .data
            .get("nonce")
            .and_then(Value::as_str)
            .map(str::to_string);
        let auth_time = record.data.get("auth_time").and_then(Value::as_i64);
        let principal = self
            .principals()
            .by_id(principal_id)?
            .ok_or_else(invalid_token)?;
        if principal.status != PrincipalStatus::Active
            || self
                .memberships()
                .active_for(principal_id, tenant)?
                .is_none()
        {
            return Err(invalid_token());
        }
        self.issue_oidc_tokens(
            &principal,
            tenant,
            &client.client_id,
            &scope,
            nonce,
            auth_time,
            &client.scopes,
        )
    }

    fn oidc_refresh_grant(&self, req: &TokenRequest) -> Result<Value, AppError> {
        let client =
            self.authenticate_oauth_client(&req.client_id, req.client_secret.as_deref())?;
        let refresh = req
            .refresh_token
            .as_deref()
            .filter(|value| !value.is_empty() && value.len() <= 512)
            .ok_or_else(invalid_token)?;
        let hash = sha256_hex(refresh);
        let record = self
            .store()
            .get(KIND_REFRESH, &hash)?
            .ok_or_else(invalid_token)?;
        if record.data.get("client_id").and_then(Value::as_str) != Some(client.client_id.as_str()) {
            return Err(invalid_token());
        }
        let refreshed = self.refresh(refresh)?;
        Ok(json!({
            "access_token": refreshed.access_token,
            "token_type": refreshed.token_type,
            "expires_in": refreshed.expires_in,
            "refresh_token": refreshed.refresh_token,
            "scope": refreshed.scope,
        }))
    }

    /// OAuth 2.1 client credentials grant for confidential (service) clients.
    /// The issued access token has no end-user principal; `sub` is the client
    /// id and `client_id`/`token_use` claims let resource servers authorize it.
    fn oidc_client_credentials_grant(&self, req: &TokenRequest) -> Result<Value, AppError> {
        let client =
            self.authenticate_oauth_client(&req.client_id, req.client_secret.as_deref())?;
        if client.public_client {
            return Err(AppError::validation(
                "client_credentials requires a confidential client",
            ));
        }
        let requested: Vec<String> = req
            .scope
            .as_deref()
            .map(|value| value.split_whitespace().map(str::to_string).collect())
            .unwrap_or_else(|| {
                client
                    .scopes
                    .iter()
                    .filter(|scope| {
                        !matches!(
                            scope.as_str(),
                            "openid" | "profile" | "email" | "phone" | "offline_access"
                        )
                    })
                    .cloned()
                    .collect()
            });
        let scope_list = if requested.is_empty() {
            vec!["api".to_string()]
        } else {
            requested
        };
        for scope in &scope_list {
            validate_scope_token(scope)?;
            if !client.scopes.iter().any(|allowed| allowed == scope) {
                return Err(AppError::validation(format!(
                    "scope is not registered for this client: {scope}"
                )));
            }
            if scope == "offline_access" || scope == "openid" {
                return Err(AppError::validation(format!(
                    "scope cannot be used with client_credentials: {scope}"
                )));
            }
        }
        let scope = scope_list.join(" ");
        let now = self.now();
        let claims = JwtClaims {
            iss: self.config().issuer.clone(),
            sub: client.client_id.clone(),
            aud: JwtAudience::One(client.client_id.clone()),
            exp: now.unix_timestamp() + self.config().access_ttl_secs,
            iat: now.unix_timestamp(),
            nbf: None,
            jti: Uuid::now_v7().to_string(),
            tenant: None,
            scope: Some(scope.clone()),
            sid: Some(format!("client:{}", client.client_id)),
            nonce: None,
            azp: Some(client.client_id.clone()),
            at_hash: None,
            auth_time: None,
            amr: Some(vec!["client_credentials".into()]),
            email: None,
            email_verified: None,
            name: Some(client.name.clone()),
            preferred_username: Some(client.client_id.clone()),
            token_use: Some("access".into()),
            extra: Default::default(),
        };
        let mut claims = claims;
        claims
            .extra
            .insert("client_id".into(), json!(client.client_id));
        claims
            .extra
            .insert("grant_type".into(), json!("client_credentials"));
        let access_token = self.jwt().sign(&claims)?;
        self.record_audit(
            AuthAuditEvent::new("auth.oauth.client_credentials", true)
                .meta(json!({ "client_id": client.client_id, "scope": scope })),
        );
        Ok(json!({
            "access_token": access_token,
            "token_type": "Bearer",
            "expires_in": self.config().access_ttl_secs,
            "scope": scope,
        }))
    }

    /// RFC 7662 token introspection. Only confidential clients may call this;
    /// public/refresh tokens are inspected without ever echoing the token.
    pub fn oidc_introspect(
        &self,
        client_id: &str,
        client_secret: Option<&str>,
        token: &str,
        token_type_hint: Option<&str>,
    ) -> Result<Value, AppError> {
        let _client = self.authenticate_oauth_client(client_id, client_secret)?;
        if token.is_empty() || token.len() > 16 * 1024 {
            return Err(AppError::validation("token is required"));
        }
        let now = self.now();
        let is_jwt = token.split('.').count() == 3;
        if is_jwt && token_type_hint != Some("refresh_token") {
            if let Ok(claims) = self.verify_access_token_any_audience(token) {
                let active = claims.exp > now.unix_timestamp()
                    && claims
                        .nbf
                        .is_none_or(|nbf| now.unix_timestamp() >= nbf - 60);
                if !active {
                    return Ok(json!({ "active": false }));
                }
                let mut body = json!({
                    "active": true,
                    "scope": claims.scope,
                    "client_id": claims.azp.clone().or(claims.extra.get("client_id").and_then(Value::as_str).map(str::to_string)),
                    "username": claims.preferred_username,
                    "token_type": "Bearer",
                    "exp": claims.exp,
                    "iat": claims.iat,
                    "nbf": claims.nbf.unwrap_or(claims.iat),
                    "sub": claims.sub,
                    "aud": claims.aud,
                    "iss": claims.iss,
                    "jti": claims.jti,
                    "tenant": claims.tenant,
                    "token_use": claims.token_use,
                });
                if let Some(email) = claims.email {
                    body["email"] = json!(email);
                }
                return Ok(body);
            }
        }
        // Refresh token introspection.
        let hash = sha256_hex(token);
        if let Some(record) = self.store().get(KIND_REFRESH, &hash)? {
            let expired = record.expires_at.is_some_and(|expires| now >= expires);
            let consumed = record
                .data
                .get("consumed_at")
                .is_some_and(|value| !value.is_null());
            let revoked = record
                .data
                .get("revoked_at")
                .is_some_and(|value| !value.is_null());
            let family_id = record
                .data
                .get("family_id")
                .and_then(Value::as_str)
                .unwrap_or("");
            if expired
                || consumed
                || revoked
                || family_id.is_empty()
                || self.session_revoked(family_id)
            {
                return Ok(json!({ "active": false }));
            }
            let principal_id: Option<PrincipalId> = record
                .data
                .get("principal_id")
                .cloned()
                .and_then(|value| serde_json::from_value(value).ok());
            let username = principal_id
                .and_then(|id| self.principals().by_id(id).ok().flatten())
                .and_then(|principal| principal.email.or(principal.phone));
            return Ok(json!({
                "active": true,
                "scope": record.data.get("scope"),
                "client_id": record.data.get("client_id"),
                "username": username,
                "token_type": "refresh_token",
                "exp": record.expires_at.map(|value| value.unix_timestamp()),
                "iat": record.data.get("created_at"),
                "sub": record.data.get("principal_id"),
                "tenant": record.data.get("tenant_id"),
                "jti": record.key,
            }));
        }
        Ok(json!({ "active": false }))
    }

    pub(crate) fn issue_oidc_tokens(
        &self,
        principal: &Principal,
        tenant: TenantId,
        client_id: &str,
        scope: &str,
        nonce: Option<String>,
        auth_time: Option<i64>,
        allowed_scopes: &[String],
    ) -> Result<Value, AppError> {
        let now = self.now();
        let family_id = Uuid::now_v7().to_string();
        let refresh_plain = random_token(32);
        let refresh_hash = sha256_hex(&refresh_plain);
        self.store().insert(
            AuthRecord::new(
                KIND_REFRESH_FAMILY,
                family_id.clone(),
                json!({
                    "principal_id": principal.id,
                    "tenant_id": tenant,
                    "client_id": client_id,
                    "revoked_at": Value::Null,
                }),
                now,
            )
            .tenant(tenant)
            .principal(principal.id),
        )?;
        let offline = scope.split_whitespace().any(|s| s == "offline_access")
            || allowed_scopes.iter().any(|s| s == "offline_access");
        if offline {
            self.store().insert(
                AuthRecord::new(
                    KIND_REFRESH,
                    refresh_hash,
                    json!({
                        "family_id": family_id,
                        "principal_id": principal.id,
                        "tenant_id": tenant,
                        "scope": scope,
                        "client_id": client_id,
                        "auth_method": "authorization_code",
                        "created_at": now.unix_timestamp(),
                        "consumed_at": Value::Null,
                        "replaced_by": Value::Null,
                        "revoked_at": Value::Null,
                    }),
                    now,
                )
                .tenant(tenant)
                .principal(principal.id)
                .expires(now + Duration::seconds(self.config().refresh_ttl_secs)),
            )?;
        }
        let access_token =
            self.sign_access_for(principal, tenant, &family_id, scope, client_id, "oidc")?;
        let at_hash = {
            let digest = Sha256::digest(access_token.as_bytes());
            B64.encode(&digest[..16])
        };
        let mut id_claims = JwtClaims {
            iss: self.config().issuer.clone(),
            sub: principal.id.to_string(),
            aud: JwtAudience::One(client_id.to_string()),
            exp: now.unix_timestamp() + self.config().access_ttl_secs,
            iat: now.unix_timestamp(),
            nbf: None,
            jti: Uuid::now_v7().to_string(),
            tenant: Some(tenant.to_string()),
            scope: Some(scope.to_string()),
            sid: Some(family_id.clone()),
            nonce,
            azp: Some(client_id.to_string()),
            at_hash: Some(at_hash),
            auth_time,
            amr: Some(vec!["pwd".into()]),
            email: principal.email.clone(),
            email_verified: Some(principal.email_verified_at.is_some()),
            name: None,
            preferred_username: principal.email.clone().or(principal.phone.clone()),
            token_use: Some("id".into()),
            extra: Default::default(),
        };
        id_claims
            .extra
            .insert("phone_number".into(), json!(principal.phone));
        let id_token = self.jwt().sign(&id_claims)?;
        let mut body = json!({
            "access_token": access_token,
            "token_type": "Bearer",
            "expires_in": self.config().access_ttl_secs,
            "scope": scope,
            "id_token": id_token,
        });
        if offline {
            body["refresh_token"] = json!(refresh_plain);
        }
        self.record_audit(
            AuthAuditEvent::new("auth.oidc.token_issued", true)
                .principal(principal.id)
                .tenant(tenant)
                .meta(json!({ "client_id": client_id })),
        );
        Ok(body)
    }

    pub fn oidc_userinfo(&self, bearer: &str) -> Result<Value, AppError> {
        let claims = self.verify_access_token_any_audience(bearer)?;
        let principal_id = Uuid::parse_str(&claims.sub)
            .map(PrincipalId::from_uuid)
            .map_err(|_| invalid_token())?;
        let principal = self
            .principals()
            .by_id(principal_id)?
            .ok_or_else(invalid_token)?;
        Ok(json!({
            "sub": claims.sub,
            "email": principal.email,
            "email_verified": principal.email_verified_at.is_some(),
            "phone_number": principal.phone,
            "phone_number_verified": self.phone_verified(principal.id),
            "preferred_username": principal.email.or(principal.phone),
            "tenant": claims.tenant,
            "aud": claims.aud,
            "scope": claims.scope,
        }))
    }

    pub fn oidc_revoke(&self, token: &str) -> Result<(), AppError> {
        if token.is_empty() || token.len() > 4096 {
            return Err(invalid_token());
        }
        let _ = self.revoke_refresh_token(token);
        if let Ok(claims) = self.verify_access_token_any_audience(token) {
            if let Some(sid) = claims.sid {
                let _ = self.revoke_family(&sid, "oidc_revoke");
            }
        }
        Ok(())
    }

    // ------------------------------------------------------- OIDC client (RP)

    pub fn create_oidc_connection(
        &self,
        tenant: TenantId,
        display_name: &str,
        issuer: &str,
        discovery_url: Option<&str>,
        client_id: &str,
        client_secret: &str,
        redirect_uri: &str,
        scopes: Vec<String>,
    ) -> Result<Value, AppError> {
        let display_name = display_name.trim();
        if display_name.is_empty() || display_name.len() > 160 {
            return Err(AppError::validation("connection display_name is required"));
        }
        validate_external_url(issuer)?;
        if let Some(url) = discovery_url {
            validate_external_url(url)?;
        }
        if client_id.trim().is_empty() || client_id.len() > 256 {
            return Err(AppError::validation("client_id is invalid"));
        }
        if client_secret.trim().is_empty() || client_secret.len() > 512 {
            return Err(AppError::validation("client_secret is invalid"));
        }
        validate_redirect_uri(redirect_uri)?;
        let scopes = if scopes.is_empty() {
            vec![
                "openid".to_string(),
                "profile".to_string(),
                "email".to_string(),
            ]
        } else {
            scopes
        };
        for scope in &scopes {
            validate_scope_token(scope)?;
        }
        if !scopes.iter().any(|s| s == "openid") {
            return Err(AppError::validation(
                "OIDC connection requires openid scope",
            ));
        }
        let envelope = seal_secret(&self.config().sealing_key, client_secret)?;
        let now = self.now();
        let id = Uuid::now_v7().to_string();
        let data = json!({
            "id": id,
            "tenant_id": tenant,
            "protocol": "oidc",
            "display_name": display_name,
            "issuer": issuer.trim_end_matches('/'),
            "discovery_url": discovery_url,
            "client_id": client_id,
            "client_secret": serialize_sealed(&envelope),
            "redirect_uri": redirect_uri,
            "scopes": scopes,
            "enabled": true,
            "created_at": now.unix_timestamp(),
        });
        self.store()
            .insert(AuthRecord::new(KIND_SSO_CONNECTION, id.clone(), data, now).tenant(tenant))?;
        self.record_audit(
            AuthAuditEvent::new("auth.sso.connection_created", true)
                .tenant(tenant)
                .meta(json!({ "connection_id": id, "protocol": "oidc", "issuer": issuer })),
        );
        Ok(json!({
            "id": id,
            "tenant_id": tenant,
            "protocol": "oidc",
            "display_name": display_name,
            "issuer": issuer,
            "client_id": client_id,
            "redirect_uri": redirect_uri,
            "scopes": scopes,
            "enabled": true,
        }))
    }

    pub fn list_oidc_connections(&self, tenant: TenantId) -> Result<Vec<Value>, AppError> {
        let mut out = Vec::new();
        for record in self.store().list(KIND_SSO_CONNECTION, Some(tenant), None)? {
            if record.data.get("protocol").and_then(Value::as_str) != Some("oidc") {
                continue;
            }
            let mut obj = record.data.clone();
            if let Some(map) = obj.as_object_mut() {
                map.remove("client_secret");
            }
            out.push(obj);
        }
        Ok(out)
    }

    pub fn delete_sso_connection(
        &self,
        tenant: TenantId,
        connection_id: &str,
    ) -> Result<(), AppError> {
        let record = self
            .store()
            .get(KIND_SSO_CONNECTION, connection_id)?
            .ok_or_else(|| AppError::not_found("sso connection"))?;
        if record.tenant_id != Some(tenant) {
            return Err(AppError::not_found("sso connection"));
        }
        self.store().delete(KIND_SSO_CONNECTION, connection_id)?;
        self.record_audit(
            AuthAuditEvent::new("auth.sso.connection_deleted", true)
                .tenant(tenant)
                .meta(json!({ "connection_id": connection_id })),
        );
        Ok(())
    }

    pub async fn oidc_login_start(
        &self,
        tenant: TenantId,
        connection_id: Option<&str>,
    ) -> Result<Value, AppError> {
        let connection = self.find_oidc_connection(tenant, connection_id)?;
        let issuer = connection
            .data
            .get("issuer")
            .and_then(Value::as_str)
            .ok_or_else(|| AppError::validation("connection missing issuer"))?;
        let discovery_url = connection
            .data
            .get("discovery_url")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| {
                format!(
                    "{}/.well-known/openid-configuration",
                    issuer.trim_end_matches('/')
                )
            });
        validate_external_url(&discovery_url)?;
        let metadata = fetch_json(&discovery_url).await?;
        let auth_endpoint = metadata
            .get("authorization_endpoint")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                AppError::validation("provider discovery has no authorization_endpoint")
            })?;
        validate_external_url(auth_endpoint)?;
        let state = random_token(32);
        let nonce = random_token(32);
        let verifier = random_token(32);
        if !valid_code_verifier(&verifier) {
            return Err(AppError::internal("generated PKCE verifier is invalid"));
        }
        let challenge = pkce_s256_challenge(&verifier);
        let now = self.now();
        let client_id = connection
            .data
            .get("client_id")
            .and_then(Value::as_str)
            .ok_or_else(|| AppError::validation("connection missing client_id"))?
            .to_string();
        let redirect_uri = connection
            .data
            .get("redirect_uri")
            .and_then(Value::as_str)
            .ok_or_else(|| AppError::validation("connection missing redirect_uri"))?
            .to_string();
        let scopes: Vec<String> = connection
            .data
            .get("scopes")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_else(|| vec!["openid".into()]);
        let record = AuthRecord::new(
            KIND_OIDC_STATE,
            sha256_hex(&state),
            json!({
                "connection_id": connection.key,
                "nonce": nonce,
                "code_verifier": verifier,
                "tenant_id": tenant,
                "consumed_at": Value::Null,
            }),
            now,
        )
        .tenant(tenant)
        .expires(now + Duration::seconds(self.config().challenge_ttl_secs));
        let record_key = record.key.clone();
        self.store().insert(record)?;
        let url = format!(
            "{}?response_type=code&client_id={}&redirect_uri={}&scope={}&state={}&nonce={}&code_challenge={}&code_challenge_method=S256",
            auth_endpoint,
            url_encode(&client_id),
            url_encode(&redirect_uri),
            url_encode(&scopes.join(" ")),
            url_encode(&state),
            url_encode(&nonce),
            url_encode(&challenge),
        );
        self.record_audit(
            AuthAuditEvent::new("auth.sso.oidc_login_started", true)
                .tenant(tenant)
                .meta(json!({ "connection_id": record_key })),
        );
        Ok(json!({ "redirect_url": url, "state": state }))
    }

    pub async fn oidc_callback(
        &self,
        code: &str,
        state: &str,
        meta: &RequestMeta,
    ) -> Result<LoginOutcome, AppError> {
        if code.trim().is_empty() || state.trim().is_empty() || code.len() > 4096 {
            return Err(invalid_token());
        }
        let state_key = sha256_hex(state);
        let now = self.now();
        let state_record = self
            .store()
            .update_with(KIND_OIDC_STATE, &state_key, &mut |row| {
                if row.expired(now)
                    || row
                        .data
                        .get("consumed_at")
                        .is_some_and(|value| !value.is_null())
                {
                    return Err(invalid_token());
                }
                row.data["consumed_at"] = json!(now.unix_timestamp());
                Ok(())
            })
            .map_err(|error| {
                if matches!(error.code.as_str(), "KSN_NOT_FOUND") {
                    invalid_token()
                } else {
                    error
                }
            })?;
        let tenant: TenantId = serde_json::from_value(
            state_record
                .data
                .get("tenant_id")
                .cloned()
                .ok_or_else(invalid_token)?,
        )
        .map_err(|_| invalid_token())?;
        let connection_id = state_record
            .data
            .get("connection_id")
            .and_then(Value::as_str)
            .ok_or_else(invalid_token)?;
        let nonce = state_record
            .data
            .get("nonce")
            .and_then(Value::as_str)
            .ok_or_else(invalid_token)?
            .to_string();
        let verifier = state_record
            .data
            .get("code_verifier")
            .and_then(Value::as_str)
            .ok_or_else(invalid_token)?
            .to_string();
        let connection = self
            .store()
            .get(KIND_SSO_CONNECTION, connection_id)?
            .ok_or_else(invalid_token)?;
        if connection.tenant_id != Some(tenant)
            || connection.data.get("enabled").and_then(Value::as_bool) != Some(true)
        {
            return Err(invalid_token());
        }
        let issuer = connection
            .data
            .get("issuer")
            .and_then(Value::as_str)
            .ok_or_else(invalid_token)?;
        let discovery_url = connection
            .data
            .get("discovery_url")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| {
                format!(
                    "{}/.well-known/openid-configuration",
                    issuer.trim_end_matches('/')
                )
            });
        validate_external_url(&discovery_url)?;
        let metadata = fetch_json(&discovery_url).await?;
        let token_endpoint = metadata
            .get("token_endpoint")
            .and_then(Value::as_str)
            .ok_or_else(|| AppError::validation("provider discovery has no token_endpoint"))?;
        validate_external_url(token_endpoint)?;
        let jwks_uri = metadata
            .get("jwks_uri")
            .and_then(Value::as_str)
            .ok_or_else(|| AppError::validation("provider discovery has no jwks_uri"))?;
        validate_external_url(jwks_uri)?;
        let client_id = connection
            .data
            .get("client_id")
            .and_then(Value::as_str)
            .ok_or_else(invalid_token)?;
        let redirect_uri = connection
            .data
            .get("redirect_uri")
            .and_then(Value::as_str)
            .ok_or_else(invalid_token)?;
        let sealed = deserialize_sealed(
            connection
                .data
                .get("client_secret")
                .ok_or_else(invalid_token)?,
        )?;
        let client_secret = open_secret(&self.config().sealing_key, &sealed)?;
        let token_json = self
            .exchange_oidc_code(
                token_endpoint,
                code,
                redirect_uri,
                client_id,
                &client_secret,
                &verifier,
            )
            .await?;
        let id_token = token_json
            .get("id_token")
            .and_then(Value::as_str)
            .ok_or_else(|| AppError::validation("token response missing id_token"))?;
        let jwks = fetch_json(jwks_uri).await?;
        let claims = verify_external_jwt(
            id_token,
            &jwks,
            Some(issuer.trim_end_matches('/')),
            client_id,
            Some(&nonce),
        )?;
        let sub = claims
            .get("sub")
            .and_then(Value::as_str)
            .ok_or_else(invalid_token)?
            .to_string();
        let email = claims
            .get("email")
            .and_then(Value::as_str)
            .map(|value| self.validate_email(value))
            .transpose()?;
        let email_verified = claims
            .get("email_verified")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let name = claims
            .get("name")
            .and_then(Value::as_str)
            .map(str::to_string);

        let fed_key = format!("{connection_id}:{}", sha256_hex(&sub));
        let principal =
            if let Some(mapping) = self.store().get(KIND_FEDERATED_IDENTITY, &fed_key)? {
                let principal_id: PrincipalId = serde_json::from_value(
                    mapping
                        .data
                        .get("principal_id")
                        .cloned()
                        .ok_or_else(invalid_token)?,
                )
                .map_err(|_| invalid_token())?;
                self.principals()
                    .by_id(principal_id)?
                    .ok_or_else(invalid_token)?
            } else {
                let existing = match &email {
                    Some(email) => self.principals().by_email(email)?,
                    None => None,
                };
                let principal = match existing {
                    Some(principal) => principal,
                    None => {
                        let created = Principal {
                            id: PrincipalId::new(),
                            status: PrincipalStatus::Active,
                            email: email.clone(),
                            phone: None,
                            email_verified_at: if email_verified { Some(now) } else { None },
                            created_at: now,
                        };
                        self.principals().create(created)?
                    }
                };
                self.store().insert(
                    AuthRecord::new(
                        KIND_FEDERATED_IDENTITY,
                        fed_key.clone(),
                        json!({
                            "connection_id": connection_id,
                            "subject": sub,
                            "principal_id": principal.id,
                            "tenant_id": tenant,
                            "issuer": issuer,
                            "email": email,
                            "linked_at": now.unix_timestamp(),
                        }),
                        now,
                    )
                    .tenant(tenant)
                    .principal(principal.id),
                )?;
                principal
            };
        if principal.status != PrincipalStatus::Active {
            return Err(AppError::denied("principal is not active"));
        }
        if self
            .memberships()
            .active_for(principal.id, tenant)?
            .is_none()
        {
            self.memberships().grant(Membership {
                id: MembershipId::new(),
                principal_id: principal.id,
                tenant_id: tenant,
                status: MembershipStatus::Active,
                joined_at: now,
            })?;
        }
        if email.is_some() && email_verified && principal.email_verified_at.is_none() {
            let _ = self.principals().mark_email_verified(principal.id);
        }
        if let Some(name) = name {
            let key = principal.id.to_string();
            if self.store().get(KIND_PROFILE, &key)?.is_none() {
                let _ = self.store().insert(
                    AuthRecord::new(
                        KIND_PROFILE,
                        key,
                        json!({ "name": name, "is_profile_complete": true }),
                        now,
                    )
                    .tenant(tenant)
                    .principal(principal.id),
                );
            }
        }
        let fresh = self
            .principals()
            .by_id(principal.id)?
            .ok_or_else(invalid_token)?;
        let tokens = self.issue_login_tokens(&fresh, tenant, None, false, "oidc", meta)?;
        self.record_login_event(principal.id, tenant, meta, true);
        self.record_audit(
            AuthAuditEvent::new("auth.sso.oidc_login", true)
                .principal(principal.id)
                .tenant(tenant)
                .meta(json!({ "connection_id": connection_id })),
        );
        Ok(LoginOutcome {
            user: self.user_view(&fresh, Some(tenant)),
            tokens: Some(tokens),
            requires_mfa: false,
            mfa_ticket: None,
            mfa_methods: Vec::new(),
        })
    }

    async fn exchange_oidc_code(
        &self,
        token_endpoint: &str,
        code: &str,
        redirect_uri: &str,
        client_id: &str,
        client_secret: &str,
        code_verifier: &str,
    ) -> Result<Value, AppError> {
        let client = http_client()?;
        let response = client
            .post(token_endpoint)
            .form(&[
                ("grant_type", "authorization_code"),
                ("code", code),
                ("redirect_uri", redirect_uri),
                ("client_id", client_id),
                ("client_secret", client_secret),
                ("code_verifier", code_verifier),
            ])
            .send()
            .await
            .map_err(|_| AppError::external("oidc", "token endpoint request failed"))?;
        if !response.status().is_success() {
            return Err(AppError::external(
                "oidc",
                format!("token endpoint returned {}", response.status()),
            ));
        }
        let text = response
            .text()
            .await
            .map_err(|_| AppError::external("oidc", "token response read failed"))?;
        if text.len() > MAX_HTTP_BODY {
            return Err(AppError::external("oidc", "token response exceeds limit"));
        }
        serde_json::from_str(&text)
            .map_err(|_| AppError::external("oidc", "token response is not JSON"))
    }

    fn find_oidc_connection(
        &self,
        tenant: TenantId,
        connection_id: Option<&str>,
    ) -> Result<AuthRecord, AppError> {
        if let Some(id) = connection_id {
            let record = self
                .store()
                .get(KIND_SSO_CONNECTION, id)?
                .ok_or_else(|| AppError::not_found("sso connection"))?;
            if record.tenant_id != Some(tenant)
                || record.data.get("protocol").and_then(Value::as_str) != Some("oidc")
                || record.data.get("enabled").and_then(Value::as_bool) != Some(true)
            {
                return Err(AppError::not_found("sso connection"));
            }
            return Ok(record);
        }
        self.store()
            .list(KIND_SSO_CONNECTION, Some(tenant), None)?
            .into_iter()
            .find(|record| {
                record.data.get("protocol").and_then(Value::as_str) == Some("oidc")
                    && record.data.get("enabled").and_then(Value::as_bool) == Some(true)
            })
            .ok_or_else(|| AppError::not_found("sso connection"))
    }
}

fn http_client() -> Result<reqwest::Client, AppError> {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(StdDuration::from_secs(10))
        .build()
        .map_err(|_| AppError::external("oidc", "http client initialization failed"))
}

async fn fetch_json(url: &str) -> Result<Value, AppError> {
    validate_external_url(url)?;
    let response = http_client()?
        .get(url)
        .header("accept", "application/json")
        .send()
        .await
        .map_err(|_| AppError::external("oidc", "discovery request failed"))?;
    if !response.status().is_success() {
        return Err(AppError::external("oidc", "discovery endpoint failed"));
    }
    let text = response
        .text()
        .await
        .map_err(|_| AppError::external("oidc", "discovery body read failed"))?;
    if text.len() > MAX_HTTP_BODY {
        return Err(AppError::external("oidc", "discovery body exceeds limit"));
    }
    serde_json::from_str(&text)
        .map_err(|_| AppError::external("oidc", "discovery body is not JSON"))
}

/// Verify an external OIDC ID token against a JWKS snapshot. Supports RS256/384/512,
/// ES256 and EdDSA; rejects `none`, `crit`, unsupported algorithms, wrong
/// issuer/audience/nonce and expired/overlong tokens.
pub fn verify_external_jwt(
    token: &str,
    jwks: &Value,
    expected_issuer: Option<&str>,
    expected_audience: &str,
    expected_nonce: Option<&str>,
) -> Result<Value, AppError> {
    if token.is_empty() || token.len() > 16 * 1024 {
        return Err(invalid_token());
    }
    let mut parts = token.split('.');
    let header_b64 = parts.next().ok_or_else(invalid_token)?;
    let payload_b64 = parts.next().ok_or_else(invalid_token)?;
    let sig_b64 = parts.next().ok_or_else(invalid_token)?;
    if parts.next().is_some()
        || header_b64.is_empty()
        || payload_b64.is_empty()
        || sig_b64.is_empty()
    {
        return Err(invalid_token());
    }
    let header: Value =
        serde_json::from_slice(&b64url_decode(header_b64)?).map_err(|_| invalid_token())?;
    if header.get("crit").is_some()
        || header.get("b64").and_then(Value::as_bool) == Some(false)
        || header
            .get("typ")
            .and_then(Value::as_str)
            .is_some_and(|typ| !typ.eq_ignore_ascii_case("JWT"))
    {
        return Err(invalid_token());
    }
    let alg = header
        .get("alg")
        .and_then(Value::as_str)
        .ok_or_else(invalid_token)?;
    if !matches!(alg, "RS256" | "RS384" | "RS512" | "ES256" | "EdDSA") {
        return Err(invalid_token());
    }
    let kid = header.get("kid").and_then(Value::as_str);
    let keys = jwks
        .get("keys")
        .and_then(Value::as_array)
        .ok_or_else(invalid_token)?;
    let jwk = keys
        .iter()
        .find(|key| {
            kid.map(|kid| key.get("kid").and_then(Value::as_str) == Some(kid))
                .unwrap_or(keys.len() == 1)
                && key
                    .get("alg")
                    .and_then(Value::as_str)
                    .is_none_or(|key_alg| key_alg == alg)
                && key
                    .get("use")
                    .and_then(Value::as_str)
                    .is_none_or(|use_| use_ == "sig")
        })
        .ok_or_else(invalid_token)?;
    let signing_input = format!("{header_b64}.{payload_b64}");
    let signature = b64url_decode(sig_b64)?;
    let kty = jwk
        .get("kty")
        .and_then(Value::as_str)
        .ok_or_else(invalid_token)?;
    match (alg, kty) {
        ("RS256" | "RS384" | "RS512", "RSA") => {
            let n = b64url_decode(
                jwk.get("n")
                    .and_then(Value::as_str)
                    .ok_or_else(invalid_token)?,
            )?;
            let e = b64url_decode(
                jwk.get("e")
                    .and_then(Value::as_str)
                    .ok_or_else(invalid_token)?,
            )?;
            if n.len() < 256 || n.len() > 512 || e.is_empty() || e.len() > 8 {
                return Err(invalid_token());
            }
            let components = ring::signature::RsaPublicKeyComponents { n: &n, e: &e };
            let params = match alg {
                "RS256" => &RSA_PKCS1_2048_8192_SHA256,
                "RS384" => &RSA_PKCS1_2048_8192_SHA384,
                _ => &RSA_PKCS1_2048_8192_SHA512,
            };
            components
                .verify(params, signing_input.as_bytes(), &signature)
                .map_err(|_| invalid_token())?;
        }
        ("ES256", "EC") => {
            if jwk.get("crv").and_then(Value::as_str) != Some("P-256") {
                return Err(invalid_token());
            }
            let x = b64url_decode(
                jwk.get("x")
                    .and_then(Value::as_str)
                    .ok_or_else(invalid_token)?,
            )?;
            let y = b64url_decode(
                jwk.get("y")
                    .and_then(Value::as_str)
                    .ok_or_else(invalid_token)?,
            )?;
            if x.len() != 32 || y.len() != 32 || signature.len() != 64 {
                return Err(invalid_token());
            }
            let mut point = Vec::with_capacity(65);
            point.push(0x04);
            point.extend_from_slice(&x);
            point.extend_from_slice(&y);
            UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, point.as_slice())
                .verify(signing_input.as_bytes(), &signature)
                .map_err(|_| invalid_token())?;
        }
        ("EdDSA", "OKP") => {
            if jwk.get("crv").and_then(Value::as_str) != Some("Ed25519") {
                return Err(invalid_token());
            }
            let x = b64url_decode(
                jwk.get("x")
                    .and_then(Value::as_str)
                    .ok_or_else(invalid_token)?,
            )?;
            if x.len() != 32 {
                return Err(invalid_token());
            }
            UnparsedPublicKey::new(&ring::signature::ED25519, x.as_slice())
                .verify(signing_input.as_bytes(), &signature)
                .map_err(|_| invalid_token())?;
        }
        _ => return Err(invalid_token()),
    }
    let claims: Value =
        serde_json::from_slice(&b64url_decode(payload_b64)?).map_err(|_| invalid_token())?;
    let now = OffsetDateTime::now_utc().unix_timestamp();
    let exp = claims
        .get("exp")
        .and_then(Value::as_i64)
        .ok_or_else(invalid_token)?;
    if exp <= now - 60 {
        return Err(invalid_token());
    }
    if let Some(iat) = claims.get("iat").and_then(Value::as_i64) {
        if iat > now + 60 || exp <= iat {
            return Err(invalid_token());
        }
    }
    if let Some(nbf) = claims.get("nbf").and_then(Value::as_i64) {
        if nbf > now + 60 {
            return Err(invalid_token());
        }
    }
    let iss = claims
        .get("iss")
        .and_then(Value::as_str)
        .ok_or_else(invalid_token)?;
    if let Some(expected) = expected_issuer {
        if iss.trim_end_matches('/') != expected.trim_end_matches('/') {
            return Err(invalid_token());
        }
    }
    let aud_ok = match claims.get("aud") {
        Some(Value::String(value)) => value == expected_audience,
        Some(Value::Array(values)) => values
            .iter()
            .any(|value| value.as_str() == Some(expected_audience)),
        _ => false,
    };
    if !aud_ok {
        return Err(invalid_token());
    }
    if let Some(expected_nonce) = expected_nonce {
        let nonce = claims
            .get("nonce")
            .and_then(Value::as_str)
            .ok_or_else(invalid_token)?;
        if !constant_time_eq(nonce.as_bytes(), expected_nonce.as_bytes()) {
            return Err(invalid_token());
        }
    }
    if claims
        .get("sub")
        .and_then(Value::as_str)
        .is_none_or(|sub| sub.is_empty() || sub.len() > 255)
    {
        return Err(invalid_token());
    }
    Ok(claims)
}

fn validate_redirect_uri(uri: &str) -> Result<(), AppError> {
    if uri.len() > 2048 || uri.chars().any(char::is_control) || uri.contains('#') {
        return Err(AppError::validation("redirect_uri is invalid"));
    }
    let parsed = reqwest::Url::parse(uri)
        .map_err(|_| AppError::validation("redirect_uri is not a valid URL"))?;
    if !parsed.username().is_empty() || parsed.password().is_some() || parsed.host_str().is_none() {
        return Err(AppError::validation(
            "redirect_uri must be an absolute URL without credentials",
        ));
    }
    let host = parsed.host_str().unwrap_or("");
    match parsed.scheme() {
        "https" => Ok(()),
        "http" if matches!(host, "localhost" | "127.0.0.1" | "::1") => Ok(()),
        _ => Err(AppError::validation(
            "redirect_uri must use https (http is allowed only for localhost)",
        )),
    }
}

pub(crate) fn validate_external_url(url: &str) -> Result<(), AppError> {
    if url.len() > 2048 || url.chars().any(char::is_control) || url.contains('#') {
        return Err(AppError::validation("external URL is invalid"));
    }
    let parsed =
        reqwest::Url::parse(url).map_err(|_| AppError::validation("external URL is not valid"))?;
    if !parsed.username().is_empty() || parsed.password().is_some() || parsed.host_str().is_none() {
        return Err(AppError::validation(
            "external URL must not contain credentials",
        ));
    }
    let host = parsed.host_str().unwrap_or("");
    match parsed.scheme() {
        "https" => Ok(()),
        "http" if matches!(host, "localhost" | "127.0.0.1" | "::1") => Ok(()),
        _ => Err(AppError::validation(
            "external URL must use https (http only for localhost)",
        )),
    }
}

fn validate_scope_token(scope: &str) -> Result<(), AppError> {
    if scope.is_empty()
        || scope.len() > 64
        || !scope
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b':' | b'/'))
    {
        return Err(AppError::validation("scope token is invalid"));
    }
    Ok(())
}

pub(crate) fn url_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

pub(crate) fn append_query(base: &str, key: &str, value: &str) -> String {
    format!(
        "{}{}{}={}",
        base,
        if base.contains('?') { '&' } else { '?' },
        url_encode(key),
        url_encode(value)
    )
}

pub(crate) fn append_fragment(base: &str, key: &str, value: &str) -> String {
    format!(
        "{}{}{}={}",
        base,
        if base.contains('#') { '&' } else { '#' },
        url_encode(key),
        url_encode(value)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redirect_uri_policy() {
        assert!(validate_redirect_uri("https://app.example.com/cb").is_ok());
        assert!(validate_redirect_uri("http://localhost:3000/cb").is_ok());
        assert!(validate_redirect_uri("http://evil.example.com/cb").is_err());
        assert!(validate_redirect_uri("https://user:pass@app.example.com/cb").is_err());
        assert!(validate_redirect_uri("https://app.example.com/cb#frag").is_err());
        assert!(validate_redirect_uri("javascript:alert(1)").is_err());
    }

    #[test]
    fn query_helper_preserves_existing_query() {
        assert_eq!(
            append_query("https://app.example.com/cb", "code", "a b"),
            "https://app.example.com/cb?code=a%20b"
        );
        assert_eq!(
            append_query("https://app.example.com/cb?x=1", "state", "s"),
            "https://app.example.com/cb?x=1&state=s"
        );
    }
}
