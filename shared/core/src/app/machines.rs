//! What the page asks of a paired machine besides the call (`window.__sidevoiceHost.host.machines`, docs/BRIDGE.md → "The
//! machine requests"): one request, sent by the app ([`crate::platform::net`]), which checks the machine before it says
//! anything. The page's own `fetch` reaches this computer only (its security policy). Like the call link's, each command
//! takes the generation of the page that sent it.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::oneshot;

use super::{AppHost, PageGeneration};
use crate::platform::net::{self, NetError, Request};
use crate::voice::host::{refusal, LaneAudio, Refusal};

/// The longest a request may take, whatever the page says: past the longest answer a core holds back (25 s, its log).
const LONGEST: Duration = Duration::from_secs(60);

/// A request as the page gives it.
#[derive(Deserialize)]
pub struct MachineRequest {
    /// `https`: a machine's own address, or a public name in front of it.
    url: String,
    /// The paired machine's fingerprint.
    machine: String,
    method: String,
    #[serde(default)]
    headers: Vec<(String, String)>,
    body: Option<String>,
    /// In milliseconds.
    timeout: u64,
}

/// The requests on their way, for the page to give one up: by its page and the key the page gave it.
#[derive(Default)]
pub(super) struct Running(Mutex<HashMap<(u64, String), oneshot::Sender<()>>>);

fn refused(why: NetError) -> Refusal {
    refusal(why.key(), "The machine did not answer the request.")
}

impl<A: LaneAudio> AppHost<A> {
    /// Sends the request, as the page at `origin`, and answers `{status, headers: [[name, value]], body}`, whatever the
    /// status; refused with why nothing came back (`machine_untrusted`, `machine_uncertified`, `machine_unencrypted`,
    /// `machine_unreachable`, `machine_timeout`, `machine_interrupted`, `machine_address`), or `machine_cancelled`.
    pub async fn machine_request(
        &self,
        page: PageGeneration,
        key: String,
        request: MachineRequest,
        origin: Option<String>,
    ) -> Result<Value, Refusal> {
        self.current(page)?;
        let mut headers = request.headers;
        headers.extend(origin.map(|origin| ("origin".to_owned(), origin)));
        let sent = net::send(Request {
            url: request.url,
            machine: Some(request.machine),
            method: request.method,
            headers,
            body: request.body,
            timeout: Duration::from_millis(request.timeout).min(LONGEST),
        });
        let running = &self.inner.requests;
        let (cancel, cancelled) = oneshot::channel();
        running.0.lock().unwrap().insert((page.0, key.clone()), cancel);
        let answer = tokio::select! {
            answer = self.entered(sent) => answer.map_err(refused),
            _ = cancelled => Err(refusal("machine_cancelled", "The page gave the request up.")),
        };
        running.0.lock().unwrap().remove(&(page.0, key));
        let answer = answer?;
        Ok(json!({
            "status": answer.status,
            "headers": answer.headers,
            "body": String::from_utf8_lossy(&answer.body),
        }))
    }

    /// Gives a request up; nothing happens when it has ended.
    pub fn machine_cancel(&self, page: PageGeneration, key: &str) -> Result<(), Refusal> {
        self.current(page)?;
        self.inner.requests.0.lock().unwrap().remove(&(page.0, key.to_owned()));
        Ok(())
    }
}
