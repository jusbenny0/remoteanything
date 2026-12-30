//! The daemon's certificates. Clients pin the fingerprint of its own one, so it
//! is created once and kept. Browsers that ask for the Tailscale name may get
//! another one that they trust.

use std::path::Path;
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, ensure};
use remoteanything_protocol::handshake::{self, Hash};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::server::{ClientHello, ResolvesServerCert};
use rustls::sign::CertifiedKey;

use crate::files;

pub struct Identity {
    pub fingerprint: Hash,
    pub tls: Arc<rustls::ServerConfig>,
    certificates: Arc<Certificates>,
}

#[derive(Debug)]
struct Certificates {
    own: Arc<CertifiedKey>,
    /// Issued for this name by an authority.
    trusted: Mutex<Option<(String, Arc<CertifiedKey>)>>,
}

impl ResolvesServerCert for Certificates {
    fn resolve(&self, hello: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        let asked = hello.server_name();
        let trusted = self.trusted.lock().unwrap();
        let fits = trusted.as_ref().filter(|(name, _)| asked.is_some_and(|a| a.eq_ignore_ascii_case(name)));
        Some(fits.map_or(&self.own, |(_, key)| key).clone())
    }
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
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let key = PrivateKeyDer::from(PrivatePkcs8KeyDer::from(key));
        let own = CertifiedKey::from_der(vec![CertificateDer::from(cert)], key, &provider)
            .context("the stored certificate cannot be used")?;
        let certificates = Arc::new(Certificates { own: Arc::new(own), trusted: Mutex::default() });
        let tls = rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()?
            .with_no_client_auth()
            .with_cert_resolver(certificates.clone());
        Ok(Identity { fingerprint, tls: Arc::new(tls), certificates })
    }

    /// Uses a certificate, with its key in the same PEM text, for connections
    /// that ask for this name.
    pub fn trust(&self, name: &str, pem: &[u8]) -> Result<()> {
        let chain = CertificateDer::pem_slice_iter(pem).collect::<Result<Vec<_>, _>>()?;
        ensure!(!chain.is_empty(), "there is no certificate");
        let key = PrivateKeyDer::from_pem_slice(pem)?;
        let key = CertifiedKey::from_der(chain, key, self.tls.crypto_provider())?;
        *self.certificates.trusted.lock().unwrap() = Some((name.to_string(), Arc::new(key)));
        Ok(())
    }

    pub fn distrust(&self) {
        *self.certificates.trusted.lock().unwrap() = None;
    }

    /// The name that browsers accept without a warning.
    pub fn trusted_name(&self) -> Option<String> {
        self.certificates.trusted.lock().unwrap().as_ref().map(|(name, _)| name.clone())
    }

    pub fn server_id(&self) -> String {
        self.fingerprint[..8].iter().map(|b| format!("{b:02x}")).collect()
    }
}
