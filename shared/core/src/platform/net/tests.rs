//! Attacks on the link to a machine, each against a stand-in on a local port that keeps every byte it is told.
//!
//! These block a release: each is somebody between the app and the machine, or in its place, and asks that the token was
//! never sent. The stand-ins listen on loopback; what is under test is asked of them as TLS with the machine's key, exactly
//! as an address on the network is.

use std::sync::{Arc, Mutex};

use rcgen::{CertificateParams, KeyPair, PublicKeyData};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::server::{ClientHello, ResolvesServerCert};
use rustls::sign::CertifiedKey;
use rustls::ServerConfig;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpListener;

use super::*;

const TOKEN: &str = "the-device-token";

/// A machine's key, and a certificate made from it whose dates `ended` can put in the past.
struct Machine {
    key: KeyPair,
    certificate: CertificateDer<'static>,
}

impl Machine {
    fn new() -> Self {
        Self::valid_until(2999)
    }

    fn valid_until(year: i32) -> Self {
        let key = KeyPair::generate().unwrap();
        let mut params = CertificateParams::default();
        params.not_before = rcgen::date_time_ymd(1990, 1, 1);
        params.not_after = rcgen::date_time_ymd(year, 1, 1);
        let certificate = params.self_signed(&key).unwrap().der().clone();
        Machine { key, certificate }
    }

    fn fingerprint(&self) -> String {
        URL_SAFE_NO_PAD.encode(Sha256::digest(self.key.subject_public_key_info()))
    }
}

/// Shows one certificate and signs with whatever key it is given: what somebody with a copy of the certificate does.
#[derive(Debug)]
struct Shows(Arc<CertifiedKey>);

impl ResolvesServerCert for Shows {
    fn resolve(&self, _: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        Some(Arc::clone(&self.0))
    }
}

fn tls(certificate: &CertificateDer<'static>, key: &KeyPair) -> Arc<ServerConfig> {
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der()));
    let signing = provider.key_provider.load_private_key(key).unwrap();
    // Session tickets are on, as a server that is not ours may have them.
    let config = ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .with_no_client_auth()
        .with_cert_resolver(Arc::new(Shows(Arc::new(CertifiedKey::new(vec![certificate.clone()], signing)))));
    Arc::new(config)
}

/// What a stand-in was told in all (decrypted, where it speaks TLS), and how many of its handshakes were resumed.
#[derive(Clone, Default)]
struct Told(Arc<Mutex<(Vec<u8>, usize)>>);

impl Told {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap().0).into_owned()
    }
}

async fn answer<S: AsyncRead + AsyncWrite + Unpin>(mut stream: S, told: Told, answer: String) {
    let mut part = [0u8; 4096];
    while let Ok(read @ 1..) = stream.read(&mut part).await {
        told.0.lock().unwrap().0.extend_from_slice(&part[..read]);
        // Once the request is whole: its body, the end of its head, or the first bytes of a handshake.
        let heard = &part[..read];
        if heard.ends_with(b"}") || heard.ends_with(b"\r\n\r\n") && !heard.starts_with(b"POST") || heard[0] == 0x16 {
            let _ = stream.write_all(answer.as_bytes()).await;
        }
    }
}

const OK: &str = "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: 11\r\n\r\n{\"ok\":true}";

/// Something that answers every connection with `says`, over `config`'s TLS or, with none, as it comes.
async fn stand_in(config: Option<Arc<ServerConfig>>, says: &str) -> (u16, Told) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (told, says) = (Told::default(), says.to_owned());
    let kept = told.clone();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let (config, told, says) = (config.clone(), kept.clone(), says.clone());
            tokio::spawn(async move {
                let Some(config) = config else { return answer(tcp, told, says).await };
                if let Ok(stream) = tokio_rustls::TlsAcceptor::from(config).accept(tcp).await {
                    if stream.get_ref().1.handshake_kind() == Some(rustls::HandshakeKind::Resumed) {
                        told.0.lock().unwrap().1 += 1;
                    }
                    answer(stream, told, says).await;
                }
            });
        }
    });
    (port, told)
}

fn request(url: String, machine: &str) -> Request {
    Request {
        url,
        machine: Some(machine.to_owned()),
        method: "POST".to_owned(),
        headers: vec![("authorization".to_owned(), format!("Bearer {TOKEN}"))],
        body: Some(r#"{"secret":"one-time"}"#.to_owned()),
        timeout: Duration::from_secs(5),
    }
}

/// The request and the call's socket, both asked of `port` as `machine`: what each came to.
async fn both(port: u16, machine: &str) -> (Result<u16, NetError>, Result<(), NetError>) {
    let sent = send(request(format!("https://127.0.0.1:{port}/api/device/pair"), machine)).await;
    let socket = SocketRequest {
        url: format!("wss://127.0.0.1:{port}/api/presentation/ws"),
        machine: Some(machine.to_owned()),
        protocols: vec!["sidevoice".to_owned(), format!("sidevoice.token.{TOKEN}")],
        headers: Vec::new(),
    };
    let opened = tokio::time::timeout(Duration::from_secs(5), open_socket(socket)).await.expect("in time");
    (sent.map(|answer| answer.status), opened.map(|_| ()))
}

#[tokio::test]
async fn the_paired_machine_is_answered_by() {
    let machine = Machine::new();
    let (port, told) = stand_in(Some(tls(&machine.certificate, &machine.key)), OK).await;
    let answer =
        send(request(format!("https://127.0.0.1:{port}/api/device/pair"), &machine.fingerprint())).await.unwrap();
    assert_eq!((answer.status, &answer.body[..]), (200, &br#"{"ok":true}"#[..]));
    assert!(answer.headers.contains(&("content-type".to_owned(), "application/json".to_owned())));
    let told = told.text();
    assert!(told.starts_with("POST /api/device/pair HTTP/1.1\r\n") && told.contains(TOKEN), "{told}");
}

#[tokio::test]
async fn a_machine_with_another_key_is_refused_before_it_is_told_anything() {
    let (paired, other) = (Machine::new(), Machine::new());
    let (port, told) = stand_in(Some(tls(&other.certificate, &other.key)), OK).await;
    assert_eq!(both(port, &paired.fingerprint()).await, (Err(NetError::Untrusted), Err(NetError::Untrusted)));
    assert_eq!(told.text(), "");
}

/// The certificate is public. Only the machine can sign with its key.
#[tokio::test]
async fn the_machines_certificate_with_another_key_is_refused_before_it_is_told_anything() {
    let (paired, other) = (Machine::new(), Machine::new());
    let (port, told) = stand_in(Some(tls(&paired.certificate, &other.key)), OK).await;
    assert_eq!(both(port, &paired.fingerprint()).await, (Err(NetError::Untrusted), Err(NetError::Untrusted)));
    assert_eq!(told.text(), "");
}

#[tokio::test]
async fn an_answer_without_encryption_is_refused_and_never_followed() {
    let paired = Machine::new();
    let (port, told) = stand_in(None, OK).await;
    let outcome = both(port, &paired.fingerprint()).await;
    assert_eq!(outcome, (Err(NetError::Unencrypted), Err(NetError::Unencrypted)));
    let told = told.text();
    assert!(!told.contains(TOKEN) && !told.contains("one-time") && !told.contains("HTTP/1.1"), "{told}");
}

#[test]
fn nothing_is_plain_but_this_computer() {
    let machine = Machine::new().fingerprint();
    for host in ["192.168.1.20", "10.1.2.3", "100.64.0.1", "169.254.1.1", "[fd12::1]", "[fe80::1]", "mac.local"]
        .into_iter()
        .chain(["mac", "core.example.com", "8.8.8.8", "0.0.0.0", "127.0.0.1.example.com", "x.localhost"])
    {
        for (plain, secure) in [("http", "https"), ("ws", "wss")] {
            let url = format!("{plain}://{host}:10829/");
            assert_eq!(checked(&url, secure, Some(&machine)).err(), Some(NetError::Address), "{url}");
        }
    }
    for host in ["localhost", "LOCALHOST.", "127.0.0.1", "127.9.9.9", "[::1]", "[::ffff:127.0.0.1]", "0x7f.1"] {
        let url = format!("ws://{host}:10829/");
        assert_eq!(checked(&url, "wss", None).map(|(_, trust)| trust), Ok(Trust::Loopback), "{url}");
        // The address another machine gives of itself is not this computer.
        assert_eq!(checked(&url, "wss", Some(&machine)).err(), Some(NetError::Address), "{url}");
    }
    // A request of the page's is never plain, to this computer either.
    assert_eq!(checked("ftp://127.0.0.1/", "https", None).err(), Some(NetError::Address));
}

/// Which end proves itself how: a certificate the system trusts is worth nothing at an address of the machine's own, and
/// the machine's key is not asked of the person's proxy.
#[test]
fn an_address_of_the_machines_own_is_never_trusted_by_its_certificate() {
    let machine = Machine::new().fingerprint();
    let key = Trust::Key(Fingerprint::parse(&machine).unwrap());
    let trusted = |host: &str, machine: Option<&str>| {
        checked(&format!("https://{host}/"), "https", machine).map(|(_, trust)| trust)
    };
    for own in [
        "192.168.1.20",
        "8.8.8.8",
        "[fd12::1]",
        "[2001:db8::1]",
        "[::ffff:192.168.1.20]",
        "127.0.0.1",
        "localhost",
        // Other spellings of 192.168.1.20.
        "0xc0a80114",
        "3232235796",
        "192.168.276",
        "0300.0250.1.24",
        "mac",
        "mac.",
        "mac.local",
        "MAC.Local.",
        "nas.lan",
        "nas.home.arpa",
        "core.internal",
        "x.localhost",
    ] {
        assert_eq!(trusted(own, Some(&machine)), Ok(key), "{own}");
        assert_eq!(trusted(own, None), Err(NetError::Address), "{own}: no key to check");
        assert_eq!(trusted(own, Some("not a fingerprint")), Err(NetError::Address), "{own}");
    }
    for public in ["core.example.com", "mac.tailnet.ts.net", "local.example", "192.168.1.20.nip.io", "xlan.dev"] {
        assert_eq!(trusted(public, Some(&machine)), Ok(Trust::System), "{public}");
        assert_eq!(trusted(public, None), Ok(Trust::System), "{public}");
    }
}

#[tokio::test]
async fn a_public_name_without_a_trusted_certificate_is_not_said_to_be_somebody_else() {
    let machine = Machine::new();
    let key = Trust::Key(Fingerprint::parse(&machine.fingerprint()).unwrap());
    // The machine itself, reached by a name of the internet's: its certificate is its own.
    let (port, told) = stand_in(Some(tls(&machine.certificate, &machine.key)), OK).await;
    let url = format!("https://127.0.0.1:{port}/api/device/pair");
    let asked = request(url.clone(), &machine.fingerprint());
    let refused = Native::send(asked, Url::parse(&url).unwrap(), Trust::System).await.err().unwrap();
    assert_eq!(refused.under(Trust::System), NetError::Uncertified);
    assert_eq!(told.text(), "");
    assert_eq!(NetError::Untrusted.under(Trust::System).key(), "machine_uncertified");
    assert_eq!(NetError::Untrusted.under(key).key(), "machine_untrusted");
    assert_eq!(NetError::Unreachable.under(Trust::System), NetError::Unreachable);
}

#[tokio::test]
async fn neither_the_dates_nor_the_names_of_a_certificate_matter() {
    let ended = Machine::valid_until(1991);
    let (port, _) = stand_in(Some(tls(&ended.certificate, &ended.key)), OK).await;
    assert_eq!(both(port, &ended.fingerprint()).await.0, Ok(200));
}

/// Two machines take turns at one address: no connection is a continuation of an earlier one, which would show no key.
#[tokio::test]
async fn every_connection_checks_the_key_anew() {
    let machine = Machine::new();
    let closes = OK.replace("content-type", "connection: close\r\ncontent-type");
    let (port, told) = stand_in(Some(tls(&machine.certificate, &machine.key)), &closes).await;
    for _ in 0..3 {
        assert_eq!(both(port, &machine.fingerprint()).await.0, Ok(200));
    }
    assert_eq!(told.0.lock().unwrap().1, 0, "none resumed");
}

#[tokio::test]
async fn a_redirect_is_answered_and_not_followed() {
    let machine = Machine::new();
    let (elsewhere, asked) = stand_in(None, OK).await;
    let away = format!("HTTP/1.1 307 Away\r\nlocation: http://127.0.0.1:{elsewhere}/\r\ncontent-length: 0\r\n\r\n");
    let (port, _) = stand_in(Some(tls(&machine.certificate, &machine.key)), &away).await;
    assert_eq!(both(port, &machine.fingerprint()).await.0, Ok(307));
    assert_eq!(asked.text(), "");
}

#[tokio::test]
async fn nobody_there_is_told_from_somebody_else() {
    let port = TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap().port();
    let machine = Machine::new().fingerprint();
    assert_eq!(both(port, &machine).await, (Err(NetError::Unreachable), Err(NetError::Unreachable)));
}
