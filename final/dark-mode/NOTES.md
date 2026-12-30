# Dark system appearance, iPad Pro 13-inch simulator (iOS 27.3), landscape

Web `fix/desktop-layout-safe-area` 089c2983 in both.
- BEFORE: `fix/ios-ipad-keyboard` 623f8c40.
- AFTER: the same with `origin/main` (4eea6bd) merged in, plus the `page_ground()` edit to `mobile/tauri/src/platform/webview/ios.rs`.

AFTER compiles as is; `rustfmt --check` passes on the file; `cargo xtask mobile lint ios` passes with no Rust warnings.
The one compiler warning (Swift `CallActivityBridge.swift:373`, captured `self`) is also in BEFORE.

## Pixels (sRGB) and page height (points)

| | BEFORE | AFTER |
|---|---|---|
| No keyboard: page height | 1032 | 1032 |
| Docked keyboard: page height | 534 | 534 |
| Rounded corners of the docked keyboard, top and bottom | 0,0,0 | 252,252,254 |
| Docked keyboard fill (translucent) | 32,32,32 | 54,54,55 |
| Minimized bar: page height | 961 | 961 |
| Strip beside and under the bar | 0,0,0 | 252,252,254 |
| Minimized bar fill (translucent) | 50,50,51 | 162,162,165 |

The sidebar and transcript columns are 243,243,248 down to the page's edge, so in AFTER the strip (252,252,254) is
slightly lighter than them under those two columns.

## Files

- `before-main.png`, `after-main.png`: main screen, no keyboard.
- `before-docked.png`, `after-docked.png`: transcript composer focused, docked keyboard.
- `before-minimized.png`, `after-minimized.png`: keyboard minimized to its bar.
- `call-in1.png`, `call-out1.png`, `call-in2.png`, `call-out2.png`: AFTER, entering and leaving a call twice. The audio
  error is the simulator's.
