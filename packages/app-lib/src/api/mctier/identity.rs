//! Local P-256 room identity and MCTier-v3 registration proof.
//!
//! MCTier identifies a signaling client by the SHA-256 of its P-256 public key
//! in DER form and proves possession by signing a canonical, newline-joined
//! description of the server challenge, lobby name and virtual address.

use base64::Engine;
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const CANONICAL_DOMAIN: &str = "MCTIER-SIGNALING-V3";
const PROTOCOL_VERSION: u8 = 3;
const CHALLENGE_HEX_LEN: usize = 64;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RoomIdentity {
    /// 64 lowercase hex chars: SHA-256 of the DER public key.
    pub client_id: String,
    /// Base64 SPKI DER public key, shared with peers for chat verification.
    pub public_key: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct IdentityProof {
    #[serde(flatten)]
    pub identity: RoomIdentity,
    pub challenge_signature: String,
}

/// Generates a fresh P-256 signing key and derives the public identity.
/// MCTier expects the SPKI DER public key (`to_public_key_der`), not the
/// compressed SEC1 point, so that the server can parse it with
/// `VerifyingKey::from_public_key_der`.
pub(crate) fn generate_identity(signing_key: &SigningKey) -> RoomIdentity {
    use p256::pkcs8::EncodePublicKey;
    let public = signing_key.verifying_key();
    let der = public
        .to_public_key_der()
        .map(|der| der.as_bytes().to_vec())
        .unwrap_or_else(|_| public.to_encoded_point(false).as_bytes().to_vec());
    RoomIdentity {
        client_id: hex_sha256(&der),
        public_key: base64::engine::general_purpose::STANDARD.encode(der),
    }
}

fn hex_sha256(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

/// Canonical bytes covered by a registration signature.
///
/// Kept as a separate pure function so it can be tested without generating a
/// key, and so the field order cannot drift from the documented protocol.
fn canonical_registration(
    challenge: &str,
    lobby_name: &str,
    virtual_ip: &str,
) -> Vec<u8> {
    [
        CANONICAL_DOMAIN.to_string(),
        PROTOCOL_VERSION.to_string(),
        challenge.to_string(),
        lobby_name.to_string(),
        virtual_ip.to_string(),
    ]
    .join("\n")
    .into_bytes()
}

fn is_challenge(challenge: &str) -> bool {
    challenge.len() == CHALLENGE_HEX_LEN
        && challenge.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Signs a server challenge to produce a registration proof.
pub(crate) fn sign_registration(
    signing_key: &SigningKey,
    challenge: &str,
    lobby_name: &str,
    virtual_ip: &str,
) -> eyre::Result<IdentityProof> {
    if !is_challenge(challenge) {
        eyre::bail!("invalid MCTier signaling challenge");
    }
    let identity = generate_identity(signing_key);
    let message = canonical_registration(challenge, lobby_name, virtual_ip);
    let signature: Signature = signing_key.sign(&message);
    // MCTier verifies with DER-encoded ECDSA signatures.
    Ok(IdentityProof {
        identity,
        challenge_signature: base64::engine::general_purpose::STANDARD
            .encode(signature.to_der().as_bytes()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::signature::Verifier;

    fn test_key() -> SigningKey {
        SigningKey::from_bytes((&[7u8; 32]).into()).expect("valid test key")
    }

    #[test]
    fn identity_is_sha256_of_der_public_key() {
        let key = test_key();
        let identity = generate_identity(&key);
        assert_eq!(identity.client_id.len(), 64);
        assert!(identity.client_id.bytes().all(|b| b.is_ascii_hexdigit()));
        let der = base64::engine::general_purpose::STANDARD
            .decode(&identity.public_key)
            .unwrap();
        assert_eq!(identity.client_id, hex_sha256(&der));
    }

    #[test]
    fn registration_signature_verifies_with_public_key() {
        let key = test_key();
        let challenge = &"a".repeat(64);
        let proof =
            sign_registration(&key, challenge, "Lobby", "10.114.0.2").unwrap();
        use p256::pkcs8::DecodePublicKey;
        let der = base64::engine::general_purpose::STANDARD
            .decode(&proof.identity.public_key)
            .unwrap();
        let verifying =
            p256::ecdsa::VerifyingKey::from_public_key_der(&der).unwrap();
        let signature_bytes = base64::engine::general_purpose::STANDARD
            .decode(&proof.challenge_signature)
            .unwrap();
        let signature = Signature::from_der(&signature_bytes).unwrap();
        let message = canonical_registration(challenge, "Lobby", "10.114.0.2");
        verifying.verify(&message, &signature).unwrap();
    }

    #[test]
    fn rejects_malformed_challenges() {
        let key = test_key();
        assert!(
            sign_registration(&key, "short", "Lobby", "10.114.0.2").is_err()
        );
        assert!(
            sign_registration(&key, &"z".repeat(64), "Lobby", "10.114.0.2")
                .is_err()
        );
    }

    #[test]
    fn canonical_registration_is_domain_separated() {
        let a = canonical_registration(&"a".repeat(64), "Lobby", "10.114.0.2");
        let b = canonical_registration(&"b".repeat(64), "Lobby", "10.114.0.2");
        assert_ne!(a, b);
        assert!(String::from_utf8(a).unwrap().starts_with(CANONICAL_DOMAIN));
    }
}
