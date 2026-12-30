//! A small client for the RemoteAnything protocol.

pub mod doctor;
pub mod host;
pub mod text;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use ed25519_dalek::{Signer, SigningKey};
use futures_util::{SinkExt, StreamExt};
use remoteanything_protocol::PROTOCOL_VERSION;
use remoteanything_protocol::handshake::{self, Hash, Nonce, Transcript, decode, encode};
use remoteanything_protocol::message::{Envelope, ErrorCode, PairMethod, Reply, Request, ServerMessage};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{WebPkiSupportedAlgorithms, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{DigitallySignedStruct, SignatureScheme};
use tokio::net::TcpStream;
use tokio::time::timeout;
use tokio_rustls::client::TlsStream;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;

const CONNECT: Duration = Duration::from_secs(5);

/// Accepts exactly the pinned certificate, or, while pairing by code, any
/// certificate, which it remembers.
#[derive(Debug)]
struct Pin {
    expected: Option<Hash>,
    seen: Mutex<Option<Hash>>,
    algorithms: WebPkiSupportedAlgorithms,
}

impl ServerCertVerifier for Pin {
    fn verify_server_cert(
        &self,
        cert: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let fingerprint = handshake::fingerprint(cert);
        *self.seen.lock().unwrap() = Some(fingerprint);
        match &self.expected {
            Some(e) if !handshake::same(e, &fingerprint) => {
                Err(rustls::Error::General("this is a different computer than the paired one".into()))
            }
            _ => Ok(ServerCertVerified::assertion()),
        }
    }

    // The certificate is public. Only these signatures prove that the server owns it.
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(message, cert, dss, &self.algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(message, cert, dss, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

/// Connects to `host:port` over TLS and returns the fingerprint it showed.
pub async fn secure(address: &str, pin: Option<Hash>) -> Result<(TlsStream<TcpStream>, Hash)> {
    let tcp = timeout(CONNECT, TcpStream::connect(address))
        .await
        .map_err(|_| anyhow!("{address} does not answer"))?
        .with_context(|| format!("cannot connect to {address}"))?;
    tcp.set_nodelay(true)?;
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let algorithms = provider.signature_verification_algorithms;
    let verifier = Arc::new(Pin { expected: pin, seen: Mutex::new(None), algorithms });
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .dangerous()
        .with_custom_certificate_verifier(verifier.clone())
        .with_no_client_auth();
    let connector = tokio_rustls::TlsConnector::from(Arc::new(config));
    // Never the real name, which could select another certificate.
    let name = ServerName::try_from("remoteanything.local")?;
    let tls = timeout(CONNECT, connector.connect(name, tcp)).await??;
    let fingerprint = verifier.seen.lock().unwrap().context("no certificate received")?;
    Ok((tls, fingerprint))
}

/// An error reported by the server.
#[derive(Debug)]
pub struct Refused {
    pub code: ErrorCode,
    pub message: String,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({:?})", self.message, self.code)
    }
}

impl std::error::Error for Refused {}

pub struct Client {
    #[doc(hidden)] // Tests send broken messages.
    pub socket: WebSocketStream<TlsStream<TcpStream>>,
    pub fingerprint: Hash,
    pub server_id: String,
    pub server_name: String,
    /// Addresses the server reported when authenticating.
    pub addresses: Vec<String>,
    /// Challenge of this connection, signed when authenticating.
    pub nonce: Nonce,
    next_id: u64,
}

impl Client {
    /// Connects to `host:port`. Without a pin, the caller must verify the
    /// fingerprint by comparing the pairing code.
    pub async fn connect(address: &str, pin: Option<Hash>) -> Result<Client> {
        let (tls, fingerprint) = secure(address, pin).await?;
        // The address itself: the computer refuses names it cannot be sure of.
        let url = format!("wss://{}/", tls.get_ref().0.peer_addr()?);
        let (socket, _) = timeout(CONNECT, tokio_tungstenite::client_async(url, tls)).await??;
        let mut client = Client {
            socket,
            fingerprint,
            server_id: String::new(),
            server_name: String::new(),
            addresses: Vec::new(),
            nonce: [0; 32],
            next_id: 1,
        };
        match client.receive().await? {
            ServerMessage::Hello { protocol: PROTOCOL_VERSION, server_id, server_name, nonce, .. } => {
                client.nonce = decode(&nonce).map_err(anyhow::Error::msg)?;
                client.server_id = server_id;
                client.server_name = server_name;
                Ok(client)
            }
            ServerMessage::Hello { protocol, .. } => bail!("the computer speaks protocol {protocol}"),
            other => bail!("unexpected greeting: {other:?}"),
        }
    }

    /// Sends the pairing request and returns the code both screens show.
    pub async fn request_pairing(
        &mut self,
        key: &SigningKey,
        device_name: &str,
        qr_secret: Option<&[u8]>,
    ) -> Result<String> {
        let client_nonce: Nonce = remoteanything_daemon::files::random();
        let device_key = key.verifying_key().to_bytes();
        self.send(Request::PairRequest {
            protocol: PROTOCOL_VERSION,
            method: if qr_secret.is_some() { PairMethod::Qr } else { PairMethod::Pin },
            device_name: device_name.to_string(),
            device_key: encode(&device_key),
            commitment: encode(&handshake::commitment(&client_nonce)),
        })
        .await?;
        let ServerMessage::PairChallenge { nonce } = self.receive().await? else {
            bail!("expected pair.challenge");
        };
        let transcript = Transcript {
            fingerprint: &self.fingerprint,
            device_key: &device_key,
            device_name,
            client_nonce: &client_nonce,
            server_nonce: &decode(&nonce).map_err(anyhow::Error::msg)?,
        }
        .hash();
        self.send(Request::PairReveal {
            nonce: encode(&client_nonce),
            signature: encode(&key.sign(&transcript).to_bytes()),
            proof: qr_secret.map(|s| encode(&handshake::qr_proof(s, &transcript))),
        })
        .await?;
        match self.receive().await? {
            ServerMessage::PairPending => Ok(handshake::comparison_code(&transcript)),
            other => bail!("expected pair.pending, got {other:?}"),
        }
    }

    /// Waits until the person at the computer decides.
    pub async fn finish_pairing(&mut self) -> Result<String> {
        match self.receive().await? {
            ServerMessage::PairDone { device_id, .. } => Ok(device_id),
            other => bail!("expected pair.done, got {other:?}"),
        }
    }

    pub async fn authenticate(&mut self, key: &SigningKey) -> Result<()> {
        let device_id = handshake::device_id(&key.verifying_key().to_bytes());
        let message = handshake::auth_message(&self.fingerprint, &self.nonce, &device_id);
        let signature = encode(&key.sign(&message).to_bytes());
        self.send(Request::Auth { protocol: PROTOCOL_VERSION, device_id, signature }).await?;
        match self.receive().await? {
            ServerMessage::AuthOk { addresses, .. } => {
                self.addresses = addresses;
                Ok(())
            }
            other => bail!("expected auth.ok, got {other:?}"),
        }
    }

    /// Sends a request and waits for its answer.
    pub async fn request(&mut self, request: Request) -> Result<Reply> {
        let id = self.next_id;
        self.next_id += 1;
        self.write(&Envelope { id: Some(id), request }).await?;
        loop {
            if let ServerMessage::Result { id: got, data } = self.receive().await?
                && got == id
            {
                return Ok(data);
            }
        }
    }

    /// Sends a request that is only answered when it fails.
    pub async fn send(&mut self, request: Request) -> Result<()> {
        self.write(&Envelope { id: None, request }).await
    }

    async fn write(&mut self, envelope: &Envelope) -> Result<()> {
        Ok(self.socket.send(Message::text(serde_json::to_string(envelope)?)).await?)
    }

    /// Next message; errors from the server become [`Refused`].
    pub async fn receive(&mut self) -> Result<ServerMessage> {
        loop {
            match self.socket.next().await.context("the computer closed the connection")?? {
                Message::Text(text) => match serde_json::from_str(&text)? {
                    ServerMessage::Error { code, message, .. } => {
                        return Err(Refused { code, message }.into());
                    }
                    message => return Ok(message),
                },
                Message::Close(_) => bail!("the computer closed the connection"),
                _ => {}
            }
        }
    }

    pub async fn close(mut self) {
        let _ = timeout(Duration::from_secs(1), self.socket.close(None)).await;
    }
}
