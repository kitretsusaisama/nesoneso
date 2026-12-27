//! Stateful authentication flow engine used by `/auth/flow/*`.
//!
//! Flows persist a small state machine in `AuthStore` (15-minute TTL) and
//! delegate every credential decision to the same native service methods the
//! direct endpoints use — no parallel authentication logic.

use eghil_foundation::{AppError, TenantId};
use serde_json::{json, Value};
use time::Duration;
use uuid::Uuid;

use crate::error::invalid_token;
use crate::service::{AuthService, RequestMeta, KIND_AUTH_FLOW, KIND_PROFILE};
use crate::store::AuthRecord;

impl AuthService {
    pub fn auth_flow_start(
        &self,
        tenant: TenantId,
        flow_type: &str,
        client_id: Option<&str>,
        redirect_uri: Option<&str>,
    ) -> Result<Value, AppError> {
        if !matches!(flow_type, "login" | "register" | "recovery") {
            return Err(AppError::validation(
                "flow_type must be login, register, or recovery",
            ));
        }
        let flow_id = Uuid::now_v7().to_string();
        let now = self.now();
        let record = AuthRecord::new(
            KIND_AUTH_FLOW,
            flow_id.clone(),
            json!({
                "flow_id": flow_id,
                "tenant_id": tenant,
                "flow_type": flow_type,
                "client_id": client_id,
                "redirect_uri": redirect_uri,
                "state": "identify",
                "next_step": "submit_identifier",
                "data": {},
                "error": Value::Null,
                "result": Value::Null,
                "created_at": now.unix_timestamp(),
                "updated_at": now.unix_timestamp(),
            }),
            now,
        )
        .tenant(tenant)
        .expires(now + Duration::minutes(15));
        self.store().insert(record)?;
        Ok(flow_response(
            &flow_id,
            "identify",
            Some("submit_identifier"),
            None,
            None,
            None,
            None,
        ))
    }

    pub fn auth_flow_get(&self, flow_id: &str) -> Result<Value, AppError> {
        let record = self
            .store()
            .get(KIND_AUTH_FLOW, flow_id)?
            .filter(|record| !record.expired(self.now()))
            .ok_or_else(|| AppError::not_found("auth flow"))?;
        Ok(record_to_response(&record.data))
    }

    pub fn auth_flow_resume(
        &self,
        flow_id: &str,
        action: &str,
        payload: &Value,
        meta: &RequestMeta,
    ) -> Result<Value, AppError> {
        let record = self
            .store()
            .get(KIND_AUTH_FLOW, flow_id)?
            .filter(|record| !record.expired(self.now()))
            .ok_or_else(|| AppError::not_found("auth flow"))?;
        let tenant: TenantId = serde_json::from_value(
            record
                .data
                .get("tenant_id")
                .cloned()
                .ok_or_else(invalid_token)?,
        )
        .map_err(|_| invalid_token())?;
        let flow_type = record
            .data
            .get("flow_type")
            .and_then(Value::as_str)
            .unwrap_or("login")
            .to_string();
        let mut data = record
            .data
            .get("data")
            .cloned()
            .unwrap_or_else(|| json!({}));
        if matches!(
            action,
            "submit_password"
                | "authenticate"
                | "verify_mfa"
                | "submit_otp"
                | "submit_webauthn"
                | "set_password"
        ) {
            let attempts = data.get("attempts").and_then(Value::as_u64).unwrap_or(0);
            if attempts >= 10 {
                return Err(AppError::denied(
                    "too many authentication attempts in this flow; start a new flow",
                ));
            }
            data["attempts"] = json!(attempts + 1);
        }
        let mut result = Value::Null;
        let mut error = Value::Null;
        let mut state = "in_progress".to_string();
        let mut next_step: Option<String> = None;
        let mut available_factors: Option<Vec<String>> = None;
        let mut ui_hints: Option<Value> = None;

        match action {
            "submit_identifier" | "identify" => {
                let identifier = payload
                    .get("identifier")
                    .or_else(|| payload.get("email"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .ok_or_else(|| AppError::validation("identifier is required"))?;
                let (_, normalized) = self.detect_identifier(identifier)?;
                data["identifier"] = json!(normalized);
                state = "authenticate".into();
                next_step = Some(if flow_type == "recovery" {
                    "submit_recovery".into()
                } else {
                    "submit_password".into()
                });
            }
            "submit_password" | "authenticate" => {
                let identifier = data
                    .get("identifier")
                    .and_then(Value::as_str)
                    .or_else(|| payload.get("identifier").and_then(Value::as_str))
                    .ok_or_else(|| AppError::validation("identifier is required"))?;
                let password = payload
                    .get("password")
                    .and_then(Value::as_str)
                    .ok_or_else(|| AppError::validation("password is required"))?;
                match self.login(
                    identifier,
                    password,
                    Some(&tenant.to_string()),
                    None,
                    false,
                    meta,
                ) {
                    Ok(outcome) => {
                        if outcome.requires_mfa {
                            state = "mfa".into();
                            next_step = Some("verify_mfa".into());
                            data["mfa_ticket"] = json!(outcome.mfa_ticket);
                            available_factors = Some(outcome.mfa_methods.clone());
                            data["available_factors"] = json!(outcome.mfa_methods);
                        } else if let Some(tokens) = outcome.tokens {
                            state = "success".into();
                            result = json!({
                                "access_token": tokens.access_token,
                                "refresh_token": tokens.refresh_token,
                                "token_type": tokens.token_type,
                                "expires_in": tokens.expires_in,
                                "scope": tokens.scope,
                                "user": outcome.user,
                            });
                        }
                    }
                    Err(err) => {
                        state = "authenticate".into();
                        next_step = Some("submit_password".into());
                        error = json!(err.public_message);
                    }
                }
            }
            "verify_mfa" => {
                let ticket = payload
                    .get("ticket")
                    .and_then(Value::as_str)
                    .or_else(|| data.get("mfa_ticket").and_then(Value::as_str))
                    .ok_or_else(|| AppError::validation("ticket is required"))?;
                let code = payload
                    .get("code")
                    .and_then(Value::as_str)
                    .ok_or_else(|| AppError::validation("code is required"))?;
                let method = payload
                    .get("method")
                    .and_then(Value::as_str)
                    .unwrap_or("totp");
                let completion = match method {
                    "totp" => self.complete_mfa_totp(ticket, code, meta),
                    "recovery" | "backup_code" => self.complete_mfa_recovery(ticket, code, meta),
                    "otp" | "email" => self.complete_mfa_otp(ticket, code, meta),
                    _ => Err(AppError::validation("unsupported MFA method")),
                };
                match completion {
                    Ok(outcome) => {
                        state = "success".into();
                        if let Some(tokens) = outcome.tokens {
                            result = json!({
                                "access_token": tokens.access_token,
                                "refresh_token": tokens.refresh_token,
                                "token_type": tokens.token_type,
                                "expires_in": tokens.expires_in,
                                "scope": tokens.scope,
                                "user": outcome.user,
                            });
                        }
                    }
                    Err(err) => {
                        state = "mfa".into();
                        next_step = Some("verify_mfa".into());
                        error = json!(err.public_message);
                    }
                }
            }
            "start_webauthn" => {
                let identifier = data
                    .get("identifier")
                    .and_then(Value::as_str)
                    .or_else(|| payload.get("identifier").and_then(Value::as_str));
                let options = self.passkey_login_begin(identifier, Some(&tenant.to_string()))?;
                data["webauthn"] = serde_json::to_value(&options).unwrap_or(Value::Null);
                data["identifier_type"] = json!("webauthn");
                state = "webauthn".into();
                next_step = Some("submit_webauthn".into());
                ui_hints = Some(json!({ "webauthn": options }));
            }
            "submit_webauthn" => {
                let options = data
                    .get("webauthn")
                    .cloned()
                    .ok_or_else(|| AppError::validation("webauthn was not started"))?;
                let challenge = options
                    .get("challenge")
                    .and_then(Value::as_str)
                    .ok_or_else(|| AppError::validation("webauthn challenge missing"))?
                    .to_string();
                let text = |key: &str| payload.get(key).and_then(Value::as_str).map(str::to_string);
                let credential_id = text("credential_id")
                    .or_else(|| text("id"))
                    .ok_or_else(|| AppError::validation("credential_id is required"))?;
                let authenticator_data = text("authenticator_data")
                    .ok_or_else(|| AppError::validation("authenticator_data is required"))?;
                let client_data_json = text("client_data_json")
                    .ok_or_else(|| AppError::validation("client_data_json is required"))?;
                let signature = text("signature")
                    .ok_or_else(|| AppError::validation("signature is required"))?;
                match self.passkey_login_finish(
                    Some(&tenant.to_string()),
                    &challenge,
                    &credential_id,
                    &authenticator_data,
                    &client_data_json,
                    &signature,
                    meta,
                ) {
                    Ok(outcome) => {
                        state = "success".into();
                        if let Some(tokens) = outcome.tokens {
                            result = json!({
                                "access_token": tokens.access_token,
                                "refresh_token": tokens.refresh_token,
                                "token_type": tokens.token_type,
                                "expires_in": tokens.expires_in,
                                "scope": tokens.scope,
                                "user": outcome.user,
                            });
                        }
                    }
                    Err(err) => {
                        state = "webauthn".into();
                        next_step = Some("submit_webauthn".into());
                        error = json!(err.public_message);
                    }
                }
            }
            "verify_magic_link" => {
                let token = payload
                    .get("token")
                    .and_then(Value::as_str)
                    .ok_or_else(|| AppError::validation("token is required"))?;
                let outcome = self.consume_magic_link(token, meta)?;
                data["verified_principal_id"] = json!(outcome.user_id);
                state = "success".into();
                if let Some(tokens) = outcome.tokens {
                    result = json!({
                        "access_token": tokens.access_token,
                        "refresh_token": tokens.refresh_token,
                        "token_type": tokens.token_type,
                        "expires_in": tokens.expires_in,
                        "user_id": outcome.user_id,
                    });
                }
            }
            "submit_otp" | "verify_otp" => {
                let session_id = payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .and_then(|value| Uuid::parse_str(value).ok())
                    .ok_or_else(|| AppError::validation("session_id is required"))?;
                let otp = payload
                    .get("otp")
                    .or_else(|| payload.get("code"))
                    .and_then(Value::as_str)
                    .ok_or_else(|| AppError::validation("otp is required"))?;
                let outcome = self.verify_otp(session_id, otp, meta, true)?;
                if let Some(user_id) = outcome.user_id {
                    data["verified_principal_id"] = json!(user_id);
                }
                state = "success".into();
                if let Some(tokens) = outcome.tokens {
                    result = json!({
                        "access_token": tokens.access_token,
                        "refresh_token": tokens.refresh_token,
                        "token_type": tokens.token_type,
                        "expires_in": tokens.expires_in,
                        "user_id": outcome.user_id,
                    });
                } else if !outcome.verified {
                    state = "authenticate".into();
                    error = json!("invalid OTP");
                }
            }
            "submit_registration" => {
                let email = payload.get("email").and_then(Value::as_str);
                let phone = payload.get("phone").and_then(Value::as_str);
                let password = payload.get("password").and_then(Value::as_str);
                let profile = payload.get("profile").cloned().unwrap_or_else(|| json!({}));
                let outcome =
                    self.register(email, phone, password, Some(&tenant.to_string()), profile)?;
                state = "success".into();
                result = json!({ "user": outcome.user, "verification_required": true });
            }
            "submit_recovery" => {
                let identifier = data
                    .get("identifier")
                    .and_then(Value::as_str)
                    .or_else(|| payload.get("identifier").and_then(Value::as_str))
                    .ok_or_else(|| AppError::validation("identifier is required"))?;
                let outcome = self.request_password_reset(identifier)?;
                state = "authenticate".into();
                next_step = Some("submit_recovery".into());
                let mut hint = json!({ "sent": outcome.sent });
                if let Some(token) = outcome.token {
                    hint["token"] = json!(token);
                }
                ui_hints = Some(hint);
            }
            "set_password" => {
                // Allowed only after a verified passwordless step (OTP / magic
                // link) in this flow, so a flow id alone cannot set passwords.
                let principal_id: eghil_foundation::PrincipalId = data
                    .get("verified_principal_id")
                    .cloned()
                    .and_then(|value| serde_json::from_value(value).ok())
                    .ok_or_else(|| {
                        AppError::denied("verify a passwordless factor before setting a password")
                    })?;
                let new_password = payload
                    .get("password")
                    .or_else(|| payload.get("new_password"))
                    .and_then(Value::as_str)
                    .ok_or_else(|| AppError::validation("password is required"))?;
                let principal = self
                    .principals()
                    .by_id(principal_id)?
                    .ok_or_else(|| AppError::not_found("principal"))?;
                let personal = self.password_personal_info(Some(&principal));
                self.validate_password_with_policy(new_password, Some(tenant), &personal)?;
                let policy = self.password_policy(Some(tenant));
                let existing = self.credentials().password_for(principal_id)?;
                if let Some(existing) = &existing {
                    let current = payload
                        .get("current_password")
                        .and_then(Value::as_str)
                        .ok_or_else(|| {
                            AppError::validation(
                                "current_password is required to replace an existing password",
                            )
                        })?;
                    if !eghil_identity::verify_credential(
                        existing,
                        &eghil_identity::CredentialValue::new(current),
                    )
                    .unwrap_or(false)
                    {
                        return Err(crate::error::invalid_credentials());
                    }
                }
                self.check_password_history(principal_id, &policy, new_password)?;
                let old_hash = existing
                    .as_ref()
                    .map(|credential| credential.secret_hash.expose().to_string());
                let hash = self.hash_password_value(new_password)?;
                if existing.is_some() {
                    self.credentials().replace_password_hash(
                        principal_id,
                        eghil_identity::CredentialValue::new(hash),
                    )?;
                } else {
                    self.credentials().create(eghil_identity::Credential {
                        id: Uuid::now_v7(),
                        principal_id,
                        kind: eghil_identity::CredentialKind::PasswordArgon2,
                        secret_hash: eghil_identity::CredentialValue::new(hash),
                        created_at: self.now(),
                        expires_at: None,
                    })?;
                }
                self.record_password_history(principal_id, old_hash.as_deref(), Some(tenant))?;
                let profile_key = principal_id.to_string();
                let now = self.now();
                let profile = self
                    .store()
                    .get(KIND_PROFILE, &profile_key)?
                    .map(|record| record.data)
                    .unwrap_or_else(|| json!({}));
                let mut profile = if profile.is_object() {
                    profile
                } else {
                    json!({})
                };
                profile["is_profile_complete"] = json!(true);
                if self.store().get(KIND_PROFILE, &profile_key)?.is_some() {
                    self.store()
                        .update_with(KIND_PROFILE, &profile_key, &mut |row| {
                            row.data = profile.clone();
                            Ok(())
                        })?;
                } else {
                    self.store().insert(
                        crate::store::AuthRecord::new(
                            KIND_PROFILE,
                            profile_key,
                            profile.clone(),
                            now,
                        )
                        .tenant(tenant)
                        .principal(principal_id),
                    )?;
                }
                self.record_audit(
                    crate::audit::AuthAuditEvent::new("auth.password.set", true)
                        .principal(principal_id)
                        .tenant(tenant),
                );
                state = "success".into();
                result = json!({
                    "password_set": true,
                    "user": self.get_user_or_view(principal_id, Some(tenant))?,
                });
            }
            other => {
                return Err(AppError::validation(format!(
                    "unsupported flow action {other}"
                )));
            }
        }

        let now = self.now();
        let new_data = json!({
            "flow_id": record.data.get("flow_id").cloned().unwrap_or(json!(flow_id)),
            "tenant_id": record.data.get("tenant_id").cloned().unwrap_or(Value::Null),
            "flow_type": flow_type,
            "client_id": record.data.get("client_id").cloned().unwrap_or(Value::Null),
            "redirect_uri": record.data.get("redirect_uri").cloned().unwrap_or(Value::Null),
            "state": state,
            "next_step": next_step,
            "data": data,
            "error": error,
            "result": result,
            "created_at": record.data.get("created_at").cloned().unwrap_or(json!(now.unix_timestamp())),
            "updated_at": now.unix_timestamp(),
        });
        self.store()
            .update_with(KIND_AUTH_FLOW, flow_id, &mut |row| {
                row.data = new_data.clone();
                row.expires_at = Some(now + Duration::minutes(15));
                Ok(())
            })?;
        Ok(flow_response_with_result(
            &new_data,
            available_factors,
            ui_hints,
        ))
    }
}

fn flow_response(
    flow_id: &str,
    state: &str,
    next_step: Option<&str>,
    available_factors: Option<Vec<String>>,
    access_token: Option<Value>,
    refresh_token: Option<Value>,
    error: Option<&str>,
) -> Value {
    json!({
        "flow_id": flow_id,
        "state": state,
        "next_step": next_step,
        "available_factors": available_factors,
        "error": error,
        "access_token": access_token,
        "refresh_token": refresh_token,
        "ui_hints": Value::Null,
    })
}

fn record_to_response(data: &Value) -> Value {
    flow_response_with_result(data, None, None)
}

fn flow_response_with_result(
    data: &Value,
    available_factors: Option<Vec<String>>,
    ui_hints: Option<Value>,
) -> Value {
    let result = data.get("result").cloned().unwrap_or(Value::Null);
    let error = data.get("error").cloned().filter(|value| !value.is_null());
    let factors = available_factors.or_else(|| {
        data.get("data")
            .and_then(|d| d.get("available_factors"))
            .and_then(|v| serde_json::from_value::<Vec<String>>(v.clone()).ok())
    });
    json!({
        "flow_id": data.get("flow_id").cloned().unwrap_or(Value::Null),
        "state": data.get("state").cloned().unwrap_or(json!("identify")),
        "next_step": data.get("next_step").cloned().unwrap_or(Value::Null),
        "available_factors": factors,
        "error": error,
        "access_token": result.get("access_token").cloned().unwrap_or(Value::Null),
        "refresh_token": result.get("refresh_token").cloned().unwrap_or(Value::Null),
        "result": result,
        "ui_hints": ui_hints.unwrap_or(Value::Null),
        "data": data.get("data").cloned().unwrap_or(Value::Null),
    })
}
