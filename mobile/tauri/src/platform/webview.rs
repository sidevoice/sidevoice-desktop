//! How the app's web view sits on the screen. The page owns the safe areas (the interface declares `viewport-fit=cover`
//! and pads its own edges with `env(safe-area-inset-*)`), so the web view has to fill the screen under the system bars
//! (on an iPad, down to the keyboard), and what is behind it where it does not reach must have a background, not an unset
//! colour.
//!
//! Only iOS asks the app to do it: its window has no background colour set (nothing is drawn there but black), and
//! the web view takes the frame it was created with. Android's edge-to-edge window is the Android library's
//! (`mobile/tauri/plugin`).
use tauri::webview::PlatformWebview;

#[cfg_attr(target_os = "android", path = "webview/android.rs")]
#[cfg_attr(target_os = "ios", path = "webview/ios.rs")]
mod imp;
use imp::Native;

/// What differs per OS: how the web view is made to fill the screen and keep its scale, and what it can say of where it is.
trait Os {
    /// Makes the web view fill the screen (on an iPad, down to the keyboard), locks its zoom (an app is not a document), and
    /// gives everything behind it a background (the system's; on an iPad the page's) instead of an unset colour.
    /// Idempotent: it runs again once the window is on screen. Runs on the main thread (`WebviewWindow::with_webview`).
    fn fill_screen(webview: &PlatformWebview);

    /// Where the window, its view and the web view are, and the safe-area insets, in points: `None` where there is no
    /// such thing to describe. Runs on the main thread.
    fn layout(webview: &PlatformWebview) -> Option<String>;

    /// Lets the system's back reach the page's history: the web interface keeps each level of Settings as a history entry, so
    /// a back goes up a level there and, from the list, closes Settings. iOS: the edge swipe from the left, which a `WKWebView`
    /// leaves off unless asked (neither wry nor Tauri has an option for it). Android: nothing to ask, the activity sends the
    /// system's back to the web view's history by itself. Runs on the main thread (`WebviewWindow::with_webview`).
    fn allow_back_gesture(webview: &PlatformWebview);

    /// Hears when the system ends the web view's own process while the app lives on (iOS: memory pressure, a crash): the
    /// page is blank, so `on_lost` (the app's `web_view_lost`) loads it again, and a call the person was in is joined again by the
    /// page that loads (`call::RoomCall::page_changed`; sidevoice-desktop#541). Where the system says nothing of it, the
    /// builder comes back as it went in.
    fn watch_termination(
        builder: tauri::Builder<tauri::Wry>,
        on_lost: fn(&tauri::Webview),
    ) -> tauri::Builder<tauri::Wry>;
}

/// Makes the web view fill the screen, under the status bar and the home indicator; on an iPad it ends at the keyboard.
pub fn fill_screen(webview: &PlatformWebview) {
    Native::fill_screen(webview);
}

/// Lets the system's back (the edge swipe, on iOS) go back in the page's history.
pub fn allow_back_gesture(webview: &PlatformWebview) {
    Native::allow_back_gesture(webview);
}

/// The builder, told to log the system ending the web view's process.
pub fn watch_termination(
    builder: tauri::Builder<tauri::Wry>,
    on_lost: fn(&tauri::Webview),
) -> tauri::Builder<tauri::Wry> {
    Native::watch_termination(builder, on_lost)
}

/// Logs where the web view is (a device test shows what the screen really holds, not what the code assumes).
pub fn log_layout(when: &str, webview: &PlatformWebview) {
    if let Some(layout) = Native::layout(webview) {
        tracing::info!(
            when,
            layout = layout.as_str(),
            "the web view layout was measured"
        );
    }
}
