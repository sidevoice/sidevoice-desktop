//! A failure of the page that the app reports as a handled error (sidevoice-shared `crash::handled`): a call that ended for a
//! reason that is not the person's, or a machine that could not be located. What the page sent was checked and rendered by
//! `webview_log`; here it becomes one `error` event of the app's own target (not the page's `webview`, which is never reported),
//! with the shared crate's code as `error.type`, how many times the type was seen in this run and a summary of closed words
//! (the step, each route's kind and failure code). No address, host name, fingerprint, token or text of the conversation.

use sidevoice_shared::error::SharedError;

/// The event: the type, the count and the summary, and nothing of the page's own text.
pub(crate) fn report(error: SharedError, count: u64, detail: &str) {
    tracing::error!(
        error.type = error.code(),
        report.count = count,
        report.detail = detail,
        "the page reported a failure"
    );
}
