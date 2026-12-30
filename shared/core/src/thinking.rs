//! When the thinking sound is heard, for an app that plays it itself (docs/BRIDGE.md -> "The cues"): in a call, while its agent
//! works, as the person's setting says. Only the decision: the app feeds it what it learns, whether or not the page runs, and
//! plays what it answers.
use std::time::{Duration, Instant};

/// When the person wants the sound (Settings -> Call), short of never.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    /// Only while the screen is off, as the app reads the screen.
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
        let thread = conversation.and_then(|key| key.split_once('|')).map(|(_, thread)| thread);
        let Some((_, since)) = self.work.as_ref().filter(|(works, _)| Some(works.as_str()) == thread) else {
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

#[cfg(test)]
mod tests {
    use super::*;

    const THREAD: &str = "node|t1";

    /// A call on `t1`, its link open, with the person's choice.
    fn call(when: Option<When>) -> Thinking {
        let mut thinking = Thinking { when, ..Thinking::default() };
        thinking.linked(1, "s1".into());
        thinking
    }

    /// The page is frozen throughout, before the work or after: nothing of what follows is its word.
    #[test]
    fn with_the_page_frozen_the_sound_is_due_once_the_agent_has_worked_a_while_and_the_screen_is_off() {
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        // Locked first, the work after.
        let mut thinking = call(Some(When::ScreenOff));
        thinking.screen_off = true;
        assert_eq!(thinking.due(Some(THREAD), start), Due::No);
        thinking.works(1, "t1".into(), true, start);
        assert_eq!(thinking.due(Some(THREAD), after(1)), Due::In(Duration::from_secs(2)));
        assert_eq!(thinking.due(Some(THREAD), after(3)), Due::Now);
        // The harness saying so again does not begin the wait again; the work's end is the sound's.
        thinking.works(1, "t1".into(), true, after(4));
        assert_eq!(thinking.due(Some(THREAD), after(4)), Due::Now);
        thinking.works(1, "t1".into(), false, after(5));
        assert_eq!(thinking.due(Some(THREAD), after(9)), Due::No);
        // The work first, the lock after; the unlock ends it.
        let mut thinking = call(Some(When::ScreenOff));
        thinking.works(1, "t1".into(), true, start);
        assert_eq!(thinking.due(Some(THREAD), after(9)), Due::No, "the screen is on");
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
        assert_eq!(thinking.due(Some(THREAD), later), Due::Now, "always: the screen on too");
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
        assert_eq!(thinking.due(Some("node|t2"), later), Due::No, "the call moved to another");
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
}
