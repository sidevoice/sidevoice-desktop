# The mobile app

`mobile/` is the Sidevoice app for phones: a Tauri 2 shell (`sidevoice-mobile`, identifier `ai.sidevoice.mobile` on iOS
and Android) around the same web interface the desktop app bundles. It is a crate of its own beside `desktop/`: a kind
of host is a crate, never a condition (AGENTS.md → "Host kind is a crate boundary"). Plan: sidevoice/sidevoice-desktop#289.

## What it is today

- **The window** (`mobile/tauri/src/lib.rs`) shows `voice/index.html`, the interface of the sidevoice-web release
  `web.pin.json` names (`npm run web` puts it in `ui/`, as for the desktop app, and every Tauri build and dev run starts
  with it).
- **The bridge** gives the page the app's members (`window.__sidevoiceHost`; "The bridge" below): the voice call the app
  runs, its engine, the microphone's permission and the pairings, through the commands every app shares.
- **No page captures anything.** The permission handler denies every request (microphone, camera, screen): the webview
  would grant them all if the app set none. The app owns the microphone and the speaker, as the desktop app does; the one
  camera is the app's scanner of the pairing code ("Scanning the pairing code" below), native, never the webview's.
- **Only the app's own pages.** The window refuses a navigation anywhere else (`navigation_allowed`). An `https` link outside the
  app opens in the system's browser instead, from Rust (`docs/BRIDGE.md` -> "Links outside the app"); any other goes nowhere.
- **The system's back goes through the page's history.** The page keeps each level of Settings (the list, a section, a machine) as an
  entry in its history, so a back goes up a level there and, from the list, closes Settings; with no Settings open there is nothing
  behind the room, and the system's back leaves the app (Android) or does nothing (iOS). Android needs nothing from the app: wry's
  `WryActivity`, which `MainActivity` extends, sends the system's back (the button, the gesture) to the web view's history while it
  can go back. iOS asks for it: a `WKWebView` has `allowsBackForwardNavigationGestures` off, and neither wry nor Tauri has an option
  for it, so the app sets it once when the window is made (`platform::webview::allow_back_gesture`), which turns on the edge swipe
  from the left, and the swipe from the right (forward) with it. Where the system already animated the swipe, the page does not
  slide Settings' levels again (`PopStateEvent.hasUAVisualTransition`, sidevoice-web).
- **The origin** the page presents is Tauri's own: `http://tauri.localhost` on Android, `tauri://localhost` on iOS
  (`sidevoice-shared-tauri`'s `platform/origin.rs`, the one the desktop app reads too). The node accepts both without configuration (docs/TARGETS.md). On Android the page
  is on http, so reaching a node's plain-http address on the local network is not mixed content.
- **Plain http to the local network.** A node on the local network has an address no certificate can name, so the app
  may speak plain http to it. On Android that is a network security config in `mobile/tauri/plugin/android`, merged into the
  app's manifest (the template's release build says `usesCleartextTraffic=false`, which a network security config
  overrides). It permits cleartext for **every** destination: the config names hosts, not private address ranges, and a
  pairing code carries whatever address the machine has. What keeps the app off public http is the page's own reach
  policy (it refuses a public address over http) and that the only page is the bundled one. On iOS it is
  `NSAllowsLocalNetworking` (`mobile/tauri/Info.ios.plist`), which allows local addresses and leaves App Transport Security on
  for everything else.
- **No pairings in backups.** The pairings hold the access token to the person's computer, so they are excluded from
  every OS backup and device transfer (operator decision, 2026-11-01), like the provider keys: after a restore the person
  pairs again. The record is `pairings/pairings.json` in the app's files, alone in its folder, so one folder is what is kept
  out, the temporary file of an interrupted write included. iOS marks `pairings/` `isExcludedFromBackup` before each
  write (`mobile/tauri/src/platform/backup/ios.rs`). Android excludes `pairings/`, and the SharedPreferences file of the provider
  keys (`keyring-sidevoice-providers.xml`, which another phone could not decrypt anyway), in the plugin's
  `res/xml/data_extraction_rules.xml` (Android 12 and newer: cloud backup and device transfer) and `res/xml/backup_rules.xml`
  (Android 11 and older), which its manifest points to. The details are in docs/PAIRING_STORAGE.md ("On the phone" →
  Backups).
- **Permission texts.** `NSMicrophoneUsageDescription`, `NSLocalNetworkUsageDescription` and `NSCameraUsageDescription` (the pairing code's scanner, below) are in
  `mobile/tauri/Info.ios.plist` in English, the base (App Store validation looks for them there), and in the languages the web
  interface ships (de, es, fr, it, ja, pl, zh-Hans, pt, ko, hi; `pt.lproj` holds the Brazilian strings so every Portuguese device, pt-PT included, gets them) in `mobile/tauri/ios/<language>.lproj/InfoPlist.strings`, which `generate`
  puts into the iOS project. `CFBundleLocalizations` in the plist is the list of languages iOS offers the app in. Adding
  a language is a folder in `mobile/tauri/ios` and an entry in that list; a test checks that they agree, and that the English
  of `en.lproj` is the plist's.
- **What the iOS app declares to Apple** (`mobile/tauri/PrivacyInfo.xcprivacy` and `mobile/tauri/Info.ios.plist`; the numbers below
  are the app as of the Tauri shell alone, and each later row that links more code re-reads them):
  - *Tracking: none. Collection: crash reports and handled errors.* `NSPrivacyTracking` is false, with no tracking domains.
    A build with a Sentry DSN (TestFlight, and the App Store after it) sends the app's crash reports and its handled errors
    by default (docs/CRASH_REPORTS.md), and Sentry keeps them, which is what Apple calls
    [collecting](https://developer.apple.com/app-store/app-privacy-details/). They are declared as *Crash Data* (the
    panics, with their log tail) and *Other Diagnostic Data* (the handled errors), each for *App Functionality* (Apple lists
    "minimize app crashes" there), not used to track and not linked to the person: there is no account, no name or contact is
    sent, and the installation id is random, made by the app and replaced after a year. That holds only while nobody ties
    the id to a person. The switch does not make this optional to declare: Apple's exception is for data the person opts in to.
    App Privacy in App Store Connect has to say the same two types.
  - *A provider the person chose* (their own key; audio to transcribe, a reply's text to speak) is not in the manifest. The
    app sends it straight to the provider, we never receive it, and the provider is not a "third-party partner" as Apple
    defines it ("external vendors whose code you've added to your app"): the client is our own code. Apple has no text on
    this very case, so the answer is a reading of that definition. App Review Guideline 5.1.2(i) (disclosure and explicit
    permission before personal data goes to a third party, "including with third-party AI") applies either way.
  - *Required-reason APIs: file timestamp only.* The executable imports `stat` and `fstat` (Rust's `std::fs`, which
    Tauri reads its bundled files and its data directory with), declared with reason `C617.1` (metadata of files in the
    app's own container). It calls nothing of the other categories: no system boot time (`mach_absolute_time`,
    `systemUptime`), no disk space (`statfs`, `statvfs`, the volume capacity keys), no user defaults, no active
    keyboards. `cargo xtask mobile build ios` checks it on every build: the executable's strings are read for the names of
    those APIs, and a call the manifest gives no reason for fails the build, so a library that brings one in is caught
    where it lands.
  - *Export compliance: standard TLS of the app's own; France is open.* Besides the system's TLS (the web view) and hashing,
    the iOS build links rustls with aws-lc-rs: through `reqwest` (the engine's providers and downloads, the crash reports)
    and `tokio-rustls` (the call's link, `shared/core/src/call_link.rs`). `cargo tree --locked -p sidevoice-mobile --target
    aarch64-apple-ios -e normal -i aws-lc-rs` shows it.
    - *Apple.* The key is `false` when the app, its libraries included, "only uses forms of encryption that are exempt from
      export compliance documentation requirements"
      ([Complying with Encryption Export Regulations](https://developer.apple.com/documentation/security/complying-with-encryption-export-regulations)).
      For an industry-standard algorithm not provided within the operating system, the document Apple requires is the
      French encryption declaration, and only for an app distributed in France
      ([Export compliance documentation](https://developer.apple.com/help/app-store-connect/reference/app-information/export-compliance-documentation-for-encryption)).
      So `false` is right without France. With France, the declaration is uploaded, the key becomes `true` and
      `ITSEncryptionExportComplianceCode` takes the code Apple gives. App Store Connect's own questions have the last word.
    - *France.* Supplying a means of cryptology that does more than authentication and integrity is declared to ANSSI a month
      ahead ([décret 2007-663](https://www.legifrance.gouv.fr/loda/id/JORFTEXT000000646995), articles 3 and 4), and its list
      of exemptions (annexe 1) has no entry for an app with TLS. Whether such an app is a "means of cryptology" at all
      is for ANSSI to say.
    - *United States.* A finished app anyone can get from the store, with standard cryptography, fits the mass-market note
      (ECCN 5D992.c), and since 2021 the yearly self-classification report covers mass-market components and
      'executable software' (a term for hardware components' software), not finished mass-market software
      ([15 CFR 740.17(e)(3)](https://www.ecfr.gov/current/title-15/section-740.17)). No report is due on that
      classification, which is the exporter's own to make.
    - The value stays `false` until the owner decides on France. An iOS build with only the system's TLS would make it
      right everywhere.

## The bridge

`mobile/tauri/src/bridge.rs` composes the page's script as the desktop does (docs/BRIDGE.md → "Parts"): the transport of the
shared plugin (`sidevoice-shared-tauri`), the members every app shares (`sidevoice-shared-tauri/js/members.js`) and the app's own
part, `mobile/tauri/js/mobile-bridge.js`, which assembles `host`:

| `host.*` | What |
|---|---|
| `voice`, `engine` | The voice call the app runs itself (sidevoice-voice on the phone's microphone and speaker) and the engine it takes its models from: sherpa-onnx (Silero) and the remote providers on a phone (sidevoice-engine's README, "Android" and "iOS"). |
| `callLink` | The call's link to the room (the core's call websocket), opened and kept by the app: it answers the room's keepalive and keeps what the room sends while the phone is locked and the page does not run, and the page catches up when it runs again (docs/BRIDGE.md → "The call link"). The replies are still spoken, the turns sent and the Live Activity fed by the page, when it runs. |
| `microphone` | The system's own permission, never the webview's: AVFoundation's on iOS, the runtime permission on Android (`sidevoice-shared-tauri`'s `platform/microphone`). `openSettings` opens the app's page of the system's settings, and `help(language)` gives the app's own words for a blocked microphone on this phone (`mobile/tauri/i18n/native/<language>.json`, all eleven languages, English the fallback; D-HOST-OS). |
| `pairings` | The pairings in the app's private storage (`mobile/tauri/src/pairings.rs`), not the webview's. |
| `presence` | `{ media: "app" }`: the app owns the call's audio, so the page registers no Media Session and plays no Now Playing element of its own. `screenAwake` keeps the screen on during a call when the person asked for it (Settings, Call): the page asks the app's own `keep_screen_on`, which sets iOS `isIdleTimerDisabled` / Android `FLAG_KEEP_SCREEN_ON` (below), since a phone's webview has no Screen Wake Lock that holds. The app answers the headset's play/pause and the lock screen's (the shared plugin's `platform/media_controls`: MediaPlayer on iOS, a `MediaSession` held by the call's service on Android; docs/MEDIA_CONTROLS.md). |
| `shortcuts` | The headset's presses, the only shortcuts a phone has (docs/BRIDGE.md → "The shortcuts" → "The mobile app"): `get`, `subscribe` and `setHeadset`, reporting the `headset` group alone (`shortcuts: {}`, `inApp: false`) with what each press can do on this phone (`actions`, from the shared media controls' `presses`), so Settings › Shortcuts shows only that, with no platform check in the page. Single press: mute, and the double press: nothing, until chosen (say one thing, skip what is playing, or mute), where the press can do it. Kept in `headset.json` of the app's own files (`mobile/tauri/src/bridge.rs` (`headset`)), untouched by what a press can do; what the presses do is `shared/headset`'s, shared with the desktop. **iOS**: in a call only the AirPods / Beats Press to Mute reaches the app (a headset's other presses are hands-free call control, which iOS gives only to CallKit calls), opted in at launch through `AVAudioApplication` (docs/MEDIA_CONTROLS.md): the single press is reported as the system's mute alone and there is no double press, so the page shows a line and no choice. No Now Playing, no remote commands, at any time. **Android**: both presses, every action: the call service's `MediaSession` (`onPlay`, `onPause`, and `onSkipToNext` for the double press: the framework turns a headset's PLAY_PAUSE or HEADSETHOOK pressed twice within the system's double-tap time into it, with skip-to-next advertised only while the double press has an action, so that a single press is immediate otherwise), released with the service at hang-up. With "Treat calls as system calls" on, the system mutes: `managedBySystem`, the rows are read-only. |
| `reach` | `{ plainHttpPrivate: true }`, as on the desktop. |
| `deviceName` | The name the person gave the phone (`mobile/tauri/src/platform/device_name`), read when the window is made: on Android `Settings.Global` `device_name`, else `Settings.Secure` `bluetooth_name`, else the model (`Samsung SM-A600FN`), with no permission; on iOS `UIDevice.current.name`, which since iOS 16 is the generic model ("iPhone") without the user-assigned-device-name entitlement. Without it the page would name the phone from the webview's user agent ("Chrome on Android"). |
| `debug` | The developer options of a nightly or a dev build (docs/BRIDGE.md → "The developer options"); absent in a release. One switch, on Android only, `systemCall` ("Treat calls as system calls", off by default: "The system's call" below; `available` is empty on iOS), kept in `developer-options.json` of the app's own files and set through the app's own `developer_options` command (`mobile/tauri/src/developer_options.rs`). |

| `build` | What this build is, in the desktop's shape (docs/BRIDGE.md → "The build"): `{channel, version, commit?, date?}`. `cargo xtask mobile build` and `testflight` tell the build script (`mobile/tauri/build.rs`) the channel: on CI `release` for a tag `mobile-vX.Y.Z` ("Release" below) and `nightly` for everything else, with its `commit` and `date`; `dev` on a laptop, `SIDEVOICE_BUILD_CHANNEL` overriding; `version` is `tauri.conf.json`'s. The page unlocks its Developer options by the channel (Settings → Advanced, the Build row tapped 10 times; nightly only). |
| `codeScanner` | `{ permission(), request(), scan(), cancel(), openSettings() }`: the camera that scans the pairing QR code a machine shows ("Scanning the pairing code" below). |
| `screen` | `{ locked() }`: whether the screen is locked now, a screen that is off counting as locked (docs/BRIDGE.md → "The screen"): Android's keyguard or the screen off; iOS's protected data gone, so only with a passcode and some seconds after the lock. The page's "only with the screen off" thinking sound; where the app plays that sound (`cue`, iOS) it follows the lock itself (docs/BRIDGE.md → "The cues"). |
| `callSurface` | `{ active() }`, always `true`: the app draws the call's own surfaces (iOS's Live Activity, Android's call notification) from the room's `callSurface`, so the page publishes what costs it work (the creatures' stills, the spoken page). "The call surface" below. |

Nothing of the desktop's own (`localHost`, `reset`, `shortcuts`, `muteShortcut`, `callControls`, `updater`) is
offered. The page reports the call (the members' `room`) to the app's own `call_state`, and the app runs commands on the room
through `run` (the call's service hangs up through it).

- **Who may call.** The app's one window, `main`, on the app's own origin (`is_the_page`), as every shared command asks
  first; `mobile/tauri/capabilities/main.json` grants it every command of `shared/tauri/ACL.md` but the call's levels
  (`bridge_level`, `bridge_playback`), which feed the desktop's call controls card, and the app's own `call_state`. A
  test keeps the two in step.
- **The application host** (`AppHost`) is the desktop's, with the phone's hooks: every request admitted (a phone never
  resets its data under the call), the provider keys under `ai.sidevoice.mobile.providers` (docs/CREDENTIALS.md), and the
  models in `models/` of the app's own files, private to the app and kept out of the device backup (iOS marks the
  folder, Android's backup rules name it). A page that loads anew owns none of the calls of the one before; quitting stops
  the calls and lets the models go, as on the desktop.
- **The call's lifecycle** (D-CALL-LIFECYCLE, `mobile/tauri/src/call.rs`), the same on both phones: the green call button
  starts the call, the red one ends it.
  - **The room's call** is the app's own call (Android's foreground service; on iOS the audio session and the Live
    Activity), and, on Android, a phone call of the system's own only while the nightly developer option "Treat calls as
    system calls" is on ("The system's call" below: the service adds a Telecom call): the page reports the call to the app's own
    `call_state`, with its page's number (asked once from `call_page`, so a report of a replaced page that reaches the
    app late changes nothing), and one thread of the app (`RoomCall`) takes the reports, the page changes and the
    service's own end in order. The service starts when the report says joined (a press of the green button, with the app in
    front, as Android requires) and stops when it says not (the red button, a page that loads anew, the app quitting).
    A start the system refuses is logged by its code (`not-visible`, `microphone-permission`, …), and the call goes on in
    front. The service ending on its own (Hang up in its notification, the app removed from the recents list, the
    system) hangs up the call on the page (`window.__sidevoiceHost.run({command: "hang-up"})`). The media controls follow `call_state` too, and the
    call's service owns the Android media session.
  - **The call's audio** holds the audio session (iOS): sidevoice-shared's host tells the app before the first voice
    call's audio opens and after the last one's has stopped (`Hooks::calls`, `CallActivity`; the idle state that answers
    a stop, which sidevoice-voice sends once its audio is closed; the desktop does nothing there). Every voice call
    counts, a try in Settings too. A session the system will not activate refuses the call with its code
    (`audio-session-activate-failed`). On Android, while the room's call is a Telecom call, the first voice call's audio
    waits for Telecom (up to 5 s; past it the voice call is refused with `audio-session-activate-failed`):
    setting the call active switches the audio mode to communication and the route to the loudspeaker, and
    AAudio cuts off any stream open across that (a spurious "audio device unavailable" at the call's start), so the
    first voice call's audio opens only once the call's service reports `audio`: Telecom made the call active and its
    route settled, or at once when Telecom refuses the call (it stays the app's own), or after 3 s whatever Telecom is
    doing. logcat (`SidevoiceCall`) says which: `audio: the call's audio opens now: …`.
- **The audio session** (iOS; D-AUDIO-SESSION, sidevoice-voice's `Session`): declared at the app's start as
  play-and-record, the loudspeaker rather than the receiver, and Bluetooth hands-free allowed, in a mode that follows the route (`call::mode_for`, decided on a device 2026-11-13): `.default` while the call plays on the phone itself (receiver or loudspeaker: loud, at the media volume; `.voiceChat` and `.videoChat` are quiet there) and `.voiceChat` while it plays on headphones, Bluetooth, a car or AirPlay (the AirPods' press-to-mute gesture works in `.voiceChat`, not in `.default`). It is declared for the route as it is at the app's start, before every voice call's audio (Settings previews included) and after a media services reset; activated only when a call starts (above). While a voice call's audio is open, every route change (reason other than our own `categoryChange`) declares the mode the new route wants, live: no call or room restart. The declaration is itself a route change (`categoryChange`), which makes the voice open its microphone and speaker streams again by itself as the route is now (sidevoice-voice's `recovery`, cpal's `StreamInvalidated`), the audio only, at most a brief glitch. The mode is also checked once more as the session goes active, before any stream opens (a headset's hands-free can appear at the activation), a switch to `.voiceChat` adds the AirPods press-to-mute observer again (as each call does when its record session goes active), and the receiver-to-loudspeaker override runs again after a switch. Every switch is logged in the `audio` category with its route-change line. The voice declares nothing of its own on iOS: the app's declaration is what the system applies. Once it is active (the app's activation, CallKit's, or the app's again after
  an interruption), a call that plays on the phone itself (the receiver or the loudspeaker) is moved to the loudspeaker with
  `overrideOutputAudioPort(.speaker)` (`mobile/tauri/src/platform/loudspeaker.rs`): `DefaultToSpeaker` alone left the
  call very low on the iPhone's loudspeaker, the volume keys moving it only a little, while headphones were loud (the
  receiver, or the low play-and-record level Apple has been told of since iOS 13, developer forums thread 721535). The
  override lasts until the route changes; headphones, a car or AirPlay are left as the system chose. Android has no
  session to declare. **Not verified on a device yet**; see
  "Not verified" below.
- **Background audio** (iOS): `UIBackgroundModes` `audio` in `mobile/tauri/Info.ios.plist`, so that a call goes on with the
  screen locked, and no other mode; `cargo xtask mobile check-ios` checks it on the app as built. Android keeps the call's process with its foreground service (above), which runs for exactly the call.
- **HTTPS on Android.** The engine's `reqwest` verifies certificates with `rustls-platform-verifier`, whose Android side is
  Kotlin: the Android library of `mobile/tauri/plugin` adds it to the app's Gradle build (from the crate's own Maven directory,
  which `cargo metadata` finds, at the version Cargo.lock resolves; `consumer-rules.pro` keeps it from R8), and the app
  hands the verifier the application's context at start (`mobile/tauri/src/platform/tls/android.rs`). `ndk_context`, which
  cpal and the provider keys need, is set by Tauri's runtime (tao) before the app's code runs: nothing to do for it.
- **The engine's native libraries.** sherpa-onnx is shared on a phone: `libsherpa-onnx-c-api.so` and `libonnxruntime.so`
  per ABI on Android (in `jniLibs/<abi>/`), `sherpa-onnx.xcframework` and `onnxruntime.xcframework` on iOS (one shared ONNX Runtime, for sherpa-onnx and the smart-turn backend; embedded and signed through `bundle.iOS.frameworks`
  in `mobile/tauri/tauri.conf.json`, beside the system frameworks the Rust library calls and Xcode must link: AVFoundation and
  AVFAudio for the audio session and the microphone's permission, AudioToolbox for cpal's audio units, Accelerate for whisper.cpp's CPU code; Metal and MetalKit, which whisper.cpp runs Whisper on, are linked by the Tauri template already). whisper.cpp itself is compiled into the Rust library from source by the engine (CMake on the PATH, as on macOS), its Metal shaders embedded in it: nothing more to bundle. `cargo xtask mobile build` gets them from the engine's own `cargo xtask mobile-libs android|ios` (no engine build), at the commit Cargo.lock pins (the archives its pins name, checked against their digests), and builds the
  app against the same directories (`SHERPA_ONNX_LIB_DIR`, and on iOS `ONNXRUNTIME_FRAMEWORK_DIR`), so nothing is downloaded unchecked. Both variables are also
  written into the repository's `.cargo/config.toml` (`[env]`) for the length of the build and taken out after it: the
  cargo the native project runs again from inside its build (Xcode's build phase, Gradle's `rust` task) gets from the
  Tauri CLI only the `TAURI*`, `WRY*`, `CARGO_*` and `RUST_*` variables, and would otherwise link a copy of its own. Git ignores both
  (`mobile/tauri/frameworks/`, the `.so` files of `jniLibs`).
- **The log**: `tracing`, as the [logging guideline](https://github.com/sidevoice/.github-private/blob/main/docs/logging.md) says: one subscriber (`mobile/tauri/src/lib.rs`, `SIDEVOICE_LOG` for the file only, default `info`; the Xcode scheme sets it, Android has no environment) with a file in the app's log folder (written by `tauri-plugin-log`'s file logger, 2 MB x 5, full detail) and the system's log: `warn` and `error` of our own targets, nothing else (`shared/core/src/system_log.rs`: a `Targets` filter that `SIDEVOICE_LOG` cannot widen, with `crash_backtrace` off by name). On iOS the layer is `tracing-oslog` (subsystem `ai.sidevoice`, one category, `app`), on Android logcat under the tag `sidevoice`. A dependency's line, the page's console lines (target `webview`) and the info and debug lines of ours stay in the file. Our lines are masked at the source (fixed sentences, ids and counts in fields), because `tracing-oslog` writes them public. On iOS `tracing-oslog` also writes the names and fields of admitted spans (`target::name(field: value)`) into the public activity name, from DEBUG up: the span fields of our targets must only hold values allowed in the system log. The page's console lines reach the log through the shared plugin's `webview_log` command, which allows only listed shapes (`shared/tauri/src/webview_log.rs`); `tauri-plugin-log` is not installed, its file logger is only built for the file's place and rotation. The crash report's ring of log lines (`docs/CRASH_REPORTS.md`) leaves the `webview` target out by name. No layer writes to stdout or stderr.
  - **Panics**: the shared hook (`shared/core/src/logging.rs`, installed with the subscriber, first thing in `run_app`) replaces the standard hook and never chains it: a `panic` event with the place, the thread, the version and the message only when it is a literal, then a `crash_backtrace` event with the frames, which only the app's file receives. The record is written to the file at once, so there is no file to re-read at the next launch; the writers only try their locks inside the hook. The same hook leaves the record the app's Sentry crash report is built from (`docs/CRASH_REPORTS.md`: written at panic time, sent at the next start, never from the hook). Neither platform has a native crash handler of ours, so the system's own crash report, after an abort, has the stack only.

### Not verified

What only a device shows, for the M-FG gate (plan §F.2): the system's back in Settings (the iOS edge swipe from the left, Android's back
button and gesture) going up a level from a page, closing Settings from its list and leaving the room as it was, with no second slide
after the iOS swipe's own animation; a call's first Join on each phone (remote STT/TTS and Silero, a
turn and a reply); the audio session's route (loudspeaker, a wired or Bluetooth headset) and what other apps' audio does
when a call starts and ends (the session is activated and deactivated with it); the call's service starting and
stopping with the call, and its Hang up; the media controls (a headset's play/pause with and without headphones,
the lock screen and Control Center on iOS, the call notification's controls on Android); that a model download and a remote provider's request
pass the verifier on Android; that the xcframework is embedded and signed in an iOS archive; and the APK's libraries
loading on a phone. The pairing code's scanner: the camera prompt and a denial on each phone (and the Settings link after a
denial), a QR from a screen and from paper read in the page's viewfinder, Cancel and the system's back gesture during a scan, the web view
becoming opaque again after a scan, and a scan with the app sent to the background. The system's call: the Telecom call in a Bluetooth or car kit, its mute and
disconnect, a phone call holding it, the loudspeaker chosen, and what Telecom's communication mode does to the call's
audio (cpal's streams are not `VOICE_COMMUNICATION`, cpal#995).

## Scanning the pairing code

A phone pairs with a machine from the code the machine shows (`npx sidevoice pair-device`, or the agent's `voice_pair_device`): the
code (`SV1.…`) and, with it, the same text as a QR (sidevoice-connector `pairing.rs`, `qr_text`). The QR holds nothing but the
code, so scanning it is typing it: the page reads what the camera returns exactly as it reads a pasted code, and the typed path
stays as it was (sidevoice-desktop#405).

- **The scanner** is Tauri's official `tauri-plugin-barcode-scanner` (maintained by Tauri; CameraX with ML Kit's barcode model, delivered by Google Play services, on Android; AVFoundation on iOS), registered in `mobile/tauri/src/lib.rs`. Its commands are granted to the window one
  by one in `capabilities/main.json` (scan, cancel, check/request permissions, open the app's settings; not its vibration).
- **`host.codeScanner`** (`mobile/tauri/js/mobile-bridge.js`) is the page's one way to it: the plugin's permission states and
  rejection strings stay there, and the page gets `permission()` / `request()` (`granted | prompt | denied`), one `scan()` that
  never rejects (`scanned` with the text, `cancelled`, `denied`, `unavailable`: no camera, a simulator), `cancel()` and
  `openSettings()`. Only QR codes are looked for.
- **The viewfinder is the page's.** The scan is windowed: the camera is drawn behind the web view and the page shows it through
  (the plugin makes the web view transparent for the length of the scan), so the page draws the frame and its Cancel.
- **The camera permission** is the system's own, asked by the plugin when the person taps Scan (iOS: `NSCameraUsageDescription`, in
  the eleven languages like the others; Android: the runtime `CAMERA` permission the plugin's manifest merges in, with its
  `VIBRATE`, which nothing calls). A denial is an answer the page words, with `openSettings()` where the system will not ask
  again; typing the code is always there.
- **No device is left out for lacking a camera.** The plugin's manifest declares `android.hardware.camera.any` (and asks for
  `CAMERA` and `VIBRATE`); the plugin of `mobile/tauri/plugin` replaces the feature as not required, adds `camera` and
  `camera.autofocus` as not required, and removes `VIBRATE`, which nothing calls. The plugin's scan never answers on an
  Android phone without a camera, so `scan()` first reads the web view's video inputs and answers `unavailable` when it
  finds none (a list it cannot read is left to the plugin; iOS refuses a missing camera itself).

## Who owns the native projects

The generator model is **G-a: repeatable generation** (design D.4). `mobile/tauri/gen/android` and `mobile/tauri/gen/apple` are
what the Tauri CLI writes, are committed, and are **never edited by hand**. Whatever the app needs beyond the template
is an input the CLI reads:

| What | Input |
|---|---|
| Identifier, name, version, minimum OS versions, the web interface to bundle | `mobile/tauri/tauri.conf.json` |
| iOS `Info.plist` keys (permission texts, export compliance) | `mobile/tauri/Info.ios.plist` (merged by the CLI) |
| The iOS privacy manifest | `mobile/tauri/PrivacyInfo.xcprivacy`: the CLI has no setting for it, so `generate` puts it in `gen/apple/sidevoice-mobile_iOS/` before the CLI makes the project, and the project lists it as a resource of the app (`generate` fails if it does not) |
| The iOS permission texts in each language | `mobile/tauri/ios/<language>.lproj/InfoPlist.strings`: the CLI has no setting for them, so `generate` puts them in `gen/apple/sidevoice-mobile_iOS/` before the CLI makes the project, and the project lists them as resources of the app, with each language as a known region (`generate` fails if it does not) |
| Android manifest entries, resources and, later, Kotlin | the Android library of `mobile/tauri/plugin` (a Tauri plugin carrying only native project inputs; Gradle merges its manifest into the app's) |
| App icons | `mobile/tauri/app-icon/` (drawn from the brand by `npm run icons`; `tauri icon` derives every size) |
| The Rust toolchain and the mobile targets | `mobile/rust-toolchain.toml` |

`cargo xtask mobile generate android|ios` makes a project anew (the old one removed) and derives the icons into it. The
iOS project needs macOS and XcodeGen. Run it after changing an input or the Tauri CLI's version, and commit the result.
An iOS build merges `Info.ios.plist` into
`gen/apple/sidevoice-mobile_iOS/Info.plist`, so a local iOS build changes that one file; `generate` restores it.

`compileSdk` is the template's (37 with the CLI pinned in package.json) and moves with the CLI. **`targetSdk` is 36**, the
plan's: the template writes 37 and the CLI has no setting for it, so `generate` writes 36 over that one line (and fails
if the template stops having it). Android 17 (API 37) asks an app that targets it to be allowed the local network
(`ACCESS_LOCAL_NETWORK`, a runtime permission) before it reaches a machine on it, and the app declares and requests
nothing of the kind yet; moving `targetSdk` to 37 comes with that permission, in the manifest and as a request before the
first connection to a paired machine.

## The call's service (Android)

A call must outlive the screen: with it off, or another app in front, Android stops a process that holds the microphone
unless a foreground service says it is in use. `mobile/tauri/plugin` carries that service (`CallService.kt`, `MobilePlugin.kt`
and the manifest entry, all merged into the app by Gradle). It has the foreground service types **microphone** (the call
listens) and **media playback** (the agent speaks), and the call's notification, Sidevoice's own card ("The call surface"
below, "Android's card").

- **Start while visible.** Android lets a microphone service start only from an app that is on screen and has the
  microphone allowed (since Android 14, and enforced strictly from 15), so `start_call_service` is called while the app is
  visible. Visible is the hosting activity's own lifecycle (started), not the process's, which reports a stop some time
  late. The call refuses by name (`not-visible`, `microphone-permission`, `already-running`, `not-allowed`) instead
  of by the system's exception. Once the service runs, it goes on in the background.
- **A deterministic end.** One service at a time, and one `Stopped` report to the app for each start, whoever ends it. Each
  start is a session with a number, which the service carries in its intents; the system ends a service after the app may
  have started the next call, so a service only acts on its own session (its end, its focus, its notification's Hang up
  are nothing once that session is over). `cargo xtask mobile test android` runs the JVM tests of that rule. Whoever ends it:
  the app (`stop_call_service`: `requested`), the person (Hang up in the notification: `hang-up`; the app removed from
  the recents list: `task-removed`) or the system (`system`, also when it refused the start). The notification, the
  audio focus and the service go with it, and the system never restarts it: a call does not survive its process.
- **Audio focus.** The service holds the call's focus (transient: other media pauses and comes back after) from the start
  until Telecom holds the call (then the focus is Telecom's: "The system's call" above), and reports `Focus` changes (`gained`, `lost`, `lost-transient`, `duck`, `refused`). What to do about them (mute,
  pause, hang up) is the call's decision, not the service's.
- The Rust side is `start_call_service(app, details, on_event)`, `update_call_service(app, details)` and
  `stop_call_service(app)` of `sidevoice-mobile-plugin` (`call_service.rs`); the app's call code reaches the service through
  them. On iOS there is no service: the same functions start, update and end the call's Live Activity, and the call stays
  alive through the `audio` background mode.
- The manifest declares `RECORD_AUDIO`, the foreground-service permissions (microphone, media playback and phone call),
  the Telecom ones ("The system's call" above) and `POST_NOTIFICATIONS`; asking the
  person for the microphone and for notifications is the microphone permission's row. Without notifications allowed
  (Android 13 and later) the service runs and the system lists it, but shows no notification.

## The system's call (Android: Telecom)

**Android only, and off by default** (operator, 2026-11-02). iOS has none: the app does not use CallKit, which Apple does not
accept in apps sold in China, nor the `voip` background mode it needs; the call's surface there is the Live Activity
(below). With the nightly developer option "Treat calls as system calls" off, nothing is registered with Telecom (the call's
foreground service runs, with its own focus and its card, "The call surface" below), and the call's audio opens
without waiting for the system.
The option is read when each call starts; one call keeps the kind it started with. The rest of this section is what the
option turns on.

The room's call is then a phone call of the system's own, so the system's in-call screens and a Bluetooth or car
kit show it and act on it. It is the plugin's
call service (`sidevoice-mobile-plugin`'s `call_service`), started and ended as above (`mobile/tauri/src/call.rs`).

- **Core-Telecom** (`androidx.core:core-telecom`), in the call's service (`CallService.kt`): once it is in the
  foreground it adds a self-managed outgoing audio call, named after the conversation, and sets it active. Telecom holds the
  call's audio from then (the mode, the focus, the route), so the service gives up its own focus request (a loss reported
  meanwhile is given back as a gain) and chooses the loudspeaker over the earpiece (as the app does on iOS). The notification stays
  the app's card, without its audio switch (the route is Telecom's then). A disconnect from outside the app ends the
  service as its notification's Hang up does (`hang-up`); Telecom ending the call otherwise is `system`. Telecom refusing
  the call (an emergency call on, the registration failing) leaves the call the app's own: the service's focus.
  The manifest adds `MANAGE_OWN_CALLS` (granted at install), `FOREGROUND_SERVICE_PHONE_CALL` (the service is also of type
  `phoneCall`) and `MODIFY_AUDIO_SETTINGS` (below).
- **Mute.** A mute or unmute from the system's side (Telecom's `isMuted`) is the voice
  host's native mute of the call ("The call surface" below), and is set on the page's own mute, as the person's (`window.__sidevoiceHost.run({command: "mute", muted, page, since})`; nothing when it is
  so already), carrying the call it is for as the interruptions' commands do. The page's mute goes the other way when it
  changes: as the system's microphone mute (turned off again
  when the call ends, if the service turned it on), so a car kit shows what the page shows.
- **Hold.** The system holding the call (another call taking its place: Telecom's `onSetInactive`)
  pauses it as an interruption does (D-AUDIO-FOCUS, "Audio interruptions" below), and taking it off hold resumes it.
- **The title** follows the conversation: the notification gets a new name (Telecom's own
  name for the call is the one it started with: Core-Telecom 1.0 has no update for it).
- **The media controls** (docs/MEDIA_CONTROLS.md): the media session stays, without a card, because Telecom leaves a self-managed
  call's headset buttons to the app.

## The call surface

The call's own surfaces, drawn by the app: the iOS Live Activity
(the Lock Screen card and the Dynamic Island) and Android's ongoing call notification. Their design is
research/live-activity-design-2026-11-02 (HANDOVER.md); this is how their data gets there and how they act on the call.

- **One snapshot for both.** The page projects it in its room snapshot (sidevoice-web's `callSurface`, beside the
  `callCard` the report already carries), and the bridge relays it in every `call_state` report as `surface`. The app reads
  it with the room's `mood`, `turn`, `busyReason` and `canSkip` (`mobile/tauri/src/surface.rs`) into the plugin's
  `CallSurface` (`mobile/tauri/plugin/src/call_surface.rs`), which travels in the `CallDetails` the call's service is
  started and updated with, on every change, at most once every 250 ms (Android drops a notification's updates past
  about five a second; a change inside that is shown at its end). Every field has a default: a page that sends less, or
  a surface the app cannot read (logged), shows an empty, idle call, and never stops the call.
- **What it carries** (camelCase, as Android's `updateCallService` receives it in `surface`): `phase` (`idle`,
  `listening`, `transcribing`, `said`, `working`, `speaking`, `holding`, `offline`: the page's state line's order,
  `said` while the person's words just sent show), `canSkip`, `canCancelSend`, `model` and `machine` (worded by the page),
  `workingSince` (ms since the epoch, the room's busy clock, which may start a few seconds before the stage shows
  working; absent when the page does not know it: no time is made up), `still`, up to three `others` (`{title, still}`),
  `conversationCount` (every conversation, the current one included), `page` (`{text, lit}`, the spoken page while
  speaking, `lit` in UTF-16 code units of `text`: the voice's position, which only paces the chunks), `said`, and `words` (`state`, `offline`, `mute`, `unmute`, `skip`,
  `skipName`, `cancelSend`, `hangUp`, `route` with `{route}` to fill, `speaker`, `conversations`), all in the page's
  language. `language` is the page's (`callCard.language`; empty: the device's), for what the system words itself
  on a surface (iOS: the working timer). `offline` is always there: a surface the app stopped updating draws the offline state with it. While the call
  switches conversation, the surface keeps what it showed until the new conversation's report comes.
- **The creatures, by reference.** A still is `{id, k, file}` in the snapshot: the page's id (`<threadId>#<px>`; 240 px
  for the current conversation, 108 for the others), `k` (how much of the still the body takes, 1 by default) and `file`,
  the PNG's name in the stills folder, which the app fills (the id's bytes in hex, `.png`). The page hands each PNG over
  once per id (`host.callSurface.still({id, png, px})`, base64, the app's `call_still`) and forgets the ones it shows no
  more (`host.callSurface.forget(ids)`, `call_forget`). The bridge sends the reports, the stills and the forgetting one
  after the other, and a still is answered only once its file is kept, so a report never names a still the app does not
  have yet. Both are done on the call's own thread, in order with the reports: a forgotten still's file stays until
  neither the surface the service last showed nor the next one draws it (an update can wait up to 250 ms). The app keeps
  a still only if it is a PNG of `px` × `px` (its `IHDR`; at most 480 px and 512 KB, an id of at most 120 bytes, at most
  8 MB in all) in the stills folder (`stills_dir`): `call-stills/` in the App Group container `group.ai.sidevoice.mobile`
  on iOS, where the widget extension reads it, or the app's cache where there is no shared container (Android, and iOS
  until the app is entitled to the group). It is emptied at the app's start and when a page loads anew (its call ended
  with it); the new page sends its own.
- **What the person does on a surface** comes back as the service's event `{"type":"action","action":…}` (`mute`,
  `unmute`, `skip`, `cancel-send`, `hang-up`, `open-conversations`; `CallEvent::Action`), from the notification's buttons
  or the Live Activity's intents, or on iOS as the link the app is opened with (`sidevoice://conversations`, Tauri's
  `RunEvent::Opened`). Each call action has one native owner, the one the page's own button ends in too, and the app
  calls it itself (`Room::act`, `mobile/tauri/src/call.rs`): with the phone locked the WebView may not run script, so
  nothing waits for the page. **Mute** (the Live Activity's mute button asks `toggle-mute`: the app sets the other of the mute it last
  showed on the card, so a tap does what the card showed, as Android's buttons do; the button carries no value (a
  toggle's, which a locked phone sent wrong and whose system face went back, is gone); a tap that changes nothing still draws the card again; the
  `intent` log category has what the card showed and the app's mute, for every tap) is the voice host's mute of the room's call, the lane the microphone is routed to
  (`AppHost::mute_microphone`, the same `VoiceState` mute as the page's `voice_mute`), and the call's surfaces show it at
  once, past the update interval, while the page's reports from before it (one that disagrees) are not taken, for up to
  3 s from the page's first report after it (a page still reporting the other mute then did not run it) (the card and the system's call agree); **cancel send** is its cancel of the unreported turn
  (`AppHost::cancel_microphone_input`, as `voice_cancel_input`); **skip** its cancel of what is said
  (`AppHost::skip_playing`, as `voice_cancel_say`); **hang up** drops what is said, stops every call of the page and
  routes the microphone nowhere (`AppHost::stop_calls`; the audio session is given back once the last call's audio has
  stopped), and ends the call's service and its Live Activity; the page's reports of that call joined (sent before it
  ran the hang-up) do not start it again. The page is told too, first, as its own command for its call (`mute` with the
  value, `skip-reply`, `cancel-input`, `hang-up`, `open-conversations`), and runs it when it runs again: it shows what was
  done and does what only it can (the room told of the hang-up, its lanes disposed of; a stop of a stopped call still
  answers). The stack of the other conversations is the page's alone. The audio route is not one of them: the system's
  route is the native side's to switch. A headset's play/pause and the system's call's mute go through the same native
  mute, and the system's call ending from outside the app hangs up natively too.
- **Android's card** (`CallCard.kt`, `CallCardViews.kt`, `res/layout/call_card*.xml` in the plugin): the call service's
  notification is a `DecoratedCustomViewStyle` (the system draws the header, with no time) whose RemoteViews draw the
  design's Lock Screen card in dp: expanded (the tile, the title, model · machine, the state with its dot and, while
  working, a `Chronometer` since `workingSince`; the audio switch while headphones are connected; mute, skip, the stack
  of the other conversations and hang up; mute is the pill with its label only when the label, measured with the pill's
  font, fits whole in the row, and otherwise the round glyph button: a button never ends in an ellipsis), collapsed (the
  face, "{title} · {state}" where only the title is cut, mute, hang up) and a public version
  for a Lock Screen that hides sensitive content ("Sidevoice", "In call"). The tile and the stack of faces are bitmaps
  drawn by the plugin (`CallCardArt`: the tone's glow, the creature enlarged by its `k` so an accessory stands out, grey
  while offline, the red mic badge), from the stills folder; DM Sans is bundled (`res/font`). The words are the page's;
  the plugin's `res/values*` (the eleven languages the app ships) hold only what shows before the page's words come, the
  public version and the channel. The buttons are PendingIntents to the service, so they work on the Lock Screen without
  unlocking: hang up ends the service (`hang-up`), mute (with the value the button shows) and skip are reported as
  actions, the stack opens the app's activity with an extra the plugin turns into `open-conversations`, and the audio
  switch (Android 12 and later, the app's own call) moves the call between the headphones and the loudspeaker with
  `AudioManager.setCommunicationDevice`. The card is drawn again on every update, when a headset comes or goes, and when
  the appearance changes, at most once per 250 ms (what asks inside it is drawn at its end); a still is decoded again
  when its file is written anew under the same name. The own call is kept off the earpiece: a headset, else the
  loudspeaker, also when headphones are removed. The card's channel is `call-card` at DEFAULT importance with no sound,
  vibration or badge (the old LOW `call` channel is deleted). `CallCardRenderTest` draws every state to PNG (light and
  dark, mic on and off, long texts)
  through the platform's own template in Robolectric; `cargo xtask mobile test android` copies them to
  `dist/android-call-card`, and the mobile workflow uploads them.

### The state's icons and colours on both cards

The app's own (sidevoice-web), one mapping per platform: `Tone` and `AppIcon` (Tokens.swift, Pieces.swift, Icons.xcassets) on
iOS, `Phase.icon` and res/values*/call_card_colors.xml on Android. The person's turn is the app's pill (`TurnPill`: five lines
standing while they speak, lying as text while it is transcribed); the other states are `StateGlyph`'s drawings, and resting its
plain dot; the buttons are the app's drawings too. A state's icon has the state's colour; the light round the creature (the tile's
glow, the minimal island's ring) is the stage's, which differs in the person's turn: green, under a
violet pill. Two colours are darkened on a light card, where the app's would not reach 3:1: can't receive and resting.

**How each state is said** (D-LA-STATE-ICONS; `Phase.named` on each platform). Resting, working, speaking, can't receive and
offline: the icon and its word, where the word fits whole, otherwise the icon alone, named by the word; working's time beside it,
but not on Always-On, where iOS writes it out in words. The person's turn and
their words just sent: the icon alone, in the app's pill, in the middle of the card: the lines and the × that cancels while they
speak and while it is transcribed, then the sent tick (the page has no word for it, so a screen reader reads nothing there). The
pill is the same size and in the same place in the three, and the card keeps one height in every state. The × answers to 44 pt
(48 dp on Android), more than the pill shows. The compact and minimal island: the icon alone, always, named by the word, and by
`card.youAreMuted` while the mic is off (copied from sidevoice-web's catalogue: the page does not send it). In the expanded island the
pill is under the camera row, and speaking's word is beside the camera.

On iOS the pill is one view in its three states, and an update turns one drawing into the next (`TurnLines`: the lines lie down,
stand up again, or two of them become the tick) in about half a second; still under Reduce Motion and on Always-On. Android has no
such transition: a `DecoratedCustomViewStyle` notification puts the app's view into the system's template and forbids its reuse
(`FLAG_REAPPLY_DISALLOWED`), so every update is a new view, with nothing to animate from.

The render tests check that no word is cut in the app's languages and that the pill is in the middle (`RenderTests`,
`CallCardRenderTest`).

## The call's Live Activity (iOS)

The iOS face of the call surface: the Lock Screen card and the Dynamic Island (compact, minimal and expanded, variant B),
drawn as research/live-activity-design-2026-11-02 measures them (HANDOVER.md §4–§6, spec/GEOMETRY.md). It exists only
while the app's own call does: the app starts it when its call starts (the app is in front then), updates it with every
change of the call surface, and ends it at once (`.immediate`) when the call ends; one an earlier run left is ended when
the app starts. Nothing runs before iOS 16.1 or while the person has turned Live Activities off for the app;
its buttons need iOS 17 (before that it only shows the call).

- **Where the code is.** ActivityKit has no Objective-C API, so the activity is Swift, in one local package,
  `mobile/tauri/apple/CallActivity`: `CallActivity` (the attributes and state, the views and DM Sans, OFL), linked by the
  app and by the widget extension, and `CallActivityApp` (start, update, end; the app only). The
  Rust side (`mobile/tauri/plugin/src/platform/call_surface/ios.rs`) reaches it by name, `SidevoiceCallActivity`
  (`start:`, `show:`, `end`, each with the call's details as JSON), from the call's service functions
  (`start_call_service`, `update_call_service`, `stop_call_service`).
- **The Xcode project** gets it through the Tauri CLI's own input for it, a custom XcodeGen template
  (`mobile/tauri/ios-project.yml`, `bundle > iOS > template`): the CLI's template plus the package, the app's file
  (`mobile/tauri/apple/App`), the buttons' App Intents (`mobile/tauri/apple/Intents`, compiled into the app and into the
  extension), the App Group `group.ai.sidevoice.mobile` on the app and the extension (the extension signed with it by a
  post-build script of the app when the build signs nothing, as the CLI archives a signed build), and the widget
  extension `SidevoiceActivity` (`ai.sidevoice.mobile.activity`, `mobile/tauri/apple/Widget`),
  embedded in the app, at the app's version. When the CLI's version moves, its template is taken again and these
  additions kept. `Info.ios.plist` declares `NSSupportsLiveActivities` and the app's URL scheme, `sidevoice`
  (`sidevoice://conversations`, the stack of the other conversations; `sidevoice://call`, the rest of the activity).
- **The activity's life.** The system can end the activity (or the person can swipe it away) during a call. The app
  follows its state (`ActivityLifecycle`, `activityStateUpdates`), drops it when it is over and requests a new one with the
  next state (at once if the app is in front, else when it next is); at launch and whenever it comes to the front it ends
  the app's activities that are not the call's (what a crash left). A button that finds no call logs one warning.
- **Updates.** Every change goes out at once. **The words** (the expanded island only: never on the Lock Screen, in the
  compact or minimal) are chunked by the app, where the updates are made (`TextChunker`, `TextPager` in the package; the
  port of research/live-activity-design-2026-11-02/src/text-chunks.js): the page's `page.text` (the whole reply, one page:
  sidevoice-web#485) is cut into chunks of three lines (your words: five, all of them, 2.5 s each), measured with DM Sans
  550 at 15 pt at 314 pt (the 17 Pro's 322-pt column, 26 from the island's sides), each chunk but the last filling its
  lines: as many words as fit, ended after a sentence, else a clause break, when that still fills them; the rest, a
  sentence's tail included, starts the next chunk and goes on filling it; no karaoke, no ellipsis. One update per chunk,
  drawn with no transition (no cross-fade): a chunk stays at
  least 2.5 s and the next shows only once the voice (`page.lit`) has reached its first word, jumping to the chunk the voice
  is in, never ahead of it; the controller wakes itself when the next is due. If a device ever has to cut a chunk it logs its length, never its words (category `text`).
  Your words outlast the page's 3 s: while the call is idle, working or can't receive, the app
  keeps them, by conversation, until their last chunk has had its time; listening, speaking, offline or another conversation
  takes over at once. While your words show they are all the expanded island shows (D-LA-SAID-PRECEDENCE; the page sends no state
  line then, sidevoice-web#485). The sent tick on the Lock Screen card, the compact and the minimal island lasts the page's 3 s,
  as on Android; then they say what the call is doing, though the expanded island may still have words to show
  (`CallState.expanded`).
  Each update moves the activity's

  `staleDate` three minutes ahead, and the activity is updated every minute while the call lasts even when nothing
  changed, so only an activity the app stopped updating goes stale; a stale one draws the offline state with the page's
  offline word (D-LA-OFFLINE). The updates and the end reach ActivityKit one after the other, in order. A call that
  starts while the app is in the background (iOS lets an app request an activity only in front) gets its activity when
  the app next comes to the front, if the call still lasts. A system's call the system refuses goes on as the app's own,
  with its activity.
- **Its buttons** are App Intents (`LiveActivityIntent`, run in the app's process, not offered to Shortcuts), declared in
  the app's and the extension's own code (`mobile/tauri/apple/Intents/CallIntents.swift`, in both targets), as Apple's
  Live Activity intents are, so that each bundle's App Intents metadata lists them as its own. Not in the package: the
  device registers no metadata for intents of a statically linked package (`linkd`: `aggregateMetadataIsEmpty`, and every
  tap fails with "There is no metadata for SetMicOff"; TestFlight build 26), and `cargo xtask mobile check-ios` and the
  archive's check refuse an intent of the package or a package the metadata includes. The extension hands the package's
  views their buttons (`CallControls`); without them (the renders) the views draw the same faces. Mute (a
  button whose face is the card's mic, carrying no value), skip, cancel send and hang up ask the Rust side for the page's action through the class it
  defines, `SidevoiceCallSurfaceActions` (`act:`), which reports `CallEvent::Action`. The audio switch, shown only while
  headphones are connected (D-LA-ROUTE), is the system's: it overrides the output to the speaker, or back
  (`AVAudioSession`), and the activity follows the route as it changes; headphones without a microphone keep the switch
  while the call is on the speaker, until they go.
- **The words** are the page's (`words` in the call surface), so the activity has no catalogue of its own; the output's
  name in the audio switch's accessible name is the system's.
- **Diagnostics.** The app's log (the Rust side's `tracing` events, and the page's console warnings and errors, uncaught errors and unhandled rejections through shared/tauri/js/webview-log.js, as on the desktop) is a file, which `log show` does not read; the unified log has only the `warn` and `error` lines of our own targets (`ai.sidevoice`, category `app`), from the Rust side and from the Swift (`CallLog`: fixed sentences, at most one number, never a file, device or route name). A still the activity cannot draw is a placeholder, the Sidevoice mark (white, 56 % of its slot, on the slot's ground), never an empty slot, and the cause is logged once as an error (`the extension has no App Group container`, `a still is named by something that is not a file name`, `a named still is not in the App Group container`, `a named still does not decode as an image`, `no still is named in the call's state`). The app's own steps for a still (`a still arrived from the page`, `a still from the page was refused`, `a still was kept`, with sizes and a fixed reason, never the id) are `info` or `warn` lines of the target `stills`: the app's file has them all, the unified log the refusals.

  `mobile testflight` prints the entitlements the app and the extension were signed with, and refuses the archive
  when either lacks the App Group (`cargo xtask mobile testflight`, `ios::check_ipa`).
- **Evidence.** `cargo xtask mobile renders ios` runs the package's tests on an iPhone Pro Max simulator: every state's
  views drawn to PNG at 3× (`ImageRenderer`) into dist/live-activity/, one sheet per state laid out as the gallery's
  `pieces-<state>.png`, plus the mic off, Always-On, stale, the reply's and your words' chunks, missing stills, the audio on the speaker, no headphones,
  long texts and a Pro Max; it also fails a card or an expanded island taller than 160 pt. CI uploads them as
  `Sidevoice-ios-live-activity-renders`.

### The Live Activity on the Simulator

The renders draw the views; the Simulator shows what the system makes of them: its margins, the island's real shape and
height, the Lock Screen. `cargo xtask mobile live-activity ios` (macOS, Xcode, XcodeGen) builds a harness that is for tests
only (`mobile/tauri/apple/Harness`: an XcodeGen spec rendered into a scratch project; `mobile/tauri/ios-project.yml`
names none of it, so nothing of it is in the app that ships):

- **A host app** whose fixture mode is compiled in Debug only. Given the call's details in `LA_FIXTURE` (the JSON the Rust
  side hands `SidevoiceCallActivity`), it writes the creatures' stills where the app writes them (the App Group's
  `call-stills/`, under the Rust side's file names), then calls the app's own bridge, `CallActivityBridge.start`: the
  controller, the text pager and ActivityKit are the app's.
- **The widget extension**, built from the shipping extension's own sources (`apple/Widget`, `apple/Intents`).
- **XCUITest** (`UITests/`): the fixtures (`Fixtures.swift`: every state, mic off, English for the states with words, long texts in both languages,
  stills missing, 6 and 9 conversations, the gallery's texts) and, per fixture, the Lock Screen card (locked, then woken),
  the compact island (the app in the background) and the expanded island (a long press on it, with the frames in pt of
  what SpringBoard shows at the top of the screen, as JSON: the island's and its elements'). Not the minimal island: a
  second activity of the same app does not make the island show two minimal views.
- **The call's stand-in** (`App/CallStandIn.swift`, Debug only): the host app is `SidevoiceCallSurfaceActions`, the class the
  Rust side registers, so a button's tap runs its intent in the app (`apple/Intents`) and reaches the stand-in the way it
  reaches the call on a phone. It answers as the call would: a mute sets `muted` (`toggle-mute`: the other of what the card
  showed) and shows the details again, a hang-up ends the activity, another action shows the details the test gave for it
  (`LA_ANSWERS`). What it was asked is on the app's screen (`harness.actions`) and in the log (`LA harness stand-in: …`).
- **The buttons** (`UITests/LiveActivityButtons.swift`, light only): mute both ways, skip and hang up on the Lock Screen card;
  mute both ways, hang up, skip and the × in the expanded island. Each asserts that the stand-in was asked, and what the
  activity shows: the new mic state within 10 s of the tap (the app's update, as the system draws it) and still 3 s after it is shown, the old one gone; no card within 10 s of a hang-up (its end drawn as late), and the next state after a
  skip or a cancel, within 5 s. The host app plays silence on a loop to stay running in the background, as the app does
  in a call (its audio session active): suspended, it got some intents only once launched again. Not the audio switch: it is drawn only while headphones are connected, and the Simulator has none. A failed
  tap leaves a shot and SpringBoard's tree (`buttons-failed-*`). The island's × is tapped once more when nothing follows (its intent now and then never arrives), and the retry is logged (`LA buttons: retry`).

It runs on the newest iPhone Pro simulator, in light and then in dark (every state; the variants in light only), into `dist/live-activity-sim/`
(`<presentation>-<state>[-<variant>]-<light|dark>.png`, and `INDEX.md`, which names the design gallery's PNG each shot is
to match). `LA_ONLY` (fixture names, comma-separated) shoots only those. CI: `.github/workflows/live-activity-sim.yml`, on
the pull requests that touch the activity's Swift, the Rust that makes its surface or the harness, and by hand with `ref`
(another branch or `refs/pull/N/head`, whose Live Activity it shoots with the harness of the commit it runs on); the
artifact is `live-activity-sim`.

## Building

Always one package, never the workspace: it holds the desktop app too (and the mobile crates are empty on a computer: `#![cfg(mobile)]` at their roots, so a plain `cargo` command there skips them; `cargo xtask mobile lint android|ios` runs Clippy over them for their target). The Tauri CLI is told which app is the one
(`TAURI_APP_PATH`): Gradle calls it back from the package root, where it would find `desktop/tauri/` as well.

```
# Android: the SDK (platform 37), an NDK (r28 or later: 16 KB pages), JDK 21 and the Rust targets; from mobile/tauri/
TAURI_APP_PATH=$PWD npx tauri android build --apk --target aarch64 --ci

# iOS: macOS with Xcode and XcodeGen
TAURI_APP_PATH=$PWD npx tauri ios build --target aarch64-sim --no-sign --ci
```

A build by hand needs the engine's native libraries first (`cargo xtask mobile-libs` in the engine), and `SHERPA_ONNX_LIB_DIR` (on iOS also `ONNXRUNTIME_FRAMEWORK_DIR`) pointing at the target's (above,
"The bridge"); `cargo xtask mobile build android|ios` does both (it needs no cargo-ndk).

An Android build without a signing key is an unsigned APK; a debug build (`--debug`) is signed with the debug key and
installs as it is.

## CI

`.github/workflows/mobile.yml` runs on every pull request (and on a push to `main`), on its own, so the desktop app's
`build.yml` neither waits for it nor is held up by it. No job signs anything or sees a secret.

- **Android** (Ubuntu): `cargo xtask mobile generated android`, then `cargo xtask mobile build android`, the unsigned
  universal release APK (arm64-v8a and armeabi-v7a), as the artifact `Sidevoice-android-unsigned-apk`. The build ends with the 16 KB check Google
  Play makes (`cargo xtask mobile check-16kb [APK]`): the APK's uncompressed libraries start on 16 KB boundaries
  (`zipalign -c -P 16`) and every loadable segment of every library is aligned to 16 KB (the ELF program headers); it
  fails on any other and when there is no library. The job's log lists each library with its alignment.
- **iOS** (macOS, XcodeGen): `cargo xtask mobile generated ios`, then `cargo xtask mobile build ios`, the app for the
  simulator, unsigned, as the artifact `Sidevoice-ios-simulator-app`. When the committed project is not what the CLI
  wrote, the job uploads what it wrote (`mobile-gen-apple`) to commit as `mobile/tauri/gen/apple`.
- **Live Activity renders** (macOS): `cargo xtask mobile renders ios`, every state of the call's Live Activity as PNG, as
  the artifact `Sidevoice-ios-live-activity-renders` (above, "The call's Live Activity").
- **Live Activity on the Simulator** (macOS, `.github/workflows/live-activity-sim.yml`, its own workflow): `cargo xtask
  mobile live-activity ios`, the artifact `live-activity-sim` (above, "The Live Activity on the Simulator").
- The iOS build ends with `cargo xtask mobile check-ios` on the app it made: the privacy manifest is at the root of the
  bundle, the encryption and tracking declarations are there, and the manifest gives a reason for each required-reason API
  the executable calls (above).
- **`generated`** is the regeneration diff: it runs `generate` and fails on any difference in `mobile/tauri/gen/<project>`.
- Every external action is pinned by its full commit SHA, the version in a comment, so a moved tag cannot run new code
  beside the build; so are those of the composite action and of the signing workflow. (The desktop workflows still use
  tags.)
- The Rust and Gradle caches are written by a push to `main` only and their keys start with `mobile`. The Android
  jobs share their setup (`.github/actions/setup-android`: JDK, the SDK platform and NDK versions, pinned there, the
  toolchain, the caches).

## Signing

`.github/workflows/mobile-android-signed.yml` signs the Android app with the upload key. It is run
on every push to `main` and by hand (`workflow_dispatch`), and its job refuses any ref but `main`; no pull request runs it. It builds the same unsigned APK
as above, then `cargo xtask mobile sign android` aligns it for 16 KB pages (`zipalign -P 16`), signs it (`apksigner`),
verifies the signature and checks that every native library's loadable segments are 16 KB aligned, which Google Play
requires (`cargo xtask mobile check-16kb [APK]` is that check alone). The result is the artifact
`Sidevoice-android-signed-apk`, and the file `Sidevoice_nightly_android.apk` (with `Sidevoice_nightly_android.apk.sha256`) on the public `nightly` pre-release, which anyone can download: https://github.com/sidevoice/sidevoice-desktop/releases/download/nightly/Sidevoice_nightly_android.apk (RELEASING.md → "Nightly").

It reads three repository Actions secrets, which must exist:

| Secret | Holds |
|---|---|
| `ANDROID_UPLOAD_KEYSTORE_B64` | the upload key's PKCS#12 keystore, base64 encoded |
| `ANDROID_UPLOAD_KEYSTORE_PASSWORD` | its password |
| `ANDROID_UPLOAD_KEY_ALIAS` | the key's alias (`upload`) |

Only the signing step sees them. The keystore and the password go into files only the runner's user can read, removed
when the step ends, and the password never reaches a command line. On a laptop, `ANDROID_UPLOAD_KEYSTORE_PATH` names
the keystore file instead of `ANDROID_UPLOAD_KEYSTORE_B64`.

## TestFlight

`.github/workflows/mobile-testflight.yml` signs the iOS app and uploads it to TestFlight. It runs on every push to `main`
(no path filter, like the signed Android build) and by hand (Actions → mobile-testflight → Run workflow, on `main`), and on a
release's tag ("Release" below); never on a pull request, and every other mobile build stays unsigned with no secret. Uploads of one ref never overlap and a running one is
never cancelled (`cancel-in-progress: false`); GitHub keeps only one pending run per concurrency group, so pushes that land
during an upload collapse into the newest one. Its one step is `cargo xtask mobile testflight --build-number <run number>`
(`xtask/src/mobile/testflight.rs`):

1. The Tauri CLI archives the committed project and exports it for App Store Connect. Signing is **Xcode's automatic
   provisioning**: `xcodebuild -allowProvisioningUpdates` with the App Store Connect API key
   (`-authenticationKeyPath`, `-authenticationKeyID`, `-authenticationKeyIssuerID`), which gets the Apple Distribution
   certificate (managed by Apple, not imported into a keychain) and the App Store provisioning profile for
   `ai.sidevoice.mobile`, and registers that identifier in the account if it is not there. No certificate or profile is
   stored as a secret.
2. The archive is read before anything leaves the runner: it is the app `ai.sidevoice.mobile` at the build number, it is
   signed, and it passes the privacy and export-compliance check (above).
3. `xcrun altool --upload-app` uploads it. App Store Connect processes it (minutes), and TestFlight offers it to the
   internal testers.

- **Symbols.** The archive's dSYMs and the app's executable as it ships are kept as the run's artifact
  `Sidevoice-ios-<N>-symbols` for 90 days, and the upload carries the symbols for App Store Connect (`Symbols/`, checked
  in step 2), so TestFlight's crash reports are symbolicated. The Rust code's names are in them: the Rust library is
  linked as a static library, which the release profile's `strip` does not touch, and only the archive's last step
  strips the executable, after Xcode has written the dSYM. A crash report from the phone (`.ips`) gives offsets into
  the executable (`imageOffset`): `atos -o Sidevoice.app.dSYM/Contents/Resources/DWARF/Sidevoice -l 0x100000000 <0x100000000 + offset>`,
  or `llvm-symbolizer`. A build made before they were kept has its symbols rebuilt by mobile.yml, run by hand with
  `symbols-of-build: <N>` on a ref whose app is that build's commit (`cargo xtask mobile symbols`: the same archive,
  unsigned and not uploaded, so its code is laid out the same). **A rebuild is not proof**: Xcode is not pinned on the
  runner, so it may not produce the shipped binary, and symbols of another binary read as plausible, wrong names. The
  job prints `dwarfdump --uuid` of the rebuilt executable and dSYM: compare it with the `.ips` header's `slice_uuid`
  (dashes and case aside) before trusting anything. With the report at hand,
  `cargo xtask mobile symbols --build-number <N> --ips <file>` does it and fails on a mismatch. The rebuild needs a branch
  of the build's commit plus this change (`mobile symbols` and the `symbols-of-build` input). "Symbolicated" means
  function names and, since the release profile keeps line tables (`debug = "line-tables-only"`, for the crash reports'
  Sentry symbolication), file:line.

- **The build number** is the run number of the workflow, which only grows, as TestFlight requires of the builds of a
  version, and it is the app's `CFBundleVersion` whole. (The CLI's own `--build-number` appends it to the version,
  `0.1.0.7`: four numbers where Apple accepts three.) The version, `CFBundleShortVersionString`, is `tauri.conf.json`'s.
  Every push to main is a new run, so a new number. A re-run of a run whose upload App Store Connect accepted has the same
  number and fails: dispatch again (a new run, a new number) rather than re-running.
- **Credentials.** The repository secrets `APPLE_API_KEY` (the key's id), `APPLE_API_ISSUER`, `APPLE_API_KEY_P8` (the
  .p8's contents) and `APPLE_TEAM_ID`, the same the desktop notarization uses; the key needs the **Admin** role in App
  Store Connect (the Developer role cannot create the certificate or the profile). Only the step that signs has them;
  the .p8 is written to a file only the job's user can read, in a directory of its own, and removed when the command ends;
  the contents are taken out of the command's environment as they are read, so no process it starts (the Tauri CLI,
  `xcodebuild`, `altool`) gets them, only the file's path and the key's id and issuer. The checkout keeps no token.
- **Main, or a release's tag.** The job refuses any other ref (`if`), so does the command, and the job runs in the
  environment `testflight`, whose deployment rules are `main` and the tag rule of "Release" (Settings → Environments).
- **Before the first upload**, in App Store Connect and the repository, once:
  1. the key's role is Admin (a new key replaces `APPLE_API_KEY`, `APPLE_API_ISSUER` and `APPLE_API_KEY_P8`; the desktop
     notarization keeps working with an Admin key);
  2. any pending agreement is accepted (App Store Connect → Business → Agreements, by the account holder);
  3. the app exists in App Store Connect (Apps → New App): platform iOS, bundle identifier `ai.sidevoice.mobile`, a name
     and an SKU. Apple's API reference has no call that creates an app record (it can register a bundle identifier, not
     this), so it is by hand. The identifier must be registered before the
     form lists it: either by hand (Developer account → Identifiers → App IDs, explicit `ai.sidevoice.mobile`) or by a first
     dispatch, whose export registers it and whose upload then fails for lack of the record;
  4. the people who test are users of the team (Users and Access) and members of an internal testing group of the app
     (TestFlight → Internal Testing); an internal build needs no beta review;
  5. the environment `testflight` exists with the deployment-branch rule.

## Google Play internal testing

`.github/workflows/mobile-android-play.yml` is the Android counterpart of TestFlight: it builds the Android App Bundle (AAB,
which is what Play takes; the APK of "Signing" stays the nightly's download), signs it with the **same upload key**, and
uploads it to the **internal testing** track of `ai.sidevoice.mobile`. It runs on every push to `main` and on a release's tag
("Release" below), and by hand on either; no pull request runs it. It is **off until the Play account exists**: while the repository secret
`GOOGLE_PLAY_SERVICE_ACCOUNT_JSON` is absent or empty, the `gate` job says so in a notice, the build and upload jobs are
skipped, and the run is green. Adding the secret is the whole switch.

- `cargo xtask mobile bundle android --version-code N` builds the unsigned bundle (`tauri android build --aab`, both ABIs,
  with `bundle.android.versionCode` set through `--config`), and `cargo xtask mobile sign android-bundle` signs it with
  `jarsigner` and verifies it (`xtask/src/mobile/sign.rs`), into `dist/Sidevoice-android.aab`. No zipalign: Play makes the
  APKs from the bundle, and the native libraries are 16 KB aligned by the NDK (r28 or later, `setup-android`).
- **The build number** is `versionCode` = 10000 + the run number of this workflow, which only grows (Play refuses a `versionCode`
  it has seen), the Android twin of the iOS build number. The offset leaves room below it: if the run number ever
  restarts (the workflow file or the repository re-created), raise the offset past the last code Play has seen. A re-run of
  a run whose upload was accepted fails: dispatch again. The bundle is not run through `check-16kb` (that reads an APK);
  the signed APK build checks the same libraries.
- **Secrets.** The keystore's three (`ANDROID_UPLOAD_KEYSTORE_B64`, `ANDROID_UPLOAD_KEYSTORE_PASSWORD`,
  `ANDROID_UPLOAD_KEY_ALIAS`, "Signing" above) are read by the signing step alone; the service account's
  `GOOGLE_PLAY_SERVICE_ACCOUNT_JSON` (the key file's contents, as is) by the `gate` and `upload` jobs alone, which run in the environment `google-play` and no build.
  The upload is `r0adkll/upload-google-play`, pinned by SHA.
- **Release status.** The upload asks for `completed` (the testers get the build at once). While the app has never had
  a release published by hand, Play treats it as a draft app and refuses anything but `draft`
  ("Only releases with status draft may be created on draft app"): set the repository **variable**
  `GOOGLE_PLAY_RELEASE_STATUS` to `draft` until then (the release waits in the Console for a person to roll it out), and
  delete it afterwards. Whether Play accepts `completed` on an internal track of a draft app is not documented by Google
  (the sources below are third-party reports): the first dispatch tells.
- Not verified yet: no run has been made (there is no account). The first dispatch after the secret is added is the test.

**The operator's one-time steps**

1. Create the developer account (below). An **organization** account needs the organization's verification to finish
   before anything else works.
2. Play Console → Create app: name, default language, App, Free; accept the declarations. Its package name is
   **`ai.sidevoice.mobile`**, and it is fixed by the first upload (it cannot be changed).
3. Upload the **first AAB by hand**, and it must be one **from a CI run** (never one built or numbered by hand: its
   `versionCode` has to be below every later one). Dispatch the workflow (Actions → mobile-android-play → Run workflow,
   on `main`): by hand it builds and signs the bundle even while the upload is off, and keeps it as the artifact
   `Sidevoice-android-signed-aab`. Then Testing → Internal testing → Create new release → upload that AAB, accept **Play App
   Signing** (Google keeps the app signing key; the upload key is the one in the secrets above; if Play asks to enrol,
   choose "use Play App Signing"), name it, save and roll out. Play's API cannot create an app's first release, and
   uploads before one exists fail with a permissions-style error.
4. Internal testing → Testers: create an email list (up to 100 testers) and tick it; share the opt-in link with them.
   Internal testing needs no review and is available in minutes.
5. Google Cloud: create (or pick) a project, enable the **Google Play Android Developer API**, create a **service
   account** (no roles needed in Cloud), and create a JSON key for it.
6. Play Console → Users and permissions → Invite new users: the service account's email, with the app's permissions
   **Release to testing tracks** (and "View app information"). (Since 2024 Google no longer asks for the "API access" page:
   the account is invited like a person. It can take some minutes to apply.)
7. GitHub → Settings → Environments → New environment `google-play`, with Deployment branches and tags set to **Selected
   branches and tags: the branch `main` and the tag `mobile-v*`**, and add the secret `GOOGLE_PLAY_SERVICE_ACCOUNT_JSON` **to that environment** (not to the repository,
   where any branch carrying a workflow could read it), with the JSON key file's whole contents; delete the key file from the laptop. If step 3 left the app as a draft, add the variable
   `GOOGLE_PLAY_RELEASE_STATUS` = `draft` (above).
8. Dispatch the workflow (Actions → mobile-android-play → Run workflow, on `main`) and check that the build shows in the
   internal track.

**The account.** Pay the one-time registration fee (USD 25). For a company, choose **organization**, which needs:
a valid **D-U-N-S number** for the legal entity (free from Dun & Bradstreet, and Google warns it can take up to 30
days: ask for it first), the organization's website, a verified developer email and a verified phone number (the
organization's, a number Google can reach; the website is verified before the phone), and the identity documents
Play asks for. A personal account created after 13 November 2023 must also run a closed test with 12 opted-in testers for 14 days before it may apply for
production access (Google's documented rule); organization accounts are not named by that rule (Google's page is about personal accounts only), which is a reason to register as one. Internal testing,
which is all this workflow uses, has no such rule.

Sources: [Required information to create a Play Console developer account](https://support.google.com/googleplay/android-developer/answer/13628312),
[Verify your developer identity information](https://support.google.com/googleplay/android-developer/answer/10841920),
[Google's note on D-U-N-S verification (2023)](https://android-developers.googleblog.com/2023/07/boosting-trust-and-transparency-in-google-play.html),
[Codemagic: common Google Play errors](https://docs.codemagic.io/troubleshooting/common-google-play-errors/) (first version by hand, the draft-app error),
[graywolf#620](https://github.com/chrissnell/graywolf/pull/620) (draft releases on a draft app),
[App testing requirements for new personal developer accounts](https://support.google.com/googleplay/android-developer/answer/14151465) (the 12 testers, 14 days).
Re-read Google's pages when the account is created: they change.

## The audio session log (iOS)

**The log.** The app's file (target `audio`, `info`) has one line per moment, each with the
session as the system has it then (system constants and numbers only, never a port's name) (category, mode, options, the route's output and
input ports, `outputVolume`, `isOtherAudioPlaying`, `secondaryAudioShouldBeSilencedHint`, the sample rate, the IO buffer
and their preferred values, the output latency and channels): at the app's start, as a voice call's
audio opens and as the last one's stops (a try in Settings too); and at every route change (with
its reason and the route before), interruption (with its type, `shouldResume` and reason), loss and reset of the media
services, and move of the output volume (the volume keys), and every switch of the session's mode (`the audio session's mode was switched`, with `from`, `to` and `reason`). sidevoice-voice exposes no gain of its playback to log.
The unified log has only the refusals (`warn`); read the app's file for the rest.

**The page's own sounds.** The thinking sound's try in Settings (`playThinkingSound`) and the recording's playback are
the web view's (Web Audio, an `<audio>` element), not the voice's: WebKit plays them through its own audio session, in its
processes, and it is not documented to follow the app's. The `audio` log tells: if the app's session changes when one of
them plays (a route change with reason `categoryChange`, another category), WebKit drives the app's session. The voice's
try in Settings is a voice call (the app's session, the lines above). In a call the thinking sound is the app's own, decided
and played by it (`cue`), on the app's session.

## Audio interruptions (D-AUDIO-FOCUS)

A phone call, an alarm or another app taking the audio **pauses the conversation while it lasts and resumes it when it
ends**; it never hangs up on its own (`mobile/tauri/src/call.rs`). Only while the room's call is held (a try in Settings is not
paused).

- **Where it comes from.** iOS: `AVAudioSessionInterruptionNotification` (`platform/interruption`), `began` and `ended`
  with `shouldResume`. Android: the call's service reports its audio focus (`Focus`): `lost` and `lost-transient` begin an
  interruption that ends with `gained`; `lost` (for good: another app plays) and `refused` (the system refused the request
  outright) pause with no end to wait for; `duck` (another app quietly over the call) is none. A request made while a phone call is on is delayed by the system:
  `lost-transient` now, `gained` when the call ends. The call pauses at the first interruption and resumes at the last end,
  whichever source.
- **Pause** is the page's own mute (the `interrupt` command of `mobile/tauri/js/mobile-bridge.js`, so the page shows the call
  muted) and the agent's playback held (`AppHost::pause_playback`: the chunks not yet handed to the speaker are kept, in
  order, and played on resuming). **Known limit:** what the speaker already has queued is the device's and keeps playing
  (iOS stops it with the session; on Android the system silences the media while a call is on); a lossless pause of that
  needs a pause in `sidevoice-voice`'s `AudioIo` (sidevoice-voice#94).
- **Resume** gives the mute back as it was, but only while it is still the system's: the page watches its mute, and a
  person who muted themselves before stays muted, one who unmuted (and perhaps muted again) has taken it over and is not
  touched. The commands carry the call they are for (`since`), so they never reach a later call of the same page; a call
  that ends while interrupted gives the mute back for the next one.
- **No end by itself**: `shouldResume` false (another app goes on playing), the audio session that could not be activated
  again, or a focus lost for good or refused (Android). The microphone stays muted and the playback held until the person
  unmutes: the session is asked for again first (refused again: the wait goes on), and on Android the service requests the audio
  focus again (`request_call_focus`), the playback is released only when it is granted; a delayed grant is a pause that ends
  with the gain, a refusal pauses again and the person must mute and unmute once more. The state machine is `mobile/tauri/src/hold.rs`.
- On iOS the audio session is activated again first (if a voice call has audio open), under the same lock as the session's
  activation and deactivation by the calls, so it is never active after the last call's audio has stopped.

## The screen stays on (downloads, the call)

The system suspends the app soon after the screen turns off, and a model download (the engine, inside the app's process) stops with it.
While any install job runs, the screen is kept on: the host tells the app when the first download starts and the last one ends
(`DownloadActivity`, one of `Hooks`), `mobile/tauri/src/screen.rs` passes that to the plugin's `keep_screen_on`, which sets iOS
`UIApplication.isIdleTimerDisabled` (on the main thread) or Android's `FLAG_KEEP_SCREEN_ON` on the activity's window
(`MobilePlugin.keepScreenOn`). The engine resumes a partial file with an HTTP range request, so a download that the system
interrupts anyway (the person left the app) goes on where it stopped. The call asks the same way through the page's `host.presence.screenAwake` (the app's own command `keep_screen_on`); `Screen` keeps both reasons, so a call ending does not turn the screen off under a download, nor the reverse. The reasons record what is wanted and `sync` brings the system to it, from a blocking thread (the plugin waits on Kotlin, which answers on the main thread): the last change wins, a system call that failed is tried again by the next, and a page that loads anew lets go of the call's reason. Native background downloads are not here
(sidevoice-desktop#361, option 2).

## Release

There is one app, `ai.sidevoice.mobile`, and two kinds of build of it (D-MOBILE-CHANNELS):

| | Nightly | Release |
|---|---|---|
| Built from | every push to `main` | a tag `mobile-vX.Y.Z` |
| Channel (`host.build`) | `nightly` | `release` |
| Developer options | yes | off: the app's own are not compiled in and its `developer_options` command refuses; the page's section ships in the web interface and does not show |
| Web interface | what `web.pin.json` pins | the same, refused unless it is a stable `vX.Y.Z` |
| Goes to | TestFlight; Play's internal track | the same, and it is the only kind a person sends to review |

Both come from the same workflows (`mobile-testflight.yml`, `mobile-android-play.yml`): the ref decides the kind.
**Nothing in CI creates a store version, submits a build for review or releases one.** Apple reviews the uploaded binary
itself, so the build tested in TestFlight is the one that ships.

`cargo xtask mobile` refuses to build the `release` channel (`xtask/src/mobile/release.rs`) unless the ref is a tag
`mobile-vX.Y.Z`, the version is the one in `mobile/tauri/tauri.conf.json`, the commit is on `main`, and `web.pin.json` pins a
stable release. It refuses to upload anything but a nightly from `main` or a release from such a tag. After every mobile build,
a pull request's too, it reads the executable back: it must say its own channel (`sidevoice-build-channel=…;`), and it must
have the code that reads and keeps the app's own developer options in a nightly and not in a release.

### Versions and build numbers

- **The version** (`CFBundleShortVersionString`, Android's `versionName`) is `mobile/tauri/tauri.conf.json`'s, and on `main` it is
  the version of the **next** release: the nightlies carry it too.
- **The build number** (`CFBundleVersion`) is the run number of `mobile-testflight.yml`. Nightlies and releases are runs of
  that one workflow, so no two uploads share a number. Never rename or recreate the file: its count would restart.
  Android's `versionCode` is 10000 + the run number of `mobile-android-play.yml`, in the same way.
- **Apple's rules.** Within one version, build numbers are unique and must go up
  ([TN2420](https://developer.apple.com/library/archive/technotes/tn2420/_index.html), archived but the only place Apple writes it
  down). A new version must be higher than the last approved one, and an approved version is closed: App Store Connect
  then refuses every upload that carries it, a nightly's too, whatever its build number ("Invalid Pre-Release Train", ITMS-90186;
  "must contain a higher version", ITMS-90062; from
  [developers' reports](https://developer.apple.com/forums/thread/39028), not from a page of Apple's documentation).
  **So `main` must move to the next version before Apple approves the release** (step 3), or the nightlies stop uploading.
- If a nightly started after the release's run and was uploaded before it, Apple may refuse the release's lower number. Run
  the workflow again on the tag: the new run has a higher one.

### The steps

Once, before the first release: the owner's settings (below).

1. **Prepare `main`.** The version in `tauri.conf.json` is the one to release and `web.pin.json` pins a stable release. The
   nightly of that commit works on a phone.
2. **Tag that commit and push the tag**:
   `git fetch origin && git tag -a mobile-v0.1.0 -m "Sidevoice mobile 0.1.0" <commit of main> && git push origin mobile-v0.1.0`.
   `mobile-testflight` starts on the tag, and its run number is the build's. **Check that run**: GitHub sometimes has no macOS
   machine to give, and the run ends with a job that never started. Only `main` is retried by itself. If no job started, if there is
   no run (GitHub starts none for a tag its own token creates), or if the upload has to be repeated, run it by hand on the tag:
   `gh workflow run mobile-testflight.yml --ref mobile-v0.1.0`. A re-run has the same number and is refused if Apple already
   has it.

   If the tag itself was wrong (another commit, another version) **and nothing was uploaded**, a repository admin may delete it
   (`git push origin --delete mobile-v0.1.0`, `git tag -d mobile-v0.1.0`) and create it again. Once a build was uploaded from
   it, the tag stays, and a change is the next version.
3. **Move `main` to the next version**, in a pull request: `mobile/tauri/tauri.conf.json`, `mobile/tauri/Cargo.toml` (and
   `Cargo.lock`), then `cargo xtask mobile generate ios` on a Mac, which writes it in `mobile/tauri/gen/apple`. Without a Mac, the
   pull request's iOS job fails and uploads what to commit there (the artifact `mobile-gen-apple`).
4. **Test the release in TestFlight**: the build with the run's number. **Delete the app first** if a nightly was on the phone: some
   choices made in a nightly's Developer options (animated thumbnails, turn tuning) are kept on the device and would still apply.
   In Settings → Advanced, tapping Build ten times does nothing.
5. **In App Store Connect**: create the version `X.Y.Z` of the app if there is none, and under Build choose **the build with the
   run's number**. The list shows the version's nightlies too, and they look the same there: check the number. Choose "Manually release
   this version" to decide the day, then submit it for review.
6. If review asks for a change of the app, fix it on `main` and release the next version: the tag of an uploaded build never moves. The version
   that was not approved can be renumbered in App Store Connect.

A release's crash symbols are kept as a nightly's are (above). To rebuild them, run `mobile.yml` on the tag with
`symbols-of-build`.

**Android** has the same shape: the same tag makes the Play workflow build the release bundle and upload it to the internal
track, once its secret exists (above). From there a person promotes it in the Play Console (or adds that `versionCode` to a
production release from the library). Not built from a tag: a signed APK to download, which nobody has decided to offer.

### The owner's settings

In this order:

1. Settings → Rules → Rulesets → New tag ruleset: name `mobile release tags`, enforcement Active, bypass list the repository
   admins, target tags `mobile-v*`, rules **Restrict creations**, **Restrict updates** and **Restrict deletions**.
2. Settings → Environments → `testflight` → Environment secrets: add `APPLE_API_KEY`, `APPLE_API_ISSUER`, `APPLE_API_KEY_P8` and
   `APPLE_TEAM_ID`, which this workflow then reads from there. The desktop app's signing (`build.yml`) reads the repository's
   secrets of the same names, so those stay until it has its own place for them.
3. Settings → Environments → `testflight` → Deployment branches and tags → Add deployment branch or tag rule → Ref type
   **Tag**, name pattern `mobile-v*`. The rule for `main` stays. No required reviewer there: it would hold every nightly.
4. When Play is set up: the environment `google-play` gets the branch `main` and the tag `mobile-v*`.

Until step 3, `mobile-testflight`'s run on a tag stops before its first step. `mobile-android-play`'s run on a tag does start: while the
Play secret is absent its `gate` job says so and the rest is skipped, as on `main`.
