//! SCIM 2.0 provisioning server: Users and Groups lifecycle, filter parsing,
//! PATCH semantics, pagination and tenant-bound bearer tokens.

use eghil_foundation::{AppError, MembershipId, PrincipalId, TenantId};
use eghil_identity::{
    Credential, CredentialKind, CredentialValue, Membership, MembershipStatus, Principal,
    PrincipalStatus,
};
use serde_json::{json, Map, Value};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::audit::AuthAuditEvent;
use crate::error::invalid_token;
use crate::mfa::{random_token, sha256_hex};
use crate::service::{
    AuthService, KIND_PROFILE, KIND_SCIM_GROUP, KIND_SCIM_MAPPING, KIND_SCIM_TOKEN,
};
use crate::store::AuthRecord;

const SCHEMA_USER: &str = "urn:ietf:params:scim:schemas:core:2.0:User";
const SCHEMA_GROUP: &str = "urn:ietf:params:scim:schemas:core:2.0:Group";
const SCHEMA_LIST: &str = "urn:ietf:params:scim:api:messages:2.0:ListResponse";
const SCHEMA_ERROR: &str = "urn:ietf:params:scim:api:messages:2.0:Error";
const SCHEMA_PATCH: &str = "urn:ietf:params:scim:api:messages:2.0:PatchOp";
const BULK_RESPONSE: &str = "urn:ietf:params:scim:api:messages:2.0:BulkResponse";

#[derive(Debug, Clone, PartialEq)]
pub enum ScimFilter {
    And(Box<ScimFilter>, Box<ScimFilter>),
    Or(Box<ScimFilter>, Box<ScimFilter>),
    Cmp {
        attr: String,
        op: FilterOp,
        value: Option<Value>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FilterOp {
    Eq,
    Ne,
    Co,
    Sw,
    Ew,
    Pr,
    Gt,
    Ge,
    Lt,
    Le,
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Word(String),
    Str(String),
    LParen,
    RParen,
}

fn tokenize_filter(input: &str) -> Result<Vec<Token>, AppError> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        match ch {
            '(' => {
                tokens.push(Token::LParen);
                i += 1;
            }
            ')' => {
                tokens.push(Token::RParen);
                i += 1;
            }
            '"' => {
                i += 1;
                let mut out = String::new();
                let mut closed = false;
                while i < chars.len() {
                    match chars[i] {
                        '\\' if i + 1 < chars.len() => {
                            out.push(chars[i + 1]);
                            i += 2;
                        }
                        '"' => {
                            i += 1;
                            closed = true;
                            break;
                        }
                        c => {
                            out.push(c);
                            i += 1;
                        }
                    }
                }
                if !closed || out.len() > 1024 {
                    return Err(AppError::validation("unterminated SCIM filter string"));
                }
                tokens.push(Token::Str(out));
            }
            c if c.is_ascii_alphanumeric()
                || matches!(c, '.' | '_' | '-' | ':' | '[' | ']')
                || c == '$' =>
            {
                let start = i;
                while i < chars.len()
                    && (chars[i].is_ascii_alphanumeric()
                        || matches!(chars[i], '.' | '_' | '-' | ':' | '[' | ']' | '$'))
                {
                    i += 1;
                }
                tokens.push(Token::Word(chars[start..i].iter().collect()));
            }
            _ => return Err(AppError::validation("unsupported character in SCIM filter")),
        }
    }
    Ok(tokens)
}

pub fn parse_filter(input: &str) -> Result<ScimFilter, AppError> {
    if input.trim().is_empty() {
        return Err(AppError::validation("SCIM filter is empty"));
    }
    tokenize_filter(input).and_then(|tokens| {
        let mut parser = FilterParser { tokens, pos: 0 };
        let filter = parser.parse_or()?;
        if parser.pos != parser.tokens.len() {
            return Err(AppError::validation("unexpected token in SCIM filter"));
        }
        Ok(filter)
    })
}

struct FilterParser {
    tokens: Vec<Token>,
    pos: usize,
}

impl FilterParser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.pos).cloned();
        if token.is_some() {
            self.pos += 1;
        }
        token
    }

    fn parse_or(&mut self) -> Result<ScimFilter, AppError> {
        let mut left = self.parse_and()?;
        while matches!(self.peek(), Some(Token::Word(word)) if word.eq_ignore_ascii_case("or")) {
            self.next();
            let right = self.parse_and()?;
            left = ScimFilter::Or(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<ScimFilter, AppError> {
        let mut left = self.parse_primary()?;
        while matches!(self.peek(), Some(Token::Word(word)) if word.eq_ignore_ascii_case("and")) {
            self.next();
            let right = self.parse_primary()?;
            left = ScimFilter::And(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_primary(&mut self) -> Result<ScimFilter, AppError> {
        if let Some(Token::LParen) = self.peek() {
            self.next();
            let inner = self.parse_or()?;
            if !matches!(self.next(), Some(Token::RParen)) {
                return Err(AppError::validation(
                    "unbalanced parentheses in SCIM filter",
                ));
            }
            return Ok(inner);
        }
        let attr = match self.next() {
            Some(Token::Word(word)) => word,
            _ => return Err(AppError::validation("SCIM filter expects an attribute")),
        };
        if attr.len() > 128 || attr.chars().any(char::is_control) {
            return Err(AppError::validation("invalid SCIM filter attribute"));
        }
        let op = match self.next() {
            Some(Token::Word(op)) => match op.to_ascii_lowercase().as_str() {
                "eq" => FilterOp::Eq,
                "ne" => FilterOp::Ne,
                "co" => FilterOp::Co,
                "sw" => FilterOp::Sw,
                "ew" => FilterOp::Ew,
                "pr" => FilterOp::Pr,
                "gt" => FilterOp::Gt,
                "ge" => FilterOp::Ge,
                "lt" => FilterOp::Lt,
                "le" => FilterOp::Le,
                _ => return Err(AppError::validation("unsupported SCIM filter operator")),
            },
            _ => return Err(AppError::validation("SCIM filter expects an operator")),
        };
        if op == FilterOp::Pr {
            return Ok(ScimFilter::Cmp {
                attr,
                op,
                value: None,
            });
        }
        let value = match self.next() {
            Some(Token::Str(value)) => Value::String(value),
            Some(Token::Word(word)) => match word.to_ascii_lowercase().as_str() {
                "true" => Value::Bool(true),
                "false" => Value::Bool(false),
                "null" => Value::Null,
                _ => word
                    .parse::<i64>()
                    .map(Value::from)
                    .unwrap_or(Value::String(word)),
            },
            _ => {
                return Err(AppError::validation(
                    "SCIM filter expects a comparator value",
                ))
            }
        };
        Ok(ScimFilter::Cmp {
            attr,
            op,
            value: Some(value),
        })
    }
}

fn resolve_path<'a>(value: &'a Value, path: &str) -> Vec<&'a Value> {
    let mut current = vec![value];
    for segment in path.split('.') {
        let segment = segment.split('[').next().unwrap_or(segment);
        let mut next = Vec::new();
        for item in current {
            match item {
                Value::Array(items) => {
                    for element in items {
                        if let Some(found) = element.get(segment) {
                            next.push(found);
                        }
                    }
                }
                Value::Object(map) => {
                    if let Some(found) = map.get(segment) {
                        if let Value::Array(items) = found {
                            next.extend(items.iter());
                        } else {
                            next.push(found);
                        }
                    }
                }
                _ => {}
            }
        }
        current = next;
    }
    current
}

fn compare_values(left: &Value, op: FilterOp, right: &Value) -> bool {
    match op {
        FilterOp::Pr => !left.is_null() && left.as_str().is_none_or(|s| !s.is_empty()),
        FilterOp::Eq | FilterOp::Ne => {
            let equal = match (left, right) {
                (Value::Bool(a), Value::Bool(b)) => a == b,
                (Value::Number(a), Value::Number(b)) => a == b,
                (Value::String(a), Value::String(b)) => a.eq_ignore_ascii_case(b),
                (Value::String(a), Value::Bool(b)) => a.eq_ignore_ascii_case(&b.to_string()),
                (Value::Bool(a), Value::String(b)) => a.to_string().eq_ignore_ascii_case(b),
                (Value::Null, Value::Null) => true,
                _ => false,
            };
            if op == FilterOp::Eq {
                equal
            } else {
                !equal
            }
        }
        FilterOp::Co | FilterOp::Sw | FilterOp::Ew => {
            let Some(left_s) = left.as_str() else {
                return false;
            };
            let Some(right_s) = right.as_str() else {
                return false;
            };
            let l = left_s.to_ascii_lowercase();
            let r = right_s.to_ascii_lowercase();
            match op {
                FilterOp::Co => l.contains(&r),
                FilterOp::Sw => l.starts_with(&r),
                FilterOp::Ew => l.ends_with(&r),
                _ => false,
            }
        }
        FilterOp::Gt | FilterOp::Ge | FilterOp::Lt | FilterOp::Le => {
            let (Some(l), Some(r)) = (left.as_i64(), right.as_i64()) else {
                return false;
            };
            match op {
                FilterOp::Gt => l > r,
                FilterOp::Ge => l >= r,
                FilterOp::Lt => l < r,
                FilterOp::Le => l <= r,
                _ => false,
            }
        }
    }
}

pub fn matches_filter(resource: &Value, filter: &ScimFilter) -> bool {
    match filter {
        ScimFilter::And(a, b) => matches_filter(resource, a) && matches_filter(resource, b),
        ScimFilter::Or(a, b) => matches_filter(resource, a) || matches_filter(resource, b),
        ScimFilter::Cmp { attr, op, value } => {
            let values = resolve_path(resource, attr);
            if values.is_empty() {
                return *op == FilterOp::Ne;
            }
            if *op == FilterOp::Pr {
                return values.iter().any(|v| compare_values(v, *op, &Value::Null));
            }
            let Some(right) = value else { return false };
            values.iter().any(|left| compare_values(left, *op, right))
        }
    }
}

impl AuthService {
    // ------------------------------------------------------------ tokens

    pub fn create_scim_token(
        &self,
        tenant: TenantId,
        description: &str,
    ) -> Result<(Uuid, String), AppError> {
        let description = description.trim();
        if description.len() > 160 || description.chars().any(char::is_control) {
            return Err(AppError::validation("SCIM token description is invalid"));
        }
        let id = Uuid::now_v7();
        let token = format!("scim_{}", random_token(32));
        let now = self.now();
        let record = AuthRecord::new(
            KIND_SCIM_TOKEN,
            sha256_hex(&token),
            json!({
                "id": id,
                "tenant_id": tenant,
                "description": description,
                "created_at": now.unix_timestamp(),
                "revoked_at": Value::Null,
            }),
            now,
        )
        .tenant(tenant);
        self.store().insert(record)?;
        self.record_audit(
            AuthAuditEvent::new("auth.scim.token_created", true)
                .tenant(tenant)
                .meta(json!({ "token_id": id })),
        );
        Ok((id, token))
    }

    pub fn authenticate_scim_token(&self, token: &str) -> Result<TenantId, AppError> {
        if token.len() < 16 || token.len() > 512 {
            return Err(invalid_token());
        }
        let record = self
            .store()
            .get(KIND_SCIM_TOKEN, &sha256_hex(token))?
            .ok_or_else(invalid_token)?;
        if record
            .data
            .get("revoked_at")
            .is_some_and(|value| !value.is_null())
        {
            return Err(invalid_token());
        }
        serde_json::from_value(
            record
                .data
                .get("tenant_id")
                .cloned()
                .ok_or_else(invalid_token)?,
        )
        .map_err(|_| invalid_token())
    }

    pub fn revoke_scim_token(&self, tenant: TenantId, id: Uuid) -> Result<(), AppError> {
        let records = self.store().list(KIND_SCIM_TOKEN, Some(tenant), None)?;
        for record in records {
            if record.data.get("id").and_then(Value::as_str) == Some(&id.to_string()) {
                self.store()
                    .update_with(KIND_SCIM_TOKEN, &record.key, &mut |row| {
                        row.data["revoked_at"] = json!(self.now().unix_timestamp());
                        Ok(())
                    })?;
                return Ok(());
            }
        }
        Err(AppError::not_found("SCIM token"))
    }

    // ------------------------------------------------------- discovery docs

    pub fn scim_service_provider_config(&self) -> Value {
        json!({
            "schemas": ["urn:ietf:params:scim:schemas:core:2.0:ServiceProviderConfig"],
            "patch": { "supported": true },
            "bulk": { "supported": true, "maxOperations": 100, "maxPayloadSize": 1048576 },
            "filter": { "supported": true, "maxResults": 100 },
            "changePassword": { "supported": true },
            "sort": { "supported": false },
            "etag": { "supported": false },
            "authenticationSchemes": [{
                "type": "oauthbearertoken",
                "name": "Bearer Token",
                "description": "Tenant-scoped SCIM bearer token"
            }],
            "meta": { "resourceType": "ServiceProviderConfig", "location": format!("{}/scim/v2/ServiceProviderConfig", self.config().base_url.trim_end_matches('/')) }
        })
    }

    pub fn scim_schemas(&self) -> Value {
        json!({
            "schemas": [SCHEMA_LIST],
            "totalResults": 2,
            "startIndex": 1,
            "itemsPerPage": 2,
            "Resources": [
                { "id": SCHEMA_USER, "name": "User", "description": "SCIM 2.0 User" },
                { "id": SCHEMA_GROUP, "name": "Group", "description": "SCIM 2.0 Group" }
            ]
        })
    }

    pub fn scim_resource_types(&self) -> Value {
        let base = self.config().base_url.trim_end_matches('/');
        json!({
            "schemas": [SCHEMA_LIST],
            "totalResults": 2,
            "startIndex": 1,
            "itemsPerPage": 2,
            "Resources": [
                { "id": "User", "name": "User", "endpoint": "/Users", "schema": SCHEMA_USER, "meta": { "resourceType": "ResourceType", "location": format!("{base}/scim/v2/ResourceTypes/User") } },
                { "id": "Group", "name": "Group", "endpoint": "/Groups", "schema": SCHEMA_GROUP, "meta": { "resourceType": "ResourceType", "location": format!("{base}/scim/v2/ResourceTypes/Group") } }
            ]
        })
    }

    // --------------------------------------------------------------- users

    fn scim_external_id(&self, tenant: TenantId, principal_id: PrincipalId) -> Option<String> {
        self.store()
            .get(KIND_SCIM_MAPPING, &format!("user:{tenant}:{principal_id}"))
            .ok()
            .flatten()
            .and_then(|record| {
                record
                    .data
                    .get("external_id")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
    }

    fn scim_profile(&self, principal_id: PrincipalId) -> Value {
        self.store()
            .get(KIND_PROFILE, &principal_id.to_string())
            .ok()
            .flatten()
            .map(|record| record.data)
            .unwrap_or(Value::Null)
    }

    fn user_resource(&self, tenant: TenantId, principal: &eghil_identity::Principal) -> Value {
        let profile = self.scim_profile(principal.id);
        let display = profile
            .get("displayName")
            .or_else(|| profile.get("name"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let mut name = Map::new();
        if let Some(given) = profile.get("givenName").and_then(Value::as_str) {
            name.insert("givenName".into(), json!(given));
        }
        if let Some(family) = profile.get("familyName").and_then(Value::as_str) {
            name.insert("familyName".into(), json!(family));
        }
        if !display.is_empty() {
            name.insert("formatted".into(), json!(display));
        }
        let base = self.config().base_url.trim_end_matches('/');
        let mut resource = json!({
            "schemas": [SCHEMA_USER],
            "id": principal.id.to_string(),
            "userName": principal.email.clone().or(principal.phone.clone()).unwrap_or_else(|| principal.id.to_string()),
            "displayName": if display.is_empty() { Value::Null } else { json!(display) },
            "active": principal.status == PrincipalStatus::Active,
            "emails": principal.email.as_ref().map(|email| json!([{ "value": email, "type": "work", "primary": true }])).unwrap_or_else(|| json!([])),
            "phoneNumbers": principal.phone.as_ref().map(|phone| json!([{ "value": phone, "type": "mobile", "primary": true }])).unwrap_or_else(|| json!([])),
            "meta": {
                "resourceType": "User",
                "created": principal.created_at.format(&time::format_description::well_known::Rfc3339).unwrap_or_default(),
                "lastModified": principal.created_at.format(&time::format_description::well_known::Rfc3339).unwrap_or_default(),
                "location": format!("{base}/scim/v2/Users/{}", principal.id),
            }
        });
        if !name.is_empty() {
            resource["name"] = Value::Object(name);
        } else {
            resource["name"] = json!({});
        }
        if let Some(external_id) = self.scim_external_id(tenant, principal.id) {
            resource["externalId"] = json!(external_id);
        }
        resource
    }

    fn tenant_users(&self, tenant: TenantId) -> Result<Vec<eghil_identity::Principal>, AppError> {
        let mut out = Vec::new();
        for principal in self.principals().list_all()? {
            if principal.status != PrincipalStatus::Deleted
                && self
                    .memberships()
                    .find(principal.id, tenant)?
                    .is_some_and(|membership| membership.status != MembershipStatus::Revoked)
            {
                out.push(principal);
            }
        }
        out.sort_by_key(|principal| principal.created_at);
        Ok(out)
    }

    pub fn scim_list_users(
        &self,
        tenant: TenantId,
        filter: Option<&str>,
        start_index: Option<usize>,
        count: Option<usize>,
    ) -> Result<Value, AppError> {
        let parsed = filter.map(parse_filter).transpose()?;
        let resources: Vec<Value> = self
            .tenant_users(tenant)?
            .iter()
            .map(|principal| self.user_resource(tenant, principal))
            .filter(|resource| parsed.as_ref().is_none_or(|f| matches_filter(resource, f)))
            .collect();
        Ok(paginate_scim(resources, start_index, count))
    }

    fn scim_visible_user(
        &self,
        tenant: TenantId,
        id: PrincipalId,
    ) -> Result<eghil_identity::Principal, AppError> {
        let principal = self
            .principals()
            .by_id(id)?
            .filter(|principal| principal.status != PrincipalStatus::Deleted)
            .filter(|_| {
                self.memberships()
                    .find(id, tenant)
                    .ok()
                    .flatten()
                    .is_some_and(|membership| membership.status != MembershipStatus::Revoked)
            })
            .ok_or_else(|| AppError::not_found("SCIM user"))?;
        Ok(principal)
    }

    pub fn scim_get_user(&self, tenant: TenantId, id: PrincipalId) -> Result<Value, AppError> {
        let principal = self.scim_visible_user(tenant, id)?;
        Ok(self.user_resource(tenant, &principal))
    }

    pub fn scim_create_user(&self, tenant: TenantId, body: &Value) -> Result<Value, AppError> {
        let fields = ScimUserFields::from_resource(body, self)?;
        let now = self.now();
        if let Some(email) = &fields.email {
            if self.principals().by_email(email)?.is_some() {
                return Err(AppError::conflict("userName already exists"));
            }
        }
        if let Some(phone) = &fields.phone {
            if self.principals().by_phone(phone)?.is_some() {
                return Err(AppError::conflict("userName already exists"));
            }
        }
        let principal = self.principals().create(Principal {
            id: PrincipalId::new(),
            status: if fields.active {
                PrincipalStatus::Active
            } else {
                PrincipalStatus::Suspended
            },
            email: fields.email.clone(),
            phone: fields.phone.clone(),
            email_verified_at: None,
            created_at: now,
        })?;
        self.memberships().grant(Membership {
            id: MembershipId::new(),
            principal_id: principal.id,
            tenant_id: tenant,
            status: if fields.active {
                MembershipStatus::Active
            } else {
                MembershipStatus::Suspended
            },
            joined_at: now,
        })?;
        if let Some(password) = &fields.password {
            let personal = self.password_personal_info(Some(&principal));
            self.validate_password_with_policy(password, Some(tenant), &personal)?;
            let hash = self.hash_password_value(password)?;
            self.credentials().create(Credential {
                id: Uuid::now_v7(),
                principal_id: principal.id,
                kind: CredentialKind::PasswordArgon2,
                secret_hash: CredentialValue::new(hash),
                created_at: now,
                expires_at: None,
            })?;
            self.record_password_history(principal.id, None, Some(tenant))?;
        }
        let profile = fields.to_profile();
        self.store().insert(
            AuthRecord::new(KIND_PROFILE, principal.id.to_string(), profile, now)
                .tenant(tenant)
                .principal(principal.id),
        )?;
        if let Some(external_id) = &fields.external_id {
            self.store().insert(
                AuthRecord::new(
                    KIND_SCIM_MAPPING,
                    format!("user:{tenant}:{}", principal.id),
                    json!({ "external_id": external_id, "tenant_id": tenant, "principal_id": principal.id }),
                    now,
                )
                .tenant(tenant)
                .principal(principal.id),
            )?;
        }
        self.record_audit(
            AuthAuditEvent::new("auth.scim.user_created", true)
                .principal(principal.id)
                .tenant(tenant),
        );
        Ok(self.user_resource(tenant, &principal))
    }

    pub fn scim_replace_user(
        &self,
        tenant: TenantId,
        id: PrincipalId,
        body: &Value,
    ) -> Result<Value, AppError> {
        self.scim_apply_update(tenant, id, body, false)
    }

    pub fn scim_patch_user(
        &self,
        tenant: TenantId,
        id: PrincipalId,
        body: &Value,
    ) -> Result<Value, AppError> {
        let operations = body
            .get("Operations")
            .and_then(Value::as_array)
            .ok_or_else(|| AppError::validation("SCIM PATCH requires Operations"))?;
        if operations.len() > 64 {
            return Err(AppError::validation("too many SCIM PATCH operations"));
        }
        let principal = self.scim_visible_user(tenant, id)?;
        let mut current = self.user_resource(tenant, &principal);
        for operation in operations {
            let op = operation
                .get("op")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_ascii_lowercase();
            let path = operation.get("path").and_then(Value::as_str).unwrap_or("");
            let value = operation.get("value").cloned().unwrap_or(Value::Null);
            match op.as_str() {
                "add" | "replace" => apply_scim_patch(&mut current, path, &value)?,
                "remove" => match path {
                    "active" => current["active"] = json!(false),
                    "emails" | "emails.value" => current["emails"] = json!([]),
                    "phoneNumbers" | "phoneNumbers.value" => current["phoneNumbers"] = json!([]),
                    "name.givenName" | "name.familyName" | "name.formatted" => {
                        if let Some(obj) = current.get_mut("name").and_then(Value::as_object_mut) {
                            obj.remove(path.trim_start_matches("name."));
                        }
                    }
                    "displayName" => current["displayName"] = Value::Null,
                    "externalId" => {
                        current.as_object_mut().map(|o| o.remove("externalId"));
                    }
                    _ => {}
                },
                _ => return Err(AppError::validation("unsupported SCIM PATCH op")),
            }
        }
        self.scim_apply_update(tenant, id, &current, true)
    }

    fn scim_apply_update(
        &self,
        tenant: TenantId,
        id: PrincipalId,
        body: &Value,
        _partial: bool,
    ) -> Result<Value, AppError> {
        let fields = ScimUserFields::from_resource(body, self)?;
        let principal = self.scim_visible_user(tenant, id)?;
        if let Some(email) = &fields.email {
            if principal.email.as_deref() != Some(email.as_str()) {
                if let Some(other) = self.principals().by_email(email)? {
                    if other.id != id {
                        return Err(AppError::conflict("userName already exists"));
                    }
                }
            }
        }
        if let Some(phone) = &fields.phone {
            if principal.phone.as_deref() != Some(phone.as_str()) {
                if let Some(other) = self.principals().by_phone(phone)? {
                    if other.id != id {
                        return Err(AppError::conflict("userName already exists"));
                    }
                }
            }
        }
        self.principals()
            .update_contact(id, fields.email.as_deref(), fields.phone.as_deref())?;
        if let Some(password) = &fields.password {
            let personal = self.password_personal_info(Some(&principal));
            self.validate_password_with_policy(password, Some(tenant), &personal)?;
            let policy = self.password_policy(Some(tenant));
            self.check_password_history(id, &policy, password)?;
            let old_hash = self
                .credentials()
                .password_for(id)?
                .map(|credential| credential.secret_hash.expose().to_string());
            let hash = self.hash_password_value(password)?;
            if self.credentials().password_for(id)?.is_some() {
                self.credentials()
                    .replace_password_hash(id, CredentialValue::new(hash))?;
            } else {
                self.credentials().create(Credential {
                    id: Uuid::now_v7(),
                    principal_id: id,
                    kind: CredentialKind::PasswordArgon2,
                    secret_hash: CredentialValue::new(hash),
                    created_at: self.now(),
                    expires_at: None,
                })?;
            }
            self.record_password_history(id, old_hash.as_deref(), Some(tenant))?;
        }
        let status = if fields.active {
            PrincipalStatus::Active
        } else {
            PrincipalStatus::Suspended
        };
        self.principals().update_status(id, status)?;
        self.memberships().update_status(
            self.memberships()
                .find(id, tenant)?
                .ok_or_else(|| AppError::not_found("membership"))?
                .id,
            if fields.active {
                MembershipStatus::Active
            } else {
                MembershipStatus::Suspended
            },
        )?;
        if !fields.active {
            self.logout_all(id)?;
        }
        let key = id.to_string();
        let profile = fields.to_profile();
        if self.store().get(KIND_PROFILE, &key)?.is_some() {
            self.store().update_with(KIND_PROFILE, &key, &mut |row| {
                row.data = profile.clone();
                Ok(())
            })?;
        } else {
            self.store().insert(
                AuthRecord::new(KIND_PROFILE, key, profile, self.now())
                    .tenant(tenant)
                    .principal(id),
            )?;
        }
        let mapping_key = format!("user:{tenant}:{id}");
        if let Some(external_id) = &fields.external_id {
            if self.store().get(KIND_SCIM_MAPPING, &mapping_key)?.is_some() {
                self.store()
                    .update_with(KIND_SCIM_MAPPING, &mapping_key, &mut |row| {
                        row.data["external_id"] = json!(external_id);
                        Ok(())
                    })?;
            } else {
                self.store().insert(
                    AuthRecord::new(
                        KIND_SCIM_MAPPING,
                        mapping_key,
                        json!({ "external_id": external_id, "tenant_id": tenant, "principal_id": id }),
                        self.now(),
                    )
                    .tenant(tenant)
                    .principal(id),
                )?;
            }
        }
        let fresh = self
            .principals()
            .by_id(id)?
            .ok_or_else(|| AppError::not_found("SCIM user"))?;
        self.record_audit(
            AuthAuditEvent::new("auth.scim.user_updated", true)
                .principal(id)
                .tenant(tenant),
        );
        Ok(self.user_resource(tenant, &fresh))
    }

    pub fn scim_delete_user(&self, tenant: TenantId, id: PrincipalId) -> Result<(), AppError> {
        let principal = self.scim_visible_user(tenant, id)?;
        if let Some(membership) = self.memberships().find(principal.id, tenant)? {
            self.memberships()
                .update_status(membership.id, MembershipStatus::Revoked)?;
        }
        self.principals()
            .update_status(id, PrincipalStatus::Deleted)?;
        self.logout_all(id)?;
        self.record_audit(
            AuthAuditEvent::new("auth.scim.user_deleted", true)
                .principal(id)
                .tenant(tenant),
        );
        Ok(())
    }

    // -------------------------------------------------------------- groups

    fn group_key(tenant: TenantId, id: &str) -> String {
        format!("{tenant}:{id}")
    }

    fn group_resource(&self, tenant: TenantId, id: &str, data: &Value) -> Value {
        let base = self.config().base_url.trim_end_matches('/');
        let members: Vec<Value> = data
            .get("members")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|value| {
                        let id = value.as_str()?;
                        let display = Uuid::parse_str(id)
                            .ok()
                            .and_then(|uuid| self.principals().by_id(PrincipalId::from_uuid(uuid)).ok().flatten())
                            .and_then(|p| p.email.or(p.phone))
                            .unwrap_or_else(|| id.to_string());
                        Some(json!({ "value": id, "display": display, "$ref": format!("{base}/scim/v2/Users/{id}") }))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut resource = json!({
            "schemas": [SCHEMA_GROUP],
            "id": id,
            "displayName": data.get("display_name").cloned().unwrap_or(json!("")),
            "members": members,
            "meta": {
                "resourceType": "Group",
                "created": data.get("created_at").and_then(Value::as_i64).and_then(|s| OffsetDateTime::from_unix_timestamp(s).ok()).and_then(|t| t.format(&time::format_description::well_known::Rfc3339).ok()).unwrap_or_default(),
                "lastModified": data.get("updated_at").and_then(Value::as_i64).and_then(|s| OffsetDateTime::from_unix_timestamp(s).ok()).and_then(|t| t.format(&time::format_description::well_known::Rfc3339).ok()).unwrap_or_default(),
                "location": format!("{base}/scim/v2/Groups/{id}"),
            }
        });
        if let Some(external_id) = data.get("external_id").and_then(Value::as_str) {
            resource["externalId"] = json!(external_id);
        }
        let _ = tenant;
        resource
    }

    pub fn scim_list_groups(
        &self,
        tenant: TenantId,
        filter: Option<&str>,
        start_index: Option<usize>,
        count: Option<usize>,
    ) -> Result<Value, AppError> {
        let parsed = filter.map(parse_filter).transpose()?;
        let resources: Vec<Value> = self
            .store()
            .list(KIND_SCIM_GROUP, Some(tenant), None)?
            .into_iter()
            .map(|record| {
                let id = record
                    .data
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                self.group_resource(tenant, &id, &record.data)
            })
            .filter(|resource| parsed.as_ref().is_none_or(|f| matches_filter(resource, f)))
            .collect();
        Ok(paginate_scim(resources, start_index, count))
    }

    pub fn scim_get_group(&self, tenant: TenantId, id: &str) -> Result<Value, AppError> {
        let record = self
            .store()
            .get(KIND_SCIM_GROUP, &Self::group_key(tenant, id))?
            .filter(|record| record.tenant_id == Some(tenant))
            .ok_or_else(|| AppError::not_found("SCIM group"))?;
        Ok(self.group_resource(tenant, id, &record.data))
    }

    pub fn scim_create_group(&self, tenant: TenantId, body: &Value) -> Result<Value, AppError> {
        let display_name = body
            .get("displayName")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty() && value.len() <= 160)
            .ok_or_else(|| AppError::validation("displayName is required"))?;
        let members = parse_members(body.get("members"))?;
        let now = self.now();
        let id = Uuid::now_v7().to_string();
        let data = json!({
            "id": id,
            "tenant_id": tenant,
            "display_name": display_name,
            "external_id": body.get("externalId").and_then(Value::as_str),
            "members": members,
            "created_at": now.unix_timestamp(),
            "updated_at": now.unix_timestamp(),
        });
        self.store().insert(
            AuthRecord::new(
                KIND_SCIM_GROUP,
                Self::group_key(tenant, &id),
                data.clone(),
                now,
            )
            .tenant(tenant),
        )?;
        self.record_audit(
            AuthAuditEvent::new("auth.scim.group_created", true)
                .tenant(tenant)
                .meta(json!({ "group_id": id })),
        );
        Ok(self.group_resource(tenant, &id, &data))
    }

    pub fn scim_replace_group(
        &self,
        tenant: TenantId,
        id: &str,
        body: &Value,
    ) -> Result<Value, AppError> {
        let record = self
            .store()
            .get(KIND_SCIM_GROUP, &Self::group_key(tenant, id))?
            .filter(|record| record.tenant_id == Some(tenant))
            .ok_or_else(|| AppError::not_found("SCIM group"))?;
        let display_name = body
            .get("displayName")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty() && value.len() <= 160)
            .ok_or_else(|| AppError::validation("displayName is required"))?;
        let members = parse_members(body.get("members"))?;
        let now = self.now();
        let data = json!({
            "id": id,
            "tenant_id": tenant,
            "display_name": display_name,
            "external_id": body.get("externalId").and_then(Value::as_str),
            "members": members,
            "created_at": record.data.get("created_at").and_then(Value::as_i64).unwrap_or(now.unix_timestamp()),
            "updated_at": now.unix_timestamp(),
        });
        self.store()
            .update_with(KIND_SCIM_GROUP, &Self::group_key(tenant, id), &mut |row| {
                row.data = data.clone();
                Ok(())
            })?;
        Ok(self.group_resource(tenant, id, &data))
    }

    pub fn scim_patch_group(
        &self,
        tenant: TenantId,
        id: &str,
        body: &Value,
    ) -> Result<Value, AppError> {
        let record = self
            .store()
            .get(KIND_SCIM_GROUP, &Self::group_key(tenant, id))?
            .filter(|record| record.tenant_id == Some(tenant))
            .ok_or_else(|| AppError::not_found("SCIM group"))?;
        let mut data = record.data.clone();
        let operations = body
            .get("Operations")
            .and_then(Value::as_array)
            .ok_or_else(|| AppError::validation("SCIM PATCH requires Operations"))?;
        if operations.len() > 64 {
            return Err(AppError::validation("too many SCIM PATCH operations"));
        }
        for operation in operations {
            let op = operation
                .get("op")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_ascii_lowercase();
            let path = operation.get("path").and_then(Value::as_str).unwrap_or("");
            let value = operation.get("value").cloned().unwrap_or(Value::Null);
            match (op.as_str(), path) {
                ("add" | "replace", "displayName") => {
                    let name = value
                        .as_str()
                        .map(str::trim)
                        .filter(|v| !v.is_empty() && v.len() <= 160)
                        .ok_or_else(|| AppError::validation("displayName is invalid"))?;
                    data["display_name"] = json!(name);
                }
                ("replace" | "add", "externalId") => {
                    data["external_id"] = value;
                }
                ("add" | "replace", "members") => {
                    let mut members: Vec<String> = data
                        .get("members")
                        .and_then(Value::as_array)
                        .map(|items| {
                            items
                                .iter()
                                .filter_map(|v| v.as_str().map(str::to_string))
                                .collect()
                        })
                        .unwrap_or_default();
                    for member in parse_members(Some(&value))? {
                        if !members.contains(&member) {
                            members.push(member);
                        }
                    }
                    data["members"] = json!(members);
                }
                ("remove", "members") => {
                    let remove = parse_members(value.get("members").or(Some(&value)))?;
                    let members: Vec<String> = data
                        .get("members")
                        .and_then(Value::as_array)
                        .map(|items| {
                            items
                                .iter()
                                .filter_map(|v| v.as_str().map(str::to_string))
                                .filter(|id| !remove.contains(id))
                                .collect()
                        })
                        .unwrap_or_default();
                    data["members"] = json!(members);
                }
                ("remove", "") => {
                    let remove = parse_members(value.get("members").or(Some(&value)))?;
                    let members: Vec<String> = data
                        .get("members")
                        .and_then(Value::as_array)
                        .map(|items| {
                            items
                                .iter()
                                .filter_map(|v| v.as_str().map(str::to_string))
                                .filter(|id| !remove.contains(id))
                                .collect()
                        })
                        .unwrap_or_default();
                    data["members"] = json!(members);
                }
                _ => return Err(AppError::validation("unsupported SCIM group PATCH path")),
            }
        }
        data["updated_at"] = json!(self.now().unix_timestamp());
        self.store()
            .update_with(KIND_SCIM_GROUP, &Self::group_key(tenant, id), &mut |row| {
                row.data = data.clone();
                Ok(())
            })?;
        Ok(self.group_resource(tenant, id, &data))
    }

    /// SCIM 2.0 Bulk (RFC 7644 section 3.7): bounded sequential operations with
    /// `bulkId` cross-references, per-operation status and failOnErrors.
    pub fn scim_bulk(&self, tenant: TenantId, body: &Value) -> Result<Value, AppError> {
        let operations = body
            .get("Operations")
            .and_then(Value::as_array)
            .ok_or_else(|| AppError::validation("SCIM Bulk requires Operations"))?;
        if operations.is_empty() || operations.len() > 100 {
            return Err(AppError::validation(
                "SCIM Bulk requires between 1 and 100 operations",
            ));
        }
        let fail_on_errors = body
            .get("failOnErrors")
            .and_then(Value::as_u64)
            .map(|n| n as usize)
            .unwrap_or(0);
        let mut responses = Vec::new();
        let mut bulk_ids = std::collections::HashMap::new();
        let mut errors = 0usize;
        for operation in operations {
            if fail_on_errors > 0 && errors >= fail_on_errors {
                break;
            }
            let method = operation
                .get("method")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_ascii_uppercase();
            let path = operation
                .get("path")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            let bulk_id = operation
                .get("bulkId")
                .and_then(Value::as_str)
                .map(str::to_string);
            let mut data = operation.get("data").cloned().unwrap_or(Value::Null);
            substitute_bulk_ids(&mut data, &bulk_ids);
            let result = self.scim_bulk_operation(tenant, &method, path, &data);
            let mut entry = serde_json::Map::new();
            entry.insert("method".into(), json!(method));
            if let Some(bulk_id) = &bulk_id {
                entry.insert("bulkId".into(), json!(bulk_id));
            }
            match result {
                Ok((status, resource)) => {
                    if let Some(resource) = &resource {
                        if method == "POST" {
                            if let (Some(bulk_id), Some(id)) =
                                (&bulk_id, resource.get("id").and_then(Value::as_str))
                            {
                                bulk_ids.insert(bulk_id.clone(), id.to_string());
                            }
                        }
                        entry.insert("response".into(), resource.clone());
                        if let Some(location) = resource
                            .get("meta")
                            .and_then(|meta| meta.get("location"))
                            .and_then(Value::as_str)
                        {
                            entry.insert("location".into(), json!(location));
                        }
                    }
                    entry.insert("status".into(), json!(status));
                }
                Err(error) => {
                    errors += 1;
                    let status = crate::error::status_for(&error);
                    entry.insert("status".into(), json!(status.as_u16().to_string()));
                    entry.insert(
                        "response".into(),
                        json!({
                            "schemas": [SCHEMA_ERROR],
                            "detail": error.public_message,
                            "status": status.as_u16().to_string(),
                        }),
                    );
                }
            }
            responses.push(Value::Object(entry));
        }
        Ok(json!({
            "schemas": [BULK_RESPONSE],
            "Operations": responses,
        }))
    }

    fn scim_bulk_operation(
        &self,
        tenant: TenantId,
        method: &str,
        path: &str,
        data: &Value,
    ) -> Result<(String, Option<Value>), AppError> {
        let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
        match (method, parts.as_slice()) {
            ("POST", ["Users"]) => {
                let resource = self.scim_create_user(tenant, data)?;
                Ok(("201".into(), Some(resource)))
            }
            ("POST", ["Groups"]) => {
                let resource = self.scim_create_group(tenant, data)?;
                Ok(("201".into(), Some(resource)))
            }
            ("PUT", ["Users", id]) | ("PATCH", ["Users", id]) => {
                let id = Uuid::parse_str(id)
                    .map(PrincipalId::from_uuid)
                    .map_err(|_| AppError::validation("SCIM user id must be a uuid"))?;
                let resource = if method == "PUT" {
                    self.scim_replace_user(tenant, id, data)?
                } else {
                    self.scim_patch_user(tenant, id, data)?
                };
                Ok(("200".into(), Some(resource)))
            }
            ("PUT", ["Groups", id]) | ("PATCH", ["Groups", id]) => {
                let resource = if method == "PUT" {
                    self.scim_replace_group(tenant, id, data)?
                } else {
                    self.scim_patch_group(tenant, id, data)?
                };
                Ok(("200".into(), Some(resource)))
            }
            ("DELETE", ["Users", id]) => {
                let id = Uuid::parse_str(id)
                    .map(PrincipalId::from_uuid)
                    .map_err(|_| AppError::validation("SCIM user id must be a uuid"))?;
                self.scim_delete_user(tenant, id)?;
                Ok(("204".into(), None))
            }
            ("DELETE", ["Groups", id]) => {
                self.scim_delete_group(tenant, id)?;
                Ok(("204".into(), None))
            }
            _ => Err(AppError::validation(
                "unsupported SCIM Bulk operation method/path",
            )),
        }
    }

    pub fn scim_delete_group(&self, tenant: TenantId, id: &str) -> Result<(), AppError> {
        let record = self
            .store()
            .get(KIND_SCIM_GROUP, &Self::group_key(tenant, id))?
            .filter(|record| record.tenant_id == Some(tenant))
            .ok_or_else(|| AppError::not_found("SCIM group"))?;
        self.store().delete(KIND_SCIM_GROUP, &record.key)?;
        self.record_audit(
            AuthAuditEvent::new("auth.scim.group_deleted", true)
                .tenant(tenant)
                .meta(json!({ "group_id": id })),
        );
        Ok(())
    }
}

fn substitute_bulk_ids(value: &mut Value, ids: &std::collections::HashMap<String, String>) {
    match value {
        Value::String(text) => {
            if let Some(id) = text.strip_prefix("bulkId:") {
                if let Some(replacement) = ids.get(id) {
                    *text = replacement.clone();
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                substitute_bulk_ids(item, ids);
            }
        }
        Value::Object(map) => {
            for item in map.values_mut() {
                substitute_bulk_ids(item, ids);
            }
        }
        _ => {}
    }
}

fn paginate_scim(resources: Vec<Value>, start_index: Option<usize>, count: Option<usize>) -> Value {
    let start = start_index.unwrap_or(1).max(1);
    let count = count.unwrap_or(20).min(100);
    let total = resources.len();
    let page: Vec<Value> = resources.into_iter().skip(start - 1).take(count).collect();
    json!({
        "schemas": [SCHEMA_LIST],
        "totalResults": total,
        "startIndex": start,
        "itemsPerPage": page.len(),
        "Resources": page,
    })
}

fn parse_members(value: Option<&Value>) -> Result<Vec<String>, AppError> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let array = value
        .as_array()
        .ok_or_else(|| AppError::validation("members must be an array"))?;
    if array.len() > 500 {
        return Err(AppError::validation("too many members"));
    }
    let mut out = Vec::new();
    for item in array {
        let id = match item {
            Value::String(id) => id.trim().to_string(),
            Value::Object(map) => map
                .get("value")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string(),
            _ => return Err(AppError::validation("member entry is invalid")),
        };
        if Uuid::parse_str(&id).is_err() {
            return Err(AppError::validation("member id must be a uuid"));
        }
        if !out.contains(&id) {
            out.push(id);
        }
    }
    Ok(out)
}

fn apply_scim_patch(resource: &mut Value, path: &str, value: &Value) -> Result<(), AppError> {
    if path.is_empty() {
        // Add/replace with a partial User object.
        let map = value
            .as_object()
            .ok_or_else(|| AppError::validation("SCIM PATCH value must be an object"))?;
        for (key, val) in map {
            apply_scim_patch(resource, key, val)?;
        }
        return Ok(());
    }
    match path {
        "active" => {
            resource["active"] = json!(value
                .as_bool()
                .ok_or_else(|| AppError::validation("active must be boolean"))?);
        }
        "userName" => {
            let name = value
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| AppError::validation("userName must be a string"))?;
            resource["userName"] = json!(name);
            if name.contains('@') {
                resource["emails"] = json!([{ "value": name.to_ascii_lowercase(), "type": "work", "primary": true }]);
            } else {
                resource["phoneNumbers"] =
                    json!([{ "value": name, "type": "mobile", "primary": true }]);
            }
        }
        "externalId" => {
            resource["externalId"] = value.clone();
        }
        "displayName" => {
            resource["displayName"] = value.clone();
        }
        "name" => {
            if !value.is_object() {
                return Err(AppError::validation("name must be an object"));
            }
            resource["name"] = value.clone();
        }
        "name.givenName" | "name.familyName" | "name.formatted" => {
            let field = path.trim_start_matches("name.");
            if !resource.get("name").is_some_and(Value::is_object) {
                resource["name"] = json!({});
            }
            resource["name"][field] = value.clone();
        }
        "emails" | "emails.value" => {
            if let Some(text) = value.as_str() {
                resource["emails"] = json!([{ "value": text, "type": "work", "primary": true }]);
            } else if let Some(items) = value.as_array() {
                resource["emails"] = Value::Array(items.clone());
            } else if let Some(item) = value.get("value").and_then(Value::as_str) {
                resource["emails"] = json!([{ "value": item, "type": "work", "primary": true }]);
            } else {
                return Err(AppError::validation("emails value is invalid"));
            }
        }
        "phoneNumbers" | "phoneNumbers.value" => {
            if let Some(text) = value.as_str() {
                resource["phoneNumbers"] =
                    json!([{ "value": text, "type": "mobile", "primary": true }]);
            } else if let Some(items) = value.as_array() {
                resource["phoneNumbers"] = Value::Array(items.clone());
            } else if let Some(item) = value.get("value").and_then(Value::as_str) {
                resource["phoneNumbers"] =
                    json!([{ "value": item, "type": "mobile", "primary": true }]);
            } else {
                return Err(AppError::validation("phoneNumbers value is invalid"));
            }
        }
        other => {
            if let Some(attr) = other.strip_prefix("emails[") {
                let _ = attr;
                apply_scim_patch(resource, "emails", value)?;
            } else if other.starts_with("phoneNumbers[") {
                apply_scim_patch(resource, "phoneNumbers", value)?;
            } else {
                return Err(AppError::validation(format!(
                    "unsupported SCIM PATCH path {other}"
                )));
            }
        }
    }
    Ok(())
}

struct ScimUserFields {
    email: Option<String>,
    phone: Option<String>,
    active: bool,
    external_id: Option<String>,
    given_name: Option<String>,
    family_name: Option<String>,
    display_name: Option<String>,
    password: Option<String>,
}

impl ScimUserFields {
    fn from_resource(resource: &Value, svc: &AuthService) -> Result<Self, AppError> {
        let user_name = resource
            .get("userName")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| {
                !value.is_empty() && value.len() <= 254 && !value.chars().any(char::is_control)
            })
            .ok_or_else(|| AppError::validation("userName is required"))?;
        let email_value = resource
            .get("emails")
            .and_then(Value::as_array)
            .and_then(|items| {
                items
                    .iter()
                    .find(|item| item.get("primary").and_then(Value::as_bool) == Some(true))
                    .or_else(|| items.first())
            })
            .and_then(|item| item.get("value").and_then(Value::as_str))
            .or_else(|| user_name.contains('@').then_some(user_name));
        let phone_value = resource
            .get("phoneNumbers")
            .and_then(Value::as_array)
            .and_then(|items| {
                items
                    .iter()
                    .find(|item| item.get("primary").and_then(Value::as_bool) == Some(true))
                    .or_else(|| items.first())
            })
            .and_then(|item| item.get("value").and_then(Value::as_str))
            .or_else(|| (!user_name.contains('@')).then_some(user_name));
        let email = email_value
            .map(|value| svc.validate_email(value))
            .transpose()?;
        let phone = phone_value
            .map(|value| svc.normalize_phone(value))
            .transpose()?;
        if email.is_none() && phone.is_none() {
            return Err(AppError::validation("userName must be an email or phone"));
        }
        let name = resource.get("name");
        let given_name = name
            .and_then(|n| n.get("givenName"))
            .and_then(Value::as_str)
            .or_else(|| resource.get("givenName").and_then(Value::as_str))
            .map(|s| s.trim().chars().take(80).collect::<String>());
        let family_name = name
            .and_then(|n| n.get("familyName"))
            .and_then(Value::as_str)
            .or_else(|| resource.get("familyName").and_then(Value::as_str))
            .map(|s| s.trim().chars().take(80).collect::<String>());
        let display_name = resource
            .get("displayName")
            .and_then(Value::as_str)
            .or_else(|| {
                name.and_then(|n| n.get("formatted"))
                    .and_then(Value::as_str)
            })
            .map(|s| s.trim().chars().take(160).collect::<String>());
        Ok(Self {
            email,
            phone,
            active: resource
                .get("active")
                .and_then(Value::as_bool)
                .unwrap_or(true),
            external_id: resource
                .get("externalId")
                .and_then(Value::as_str)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty() && s.len() <= 256),
            given_name,
            family_name,
            display_name,
            password: resource
                .get("password")
                .and_then(Value::as_str)
                .map(str::to_string),
        })
    }

    fn to_profile(&self) -> Value {
        let mut obj = Map::new();
        obj.insert("is_profile_complete".into(), json!(true));
        if let Some(value) = &self.given_name {
            obj.insert("givenName".into(), json!(value));
        }
        if let Some(value) = &self.family_name {
            obj.insert("familyName".into(), json!(value));
        }
        if let Some(value) = &self.display_name {
            obj.insert("displayName".into(), json!(value));
            obj.insert("name".into(), json!(value));
        }
        Value::Object(obj)
    }
}

pub fn scim_error_body(detail: &str, scim_type: Option<&str>) -> Value {
    let mut body = json!({
        "schemas": [SCHEMA_ERROR],
        "detail": detail,
        "status": "400",
    });
    if let Some(scim_type) = scim_type {
        body["scimType"] = json!(scim_type);
    }
    let _ = SCHEMA_PATCH;
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_parser_and_evaluator() {
        let user = json!({
            "userName": "Alice@Example.com",
            "active": true,
            "displayName": "Alice Example",
            "emails": [{"value": "alice@example.com", "primary": true}],
            "name": {"givenName": "Alice"}
        });
        let f = parse_filter("userName eq \"alice@example.com\"").unwrap();
        assert!(matches_filter(&user, &f));
        let f = parse_filter("active eq true and displayName co \"Example\"").unwrap();
        assert!(matches_filter(&user, &f));
        let f = parse_filter("emails.value sw \"alice\"").unwrap();
        assert!(matches_filter(&user, &f));
        let f = parse_filter("name.givenName pr").unwrap();
        assert!(matches_filter(&user, &f));
        let f = parse_filter("active eq false or name.familyName eq \"X\"").unwrap();
        assert!(!matches_filter(&user, &f));
    }

    #[test]
    fn filter_rejects_bad_syntax() {
        assert!(parse_filter("").is_err());
        assert!(parse_filter("userName zz \"x\"").is_err());
        assert!(parse_filter("(userName eq \"x\"").is_err());
        assert!(parse_filter("userName eq \"unterminated").is_err());
    }

    #[test]
    fn patch_active_and_email() {
        let mut resource = json!({
            "schemas": [SCHEMA_USER],
            "userName": "old@example.com",
            "active": true,
            "emails": [{"value": "old@example.com", "primary": true}]
        });
        apply_scim_patch(&mut resource, "active", &json!(false)).unwrap();
        assert_eq!(resource["active"], false);
        apply_scim_patch(&mut resource, "emails.value", &json!("new@example.com")).unwrap();
        assert_eq!(resource["emails"][0]["value"], "new@example.com");
        apply_scim_patch(&mut resource, "name.givenName", &json!("New")).unwrap();
        assert_eq!(resource["name"]["givenName"], "New");
    }
}
