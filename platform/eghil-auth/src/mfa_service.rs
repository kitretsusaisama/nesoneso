//! TOTP, recovery-code and passkey flows layered on `AuthService`.

use eghil_foundation::{AppError, PrincipalId, TenantId};
use eghil_identity::PrincipalStatus;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use time::{Duration, OffsetDateTime};

use crate::error::{invalid_credentials, invalid_token};
use crate::mfa::{
    b64url, b64url_decode, constant_time_eq, consume_recovery_code, deserialize_sealed,
    generate_recovery_codes, generate_totp_secret, open_secret, seal_secret, serialize_sealed,
    sha256_hex, totp_code, verify_assertion, verify_registration, verify_totp,
};
use crate::service::{
    AuthService, LoginOutcome, RequestMeta, KIND_CHALLENGE, KIND_MFA_TOTP, KIND_PASSKEY,
};
use crate::store::AuthRecord;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TotpSetup {
    pub secret: String,
    pub otpauth_uri: String,
    pub issuer: String,
    pub account: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TotpConfirm {
    pub confirmed: bool,
    pub recovery_codes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PasskeyView {
    pub id: String,
    pub name: String,
    pub sign_count: u32,
    pub transports: Vec<String>,
    #[serde(with = "time::serde::iso8601")]
    pub created_at: OffsetDateTime,
    #[serde(default, with = "time::serde::iso8601::option")]
    pub last_used_at: Option<OffsetDateTime>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PasskeyRegistrationOptions {
    pub challenge: String,
    pub rp: PasskeyRp,
    pub user: PasskeyUser,
    pub pub_key_cred_params: Vec<PasskeyCredParam>,
    pub timeout: u64,
    pub attestation: String,
    pub exclude_credentials: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PasskeyRp {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PasskeyUser {
    pub id: String,
    pub name: String,
    pub display_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PasskeyCredParam {
    #[serde(rename = "type")]
    pub typ: String,
    pub alg: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PasskeyLoginOptions {
    pub challenge: String,
    pub rp_id: String,
    pub timeout: u64,
    pub allow_credentials: Vec<PasskeyDescriptor>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PasskeyDescriptor {
    #[serde(rename = "type")]
    pub typ: String,
    pub id: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transports: Vec<String>,
}

fn parse_int_or_rfc3339(value: Option<&Value>) -> Option<OffsetDateTime> {
    let value = value?;
    if let Some(secs) = value.as_i64() {
        return OffsetDateTime::from_unix_timestamp(secs).ok();
    }
    value
        .as_str()
        .and_then(|s| OffsetDateTime::parse(s, &time::format_description::well_known::Rfc3339).ok())
}

impl AuthService {
    // ------------------------------------------------------------- TOTP

    pub fn totp_setup(
        &self,
        principal_id: PrincipalId,
        tenant: TenantId,
    ) -> Result<TotpSetup, AppError> {
        let principal = self
            .principals()
            .by_id(principal_id)?
            .ok_or_else(|| AppError::not_found("principal"))?;
        let secret = generate_totp_secret();
        let envelope = seal_secret(&self.config().sealing_key, &secret)?;
        let now = self.now();
        let key = principal_id.to_string();
        let data = json!({
            "secret": serialize_sealed(&envelope),
            "confirmed": false,
            "recovery_hashes": [],
            "last_step": -1,
        });
        if self.store().get(KIND_MFA_TOTP, &key)?.is_some() {
            self.store().update_with(KIND_MFA_TOTP, &key, &mut |row| {
                row.data = data.clone();
                Ok(())
            })?;
        } else {
            self.store().insert(
                AuthRecord::new(KIND_MFA_TOTP, key, data, now)
                    .tenant(tenant)
                    .principal(principal_id),
            )?;
        }
        let account = principal
            .email
            .clone()
            .or(principal.phone.clone())
            .unwrap_or_else(|| principal_id.to_string());
        let issuer = self.config().rp_name.clone();
        let uri = format!(
            "otpauth://totp/{}:{}?secret={}&issuer={}&algorithm=SHA1&digits=6&period=30",
            url_encode(&issuer),
            url_encode(&account),
            secret,
            url_encode(&issuer)
        );
        self.record_audit(
            crate::audit::AuthAuditEvent::new("auth.mfa.totp_setup", true)
                .principal(principal_id)
                .tenant(tenant),
        );
        Ok(TotpSetup {
            secret,
            otpauth_uri: uri,
            issuer,
            account,
        })
    }

    pub fn totp_confirm(
        &self,
        principal_id: PrincipalId,
        code: &str,
    ) -> Result<TotpConfirm, AppError> {
        let key = principal_id.to_string();
        let record = self
            .store()
            .get(KIND_MFA_TOTP, &key)?
            .ok_or_else(invalid_token)?;
        let envelope = deserialize_sealed(record.data.get("secret").ok_or_else(invalid_token)?)?;
        let secret = open_secret(&self.config().sealing_key, &envelope)?;
        if !verify_totp(&secret, code, 1)? {
            return Err(invalid_credentials());
        }
        let (codes, hashes) = generate_recovery_codes(10);
        // Confirmation proves possession of the factor; it must not spend the
        // current TOTP counter, otherwise a login inside the same 30s window
        // would be rejected as a replay.
        self.store().update_with(KIND_MFA_TOTP, &key, &mut |row| {
            row.data["confirmed"] = json!(true);
            row.data["recovery_hashes"] = json!(hashes);
            Ok(())
        })?;
        self.record_audit(
            crate::audit::AuthAuditEvent::new("auth.mfa.totp_confirmed", true)
                .principal(principal_id),
        );
        Ok(TotpConfirm {
            confirmed: true,
            recovery_codes: codes,
        })
    }

    pub fn totp_disable(&self, principal_id: PrincipalId, code: &str) -> Result<(), AppError> {
        let key = principal_id.to_string();
        let record = self
            .store()
            .get(KIND_MFA_TOTP, &key)?
            .ok_or_else(invalid_token)?;
        if record.data.get("confirmed").and_then(Value::as_bool) != Some(true) {
            return Err(invalid_token());
        }
        let envelope = deserialize_sealed(record.data.get("secret").ok_or_else(invalid_token)?)?;
        let secret = open_secret(&self.config().sealing_key, &envelope)?;
        if !verify_totp(&secret, code, 1)? {
            return Err(invalid_credentials());
        }
        self.store().delete(KIND_MFA_TOTP, &key)?;
        self.record_audit(
            crate::audit::AuthAuditEvent::new("auth.mfa.totp_disabled", true)
                .principal(principal_id),
        );
        Ok(())
    }

    pub fn totp_status(&self, principal_id: PrincipalId) -> Result<bool, AppError> {
        Ok(self
            .store()
            .get(KIND_MFA_TOTP, &principal_id.to_string())?
            .is_some_and(|record| {
                record.data.get("confirmed").and_then(Value::as_bool) == Some(true)
            }))
    }

    pub fn totp_current_code_for_test(
        &self,
        principal_id: PrincipalId,
    ) -> Result<String, AppError> {
        let record = self
            .store()
            .get(KIND_MFA_TOTP, &principal_id.to_string())?
            .ok_or_else(invalid_token)?;
        let envelope = deserialize_sealed(record.data.get("secret").ok_or_else(invalid_token)?)?;
        let secret = open_secret(&self.config().sealing_key, &envelope)?;
        totp_code(&secret, self.now().unix_timestamp(), 6)
    }

    // ---------------------------------------------------- MFA ticket completion

    pub fn complete_mfa_totp(
        &self,
        ticket: &str,
        code: &str,
        meta: &RequestMeta,
    ) -> Result<LoginOutcome, AppError> {
        self.verify_mfa_ticket_totp(ticket, code)?;
        self.complete_mfa_ticket(ticket, meta)
    }

    pub fn complete_mfa_recovery(
        &self,
        ticket: &str,
        code: &str,
        meta: &RequestMeta,
    ) -> Result<LoginOutcome, AppError> {
        let record = self.mfa_ticket_record(ticket)?;
        let principal_id: PrincipalId = serde_json::from_value(
            record
                .data
                .get("principal_id")
                .cloned()
                .ok_or_else(invalid_token)?,
        )
        .map_err(|_| invalid_token())?;
        let key = principal_id.to_string();
        let mut consumed = false;
        self.store()
            .update_with(KIND_MFA_TOTP, &key, &mut |row| {
                let hashes = row
                    .data
                    .get("recovery_hashes")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let mut list: Vec<String> = hashes
                    .into_iter()
                    .filter_map(|value| value.as_str().map(str::to_string))
                    .collect();
                if consume_recovery_code(&mut list, code) {
                    row.data["recovery_hashes"] = json!(list);
                    consumed = true;
                    Ok(())
                } else {
                    Err(invalid_credentials())
                }
            })
            .map_err(|error| {
                if matches!(error.code.as_str(), "KSN_NOT_FOUND") {
                    invalid_token()
                } else {
                    error
                }
            })?;
        if !consumed {
            return Err(invalid_credentials());
        }
        self.record_audit(
            crate::audit::AuthAuditEvent::new("auth.mfa.recovery_used", true)
                .principal(principal_id),
        );
        self.complete_mfa_ticket(ticket, meta)
    }

    pub fn complete_mfa_otp(
        &self,
        ticket: &str,
        code: &str,
        meta: &RequestMeta,
    ) -> Result<LoginOutcome, AppError> {
        let record = self.mfa_ticket_record(ticket)?;
        let expected = record
            .data
            .get("otp_hash")
            .and_then(Value::as_str)
            .ok_or_else(invalid_token)?;
        let candidate = sha256_hex(&format!("mfa-otp:{ticket}:{}", code.trim()));
        if !constant_time_eq(expected.as_bytes(), candidate.as_bytes()) {
            return Err(invalid_credentials());
        }
        self.complete_mfa_ticket(ticket, meta)
    }

    // ---------------------------------------------------------- passkeys

    pub fn passkey_register_begin(
        &self,
        principal_id: PrincipalId,
        tenant: TenantId,
    ) -> Result<PasskeyRegistrationOptions, AppError> {
        let principal = self
            .principals()
            .by_id(principal_id)?
            .ok_or_else(|| AppError::not_found("principal"))?;
        let challenge = b64url(&crate::mfa::random_bytes(32));
        let now = self.now();
        let record = AuthRecord::new(
            KIND_CHALLENGE,
            sha256_hex(&format!("webauthn_register:{challenge}")),
            json!({
                "purpose": "webauthn_register",
                "challenge": challenge,
                "principal_id": principal_id,
                "tenant_id": tenant,
            }),
            now,
        )
        .tenant(tenant)
        .principal(principal_id)
        .expires(now + Duration::seconds(self.config().challenge_ttl_secs));
        self.store().insert(record)?;
        let exclude = self
            .passkey_records(principal_id)?
            .into_iter()
            .map(|record| record.credential_id_b64)
            .collect();
        let username = principal
            .email
            .clone()
            .or(principal.phone.clone())
            .unwrap_or_else(|| principal_id.to_string());
        Ok(PasskeyRegistrationOptions {
            challenge,
            rp: PasskeyRp {
                id: self.config().rp_id.clone(),
                name: self.config().rp_name.clone(),
            },
            user: PasskeyUser {
                id: b64url(principal_id.as_uuid().as_bytes()),
                name: username.clone(),
                display_name: username,
            },
            pub_key_cred_params: vec![
                PasskeyCredParam {
                    typ: "public-key".into(),
                    alg: -7,
                },
                PasskeyCredParam {
                    typ: "public-key".into(),
                    alg: -8,
                },
                PasskeyCredParam {
                    typ: "public-key".into(),
                    alg: -257,
                },
            ],
            timeout: (self.config().challenge_ttl_secs * 1000) as u64,
            attestation: "none".into(),
            exclude_credentials: exclude,
        })
    }

    pub fn passkey_register_finish(
        &self,
        principal_id: PrincipalId,
        tenant: TenantId,
        challenge: &str,
        credential_id_b64: &str,
        client_data_json_b64: &str,
        attestation_object_b64: &str,
        name: Option<&str>,
        transports: Vec<String>,
    ) -> Result<PasskeyView, AppError> {
        let challenge_key = sha256_hex(&format!("webauthn_register:{challenge}"));
        let now = self.now();
        let challenge_record = self
            .store()
            .update_with(KIND_CHALLENGE, &challenge_key, &mut |row| {
                if row.expired(now)
                    || row.data.get("purpose").and_then(Value::as_str) != Some("webauthn_register")
                    || row
                        .data
                        .get("challenge")
                        .and_then(Value::as_str)
                        .map(|v| !constant_time_eq(v.as_bytes(), challenge.as_bytes()))
                        .unwrap_or(true)
                    || row
                        .data
                        .get("principal_id")
                        .cloned()
                        .and_then(|v| serde_json::from_value::<PrincipalId>(v).ok())
                        != Some(principal_id)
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
        let _ = challenge_record;
        let registered = verify_registration(
            client_data_json_b64,
            attestation_object_b64,
            challenge,
            &self.config().rp_id,
            &self.config().rp_origin,
        )?;
        if b64url(&registered.credential_id) != credential_id_b64 {
            return Err(AppError::validation(
                "credential id in response does not match attestation",
            ));
        }
        let public_key_cose_b64 = b64url(&registered.public_key_cose);
        let record_key = credential_id_b64.to_string();
        if self.store().get(KIND_PASSKEY, &record_key)?.is_some() {
            return Err(AppError::conflict("passkey already registered"));
        }
        let display_name = name
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or("Passkey")
            .chars()
            .take(80)
            .collect::<String>();
        let data = json!({
            "credential_id": credential_id_b64,
            "public_key_cose": public_key_cose_b64,
            "sign_count": registered.sign_count,
            "aaguid": crate::mfa::hex_bytes(&registered.aaguid),
            "rp_id": self.config().rp_id,
            "name": display_name,
            "transports": transports,
            "created_at": now.unix_timestamp(),
            "last_used_at": Value::Null,
        });
        let record = AuthRecord::new(KIND_PASSKEY, record_key, data, now)
            .tenant(tenant)
            .principal(principal_id);
        self.store().insert(record)?;
        self.record_audit(
            crate::audit::AuthAuditEvent::new("auth.passkey.registered", true)
                .principal(principal_id)
                .tenant(tenant)
                .meta(json!({ "name": display_name })),
        );
        self.passkey_view(principal_id, credential_id_b64)
    }

    fn passkey_records(
        &self,
        principal_id: PrincipalId,
    ) -> Result<Vec<PasskeyRecordRow>, AppError> {
        Ok(self
            .store()
            .list(KIND_PASSKEY, None, Some(principal_id))?
            .into_iter()
            .map(|record| PasskeyRecordRow {
                key: record.key.clone(),
                principal_id,
                tenant_id: record.tenant_id,
                credential_id_b64: record
                    .data
                    .get("credential_id")
                    .and_then(Value::as_str)
                    .unwrap_or(&record.key)
                    .to_string(),
                sign_count: record
                    .data
                    .get("sign_count")
                    .and_then(Value::as_u64)
                    .unwrap_or(0) as u32,
                name: record
                    .data
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("Passkey")
                    .to_string(),
                transports: record
                    .data
                    .get("transports")
                    .and_then(Value::as_array)
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(|v| v.as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_default(),
                created_at: parse_int_or_rfc3339(record.data.get("created_at"))
                    .unwrap_or(record.created_at),
                last_used_at: parse_int_or_rfc3339(record.data.get("last_used_at")),
            })
            .collect())
    }

    fn passkey_view(
        &self,
        principal_id: PrincipalId,
        credential_id_b64: &str,
    ) -> Result<PasskeyView, AppError> {
        let row = self
            .passkey_records(principal_id)?
            .into_iter()
            .find(|row| row.credential_id_b64 == credential_id_b64)
            .ok_or_else(|| AppError::not_found("passkey"))?;
        Ok(PasskeyView {
            id: row.credential_id_b64,
            name: row.name,
            sign_count: row.sign_count,
            transports: row.transports,
            created_at: row.created_at,
            last_used_at: row.last_used_at,
        })
    }

    pub fn passkeys(&self, principal_id: PrincipalId) -> Result<Vec<PasskeyView>, AppError> {
        Ok(self
            .passkey_records(principal_id)?
            .into_iter()
            .map(|row| PasskeyView {
                id: row.credential_id_b64,
                name: row.name,
                sign_count: row.sign_count,
                transports: row.transports,
                created_at: row.created_at,
                last_used_at: row.last_used_at,
            })
            .collect())
    }

    pub fn passkey_delete(
        &self,
        principal_id: PrincipalId,
        credential_id_b64: &str,
    ) -> Result<(), AppError> {
        let row = self
            .passkey_records(principal_id)?
            .into_iter()
            .find(|row| row.credential_id_b64 == credential_id_b64)
            .ok_or_else(|| AppError::not_found("passkey"))?;
        self.store().delete(KIND_PASSKEY, &row.key)?;
        self.record_audit(
            crate::audit::AuthAuditEvent::new("auth.passkey.deleted", true).principal(principal_id),
        );
        Ok(())
    }

    pub fn passkey_login_begin(
        &self,
        identifier: Option<&str>,
        tenant_raw: Option<&str>,
    ) -> Result<PasskeyLoginOptions, AppError> {
        let tenant = self.resolve_tenant(tenant_raw)?;
        let challenge = b64url(&crate::mfa::random_bytes(32));
        let mut principal_id = None;
        let mut allow_credentials = Vec::new();
        if let Some(identifier) = identifier {
            if let Some(principal) = self.find_principal_by_identifier(identifier)? {
                let rows = self.passkey_records(principal.id)?;
                for row in rows {
                    allow_credentials.push(PasskeyDescriptor {
                        typ: "public-key".into(),
                        id: row.credential_id_b64,
                        transports: row.transports,
                    });
                }
                principal_id = Some(principal.id);
            }
        }
        let now = self.now();
        let mut record = AuthRecord::new(
            KIND_CHALLENGE,
            sha256_hex(&format!("webauthn_login:{challenge}")),
            json!({
                "purpose": "webauthn_login",
                "challenge": challenge,
                "principal_id": principal_id,
                "tenant_id": tenant,
            }),
            now,
        )
        .tenant(tenant)
        .expires(now + Duration::seconds(self.config().challenge_ttl_secs));
        if let Some(principal_id) = principal_id {
            record = record.principal(principal_id);
        }
        self.store().insert(record)?;
        Ok(PasskeyLoginOptions {
            challenge,
            rp_id: self.config().rp_id.clone(),
            timeout: (self.config().challenge_ttl_secs * 1000) as u64,
            allow_credentials,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn passkey_login_finish(
        &self,
        tenant_raw: Option<&str>,
        challenge: &str,
        credential_id_b64: &str,
        authenticator_data_b64: &str,
        client_data_json_b64: &str,
        signature_b64: &str,
        meta: &RequestMeta,
    ) -> Result<LoginOutcome, AppError> {
        let tenant = self.resolve_tenant(tenant_raw)?;
        let challenge_key = sha256_hex(&format!("webauthn_login:{challenge}"));
        let now = self.now();
        let challenge_record = self
            .store()
            .update_with(KIND_CHALLENGE, &challenge_key, &mut |row| {
                if row.expired(now)
                    || row.data.get("purpose").and_then(Value::as_str) != Some("webauthn_login")
                    || row
                        .data
                        .get("challenge")
                        .and_then(Value::as_str)
                        .map(|v| !constant_time_eq(v.as_bytes(), challenge.as_bytes()))
                        .unwrap_or(true)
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
        let passkey = self
            .store()
            .get(KIND_PASSKEY, credential_id_b64)?
            .ok_or_else(invalid_token)?;
        let principal_id = passkey.principal_id.ok_or_else(invalid_token)?;
        if let Some(expected) = challenge_record
            .data
            .get("principal_id")
            .cloned()
            .and_then(|v| serde_json::from_value::<PrincipalId>(v).ok())
        {
            if expected != principal_id {
                return Err(invalid_token());
            }
        }
        let cose = b64url_decode(
            passkey
                .data
                .get("public_key_cose")
                .and_then(Value::as_str)
                .ok_or_else(invalid_token)?,
        )?;
        let stored_count = passkey
            .data
            .get("sign_count")
            .and_then(Value::as_u64)
            .unwrap_or(0) as u32;
        let new_count = verify_assertion(
            client_data_json_b64,
            authenticator_data_b64,
            signature_b64,
            challenge,
            &self.config().rp_id,
            &self.config().rp_origin,
            &cose,
            stored_count,
        )?;
        self.store()
            .update_with(KIND_PASSKEY, credential_id_b64, &mut |row| {
                row.data["sign_count"] = json!(new_count);
                row.data["last_used_at"] = json!(now.unix_timestamp());
                Ok(())
            })?;
        let principal = self
            .principals()
            .by_id(principal_id)?
            .ok_or_else(invalid_token)?;
        if principal.status != PrincipalStatus::Active {
            return Err(invalid_token());
        }
        if self
            .memberships()
            .active_for(principal_id, tenant)?
            .is_none()
        {
            return Err(AppError::denied("no active membership for this tenant"));
        }
        let expected_tenant = passkey.tenant_id.unwrap_or(tenant);
        if expected_tenant != tenant {
            return Err(invalid_token());
        }
        let tokens = self.issue_login_tokens(&principal, tenant, None, false, "passkey", meta)?;
        self.record_login_event(principal_id, tenant, meta, true);
        self.record_audit(
            crate::audit::AuthAuditEvent::new("auth.login.success", true)
                .principal(principal_id)
                .tenant(tenant)
                .meta(json!({ "method": "passkey" })),
        );
        Ok(LoginOutcome {
            user: self.user_view(&principal, Some(tenant)),
            tokens: Some(tokens),
            requires_mfa: false,
            mfa_ticket: None,
            mfa_methods: Vec::new(),
        })
    }
}

struct PasskeyRecordRow {
    key: String,
    #[allow(dead_code)]
    principal_id: PrincipalId,
    #[allow(dead_code)]
    tenant_id: Option<TenantId>,
    credential_id_b64: String,
    sign_count: u32,
    name: String,
    transports: Vec<String>,
    created_at: OffsetDateTime,
    last_used_at: Option<OffsetDateTime>,
}

fn url_encode(value: &str) -> String {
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
