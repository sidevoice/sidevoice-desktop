absent when the connector does not say); `state` one of `absent`, `installing` (while `install` runs, whatever the service passes through), `not-installed`, `stopped-by-person`, `starting`, `backoff`, `running`, `failed`, `service-failed`, `refused`, `incompatible` |# The desktop bridge

How the native app (tray, global shortcut, headset, the call controls card) talks to the Sidevoice web UI loaded in
its window.
It uses the seams the web UI already publishes for itself, and never reads or clicks the DOM.

## Pieces

| Where | What |
|---|---|
| `desktop/tauri/js/desktop-bridge.js`, `shared/tauri/js/members.js`, `shared/tauri/js/transport.js` | The page's script, injected by the app into every page of the room window, before the page's own scripts, bound to the app's own origin (the bundled interface). It is three parts, one per crate that owns them (below). |
| `desktop/core/src/bridge.rs` | The contract on the Rust side: `CallSnapshot`, `Command`, and how the tray renders a snapshot. Unit-tested. |
| `desktop/tauri/src/lib.rs` | Wiring: the `bridge_state` command, `send(Command)`; `capabilities/room.json`. The global shortcuts, behind `shortcuts` and `muteShortcut` (`shortcuts.rs`), and the one writer of the app's settings (below). |
| `shared/tauri/src/engine.rs`, `shared/core/src/app/engine.rs` | The engine's commands, behind `engine` (below): its catalogues, provider keys and models on disk. The plugin's are the transport (`shared/tauri/ACL.md` says who may call each); `shared/core`'s do the work. |
| `shared/tauri/src/voice.rs`, `desktop/tauri/src/voice.rs`, `shared/core/src/platform/credentials.rs`, `shared/core/src/app.rs`, `shared/core/src/app/voice.rs`, `shared/core/src/voice.rs`, `shared/core/src/voice/` | The voice call the app runs, behind `voice` (below): the commands in the plugin, what they do and the hooks the app gives the host (admission, events, keys: `shared/core`'s `AppHost`, `desktop/tauri/src/app_hooks.rs`), the call host, the models it picks from the catalogues and the settings the page sends in `shared/core` (unit-tested), and the keychain the engine reads provider keys from. |
| `shared/core/src/call_link.rs`, `shared/core/src/app/call_link.rs`, `shared/tauri/src/call_link.rs` | The call's link to the room, behind `callLink` (below): the core's call websocket, held by the app so it goes on while a phone freezes the page. |
| `shared/core/src/platform/net.rs`, `shared/core/src/app/machines.rs`, `shared/tauri/src/machines.rs` | What the page asks of a paired machine, behind `machines` (below), and the one way out of the app that carries a device's token: which address is trusted how, and the check of the machine's key. |
| `desktop/tauri/src/local_host.rs`, `desktop/local-host/` | This computer's own core, behind `localHost` (below; docs/LOCAL_HOST.md). |
| `desktop/tauri/src/tray.rs` | The menu-bar icon and its menu. |
| `desktop/tauri/js/call-controls-bridge.js` | Injected into the call controls card's window (below). |
| `desktop/tauri/src/call_controls.rs`, `desktop/core/src/call_controls.rs` | The card's window, and when it shows, where it sits and how it moves (unit-tested). |
| `desktop/tauri/src/updater.rs`, `desktop/core/src/updater.rs`, `desktop/core/src/build_info.rs` | The app's updates, behind `updater`, and what this build is, `build` (below). |
| `desktop/tauri/src/debug_options.rs`, `desktop/core/src/debug_options.rs` | The developer options, behind `debug` in a nightly or a dev build (below). |
| `desktop/tauri/src/platform/host.rs`, `desktop/core/src/computer_name.rs`, `desktop/core/src/i18n.rs` | This computer's name, `deviceName` (below; the Linux file's parsing unit-tested), the shortcut modifier's label, `shortcutModifier`, and the microphone's help, `microphone.help` (below; its words are the native catalogue's). |

## Parts

The page's script is three function expressions, each owned by the crate it belongs to, and the desktop composes them
(`desktop/core/src/bridge.rs`, `Parts`; `test/bridge-source.mjs` composes the same for the tests):

| Part | Crate | What it is |
|---|---|---|
| Transport, `(win) => transport` | `shared/tauri/js/transport.js`, as `sidevoice_shared_tauri::js::TRANSPORT` | How the page reaches the plugin's commands (`call`, `send`, under the plugin's name), receives a channel's messages (`channel`, in index order) and reaches the app's own commands (`own.call`, `own.send`). All the page's code knows of Tauri. |
| Members, `(win, transport) => members` | `shared/tauri/js/members.js`, as `sidevoice_shared_tauri::js::MEMBERS` | What every app shares, and nothing of any shell: `engine()`, `voice()`, `microphone(settingsPage)`, `pairings()` and `room(…)`, the call state the page reports (`snapshot`, `report`) and the commands it runs for the app (`toggle-mute`, `hang-up`, `skip-reply`, `keep-alive`, `cancel-input`). An app adds to the snapshot (`extend`), to the commands (`commands`) and to what it follows in the room (`attached`). The members are tested against a transport of the tests' own (`test/members.test.mjs`). |
| Desktop, the file itself | `desktop/tauri/js/desktop-bridge.js` | What only the desktop has: the local host, the updater, the global shortcuts, the developer options, the call controls card's settings and its projection of the call (its participants and devices, the commands that select a conversation or a device, the levels sent to it), the reset, and the assembly of `host`. |

`script_for_origin` gives the desktop's part its placeholders and wraps it as `(function (transportOf, membersOf) { … })(transport, members);`:
the desktop's part makes the transport for its window, hands it to the members, and keeps the app's own commands for itself.

## What the bridge reads and calls in the web UI

Both are globals the web UI (sidevoice-web → `apps/web`) already defines:

- `window.sidevoiceUI.store` — the room's view-model store (`apps/web/src/state/room-store.ts`,
  `installRoomBridge`). The bridge calls `getState()` and `subscribe()` and reads only `call.joined`, `call.busy`,
  `mic.enabled`, `mic.disabled`, `callCard` (the room's own projection for the card, relayed whole: the call's
  conversation and its title, the agent's state, `youTalking`, `canSkip`, `mood`, `turn`, `facts`, …), `participants`
  (the rows' public fields, when `callCard` has none) and `facts.audioDevices` (what the
  voice lists and what is chosen: `{inputs, outputs, input, output, outputSelectable}`, `state/room-session-state.d.ts`).
- `window.sidevoiceUI.micLevel` — the microphone's level, 0–100, from the room's capture, whether or not the room is
  painted (`apps/web/src/state/mic-level.ts`). The bridge subscribes to it.
- `window.sidevoiceUI.playbackLevel` — the voice's output level, `{level 0–1, threadId}`
  (`apps/web/src/state/playback-level.ts`), which the stage's lip-sync reads too. The bridge subscribes to it.
- `window.sidevoiceUI.openSettings(section)` — opens the room's Settings at a section: the card's gear asks for
  `floating-card`; the tray's Settings item asks for none (where they were left).
- `window.sidevoiceActions` — the room's actions (`apps/web/src/state/room-types.ts`, `SidevoiceActions`). The
  bridge calls only `toggleMic()`, `toggleCall()`, `skipReply()`, `selectParticipant(threadId)`,
  `setAudioDevices(choice)`, `cancelInput()` and `keepVoiceOn()`.

If the web UI renames either, the tray greys out ("sala sin cargar") and nothing else breaks.
Keeping these two names stable is the web UI's side of the contract.

## Page → app

### Crash reports (`host.crashReports`)

`{get(): Promise<"auto" | "never">, set(mode): Promise<void>, installId(): Promise<string | null>}`, on both apps (`members.js`, over the
shared plugin's one command `crash_reports {action: "get" | "set" | "install_id", mode?}`, whose answer is `{mode}`, or `{installId}`
for `install_id`). `installId()` is the id the app's own reports carry (the page shows it under "Ver qué se envía"), made on first
ask, and `null` under `never`, which forgets it. The setting is the app's and it holds to it before any page
has loaded; the page keeps no copy. `set` rejects when the app could not keep the choice. There is no `subscribe`: nothing
changes the setting but the page, which reads again each time Settings or the notice shows. The desktop app also copies the choice,
one way, to the core it installed on the computer (docs/CRASH_REPORTS.md → "Copied to the core the app installed"). What is sent,
and what is not: docs/CRASH_REPORTS.md.

### Pairings and reset (`host.pairings`, `host.reset`)

The bundled room page receives `host.pairings` on macOS, Windows and Linux. Its `read()` resolves
`{pairings: [...], pendingRevokes: [...]}` and `write({pairings, pendingRevokes})` resolves `undefined`
after a bounded, private, atomic write under the app's Application Support directory. Both arrays contain
remote pairing credentials; pending revocations remain native until the remote machine acknowledges them.
Local-host pairing is derived from the verified socket and is never stored there. Neither call accepts a
path. Browser pages keep their own browser storage. `host.reset` has `deleteAll()` and `resetReport()` on every
desktop host, and `uninstall()` only where the app can also remove itself (macOS, `platform::uninstall::available`, which
the app tells the bridge apart from the local host). Called directly where the bridge omits it, `data_uninstall`
refuses `{key: "reset.app-unremovable"}` before anything is deleted.

`deleteAll()` is the confirmed Settings › Advanced action. Native also displays an OS-owned confirmation
with Cancel as its default button on every invocation; cancelling rejects `{key: "reset.cancelled"}` before
any uninstall or deletion. `platform::confirmation::confirm` owns the native prompt: the existing NSAlert on
macOS, TaskDialogIndirect with an explicit Cancel default on Windows, and GTK with an explicit Cancel response on
Linux. The capability, the offer and the transaction are the same on all three hosts.
The shared confirmation interface cancels unless the native opened hook arrives within three seconds; a dialog
that appears later is immediately dismissed. Once opened, the person's decision has no timeout. The hooks are
Windows' `TDN_CREATED`, GTK's map event, and a macOS block scheduled in `NSModalPanelRunLoopMode`.
macOS activates the app before opening the alert, skips requests already cancelled before showing, and aborts
a modal session whose startup hook arrives late.
Linux cancels before constructing a widget if GTK is not initialized on the UI thread or no display is available.
The existing eleven-language reset/uninstall text is kept in the confirmation module, unchanged, with English fallback.
No general dialog or filesystem permission is granted to the webview. A room script calling the bridge directly cannot bypass that confirmation. It refuses a running call, service install or
model download with `{key: "reset.busy"}`, and checks the current room window and bundled origin again in
native code. It first requires a top-level integer `safe_uninstall` of at least `1` from the installed
connector's `--version --json` response. An older, silent, malformed or timed-out connector refuses with
`{key: "reset.unsupported-connector"}` before a new reset journal or uninstall is started. It runs the
**installed connector's top-level** `uninstall --json` from its verified
`install.json` command; `localHost.serviceUninstall()` is a different, narrower service-manager action.
The connector removes the service, its releases, its data and registrations it owns. Native then forgets
Sidevoice's provider keys and starts a helper from the app executable. The helper waits for the app to
exit and for its observed WebKit children to exit before removing its exact Application Support,
shared-model store's engine-owned `blobs`, `models` and `partial` children, WebKit, cache and log
paths, then its saved window state and its `defaults` domain (docs/APP_DATA.md). Other programs' siblings in the shared model
store remain. A WebKit child that
does not exit leaves a partial result and its storage in place. Paths are derived natively by Tauri's documented folder rule, checked again before each top-level removal, and traversed without following
symlink targets or crossing a mount/device boundary. Symlinks are unlinked as entries and cleanup continues;
hard links lose only the selected name, and ordinary shortcut files are removed as files. The shared model
store itself and redirected ancestors remain protected roots. All three engine-owned children are preflighted
before any is removed. A failed check is reported, with that directory left in place. Connector data and release roots must be the exact default
Sidevoice roots (`D` by `sidevoice-platform`'s one rule, `data_dir::standard`, inside the account home); unsafe environment overrides or install records refuse before the installed uninstaller runs.
If installation metadata is absent, a fresh service/process check and a check for residual connector data
must both pass before the service is called absent. That check is `platform::connector_service`: launchd and the process list on macOS, systemd's user manager and
the process list on Linux, Task Scheduler and the process list on Windows; any doubt (a manager that cannot be asked,
an unreadable answer or process list) refuses with `{key: "reset.service-failed"}`. A connector recorded on a host where the app cannot run its
CLI refuses with `{key: "reset.unsupported-connector"}`. A retained recovery executable named by `install.json`
is used on a partial-uninstall retry. Custom profiles and separately installed cores are excluded.
No page-supplied path is deleted.

Accepted beta limit: a hostile process running in the same user account can race these checks by
moving, replacing or mounting folders during deletion, or by replacing pairing-store ancestors
during a write. This operation does not provide atomic confinement against that process; it already
has direct access to the account's files. This limit does not relax the exact-root, no-follow and
mount/device checks for a stable filesystem layout.

Before uninstall, native creates a private operation journal and takes the reset admission: two
interprocess locks, `admission.lock` and `reset.lock`. Model operations, voice model loads, credential
writes, local-host actions and updater writes share an atomic admission gate with reset. Nothing is
inherited: the app keeps `admission.lock` and releases `reset.lock`, which the helper acquires on its own.
The helper authenticates with a one-time capability on its stdin, receives the plan over the local channel,
acknowledges readiness before the app quits, and cleans up only after an explicit commit, the channel's end
and its own acquisition of `admission.lock`; it records cleanup stages and releases both locks after its
work ends. Startup takes both locks independently, so a relaunched app waits for that. Authentication,
cancellation and deadlines: [RESET_HANDOFF.md](RESET_HANDOFF.md).
The helper records an awaiting-relaunch journal; only the new app after its setup publishes a complete
report. A failed startup leaves the journal as a partial report for the next launch.

`deleteAll()` resolves `{state: "needs-restart"|"partial", service: "removed"|"absent", agents,
failed: {step, key, agent?}[], pending}` after the helper starts; this is **not** final deletion success. `partial`
already identifies a Keychain or agent-registration failure. If service uninstall fails, it
rejects `{key: "reset.service-failed"}` and leaves app data for retry. `resetReport()` resolves `null` or
the helper's one-time `{state: "complete"|"partial", completed: string[], failed:
{step, key, agent?}[], agents}` after the fresh app starts. Its report is held in a private temporary
directory until read, including the pre-exit failures. The UI must name any failed step and its remaining data.
The current installed connector reports no per-agent rows in its successful JSON response, so an empty
`agents` object does not prove that every registration was removed. The confirmation always states that
manual or foreign registrations may remain.
The app bundle, remote machines, foreign/manual agent registrations, provider accounts, OS permissions and
backups are outside this action; the connector can leave nonpersonal stop/lock markers and open conversation
servers until they exit. The UI must state these limits before confirmation.

`uninstall()` is `deleteAll()` plus the app bundle: the same busy, connector, scope, journal, lock and helper
steps, behind its own OS-owned confirmation (Cancel default, `{key: "reset.cancelled"}`), which says the app
quits and moves itself to the Trash. Before that confirmation it derives its bundle from its own executable
(`<name>.app/Contents/MacOS/<executable>`, canonical, not translocated, with its `Info.plist`, in a folder the
user may write) and refuses `{key: "reset.app-unremovable"}` otherwise, so a development build or a copy run
from a disk image deletes nothing. It resolves the same shape as `deleteAll()` with `state: "needs-quit"`
(or `"partial"`) and `"app"` in `pending`. The helper repeats the bundle check after the app and its WebKit
children exit, and only when every data step succeeded (a retained agent registration does not count) moves
the bundle to the Trash with `NSFileManager trashItemAtURL:`, removes its journal and exits without relaunching:
no report remains. Otherwise it keeps the app, adds `{step: "app", key: "reset.app-kept"}` or
`{step: "app", key: "reset.app-trash-failed"}` to `failed`, and relaunches it exactly as `deleteAll()` does, so
`resetReport()` names what remains and the person can retry.

Commands: `pairings_read`, `pairings_write {value}` (the shared plugin's, over the app's `PairingStore`; the desktop's is in `desktop/tauri/src/data.rs`), `data_delete_all`, `data_uninstall`,
`data_reset_report`; only the room capability grants them and each checks the room origin.

### Call state

```js
window.__TAURI_INTERNALS__.invoke("bridge_state", { snapshot })
```

`snapshot` (version 2):

```json
{ "version": 2, "ready": true, "joined": true, "busy": false,
  "micEnabled": true, "micDisabled": false, "title": "Claude",
  "agent": "idle | working | speaking", "youTalking": false, "canSkip": false, "since": 1759300000000,
  "participants": [{ "threadId": "…", "title": "…", "selected": true, "reach": "listening", "working": false,
                     "machine": "daimon", "harness": "claude", "subtitle": "", "…": "…" }],
  "devices": { "inputs": [{ "id": "", "label": "", "system": true }, { "id": "CoreAudio:…", "label": "…" }],
               "outputs": [{ "id": "", "label": "", "system": true }], "inputId": "CoreAudio:…",
               "outputId": "", "available": true, "outputAvailable": false, "busy": false },
  "conversation": "…", "mood": "…", "facts": { "…": "…" }, "…": "…" }
```

- The snapshot is the room's own projection for the card (`callCard`, web `call-controls/host.ts` `CallSnapshot`),
  passed through as it is (`conversation`, `mood`, `turn`, `theme`, `language`, `setupDone`, `busyReason`,
  `switchingTo`, `idleWarning`, `ended`, `micSilent`, and `facts`: what the card's own room store is patched with — the
  call conversation's last 40 history records among them), with the fields above made sure of and the bridge's own on
  top. The app reads only the fields above (tray, headset) and relays the rest to the card unread (core
  `CallSnapshot::rest`); it never writes `facts` to its log.

- `agent`: what the agent does — `speaking` while its voice plays (it wins over its work), else `working` while the
  conversation works on a turn, else `idle`. `youTalking`: a turn of the person's is open.
- `since`: when this page saw the call joined (ms since the epoch), for the card's clock; `null` outside a call.
- `participants` are relayed to the card as the room wrote them: the web UI owns their shape (`ParticipantView`).
- `devices` is the card's `AudioDevices` (web `call-controls/host.ts`), made from the room's `facts.audioDevices`
  (`null` until the voice has listed them): the system's default first, as an option `{id: "", system: true}`; a
  device listed without a name as `{label: "", number}` (its place, from 1); `inputId`/`outputId` the chosen ids, `""`
  for the default; `outputAvailable` the voice's `outputSelectable` (when false, `outputId` is `""`); `available`
  always `true`; `busy` while a device the card chose has not been answered by the room.

Sent once on page start (`ready: false`), then on every change of those fields (the store
ticks often; unchanged snapshots are not re-sent). The app also resets to `ready: false` on
every navigation of the room window.

```js
window.__TAURI_INTERNALS__.invoke("plugin:sidevoice-shared-tauri|bridge_level", { level })   // 0–100, during a call, at most every 80 ms
```

The microphone's level for your voice's bars in the card and in the transcript's window: only during a call, only when it changes (a drop to 0 always goes).

```js
window.__TAURI_INTERNALS__.invoke("plugin:sidevoice-shared-tauri|bridge_playback", { level, threadId })   // 0–1, during a call, at most every 40 ms
```

The voice's output level and whose reply it is, for the card's avatar's mouth: only during a call, only when it
changes, and always the 0 that ends a reply. The app pushes it to the card as `playback` while the card shows.

Who may call it:
- `capabilities/room.json` grants `allow-bridge-state`, `allow-bridge-level` and `allow-bridge-playback` (and `allow-debug-log`, printed only
  with `SIDEVOICE_DEBUG=1`) to the room windows (`room-*`), for the app's own (local) pages only.
- The three commands re-check that the caller is the current room window and that its page is the app's own origin.

The room window never shows a remote page, so no remote origin can call it.

## App → page

```js
window.__sidevoiceHost.run({ command: "toggle-mute" })     // tray, global shortcut, headset, card
window.__sidevoiceHost.run({ command: "hang-up" })         // tray, card
window.__sidevoiceHost.run({ command: "skip-reply" })      // card
window.__sidevoiceHost.run({ command: "select-participant", threadId: "…" })            // card
window.__sidevoiceHost.run({ command: "select-audio-device", kind: "input", id: "…" })  // card
window.__sidevoiceHost.run({ command: "open-settings" })    // card (the app brings the room in front first)
window.__sidevoiceHost.run({ command: "show-settings" })    // tray (the app brings the room in front first)
window.__sidevoiceHost.run({ command: "cancel-input" })     // card, transcript window
window.__sidevoiceHost.run({ command: "replay-reply", segment: "…" })  // transcript window
window.__sidevoiceHost.run({ command: "keep-alive" })       // card
window.__sidevoiceHost.run({ command: "hold-start" })       // global hold to talk, down
window.__sidevoiceHost.run({ command: "hold-end" })         // global hold to talk, let go (by the key, or the app's safety net)
window.__sidevoiceHost.run({ command: "one-turn" })         // global say one thing
window.__sidevoiceHost.run({ command: "rejoin", threadId, turns })  // mobile: join the call the last page lost (below, "A call that survives its page")
```

Evaluated by the app with `webview.eval` (works with the window hidden); the command travels as JSON (core
`bridge::Command`), so nothing it carries can break out of the call. `run` returns whether it did something:
- `toggle-mute` → `sidevoiceActions.toggleMic()`, unless the web UI's own mute is disabled
  (in a call with no conversation selected). Before joining it sets the preference, as the web
  UI's button does.
- `hang-up` → `sidevoiceActions.toggleCall()`, only while joined.
- `skip-reply` → `sidevoiceActions.skipReply()`, only while something plays.
- `select-participant` → `sidevoiceActions.selectParticipant(threadId)`, only for a conversation the room lists.
- `select-audio-device` → `sidevoiceActions.setAudioDevices({[kind]: id})`, `kind` `input` or `output`, `id` `""` the
  system's default (`null` to the room): the room's own choice, kept for this device as its device bar keeps it, so
  the card and the room never disagree. A choice the room refuses leaves the device it had, which the card says.
  Choices go to the room one at a time, in the order asked (the room keeps whichever answers last), and the card's
  `devices.busy` holds until the last has been answered.
- `open-settings` → `sidevoiceUI.openSettings("floating-card")`: the room's Settings at its Floating card section.
- `show-settings` → `sidevoiceUI.openSettings()`: the room's Settings, in the section it was left at.
- `cancel-input` → `sidevoiceActions.cancelInput()`: the room's "Cancel sending", taking the person's turn back.
- `replay-reply` → `sidevoiceActions.replayReply(segment)`: a message's listen again, that reply said again.
- `keep-alive` → `sidevoiceActions.keepVoiceOn()`: the idle warning's Keep on the card, a sign of the person that keeps
  the call on.
- `hold-start` → `sidevoiceActions.holdStart()`, `hold-end` → `holdEnd()` and `one-turn` → `oneTurn()`: the global shortcuts' hold to talk
  and say one thing (below, "The shortcuts"). The page's own Space hold is released when it loses focus; this one is not.
- `open-conversations` (the mobile app: the stack of conversations on the call's surfaces) →
  `sidevoiceUI.openConversations()`, where the page has it.

Joining is deliberately **not** a tray command: joining unlocks audio output, which the webview
only allows from a click in the page. "Mostrar Sidevoice" opens the window for that.

## A call that survives its page

The phone's room page can go while the person is in a call they did not end: it reloads, or iOS ends the web view's content
process (memory pressure, a crash). The call is the person's, so the app joins it again by itself instead of dropping it
(sidevoice-desktop#541; the page says why a call ends: `call.ended.<reason>`, `call.parked.page_unload`).

- **iOS, the web view's process ends** (`on_web_content_process_terminate`, `platform::webview`): the web view is blank and
  WebKit does not reload it for an app that handles the event, so the app loads the page again (`web_view_lost`). From then
  on the voice host keeps what the person finishes saying (`AppHost::page_lost`).
- **The page goes** (any load that starts: a reload, `reloadToUpdate`, the activity being recreated on Android, a lost iOS web
  view; `RoomCall::page_changed`): if its last report had the call joined and the app had not hung it up natively, the app
  remembers *loss N: a live call on conversation T, not ended by the person* (`sidevoice_shared::rejoin`). A hang-up the page
  reported, or one made from a surface, is the person ending it: nothing is remembered. The voice host stops the old page's
  lanes; the turn the person had open on the call is closed and its words waited for first (up to 8 s: a stop cancels an open
  turn), and each turn finished with words is kept instead of being told to a page (`voice::carry`, keyed by loss N and the
  conversation; at most 8, for 10 minutes).
- **The gap keeps the call up.** While loss N is waited for, the call's service (Android's foreground service, the Live Activity,
  Telecom's call) is *not* ended and the audio session is not given back when the old page's audio stops
  (`PhoneCall::gap`): the call does not look hung up, iOS does not suspend the app for having no audio, and Android's
  foreground service, which cannot be started again from the background, is still there. Any hang-up in the gap (a surface,
  the system's call, a car or headset) is the person's: loss N is forgotten with what was carried, and no page joins it.
  **Needs a device check** (iOS suspension while the session is held but no stream is open; Android foreground service type
  microphone through a reload in the background); the microphone itself is not captured between the old lanes' stop and the new
  page's, so nothing said in those seconds is heard.
- **The next page is ready** (its first report): within 10 minutes of the loss the app runs
  `{command: "rejoin", page, threadId, turns}` on it, once (told again if that page goes before it is in a call). It also runs
  on a page the person already joined by themselves on the same conversation, which merges the turns into that call; on another
  conversation the turns are dropped. `turns` are the kept ones (`turn_id`, `text`, `language?`, `started_at`, `ended_at`,
  `started_told`, `age_ms`). The host keeps them until the page is in a call, then drops its copy: the page owns them from then
  on. The page joins the call again with its own resume ticket (a join inside the room's resume window continues the same
  session), shows "Reconnecting…", and says each turn to the room before anything new; a turn the old page had been told started,
  or older than the room's resume window, is said as words said while away (its end only, never a second start).
- **If the page is not in a call 45 s after the command, or no page is ready within the window**, the loss ends: the service and
  the session go as for a hang-up and the carried turns are dropped (counts logged, never words). A page whose join is lost
  keeps the turns until it reconnects (a join that fails for good drops them).
- **A hang-up while the page rejoins** (after the command, before it is in a call) ends the loss and tells the page to stop the join
  (`{command: "rejoin-abort"}`, `sidevoiceActions.abortRejoin`: the join is closed, what was carried dropped, and a late joined report
  of it starts nothing). The command is sent only while the loss is still waited for. Giving the call up counts as a hang-up too
  (`hung_up`), so the next reload does not remember it. While a loss is waited for the media controls report the call joined, so a
  headset can still hang it up (Android without Telecom).
- **Reloads are capped.** After iOS ends the web view the app loads the page again at once, then after 2 s and 5 s; a fourth
  within 2 minutes is not made: the call is given up, and the page is loaded once more when the window clears, to be told
  (`{command: "rejoin-stopped"}`, `sidevoiceActions.callLost`) that the call ended.
- **If the whole app process dies**, nothing survives it: the call, the Live Activity and anything said and not yet delivered
  are gone, and the app does not claim otherwise. Android's web view process (`onRenderProcessGone`) is not handled yet.

## The host

`window.__sidevoiceHost` is `{ version, host, snapshot(), run(request) }`, the object an app injects
(sidevoice-web's `apps/web/src/host/native.ts` reads it). `version` is the bridge's (2); `snapshot` and `run` are the
presence protocol above, which the app reads and calls and the page does not touch. The web and the app ship together,
so this is the only name, and `host` has no `app`, `version`, `mediaKeys`, `computerName`, `data` or `os` member.

**The page never asks which system it runs on.** What a system decides about the page's words is told by the app already
resolved: the shortcut modifier's label (`shortcutModifier`), the device's name (`deviceName`) and the microphone's help
(`microphone.help`, below). A new platform adds its own values to its own app and changes nothing in the web. The web's
side is sidevoice-web's `apps/web/src/host/types.ts`.

`host` is one optional member per thing the app offers, and a member that is there is offered. What is a fact of the
app's composition is always there; what is a fact of one OS or one build is observed inside the member or left out:

| Member | Offered | What it is |
|---|---|---|
| `shortcutModifier` | always | The label of the modifier a shortcut is written with here, `⌘` on macOS and `Ctrl` on Windows and Linux (`platform::host::shortcut_modifier`), for the page's key caps. |
| `deviceName` | when the system has one | The name the person gave this computer or phone (below). |
| `build` | always | What this build is (below). The mobile app reports it too, in the same shape. |
| `microphone` | always | Native microphone access; `openSettings` only where the OS has a privacy page; `help(language)`, the app's words for a blocked one. |
| `messages(language)` | always | The app's wording of the web's texts its place changes, for that exact language: `{ "<web catalogue key>": text }` ("The message overlay", below). |
| `engine`, `voice` | always | The model engine and the voice call the app runs (below). |
| `callLink` | always | The call's link to the room, which the app opens and keeps: `open(url, protocols, machine)`, a socket the page drives as a browser's websocket ("The call link", below). |
| `presence` | only where the app owns the system's media | `{ media: "app" }`, supplied by `platform::media_controls::available()`: macOS. The mobile app offers it always (iOS and Android own the media; docs/MOBILE.md → "The bridge"). Its optional `screenAwake` member (`{ supported, acquire(), release(), onReleased(listener) }`, the page's `ScreenAwake`) is the app holding the screen on during a call; where it is absent the page holds no screen of its own inside an app (the webview's Screen Wake Lock does not hold) and Settings does not offer the row. The mobile app offers it (docs/MOBILE.md); the desktop does not yet (sidevoice/sidevoice-core#267). |
| `pairings` | always | The pairings the app keeps for the page (above). |
| `machines` | always | What the page asks of a paired machine besides the call: `request({url, machine, method, headers, body, timeout}, signal?)`, sent by the app, which checks the machine first ("The machine requests", below). |
| `localHost` | always | This computer's own core (below). |
| `reset` | always | `deleteAll`, `resetReport`, and `uninstall` only where the app can remove itself (macOS). |
| `shortcuts` | the desktop app, and the mobile app | The desktop: below, always. The phone: the headset's two presses alone, never the others (below, "The shortcuts"). |
| `muteShortcut`, `callControls` | the desktop app |  The app's own settings, set from the page's Settings: the global shortcuts, the headset's press and, where the app captures keys itself, `record` (below); `muteShortcut` is the mute one alone. |
| `mediaDuck` | always | What happens to other apps' media while the microphone is open or the agent is speaking in a call: `get()`, `set(mode)`, `setLevel(level)` (how far Lower goes, the percentage the volume is reduced by: `mute`, `reduce80`, the default, `reduce50` or `reduce25`; applied at once while lowered), `allow(permission)` (the person's own request, from the list of permissions, to let the app do what `permission` names, macOS `capture` (System Audio Recording) or `automation` (Music and Spotify): when the system may ask) `openSettings(permission)` (macOS: that permission's page in System Settings) and `restart()` (macOS: quits and reopens the app once `capture` is `restart`, that is System Audio Recording allowed but not yet seen by the running process; rejected with the key `media_duck.restart-in-call` during a call, `media_duck.restart-not-needed` otherwise; optional, so a page offers it only where present), `mode` `lower` (the default), `pause` or `off`. Each answers `{mode, level, lower, pause, access?, capture?}`, `capture` being `granted`, `denied`, `undetermined`, `unknown` or `restart` ([MEDIA_DUCK.md](MEDIA_DUCK.md)). Not offered by the mobile app yet. |
| `appLog` | the desktop app | `{ read({after?, limit?, wait?}) }`: the app's own log in pages, onto `app_log_read` (below, "The app log"); answers `{lines, cursor, more}` and rejects `{key, message}`. |
| `screen` | the desktop app, and the mobile app | `{ locked() }`: whether the person's screen is locked now (below, "The screen"). |
| `updater` | a release or nightly that can update itself | Below. |
| `debug` | a nightly or a dev build | The developer options (below). |
| `textScale` | the Android app | `{ get(), subscribe(listener) }`: the phone's text size as a multiple of its default (the page applies it to its type only; it clamps it to 0.8–2). Offered only where the webview does not follow the system's font scale itself: Android's does not (its `textZoom` stays 100, set by `MobilePlugin.load`), so the app answers through `window.SidevoiceTextScale` and says it may have changed with the window's `sidevoice-text-scale` event. iOS offers none: its webview follows Dynamic Type and the page measures it. |
| `codeScanner` | the mobile app | `{ permission(), request(), scan(), cancel(), openSettings() }`: the camera that scans the pairing QR code. `scan()` never rejects: `{status: "scanned", text}` (the code as printed), `{status: "cancelled"}`, `{status: "denied"}`, `{status: "unavailable"}`; the page draws the viewfinder over the camera (docs/MOBILE.md → "Scanning the pairing code"). |
| `cue` | the iOS app | `{ rule({when, sound, gainDb, intervalScale}) }`: the app plays the thinking sound itself, by the person's settings (below, "The cues"). `null` until the app says it has a player. |
| `audioRoute` | the iOS app | `{ open(), current(), subscribe(listener) }`: opens the system's own output picker (iOS's route sheet: speaker, car, AirPods, AirPlay) over the app, from a button of the page's own, which is labelled with the name of the output now (below, "The audio route"). `null` until the app says it has one, and on a phone with none (Android today). |
| `callSurface` | the mobile app | `{ active(), still({id, png, px}), forget(ids) }`: the app draws the call's own surfaces from the room's `callSurface`, relayed in its call report with the stills by id; the page hands each still's PNG over once, before the report that names it, and forgets the ones it shows no more (docs/MOBILE.md → "The call surface"). |

`presence` is independent of `host.voice`: where the app does not own the media (Windows and Linux), it says nothing, and
the page keeps its Media Session handlers and Now Playing element, with native voice too. See
[MEDIA_CONTROLS.md](MEDIA_CONTROLS.md) for the test boundary and hardware verification still needed.

`deviceName` is the name the person gave this computer, which the page proposes as the device's name: on macOS
the Computer Name (System Settings → General → Sharing, «Mac de Ana»; SystemConfiguration's
`SCDynamicStoreCopyComputerName`), not the `.local` hostname; on Windows the device name (the DNS host name, as typed);
on Linux the pretty hostname (`PRETTY_HOSTNAME` in `/etc/machine-info`, `hostnamectl set-hostname --pretty`), else
the hostname. A non-empty string, trimmed; absent when the system has none, and the page then names the device
itself (the page's, in a browser's words: "Chrome on Mac"). Read each time the room window opens (`desktop/tauri/src/platform/host.rs`,
core `computer_name`). The mobile app supplies it too, read when its window is made (`mobile/tauri/src/platform/device_name`): on Android the
name given in Settings (`Settings.Global` `device_name`), else the Bluetooth name, else the model's human name; on iOS `UIDevice.current.name`.

## The audio route

`host.audioRoute` is the system's own picker for where the call's audio plays, offered where the app can open one (iOS). An
app cannot choose an arbitrary output on iOS: only the system can (the speaker, a car, AirPods, AirPlay), so the page does not
list outputs there (`audioDevices.outputSelectable` is `false`); it shows a button of its own that asks the app to open the
sheet. The button says where the audio plays now, by the name the system gives that output.

```ts
interface AudioRoute {
  open(): Promise<void>;   // shows the system's sheet over the page; rejects `{key: "audio_route", code}` when it cannot
  current(): Promise<string | null>;   // the name of the output now ("AirPods de Rubén", "iPhone"); never rejects, `null` when there is none
  subscribe(listener: (name: string | null) => void): () => void;   // each new name as the route changes; returns the unsubscribe
}
```

- `host.audioRoute` is `null` until the app has answered `audio_route` `{action: "available"}` (once, as the page loads), and
  stays `null` where there is no such sheet (Android). The page reads it when it draws the control, never caches the absence.
- `open()` resolves once the sheet is asked for. What the person picks is the system's, and the call's audio simply follows the
  route (the page hears of it as it hears of any route change, and from `subscribe` as the new name). The sheet keeps the system's
  look and cannot be restyled.
- `current()` is `AVAudioSession.currentRoute`'s first output's `portName`, trimmed; `null` when it has none or is empty (the page then
  keeps its own label for the control). `subscribe` is told by the app's own observer of `AVAudioSessionRouteChangeNotification`: it
  dispatches the window's `sidevoice-audio-route` event (as Android's text scale does) and the member answers each with `current()`;
  nothing is told on subscribing, the page reads `current()` first. The name is the system's: the page shows it as it is, translates
  nothing and keeps no list. The app's command takes `action` `current` besides `available` and `open`.
- Codes: `audio-route-picker-failed` (the view the system offers for it did not take the tap: no button, or one that opens a menu) and
  `audio-route-picker-unavailable` (no such sheet on this phone).
- The app's command `audio_route` (`action`: `available` or `open`) is granted to the app's window alone. On iOS the sheet is
  AVKit's `AVRoutePickerView`, which has no call to open it: the app keeps one, hidden and without size, in the page's window and
  sends its button the tap (`mobile/tauri/src/platform/audio_route_picker/ios.rs`; AVKit is linked by the project). The view does not
  say whether its sheet came up, and the window shows nothing of it (the sheet is the system's), so `open()` resolves once the tap is
  delivered to the button and rejects `audio-route-picker-failed` only when the view has no button or does not take the tap. The audio session's category, mode and options are not
  touched.

## The cues

`host.cue` is the thinking sound (in a call, while the agent works) played by the app, where the page cannot be relied on for
it: the mobile app on iOS. Its native call holds the audio session (play-and-record, in the mode that follows the route;
`call_audio` in `mobile/tauri/src/call.rs`), which a webview's Web Audio is not sure to come out through (sidevoice-web#439),
and the system freezes the page soon after the screen is off (docs/MOBILE.md → "The call surface"; desktop#430), so a page that
decided when to play would miss it (desktop#553). **The page hands over the person's settings and decides nothing else.**

```ts
interface CueBridge {
  // Settings → Call, the whole of it, each time it changes and once as the member is offered; it holds until the next. Never throws.
  rule(rule: {
    when: "never" | "screen-off" | "always";
    sound: string;         // an id of the bundled web's thinking sounds (below)
    gainDb: number;        // the person's offset from the sound's own level, in dB (whole, -20..+10)
    intervalScale: number; // the person's frequency: what multiplies the silence after each play (0.5..3)
  }): void;
}
```

- Offered only where the phone has a player and the web it bundles has the sounds. The bridge asks the app once when the
  page loads (`cue`, `{action: "available"}`) and offers the member when it answers `true`; until then, and on a phone with
  none (Android today), `host.cue` is `null` and the page plays the sound, and decides when, itself.
- **The sounds are the web's.** The bundled web keeps them in `voice/sounds/thinking/` of the app's assets (the web's
  `apps/web/public/sounds/thinking/`): `sounds.json`, `{ "default": id, "sounds": [{ "id", "interval": [min, max],
  "files": { "webm", "m4a" } }] }` in Settings' order, and each sound's files beside it. The app reads the manifest and the
  sound's `m4a` (AAC in MP4) through Tauri's asset resolver (`mobile/tauri/plugin/src/cue.rs`, `SOUNDS_MANIFEST`), so no
  sound is kept in this repository; `test/cue-sounds.test.mjs` checks the pinned web has every one where the app looks. A
  web without them (a pin from before them) leaves the app with no player to offer, and the page plays its own.
- **How it plays**: as the page does (sidevoice-web `services/thinking-sound.ts`): the sound at once, then again after a
  silence drawn in its `interval` (seconds, from the end of one play to the start of the next) times `intervalScale` (a number
  out of 0.5..3, or not one, is 1; a gap is drawn at most 36 s), moved by `gainDb` and through
  the page's limiter (threshold -2 dB, hard knee, ratio 20, attack 3 ms, release 100 ms, and the makeup a Web Audio
  compressor adds). iOS: the sound decoded by `AVAudioFile` (from a temporary file, removed), shaped and laid out as a loop of
  at least 20 s of plays and silences, looped by an `AVAudioPlayer` in the active session: it changes nothing of the
  session. The sound is read and decoded on a thread of its own, neither the main thread nor the call's; a sound of no samples or
  longer than 15 s, or a silence past 36 s in its manifest, is refused, which bounds what the loop holds (about 7 MB with the
  longest gaps). Another rule while the sound is heard goes on with the new loop.
- **When it is heard** is the app's to decide, with the page running or frozen (`Thinking` in `shared/core/src/thinking.rs`,
  `Room::settle_cue` in `mobile/tauri/src/call.rs`): in a held call whose audio is open, once the agent has worked for 3 s, as the
  room says it over the call link the app keeps (the `voice-conversation` of the conversation the call is on; "The call link"),
  while nobody is heard (the person's turn, the agent aloud), the system has not taken the audio, the link is open, and, with
  `screen-off`, the screen is off. An agent whose harness never says whether it works (one the
  connector reaches only through the HTTP endpoint it names) has no thinking sound here.
- **The screen off** is the phone's lock as iOS tells it: the protected data going and coming back, and read again as the app
  becomes active. So it comes some seconds after the lock, and only with a passcode (below, "The screen"). One line of the app's
  setup says that this is the signal (`watch_screen_off`, `mobile/tauri/src/lib.rs`).
- **The player is loaded ahead**: from the moment the rule and an open call allow it, the loop plays silent, and being heard is its
  volume. The call begins with the app in front, so the player never has to begin in the background, where the system may
  refuse one. After an interruption and after a reset of the media services, which stop it, it is made anew; one found stopped
  when it is to be heard, within some seconds while it is, or as the phone is unlocked or the app comes to the front, too. It is
  stopped before the audio session is given back.
- The app's command `cue` (`action`: `available`, or `rule` with `when`, `sound`, `gainDb` and `intervalScale`) is granted to the
  app's window alone. The player runs on the main thread. An unknown `when`, a `gainDb` that is not a number, are refused
  (`bad_request`). A sound the web does not have, a player the system refuses, are logged and play nothing: the sound is never
  worth a call's failing.
- **In the app's log** (target `cue`): the rule, each word of the room's on the agent's work, each reading of the screen, the sound
  beginning and ending, and what the player answered to each (`load`, `sound`, `silence`, `reload`, `keep`, `unload`).
- **Android** offers none yet. It needs a player and the screen's changes from the system (`ACTION_SCREEN_OFF`,
  `ACTION_USER_PRESENT`); what decides is common code.

## The screen

`host.screen.locked()` answers whether the person's screen is locked now (`screen_locked`, granted to the room window alone;
`platform::session`, the same observation that lets a held key go behind a locked screen): macOS, the window server's session
says `CGSSessionScreenIsLocked`; Windows, the input desktop is the secure one; Linux, no observation yet, always `false`.

The mobile app answers it too (its own `screen_locked`, granted to its window; `mobile/tauri/plugin/src/platform/screen`), a
screen that is off counting as locked:
- **Android**: the keyguard shows (`KeyguardManager.isKeyguardLocked`, a swipe lock too) or the screen is off (not
  `PowerManager.isInteractive`, a phone with no lock at all too; `MobilePlugin`'s `ScreenLock`). `isInteractive` turns false as
  the device starts going to sleep, before the activity stops and the page is hidden, so the page's question from its own
  `visibilitychange` (sidevoice-web#565), before its webview may be suspended, already reads locked.
- **iOS** has no public answer to "is the screen locked" or "is it off" (Apple says so; SpringBoard's lock notifications are
  private, and not read). What it says is whether the files it protects can be read: `UIApplication.isProtectedDataAvailable`
  is false once the phone has locked, and its notifications say when that changes. So the phone reads as locked **only with a
  passcode**, and **some seconds after the lock** (about 10, when the keys are discarded; up to some 40 after a recent unlock);
  it reads as unlocked as soon as it is. Without a passcode it never reads as locked, and "only with the screen off" plays
  nothing there.

It is the page's "only with the screen off" for the thinking sound (Settings → Call): the room's window hidden or minimised
is not the screen off on a computer, where the call goes on in the floating card (sidevoice-web `features/call/PresenceSound.tsx`).
The page asks every 2 s, and only while the answer decides something: in a call, while the agent works, with that setting.
A desktop app before this member makes the page count the screen as never off; a mobile app before it offers none, and the page
there reads its own visibility (the screen off, but also the app in the background with the screen on), as a browser's. Where the
app plays the sound itself (iOS's `host.cue`), the page asks nothing (above, "The cues").

## The local host

`host.localHost` is there on every OS: the app always offers this computer's own core (core `bridge`). Nothing runs until the page calls it. Contract, states and actions:
docs/LOCAL_HOST.md.

| Call | Returns / does |
|---|---|
| `state()` | `{state, failure?, core?, product_version, service?, calls?, attempts?, limit?, installed?, reachable}` (`core` `{pid, version, api, launch_id, port?}`, `port` the TCP port the core bound — `10829` unless the installation names another —: the service's port, never to be read from `pairing().urls`, which is the app's own proxy on a port new at each launch; `limit` only where the service manager has one: «(2 de 5)» only then; `product_version` the installed Sidevoice's version, the `sidevoice` package — not `core.version` —, `null` when unknown or not installed; `installed` whether the service starts at the next sign-in — the connector's `start_at_login`, absent when the connector does not say); `state` one of `absent`, `not-installed`, `stopped-by-person`, `starting`, `backoff`, `running`, `failed`, `service-failed`, `refused`, `incompatible` |
| `subscribe(listener)` → `stop` | the state now, then on every change (polled every 2 s while anyone listens) |
| `pairing()` | `{fp, public_key, device_id, token, urls: ["http://127.0.0.1:<port>"], host, local: true}` whenever a core answers and the app is paired (`reachable`), whatever `state` says, else `null`; `token` is the app's proxy secret for this launch, never the device token |
| `start()` / `stop()` / `restart()` / `serviceInstall()` / `serviceUninstall()` | the connector's `service …`; resolve the state after it |
| `version()` | `{bridge, bundled, installed, core_api, update, latest, progress}`: this computer's service against the minor this app works with (the bundled page's `service.pin.json`, `{"minor": "0.20"}`; docs/LOCAL_HOST.md → Updates). `bridge` the bridge's number; `bundled` `{minor}` (`{}` when the page pins none); `installed` `{version}` (the `sidevoice` package's, as `state().product_version`), `null` when unknown or nothing is installed; `core_api` the core's API, `null` when none answers; `latest` the newest patch of the pinned minor on the npm registry (asked at launch and every 6 h), `null` when unknown; `update` one of `current`, `available`, `updating`, `waiting-call`, `newer-installed`, `incompatible`, `unknown`; `progress` 0 to 1 while `updating`, else `null` |
| `update()` | asks the registry now and, if the service is behind, runs the update (the one the app runs by itself in the background), then resolves the state after it; with a call on it changes nothing (`update` is `waiting-call`: it runs once the call ends). Rejects `update.unknown` (the page pins no minor, or nothing is installed), `update.newer-installed`, `update.stopped-by-person` (the person stopped the service: the installer would start it), `update.not-installed` (removed meanwhile) and `update.unchanged` (the installer said it was done and the installed version did not change), besides the install's keys; whatever holds the install's slot is waited for, never refused as busy |
| `setStartAtLogin(enabled)` | whether the service starts at the next sign-in, and only that (a running service keeps running, a stopped one stays stopped): the connector's `service login on\|off`, which it does not ship yet — until then it rejects `service.login-unsupported`; the state it resolves reads the change back in `installed`; a non-boolean rejects `bad_request` (docs/LOCAL_HOST.md → Start at sign-in) |
| `reconnect()` | pairs the app with the core again (after `refused`; never done on its own) |
| `revealLog()` | shows the logs in the system file manager: the app's own (below), and the core's (`D/core.log`, else `D/connector.log`) when there is one; the app's is there with no connector installed |
| `pairingCode()` | `{code, expires_in, reach}`, on the person's click only: shown, never sent — the page's convention; native authorises the caller, not a person (docs/LOCAL_HOST.md → Trust) |
| `install(onProgress?)` | «Prepare this computer»: installs Sidevoice from the npm registry, without Node (docs/LOCAL_HOST.md → Install). Answers at once a promise of the state after it — once the app is paired with the new core, `reachable` — that carries `job`, this call's id (sidevoice-web's `LocalHostInstallOperation`). `onProgress({step, done, total, cancellable})` about twice a second while it runs, when that changes (below). One at a time: another call meanwhile rejects `install.busy` |
| `cancel(job)` | stops install `job` while that is honoured — `download`, `verification` and the unpacking in `staging`, never once the package's installer runs — and resolves whether it was (`true`: the install rejects `install.cancelled`); `false` too for a job not under way |

Actions reject `{key, message}`. Commands behind it (`desktop/tauri/src/local_host.rs`): `local_host_state`,
`local_host_pairing`, `local_host_action {action}` (`start`, `stop`, `restart`, `service-install`,
`service-uninstall`, `service-update`, `start-at-login-on`, `start-at-login-off`, `reconnect`, `reveal-log`), `local_host_version`, `local_host_pairing_code`,
`local_host_install {job}`, `local_host_install_progress {job}` (the progress, or
`null` for another job or once it has ended), `local_host_install_cancel {job}`.
Granted to the room window (`capabilities/room.json`); each re-checks that the caller is the current room window on
the app's own page.

**The install's progress**: `step` is `download` (`done` and `total` its bytes, `total` `null` when the registry does
not say), `verification`, `staging` (unpacking, then the package's installer), `service-start` (from when the installer
has written `install.json` until it answers) or `pairing` (the app pairing with the new core); `done`/`total` are `null`
outside `download`; `cancellable` whether `cancel` would still be honoured.

**Its failures** reject `{key, step?, params?, log_tail?, message}`: `step` where it failed, `params.check` the check
that failed for `install.authenticity`, `log_tail` the installer's last lines of error output (when it ran), `message`
an English sentence for a client that does not know the key. The app's own local file failures (`install.unsafe`,
`install.disk`, and `install.failed` when it is the app's) also say, in `params`, what failed, never with a path (the
path is only in `message`), and the app log records them (`Failure::log_report`); each is optional, and a reader
ignores a value it does not know:

- `where`: `staging-root` (the folder the private directory is made in), `scratch` (the private directory itself),
  `download` (the tarball in it), `package` (what it unpacks to), `installer` (the package's installer, checked before
  it runs);
- `reason`: the shared private-directory policy's refusal, `owned-by-other`, `others-can-replace` (others may delete or
  rename what is in a directory on the way: Windows' inherited "Authenticated Users: Modify"), `open-to-others`,
  `unsafe-ancestor` (Unix: an owner or permissions it refuses on the way), `link` (a link, junction or other reparse
  point it does not follow), `network`, `not-absolute`, `not-utf8`, `refused` (worded otherwise); or the OS's,
  `not-found`, `access-denied`, `already-exists`, `disk-full`, `read-only`, `os`;
- `os_error`: the OS's own code (a number), when it gave one;
- `root`, for `staging-root` and `scratch`: where the install stages, `temp` (the system's temporary directory) or
  `beside-data` (Windows: `ai.sidevoice.desktop-staging` beside `D`, in its parent; docs/LOCAL_HOST.md → Install).

The keys:

| Key | When |
|---|---|
| `install.cancelled` | `cancel(job)` was honoured |
| `install.busy` | another install is under way — this app's, or one the installer's own lock holds (its `service.busy`) |
| `install.network` | the registry could not be reached, answered an error, or the download broke off, came short or took over 15 min |
| `install.no-bundle` | no release for this computer: the latest `sidevoice` lists no package for it, the registry has none, or the package carries no installer (also the installer's `core.package-missing`) |
| `install.authenticity` | `params.check`: `manifest` (a registry document that is not one, no SHA-512 integrity; the installer's `core.package-mismatch`), `download` (a tarball URL or a redirect off the registry), `download-size` (over 512 MiB), `archive-path`, `archive-link`, `archive-type`, `archive-size` (docs/LOCAL_HOST.md → Install) |
| `install.checksum` | the tarball's SHA-512 is not the registry's integrity; nothing of it was unpacked |
| `install.disk` | the disk is full |
| `install.unsafe` | where the install stages is not private to this user (or its ancestry is not): `params.where`, `params.reason` say which and why |
| `launch.failed` | the package's installer could not be started |
| `cli.timeout` | the installer did not finish within 3 min (it was killed) |
| `install.rollback` | the installer's `install.rolled-back`: the update did not start and the previous release runs again |
| `install.rollback-failed` | the update did not start, and neither did the previous release |
| `service.start.failed` | the installer's `install.verify-failed`: installed, but the service did not start |
| `install.failed` | anything else: the app's own file errors, the installer's `install.failed` or `connector.failed`, an installer that answered nothing |
| `update.unknown` | `update()`: the bundled page pins no service minor (a web release before `service.pin.json`), or no Sidevoice is installed |
| `update.newer-installed` | `update()`: the installed service is of a newer minor than the app works with; it is left as it is |
| `update.stopped-by-person`, `update.not-installed` | `update()`: the service was stopped, or removed, before the update's installer ran; nothing changed |
| `update.unchanged` | `update()`: the installer finished ok and the installed version is still the older one |
| `unsupported`, `not_room_page`, `bad_request` | as for every command |

Any other key the installer answers comes through as it is, with its `params` and `message`.

## The call controls card

During a call, while the room's stage (the conversation's creature and its balloons) is out of view, a small card floats
over the person's other apps (sidevoice/sidevoice-desktop#4): the agent, the conversation, the person's microphone, and
near the pointer the call's controls. Which app has the focus never decides it (#165): the room in front with its stage,
another app focused, shows no card. The stage is out of view (core `call_controls::stage_in_view`) when

- the system does not show it (core `call_controls::stage_on_screen`): the room's window hidden or minimised; on macOS
  also fully covered or on another Space (AppKit's occlusion state), or covered by other apps' windows all but less than
  a quarter of the stage (`STAGE_SEEN`, measured against the window server's list of the windows above the room); on
  Windows on another virtual desktop (DWM cloaked; how much other windows cover it is not measured); on Linux X11 only
  hidden or minimised; on Wayland, which shows the app nothing of other windows, also without the focus, as before;
- or the page does not show it: Settings and any other screen of the app without the stage
  (`host.callControls.setStageVisible`, below). A page that never says (a web build before it) counts as showing it.

The app looks at the stage twice a second and when the page says it changed. Switched off in Settings ("Show the
floating card") it never shows. Hidden by its × or from the tray ("Hide call controls") it stays hidden until the stage
comes into view or leaves it again, or the next call (core `call_controls::still_hidden`). "Always show the call
controls" (the page's `host.callControls`, below) shows it during a call even while the stage is in view (core
`call_controls::wanted`).

- **The window** (`src/call_controls.rs`, label `call-controls`) loads `voice/call-controls.html`, a second page of
  the bundled web build (`apps/web/src/call-controls/`), which reuses the room's conversation list and icons.
  macOS: a non-activating `NSPanel` (tauri-nspanel) at the status level (25), on every Space and over full-screen
  apps, never the key window: clicking it leaves the person's app active. Windows and Linux X11: borderless,
  transparent, always on top, never focused, no taskbar button. Wayland (a Wayland display, and `GDK_BACKEND` not
  `x11`): an ordinary small window — the compositor decides where and above what, and moves it when dragged
  (`start_dragging`); nothing is remembered there. Transparency needs `macOSPrivateApi` (tauri.conf.json): the app is not distributed
  through the Mac App Store.
- **The pointer**: a window that never takes focus may get no hover events, so while the card shows one app thread
  polls the cursor (every 80 ms; asleep while it is hidden) and tells the card when it is over it; on Wayland, where
  the app cannot see the pointer, `pointerInside` is `null` and the card's own events decide. Hiding the card resets
  it (`pointerInside: false`, `level: 0`). macOS (#139): the card's own page gets the pointer too, for `:hover` and
  the CSS cursor while the app is inactive: WebKit's mouse tracking area (active only in the key window) is replaced by
  the same one active always; the panel answers `isKeyWindow` with yes (WebKit sets a page's cursor only in a key
  window; AppKit still sends the keyboard to the real key window); the app may set the cursor from the background
  (`SetsCursorInBackground`, a private window-server property looked up at run time); and the arrow comes back when
  the pointer leaves the card.
- **Clicks elsewhere**: `outsideClicks` counts clicks in other apps while the card shows; each closes a panel the card
  has open. macOS: an AppKit global monitor (mouse buttons only, no Accessibility permission). Windows: the pointer
  thread reads the mouse buttons. Linux: not detected (a panel closes 2.5 s after the pointer leaves). Escape is not:
  a card that never takes the keyboard cannot hear it without taking focus or reading every key system-wide.
- **No capture**: the card's webview denies every permission request (microphone, camera, …): the microphone is the
  room's.
- **Its place**: the card is placed by its body (`layout`'s `card`, with its shadow margin), not by its window:
  captions above it, a list below it or the avatar's dock beside it grow the window around the body, which stays where
  it rests (core `call_controls::window_at`); when the grown window does not fit, it moves just enough and returns
  after (`fit`). The first time on a display the body sits in the default corner (Settings → Floating card → Default
  position, `setCorner`; top right by default). Dragged, it is dropped free with a magnet (an edge or corner within
  56 px snaps) and remembered per display (`call-controls.json` in the config directory, keyed by the display's name and
  position) as the corner of the work area nearest to it and its distance from that corner (core `Spot`), in that
  display's own logical pixels: a card against an edge stays against it in any format or size. The app moves it on the
  desktop's own coordinates (physical pixels on Windows and X11, points on macOS), so displays of different scales
  agree. It tells the card which half of the work area it is in (`place`), on show and after a drag, and how much room its
  resting box has to each edge of the work area (`room`, below): what opens from the card by itself opens below it
  while `room.below` holds it, else above (the web's `open-side.ts`).
- **Its size**: the page's (format and Small / Medium / Large are the web's, `layout`). The picture-in-picture says it
  may be resized (`layout`'s `resizable.minWidth` and `minHeight`, 374 x 354: 350 x 330 px of card and its margin); its grip calls
  `resize`, and the window follows the pointer with the opposite corner still, free in both directions (the window's
  aspect changes; the page fits its 16:9 stage inside; core `resized`). That size is remembered per display and pushed to the card as `size` (margin included; `null`
  at the preset sizes), the card's "Custom". Not on Wayland, where the bridge offers no `resize`. Settings' "Reset size
  and position" (`resetPlace`) forgets every place and size, the transcript window's included.
- **The transcript's window** (`src/call_controls/transcript.rs`, label `transcript`) loads `voice/transcript.html` from
  the same bundled web, and hears the card's seam (the same `call-controls-bridge.js`, without `resize`): `subscribe`
  with the whole state, the call's `facts` included, and `run`. It is offered wherever the window could be created: the
  card's state then has `transcript: {open}`, and its ring a button that runs `toggle-transcript`, as the page's own ×
  does (the only command the transcript's window may run) and the window's system × too. Closed at launch and when a call
  ends; while open it shows where the card would by the rule (core `call_controls::transcript_shown`: switched on, in a
  call, the stage out of view unless the card is always shown) — the card's × and the tray's "hide" leave it as it is.
  `open` is whether the person has it open: it is on screen whenever the card is by the rule. Unlike the card it has the
  system's frame (title "Transcript", in the app's language): moved by its title bar, resized by its edges (at least 280
  x 240), always on top, on every Space or virtual desktop, no taskbar button, and never focused (the pointer scrolls and
  clicks it; it never takes the keyboard from the person's app). The first time it opens against the right of the work
  area of the card's display, 360 x 480; then where it was left and at its size (`call-controls.json`'s `transcript`,
  core `TranscriptFrame`, kept inside the work area; core `transcript_frame`). On Wayland the compositor places it.
  Its webview denies every permission request, as the card's. The history it shows is the call's `facts` as the room
  relays them for the card (its last 40 records): the whole thread needs the room to relay it.

The card's page talks to the app only through `window.__sidevoiceHost.host.callControls`, which
`desktop/tauri/js/call-controls-bridge.js` defines (injected, bound to the app's own origin):

| Card → app | |
|---|---|
| `subscribe(listener)` → `stop` | the whole state now, then on every change (`call_controls_ready` asks the app for it) |
| `run({command, …})` | `call_controls_run`: `open-app` (the app shows the room), `hide` (the card's ×: hidden as from the tray), `dismiss` (the exit notice's Close: the card goes at once; it never outlasts the call), `toggle-transcript` (the transcript's window opened or closed, and `transcript` told again; from the card or the transcript's window, during a call), or one of the room commands above, which the app parses (`bridge::Command`) before it carries it to the room (`open-settings` brings the room in front first). After `select-audio-device` the card hears its devices `busy` at once, until the app next tells it the call (or 3 s pass): the device still chosen is never read as the room refusing the new one |
| `layout({width, height, card?, resizable?})` | `call_controls_layout`: the card's size with its shadow margin, where its body is in it (`{x, y, width, height}`), and the picture's least width and height when it may be resized; the window takes the size and is placed by its body |
| `drag(phase)` | `call_controls_drag`: `start`, `move`, `end`; the card's body stays exactly where the pointer took it (the app reads the pointer), the window round it as the page lays it out then, at the scale of the display under the pointer (core `grab`, `dragged`: a `layout` mid-drag moves the window, never the body; one that lands after the drop follows nothing), and it is dropped, snapped and remembered |
| (none: the bridge itself) | `call_controls_cursor`: `{hand}` when the pointer moves on or off something whose CSS cursor is `pointer`; on macOS the app then sets the hand itself at each look at the pointer, since an app in front that sets its own cursor (an I-beam) would otherwise keep it over the card (#166) |
| `resize(phase, edge)` | `call_controls_resize`: `start`, `move`, `end` by the grip's corner (`nw`, `ne`, `sw`, `se`); only while `layout` says the card may be resized; absent on Wayland |

App → card: `window.__sidevoiceHost.receive(patch)` (`webview.eval`), any subset of
`{call, level, playback, place, room, size, pointerInside, outsideClicks, alwaysExpanded, muteShortcut, transcript}` (web
`call-controls/host.ts` `CallControlsState`) — `call` is the room's snapshot above, `playback` the voice's output
level (`{level, threadId}`), `place` `{vertical: "upper"|"lower", horizontal: "left"|"right"}`, `room`
`{left, right, below, above}` (whole CSS pixels, never negative: how far the card's resting box, shadow margin included, is from the
work area's left, right, bottom and top edges; captions and the person's pill open below the card while `below` holds them, else above; the page slides the avatar's voice text inward by what it lacks there, and wraps it to
the width the sides allow; sent when the card is placed and whenever the numbers change (not mid-drag: the room it had when the drag began holds until the drop, so the page never lays the window out again under the pointer), so after a drag, a change of
size or format, or a move to another display; measured from where the card rests, not from where its window is now,
so the window moving in at an edge (`fit`) and the text sliding never both correct the same overhang; absent on
Wayland, where the app does not know the position: the text stays centred), `size` the picture's
resized window or `null`, `alwaysExpanded` "Always show the call controls", `muteShortcut` the global shortcut as the
person reads it (⌃⌥M, Ctrl+Alt+M), `transcript` `{open}` where the app offers the transcript's window (absent: the
ring has no transcript button). The transcript's window hears the same whole state on `subscribe` and again on every
change of the call. `capabilities/call-controls.json` grants the card's commands
to that window only, `capabilities/transcript.json` only `call_controls_ready` and `call_controls_run` to the
transcript's, and each re-checks the caller's label and origin.

CI's macOS job (probe build, `SIDEVOICE_DEBUG_PAGE=card-probe.html`) walks a call through the card's states with an
editor full screen in its own Space (`test/fixtures/fullscreen-editor.swift`), acting as the person with the system's
own input events (`test/fixtures/card-ci.swift`). It checks the panel AppKit reports (non-activating, level 25, all
Spaces, full-screen auxiliary, not key, app not active); that the window server has the card on screen in front of the
full-screen editor; that the card's page was refused the microphone; that the pointer moved onto mute, with no
click, sets `:hover` there with the `pointer` CSS cursor (the probe script reports it) and shows the hand on screen;
that hovering, a click on the title (its
conversations open), a click in the editor (they close: `outsideClicks`), a drag (dropped elsewhere), and mute twice
reach the app and the room while the app never becomes active, and the editor keeps both the activation and the
keyboard (it gets what is typed before and after); and that the card's hang-up ends the call and the card hides after
it. Screenshots of each state are uploaded (`call-controls-screenshots`).

What it does not show: switching between ordinary Spaces (the full-screen editor's own Space stands for one), a real
room and microphone (the probe page stands in for the room; the room's projection and its level are unit-tested in the
web repo), other displays and scales, and any platform but macOS.

## The native engine

The app's engine (docs/ENGINES.md), for what the page knows and manages of its models: its catalogues and the keys of
remote providers, what this device runs, which builds are on disk, and getting one there with its progress. Running
models is the voice call's (below), never the page's. `window.__sidevoiceHost.host.engine` is the page's
`ModelCatalogs` seam in the app (sidevoice-web `apps/web/src/services/model-catalogs.js`), as that file types it —
`install` included, with its options, progress and cancel — plus what this device is, runs and has on disk:

| Call | Returns / does |
|---|---|
| `catalogs()` | `[{id, name, status: {reason?: {code, params}, stale, detail?}, models}]`: every catalogue of sidevoice-engine 0.5.0, `local` first (`name` `null`), then each provider (`openai`, `elevenlabs`; `name` the provider's), each with every model it lists in `/engine`'s shape: `{id, capabilities, languages, voices: [{id, name?, languages, gender?}], speed?: {min, max}}`, and for a local model also `family, parametersM, license, installed, lastUsedAt?, builds: [{id, backend, accelerator?, acceleratorClass?, precision, downloadBytes, memoryMb, available, reasons: [{code, params}], installed, stopsInBackground}], recommendedBuild?`. `stopsInBackground` is true for a build that runs here on a GPU the system stops serving to the app in the background (iOS): it works only while the app is in the foreground. `acceleratorClass` is the engine's optional class id, exactly `"gpu" | "neural-engine" | "cpu"`; it is absent when the build has no accelerator here. `lastUsedAt` is when the engine last loaded the model, in milliseconds since the Unix epoch, a number; absent while it does not know: not installed, or not loaded since it was. A catalogue that cannot list (a provider with no key, one that refuses) has `models: []` and says why in `status.reason` (`credential-missing`, ...), the provider's own words in `status.detail`. Rejects `{code}` only when the engine itself fails |
| `recommend({stt?, tts?})` | `{stt: {choice?: {model, build}, ranked: [{model, build}]}, tts: {…}}`: what sidevoice-engine recommends here (its `LocalCatalog::recommend`; `localCatalog().recommend(sttLanguage, ttsLanguage)` on the web) for a person whose transcription hears `stt` and whose voice says `tts` (BCP 47 tags; absent or `null`, no language to prefer): for each, the model to start with and its build (`choice`, absent when nothing of its list runs here) and its list as it stands here, best first (`ranked`). Nothing is downloaded or chosen: the page shows it and preselects it |
| `setCredential(provider, key)` | keeps `key` for remote catalogue `provider` in the OS credential store, or removes it (`null` or blank), then lists that provider again with it. Rejects `provider_invalid`, `credentials_failed`, and `credentials_unavailable` when the store is unavailable or locked; oversized Windows keys reject `credentials_failed` with `reason: "too_long"` (see [Credentials](CREDENTIALS.md)) |
| `hasCredential(provider)` | whether the OS credential store holds a key for `provider` (`false` only when absent; an unavailable store rejects `credentials_unavailable`). The key itself never reaches the page |
| `testCredential(provider, key)` | asks `provider` with `key` (trimmed; blank is no key) without keeping it, and answers what its catalogue says against it, `{code, params, detail?}` (`credential-rejected`, `listing-not-permitted`, `provider-unreachable`, …, as `status.reason`; `detail`, when the provider gave some, its own words as `status.detail` has them, with every occurrence of the tried key replaced by `[key]`, control characters as spaces, and cut to 300 characters with "…"), or `null` when the provider lists with it. The key is never written to the OS credential store (macOS Keychain, Windows Credential Manager, Linux Secret Service), never logged, and never reaches the listings the app keeps: the trial runs on an engine of its own, made for it and dropped after it, whose only key is this one for this provider. So the kept key, its listing, and anything listed or called at the same time (a call in progress, a `catalogs()`) are the kept key's, before, during and after. Rejects `catalog_not_found` for an id that is not a provider's (`local` included), and `provider_invalid` for a malformed id. A trial does not open the persisted credential store |
| `refresh(provider)` | asks `provider` again now, past any listing kept, with the key the OS credential store (Keychain, Credential Manager, Secret Service) has (what Test does); `catalogs()` then lists what it said. Rejects `catalog_not_found` |
| `capabilities()` | `{runs: "native", os: "macos"\|"windows"\|"linux", arch: "aarch64"\|"x86_64", has: ["cpu", …], memory_mb: number\|null}` — `has` is what sidevoice-engine runs a model on here (`cpu`; `metal` on Apple Silicon, for whisper.cpp), never Core ML; remote providers are catalogues of their own (`catalogs()`), `memory_mb` the machine's total, from the OS |
| `installed()` | `[{model, engine}]` — builds whose files are on disk and whole |
| `install(model, {build?, engine?, onProgress?, signal?})` | `ModelCatalogs.install`: downloads a build of the model, whatever of it is missing, and resolves `undefined`. `build` is the build's catalogue id (`ModelBuild.id`, `whisper-small/sherpa-onnx-int8`), `engine` its engine id (`backend`); either or both (below), or neither for the build the catalogue recommends here (`recommendedBuild`). `onProgress({fraction, done, total})` about twice a second, only with this call's own bytes (below). `signal`, an `AbortSignal`, cancels it, waiting or running: it rejects `{code: "install-cancelled", key: "install_cancelled", message}` and the model is not on disk afterwards (unless it already was before the install); a signal already aborted rejects so at once, and nothing reaches the app. Any other refusal rejects `{key, code, message, …params}` (below) |
| `uninstall(model)` | takes `model` off this computer: every build of it, and each of its files no other installed build shares (sidevoice-engine's `uninstall(model)`). Resolves `undefined`, also when none of it was on disk. Rejects with a refusal whose `code` the page reads (`failureCode`): `model_in_use` (`model-in-use`) while the voice call holds a build of it in memory, `model_installing` (`model-installing`) while an `install` of it is waiting or running — the page aborts that install first (its `signal`), the app never cancels it for it —, `model_unknown` (`model-not-found`) for a model the local catalogue does not list, `uninstall_failed` (a storage code) when the disk refused. It waits for an install of another model that is running to end, as installs wait for each other, and no install starts while it removes |
| `memory()` | `{total_mb, available_mb}` in MiB (2^20 bytes), each `null` when the OS does not say: the machine's memory and what the process may still allocate of it now, as sidevoice-engine's `MemoryObservation` gives them. Zero is an answer, not a gap (where the OS keeps a budget for the process, as iOS does, it is that budget spent), and the machine's free memory is never put in its place. On macOS `available_mb` is the share the kernel's memory-pressure level reports free (`kern.memorystatus_level`): a gauge, not a limit, since macOS compresses and swaps rather than fail |

- `model` is the catalogue id (`whisper-small`, `kokoro-82m-v1.0`), `engine` the build's engine id (`sherpa-onnx`,
  `whisper-cpp`): sidevoice-engine's model id and backend id. The build is the one `build` names (refused
  `build_missing` when the model has no such build, or when `engine` is named too and is not its engine); else, with
  only `engine`, that engine's build; else the recommended one. The app installs exactly that build or refuses it
  (below), and never another build instead. Before it downloads anything it checks, at this trust boundary, that the
  build runs here: an engine in this app, the build's needs and accelerators, and the model's memory against the
  machine's (unknown memory is not a refusal).
- Installs run one at a time. Each `install` call is its own job (`job`, an id the bridge makes); the app keeps
  progress per job from the moment the job starts — after any install ahead of it — until it ends, so a call that
  waits reports nothing and no call ever reports another's bytes. Each report is one object:

  ```json
  { "fraction": 0.082, "done": 52428800, "total": 639387718 }
  ```

  `done`/`total` are this job's bytes across the build's files; `total` comes from sidevoice-engine's catalogue, so it
  is known from the first report (0 when nothing is left to fetch, and then `fraction` is `null`). `fraction` is
  `done / total`, at most 1.
- A cancelled install stops within a moment, whatever it is doing: waiting for another install, waiting on the
  network — for the answer's headers or its next chunk, however long the server has gone quiet: the request is
  dropped and its connection closed — or unpacking. It frees the install lock, removes what it was downloading
  (sidevoice-engine stores a file only once it is whole and verified) and rejects with `install_cancelled`. A file it
  had already completed is whole and verified, and stays. A cancel the app accepted wins: one that lands as the files
  are moved into place removes the build again, and only it (another build of the model stays; a removal that fails
  rejects with `install_cancel_failed`), and a transport error that follows it (the connection it closed) is still
  `install_cancelled`, never `download_failed`. There is no overall download timeout: a slow line is not a failure,
  and the cancel is how a person stops one.
- Commands behind it (`shared/tauri/src/engine.rs`, invoked as `plugin:sidevoice-shared-tauri|<command>`): `engine_catalogs`, `engine_recommend {stt, tts}` (each a string or `null`), `engine_set_credential {provider, key}`,
  `engine_has_credential {provider}`, `engine_test_credential {provider, key}` (the reason with its `detail?`, or
  `null`), `engine_refresh {provider}`, `engine_capabilities`, `engine_installed`,
  `engine_install {model, build, engine, job}` (`build` and `engine` each a string or `null`) with
  `engine_progress {job}` (`{job, model, engine, done, total, bytes_per_s}` — the job's bytes and its speed, `null`
  until a second is measured — or `null` while the job waits or after it ends), `engine_cancel {job}` (what the
  signal's abort calls: `true` when the install will reject `install_cancelled`, also when it has not reached the app
  yet, which then refuses it as it arrives; `false` when it had already ended), `engine_uninstall {model}`,
  `engine_memory`. Granted to the room
  window (`capabilities/room.json`), and to nothing else; each re-checks that the caller is the current room window on
  the app's own origin (else `bad_request`).

### Refusals

A call the app refuses, or one that fails, rejects with the shape of sidevoice-core's refusals: a stable `key`
the page translates, the parameters its message needs beside it, and `message`, the sentence in English for a
client that does not know the key:

```json
{ "key": "model_needs_memory", "model": "whisper-large-v3", "needed_mb": 4000, "memory_mb": 2000,
  "message": "whisper-large-v3 needs 4000 MB of memory; this machine has 2000 MB." }
```

The page renders by `key` and falls back to `message`. `host.engine`'s catalogue, key and install calls also carry
`code`, the code sidevoice-web's `ModelCatalogs` reads (`failureCode`): the refusal's own `code` (the engine's, below)
when it has one, else its `key` with dashes (`model-needs-memory`, `install-cancelled`). The engine's keys are made in `shared/core/src/engine/error.rs`,
the voice call's in `desktop/tauri/src/voice.rs` and `shared/core/src/voice.rs`; a new one is added there and here. What
sidevoice-engine itself fails with is one of these keys, with the engine's own code beside it as `code`
(`digest-mismatch`, `model-load-failed`…).

| `key` | Parameters | When |
|---|---|---|
| `engine_unsupported` | `engine` | no runtime in this app for that engine: unknown, a page's engine, or one a newer catalogue added |
| `model_unknown` | `model` (and the engine's `code`, `model-not-found`, when the engine said it) | not in sidevoice-engine's catalogue |
| `build_missing` | `model`, `engine` | the model has no build for that engine, or none with the `build` id named (then `engine` is that id), or the build named is not the `engine` named |
| `build_unfit` | `model`, `engine`, `reason` (the engine's code, when it gave one) | the build needs a feature, or an accelerator, this device lacks |
| `model_needs_memory` | `model`, `needed_mb`, `memory_mb` | the model needs more memory than this machine has |
| `model_wrong_task` | `model`, `task` | the engine refused a model for what it was asked to do |
| `not_installed` | `model`, `engine` | the engine found a file missing |
| `download_failed` | `model`, `engine` | the network failed, or answered with an error |
| `download_corrupt` | `model`, `engine` | the bytes are not the ones the catalogue names (SHA-256) |
| `install_failed` | — | unpacking or moving the download into place failed (disk, permissions, an archive without its files) |
| `install_cancelled` | — | the page cancelled the install (its `signal`): not a failure, nothing to show as an error. `install` rejects it with `code: "install-cancelled"` |
| `install_cancel_failed` | `model`, `engine`, `code` | the page cancelled after the download had ended and removing it failed (`code`, the engine's: `model-in-use`, a storage failure): it may still be on disk |
| `model_installing` | `code` (`model-installing`), `model` | `uninstall(model)` while an install of that model is waiting or running: abort it first |
| `model_in_use` | `code` (`model-in-use`), `model` | `uninstall(model)` while the voice call holds a build of it in memory |
| `uninstall_failed` | `code` (the engine's: a storage failure), `model` | removing the model's files failed: some of it may still be on disk |
| `runtime_failed` | `engine` | the engine refused, with a code this app does not map |
| `voice_model_unknown` | `code` (`model-unknown`), `model` | a slot names a model its catalogue does not list for that task |
| `voice_model_unfit` | `code` (`model-unfit`), `model` | a local model with no build that runs on this device |
| `voice_catalog_not_found` | `code` (`catalog-not-found`), `model` | a slot names a catalogue the engine does not have |
| `voice_build_not_found` | `code` (`build-not-found`), `model` | a local slot's `build` is not a build of its model |
| `voice_<code>` | `code` (the engine's: `memory`, `backend-not-in-this-build`, ...), `model` | a local slot's `build` does not run on this device |
| `voice_vad_unavailable` | `code` (`vad-unavailable`) | no local voice activity detector runs on this device |
| `voice_end_of_turn_unavailable` | `code` (`end-of-turn-unavailable`) | `endOfTurn: {kind: "smart"}` while no local model that ends turns runs here |
| `voice_halves_missing` | `code` (`halves-missing`) | settings with neither an `input` nor an `output` half, or an `update` that leaves a call none |
| `voice_<code>` | `code` (the engine's: `credential-missing`, `credential-rejected`, ...), `model`, `detail` (the provider's words) | a slot names a provider's model while that provider lists nothing |
| `catalog_not_found` | `code`, `catalog` | `setCredential`, `testCredential` or `refresh` for a provider the engine does not have |
| `provider_invalid` | `provider` | not a provider id (lowercase letters, digits and dashes) |
| `credentials_unavailable` | — | credential access when the OS store is unavailable or locked |
| `credentials_failed` | `reason` (`too_long`, only for a key longer than the store keeps) | the OS credential store would not keep, remove or read a key |
| `voice_not_started` | `code` (`not-started`) | an `update` of a call the app has not made (its start was refused) |
| `voice_failed` | `code` (the call's: `microphone-denied`, `audio-device-unavailable`, the engine's `model-load-failed`, …, or `stopped`) | the call could not start, or was stopped before it worked; a `preload` that could not load a slot |
| `engine_unavailable` | — | the engine did not start with the app |
| `update_unavailable` | — | `host.updater.restart()` with no update ready, `download()` with none known, or the `updater` command where this copy has no updater |
| `shortcut_invalid` | — | `host.shortcuts.set(action, accelerator)` or `host.muteShortcut.set(accelerator)` with one that is not a shortcut, or that the action cannot be done with (below) |
| `record_timeout` | — | `host.shortcuts.record(action)` heard no key for 15 seconds |
| `shortcut_unsupported` | — | `host.shortcuts.set(action, accelerator)` with a key this system cannot register as itself: the ISO `<>` key (`IntlBackslash`) everywhere, and `NumpadEqual` and `NumpadEnter` on Windows and Linux (Windows would register E and Enter in their place). The accelerator is not kept |
| `bad_request` | — | a malformed call, or a caller other than the room window's own page: a bug in the caller |
| `internal` | — | something inside the app failed |

## The voice call

The app runs the voice host itself: sidevoice-voice (`sidevoice/sidevoice-voice`) with the device's own
microphone and speaker (cpal) and Sonora's echo canceller (pure Rust) between them, so the shared output cancels its echo
(`desktop/tauri/src/voice.rs`; sidevoice/sidevoice-core#89). sidevoice-voice names no model and depends on no engine:
the app fills its interfaces (voice activity, transcriber, speaker, end of turn) with the engine's models
(`shared/core/src/voice/models.rs`). The room window's page is then never granted the microphone
(the room window's permission handler denies every request, `src/lib.rs`) and runs no model: it keeps the room. Each call knows nothing of the room: the page keeps one call per conversation, routes the shared microphone to one call, tags each call's events with its own destination, and has each call say what the room sends through a handle that tells how it went. Where the app does not run it, `host.voice` is absent and the page runs the call
itself over `@sidevoice/voice` in the webview, the room window granting it the microphone: the page pinned now
(`web.pin.json`) cannot load those modules until they are on npm, so on Windows and Linux there is no voice yet.

### The seam

`window.__sidevoiceHost.host.voice` implements `VoiceHost`, the page's voice seam, defined once in sidevoice-voice:
[`js/voice-host.d.ts`](https://github.com/sidevoice/sidevoice-voice/blob/main/js/voice-host.d.ts) in
`@sidevoice/voice` (sidevoice/sidevoice-voice#6), with the types it carries (`VoiceSettings`, `VoiceHostError`,
and `js/voice-events.d.ts`'s `VoiceTurnEvent`, `VoiceCallState`, `VoiceSaying`, `VoiceSayOutcome`, `VoiceTake`) and what every
implementation promises
(that package's README, "The voice seam a page drives"). On the web the same package's `createVoiceHost(source)`
implements it over the call in the page, with the models the page's `source` loads (sidevoice-web's adapter over its
engine); the page does `host.voice ?? createVoiceHost(source)` and uses nothing else of either. It is not restated
here: a change is made there, and both sides follow.

The app reads the settings again in Rust (`shared/core/src/voice.rs`, strictly), so the schema exists twice until
sidevoice-voice#38 is evaluated. `cargo xtask voice-contract` is what notices drift: it reads `VoiceSettings` and
`VoiceSettingsChange` against `js/voice-host.d.ts` of the sidevoice-voice release the pinned web depends on
(`apps/web/package.json` at the tag `web.pin.json` names; the app is built with another), member by member, value by value and variant
by variant, both ways (`shared/core/tests/voice_settings_contract.rs`). Where Rust is stricter than the contract, the
test states it.

What is this app's own:

- `start(settings, {take?})` takes the seam's settings, each slot a model of a catalogue: `input` (absent or `null`: no
  microphone, no detector, no transcriber) with `stt: {catalog, model, language?, build?}`, `endOfTurn`
  (`{kind: "silence", ms?}`, which loads no end-of-turn model, or `{kind: "smart", model?: {catalog, model}}`),
  `patience` and the turn's numbers (`listening_bar: {quiet, playing}`, `barge_in_min_speech`, `barge_in_window`,
  `vad_confidence`, `speech_start_ms`, `pre_roll_ms`); `output` (absent or `null`: no speaker model, nothing played)
  with `tts: {catalog, model, build?}`, `voice`, `speed`, `fade_ms` and `language`; and `audio_grace_ms` and
  `idle_unload_minutes`; at least one half, else it throws a `TypeError`, and any other key is refused
  (`shared/core/src/voice.rs`). The turn's numbers and `audio_grace_ms` reach sidevoice-voice's configuration as they are: it checks
  their ranges (`js/voice-host.d.ts`) and takes its own default for one absent. `fade_ms` (0 to 1000) is checked but
  not applied: the native speaker's fade is sidevoice-voice's fixed 30 ms. A slot is loaded as
  `engine.catalog(catalog).load(model)`, which picks the build, or, for a local model with a `build` (Settings, "How it
  runs"; an empty one names none), as that build (`engine.load(model, build)`): once the model is found and runs here
  (else `model-unknown`, `model-unfit`), the build must be one of its builds (`build-not-found`) and run here (else the
  engine's code for why not, `memory`, ...). A provider's model has no builds, and a `build` named for one is not looked
  at, as on the web. The app adds the voice activity detector, only for an input half (the local catalogue's, family
  `silero-vad`, else another local `vad` that runs), and, for `smart`, the local model that ends turns `model` names
  when it runs here, else (as on the web) the first that does. The call is made and answers at once; it loads **only the
  slots its halves use**, each on its own and all at once, opens the speaker and, with an input half, the microphone,
  and listens. Its `ready` resolves at the call's first state that is not idle (`off` for a call without an input
  half), once the page has that state; it rejects with the app's keyed refusals (above), each with the `code` the
  page translates (`model-unknown`, `model-unfit`, `catalog-not-found`, `build-not-found`, `vad-unavailable`,
  `end-of-turn-unavailable`, or the engine's own with the provider's `detail`), with `{key: "voice_failed", code,
  message}` with the call's code (a model that cannot load, `microphone-denied`, ...), or with `{code: "stopped"}`
  when `stop` came first. A call without an input half opens no microphone, so a blocked one cannot fail it, and its
  `say` plays; a call without an output half loads no speaker, and its `say` is `not-played` (`failed`,
  `output-missing`).
- `update(change)` changes the call while it runs, without restarting it: a half that is absent from `change`
  stays, `null` removes it, settings replace it or add it (`audio_grace_ms` and `idle_unload_minutes` too). A
  half whose slots keep their models keeps what it loaded, other models load while the call goes on as it was,
  and each half's change takes effect at its safe point: the input half's at the next turn, the output half's
  at the next utterance, never cutting what plays; an input half added opens the microphone, one removed closes
  it. Changes are made in the order they were asked. It resolves once the change is accepted, not applied; it
  rejects, changing nothing, with the app's keyed refusals for a model it cannot make or `voice_halves_missing`
  for a change that leaves no half. A model that cannot load later is an `onError` of the call with its code,
  and its half stays as it was. A microphone that is lost or denied leaves the call with its output half only
  (`listening: "off"`), and `update({input})` adds it back; without an output half the call stops.
- `preload(settings)` loads the models a `start` of the same settings would, ahead of a call: the same slots (an absent half
  loads none of its own, `silence` no end-of-turn model), once for a model already loaded or loading, and opens no
  microphone and no speaker. They are held like a stopped call's: a call that starts on the same models meanwhile takes
  them without loading, and they are let go `idle_unload_minutes` (10 by default) after the end of the load. It resolves
  once every slot is loaded; it rejects as `ready` does for a slot that cannot load, what else loaded staying loaded.
- **Models are shared.** The app holds a loaded model once for every call and preload that holds it (weakly: a model
  nobody holds is let go), so a transcription try followed by a call loads the transcriber and the detector once, and
  a voice try followed by a call loads the speaker once. A stopped call keeps what it loaded for its
  `idle_unload_minutes` (10 by default; 0: it lets go at once), so a call that starts after it on the same models does
  not load them again.
- `stop()` ends the call: it stops it, resolves once the idle state that answers the stop has reached the page, after
  the take and the end of an open turn, and once every saying under way has its outcome, then releases only that
  call's lane and delivers nothing more. Stopping one call leaves the other calls and shared devices running; the
  final stopped lane closes the physical microphone and speaker. A restart is a new `start`. A second `stop()` answers
  the first's promise.
- `mute(muted)` and `cancelInput()` return nothing and never reject, as in a browser. A call keeps its mute from its
  creation: one asked right after `start` applies to the call from its first frame. A muted call hears silence; an
  open turn then ends only as silence ends it (its ordinary patience).
- `endInput()` closes the call's open turn now with what was captured so far (sidevoice-voice `endInput`): it is
  transcribed and told like any turn (`finished`, or `cancelled` with `merged` when a turn opening within the merge
  window joins it). It resolves once the turn is closed, not transcribed, and never rejects: with nothing to close (the
  call not made yet, no open turn, the call stopped or stopping) it resolves at once. It does not mute, nor touch the
  playback or how later turns end. It is asked in order with `mute`.
- The host has `start`, `preload`, `routeInput`, `audioDevices`, `setAudioDevices`, and `onAudioDevices`. Every
  `VoiceCallHost` has `id`, `ready`, `update`, `stop`, `say`, `mute`, `cancelInput`, `endInput`, `onTurn`, `onState`,
  `onLevel`, `onPlaybackLevel`, `onError`, and `onTake`. `routeInput(call | null)` acknowledges a next-frame switch; the other
  started calls receive silence.
- `onPlaybackLevel(listener)` receives a bare number from 0 to 1, just as `onLevel` does for the microphone: RMS of
  the samples actually rendered by the speaker, after fade and gain, smoothed on the voice detector's windows
  (normally 512 samples at 16 kHz, 32 ms). It continues while the microphone is muted. Silence and the end of
  playback deliver exact `0`, including after cancellation, failure and stop; stop sends zero before the terminal
  state or error. The voice module drops stale frames across stop/start and device replacement. Each subscription
  hears only later events, survives stop/start, isolates listener exceptions and returns an idempotent unsubscribe
  function that removes only that listener. Reload stops the call and discards the page's old subscriptions.
  The web UI feature-detects this method and wraps its bare number in its own
  `{threadId, level, receivedAt}` record for `window.sidevoiceUI.playbackLevel`; that record is not a bridge event.
- A try's take (sidevoice-web's contract gap #40): `start(settings, {take: true})` has the call keep what the microphone
  gives from the moment it listens until that listening ends, at most two minutes, in memory; `onTake` gets it then as
  `VoiceTake` (`{sampleRate, samples: Float32Array, started_at, ended_at, turns}`), before the error that ended the
  listening, and `stop()` after such a start resolves only once it was handed over (at the idle state that answers
  the stop, which the take comes before). A start with no take records nothing. The app keeps no copy.
- The audio devices are the system's (cpal's, each id cpal's device id), chosen through sidevoice-voice's
  `NativeDevices`; `outputSelectable` is what sidevoice-voice reports for the OS (`true` on every desktop one). A call
  that runs switches its microphone at once and its speaker once what it is playing has ended. `setAudioDevices`
  rejects `{key: "voice_audio_device_unknown", code: "audio-device-unknown"}` for an id the system does not list. The
  system tells of no change, so from the first `audioDevices` or `setAudioDevices` the app lists the devices every 2 s
  and tells `onAudioDevices` each change (other devices, another choice, or a chosen one that went away, said once as
  `lost` and replaced by the default).
- On a phone whose system routes the microphone (iOS), the microphones are the audio session's own: `inputs` lists
  `AVAudioSession.availableInputs` (id: the port's `UID`, label: its `portName`: the phone's microphone, a car's hands-free,
  AirPods), `input` is the session's preferred input, and choosing one is `setPreferredInput` (`""`/`null`: no preference, the
  system's). A choice of an input the session does not offer is `audio-device-unknown`. An input that goes away while chosen is said once as
  `lost.input`, as for any device, and the preference is cleared; a preference the system drops while the input is still offered
  is simply not reported (no `lost`). Nothing of the session's category, mode or options changes (the call stays a call: desktop#466). The speakers stay the
  voice's list, `outputSelectable` is still the voice's report (`false` on iOS): see `host.audioRoute` for the output.
- A page that loads anew has no old calls or lanes: each is stopped and, like any stopped call, keeps its models for its
  idle period.

### How it travels

- Page → app (as `plugin:sidevoice-shared-tauri|<command>`): first `voice_events {document,events}` (once per page: it gives the app a
  channel for the events below and answers the page's number, the `page` that every command below carries; `document` is the
  page's own start time, `performance.timeOrigin`, so that a request of a page that was replaced and reached the app after
  the new page's is refused `page_stale` and takes nothing from it), then `voice_create_call {key}` (the lane, so the microphone may be routed to the call before it works),
  `voice_route_input {key?}`, then per-call `voice_start {key,settings,take?}` (the call, asked to start: it answers
  once made, or refuses the settings), `voice_ready {key}` (answers once the call works), `voice_update {key,change}`,
  `voice_stop {key}` (answers `true` once the page has what the stop ends, `false` at once when no call was made),
  `voice_dispose_call {key}` (releases the lane; the models stay for their idle minutes), `voice_say
  {key,sayKey,text,language?}`, `voice_cancel_say {key,sayKey}`, `voice_mute {key,muted}`, `voice_cancel_input {key}`,
  and `voice_end_input {key}` (answers once the turn is closed). The bridge's `stop()` is `voice_stop` then
  `voice_dispose_call`.
  The shared commands are `voice_preload {settings}`, `voice_audio_devices` and `voice_set_audio_devices {choice}`.
  The room window capability grants only these fixed commands, and each checks the current page.
- App → page: over the channel the page opened with `voice_events`, in the order the app made them (the bridge hands them to
  `window.__sidevoiceHost.voiceEvent(event)`), `{key,type,data}`. Only the current page has one that is sent to: what the
  app would tell a page it has replaced is not sent, and a call of the old page is stopped and released.
  `key` is the immutable call ID captured before asynchronous native forwarding. `type` is
  `turn`, `state`, `level`, `playback-level`, `error`, `take`, or `say`.
  The meters go only when the page would draw them differently (`shared/core` `voice::meters`): `level` when its whole percent
  changes, `playback-level` every time it sounds and once for each silence (the first `0`, not the ones after it).
  The voice publishes both once per detector window, silence included, about 60 events a second (desktop#149).
  `say` uses `{key,type:"say",data:{key:sayKey,event}}`; its last event is `done` with the terminal outcome.
  Device changes use `{type:"devices",data}` and have no call key. Take samples are base64 on the native
  wire and become `Float32Array` in the bridge.
- A turn's `started`, `finished`, and `cancelled` retain their voice fields and order within their
  source call. The native bridge never reads the current route when forwarding them. The page attaches its
  conversation destination and captured binding to that call's events, including a delayed `started` that
  arrives after another call becomes routed. STT and merge state stay with the source call; silence to an
  unrouted call ends an open turn only under its normal VAD and patience rules. A quick return can continue
  that call's turn. No app destination is added to voice's event type.
- Rust serializes `StopReason` inside a `reason` object; the JS bridge flattens both saying `done`
  and `outcome` to `{status:"heard"}`,
  `{status:"heard-up-to",heard_chars,reason:"barge-in"|"cancelled"|"stopped"}`, or
  `{status:"not-played",reason:"barge-in"|"cancelled"|"stopped"}`. Failure carries
  `reason:"failed",code`. A `cancel` follows its `voice_say` request. The handle's `done`/`outcome`
  is the sole physical terminal report, including a barge-in cut. The web layer owns reply hearing,
  skip policy, and core publication IDs.
- `voice_mute {key,muted:true}` feeds that call silence without muting its speaker.
  The app mirrors a global user mute to all calls. Native output from every call is mixed once before
  the single AEC reference. Each call's playback level reflects only its own rendered samples; a device
  failure is sent to each affected call.
- Keys: `host.engine.setCredential` writes the OS credential store (`shared/core/src/platform/credentials.rs`, in the namespace the app passes), and the engine reads it
  when a provider is listed, or its model loaded or called. `host.engine.testCredential` writes nothing: its key goes
  only to a trial engine of its own.

## The machine requests

`window.__sidevoiceHost.host.machines` sends what the page asks of a paired machine besides the call: pairing, its state,
its conversations, its settings. The page does not `fetch` a machine: a browser's request cannot be told to accept one key
and no other, and a machine's own address has no certificate an authority vouches for. This computer's own core
(`http://127.0.0.1`, at the address the app gives for the launch) is the exception: nothing is on the way, and the page asks
it itself.

`request({url, machine, method, headers, body, timeout}, signal?)`: `machine` is the paired machine's fingerprint (the
SHA-256 of its public key, from the pairing or its code), `headers` `[[name, value]]`, `body` text, `timeout` in
milliseconds (at most 60 s). It answers `{status, headers, body}` whatever the status, a redirect included: none is
followed. It rejects with a `key` when nothing came back:

| `key` | Why |
|---|---|
| `machine_address` | nothing may be sent there: not `https`, this computer, or a machine's own address and no fingerprint |
| `machine_unreachable` | nobody answered |
| `machine_untrusted` | something answered and could not prove it is the machine |
| `machine_uncertified` | a public name answered with a certificate the system does not trust: perhaps the machine itself, which has none for a name |
| `machine_unencrypted` | something answered without encryption: a Sidevoice from before it had any, or something in between |
| `machine_timeout` | no answer in the time given |
| `machine_interrupted` | the answer broke off, or passed what the app takes (16 MB) |
| `machine_cancelled` | the page's `signal` gave it up |

**Which address is trusted how** (`shared/core/src/platform/net.rs`, one rule for the requests and the call's link, read
from the address alone, before anything is connected):

| Address | What it must prove |
|---|---|
| loopback (`127.0.0.0/8`, `::1`, `localhost`) with `machine` null, for the call's link alone | nothing: it is this computer's own core, and the only place anything goes plain |
| an IP address, loopback included (a tunnel to the machine); a name without a dot; a name under `.local`, `.localhost`, `.lan`, `.home`, `.internal`, `.localdomain`, `.home.arpa` | TLS 1.3, and that it holds the paired machine's key: its certificate's key has the pairing's fingerprint **and** signed this handshake. The certificate's names, dates and issuer say nothing and are not read |
| any other name | a certificate the system trusts for it, as for any site: it is somebody's server in front of the machine, a proxy of the person's own, and it reads what passes. The page says so |

Nothing is sent before the proof, every connection proves it again (no TLS session is resumed), and a failure is an answer
for the person, never a reason to try another way. TLS is rustls on every system (`platform/net/bundled.rs`); each
system's file (`platform/net/<os>.rs`) is where one with its own would answer instead. Its tests are
`platform/net/tests.rs`.

**What keeps a missed request from leaving in the clear**: the page's security policy (`security.csp` in both
`tauri.conf.json`) lets it connect to the app and, on the desktop, to this computer; Android's network security config
and iOS's App Transport Security refuse plain http under it (docs/MOBILE.md). A `fetch` to a machine then fails, whatever
its scheme. `test/plain-http.test.mjs` holds the four settings.

Commands (`plugin:sidevoice-shared-tauri|<command>`, each with the page's number, ACL.md): `machine_request {page, key,
request}` and `machine_cancel {page, key}`. The app adds the asking page's `Origin`, which the core reads as it does a
browser's. Nothing of a request is logged.

## The call link

`window.__sidevoiceHost.host.callLink` is the call's link to the room: the websocket the call speaks the core's call
protocol over (sidevoice-core `server/call`), opened, kept and read by the app instead of the page. Every app offers
it (the desktop and the phone alike). The page never opens its own call socket where it is offered; in a browser the
page keeps its own websocket. The seam is sidevoice-web's `CallLink` (`apps/web/src/host/types.ts`): `open(url,
protocols, machine)` (`machine`: the paired machine's fingerprint, or null for this computer's own core) answers a socket with the part of a
browser's `WebSocket` the call uses (`readyState` and its numbers,
`send`, `close`, `onopen`, `onmessage`, `onerror`, `onclose`), so the page drives the app's link exactly as it drives
a browser's socket, and the core sees the same protocol from either.

Why: a phone freezes the page's script when its screen locks or another app is in front, while the app (its native
audio) keeps running. A link held by the page then answers nothing; the room parks the call after 30 s of silence and
ends it after its resume window (briefs: native call link, N1–N5). Held by the app:

- **The keepalive is the app's.** The room's `voice-ping` is answered by the app with `voice-pong` (for the session the
  ping names, else the one the room's last `voice-session` named) and never reaches the page.
- **What the room sends is kept.** Every other text frame is numbered (`index`, from 1), kept (the last 512, within 16
  MB, as the room keeps them for a resume) and sent to the page over the link's channel, which hands each event as it
  comes (`transport.channel(…, {ordered: false})`): the frames' own indices are the one place a gap is seen, so a
  message lost on the way never stalls the ones after it. A page that runs again (`visibilitychange` to visible,
  `pageshow`, `focus`), and a page that sees a gap in the indices, asks for what came after the last index it read
  (`call_link_since`, which says `last`, the newest index the app got): what the app sent while the page was frozen may
  not have reached it. The bridge reads each index once, so the page reads each frame once and in order, and asks again
  if a newer index came while it was asking.
- **What the app no longer holds is a drop.** When more frames went by than the app keeps (the first it holds is past
  the next the page needs), the page cannot read them in order any more: the bridge forgets the link (the app closes it
  with 1001, so the room parks the call) and the page reads an abnormal close (1006), so it resumes the call against the
  room with its resume ticket, as after a dropped socket. It is never asked for again.
- **Liveness is the app's.** The app pings the room (a protocol ping) every 15 s; a room that answers nothing within
  10 s (a network gone without a word, a NAT that forgot the socket) ends the link as an abnormal close (1006, not
  clean), so the page resumes against the room.
- **The end is kept** with the frames (`{code, reason, wasClean}`, its event with `last`) until the page has read it
  (`call_link_forget`); the page reads any frame it missed before the end.
- **A replaced page's links go away, not hang up.** When the room window's page is replaced (`page_changed`) its links
  are closed with 1001, so the room parks their calls and the new page takes them back with its resume ticket; a
  hang-up (1000) is only ever the page's own `close(1000)`. Forgetting a link that is still open closes it with 1001
  too, and quitting closes every link the same way. On iOS, the system ending the web view's content process ends the
  page the same way (mobile `page_gone`, as a page load does): a link must not go on answering the room's keepalive for
  a page that is gone.

What the page reads of a socket is what it reads of a browser's: `onopen`, then `onmessage` per frame, then `onclose`
(`onerror` before an abnormal close). A send before the socket opens throws `InvalidStateError`; sends after `close()`
are let go; sends and the close reach the room in the order asked. `close(code, reason)` is checked as a browser checks
it: a code is 1000 or 3000–4999 (else `InvalidAccessError`), a reason at most 123 bytes of UTF-8 (else `SyntaxError`);
`close()` with neither sends a close frame without a code (the room reads 1005 and parks the call, as when a browser's
page unloads), and a reason without a code is 1000. The device's token travels in its subprotocols, so the other end proves itself first, by the
rule of "The machine requests" (above): `ws://` opens only to this computer's own core (`machine` null: every core lists `http://127.0.0.1` in its codes, and another
machine's is not this computer), and `wss://` to a machine that holds the paired
key, or to a public name the system trusts (rustls-platform-verifier, set up on Android by the mobile app, `platform/tls`).
The socket carries the asking page's `Origin`, as its own websocket would (`tauri://localhost`, `http://tauri.localhost`: the local
host's proxy refuses an upgrade without an app origin, so a link without one never reached this computer's core), and the page's language as `Accept-Language`
(the room's close reasons are worded in it). Nothing the link carries is logged: only that it opened and how it
closed (its code).

Commands (`plugin:sidevoice-shared-tauri|<command>`, each with the page's number, ACL.md): `call_link_open {page, key,
url, machine?, protocols, language?, events}` (`url` `wss://`, or `ws://` to this computer, else `call_link_url` /
`call_link_insecure`; answers at once, the link tells over `events` `{type: "open"}`, `{type: "message", index, data}`,
`{type: "error"}` and `{type: "close", code, reason, wasClean, last}`), `call_link_send {page, key, text}`
(`call_link_not_open` before it opened), `call_link_close {page, key, code?, reason?}` (neither: a codeless close;
`call_link_close_code`, `call_link_close_reason` as above), `call_link_since {page, key, after}` (answers `{readyState,
frames: [{index, data}], last, close}`) and `call_link_forget {page, key}` (1001 if still open). A key the page does not
own is `call_link_unknown`; of the refusals, only `page_stale` makes the bridge ask the page's number again. The link itself is
`shared/core/src/call_link.rs` (unit-tested against a stand-in room: the subprotocols, the order of sends, the
keepalive, the catch-up, the closes), its commands `shared/core/src/app/call_link.rs` and
`shared/tauri/src/call_link.rs`, and the page's side `shared/tauri/js/members.js` `callLink()` (`test/members.test.mjs`).

Not done yet:

- While the page is frozen, the app keeps the call and what the room says, but does not speak the replies itself, send
  the turns the person says, or feed the Live Activity from the link: those are still the page's, done when it runs
  again. Whether to move that native is a decision still open (sidevoice-desktop#551).
- The app's socket and its requests are not the browser's network stack: the socket is plain Tokio TCP, so it does not use the system's HTTP
  proxy or PAC settings, does not race IPv6 and IPv4 addresses (no happy eyeballs: it tries the resolver's addresses
  one after another, each until it fails), and does not trigger VPN on demand rules that only a system networking API (`NSURLSession`,
  `Network.framework`) triggers. A core reached only through one of those works in the browser and not in the app's
  link.

## The message overlay

Some of the web's texts are true in a browser and wrong in an app: the speaker row says "This browser plays through the
system's speaker", and a phone has no browser and chooses its output from Control Center. The page does not ask which system
it runs on and has no member per text: `host.messages(language)` answers the app's table of web catalogue keys to its own
text, for that exact language tag (`{}` where it has none), and the web's translator applies it over its catalogue (the exact
tag, then the primary subtag, then the catalogue, then English; sidevoice-web's `apps/web/src/i18n/translator.ts`). The
catalogue keeps the browser's words.

The tables are files next to the crate that injects them, one JSON object per language, with `en` required and every language
the web offers present (`messages::LANGUAGES`): `shared/tauri/i18n/<language>.json` for what every app words the same way
(the screen cannot be kept on here; the system refused something the call's voice needs), and `mobile/tauri/i18n/<os>/<language>.json`
for a phone, per OS (the speaker). The app's own come over the shared ones (`messages::tables`) and are injected as
`__SIDEVOICE_MESSAGES__`. `test/messages.test.mjs` fails, naming the key, when an overlay key is not one the pinned web's
catalogues carry (`web.pin.json`): a web key that is renamed cannot silently stop applying.

The microphone's help (`host.microphone.help`) could move to this overlay later, as the keys of the web's own help; it is not
migrated.

## The microphone permission

`window.__sidevoiceHost.host.microphone` is the app's own microphone access, on every OS (the system's answer, never
the webview's: no `getUserMedia` is opened to read it). The app runs the voice call (`host.voice`), so the room
page is never granted `getUserMedia`: it can neither trigger the OS's microphone prompt (macOS: TCC) nor read its answer;
the web's first-run setup asks early through this rather than at the first call.

```ts
interface MicrophonePermission {
  state(): Promise<"prompt" | "granted" | "denied" | "missing">;
  request(): Promise<"granted" | "denied" | "missing">;
  openSettings?(): Promise<void>;
  onChange(listener: () => void): () => void;
  help(language: string): { steps: string[]; openSettings?: string };
}
```

- `state()`: never prompts, and reads the system afresh each time. A denial stands whatever is plugged in; otherwise
  no audio input device is `"missing"`. A system that does not answer (below) rejects with `internal`; the bridge has
  no extra state string for it, and it is never a grant.
- `request()`: macOS, iOS and Android have a prompt. On macOS and iOS `AVCaptureDevice.requestAccess(for: .audio)` asks the
  first time (with `NSMicrophoneUsageDescription`, `desktop/tauri/packaging/macos/Info.plist`), afterwards it answers at once
  with the stored answer. On Android it is the `RECORD_AUDIO` runtime permission (below). On Windows and Linux it is
  `state()`: there is nothing to ask.
- `onChange(listener)`: `listener()` whenever `state()` changes, so on a permission change and on a microphone plugged
  in or out; the page reads `state()` again. Polled every 2 s while anyone listens; returns `stop`.
- `openSettings()`: only where the OS has a microphone privacy page (macOS, Windows, iOS and Android; absent on Linux, which
  has none). It opens a fixed URL through
  `tauri-plugin-opener` (Rust API; on Android, an intent the plugin's Kotlin class sends, below) and accepts no URL or program from the page; no generic opener permission is granted to JavaScript, and the plugin's automatic link interception is disabled.
  Opening it says nothing about access. The page detects it by presence.
- `help(language)`: how to allow a blocked microphone on this system, in the page's language (a BCP 47 tag; the app
  answers in its primary language, `es` for `es-419`, and in English where it has no words), which the page shows as it
  is: `steps` is one line (the first is the answer, a second would come beneath it), and `openSettings` is the label of
  the button that opens the system's settings, named as that system names them ("Open Windows Settings"), present
  exactly where `openSettings()` is. It answers at once: the script holds the words of every language the app has,
  worded by Rust from the native catalogue (`desktop/core/i18n/<language>.json`, `microphone.help_<os>` and
  `microphone.open_settings*`; which keys this OS uses is `platform::host`'s). The catalogue has the eleven languages the web offers, so a
  page in a language outside those shows these texts in English: the app translates its own help, the web no longer does.
- A refusal rejects `{key, message}`: `bad_request` for a malformed call or another caller, `internal` when the system
  does not answer or Settings does not open.
- Command behind it: `microphone {action}`, `action` `state`, `request` or `open-settings` (`shared/tauri/src/microphone.rs`, invoked as `plugin:sidevoice-shared-tauri|microphone`).
  Granted to the room window (`capabilities/room.json`); it re-checks that the caller is the current room window on the
  app's own page.

Per OS (`shared/tauri/src/platform/microphone.rs`; the rule every OS shares is one function there: a denial beats a missing
device, a missing device beats everything else, and a grant needs a readable device list):

- **macOS:** `AVCaptureDevice.authorizationStatus(for: .audio)`: not determined → `"prompt"`, authorized → `"granted"`,
  denied or restricted → `"denied"`; no `AVCaptureDevice.default(for: .audio)` → `"missing"`. Settings:
  `x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone`.
- **iOS:** the same `AVCaptureDevice` calls as macOS (`platform/microphone/apple.rs`, shared by both), with the app's
  `NSMicrophoneUsageDescription` (`mobile/tauri/Info.ios.plist`). Settings: `app-settings:` (the app's own page).
- **Android:** the `RECORD_AUDIO` runtime permission, asked by a Kotlin class of the plugin (`shared/tauri/android`,
  `MicrophonePlugin`), through Tauri's `checkPermissions` and `requestPermissions` commands, which also remember a refusal
  for good: not asked yet, or refused once → `"prompt"`, granted → `"granted"`, refused for good → `"denied"`. The class's
  library manifest declares the permission, which the app's merged manifest then has; without that declaration the system
  refuses without a prompt. The Rust side holds the loaded class from the plugin's setup on. Settings: the app's own
  details page (`Settings.ACTION_APPLICATION_DETAILS_SETTINGS` with `package:<id>`), where a refusal for good is undone;
  the class sends that intent itself (`openSettings`), because the opener plugin only sends an `ACTION_VIEW` of a URI.
- **Windows:** the registry privacy policy, read with `winreg` (no writes): the machine switch
  (`HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone`) and this user's
  desktop-app switch (`HKCU\…\microphone\NonPackaged`), value `Value`. Sidevoice is an unpackaged NSIS executable, so
  the packaged-app AppCapability API does not apply and the Store-app switch and per-executable timestamps are not read.
  `Deny` in either is `"denied"`. A missing key or value counts as allowed: Windows' default for desktop apps is allow,
  and no key exists until the person first opens that page. A value or key this code cannot interpret is unavailable
  (a rejection), never a grant. Then the device check below. Settings: `ms-settings:privacy-microphone`. Unpackaged desktop
  apps have no consent prompt, so `request()` is `state()`.
- **Linux:** no consent prompt, no privacy page, no desktop permission: granted when an input device exists, else
  `"missing"`.
- **Device presence (Windows, Linux):** `cpal` (WASAPI active capture endpoints; ALSA PCM hints, which include the
  PipeWire/Pulse ALSA plugins where installed) lists the input devices; no stream is opened. A listing that fails is not
  an empty one: it is unavailable. On iOS cpal lists one `default` input (the route follows the audio session), and on
  Android the devices `AudioManager` reports (through `ndk-context`, which Tauri initialises).

## Links outside the app

No member of `host`: the page uses a plain link with `target="_blank"` and the app does the rest. The app refuses
a navigation outside its own pages and every new window, and hands an `https` one to the system, by the one function both apps
call (`shared/tauri/src/links.rs`, `open_outside`), through `tauri-plugin-opener`'s Rust API. The system opens it in the default
browser, or in another app that claims that domain. The page is granted no opener command, and the plugin's script that
intercepts links is off in both apps.

- Only `https`, and never an address with a user name or a password in it. Anything else (`http`, `mailto:`, a file, another
  app's scheme) goes nowhere, and the log says so with its scheme alone (`other` for an unusual one).
- With the versions pinned (Tauri 2.12, wry 0.57), a `target="_blank"` link reaches the app as a navigation on macOS, iOS and
  Android (`on_navigation`, which refuses it, so no window is asked for) and as a new window on Windows and Linux
  (`on_new_window`, always denied; not set on macOS, and Tauri does not have it on a phone).
- Neither callback says whether a person pressed the link or the page's script went there: a page that navigates by itself to an
  `https` address opens the browser too. The bundled interface does not.
- The interface must not embed outside pages in an `iframe`: on some systems loading one is a navigation too, and would open the
  browser without a tap.
- The call controls' windows (the card, the transcript) do not open links: theirs still go nowhere.

## The shortcuts

The global shortcuts, the headset's press and the page's way of recording a key (docs/SHORTCUTS.md), set from the web's
Settings › Shortcuts. `host.shortcuts` is always there on the desktop; `host.muteShortcut`, the older seam of the mute
shortcut alone, stays as a thin view of it, so a page that has only that keeps working.

```ts
type ShortcutAction = "mute" | "holdToTalk" | "oneTurn";   // oneTurn: "Say one thing"
interface ShortcutsBridge {
  get(): Promise<ShortcutsStatus>;
  set(action: ShortcutAction, accelerator: string | null): Promise<GlobalShortcut>;   // null: none
  restore?(action: ShortcutAction): Promise<GlobalShortcut>;              // back to this system's default, as if never chosen
  subscribe?(listener: (status: ShortcutsStatus) => void): () => void;
  request?(permission?: "inputMonitoring"): Promise<ShortcutsStatus>;     // the person's own Allow
  setHeadset?(change: Partial<HeadsetStatus>): Promise<ShortcutsStatus>;
  record?(action: ShortcutAction, onHint?: (hint: RecordHint) => void): Promise<string | null>;   // only where the app captures keys itself
}
type RecordHint = "leftModifier" | "loneModifier";   // why a key just pressed was not taken; the recording goes on
interface ShortcutsStatus {
  shortcuts: Partial<Record<ShortcutAction, GlobalShortcut>>;   // the global shortcuts the host offers, by action; an action it does not offer is absent, `{}`: none (the phone)
  permission: { kind: "inputMonitoring"; state: "granted" | "notAsked" | "denied" } | null;
  headset: HeadsetStatus | null;                                          // null: no headset path the app owns
  inApp?: boolean;                                                         // false: the host has no keys of the page's own to offer (the phone); absent: it has, as before
}
interface GlobalShortcut {
  accelerator: string | null;   // as the app keeps it: "Ctrl+Alt+Shift+M", "Fn:hold"; null when there is none
  label: string | null;         // as this system writes it: "⌃⌥M" on macOS, "Ctrl+Alt+Shift+M" elsewhere
  state: "on" | "off" | "refused" | "needsPermission" | "unavailable";
  alternatives: string[];       // refused: accelerators the system takes and nothing of ours holds (set one as it is)
  voiceOver: boolean;           // macOS: VoiceOver is on and the shortcut holds Control and Option together
  layoutBound: boolean;         // Linux (X11): the key registers by the character the layout types on it, so under a non-US layout it may be another key, or none
  managedBySystem: boolean;     // always false here: the keys are the app's (a Wayland portal's would be true)
  isDefault: boolean;           // never chosen (or restored): it follows this system's default, and moves with it
  default: string | null;       // this system's default accelerator for the action; null: it has none
  refusal: { reason: "duplicate"; action: ShortcutAction }   // state "refused": another Sidevoice action holds these keys
         | { reason: "taken" }                               // ... or the system, or another app, does
         | null;                                             // any other state
}
interface HeadsetStatus {
  press: "mute" | "oneTurn" | "skip" | "none";
  doublePress: "mute" | "oneTurn" | "skip" | "none" | null;   // the system's next track; null: this path cannot send one (not on macOS)
  outsideCall: "leave" | "join";                               // "leave" (always, today)
  managedBySystem?: boolean;                                            // true: the system's call holds the headset (Android's Telecom): the system mutes, and the page shows the rows read-only
  actions?: { press?: HeadsetPress[]; doublePress?: HeadsetPress[] };   // what each press can do here; absent (or a press absent from it): every action
}
type HeadsetPress = "mute" | "oneTurn" | "skip" | "none";
interface MuteShortcutBridge {   // host.muteShortcut: shortcuts.mute
  get(): Promise<GlobalShortcut>;
  set(accelerator: string | null): Promise<GlobalShortcut>;
  subscribe?(listener: (shortcut: GlobalShortcut) => void): () => void;
}
```

- **An accelerator** is keys pressed together, or a single key with how it is pressed.
  - Keys together are the web's form as it is: `+`-separated, any case, one or more of the modifiers `Cmd`/`Command`,
    `Ctrl`/`Control`, `Alt`/`Option`, `Shift`, then one key, named by the physical key and never by the character it types: `M`, `7`, `F5`, `Space`, `ArrowUp`, the
    main row's punctuation (`Minus`, `Equal`, `Comma`, `Period`, `Slash`, `Backslash`, `Semicolon`, `Quote`, `BracketLeft`, `BracketRight`, `IntlBackslash` (the ISO `<>` key),
    `Backquote`) and the keypad (`NumpadAdd`, `NumpadSubtract`, `NumpadMultiply`, `NumpadDivide`, `NumpadDecimal`, `NumpadEqual`,
    `NumpadEnter`, `Numpad0` to `Numpad9`): the names `global-hotkey` registers, so the keypad's `-` and the main row's are two
    keys and `+` is never a key. Written the old way (`;`, `-`, `+` or `*` alone for the keypad's) they are read as those keys, or an F-key on its own (`F9`). With Shift, a character Shift makes on a US keyboard is read
    as its key (`Ctrl+Shift+?` is Ctrl+Shift+/, `Cmd+Shift++` is Cmd+Shift+=). The app keeps them in one form, modifiers in the order
    `Cmd+Ctrl+Alt+Shift` and the key's first letter upper case (`shift+cmd+m` → `Cmd+Shift+M`; core
    `settings::normalize_shortcut`). `Cmd` is the Command key (Super elsewhere). A key with no modifier that is not an F-key,
    no key or two, a character no key makes (`µ` from Option+M on a Mac, a dead key): `shortcut_invalid`.
  - A single key is `Fn`, `RightAlt`, `RightCommand`, `RightControl`, `RightShift`, or `F1` to `F24` (a Mac has F1 to F20 only), then `:hold`, `:tap`
    or `:double` (`Fn:hold`, `RightControl:double`, `F13:tap`; core `shortcuts::parse`). `hold` is down to up; `tap` is
    down and up within 400 ms with no other key between; `double` is two taps, the second within 400 ms of the first.
  - What each action can be done with: **hold to talk** a combination or a key held (`:hold`); **mute** and **say one thing** a
    combination or a key tapped or double tapped. Any other pair is `shortcut_invalid`.
- `set` answers how the system took it. A refusal is an answer, not a rejection: the accelerator is kept and `state` says
  `refused` (the system would not register it, or the same keys are set for another action: the first of mute, hold to talk and say one thing
  holds them), with `alternatives` for the page to offer. `unavailable` is no global shortcut backend in this session
  (including native Wayland), or a single key the system gives the app no way to hear (Windows and Linux: Fn and the
  modifiers; F-keys work). `needsPermission` is a single key waiting for Input Monitoring. `off` is none set; a rejection
  changes nothing. The accelerator and label stay present, and disabling still returns `off`.
- **Defaults are a state, not a value (`isDefault`, `default`, `restore`).** Every shortcut reports the default this system has for
  it (`default`: mute ⌃⌥M on macOS and Ctrl+Alt+Shift+M elsewhere; hold to talk and say one thing have none, `null`) and whether
  it is on that default (`isDefault`). A shortcut is on its default until a person chooses one: the app keeps that as its own
  state, not as the keys it maps to, so a default that changes later moves only people who never chose. A key the person chose
  is kept as itself and `isDefault` is `false`, even when it equals the default, until `restore(action)` puts the action back on
  the default (`set(action, null)` on an action with no default is the same state: there, cleared and on the default are one thing).
  `set` and `restore` answer the shortcut as `get` would. The choice of a separate `restore` over a value of `set` is that
  nothing a person can type could ever mean "default". A host without `restore` or `isDefault` (an older app) reports none of
  this, and the page falls back to the mute default it knew. The page keeps no table of defaults of its own for a host that reports
  them, and no platform check for them.
- **A refusal says what holds the keys (`refusal`).** `state: "refused"` comes with `refusal`: `{reason: "duplicate", action}` when the keys
  are another Sidevoice action's (the page says "Already used by <that action>"), `{reason: "taken"}` when the system or another app holds
  them. Two actions may share one physical single key (`RightShift`, `F9`) when they use it in different ways; only the same key
  with the same way (`RightShift:double` twice), or the same combination, is a duplicate, and the first of mute, hold to talk and say one
  thing holds it.
- **One key, several ways (timing).** When one physical single key carries more than one of hold, tap and double, the app tells them
  apart by time, and only then; a key with one way acts as it always did.
  - **hold**: down for 200 ms or more; hold to talk starts at that moment, the key still down, and ends when it comes up. A key whose only
    way is hold starts at once.
  - **tap**: let go within 200 ms (400 ms when the key has no hold) with no second press within 400 ms after. With a double on the same key,
    the tap acts when those 400 ms go by; without one, when the key comes up.
  - **double**: a second press within 400 ms of the first one's release, let go within the same limit as a tap; it acts when it comes up,
    and nothing opened on the way (no flash of the microphone). A second press that goes on to be a hold is a hold.
  - Another key pressed while this one is down makes it a modifier of that key: no way acts.
  - At most one action per way of one key (`RightShift:hold` for hold to talk and `RightShift:double` for say one thing coexist; two
    actions on `RightShift:double` do not).
- `permission` is `null` unless a single key is set on a system that listens for them (macOS). With an F-key alone nothing
  is needed and it says `granted`; with Fn or a modifier it is the system's: `notAsked` until the person chooses Allow,
  `denied` after the system did not grant it. Asking is only ever `request()`; reading never asks, and nothing is asked
  at launch. The status is read again when `get` is called, so a permission turned on in System Settings is found.
- `record(action, onHint?)` is there only where the app can hear keys itself with no permission (macOS: a local monitor of the
  app's own windows): it answers the accelerator of the next shortcut (a combination with a modifier or an F-key, or a
  lone Fn or right-hand modifier as the action allows: hold to talk when it is let go, mute once, say one thing once or twice),
  or `null` for Escape. The keys are swallowed meanwhile, and the app's hot keys are let go of so the
  chord being recorded does not fire what it is bound to. A second `record` ends the first with `null`.
  - It waits 15 seconds, then rejects `{key: "record_timeout"}`: the page shows it, it is not a cancel. Waiting holds none of the
    app's worker threads, and a page that goes away ends the recording and gives the keys back.
  - A key the recording cannot take is ignored and the recording goes on; `onHint` says why, once for each press, so the page can show a
    warning: `leftModifier` (macOS: a left-hand ⌘ ⌥ ⌃ ⇧ pressed alone; only the right-hand ones work on their own) or `loneModifier`
    (a modifier or Fn pressed alone where the system gives the app no way to hear one: Windows and Linux). Where there is no
    `record`, the page records itself and ignores a lone modifier the same way, with the same two hints.
- **The page renders what the host reports (`ShortcutsStatus`), and checks no platform.** The global group shows the actions present in `shortcuts`
  (none: no group; a host without `set` offers none, as it could set none), the headset group shows when `headset` is not `null` (its double
  press row when `doublePress` is not `null`), and the keys of the page's own show unless `inApp` is `false`. A host that reports nothing of a group offers none of it; a page that gets `host.muteShortcut`
  alone, or neither, behaves as it did. The mobile app reports `{shortcuts: {}, permission: null, inApp: false, headset}`: the headset's
  rows and nothing else ("The mobile app", below).
- **What each press can do (`headset.actions`)**: the host says, per press, which actions it can be given here; the page offers only those,
  in its own order, and a press with one action is a line saying what it does, not a choice (an iPhone's single press: the system's
  mute). Whether a double press reaches the app at all stays `doublePress` (`null`: no row), and `press`/`doublePress` are what each
  press does here, one of its actions. `setHeadset` refuses `bad_request` an action a press cannot do here, and any double press where
  there is none. A host that reports no `actions` (the desktop; a phone from before it) offers every action for each press, as before.
- `setHeadset({press, doublePress})` is the one writer of the headset's choice, kept with the app's settings. It is offered where the
  app owns the headset's buttons (macOS: `host.presence`): the single press (the system's play/pause, and the AirPods gesture)
  and the double press (the system's next track) do what they say; the double press is `none` until chosen. `outsideCall: "join"` is refused `bad_request`: the app
  leaves the buttons to other apps outside a call.
- Kept with the app's settings (`muteShortcut`, `holdToTalkShortcut`, `oneTurnShortcut`, `headsetPress`, `headsetDoublePress`), set only from the
  page. Each is absent while it is on its default, and the keys as a string (empty: cleared) once chosen. A person still on the old
  mute default (Ctrl+Alt+M) is moved once to this system's (core `shortcuts::migrated_mute`); and once, a stored value equal to this
  system's default becomes absent (`shortcutsDefaultsMigrated`; core `Settings::migrate_shortcuts`).
- What the app suggests when keys are refused (`alternatives`): one for each action, common keys no system shortcut uses: Ctrl+Shift+F9 (mute),
  Ctrl+Shift+F10 (say one thing) and Ctrl+Shift+F11 (hold to talk), the same on every system (docs/SHORTCUTS.md → "What the app offers instead").
- App → page: `window.__sidevoiceHost.shortcutsEvent(status)` (`webview.eval`) whenever the app registers a shortcut (set from the
  page), to `shortcuts.subscribe`'s listeners and, with the mute one, `muteShortcut.subscribe`'s. `voiceOver` is read when
  asked: VoiceOver turned on or off tells no one.
- The keys act through the page's own actions, as commands of `run` (above): `toggle-mute` → `sidevoiceActions.toggleMic()`
  (mute), `hold-start` and `hold-end` → `holdStart()` and `holdEnd()` (hold to talk: the Space hold, kept down by the app,
  not let go of when the page loses focus), `one-turn` → `oneTurn()` (say one thing). A page without them ignores them.
  `hold-start`, `hold-end` and `one-turn` are the app's own: the call controls card is refused them.
- A hold with no release is let go by the app: after 60 seconds, after the machine sleeps, behind a locked screen (macOS
  and Windows), when the call ends or when its keys are changed; the page is told `hold-end`.
- Commands behind it: `global_shortcuts {action, target?, accelerator?, permission?, headset?}`, `action` `get`, `set`
  (with `target` the shortcut's action and `accelerator`), `restore` (with `target`), `request`, `headset` or `record` (with `target`).
  A hint of `record` comes back to the page as `window.__sidevoiceHost.recordHint(hint)`.
- Everything the page is told is English or a key; the app's own texts for it (a right-hand key's "Right" in the card's tooltip)
  are core `i18n` keys.

### The mobile app

`host.shortcuts` is there on iOS and Android with `get`, `subscribe` and `setHeadset`, and no `set`, `restore`, `request` or `record`: a phone
has no key to set. `get()` answers `{shortcuts: {}, permission: null, inApp: false, headset: {press, doublePress, outsideCall: "leave", actions}}`:
`press` is `mute` and `doublePress` `none` until chosen, as on the desktop (the same `HeadsetPress` values and defaults,
`sidevoice-shared-headset`), each within what the press can do on this phone (`actions`, from its media controls:
`media_controls::presses`). **Android**: both presses, every action. **iOS**: `{press: "mute", doublePress: null, actions: {press:
["mute"]}}`: in a call only the system's Press to Mute reaches the app (docs/MEDIA_CONTROLS.md), so the page shows the single press as a
line and no double press; a choice an earlier build kept stays in the file, and acts again only where the presses can do it. The choice is kept in the app's own files (`headset.json`, mobile `src/bridge.rs`, `headset`), the way the desktop keeps
its settings, and acts through the room's commands (`toggle-mute`, `one-turn`, `skip-reply`). It is delivered as the desktop's is: the single
press is the system's play/pause (and the AirPods stem), the double press the system's next track (docs/MEDIA_CONTROLS.md).

When the call in progress is the system's (Android's Telecom; the nightly developer option "Treat calls as system calls" decides what the next call is, and a call the system refused is the app's own, so the option changing mid-call changes nothing of this one), the system's call holds the headset: `get()` adds
`headset.managedBySystem: true`, the system mutes whatever was chosen, the double press does nothing, and `setHeadset` is refused
`bad_request`. The page shows the rows disabled with its own note. `subscribe` hears what the page set with `setHeadset` and the
developer option's change. `headset.nonDefaultAddsCard: true` was reported by iOS builds that showed Now Playing beside the Live Activity (a choice other than the defaults added a playback card); no build reports it now, and the page still says so for one that does. The command behind it: `global_shortcuts {action: "get"}` or `{action: "headset", headset}`.

## The call controls settings

Whether the call controls card shows during a call always, also while the room's stage is in view, or only while it is
out of view ("Always show the call controls", above), set from the web's Settings; and the page's view of its stage. Always there.

```ts
interface CallControlsBridge {
  settings(): Promise<{ alwaysShown: boolean; enabled: boolean; corner: "tl" | "tr" | "bl" | "br"; moved: boolean }>;  // false, tr
  setAlwaysShown(enabled: boolean): Promise<{ alwaysShown: boolean }>;
  setEnabled(enabled: boolean): Promise<{ enabled: boolean }>;  // whether the card shows at all during a call (true)
  setCorner(corner): Promise<{ corner }>;  // the preferred corner: the card goes there now (the places dragged to are forgotten, the sizes kept)
  resetPlace(): Promise<void>;             // forgets places and the picture's resized sizes, on every display
  clearSize(): Promise<void>;              // forgets only the picture's resized sizes ("Custom"), on every display
  preview(): void;                         // during a call, the card shows ~4 s after the last change, in front of the room too; kept while the pointer is on it or it is dragged or resized, gone 2 s after
  endPreview(): void;                      // leaving Settings: a preview showing goes at once
  setStageVisible(visible: boolean, rect?: { x: number; y: number; width: number; height: number }): void;  // #165
}
```

- `setStageVisible` is the page saying whether it shows the call's stage: `false` on Settings and any other screen of
  the app without it, `true` with the stage on screen in the page, `rect` where (CSS pixels from the top-left corner of
  the viewport), for the app to measure how much of it other apps' windows cover (macOS). The page says it at start and
  on every change; the card follows at once when `visible` changes, and a stage that only moved is measured at the
  app's next look. Until the page first says, the app takes the stage as shown. A non-boolean `visible` is not sent;
  a `rect` with a side that is not a number is left out.

- `moved`: whether a place or a resized size is remembered anywhere (Settings disables "Reset size and position"
  without one). `setCorner` keeps it with the app's settings (`callControlsCorner`); anything but the four corners
  rejects `{key: "bad_request"}`. `clearSize` is for a starting size picked in Settings: the presets apply again
  (the card hears `size: null`), and where the card was left stays. The card's format, its starting size and the captions are the web's own
  (localStorage on the app's origin, which the room and the card share): the app keeps none of them.

- `setEnabled` keeps "Show the floating card" with the app's settings (`callControlsEnabled`, on by default) and applies it at
  once: off, the card is never shown during a call, not even the moment `preview` or a change in Settings shows it (the
  tray's hide and show are unchanged). A non-boolean rejects `{key: "bad_request"}`.
- `setAlwaysShown` keeps it with the app's settings (`callControlsAlwaysShown`) and applies it to the card at once; a
  non-boolean rejects `{key: "bad_request"}`. Set only from the page.
- Command behind it: `call_controls_settings {action, enabled?, corner?, visible?, rect?}`, `action` `settings`, `set-always-shown`,
  `set-enabled`, `set-corner`, `reset-place`, `clear-size`, `preview`, `end-preview` or `stage` (with `visible`, else `bad_request`).

Both commands are granted to the room window (`capabilities/room.json`) and re-check that the caller is the current
room window on the app's own page (else `bad_request`). The app's settings (`settings.json`) have one writer
(`change_settings`, `desktop/tauri/src/lib.rs`): every setter of the page changes only its own fields, under one lock, so
none loses another's.

## The build

`window.__sidevoiceHost.host.build` is what this build of the app is, decided when it was built (RELEASING.md →
"Channels"; `desktop/tauri/build.rs`, core `build_info`), so the page can say it:

```ts
{ channel: "release" | "nightly" | "dev"; version: string; commit?: string; date?: string }
```

`release`: a numbered release, with `host.updater` on the releases' feed. `nightly`: the rolling build of `main`, with
`host.updater` on the nightly's feed; `version` is its own (`X.Y.Z-nightly.N`, RELEASING.md → "Channels"), with the
short `commit` and that commit's `date` (`YYYY-MM-DD`).
`dev`: anything else (a laptop, a pull request, a manual run). Always present.

The page unlocks its hidden "Developer options" by this channel: tapping (clicking) the Build row in Settings → Advanced 10 times,
only when `channel` is `nightly` (sidevoice-web#438).

The mobile app reports it as well (`mobile/tauri/src/bridge.rs` `build`, `mobile/tauri/build.rs`), from the same
variables `cargo xtask mobile build` sets (`SIDEVOICE_BUILD_CHANNEL`, `_COMMIT`, `_DATE`): `nightly` on CI (the TestFlight
upload, the signed APK and the pull request builds, D-MOBILE-CHANNELS), `dev` elsewhere, `release` only when told; `version`
is the app's own (`mobile/tauri/tauri.conf.json`), with the nightly's `commit` and `date`. There is no `updater` on a phone; its
`debug` (below) has one switch on Android and none on iOS.

## The developer options

`window.__sidevoiceHost.host.debug` is the app's side of the room's hidden "Developer options" section. **Only in a
nightly or a dev build** (core `debug_options::offered`, by `host.build.channel`); absent in a release. Its native code
is compiled only into a nightly or a dev build (the `sidevoice_debug_options` cfg, build.rs): in a release the
`debug_options` command exists but refuses `bad_request`, and nothing touches WebKit's private API.

```ts
type DebugSwitch = "inspectable" | "compositingBorders" | "repaintCounters" | "systemCall"; // systemCall: Android's
host.debug?: {
  /** The switches this platform has (all three on macOS, none elsewhere); the page hides the others. */
  readonly available: readonly DebugSwitch[];
  /** Safari's Web Inspector can be attached to the room and the call controls card. */
  readonly inspectable: boolean;
  /** WebKit outlines each composited layer: what the GPU draws. */
  readonly compositingBorders: boolean;
  /** WebKit shows each layer's repaint count on it: what the CPU keeps painting. */
  readonly repaintCounters: boolean;
  /** Turns one switch on or off on both webviews at once (no reload) and keeps it in the app's settings across
   *  restarts. Resolves when done; the switches then read what took. A name not in `available` or a non-boolean `on`
   *  rejects `{key: "bad_request"}`. */
  set(name: DebugSwitch, on: boolean): Promise<void>;
}
```

Each switch is a live getter: off by default, then what the app kept, then what the last `set` took. A switch the
platform lacks always reads `false`.

macOS: `inspectable` is `WKWebView.isInspectable` (macOS 13.3+; below that it is omitted), Safari → Develop lists
the webviews (docs/MACOS.md); `compositingBorders` and `repaintCounters` are WebKit's private `WKPreferences`
`_setCompositingBordersVisible:` and `_setCompositingRepaintCountersVisible:`, set on each webview's live preferences
and offered only where WebKit provides their setters. All three are put on the room and the card as each is created and on each
change. Windows and Linux: `available` is empty (Chromium's paint flags need a relaunch; no WebKitGTK binding is wired).
**The phone** (`mobile/tauri/js/mobile-bridge.js`, `mobile/tauri/src/developer_options.rs`) has the same member with one switch,
`systemCall`, on Android only: `available` is `["systemCall"]` there and empty on iOS, and `host.debug` is absent in a release.
`systemCall` ("Treat calls as system calls", docs/MOBILE.md → "The system's call") is off by default: the room's call is the
app's own, with no Telecom registration; on, the call is a Core-Telecom call. It is kept in the app's own
files, read when each call starts, and read again by the page as it loads (`{action: "get"}`, so a reload shows the live state) and set through the app's own command `developer_options` (same arguments and answer as
`debug_options`; the app's one window only, `capabilities/main.json`), refused `bad_request` in a release.

The command is `debug_options` `{action: "set", name, enabled}`, answering `{available, inspectable,
compositingBorders, repaintCounters}`; only the room page may call it (`capabilities/room.json`).

## The updater

The app's own updates (not the service's or the connector's). A release and a nightly have it, each on its own
channel (RELEASING.md → "Updates"): a release reads the releases' feed and is offered only a newer release; a nightly
reads the nightly's feed and is offered only a newer nightly, also after a release ships (moving to the other channel
means installing its build by hand). The feed is the build's channel's (core `updater::feed`), never a setting. And
only where that copy can replace itself: its `.app` run from its bundle (not translocated, not from the .dmg), the
AppImage run as one, the Windows installer's install. Elsewhere (a dev build, a `.deb`, a bare binary) the page has no
`host.updater`, nothing is checked, and the commands refuse `update_unavailable`.

```ts
interface AppUpdater {
  settings(): Promise<{ mode: "automatic" | "manual" }>;            // default "automatic"; kept by the app
  setMode(mode: "automatic" | "manual"): Promise<{ mode: "automatic" | "manual" }>;
  status(): Promise<UpdaterStatus>;
  subscribe(listener: (status: UpdaterStatus) => void): () => void;  // every change
  check(): Promise<UpdaterStatus>;                                    // resolves after the check
  download(): Promise<UpdaterStatus>;                                 // resolves once it starts
  cancel(): Promise<void>;                                            // stops a download in progress; resolves too with none
  restart(): Promise<void>;                                           // only when "ready": restarts now into the update
}
interface UpdaterStatus {
  state: "idle" | "available" | "downloading" | "ready";
  version?: string;            // the update's (available/downloading/ready)
  progress?: number;           // 0..1 while downloading, in hundredths (absent while the size is unknown)
  error?: { code: "update-check-failed" | "update-download-failed" | "update-install-failed" }; // last attempt; state unchanged
}
```

- **Automatic** (the default): checked at launch and then every hour (a nightly every 10 minutes), an update found is
  downloaded and verified in the background → `ready`; the page offers "Restart to update". An update ready when the
  person quits the app (tray, ⌘Q) is installed on the way out (Windows: its installer runs without starting the app
  again). The app never restarts on its own.
- **Manual**: checked only → `available` → `download()` → `downloading` → `ready`.
- `restart()` installs the ready update and restarts the app into it, now; it knows nothing of calls (the person
  decides when). Rejects `{key: "update_unavailable", message}` unless the state is `ready`; `download()` likewise
  when no update is known. An update already downloading or ready is left as it is by later checks (nothing is
  downloaded twice), unless the feed now offers another version: that one replaces it (a nightly comes with every
  merge, and the older would install and be offered the newer again after the restart). One still `available`,
  found again, is not told to the page again (only an `error` the check clears is).
- `cancel()` aborts the download running and drops what it had received (the plugin downloads into memory: there is no
  partial file); the state goes back to `available` (the update stays known, no `error`). With no download running it
  resolves and changes nothing. The cancelled version is remembered for this run of the app (not with the settings):
  automatic mode does not download it again by itself, at later checks or when it is switched to; a newer version found
  is downloaded as usual, and `download()` (the person asking) lifts the cancel. A new launch starts clean.
  Each download holds a token that `cancel()` invalidates at once: an aborted download still finishing its last step
  cannot write progress, bytes or a result over a download that replaced it.
- A check that fails or takes over 2 minutes, a download that fails or takes over an hour, an install that fails:
  `error` says so, the state stays (a failed download stays `available`, and automatic mode tries it again at the
  next check).
- The mode is kept with the app's settings (`updateMode`), set only through `setMode`.
- App → page: `window.__sidevoiceHost.updaterEvent(status)` (`webview.eval`) on each change, to the listeners.
- Command behind it: `updater {action, mode?}`, `action` one of `settings`, `set-mode`, `status`, `check`,
  `download`, `cancel`, `restart`. Granted to the room window (`capabilities/room.json`); it re-checks that the caller is the
  current room window on the app's own page (else `bad_request`). The page is granted none of the plugin's own
  commands. `desktop/tauri/src/updater.rs` drives tauri-plugin-updater (check, download with its progress, verify,
  install); core `updater.rs` holds the status and the mode (unit-tested). CI's macOS job checks the
  probe app (a dev build) has `host.build.channel` `"dev"` and no `host.updater`.

## Changing the bridge

- Add a command: a variant in `Command` (Rust), a `case` in `run` (JS), a test on each side.
- Add a field: `CallSnapshot` uses `#[serde(default)]`, so old and new scripts interoperate;
  bump `version` only for a breaking change.
- Tests: `npm run web && npm test` (the pinned page's media controls and the script against a fake window, `host.voice`, `host.microphone`, `host.updater`, `host.build`, `host.shortcuts`, `host.muteShortcut`,
  `host.callControls` and `host.localHost`'s install included), `cargo test -p sidevoice-desktop-core` (the media rule, the
  updater's status and the shortcuts' form, gestures, registrations and safety net among the rest) and `cargo test -p sidevoice-shared` (the call host, the voice call's builds and the engine
  over a test host), `cargo test -p sidevoice-local-host` (the local host against a stand-in core, its install against a stand-in
  registry; docs/LOCAL_HOST.md → Tests). In the real app, CI's macOS job runs the probe page (`test/fixtures/probe.html`, probe build): the engine's
  capabilities, installs, refusals and a cancelled download (CI then checks nothing of it is on disk), and the voice
  call's seam, catalogue, builds, a preload, a call with an output half only and a start that settles. CI's macOS
  job also runs the app's `voice::` tests: the native host's lanes through the commands' own methods over stand-in
  shared devices (two started lanes, the route to one, the other, none; a device failure on one; dispose releasing one
  lane and the last closing the devices; a mute before the call; `ready` and a stop; calls with one half only, which
  load and open only what it uses; an `update` that keeps what a half loaded and adds a half; what a stopped call or a
  preload keeps for its idle minutes; dispose's delivered ends), the halves' models over a fake engine, and a call on
  the engine's real models through the app's adapter. The shared audio itself (`SharedNativeAudio`: one capture, silence to unrouted lanes,
  the mixed echo reference) is sidevoice-voice's, tested in its own CI.

## The app log

The app keeps a rotating log written by `tauri-plugin-log` in the platform's log directory: each launch starts a new file and the previous ones are kept (the last 5 files, 2 MB each; a long session rotates by size too), so a session that crashed can be read after the relaunch:
macOS `~/Library/Logs/ai.sidevoice.desktop/sidevoice-desktop.log`, Linux `~/.local/share/ai.sidevoice.desktop/logs/`,
Windows `%LOCALAPPDATA%\ai.sidevoice.desktop\logs\`. It holds the Rust side's lines (level `info` and above by default, panics
included; `SIDEVOICE_LOG` sets it in `EnvFilter` syntax, e.g. `debug` or `info,sidevoice_local_host=debug`; a bare level applies to our crates only, every other target stays at `warn` unless named, and that variable is the only way: there is no setting in the app). The call state is logged as the facts that changed, in a few words (`bridge_state: joined=true mic=false`), never as a whole snapshot per report; the whole snapshot is at level `debug`, and on stderr with `SIDEVOICE_DEBUG=1`. The log also holds what the room page reports through `shared/tauri/js/webview-log.js`: `console.warn`, `console.error`, uncaught
errors and unhandled rejections, as lines with target `webview`. The forwarder is an allowlist enforced on the Rust side (the shared plugin's `webview_log`, `shared/tauri/src/webview_log.rs`), not by the page: only the listed shapes pass (numbers and booleans, and for an Error or object its `name` (`...Error` or `...Exception`), `code` and `key` (a dotted code such as `voice.failure.model`), each else `invalid`, plus the stack's first frame as `file:line:column`); every string, a message included, is written as `[string]`; anything else is dropped and only counted, and a flood is cut. Nothing else is logged: no keys, tokens, transcripts or message text.

The room page reads this log in pages through `app_log_read` (`desktop/tauri/src/app_log.rs`, granted to the room window alone and checked as its siblings are; the reader is `desktop/core/src/app_log.rs`). It is the same read as the core's of its own log (`GET /api/logs`, sidevoice-core), over the app's files: `{after?, limit?, wait?}` answers `{lines: [{id, text}], cursor, more}`. Without `after` it gives the latest `limit` lines (1 to 1000, default 200) and a cursor at the end; with the `cursor` of a page it gives what was written since, oldest first, and `more` says more is already there. `wait` (seconds, at most 5) holds the answer until a line is written, then answers no line with the cursor unchanged. Only whole lines are given (the line being written is not), a page holds about 256 KiB at most (always one whole line), and no path, file name or inode is ever shown: a cursor is the hash of a file's first line and an offset, so it goes on through the rotation (`sidevoice-desktop.log` and the dated `sidevoice-desktop_<date>.log` files beside it) without loss or repeat, and expires once its file is gone. Refusals are `{key, message}`: `log.request_invalid` (a limit outside 1 to 1000, a cursor that is not one of ours), `log.cursor_expired` (start again without `after`) and `log.unreadable`, besides `not_room_page`. A read writes no log line.
