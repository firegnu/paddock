//! Energy-gated whole-phrase recognition. Only the tap supplies audio and its timestamp.
use super::{Heard, Input, LogEvent, MAX_READING_DELAY, Phrase};
use crate::voice::engine::{Engine, Event};
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

pub(crate) struct Chunk {
    pub start: Instant,
    pub end: Instant,
    pub voiced: bool,
    pub pcm: Vec<u8>,
}

pub(crate) trait Source: Input {
    /// Drain the current tap and report whether its device had to be released.
    fn capture(&mut self) -> Result<(Vec<Chunk>, bool), &'static str>;
    fn retry(&mut self, pcm: &[u8]) -> Result<Option<String>, &'static str>;
    fn cancel_retry(&mut self);
}

const BYTES_PER_SECOND: usize = 32_000;
const PRE_ROLL: usize = BYTES_PER_SECOND / 2;
const SILENCE: Duration = Duration::from_millis(600);
const SHORT_SPEECH: Duration = Duration::from_secs(1);
const REPLY_WINDOW: Duration = Duration::from_secs(10);
pub(in crate::voice::listen) const REPEAT: &str = "没听清，请再说一遍。";

fn only_fillers(text: &str) -> bool {
    let mut found = false;
    for c in text.chars() {
        if matches!(c, '嗯' | '啊' | '呃' | '哦' | '唔') {
            found = true;
        } else if !c.is_whitespace()
            && !c.is_ascii_punctuation()
            && !"，。！？、；：…—“”‘’「」『』（）《》〈〉【】〔〕·～．".contains(c)
        {
            return false;
        }
    }
    found
}

#[derive(Default, PartialEq)]
enum State {
    #[default]
    Collect,
    Waiting,
    Retry(Instant),
    Ready,
}

#[derive(Default)]
struct Utterance {
    phrase: Phrase,
    // Only prepended to local requests. Keep onset, voiced time and Apple retries unchanged.
    pre_roll: Vec<u8>,
    pcm: Vec<u8>,
    state: State,
    fallback: bool,
    voiced: Duration,
    last: Option<Instant>,
    // A cut commits the submitted prefix. Keep recording the suffix while it runs.
    cut: usize,
    continued: bool,
    missing_prefix: bool,
}

pub(crate) struct Listening<M> {
    pub mic: M,
    pub log_path: Option<std::path::PathBuf>,
    engine: Engine,
    words: Utterance,
    result: Option<Event>,
    reopened: Option<Instant>,
    flash_until: Option<Instant>,
    warned_stopped: bool,
}

impl<M> Listening<M> {
    pub fn new(mic: M, engine: Engine) -> Self {
        Self {
            mic,
            log_path: None,
            engine,
            words: Utterance::default(),
            result: None,
            reopened: None,
            flash_until: None,
            warned_stopped: false,
        }
    }

    pub fn flashing(&self, now: Instant) -> bool {
        self.flash_until.is_some_and(|until| now < until)
    }

    pub fn status(&self) -> crate::voice::engine::Status {
        self.engine.status()
    }

    pub fn remember_voiceprint(&mut self, path: std::path::PathBuf) {
        self.engine.remember_voiceprint(path);
    }
}

impl<M: Source> Listening<M> {
    fn clear(&mut self) {
        self.engine.cancel(Instant::now());
        self.mic.cancel_retry();
        self.words = Utterance::default();
        self.result = None;
    }

    fn reject_voice(&mut self, now: Instant) {
        self.clear();
        self.flash_until = Some(now + Duration::from_millis(600));
    }

    fn append(&mut self, chunk: Chunk, now: Instant) {
        let words = &mut self.words;
        if chunk.voiced {
            words.voiced += chunk.end.duration_since(chunk.start);
            if words.phrase.first.is_none() {
                words.phrase.first = Some(chunk.start);
                // A phrase begun during warm-up stays ineligible for local recognition.
                words.fallback = self.engine.starting();
            }
            words.last = Some(chunk.end);
            if words.cut != 0 {
                words.continued = true;
            } else if words.state != State::Collect {
                self.engine.cancel(now);
                self.mic.cancel_retry();
                self.result = None;
                words.phrase.text.truncate(words.phrase.previous);
                words.state = State::Collect;
            }
        }
        if words.phrase.first.is_some() {
            words.pcm.extend(chunk.pcm);
        } else if self.engine.voiceprint() {
            words.pre_roll.extend(chunk.pcm);
            let excess = words.pre_roll.len().saturating_sub(PRE_ROLL);
            words.pre_roll.drain(..excess);
        }
    }

    fn accept(&mut self, text: String) {
        let words = &mut self.words;
        if !text.trim().is_empty() {
            words.phrase.text.push_str(&text);
        }
        if words.cut != 0 {
            words.pre_roll.clear();
            words.pcm.drain(..words.cut);
            words.missing_prefix = true;
            words.cut = 0;
            words.phrase.previous = words.phrase.text.len();
            if std::mem::take(&mut words.continued) {
                words.state = State::Collect;
                return;
            }
        }
        words.state = State::Ready;
    }

    fn advance(&mut self, now: Instant) -> Result<Option<Heard>, &'static str> {
        if let Some(event) = self.result.take() {
            match event {
                Event::Done(text) => self.accept(text),
                _ => {
                    self.words.state = State::Collect;
                    self.words.fallback = true;
                    self.words.cut = 0;
                }
            }
        }
        let words = &mut self.words;
        let Some(first) = words.phrase.first else {
            return Ok(None);
        };
        let last = *words.last.get_or_insert(now);
        let quiet = now.duration_since(last) >= SILENCE;
        let long = words.pcm.len() >= 28 * BYTES_PER_SECOND;
        let pending = (now.duration_since(first) < MAX_READING_DELAY).then_some(Heard::Pending);
        if words.state == State::Collect && !quiet && !long {
            return Ok(pending);
        }
        if words.state == State::Collect && !words.fallback && self.engine.ready() {
            let len = words
                .pcm
                .len()
                .min(30 * BYTES_PER_SECOND - words.pre_roll.len());
            if long {
                words.cut = len;
                words.continued = words.pcm.len() > len;
            }
            let mut pcm = [words.pre_roll.as_slice(), &words.pcm[..len]].concat();
            pcm.resize(pcm.len().max(3200), 0);
            let audio_ms = pcm.len() * 1000 / BYTES_PER_SECOND;
            if self.engine.request(pcm, now) {
                words.state = State::Waiting;
                let pre_roll_ms = words.pre_roll.len() * 1000 / BYTES_PER_SECOND;
                self.record(LogEvent::Transcribe {
                    audio_ms,
                    pre_roll_ms,
                });
            }
        }
        let words = &mut self.words;
        if words.fallback || !self.engine.enabled() {
            // READY can reveal enrollment during an Apple retry or its final pause.
            if self.engine.voiceprint() {
                if self.engine.enabled() {
                    return Err("声纹还没就绪，这段没送。");
                }
                self.reject_voice(now);
                if self.warned_stopped {
                    return Ok(None);
                }
                self.warned_stopped = true;
                return Ok(Some(Heard::Notice("本机识别停了，重开 Voice 再试。")));
            }
            if words.state == State::Collect {
                if words.missing_prefix || words.pcm.len() > 30 * BYTES_PER_SECOND {
                    return Err(REPEAT);
                }
                if quiet {
                    words.fallback = true;
                    words.state = State::Retry(now);
                }
            }
        }
        if let State::Retry(start) = words.state {
            if now.duration_since(start) >= Duration::from_secs(10) {
                return Err(REPEAT);
            }
            let result = self
                .mic
                .retry(&words.pcm)
                .map_err(|_| "没听清，请检查系统听写和语音识别权限后再说一遍。")?;
            if let Some(text) = result {
                if text.trim().is_empty() {
                    return Err(REPEAT);
                }
                self.mic.cancel_retry();
                self.accept(text);
            }
        }
        let words = &mut self.words;
        if words.state == State::Ready {
            if words.phrase.text.is_empty() {
                self.clear();
                return Ok(None);
            }
            words.phrase.changed = Some(last);
            let heard = words.phrase.heard(now, false);
            if let Some(Heard::Words(line)) = &heard {
                // A continuation can still replace a short or hesitant first result.
                let reply = self
                    .reopened
                    .is_some_and(|start| (start..start + REPLY_WINDOW).contains(&line.first));
                if self.engine.voiceprint() {
                    let reason = if only_fillers(&line.text) {
                        Some("filler")
                    } else if words.voiced < SHORT_SPEECH && !reply {
                        Some("short_outside_window")
                    } else {
                        None
                    };
                    if let Some(reason) = reason {
                        self.record(LogEvent::Dropped(reason));
                        self.reject_voice(now);
                        return Ok(None);
                    }
                }
                self.clear();
            }
            return Ok(heard);
        }
        Ok(pending)
    }
}

impl<M: Source> Input for Listening<M> {
    fn record(&self, event: LogEvent) {
        if let Some(path) = &self.log_path {
            let _ = event.write(path);
        }
    }

    fn echo_delay(&self) -> Duration {
        if self.engine.enabled() && self.engine.voiceprint() {
            Duration::from_millis(300)
        } else {
            super::AFTER_SPEECH
        }
    }

    fn tick(&mut self, now: Instant) -> Option<&'static str> {
        let event = self.engine.poll(now)?;
        match &event {
            Event::Done(text) => self.record(LogEvent::Done(text.chars().count())),
            Event::NoSpeech => self.record(LogEvent::Rejected("no_speech")),
            Event::SpeakerMismatch => self.record(LogEvent::Rejected("speaker_mismatch")),
            Event::InvalidVoiceprint => self.record(LogEvent::Failed("invalid_voiceprint")),
            Event::Failed(reason) => self.record(LogEvent::Failed(reason)),
            Event::Pcm(_) => {}
        }
        if event == Event::InvalidVoiceprint {
            self.warned_stopped = true;
            self.clear();
            static WARNED: AtomicBool = AtomicBool::new(false);
            return (!WARNED.swap(true, Ordering::Relaxed))
                .then_some("声纹文件读不了，请重新录声纹。");
        }
        if self.words.state == State::Waiting {
            // Drop the rejected recording before appending any freshly captured speech.
            match event {
                Event::NoSpeech => self.clear(),
                Event::SpeakerMismatch => self.reject_voice(now),
                Event::Failed(_) if self.engine.voiceprint() && self.engine.enabled() => {
                    self.clear();
                    return Some(REPEAT);
                }
                _ => self.result = Some(event),
            }
        }
        None
    }

    fn hearing(&self) -> bool {
        self.words.phrase.first.is_some() || self.mic.hearing()
    }

    fn after_speech(&mut self, now: Instant) {
        self.reopened = Some(now);
    }

    fn poll(&mut self, now: Instant) -> Option<Heard> {
        if !self.engine.enabled() && !self.engine.voiceprint() && self.words.phrase.first.is_none()
        {
            return self.mic.poll(now);
        }
        let heard = self.mic.capture().and_then(|(chunks, changed)| {
            for chunk in chunks {
                self.append(chunk, now);
            }
            if changed {
                self.words.pre_roll.clear();
                self.words.last = None;
            }
            self.advance(now)
        });
        match heard {
            Ok(heard) => heard,
            Err(message) => {
                self.clear();
                Some(Heard::Notice(message))
            }
        }
    }

    fn pause(&mut self, unexpected: bool) {
        self.mic.pause(unexpected);
        if unexpected {
            self.clear();
        } else {
            let words = &mut self.words;
            words.pre_roll.clear();
            words.last = None;
            if words.state == State::Ready {
                words.phrase.pause(false);
                words.pcm.clear();
                words.missing_prefix = true;
            }
        }
    }

    fn close(&mut self) {
        self.clear();
        self.reopened = None;
        self.flash_until = None;
        self.mic.close();
    }
}

#[cfg(test)]
mod tests;
