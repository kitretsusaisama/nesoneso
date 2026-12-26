//! Domain-separated associated data for KELSA chunk authentication.

use super::error::ArtifactCryptoError;

const AAD_DOMAIN: &[u8] = b"EGHIL-KELSA-ARTIFACT-V1\0";
pub(crate) const LEGACY_AAD_DOMAIN: &[u8] = b"KELSON-KELSA-ARTIFACT-V1\0";
pub(crate) const LEGACY_PROFILE_ID: &str = "kelson.aes-256-gcm.chunked.v1";

/// Build canonical AAD. Values are length-prefixed so concatenation cannot
/// produce ambiguous identities. Empty identity fields are rejected.
pub fn encode_aad(
    tenant_id: &str,
    artifact_id: &str,
    release_id: &str,
    profile_id: &str,
) -> Result<Vec<u8>, ArtifactCryptoError> {
    let values = [tenant_id, artifact_id, release_id, profile_id];
    if values
        .iter()
        .any(|value| value.is_empty() || value.len() > 512 || value.as_bytes().contains(&0))
    {
        return Err(ArtifactCryptoError::InvalidFormat);
    }
    let domain = if profile_id == LEGACY_PROFILE_ID {
        LEGACY_AAD_DOMAIN
    } else {
        AAD_DOMAIN
    };
    let mut out =
        Vec::with_capacity(domain.len() + values.iter().map(|v| v.len() + 4).sum::<usize>());
    out.extend_from_slice(domain);
    for value in values {
        let length = u32::try_from(value.len()).map_err(|_| ArtifactCryptoError::InvalidBounds)?;
        out.extend_from_slice(&length.to_be_bytes());
        out.extend_from_slice(value.as_bytes());
    }
    Ok(out)
}
