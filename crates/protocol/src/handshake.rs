//! Hashes and encodings used for pairing and authentication.
//!
//! Signing itself is left to the caller so that this crate stays free of key
//! handling; it defines precisely which bytes are signed or compared.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

pub type Hash = [u8; 32];
/// Random value contributed by each side.
pub type Nonce = [u8; 32];

pub fn encode(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

pub fn decode<const N: usize>(text: &str) -> Result<[u8; N], String> {
    URL_SAFE_NO_PAD
        .decode(text)
        .ok()
        .and_then(|v| v.try_into().ok())
        .ok_or_else(|| format!("expected {N} bytes in base64url without padding"))
}

/// SHA-256 over a label and length-prefixed fields, so fields cannot run together.
fn tagged(label: &str, fields: &[&[u8]]) -> Hash {
    let mut h = Sha256::new();
    for f in std::iter::once(&label.as_bytes()).chain(fields) {
        h.update((f.len() as u32).to_be_bytes());
        h.update(f);
    }
    h.finalize().into()
}

/// SHA-256 of the server certificate in DER form.
pub fn fingerprint(cert_der: &[u8]) -> Hash {
    Sha256::digest(cert_der).into()
}

/// Public identifier of a device, derived from its key.
pub fn device_id(device_key: &[u8; 32]) -> String {
    tagged("remoteanything/1 device", &[device_key])[..16].iter().map(|b| format!("{b:02x}")).collect()
}

/// Sent before the server reveals its nonce, so neither side can steer the code.
pub fn commitment(client_nonce: &Nonce) -> Hash {
    tagged("remoteanything/1 commit", &[client_nonce])
}

/// Everything both sides must have seen identically during pairing.
pub struct Transcript<'a> {
    pub fingerprint: &'a Hash,
    pub device_key: &'a [u8; 32],
    pub device_name: &'a str,
    pub client_nonce: &'a Nonce,
    pub server_nonce: &'a Nonce,
}

impl Transcript<'_> {
    pub fn hash(&self) -> Hash {
        tagged(
            "remoteanything/1 pair",
            &[
                self.fingerprint,
                self.device_key,
                self.device_name.as_bytes(),
                self.client_nonce,
                self.server_nonce,
            ],
        )
    }
}

/// Six digits shown on both screens. A relay in the middle has two different
/// certificates in play and therefore gets two different codes.
pub fn comparison_code(transcript: &Hash) -> String {
    let h = tagged("remoteanything/1 code", &[transcript]);
    let n = u64::from_be_bytes(h[..8].try_into().expect("eight bytes")) % 1_000_000;
    format!("{n:06}")
}

/// Proof that the client scanned the QR code.
pub fn qr_proof(secret: &[u8], transcript: &Hash) -> Hash {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret).expect("HMAC takes keys of any size");
    mac.update(transcript);
    mac.finalize().into_bytes().into()
}

/// Message signed by the device key to authenticate a connection. It contains
/// the certificate, so a signature obtained by another server is worthless.
pub fn auth_message(fingerprint: &Hash, server_nonce: &Nonce, device_id: &str) -> Hash {
    tagged("remoteanything/1 auth", &[fingerprint, server_nonce, device_id.as_bytes()])
}

pub fn same(a: &Hash, b: &Hash) -> bool {
    a.ct_eq(b).into()
}

/// Contents of the pairing QR code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairingUri {
    pub fingerprint: Hash,
    pub secret: [u8; 16],
    /// `host:port`.
    pub address: String,
}

impl std::fmt::Display for PairingUri {
    /// The part after `#` stays in the browser.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (address, fp, secret) = (&self.address, encode(&self.fingerprint), encode(&self.secret));
        write!(f, "https://{address}/#pair?v=1&fp={fp}&s={secret}")
    }
}

impl std::str::FromStr for PairingUri {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        let parts = s.trim().strip_prefix("https://").and_then(|s| s.split_once("/#pair?"));
        let (address, query) = parts.ok_or("not a RemoteAnything pairing link")?;
        let (mut version, mut fp, mut secret) = (None, None, None);
        for (k, v) in query.split('&').filter_map(|p| p.split_once('=')) {
            match k {
                "v" => version = Some(v),
                "fp" => fp = Some(decode(v)?),
                "s" => secret = Some(decode(v)?),
                _ => {}
            }
        }
        if version != Some("1") {
            return Err("unsupported pairing link version".into());
        }
        Ok(PairingUri {
            fingerprint: fp.ok_or("pairing link has no fingerprint")?,
            secret: secret.ok_or("pairing link has no secret")?,
            address: address.to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn transcript(fp: u8, name: &str) -> Hash {
        Transcript {
            fingerprint: &[fp; 32],
            device_key: &[2; 32],
            device_name: name,
            client_nonce: &[3; 32],
            server_nonce: &[4; 32],
        }
        .hash()
    }

    /// Fixed values other implementations can test against; listed in PROTOCOL.md.
    #[test]
    fn test_vectors() {
        let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
        let t = transcript(1, "Pixel");
        let got = [
            device_id(&[2; 32]),
            hex(&commitment(&[3; 32])),
            hex(&t),
            comparison_code(&t),
            hex(&qr_proof(&[5; 16], &t)),
            hex(&auth_message(&[1; 32], &[4; 32], &device_id(&[2; 32]))),
        ];
        let doc = include_str!("../../../docs/PROTOCOL.md");
        for v in &got {
            assert!(doc.contains(v.as_str()), "PROTOCOL.md lacks the vector {v}; all: {got:#?}");
        }
    }

    #[test]
    fn code_depends_on_certificate_and_name() {
        assert_ne!(comparison_code(&transcript(1, "a")), comparison_code(&transcript(9, "a")));
        assert_ne!(transcript(1, "a"), transcript(1, "b"));
        assert_ne!(tagged("x", &[b"ab", b"c"]), tagged("x", &[b"a", b"bc"]));
    }

    #[test]
    fn pairing_uri_round_trip() {
        for address in ["192.168.1.5:9797", "[fd7a::1]:9797", "desk.local:9797"] {
            let uri = PairingUri { fingerprint: [7; 32], secret: [8; 16], address: address.into() };
            assert_eq!(uri.to_string().parse::<PairingUri>().unwrap(), uri);
        }
        for bad in [
            "https://example.org",
            "http://a/#pair?v=1",
            "https://a/#pair?v=2&fp=a&s=b",
            "https://a/#pair?v=1&fp=AAAA&s=AAAA",
        ] {
            assert!(bad.parse::<PairingUri>().is_err(), "{bad}");
        }
    }
}
