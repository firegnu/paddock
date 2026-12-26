//! Keep one utterance across generation requests and player callbacks.
use super::{
    Speaker,
    engine::{Engine, Event},
    listen::log::LogEvent,
};
use std::time::Instant;

pub(crate) trait Player {
    fn push(&mut self, pcm: &[u8]) -> bool;
    fn audible(&self) -> bool;
    fn drained(&self) -> bool;
    /// How loud what is heard now is, from 0 to 1.
    fn level(&self) -> Option<f32> {
        None
    }
    fn failed(&self) -> bool {
        false
    }
    fn stop(&mut self);
}

struct Line {
    text: String,
    sent: usize,
    done: bool,
    start: Instant,
}

impl Line {
    fn next(&mut self) -> Option<Vec<u8>> {
        let rest = self.text[self.sent..].trim_start();
        if rest.is_empty() {
            return None;
        }
        // Prefer short sentences even when the whole reply fits in a single frame.
        let end = if rest.len() <= 480 {
            rest.len()
        } else {
            let limit = rest.floor_char_boundary(480);
            rest[..limit]
                .rmatch_indices(['。', '？', '！', '.', '?', '!', '\n'])
                .next()
                .map_or(limit, |(i, mark)| i + mark.len())
        };
        self.sent = self.text.len() - rest.len() + end;
        Some(rest.as_bytes()[..end].to_vec())
    }
}

pub(crate) struct Output<S, P> {
    apple: S,
    player: P,
    engine: Engine,
    line: Option<Line>,
    finished: bool,
    handoff: Option<Instant>,
}

impl<S, P> Output<S, P> {
    pub fn new(apple: S, player: P, engine: Engine) -> Self {
        Self {
            apple,
            player,
            engine,
            line: None,
            finished: false,
            handoff: None,
        }
    }

    pub fn status(&self) -> super::engine::Status {
        self.engine.status()
    }
}

impl<S: Speaker, P: Player> Output<S, P> {
    fn fail(&mut self, now: Instant, reason: &'static str) -> bool {
        let line = self.line.take().unwrap();
        let audible = self.player.audible();
        let then = if audible { "skip" } else { "apple" };
        self.engine.record(LogEvent::SpeakFailed { reason, then });
        self.engine.cancel(now);
        self.player.stop();
        if audible {
            self.finished = true;
        } else {
            // Audio may already be Playing. Keep the mic paused across Apple's late start.
            self.apple.speak(&line.text);
            self.handoff = Some(line.start);
        }
        audible
    }
}

impl<S: Speaker, P: Player> Speaker for Output<S, P> {
    fn speak(&mut self, text: &str) {
        self.finished = false;
        let start = Instant::now();
        let local = self.engine.enabled() && !self.engine.starting();
        if self.engine.ready() {
            let mut line = Line {
                text: text.to_owned(),
                sent: 0,
                done: false,
                start,
            };
            if let Some(data) = line.next()
                && self.engine.request(data, start)
            {
                self.line = Some(line);
                return;
            }
        }
        if !text.trim().is_empty() {
            self.engine
                .record(LogEvent::SpeakApple(if !self.engine.enabled() {
                    "down"
                } else if self.engine.starting() {
                    "starting"
                } else {
                    // The previous reply is still being cancelled.
                    "busy"
                }));
        }
        self.apple.speak(text);
        self.handoff = local.then_some(start);
    }

    fn tick(&mut self, now: Instant) -> bool {
        if let Some(start) = self.handoff {
            if self.apple.speaking() || self.apple.finished() {
                self.handoff = None;
            } else if now.duration_since(start) >= super::listen::START_TIMEOUT {
                self.stop();
                self.finished = true;
                return true;
            }
        }
        while let Some(event) = self.engine.poll(now) {
            let Some(line) = &mut self.line else { continue };
            let reason = match event {
                Event::Pcm(data) if self.player.push(&data) => continue,
                Event::Pcm(_) => "player",
                Event::Done(_) => {
                    if let Some(data) = line.next() {
                        if self.engine.request(data, now) {
                            continue;
                        }
                        "down"
                    } else {
                        line.done = true;
                        continue;
                    }
                }
                Event::Failed(reason) => reason,
                _ => "protocol",
            };
            return self.fail(now, reason);
        }
        if self.line.is_some() && self.player.failed() {
            return self.fail(now, "player");
        }
        if self.line.as_ref().is_some_and(|line| line.done) && self.player.drained() {
            self.line = None;
            self.player.stop();
            self.finished = true;
        }
        false
    }

    fn speaking(&self) -> bool {
        self.line.is_some() || self.handoff.is_some() || self.apple.speaking()
    }

    fn audible(&self) -> bool {
        if self.line.is_some() {
            self.player.audible()
        } else {
            self.apple.audible()
        }
    }

    fn level(&self) -> Option<f32> {
        self.line.as_ref().and_then(|_| self.player.level())
    }

    fn finished(&self) -> bool {
        self.finished || self.line.is_none() && self.apple.finished()
    }

    fn stop(&mut self) {
        self.engine.cancel(Instant::now());
        self.player.stop();
        self.line = None;
        self.handoff = None;
        self.apple.stop();
    }
}

#[cfg(test)]
mod tests;
