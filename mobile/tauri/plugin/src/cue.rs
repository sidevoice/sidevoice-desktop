//! The thinking sound, played by the app (`host.cue`, docs/BRIDGE.md -> "The cues"): in a call, while its agent works. The page
//! hands over the person's settings and nothing more; when it plays is decided here ([`Thinking`]), since a phone freezes the
//! page once its screen is off (sidevoice-desktop#553), and it comes out through the audio session the native call holds, where
//! the webview's Web Audio is not sure to (sidevoice-web#439). Each phone asks its own system (D-HOST-OS); a phone with no player
//! says so (`cue_available`), and the page plays the sound itself.
//!
//! The sound is the one the person chose in Settings, from the web the app bundles: its manifest ([`SOUNDS_MANIFEST`]) says
//! which sounds there are, the default, each one's cadence and file, and the file is read from the app's own assets, so the
//! sounds live in the web alone. The app plays it as the page would: the sound, moved by the person's offset and limited as
//! the page's limiter does, then a silence drawn in its interval, again and again ([`render`]).
use std::cell::RefCell;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::platform::cue as platform;

/// The thinking sounds' manifest in the app's assets: the bundled web's `sounds/thinking/sounds.json` (its
/// `apps/web/public/`), under `voice/`, where the app serves the web.
pub const SOUNDS_MANIFEST: &str = "voice/sounds/thinking/sounds.json";
const SOUNDS_FOLDER: &str = "voice/sounds/thinking/";

/// The longest silence between plays, and the longest sound, and the rates, the app takes (seconds; Hz): beyond the web's
/// sounds (6 s at most, a gap of 12, 36 at the slowest frequency), and a bound on what the loop holds in memory (2 plays and
/// gaps at most past 20 s: some 7 MB of 16-bit mono at 48 kHz with the longest gaps). A gap the person's frequency would draw
/// longer is drawn at this ([`scaled_interval`]).
const MAX_GAP_SECONDS: f32 = 36.0;
const MAX_SOUND_SECONDS: f32 = 15.0;
const RATES: std::ops::RangeInclusive<u32> = 8_000..=96_000;

/// The person's offset from the sound's own level, in dB: the page's range (services/thinking-sounds.ts).
const GAIN_DB: (f32, f32) = (-20.0, 10.0);

/// How much the person's frequency multiplies the silence after each play: the page's steps run from 0.5 (twice as often) to 3
/// (a third as often; services/thinking-sounds.ts `THINKING_SOUND_INTERVAL_SCALES`).
const INTERVAL_SCALE: (f32, f32) = (0.5, 3.0);

/// What the manifest says; only what the app reads of it.
#[derive(Debug, Clone, serde::Deserialize)]
struct Manifest {
    default: String,
    sounds: Vec<Sound>,
}

/// One thinking sound: its id, how long the silence after each play may be (seconds, `[min, max]`), and its files.
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct Sound {
    pub id: String,
    pub interval: [f32; 2],
    files: Files,
}

#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
struct Files {
    /// AAC in MP4: what the phone's player decodes (the web has Opus too, for the page).
    m4a: String,
}

impl Sound {
    /// Its file in the app's assets.
    pub fn asset(&self) -> String {
        format!("{SOUNDS_FOLDER}{}", self.files.m4a)
    }
}

/// The sound the person chose (`sound`, an id of the manifest; none: its default), with its file read through `read` (the
/// app's asset resolver). Refused when the manifest is missing or not one, the id unknown, or the file not a sound.
pub fn chosen_sound(
    read: impl Fn(&str) -> Option<Vec<u8>>,
    sound: Option<&str>,
) -> Result<(Sound, Vec<u8>), String> {
    let manifest = read(SOUNDS_MANIFEST).ok_or("cue-sounds-missing")?;
    let manifest: Manifest =
        serde_json::from_slice(&manifest).map_err(|_| "cue-sounds-unreadable".to_string())?;
    let id = sound.unwrap_or(&manifest.default);
    let found = manifest
        .sounds
        .into_iter()
        .find(|each| each.id == id)
        .ok_or_else(|| format!("cue-sound-unknown: {id}"))?;
    let [min, max] = found.interval;
    let plain =
        |name: &str| !name.is_empty() && !name.contains(['/', '\\']) && !name.contains("..");
    if !(min.is_finite() && max.is_finite() && min >= 0.0 && max >= min && max <= MAX_GAP_SECONDS)
        || !plain(&found.files.m4a)
    {
        return Err(format!("cue-sound-malformed: {id}"));
    }
    let bytes = read(&found.asset()).ok_or_else(|| format!("cue-sound-missing: {id}"))?;
    // A path the resolver does not have is answered with the site's index.html: only an MP4 is the sound.
    if !is_mp4(&bytes) {
        return Err(format!("cue-sound-missing: {id}"));
    }
    Ok((found, bytes))
}

/// Whether `bytes` are an MP4 file: its first box is `ftyp`.
pub fn is_mp4(bytes: &[u8]) -> bool {
    bytes.len() > 8 && &bytes[4..8] == b"ftyp"
}

/// The person's offset, as the page gives it: none is the sound as it is (0 dB); a number is kept within the
/// page's range, whole dB; anything else is refused.
pub fn gain_db(value: Option<f64>) -> Result<f32, String> {
    match value {
        None => Ok(0.0),
        Some(db) if db.is_finite() => Ok((db.round() as f32).clamp(GAIN_DB.0, GAIN_DB.1)),
        Some(_) => Err("cue takes gainDb as a number of dB".into()),
    }
}

/// The person's frequency, as the page gives it (`intervalScale`): a number within the page's range; none, or anything else (not
/// a number, or out of the range), is the sound's own cadence (1).
pub fn interval_scale(value: Option<f64>) -> f32 {
    let (low, high) = INTERVAL_SCALE;
    match value {
        Some(scale) if (f64::from(low)..=f64::from(high)).contains(&scale) => scale as f32,
        _ => 1.0,
    }
}

/// The silence after each play at the person's frequency: the sound's own `interval` times `scale`, as the page draws it
/// (services/thinking-sounds.ts `scaledInterval`), each end at most [`MAX_GAP_SECONDS`].
pub fn scaled_interval(interval: [f32; 2], scale: f32) -> [f32; 2] {
    interval.map(|gap| (gap * scale).min(MAX_GAP_SECONDS))
}

/// Whether this phone plays the thinking sound itself: it has a player, and the web it bundles has the default sound (`read`,
/// the app's asset resolver). An app whose web has no sounds offers none, and the page plays its own.
pub fn cue_available(read: impl Fn(&str) -> Option<Vec<u8>>) -> bool {
    if !platform::available() {
        return false;
    }
    match chosen_sound(read, None) {
        Ok(_) => true,
        // A phone with a player that offers none: the page plays its own sound, which a call's session may not let out.
        Err(_) => {
            tracing::warn!(target: "cue", "the cue is not offered because the bundled web's sounds are not usable");
            false
        }
    }
}

/// What the player repeats: a sound at the person's offset and frequency, as [`render`] makes it, keyed by the three.
pub struct Prepared {
    pub key: String,
    pub wav: Vec<u8>,
}

/// Reads, decodes and renders the person's sound (off the main thread: it decodes), its silences drawn at the person's
/// frequency (`interval_scale`, from [`interval_scale`]). `seed` draws them.
pub fn prepare_cue(
    read: impl Fn(&str) -> Option<Vec<u8>>,
    sound: Option<&str>,
    gain_db: f32,
    interval_scale: f32,
    seed: u32,
) -> Result<Prepared, String> {
    let (sound, file) = chosen_sound(read, sound)?;
    let (samples, rate) = platform::decode(&file)?;
    Ok(Prepared {
        key: format!("{}@{gain_db}x{interval_scale}", sound.id),
        wav: render(
            &samples,
            rate,
            scaled_interval(sound.interval, interval_scale),
            gain_db,
            seed,
        )?,
    })
}

/// When the person wants the sound (Settings -> Call), short of never.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    /// Only while the screen is off, as [`watch_screen_off`] tells it.
    ScreenOff,
    Always,
}

impl When {
    /// The page's word for it (`host.cue.rule`'s `when`).
    pub fn named(name: &str) -> Option<When> {
        match name {
            "screen-off" => Some(When::ScreenOff),
            "always" => Some(When::Always),
            _ => None,
        }
    }
}

/// How long the agent has worked without a break before the sound says so, as the page's Working waits before it shows
/// (sidevoice-web `WORKING_SHOWN_AFTER_MS`).
pub const WORKING_AFTER: Duration = Duration::from_secs(3);

/// What the app knows of the call that decides whether the thinking sound is heard. Nothing in it waits for the page: the room's
/// words come from the call link the app holds, who is heard from the voice, the screen from the system.
#[derive(Debug, Default)]
pub struct Thinking {
    /// The person's setting; `None` is never.
    pub when: Option<When>,
    pub screen_off: bool,
    /// The person is speaking, or the agent aloud: the sound would play over them.
    pub heard: bool,
    /// The system has the audio (a phone call, Siri): the call is paused.
    pub held: bool,
    /// The open link to the room, and the call session it is for.
    link: Option<u64>,
    session: Option<String>,
    /// The conversation whose agent works, and since when.
    work: Option<(String, Instant)>,
}

/// Whether the sound is due.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Due {
    No,
    /// In this long, if nothing changes.
    In(Duration),
    Now,
}

impl Thinking {
    /// Link `link` is open for call session `session`. A resumed session goes on as it was (the room sends what it said
    /// meanwhile); another knows nothing of the work of the one before.
    pub fn linked(&mut self, link: u64, session: String) {
        self.link = Some(link);
        if self.session.as_ref() != Some(&session) {
            self.session = Some(session);
            self.work = None;
        }
    }

    /// Link `link` ended (one replaced since says nothing of the call): without the room, whether the agent works is not known.
    pub fn unlinked(&mut self, link: u64) {
        if self.link == Some(link) {
            self.link = None;
        }
    }

    /// The room says over `link` whether the agent of conversation `thread` works; `now` is when.
    pub fn works(&mut self, link: u64, thread: String, working: bool, now: Instant) {
        if self.link != Some(link) {
            return;
        }
        match &self.work {
            Some((known, _)) if working && *known == thread => {}
            _ => self.work = working.then_some((thread, now)),
        }
    }

    /// Whether the sound is due `now`, the call on `conversation` (the page's name of it, `<machine>|<thread>`).
    pub fn due(&self, conversation: Option<&str>, now: Instant) -> Due {
        let wanted = match self.when {
            None => false,
            Some(When::Always) => true,
            Some(When::ScreenOff) => self.screen_off,
        };
        let thread = conversation
            .and_then(|key| key.split_once('|'))
            .map(|(_, thread)| thread);
        let Some((_, since)) = self
            .work
            .as_ref()
            .filter(|(works, _)| Some(works.as_str()) == thread)
        else {
            return Due::No;
        };
        if !wanted || self.heard || self.held || self.link.is_none() {
            return Due::No;
        }
        match WORKING_AFTER.checked_sub(now.saturating_duration_since(*since)) {
            Some(left) if !left.is_zero() => Due::In(left),
            _ => Due::Now,
        }
    }
}

/// What repeats the loop: the phone's player (`platform::cue`), or a test's. It plays from the moment it is loaded, silent until it
/// sounds: loaded as the call begins, with the app in front, it never has to begin in the background, where the system may refuse
/// a player that has not played before.
trait Player {
    /// Plays the loop `wav` in place of what it played, silent.
    fn load(&mut self, wav: &[u8]) -> Result<(), String>;
    /// Has the loop heard from its beginning (`true`), or silent. Refused when nothing plays.
    fn sound(&mut self, on: bool) -> Result<(), String>;
    /// Nothing plays any more.
    fn unload(&mut self);
}

struct System;

impl Player for System {
    fn load(&mut self, wav: &[u8]) -> Result<(), String> {
        platform::load(wav)
    }

    fn sound(&mut self, on: bool) -> Result<(), String> {
        platform::sound(on)
    }

    fn unload(&mut self) {
        platform::unload();
    }
}

/// The loop loaded, and whether it sounds.
struct Speaker<P> {
    player: P,
    loaded: Option<Arc<Prepared>>,
    on: bool,
}

impl<P: Player> Speaker<P> {
    /// `prepared` is the loop from now on, sounding if the one before it did; `None`, none is.
    fn load(&mut self, prepared: Option<Arc<Prepared>>) -> Result<(), String> {
        self.loaded = prepared;
        if self.loaded.is_none() {
            self.on = false;
            self.player.unload();
            return Ok(());
        }
        self.again()
    }

    /// The player is made anew: an interruption stopped it, or a reset of the media services took it.
    fn again(&mut self) -> Result<(), String> {
        let Some(loaded) = &self.loaded else {
            return Ok(());
        };
        self.player.load(&loaded.wav)?;
        if self.on {
            self.player.sound(true)?;
        }
        Ok(())
    }

    /// Sounds from now on, or is silent. A player that stopped by itself is made anew, once.
    fn sound(&mut self, on: bool) -> Result<(), String> {
        self.on = on;
        match self.player.sound(on) {
            Err(_) if on => self.again(),
            done => done,
        }
    }
}

thread_local! {
    /// On the main thread, where the phone's player is.
    static SPEAKER: RefCell<Speaker<System>> = const { RefCell::new(Speaker { player: System, loaded: None, on: false }) };
}

/// What went wrong with the player, in the log: the sound is never worth a call's failing.
fn logged(what: &'static str, done: Result<(), String>) {
    match done {
        Ok(()) => tracing::info!(target: "cue", what, "the thinking sound's player answered"),
        Err(_) => {
            tracing::warn!(target: "cue", what, "the thinking sound's player refused; it may not be heard")
        }
    }
}

/// `prepared` plays from now on, silent until [`sound_cue`]; `None`, nothing does. On the main thread, in an open audio session.
pub fn load_cue(prepared: Option<Arc<Prepared>>) {
    let what = if prepared.is_some() { "load" } else { "unload" };
    logged(
        what,
        SPEAKER.with_borrow_mut(|speaker| speaker.load(prepared)),
    );
}

/// The loop is heard from its beginning, or silent. On the main thread.
pub fn sound_cue(on: bool) {
    let what = if on { "sound" } else { "silence" };
    logged(what, SPEAKER.with_borrow_mut(|speaker| speaker.sound(on)));
}

/// The audio is back after the system took it (an interruption, a reset of the media services): the player plays again, heard if it
/// was. On the main thread.
pub fn reload_cue() {
    logged("reload", SPEAKER.with_borrow_mut(Speaker::again));
}

/// From now on `changed` hears, on the main thread, whether the screen is off, as "only with the screen off" means it: the phone
/// locked (`platform::screen`), where the system tells it (iOS). This is the one signal it follows.
pub fn watch_screen_off<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    changed: impl Fn(bool) + Send + Sync + 'static,
) {
    crate::platform::screen::watch(app, Arc::new(changed));
}

/// The page's limiter (services/thinking-sound.ts `LIMITER`, a Web Audio compressor): a threshold just under full scale, a
/// hard knee, a high ratio, quick to act and to let go.
const THRESHOLD_DB: f32 = -2.0;
const RATIO: f32 = 20.0;
const ATTACK_SECONDS: f32 = 0.003;
const RELEASE_SECONDS: f32 = 0.1;
/// The level a Web Audio compressor adds back for what it may take off (its makeup: 0.6 of what full scale loses), so that the
/// app's sound is as loud as the page's.
const MAKEUP_DB: f32 = 0.6 * (-THRESHOLD_DB - -THRESHOLD_DB / RATIO);
/// How long the loop the player repeats lasts at least, in whole plays, and never fewer than two: its silences differ within
/// it, as the page's do.
const LOOP_SECONDS: f32 = 20.0;

fn db_to_gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

/// `pcm` moved by `gain_db` and through the limiter: what the page plays of one play of the sound. Above the threshold a
/// sample keeps what the ratio leaves of it; ahead of it the gain comes down over the attack (the page's compressor looks ahead
/// too), after it goes back up over the release, and it is never more than a sample allows: a raised sound does not clip.
fn shape(pcm: &[f32], rate: u32, gain_db: f32) -> Vec<f32> {
    let (gain, makeup) = (db_to_gain(gain_db), db_to_gain(MAKEUP_DB));
    let attack = (-1.0 / (ATTACK_SECONDS * rate as f32)).exp();
    let release = (-1.0 / (RELEASE_SECONDS * rate as f32)).exp();
    let raised: Vec<f32> = pcm.iter().map(|sample| sample * gain).collect();
    let mut reduction: Vec<f32> = raised
        .iter()
        .map(|sample| {
            let level = 20.0 * sample.abs().max(1e-9).log10();
            if level > THRESHOLD_DB {
                db_to_gain(THRESHOLD_DB + (level - THRESHOLD_DB) / RATIO - level)
            } else {
                1.0
            }
        })
        .collect();
    for at in (1..reduction.len()).rev() {
        reduction[at - 1] = reduction[at - 1].min(1.0 - (1.0 - reduction[at]) * attack);
    }
    for at in 1..reduction.len() {
        reduction[at] = reduction[at].min(1.0 - (1.0 - reduction[at - 1]) * release);
    }
    raised
        .iter()
        .zip(&reduction)
        .map(|(sample, reduction)| (sample * reduction * makeup).clamp(-1.0, 1.0))
        .collect()
}

/// The loop the player repeats, as a mono 16-bit WAV at `rate`: the sound at the person's offset, then a silence drawn in its
/// `interval`, again, for at least [`LOOP_SECONDS`]. It starts with the sound, as the page plays one at once. Refused for a
/// sound with no samples, longer than [`MAX_SOUND_SECONDS`] or at a rate out of [`RATES`], or a gap past [`MAX_GAP_SECONDS`]:
/// what the loop holds stays bounded.
pub fn render(
    pcm: &[f32],
    rate: u32,
    interval: [f32; 2],
    gain_db: f32,
    seed: u32,
) -> Result<Vec<u8>, String> {
    let [min, max] = interval;
    if pcm.is_empty()
        || !RATES.contains(&rate)
        || pcm.len() as f32 > MAX_SOUND_SECONDS * rate as f32
        || !(min >= 0.0 && max >= min && max <= MAX_GAP_SECONDS)
    {
        return Err("cue-sound-unplayable".into());
    }
    let play = shape(pcm, rate, gain_db);
    let mut seed = seed | 1;
    let mut samples: Vec<i16> = Vec::new();
    let mut plays = 0;
    while plays < 2 || (samples.len() as f32) < LOOP_SECONDS * rate as f32 {
        samples.extend(play.iter().map(|s| (s * f32::from(i16::MAX)) as i16));
        // xorshift: a gap anywhere in the interval.
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let gap = interval[0] + (seed as f32 / u32::MAX as f32) * (interval[1] - interval[0]);
        samples.extend(std::iter::repeat_n(0, (gap * rate as f32) as usize));
        plays += 1;
    }
    Ok(wav(&samples, rate))
}

fn wav(samples: &[i16], rate: u32) -> Vec<u8> {
    let data = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data as usize);
    out.extend(b"RIFF");
    out.extend((36 + data).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16_u32.to_le_bytes());
    out.extend(1_u16.to_le_bytes()); // PCM
    out.extend(1_u16.to_le_bytes()); // mono
    out.extend(rate.to_le_bytes());
    out.extend((rate * 2).to_le_bytes());
    out.extend(2_u16.to_le_bytes());
    out.extend(16_u16.to_le_bytes());
    out.extend(b"data");
    out.extend(data.to_le_bytes());
    for sample in samples {
        out.extend(sample.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const MANIFEST: &str = r#"{
      "default": "soft-heartbeat",
      "sounds": [
        {"id":"soft-heartbeat","interval":[4,6],"files":{"webm":"soft-heartbeat.webm","m4a":"soft-heartbeat.m4a"}},
        {"id":"single-beat","interval":[2,3],"files":{"webm":"single-beat.webm","m4a":"single-beat.m4a"}}
      ]
    }"#;
    const M4A: &[u8] = b"\0\0\0\x18ftypM4A \0\0\x02\0isomiso2";
    const INDEX: &[u8] = b"<!doctype html><meta http-equiv=\"refresh\" content=\"0; url=/voice/\">";

    /// The app's assets as Tauri's resolver answers them: a path it does not have is the site's index.html.
    fn assets(files: &'static [(&'static str, &'static [u8])]) -> impl Fn(&str) -> Option<Vec<u8>> {
        move |path| {
            Some(
                files
                    .iter()
                    .find(|(name, _)| *name == path)
                    .map_or(INDEX, |(_, bytes)| bytes)
                    .to_vec(),
            )
        }
    }

    const BUNDLED: &[(&str, &[u8])] = &[
        (SOUNDS_MANIFEST, MANIFEST.as_bytes()),
        ("voice/sounds/thinking/soft-heartbeat.m4a", M4A),
        ("voice/sounds/thinking/single-beat.m4a", M4A),
    ];

    #[test]
    fn the_chosen_sound_is_found_in_the_bundled_web_and_no_sound_is_the_default() {
        let (sound, bytes) = chosen_sound(assets(BUNDLED), Some("single-beat")).unwrap();
        assert_eq!(sound.id, "single-beat");
        assert_eq!(sound.interval, [2.0, 3.0]);
        assert_eq!(sound.asset(), "voice/sounds/thinking/single-beat.m4a");
        assert_eq!(bytes, M4A);
        // None chosen: the default.
        assert_eq!(
            chosen_sound(assets(BUNDLED), None).unwrap().0.id,
            "soft-heartbeat"
        );
    }

    #[test]
    fn a_sound_the_web_does_not_have_is_not_played() {
        assert!(chosen_sound(assets(BUNDLED), Some("breath"))
            .unwrap_err()
            .starts_with("cue-sound-unknown"));
        // The manifest names it, the file is not there: the resolver's index.html is no sound.
        const NO_FILE: &[(&str, &[u8])] = &[(SOUNDS_MANIFEST, MANIFEST.as_bytes())];
        assert!(chosen_sound(assets(NO_FILE), None)
            .unwrap_err()
            .starts_with("cue-sound-missing"));
        // A web with no sounds at all (one before them): its index.html is no manifest, and the app offers no player.
        assert_eq!(
            chosen_sound(assets(&[]), None).unwrap_err(),
            "cue-sounds-unreadable"
        );
        assert!(!cue_available(assets(&[])));
        assert_eq!(
            chosen_sound(|_| None, None).unwrap_err(),
            "cue-sounds-missing"
        );
    }

    #[test]
    fn a_file_name_that_leaves_the_sounds_folder_is_refused() {
        const OUT: &str = r#"{"default":"x","sounds":[{"id":"x","interval":[1,2],"files":{"m4a":"../index.html"}}]}"#;
        const BAD: &[(&str, &[u8])] = &[(SOUNDS_MANIFEST, OUT.as_bytes())];
        assert!(chosen_sound(assets(BAD), None)
            .unwrap_err()
            .starts_with("cue-sound-malformed"));
    }

    #[test]
    fn the_offset_is_whole_db_in_the_pages_range_and_none_is_the_sound_as_it_is() {
        assert_eq!(gain_db(None), Ok(0.0));
        assert_eq!(gain_db(Some(-6.4)), Ok(-6.0));
        assert_eq!(gain_db(Some(40.0)), Ok(10.0));
        assert_eq!(gain_db(Some(-99.0)), Ok(-20.0));
        assert!(gain_db(Some(f64::NAN)).is_err());
        assert!(gain_db(Some(f64::INFINITY)).is_err());
    }

    const THREAD: &str = "node|t1";

    /// A call on `t1`, its link open, with the person's choice.
    fn call(when: Option<When>) -> Thinking {
        let mut thinking = Thinking {
            when,
            ..Thinking::default()
        };
        thinking.linked(1, "s1".into());
        thinking
    }

    /// The page is frozen throughout, before the work or after: nothing of what follows is its word.
    #[test]
    fn with_the_page_frozen_the_sound_is_due_once_the_agent_has_worked_a_while_and_the_screen_is_off(
    ) {
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        // Locked first, the work after.
        let mut thinking = call(Some(When::ScreenOff));
        thinking.screen_off = true;
        assert_eq!(thinking.due(Some(THREAD), start), Due::No);
        thinking.works(1, "t1".into(), true, start);
        assert_eq!(
            thinking.due(Some(THREAD), after(1)),
            Due::In(Duration::from_secs(2))
        );
        assert_eq!(thinking.due(Some(THREAD), after(3)), Due::Now);
        // The harness saying so again does not begin the wait again; the work's end is the sound's.
        thinking.works(1, "t1".into(), true, after(4));
        assert_eq!(thinking.due(Some(THREAD), after(4)), Due::Now);
        thinking.works(1, "t1".into(), false, after(5));
        assert_eq!(thinking.due(Some(THREAD), after(9)), Due::No);
        // The work first, the lock after; the unlock ends it.
        let mut thinking = call(Some(When::ScreenOff));
        thinking.works(1, "t1".into(), true, start);
        assert_eq!(
            thinking.due(Some(THREAD), after(9)),
            Due::No,
            "the screen is on"
        );
        thinking.screen_off = true;
        assert_eq!(thinking.due(Some(THREAD), after(10)), Due::Now);
        thinking.screen_off = false;
        assert_eq!(thinking.due(Some(THREAD), after(11)), Due::No);
    }

    #[test]
    fn the_setting_who_is_heard_and_the_system_s_audio_silence_it() {
        let (start, later) = (Instant::now(), Instant::now() + Duration::from_secs(60));
        let mut thinking = call(Some(When::Always));
        thinking.works(1, "t1".into(), true, start);
        assert_eq!(
            thinking.due(Some(THREAD), later),
            Due::Now,
            "always: the screen on too"
        );
        thinking.heard = true;
        assert_eq!(thinking.due(Some(THREAD), later), Due::No);
        thinking.heard = false;
        thinking.held = true;
        assert_eq!(thinking.due(Some(THREAD), later), Due::No);
        thinking.held = false;
        thinking.when = None;
        assert_eq!(thinking.due(Some(THREAD), later), Due::No);
    }

    #[test]
    fn only_the_work_of_the_call_s_conversation_over_its_open_link_counts() {
        let (start, later) = (Instant::now(), Instant::now() + Duration::from_secs(60));
        let mut thinking = call(Some(When::Always));
        thinking.works(1, "t1".into(), true, start);
        assert_eq!(
            thinking.due(Some("node|t2"), later),
            Due::No,
            "the call moved to another"
        );
        assert_eq!(thinking.due(None, later), Due::No);
        // The link drops, and the call is resumed over another: it goes on. The old link's end, read late, is not the new one's.
        thinking.unlinked(1);
        assert_eq!(thinking.due(Some(THREAD), later), Due::No);
        thinking.linked(2, "s1".into());
        thinking.unlinked(1);
        assert_eq!(thinking.due(Some(THREAD), later), Due::Now);
        thinking.works(1, "t1".into(), false, later);
        assert_eq!(thinking.due(Some(THREAD), later), Due::Now);
        // Another call: what was known of the one before is not its.
        thinking.linked(3, "s2".into());
        assert_eq!(thinking.due(Some(THREAD), later), Due::No);
    }

    /// A player that writes down what is asked of it, and has stopped by itself when `stopped`.
    #[derive(Default)]
    struct Recorder {
        asked: Vec<&'static str>,
        stopped: bool,
    }

    impl Player for Recorder {
        fn load(&mut self, _: &[u8]) -> Result<(), String> {
            self.asked.push("load");
            self.stopped = false;
            Ok(())
        }

        fn sound(&mut self, on: bool) -> Result<(), String> {
            self.asked.push(if on { "sound" } else { "silence" });
            if self.stopped {
                Err("stopped".into())
            } else {
                Ok(())
            }
        }

        fn unload(&mut self) {
            self.asked.push("unload");
        }
    }

    #[test]
    fn the_player_is_loaded_ahead_of_the_sound_and_made_anew_after_an_interruption() {
        let mut speaker = Speaker {
            player: Recorder::default(),
            loaded: None,
            on: false,
        };
        let took = |speaker: &mut Speaker<Recorder>| std::mem::take(&mut speaker.player.asked);
        let loop_of = |key: &str| {
            Some(Arc::new(Prepared {
                key: key.into(),
                wav: vec![1],
            }))
        };
        speaker.again().unwrap();
        assert!(took(&mut speaker).is_empty(), "nothing to play again");
        speaker.load(loop_of("a")).unwrap();
        speaker.sound(true).unwrap();
        assert_eq!(took(&mut speaker), ["load", "sound"]);
        // An interruption's end, and another sound chosen, while it is heard: it goes on.
        speaker.again().unwrap();
        speaker.load(loop_of("b")).unwrap();
        assert_eq!(took(&mut speaker), ["load", "sound", "load", "sound"]);
        speaker.sound(false).unwrap();
        speaker.again().unwrap();
        assert_eq!(took(&mut speaker), ["silence", "load"]);
        // It stopped by itself meanwhile: made anew when it is to be heard.
        speaker.player.stopped = true;
        speaker.sound(true).unwrap();
        assert_eq!(took(&mut speaker), ["sound", "load", "sound"]);
        speaker.load(None).unwrap();
        assert_eq!(took(&mut speaker), ["unload"]);
        assert!(!speaker.on);
    }

    #[test]
    fn the_frequency_multiplies_the_silence_after_each_play_and_none_is_the_sound_s_own() {
        // None, or what a page cannot mean (not a number, out of the page's range), is the sound's own cadence.
        assert_eq!(interval_scale(None), 1.0);
        assert_eq!(interval_scale(Some(f64::NAN)), 1.0);
        assert_eq!(interval_scale(Some(f64::INFINITY)), 1.0);
        assert_eq!(interval_scale(Some(1.5)), 1.5);
        assert_eq!(interval_scale(Some(0.5)), 0.5);
        assert_eq!(interval_scale(Some(3.0)), 3.0);
        assert_eq!(interval_scale(Some(0.1)), 1.0);
        assert_eq!(interval_scale(Some(9.0)), 1.0);
        assert_eq!(interval_scale(Some(-2.0)), 1.0);
        // The soft heartbeat's 7–10 s: half, as is, three times.
        assert_eq!(scaled_interval([7.0, 10.0], 0.5), [3.5, 5.0]);
        assert_eq!(scaled_interval([7.0, 10.0], 1.0), [7.0, 10.0]);
        assert_eq!(scaled_interval([7.0, 10.0], 3.0), [21.0, 30.0]);
        // The web's longest gap (12 s) three times is what the app takes at most; a longer one is drawn at that.
        assert_eq!(scaled_interval([10.0, 12.0], 3.0), [30.0, 36.0]);
        assert_eq!(scaled_interval([20.0, 30.0], 3.0), [36.0, 36.0]);
    }

    #[test]
    fn another_frequency_is_another_loop_and_its_gaps_are_the_scaled_ones() {
        let rate = 8_000;
        let play = tone(rate, 0.5);
        let gaps = |wav: &[u8]| {
            // The silences between the plays, in seconds (a play is 0.5 s of tone, never a run of exact zeros).
            let all = samples(wav);
            let mut runs = Vec::new();
            let mut run = 0usize;
            for sample in all {
                if sample == 0 {
                    run += 1;
                } else {
                    if run > rate as usize / 10 {
                        runs.push(run as f32 / rate as f32);
                    }
                    run = 0;
                }
            }
            runs
        };
        let own = render(&play, rate, scaled_interval([2.0, 2.0], 1.0), 0.0, 3).unwrap();
        let slow = render(&play, rate, scaled_interval([2.0, 2.0], 3.0), 0.0, 3).unwrap();
        assert!(
            gaps(&own).iter().all(|gap| (gap - 2.0).abs() < 0.05),
            "{:?}",
            gaps(&own)
        );
        assert!(
            gaps(&slow).iter().all(|gap| (gap - 6.0).abs() < 0.05),
            "{:?}",
            gaps(&slow)
        );
        assert!(!gaps(&slow).is_empty());
    }

    fn samples(wav: &[u8]) -> Vec<i16> {
        (44..wav.len())
            .step_by(2)
            .map(|at| i16::from_le_bytes([wav[at], wav[at + 1]]))
            .collect()
    }

    /// One play: a 0.5 s low tone at `peak` of full scale.
    fn tone(rate: u32, peak: f32) -> Vec<f32> {
        (0..rate / 2)
            .map(|i| peak * (2.0 * std::f32::consts::PI * 60.0 * i as f32 / rate as f32).sin())
            .collect()
    }

    #[test]
    fn the_loop_is_the_sound_then_a_silence_in_its_interval_again_and_again() {
        let rate = 8_000;
        let play = tone(rate, 0.1);
        let wav = render(&play, rate, [4.0, 6.0], 0.0, 7).unwrap();
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), rate);
        assert_eq!(
            u32::from_le_bytes(wav[4..8].try_into().unwrap()) as usize,
            wav.len() - 8
        );
        let all = samples(&wav);
        assert!(all.len() as f32 >= LOOP_SECONDS * rate as f32);
        // It starts with the sound, and every sound is followed by a silence within the interval.
        assert_ne!(all[1], 0, "the first play at once");
        let mut at = 0;
        let mut plays = 0;
        while at < all.len() {
            at += play.len();
            let silence = all[at..].iter().take_while(|s| **s == 0).count();
            let seconds = silence as f32 / rate as f32;
            assert!(
                (4.0..=6.0).contains(&seconds),
                "a gap of {seconds} s after play {plays}"
            );
            at += silence;
            plays += 1;
        }
        assert!(plays >= 2);
        // Another seed, other silences: they are drawn, not fixed.
        assert_ne!(render(&play, rate, [4.0, 6.0], 0.0, 8).unwrap(), wav);
    }

    #[test]
    fn a_sound_that_would_not_end_or_would_not_fit_is_refused() {
        let rate = 8_000;
        let play = tone(rate, 0.1);
        // No samples (a file that decodes to nothing) would never fill the loop.
        assert!(render(&[], rate, [0.0, 0.0], 0.0, 1).is_err());
        assert!(render(&play, 0, [1.0, 2.0], 0.0, 1).is_err());
        assert!(render(&play, rate, [1.0, 1e30], 0.0, 1).is_err());
        assert!(render(&play, rate, [f32::NAN, 2.0], 0.0, 1).is_err());
        assert!(render(&tone(rate, 0.1).repeat(31), rate, [1.0, 2.0], 0.0, 1).is_err());
        const LONG: &str =
            r#"{"default":"x","sounds":[{"id":"x","interval":[1,1e30],"files":{"m4a":"x.m4a"}}]}"#;
        const BAD: &[(&str, &[u8])] = &[(SOUNDS_MANIFEST, LONG.as_bytes())];
        assert!(chosen_sound(assets(BAD), None)
            .unwrap_err()
            .starts_with("cue-sound-malformed"));
    }

    #[test]
    fn the_offset_moves_the_level_and_the_limiter_keeps_a_raised_sound_from_clipping() {
        let rate = 8_000;
        let peak = |gain_db: f32, of: f32| {
            let all = samples(&render(&tone(rate, of), rate, [1.0, 1.0], gain_db, 1).unwrap());
            all.iter().map(|s| s.unsigned_abs()).max().unwrap() as f32 / f32::from(i16::MAX)
        };
        // Beneath the threshold, as the page plays it: the offset and the compressor's makeup, nothing else.
        let quiet = peak(0.0, 0.1);
        assert!(
            (quiet - 0.1 * db_to_gain(MAKEUP_DB)).abs() < 0.002,
            "{quiet}"
        );
        let lowered = peak(-20.0, 0.1);
        assert!((lowered / quiet - 0.1).abs() < 0.01, "{lowered}");
        // A sound near full scale raised by 10 dB is held under it.
        let raised = peak(10.0, 0.89);
        assert!(raised < 1.0 && raised > 0.8, "{raised}");
        assert!((MAKEUP_DB - 1.14).abs() < 0.01);
    }
}
