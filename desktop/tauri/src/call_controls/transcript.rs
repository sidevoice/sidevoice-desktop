//! The transcript's own window (web `call-controls/host.ts`: `transcript`, `toggle-transcript`): an overlay of the app's
//! like the card, that the card's ring opens and closes. It loads `voice/transcript.html` from the same bundled web and
//! gets the card's seam (`desktop/tauri/js/call-controls-bridge.js`: `subscribe` with the whole state, the call's facts
//! included, and `run`), and the page fills it. Unlike the card it has the system's frame: the person moves it by its
//! title bar and resizes it by its edges, and the system's × closes it as the page's own × does. Closed by default and
//! at the end of each call; while open it shows where the card would by the rule (core `transcript_shown`: put away
//! while the room's stage is in view), and never takes the focus from the person's app nor brings the app in front (it
//! is not focusable, and on macOS a non-activating panel as the card is: the pointer scrolls and clicks it). Where it was left and its size are remembered with the card's placements
//! (`call-controls.json`, core `TranscriptFrame`), written by the card's state, the one owner of that file.
//!
//! Its state lives in the card's ([`super::Card`]): what is open and shown, and the latest show or hide decided, are
//! decided in [`super::update`] with the card's, under the same lock and with the same ordering ([`logic::Latest`]).

use super::{card, logic, save};
use crate::platform::card_window::{CardWindow, NativeCardWindow};
use crate::platform::desktop_geometry;
use crate::{debug, AppState};
use sidevoice_desktop_core::call_controls::{Point, Size, TranscriptFrame, TRANSCRIPT_MIN, TRANSCRIPT_SIZE};
use sidevoice_desktop_core::i18n::t;
use sidevoice_desktop_core::settings;
use sidevoice_shared_tauri::platform::origin::APP_ORIGIN;
use tauri::utils::config::BackgroundThrottlingPolicy;
use tauri::webview::{PermissionKind, PermissionResponse};
use tauri::{AppHandle, LogicalSize, Manager, WebviewUrl, WebviewWindow};

pub const LABEL: &str = "transcript";
const PAGE: &str = "voice/transcript.html";

/// The transcript window's part of the card's state.
#[derive(Default)]
pub(super) struct State {
    /// Whether the window exists: the card then tells the page it is offered (`transcript`).
    pub offered: bool,
    /// Opened by the ring's button and not closed since (the ring's button, the page's ×, the system's ×, the call's end).
    pub open: bool,
    /// Whether it is on screen, as last decided.
    pub shown: bool,
    /// The latest show or hide decided.
    pub visibility: logic::Latest,
}

/// Creates the window, hidden, with the card's bridge `script`. The card's page and this one are the app's own pages:
/// they navigate nowhere else and are refused every permission (the microphone is the room's).
pub(super) fn create(app: &AppHandle, script: String) -> tauri::Result<()> {
    let language = app.state::<AppState>().language;
    tauri::WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App(PAGE.into()))
        .title(t(language, "transcript.title"))
        .inner_size(TRANSCRIPT_SIZE.width, TRANSCRIPT_SIZE.height)
        .min_inner_size(TRANSCRIPT_MIN.width, TRANSCRIPT_MIN.height)
        .resizable(true)
        .minimizable(false)
        .maximizable(false)
        .always_on_top(true)
        .visible_on_all_workspaces(true)
        .skip_taskbar(true)
        .focusable(false)
        .focused(false)
        .visible(false)
        // The panel never becomes key, so the first click must reach the page while another app is active, as the card's does.
        .accept_first_mouse(true)
        .initialization_script(script)
        // It shows the call's words as they come, behind other windows too: never suspended or throttled.
        .background_throttling(BackgroundThrottlingPolicy::Disabled)
        .on_navigation(|url| {
            sidevoice_desktop_core::media::navigation_allowed(url.scheme(), &settings::url_origin(url), APP_ORIGIN)
        })
        .on_permission_request(|_webview, kind: PermissionKind| {
            debug(&format!("transcript permission {kind:?} denied"));
            PermissionResponse::Deny
        })
        .build()?;
    // Never activating the app as it shows or is used (macOS: a non-activating panel, as the card).
    NativeCardWindow::adopt_overlay(app, LABEL)?;
    if let Some(card) = card(app) {
        card.0.lock().unwrap().transcript.offered = true;
    }
    tracing::info!("the transcript window was created");
    Ok(())
}

/// The ring's button or the page's ×: opened if closed, closed if open, and the card and the page told (`transcript`).
/// Only during a call.
pub(super) fn toggle(app: &AppHandle) -> Result<(), String> {
    let joined = app.state::<AppState>().call.lock().unwrap().joined;
    let Some(card) = card(app) else { return Err("no transcript window".into()) };
    {
        let mut inner = card.0.lock().unwrap();
        if !inner.transcript.offered {
            return Err("no transcript window".into());
        }
        inner.transcript.open = joined && !inner.transcript.open;
        debug(&format!("transcript open={}", inner.transcript.open));
        tracing::debug!(open = inner.transcript.open, "the transcript window was toggled");
    }
    super::update(app);
    Ok(())
}

/// The system's ×: closed, as the page's × closes it. The window stays, hidden, for the next time.
pub fn close_requested(app: &AppHandle) {
    let open = card(app).is_some_and(|card| card.0.lock().unwrap().transcript.open);
    if open {
        let _ = toggle(app);
    }
}

/// Puts the window on the screen (placed where it was left) or takes it off, on the main thread, unless a later show or
/// hide was decided meanwhile (as the card's [`super::apply_visible`]).
pub(super) fn apply_visible(app: &AppHandle, visible: bool, decision: u64) {
    let a = app.clone();
    let _ = app.run_on_main_thread(move || {
        let latest = card(&a).is_some_and(|card| {
            let inner = card.0.lock().unwrap();
            !inner.closed && inner.transcript.visibility.is(decision)
        });
        let Some(w) = a.get_webview_window(LABEL) else { return };
        if !latest {
            debug(&format!("transcript {} skipped: changed meanwhile", if visible { "show" } else { "hide" }));
            return;
        }
        if visible {
            place(&a, &w);
        }
        // Shown without asking for activation (macOS: ordered front as a panel, never made key).
        NativeCardWindow::set_visible(&a, LABEL, visible);
        debug(&format!("transcript {}", if visible { "shown" } else { "hidden" }));
        tracing::info!(visible, "the transcript window changed");
    });
}

/// What the system's frame adds round the window's content, in logical pixels (its title bar, its borders).
fn chrome(w: &WebviewWindow) -> Size {
    let (Some(frame), Ok(inner), Ok(scale)) = (desktop_geometry::frame(w), w.inner_size(), w.scale_factor()) else {
        return Size { width: 0.0, height: 0.0 };
    };
    let unit = desktop_geometry::unit(w);
    Size {
        width: (frame.width / unit - inner.width as f64 / scale).max(0.0),
        height: (frame.height / unit - inner.height as f64 / scale).max(0.0),
    }
}

/// Where the window goes as it shows: where the person left it on that display, else against the right of the work
/// area of the display the card rests on (core `transcript_frame`). On the main thread, no lock held while the monitors
/// are asked. On Wayland the compositor places it.
fn place(app: &AppHandle, w: &WebviewWindow) {
    let (saved, card_display) = card(app)
        .map(|card| {
            let inner = card.0.lock().unwrap();
            (inner.placements.transcript.clone(), inner.rest.as_ref().map(|(d, _)| d.key.clone()))
        })
        .unwrap_or_default();
    let key = saved.as_ref().map(|s| s.display.clone()).or(card_display);
    let Some(display) = desktop_geometry::display(app, crate::room_window(app).as_ref(), key.as_deref(), None) else {
        return;
    };
    let (at, size) = logic::transcript_frame(saved.as_ref(), &display, chrome(w));
    let _ = w.set_size(LogicalSize::new(size.width, size.height));
    desktop_geometry::place(w, display.to_desktop(at));
}

/// The window was moved or resized (by the person, or placed as it showed): where it is now is kept, written to the
/// file when it hides and when the app quits. On the main thread (a window event).
pub fn moved(app: &AppHandle, w: &WebviewWindow) {
    if !card(app).is_some_and(|card| card.0.lock().unwrap().transcript.shown) {
        return;
    }
    let (Some(frame), Ok(inner), Ok(scale)) = (desktop_geometry::frame(w), w.inner_size(), w.scale_factor()) else {
        return;
    };
    let middle = Point { x: frame.x + frame.width / 2.0, y: frame.y + frame.height / 2.0 };
    let Some(display) = desktop_geometry::display(app, None, None, Some(middle)) else { return };
    let at = display.to_local(Point { x: frame.x, y: frame.y });
    let size = Size { width: inner.width as f64 / scale, height: inner.height as f64 / scale };
    if let Some(card) = card(app) {
        card.0.lock().unwrap().placements.transcript = Some(TranscriptFrame { display: display.key, at, size });
    }
}

/// Quitting: where it was left is written, and the window goes with its webview.
pub(super) fn close(app: &AppHandle) {
    if let Some(card) = card(app) {
        let inner = card.0.lock().unwrap();
        if inner.transcript.offered {
            save(&inner);
        }
    }
    if let Some(w) = app.get_webview_window(LABEL) {
        if let Err(e) = w.destroy() {
            debug(&format!("transcript not closed: {e}"));
        }
    }
}
