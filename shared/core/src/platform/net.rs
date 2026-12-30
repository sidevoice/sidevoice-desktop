//! What the app says to a paired machine: a request ([`send`]) or the call's socket ([`open_socket`]). The one way out of
//! the app that carries a device's token or a pairing secret.
//!
//! **Which address is trusted how** is decided here, from the address alone ([`trust`]), before anything is connected, and
//! never again after a failure:
//!
//! - a **loopback** address asked for with no machine's key is this computer: plain (`http`, `ws`), the only place anything
//!   is. With the key of a machine it is a way to that machine (a tunnel), and must prove the key as any other;
//! - an **IP address**, a name without a dot, or a name no public authority can vouch for (`.local`, `.lan`, …) is the
//!   machine itself: TLS 1.3 in which the machine proves, by signing the handshake, that it holds the key the person paired
//!   with (its fingerprint). Nothing else is looked at (names, dates, authorities), and nothing else will do;
//! - a **public name** is somebody's server in front of the machine, a proxy of the person's own: TLS the system trusts,
//!   as for any site. That server reads everything, so the page says so.
//!
//! Nothing is sent until the other end has proved itself, no redirect is followed, and no failure is answered by trying
//! another way: [`NetError::Untrusted`] and [`NetError::Unencrypted`] are answers of their own, for the page to say what
//! happened.
//!
//! What differs per OS is whose TLS does it (`Os`). Every one uses the bundled one today (`net/bundled.rs`); the interface
//! is requests and sockets, not a stream of bytes, because that is all a system's own would give.

use std::net::IpAddr;
use std::time::Duration;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use futures_util::{Sink, Stream};
use tokio_tungstenite::tungstenite;
use url::{Host, Url};

pub use tokio_tungstenite::tungstenite::Message;

mod bundled;
#[cfg_attr(target_os = "macos", path = "net/macos.rs")]
#[cfg_attr(target_os = "windows", path = "net/windows.rs")]
#[cfg_attr(target_os = "linux", path = "net/linux.rs")]
#[cfg_attr(target_os = "ios", path = "net/ios.rs")]
#[cfg_attr(target_os = "android", path = "net/android.rs")]
mod imp;
use imp::Native;

/// What differs per OS: whose TLS speaks to a machine. An implementation connects exactly as `trust` says or fails, and
/// for [`Trust::Key`] checks both the key's fingerprint and the handshake's signature on every connection.
trait Os {
    async fn send(request: Request, url: Url, trust: Trust) -> Result<Response, NetError>;
    async fn open_socket(request: SocketRequest, url: Url, trust: Trust) -> Result<Socket, NetError>;
}

/// The SHA-256 of a machine's public key (its SubjectPublicKeyInfo), as a pairing keeps it: 43 characters of base64url.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Fingerprint([u8; 32]);

impl Fingerprint {
    pub fn parse(text: &str) -> Option<Self> {
        URL_SAFE_NO_PAD.decode(text).ok()?.try_into().ok().map(Self)
    }
}

/// How the other end of an address proves itself.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Trust {
    /// It is this computer: nothing to prove, and nothing on the way.
    Loopback,
    /// It holds the paired machine's key.
    Key(Fingerprint),
    /// The system trusts its certificate for the name asked.
    System,
}

/// Why nothing came back.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NetError {
    /// An address nothing may be sent to: not a URL, plain to another computer, or the machine's own with no key to check.
    Address,
    /// Nobody answered there.
    Unreachable,
    /// Something answered and could not prove it is the machine.
    Untrusted,
    /// A public name answered with a certificate the system does not trust: the machine itself perhaps, which has none for a
    /// name.
    Uncertified,
    /// Something answered without encryption: a Sidevoice from before it had any, or somebody in between.
    Unencrypted,
    /// No answer in the time given.
    Timeout,
    /// The answer broke off, or was longer than the app takes.
    Interrupted,
}

impl NetError {
    /// The key the page reads it by.
    pub fn key(self) -> &'static str {
        match self {
            Self::Address => "machine_address",
            Self::Unreachable => "machine_unreachable",
            Self::Untrusted => "machine_untrusted",
            Self::Uncertified => "machine_uncertified",
            Self::Unencrypted => "machine_unencrypted",
            Self::Timeout => "machine_timeout",
            Self::Interrupted => "machine_interrupted",
        }
    }
}

impl NetError {
    /// The same failure where the system's certificates were to vouch for a public name.
    fn under(self, trust: Trust) -> Self {
        match (self, trust) {
            (Self::Untrusted, Trust::System) => Self::Uncertified,
            _ => self,
        }
    }
}

/// One request to a machine.
pub struct Request {
    pub url: String,
    /// The paired machine's fingerprint: what an address of its own must prove.
    pub machine: Option<String>,
    pub method: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<String>,
    pub timeout: Duration,
}

pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// One websocket to a machine.
pub struct SocketRequest {
    pub url: String,
    /// As [`Request::machine`].
    pub machine: Option<String>,
    pub protocols: Vec<String>,
    pub headers: Vec<(&'static str, String)>,
}

/// An open websocket: the frames of the other end, and where this end's go (a close frame included).
pub trait Frames:
    Stream<Item = Result<Message, tungstenite::Error>> + Sink<Message, Error = tungstenite::Error> + Send + Unpin
{
}
impl<S> Frames for S where
    S: Stream<Item = Result<Message, tungstenite::Error>> + Sink<Message, Error = tungstenite::Error> + Send + Unpin
{
}
pub type Socket = Box<dyn Frames>;

/// Sends `request` over TLS and answers what came back, whatever its status. An `https` address only: what the page asks
/// of this computer's own core it asks itself.
pub async fn send(request: Request) -> Result<Response, NetError> {
    let (url, trust) = checked(&request.url, "https", request.machine.as_deref())?;
    if trust == Trust::Loopback {
        return Err(NetError::Address);
    }
    let timeout = request.timeout;
    let answer =
        tokio::time::timeout(timeout, Native::send(request, url, trust)).await.unwrap_or(Err(NetError::Timeout));
    answer.map_err(|error| error.under(trust))
}

/// Opens a websocket: `wss`, or `ws` to this computer's own core, which is asked for with no machine's key.
pub async fn open_socket(request: SocketRequest) -> Result<Socket, NetError> {
    let (url, trust) = checked(&request.url, "wss", request.machine.as_deref())?;
    Native::open_socket(request, url, trust).await.map_err(|error| error.under(trust))
}

/// Whether [`open_socket`] would connect to `url` at all, without trying: for refusing a command at once.
pub fn socket_allowed(url: &str, machine: Option<&str>) -> Result<(), NetError> {
    checked(url, "wss", machine).map(|_| ())
}

/// `url` read, and how its other end must prove itself; refused when it is not `secure`'s scheme, or its plain form
/// (`http`, `ws`) to this computer.
fn checked(url: &str, secure: &str, machine: Option<&str>) -> Result<(Url, Trust), NetError> {
    let url = Url::parse(url).map_err(|_| NetError::Address)?;
    let key = machine.and_then(Fingerprint::parse);
    let trust = trust(&url, key).ok_or(NetError::Address)?;
    // The loopback address a machine lists is its own view of itself: here it would be somebody else.
    if trust == Trust::Loopback && machine.is_some() {
        return Err(NetError::Address);
    }
    let plain = secure.strip_suffix('s').unwrap_or(secure);
    let scheme = if trust == Trust::Loopback { plain } else { secure };
    if url.scheme() != scheme {
        return Err(NetError::Address);
    }
    Ok((url, trust))
}

/// Endings no public certificate authority vouches for: a name under one is on somebody's own network.
const PRIVATE_ENDINGS: [&str; 7] = ["local", "localhost", "lan", "home", "internal", "localdomain", "home.arpa"];

/// The rule of this module's head. `None`: an address of the machine's own and no key to check it by.
fn trust(url: &Url, machine: Option<Fingerprint>) -> Option<Trust> {
    let of_machine = || machine.map(Trust::Key);
    // `url` reads every spelling of an IP address (hexadecimal, one number, IPv4 inside IPv6) as the address it is.
    match url.host()? {
        Host::Ipv4(ip) if ip.is_loopback() => loopback(url, of_machine),
        Host::Ipv6(ip) if IpAddr::V6(ip).to_canonical().is_loopback() => loopback(url, of_machine),
        Host::Ipv4(_) | Host::Ipv6(_) => of_machine(),
        Host::Domain(name) => {
            let name = name.strip_suffix('.').unwrap_or(name).to_ascii_lowercase();
            if name == "localhost" {
                return loopback(url, of_machine);
            }
            let private = !name.contains('.')
                || PRIVATE_ENDINGS.iter().any(|end| name.strip_suffix(end).is_some_and(|rest| rest.ends_with('.')));
            if private {
                of_machine()
            } else {
                Some(Trust::System)
            }
        }
    }
}

/// This computer: plain as written, and the machine's own key where TLS was asked of it.
fn loopback(url: &Url, of_machine: impl Fn() -> Option<Trust>) -> Option<Trust> {
    if matches!(url.scheme(), "http" | "ws") {
        Some(Trust::Loopback)
    } else {
        of_machine()
    }
}

#[cfg(test)]
mod tests;
