//! Application key generation (S2 item 18): `eghil key:generate` support.
//! The app key is 32 random bytes, rendered Laravel-style as base64:<64 chars>.
//! Production asserts a non-placeholder key at boot (see assert_secrets).

use rand::RngCore;

const KEY_BYTES: usize = 32;
const DEV_PLACEHOLDER: &str = "base64:dev-only-not-for-prod";

/// Generate a fresh application key: base64:<32 random bytes>.
pub fn generate_app_key() -> String {
    let mut bytes = [0u8; KEY_BYTES];
    rand::thread_rng().fill_bytes(&mut bytes);
    format!("base64:{}", base64_encode(&bytes))
}

/// Dev placeholder written by scaffolds; never valid in prod.
pub fn dev_placeholder_key() -> &'static str {
    DEV_PLACEHOLDER
}

pub fn is_placeholder(key: &str) -> bool {
    key.is_empty()
        || key.to_ascii_lowercase().contains("dev-only")
        || key == DEV_PLACEHOLDER
}

/// True only for a non-placeholder `base64:` key decoding to exactly 32 bytes.
pub fn is_valid_app_key(key: &str) -> bool {
    if is_placeholder(key) {
        return false;
    }
    let Some(payload) = key.strip_prefix("base64:") else {
        return false;
    };
    matches!(base64_decode(payload).as_deref(), Some(bytes) if bytes.len() == KEY_BYTES)
}

fn base64_decode(payload: &str) -> Option<Vec<u8>> {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes = payload.as_bytes();
    if bytes.len() % 4 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for (index, chunk) in bytes.chunks_exact(4).enumerate() {
        let last = index + 1 == bytes.len() / 4;
        let value = |byte: u8| ALPHABET.iter().position(|candidate| *candidate == byte);
        let a = value(chunk[0])? as u32;
        let b = value(chunk[1])? as u32;
        if chunk[2] == b'=' {
            if !last || chunk[3] != b'=' || (b & 0x0F) != 0 {
                return None;
            }
            out.push(((a << 2) | (b >> 4)) as u8);
        } else {
            let c = value(chunk[2])? as u32;
            if chunk[3] == b'=' {
                if !last || (c & 0x03) != 0 {
                    return None;
                }
                out.push(((a << 2) | (b >> 4)) as u8);
                out.push((((b & 0x0F) << 4) | (c >> 2)) as u8);
            } else {
                let d = value(chunk[3])? as u32;
                out.push(((a << 2) | (b >> 4)) as u8);
                out.push((((b & 0x0F) << 4) | (c >> 2)) as u8);
                out.push((((c & 0x03) << 6) | d) as u8);
            }
        }
    }
    Some(out)
}

fn base64_encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(ALPHABET[((triple >> 18) & 0x3F) as usize] as char);
        out.push(ALPHABET[((triple >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[((triple >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[(triple & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_key_shape() {
        let key = generate_app_key();
        let payload = key.strip_prefix("base64:").unwrap();
        assert_eq!(payload.len(), 44); // 32 bytes -> 44 base64 chars
        assert!(payload
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '/' || c == '='));
    }

    #[test]
    fn keys_are_unique() {
        assert_ne!(generate_app_key(), generate_app_key());
    }

    #[test]
    fn base64_roundtrip_sample() {
        assert_eq!(base64_encode(b"eghil"), "ZWdoaWw=");
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"abc"), "YWJj");
        assert_eq!(base64_encode(b"ab"), "YWI=");
    }

    #[test]
    fn placeholder_detection() {
        assert!(is_placeholder(""));
        assert!(is_placeholder(DEV_PLACEHOLDER));
        assert!(is_placeholder("base64:some-dev-only-key"));
        assert!(!is_placeholder("base64:aRealKeyMaterial"));
    }

    #[test]
    fn valid_app_key_requires_base64_32_byte_material() {
        let generated = generate_app_key();
        assert!(is_valid_app_key(&generated));
        assert!(!is_valid_app_key(""));
        assert!(!is_valid_app_key("base64:real-key-material"));
        assert!(!is_valid_app_key("x"));
        assert!(!is_valid_app_key(DEV_PLACEHOLDER));
        assert!(!is_valid_app_key(&format!("base64:{}", "A".repeat(43))));
    }
}
