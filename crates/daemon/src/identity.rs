//! The daemon's certificate. Clients pin its fingerprint, so it is created
//! once and kept.

use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result};
use remoteanything_protocol::handshake::{self, Hash};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};

use crate::files;

/// The TLS implementation, also for the client.
///
/// rustls prefers aws-lc for its post-quantum key exchange, but that needs a C
/// toolchain to build. ring supports everything a phone negotiates today.
#[allow(deprecated)]
pub fn crypto() -> rustls::crypto::CryptoProvider {
    rustls::crypto::ring::default_provider()
}

pub struct Identity {
    pub fingerprint: Hash,
    pub tls: Arc<rustls::ServerConfig>,
}

impl Identity {
    pub fn load_or_create(state: &Path) -> Result<Identity> {
        let (cert_path, key_path) = (state.join("server.crt"), state.join("server.key"));
        let (cert, key) = match (files::read_optional(&cert_path)?, files::read_optional(&key_path)?) {
            (Some(c), Some(k)) => (c, k),
            (None, None) => {
                let made = rcgen::generate_simple_self_signed(vec!["remoteanything.local".to_string()])?;
                let (c, k) = (made.cert.der().to_vec(), made.signing_key.serialize_der());
                files::write_private(&key_path, &k)?;
                files::write_private(&cert_path, &c)?;
                (c, k)
            }
            // Making a new one silently would unpair every phone.
            _ => anyhow::bail!("only one of {} and server.key exists", cert_path.display()),
        };
        let fingerprint = handshake::fingerprint(&cert);
        let provider = Arc::new(crypto());
        let tls = rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()?
            .with_no_client_auth()
            .with_single_cert(
                vec![CertificateDer::from(cert)],
                PrivateKeyDer::from(PrivatePkcs8KeyDer::from(key)),
            )
            .context("the stored certificate cannot be used")?;
        Ok(Identity { fingerprint, tls: Arc::new(tls) })
    }

    pub fn server_id(&self) -> String {
        self.fingerprint[..8].iter().map(|b| format!("{b:02x}")).collect()
    }
}
