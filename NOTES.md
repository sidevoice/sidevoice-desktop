# Sidevoice iOS on iPad: simulator check

App: CI simulator build of `main` at 8508e577 (web interface 0.41.0). Simulators: iPad mini (A20 Pro, 756x1158 pt) and iPad Pro 13-inch (M5, 1032x1376 pt), iOS 27.3. Driven by an XCUITest runner; paired with a throwaway core holding two fake conversations. Observation only, nothing was changed.

## Layout the page chose

The web UI uses the phone layout below 768 pt wide and the desktop layout from 768 pt. The app log line "the page's layout was measured" (inner size) appears only at page load, not on rotation or resize.

| Device / window | inner size | layout |
|---|---|---|
| mini portrait | 756x1158 | phone |
| mini landscape | 1158x756 | desktop |
| Pro portrait | 1032x1376 | desktop |
| Pro Slide Over | 375x1197 | phone |
| Pro small window | 375x581 | phone |
| Pro left half | 511x1253 | phone |

Before the viewport applies, a first measure reports 980x1501 (mini) and 980x1307 (Pro). Safe area reported: top 32, bottom 20 (mini) and 10 (Pro). Pro landscape full screen (1376x1032) was not logged.

## Defects

### High

1. **Desktop layout (mini landscape, Pro both orientations) ignores the top safe area.** Rail toggle, logo, Settings Back and title, transcript header and close button, and banners sit under the status bar. Taps in the status-bar strip do nothing: on mini, "Close transcript" (36x37 at y 13-50) failed at y=24 and worked at y=46; the rail toggle (44x53 at y 1-54) failed at its centre and worked at y=46. Files: `mini-landscape-light-*`, `pro13-*`, e.g. `pro13-landscape-light-call-fullscreen.png`, `pro13-landscape-light-settings-general.png`.
2. **Keyboard plus rotation hides what you are typing (Pro).** Also when the keyboard comes back from the minimized bar while the field is already focused. Composer and messages (in landscape, the call controls too) stay behind the keyboard: text view y=1305 vs keyboard top 1028 (portrait), 973 vs 589 (landscape). A fresh focus scrolls correctly. Files: `pro13-landscape-light-keyboard-shown-composer-hidden.png`, `pro13-portrait-light-keyboard-shown-composer-hidden.png`, `pro13-portrait-light-keyboard-after-rotation.png`; working case `pro13-portrait-light-keyboard-fresh-focus.png`.
3. **Window controls cover app content in windowed mode (intermittent).** Seen throughout one app process (over the first avatar, over the logo, over Settings Back, where tapping Back's lower half opened the window controls). Not reproduced after several fresh relaunches, including in a call, after rotations and after using the keyboard. Files: `pro13-portrait-light-window-*-controls-over-avatar.png`, `pro13-landscape-light-window-*controls*.png`.

### Medium

4. **With the keyboard up (also minimized) the whole page scrolls up.** Header overlaps the status bar or leaves the screen, top controls end at negative y (mini "Close transcript" y=-415). It recovers on blur. Files: `mini-landscape-light-conversation-keyboard.png`, `mini-landscape-light-after-keyboard.png`, `mini-portrait-light-conversation-keyboard.png`, `pro13-landscape-light-keyboard-minimized.png`.
5. **The minimized keyboard bar (system UI) floats over Leave call** and the app does not move out of its way. File: `pro13-portrait-light-keyboard-minimized-over-call-bar.png`.
6. **Pairing on Pro landscape: the focused address field is half behind the keyboard.** File: `pro13-landscape-light-pairing-keyboard.png`.
7. **Touch targets under 44x44 pt** (XCUIElement frames; the CSS adds hit-area extensions for coarse pointers, so real hit areas may be larger): conversation avatar 38x39; All conversations 68x37; banner close 24x25 and 25x25; Listen again 25x24; Send 32x36; Close transcript 36x37; conversation Options 36x37; "When to enter an address" 37x37; "How do I get a code?" 162x30 (about 126x25 on Pro); Allow microphone 172x37; Add machine 73x37; patience / end-of-turn info 37x36; Try it 98x40; Try 79x40; listen / speak buttons 128-132x40; switches 40x25; See logs 77x30; See what is sent 130x30; crash notice close 21x22; "Why it can't be deleted" 19x37; build id 75x26; Rename machine 37x36; Connect agent 105x37 and 98x37; "I'll do it myself" 148x37; Add address 134x37; inline Settings link 65x21 and 47x15.

### Low and notes

8. Strings that say "phone" and could show on iPad (read in the web source, not seen on screen): `session.screen.failed` "The phone may suspend the call" (es "El móvil", de "Handy", fr "téléphone") and `hosts.devices.pairScan` "Sidevoice app on your phone". No locale says "iPhone". Camera and microphone permission strings are fine. The app log also says "phone's loudspeaker" (visible through See logs).
9. Pro desktop layout has small text (about 13 px; "Ready" measures 31x13) and onboarding is a small column in a large empty screen. On mini the window resize grabber overlaps the Send button corner. Mini landscape text once looked larger right after rotating than after a fresh launch (seen once, not verified).
10. Dark mode: the app stays light while keyboard and system dialogs go dark. The web source disables the dark theme on purpose (`DARK_THEME_OFFERED = false`), so this is not counted as a defect.
11. "The call's audio device failed" appeared on every call. Probably a simulator artefact (the mic stream keeps reopening); not verified on hardware.

## What worked

- QR scan asks for the camera, then says "This device has no camera to scan with. Type the code instead."
- The app accepts resizing, tiling and Slide Over; it does not refuse them. Dialogs survived rotation.
- No app crash reports. Mini app log: no ERROR lines. Pro app log: 12 lines `the page reported a problem source="uncaught"` at `index.html:0:0` during resize, rotation and keyboard work; the detail is redacted in the log and the cause is unknown.

## Not exercised

- Real speech or audio in a call, real camera, Live Activity.
- Upside-down orientation.
- Stage Manager as such (only the windowing of this runtime: resize, move and resize tiles, Slide Over). The landscape left-half tile has no usable screenshot.
- Hardware keyboard toggle in Simulator.app (ran without its window; the software keyboard showed).
- Other languages: Spanish onboarding was only glanced at, no screenshot kept.
- Dark mode and both orientations were not captured for every screen.

## Screenshots

| File | Device | Orientation | Appearance | Screen and what was seen |
|---|---|---|---|---|
| mini-landscape-dark-onboarding-1.png | iPad mini | landscape | dark | Onboarding step 1, stays light in dark mode; header sits under the status bar (defect 1) |
| mini-landscape-light-after-blur.png | iPad mini | landscape | light | Call with transcript after the keyboard closed: layout recovered; top row under status bar |
| mini-landscape-light-after-keyboard.png | iPad mini | landscape | light | Call with keyboard minimized: page left scrolled up, title written over the clock (defect 4) |
| mini-landscape-light-call-more-menu.png | iPad mini | landscape | light | Call screen, overflow menu open (Connection statistics) |
| mini-landscape-light-call-with-list.png | iPad mini | landscape | light | Call with the conversation rail expanded; header sits under the status bar (defect 1) |
| mini-landscape-light-conversation-keyboard.png | iPad mini | landscape | light | Keyboard open on the composer: page scrolled up, header and call area top off screen (defect 4) |
| mini-landscape-light-conversation-transcript.png | iPad mini | landscape | light | Call with transcript side panel; rail, banner and panel header under status bar (defect 1) |
| mini-landscape-light-dialog-add-machine-rotated.png | iPad mini | landscape | light | Connect to a machine dialog after rotating with it open: centred, intact |
| mini-landscape-light-onboarding-1.png | iPad mini | landscape | light | Onboarding step 1; header sits under the status bar (defect 1) |
| mini-landscape-light-onboarding-keyboard.png | iPad mini | landscape | light | Onboarding step 1 with keyboard (dark system keyboard); field visible |
| mini-landscape-light-qr-scanner.png | iPad mini | landscape | light | Pairing after Scan QR code: 'This device has no camera to scan with. Type the code instead.' |
| mini-landscape-light-settings-advanced.png | iPad mini | landscape | light | Settings, Advanced: desktop layout with sidebar; Back and title under status bar (defect 1) |
| mini-landscape-light-settings-call.png | iPad mini | landscape | light | Settings, Call (page scrolls): desktop layout with sidebar; Back and title under status bar (defect 1) |
| mini-landscape-light-settings-crash-reports.png | iPad mini | landscape | light | Settings, Crash reports: desktop layout with sidebar; Back and title under status bar (defect 1) |
| mini-landscape-light-settings-general.png | iPad mini | landscape | light | Settings, General: desktop layout with sidebar; Back and title under status bar (defect 1) |
| mini-landscape-light-settings-machines.png | iPad mini | landscape | light | Settings, Machines: desktop layout with sidebar; Back and title under status bar (defect 1) |
| mini-landscape-light-settings-permissions.png | iPad mini | landscape | light | Settings, Permissions: desktop layout with sidebar; Back and title under status bar (defect 1) |
| mini-landscape-light-settings-providers.png | iPad mini | landscape | light | Settings, Providers: desktop layout with sidebar; Back and title under status bar (defect 1) |
| mini-landscape-light-settings-shortcuts.png | iPad mini | landscape | light | Settings, Shortcuts: desktop layout with sidebar; Back and title under status bar (defect 1) |
| mini-landscape-light-settings-transcription.png | iPad mini | landscape | light | Settings, Transcription: desktop layout with sidebar; Back and title under status bar (defect 1) |
| mini-landscape-light-settings-updates.png | iPad mini | landscape | light | Settings, Updates: desktop layout with sidebar; Back and title under status bar (defect 1) |
| mini-landscape-light-settings-voice.png | iPad mini | landscape | light | Settings, Voice: desktop layout with sidebar; Back and title under status bar (defect 1) |
| mini-portrait-dark-list.png | iPad mini | portrait | dark | Empty conversation pane, app stays light in dark mode |
| mini-portrait-dark-onboarding-1.png | iPad mini | portrait | dark | Onboarding step 1, app stays light in dark mode |
| mini-portrait-light-call.png | iPad mini | portrait | light | Call screen (phone layout), crash-report banner and audio-device error |
| mini-portrait-light-conversation-keyboard.png | iPad mini | portrait | light | Transcript with keyboard: composer visible, page header pushed off screen (defect 4) |
| mini-portrait-light-conversation-transcript.png | iPad mini | portrait | light | Transcript bottom sheet; window resize grabber overlaps the Send button corner |
| mini-portrait-light-conversation.png | iPad mini | portrait | light | Conversation before joining the call |
| mini-portrait-light-conversations.png | iPad mini | portrait | light | Conversation list dropdown with two fake conversations; long title truncated |
| mini-portrait-light-dialog-add-machine.png | iPad mini | portrait | light | Connect to a machine dialog |
| mini-portrait-light-list.png | iPad mini | portrait | light | Main screen with no conversation chosen |
| mini-portrait-light-mic-permission.png | iPad mini | portrait | light | System microphone prompt; wording does not say iPhone |
| mini-portrait-light-onboarding-1.png | iPad mini | portrait | light | Onboarding step 1, basics |
| mini-portrait-light-onboarding-2.png | iPad mini | portrait | light | Onboarding permissions, before allowing |
| mini-portrait-light-onboarding-2b.png | iPad mini | portrait | light | Onboarding permissions, microphone allowed |
| mini-portrait-light-onboarding-3.png | iPad mini | portrait | light | Onboarding pairing step |
| mini-portrait-light-onboarding-5-progress.png | iPad mini | portrait | light | Onboarding model download progress |
| mini-portrait-light-onboarding-5.png | iPad mini | portrait | light | Onboarding voice setup choice |
| mini-portrait-light-onboarding-6.png | iPad mini | portrait | light | Onboarding finished |
| mini-portrait-light-onboarding-keyboard.png | iPad mini | portrait | light | Onboarding with keyboard; field visible |
| mini-portrait-light-pairing-code.png | iPad mini | portrait | light | Pairing with a pasted code (redacted here) and keyboard; address field visible |
| mini-portrait-light-qr-permission.png | iPad mini | portrait | light | System camera prompt; wording fine on iPad |
| mini-portrait-light-qr-scanner.png | iPad mini | portrait | light | No-camera message after allowing the camera |
| mini-portrait-light-settings-advanced.png | iPad mini | portrait | light | Settings, Advanced: phone layout, clean |
| mini-portrait-light-settings-call.png | iPad mini | portrait | light | Settings, Call (page scrolls): phone layout, clean |
| mini-portrait-light-settings-crash-reports.png | iPad mini | portrait | light | Settings, Crash reports: phone layout, clean |
| mini-portrait-light-settings-general.png | iPad mini | portrait | light | Settings, General: phone layout, clean |
| mini-portrait-light-settings-machines.png | iPad mini | portrait | light | Settings, Machines: phone layout, clean |
| mini-portrait-light-settings-permissions.png | iPad mini | portrait | light | Settings, Permissions: phone layout, clean |
| mini-portrait-light-settings-providers.png | iPad mini | portrait | light | Settings, Providers: phone layout, clean |
| mini-portrait-light-settings-shortcuts.png | iPad mini | portrait | light | Settings, Shortcuts: phone layout, clean |
| mini-portrait-light-settings-transcription.png | iPad mini | portrait | light | Settings, Transcription: phone layout, clean |
| mini-portrait-light-settings-updates.png | iPad mini | portrait | light | Settings, Updates: phone layout, clean |
| mini-portrait-light-settings-voice.png | iPad mini | portrait | light | Settings, Voice: phone layout, clean |
| mini-portrait-light-settings.png | iPad mini | portrait | light | Settings index (phone layout) |
| pro13-landscape-dark-main.png | iPad Pro 13 | landscape | dark | Main screen, app stays light in dark mode; header sits under the status bar (defect 1) |
| pro13-landscape-light-call.png | iPad Pro 13 | landscape | light | Call screen with captions; header sits under the status bar (defect 1) |
| pro13-landscape-light-conversation-rename-rotated.png | iPad Pro 13 | landscape | light | Inline rename of a conversation with keyboard, after rotation |
| pro13-landscape-light-conversation-transcript.png | iPad Pro 13 | landscape | light | Call with transcript panel; header sits under the status bar (defect 1) |
| pro13-landscape-light-dialog-forget-rotated.png | iPad Pro 13 | landscape | light | Forget machine confirmation after rotating with it open: intact |
| pro13-landscape-light-keyboard-minimized.png | iPad Pro 13 | landscape | light | Minimized keyboard bar; page scrolled up, header overlaps status bar (defect 4) |
| pro13-landscape-light-keyboard-shown-composer-hidden.png | iPad Pro 13 | landscape | light | Keyboard shown: composer, messages and call controls behind it (defect 2) |
| pro13-landscape-light-main.png | iPad Pro 13 | landscape | light | Main screen, desktop layout; header sits under the status bar (defect 1) |
| pro13-landscape-light-onboarding-1.png | iPad Pro 13 | landscape | light | Onboarding step 1, narrow centred column |
| pro13-landscape-light-onboarding-6.png | iPad Pro 13 | landscape | light | Onboarding finished |
| pro13-landscape-light-onboarding-setup.png | iPad Pro 13 | landscape | light | Onboarding model download |
| pro13-landscape-light-pairing-keyboard.png | iPad Pro 13 | landscape | light | Pairing (code redacted): focused address field half behind the keyboard (defect 6) |
| pro13-landscape-light-settings-advanced.png | iPad Pro 13 | landscape | light | Settings, Advanced: desktop layout with sidebar; Back and title under status bar (defect 1) |
| pro13-landscape-light-settings-call.png | iPad Pro 13 | landscape | light | Settings, Call (page scrolls): desktop layout with sidebar; Back and title under status bar (defect 1) |
| pro13-landscape-light-settings-crash-reports.png | iPad Pro 13 | landscape | light | Settings, Crash reports: desktop layout with sidebar; Back and title under status bar (defect 1) |
| pro13-landscape-light-settings-general.png | iPad Pro 13 | landscape | light | Settings, General: desktop layout with sidebar; Back and title under status bar (defect 1) |
| pro13-landscape-light-settings-machine-detail.png | iPad Pro 13 | landscape | light | Settings, Machine detail (test machine): desktop layout with sidebar; Back and title under status bar (defect 1) |
| pro13-landscape-light-settings-machines.png | iPad Pro 13 | landscape | light | Settings, Machines: desktop layout with sidebar; Back and title under status bar (defect 1) |
| pro13-landscape-light-settings-permissions.png | iPad Pro 13 | landscape | light | Settings, Permissions: desktop layout with sidebar; Back and title under status bar (defect 1) |
| pro13-landscape-light-settings-providers.png | iPad Pro 13 | landscape | light | Settings, Providers: desktop layout with sidebar; Back and title under status bar (defect 1) |
| pro13-landscape-light-settings-shortcuts.png | iPad Pro 13 | landscape | light | Settings, Shortcuts: desktop layout with sidebar; Back and title under status bar (defect 1) |
| pro13-landscape-light-settings-transcription.png | iPad Pro 13 | landscape | light | Settings, Transcription: desktop layout with sidebar; Back and title under status bar (defect 1) |
| pro13-landscape-light-settings-updates.png | iPad Pro 13 | landscape | light | Settings, Updates: desktop layout with sidebar; Back and title under status bar (defect 1) |
| pro13-landscape-light-settings-voice.png | iPad Pro 13 | landscape | light | Settings, Voice: desktop layout with sidebar; Back and title under status bar (defect 1) |
| pro13-landscape-light-window-909x1022-controls-over-logo.png | iPad Pro 13 | landscape | light | Floating window: window controls over the Sidevoice logo (defect 3) |
| pro13-landscape-light-window-settings-controls-over-back.png | iPad Pro 13 | landscape | light | Floating window, Settings: window controls over the Back button (defect 3) |
| pro13-landscape-light-window-tap-back-opens-controls.png | iPad Pro 13 | landscape | light | Tapping Back's lower half opened the window controls instead (defect 3) |
| pro13-landscape-light-call-fullscreen.png | iPad Pro 13 | landscape | light | Full-screen call: logo and banner collide with the status bar (defect 1) |
| pro13-portrait-dark-window-list.png | iPad Pro 13 | portrait | dark | Small floating window over dark wallpaper; app stays light; controls collapsed above content |
| pro13-portrait-dark-main.png | iPad Pro 13 | portrait | dark | Main screen, app stays light in dark mode; header sits under the status bar (defect 1) |
| pro13-portrait-light-call.png | iPad Pro 13 | portrait | light | Call with transcript panel (desktop layout); header sits under the status bar (defect 1) |
| pro13-portrait-light-conversation-menu.png | iPad Pro 13 | portrait | light | Conversation options menu (Rename, Remove from this device) |
| pro13-portrait-light-conversation-rename.png | iPad Pro 13 | portrait | light | Inline rename with keyboard |
| pro13-portrait-light-conversations.png | iPad Pro 13 | portrait | light | Conversation list beside a call; header sits under the status bar (defect 1) |
| pro13-portrait-light-dialog-forget-machine.png | iPad Pro 13 | portrait | light | Forget machine confirmation |
| pro13-portrait-light-keyboard-after-rotation.png | iPad Pro 13 | portrait | light | Keyboard open after rotation: composer and messages hidden behind it (defect 2) |
| pro13-portrait-light-keyboard-fresh-focus.png | iPad Pro 13 | portrait | light | Freshly focused composer: page scrolls so it stays visible (works) |
| pro13-portrait-light-keyboard-minimized-over-call-bar.png | iPad Pro 13 | portrait | light | Minimized keyboard bar covers Leave call (defect 5) |
| pro13-portrait-light-keyboard-shown-composer-hidden.png | iPad Pro 13 | portrait | light | Keyboard shown while already focused: composer and messages hidden (defect 2) |
| pro13-portrait-light-onboarding-1.png | iPad Pro 13 | portrait | light | Onboarding step 1, small centred column with much empty space |
| pro13-portrait-light-onboarding-2.png | iPad Pro 13 | portrait | light | Onboarding permissions |
| pro13-portrait-light-onboarding-pairing.png | iPad Pro 13 | portrait | light | Onboarding pairing step |
| pro13-portrait-light-settings-advanced.png | iPad Pro 13 | portrait | light | Settings, Advanced: desktop layout with sidebar; Back and title under status bar (defect 1) |
| pro13-portrait-light-settings-call.png | iPad Pro 13 | portrait | light | Settings, Call (page scrolls): desktop layout with sidebar; Back and title under status bar (defect 1) |
| pro13-portrait-light-settings-crash-reports.png | iPad Pro 13 | portrait | light | Settings, Crash reports: desktop layout with sidebar; Back and title under status bar (defect 1) |
| pro13-portrait-light-settings-general.png | iPad Pro 13 | portrait | light | Settings, General: desktop layout with sidebar; Back and title under status bar (defect 1) |
| pro13-portrait-light-settings-machine-detail.png | iPad Pro 13 | portrait | light | Settings, Machine detail (test machine): desktop layout with sidebar; Back and title under status bar (defect 1) |
| pro13-portrait-light-settings-machines.png | iPad Pro 13 | portrait | light | Settings, Machines: desktop layout with sidebar; Back and title under status bar (defect 1) |
| pro13-portrait-light-settings-permissions.png | iPad Pro 13 | portrait | light | Settings, Permissions: desktop layout with sidebar; Back and title under status bar (defect 1) |
| pro13-portrait-light-settings-providers.png | iPad Pro 13 | portrait | light | Settings, Providers: desktop layout with sidebar; Back and title under status bar (defect 1) |
| pro13-portrait-light-settings-shortcuts.png | iPad Pro 13 | portrait | light | Settings, Shortcuts: desktop layout with sidebar; Back and title under status bar (defect 1) |
| pro13-portrait-light-settings-transcription.png | iPad Pro 13 | portrait | light | Settings, Transcription: desktop layout with sidebar; Back and title under status bar (defect 1) |
| pro13-portrait-light-settings-updates.png | iPad Pro 13 | portrait | light | Settings, Updates: desktop layout with sidebar; Back and title under status bar (defect 1) |
| pro13-portrait-light-settings-voice.png | iPad Pro 13 | portrait | light | Settings, Voice: desktop layout with sidebar; Back and title under status bar (defect 1) |
| pro13-portrait-light-window-375x572-controls-over-avatar.png | iPad Pro 13 | portrait | light | 375x572 window: controls over the first conversation avatar (defect 3) |
| pro13-portrait-light-window-677x830-controls-over-avatar.png | iPad Pro 13 | portrait | light | 677x830 window: controls over the first conversation avatar (defect 3) |
| pro13-portrait-light-window-floating.png | iPad Pro 13 | portrait | light | Floating window: app leaves room for the controls (clean) |
| pro13-portrait-light-window-left-half.png | iPad Pro 13 | portrait | light | Tiled to the left half: phone layout, clean |
| pro13-portrait-light-window-minimum.png | iPad Pro 13 | portrait | light | Smallest window reached (375x486): usable |
| pro13-portrait-light-window-slide-over.png | iPad Pro 13 | portrait | light | Slide Over: phone layout, clean |
