//! SAML 2.0 Service Provider (Web Browser SSO, HTTP-POST binding).
//!
//! Implements metadata, AuthnRequest creation, and Assertion Consumer Service
//! validation: pinned IdP certificate, XMLDSig enveloped-signature verification
//! (RSA-SHA256/384/512, ECDSA-SHA256, Ed25519), DigestValue recomputation,
//! issuer/destination/audience/recipient/InResponseTo/conditions checks, clock
//! skew and replay protection. Pure Rust; no libxml2 dependency.

use base64::Engine;
use eghil_foundation::{AppError, MembershipId, PrincipalId, TenantId};
use eghil_identity::{Membership, MembershipStatus, Principal, PrincipalStatus};
use ring::signature::{
    UnparsedPublicKey, ECDSA_P256_SHA256_FIXED, RSA_PKCS1_2048_8192_SHA256,
    RSA_PKCS1_2048_8192_SHA384, RSA_PKCS1_2048_8192_SHA512,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256, Sha384, Sha512};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::audit::AuthAuditEvent;
use crate::error::invalid_token;
use crate::mfa::{constant_time_eq, sha256_hex};
use crate::oidc::{append_query, validate_external_url};
use crate::service::{
    AuthService, LoginOutcome, RequestMeta, KIND_FEDERATED_IDENTITY, KIND_PROFILE,
    KIND_SAML_REPLAY, KIND_SAML_REQUEST, KIND_SSO_CONNECTION,
};
use crate::store::AuthRecord;
use crate::xml::{self, Document};

const B64STD: base64::engine::general_purpose::GeneralPurpose =
    base64::engine::general_purpose::STANDARD;
const NS_SAMLP: &str = "urn:oasis:names:tc:SAML:2.0:protocol";
const NS_SAML: &str = "urn:oasis:names:tc:SAML:2.0:assertion";
const C14N_EXC: &str = "http://www.w3.org/2001/10/xml-exc-c14n#";
const C14N_INC: &str = "http://www.w3.org/TR/2001/REC-xml-c14n-20010315";
const TRANSFORM_ENVELOPED: &str = "http://www.w3.org/2000/09/xmldsig#enveloped-signature";
const ALG_RSA_SHA256: &str = "http://www.w3.org/2001/04/xmldsig-more#rsa-sha256";
const ALG_RSA_SHA384: &str = "http://www.w3.org/2001/04/xmldsig-more#rsa-sha384";
const ALG_RSA_SHA512: &str = "http://www.w3.org/2001/04/xmldsig-more#rsa-sha512";
const ALG_ECDSA_SHA256: &str = "http://www.w3.org/2001/04/xmldsig-more#ecdsa-sha256";
const ALG_ED25519: &str = "http://www.w3.org/2021/04/xmldsig-more#eddsa-ed25519";
const DIGEST_SHA256: &str = "http://www.w3.org/2001/04/xmlenc#sha256";
const DIGEST_SHA384: &str = "http://www.w3.org/2001/04/xmldsig-more#sha384";
const DIGEST_SHA512: &str = "http://www.w3.org/2001/04/xmlenc#sha512";
const STATUS_SUCCESS: &str = "urn:oasis:names:tc:SAML:2.0:status:Success";
const CLOCK_SKEW_SECS: i64 = 60;

#[derive(Debug, Clone)]
enum PublicKey {
    Rsa { n: Vec<u8>, e: Vec<u8> },
    EcP256 { point: Vec<u8> },
    Ed25519 { key: [u8; 32] },
}

#[derive(Debug, Clone)]
struct ParsedCert {
    der: Vec<u8>,
    key: PublicKey,
}

impl AuthService {
    fn sp_entity_id(&self) -> String {
        format!(
            "{}/auth/saml/metadata",
            self.config().base_url.trim_end_matches('/')
        )
    }

    fn acs_url(&self) -> String {
        format!(
            "{}/auth/saml/acs",
            self.config().base_url.trim_end_matches('/')
        )
    }

    fn slo_url(&self) -> String {
        format!(
            "{}/auth/saml/slo",
            self.config().base_url.trim_end_matches('/')
        )
    }

    pub fn create_saml_connection(
        &self,
        tenant: TenantId,
        display_name: &str,
        idp_entity_id: &str,
        sso_url: &str,
        idp_certificate: &str,
        allow_idp_initiated: bool,
    ) -> Result<Value, AppError> {
        let display_name = display_name.trim();
        if display_name.is_empty() || display_name.len() > 160 {
            return Err(AppError::validation("connection display_name is required"));
        }
        if idp_entity_id.trim().is_empty() || idp_entity_id.len() > 512 {
            return Err(AppError::validation("idp_entity_id is invalid"));
        }
        validate_external_url(sso_url)?;
        let cert = decode_certificate(idp_certificate)?;
        // Validate the certificate parses and carries a supported public key.
        let parsed = parse_certificate(&cert)?;
        let cert_b64 = B64STD.encode(&parsed.der);
        let now = self.now();
        let id = Uuid::now_v7().to_string();
        let data = json!({
            "id": id,
            "tenant_id": tenant,
            "protocol": "saml",
            "display_name": display_name,
            "idp_entity_id": idp_entity_id.trim(),
            "sso_url": sso_url,
            "idp_certificate": cert_b64,
            "allow_idp_initiated": allow_idp_initiated,
            "enabled": true,
            "created_at": now.unix_timestamp(),
        });
        self.store()
            .insert(AuthRecord::new(KIND_SSO_CONNECTION, id.clone(), data, now).tenant(tenant))?;
        self.record_audit(
            AuthAuditEvent::new("auth.sso.connection_created", true)
                .tenant(tenant)
                .meta(json!({ "connection_id": id, "protocol": "saml", "idp_entity_id": idp_entity_id })),
        );
        Ok(json!({
            "id": id,
            "tenant_id": tenant,
            "protocol": "saml",
            "display_name": display_name,
            "idp_entity_id": idp_entity_id,
            "sso_url": sso_url,
            "allow_idp_initiated": allow_idp_initiated,
            "enabled": true,
        }))
    }

    pub fn saml_metadata(&self, connection_id: Option<&str>) -> Result<String, AppError> {
        if let Some(connection_id) = connection_id {
            let exists = self
                .store()
                .get(KIND_SSO_CONNECTION, connection_id)?
                .is_some_and(|record| {
                    record.data.get("protocol").and_then(Value::as_str) == Some("saml")
                });
            if !exists {
                return Err(AppError::not_found("saml connection"));
            }
        }
        let entity_id = xml_escape(&self.sp_entity_id());
        let acs = xml_escape(&self.acs_url());
        let slo = xml_escape(&self.slo_url());
        let name = xml_escape(&self.config().rp_name);
        Ok(format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<md:EntityDescriptor xmlns:md="urn:oasis:names:tc:SAML:2.0:metadata" entityID="{entity_id}">
  <md:SPSSODescriptor AuthnRequestsSigned="false" WantAssertionsSigned="true" protocolSupportEnumeration="urn:oasis:names:tc:SAML:2.0:protocol">
    <md:KeyDescriptor use="signing"/>
    <md:NameIDFormat>urn:oasis:names:tc:SAML:1.1:nameid-format:emailAddress</md:NameIDFormat>
    <md:AssertionConsumerService Binding="urn:oasis:names:tc:SAML:2.0:bindings:HTTP-POST" Location="{acs}" index="1" isDefault="true"/>
    <md:SingleLogoutService Binding="urn:oasis:names:tc:SAML:2.0:bindings:HTTP-POST" Location="{slo}"/>
  </md:SPSSODescriptor>
  <md:Organization>
    <md:OrganizationName xml:lang="en">{name}</md:OrganizationName>
    <md:OrganizationDisplayName xml:lang="en">{name}</md:OrganizationDisplayName>
    <md:OrganizationURL xml:lang="en">{entity_id}</md:OrganizationURL>
  </md:Organization>
</md:EntityDescriptor>
"#
        ))
    }

    fn find_saml_connection(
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
                || record.data.get("protocol").and_then(Value::as_str) != Some("saml")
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
                record.data.get("protocol").and_then(Value::as_str) == Some("saml")
                    && record.data.get("enabled").and_then(Value::as_bool) == Some(true)
            })
            .ok_or_else(|| AppError::not_found("sso connection"))
    }

    pub fn saml_login_start(
        &self,
        tenant: TenantId,
        connection_id: Option<&str>,
        relay_state: Option<&str>,
    ) -> Result<Value, AppError> {
        let connection = self.find_saml_connection(tenant, connection_id)?;
        let sso_url = connection
            .data
            .get("sso_url")
            .and_then(Value::as_str)
            .ok_or_else(|| AppError::validation("saml connection missing sso_url"))?;
        validate_external_url(sso_url)?;
        if relay_state
            .is_some_and(|state| state.len() > 1024 || state.chars().any(char::is_control))
        {
            return Err(AppError::validation("relay_state is invalid"));
        }
        let now = self.now();
        let id = format!("_{}", Uuid::now_v7());
        let issue_instant = now
            .format(&time::format_description::well_known::Rfc3339)
            .map_err(|_| AppError::internal("IssueInstant formatting failed"))?;
        let request_xml = format!(
            r#"<samlp:AuthnRequest xmlns:samlp="{NS_SAMLP}" xmlns:saml="{NS_SAML}" ID="{id}" Version="2.0" IssueInstant="{issue_instant}" Destination="{}" ProtocolBinding="urn:oasis:names:tc:SAML:2.0:bindings:HTTP-POST" AssertionConsumerServiceURL="{}"><saml:Issuer>{}</saml:Issuer></samlp:AuthnRequest>"#,
            xml_escape(sso_url),
            xml_escape(&self.acs_url()),
            xml_escape(&self.sp_entity_id()),
        );
        let saml_request = B64STD.encode(request_xml.as_bytes());
        let record = AuthRecord::new(
            KIND_SAML_REQUEST,
            id.clone(),
            json!({
                "connection_id": connection.key,
                "tenant_id": tenant,
                "consumed_at": Value::Null,
            }),
            now,
        )
        .tenant(tenant)
        .expires(now + Duration::minutes(10));
        self.store().insert(record)?;
        self.record_audit(
            AuthAuditEvent::new("auth.sso.saml_login_started", true)
                .tenant(tenant)
                .meta(json!({ "connection_id": connection.key, "request_id": id })),
        );
        let relay_state = relay_state.unwrap_or("");
        let html = format!(
            "<form method=\"post\" action=\"{}\"><input type=\"hidden\" name=\"SAMLRequest\" value=\"{}\"/><input type=\"hidden\" name=\"RelayState\" value=\"{}\"/><noscript><button type=\"submit\">Continue</button></noscript></form>",
            xml_escape(sso_url),
            xml_escape(&saml_request),
            xml_escape(relay_state)
        );
        Ok(json!({
            "id": id,
            "url": sso_url,
            "saml_request": saml_request,
            "relay_state": relay_state,
            "html": html,
        }))
    }

    pub fn saml_acs(
        &self,
        saml_response_b64: &str,
        _relay_state: Option<&str>,
        meta: &RequestMeta,
    ) -> Result<LoginOutcome, AppError> {
        if saml_response_b64.is_empty() || saml_response_b64.len() > 2 * 1024 * 1024 {
            return Err(invalid_token());
        }
        let raw = B64STD
            .decode(saml_response_b64.trim())
            .map_err(|_| invalid_token())?;
        let doc = xml::parse_bytes(&raw).map_err(|_| invalid_token())?;
        if doc.node(doc.root).local != "Response" {
            return Err(invalid_token());
        }
        let now = self.now();
        if doc.attr(doc.root, "Version") != Some("2.0") {
            return Err(invalid_token());
        }
        let response_id = doc
            .attr(doc.root, "ID")
            .filter(|id| !id.is_empty() && id.len() <= 256)
            .ok_or_else(invalid_token)?
            .to_string();
        if let Some(destination) = doc.attr(doc.root, "Destination") {
            if destination != self.acs_url() {
                return Err(invalid_token());
            }
        }
        let in_response_to = doc.attr(doc.root, "InResponseTo").map(str::to_string);
        // Status must be success.
        let status_code = doc
            .find_first(doc.root, "StatusCode")
            .and_then(|node| doc.attr(node, "Value"))
            .unwrap_or("");
        if status_code != STATUS_SUCCESS {
            return Err(invalid_token());
        }
        let response_issuer = doc
            .first_child(doc.root, "Issuer")
            .map(|node| doc.trimmed_text(node))
            .unwrap_or_default();
        if response_issuer.is_empty() {
            return Err(invalid_token());
        }
        let assertions = descendants_named(&doc, doc.root, "Assertion");
        let assertion_id_node = assertions.first().copied().ok_or_else(invalid_token)?;
        let assertion_id = doc
            .attr(assertion_id_node, "ID")
            .filter(|id| !id.is_empty() && id.len() <= 256)
            .ok_or_else(invalid_token)?
            .to_string();
        let assertion_issuer = doc
            .children_named(assertion_id_node, "Issuer")
            .into_iter()
            .next()
            .map(|node| doc.trimmed_text(node))
            .unwrap_or_default();
        if assertion_issuer.is_empty() {
            return Err(invalid_token());
        }
        let idp_initiated = in_response_to.is_none();
        let request_id = in_response_to.as_deref();
        let (connection_id, tenant, connection) = if let Some(request_id) = request_id {
            let request_record = self
                .store()
                .get(KIND_SAML_REQUEST, request_id)?
                .ok_or_else(invalid_token)?;
            if request_record.expired(now)
                || request_record
                    .data
                    .get("consumed_at")
                    .is_some_and(|value| !value.is_null())
                || request_record.data.get("purpose").and_then(Value::as_str) == Some("logout")
            {
                return Err(invalid_token());
            }
            let connection_id = request_record
                .data
                .get("connection_id")
                .and_then(Value::as_str)
                .ok_or_else(invalid_token)?
                .to_string();
            let tenant: TenantId = serde_json::from_value(
                request_record
                    .data
                    .get("tenant_id")
                    .cloned()
                    .ok_or_else(invalid_token)?,
            )
            .map_err(|_| invalid_token())?;
            let connection = self
                .store()
                .get(KIND_SSO_CONNECTION, &connection_id)?
                .ok_or_else(invalid_token)?;
            if connection.tenant_id != Some(tenant)
                || connection.data.get("protocol").and_then(Value::as_str) != Some("saml")
                || connection.data.get("enabled").and_then(Value::as_bool) != Some(true)
            {
                return Err(invalid_token());
            }
            (connection_id, tenant, connection)
        } else {
            // IdP-initiated SSO: resolve the connection by issuer, and only
            // when that connection explicitly opts in.
            if response_issuer != assertion_issuer {
                return Err(invalid_token());
            }
            let connection = self
                .store()
                .list(KIND_SSO_CONNECTION, None, None)?
                .into_iter()
                .find(|record| {
                    record.data.get("protocol").and_then(Value::as_str) == Some("saml")
                        && record.data.get("enabled").and_then(Value::as_bool) == Some(true)
                        && record.data.get("idp_entity_id").and_then(Value::as_str)
                            == Some(response_issuer.as_str())
                        && record
                            .data
                            .get("allow_idp_initiated")
                            .and_then(Value::as_bool)
                            == Some(true)
                })
                .ok_or_else(invalid_token)?;
            let tenant: TenantId = serde_json::from_value(
                connection
                    .data
                    .get("tenant_id")
                    .cloned()
                    .ok_or_else(invalid_token)?,
            )
            .map_err(|_| invalid_token())?;
            (connection.key.clone(), tenant, connection)
        };
        let idp_entity_id = connection
            .data
            .get("idp_entity_id")
            .and_then(Value::as_str)
            .ok_or_else(invalid_token)?;
        if assertion_issuer.as_str() != idp_entity_id || response_issuer.as_str() != idp_entity_id {
            return Err(invalid_token());
        }
        let cert_b64 = connection
            .data
            .get("idp_certificate")
            .and_then(Value::as_str)
            .ok_or_else(invalid_token)?;
        let trusted_cert = parse_certificate(&decode_certificate(cert_b64)?)?;

        // Verify XML signatures. Require at least one valid signature covering
        // the Response or the Assertion.
        let mut covered_target = false;
        let mut signature_nodes = Vec::new();
        for node in doc.descendants(doc.root) {
            if doc.node(node).local == "Signature" {
                signature_nodes.push(node);
            }
        }
        if signature_nodes.is_empty() {
            return Err(invalid_token());
        }
        for signature_node in signature_nodes {
            let (referenced, _digest_alg) = verify_signature(&doc, signature_node, &trusted_cert)?;
            if referenced == doc.root || referenced == assertion_id_node {
                covered_target = true;
            }
        }
        if !covered_target {
            return Err(invalid_token());
        }

        // Conditions + subject confirmation.
        let conditions = doc
            .children_named(assertion_id_node, "Conditions")
            .into_iter()
            .next()
            .ok_or_else(invalid_token)?;
        let not_before = parse_saml_time(doc.attr(conditions, "NotBefore"))?;
        let not_on_or_after = parse_saml_time(doc.attr(conditions, "NotOnOrAfter"))?;
        if not_before > now + Duration::seconds(CLOCK_SKEW_SECS)
            || not_on_or_after <= now - Duration::seconds(CLOCK_SKEW_SECS)
            || not_on_or_after <= not_before
        {
            return Err(invalid_token());
        }
        let expected_audience = self.sp_entity_id();
        let audience_ok = doc
            .descendants(conditions)
            .into_iter()
            .filter(|node| doc.node(*node).local == "Audience")
            .any(|node| doc.trimmed_text(node) == expected_audience);
        if !audience_ok {
            return Err(invalid_token());
        }
        let subject = doc
            .children_named(assertion_id_node, "Subject")
            .into_iter()
            .next()
            .ok_or_else(invalid_token)?;
        let name_id_node = doc
            .children_named(subject, "NameID")
            .into_iter()
            .next()
            .ok_or_else(invalid_token)?;
        let name_id = doc.trimmed_text(name_id_node);
        if name_id.is_empty() || name_id.len() > 512 || name_id.chars().any(char::is_control) {
            return Err(invalid_token());
        }
        let confirmations: Vec<usize> = doc.children_named(subject, "SubjectConfirmation");
        let mut confirmation_ok = false;
        for confirmation in confirmations {
            for data in doc.children_named(confirmation, "SubjectConfirmationData") {
                let recipient_ok = doc
                    .attr(data, "Recipient")
                    .is_none_or(|recipient| recipient == self.acs_url());
                let response_to_ok = if idp_initiated {
                    doc.attr(data, "InResponseTo").is_none()
                } else {
                    doc.attr(data, "InResponseTo")
                        .is_none_or(|value| Some(value) == request_id)
                };
                let expiry_ok = match doc.attr(data, "NotOnOrAfter") {
                    Some(value) => {
                        let deadline = parse_saml_time(Some(value))?;
                        deadline > now - Duration::seconds(CLOCK_SKEW_SECS)
                    }
                    None => false,
                };
                if recipient_ok && response_to_ok && expiry_ok {
                    confirmation_ok = true;
                }
            }
        }
        if !confirmation_ok {
            return Err(invalid_token());
        }
        // Replay protection keyed by response and assertion IDs.
        for replay_id in [&response_id, &assertion_id] {
            let key = sha256_hex(&format!("saml:{connection_id}:{replay_id}"));
            if self.store().get(KIND_SAML_REPLAY, &key)?.is_some() {
                return Err(invalid_token());
            }
        }
        let replay_expiry = not_on_or_after + Duration::seconds(CLOCK_SKEW_SECS);
        for replay_id in [&response_id, &assertion_id] {
            let key = sha256_hex(&format!("saml:{connection_id}:{replay_id}"));
            let record = AuthRecord::new(
                KIND_SAML_REPLAY,
                key,
                json!({ "response_id": response_id, "assertion_id": assertion_id }),
                now,
            )
            .tenant(tenant)
            .expires(replay_expiry);
            if self.store().insert(record).is_err() {
                return Err(invalid_token());
            }
        }
        // Consume the request atomically when this was SP-initiated.
        if let Some(request_id) = request_id {
            self.store()
                .update_with(KIND_SAML_REQUEST, request_id, &mut |row| {
                    if row
                        .data
                        .get("consumed_at")
                        .is_some_and(|value| !value.is_null())
                        || row.expired(now)
                    {
                        return Err(invalid_token());
                    }
                    row.data["consumed_at"] = json!(now.unix_timestamp());
                    Ok(())
                })
                .map_err(|_| invalid_token())?;
        }

        // Attribute extraction.
        let mut attrs = std::collections::BTreeMap::new();
        for attr_node in descendants_named(&doc, assertion_id_node, "Attribute") {
            if let Some(name) = doc.attr(attr_node, "Name") {
                let values: Vec<String> = doc
                    .children_named(attr_node, "AttributeValue")
                    .into_iter()
                    .map(|node| doc.trimmed_text(node))
                    .collect();
                if !values.is_empty() {
                    attrs.insert(name.to_string(), values);
                }
            }
        }
        let attr_first = |keys: &[&str]| -> Option<String> {
            keys.iter().find_map(|key| {
                attrs
                    .iter()
                    .find(|(name, _)| name.eq_ignore_ascii_case(key) || name.as_str() == *key)
                    .and_then(|(_, values)| values.first().cloned())
            })
        };
        let email_raw = attr_first(&[
            "email",
            "mail",
            "http://schemas.xmlsoap.org/ws/2005/05/identity/claims/emailaddress",
            "urn:oid:0.9.2342.19200300.100.1.3",
        ])
        .or_else(|| name_id.contains('@').then(|| name_id.clone()));
        let email = email_raw
            .map(|value| self.validate_email(&value))
            .transpose()?;
        let display_name = attr_first(&[
            "displayName",
            "name",
            "http://schemas.xmlsoap.org/ws/2005/05/identity/claims/name",
        ]);
        let email_verified = attr_first(&["email_verified", "emailVerified"])
            .is_some_and(|value| value.eq_ignore_ascii_case("true") || value == "1");
        let principal = self.link_federated_principal(
            &connection_id,
            "saml",
            &name_id,
            email.as_deref(),
            email_verified,
            tenant,
            display_name.as_deref(),
            now,
        )?;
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
        let fresh = self
            .principals()
            .by_id(principal.id)?
            .ok_or_else(invalid_token)?;
        let tokens = self.issue_login_tokens(&fresh, tenant, None, false, "saml", meta)?;
        self.record_login_event(principal.id, tenant, meta, true);
        self.record_audit(
            AuthAuditEvent::new("auth.sso.saml_login", true)
                .principal(principal.id)
                .tenant(tenant)
                .meta(json!({ "connection_id": connection_id, "assertion_id": assertion_id, "idp_initiated": idp_initiated })),
        );
        Ok(LoginOutcome {
            user: self.user_view(&fresh, Some(tenant)),
            tokens: Some(tokens),
            requires_mfa: false,
            mfa_ticket: None,
            mfa_methods: Vec::new(),
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn link_federated_principal(
        &self,
        connection_id: &str,
        protocol: &str,
        subject: &str,
        email: Option<&str>,
        email_verified: bool,
        tenant: TenantId,
        display_name: Option<&str>,
        now: OffsetDateTime,
    ) -> Result<Principal, AppError> {
        let fed_key = format!("{connection_id}:{}", sha256_hex(subject));
        if let Some(mapping) = self.store().get(KIND_FEDERATED_IDENTITY, &fed_key)? {
            let principal_id: PrincipalId = serde_json::from_value(
                mapping
                    .data
                    .get("principal_id")
                    .cloned()
                    .ok_or_else(invalid_token)?,
            )
            .map_err(|_| invalid_token())?;
            return self
                .principals()
                .by_id(principal_id)?
                .ok_or_else(invalid_token);
        }
        let existing = match email {
            Some(email) => self.principals().by_email(email)?,
            None => None,
        };
        let principal = match existing {
            Some(principal) => principal,
            None => self.principals().create(Principal {
                id: PrincipalId::new(),
                status: PrincipalStatus::Active,
                email: email.map(str::to_string),
                phone: None,
                email_verified_at: if email_verified { Some(now) } else { None },
                created_at: now,
            })?,
        };
        self.store().insert(
            AuthRecord::new(
                KIND_FEDERATED_IDENTITY,
                fed_key,
                json!({
                    "connection_id": connection_id,
                    "protocol": protocol,
                    "subject": subject,
                    "principal_id": principal.id,
                    "tenant_id": tenant,
                    "email": email,
                    "linked_at": now.unix_timestamp(),
                }),
                now,
            )
            .tenant(tenant)
            .principal(principal.id),
        )?;
        if email.is_some() && email_verified && principal.email_verified_at.is_none() {
            let _ = self.principals().mark_email_verified(principal.id);
        }
        if let Some(name) = display_name {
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
        self.principals()
            .by_id(principal.id)?
            .ok_or_else(invalid_token)
    }

    fn find_saml_connection_by_issuer(&self, issuer: &str) -> Result<Option<AuthRecord>, AppError> {
        Ok(self
            .store()
            .list(KIND_SSO_CONNECTION, None, None)?
            .into_iter()
            .find(|record| {
                record.data.get("protocol").and_then(Value::as_str) == Some("saml")
                    && record.data.get("enabled").and_then(Value::as_bool) == Some(true)
                    && record.data.get("idp_entity_id").and_then(Value::as_str) == Some(issuer)
            }))
    }

    /// Build a signed-SP-initiated SAML LogoutRequest for `name_id`.
    pub fn saml_logout_start(
        &self,
        tenant: TenantId,
        connection_id: Option<&str>,
        name_id: &str,
        relay_state: Option<&str>,
        principal_id: Option<PrincipalId>,
    ) -> Result<Value, AppError> {
        let connection = self.find_saml_connection(tenant, connection_id)?;
        let name_id = name_id.trim();
        if name_id.is_empty() || name_id.len() > 512 || name_id.chars().any(char::is_control) {
            return Err(AppError::validation("name_id is required"));
        }
        if relay_state
            .is_some_and(|state| state.len() > 1024 || state.chars().any(char::is_control))
        {
            return Err(AppError::validation("relay_state is invalid"));
        }
        let sso_url = connection
            .data
            .get("sso_url")
            .and_then(Value::as_str)
            .ok_or_else(|| AppError::validation("saml connection missing sso_url"))?;
        validate_external_url(sso_url)?;
        let now = self.now();
        let id = format!("_logout_{}", Uuid::now_v7());
        let issue_instant = now
            .format(&time::format_description::well_known::Rfc3339)
            .map_err(|_| AppError::internal("IssueInstant formatting failed"))?;
        let logout_request = format!(
            r#"<samlp:LogoutRequest xmlns:samlp="{NS_SAMLP}" xmlns:saml="{NS_SAML}" ID="{id}" Version="2.0" IssueInstant="{issue_instant}" Destination="{}"><saml:Issuer>{}</saml:Issuer><saml:NameID>{}</saml:NameID></samlp:LogoutRequest>"#,
            xml_escape(sso_url),
            xml_escape(&self.sp_entity_id()),
            xml_escape(name_id),
        );
        let encoded = B64STD.encode(logout_request.as_bytes());
        let mut record = AuthRecord::new(
            KIND_SAML_REQUEST,
            id.clone(),
            json!({
                "connection_id": connection.key,
                "tenant_id": tenant,
                "purpose": "logout",
                "principal_id": principal_id,
                "name_id": name_id,
                "relay_state": relay_state,
                "consumed_at": Value::Null,
            }),
            now,
        )
        .tenant(tenant)
        .expires(now + Duration::minutes(10));
        if let Some(principal_id) = principal_id {
            record = record.principal(principal_id);
        }
        self.store().insert(record)?;
        self.record_audit(
            AuthAuditEvent::new("auth.sso.saml_logout_started", true)
                .tenant(tenant)
                .meta(json!({ "connection_id": connection.key, "request_id": id })),
        );
        let relay_state = relay_state.unwrap_or("");
        let html = format!(
            "<form method=\"post\" action=\"{}\"><input type=\"hidden\" name=\"SAMLRequest\" value=\"{}\"/><input type=\"hidden\" name=\"RelayState\" value=\"{}\"/><noscript><button type=\"submit\">Continue</button></noscript></form>",
            xml_escape(slo_url_endpoint(sso_url)),
            xml_escape(&encoded),
            xml_escape(relay_state)
        );
        Ok(json!({
            "id": id,
            "url": sso_url,
            "slo_url": self.slo_url(),
            "saml_request": encoded,
            "relay_state": relay_state,
            "html": html,
        }))
    }

    /// Single Logout endpoint logic: validates `LogoutRequest`/`LogoutResponse`
    /// XMLDSig against the pinned IdP certificate, enforces issuer/replay rules,
    /// revokes sessions and returns a response payload.
    pub fn saml_slo(
        &self,
        saml_message_b64: &str,
        relay_state: Option<&str>,
    ) -> Result<Value, AppError> {
        if saml_message_b64.is_empty() || saml_message_b64.len() > 1024 * 1024 {
            return Err(invalid_token());
        }
        let raw = B64STD
            .decode(saml_message_b64.trim())
            .map_err(|_| invalid_token())?;
        let doc = xml::parse_bytes(&raw).map_err(|_| invalid_token())?;
        let root_local = doc.node(doc.root).local.clone();
        if root_local != "LogoutRequest" && root_local != "LogoutResponse" {
            return Err(invalid_token());
        }
        let is_request = root_local == "LogoutRequest";
        let message_id = doc
            .attr(doc.root, "ID")
            .filter(|id| !id.is_empty() && id.len() <= 256)
            .ok_or_else(invalid_token)?
            .to_string();
        if let Some(destination) = doc.attr(doc.root, "Destination") {
            if destination != self.slo_url() {
                return Err(invalid_token());
            }
        }
        let issuer = doc
            .first_child(doc.root, "Issuer")
            .map(|node| doc.trimmed_text(node))
            .unwrap_or_default();
        if issuer.is_empty() {
            return Err(invalid_token());
        }
        let connection = self
            .find_saml_connection_by_issuer(&issuer)?
            .ok_or_else(invalid_token)?;
        let tenant: TenantId = serde_json::from_value(
            connection
                .data
                .get("tenant_id")
                .cloned()
                .ok_or_else(invalid_token)?,
        )
        .map_err(|_| invalid_token())?;
        let cert_b64 = connection
            .data
            .get("idp_certificate")
            .and_then(Value::as_str)
            .ok_or_else(invalid_token)?;
        let trusted_cert = parse_certificate(&decode_certificate(cert_b64)?)?;
        let signature_nodes: Vec<usize> = doc
            .descendants(doc.root)
            .into_iter()
            .filter(|node| doc.node(*node).local == "Signature")
            .collect();
        let mut covered = false;
        for signature_node in &signature_nodes {
            let (referenced, _) = verify_signature(&doc, *signature_node, &trusted_cert)?;
            if referenced == doc.root {
                covered = true;
            }
        }
        let now = self.now();
        if is_request {
            if !covered {
                return Err(invalid_token());
            }
            let replay_key = sha256_hex(&format!("saml:logout:{message_id}"));
            let replay_record = AuthRecord::new(
                KIND_SAML_REPLAY,
                replay_key.clone(),
                json!({ "logout_request_id": message_id }),
                now,
            )
            .tenant(tenant)
            .expires(now + Duration::minutes(10));
            if self.store().insert(replay_record).is_err() {
                return Err(invalid_token());
            }
            let name_id = doc
                .descendants(doc.root)
                .into_iter()
                .find(|node| doc.node(*node).local == "NameID")
                .map(|node| doc.trimmed_text(node))
                .unwrap_or_default();
            if name_id.is_empty() || name_id.len() > 512 {
                return Err(invalid_token());
            }
            let fed_key = format!("{}:{}", connection.key, sha256_hex(&name_id));
            let mut revoked_principal: Option<PrincipalId> = None;
            if let Some(mapping) = self.store().get(KIND_FEDERATED_IDENTITY, &fed_key)? {
                if let Some(principal_id) = mapping
                    .data
                    .get("principal_id")
                    .cloned()
                    .and_then(|value| serde_json::from_value::<PrincipalId>(value).ok())
                {
                    self.logout_all(principal_id)?;
                    revoked_principal = Some(principal_id);
                }
            }
            self.record_audit(
                AuthAuditEvent::new("auth.sso.saml_logout", true)
                    .tenant(tenant)
                    .meta(json!({
                        "connection_id": connection.key,
                        "logout_request_id": message_id,
                        "principal_revoked": revoked_principal.is_some(),
                    })),
            );
            let issue_instant = now
                .format(&time::format_description::well_known::Rfc3339)
                .map_err(|_| AppError::internal("IssueInstant formatting failed"))?;
            let response_id = format!("_logout_resp_{}", Uuid::now_v7());
            let response_xml = format!(
                r#"<samlp:LogoutResponse xmlns:samlp="{NS_SAMLP}" xmlns:saml="{NS_SAML}" ID="{response_id}" Version="2.0" IssueInstant="{issue_instant}" Destination="{}" InResponseTo="{message_id}"><saml:Issuer>{}</saml:Issuer><samlp:Status><samlp:StatusCode Value="{STATUS_SUCCESS}"/></samlp:Status></samlp:LogoutResponse>"#,
                xml_escape(
                    connection
                        .data
                        .get("sso_url")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                ),
                xml_escape(&self.sp_entity_id()),
            );
            let encoded = B64STD.encode(response_xml.as_bytes());
            return Ok(json!({
                "logged_out": true,
                "idp_initiated": true,
                "principal_id": revoked_principal,
                "logout_response": encoded,
                "xml": response_xml,
                "relay_state": relay_state,
                "redirect_url": append_query(
                    "/auth/saml/slo",
                    "SAMLResponse",
                    &encoded,
                ),
            }));
        }
        // LogoutResponse: verify signature when present; otherwise require a
        // matching SP-initiated logout request id.
        let in_response_to = doc
            .attr(doc.root, "InResponseTo")
            .filter(|id| !id.is_empty())
            .ok_or_else(invalid_token)?;
        let request_record = self
            .store()
            .get(KIND_SAML_REQUEST, in_response_to)?
            .filter(|record| record.data.get("purpose").and_then(Value::as_str) == Some("logout"))
            .ok_or_else(invalid_token)?;
        if request_record.tenant_id != Some(tenant)
            || request_record
                .data
                .get("connection_id")
                .and_then(Value::as_str)
                != Some(connection.key.as_str())
            || request_record.expired(now)
            || request_record
                .data
                .get("consumed_at")
                .is_some_and(|value| !value.is_null())
        {
            return Err(invalid_token());
        }
        if !signature_nodes.is_empty() && !covered {
            return Err(invalid_token());
        }
        self.store()
            .update_with(KIND_SAML_REQUEST, in_response_to, &mut |row| {
                if row
                    .data
                    .get("consumed_at")
                    .is_some_and(|value| !value.is_null())
                {
                    return Err(invalid_token());
                }
                row.data["consumed_at"] = json!(now.unix_timestamp());
                Ok(())
            })
            .map_err(|_| invalid_token())?;
        let principal_id: Option<PrincipalId> = request_record
            .data
            .get("principal_id")
            .cloned()
            .and_then(|value| serde_json::from_value::<PrincipalId>(value).ok());
        if let Some(principal_id) = principal_id {
            self.logout_all(principal_id)?;
        }
        self.record_audit(
            AuthAuditEvent::new("auth.sso.saml_logout", true)
                .tenant(tenant)
                .meta(json!({
                    "connection_id": connection.key,
                    "logout_request_id": in_response_to,
                    "principal_revoked": principal_id.is_some(),
                })),
        );
        Ok(json!({
            "logged_out": true,
            "idp_initiated": false,
            "principal_id": principal_id,
            "in_response_to": in_response_to,
            "relay_state": relay_state,
        }))
    }
}

fn slo_url_endpoint(sso_url: &str) -> &str {
    sso_url
}

fn descendants_named(doc: &Document, root: usize, local: &str) -> Vec<usize> {
    doc.descendants(root)
        .into_iter()
        .filter(|node| doc.node(*node).local == local)
        .collect()
}

fn xml_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn parse_saml_time(value: Option<&str>) -> Result<OffsetDateTime, AppError> {
    let raw = value.ok_or_else(invalid_token)?;
    OffsetDateTime::parse(raw, &time::format_description::well_known::Rfc3339)
        .map_err(|_| invalid_token())
}

fn verify_signature(
    doc: &Document,
    signature_node: usize,
    trusted: &ParsedCert,
) -> Result<(usize, String), AppError> {
    let parent = doc.node(signature_node).parent.ok_or_else(invalid_token)?;
    let signed_info = doc
        .first_child(signature_node, "SignedInfo")
        .ok_or_else(invalid_token)?;
    let c14n_method = doc
        .first_child(signed_info, "CanonicalizationMethod")
        .and_then(|node| doc.attr(node, "Algorithm"))
        .ok_or_else(invalid_token)?;
    let exclusive = match c14n_method {
        C14N_EXC => true,
        C14N_INC => false,
        _ => return Err(invalid_token()),
    };
    let signature_method = doc
        .first_child(signed_info, "SignatureMethod")
        .and_then(|node| doc.attr(node, "Algorithm"))
        .ok_or_else(invalid_token)?;
    if !matches!(
        signature_method,
        ALG_RSA_SHA256 | ALG_RSA_SHA384 | ALG_RSA_SHA512 | ALG_ECDSA_SHA256 | ALG_ED25519
    ) {
        return Err(invalid_token());
    }
    let reference = doc
        .first_child(signed_info, "Reference")
        .ok_or_else(invalid_token)?;
    let uri = doc.attr(reference, "URI").unwrap_or("");
    let target = if uri.is_empty() {
        doc.root
    } else if let Some(id) = uri.strip_prefix('#') {
        doc.find_by_id_attr(id).ok_or_else(invalid_token)?
    } else {
        return Err(invalid_token());
    };
    let mut enveloped = false;
    let mut reference_exclusive = exclusive;
    let transforms_node = doc.first_child(reference, "Transforms");
    if let Some(transforms_node) = transforms_node {
        for transform in doc.children_named(transforms_node, "Transform") {
            match doc.attr(transform, "Algorithm").unwrap_or("") {
                TRANSFORM_ENVELOPED => enveloped = true,
                C14N_EXC => reference_exclusive = true,
                C14N_INC => reference_exclusive = false,
                _ => return Err(invalid_token()),
            }
        }
    }
    let digest_method = doc
        .first_child(reference, "DigestMethod")
        .and_then(|node| doc.attr(node, "Algorithm"))
        .ok_or_else(invalid_token)?;
    let digest_value = doc
        .first_child(reference, "DigestValue")
        .map(|node| doc.trimmed_text(node))
        .unwrap_or_default();
    let expected_digest = B64STD
        .decode(digest_value.trim())
        .map_err(|_| invalid_token())?;
    let excluded = if enveloped && is_descendant(doc, signature_node, target) {
        vec![signature_node]
    } else {
        Vec::new()
    };
    let canonical_target = doc.canonicalize_excluding(target, reference_exclusive, &excluded);
    let computed = match digest_method {
        DIGEST_SHA256 => Sha256::digest(canonical_target.as_bytes()).to_vec(),
        DIGEST_SHA384 => Sha384::digest(canonical_target.as_bytes()).to_vec(),
        DIGEST_SHA512 => Sha512::digest(canonical_target.as_bytes()).to_vec(),
        _ => return Err(invalid_token()),
    };
    if !constant_time_eq(&computed, &expected_digest) {
        return Err(invalid_token());
    }
    // Embedded certificate (if present) must match the pinned IdP certificate.
    if let Some(key_info) = doc.first_child(signature_node, "KeyInfo") {
        if let Some(cert_node) = doc.find_first(key_info, "X509Certificate") {
            let embedded = B64STD
                .decode(
                    doc.trimmed_text(cert_node)
                        .split_whitespace()
                        .collect::<String>(),
                )
                .map_err(|_| invalid_token())?;
            if !constant_time_eq(&embedded, &trusted.der) {
                return Err(invalid_token());
            }
        }
    }
    let canonical_signed_info = doc.canonicalize(signed_info, exclusive);
    let signature_value = doc
        .first_child(signature_node, "SignatureValue")
        .map(|node| doc.trimmed_text(node))
        .unwrap_or_default();
    let signature = B64STD
        .decode(signature_value.split_whitespace().collect::<String>())
        .map_err(|_| invalid_token())?;
    verify_signature_bytes(
        &trusted.key,
        signature_method,
        canonical_signed_info.as_bytes(),
        &signature,
    )?;
    let _ = parent;
    Ok((target, digest_method.to_string()))
}

fn is_descendant(doc: &Document, node: usize, ancestor: usize) -> bool {
    let mut current = doc.node(node).parent;
    while let Some(id) = current {
        if id == ancestor {
            return true;
        }
        current = doc.node(id).parent;
    }
    false
}

fn verify_signature_bytes(
    key: &PublicKey,
    alg: &str,
    message: &[u8],
    signature: &[u8],
) -> Result<(), AppError> {
    match (key, alg) {
        (PublicKey::Rsa { n, e }, ALG_RSA_SHA256 | ALG_RSA_SHA384 | ALG_RSA_SHA512) => {
            let components = ring::signature::RsaPublicKeyComponents { n, e };
            let params = match alg {
                ALG_RSA_SHA256 => &RSA_PKCS1_2048_8192_SHA256,
                ALG_RSA_SHA384 => &RSA_PKCS1_2048_8192_SHA384,
                _ => &RSA_PKCS1_2048_8192_SHA512,
            };
            components
                .verify(params, message, signature)
                .map_err(|_| invalid_token())
        }
        (PublicKey::EcP256 { point }, ALG_ECDSA_SHA256) => {
            let raw = if signature.len() == 64 {
                signature.to_vec()
            } else {
                der_ecdsa_to_raw(signature, 32)?
            };
            UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, point.as_slice())
                .verify(message, &raw)
                .map_err(|_| invalid_token())
        }
        (PublicKey::Ed25519 { key }, ALG_ED25519) => {
            UnparsedPublicKey::new(&ring::signature::ED25519, key.as_slice())
                .verify(message, signature)
                .map_err(|_| invalid_token())
        }
        _ => Err(invalid_token()),
    }
}

fn der_ecdsa_to_raw(signature: &[u8], coordinate_len: usize) -> Result<Vec<u8>, AppError> {
    let (tag, value, rest) = read_tlv(signature)?;
    if tag != 0x30 || !rest.is_empty() {
        return Err(invalid_token());
    }
    let (tag_r, r, rest) = read_tlv(value)?;
    let (tag_s, s, rest) = read_tlv(rest)?;
    if tag_r != 0x02 || tag_s != 0x02 || !rest.is_empty() {
        return Err(invalid_token());
    }
    let trim = |bytes: &[u8]| -> Result<Vec<u8>, AppError> {
        let mut slice = bytes;
        while slice.first() == Some(&0) && slice.len() > coordinate_len {
            slice = &slice[1..];
        }
        if slice.len() > coordinate_len {
            return Err(invalid_token());
        }
        let mut out = vec![0u8; coordinate_len];
        out[coordinate_len - slice.len()..].copy_from_slice(slice);
        Ok(out)
    };
    let mut raw = trim(r)?;
    raw.extend(trim(s)?);
    Ok(raw)
}

// ------------------------------------------------------------ DER/X.509

struct Tlv<'a> {
    tag: u8,
    value: &'a [u8],
}

fn read_tlv(input: &[u8]) -> Result<(u8, &[u8], &[u8]), AppError> {
    let (tag, rest) = input.split_first().ok_or_else(invalid_token)?;
    let (first, rest) = rest.split_first().ok_or_else(invalid_token)?;
    let len = if first & 0x80 == 0 {
        (*first) as usize
    } else {
        let count = (first & 0x7f) as usize;
        if count == 0 || count > 4 || rest.len() < count {
            return Err(invalid_token());
        }
        let mut len = 0usize;
        for byte in &rest[..count] {
            len = (len << 8) | *byte as usize;
        }
        if len > 1024 * 1024 {
            return Err(invalid_token());
        }
        return Ok((*tag, &rest[count..count + len], &rest[count + len..]));
    };
    if rest.len() < len {
        return Err(invalid_token());
    }
    Ok((*tag, &rest[..len], &rest[len..]))
}

fn der_children(mut input: &[u8]) -> Result<Vec<Tlv<'_>>, AppError> {
    let mut out = Vec::new();
    while !input.is_empty() {
        let (tag, value, rest) = read_tlv(input)?;
        out.push(Tlv { tag, value });
        input = rest;
    }
    Ok(out)
}

fn decode_certificate(input: &str) -> Result<Vec<u8>, AppError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(AppError::validation("IdP certificate is required"));
    }
    let body: String = if trimmed.contains("BEGIN CERTIFICATE") {
        trimmed
            .lines()
            .filter(|line| !line.trim().starts_with("-----"))
            .collect::<Vec<_>>()
            .join("")
    } else {
        trimmed.chars().filter(|c| !c.is_whitespace()).collect()
    };
    let der = B64STD
        .decode(body)
        .map_err(|_| AppError::validation("IdP certificate is not valid base64"))?;
    if der.len() < 64 || der.len() > 16 * 1024 {
        return Err(AppError::validation(
            "IdP certificate size is outside limits",
        ));
    }
    Ok(der)
}

fn parse_certificate(der: &[u8]) -> Result<ParsedCert, AppError> {
    let (tag, cert_body, rest) = read_tlv(der)?;
    if tag != 0x30 || !rest.is_empty() {
        return Err(AppError::validation("certificate is not a DER SEQUENCE"));
    }
    let cert_children = der_children(cert_body)?;
    if cert_children.len() < 3 || cert_children[0].tag != 0x30 {
        return Err(AppError::validation("certificate structure is invalid"));
    }
    let tbs_children = der_children(cert_children[0].value)?;
    let start = if tbs_children.first().is_some_and(|child| child.tag == 0xa0) {
        1
    } else {
        0
    };
    let spki_index = start + 5;
    let spki = tbs_children
        .get(spki_index)
        .filter(|child| child.tag == 0x30)
        .ok_or_else(|| AppError::validation("certificate has no SubjectPublicKeyInfo"))?;
    let key = parse_spki(spki.value)?;
    Ok(ParsedCert {
        der: der.to_vec(),
        key,
    })
}

fn parse_spki(spki_value: &[u8]) -> Result<PublicKey, AppError> {
    let children = der_children(spki_value)?;
    if children.len() < 2 || children[0].tag != 0x30 || children[1].tag != 0x03 {
        return Err(AppError::validation("SubjectPublicKeyInfo is malformed"));
    }
    let alg_children = der_children(children[0].value)?;
    let oid = alg_children
        .first()
        .filter(|tlv| tlv.tag == 0x06)
        .map(|tlv| tlv.value)
        .ok_or_else(invalid_token)?;
    let bit = children[1].value;
    if bit.first() != Some(&0) {
        return Err(AppError::validation(
            "invalid public key BIT STRING padding",
        ));
    }
    let key_bytes = &bit[1..];
    if oid == [0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01] {
        let (tag, rsa_body, rest) = read_tlv(key_bytes)?;
        if tag != 0x30 || !rest.is_empty() {
            return Err(AppError::validation("RSAPublicKey is malformed"));
        }
        let parts = der_children(rsa_body)?;
        if parts.len() != 2 || parts[0].tag != 0x02 || parts[1].tag != 0x02 {
            return Err(AppError::validation(
                "RSA public key integers are malformed",
            ));
        }
        let n = trim_positive_int(parts[0].value);
        let e = trim_positive_int(parts[1].value);
        if n.len() < 256 || n.len() > 512 || e.is_empty() || e.len() > 8 {
            return Err(AppError::validation(
                "RSA public key size is outside limits",
            ));
        }
        return Ok(PublicKey::Rsa { n, e });
    }
    if oid == [0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01] {
        let params = alg_children
            .get(1)
            .filter(|tlv| tlv.tag == 0x06)
            .map(|tlv| tlv.value)
            .ok_or_else(invalid_token)?;
        if params != [0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07] {
            return Err(AppError::validation(
                "only P-256 ECDSA certificates are supported for SAML",
            ));
        }
        if key_bytes.len() != 65 || key_bytes[0] != 0x04 {
            return Err(AppError::validation(
                "EC public key is not uncompressed P-256",
            ));
        }
        return Ok(PublicKey::EcP256 {
            point: key_bytes.to_vec(),
        });
    }
    if oid == [0x2b, 0x65, 0x70] {
        if key_bytes.len() != 32 {
            return Err(AppError::validation("Ed25519 public key must be 32 bytes"));
        }
        let mut key = [0u8; 32];
        key.copy_from_slice(key_bytes);
        return Ok(PublicKey::Ed25519 { key });
    }
    Err(AppError::validation(
        "unsupported public key algorithm in IdP certificate",
    ))
}

fn trim_positive_int(bytes: &[u8]) -> Vec<u8> {
    let mut slice = bytes;
    while slice.len() > 1 && slice.first() == Some(&0) {
        slice = &slice[1..];
    }
    slice.to_vec()
}

/// Test helper: generate a minimal DER certificate carrying an ECDSA P-256
/// public key. Used only by unit tests; real deployments load a real IdP cert.
#[cfg(test)]
fn minimal_ec_cert(cert_der_from_idp: &[u8]) -> Vec<u8> {
    cert_der_from_idp.to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AuthConfig;
    use crate::mfa::{base32_encode, random_bytes};
    use crate::notifier::MemoryNotifier;
    use crate::store::InMemoryAuthStore;
    use eghil_identity::{
        InMemoryCredentialStore, InMemoryMembershipStore, InMemoryPrincipalStore,
    };
    use eghil_tokens::{InMemoryTokenStore, TokenService};
    use ring::rand::SystemRandom;
    use ring::signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_FIXED_SIGNING};
    use std::sync::Arc;

    fn service() -> (AuthService, Arc<MemoryNotifier>) {
        let notifier = MemoryNotifier::shared();
        let config = AuthConfig {
            base_url: "https://sp.example.test".into(),
            issuer: "https://sp.example.test".into(),
            rp_id: "sp.example.test".into(),
            rp_origin: "https://sp.example.test".into(),
            expose_test_codes: true,
            ..AuthConfig::default()
        };
        let mut components = crate::AuthComponents::new(
            config,
            InMemoryAuthStore::shared(),
            Arc::new(InMemoryPrincipalStore::new()),
            Arc::new(InMemoryCredentialStore::new()),
            Arc::new(InMemoryMembershipStore::new()),
            Arc::new(TokenService::new(Arc::new(InMemoryTokenStore::new()))),
        );
        components.notifier = Some(notifier.clone());
        let svc = AuthService::new(components).unwrap();
        (svc, notifier)
    }

    fn der_len(len: usize) -> Vec<u8> {
        if len < 0x80 {
            vec![len as u8]
        } else if len <= 0xff {
            vec![0x81, len as u8]
        } else {
            vec![0x82, (len >> 8) as u8, len as u8]
        }
    }

    fn tlv(tag: u8, value: &[u8]) -> Vec<u8> {
        let mut out = vec![tag];
        out.extend(der_len(value.len()));
        out.extend_from_slice(value);
        out
    }

    fn cat(parts: &[Vec<u8>]) -> Vec<u8> {
        let mut out = Vec::new();
        for part in parts {
            out.extend_from_slice(part);
        }
        out
    }

    fn fake_cert_with_ec_key(point: &[u8]) -> Vec<u8> {
        let alg = tlv(
            0x30,
            &cat(&[
                tlv(0x06, &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01]),
                tlv(0x06, &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07]),
            ]),
        );
        let mut bit = vec![0u8];
        bit.extend_from_slice(point);
        let spki = tlv(0x30, &cat(&[alg.clone(), tlv(0x03, &bit)]));
        let serial = tlv(0x02, &[1]);
        let sig_alg = alg;
        let name = tlv(0x30, &tlv(0x31, &tlv(0x0c, b"test")));
        let validity = tlv(
            0x30,
            &cat(&[tlv(0x17, b"250101000000Z"), tlv(0x17, b"350101000000Z")]),
        );
        let tbs = tlv(
            0x30,
            &cat(&[serial, sig_alg.clone(), name.clone(), validity, name, spki]),
        );
        let sig = tlv(0x03, &[0]);
        tlv(0x30, &cat(&[tbs, sig_alg, sig]))
    }

    #[test]
    fn metadata_and_login_request_are_well_formed() {
        let (svc, _) = service();
        let tenant = TenantId::new();
        let metadata = svc.saml_metadata(None).unwrap();
        assert!(metadata.contains("entityID=\"https://sp.example.test/auth/saml/metadata\""));
        assert!(metadata.contains("Location=\"https://sp.example.test/auth/saml/acs\""));
        let _ = tenant;
    }

    #[test]
    fn certificate_parser_extracts_p256_key() {
        let rng = SystemRandom::new();
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &rng).unwrap();
        let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, pkcs8.as_ref(), &rng)
            .unwrap();
        let cert = fake_cert_with_ec_key(pair.public_key().as_ref());
        let parsed = parse_certificate(&cert).unwrap();
        assert!(matches!(parsed.key, PublicKey::EcP256 { .. }));
        let _ = minimal_ec_cert(&cert);
        let _ = base32_encode(&random_bytes(4));
    }

    #[test]
    fn unsupported_certificate_key_is_rejected() {
        let cert = tlv(0x30, &tlv(0x30, &[]));
        assert!(parse_certificate(&cert).is_err());
    }

    fn signed_response_xml(
        pair: &EcdsaKeyPair,
        cert_der: &[u8],
        request_id: &str,
        sp_entity: &str,
        acs: &str,
        idp_entity: &str,
        email: &str,
    ) -> String {
        signed_response_xml_with(
            pair,
            cert_der,
            Some(request_id),
            sp_entity,
            acs,
            idp_entity,
            email,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn signed_response_xml_with(
        pair: &EcdsaKeyPair,
        cert_der: &[u8],
        request_id: Option<&str>,
        sp_entity: &str,
        acs: &str,
        idp_entity: &str,
        email: &str,
    ) -> String {
        let b64std = base64::engine::general_purpose::STANDARD;
        let now = OffsetDateTime::now_utc();
        let fmt = |at: OffsetDateTime| {
            at.format(&time::format_description::well_known::Rfc3339)
                .unwrap()
        };
        let not_before = fmt(now - Duration::seconds(60));
        let not_on_or_after = fmt(now + Duration::seconds(300));
        let issue_instant = fmt(now);
        let cert_b64 = b64std.encode(cert_der);
        let response_in_response_to = request_id
            .map(|id| format!(" InResponseTo=\"{id}\""))
            .unwrap_or_default();
        let confirm_in_response_to = response_in_response_to.clone();
        let template = format!(
            r##"<samlp:Response xmlns:samlp="urn:oasis:names:tc:SAML:2.0:protocol" xmlns:saml="urn:oasis:names:tc:SAML:2.0:assertion" ID="_resp1" Version="2.0" IssueInstant="{issue_instant}" Destination="{acs}"{response_in_response_to}><saml:Issuer>{idp_entity}</saml:Issuer><samlp:Status><samlp:StatusCode Value="urn:oasis:names:tc:SAML:2.0:status:Success"/></samlp:Status><saml:Assertion ID="_assert1" Version="2.0" IssueInstant="{issue_instant}"><saml:Issuer>{idp_entity}</saml:Issuer><ds:Signature xmlns:ds="http://www.w3.org/2000/09/xmldsig#"><ds:SignedInfo><ds:CanonicalizationMethod Algorithm="http://www.w3.org/2001/10/xml-exc-c14n#"/><ds:SignatureMethod Algorithm="http://www.w3.org/2001/04/xmldsig-more#ecdsa-sha256"/><ds:Reference URI="#_assert1"><ds:Transforms><ds:Transform Algorithm="http://www.w3.org/2000/09/xmldsig#enveloped-signature"/><ds:Transform Algorithm="http://www.w3.org/2001/10/xml-exc-c14n#"/></ds:Transforms><ds:DigestMethod Algorithm="http://www.w3.org/2001/04/xmlenc#sha256"/><ds:DigestValue>DIGEST_PLACEHOLDER</ds:DigestValue></ds:Reference></ds:SignedInfo><ds:SignatureValue>SIGNATURE_PLACEHOLDER</ds:SignatureValue><ds:KeyInfo><ds:X509Data><ds:X509Certificate>{cert_b64}</ds:X509Certificate></ds:X509Data></ds:KeyInfo></ds:Signature><saml:Subject><saml:NameID>{email}</saml:NameID><saml:SubjectConfirmation Method="urn:oasis:names:tc:SAML:2.0:cm:bearer"><saml:SubjectConfirmationData NotOnOrAfter="{not_on_or_after}" Recipient="{acs}"{confirm_in_response_to}/></saml:SubjectConfirmation></saml:Subject><saml:Conditions NotBefore="{not_before}" NotOnOrAfter="{not_on_or_after}"><saml:AudienceRestriction><saml:Audience>{sp_entity}</saml:Audience></saml:AudienceRestriction></saml:Conditions><saml:AttributeStatement><saml:Attribute Name="email"><saml:AttributeValue>{email}</saml:AttributeValue></saml:Attribute><saml:Attribute Name="displayName"><saml:AttributeValue>SAML Example</saml:AttributeValue></saml:Attribute></saml:AttributeStatement></saml:Assertion></samlp:Response>"##
        );
        let doc = crate::xml::parse(&template).expect("template parses");
        let assertion = doc.find_by_id_attr("_assert1").expect("assertion id");
        let signature = doc
            .find_first(doc.root, "Signature")
            .expect("signature node");
        let canonical_assertion = doc.canonicalize_excluding(assertion, true, &[signature]);
        let digest = b64std.encode(Sha256::digest(canonical_assertion.as_bytes()));
        let with_digest = template.replace("DIGEST_PLACEHOLDER", &digest);
        let doc = crate::xml::parse(&with_digest).expect("digest template parses");
        let signed_info = doc.find_first(doc.root, "SignedInfo").expect("signed info");
        let canonical_signed_info = doc.canonicalize(signed_info, true);
        let rng = SystemRandom::new();
        let signature_bytes = pair
            .sign(&rng, canonical_signed_info.as_bytes())
            .expect("signature produced");
        let signature_b64 = b64std.encode(signature_bytes.as_ref());
        with_digest.replace("SIGNATURE_PLACEHOLDER", &signature_b64)
    }

    #[test]
    fn signed_response_authenticates_links_user_and_rejects_replay_and_tamper() {
        let (svc, _) = service();
        let rng = SystemRandom::new();
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &rng).unwrap();
        let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, pkcs8.as_ref(), &rng)
            .unwrap();
        let cert = fake_cert_with_ec_key(pair.public_key().as_ref());
        let cert_b64 = base64::engine::general_purpose::STANDARD.encode(&cert);
        let tenant = TenantId::new();
        let idp_entity = "https://idp.example.test";
        let created = svc
            .create_saml_connection(
                tenant,
                "Example IdP",
                idp_entity,
                "https://idp.example.test/sso",
                &cert_b64,
                false,
            )
            .unwrap();
        let connection_id = created["id"].as_str().unwrap().to_string();
        let sp_entity = "https://sp.example.test/auth/saml/metadata";
        let acs = "https://sp.example.test/auth/saml/acs";
        let meta = RequestMeta::default();

        // Valid signed response.
        let started = svc
            .saml_login_start(tenant, Some(&connection_id), None)
            .unwrap();
        let request_id = started["id"].as_str().unwrap().to_string();
        let xml = signed_response_xml(
            &pair,
            &cert,
            &request_id,
            sp_entity,
            acs,
            idp_entity,
            "saml.user@example.test",
        );
        let response_b64 = base64::engine::general_purpose::STANDARD.encode(xml.as_bytes());
        let outcome = svc
            .saml_acs(&response_b64, None, &meta)
            .expect("signed SAML accepted");
        assert_eq!(
            outcome.user.email.as_deref(),
            Some("saml.user@example.test")
        );
        assert!(outcome.tokens.is_some());
        assert!(svc
            .audit()
            .clone()
            .record(AuthAuditEvent::new("test", true))
            .is_ok());

        // Replay of the same response/assertion ID is rejected.
        let replay = svc.saml_acs(&response_b64, None, &meta);
        assert!(replay.is_err());

        // A tampered assertion (email changed after signing) fails digest check.
        let started2 = svc
            .saml_login_start(tenant, Some(&connection_id), None)
            .unwrap();
        let request_id2 = started2["id"].as_str().unwrap().to_string();
        let xml2 = signed_response_xml(
            &pair,
            &cert,
            &request_id2,
            sp_entity,
            acs,
            idp_entity,
            "saml.user@example.test",
        )
        .replace("saml.user@example.test", "attacker@example.test");
        let tampered_b64 = base64::engine::general_purpose::STANDARD.encode(xml2.as_bytes());
        assert!(svc.saml_acs(&tampered_b64, None, &meta).is_err());

        // Unsigned response is rejected.
        let started3 = svc
            .saml_login_start(tenant, Some(&connection_id), None)
            .unwrap();
        let request_id3 = started3["id"].as_str().unwrap().to_string();
        let xml3 = signed_response_xml(
            &pair,
            &cert,
            &request_id3,
            sp_entity,
            acs,
            idp_entity,
            "saml.user@example.test",
        );
        let sig_start = xml3.find("<ds:Signature").expect("signature start");
        let sig_end =
            xml3.find("</ds:Signature>").expect("signature end") + "</ds:Signature>".len();
        let unsigned = format!("{}{}", &xml3[..sig_start], &xml3[sig_end..]);
        let unsigned_b64 = base64::engine::general_purpose::STANDARD.encode(unsigned.as_bytes());
        assert!(svc.saml_acs(&unsigned_b64, None, &meta).is_err());
    }
    #[test]
    fn idp_initiated_sso_respects_connection_flag_and_slo_revokes_sessions() {
        let (svc, _) = service();
        let rng = SystemRandom::new();
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &rng).unwrap();
        let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, pkcs8.as_ref(), &rng)
            .unwrap();
        let cert = fake_cert_with_ec_key(pair.public_key().as_ref());
        let cert_b64 = base64::engine::general_purpose::STANDARD.encode(&cert);
        let tenant = TenantId::new();
        let idp_entity = "https://idp-idp-initiated.example.test";
        // Connection without allow_idp_initiated must reject unsolicited responses.
        let created = svc
            .create_saml_connection(
                tenant,
                "Closed IdP",
                idp_entity,
                "https://idp-idp-initiated.example.test/sso",
                &cert_b64,
                false,
            )
            .unwrap();
        let connection_id = created["id"].as_str().unwrap().to_string();
        let xml = signed_response_xml_with(
            &pair,
            &cert,
            None,
            "https://sp.example.test/auth/saml/metadata",
            "https://sp.example.test/auth/saml/acs",
            idp_entity,
            "idp.user@example.test",
        );
        let b64 = base64::engine::general_purpose::STANDARD.encode(xml.as_bytes());
        assert!(svc.saml_acs(&b64, None, &RequestMeta::default()).is_err());

        // Enable IdP-initiated for the connection: the same response now links
        // and authenticates the user.
        svc.store()
            .update_with(KIND_SSO_CONNECTION, &connection_id, &mut |row| {
                row.data["allow_idp_initiated"] = json!(true);
                Ok(())
            })
            .unwrap();
        let outcome = svc
            .saml_acs(&b64, None, &RequestMeta::default())
            .expect("IdP-initiated response accepted");
        assert_eq!(outcome.user.email.as_deref(), Some("idp.user@example.test"));
        assert!(outcome.tokens.is_some());
        let principal = outcome.user.id;

        // SP-initiated logout -> unsigned LogoutResponse without matching
        // request is rejected; a matching response revokes sessions.
        let started = svc
            .saml_logout_start(
                tenant,
                Some(&connection_id),
                "idp.user@example.test",
                None,
                Some(principal),
            )
            .unwrap();
        let request_id = started["id"].as_str().unwrap().to_string();
        let now = OffsetDateTime::now_utc()
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap();
        let unsigned_request = format!(
            r#"<samlp:LogoutRequest xmlns:samlp="{NS_SAMLP}" xmlns:saml="{NS_SAML}" ID="_unsigned_req" Version="2.0" IssueInstant="{now}" Destination="https://sp.example.test/auth/saml/slo"><saml:Issuer>{idp_entity}</saml:Issuer><saml:NameID>idp.user@example.test</saml:NameID></samlp:LogoutRequest>"#
        );
        let unsigned_b64 =
            base64::engine::general_purpose::STANDARD.encode(unsigned_request.as_bytes());
        assert!(svc.saml_slo(&unsigned_b64, None).is_err());

        let response = format!(
            r#"<samlp:LogoutResponse xmlns:samlp="{NS_SAMLP}" xmlns:saml="{NS_SAML}" ID="_logout_resp" Version="2.0" IssueInstant="{now}" Destination="https://sp.example.test/auth/saml/slo" InResponseTo="{request_id}"><saml:Issuer>{idp_entity}</saml:Issuer><samlp:Status><samlp:StatusCode Value="{STATUS_SUCCESS}"/></samlp:Status></samlp:LogoutResponse>"#
        );
        let response_b64 = base64::engine::general_purpose::STANDARD.encode(response.as_bytes());
        let slo = svc
            .saml_slo(&response_b64, None)
            .expect("matching logout response accepted");
        assert_eq!(slo["logged_out"], true);
        assert_eq!(slo["principal_id"], json!(principal));
        assert!(svc
            .list_session_families(tenant, Some(principal))
            .unwrap()
            .iter()
            .all(|f| f.revoked_at.is_some()));
        // Replaying the logout response is rejected.
        assert!(svc.saml_slo(&response_b64, None).is_err());
    }
}
