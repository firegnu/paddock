//! P5-205b: one input for the process that owns voice playback.
mod mac;
pub(crate) use mac::Dictation;

use super::{Reader, Speaker};
use std::{
    os::unix::fs::MetadataExt,
    path::Path,
    time::{Duration, Instant, SystemTime},
};

/// A window that started with Voice off has no playback handle to signal another
/// process when it saves "off". Check the saved switch too, including before first use.
#[derive(Default)]
struct SavedSwitch {
    checked: Option<(u64, SystemTime)>,
    enabled: bool,
}

impl SavedSwitch {
    fn enabled(&mut self, path: &Path) -> bool {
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

pub(crate) trait Input {
    fn poll(&mut self) -> Option<String>;
    fn pause(&mut self);
}

pub(crate) struct Audio<S, I: Input> {
    pub speaker: S,
    pub input: I,
}

impl<S: Speaker, I: Input> Audio<S, I> {
    pub fn poll(&mut self, reader: &mut Reader, command: &str) {
        if !self.speaking()
            && let Some(line) = self.input.poll()
        {
            // Echo at once; never put dictation in the reply/summary queue.
            self.speak(&line);
            return;
        }
        reader.poll(self, command);
    }
}

// The voice switch drops the whole reader, including any unfinished transcription.
impl<S, I: Input> Drop for Audio<S, I> {
    fn drop(&mut self) {
        self.input.pause();
    }
}

impl<S: Speaker, I: Input> Speaker for Audio<S, I> {
    fn speak(&mut self, text: &str) {
        self.input.pause();
        self.speaker.speak(text);
    }

    fn speaking(&self) -> bool {
        self.speaker.speaking()
    }

    fn stop(&mut self) {
        self.speaker.stop();
    }
}

#[derive(Default)]
struct Phrase {
    text: String,
    changed: Option<Instant>,
}

impl Phrase {
    fn update(&mut self, text: String, now: Instant) {
        // Each interim result replaces the whole transcript, sometimes with identical text.
        if !text.trim().is_empty() && self.text != text {
            self.text = text;
            self.changed = Some(now);
        }
    }

    fn take(&mut self, now: Instant, finished: bool) -> Option<String> {
        let changed = self.changed?;
        if !finished && now.duration_since(changed) < Duration::from_secs(1) {
            return None;
        }
        self.changed = None;
        Some(std::mem::take(&mut self.text))
    }
}

#[cfg(test)]
mod tests {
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
    fn only_the_latest_revision_after_a_pause_or_a_final_result_is_read_once() {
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
        assert_eq!(phrase.take(later(2000), true).as_deref(), Some(" 好的 "));
        phrase.update(" ".into(), later(2100));
        assert_eq!(phrase.take(later(3300), false), None);
    }

    struct Mic {
        listening: Rc<Cell<bool>>,
        next: Option<String>,
    }

    impl Input for Mic {
        fn poll(&mut self) -> Option<String> {
            self.listening.set(true);
            self.next.take()
        }

        fn pause(&mut self) {
            self.listening.set(false);
        }
    }

    struct Output {
        listening: Rc<Cell<bool>>,
        speaking: Option<String>,
    }

    impl Speaker for Output {
        fn speak(&mut self, text: &str) {
            assert!(!self.listening.get());
            self.speaking = Some(text.to_owned());
        }

        fn speaking(&self) -> bool {
            self.speaking.is_some()
        }

        fn stop(&mut self) {
            self.speaking = None;
        }
    }

    #[test]
    fn pauses_before_echoes_and_controller_speech_then_listens_again() {
        let listening = Rc::new(Cell::new(false));
        let mut audio = Audio {
            input: Mic {
                listening: listening.clone(),
                next: None,
            },
            speaker: Output {
                listening: listening.clone(),
                speaking: None,
            },
        };
        let mut reader = Reader::default();
        audio.poll(&mut reader, "");
        assert!(listening.get());
        for line in ["第一句。", "第二句。", "主控在等你批准"] {
            if line.starts_with("主控") {
                reader.queue.push_back(Line::Ready(line.into()));
            } else {
                audio.input.next = Some(line.into());
            }
            audio.poll(&mut reader, "");
            assert_eq!(audio.speaker.speaking.as_deref(), Some(line));
            audio.poll(&mut reader, "");
            assert!(!listening.get());
            audio.stop();
            audio.poll(&mut reader, "");
            assert!(listening.get());
        }
        drop(audio);
        assert!(!listening.get());
    }
}
