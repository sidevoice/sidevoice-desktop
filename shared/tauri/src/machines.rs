//! The machine requests' commands (`window.__sidevoiceHost.host.machines`, docs/BRIDGE.md → "The machine requests"): what
//! the page asks of a paired machine, sent by the app, which checks the machine first. Each is the caller check, the
//! arguments and one call of the application host.

use serde_json::Value;
use sidevoice_shared::app::{AppHost, MachineRequest, PageGeneration};
use sidevoice_shared::voice::host::{refusal, Refusal};
use tauri::{Runtime, State, Webview};

use crate::call_link::page_origin;
use crate::Callers;

fn allowed<R: Runtime>(callers: &Callers<R>, webview: &Webview<R>) -> Result<(), Refusal> {
    callers.check(webview).map_err(|why| refusal("bad_request", why))
}

/// Sends `request` under the page's `key` and answers `{status, headers, body}`, or refuses with why nothing came back.
#[tauri::command]
pub async fn machine_request<R: Runtime>(
    webview: Webview<R>,
    callers: State<'_, Callers<R>>,
    host: State<'_, AppHost>,
    page: PageGeneration,
    key: String,
    request: MachineRequest,
) -> Result<Value, Refusal> {
    allowed(&callers, &webview)?;
    host.machine_request(page, key, request, page_origin(&webview)).await
}

/// Gives the request under `key` up.
#[tauri::command]
pub async fn machine_cancel<R: Runtime>(
    webview: Webview<R>,
    callers: State<'_, Callers<R>>,
    host: State<'_, AppHost>,
    page: PageGeneration,
    key: String,
) -> Result<(), Refusal> {
    allowed(&callers, &webview)?;
    host.machine_cancel(page, &key)
}
