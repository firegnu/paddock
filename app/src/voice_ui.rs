//! Application-wide voice switch and the macOS speaker. The sidebar supplies the Inbox events.
mod speech_end;
use speech_end::SpeechEnd;

use crate::{
    config::{self, Config},
    menu,
    voice::{
        Playback, Reader, Speaker,
        listen::{Audio, Dictation},
    },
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
    audio: Audio<Mac, Dictation>,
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
            audio: Audio::new(Mac(None), Dictation::default()),
            playback,
        })
    }

    pub fn poll(&mut self) {
        self.audio.poll(&mut self.reader, &self.command);
    }

    fn stop(&mut self) {
        self.reader.stop(&mut self.audio);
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
            menu::set_voice(false, cx);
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
    cx.set_global(Voice(None));
    apply(config, cx);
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

/// At startup and after Settings has successfully saved. Other edits leave playback alone.
pub(crate) fn apply(config: &Config, cx: &mut App) {
    if config.read_replies_aloud == enabled(cx) {
        return;
    }
    if config.read_replies_aloud {
        cx.set_global(Voice(Reading::start(&config.voice_summary_command)));
    } else if let Some(mut reading) = cx.global_mut::<Voice>().0.take() {
        reading.stop();
        reading.playback.stop();
    }
    menu::set_voice(enabled(cx), cx);
}

/// Created on the first utterance. GPUI owns and calls it only on the main thread.
struct Mac(Option<(Retained<AVSpeechSynthesizer>, Retained<SpeechEnd>)>);

impl Speaker for Mac {
    fn speak(&mut self, text: &str) {
        // SAFETY: a fresh utterance for each request; the synthesizer lives through playback.
        unsafe {
            let (synth, end) = self.0.get_or_insert_with(|| {
                let synth = AVSpeechSynthesizer::new();
                let end = SpeechEnd::observe(&synth);
                (synth, end)
            });
            let utterance = AVSpeechUtterance::speechUtteranceWithString(&NSString::from_str(text));
            let voice = AVSpeechSynthesisVoice::voiceWithLanguage(Some(ns_string!("zh-CN")));
            utterance.setVoice(voice.as_deref());
            end.watch(&utterance);
            synth.speakUtterance(&utterance);
        }
    }

    fn speaking(&self) -> bool {
        // SAFETY: the retained synthesizer is queried on the main thread.
        self.0
            .as_ref()
            .is_some_and(|(synth, _)| unsafe { synth.isSpeaking() })
    }

    fn finished(&self) -> bool {
        self.0.as_ref().is_some_and(|(_, end)| end.done())
    }

    fn stop(&mut self) {
        if let Some((synth, _)) = &self.0 {
            // SAFETY: same thread as playback, with a valid speech boundary.
            unsafe { synth.stopSpeakingAtBoundary(AVSpeechBoundary::Immediate) };
        }
    }
}
