//! Android: nothing to do. Its window is edge to edge from the Android library of `mobile/tauri/plugin`.
use super::Os;
use tauri::webview::PlatformWebview;

pub struct Native;

impl Os for Native {
    fn fill_screen(_webview: &PlatformWebview) {}

    // The activity (wry's `WryActivity`, which `MainActivity` extends) registers an `OnBackPressedCallback` that goes back in
    // the web view's history while it can and leaves the app when it cannot: the system's back, a button or a gesture,
    // already reaches the page's history.
    fn allow_back_gesture(_webview: &PlatformWebview) {}

    fn layout(_webview: &PlatformWebview) -> Option<String> {
        None
    }

    fn watch_termination(
        builder: tauri::Builder<tauri::Wry>,
        _on_lost: fn(&tauri::Webview),
    ) -> tauri::Builder<tauri::Wry> {
        builder
    }
}
