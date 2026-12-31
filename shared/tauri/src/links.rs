//! The links of the interface that lead outside the app (a provider's key page, the privacy policy): the app's own webview
//! never leaves its origin, and the system's browser opens them. Rust decides and opens; the page is granted no opener
//! command.
//!
//! An app asks here for every navigation of its page it refuses, and for every new window its page asks for, because the
//! systems tell the app of a `target="_blank"` link in different callbacks (wry 0.57): macOS, iOS and Android as a navigation
//! (refused there, no new window is asked for), Windows and Linux as a new window. One link, one callback.

use tauri::{AppHandle, Runtime, Url};
use tauri_plugin_opener::OpenerExt;

/// Whether the system's browser may open `url`: an `https` page, with no credentials in the address. Never the app's own
/// pages, plain `http`, a file, or a scheme another app answers to.
fn opens_outside(url: &Url) -> bool {
    url.scheme() == "https" && url.username().is_empty() && url.password().is_none()
}

/// The scheme as the log says it: one of the usual ones, or "other". An address written without its scheme reads as if its host
/// were one, and a host is not logged.
fn logged_scheme(url: &Url) -> &str {
    match url.scheme() {
        known @ ("http" | "https" | "mailto" | "tel" | "file" | "data" | "blob" | "javascript" | "about") => known,
        _ => "other",
    }
}

/// Hands `url` to the system's browser, if it may open it. It returns at once and is safe on the main thread, where the
/// webview's callbacks run: a phone's opener waits for that thread, so it is asked from another one. The opener plugin must be
/// registered on `app`.
pub fn open_outside<R: Runtime>(app: &AppHandle<R>, url: &Url) {
    if !opens_outside(url) {
        tracing::warn!(url.scheme = logged_scheme(url), "a link outside the app was refused");
        return;
    }
    let (app, url) = (app.clone(), String::from(url.as_str()));
    drop(tauri::async_runtime::spawn_blocking(move || {
        // The error is not logged: it may hold the address.
        if app.opener().open_url(url, None::<&str>).is_err() {
            tracing::warn!("the system did not open a link outside the app");
        }
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::origin::APP_ORIGIN;

    fn opens(url: &str) -> bool {
        opens_outside(&Url::parse(url).unwrap())
    }

    #[test]
    fn https_pages_open_outside() {
        for url in [
            "https://sidevoice.ai/es/privacy",
            "https://github.com/sidevoice/sidevoice-core#behind-a-reverse-proxy",
            "HTTPS://example.com:8443/a?b=c",
        ] {
            assert!(opens(url), "{url}");
        }
    }

    #[test]
    fn nothing_else_does() {
        for url in [
            "http://example.com/",
            "http://192.168.1.20:8768/",
            "https://user@example.com/",
            "https://user:secret@example.com/",
            "https://:secret@example.com/",
            "https://sidevoice.ai@evil.example/",
            "file:///etc/passwd",
            "mailto:someone@example.com",
            "tel:123",
            "javascript:alert(1)",
            "data:text/html,x",
            "blob:https://example.com/1b2c",
            "about:blank",
            "app-settings:",
            "ms-settings:privacy-microphone",
            "intent://example.com/#Intent;scheme=https;end",
            "sidevoice://conversations",
        ] {
            assert!(!opens(url), "{url}");
        }
        assert!(!opens(&format!("{APP_ORIGIN}/voice/index.html")));
    }

    #[test]
    fn the_log_names_only_a_usual_scheme() {
        for (url, said) in [
            ("http://example.com/", "http"),
            ("mailto:someone@example.com", "mailto"),
            ("myhost.corp:8080/path", "other"),
            ("sidevoice://conversations", "other"),
        ] {
            assert_eq!(logged_scheme(&Url::parse(url).unwrap()), said, "{url}");
        }
    }
}
