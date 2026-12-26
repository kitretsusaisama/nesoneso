//! W3C Trace Context helpers (pure functions over eghil-foundation typed ids):
//! parse/serialize `traceparent` so inbound requests continue an existing
//! trace and outbound calls propagate ours.

use eghil_foundation::{SpanId, TraceId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Traceparent {
    pub trace_id: TraceId,
    pub parent_span_id: SpanId,
    pub sampled: bool,
}

fn hex_val(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn parse_hex_pair(pair: &[u8]) -> Option<u8> {
    match pair {
        [hi, lo] => Some((hex_val(*hi)? << 4) | hex_val(*lo)?),
        _ => None,
    }
}

fn hex_to_bytes(hex: &str) -> Option<Vec<u8>> {
    let raw = hex.as_bytes();
    if raw.len() % 2 != 0 {
        return None;
    }
    raw.chunks_exact(2).map(parse_hex_pair).collect()
}

fn hex_to_uuid(hex: &str) -> Option<TraceId> {
    let parsed = hex_to_bytes(hex)?;
    if parsed.len() != 16 {
        return None;
    }
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&parsed);
    Some(TraceId::from_uuid(uuid::Uuid::from_bytes(bytes)))
}

fn hex_to_span(hex: &str) -> Option<SpanId> {
    let parsed = hex_to_bytes(hex)?;
    if parsed.len() != 8 {
        return None;
    }
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&parsed);
    Some(SpanId::from_uuid(uuid::Uuid::from_bytes(bytes)))
}

fn hex_to_flags(flags: &str) -> Option<u8> {
    parse_hex_pair(flags.as_bytes())
}

/// Parse a `traceparent` header: `00-<32 hex>-<16 hex>-<flags>`.
pub fn parse_traceparent(header: &str) -> Option<Traceparent> {
    let mut parts = header.trim().split('-');
    let version = parts.next()?;
    if version != "00" {
        return None;
    }
    let trace_hex = parts.next()?;
    let span_hex = parts.next()?;
    let flags = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    let flag_byte = hex_to_flags(flags)?;
    // Reject all-zero ids per spec.
    if trace_hex.chars().all(|c| c == '0') || span_hex.chars().all(|c| c == '0') {
        return None;
    }
    Some(Traceparent {
        trace_id: hex_to_uuid(trace_hex)?,
        parent_span_id: hex_to_span(span_hex)?,
        sampled: flag_byte & 0x01 == 0x01,
    })
}

/// Serialize a `traceparent` header for outbound propagation.
pub fn make_traceparent(trace_id: TraceId, span_id: SpanId, sampled: bool) -> String {
    let trace_hex: String = trace_id
        .as_uuid()
        .as_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let span_hex: String = span_id.as_uuid().as_bytes()[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    format!(
        "00-{trace_hex}-{span_hex}-{}",
        if sampled { "01" } else { "00" }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_header() {
        let trace = TraceId::new();
        let span = SpanId::new();
        let header = make_traceparent(trace, span, true);
        let parsed = parse_traceparent(&header).expect("parse");
        assert_eq!(parsed.trace_id, trace);
        assert!(parsed.sampled);
    }

    #[test]
    fn rejects_malformed() {
        assert!(parse_traceparent("garbage").is_none());
        assert!(
            parse_traceparent("00-00000000000000000000000000000000-0000000000000000-00").is_none()
        );
        assert!(parse_traceparent("01-abcdef-12-00").is_none());
        assert!(parse_traceparent("00-xyz-12-00").is_none());
    }

    #[test]
    fn rejects_bad_hex_and_non_two_char_flags_without_panicking() {
        let trace = "0123456789abcdef0123456789abcdef";
        let span = "0123456789abcdef";
        // Non-ASCII multibyte trace id must be rejected, never sliced.
        assert!(parse_traceparent(&format!("00-\u{e9}\u{e9}-{span}-00")).is_none());
        assert!(parse_traceparent(&format!("00-{trace}\u{e9}-{span}-00")).is_none());
        // Flags must be exactly two ASCII hex characters.
        assert!(parse_traceparent(&format!("00-{trace}-{span}-1")).is_none());
        assert!(parse_traceparent(&format!("00-{trace}-{span}-001")).is_none());
        assert!(parse_traceparent(&format!("00-{trace}-{span}-+1")).is_none());
        assert!(parse_traceparent(&format!("00-{trace}-{span}-0g")).is_none());
        assert!(parse_traceparent(&format!("00-{trace}-{span}-\u{e9}")).is_none());
        let parsed = parse_traceparent(&format!("00-{trace}-{span}-01")).expect("valid");
        assert!(parsed.sampled);
        let unsampled = parse_traceparent(&format!("00-{trace}-{span}-00")).expect("valid");
        assert!(!unsampled.sampled);
    }
}
