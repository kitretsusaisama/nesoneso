//! Server-Side Request Forgery (SSRF) Protection and URL boundary validator (P14.9).

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SsrfError {
    #[error("Invalid URL format: '{0}'")]
    InvalidUrl(String),

    #[error("Unsupported URL scheme: '{0}' (only http and https are permitted)")]
    UnsupportedScheme(String),

    #[error("Missing host in URL: '{0}'")]
    MissingHost(String),

    #[error("SSRF Violation: target host '{0}' resolves to a restricted/private network address")]
    RestrictedHost(String),
}

/// SSRF protection guard blocking internal, loopback, private, and cloud-metadata addresses.
pub struct SsrfGuard;

impl SsrfGuard {
    /// Validates an outbound URL to prevent SSRF vulnerabilities.
    ///
    /// Parsing is deliberately strict and fail-closed: userinfo, control
    /// characters, malformed ports, numeric IPv4 aliases (decimal, octal, hex
    /// and shortened forms), and non-ASCII hostnames are rejected before any
    /// address classification is applied.
    pub fn validate_url(raw_url: &str) -> Result<(), SsrfError> {
        let trimmed = raw_url.trim();
        if trimmed.is_empty() {
            return Err(SsrfError::InvalidUrl(raw_url.to_string()));
        }
        if trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) || trimmed.contains('\\') {
            return Err(SsrfError::InvalidUrl(raw_url.to_string()));
        }

        // Scheme check
        let (scheme, rest) = trimmed
            .split_once("://")
            .ok_or_else(|| SsrfError::InvalidUrl(raw_url.to_string()))?;

        if !is_valid_scheme(scheme) {
            return Err(SsrfError::InvalidUrl(raw_url.to_string()));
        }
        if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
            return Err(SsrfError::UnsupportedScheme(scheme.to_string()));
        }

        // Authority terminates at the first path, query, or fragment delimiter.
        let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let authority = &rest[..authority_end];
        if authority.is_empty() {
            return Err(SsrfError::MissingHost(raw_url.to_string()));
        }
        if authority.contains('@') {
            return Err(SsrfError::InvalidUrl(format!(
                "userinfo is not permitted in URL: '{raw_url}'"
            )));
        }

        let (host_raw, bracketed) = parse_authority_host(authority, raw_url)?;
        if host_raw.is_empty() {
            return Err(SsrfError::MissingHost(raw_url.to_string()));
        }

        if bracketed {
            let ip = host_raw.parse::<Ipv6Addr>().map_err(|_| {
                SsrfError::InvalidUrl(format!(
                    "invalid IPv6 host '{host_raw}' in URL: '{raw_url}'"
                ))
            })?;
            if Self::is_restricted_ip(&IpAddr::V6(ip)) {
                return Err(SsrfError::RestrictedHost(host_raw.to_string()));
            }
            return Ok(());
        }

        if host_raw.contains('%') || !host_raw.is_ascii() {
            return Err(SsrfError::InvalidUrl(format!(
                "unsupported host notation '{host_raw}' in URL: '{raw_url}'"
            )));
        }

        let host = host_raw.trim_end_matches('.');
        if host.is_empty() {
            return Err(SsrfError::InvalidUrl(format!(
                "empty host after normalization in URL: '{raw_url}'"
            )));
        }
        let lower = host.to_ascii_lowercase();

        if Self::is_restricted_hostname(&lower) {
            return Err(SsrfError::RestrictedHost(host_raw.to_string()));
        }

        // Numeric IPv4 forms accepted by WHATWG parsers: decimal, octal, hex,
        // and shortened dotted forms (e.g. 2130706433, 0x7f000001, 0177.0.0.1,
        // 127.1). Any numeric-looking host that does not parse is rejected
        // rather than treated as a DNS name.
        match parse_ipv4_like(&lower) {
            Some(Ok(ip)) => {
                if Self::is_restricted_ip(&IpAddr::V4(ip)) {
                    return Err(SsrfError::RestrictedHost(host_raw.to_string()));
                }
                return Ok(());
            }
            Some(Err(())) => {
                return Err(SsrfError::InvalidUrl(format!(
                    "invalid numeric host '{host_raw}' in URL: '{raw_url}'"
                )));
            }
            None => {}
        }

        if let Ok(ip) = lower.parse::<IpAddr>() {
            if Self::is_restricted_ip(&ip) {
                return Err(SsrfError::RestrictedHost(host_raw.to_string()));
            }
            return Ok(());
        }

        if !is_valid_hostname(&lower) {
            return Err(SsrfError::InvalidUrl(format!(
                "unsupported host '{host_raw}' in URL: '{raw_url}'"
            )));
        }

        Ok(())
    }

    fn is_restricted_hostname(lower: &str) -> bool {
        lower == "localhost"
            || lower == "localhost.localdomain"
            || lower == "ip6-localhost"
            || lower == "ip6-loopback"
            || lower == "metadata"
            || lower == "metadata.google.internal"
            || lower == "metadata.goog"
            || lower == "instance-data"
            || lower == "instance-data.ec2.internal"
            || lower.ends_with(".localhost")
            || lower.ends_with(".local")
            || lower.ends_with(".localdomain")
            || lower.ends_with(".internal")
            || lower.ends_with(".home.arpa")
    }

    /// Checks if an IP address is in a private, loopback, link-local, or cloud metadata range.
    pub fn is_restricted_ip(ip: &IpAddr) -> bool {
        match ip {
            IpAddr::V4(ipv4) => is_restricted_ipv4(ipv4),
            IpAddr::V6(ipv6) => {
                let segments = ipv6.segments();
                // :: (unspecified), ::1 (loopback), and IPv4-compatible ::a.b.c.d
                ipv6.is_unspecified()
                    || ipv6.is_loopback()
                    || (segments[0] == 0
                        && segments[1] == 0
                        && segments[2] == 0
                        && segments[3] == 0
                        && segments[4] == 0
                        && (segments[5] == 0 || segments[5] == 0xffff))
                    // fe80::/10 (Link-Local)
                    || (segments[0] & 0xffc0) == 0xfe80
                    // fc00::/7 (Unique Local)
                    || (segments[0] & 0xfe00) == 0xfc00
                    // ff00::/8 (Multicast)
                    || (segments[0] & 0xff00) == 0xff00
                    // 64:ff9b::/96 (NAT64 well-known IPv4 embedding)
                    || (segments[0] == 0x0064
                        && segments[1] == 0xff9b
                        && is_restricted_ipv4(&Ipv4Addr::new(
                            (segments[6] >> 8) as u8,
                            segments[6] as u8,
                            (segments[7] >> 8) as u8,
                            segments[7] as u8,
                        )))
            }
        }
    }
}

fn is_valid_scheme(scheme: &str) -> bool {
    let mut chars = scheme.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

/// Splits an authority into `(host, is_bracketed_ipv6)`, validating the port.
fn parse_authority_host<'a>(
    authority: &'a str,
    raw_url: &str,
) -> Result<(&'a str, bool), SsrfError> {
    if let Some(bracket_rest) = authority.strip_prefix('[') {
        let close = bracket_rest.find(']').ok_or_else(|| {
            SsrfError::InvalidUrl(format!("unterminated IPv6 host in URL: '{raw_url}'"))
        })?;
        let host = &bracket_rest[..close];
        let after = &bracket_rest[close + 1..];
        if after.is_empty() {
            return Ok((host, true));
        }
        let port = after.strip_prefix(':').ok_or_else(|| {
            SsrfError::InvalidUrl(format!("invalid authority in URL: '{raw_url}'"))
        })?;
        validate_port(port, raw_url)?;
        return Ok((host, true));
    }

    let colon_count = authority.bytes().filter(|b| *b == b':').count();
    if colon_count > 1 {
        return Err(SsrfError::InvalidUrl(format!(
            "unbracketed IPv6 or malformed authority in URL: '{raw_url}'"
        )));
    }
    if let Some((host, port)) = authority.split_once(':') {
        validate_port(port, raw_url)?;
        Ok((host, false))
    } else {
        Ok((authority, false))
    }
}

fn validate_port(port: &str, raw_url: &str) -> Result<(), SsrfError> {
    if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
        return Err(SsrfError::InvalidUrl(format!(
            "invalid port in URL: '{raw_url}'"
        )));
    }
    let parsed = port
        .parse::<u32>()
        .map_err(|_| SsrfError::InvalidUrl(format!("invalid port in URL: '{raw_url}'")))?;
    if parsed > u16::MAX as u32 {
        return Err(SsrfError::InvalidUrl(format!(
            "port out of range in URL: '{raw_url}'"
        )));
    }
    Ok(())
}

fn is_valid_hostname(host: &str) -> bool {
    if host.is_empty() || host.len() > 253 || host.starts_with('.') || host.ends_with('.') {
        return false;
    }
    host.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            && !label.starts_with('-')
            && !label.ends_with('-')
    })
}

fn is_restricted_ipv4(ipv4: &Ipv4Addr) -> bool {
    let octets = ipv4.octets();
    // 0.0.0.0/8 "this network"
    octets[0] == 0
        // 127.0.0.0/8 (Loopback)
        || octets[0] == 127
        // 10.0.0.0/8 (RFC 1918 Private)
        || octets[0] == 10
        // 100.64.0.0/10 (Shared Address Space / CGNAT)
        || (octets[0] == 100 && (64..=127).contains(&octets[1]))
        // 172.16.0.0/12 (RFC 1918 Private)
        || (octets[0] == 172 && (16..=31).contains(&octets[1]))
        // 192.0.0.0/24, 192.0.2.0/24 (protocol/test assignments)
        || (octets[0] == 192 && octets[1] == 0 && (octets[2] == 0 || octets[2] == 2))
        // 192.168.0.0/16 (RFC 1918 Private)
        || (octets[0] == 192 && octets[1] == 168)
        // 169.254.0.0/16 (Link Local & AWS/GCP/Azure Metadata 169.254.169.254)
        || (octets[0] == 169 && octets[1] == 254)
        // 198.18.0.0/15 (benchmarking), 198.51.100.0/24, 203.0.113.0/24 (TEST-NET)
        || (octets[0] == 198 && (octets[1] == 18 || octets[1] == 19))
        || (octets[0] == 198 && octets[1] == 51 && octets[2] == 100)
        || (octets[0] == 203 && octets[1] == 0 && octets[2] == 113)
        // 224.0.0.0/4 (Multicast) and 240.0.0.0/4 (Reserved / Broadcast)
        || octets[0] >= 224
}

/// Returns `None` when the host is not a numeric IPv4 form.
/// Returns `Some(Ok(ip))` for a valid WHATWG-style IPv4 literal and
/// `Some(Err(()))` for a numeric-looking host that is malformed (fail closed).
fn parse_ipv4_like(host: &str) -> Option<Result<Ipv4Addr, ()>> {
    let parts: Vec<&str> = host.split('.').collect();
    let last = *parts.last()?;
    if !looks_numeric_label(last) {
        return None;
    }
    if parts.is_empty() || parts.len() > 4 || parts.iter().any(|part| part.is_empty()) {
        return Some(Err(()));
    }

    let mut numbers = Vec::with_capacity(parts.len());
    for part in &parts {
        match parse_ipv4_number(part) {
            Some(number) => numbers.push(number),
            None => return Some(Err(())),
        }
    }

    let count = numbers.len();
    let last_limit: u64 = 1u64 << (8 * (5 - count));
    if numbers[..count - 1].iter().any(|value| *value > 0xff) || numbers[count - 1] >= last_limit {
        return Some(Err(()));
    }

    let mut value: u64 = 0;
    for number in &numbers[..count - 1] {
        value = (value << 8) | number;
    }
    let remaining_bits = 8 * (5 - count) as u32;
    value = (value << remaining_bits) | numbers[count - 1];
    let octets = [
        ((value >> 24) & 0xff) as u8,
        ((value >> 16) & 0xff) as u8,
        ((value >> 8) & 0xff) as u8,
        (value & 0xff) as u8,
    ];
    Some(Ok(Ipv4Addr::from(octets)))
}

fn looks_numeric_label(label: &str) -> bool {
    if label.is_empty() {
        return false;
    }
    if label.bytes().all(|b| b.is_ascii_digit()) {
        return true;
    }
    if let Some(hex) = label
        .strip_prefix("0x")
        .or_else(|| label.strip_prefix("0X"))
    {
        return !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit());
    }
    // A bare "0x" is numeric-looking but malformed.
    label.eq_ignore_ascii_case("0x")
}

fn parse_ipv4_number(part: &str) -> Option<u64> {
    if part.is_empty() {
        return None;
    }
    let (radix, digits) =
        if let Some(hex) = part.strip_prefix("0x").or_else(|| part.strip_prefix("0X")) {
            if hex.is_empty() {
                return None;
            }
            (16, hex)
        } else if part.len() > 1 && part.starts_with('0') {
            (8, &part[1..])
        } else {
            (10, part)
        };
    let valid = match radix {
        16 => digits.bytes().all(|b| b.is_ascii_hexdigit()),
        8 => digits.bytes().all(|b| (b'0'..=b'7').contains(&b)),
        _ => digits.bytes().all(|b| b.is_ascii_digit()),
    };
    if !valid {
        return None;
    }
    u64::from_str_radix(digits, radix).ok()
}
