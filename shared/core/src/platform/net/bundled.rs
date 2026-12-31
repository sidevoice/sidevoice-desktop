//! The TLS the app carries itself (rustls on aws-lc-rs), for the systems whose own is not used: one configuration per way
//! of trusting, the same for a request (reqwest) and for the call's socket (tungstenite).

use std::collections::HashMap;
use std::error::Error;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::client::Resumption;
use rustls::crypto::{verify_tls13_signature, CryptoProvider};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::server::ParsedCertificate;
use rustls::{CertificateError, ClientConfig, DigitallySignedStruct, SignatureScheme};
use sha2::{Digest, Sha256};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use url::{Host, Url};

use super::{Fingerprint, NetError, Request, Response, Socket, SocketRequest, Trust};

/// The most of an answer's body the app takes.
const MAX_BODY: usize = 16 * 1024 * 1024;
/// How long a connection no request uses is kept: a phone that changed network leaves dead ones behind.
const IDLE: Duration = Duration::from_secs(15);

/// Accepts the machine whose key has this fingerprint, and nobody else: the certificate must carry that key **and** the
/// handshake must be signed by it. The certificate alone proves nothing, as anyone who connected to the machine has a copy.
#[derive(Debug)]
struct Pinned {
    machine: Fingerprint,
    provider: Arc<CryptoProvider>,
}

impl ServerCertVerifier for Pinned {
    /// Names, dates and issuers are not looked at: the key is the identity, and a phone's clock may be wrong.
    fn verify_server_cert(
        &self,
        certificate: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _name: &ServerName<'_>,
        _ocsp: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let key = ParsedCertificate::try_from(certificate)?.subject_public_key_info();
        if Sha256::digest(key.as_ref())[..] == self.machine.0 {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(CertificateError::ApplicationVerificationFailure.into())
        }
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _certificate: &CertificateDer<'_>,
        _signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        // Never reached: `config` offers TLS 1.3 only.
        Err(rustls::Error::General("a machine speaks TLS 1.3".into()))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(message, certificate, signature, &self.provider.signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider.signature_verification_algorithms.supported_schemes()
    }
}

/// The TLS of a way of trusting. `None` for this computer, which has none.
fn config(trust: Trust) -> Result<Option<ClientConfig>, rustls::Error> {
    use rustls_platform_verifier::BuilderVerifierExt;
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let builder = ClientConfig::builder_with_provider(Arc::clone(&provider));
    Ok(match trust {
        Trust::Loopback => None,
        Trust::System => {
            Some(builder.with_safe_default_protocol_versions()?.with_platform_verifier()?.with_no_client_auth())
        }
        Trust::Key(machine) => {
            let mut config = builder
                .with_protocol_versions(&[&rustls::version::TLS13])?
                .dangerous()
                .with_custom_certificate_verifier(Arc::new(Pinned { machine, provider }))
                .with_no_client_auth();
            // A resumed connection carries no certificate, so nobody would check one: every connection starts anew.
            config.resumption = Resumption::disabled();
            Some(config)
        }
    })
}

/// One client per way of trusting, kept for its open connections: one opened to a machine is only ever used for it.
static CLIENTS: LazyLock<Mutex<HashMap<Trust, reqwest::Client>>> = LazyLock::new(Mutex::default);

fn client(trust: Trust) -> Result<reqwest::Client, NetError> {
    let mut clients = CLIENTS.lock().unwrap();
    if let Some(client) = clients.get(&trust) {
        return Ok(client.clone());
    }
    let tls = config(trust).ok().flatten().ok_or(NetError::Address)?;
    let client = reqwest::Client::builder()
        .tls_backend_preconfigured(tls)
        .https_only(true)
        // A redirect would hand the secret, in the body or the headers, to wherever it points.
        .redirect(reqwest::redirect::Policy::none())
        // A proxy named in the environment is not one the person chose for their machine.
        .no_proxy()
        .pool_idle_timeout(IDLE)
        .build()
        .map_err(|_| NetError::Address)?;
    clients.insert(trust, client.clone());
    Ok(client)
}

pub(super) async fn send(request: Request, url: Url, trust: Trust) -> Result<Response, NetError> {
    let method = request.method.parse::<reqwest::Method>().map_err(|_| NetError::Address)?;
    let mut asked = client(trust)?.request(method, url);
    for (name, value) in &request.headers {
        asked = asked.header(name, value);
    }
    if let Some(body) = request.body {
        asked = asked.body(body);
    }
    let mut answer = asked.send().await.map_err(|error| why(&error))?;
    let status = answer.status().as_u16();
    let headers = answer
        .headers()
        .iter()
        .filter_map(|(name, value)| Some((name.to_string(), value.to_str().ok()?.to_owned())))
        .collect();
    let mut body = Vec::new();
    while let Some(part) = answer.chunk().await.map_err(|_| NetError::Interrupted)? {
        if body.len() + part.len() > MAX_BODY {
            return Err(NetError::Interrupted);
        }
        body.extend_from_slice(&part);
    }
    Ok(Response { status, headers, body })
}

pub(super) async fn open_socket(request: SocketRequest, url: Url, trust: Trust) -> Result<Socket, NetError> {
    let mut handshake = url.as_str().into_client_request().map_err(|_| NetError::Address)?;
    let offered = (!request.protocols.is_empty()).then(|| ("Sec-WebSocket-Protocol", request.protocols.join(", ")));
    for (name, value) in offered.into_iter().chain(request.headers) {
        let value = HeaderValue::from_str(&value).map_err(|_| NetError::Address)?;
        handshake.headers_mut().insert(name, value);
    }
    let port = url.port_or_known_default().ok_or(NetError::Address)?;
    let tcp = match (url.host().ok_or(NetError::Address)?, trust) {
        // The name `localhost` is not asked of a resolver, which could say it is elsewhere.
        (Host::Domain(_), Trust::Loopback) => {
            let own = [SocketAddr::from((Ipv4Addr::LOCALHOST, port)), SocketAddr::from((Ipv6Addr::LOCALHOST, port))];
            TcpStream::connect(&own[..]).await
        }
        (Host::Domain(name), _) => TcpStream::connect((name, port)).await,
        (Host::Ipv4(ip), _) => TcpStream::connect((ip, port)).await,
        (Host::Ipv6(ip), _) => TcpStream::connect((ip, port)).await,
    }
    .map_err(|_| NetError::Unreachable)?;
    let _ = tcp.set_nodelay(true);
    let Some(tls) = config(trust).map_err(|_| NetError::Address)? else {
        let opened = tokio_tungstenite::client_async(handshake, tcp).await;
        return opened.map(|(socket, _)| Box::new(socket) as Socket).map_err(|_| NetError::Unreachable);
    };
    let name = match url.host().ok_or(NetError::Address)? {
        Host::Domain(name) => ServerName::try_from(name.to_owned()).map_err(|_| NetError::Address)?,
        Host::Ipv4(ip) => ServerName::IpAddress(std::net::IpAddr::V4(ip).into()),
        Host::Ipv6(ip) => ServerName::IpAddress(std::net::IpAddr::V6(ip).into()),
    };
    let tls = tokio_rustls::TlsConnector::from(Arc::new(tls)).connect(name, tcp).await.map_err(|error| why(&error))?;
    let opened = tokio_tungstenite::client_async(handshake, tls).await;
    opened.map(|(socket, _)| Box::new(socket) as Socket).map_err(|_| NetError::Unreachable)
}

/// What a connection that did not open failed on: the TLS error, if one is in the error's causes, tells an impostor and a
/// machine without encryption from nobody there.
fn why(error: &(dyn Error + 'static)) -> NetError {
    let mut cause = Some(error);
    while let Some(error) = cause {
        // An `io::Error` hides what it carries from `source`.
        let carried = error.downcast_ref::<std::io::Error>().and_then(|io| io.get_ref());
        if let Some(carried) = carried {
            cause = Some(carried);
            continue;
        }
        match error.downcast_ref::<rustls::Error>() {
            Some(rustls::Error::InvalidCertificate(_)) => return NetError::Untrusted,
            Some(rustls::Error::InvalidMessage(_)) => return NetError::Unencrypted,
            _ => cause = error.source(),
        }
    }
    NetError::Unreachable
}
