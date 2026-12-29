<!-- Header: .github/assets/readme-header*.svg, from the Sidevoice brand's banner. Badges: shieldcn
     (https://shieldcn.dev), each a light/dark pair so the row follows the reader's GitHub theme. -->
<picture>
  <source media="(prefers-color-scheme: dark)" srcset=".github/assets/readme-header-on-dark.svg" />
  <img alt="Sidevoice — Give your AI agent a voice. Keep the conversation." src=".github/assets/readme-header.svg" width="750" />
</picture>

<p>
  <a href="https://github.com/sidevoice/sidevoice-desktop/actions/workflows/build.yml"><picture><source media="(prefers-color-scheme: dark)" srcset="https://shieldcn.dev/github/ci/sidevoice/sidevoice-desktop.svg?variant=secondary&size=sm&workflow=build.yml&branch=main&mode=dark" /><img alt="CI status" src="https://shieldcn.dev/github/ci/sidevoice/sidevoice-desktop.svg?variant=secondary&size=sm&workflow=build.yml&branch=main&mode=light" /></picture></a>
  <a href="LICENSE"><picture><source media="(prefers-color-scheme: dark)" srcset="https://shieldcn.dev/github/license/sidevoice/sidevoice-desktop.svg?variant=secondary&size=sm&mode=dark" /><img alt="licence" src="https://shieldcn.dev/github/license/sidevoice/sidevoice-desktop.svg?variant=secondary&size=sm&mode=light" /></picture></a>
  <picture><source media="(prefers-color-scheme: dark)" srcset="https://shieldcn.dev/badge/built_with-Tauri_2.svg?variant=secondary&size=sm&logo=tauri&mode=dark" /><img alt="built with Tauri 2" src="https://shieldcn.dev/badge/built_with-Tauri_2.svg?variant=secondary&size=sm&logo=tauri&mode=light" /></picture>
  <picture><source media="(prefers-color-scheme: dark)" srcset="https://shieldcn.dev/badge/status-beta.svg?variant=secondary&size=sm&mode=dark" /><img alt="status: beta" src="https://shieldcn.dev/badge/status-beta.svg?variant=secondary&size=sm&mode=light" /></picture>
</p>

# sidevoice-desktop

[Sidevoice](https://sidevoice.ai) is a free, open source app for talking with the AI agents you already use, such as
Claude Code or Codex. [Download it](https://sidevoice.ai/#install).

Reading your AI agent's plans, diffs and summaries all day is tiring. **Sidevoice** turns the conversation you
already have with your agent into a voice call. The agent keeps its context and keeps writing as usual; it also
speaks its replies, and you answer by voice and can interrupt it — from the sofa, not only at your desk.

**sidevoice-desktop** is the app you call from, for macOS on Apple silicon, Windows x64 and Linux x64. A call lives in its own window with a
tray icon and a global mute shortcut. The call itself runs natively: your microphone, turns, transcription,
the agent's voice and its echo cancellation, on your computer.

## How it fits

| Piece | Role |
|---|---|
| [sidevoice-connector](https://github.com/sidevoice/sidevoice-connector) | Runs on the machine where your agents run: their voice tools, and the supervisor of that machine's core. The app installs it on its own computer. |
| [sidevoice-core](https://github.com/sidevoice/sidevoice-core) | The room: the conversations, presence and routing to the agents. Text and events only; the app talks to it. |
| [sidevoice-voice](https://github.com/sidevoice/sidevoice-voice) | The voice call: turns, transcription, speech, playback, barge-in, echo cancellation. Compiled into the app. |
| [sidevoice-engine](https://github.com/sidevoice/sidevoice-engine) | The models, local and remote, and their catalogue. Compiled into the app. |
| **sidevoice-desktop** (this repository) | The app you call from. |
| [sidevoice-web](https://github.com/sidevoice/sidevoice-web) | The call interface. The app bundles a recorded build of it and never loads a remote page. |

## Status

Beta. What works today:

- Pairing with your machine through a one-time code, and calls with its conversations.
- The tray (menu-bar) icon with the call state (idle, live, muted): mute, hang up, show the window, the room's Settings, quit.
  Closing the window keeps the call going.
- Global shortcuts, set in the room's Settings › Shortcuts: mute (⌃⌥M on macOS, Ctrl+Alt+Shift+M elsewhere), hold to talk and say one thing
  (none until you set one). On macOS a single key such as Fn works too, once you allow Input Monitoring; the app asks only when you choose one.
- The voice call runs in the app: the microphone and the speaker with the app's own echo cancellation (Sonora, pure
  Rust), transcription (Whisper, on Metal on Apple Silicon) and speech (Kokoro) downloaded the first time they are
  needed. Or use a provider with your own key (ElevenLabs or OpenAI for transcription, ElevenLabs for the voice). The
  key is kept in the macOS Keychain, Windows Credential Manager or the Linux Secret Service, which must be running and
  unlocked.

There is no phone app in a release yet, and no build for Intel Macs or for Windows or Linux on Arm.

The macOS app and `.dmg` of a release and of the nightly are signed with the Developer ID and notarized by Apple, so
they open like any other downloaded app.

## Get it

From [**Releases**](https://github.com/sidevoice/sidevoice-desktop/releases), or the
[`nightly`](https://github.com/sidevoice/sidevoice-desktop/releases/tag/nightly) pre-release, built from the latest
green `main`. Each carries the Apple-Silicon `.dmg`, the Windows installer, the Linux `.deb` and `.AppImage`, and
`SHA256SUMS`. A release updates itself to the next release, a nightly to the next nightly: to move from the nightly to
releases, install a release (RELEASING.md → "Updates").

**First open on macOS.** Drag Sidevoice to Applications and open it. Start it from Finder, Spotlight or
`open /Applications/Sidevoice.app` — not by running the binary inside the bundle, or macOS gives the microphone
permission to your terminal — and allow the microphone when asked.

**Set it up.** If your AI agents run on this computer, open the app. When it asks where you use your agents, choose
**This computer**, then **Prepare this computer**. You do not need to install Node.js or type any command. Connect the
agents you use, then ask your agent to join the voice call. Some agents need a restart or a new conversation first.

**Agents on another computer or a server.** There, with Node.js 18 or newer, install the
[connector](https://github.com/sidevoice/sidevoice-connector) with `npx sidevoice@latest install`, then run
`npx sidevoice@latest pair-device` (or ask a connected agent to pair a device). In the app, choose **Another machine**
and enter the one-time code.

## Develop

You need Node.js 22, a current Rust toolchain and Tauri's
[platform prerequisites](https://v2.tauri.app/start/prerequisites/) (on Linux: WebKitGTK 4.1, AppIndicator, librsvg,
OpenSSL and xdo development packages).

```sh
npm ci
npm run web                                # fetch the pinned interface for the media-controls regression
npm test                                   # the bridge script
cd desktop
cargo test -p sidevoice-desktop-core       # settings, bridge contract, media rules
cargo test -p sidevoice-shared           # the voice call's host and builds, the engine's side
cargo test -p sidevoice-shared-tauri          # the plugin: its inventory of who may call what
cargo clippy --workspace --all-targets -- -D warnings
npx tauri dev                              # needs a desktop: macOS, Windows, or Linux with WebKitGTK 4.1
```

```
Cargo.toml           the Rust workspace: shared/, desktop/, mobile/ and test-support/ (xtask/ is a workspace of its own)
shared/core/         what every app shares, with no shell: the voice call (host, models, settings) and the app's side of sidevoice-engine
shared/i18n/         the one loader of the apps' texts: a JSON table per language, English the fallback (serde_json only)
shared/headset/      what a headset's presses do: the choices, the change the page asks for, the status it reads (serde only)
shared/tauri/        the commands every app shares, as one Tauri plugin over shared/core (its ACL.md says who may call each); js/ holds the members and the transport of the page's script
desktop/core/        pure logic (settings, bridge contract, media rules), testable without Tauri
desktop/tauri/       the desktop app: the shell (src/: windows, tray, shortcut, commands, the voice call's commands and its keychain), packaging, capabilities, and js/, the desktop's part of the script injected into the call page (docs/BRIDGE.md)
desktop/local-host/  this computer's own core, reached from the app
mobile/tauri/        the mobile app (iOS and Android): src/, plugin/ (Kotlin), gen/ (the generated native projects)
ui/                  ui/voice/ holds the web interface, the pinned release (not committed)
brand/               the brand files the icons and installer art are generated from
docs/                the bridge, the engines and models, targets, macOS notes, the brand
```

The bundled interface is the [sidevoice-web](https://github.com/sidevoice/sidevoice-web) release `web.pin.json`
names, by tag and its tarball's SHA-256: `npm run web` (`scripts/build-web.mjs`, run by every Tauri build and dev
run) downloads that release's static site, checks its digest and attestation, and puts it in `ui/voice/`, and
`ui/voice/web-source.json` says which release it is ([`docs/TARGETS.md`](docs/TARGETS.md)). The app drives it only through an explicit bridge
([`docs/BRIDGE.md`](docs/BRIDGE.md)), never through its DOM.

## Contributing

Issues and pull requests are welcome. Read [`AGENTS.md`](AGENTS.md) first: it holds the rules for code, texts and
tests, for people and coding agents alike. Pull request titles follow
[Conventional Commits](https://www.conventionalcommits.org) (CI checks them) and become the squashed commit, from
which release notes are written ([`RELEASING.md`](RELEASING.md)).

## Licence

[Apache-2.0](LICENSE). The Sidevoice name and logo are trademarks: forks are welcome under their own name — see
[`TRADEMARKS.md`](TRADEMARKS.md).

## Third-party components

The app bundles third-party components under their own licences, among them eSpeak NG (GPL) inside the speech
workers of the bundled interface: see [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).
