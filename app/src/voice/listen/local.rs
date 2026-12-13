//! Energy-gated whole-phrase recognition. Only the tap supplies audio and its timestamp.
use super::{Heard, Input, MAX_READING_DELAY, Phrase};
use crate::voice::engine::{Engine, Event};
use std::time::{Duration, Instant};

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
const SILENCE: Duration = Duration::from_millis(600);
pub(in crate::voice::listen) const REPEAT: &str = "没听清，请再说一遍。";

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
    pcm: Vec<u8>,
    state: State,
    apple: bool,
    last: Option<Instant>,
    // A cut commits the submitted prefix. Keep recording the suffix while it runs.
    cut: usize,
    continued: bool,
    missing_prefix: bool,
}

pub(crate) struct Listening<M> {
    pub mic: M,
    engine: Engine,
    words: Utterance,
    result: Option<Event>,
}

impl<M> Listening<M> {
    pub fn new(mic: M, engine: Engine) -> Self {
        Self {
            mic,
            engine,
            words: Utterance::default(),
            result: None,
        }
    }
}

impl<M: Source> Listening<M> {
    fn clear(&mut self) {
        self.engine.cancel(Instant::now());
        self.mic.cancel_retry();
        self.words = Utterance::default();
        self.result = None;
    }

    fn append(&mut self, chunk: Chunk, now: Instant) {
        let words = &mut self.words;
        if chunk.voiced {
            if words.phrase.first.is_none() {
                words.phrase.first = Some(chunk.start);
                // During warm-up Apple handles actual speech. Don't request Speech access
                // merely because the model is still loading on an otherwise silent mic.
                words.apple = self.engine.starting();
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
        }
    }

    fn accept(&mut self, text: String) {
        let words = &mut self.words;
        if !text.trim().is_empty() {
            words.phrase.text.push_str(&text);
        }
        if words.cut != 0 {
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
                    self.words.apple = true;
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
        if words.state == State::Collect && (quiet || long) {
            if !words.apple && self.engine.ready() {
                let len = words.pcm.len().min(30 * BYTES_PER_SECOND);
                if long {
                    words.cut = len;
                    words.continued = words.pcm.len() > len;
                }
                let mut pcm = words.pcm[..len].to_vec();
                pcm.resize(pcm.len().max(3200), 0);
                if self.engine.request(pcm, now) {
                    words.state = State::Waiting;
                }
            }
            if words.apple || !self.engine.enabled() {
                if words.missing_prefix || words.pcm.len() > 30 * BYTES_PER_SECOND {
                    return Err(REPEAT);
                }
                if quiet {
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
            if matches!(heard, Some(Heard::Words(_))) {
                self.clear();
            }
            return Ok(heard);
        }
        Ok((now.duration_since(first) < MAX_READING_DELAY).then_some(Heard::Pending))
    }
}

impl<M: Source> Input for Listening<M> {
    fn tick(&mut self, now: Instant) {
        if let Some(event) = self.engine.poll(now)
            && self.words.state == State::Waiting
        {
            self.result = Some(event);
        }
    }

    fn poll(&mut self, now: Instant) -> Option<Heard> {
        if !self.engine.enabled() && self.words.phrase.first.is_none() {
            return self.mic.poll(now);
        }
        let heard = self.mic.capture().and_then(|(chunks, changed)| {
            for chunk in chunks {
                self.append(chunk, now);
            }
            if changed {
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
        self.mic.close();
    }
}

#[cfg(test)]
mod tests;
