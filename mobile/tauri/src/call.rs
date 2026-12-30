//! The call's lifecycle on a phone (D-CALL-LIFECYCLE), the same on Android and iOS: the call starts when the person
//! presses the green call button and ends at the red hang-up button.
//!
//! - **The room's call** (the page reports it joined, `call_state`) is the app's own call for exactly that long (on Android
//!   the call's foreground service; on iOS the audio session and the Live Activity), and, on Android, a phone call of the
//!   system's own only while the nightly developer option "Treat calls as system calls" is on (`developer_options.rs`: the
//!   service's self-managed Telecom call). It starts when the page says the call is joined (a press
//!   of the green button, so the app is in front, as Android requires), and ends when it says it is not (the red button, the page reloading, the app quitting).
//!   The system's call ending on its own (the person hung up from the system's screens, the notification, a headset or a
//!   car kit, removed the app from the recents list, or the system ended it) hangs up the call on the page, as the red
//!   button does. The system shows the conversation the call is on and the page's mute; a mute from the system's side
//!   (its screens, a Bluetooth or car kit) is the page's mute too, as the person's own.
//! - **The call's audio** ([`PhoneCall`], sidevoice-shared's `CallActivity`): the audio session is active from before the
//!   first voice call's audio opens until the last one's has stopped (iOS; declared at the app's start, so that opening the
//!   app interrupts no other app's audio). Every voice call counts here, a try in Settings too: it plays and records as
//!   well. While the room's call is a system's call, the first voice call's audio waits for the system to make the call's
//!   audio ready: Telecom makes the call active and settles its route (the communication mode and the loudspeaker), which
//!   would cut off any stream opened before (an AAudio disconnect at the call's start).
//! - **The system taking the audio away** (D-AUDIO-FOCUS: a phone call, an alarm, another app that plays; iOS: the audio
//!   session is interrupted, Android: the call's audio focus is lost; and the system's call put on hold): the conversation pauses while it lasts and resumes when it ends; it never hangs up on its own. Pausing is the page's mute, so that the page shows the call muted, and
//!   the agent's playback held ([`AppHost::pause_playback`]); resuming gives the mute back as it was (a person who had
//!   muted themselves stays muted).
//! - **The thinking sound** (`host.cue`, [`Room::settle_cue`]): the page hands over the person's settings; the app hears from
//!   the call link whether the agent works and plays it itself, whether or not the page runs.
use std::collections::BTreeSet;
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::hold::{focus_signal, Effect, Hold, Signal, Source};
use crate::platform::interruption::{self, Interruption};
use crate::platform::{audio_session, loudspeaker};
use sidevoice_mobile_plugin::{
    call_replaces_media_controls, clear_stills, end_surface_now, forget_stills, keep_cue, load_cue,
    refresh_call_service, reload_cue, request_call_focus, save_still, sound_cue,
    start_call_service, stop_call_service, update_call_service, CallDetails, CallEvent,
    CallSurface, Prepared, StopReason, SurfaceAction,
};
use sidevoice_shared::app::{AppHost, CallActivity};
use sidevoice_shared::call_link::RoomWord;
use sidevoice_shared::rejoin::{Gone, Rejoin, Report};
use sidevoice_shared::sidevoice_voice::{AudioSession, Session, SessionConfig, SessionMode};
use sidevoice_shared::thinking::{Due, Thinking, When};
use sidevoice_shared_tauri::platform::media_controls::{self, CallState};
use tauri::{AppHandle, Manager};

/// How the call uses the audio session (iOS; D-AUDIO-SESSION, sidevoice-voice's `SessionConfig`): play-and-record, the
/// loudspeaker rather than the receiver when nothing else is plugged in, a Bluetooth hands-free headset allowed, and a
/// mode that follows the route ([`mode_for`]): `.default` while the call plays on the phone itself, `.voiceChat` while it
/// plays on headphones, Bluetooth, a car or AirPlay. Activating it interrupts other apps' audio (no mix-with-others is
/// declared). The voice's own echo cancellation is the app's: neither mode brings any to the audio unit the call opens.
const fn call_audio(mode: SessionMode) -> SessionConfig {
    SessionConfig {
        mode,
        speaker: true,
        bluetooth: true,
    }
}

/// The session's mode for a route (operator decision, 2026-11-13, tested on a device): `.default` is loud on the phone's
/// own receiver and loudspeaker (`.voiceChat` and `.videoChat` are quiet there), but with it the AirPods' press-to-mute
/// gesture does not work, which it does in `.voiceChat`; so `.voiceChat` whenever the route is not the phone itself.
/// `on_phone` is [`audio_session::on_phone`]: where it is unknown (no session, no output) the loud mode is kept.
fn mode_for(on_phone: Option<bool>) -> SessionMode {
    if on_phone == Some(false) {
        SessionMode::VoiceChat
    } else {
        SessionMode::Default
    }
}

/// Logs the audio session as it is `when` (iOS; target `audio`, `info`, so the app's file only: the system's names, levels and
/// the route's port types, never a port's name or a word of the call). Nothing where there is no session to describe.
fn report(when: &str) {
    if let Some(session) = audio_session::describe() {
        tracing::info!(target: "audio", when, session = session.as_str(), "the audio session was read");
    }
}

/// Declares the call's use of the audio session for the route as it is now, and answers the mode declared. Activates
/// nothing.
pub fn configure() -> Result<SessionMode, String> {
    let mode = mode_for(audio_session::on_phone());
    let declared = Session::configure(&call_audio(mode)).map(|()| mode);
    report("declared");
    declared
}

/// How long the first voice call's audio waits for the system to make its call's audio ready (Telecom answers in well under
/// a second; the call service reports ready by itself before this, Telecom or not). Past it the voice call is refused
/// (`audio-session-activate-failed`).
const SYSTEM_AUDIO_LIMIT: Duration = Duration::from_secs(5);

/// What quitting gives the call's surface to end, then the call's service to stop (`RoomCall::end`); the rest of the exit
/// budget (`RELEASE_LIMIT`) is the voice host's.
const QUIT_SURFACE_LIMIT: Duration = Duration::from_millis(1000);
const QUIT_SERVICE_LIMIT: Duration = Duration::from_millis(1500);

/// What the end of the last voice call's audio gives the thinking sound's player to stop, on the main thread.
const CUE_STOP_LIMIT: Duration = Duration::from_millis(500);

/// How often the thinking sound's player is looked at while it is heard: within the silences of the sounds.
const CUE_CHECK: Duration = Duration::from_secs(5);

/// The phone's side of the host's voice calls: the audio session while any of them has audio open.
#[derive(Default)]
pub struct PhoneCall {
    /// The app, whose press-to-mute observer is added again when the mode switches to voice chat (`None` in a test).
    app: Option<AppHandle>,
    /// Held across every activation and deactivation, so that the state and the session change together (an interruption's
    /// end cannot activate it again after the last call's audio has stopped).
    audio: Mutex<Audio>,
    /// Told whenever the system's call or its audio changes: the first voice call's audio may be waiting for it.
    changed: Condvar,
}

#[derive(Debug, Default)]
struct Audio {
    /// The mode the session was declared in last, once it has been (it follows the route: [`PhoneCall::follow_route`]).
    declared: Option<SessionMode>,
    /// Whether a voice call has audio open: the session is active.
    open: bool,
    /// The system's call, by whether its audio is ready.
    system: SystemAudio,
    /// A call lost with its page waits for the next one to join it (`sidevoice_shared::rejoin`): the session is not given back
    /// when the old page's last audio stops, so that the app is not suspended (iOS) in the seconds the call has none open.
    gap: bool,
    /// The session was not given back for that ([`PhoneCall::gap`] gives it back when the wait is over).
    release_owed: bool,
    /// Whether the thinking sound's player is, or is about to be, loaded in the session.
    cue: bool,
}

/// The audio of the system's call, which the system makes ready (Telecom makes the call active and settles its route).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum SystemAudio {
    /// No such call: the app activates the session itself.
    #[default]
    None,
    /// A call is starting: the system makes its audio ready when it is.
    Pending,
    /// The system has made it ready.
    Active,
}

impl SystemAudio {
    /// The room's call becomes a system's call (`on`), or stops being one.
    fn call(self, on: bool) -> SystemAudio {
        match (on, self) {
            (false, _) => SystemAudio::None,
            (true, SystemAudio::None) => SystemAudio::Pending,
            (true, now) => now,
        }
    }

    /// The system made its call's audio ready; nothing while there is no such call.
    fn ready(self) -> SystemAudio {
        match self {
            SystemAudio::None => SystemAudio::None,
            _ => SystemAudio::Active,
        }
    }

    /// What the first voice call's audio does now, `timed_out` once its wait is over.
    fn gate(self, timed_out: bool) -> Gate {
        match self {
            SystemAudio::None => Gate::Activate,
            SystemAudio::Active => Gate::Open,
            SystemAudio::Pending if timed_out => {
                Gate::Refuse("the system did not make its call's audio ready in time")
            }
            SystemAudio::Pending => Gate::Wait,
        }
    }
}

/// What the first voice call's audio does, as the system's call stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Gate {
    /// No system's call: the app activates the session, and the audio opens.
    Activate,
    /// The system made its call's audio ready: the audio opens.
    Open,
    /// The system's call is starting: its word is waited for.
    Wait,
    /// Refused, for the reason given: the app never opens audio the system's call owns before the system says so.
    Refuse(&'static str),
}

/// Why a cue may not play, or `None` when it may: the room holds a call (`held`) and a voice call's audio is open. The
/// reason names what is missing and the system's call as it stands, for the app's log.
fn cue_refusal(held: bool, audio: &Audio) -> Option<String> {
    if held && audio.open {
        return None;
    }
    let mut missing = Vec::new();
    if !held {
        missing.push("no call is held");
    }
    if !audio.open {
        missing.push("no voice call's audio is open");
    }
    Some(format!(
        "{} (system's call: {:?})",
        missing.join(", "),
        audio.system
    ))
}

/// What a voice call's audio refused for want of the system's session says (sidevoice-voice's code for it).
const ACTIVATE_FAILED: &str = "audio-session-activate-failed";

impl PhoneCall {
    /// The phone's side of `app`'s voice calls.
    pub fn new(app: AppHandle) -> PhoneCall {
        PhoneCall {
            app: Some(app),
            ..PhoneCall::default()
        }
    }

    /// The media services reset took the session's declaration with them: declared again, for the route as it is.
    fn redeclare(&self) -> Result<(), String> {
        let mut audio = self.audio.lock().unwrap();
        let mode = configure()?;
        audio.declared = Some(mode);
        Ok(())
    }

    /// The route changed (`why`: the system's line, with its reason): while a voice call's audio is open, the session is
    /// declared in the mode the new route wants ([`mode_for`]), live, with the call and the room untouched. The declaration
    /// is itself a change of the route (reason `categoryChange`), which makes the voice open its streams again by itself
    /// as the route is now, the audio only (sidevoice-voice's `recovery`: at most a brief glitch). A call that plays on the
    /// receiver is moved to the loudspeaker again, as at its start, since the change of the route undid the override.
    fn follow_route(&self, why: &str) {
        let mut audio = self.audio.lock().unwrap();
        if audio.open {
            self.settle_mode(&mut audio, why, true);
        }
    }

    /// Declares the mode the route as it is wants, if it is not the one declared (`why`: the moment, for the log). A switch
    /// is itself a change of the route, so a call that plays on the receiver is moved to the loudspeaker again (`speaker`:
    /// not at the call's start, which does it itself afterwards), as at its start; and a switch to
    /// `.voiceChat` adds the press-to-mute observer again, as each call does when its record session goes active.
    fn settle_mode(&self, audio: &mut Audio, why: &str, speaker: bool) {
        let wanted = mode_for(audio_session::on_phone());
        let Some(now) = audio.declared else { return };
        if now == wanted {
            return;
        }
        match Session::configure(&call_audio(wanted)) {
            Ok(()) => {
                audio.declared = Some(wanted);
                tracing::info!(target: "audio", from = ?now, to = ?wanted, reason = why, "the audio session's mode was switched");
                if speaker {
                    loudspeaker::take();
                }
                if wanted == SessionMode::VoiceChat {
                    if let Some(app) = &self.app {
                        media_controls::reobserve_input_mute(app);
                    }
                }
                report("after the mode switch");
            }
            Err(_) => {
                // The system's text stays out of the log: the modes and the reason say what was asked.
                tracing::warn!(target: "audio", from = ?now, to = ?wanted, reason = why, "the audio session's mode was not switched; the route may be quiet");
            }
        }
    }

    /// Why the thinking sound may not play now, the room holding a call or not (`held`): a voice call's audio must be open, and so the
    /// session active. `None` when it may ([`cue_refusal`]).
    fn cue_refusal(&self, held: bool) -> Option<String> {
        cue_refusal(held, &self.audio.lock().unwrap())
    }

    /// Whether the thinking sound's player is loaded in the session from now on.
    fn cue_loaded(&self, loaded: bool) {
        self.audio.lock().unwrap().cue = loaded;
    }

    /// The system gave the audio back after an interruption (iOS deactivated the session): activates it again if a voice
    /// call has audio open, so that it can record and play on. A session nothing uses stays inactive, and the system's call
    /// gets its session back from the system. Whether the audio can go on: false when the system refused.
    fn reactivate(&self) -> bool {
        let audio = self.audio.lock().unwrap();
        if !audio.open || audio.system != SystemAudio::None {
            return true;
        }
        match Session::activate() {
            Ok(()) => {
                loudspeaker::take();
                true
            }
            Err(_) => {
                tracing::warn!("call: the audio session was not activated again");
                false
            }
        }
    }

    /// A call lost with its page is waited for (`on`), or is not any more. While it is, the session stays active when the voice's
    /// audio stops; once it is over, a session kept for it and used by no audio is given back.
    fn gap(&self, on: bool) {
        let mut audio = self.audio.lock().unwrap();
        if audio.gap == on {
            return;
        }
        audio.gap = on;
        if !on && audio.release_owed && !audio.open {
            audio.release_owed = false;
            if audio.system == SystemAudio::None && Session::deactivate().is_err() {
                tracing::warn!("call: the audio session was not given back");
            }
            report("as the wait for a rejoin ends");
        }
        if !on {
            audio.release_owed = false;
        }
    }

    /// `job` on the room's thread, in order with the rest: the room's thinking sound follows what the phone's side learns.
    fn tell_room(&self, job: impl FnOnce(&mut Room) + Send + 'static) {
        if let Some(room) = self
            .app
            .as_ref()
            .and_then(|app| app.try_state::<RoomCall>())
        {
            room.then(job);
        }
    }

    /// Waits a moment for the thinking sound's player to stop, the calls' audio being over: a session that something still plays
    /// in is not given back cleanly. Without the lock: the room's thread and the main one take it.
    fn stop_cue(&self) {
        let (done, stopped) = mpsc::channel::<()>();
        self.tell_room(move |room| {
            room.settle_cue();
            room.on_player(move || drop(done));
        });
        // It ends as the main thread drops `done`.
        if stopped.recv_timeout(CUE_STOP_LIMIT) == Err(mpsc::RecvTimeoutError::Timeout) {
            tracing::warn!(target: "cue", "the thinking sound's player did not stop in time; the audio session may not be given back");
        }
    }

    /// The room's call is a call of the system's (`on`), or is not any more.
    fn system_call(&self, on: bool) {
        let mut audio = self.audio.lock().unwrap();
        audio.system = audio.system.call(on);
        self.changed.notify_all();
    }

    /// The system made its call's audio ready (Telecom made the call active and its route settled, or the call stays the
    /// app's own).
    fn system_audio_ready(&self) {
        let mut audio = self.audio.lock().unwrap();
        audio.system = audio.system.ready();
        self.changed.notify_all();
    }
}

impl CallActivity for PhoneCall {
    /// Before the first voice call's audio opens: the session is declared again, and activated by the app, or (during a
    /// call of the system's) the system's word that it is ready is waited for while the call starts. Past the wait, the
    /// voice call is refused: the app never opens audio the system's call owns before the system says so.
    fn starting(&self) -> Result<(), String> {
        let mut audio = self.audio.lock().unwrap();
        // Declared again first, the same as at the app's start: whatever took the declaration away under an earlier call
        // (a reset of the media services) does not keep this one from recording.
        match configure() {
            Ok(mode) => audio.declared = Some(mode),
            Err(_) => {
                tracing::warn!(target: "audio", "call: the audio session was not declared again");
            }
        }
        let deadline = Instant::now() + SYSTEM_AUDIO_LIMIT;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match audio.system.gate(left.is_zero()) {
                Gate::Activate => {
                    Session::activate()?;
                    tracing::info!("call: the audio opens (no system's call)");
                    break;
                }
                Gate::Open => {
                    tracing::info!("call: the audio opens: the system's call made it ready");
                    break;
                }
                Gate::Refuse(why) => {
                    tracing::warn!(reason = why, "the call's audio is not opened");
                    return Err(ACTIVATE_FAILED.into());
                }
                Gate::Wait => {
                    tracing::info!("call: the audio waits for the system's call to make it ready");
                    audio = self.changed.wait_timeout(audio, left).unwrap().0;
                }
            }
        }
        // The route may have moved as the session went active (a headset's hands-free appears at the activation): the mode
        // of the route as it is, before any stream is open.
        self.settle_mode(&mut audio, "the call's audio opening", false);
        // The session is active, the app's or the system's call's: a call on the phone itself plays on its loudspeaker, at its
        // full level, before any of the voice's streams opens (the move is a change of the route, which reopens them).
        loudspeaker::take();
        audio.open = true;
        report("as a voice call's audio opens");
        // The thinking sound's player is loaded in the open session, with the app still in front (`Room::settle_cue`).
        self.tell_room(|_| {});
        Ok(())
    }

    /// The last voice call's audio has stopped: the session is given back, unless the system's call owns it (the system
    /// deactivates it when the call ends).
    fn ended(&self) {
        let playing = {
            let mut audio = self.audio.lock().unwrap();
            audio.open = false;
            audio.cue
        };
        if playing {
            self.stop_cue();
        } else {
            self.tell_room(|_| {});
        }
        // No voice call starts meanwhile: the host tells of its start and end one at a time.
        let mut audio = self.audio.lock().unwrap();
        if audio.system != SystemAudio::None {
            return;
        }
        if audio.gap {
            audio.release_owed = true;
            tracing::info!(target: "audio", "the audio session is kept: the call's page is away and a rejoin is waited for");
            return;
        }
        if Session::deactivate().is_err() {
            tracing::warn!("call: the audio session was not given back");
        }
        report("as the last voice call's audio stops");
    }

    fn heard(&self, heard: bool) {
        self.tell_room(move |room| room.thinking.heard = heard);
    }

    fn room_said(&self, link: u64, word: RoomWord) {
        let now = Instant::now();
        self.tell_room(move |room| match word {
            RoomWord::Session(session) => room.thinking.linked(link, session),
            RoomWord::Working { thread, working } => {
                tracing::info!(target: "cue", working, "the room says whether the agent works");
                room.thinking.works(link, thread, working, now);
            }
            RoomWord::Closed => room.thinking.unlinked(link),
        });
    }
}

/// Pauses the room's call while the system has the audio session interrupted (iOS) and resumes it when that ends, and
/// gives `phone` the session back first so that the call's audio can go on (D-AUDIO-FOCUS). Android needs none of this
/// (the call's service reports its audio focus: [`on_service_event`]).
pub fn watch_interruptions(app: &AppHandle, phone: Arc<PhoneCall>) {
    // What the system says of the session, with the session as it is then, into the public `audio` log. The block runs on
    // the thread that posts, which may be one that is declaring the session: it takes no lock, only logs and hands the
    // route changes over to a thread that follows the route ([`PhoneCall::follow_route`]), so that the mode is declared
    // after the system is done posting. Our own declarations post `categoryChange` too: following them is idempotent, and a headset's hands-free that appears under one is a real move of the route.
    let (routes, route_changes) = mpsc::channel::<String>();
    let follower = phone.clone();
    if let Err(error) = std::thread::Builder::new()
        .name("audio-route".into())
        .spawn(move || {
            while let Ok(why) = route_changes.recv() {
                follower.follow_route(&why);
            }
        })
    {
        tracing::warn!(target: "audio", os_error = error.raw_os_error(), "the audio route is not followed because no thread could be created");
    }
    let routes = Mutex::new(routes);
    if audio_session::observe(Arc::new(move |event| {
        if let Some(session) = audio_session::describe() {
            tracing::info!(target: "audio", event = event.as_str(), session = session.as_str(), "the audio session was read after a system notice");
        }
        if event.starts_with("route change") {
            let _ = routes.lock().unwrap().send(event);
        }
    }))
    .is_err()
    {
        tracing::warn!(target: "audio", "the audio session is not observed; route changes are not followed");
    }
    let app = app.clone();
    let listener = Arc::new(move |event: Interruption| {
        tracing::info!(?event, "the audio session was interrupted or reset");
        let signal = match event {
            Interruption::Began => Signal::Began,
            // Not resumed on its own when the system advises against it, or the session could not be activated again.
            Interruption::Ended { resume } => Signal::Ended {
                resume: phone.reactivate() && resume,
            },
            // The reset took the session's declaration with it: without it the call cannot record, now or in any later
            // call, until the app starts again. It is declared again, and activated again if the app holds it; the voice
            // reopens its streams itself. Nothing of the call pauses or resumes.
            Interruption::Reset => {
                match phone.redeclare() {
                    Ok(()) => tracing::info!("audio session: declared again after the reset"),
                    Err(_) => tracing::error!("audio session: not declared again"),
                }
                phone.reactivate();
                if let Some(room) = app.try_state::<RoomCall>() {
                    room.then(|room| room.reload_cue());
                }
                return;
            }
        };
        if let Some(room) = app.try_state::<RoomCall>() {
            room.then(move |room| room.signal(Source::Session, signal));
        }
    });
    if interruption::observe(listener).is_err() {
        tracing::error!("audio session: interruptions are not observed");
    }
}

/// The room's call and the call's service, in one place: every change (a report of the page, a new page, the service
/// ending on its own) is a job, done in order by one thread of their own, which is the only one to touch the service.
/// So no lock is held while the plugin is waited for (it answers from Android's UI thread, which also hands the
/// service's reports over), a callback of the service never waits, and a change made for a page that has since been
/// replaced does nothing.
pub struct RoomCall {
    jobs: Mutex<mpsc::Sender<Job>>,
}

type Job = Box<dyn FnOnce(&mut Room) + Send>;

/// What only the room's thread holds.
pub struct Room {
    pub app: AppHandle,
    /// The page whose call this is (the host's page generation): reports of another are not its.
    pub page: u64,
    /// The service that runs for it, by the number of its start (`None`: none runs). Each start has its own number, so a
    /// report of a service that has since been replaced is not taken for the new one's.
    holding: Option<u64>,
    /// The number of the last start.
    starts: u64,
    /// The call being held, by the page's mark of when it was joined: what the interruption commands are for.
    since: Option<f64>,
    /// What the system's interruptions have done to the call (`hold.rs`).
    interruptions: Hold,
    /// The audio session, given back before the playback goes on after an interruption that did not end by itself.
    phone: Arc<PhoneCall>,
    /// Whether the call held is a system's call (Telecom: the developer option, read when it started), else the
    /// app's own.
    system: bool,
    /// The call as the page last reported it, with what the app did natively since (a surface's mute, a hang-up).
    state: CallState,
    /// Whether the page's mute cannot be used now (a call with no conversation): a surface's mute does nothing then.
    mic_disabled: bool,
    /// The call the app hung up natively (a surface's hang-up while the page may not run), by its join mark: the page's
    /// reports of that call joined (sent before it ran the hang-up) do not start it again. Cleared by the page's first
    /// report of no call, or of another call.
    hung_up: Option<Option<f64>>,
    /// The join mark of the call the page last reported.
    reported_since: Option<f64>,
    /// The mute the app set natively (a surface's, a headset's), until the page reports it ([`reported_mic`]).
    muting: Option<Muting>,
    /// What the call's surfaces show, from the page's last report (`crate::surface`).
    surface: CallSurface,
    /// What the system's call was last told it shows (`None`: nothing yet).
    shown: Option<CallDetails>,
    /// When it was last told, and whether a later update is already on its way ([`UPDATE_INTERVAL`]).
    updated_at: Option<Instant>,
    update_queued: bool,
    /// The stills the page forgot whose files stay while a surface may still draw them: the one the service last showed
    /// or the one waiting to be shown names them ([`unreferenced`]).
    forgotten: BTreeSet<String>,
    /// The conversation the page last reported the call was on.
    conversation: Option<String>,
    /// The call a page went away from while the person was in it, for the next page to join again (`sidevoice_shared::rejoin`).
    rejoin: Rejoin,
    /// The call was given up because the page kept going (`RoomCall::rejoin_give_up`): the next page ready is told, once.
    rejoin_stopped: bool,
    /// The rejoin of this page was aborted (`abort_rejoin`): its reports of a call joined are not one until it reports none.
    rejoin_aborted: bool,
    /// Whether the thinking sound is due (`sidevoice_shared::thinking`), decided here and never by the page, and the loop
    /// of the person's sound, once prepared.
    thinking: Thinking,
    cue: Option<Arc<Prepared>>,
    /// The number of the page's last rule for it: a loop prepared for one before is dropped.
    cue_rules: u64,
    /// The loop the player was last given, by its key, and whether it was last asked to be heard ([`Room::settle_cue`]).
    cue_loaded: Option<String>,
    cue_on: bool,
    /// When the next look at it is ([`Room::look_at_cue_later`]).
    cue_look: Option<Instant>,
}

/// The ids of the stills `surface` draws.
fn still_ids(surface: &CallSurface) -> impl Iterator<Item = &str> {
    let others = surface
        .others
        .iter()
        .filter_map(|other| other.still.as_ref());
    surface
        .still
        .iter()
        .chain(others)
        .map(|still| still.id.as_str())
}

/// Which of the `forgotten` stills none of `surfaces` draws any more: their files can go.
fn unreferenced(forgotten: &BTreeSet<String>, surfaces: &[&CallSurface]) -> Vec<String> {
    let drawn: BTreeSet<&str> = surfaces.iter().copied().flat_map(still_ids).collect();
    forgotten
        .iter()
        .filter(|id| !drawn.contains(id.as_str()))
        .cloned()
        .collect()
}

/// Removes the files of `gone` with `remove`, and forgets the ones removed: a file that failed to go stays pending, to be
/// tried again at the next collection (it would otherwise hold the stills' allowance until the app reloads).
fn retire(
    forgotten: &mut BTreeSet<String>,
    gone: Vec<String>,
    mut remove: impl FnMut(&str) -> std::io::Result<()>,
) {
    for id in gone {
        match remove(&id) {
            Ok(()) => {
                forgotten.remove(&id);
            }
            Err(_) => tracing::warn!("call_forget: refused"),
        }
    }
}

/// A forgetting of the still `id` that is pending is cancelled only by a still that was kept (`saved` is `Ok`): a rejected
/// one leaves it to go.
fn keep_if_saved<E>(
    forgotten: &mut BTreeSet<String>,
    id: &str,
    saved: Result<(), E>,
) -> Result<(), E> {
    if saved.is_ok() {
        forgotten.remove(id);
    }
    saved
}

/// How long the page's still waits for the room's thread to keep it.
const STILL_LIMIT: Duration = Duration::from_secs(5);

/// The least time between two updates of the call's service: Android drops a notification's updates past about five a
/// second, and iOS budgets a Live Activity's. A change inside it is shown at its end, with whatever else changed meanwhile.
const UPDATE_INTERVAL: Duration = Duration::from_millis(250);

/// How long a change waits before it is shown, the service last updated at `last` (`None`: not yet).
fn update_wait(last: Option<Instant>, now: Instant) -> Option<Duration> {
    let wait = UPDATE_INTERVAL.checked_sub(now.saturating_duration_since(last?))?;
    (!wait.is_zero()).then_some(wait)
}

impl RoomCall {
    /// The room of `app`, for the host's current page `page`.
    pub fn new(app: AppHandle, page: u64, phone: Arc<PhoneCall>) -> RoomCall {
        let (jobs, received) = mpsc::channel::<Job>();
        let mut room = Room {
            app,
            page,
            holding: None,
            starts: 0,
            since: None,
            interruptions: Hold::new(),
            phone,
            system: false,
            state: CallState::default(),
            mic_disabled: false,
            hung_up: None,
            reported_since: None,
            muting: None,
            surface: CallSurface::default(),
            shown: None,
            updated_at: None,
            update_queued: false,
            forgotten: BTreeSet::new(),
            conversation: None,
            rejoin: Rejoin::default(),
            rejoin_stopped: false,
            rejoin_aborted: false,
            thinking: Thinking::default(),
            cue: None,
            cue_rules: 0,
            cue_loaded: None,
            cue_on: false,
            cue_look: None,
        };
        std::thread::Builder::new()
            .name("room-call".into())
            .spawn(move || {
                for job in received {
                    job(&mut room);
                    room.settle_cue();
                }
            })
            .expect("a thread for the room's call");
        RoomCall {
            jobs: Mutex::new(jobs),
        }
    }

    /// The page keeps going after the app loaded it again too often: the call it lost is given up (service, Live Activity and
    /// what was carried), and the next page is told so.
    pub fn rejoin_give_up(&self) {
        self.then(|room| room.give_up_lost_call());
    }

    /// The person's rule for the thinking sound, from the page (`host.cue.rule`): `when` it is heard (`None`: never), and the loop
    /// `prepare` makes, on a thread of its own (it decodes: the room's next job may be the call's end).
    pub fn cue_rule(
        &self,
        when: Option<When>,
        prepare: impl FnOnce() -> Result<Prepared, String> + Send + 'static,
    ) {
        self.then(move |room| {
            tracing::info!(target: "cue", ?when, "the thinking sound's rule was set");
            room.thinking.when = when;
            room.cue_rules += 1;
            if when.is_none() {
                room.cue = None;
                return;
            }
            let (app, rule) = (room.app.clone(), room.cue_rules);
            let spawned = std::thread::Builder::new().name("cue".into()).spawn(move || {
                let Ok(prepared) = prepare() else {
                    tracing::warn!(target: "cue", "the thinking sound was not prepared; it is not heard");
                    return;
                };
                if let Some(room) = app.try_state::<RoomCall>() {
                    room.then(move |room| {
                        if room.cue_rules == rule {
                            room.cue = Some(Arc::new(prepared));
                        }
                    });
                }
            });
            if let Err(error) = spawned {
                tracing::warn!(target: "cue", os_error = error.raw_os_error(), "the thinking sound was not prepared because no thread could be created");
            }
        });
    }

    /// Whether the screen is off, as the thinking sound's "only with the screen off" takes it.
    pub fn screen_off(&self, off: bool) {
        self.then(move |room| {
            tracing::info!(target: "cue", off, "the screen was read");
            room.thinking.screen_off = off;
            // The phone was unlocked or the app came to the front: a player that stopped, or was refused, plays again now.
            if !off {
                room.keep_cue();
            }
        });
    }

    /// Queues `job`; it runs after every job queued before it.
    pub fn then(&self, job: impl FnOnce(&mut Room) + Send + 'static) {
        let _ = self.jobs.lock().unwrap().send(Box::new(job));
    }

    /// A page loaded: the call of the one before ends, and only the new page's reports count from now on. Queued at once,
    /// in order with what the new page reports after it.
    pub fn page_changed(&self, page: u64) {
        self.then(move |room| {
            // A call the person did not end goes on for them: the next page is told to join it again (`Room::rejoin_call`),
            // and the call's native side (service, Live Activity, Telecom's call) stays up meanwhile.
            let gone = room.rejoin.page_gone(
                room.state.joined,
                room.hung_up.is_some(),
                room.conversation.as_deref(),
                Instant::now(),
            );
            tracing::info!(?gone, "a page went away");
            match gone {
                Gone::Remembered => {
                    tracing::warn!(
                        reason = "page_unload",
                        "the call was not ended by the person; the next page joins it again"
                    );
                    if let Some((id, conversation)) = room.rejoin.current() {
                        let conversation = conversation.map(str::to_owned);
                        if let Some(host) = room.app.try_state::<AppHost>() {
                            host.carry_bind(id, conversation);
                        }
                    }
                    room.rejoin_timer(sidevoice_shared::rejoin::WINDOW + Duration::from_secs(1));
                }
                // The person's hang-up, or a page that was in no call and no call remembered: nothing is carried.
                Gone::Ended => room.carry_drop("hang-up"),
                Gone::NoCall if !room.rejoin.waiting() => room.carry_drop("no call"),
                Gone::NoCall => {}
            }
            // A call live on the page before ends here without a word of the person's: say it, with the page's numbers.
            if room.state.joined || room.holding.is_some() {
                tracing::warn!(
                    reason = "page_load",
                    from_page = room.page,
                    to_page = page,
                    "a page load started during a live call; the page's call ends here"
                );
            }
            room.page = page;
            room.state = CallState::default();
            room.conversation = None;
            room.mic_disabled = false;
            room.rejoin_aborted = false;
            room.hung_up = None;
            room.reported_since = None;
            room.muting = None;
            room.surface = CallSurface::default();
            // The service stays while a rejoin is waited for: ending it would look like a hang-up (the Live Activity and
            // Telecom's call gone), and Android cannot start it again from the background.
            if !room.rejoin.waiting() {
                room.hold(false, None);
            }
            room.sync_gap();
            // The old page's stills go with it (nothing draws them once its call has ended): the new page sends its own.
            room.forgotten.clear();
            if let Err(error) = clear_stills(&room.app) {
                tracing::warn!(target: "stills", os_error = error.raw_os_error(), "the old page's stills were not removed");
            }
            // What the old page's interruptions held is let go first; the new page starts with none.
            room.clear_interruption();
            room.interruptions = Hold::new();
            // The media controls let go too.
            room.media();
        });
    }

    /// The page `page` reports its call: whether it is joined (the green and the red button), since when (`since`, the
    /// page's own mark of that call: a join of the same page later is another call), the conversation it is on
    /// (`conversation`) and its mute (`state`), whether the mute can be used (`mic_disabled`), and what its surfaces show (`surface`).
    pub fn report(
        &self,
        page: u64,
        state: CallState,
        since: Option<f64>,
        conversation: Option<String>,
        mic_disabled: bool,
        surface: crate::surface::Reported,
    ) {
        self.then(move |room| {
            if room.page == page {
                let mut state = state;
                state.joined = after_hang_up(&mut room.hung_up, state.joined, since);
                state.joined = after_abort(&mut room.rejoin_aborted, state.joined);
                room.conversation = conversation;
                // A page that loads after one that was lost in a call is the one to join it again.
                let at = Instant::now();
                let outcome = room.rejoin.page_reported(
                    state.ready,
                    state.joined,
                    room.conversation.as_deref(),
                    at,
                );
                let resumed = matches!(outcome, Report::Joined { .. });
                room.rejoin_outcome(outcome);
                if room.rejoin_stopped && state.ready && !state.joined {
                    room.rejoin_stopped = false;
                    run_on_page(
                        &room.app,
                        serde_json::json!({ "command": "rejoin-stopped", "page": page }),
                    );
                }
                let (joined, reported) = (state.joined, state.mic_enabled);
                room.state = state;
                room.mic_disabled = mic_disabled;
                room.page_mic(reported);
                let mic_enabled = room.state.mic_enabled;
                room.reported_since = since;
                room.surface = crate::surface::surface(&surface, &room.surface);
                room.collect();
                // Not in a call while a lost call is waited for is not a hang-up: the service stays (`rejoin::JOIN_WAIT` ends it).
                if joined || !room.rejoin.waiting() {
                    room.hold(joined, since);
                }
                if resumed && joined && room.holding.is_some() {
                    // The service was started for the call the old page held: it is the new page's call now.
                    room.since = since;
                }
                room.sync_gap();
                room.microphone(mic_enabled, mic_disabled);
                room.show();
                room.media();
            }
        });
    }

    /// The person changed what the headset's double press does (`headset::HeadsetSettings`): the media controls follow, in
    /// order with the rest (Android advertises skip-to-next only while the double press has an action).
    pub fn headset_changed(&self) {
        self.then(|room| room.media());
    }

    /// A headset's button or the lock screen asked to mute or unmute: the other of the app's mute (a headset shows none,
    /// [`Room::toggle_mute`]), in order with the rest.
    pub fn toggle_mute(&self) {
        self.then(|room| room.toggle_mute("headset", None));
    }

    /// The person asked for `action` on one of the call's surfaces outside the service's own events (iOS: a link of the Live
    /// Activity the app was opened with): run on the current page's call.
    pub fn surface_action(&self, action: SurfaceAction) {
        self.then(move |room| room.act(action));
    }

    /// The page `page` hands over the still `id`, a PNG of `px` × `px`: kept on the room's thread, in order with the reports
    /// and the forgetting, and answered once its file is there (so the report that names it comes after it). A still of
    /// a page that has been replaced is nothing.
    pub fn save_still(&self, page: u64, id: String, png: Vec<u8>, px: u32) -> Result<(), String> {
        let (done, kept) = mpsc::channel();
        self.then(move |room| {
            let result = if room.page != page {
                tracing::info!(
                    target: "stills",
                    page,
                    room_page = room.page,
                    "a still of another page was dropped"
                );
                Ok(())
            } else {
                let saved = save_still(&room.app, &id, &png, px).map_err(|error| error.to_string());
                keep_if_saved(&mut room.forgotten, &id, saved)
            };
            let _ = done.send(result);
        });
        kept.recv_timeout(STILL_LIMIT)
            .unwrap_or_else(|_| Err("the room's thread did not answer".into()))
    }

    /// The page `page` shows the stills `ids` no more: their files go once no surface draws them ([`unreferenced`]).
    pub fn forget_stills(&self, page: u64, ids: Vec<String>) {
        self.then(move |room| {
            if room.page == page {
                room.forgotten.extend(ids);
                room.collect();
            }
        });
    }

    /// Quitting (on iOS also the person swiping the app away, `applicationWillTerminate`): the surface ends first, then the
    /// service stops, all before `deadline`. The main thread is held until the process goes, so what the service hands to
    /// the main queue (the Live Activity's end) would never run: the surface is ended here, first and with its own
    /// budget, so a stuck room thread (a start waiting on the main thread) cannot keep it from ending. Each wait is
    /// capped, leaving the rest of the budget to the voice host's release after this.
    pub fn end(&self, deadline: Instant) {
        tracing::info!("call: quitting: ending the call");
        let left = || deadline.saturating_duration_since(Instant::now());
        end_surface_now(left().min(QUIT_SURFACE_LIMIT));
        let (done, finished) = mpsc::channel();
        self.then(move |room| {
            room.hold(false, None);
            room.cue = None;
            let _ = done.send(room.phone.clone());
        });
        let phone = finished.recv_timeout(left().min(QUIT_SERVICE_LIMIT));
        // The thinking sound's player stops here, on the main thread, for the same reason: the voice host's release, which holds this
        // thread, gives the session back.
        load_cue(None);
        if let Ok(phone) = phone {
            phone.cue_loaded(false);
        }
    }
}

impl Room {
    /// Whether the thinking sound may play: a call is held and its audio is open. The audio stays open a moment after a call's
    /// end, so the held call is what tells an ended one.
    fn cue_allowed(&self) -> bool {
        self.phone.cue_refusal(self.holding.is_some()).is_none()
    }

    /// Brings the thinking sound's player to what is known now, after every job of the room's: loaded and silent while the call
    /// may need it, heard while it is due ([`Thinking::due`]).
    fn settle_cue(&mut self) {
        let wanted = self.thinking.when.is_some() && self.cue.is_some() && self.cue_allowed();
        let cue = self.cue.clone().filter(|_| wanted);
        let key = cue.as_ref().map(|cue| cue.key.clone());
        if key != self.cue_loaded {
            self.cue_loaded = key;
            let (phone, loads) = (self.phone.clone(), cue.is_some());
            // Said before it loads and only once it has gone: the end of the call's audio waits for it to go (`PhoneCall::ended`).
            if loads {
                phone.cue_loaded(true);
            }
            self.on_player(move || {
                load_cue(cue);
                phone.cue_loaded(loads);
            });
        }
        let due = if wanted {
            self.thinking
                .due(self.conversation.as_deref(), Instant::now())
        } else {
            Due::No
        };
        // While it is heard, its player is looked at now and then: the system may stop it (a change of the route) or refuse it in the
        // background, and nothing says so.
        match due {
            Due::No => {}
            Due::In(wait) => self.look_at_cue_later(wait),
            Due::Now => self.look_at_cue_later(CUE_CHECK),
        }
        let on = due == Due::Now;
        if on != self.cue_on {
            self.cue_on = on;
            tracing::info!(target: "cue", on, "the thinking sound begins or ends");
            self.on_player(move || sound_cue(on));
        }
    }

    /// The audio is back after an interruption or a reset, which left the thinking sound's player stopped: it is made anew.
    fn reload_cue(&self) {
        if self.cue_loaded.is_some() {
            self.on_player(reload_cue);
        }
    }

    /// A player that stopped, or was refused, plays again; not while the system has the audio, whose end makes it anew.
    fn keep_cue(&self) {
        if self.cue_loaded.is_some() && !self.thinking.held {
            self.on_player(keep_cue);
        }
    }

    /// The player is the main thread's, which takes these in order.
    fn on_player(&self, work: impl FnOnce() + Send + 'static) {
        if self.app.run_on_main_thread(work).is_err() {
            tracing::warn!(target: "cue", "the main thread did not take the thinking sound's change");
        }
    }

    /// Has the room look again in `wait` ([`Room::settle_cue`], after the job): nothing if it looks before that already, since a look
    /// too early asks for the next.
    fn look_at_cue_later(&mut self, wait: Duration) {
        let at = Instant::now() + wait;
        if self.cue_look.is_some_and(|next| next <= at) {
            return;
        }
        self.cue_look = Some(at);
        let app = self.app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(wait);
            if let Some(room) = app.try_state::<RoomCall>() {
                room.then(move |room| {
                    if room.cue_look == Some(at) {
                        room.cue_look = None;
                    }
                    room.keep_cue();
                });
            }
        });
    }

    /// Tells the headset's settings who owns the call now (the system, or the app's own), so that the rows and the presses follow
    /// the call and not the developer option, which applies to the next call.
    fn note_owner(&self) {
        if let Some(settings) = self
            .app
            .try_state::<crate::bridge::headset::HeadsetSettings>()
        {
            settings.call_owner(self.holding.map(|_| self.system));
        }
    }

    /// Starts or stops the call's service, as `joined` says, for the call joined at `since`.
    fn hold(&mut self, joined: bool, since: Option<f64>) {
        if joined == self.holding.is_some() {
            return;
        }
        if joined {
            self.starts += 1;
            let (app, start, page) = (self.app.clone(), self.starts, self.page);
            let details = CallDetails {
                title: self.state.title.trim().to_owned(),
                muted: false,
                surface: self.surface.clone(),
            };
            // The room's call is the app's own unless the developer option turns the system's call on (Android). A voice
            // call's audio that opens meanwhile waits for the system to make its call's audio ready (Telecom's active call
            // and its route); the app's own call waits for no system.
            let system = crate::developer_options::system_call(&self.app);
            // A system's call the system refuses goes on as the app's own, with what the app's own call has (its
            // service, its Live Activity); a refusal of that too leaves the call in front only.
            let kinds: &[bool] = if system { &[true, false] } else { &[false] };
            for &kind in kinds {
                self.phone.system_call(kind);
                let app = app.clone();
                match start_call_service(&self.app, &details, kind, move |event| {
                    on_service_event(&app, start, page, since, event)
                }) {
                    Ok(()) => {
                        self.holding = Some(start);
                        self.system = kind;
                        self.note_owner();
                        self.since = since;
                        // The system is told the page's mute and title at once (`show`), whatever it started with.
                        self.shown = None;
                        tracing::info!(system = kind, "the call started");
                        break;
                    }
                    // The call goes on as the app's own (in front on Android: it does not outlive the screen; on iOS with
                    // the app's own audio session and media controls). Recorded by its code (`not-visible`,
                    // `microphone-permission`, …).
                    Err(error) => {
                        self.phone.system_call(false);
                        // The code the platform gave (`not-visible`, `microphone-permission`, …), when it is one. Never the
                        // error's text (Kotlin's message, the plugin's): this line goes to the public system log.
                        let reason = match &error {
                            sidevoice_mobile_plugin::CallServiceError::Refused {
                                code: Some(code),
                                ..
                            } => sidevoice_shared::logging::checked_code(code),
                            sidevoice_mobile_plugin::CallServiceError::Refused {
                                code: None,
                                ..
                            } => "refused",
                            sidevoice_mobile_plugin::CallServiceError::Unreachable(_) => {
                                "unreachable"
                            }
                        };
                        tracing::error!(
                            system = kind,
                            reason,
                            "the call did not start with this kind of call; the next kind is tried or the call goes without"
                        );
                    }
                }
            }
        } else {
            self.holding = None;
            self.system = false;
            self.note_owner();
            self.clear_interruption();
            self.since = None;
            self.shown = None;
            self.phone.system_call(false);
            if stop_call_service(&self.app).is_err() {
                tracing::warn!("call: the call's service did not stop");
            }
            tracing::info!("call: ended");
        }
    }

    /// Tells the call's service what it shows now, when that changed: the page's conversation, its mute and the call's
    /// surface. At most once every [`UPDATE_INTERVAL`]: a change sooner is shown at its end.
    fn show(&mut self) {
        self.tell(false);
    }

    /// Tells the call's service what it shows now, at once and changed or not, and has its surface drawn again even where
    /// it shows that already (iOS: the Live Activity's toggle, which flips its own face when tapped): after a tap.
    fn refresh(&mut self) {
        self.updated_at = None;
        self.tell(true);
    }

    fn tell(&mut self, again: bool) {
        if self.holding.is_none() {
            return;
        }
        let details = CallDetails {
            title: self.state.title.trim().to_owned(),
            muted: !self.state.mic_enabled,
            surface: self.surface.clone(),
        };
        if !again && self.shown.as_ref() == Some(&details) {
            return;
        }
        if let Some(wait) = update_wait(self.updated_at, Instant::now()) {
            self.show_later(wait);
            return;
        }
        let told = if again {
            refresh_call_service(&self.app, &details)
        } else {
            update_call_service(&self.app, &details)
        };
        match told {
            Ok(()) => {
                self.shown = Some(details);
                self.updated_at = Some(Instant::now());
                self.collect();
            }
            Err(_) => tracing::warn!("call: the system's call was not updated"),
        }
    }

    /// Removes the files of the forgotten stills that neither the surface shown nor the one waiting to be shown draws.
    fn collect(&mut self) {
        let shown = self.shown.as_ref().map(|shown| &shown.surface);
        let surfaces: Vec<&CallSurface> = shown.into_iter().chain([&self.surface]).collect();
        let gone = unreferenced(&self.forgotten, &surfaces);
        let app = self.app.clone();
        retire(&mut self.forgotten, gone, |id| {
            forget_stills(&app, &[id.to_owned()])
        });
    }

    /// Shows the call again in `wait`, once, however many changes come meanwhile.
    fn show_later(&mut self, wait: Duration) {
        if self.update_queued {
            return;
        }
        self.update_queued = true;
        let app = self.app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(wait);
            if let Some(room) = app.try_state::<RoomCall>() {
                room.then(|room| {
                    room.update_queued = false;
                    room.show();
                });
            }
        });
    }

    /// The page this room is for lost a call the person did not end, and is up again: it is told to join `conversation`
    /// again (the page's `rejoin` command, mobile/tauri/js/mobile-bridge.js), with what the person said to that call while
    /// no page heard it, which the voice host kept for loss `id` and this conversation (`AppHost::carried`: the turn that was
    /// open is closed and transcribed first, so the command waits for the old call to be stopped). The host keeps the turns
    /// until the page is in a call (`Room::rejoin_outcome`), so a page lost again before that is handed them again. A join that
    /// fails is the page's to say; one that never starts ends the loss after `JOIN_WAIT`.
    fn rejoin_call(&self, id: u64, conversation: Option<String>) {
        let (app, page) = (self.app.clone(), self.page);
        tracing::info!(target: "intent", page, "the call the page lost is joined again");
        self.rejoin_timer(sidevoice_shared::rejoin::JOIN_WAIT + Duration::from_secs(1));
        tauri::async_runtime::spawn(async move {
            let host = app.try_state::<AppHost>().map(|host| host.inner().clone());
            let turns = match host {
                Some(host) => host.carried(id, conversation.clone()).await,
                None => Vec::new(),
            };
            tracing::info!(target: "intent", turns = turns.len(), "the rejoin carries what was said meanwhile");
            // Sent in order with the room's own jobs, and only if the loss is still waited for: a hang-up while the turns were
            // collected has already told the page to stop (`abort_rejoin`), and this must not follow it.
            if let Some(room) = app.try_state::<RoomCall>() {
                let app = app.clone();
                room.then(move |room| {
                    if room.page == page
                        && room
                            .rejoin
                            .current()
                            .is_some_and(|(current, _)| current == id)
                    {
                        run_on_page(&app, rejoin_request(page, conversation, &turns));
                    }
                });
            }
        });
    }

    /// What a page's report made of the call lost with its page.
    fn rejoin_outcome(&mut self, outcome: Report) {
        match outcome {
            Report::Nothing => {}
            Report::Hand { id, conversation } => self.rejoin_call(id, conversation),
            Report::Joined { id, same } => {
                tracing::info!(target: "intent", same, "the page is in the call it lost; the rejoin is over");
                self.carry_settle(
                    id,
                    if same {
                        "handed over"
                    } else {
                        "another conversation"
                    },
                );
            }
            Report::Lapsed { id } => self.rejoin_lapsed(id),
        }
    }

    /// The wait for a page to join the call it lost ran out: the call is over for real, and nothing carried is kept.
    fn rejoin_lapsed(&mut self, id: u64) {
        tracing::warn!(target: "intent", "the call the page lost was not joined again in time; the call ends");
        self.carry_settle(id, "lapsed");
        self.end_gap_call();
    }

    /// Ends what stayed up for a lost call: the service (its Live Activity, Telecom's call) and the audio session kept.
    fn end_gap_call(&mut self) {
        self.hold(false, None);
        self.media();
        self.stop_audio();
        self.sync_gap();
    }

    /// The audio session is kept exactly while a lost call is waited for.
    fn sync_gap(&self) {
        self.phone.gap(self.rejoin.waiting());
    }

    /// A later check of the wait for a rejoin (nothing reports after the page that never comes up).
    fn rejoin_timer(&self, after: Duration) {
        let app = self.app.clone();
        let _ = std::thread::Builder::new()
            .name("rejoin-timer".into())
            .spawn(move || {
                std::thread::sleep(after);
                if let Some(room) = app.try_state::<RoomCall>() {
                    room.then(|room| {
                        if let Some(id) = room.rejoin.expire(Instant::now()) {
                            room.rejoin_lapsed(id);
                        }
                    });
                }
            });
    }

    /// Drops what was carried for loss `id` (`why`, for the log: never the words).
    fn carry_settle(&self, id: u64, why: &'static str) {
        let app = self.app.clone();
        tauri::async_runtime::spawn(async move {
            if let Some(host) = app.try_state::<AppHost>().map(|host| host.inner().clone()) {
                let dropped = host.carry_settle(id).await;
                tracing::info!(target: "intent", why, dropped, "what was carried for a lost call is settled");
            }
        });
    }

    /// Drops everything carried (`why`): no lost call is waited for.
    fn carry_drop(&self, why: &'static str) {
        let app = self.app.clone();
        tauri::async_runtime::spawn(async move {
            if let Some(host) = app.try_state::<AppHost>().map(|host| host.inner().clone()) {
                let dropped = host.carry_clear().await;
                if dropped > 0 {
                    tracing::info!(target: "intent", why, dropped, "what was carried is dropped");
                }
            }
        });
    }

    /// The person ended the call (a surface's hang-up, the system's, a car or a headset), possibly while the page was away: a
    /// lost call is forgotten with what was carried for it, so that no page joins it again.
    fn forget_lost_call(&mut self) {
        if let Some(id) = self.rejoin.cancel() {
            tracing::info!(target: "intent", "the person ended the call while its page was away; no rejoin");
            self.carry_settle(id, "hang-up");
            self.abort_rejoin();
        }
        self.sync_gap();
    }

    /// The person ended the call (or it was given up) while the page was joining it again: that join is told to stop, or the
    /// page's report of it, with another `since`, would start the call again (`after_hang_up`).
    fn abort_rejoin(&mut self) {
        self.rejoin_aborted = true;
        run_on_page(
            &self.app,
            serde_json::json!({ "command": "rejoin-abort", "page": self.page }),
        );
    }

    /// The page keeps going (the app reloaded it too often): the call is given up and what was carried dropped, and the next
    /// page that is up in no call is told, once, that the call was lost.
    fn give_up_lost_call(&mut self) {
        if let Some(id) = self.rejoin.cancel() {
            self.carry_settle(id, "reloads capped");
            self.abort_rejoin();
        }
        self.carry_drop("reloads capped");
        self.rejoin_stopped = true;
        // The give-up is a hang-up: the page that is up is not remembered as in a call by its next reload, nor is a late
        // report of its rejoin taken for a call (`after_hang_up`).
        self.hung_up = Some(self.reported_since);
        self.state.joined = false;
        self.end_gap_call();
    }

    /// Runs what the person asked for on a surface. Each action has one native owner, the same the page's own button ends
    /// in, and the app calls it itself: with the screen locked the WebView may not run script, so nothing waits for the
    /// page ([`native_action`]). The page is still told, as its own command for its call (its number, and the call's join
    /// mark when its service holds it), and runs it when it runs again: it then shows what was done (its mute, the call
    /// ended), records it as the person's, and does what only it can (tell the room). Asked first, so that the page has it
    /// before anything the native side makes the call tell it.
    fn act(&mut self, action: SurfaceAction) {
        let native = native_action(action);
        tracing::info!(target: "intent", ?action, ?native, "a button on the call's surface asked for an action");
        // The page's mute command is sent by `set_mute`, which every native mute goes through.
        if let Some(mut request) = surface_command(action) {
            request["page"] = self.page.into();
            if let Some(since) = self.since {
                request["since"] = since.into();
            }
            run_on_page(&self.app, request);
        }
        match native {
            NativeAction::Mute(muted) => {
                self.set_mute(muted);
            }
            NativeAction::ToggleMute => {
                let showed = self.shown.as_ref().map(|shown| shown.muted);
                self.toggle_mute("surface", showed);
            }
            NativeAction::CancelInput => {
                self.with_host("cancel-send", |host| async move {
                    host.cancel_microphone_input().await
                });
            }
            NativeAction::Skip => {
                self.with_host("skip", |host| async move {
                    host.skip_playing().await;
                    true
                });
            }
            NativeAction::HangUp => self.hang_up(),
            NativeAction::None => {}
        }
    }

    /// A mute toggle was tapped (`by`: the Live Activity's, a headset's): the mute is set to the other of the one it showed
    /// (`showed`: the mute the app last told it, its face when it was tapped), or of the app's own when it shows none
    /// ([`toggled`]). Never from the value the toggle sends, which a locked phone has sent wrong. The call is drawn again,
    /// changed or not: the toggle flipped its own face, and a tap that changed nothing must not leave it flipped.
    fn toggle_mute(&mut self, by: &str, showed: Option<bool>) {
        let has = !self.state.mic_enabled;
        let muted = toggled(showed, has);
        tracing::info!(
            target: "intent",
            by,
            showed,
            has,
            muted,
            "a toggle of the mute was resolved"
        );
        // A mute set is shown at once (`set_mute`); anything else is drawn again here.
        if muted == has || !self.set_mute(muted) {
            self.refresh();
        }
    }

    /// Runs `work` on the voice host, off the room's thread, and logs whether it found a call (`what` names it).
    fn with_host<F>(&self, what: &'static str, work: impl FnOnce(AppHost) -> F + Send + 'static)
    where
        F: std::future::Future<Output = bool> + Send + 'static,
    {
        let app = self.app.clone();
        tauri::async_runtime::spawn(async move {
            let Some(host) = app.try_state::<AppHost>().map(|host| host.inner().clone()) else {
                tracing::warn!(target: "intent", what, "a button's action found no voice host");
                return;
            };
            let found = work(host).await;
            tracing::info!(target: "intent", what, found, "a button's action was done natively");
        });
    }

    /// Mutes or unmutes the call's microphone: the voice host's own mute of the room's call (the lane the microphone is
    /// routed to; the same mute the page's button makes through `voice_mute`), at once and without the page. The call's
    /// surfaces show it at once (the Live Activity's toggle and the system's call agree with it), and the page is told,
    /// to show it and keep it as the person's when it runs. Nothing while the page's mute cannot be used. Whether it was
    /// set.
    fn set_mute(&mut self, muted: bool) -> bool {
        if self.mic_disabled {
            tracing::info!(target: "intent", muted, "a mute was asked for while the call's mute cannot be used");
            return false;
        }
        self.state.mic_enabled = !muted;
        self.muting = Some(Muting { muted, held: None });
        let mut request =
            serde_json::json!({ "command": "mute", "page": self.page, "muted": muted });
        if let Some(since) = self.since {
            request["since"] = since.into();
        }
        run_on_page(&self.app, request);
        self.with_host(
            if muted { "mute" } else { "unmute" },
            move |host| async move { host.mute_microphone(muted).await },
        );
        // Shown at once, the pill, the tile's badge and the island's glyph in one update: the person is looking at it.
        self.updated_at = None;
        self.show();
        self.media();
        true
    }

    /// Takes the page's report of the microphone (`reported`), or not while a native mute waits for the page
    /// ([`reported_mic`]), and says which.
    fn page_mic(&mut self, reported: bool) {
        let (mic, report) = reported_mic(
            &mut self.muting,
            reported,
            self.mic_disabled,
            self.state.joined,
            Instant::now(),
        );
        let word = |on: bool| if on { "on" } else { "off" };
        match report {
            MicReport::Taken => {}
            MicReport::Held { first } => {
                tracing::info!(
                    target: "intent",
                    reported = word(reported),
                    kept = word(mic),
                    "the page reports another microphone state; a native mute waits for the page to run it"
                );
                if first {
                    self.mute_wait_later();
                }
            }
            MicReport::TimedOut => tracing::warn!(
                target: "intent",
                reported = word(reported),
                wait_ms = MUTE_WAIT.as_millis() as u64,
                "the page did not run the native mute in time; its report is taken"
            ),
        }
        self.state.mic_enabled = mic;
    }

    /// Looks again in [`MUTE_WAIT`]: a page that reports nothing more has its last report taken then, if the mute still
    /// waits for it.
    fn mute_wait_later(&self) {
        let app = self.app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(MUTE_WAIT);
            if let Some(room) = app.try_state::<RoomCall>() {
                room.then(Room::mute_wait_over);
            }
        });
    }

    fn mute_wait_over(&mut self) {
        let Some(Muting {
            held: Some((since, reported)),
            ..
        }) = self.muting
        else {
            return;
        };
        if since.elapsed() < MUTE_WAIT {
            return; // another mute's wait, which looks again itself
        }
        self.page_mic(reported);
        self.microphone(self.state.mic_enabled, self.mic_disabled);
        self.show();
        self.media();
    }

    /// Hangs the call up natively (a surface's hang-up, the system's call ended from outside): its audio stops (what is
    /// said is dropped, every call of the page stops listening and speaking, the microphone is routed nowhere, so the
    /// audio session is given back), its service and Live Activity end, and the page's reports of that call joined are
    /// not taken for it any more ([`after_hang_up`]). The page finishes the hang-up when it runs (the room told, its
    /// lanes disposed of).
    fn hang_up(&mut self) {
        // A hang-up in the gap is the person's: no rejoin, with or without a call on the page.
        self.forget_lost_call();
        if self.holding.is_none() && !self.state.joined {
            tracing::info!(target: "intent", "call: hang-up: no call");
            return;
        }
        self.hung_up = Some(self.reported_since);
        self.state.joined = false;
        self.hold(false, None);
        self.media();
        self.stop_audio();
    }

    /// The voice host stops what the page's calls say and hear, without the page.
    fn stop_audio(&self) {
        self.with_host("hang-up", |host| async move {
            host.skip_playing().await;
            host.stop_calls().await > 0
        });
    }

    /// The media controls follow the page's call (the media controls reach the plugin's Kotlin, which runs on Android's
    /// UI thread: never from there). On iOS they never
    /// show Now Playing (`media_controls`: a headset's presses in a call are call control), so nothing gives way to the call's Live
    /// Activity: the AirPods / Beats Press to Mute follows the call.
    fn media(&self) {
        // What the person chose for the headset: a double press with an action has Android's media session advertise skip-to-next.
        let wanted = self
            .app
            .try_state::<crate::bridge::headset::HeadsetSettings>()
            .is_some_and(|settings| settings.double_press_wanted(self.system));
        let mut state = CallState {
            double_press_wanted: wanted,
            // The call's audio session is active: Press to Mute's observer is added again then (`media_controls`).
            record_active: self.cue_allowed(),
            ..self.state.clone()
        };
        // The call is the person's through the gap, so a headset's press can still hang it up: only where the app's own media
        // controls carry the call (Android without Telecom), not where the system's call or the Live Activity replaces them.
        if self.holding.is_some()
            && self.rejoin.waiting()
            && !self.system
            && !call_replaces_media_controls()
        {
            state.joined = true;
        }
        media_controls::update(&self.app, &state);
    }

    /// What the system said, from `source`. Nothing of it while no room call is held (a try in Settings is not paused).
    fn signal(&mut self, source: Source, signal: Signal) {
        if self.holding.is_none() {
            return;
        }
        let effects = self.interruptions.signal(source, signal);
        self.apply(effects);
    }

    /// The page reports the microphone: after an interruption that does not end by itself, the person's unmute lifts the
    /// pause.
    fn microphone(&mut self, enabled: bool, disabled: bool) {
        let (app, phone) = (self.app.clone(), self.phone.clone());
        let effects = self.interruptions.microphone(
            enabled,
            disabled,
            || phone.reactivate(),
            || match request_call_focus(&app) {
                Ok(()) => true,
                Err(_) => {
                    tracing::warn!("call: the audio focus was not asked for again");
                    false
                }
            },
        );
        self.apply(effects);
    }

    /// The call ends (or its page goes) while interrupted: the playback is let go, so that the next call is not held. The
    /// page gives the mute back itself when its call ends.
    fn clear_interruption(&mut self) {
        let effects = self.interruptions.clear();
        self.apply(effects);
    }

    fn apply(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                // The page mutes (its own mute, remembered by the page as ours).
                Effect::Interrupt => {
                    tracing::info!("call: paused, the system took the audio");
                    run_on_page(
                        &self.app,
                        serde_json::json!({ "command": "interrupt", "page": self.page, "since": self.since }),
                    );
                }
                // The page gives back the mute it took, if it is still the system's.
                Effect::Resume { restore_mic } => run_on_page(
                    &self.app,
                    serde_json::json!({ "command": "resume", "page": self.page, "since": self.since, "restoreMic": restore_mic }),
                ),
                Effect::Playback(held) => {
                    tracing::info!(held, "the call's playback was held or released");
                    if let Some(host) = self.app.try_state::<AppHost>() {
                        host.pause_playback(held);
                    }
                    // The thinking sound's player was stopped by the system with the rest: it plays again when the audio is back.
                    self.thinking.held = held;
                    if !held {
                        self.reload_cue();
                    }
                }
            }
        }
    }
}

/// What the service of start `start`, made for the call of page `page` joined at `since`, reports, as it reports it (it
/// must not wait): an end the app did not ask for hangs that call up, on the room's thread and only while that service
/// is still the one that runs for that page, and on the page only if that call is still the one it has (the page checks
/// `page` and `since` when the command reaches it, which can be after another page or call has taken its place); a
/// change of the audio focus pauses the call or resumes it (an interruption never hangs up).
fn on_service_event(app: &AppHandle, start: u64, page: u64, since: Option<f64>, event: CallEvent) {
    tracing::info!(?event, "the call's service reported an event");
    let Some(room) = app.try_state::<RoomCall>() else {
        return;
    };
    // What only the call of this start, on this page, acts on.
    // The service of a call lost with its page stays through the gap and goes on for the page that rejoins it, so its events are
    // the room's while it is the one that runs (`start`), whichever page it was made for.
    let mine = move |room: &Room| room.holding == Some(start);
    match event {
        CallEvent::Focus { state } => {
            if let Some(signal) = focus_signal(state) {
                room.then(move |room| {
                    if mine(room) {
                        room.signal(Source::Focus, signal);
                    }
                });
            }
            return;
        }
        // On hold: paused as an interruption, resumed when taken off it.
        CallEvent::Held { held } => {
            room.then(move |room| {
                if mine(room) {
                    let signal = if held {
                        Signal::Began
                    } else {
                        Signal::Ended { resume: true }
                    };
                    room.signal(Source::System, signal);
                }
            });
            return;
        }
        // Muted or unmuted from the system's side: the microphone's native mute, and the page's, set to that (nothing if it
        // is so already). The system shows it already: it is not told back.
        CallEvent::Muted { muted } => {
            room.then(move |room| {
                if mine(room) {
                    if let Some(shown) = room.shown.as_mut() {
                        shown.muted = muted;
                    }
                    room.set_mute(muted);
                }
            });
            return;
        }
        // The system made its call's audio ready: a voice call's audio may be waiting for it.
        CallEvent::Audio => {
            room.then(move |room| {
                if mine(room) {
                    room.phone.system_audio_ready();
                }
            });
            return;
        }
        // Asked for on one of the call's surfaces (the notification, the Live Activity): run on the page's call.
        CallEvent::Action { action } => {
            room.then(move |room| {
                if mine(room) {
                    room.act(action);
                } else {
                    tracing::info!(
                        target: "intent",
                        ?action,
                        start,
                        page,
                        holding = ?room.holding,
                        room_page = room.page,
                        "an action of an older call was dropped"
                    );
                    room.refresh();
                }
            });
            return;
        }
        CallEvent::Stopped { .. } => {}
    }
    if let Some(reason) = hang_up_for(&event) {
        room.then(move |room| {
            if !mine(room) {
                return; // an older service's end: the call it was for is over already
            }
            tracing::warn!(?reason, page, "the call was hung up by the service");
            // The page first, so that it has the hang-up before what the stopped calls tell it.
            run_on_page(
                &room.app,
                serde_json::json!({ "command": "hang-up", "page": page, "since": since }),
            );
            // The service is gone: the next join starts another.
            room.holding = None;
            room.system = false;
            room.note_owner();
            room.shown = None;
            room.phone.system_call(false);
            room.clear_interruption();
            room.since = None;
            // The person's, in the gap too: the page that loads is not to join the call again.
            room.forget_lost_call();
            // Hung up natively too, as a surface's hang-up is: the page may not run (the screen locked).
            room.hung_up = Some(since);
            room.state.joined = false;
            room.media();
            room.stop_audio();
        });
    }
}

/// Whether `event` ends the call: the service stopped other than at the app's own request.
fn hang_up_for(event: &CallEvent) -> Option<StopReason> {
    match event {
        CallEvent::Stopped {
            reason: StopReason::Requested,
        } => None,
        CallEvent::Stopped { reason } => Some(*reason),
        CallEvent::Focus { .. }
        | CallEvent::Muted { .. }
        | CallEvent::Held { .. }
        | CallEvent::Audio
        | CallEvent::Action { .. } => None,
    }
}

/// The page's command for what the person asked on a surface (mobile/tauri/js/mobile-bridge.js, sidevoice-shared-tauri's
/// members). None for the mute: [`Room::set_mute`] tells the page the mute it set, as a value (a toggle would have the
/// page flip again what the app has set already).
fn surface_command(action: SurfaceAction) -> Option<serde_json::Value> {
    let command = |name: &str| Some(serde_json::json!({ "command": name }));
    match action {
        SurfaceAction::Mute | SurfaceAction::Unmute | SurfaceAction::ToggleMute => None,
        SurfaceAction::Skip => command("skip-reply"),
        SurfaceAction::CancelSend => command("cancel-input"),
        SurfaceAction::HangUp => command("hang-up"),
        SurfaceAction::OpenConversations => command("open-conversations"),
    }
}

/// What the app does itself for an action asked on a surface, through the owner the page's own button ends in too: the
/// voice host's mute of the room's call (`voice_mute`), its cancel of the unreported turn (`voice_cancel_input`), its
/// cancel of what is said (`voice_cancel_say`), and the call's end (the room's service, and the calls' stop).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NativeAction {
    Mute(bool),
    /// The other of the mute the surface showed ([`Room::toggle_mute`]).
    ToggleMute,
    CancelInput,
    Skip,
    HangUp,
    /// Nothing native: only the page can (open its list of conversations, with the app in front).
    None,
}

fn native_action(action: SurfaceAction) -> NativeAction {
    match action {
        SurfaceAction::Mute => NativeAction::Mute(true),
        SurfaceAction::Unmute => NativeAction::Mute(false),
        SurfaceAction::ToggleMute => NativeAction::ToggleMute,
        SurfaceAction::Skip => NativeAction::Skip,
        SurfaceAction::CancelSend => NativeAction::CancelInput,
        SurfaceAction::HangUp => NativeAction::HangUp,
        SurfaceAction::OpenConversations => NativeAction::None,
    }
}

/// The mute a tap on a mute toggle asks for: the other of the one it showed, or of the app's (`muted`) when it shows none.
fn toggled(showed: Option<bool>, muted: bool) -> bool {
    !showed.unwrap_or(muted)
}

/// How long the page may go on reporting the other mute, once it reports again after a mute the app set natively, before
/// its report is taken: a page that runs has run the mute by then, so one that still disagrees did not take it (its
/// command refused, its toggle failed). Counted from its first such report, not from the mute: a locked phone's page may
/// not run, nor report, for minutes.
const MUTE_WAIT: Duration = Duration::from_secs(3);

/// A mute the app set natively, waiting for the page to report it ([`reported_mic`]).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Muting {
    muted: bool,
    /// Since when the page has reported the other mute, and the microphone it last reported (`None`: not yet).
    held: Option<(Instant, bool)>,
}

/// What became of a page's report of the microphone ([`reported_mic`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MicReport {
    /// Taken: no native mute waits, or the report ends the wait.
    Taken,
    /// Not taken: the page has not run the mute yet. `first`: its first such report since the mute.
    Held { first: bool },
    /// Taken: the page has reported the other mute for [`MUTE_WAIT`]; the wait ends.
    TimedOut,
}

/// The microphone a page's report says is on (`reported`, at `now`), after the app set the mute natively (`muting`): a
/// report that disagrees is one the page sent before it ran that mute (a surface's, while the page did not run), and is
/// not taken, for up to [`MUTE_WAIT`]; one that agrees, or one of a mute that cannot be used or of no call, is the page's
/// again and ends the wait.
fn reported_mic(
    muting: &mut Option<Muting>,
    reported: bool,
    disabled: bool,
    joined: bool,
    now: Instant,
) -> (bool, MicReport) {
    match muting {
        Some(wait) if joined && !disabled && reported == wait.muted => {
            let muted = wait.muted;
            let first = wait.held.is_none();
            let since = wait.held.map_or(now, |(since, _)| since);
            wait.held = Some((since, reported));
            if now.saturating_duration_since(since) >= MUTE_WAIT {
                *muting = None;
                (reported, MicReport::TimedOut)
            } else {
                (!muted, MicReport::Held { first })
            }
        }
        _ => {
            *muting = None;
            (reported, MicReport::Taken)
        }
    }
}

/// Whether the page's report of a call `joined` at `since` holds the call, the app having hung up natively the call joined
/// at `hung_up`: not while it reports that call joined (it has not run the hang-up yet); its report of no call, or of
/// another call, is its own again and forgets the hang-up.
fn after_hang_up(hung_up: &mut Option<Option<f64>>, joined: bool, since: Option<f64>) -> bool {
    match *hung_up {
        Some(ended) if joined && ended == since => false,
        _ => {
            *hung_up = None;
            joined
        }
    }
}

/// Whether the page's report holds a call after its rejoin was aborted: not while it reports one joined (its join was queued
/// before it heard the abort, and its mark is new, so `after_hang_up` would take it for another call); its report of none is its
/// own again.
fn after_abort(aborted: &mut bool, joined: bool) -> bool {
    if !*aborted {
        return joined;
    }
    if !joined {
        *aborted = false;
    }
    false
}

/// Runs one of the shared commands on the room through the page's `run`: `request` is `{command, …}` (`hang-up`,
/// `toggle-mute`, …), and with `page` and `since` it runs only on that page's call joined then (mobile/tauri/js/mobile-bridge.js).
/// The `rejoin` command for the page `page`: the conversation to join and the turns said meanwhile, each with how long ago it
/// ended and whether the page that went was told it started.
fn rejoin_request(
    page: u64,
    conversation: Option<String>,
    turns: &[sidevoice_shared::voice::carry::CarriedTurn],
) -> serde_json::Value {
    serde_json::json!({
        "command": "rejoin",
        "page": page,
        "threadId": conversation,
        "turns": turns,
    })
}

pub fn run_on_page(app: &AppHandle, request: serde_json::Value) {
    if let Some(window) = app.get_webview_window(crate::WINDOW) {
        let _ = window.eval(format!(
            "window.__sidevoiceHost && window.__sidevoiceHost.run({request});"
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sidevoice_mobile_plugin::FocusState;

    #[test]
    fn only_an_end_the_app_did_not_ask_for_hangs_up() {
        for reason in [
            StopReason::HangUp,
            StopReason::TaskRemoved,
            StopReason::System,
        ] {
            assert_eq!(hang_up_for(&CallEvent::Stopped { reason }), Some(reason));
        }
        assert_eq!(
            hang_up_for(&CallEvent::Stopped {
                reason: StopReason::Requested
            }),
            None
        );
        for event in [
            CallEvent::Focus {
                state: FocusState::Lost,
            },
            CallEvent::Muted { muted: true },
            CallEvent::Held { held: true },
            CallEvent::Audio,
            CallEvent::Action {
                action: SurfaceAction::HangUp,
            },
        ] {
            assert_eq!(hang_up_for(&event), None, "{event:?}");
        }
    }

    #[test]
    fn a_surface_s_action_is_the_page_s_own_command() {
        for action in [
            SurfaceAction::Mute,
            SurfaceAction::Unmute,
            SurfaceAction::ToggleMute,
        ] {
            assert_eq!(surface_command(action), None, "{action:?}");
        }
        for (action, command) in [
            (SurfaceAction::Skip, r#"{"command":"skip-reply"}"#),
            (SurfaceAction::CancelSend, r#"{"command":"cancel-input"}"#),
            (SurfaceAction::HangUp, r#"{"command":"hang-up"}"#),
            (
                SurfaceAction::OpenConversations,
                r#"{"command":"open-conversations"}"#,
            ),
        ] {
            assert_eq!(
                surface_command(action),
                Some(serde_json::from_str::<serde_json::Value>(command).unwrap()),
                "{action:?}"
            );
        }
    }

    #[test]
    fn every_call_action_of_a_surface_has_a_native_owner() {
        for (action, native) in [
            (SurfaceAction::Mute, NativeAction::Mute(true)),
            (SurfaceAction::Unmute, NativeAction::Mute(false)),
            (SurfaceAction::ToggleMute, NativeAction::ToggleMute),
            (SurfaceAction::Skip, NativeAction::Skip),
            (SurfaceAction::CancelSend, NativeAction::CancelInput),
            (SurfaceAction::HangUp, NativeAction::HangUp),
            (SurfaceAction::OpenConversations, NativeAction::None),
        ] {
            assert_eq!(native_action(action), native, "{action:?}");
        }
    }

    #[test]
    fn a_tap_on_a_mute_toggle_does_what_it_showed() {
        for has in [false, true] {
            assert!(toggled(Some(false), has), "it showed live: mute");
            assert!(!toggled(Some(true), has), "it showed muted: unmute");
        }
        assert!(toggled(None, false), "a headset: the other of the app's");
        assert!(!toggled(None, true));
    }

    #[test]
    fn a_mute_set_natively_is_not_undone_by_the_page_s_late_reports() {
        let t0 = Instant::now();
        let wait = |muted| Some(Muting { muted, held: None });
        let mut muting = wait(true);
        assert_eq!(
            reported_mic(&mut muting, true, false, true, t0),
            (false, MicReport::Held { first: true }),
            "a report from before the mute"
        );
        assert_eq!(
            reported_mic(&mut muting, true, false, true, t0 + Duration::from_secs(1)),
            (false, MicReport::Held { first: false }),
            "kept until the page follows"
        );
        assert_eq!(
            reported_mic(&mut muting, false, false, true, t0 + Duration::from_secs(2)),
            (false, MicReport::Taken),
            "the page muted"
        );
        assert_eq!(muting, None);
        assert_eq!(
            reported_mic(&mut muting, true, false, true, t0),
            (true, MicReport::Taken),
            "the person unmuted in the app"
        );

        let mut muting = wait(false);
        assert_eq!(
            reported_mic(&mut muting, false, false, true, t0),
            (true, MicReport::Held { first: true }),
            "an unmute too"
        );
        assert_eq!(
            reported_mic(&mut muting, true, false, true, t0),
            (true, MicReport::Taken)
        );
        assert_eq!(muting, None);

        for (disabled, joined) in [(true, true), (false, false)] {
            let mut muting = wait(true);
            assert_eq!(
                reported_mic(&mut muting, true, disabled, joined, t0),
                (true, MicReport::Taken)
            );
            assert_eq!(muting, None, "disabled {disabled}, joined {joined}");
        }
    }

    #[test]
    fn a_page_that_does_not_follow_a_native_mute_is_taken_again_in_a_few_seconds() {
        let t0 = Instant::now();
        let mut muting = Some(Muting {
            muted: true,
            held: None,
        });
        // Counted from the page's first report after the mute, however long the phone was locked before it.
        assert_eq!(
            reported_mic(&mut muting, true, false, true, t0),
            (false, MicReport::Held { first: true })
        );
        let almost = t0 + MUTE_WAIT - Duration::from_millis(1);
        assert!(!reported_mic(&mut muting, true, false, true, almost).0);
        assert_eq!(
            reported_mic(&mut muting, true, false, true, t0 + MUTE_WAIT),
            (true, MicReport::TimedOut)
        );
        assert_eq!(muting, None);
    }

    #[test]
    fn a_call_hung_up_natively_is_not_started_again_by_the_page_s_late_reports() {
        let mut hung_up = Some(Some(1.0));
        assert!(
            !after_hang_up(&mut hung_up, true, Some(1.0)),
            "that call, still joined"
        );
        assert_eq!(hung_up, Some(Some(1.0)), "kept until the page follows");
        assert!(
            !after_hang_up(&mut hung_up, false, None),
            "the page hung up"
        );
        assert_eq!(hung_up, None);
        assert!(
            after_hang_up(&mut hung_up, true, Some(2.0)),
            "the next call holds"
        );

        let mut hung_up = Some(Some(1.0));
        assert!(
            after_hang_up(&mut hung_up, true, Some(2.0)),
            "another call holds"
        );
        assert_eq!(hung_up, None);

        // A call the service never held (no join mark).
        let mut hung_up = Some(None);
        assert!(!after_hang_up(&mut hung_up, true, None));
        let mut none = None;
        assert!(after_hang_up(&mut none, true, Some(3.0)));
    }

    #[test]
    fn a_forgotten_still_s_file_stays_while_a_surface_draws_it() {
        use sidevoice_mobile_plugin::{Other, Still};
        let still = |id: &str| {
            Some(Still {
                id: id.into(),
                k: 1.0,
                file: String::new(),
            })
        };
        let shown = CallSurface {
            still: still("t1#240"),
            others: vec![Other {
                title: "B".into(),
                still: still("t2#108"),
            }],
            ..CallSurface::default()
        };
        let next = CallSurface {
            still: still("t1#240"),
            ..CallSurface::default()
        };
        let forgotten: BTreeSet<String> = ["t2#108", "t3#108"].map(String::from).into();
        // The service still shows t2's face, waiting for the next update: only t3 goes.
        assert_eq!(unreferenced(&forgotten, &[&shown, &next]), ["t3#108"]);
        // Once the update without it is shown, t2 goes too.
        assert_eq!(
            unreferenced(&forgotten, &[&next, &next]),
            ["t2#108", "t3#108"]
        );
        assert!(unreferenced(&BTreeSet::new(), &[&shown]).is_empty());
    }

    #[test]
    fn the_service_is_updated_at_most_once_an_interval() {
        let now = Instant::now();
        assert_eq!(
            update_wait(None, now),
            None,
            "the first update goes at once"
        );
        assert_eq!(update_wait(Some(now), now), Some(UPDATE_INTERVAL));
        let later = now + UPDATE_INTERVAL / 5;
        assert_eq!(update_wait(Some(now), later), Some(UPDATE_INTERVAL * 4 / 5));
        assert_eq!(update_wait(Some(now), now + UPDATE_INTERVAL), None);
        assert_eq!(update_wait(Some(now), now + UPDATE_INTERVAL * 3), None);
    }

    #[test]
    fn a_cue_plays_only_in_a_held_call_with_its_audio_open_and_a_refusal_says_why() {
        let open = Audio {
            open: true,
            system: SystemAudio::None,
            ..Audio::default()
        };
        assert_eq!(cue_refusal(true, &open), None);
        assert_eq!(
            cue_refusal(false, &open).as_deref(),
            Some("no call is held (system's call: None)")
        );
        let closed = Audio {
            open: false,
            system: SystemAudio::Pending,
            ..Audio::default()
        };
        assert_eq!(
            cue_refusal(true, &closed).as_deref(),
            Some("no voice call's audio is open (system's call: Pending)")
        );
        assert_eq!(
            cue_refusal(false, &closed).as_deref(),
            Some("no call is held, no voice call's audio is open (system's call: Pending)")
        );
    }

    #[test]
    fn without_a_system_s_call_the_app_activates_the_session_itself() {
        assert_eq!(SystemAudio::None.gate(false), Gate::Activate);
        // A report for a call that is not the system's any more changes nothing.
        assert_eq!(SystemAudio::None.ready(), SystemAudio::None);
        assert_eq!(SystemAudio::None.call(false), SystemAudio::None);
    }

    #[test]
    fn an_app_owned_call_activates_the_default_mode_and_a_system_owned_one_waits() {
        // The app's own call is no system's call, so the app activates the session (`call_audio`); a system's call is
        // waited for.
        let own = SystemAudio::None.call(false);
        assert_eq!(own.gate(false), Gate::Activate);
        assert_eq!(mode_for(None), SessionMode::Default);
        assert_eq!(SystemAudio::None.call(true).gate(false), Gate::Wait);
        // A stale system's call (it ended, or the system refused it and it went on as the app's own) never keeps the app
        // from activating its session.
        assert_eq!(SystemAudio::Active.call(false).gate(false), Gate::Activate);
    }

    #[test]
    fn the_audio_of_a_system_s_call_waits_until_the_system_makes_it_ready() {
        let starting = SystemAudio::None.call(true);
        assert_eq!(starting, SystemAudio::Pending);
        assert_eq!(starting.gate(false), Gate::Wait);
        // Telecom's call active with its route settled, or Telecom refusing it.
        let ready = starting.ready();
        assert_eq!(ready.gate(false), Gate::Open);
        assert_eq!(ready.gate(true), Gate::Open);
        // The join reported again does not take the readiness back.
        assert_eq!(ready.call(true), SystemAudio::Active);
    }

    #[test]
    fn past_the_wait_the_audio_is_refused() {
        assert!(matches!(SystemAudio::Pending.gate(true), Gate::Refuse(_)));
    }

    #[test]
    fn the_call_s_end_gives_the_session_back_to_the_app() {
        for now in [SystemAudio::Pending, SystemAudio::Active] {
            assert_eq!(now.call(false).gate(false), Gate::Activate, "{now:?}");
        }
    }

    #[test]
    fn a_waiting_start_opens_when_the_system_says_ready() {
        let phone = Arc::new(PhoneCall::default());
        phone.system_call(true);
        let waiting = {
            let phone = phone.clone();
            std::thread::spawn(move || phone.starting())
        };
        std::thread::sleep(Duration::from_millis(50));
        assert!(!waiting.is_finished());
        phone.system_audio_ready();
        assert_eq!(waiting.join().unwrap(), Ok(()));
        assert!(phone.audio.lock().unwrap().open);
    }

    #[test]
    fn the_session_is_play_and_record_on_the_loudspeaker_with_bluetooth_in_either_mode() {
        for mode in [SessionMode::Default, SessionMode::VoiceChat] {
            assert_eq!(
                call_audio(mode),
                SessionConfig {
                    mode,
                    speaker: true,
                    bluetooth: true
                }
            );
        }
    }

    #[test]
    fn the_phone_itself_plays_in_the_default_mode_and_any_other_route_in_voice_chat() {
        assert_eq!(mode_for(Some(true)), SessionMode::Default);
        assert_eq!(mode_for(Some(false)), SessionMode::VoiceChat);
        // No session or no output to read: the loud mode, as a call on the phone's own speaker.
        assert_eq!(mode_for(None), SessionMode::Default);
    }

    #[test]
    fn a_route_change_leaves_the_mode_alone_while_no_voice_call_s_audio_is_open() {
        let phone = PhoneCall::default();
        phone.audio.lock().unwrap().declared = Some(SessionMode::Default);
        phone.follow_route("route change: reason newDeviceAvailable");
        assert_eq!(
            phone.audio.lock().unwrap().declared,
            Some(SessionMode::Default)
        );
    }

    #[test]
    fn a_still_whose_file_did_not_go_stays_pending() {
        let mut forgotten: BTreeSet<String> = ["a", "b", "c"].map(String::from).into();
        let gone = ["a", "b"].map(String::from).to_vec();
        retire(&mut forgotten, gone.clone(), |id| match id {
            "a" => Err(std::io::Error::other("busy")),
            _ => Ok(()),
        });
        assert_eq!(forgotten, ["a", "c"].map(String::from).into());
        retire(&mut forgotten, gone, |_| Ok(()));
        assert_eq!(forgotten, ["c"].map(String::from).into());
    }

    #[test]
    fn only_a_kept_still_cancels_its_pending_forgetting() {
        let mut forgotten: BTreeSet<String> = ["a"].map(String::from).into();
        assert_eq!(
            keep_if_saved(&mut forgotten, "a", Err("image")),
            Err("image")
        );
        assert!(forgotten.contains("a"));
        assert_eq!(keep_if_saved::<&str>(&mut forgotten, "a", Ok(())), Ok(()));
        assert!(forgotten.is_empty());
    }
}

#[cfg(test)]
mod rejoin_tests {
    use super::*;

    #[test]
    fn the_session_is_kept_through_the_wait_for_a_rejoin_and_owed_back_after() {
        let phone = PhoneCall::default();
        phone.audio.lock().unwrap().open = true;
        phone.gap(true);
        phone.ended();
        let audio = phone.audio.lock().unwrap();
        assert!(!audio.open);
        assert!(audio.release_owed, "not given back while the wait lasts");
    }

    #[test]
    fn the_rejoin_command_names_the_page_the_conversation_and_what_was_said() {
        let request = rejoin_request(7, Some("node|thread".into()), &[]);
        assert_eq!(
            request,
            serde_json::json!({ "command": "rejoin", "page": 7, "threadId": "node|thread", "turns": [] })
        );
    }
}

#[cfg(test)]
mod give_up_tests {
    use super::*;
    use sidevoice_shared::rejoin::{Gone, Rejoin};

    /// A give-up is a hang-up (`Room::give_up_lost_call` marks `hung_up` and no call joined): the next reload of the page that
    /// rejoined in the meantime does not remember the call again.
    #[test]
    fn a_given_up_call_is_not_remembered_by_the_next_reload() {
        let mut rejoin = Rejoin::default();
        let mut hung_up = Some(None); // what the give-up leaves
        let at = Instant::now();
        // The page rejoining reports the call joined with its own mark: still the give-up's, until the abort.
        assert!(!after_hang_up(&mut hung_up, true, None));
        assert_eq!(
            rejoin.page_gone(false, hung_up.is_some(), Some("t"), at),
            Gone::Ended
        );
        assert!(!rejoin.waiting());
    }

    #[test]
    fn a_hang_up_between_the_hand_and_the_join_ends_the_loss_the_page_was_told() {
        let mut rejoin = Rejoin::default();
        let at = Instant::now();
        rejoin.page_gone(true, false, Some("t"), at);
        assert!(matches!(
            rejoin.page_reported(true, false, None, at),
            sidevoice_shared::rejoin::Report::Hand { id: 1, .. }
        ));
        assert_eq!(
            rejoin.cancel(),
            Some(1),
            "the hang-up forgets it, and the page is told to stop"
        );
        assert!(
            rejoin.current().is_none(),
            "so a late rejoin command is not sent"
        );
    }
}

#[cfg(test)]
mod abort_tests {
    use super::*;

    #[test]
    fn a_joined_report_queued_before_the_abort_is_not_a_call_whatever_its_mark() {
        let mut aborted = true;
        assert!(
            !after_abort(&mut aborted, true),
            "the rejoining page's join, with a new mark"
        );
        assert!(aborted, "and the next one too");
        assert!(!after_abort(&mut aborted, true));
        assert!(!after_abort(&mut aborted, false));
        assert!(!aborted, "its report of none is its own again");
        assert!(
            after_abort(&mut aborted, true),
            "a call joined after that is the person's"
        );
    }
}
