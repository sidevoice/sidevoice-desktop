//! Whether the webview asks for a new window for a `target="_blank"` link. A value-only difference, so a plain module: no trait,
//! no per-OS files.

/// macOS does not: the link is a navigation first, and is settled there. Setting its handler would only enable wry code (0.57)
/// that needs the window to be on a screen.
pub fn asked() -> bool {
    cfg!(not(target_os = "macos"))
}
