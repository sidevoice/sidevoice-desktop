//! The native voice host's calls (`window.__sidevoiceHost.host.voice`, docs/BRIDGE.md → "The voice call"), apart from
//! the app: one lane of the shared microphone and speaker per call, the call on it (sidevoice-voice's `VoiceCall`,
//! which loads only the halves it has), what it tells the page, and what a stopped call or a preload keeps loaded for
//! its idle minutes. The commands that reach it from the page, and the engine it takes its models from, are in
//! `voice.rs`.

use std::collections::{HashMap, HashSet, VecDeque};
use std::future::Future;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

use super::carry::{CarriedTurn, Carry, OpenTurns, TRANSCRIPTION_WAIT};
use super::meters::Meters;
use super::{self as choice, VoiceSettings};
use crate::call_link::RoomWord;
use futures_util::StreamExt;
use serde::Serialize;
use serde_json::{json, Value};
use sidevoice_voice::{
    AudioIo, Events, InputPort, Listening, NativeDevices, PlaybackState, SayCancel, SayEvent, SayOptions, SayOutcome,
    SharedNativeAudio, StartOptions, StopReason, Take, TurnEvent, VoiceCall, VoiceEvent,
};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

use super::models::{Halves, ModelCache};

mod pause;
#[cfg(test)]
mod tests;

/// The keeps (`VoiceState::keep`) still waiting to let go, for CI's memory run.
#[cfg(feature = "probe")]
static PENDING_KEEPS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// How long the models of a stopped call, or of a preload, stay loaded when the settings do not say, in minutes.
pub const IDLE_UNLOAD_MINUTES: u32 = 10;

/// The microphone and the speaker every call's lane is attached to: the device's own (`SharedNativeAudio`), or a
/// stand-in.
pub trait LaneAudio: Send + Sync + 'static {
    /// What routes the microphone to one lane.
    type Port: Send + Sync + 'static;
    /// A new lane: one call's own audio, and the port that routes the microphone to it.
    fn attach(&self) -> (Box<dyn AudioIo>, Self::Port);
    /// Routes the microphone to `target`'s lane from the next frame on, silence to every other; `None` silences all.
    fn route_input(&self, target: Option<&Self::Port>) -> impl Future<Output = Result<(), String>> + Send;
}

impl LaneAudio for SharedNativeAudio {
    type Port = InputPort;

    fn attach(&self) -> (Box<dyn AudioIo>, InputPort) {
        SharedNativeAudio::attach(self)
    }

    fn route_input(&self, target: Option<&InputPort>) -> impl Future<Output = Result<(), String>> + Send {
        SharedNativeAudio::route_input(self, target)
    }
}

/// What the app does around its calls' audio: before the first voice call of the host opens the microphone and the
/// speaker, and after the last one's audio has stopped. A phone holds the audio session for it (iOS activates it, and
/// deactivates it after), so every voice call counts: the room's, and a try in Settings.
pub trait CallActivity: Send + Sync + 'static {
    /// The first call's audio is about to open. `Err` with a stable code (sidevoice-voice's, as
    /// `audio-session-activate-failed`) refuses that start: the call is not made.
    fn starting(&self) -> Result<(), String>;
    /// The last call's audio has stopped.
    fn ended(&self);
    /// Someone is heard on a call, the person in a turn or the agent aloud (`true`), or nobody is any more.
    fn heard(&self, _heard: bool) {}
    /// The room said `word` over call link `link` (`crate::call_link`), whether or not the page runs to read it.
    fn room_said(&self, _link: u64, _word: RoomWord) {}
}

/// An app with nothing to do around its calls (the desktop: its audio is the system's to share).
pub struct NoCallActivity;

impl CallActivity for NoCallActivity {
    fn starting(&self) -> Result<(), String> {
        Ok(())
    }

    fn ended(&self) {}
}

/// How many lanes have a call that started and has not stopped, and the app's [`CallActivity`], told the first start and
/// the last end.
#[derive(Default)]
pub struct ActiveCalls {
    running: Mutex<usize>,
    /// How many calls someone is heard on ([`Heard`]).
    heard: Mutex<usize>,
    activity: OnceLock<Arc<dyn CallActivity>>,
}

impl ActiveCalls {
    /// The app's observer, once.
    pub fn observe(&self, activity: Arc<dyn CallActivity>) {
        let _ = self.activity.set(activity);
    }

    /// A call starts: the first one asks the app first, which may refuse it.
    fn begin(&self) -> Result<(), String> {
        let mut running = self.running.lock().unwrap();
        if *running == 0 {
            if let Some(activity) = self.activity.get() {
                activity.starting()?;
            }
        }
        *running += 1;
        Ok(())
    }

    /// A call that started has stopped: the last one tells the app.
    fn end(&self) {
        let mut running = self.running.lock().unwrap();
        *running = running.saturating_sub(1);
        if *running == 0 {
            if let Some(activity) = self.activity.get() {
                activity.ended();
            }
        }
    }
}

/// Whether someone is heard on one call: the person, from a turn's start to its words (a pause in it included), or the agent
/// while its voice sounds. The app is told when the first call has someone and when the last has nobody; a call that is gone
/// has nobody.
struct Heard {
    active: Arc<ActiveCalls>,
    turns: HashSet<String>,
    playing: bool,
    told: bool,
}

impl Heard {
    fn new(active: Arc<ActiveCalls>) -> Heard {
        Heard { active, turns: HashSet::new(), playing: false, told: false }
    }

    fn event(&mut self, event: &VoiceEvent) {
        match event {
            VoiceEvent::Turn(TurnEvent::Started { turn_id, .. }) => {
                self.turns.insert(turn_id.clone());
            }
            VoiceEvent::Turn(TurnEvent::Finished { turn_id, .. } | TurnEvent::Cancelled { turn_id, .. }) => {
                self.turns.remove(turn_id);
            }
            VoiceEvent::State(state) => self.playing = state.playback == PlaybackState::Playing,
            _ => return,
        }
        self.tell(self.playing || !self.turns.is_empty());
    }

    fn tell(&mut self, heard: bool) {
        if std::mem::replace(&mut self.told, heard) == heard {
            return;
        }
        let mut calls = self.active.heard.lock().unwrap();
        let before = *calls > 0;
        *calls = if heard { *calls + 1 } else { calls.saturating_sub(1) };
        if before != (*calls > 0) {
            if let Some(activity) = self.active.activity.get() {
                activity.heard(heard);
            }
        }
    }
}

impl Drop for Heard {
    fn drop(&mut self) {
        self.tell(false);
    }
}

/// Where the call's events go: the room page (`to_page`), as JSON.
pub type Page = Arc<dyn Fn(Value) + Send + Sync>;

/// What a call runs now: the person's settings and the halves the app made from them.
#[derive(Clone)]
pub struct Applied {
    pub settings: VoiceSettings,
    pub halves: Halves,
}

impl Applied {
    /// How long the models stay loaded once nothing holds them, in minutes.
    pub fn idle_minutes(&self) -> u32 {
        self.settings.idle_unload_minutes.unwrap_or(IDLE_UNLOAD_MINUTES)
    }
}

/// One native host owns the devices and the loaded model instances. Every call has its own audio lane, VAD stream,
/// recognition state, playback, and event stream.
pub struct VoiceState<A: LaneAudio = SharedNativeAudio> {
    calls: tokio::sync::Mutex<HashMap<String, Arc<CallLane<A::Port>>>>,
    audio: A,
    pub model_cache: Arc<ModelCache>,
    /// The lane the microphone is routed to, by the lane itself and not by its key: once a lane has gone, a newer page can
    /// make a lane under the same key, and what clears the route of the one that went must not clear the new one's.
    route: tokio::sync::Mutex<Option<Weak<CallLane<A::Port>>>>,
    pub devices: NativeDevices,
    pub watching: AtomicBool,
    /// The generation of the current page: the one place that counts them (the host's sinks read it too). A lane or a
    /// route is made for a page only while it is the current one, checked under the lock that makes it.
    pub page: Arc<AtomicU64>,
    /// How long an idle minute is: a minute.
    pub minute: Duration,
    /// The tasks keeping a stopped call's or a preload's models for their idle minutes.
    keeping: Mutex<Vec<JoinHandle<()>>>,
    /// Quitting: nothing is kept any more; what would be is let go at once.
    closing: AtomicBool,
    /// The calls that run, for the app's [`CallActivity`].
    pub active: Arc<ActiveCalls>,
    /// What the calls play, held back while the system has the audio taken away (`pause_playback`).
    pause: pause::PlaybackPause,
    /// Whether the page can draw the meters now: false while the app is in the background or its screen is locked, when the
    /// system has suspended the page and a level handed to it would only queue (`set_page_shown`).
    page_shown: Arc<AtomicBool>,
    /// What the person said to calls whose page was gone, for the next page (`voice::carry`).
    pub carry: Arc<Carry>,
    /// Held while the lanes of pages that went are cleared, so that the turns they kept are asked for once it is done.
    clearing: tokio::sync::Mutex<()>,
}

pub struct CallLane<P> {
    /// The generation of the page that made the lane (`VoiceState::create_call_in`): a page owns its lanes only.
    page: u64,
    call: tokio::sync::Mutex<Option<Running>>,
    /// Held while a change of the call's settings is made, so that changes are made one after the other, in the order
    /// they were asked.
    pub changing: tokio::sync::Mutex<()>,
    io: Mutex<Option<Box<dyn AudioIo>>>,
    input: P,
    /// What the page last asked of `mute`, kept from the lane's creation: the call is made with it.
    muted: AtomicBool,
    /// Whether the lane's call started and is counted in `active`, until its audio has stopped (`forward`).
    counted: Arc<AtomicBool>,
    /// Whether the lane's call was asked to stop: the idle state after it says its audio has stopped.
    stopping: Arc<AtomicBool>,
    active: Arc<ActiveCalls>,
    lifecycle: Arc<Mutex<Lifecycle>>,
    /// Whether the lane was released; held while an event is handed to the page, so that once it is set nothing
    /// reaches the page again (see `CallLane::release`).
    released: Arc<Mutex<bool>>,
    sayings: Arc<Mutex<HashMap<String, SayCancel>>>,
    /// The tasks handing each saying's steps to the page, up to its `done`.
    telling: Mutex<Vec<JoinHandle<()>>>,
    /// Whether the page that owns the lane is gone (reloaded, or its web view's process ended): what the person finishes
    /// saying is kept for the next page and nothing else reaches a page (`voice::carry`).
    carrying: Arc<AtomicBool>,
    /// The turns of the person's open on the lane's call.
    open_turns: Arc<OpenTurns>,
}

/// The lane's call, and what it was made of.
struct Running {
    call: VoiceCall,
    applied: Applied,
}

impl Default for VoiceState {
    fn default() -> Self {
        let devices = NativeDevices::default();
        Self::new(SharedNativeAudio::new(devices.clone()), devices)
    }
}

fn valid_key(key: &str) -> bool {
    !key.is_empty() && key.len() <= 64 && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn not_started() -> Refusal {
    refusal("voice_not_started", "The call has not started.")
}

/// `voice_failed` with the call's own `code`, after `what`.
pub fn failed(what: &str, code: String) -> Refusal {
    let mut refused = refusal("voice_failed", format!("{what}: {code}."));
    refused.params.insert("code".into(), json!(code));
    refused
}

impl<A: LaneAudio> VoiceState<A> {
    /// How long an idle minute is: a minute; CI's probe build can shorten it.
    fn idle_minute() -> Duration {
        #[cfg(feature = "probe")]
        {
            // With `SIDEVOICE_DEBUG_IDLE_MINUTE_MS`, how long it is: the models of a stopped call stay loaded for
            // `idle_unload_minutes` of them, so `probe memory` can wait for them to be let go.
            let millis = std::env::var("SIDEVOICE_DEBUG_IDLE_MINUTE_MS").ok().and_then(|v| v.parse::<u64>().ok());
            if let Some(millis) = millis.filter(|&m| crate::debug::enabled() && m > 0) {
                return Duration::from_millis(millis);
            }
        }
        Duration::from_secs(60)
    }

    pub fn new(audio: A, devices: NativeDevices) -> Self {
        Self {
            calls: tokio::sync::Mutex::new(HashMap::new()),
            audio,
            model_cache: Arc::new(ModelCache::default()),
            route: tokio::sync::Mutex::new(None),
            devices,
            watching: AtomicBool::new(false),
            page: Arc::default(),
            // CI's memory run shortens the minute so that the models' release is waited for (`idle_minute`).
            minute: Self::idle_minute(),
            keeping: Mutex::new(Vec::new()),
            closing: AtomicBool::new(false),
            active: Arc::default(),
            pause: pause::PlaybackPause::default(),
            page_shown: Arc::new(AtomicBool::new(true)),
            carry: Arc::default(),
            clearing: tokio::sync::Mutex::new(()),
        }
    }

    /// Refuses what is for a page that is not the current one.
    fn current(&self, page: u64) -> Result<(), Refusal> {
        if self.page.load(Ordering::SeqCst) == page {
            Ok(())
        } else {
            Err(refusal("page_stale", "That page has been replaced by a newer one."))
        }
    }

    pub async fn lane(&self, key: &str) -> Result<Arc<CallLane<A::Port>>, Refusal> {
        self.calls.lock().await.get(key).cloned().ok_or_else(|| refusal("bad_request", "Unknown voice call."))
    }

    /// The lane `key` names, if the page of generation `page` made it: the lane itself, to carry through whatever the
    /// command awaits next (the catalogues, the models), so that what the command does at the end is done to this lane and
    /// to no lane that is made under the same key meanwhile.
    pub async fn lane_of(&self, page: u64, key: &str) -> Result<Arc<CallLane<A::Port>>, Refusal> {
        let lane = self.lane(key).await?;
        if lane.page != page {
            return Err(refusal("bad_request", "Unknown voice call."));
        }
        Ok(lane)
    }

    /// Whether the microphone is routed to this very lane.
    fn routes_to(route: &Option<Weak<CallLane<A::Port>>>, lane: &Arc<CallLane<A::Port>>) -> bool {
        route.as_ref().is_some_and(|routed| std::ptr::eq(routed.as_ptr(), Arc::as_ptr(lane)))
    }

    /// Takes `lane` out of the lanes, if it is still the one under `key`: a lane a newer page has made under the same
    /// key since is not this one's to take out.
    async fn remove(&self, key: &str, lane: &Arc<CallLane<A::Port>>) {
        let mut calls = self.calls.lock().await;
        if calls.get(key).is_some_and(|held| Arc::ptr_eq(held, lane)) {
            calls.remove(key);
        }
    }

    /// A lane for the current page.
    pub async fn create_call(&self, key: String) -> Result<(), Refusal> {
        self.create_call_in(key, self.page.load(Ordering::SeqCst)).await
    }

    /// A lane made by the page of generation `page`, if it is still the current one when the lane is inserted: the check
    /// is under the lock the lane is inserted with, and `clear_older_than` (which comes after a page changed) takes the
    /// same, so a lane of a page that has gone is neither made nor left behind. `clear_older_than` lets go of it once a
    /// newer page exists.
    pub async fn create_call_in(&self, key: String, page: u64) -> Result<(), Refusal> {
        if !valid_key(&key) {
            return Err(refusal("bad_request", "Invalid voice call key."));
        }
        let mut calls = self.calls.lock().await;
        self.current(page)?;
        if calls.contains_key(&key) {
            return Err(refusal("bad_request", "Voice call key already exists."));
        }
        let (io, input) = self.audio.attach();
        let io = self.pause.wrap(io);
        calls.insert(key, Arc::new(CallLane::new(io, input, page, Arc::clone(&self.active))));
        Ok(())
    }

    pub async fn route_input(&self, key: Option<String>) -> Result<(), Refusal> {
        self.route_input_in(self.page.load(Ordering::SeqCst), key).await
    }

    /// The route, for the page of generation `page`, if it is still the current one once the route is held: an old page
    /// that is late cannot silence the new one.
    pub async fn route_input_in(&self, page: u64, key: Option<String>) -> Result<(), Refusal> {
        let mut route = self.route.lock().await;
        self.current(page)?;
        let target = match key.as_deref() {
            Some(key) => Some(self.lane(key).await?),
            None => None,
        };
        // A page routes to its own lanes: an older page's lane that is still being cleared away is not one to route to.
        if target.as_ref().is_some_and(|lane| lane.page != page) {
            return Err(refusal("bad_request", "Unknown voice call."));
        }
        self.audio
            .route_input(target.as_ref().map(|lane| &lane.input))
            .await
            .map_err(|code| failed("The microphone route failed", code))?;
        *route = target.as_ref().map(Arc::downgrade);
        Ok(())
    }

    /// Keeps `held` for `minutes` of the host's idle minutes, then lets it go (at once for none, or when quitting).
    fn keep<T: Send + 'static>(&self, held: T, minutes: u32) {
        if minutes == 0 || self.closing.load(Ordering::SeqCst) {
            return;
        }
        let wait = self.minute.saturating_mul(minutes);
        #[cfg(feature = "probe")]
        PENDING_KEEPS.fetch_add(1, Ordering::SeqCst);
        let task = spawn_in_span(async move {
            tokio::time::sleep(wait).await;
            drop(held);
            #[cfg(feature = "probe")]
            PENDING_KEEPS.fetch_sub(1, Ordering::SeqCst);
        });
        let mut keeping = self.keeping.lock().unwrap();
        keeping.retain(|task| !task.is_finished());
        keeping.push(task);
    }

    /// CI's memory run (src/probe.rs): what the host holds now, as `keeps=N lanes=M`.
    #[cfg(feature = "probe")]
    pub fn held(&self) -> String {
        let lanes = self.calls.try_lock().map_or("busy".to_owned(), |calls| calls.len().to_string());
        format!("keeps={} lanes={lanes}", PENDING_KEEPS.load(Ordering::SeqCst))
    }

    /// Lets go of the lane's call, a stopped one: it keeps the models it loaded for its idle minutes, so that another
    /// call (or a preload) asking for the same ones meanwhile shares them instead of loading them again.
    async fn retire(&self, lane: &CallLane<A::Port>) {
        if let Some(running) = lane.call.lock().await.take() {
            let minutes = running.applied.idle_minutes();
            self.keep(running, minutes);
        }
    }

    /// Stops the call, what it still had to tell handed to the page (its sayings' ends, the end of an open turn, its
    /// take), then releases its lane: the last lane closes the devices. The models it loaded stay for its idle minutes.
    pub async fn dispose_call(&self, key: &str) -> Result<(), Refusal> {
        let Some(lane) = self.calls.lock().await.get(key).cloned() else { return Ok(()) };
        {
            let mut route = self.route.lock().await;
            if Self::routes_to(&route, &lane) {
                self.audio.route_input(None).await.map_err(|code| refusal("voice_failed", code))?;
                *route = None;
            }
        }
        lane.stop().await;
        self.remove(key, &lane).await;
        lane.release();
        self.retire(&lane).await;
        Ok(())
    }

    /// Makes the lane's call of `applied`, muted as the page last asked, its events handed to `page` under `key`, and
    /// starts it: it loads the models its halves use, opens the speaker and, with an input half, the microphone, and
    /// listens (`ready` says when). With `take`, the call keeps what the microphone gives from then until that
    /// listening ends, and hands it to the page then.
    ///
    /// On `lane` itself and not on what `key` names by now: a lane that was released since the command looked it up (its
    /// page went, it was disposed) is refused here, under the lock that sets the call, so that a call is never started on
    /// a lane nothing tracks any more.
    pub async fn open(
        &self,
        lane: &Arc<CallLane<A::Port>>,
        key: &str,
        applied: Applied,
        take: bool,
        page: Page,
    ) -> Result<(), Refusal> {
        let mut running = lane.call.lock().await;
        if lane.is_released() {
            return Err(refusal("bad_request", "Unknown voice call."));
        }
        if running.is_some() {
            return Err(refusal("bad_request", "The voice call has started already."));
        }
        let setup = applied.halves.setup().map_err(|code| refusal("internal", code))?;
        // The app holds the audio for the call before it opens (the first call only), or refuses it.
        lane.active.begin().map_err(|why| failed("The call could not start", why))?;
        let Some(io) = lane.io.lock().unwrap().take() else {
            lane.active.end();
            return Err(refusal("internal", "Voice lane audio was already taken."));
        };
        lane.counted.store(true, Ordering::SeqCst);
        let ended = Ended {
            counted: Arc::clone(&lane.counted),
            stopping: Arc::clone(&lane.stopping),
            active: Arc::clone(&lane.active),
        };
        let (call, events) = VoiceCall::new(io, setup);
        call.mute(lane.muted.load(Ordering::SeqCst));
        forward(
            page,
            key.to_owned(),
            events,
            Arc::clone(&lane.lifecycle),
            Arc::clone(&lane.released),
            ended,
            Carrying {
                page_shown: Arc::clone(&self.page_shown),
                carrying: Arc::clone(&lane.carrying),
                open: Arc::clone(&lane.open_turns),
                carry: Arc::clone(&self.carry),
            },
        );
        call.start(StartOptions { take });
        *running = Some(Running { call, applied });
        Ok(())
    }

    /// What the lane's call runs now.
    pub async fn applied(&self, lane: &Arc<CallLane<A::Port>>) -> Result<Applied, Refusal> {
        let running = lane.call.lock().await;
        running.as_ref().map(|running| running.applied.clone()).ok_or_else(not_started)
    }

    /// Changes the lane's call to `applied` without restarting it (sidevoice-voice's `update`): a half whose models
    /// are the same keeps what it loaded, a change of models loads them while the call goes on as it was, and each
    /// half's change takes effect at its safe point. Resolves once the change is accepted.
    pub async fn update(&self, lane: &Arc<CallLane<A::Port>>, applied: Applied) -> Result<(), Refusal> {
        let mut running = lane.call.lock().await;
        if lane.is_released() {
            return Err(refusal("bad_request", "Unknown voice call."));
        }
        let running = running.as_mut().ok_or_else(not_started)?;
        let setup = applied.halves.setup().map_err(|code| refusal("internal", code))?;
        running.call.update(setup);
        running.applied = applied;
        Ok(())
    }

    /// Resolves once the call works: at its first state that is not idle (`off` for a call without an input half).
    /// Rejects with the code of why it does not (a model that cannot load, the devices refused, ...), or `stopped`
    /// when a stop came first.
    pub async fn ready(&self, key: &str) -> Result<(), Refusal> {
        let lane = self.lane(key).await?;
        let waiting = {
            let mut lifecycle = lane.lifecycle.lock().unwrap();
            match &lifecycle.outcome {
                Some(Ok(())) => return Ok(()),
                Some(Err(code)) => return Err(failed("The call could not start", code.clone())),
                None => {}
            }
            let (sender, waiting) = oneshot::channel();
            lifecycle.waiting.push(sender);
            waiting
        };
        match waiting.await {
            Ok(Ok(())) => Ok(()),
            Ok(Err(code)) => Err(failed("The call could not start", code)),
            Err(_) => Err(refusal("internal", "the call ended")),
        }
    }

    /// Loads the models `halves` use, ahead of a call, and keeps them for `minutes` from the end of the load: a call
    /// that starts on the same models meanwhile takes them without loading. What loaded stays when a slot did not
    /// load; the code of that one is the error.
    pub async fn preload(&self, halves: Halves, minutes: u32) -> Result<(), String> {
        let (loaded, failed) = halves.load().await;
        self.keep(loaded, minutes);
        failed.map_or(Ok(()), Err)
    }

    /// Stops the call's listening and speaking; the lane stays until it is disposed. Returns once the idle state that
    /// answers the stop has reached the page and every saying under way has told its end; false when there is no call.
    pub async fn stop(&self, key: &str) -> Result<bool, Refusal> {
        Ok(self.lane(key).await?.stop().await)
    }

    pub async fn say(
        &self,
        key: &str,
        say_key: String,
        text: String,
        language: Option<String>,
        page: Page,
    ) -> Result<(), Refusal> {
        if !valid_key(&say_key) {
            return Err(refusal("bad_request", "Invalid say key."));
        }
        let lane = self.lane(key).await?;
        let running = lane.call.lock().await;
        let Some(Running { call, .. }) = running.as_ref() else {
            let stopped = SayEvent::Done { outcome: SayOutcome::NotPlayed { reason: StopReason::Stopped } };
            page(json!({"key": key, "type": "say", "data": {"key": say_key, "event": stopped}}));
            return Ok(());
        };
        let mut saying = call.say(text, SayOptions { language });
        lane.sayings.lock().unwrap().insert(say_key.clone(), saying.canceller());
        let sayings = Arc::clone(&lane.sayings);
        let key = key.to_owned();
        let telling = spawn_in_span(async move {
            while let Some(event) = saying.next().await {
                if matches!(event, SayEvent::Done { .. }) {
                    sayings.lock().unwrap().remove(&say_key);
                }
                page(json!({"key": key, "type": "say", "data": {"key": say_key, "event": event}}));
            }
        });
        let mut tasks = lane.telling.lock().unwrap();
        tasks.retain(|task| !task.is_finished());
        tasks.push(telling);
        Ok(())
    }

    pub async fn cancel_say(&self, key: &str, say_key: &str) -> Result<(), Refusal> {
        let lane = self.lane(key).await?;
        if let Some(cancel) = lane.sayings.lock().unwrap().get(say_key) {
            cancel.cancel();
        }
        Ok(())
    }

    /// Pauses (`true`) or resumes what every call plays: the chunks not yet handed to the speaker are held, in order, and
    /// played on resuming. The calls themselves go on; the microphone is the page's mute, not this. Paused, the system
    /// holds the audio: a device stream it stops is waited for rather than opened again (which would take the audio back),
    /// and opened again once resumed if it has not come back by itself.
    pub fn pause_playback(&self, paused: bool) {
        self.devices.hold(paused);
        self.pause.set(paused);
    }

    /// Whether the page can draw: the meters' levels go to it only while it can, and the call goes on either way. Hidden
    /// (backgrounded, screen locked) the levels are dropped, not queued; shown again, the next one goes whatever it is.
    pub fn set_page_shown(&self, shown: bool) {
        if self.page_shown.swap(shown, Ordering::SeqCst) != shown {
            tracing::info!(shown, "the page's meters were switched");
        }
    }

    /// Kept for the call from the lane's creation on, and applied to it once it exists.
    pub async fn mute(&self, key: &str, muted: bool) -> Result<(), Refusal> {
        let lane = self.lane(key).await?;
        Self::mute_lane(&lane, muted).await;
        Ok(())
    }

    /// The one place a lane's microphone is muted: the page's `voice_mute` and a surface's mute ([`Self::mute_routed`])
    /// both end here.
    async fn mute_lane(lane: &CallLane<A::Port>, muted: bool) {
        lane.muted.store(muted, Ordering::SeqCst);
        if let Some(running) = lane.call.lock().await.as_ref() {
            running.call.mute(lane.muted.load(Ordering::SeqCst));
        }
    }

    /// The lane the microphone is routed to now: the room's call, the one a surface (the Lock Screen) acts on.
    async fn routed(&self) -> Option<Arc<CallLane<A::Port>>> {
        self.route.lock().await.as_ref().and_then(Weak::upgrade)
    }

    /// Mutes or unmutes the lane the microphone is routed to, from the native side: the same mute the page's `voice_mute`
    /// makes, for a surface whose action must not wait for the page to run. Whether there was such a lane.
    pub async fn mute_routed(&self, muted: bool) -> bool {
        let Some(lane) = self.routed().await else { return false };
        Self::mute_lane(&lane, muted).await;
        true
    }

    /// Cancels what the person said and is not reported yet, on the lane the microphone is routed to, from the native
    /// side: the same cancel the page's `voice_cancel_input` makes. Whether there was such a lane.
    pub async fn cancel_routed_input(&self) -> bool {
        let Some(lane) = self.routed().await else { return false };
        Self::cancel_lane_input(&lane).await;
        true
    }

    /// Stops every call of the current page from the native side (a surface's hang-up): no listening, no speaking, and
    /// the microphone routed nowhere, so the devices close once the last call's audio has stopped. The lanes stay: the page
    /// disposes of them when it runs again (a stop of a stopped call still answers with its idle state). How many calls
    /// were stopped.
    pub async fn stop_current_calls(&self) -> usize {
        let page = self.page.load(Ordering::SeqCst);
        {
            let mut route = self.route.lock().await;
            let _ = self.audio.route_input(None).await;
            *route = None;
        }
        let lanes: Vec<_> = self.calls.lock().await.values().filter(|lane| lane.page == page).cloned().collect();
        let mut stopped = 0;
        for lane in lanes {
            if lane.stop().await {
                stopped += 1;
            }
        }
        stopped
    }

    /// Stops what every call is saying now, from the native side: the same cancel the page's `voice_cancel_say` makes, for a
    /// surface (the Lock Screen) whose action must not wait for the page to run. What is not yet heard is dropped and each
    /// saying's outcome says `cancelled`; a call that says nothing is left alone.
    pub async fn skip_playing(&self) {
        let lanes: Vec<_> = self.calls.lock().await.values().cloned().collect();
        for lane in lanes {
            for cancel in lane.sayings.lock().unwrap().values() {
                cancel.cancel();
            }
        }
    }

    /// Before the call there is nothing to cancel.
    pub async fn cancel_input(&self, key: &str) -> Result<(), Refusal> {
        let lane = self.lane(key).await?;
        Self::cancel_lane_input(&lane).await;
        Ok(())
    }

    /// The one place a lane's unreported input is cancelled: the page's `voice_cancel_input` and a surface's cancel
    /// ([`Self::cancel_routed_input`]) both end here.
    async fn cancel_lane_input(lane: &CallLane<A::Port>) {
        if let Some(running) = lane.call.lock().await.as_ref() {
            running.call.cancel_input();
        }
    }

    /// Closes the call's open turn now with what was captured so far; resolves once it is closed (not transcribed).
    /// With no call yet, nothing open, or the call stopped, nothing happens and it resolves.
    pub async fn end_input(&self, key: &str) -> Result<(), Refusal> {
        let lane = self.lane(key).await?;
        let closed = match lane.call.lock().await.as_ref() {
            Some(running) => running.call.end_input(),
            None => return Ok(()),
        };
        closed.await;
        Ok(())
    }

    /// Quitting: no route and no lanes (the last lane closes the devices), nothing kept for its idle minutes any more,
    /// then waits, every `poll`, for no model of the engine to be held (a dropped call's own task ends after it; a
    /// transcription under way finishes). Returns the models still held when `limit` passed, by their key; none once
    /// every one was released.
    pub async fn close(&self, limit: Duration, poll: Duration) -> Vec<String> {
        let deadline = tokio::time::Instant::now() + limit;
        self.closing.store(true, Ordering::SeqCst);
        if tokio::time::timeout_at(deadline, self.clear()).await.is_err() {
            return vec!["(the calls did not stop)".into()];
        }
        let keeping = std::mem::take(&mut *self.keeping.lock().unwrap());
        for task in &keeping {
            task.abort();
        }
        // An aborted task's join answers once its future, and what it kept, was dropped.
        for task in keeping {
            let _ = task.await;
        }
        loop {
            let held = self.model_cache.held();
            if held.is_empty() || tokio::time::Instant::now() >= deadline {
                return held;
            }
            tokio::time::sleep(poll).await;
        }
    }

    /// The lanes of pages older than `page` are stopped and released, as `clear` does, and the route is let go if it led to
    /// one of them; the lanes of `page` and of newer ones, and a route to them, are left alone. The newest page may have
    /// made its lanes before this ran, under the key of one that went too: the route is to a lane, not to a key, so a
    /// route the newer page made to its own is not the old one's to clear.
    pub async fn clear_older_than(&self, page: u64) {
        // Held to the end: whoever asks for the turns carried waits for this (`carried`).
        let _clearing = self.clearing.lock().await;
        let old: Vec<(String, Arc<CallLane<A::Port>>)> = {
            let mut calls = self.calls.lock().await;
            let keys: Vec<String> =
                calls.iter().filter(|(_, lane)| lane.page < page).map(|(key, _)| key.clone()).collect();
            keys.into_iter().filter_map(|key| calls.remove(&key).map(|lane| (key, lane))).collect()
        };
        // What the person finishes saying to them is kept for the next page instead (`voice::carry`).
        for (_, lane) in &old {
            lane.carrying.store(true, Ordering::SeqCst);
        }
        // What waits on these lanes hears first that they are over, whatever their calls are doing (one still loading its
        // models may not answer a stop for as long as it loads), and nothing they say reaches the page any more.
        for (_, lane) in &old {
            lane.release();
        }
        {
            let mut route = self.route.lock().await;
            if old.iter().any(|(_, lane)| Self::routes_to(&route, lane)) {
                let _ = self.audio.route_input(None).await;
                *route = None;
            }
        }
        for (_, lane) in old {
            lane.finish_open_turns().await;
            lane.stop().await;
            self.retire(&lane).await;
        }
    }

    /// The page of the current lanes is gone, and the next one has not loaded yet (the system ended its web view's process):
    /// from now on what the person finishes saying is kept for the next page, and nothing else is told to anyone. The lanes
    /// are still the old page's; `clear_older_than` ends them once the next page loads.
    pub async fn page_lost(&self) {
        self.carry.open();
        let page = self.page.load(Ordering::SeqCst);
        for lane in self.calls.lock().await.values().filter(|lane| lane.page <= page) {
            lane.carrying.store(true, Ordering::SeqCst);
        }
    }

    /// The page was lost (loss `id`, on `conversation`): what is kept is its, and what is kept from now on.
    pub fn carry_bind(&self, id: u64, conversation: Option<String>) {
        self.carry.bind(id, conversation);
    }

    /// The turns kept for loss `id` on `conversation`, once the lanes of the pages before the current one have finished theirs.
    /// Kept until [`VoiceState::carry_settle`].
    pub async fn carried(&self, id: u64, conversation: Option<&str>) -> Vec<CarriedTurn> {
        let _clearing = self.clearing.lock().await;
        self.carry.peek(id, conversation, std::time::Instant::now())
    }

    /// Loss `id` is over with the turns handed to a page, or dropped: how many turns were dropped.
    pub async fn carry_settle(&self, id: u64) -> usize {
        let _clearing = self.clearing.lock().await;
        self.carry.settle(id)
    }

    /// Nothing is carried: how many turns were dropped.
    pub async fn carry_clear(&self) -> usize {
        let _clearing = self.clearing.lock().await;
        self.carry.clear()
    }

    /// No route and no lanes: each old call is stopped and released, and keeps its models for its idle minutes.
    pub async fn clear(&self) {
        {
            let mut route = self.route.lock().await;
            let _ = self.audio.route_input(None).await;
            *route = None;
        }
        let old = std::mem::take(&mut *self.calls.lock().await);
        for lane in old.values() {
            lane.release();
        }
        for lane in old.into_values() {
            lane.stop().await;
            self.retire(&lane).await;
        }
    }
}

impl<P> CallLane<P> {
    fn new(io: Box<dyn AudioIo>, input: P, page: u64, active: Arc<ActiveCalls>) -> Self {
        Self {
            page,
            call: tokio::sync::Mutex::new(None),
            changing: tokio::sync::Mutex::new(()),
            io: Mutex::new(Some(io)),
            input,
            muted: AtomicBool::new(false),
            counted: Arc::new(AtomicBool::new(false)),
            stopping: Arc::new(AtomicBool::new(false)),
            active,
            lifecycle: Arc::new(Mutex::new(Lifecycle::default())),
            released: Arc::new(Mutex::new(false)),
            sayings: Arc::new(Mutex::new(HashMap::new())),
            telling: Mutex::new(Vec::new()),
            carrying: Arc::new(AtomicBool::new(false)),
            open_turns: Arc::default(),
        }
    }

    /// Whether the lane was released: it is out of the host's lanes, and nothing is to be started on it.
    fn is_released(&self) -> bool {
        *self.released.lock().unwrap()
    }

    /// The lane is gone: nothing more reaches the page from it. Dropping the call makes its task close the call once
    /// more (a last playback level and an idle state) after `stop` has answered, at a time of its own; those belong
    /// to no one. Waits for the event being handed over, if any.
    fn release(&self) {
        *self.released.lock().unwrap() = true;
        // Whatever still waits on the call hears that it is over: a `ready` of a call that never worked, a stop whose idle
        // state will not come.
        self.lifecycle.lock().unwrap().end();
    }

    /// Closes the turn the person has open on the call and waits (up to [`TRANSCRIPTION_WAIT`]) for its words, before the call
    /// is stopped (a stop cancels an open turn): for a lane that is carrying, they are kept for the next page.
    async fn finish_open_turns(&self) {
        if !self.open_turns.any() {
            return;
        }
        let closed = match self.call.lock().await.as_ref() {
            Some(running) => running.call.end_input(),
            None => return,
        };
        closed.await;
        if !self.open_turns.settled(TRANSCRIPTION_WAIT).await {
            tracing::warn!("a turn was still being transcribed when its page's call was stopped; it is lost");
        }
    }

    /// Stops listening and speaking; the models stay loaded. A `ready` still waiting rejects with `stopped`. Returns
    /// once the idle state that answers the stop has reached the page (the take, and the end of an open turn, before
    /// it) and every saying under way has told its end; false when there is no call yet.
    async fn stop(&self) -> bool {
        let (answered, telling) = {
            let running = self.call.lock().await;
            let Some(Running { call, .. }) = running.as_ref() else { return false };
            let (sender, answered) = oneshot::channel();
            {
                let mut lifecycle = self.lifecycle.lock().unwrap();
                lifecycle.settle(Err("stopped".into()));
                // A lane that was released has told its waiters it is over: this stop waits for nothing, since the idle state
                // that would answer it may never come (a call still loading its models).
                if !*self.released.lock().unwrap() {
                    lifecycle.stopping += 1;
                    lifecycle.stopped.push_back(sender);
                }
            }
            // The idle state that answers it says the audio has stopped (`forward`), released lane or not.
            self.stopping.store(true, Ordering::SeqCst);
            call.stop();
            (answered, std::mem::take(&mut *self.telling.lock().unwrap()))
        };
        let _ = answered.await;
        for task in telling {
            let _ = task.await;
        }
        true
    }
}

/// Where the call is: how it came to work, the `ready`s waiting to hear that it does (or why it does not), and the
/// stops waiting for the idle state that answers each.
#[derive(Default)]
struct Lifecycle {
    /// Once the call works (its first state that is not idle) or fails before that (or is stopped): how. Kept, so that
    /// a `ready` asked after it still hears it.
    outcome: Option<Result<(), String>>,
    /// Stops whose idle state has not come back: the states before it are the old listening's.
    stopping: usize,
    waiting: Vec<oneshot::Sender<Result<(), String>>>,
    stopped: VecDeque<oneshot::Sender<()>>,
}

impl Lifecycle {
    fn settle(&mut self, result: Result<(), String>) {
        if self.outcome.is_none() {
            self.outcome = Some(result.clone());
        }
        for waiting in self.waiting.drain(..) {
            let _ = waiting.send(result.clone());
        }
    }

    /// A state of the call's; the stop it answers, when it is the idle one a stop waits for, to answer once the page
    /// has it.
    fn state(&mut self, idle: bool) -> Option<oneshot::Sender<()>> {
        if self.stopping > 0 {
            if !idle {
                return None;
            }
            self.stopping -= 1;
            return self.stopped.pop_front();
        }
        if !idle {
            self.settle(Ok(()));
        }
        None
    }

    fn error(&mut self, code: &str) {
        if self.stopping == 0 {
            self.settle(Err(code.to_owned()));
        }
    }

    /// The call is gone: nothing waiting on it will be answered by it.
    fn end(&mut self) {
        self.settle(Err("stopped".into()));
        self.stopped.clear();
    }
}

/// A refusal, in the shape of the bridge's (docs/BRIDGE.md → "Refusals"): a stable key, its parameters, the English
/// sentence for a page that does not know the key. Each carries `code` too, the seam's (sidevoice-voice
/// `js/voice-host.d.ts`): the call's own code when it failed, else the key's, without `voice_` and with dashes.
#[derive(Debug, Serialize)]
pub struct Refusal {
    key: String,
    #[serde(flatten)]
    pub params: serde_json::Map<String, Value>,
    message: String,
}

pub fn refusal(key: &str, message: impl Into<String>) -> Refusal {
    let mut params = serde_json::Map::new();
    params.insert("code".into(), json!(key.trim_start_matches("voice_").replace('_', "-")));
    Refusal { key: key.into(), params, message: message.into() }
}

/// A configuration the app cannot make, as the bridge refuses it: the code the page translates (`halves-missing`,
/// `model-unknown`, `model-unfit`, `catalog-not-found`, `build-not-found`, `vad-unavailable`,
/// `end-of-turn-unavailable`, or the engine's own, such as `credential-missing` or why a chosen build does not run),
/// the model, and what a provider said (`detail`).
pub fn refused(r: choice::Refusal) -> Refusal {
    let mut refused = refusal(&format!("voice_{}", r.code.replace('-', "_")), r.message);
    refused.params.insert("code".into(), json!(r.code));
    refused.params.insert("model".into(), json!(r.model));
    if let Some(detail) = r.detail {
        refused.params.insert("detail".into(), json!(detail));
    }
    refused
}

/// Forward events with their immutable call key. Asynchronous delivery never consults the current input route. The
/// idle state that answers a stop answers it once it is handed to the page. The meters go only when the page would draw
/// them differently (`voice::meters`): about 60 a second otherwise, silence included (desktop#149).
/// What tells the app's [`CallActivity`] that a lane's call has stopped: once, at the idle state that answers its stop
/// (sidevoice-voice closes the audio before it says idle), or when its events end (the call is gone), whichever comes
/// first. A lane that was released (its page went, the app quits) is told the same way, by its own call.
///
/// The call says idle once before it starts (its first `mute`, which the lane makes before `start`, takes it out of its
/// initial state), and once more for every stop, whatever state the stop finds (sidevoice-voice's `Call::stop`, after
/// the audio is closed): a stop before the audio was ready says idle too. The stop always comes after the start, so the
/// idle that answers it is any idle but that first one, however late this task reads either. A call that went on (a
/// state that is not idle, or an error) has had its first idle already.
struct Ended {
    counted: Arc<AtomicBool>,
    stopping: Arc<AtomicBool>,
    active: Arc<ActiveCalls>,
}

impl Ended {
    /// An idle state; `first`: the first the call said, before it went on.
    fn idle(&self, first: bool) {
        if !first && self.stopping.load(Ordering::SeqCst) {
            self.gone();
        }
    }

    fn gone(&self) {
        if self.counted.swap(false, Ordering::SeqCst) {
            self.active.end();
        }
    }
}

fn forward(
    page: Page,
    key: String,
    mut events: Events,
    lifecycle: Arc<Mutex<Lifecycle>>,
    released: Arc<Mutex<bool>>,
    ended: Ended,
    kept: Carrying,
) {
    let page_shown = Arc::clone(&kept.page_shown);
    spawn_in_span(async move {
        let mut meters = Meters::default();
        let mut heard = Heard::new(Arc::clone(&ended.active));
        // Whether the call's first idle is still to come: the one before it goes on ([`Ended`]).
        let mut first_idle = true;
        while let Some(event) = events.next().await {
            heard.event(&event);
            if let VoiceEvent::Turn(turn) = &event {
                kept.open.seen(turn, !kept.carrying.load(Ordering::SeqCst));
            }
            let wanted = match &event {
                VoiceEvent::Level(level) => meters.level(*level, page_shown.load(Ordering::SeqCst)),
                VoiceEvent::PlaybackLevel(level) => meters.playback(*level, page_shown.load(Ordering::SeqCst)),
                _ => true,
            };
            if !wanted {
                continue;
            }
            let mut value = match &event {
                VoiceEvent::Take(take) => {
                    crate::debug::debug(&format!(
                        "voice take: {} samples, {} turns",
                        take.samples.len(),
                        take.turns.len()
                    ));
                    tracing::debug!(
                        samples = take.samples.len(),
                        turns = take.turns.len(),
                        "a voice take was delivered to the page"
                    );
                    page_take(take)
                }
                _ => {
                    let value = serde_json::to_value(&event).unwrap_or(Value::Null);
                    if !matches!(event, VoiceEvent::Level(_) | VoiceEvent::PlaybackLevel(_)) {
                        log_event(&value);
                    }
                    value
                }
            };
            if kept.carrying.load(Ordering::SeqCst) {
                // The page that owns the lane is gone: what the person finished saying waits for the next one, and
                // nothing else is told to anyone (`voice::carry`).
                if let Some(mut turn) = carried_of(&event) {
                    turn.started_told = kept.open.take_told(&turn.turn_id);
                    tracing::info!(
                        turn = crate::logging::client_id(&turn.turn_id),
                        "a turn finished with no page to hear it; it is kept for the next one"
                    );
                    kept.carry.keep(turn, std::time::Instant::now());
                }
            } else if !value.is_null() {
                value["key"] = json!(key);
                // Held across the hand-over: `release` waits for the event in hand, and nothing follows it.
                let released = released.lock().unwrap();
                if !*released {
                    page(value);
                }
            }
            // Where the call is, once the page has the event that says so: what waits on it hears it after the page.
            let answered = match &event {
                VoiceEvent::State(state) => {
                    if state.listening == Listening::Idle {
                        ended.idle(first_idle);
                    }
                    first_idle = false;
                    lifecycle.lock().unwrap().state(state.listening == Listening::Idle)
                }
                VoiceEvent::Error(error) => {
                    first_idle = false;
                    lifecycle.lock().unwrap().error(&error.code);
                    None
                }
                _ => None,
            };
            if let Some(answered) = answered {
                let _ = answered.send(());
            }
        }
        ended.gone();
        lifecycle.lock().unwrap().end();
    });
}

/// A take as the page gets it (`voice::take`).
fn page_take(take: &Take) -> Value {
    choice::take::page_event(
        take.sample_rate,
        &take.samples,
        take.started_at,
        take.ended_at,
        serde_json::to_value(&take.turns).unwrap_or_default(),
    )
}

/// What the log keeps of a voice event: its kind, its phase and the turn's id, as fields; never its words or its error text.
fn log_event(value: &Value) {
    let word = |name: &str| {
        value
            .get(name)
            .and_then(Value::as_str)
            .filter(|word| word.len() <= 24 && word.bytes().all(|b| b.is_ascii_lowercase() || b == b'_' || b == b'-'))
            .unwrap_or("other")
    };
    let turn = value.get("turn_id").and_then(Value::as_str).map_or("none", crate::logging::client_id);
    tracing::debug!(kind = word("type"), phase = word("phase"), turn, "a voice event was delivered to the page");
}

/// `tokio::spawn` that keeps the span of the call it belongs to: a spawned future starts with none, and its lines would lose the call's id.
fn spawn_in_span<F>(future: F) -> tokio::task::JoinHandle<F::Output>
where
    F: std::future::Future + Send + 'static,
    F::Output: Send + 'static,
{
    use tracing::Instrument;
    tokio::spawn(future.in_current_span())
}

/// What `forward` needs to keep what the person says to a lane whose page is gone (`voice::carry`).
struct Carrying {
    page_shown: Arc<AtomicBool>,
    carrying: Arc<AtomicBool>,
    open: Arc<OpenTurns>,
    carry: Arc<Carry>,
}

/// The turn `event` finishes with words, if it is one.
fn carried_of(event: &VoiceEvent) -> Option<CarriedTurn> {
    match event {
        VoiceEvent::Turn(turn) => CarriedTurn::of(turn),
        _ => None,
    }
}
