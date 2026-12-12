//! Perspective key: the Ed25519 key with which a container speaks in the first
//! person.
//!
//! The container is the identity. Its WireGuard key is X25519 and cannot sign,
//! so each container also holds an Ed25519 *perspective key*, created inside it
//! at genesis. A [`PerspectiveBinding`] ties the two together, and every answer
//! the container stands behind is a [`PerspectiveEnvelope`]: the answer's
//! Keccak-256 hash, the chain event that recorded it (`seq`, `prev`) and an
//! Ed25519 signature over the envelope's canonical bytes.
//!
//! The canonical bytes are the envelope's fields, without `sig`, serialised as
//! compact JSON in declaration order. Every field is restricted to printable
//! ASCII, so a browser rebuilds the same bytes with `JSON.stringify` over the
//! same field order and verifies them with Web Crypto.
//!
//! "Perspective" is deliberate: the key signs what the identity says from its
//! own point of view. It has nothing to do with speech or audio.

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha3::{Digest, Keccak256};

/// Version tag of a signed answer.
pub const ENVELOPE_VERSION: &str = "3tched-perspective/1";
/// Version tag of the statement that binds a perspective key to a WireGuard key.
pub const BINDING_VERSION: &str = "3tched-perspective-binding/1";

/// Why a perspective envelope or binding was refused.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum PerspectiveError {
    #[error("unknown version {0:?}")]
    Version(String),
    #[error("field {0} is not printable ASCII")]
    NotAscii(&'static str),
    #[error("field {0} is not valid base64")]
    Encoding(&'static str),
    #[error("perspective key is not a valid Ed25519 public key")]
    Key,
    #[error("signature does not verify")]
    Signature,
    #[error("answer text does not match text_hash")]
    TextHash,
    #[error("perspective key differs from the bound key")]
    Unbound,
}

/// Keccak-256 of the answer's UTF-8 bytes, lowercase hex, no `0x`.
pub fn text_hash(text: &str) -> String {
    hex::encode(Keccak256::digest(text.as_bytes()))
}

/// The container's Ed25519 perspective key. The secret never leaves the
/// container except inside its sealed export.
pub struct PerspectiveKey {
    signing: SigningKey,
}

impl PerspectiveKey {
    /// Create a new key from the operating system's random source.
    pub fn generate() -> Self {
        let mut secret = [0u8; 32];
        rand::RngCore::fill_bytes(&mut rand::rngs::OsRng, &mut secret);
        Self::from_secret_bytes(&secret)
    }

    /// Rebuild the key from its 32 secret bytes (from a sealed export).
    pub fn from_secret_bytes(secret: &[u8; 32]) -> Self {
        Self {
            signing: SigningKey::from_bytes(secret),
        }
    }

    /// The 32 secret bytes, for sealing into the container's export only.
    pub fn secret_bytes(&self) -> [u8; 32] {
        self.signing.to_bytes()
    }

    /// The public key as unpadded base64url, as published in the manifest.
    pub fn public_b64url(&self) -> String {
        URL_SAFE_NO_PAD.encode(self.signing.verifying_key().as_bytes())
    }

    /// Sign the statement that this perspective key belongs to the identity
    /// holding `wg_public_key` (standard base64, as WireGuard prints it).
    pub fn bind(
        &self,
        principal: &str,
        wg_public_key: &str,
    ) -> Result<PerspectiveBinding, PerspectiveError> {
        let mut binding = PerspectiveBinding {
            v: BINDING_VERSION.to_string(),
            principal: principal.to_string(),
            wg_public_key: wg_public_key.to_string(),
            perspective_key: self.public_b64url(),
            sig: String::new(),
        };
        binding.check_fields()?;
        let bytes = binding.signing_bytes();
        binding.sig = URL_SAFE_NO_PAD.encode(self.signing.sign(&bytes).to_bytes());
        Ok(binding)
    }

    /// Sign an answer that was recorded as chain event `seq`, whose previous
    /// event hash is `prev`.
    pub fn speak(
        &self,
        principal: &str,
        network: &str,
        seq: u64,
        prev: &str,
        text: &str,
        at: &str,
    ) -> Result<PerspectiveEnvelope, PerspectiveError> {
        let mut envelope = PerspectiveEnvelope {
            v: ENVELOPE_VERSION.to_string(),
            principal: principal.to_string(),
            perspective_key: self.public_b64url(),
            network: network.to_string(),
            seq,
            prev: prev.to_string(),
            text_hash: text_hash(text),
            at: at.to_string(),
            sig: String::new(),
        };
        envelope.check_fields()?;
        let bytes = envelope.signing_bytes();
        envelope.sig = URL_SAFE_NO_PAD.encode(self.signing.sign(&bytes).to_bytes());
        Ok(envelope)
    }
}

fn printable_ascii(field: &'static str, value: &str) -> Result<(), PerspectiveError> {
    if value.bytes().all(|b| (0x20..0x7f).contains(&b)) {
        Ok(())
    } else {
        Err(PerspectiveError::NotAscii(field))
    }
}

fn verify_sig(key_b64url: &str, bytes: &[u8], sig_b64url: &str) -> Result<(), PerspectiveError> {
    let key: [u8; 32] = URL_SAFE_NO_PAD
        .decode(key_b64url)
        .map_err(|_| PerspectiveError::Encoding("perspective_key"))?
        .try_into()
        .map_err(|_| PerspectiveError::Key)?;
    let key = VerifyingKey::from_bytes(&key).map_err(|_| PerspectiveError::Key)?;
    let sig: [u8; 64] = URL_SAFE_NO_PAD
        .decode(sig_b64url)
        .map_err(|_| PerspectiveError::Encoding("sig"))?
        .try_into()
        .map_err(|_| PerspectiveError::Signature)?;
    // verify_strict rejects small-order keys and non-canonical signatures,
    // matching what Web Crypto accepts.
    key.verify_strict(bytes, &Signature::from_bytes(&sig))
        .map_err(|_| PerspectiveError::Signature)
}

/// A first-person answer signed by the container's perspective key.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PerspectiveEnvelope {
    pub v: String,
    pub principal: String,
    pub perspective_key: String,
    pub network: String,
    pub seq: u64,
    pub prev: String,
    pub text_hash: String,
    pub at: String,
    pub sig: String,
}

#[derive(Serialize)]
struct EnvelopeSigningView<'a> {
    v: &'a str,
    principal: &'a str,
    perspective_key: &'a str,
    network: &'a str,
    seq: u64,
    prev: &'a str,
    text_hash: &'a str,
    at: &'a str,
}

impl PerspectiveEnvelope {
    fn check_fields(&self) -> Result<(), PerspectiveError> {
        if self.v != ENVELOPE_VERSION {
            return Err(PerspectiveError::Version(self.v.clone()));
        }
        printable_ascii("principal", &self.principal)?;
        printable_ascii("perspective_key", &self.perspective_key)?;
        printable_ascii("network", &self.network)?;
        printable_ascii("prev", &self.prev)?;
        printable_ascii("text_hash", &self.text_hash)?;
        printable_ascii("at", &self.at)
    }

    /// The exact bytes the signature covers: every field except `sig`, as
    /// compact JSON in declaration order.
    pub fn signing_bytes(&self) -> Vec<u8> {
        serde_json::to_vec(&EnvelopeSigningView {
            v: &self.v,
            principal: &self.principal,
            perspective_key: &self.perspective_key,
            network: &self.network,
            seq: self.seq,
            prev: &self.prev,
            text_hash: &self.text_hash,
            at: &self.at,
        })
        .expect("plain struct serialises")
    }

    /// Check the version, the fields and the signature.
    pub fn verify(&self) -> Result<(), PerspectiveError> {
        self.check_fields()?;
        verify_sig(&self.perspective_key, &self.signing_bytes(), &self.sig)
    }

    /// Check the envelope and that `text` is the answer it signs.
    pub fn verify_text(&self, text: &str) -> Result<(), PerspectiveError> {
        self.verify()?;
        if text_hash(text) != self.text_hash {
            return Err(PerspectiveError::TextHash);
        }
        Ok(())
    }

    /// Check the envelope against the identity's published binding.
    pub fn verify_bound(&self, binding: &PerspectiveBinding) -> Result<(), PerspectiveError> {
        binding.verify()?;
        if binding.perspective_key != self.perspective_key || binding.principal != self.principal {
            return Err(PerspectiveError::Unbound);
        }
        self.verify()
    }
}

/// The perspective key's signed statement that it speaks for the identity
/// holding a WireGuard key. It is recorded in the genesis chain event and the
/// IID1 envelope, and published in the manifest's `x-3tched-identity` block.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PerspectiveBinding {
    pub v: String,
    pub principal: String,
    pub wg_public_key: String,
    pub perspective_key: String,
    pub sig: String,
}

#[derive(Serialize)]
struct BindingSigningView<'a> {
    v: &'a str,
    principal: &'a str,
    wg_public_key: &'a str,
    perspective_key: &'a str,
}

impl PerspectiveBinding {
    fn check_fields(&self) -> Result<(), PerspectiveError> {
        if self.v != BINDING_VERSION {
            return Err(PerspectiveError::Version(self.v.clone()));
        }
        printable_ascii("principal", &self.principal)?;
        printable_ascii("perspective_key", &self.perspective_key)?;
        let wg = STANDARD
            .decode(&self.wg_public_key)
            .map_err(|_| PerspectiveError::Encoding("wg_public_key"))?;
        if wg.len() != 32 {
            return Err(PerspectiveError::Encoding("wg_public_key"));
        }
        Ok(())
    }

    /// The exact bytes the binding signature covers.
    pub fn signing_bytes(&self) -> Vec<u8> {
        serde_json::to_vec(&BindingSigningView {
            v: &self.v,
            principal: &self.principal,
            wg_public_key: &self.wg_public_key,
            perspective_key: &self.perspective_key,
        })
        .expect("plain struct serialises")
    }

    /// Check the version, the fields and the signature.
    pub fn verify(&self) -> Result<(), PerspectiveError> {
        self.check_fields()?;
        verify_sig(&self.perspective_key, &self.signing_bytes(), &self.sig)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WG: &str = "q83vEjRWeJq83vEjRWeJq83vEjRWeJq83vEjRWeJq80=";

    fn spoken() -> (PerspectiveKey, PerspectiveEnvelope) {
        let key = PerspectiveKey::from_secret_bytes(&[7u8; 32]);
        let env = key
            .speak("lab", "https://lab.example/lab_desk", 412, "ab", "Quote: 3 days.", "2026-12-20T15:04:05Z")
            .unwrap();
        (key, env)
    }

    #[test]
    fn a_spoken_answer_verifies_with_its_text() {
        let (_, env) = spoken();
        assert_eq!(env.verify_text("Quote: 3 days."), Ok(()));
    }

    #[test]
    fn a_changed_answer_is_refused() {
        let (_, env) = spoken();
        assert_eq!(env.verify_text("Quote: 2 days."), Err(PerspectiveError::TextHash));
    }

    #[test]
    fn a_changed_field_breaks_the_signature() {
        let (_, mut env) = spoken();
        env.seq += 1;
        assert_eq!(env.verify(), Err(PerspectiveError::Signature));
    }

    #[test]
    fn non_ascii_fields_are_refused_before_signing() {
        let key = PerspectiveKey::from_secret_bytes(&[7u8; 32]);
        let err = key.speak("läb", "n", 1, "p", "t", "a").unwrap_err();
        assert_eq!(err, PerspectiveError::NotAscii("principal"));
    }

    #[test]
    fn the_binding_ties_envelopes_to_the_wireguard_identity() {
        let (key, env) = spoken();
        let binding = key.bind("lab", WG).unwrap();
        assert_eq!(binding.verify(), Ok(()));
        assert_eq!(env.verify_bound(&binding), Ok(()));
        let other = PerspectiveKey::from_secret_bytes(&[9u8; 32]).bind("lab", WG).unwrap();
        assert_eq!(env.verify_bound(&other), Err(PerspectiveError::Unbound));
    }

    #[test]
    fn a_binding_with_a_bad_wireguard_key_is_refused() {
        let key = PerspectiveKey::from_secret_bytes(&[7u8; 32]);
        assert_eq!(key.bind("lab", "short").unwrap_err(), PerspectiveError::Encoding("wg_public_key"));
    }

    #[test]
    fn the_key_survives_a_round_trip_through_its_secret_bytes() {
        let key = PerspectiveKey::generate();
        let again = PerspectiveKey::from_secret_bytes(&key.secret_bytes());
        assert_eq!(key.public_b64url(), again.public_b64url());
    }
}
