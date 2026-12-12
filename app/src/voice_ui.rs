//! Application-wide voice switch and the macOS speaker. The sidebar supplies the Inbox events.
use crate::{
    config::{self, Config},
    menu,
    voice::{Playback, Reader, Speaker},
};
use gpui::{App, Global};
use objc2::rc::Retained;
use objc2_avf_audio::{
    AVSpeechBoundary, AVSpeechSynthesisVoice, AVSpeechSynthesizer, AVSpeechUtterance,
};
use objc2_foundation::{NSString, ns_string};

struct Voice(Option<Reading>);

impl Global for Voice {}

pub(crate) struct Reading {
    pub reader: Reader,
    command: String,
    speaker: Mac,
    playback: Playback,
}

impl Reading {
    fn start(command: &str) -> Option<Self> {
        let path = config::default_path().with_file_name("voice.lock");
        let mut playback = Playback::open(&path)
            .inspect_err(|error| eprintln!("Could not lock voice playback: {error}"))
            .ok()?;
        playback.acquire();
        Some(Self {
            reader: Reader::new(crate::sidebar::now()),
            command: command.to_owned(),
            speaker: Mac(None),
            playback,
        })
    }

    pub fn poll(&mut self) {
        self.reader.poll(&mut self.speaker, &self.command);
    }

    fn stop(&mut self) {
        self.reader.stop(&mut self.speaker);
    }
}

pub(crate) fn enabled(cx: &App) -> bool {
    cx.try_global::<Voice>()
        .is_some_and(|voice| voice.0.is_some())
}

pub(crate) fn reading(cx: &mut App) -> Option<&mut Reading> {
    if !enabled(cx) {
        return None;
    }
    let reading = cx.global_mut::<Voice>().0.as_mut()?;
    if reading.playback.stopped() {
        reading.stop();
        if Config::load(&config::default_path()).is_ok_and(|config| !config.read_replies_aloud) {
            cx.set_global(Voice(None));
            cx.refresh_windows();
            return None;
        }
    }
    if !reading.playback.held() {
        if !reading.playback.acquire() {
            return None;
        }
        // Another main window closed. Start with fresh arrivals only.
        reading.reader = Reader::new(crate::sidebar::now());
    }
    cx.global_mut::<Voice>().0.as_mut()
}

pub fn install(config: &Config, cx: &mut App) {
    let command = config.voice_summary_command.clone();
    cx.set_global(Voice(if config.read_replies_aloud {
        Reading::start(&command)
    } else {
        None
    }));
    cx.on_action(move |_: &menu::ReadRepliesAloud, cx| {
        let voice = cx.global_mut::<Voice>();
        if let Err(error) = save(voice.0.is_none()) {
            eprintln!("Could not save Read Replies Aloud: {error:#}");
        }
        if let Some(mut reading) = voice.0.take() {
            reading.stop();
            reading.playback.stop();
        } else {
            voice.0 = Reading::start(&command);
        }
        cx.refresh_windows();
    });
    cx.on_action(|_: &menu::StopSpeaking, cx| {
        if let Some(reading) = &mut cx.global_mut::<Voice>().0 {
            if reading.playback.held() {
                reading.stop();
            } else {
                reading.playback.stop();
            }
        }
    });
}

fn save(enabled: bool) -> anyhow::Result<()> {
    let path = config::default_path();
    let text = crate::settings_view::read(&path)?.unwrap_or_default();
    let mut document = text.parse::<toml_edit::DocumentMut>()?;
    crate::settings::apply(&mut document, "read_replies_aloud", Some(enabled.into()))?;
    let text = document.to_string();
    Config::parse(&text)?;
    crate::settings_view::write(&path, &text)?;
    Ok(())
}

/// Created on the first utterance. GPUI owns and calls it only on the main thread.
struct Mac(Option<Retained<AVSpeechSynthesizer>>);

impl Speaker for Mac {
    fn speak(&mut self, text: &str) {
        // SAFETY: a fresh utterance for each request; the synthesizer lives through playback.
        unsafe {
            let synth = self.0.get_or_insert_with(|| AVSpeechSynthesizer::new());
            let utterance = AVSpeechUtterance::speechUtteranceWithString(&NSString::from_str(text));
            let voice = AVSpeechSynthesisVoice::voiceWithLanguage(Some(ns_string!("zh-CN")));
            utterance.setVoice(voice.as_deref());
            synth.speakUtterance(&utterance);
        }
    }

    fn speaking(&self) -> bool {
        // SAFETY: the retained synthesizer is queried on the main thread.
        self.0
            .as_ref()
            .is_some_and(|synth| unsafe { synth.isSpeaking() })
    }

    fn stop(&mut self) {
        if let Some(synth) = &self.0 {
            // SAFETY: same thread as playback, with a valid speech boundary.
            unsafe { synth.stopSpeakingAtBoundary(AVSpeechBoundary::Immediate) };
        }
    }
}
