# iPad fix check (iOS 27.3 simulator)

Branches: sidevoice-desktop `fix/ios-ipad-keyboard` (e1f9cae), sidevoice-web `fix/desktop-layout-safe-area` (f7662c61).
"Before" for the iPads is branch `ci/ipad-simulator-check`; for the iPhone it is that run's app (main 8508e577, web 0.41.0).
The web branch also carries other commits made after v0.41.0.
The native code needed a one-line compile correction, which is not pushed. `mobile lint ios` was not run. No real hardware.

Sizes are XCUIElement frames in points (x, y, width x height). `mini-*`, `pro13-*` and `insets-*` images are scaled to 50%.
The iPhone images are full size. Landscape images were rewritten upright.

## Results

1. Status bar: PASS. Safe area top 32, bottom 20. Nothing under the strip; toggle, Close transcript and Settings Back worked when tapped at the centre.
   - Pro landscape: toggle y 33-86; Transcript heading y 55; Close y 45-82; Settings Back y 44-88; onboarding dialog y 142.
   - Pro portrait: Close y 45; onboarding header y 339. Mini landscape: Close 36x37 at y 45; onboarding header y 57.
2. Keyboard: PASS (web view height, full -> with keyboard; composer y).
   - Pro landscape 1032 -> 534 (composer 475-505, header stays at y 55); portrait 1376 -> 973 (914-944).
   - Mini landscape 756 -> 328 (269-299); portrait 1158 -> 818 (758-790).
   - Minimized: Pro 961 / 1305; mini about 682 / 1087. Dismissed: full height again, no blank strip.
   - Rotation with the keyboard open: stays above the keyboard on the Pro. On the mini the keyboard closes in both directions (the layout crosses the phone/desktop breakpoint and the field loses focus); nothing stays hidden.
   - Pairing address field, Pro landscape: onboarding y 359-404, Settings add machine y 327-372, inline rename y 232-276, all above 534.
   - Mini landscape onboarding: the address field starts below the fold (y 341) until focused, then it is at y 131.
   - Mini portrait "restored" was taken after turning off the simulator's automatic keyboard minimization and reactivating the app with the field still focused.
3. Minimized bar over Leave call: PASS. Pro portrait Leave y 1220-1278, web view ends 1305; Pro landscape 876-934, ends 961; mini landscape 600-658, bar at about 687.
4. Floating keyboard: PASS. Keyboard 320x225 at 527,579; web view stays 1376x1032. Docked again: 534.
5. iPhone Pro Max (pixels differing by more than 8 levels, before vs after):
   - Portrait: main, transcript, settings, onboarding identical. Call 0.833% (creature only). Keyboard 0.011% (text caret only).
   - Landscape: onboarding identical; main 20.2%, call 34.1%, transcript 23.0%, settings 9.8%, keyboard 0.2%. CHANGED: the desktop layout moved down 62 pt. The app log reports `safe area top 62 bottom 34` at 956x440 on this simulator, and the old build drew under the clock.
   - Keyboard: same keyboard frame and composer position before and after (the header scrolls off in both, 62 pt less after).
6. Window controls: REPRODUCED once, on the mini, after a cold launch in a 394x691 window (about 1 of 10 cold launches).
   - Bad: log `page loaded ... window 394x691 ... safe area top 10 bottom 10` (13:00:58 UTC). Controls at screen y 197; first avatar y 18-57; Settings Back y 22-66. Both covered.
   - Good, same window size: `safe area top 32 bottom 10`. Controls at screen y 182; first avatar y 40-79; Back y 44-88.
   - Clean at 394x691, 796x633 and 961x695 after resize, rotation, keyboard and other launches.
   - Scratch UIKit app (no Sidevoice), top inset `safeAreaInsets` / `edgeInsets(for: .safeArea(cornerAdaptation: .vertical))`: full screen 32 / 32; 796x633 32 / 75; 961x695 32 / 75; 756x695 10 / 53. Horizontal corner adaptation, left: 9 full screen, 66 windowed.
7. Creature floor: simulator artefact. Depth comparison (sampler2DShadow) in the simulator's Safari reads left=0 right=0 in every variant; macOS WKWebView reads left=0 right=255 (expected). Raw depth reads 64/191 on both, glError 0.
8. Page errors: 4 `the page reported a problem source="uncaught" detail=[string] at index.html:0:0` in the first mini session (keyboard, connect and rotation period); none in the Pro, iPhone or windowed sessions. The message is not readable: the app's logger sends strings only as their kind, and the release web view is not inspectable.

## Later rounds

- `insets-phones/`: why a phone keeps its upright safe area in landscape.
- `final/`: the scene patch does not cure the window controls (2 bad of 67 small-window cold launches with it, 8 of 68
  without), and the last check of the build that ships. It supersedes what item 5 says about iPhone landscape: with web
  089c2983 nothing moves there.
- `final/dark-mode/`: in dark appearance the area below the shortened page is black before and the page's colour after; see its NOTES.md.

## Files

- `insets-after-rotate.png`: scratch UIKit app showing both kinds of inset, after rotate
- `insets-cold-window.png`: scratch UIKit app showing both kinds of inset, cold window
- `insets-portrait-small.png`: scratch UIKit app showing both kinds of inset, portrait small
- `insets-portrait-window.png`: scratch UIKit app showing both kinds of inset, portrait window
- `insets-window-796.png`: scratch UIKit app showing both kinds of inset, window 796
- `insets-window-961.png`: scratch UIKit app showing both kinds of inset, window 961
- `iphonemax-landscape-light-call-after.png`: iPhone Pro Max, landscape, in a call, after the fix
- `iphonemax-landscape-light-call-before.png`: iPhone Pro Max, landscape, in a call, before the fix
- `iphonemax-landscape-light-keyboard-after.png`: iPhone Pro Max, landscape, composer focused, keyboard up, after the fix
- `iphonemax-landscape-light-keyboard-before.png`: iPhone Pro Max, landscape, composer focused, keyboard up, before the fix
- `iphonemax-landscape-light-main-after.png`: iPhone Pro Max, landscape, main screen, after the fix
- `iphonemax-landscape-light-main-before.png`: iPhone Pro Max, landscape, main screen, before the fix
- `iphonemax-landscape-light-onboarding-1-after.png`: iPhone Pro Max, landscape, onboarding step 1, after the fix
- `iphonemax-landscape-light-onboarding-1-before.png`: iPhone Pro Max, landscape, onboarding step 1, before the fix
- `iphonemax-landscape-light-settings-after.png`: iPhone Pro Max, landscape, Settings, after the fix
- `iphonemax-landscape-light-settings-before.png`: iPhone Pro Max, landscape, Settings, before the fix
- `iphonemax-landscape-light-transcript-after.png`: iPhone Pro Max, landscape, transcript open, after the fix
- `iphonemax-landscape-light-transcript-before.png`: iPhone Pro Max, landscape, transcript open, before the fix
- `iphonemax-portrait-light-call-after.png`: iPhone Pro Max, portrait, in a call, after the fix
- `iphonemax-portrait-light-call-before.png`: iPhone Pro Max, portrait, in a call, before the fix
- `iphonemax-portrait-light-keyboard-after.png`: iPhone Pro Max, portrait, composer focused, keyboard up, after the fix
- `iphonemax-portrait-light-keyboard-before.png`: iPhone Pro Max, portrait, composer focused, keyboard up, before the fix
- `iphonemax-portrait-light-main-after.png`: iPhone Pro Max, portrait, main screen, after the fix
- `iphonemax-portrait-light-main-before.png`: iPhone Pro Max, portrait, main screen, before the fix
- `iphonemax-portrait-light-onboarding-1-after.png`: iPhone Pro Max, portrait, onboarding step 1, after the fix
- `iphonemax-portrait-light-onboarding-1-before.png`: iPhone Pro Max, portrait, onboarding step 1, before the fix
- `iphonemax-portrait-light-settings-after.png`: iPhone Pro Max, portrait, Settings, after the fix
- `iphonemax-portrait-light-settings-before.png`: iPhone Pro Max, portrait, Settings, before the fix
- `iphonemax-portrait-light-transcript-after.png`: iPhone Pro Max, portrait, transcript open, after the fix
- `iphonemax-portrait-light-transcript-before.png`: iPhone Pro Max, portrait, transcript open, before the fix
- `mini-landscape-light-call-transcript.png`: iPad mini, landscape, call with transcript open, after the fix
- `mini-landscape-light-keyboard-composer.png`: iPad mini, landscape, composer focused, keyboard up, after the fix
- `mini-landscape-light-keyboard-dismissed.png`: iPad mini, landscape, keyboard dismissed, after the fix
- `mini-landscape-light-keyboard-minimized.png`: iPad mini, landscape, keyboard minimized to its bar, after the fix
- `mini-landscape-light-keyboard-restored.png`: iPad mini, landscape, keyboard brought back, after the fix
- `mini-landscape-light-keyboard-rotated-back.png`: iPad mini, landscape, rotated with the keyboard open, then back, after the fix
- `mini-landscape-light-keyboard-rotated-from-portrait.png`: iPad mini, landscape, rotated from portrait with the keyboard open, after the fix
- `mini-landscape-light-main.png`: iPad mini, landscape, main screen, after the fix
- `mini-landscape-light-onboarding-1.png`: iPad mini, landscape, onboarding step 1, after the fix
- `mini-landscape-light-onboarding-address-keyboard.png`: iPad mini, landscape, pairing address field, onboarding, after the fix
- `mini-landscape-light-settings.png`: iPad mini, landscape, Settings, after the fix
- `mini-portrait-light-keyboard-composer.png`: iPad mini, portrait, composer focused, keyboard up, after the fix
- `mini-portrait-light-keyboard-dismissed.png`: iPad mini, portrait, keyboard dismissed, after the fix
- `mini-portrait-light-keyboard-minimized.png`: iPad mini, portrait, keyboard minimized to its bar, after the fix
- `mini-portrait-light-keyboard-restored.png`: iPad mini, portrait, keyboard brought back, after the fix
- `mini-portrait-light-keyboard-rotated-back.png`: iPad mini, portrait, rotated with the keyboard open, then back, after the fix
- `mini-portrait-light-keyboard-rotated-from-landscape.png`: iPad mini, portrait, rotated from landscape with the keyboard open, after the fix
- `mini-window-0-start.png`: iPad mini windowed: full screen start
- `mini-window-1-resized.png`: iPad mini windowed: resized to 394x691
- `mini-window-10-land-window.png`: iPad mini windowed: land window
- `mini-window-11-land-window-settings.png`: iPad mini windowed: land window settings
- `mini-window-12-land-window-settings-rotated.png`: iPad mini windowed: land window settings rotated
- `mini-window-13-rotated-back.png`: iPad mini windowed: rotated back
- `mini-window-14-land-cold-launch.png`: iPad mini windowed: land cold launch
- `mini-window-15-desktop-window.png`: iPad mini windowed: desktop window
- `mini-window-16-desktop-window-settings.png`: iPad mini windowed: desktop window settings
- `mini-window-17-desktop-window-settings-kb.png`: iPad mini windowed: desktop window settings kb
- `mini-window-18-desktop-window-kb-dismissed.png`: iPad mini windowed: desktop window kb dismissed
- `mini-window-19-desktop-cold-launch.png`: iPad mini windowed: desktop cold launch
- `mini-window-2-rotate-left.png`: iPad mini windowed: rotate left
- `mini-window-20-land-again.png`: iPad mini windowed: land again
- `mini-window-21-wide-portrait.png`: iPad mini windowed: wide portrait
- `mini-window-22-wide-portrait-settings.png`: iPad mini windowed: wide portrait settings
- `mini-window-23-wide-portrait-back-relaunch.png`: iPad mini windowed: wide portrait back relaunch
- `mini-window-24-wide-portrait-cold.png`: iPad mini windowed: DEFECT: controls over the first avatar after a cold launch
- `mini-window-25-controls-settings.png`: iPad mini windowed: DEFECT: controls over Settings Back, same process
- `mini-window-26-cold-again.png`: iPad mini windowed: next cold launch, clean
- `mini-window-3-rotate-portrait.png`: iPad mini windowed: rotate portrait
- `mini-window-4-launch-windowed.png`: iPad mini windowed: launch windowed
- `mini-window-5-cold-launch-windowed.png`: iPad mini windowed: cold launch windowed
- `mini-window-6-call.png`: iPad mini windowed: call
- `mini-window-7-keyboard.png`: iPad mini windowed: keyboard
- `mini-window-8-settings-after-keyboard.png`: iPad mini windowed: settings after keyboard
- `mini-window-9-landscape.png`: iPad mini windowed: landscape
- `pro13-landscape-light-call-transcript.png`: iPad Pro 13, landscape, call with transcript open, after the fix
- `pro13-landscape-light-keyboard-composer.png`: iPad Pro 13, landscape, composer focused, keyboard up, after the fix
- `pro13-landscape-light-keyboard-dismissed.png`: iPad Pro 13, landscape, keyboard dismissed, after the fix
- `pro13-landscape-light-keyboard-floating.png`: iPad Pro 13, landscape, floating keyboard, after the fix
- `pro13-landscape-light-keyboard-minimized.png`: iPad Pro 13, landscape, keyboard minimized to its bar, after the fix
- `pro13-landscape-light-keyboard-restored.png`: iPad Pro 13, landscape, keyboard brought back, after the fix
- `pro13-landscape-light-keyboard-rotated-back.png`: iPad Pro 13, landscape, rotated with the keyboard open, then back, after the fix
- `pro13-landscape-light-keyboard-rotated-from-portrait.png`: iPad Pro 13, landscape, rotated from portrait with the keyboard open, after the fix
- `pro13-landscape-light-main.png`: iPad Pro 13, landscape, main screen, after the fix
- `pro13-landscape-light-onboarding-1.png`: iPad Pro 13, landscape, onboarding step 1, after the fix
- `pro13-landscape-light-onboarding-address-keyboard.png`: iPad Pro 13, landscape, pairing address field, onboarding, after the fix
- `pro13-landscape-light-rename-keyboard.png`: iPad Pro 13, landscape, inline rename, after the fix
- `pro13-landscape-light-settings-add-machine-keyboard.png`: iPad Pro 13, landscape, pairing address field, Settings add machine, after the fix
- `pro13-landscape-light-settings.png`: iPad Pro 13, landscape, Settings, after the fix
- `pro13-portrait-light-call-transcript.png`: iPad Pro 13, portrait, call with transcript open, after the fix
- `pro13-portrait-light-keyboard-composer.png`: iPad Pro 13, portrait, composer focused, keyboard up, after the fix
- `pro13-portrait-light-keyboard-dismissed.png`: iPad Pro 13, portrait, keyboard dismissed, after the fix
- `pro13-portrait-light-keyboard-minimized.png`: iPad Pro 13, portrait, keyboard minimized to its bar, after the fix
- `pro13-portrait-light-keyboard-restored.png`: iPad Pro 13, portrait, keyboard brought back, after the fix
- `pro13-portrait-light-keyboard-rotated-back.png`: iPad Pro 13, portrait, rotated with the keyboard open, then back, after the fix
- `pro13-portrait-light-keyboard-rotated-from-landscape.png`: iPad Pro 13, portrait, rotated from landscape with the keyboard open, after the fix
- `pro13-portrait-light-main.png`: iPad Pro 13, portrait, main screen, after the fix
- `pro13-portrait-light-onboarding-1.png`: iPad Pro 13, portrait, onboarding step 1, after the fix
- `pro13-portrait-light-settings.png`: iPad Pro 13, portrait, Settings, after the fix
- `webgl-creature-mac.png`: creature rig on macOS: soft shadow
- `webgl-creature-sim.png`: creature rig in the simulator: hard polygon, body in shade
- `webgl-mac-wkwebview.png`: shadow sampler test, macOS WKWebView (correct)
- `webgl-results.txt`: pixel values of every shadow variant
- `webgl-sim-safari.png`: shadow sampler test, simulator Safari (all shadowed)
- `webgl-web-mac.png`: built web interface on macOS WebKit (only reaches onboarding)
