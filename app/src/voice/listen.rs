//! P5-205b: one input for the process that owns voice playback.
mod local;
pub(super) mod log;
mod mac;
pub(crate) use local::Listening;
use log::LogEvent;
pub(crate) use mac::Microphone;

use super::{Reader, Speaker};
use std::{
    os::unix::fs::MetadataExt,
    path::Path,
    time::{Duration, Instant, SystemTime},
};

/// A window that started with Voice off has no playback handle to signal another
/// process when it saves "off". Check the saved switch too, including before first use.
#[derive(Default)]
pub(crate) struct SavedSwitch {
    checked: Option<(u64, SystemTime)>,
    enabled: bool,
}

impl SavedSwitch {
    pub fn enabled(&mut self, path: &Path) -> bool {
        let Ok(stamp) = std::fs::metadata(path).and_then(|m| m.modified().map(|t| (m.ino(), t)))
        else {
            return false;
        };
        if self.checked != Some(stamp) {
            self.enabled = crate::config::Config::load(path).is_ok_and(|c| c.read_replies_aloud);
            self.checked = Some(stamp);
        }
        self.enabled
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Transcript {
    pub text: String,
    pub first: Instant,
}

pub(crate) enum Heard {
    Pending,
    Words(Transcript),
    Notice(&'static str),
}

pub(crate) trait Input {
    /// Advance the engine even while muted or playing, surfacing startup notices.
    fn tick(&mut self, _now: Instant) -> Option<&'static str> {
        None
    }
    fn echo_delay(&self) -> Duration {
        AFTER_SPEECH
    }
    fn record(&self, _event: LogEvent) {}
    /// Whether a phrase has begun and is not over yet: what recognition goes by, not the loudness
    /// alone (P5-206).
    fn hearing(&self) -> bool {
        false
    }
    /// Called when the microphone reopens after playback and its echo.
    fn after_speech(&mut self, _now: Instant) {}
    fn poll(&mut self, now: Instant) -> Option<Heard>;
    /// Suspend recognition during playback, keeping the audio route alive.
    fn pause(&mut self, unexpected: bool);
    /// Release the microphone on mute and when Voice goes away.
    fn close(&mut self);
}

const AFTER_SPEECH: Duration = Duration::from_secs(1);
pub(super) const START_TIMEOUT: Duration = Duration::from_secs(10);

enum Speech {
    Idle,
    Starting(Instant),
    Playing,
    CancelledBeforeStart,
    QuietUntil { until: Instant, played: bool },
}

pub(crate) struct Audio<S, I: Input> {
    pub speaker: S,
    pub input: I,
    speech: Speech,
    audible: bool,
    hub_line: bool,
    muted: bool,
}

impl<S: Speaker, I: Input> Audio<S, I> {
    pub fn new(speaker: S, input: I) -> Self {
        Self {
            speaker,
            input,
            speech: Speech::Idle,
            audible: false,
            hub_line: false,
            muted: false,
        }
    }

    pub fn mute(&mut self, muted: bool) {
        if muted {
            self.input.close();
        }
        self.muted = muted;
    }

    pub fn muted(&self) -> bool {
        self.muted
    }

    /// The user is speaking to the open microphone.
    pub fn hearing(&self) -> bool {
        !self.muted && matches!(self.speech, Speech::Idle) && self.input.hearing()
    }

    /// What was last asked to be spoken is to be heard, or was.
    pub fn sounded(&self) -> bool {
        matches!(self.speech, Speech::QuietUntil { .. }) || self.speaker.audible()
    }

    pub fn poll(&mut self, reader: &mut Reader, command: &str) -> Option<Transcript> {
        self.poll_at(reader, command, Instant::now())
    }

    fn poll_at(&mut self, reader: &mut Reader, command: &str, now: Instant) -> Option<Transcript> {
        if let Some(message) = self.input.tick(now) {
            reader.say(message);
        }
        let skipped = self.speaker.tick(now);
        if skipped && self.hub_line {
            reader.hub_reply.playback_failed();
        }
        if self.speaker.speaking() {
            // A late start after our timeout may already have reached the live mic.
            self.input.pause(matches!(self.speech, Speech::Idle));
            // Local synthesis holds the mic before any audio has reached the player.
            if !self.audible && self.speaker.audible() {
                self.input.record(LogEvent::PlaybackStart);
                self.audible = true;
            }
            self.speech = Speech::Playing;
            return None;
        }
        match self.speech {
            Speech::Starting(start) => {
                // A short utterance can finish between polls. A timeout alone
                // still needs the echo delay, but doesn't invite a short reply.
                let played = self.speaker.finished();
                if !played && now.duration_since(start) < START_TIMEOUT {
                    return None;
                }
                self.quiet(now, played && !skipped);
            }
            Speech::Playing | Speech::CancelledBeforeStart => {
                self.quiet(now, !skipped && matches!(self.speech, Speech::Playing));
            }
            Speech::QuietUntil { until, played } if now >= until => {
                self.speech = Speech::Idle;
                if !self.muted {
                    self.input.record(LogEvent::MicReopen);
                    if played {
                        self.input.after_speech(now);
                    }
                }
            }
            _ => {}
        }
        if matches!(self.speech, Speech::Idle) {
            reader.hub_reply.idle(now);
        }
        // The room may still echo. Only hold back input, not the next queued reply.
        let line = if !self.muted && matches!(self.speech, Speech::Idle) {
            match self.input.poll(now) {
                // Let the user finish before a queued reply suspends recognition.
                Some(Heard::Pending) => return None,
                Some(Heard::Words(words)) => Some(words),
                Some(Heard::Notice(message)) => {
                    reader.say(message);
                    None
                }
                None => None,
            }
        } else {
            None
        };
        reader.poll(self, command);
        line
    }

    fn quiet(&mut self, now: Instant, played: bool) {
        // A whole line may have played between polls.
        if played && !self.audible {
            self.input.record(LogEvent::PlaybackStart);
        }
        if played || self.audible {
            self.input.record(LogEvent::PlaybackEnd);
        }
        self.audible = false;
        self.speech = Speech::QuietUntil {
            until: now + self.input.echo_delay(),
            played,
        };
    }
}

// The voice switch drops the whole reader, including any unfinished transcription.
impl<S, I: Input> Drop for Audio<S, I> {
    fn drop(&mut self) {
        if self.audible {
            self.input.record(LogEvent::PlaybackEnd);
        }
        self.input.close();
    }
}

impl<S: Speaker, I: Input> Speaker for Audio<S, I> {
    fn speak(&mut self, text: &str) {
        self.hub_line = false;
        self.input.pause(false);
        self.speech = Speech::Starting(Instant::now());
        self.speaker.speak(text);
    }

    fn speak_hub(&mut self, text: &str) {
        self.speak(text);
        self.hub_line = true;
    }

    fn speaking(&self) -> bool {
        matches!(
            self.speech,
            Speech::Starting(_) | Speech::Playing | Speech::CancelledBeforeStart
        )
    }

    fn stop(&mut self) {
        // A cancelled request may never start. Wait for silence just as after normal playback.
        if matches!(self.speech, Speech::Starting(_) | Speech::Playing) {
            self.speech = if self.speaker.audible() || self.speaker.finished() {
                Speech::Playing
            } else {
                Speech::CancelledBeforeStart
            };
        }
        self.speaker.stop();
    }
}

const SENTENCE_PAUSE: Duration = Duration::from_secs(1);
const HESITATION: Duration = Duration::from_millis(2500);
const MAX_PAUSE: Duration = Duration::from_secs(3);
const MAX_READING_DELAY: Duration = Duration::from_secs(15);

#[derive(Default)]
struct Phrase {
    text: String,
    // A system recognition task can end before the user finishes their sentence.
    previous: usize,
    first: Option<Instant>,
    changed: Option<Instant>,
}

impl Phrase {
    fn pause(&mut self, unexpected: bool) {
        if unexpected {
            *self = Self::default();
        } else {
            // The next request replaces only the suffix. Time spent reading
            // aloud isn't a pause by the user.
            self.previous = self.text.len();
            self.changed = None;
        }
    }

    fn heard(&mut self, now: Instant, finished: bool) -> Option<Heard> {
        // take resets the phrase, including the time of the first partial result.
        let first = self.first?;
        self.changed.get_or_insert(now);
        match self.take(now, finished) {
            Some(text) => Some(Heard::Words(Transcript { text, first })),
            None if now.duration_since(first) < MAX_READING_DELAY => Some(Heard::Pending),
            None => None,
        }
    }

    fn update(&mut self, text: String, now: Instant) {
        // Each interim result replaces the whole transcript, sometimes with identical text.
        if !text.trim().is_empty() && self.text[self.previous..] != text {
            self.text.truncate(self.previous);
            self.text.push_str(&text);
            self.first.get_or_insert(now);
            self.changed = Some(now);
        }
    }

    fn take(&mut self, now: Instant, finished: bool) -> Option<String> {
        let changed = self.changed?;
        if finished {
            self.previous = self.text.len();
        }
        let end = self.text.trim_end();
        let pause = if end.ends_with(['。', '？', '！', '?', '!']) {
            SENTENCE_PAUSE
        } else if end.ends_with(['，', ',', '、'])
            || ["嗯", "呃", "那个", "就是", "然后"]
                .iter()
                .any(|word| end.ends_with(word))
        {
            HESITATION
        } else {
            MAX_PAUSE
        };
        if now.duration_since(changed) < pause {
            return None;
        }
        Some(std::mem::take(self).text)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::voice::Line;
    use std::{cell::Cell, rc::Rc};

    #[test]
    fn a_window_with_no_playback_lock_can_still_turn_off_the_microphone() {
        let dir = std::env::temp_dir().join(format!("paddock-listen-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("config.toml");
        let mut switch = SavedSwitch::default();
        crate::settings_view::write(&path, "read_replies_aloud = true").unwrap();
        assert!(switch.enabled(&path));
        crate::settings_view::write(&path, "read_replies_aloud = false").unwrap();
        let after_save = switch.enabled(&path);
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_dir(dir).unwrap();
        assert!(!after_save);
        assert!(!switch.enabled(&path));
    }

    #[test]
    fn punctuation_and_fillers_allow_different_pauses() {
        let start = Instant::now();
        for (endings, ms) in [
            (&["。", "？", "！", "?", "!"][..], 1000),
            (
                &["，", ",", "、", "嗯", "呃", "那个", "就是", "然后"][..],
                2500,
            ),
            (&["没有标点"][..], 3000),
        ] {
            for ending in endings {
                let mut phrase = Phrase::default();
                let words = format!("请帮我看{ending} ");
                phrase.update(words.clone(), start);
                if ms > 1000 {
                    assert_eq!(
                        phrase.take(start + Duration::from_secs(1), false),
                        None,
                        "{ending}"
                    );
                }
                assert_eq!(
                    phrase.take(start + Duration::from_millis(ms - 1), false),
                    None
                );
                assert_eq!(
                    phrase.take(start + Duration::from_millis(ms), false),
                    Some(words)
                );
            }
        }
    }

    #[test]
    fn resuming_mid_sentence_restarts_the_pause() {
        let mut phrase = Phrase::default();
        let start = Instant::now();
        phrase.update("然后".into(), start);
        phrase.update("然后再看看".into(), start + Duration::from_secs(2));
        assert_eq!(phrase.take(start + Duration::from_secs(4), false), None);
        assert_eq!(
            phrase
                .take(start + Duration::from_secs(5), false)
                .as_deref(),
            Some("然后再看看")
        );
    }

    #[test]
    fn only_the_latest_revision_is_taken_once_even_across_recognition_tasks() {
        let mut phrase = Phrase::default();
        let start = Instant::now();
        let later = |ms| start + Duration::from_millis(ms);
        phrase.update("你".into(), start);
        phrase.update("你好，主控。".into(), later(700));
        assert_eq!(phrase.take(later(1100), false), None);
        phrase.update("你好，主控。".into(), later(1500));
        assert_eq!(
            phrase.take(later(1800), false).as_deref(),
            Some("你好，主控。")
        );
        assert_eq!(phrase.take(later(1900), true), None);
        phrase.update(" 好的 ".into(), later(2000));
        assert_eq!(phrase.take(later(2000), true), None);
        phrase.update("继续".into(), later(2200));
        phrase.update("继续。".into(), later(2300));
        assert_eq!(
            phrase.take(later(3300), false).as_deref(),
            Some(" 好的 继续。")
        );
        phrase.update(" ".into(), later(3400));
        assert_eq!(phrase.take(later(6400), false), None);
    }

    struct Mic {
        listening: Rc<Cell<bool>>,
        engine: Rc<Cell<bool>>,
        phrase: Phrase,
        next: Option<String>,
        after_speech: Option<Instant>,
    }

    impl Input for Mic {
        fn after_speech(&mut self, now: Instant) {
            self.after_speech = Some(now);
        }

        fn poll(&mut self, now: Instant) -> Option<Heard> {
            self.engine.set(true);
            self.listening.set(true);
            self.next
                .take()
                .map(|text| Heard::Words(Transcript { text, first: now }))
                .or_else(|| self.phrase.heard(now, false))
        }

        fn pause(&mut self, unexpected: bool) {
            self.phrase.pause(unexpected);
            self.listening.set(false);
        }

        fn close(&mut self) {
            self.pause(true);
            self.engine.set(false);
        }
    }

    struct Output {
        listening: Rc<Cell<bool>>,
        speaking: Option<String>,
        finished: bool,
        skipped: bool,
    }

    impl Speaker for Output {
        fn tick(&mut self, _: Instant) -> bool {
            std::mem::take(&mut self.skipped)
        }
        fn speak(&mut self, text: &str) {
            assert!(!self.listening.get());
            self.speaking = Some(text.to_owned());
            self.finished = false;
        }

        fn speaking(&self) -> bool {
            self.speaking.is_some()
        }

        fn finished(&self) -> bool {
            self.finished
        }

        fn stop(&mut self) {
            self.speaking = None;
        }
    }

    fn setup() -> (Audio<Output, Mic>, Rc<Cell<bool>>) {
        let listening = Rc::new(Cell::new(false));
        let audio = Audio::new(
            Output {
                listening: listening.clone(),
                speaking: None,
                finished: false,
                skipped: false,
            },
            Mic {
                listening: listening.clone(),
                engine: Rc::default(),
                phrase: Phrase::default(),
                next: None,
                after_speech: None,
            },
        );
        (audio, listening)
    }

    /// Step the same fake audio used below while the delivery worker is waiting.
    pub(in crate::voice) fn fake_playback()
    -> impl FnMut(&mut Reader, Instant, bool) -> Option<String> {
        let (mut audio, _) = setup();
        move |reader, now, ended| {
            if ended {
                audio.speaker.speaking = None;
            }
            audio.poll_at(reader, "", now);
            audio.speaker.speaking.clone()
        }
    }

    pub(in crate::voice) fn fail_audio(reader: &mut Reader, another_line: bool, now: Instant) {
        let (mut audio, _) = setup();
        audio.poll_at(reader, "", now);
        if another_line {
            reader.say("另一个主控");
            audio.speaker.speaking = None;
            audio.speaker.finished = true;
            audio.poll_at(reader, "", now);
        }
        audio.speaker.speaking = None;
        audio.speaker.finished = true;
        audio.speaker.skipped = true;
        audio.poll_at(reader, "", now);
        audio.poll_at(reader, "", now + Duration::from_secs(1));
    }

    pub(in crate::voice) fn across_playback(reader: &mut Reader, first: Instant) -> Transcript {
        let (mut audio, _) = setup();
        let at = |seconds| first + Duration::from_secs(seconds);
        let spell = crate::agents::Spell::new(&crate::corral::Agent::default());
        reader.hub_reply.queued(&spell);
        reader.queue.push_back(Line::Hub(spell, "对吗？".into()));
        audio.input.phrase.update(" 对".into(), first);
        audio.input.phrase.update(" 对，".into(), at(14));
        assert_eq!(audio.poll_at(reader, "", at(15)), None);
        assert_eq!(audio.speaker.speaking.as_deref(), Some("对吗？"));
        audio.poll_at(reader, "", at(16));
        audio.speaker.speaking = None;
        audio.poll_at(reader, "", at(19));
        assert_eq!(audio.poll_at(reader, "", at(20)), None);
        audio.input.phrase.update("再等等。 ".into(), at(21));
        audio.poll_at(reader, "", at(22)).unwrap()
    }

    #[test]
    fn queued_speech_waits_for_partial_words_and_the_full_pause() {
        for (words, seconds) in [("对。", 1), ("继续", 3)] {
            let (mut audio, listening) = setup();
            let mut reader = Reader::default();
            let start = Instant::now();
            let end = start + Duration::from_secs(seconds);
            audio.input.phrase.update(words.into(), start);
            reader.say("新的回复");
            assert_eq!(
                audio.poll_at(&mut reader, "", end - Duration::from_millis(1)),
                None
            );
            assert!(listening.get());
            assert!(!audio.speaking());
            let line = audio.poll_at(&mut reader, "", end).unwrap();
            assert_eq!(line.text, words);
            assert_eq!(line.first, start);
            assert_eq!(audio.speaker.speaking.as_deref(), Some("新的回复"));
        }
    }

    #[test]
    fn continuous_words_hold_speech_for_fifteen_seconds_then_resume_the_phrase() {
        let (mut audio, listening) = setup();
        let mut reader = Reader::default();
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        for second in 0..=15 {
            audio
                .input
                .phrase
                .update(format!("到第{second}"), at(second));
            if second == 9 {
                reader.say("请看屏幕");
            }
            assert_eq!(audio.poll_at(&mut reader, "", at(second)), None);
            assert_eq!(audio.speaking(), second == 15);
        }
        assert!(!listening.get());
        audio.poll_at(&mut reader, "", at(16));
        audio.speaker.speaking = None;
        audio.poll_at(&mut reader, "", at(20));
        assert_eq!(audio.poll_at(&mut reader, "", at(21)), None);
        assert!(listening.get());
        audio.input.phrase.update("步。".into(), at(22));
        let line = audio.poll_at(&mut reader, "", at(23)).unwrap();
        assert_eq!(line.text, "到第15步。");
        assert_eq!(line.first, start);
    }

    #[test]
    fn unexpected_speech_after_timeout_discards_possible_feedback() {
        let (mut audio, _) = setup();
        let mut reader = Reader::default();
        audio.speak("迟到的声音");
        audio.speaker.speaking = None;
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        audio.poll_at(&mut reader, "", at(10));
        audio.poll_at(&mut reader, "", at(11));
        audio.input.phrase.update("迟到的".into(), at(11));
        audio.speaker.speaking = Some("迟到的声音".into());
        assert_eq!(audio.poll_at(&mut reader, "", at(12)), None);
        audio.speaker.speaking = None;
        audio.poll_at(&mut reader, "", at(13));
        assert_eq!(audio.poll_at(&mut reader, "", at(14)), None);
        audio.input.phrase.update("继续。".into(), at(15));
        let line = audio.poll_at(&mut reader, "", at(16)).unwrap();
        assert_eq!(line.text, "继续。");
        assert_eq!(line.first, at(15));
    }

    #[test]
    fn speech_suspends_recognition_but_only_mute_or_off_releases_the_engine() {
        let (mut audio, listening) = setup();
        let engine = audio.input.engine.clone();
        let mut reader = Reader::default();
        let start = Instant::now();
        audio.poll_at(&mut reader, "", start);
        assert!(engine.get() && listening.get());
        audio.speak("请确认");
        audio.poll_at(&mut reader, "", start);
        assert!(engine.get() && !listening.get());
        audio.speaker.speaking = None;
        audio.poll_at(&mut reader, "", start);
        audio.poll_at(&mut reader, "", start + Duration::from_millis(999));
        assert!(engine.get() && !listening.get());
        audio.poll_at(&mut reader, "", start + Duration::from_secs(1));
        assert!(engine.get() && listening.get());
        audio.speak("还有一条");
        audio.mute(true);
        assert!(!engine.get() && !listening.get());
        audio.mute(false);
        reader.stop(&mut audio);
        audio.poll_at(&mut reader, "", start + Duration::from_secs(2));
        audio.poll_at(&mut reader, "", start + Duration::from_secs(3));
        assert!(engine.get());
        drop(audio);
        assert!(!engine.get());
    }

    #[test]
    fn missing_speech_callbacks_time_out_then_allow_the_echo_to_fade() {
        let (mut audio, listening) = setup();
        let mut reader = Reader::default();
        audio.speak("没有回调");
        audio.speaker.speaking = None;
        let start = Instant::now();
        audio.poll_at(&mut reader, "", start + Duration::from_secs(9));
        assert!(audio.speaking());
        audio.poll_at(&mut reader, "", start + Duration::from_secs(10));
        assert!(!audio.speaking());
        assert!(!listening.get());
        audio.poll_at(&mut reader, "", start + Duration::from_secs(11));
        assert!(listening.get());
    }

    #[test]
    fn no_input_between_requesting_speech_and_the_synthesizer_starting() {
        let (mut audio, listening) = setup();
        let mut reader = Reader::default();
        let now = Instant::now();
        audio.poll_at(&mut reader, "", now);
        audio.speak("第一句");
        let pending = audio.speaker.speaking.take();
        audio.poll_at(&mut reader, "", now + Duration::from_millis(100));
        assert!(!listening.get());
        reader.queue.push_back(Line::Ready("第二句".into()));
        audio.poll_at(&mut reader, "", now + Duration::from_secs(2));
        assert!(audio.speaker.speaking.is_none());
        assert!(!listening.get());
        audio.speaker.speaking = pending;
        audio.poll_at(&mut reader, "", now + Duration::from_secs(3));
        assert!(!listening.get());
        audio.speaker.speaking = None;
        audio.poll_at(&mut reader, "", now + Duration::from_secs(4));
        assert_eq!(audio.speaker.speaking.as_deref(), Some("第二句"));
        assert!(!listening.get());
    }

    #[test]
    fn stopping_before_playback_starts_does_not_need_a_completion_callback() {
        let (mut audio, listening) = setup();
        let mut reader = Reader::default();
        let now = Instant::now();
        audio.speak("尚未开始");
        audio.speaker.speaking = None;
        reader.stop(&mut audio);
        audio.poll_at(&mut reader, "", now);
        assert!(!listening.get());
        audio.poll_at(&mut reader, "", now + Duration::from_secs(1));
        assert!(listening.get());

        // If the synth starts late despite cancellation, close the live input again.
        audio.speaker.speaking = Some("迟到的声音".into());
        audio.poll_at(&mut reader, "", now + Duration::from_secs(2));
        assert!(!listening.get());
    }

    #[test]
    fn a_short_utterance_can_finish_between_polls() {
        let (mut audio, listening) = setup();
        let mut reader = Reader::default();
        let now = Instant::now();
        audio.speak("对");
        audio.speaker.speaking = None;
        audio.speaker.finished = true;
        audio.poll_at(&mut reader, "", now);
        assert!(!listening.get());
        audio.poll_at(&mut reader, "", now + Duration::from_secs(1));
        assert!(listening.get());
    }

    #[test]
    fn waits_a_second_after_the_end_before_reopening_the_mic() {
        let (mut audio, listening) = setup();
        let mut reader = Reader::default();
        let end = Instant::now() + Duration::from_secs(1);
        audio.speak("你好");
        audio.poll_at(&mut reader, "", end - Duration::from_millis(500));
        audio.speaker.speaking = None;
        audio.poll_at(&mut reader, "", end);
        assert!(!listening.get());
        audio.poll_at(&mut reader, "", end + Duration::from_millis(999));
        assert!(!listening.get());
        audio.poll_at(&mut reader, "", end + Duration::from_secs(1));
        assert!(listening.get());
    }

    #[test]
    fn local_generation_and_playback_keep_the_mic_paused_through_the_last_echo() {
        use crate::voice::{
            engine::{Mode, tests::Fake},
            output,
        };
        struct Player(Rc<Cell<bool>>);
        impl output::Player for Player {
            fn push(&mut self, _: &[u8]) -> bool {
                self.0.set(true);
                true
            }
            fn audible(&self) -> bool {
                self.0.get()
            }
            fn drained(&self) -> bool {
                !self.0.get()
            }
            fn stop(&mut self) {
                self.0.set(false);
            }
        }
        let (engine, child) = Fake::new(Mode::Tts);
        let playing = Rc::new(Cell::new(false));
        let listening = Rc::new(Cell::new(false));
        let apple = Output {
            listening: listening.clone(),
            speaking: None,
            finished: false,
            skipped: false,
        };
        let speaker = output::Output::new(apple, Player(playing.clone()), engine);
        let mic = Mic {
            listening: listening.clone(),
            engine: Rc::default(),
            phrase: Phrase::default(),
            next: None,
            after_speech: None,
        };
        let mut audio = Audio::new(speaker, mic);
        let mut reader = Reader::default();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        child.ready();
        audio.poll_at(&mut reader, "", start);
        assert!(listening.get());
        reader.say("第一条");
        audio.poll_at(&mut reader, "", start);
        child.request(1);
        assert!(!listening.get());
        child.block(1);
        child.done(1, "");
        audio.poll_at(&mut reader, "", at(100));
        audio.poll_at(&mut reader, "", at(5000));
        assert!(playing.get() && !listening.get());
        playing.set(false);
        audio.poll_at(&mut reader, "", at(5100));
        audio.poll_at(&mut reader, "", at(6099));
        assert!(!listening.get());
        audio.poll_at(&mut reader, "", at(6100));
        assert!(listening.get());
        assert_eq!(audio.input.after_speech, Some(at(6100)));
        reader.say("第二条");
        audio.poll_at(&mut reader, "", at(6100));
        child.request(2);
        reader.stop(&mut audio);
        child.cancelled(2);
        child.block(2);
        child.done(2, "");
        audio.poll_at(&mut reader, "", at(6200));
        assert!(!playing.get() && !listening.get());
        audio.poll_at(&mut reader, "", at(7200));
        assert!(listening.get());
        // Cancelling synthesis before any PCM shouldn't renew the reply window.
        assert_eq!(audio.input.after_speech, Some(at(6100)));
    }

    #[test]
    fn muting_mid_capture_stops_input_but_allows_speech() {
        let (mut audio, listening) = setup();
        let mut reader = Reader::default();
        audio.poll(&mut reader, "");
        assert!(listening.get());
        audio.mute(true);
        assert!(!listening.get());
        audio.poll(&mut reader, "");
        assert!(!listening.get());
        reader.say("主控在等你批准");
        audio.poll(&mut reader, "");
        assert!(audio.speaking());
        audio.mute(false);
        audio.poll(&mut reader, "");
        assert!(!listening.get());
        reader.stop(&mut audio);
        let now = Instant::now();
        audio.poll_at(&mut reader, "", now);
        audio.poll_at(&mut reader, "", now + Duration::from_secs(1));
        assert!(listening.get());
        drop(audio);
        assert!(!listening.get());
    }

    #[test]
    fn returns_exact_transcripts_without_echoing() {
        let (mut audio, _) = setup();
        let mut reader = Reader::default();
        for line in [" 第一句。", "第二句！"] {
            audio.input.next = Some(line.into());
            assert_eq!(audio.poll(&mut reader, "").unwrap().text, line);
            assert!(!audio.speaking());
            assert!(reader.summary.is_none());
        }
    }

    #[test]
    fn pauses_before_controller_speech_then_listens_again() {
        let (mut audio, listening) = setup();
        let mut reader = Reader::default();
        let mut now = Instant::now();
        audio.poll_at(&mut reader, "", now);
        assert!(listening.get());
        for line in ["第一句。", "第二句。", "主控在等你批准"] {
            reader.queue.push_back(Line::Ready(line.into()));
            audio.poll_at(&mut reader, "", now);
            assert_eq!(audio.speaker.speaking.as_deref(), Some(line));
            audio.poll_at(&mut reader, "", now);
            assert!(!listening.get());
            reader.stop(&mut audio);
            audio.poll_at(&mut reader, "", now);
            audio.poll_at(&mut reader, "", now + Duration::from_millis(999));
            assert!(!listening.get());
            now += Duration::from_secs(1);
            audio.poll_at(&mut reader, "", now);
            assert!(listening.get());
        }
        drop(audio);
        assert!(!listening.get());
    }
}
