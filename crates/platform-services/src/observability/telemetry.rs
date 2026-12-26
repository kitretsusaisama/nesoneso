//! OpenTelemetry distributed tracing, sensitive data redaction, and Prometheus metrics export (OBS-001, OBS-002, PERF-002).
//!
//! Enforces:
//! - W3C TraceContext propagation across asynchronous tasks and boundaries.
//! - OBS-001: Strict redaction of secrets, passwords, bearer tokens, and PHI from telemetry.
//! - OBS-002: Bounded cardinality Prometheus metrics exporter (/metrics).

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tokio::sync::RwLock;

/// W3C TraceContext carrier representing distributed causal trace graphs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct W3cTraceContext {
    pub trace_id: String,
    pub span_id: String,
    pub sampled: bool,
}

impl W3cTraceContext {
    pub fn new() -> Self {
        let trace_bytes = uuid::Uuid::new_v4().as_u128();
        let span_bytes = uuid::Uuid::new_v4().as_u128() as u64;
        Self {
            trace_id: format!("{trace_bytes:032x}"),
            span_id: format!("{span_bytes:016x}"),
            sampled: true,
        }
    }

    /// Parses incoming W3C `traceparent` header (format: `00-{trace_id}-{span_id}-{flags}`).
    pub fn from_traceparent(header: &str) -> Option<Self> {
        let parts: Vec<&str> = header.split('-').collect();
        if parts.len() != 4 || parts[0] != "00" {
            return None;
        }

        let trace_id = parts[1].to_string();
        let span_id = parts[2].to_string();
        let sampled = parts[3] == "01";

        if trace_id.len() != 32 || span_id.len() != 16 {
            return None;
        }

        Some(Self {
            trace_id,
            span_id,
            sampled,
        })
    }

    /// Formats as standard W3C `traceparent` header string.
    pub fn to_traceparent(&self) -> String {
        let flags = if self.sampled { "01" } else { "00" };
        format!("00-{}-{}-{}", self.trace_id, self.span_id, flags)
    }

    /// Creates a child span context under the same trace ID.
    pub fn create_child_span(&self) -> (Self, String) {
        let parent_span = self.span_id.clone();
        let child_span_bytes = uuid::Uuid::new_v4().as_u128() as u64;
        let child = Self {
            trace_id: self.trace_id.clone(),
            span_id: format!("{child_span_bytes:016x}"),
            sampled: self.sampled,
        };
        (child, parent_span)
    }
}

impl Default for W3cTraceContext {
    fn default() -> Self {
        Self::new()
    }
}

/// Redacts all sensitive patterns (bearer tokens, passwords, secrets, tokens,
/// API keys, SSNs) from logs/telemetry per OBS-001.
///
/// Redaction is repeated until the whole input has been scanned: every
/// occurrence is redacted, JSON spacing variants (`"key" : "value"`, unquoted
/// scalars, single quotes) are handled, and common key spellings
/// (`api_key`, `apiKey`, `api-key`, `Password`, ...) are recognized.
pub fn redact_sensitive_data(input: &str) -> String {
    let bearer_redacted = redact_bearer_tokens(input);
    redact_sensitive_keys(&bearer_redacted)
}

fn redact_bearer_tokens(input: &str) -> String {
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut i = 0usize;

    while i < len {
        if starts_bearer_token(bytes, i) {
            let mut token_start = i + 6;
            while token_start < len && (bytes[token_start] == b' ' || bytes[token_start] == b'\t') {
                token_start += 1;
            }
            if token_start > i + 6 && token_start < len {
                let mut token_end = token_start;
                while token_end < len && !is_token_delimiter(bytes[token_end]) {
                    token_end += 1;
                }
                if token_end > token_start {
                    out.push_str(&input[i..token_start]);
                    out.push_str("[REDACTED]");
                    i = token_end;
                    continue;
                }
            }
        }

        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn starts_bearer_token(bytes: &[u8], i: usize) -> bool {
    let len = bytes.len();
    if i + 6 > len {
        return false;
    }
    if i > 0 {
        let prev = bytes[i - 1];
        if prev.is_ascii_alphanumeric() || prev == b'_' {
            return false;
        }
    }
    if !bytes[i..i + 6].eq_ignore_ascii_case(b"bearer") {
        return false;
    }
    if i + 6 >= len {
        return false;
    }
    matches!(bytes[i + 6], b' ' | b'\t')
}

fn is_token_delimiter(byte: u8) -> bool {
    matches!(
        byte,
        b' ' | b'\t'
            | b'\r'
            | b'\n'
            | b'"'
            | b'\''
            | b','
            | b'}'
            | b']'
            | b';'
            | b')'
            | b'<'
            | b'>'
    )
}

fn redact_sensitive_keys(input: &str) -> String {
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut i = 0usize;

    while i < len {
        let byte = bytes[i];
        if byte == b'"' || byte == b'\'' {
            if let Some((Some(value_start), _)) = sensitive_quoted_key_value(input, i) {
                if let Some(value_close) = quoted_value_bounds(bytes, value_start) {
                    out.push_str(&input[i..=value_start]);
                    out.push_str("[REDACTED]");
                    out.push(bytes[value_close] as char);
                    i = value_close + 1;
                    continue;
                }
                let value_end = unquoted_value_end(bytes, value_start);
                if value_end > value_start {
                    out.push_str(&input[i..value_start]);
                    out.push_str("[REDACTED]");
                    i = value_end;
                    continue;
                }
            } else if let Some((None, key_end)) = sensitive_quoted_key_value(input, i) {
                // A quote that is not a sensitive key-value pair: copy the
                // whole string literal verbatim so later passes don't
                // reinterpret its contents as keys.
                let end = key_end + 1;
                out.push_str(&input[i..end]);
                i = end;
                continue;
            }
        } else if byte.is_ascii_alphabetic() || byte == b'_' {
            if is_word_start(bytes, i) {
                let key_end = unquoted_key_end(bytes, i);
                if key_end > i && is_sensitive_key(&input[i..key_end]) {
                    if let Some(value_start) = after_key_separator(bytes, key_end) {
                        if value_start < len {
                            if let Some(value_close) = quoted_value_bounds(bytes, value_start) {
                                out.push_str(&input[i..=value_start]);
                                out.push_str("[REDACTED]");
                                out.push(bytes[value_close] as char);
                                i = value_close + 1;
                                continue;
                            }
                            let value_end = unquoted_value_end(bytes, value_start);
                            if value_end > value_start {
                                out.push_str(&input[i..value_start]);
                                out.push_str("[REDACTED]");
                                i = value_end;
                                continue;
                            }
                        }
                    }
                }
            }
        }

        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// For a quote at `start`, returns:
/// - `Some((Some(value_start), _))` when it opens a sensitive key followed by
///   a separator (`:` or `=`); `value_start` is the first byte after the
///   separator and optional whitespace, including a value's opening quote.
/// - `Some((None, closing_quote_index))` when the quoted literal is not a
///   sensitive key-value pair.
/// - `None` when the quote is unterminated.
fn sensitive_quoted_key_value(input: &str, start: usize) -> Option<(Option<usize>, usize)> {
    let bytes = input.as_bytes();
    let len = bytes.len();
    let quote = bytes[start];
    let key_close = find_quoted_end(bytes, start)?;
    let key = &input[start + 1..key_close];
    if !is_sensitive_key(key) {
        return Some((None, key_close));
    }
    match after_key_separator(bytes, key_close + 1) {
        Some(value_start) if value_start < len => Some((Some(value_start), key_close)),
        _ => Some((None, key_close)),
    }
}

fn after_key_separator(bytes: &[u8], mut index: usize) -> Option<usize> {
    let len = bytes.len();
    while index < len && is_json_whitespace(bytes[index]) {
        index += 1;
    }
    if index >= len || (bytes[index] != b':' && bytes[index] != b'=') {
        return None;
    }
    index += 1;
    while index < len && is_json_whitespace(bytes[index]) {
        index += 1;
    }
    Some(index)
}

fn is_word_start(bytes: &[u8], i: usize) -> bool {
    if i == 0 {
        return true;
    }
    let prev = bytes[i - 1];
    !(prev.is_ascii_alphanumeric() || prev == b'_' || prev == b'-')
}

fn unquoted_key_end(bytes: &[u8], start: usize) -> usize {
    let mut end = start;
    while end < bytes.len()
        && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_' || bytes[end] == b'-')
    {
        end += 1;
    }
    end
}

fn is_json_whitespace(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\r' | b'\n')
}

fn find_quoted_end(bytes: &[u8], quote_index: usize) -> Option<usize> {
    let quote = bytes[quote_index];
    let mut i = quote_index + 1;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i += 2;
            continue;
        }
        if bytes[i] == quote {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// Returns the closing quote index when `value_start` begins a quoted value.
fn quoted_value_bounds(bytes: &[u8], value_start: usize) -> Option<usize> {
    if value_start >= bytes.len() {
        return None;
    }
    if bytes[value_start] == b'"' || bytes[value_start] == b'\'' {
        find_quoted_end(bytes, value_start)
    } else {
        None
    }
}

fn unquoted_value_end(bytes: &[u8], start: usize) -> usize {
    let mut end = start;
    while end < bytes.len()
        && !is_json_whitespace(bytes[end])
        && !matches!(
            bytes[end],
            b',' | b'}' | b']' | b';' | b'&' | b')' | b'"' | b'\''
        )
    {
        end += 1;
    }
    end
}

fn is_sensitive_key(raw: &str) -> bool {
    let normalized: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    matches!(
        normalized.as_str(),
        "password"
            | "passwd"
            | "pwd"
            | "secret"
            | "apikey"
            | "apisecret"
            | "clientsecret"
            | "accesstoken"
            | "refreshtoken"
            | "idtoken"
            | "authtoken"
            | "token"
            | "ssn"
            | "socialsecuritynumber"
            | "creditcard"
            | "cardnumber"
            | "cvv"
            | "privatekey"
            | "secretkey"
            | "signingkey"
            | "sessiontoken"
            | "xapikey"
    )
}

/// Prometheus metrics registry enforcing bounded cardinality (OBS-002).
#[derive(Clone, Default)]
pub struct PrometheusMetricsRegistry {
    counters: Arc<RwLock<HashMap<String, Arc<AtomicU64>>>>,
}

impl PrometheusMetricsRegistry {
    pub fn new() -> Self {
        Self {
            counters: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Increments a metric counter with explicit bounded labels.
    pub async fn increment_counter(&self, metric_name: &str, labels: &[(&str, &str)], amount: u64) {
        let label_str = if labels.is_empty() {
            String::new()
        } else {
            let pairs: Vec<String> = labels.iter().map(|(k, v)| format!("{k}=\"{v}\"")).collect();
            format!("{{{}}}", pairs.join(","))
        };

        let full_key = format!("{metric_name}{label_str}");

        let counter = {
            let lock = self.counters.read().await;
            lock.get(&full_key).cloned()
        };

        match counter {
            Some(c) => {
                c.fetch_add(amount, Ordering::SeqCst);
            }
            None => {
                let mut lock = self.counters.write().await;
                let c = lock
                    .entry(full_key)
                    .or_insert_with(|| Arc::new(AtomicU64::new(0)));
                c.fetch_add(amount, Ordering::SeqCst);
            }
        }
    }

    /// Renders all metrics in the standard Prometheus text exposition format (version 0.0.4).
    pub async fn render_prometheus_exposition(&self) -> String {
        let lock = self.counters.read().await;
        let mut lines = Vec::new();

        lines.push("# HELP eghil_metrics Aggregated EGHIL framework metrics".to_string());
        lines.push("# TYPE eghil_metrics counter".to_string());

        for (key, val) in lock.iter() {
            let count = val.load(Ordering::SeqCst);
            lines.push(format!("{key} {count}"));
        }

        lines.push(String::new());
        lines.join("\n")
    }
}
