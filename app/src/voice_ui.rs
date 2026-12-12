//! Application-wide voice switch and the macOS speaker. The sidebar supplies the Inbox events.
mod speech_end;
use speech_end::SpeechEnd;

use crate::{
    agents::Panel,
    config::{self, Config},
    corral::{Agent, Role},
    menu,
    voice::{
        Playback, Reader, Speaker,
        hub::Hub,
        listen::{Audio, Dictation, SavedSwitch},
    },
};
use gpui::{App, Global};
use objc2::rc::Retained;
use objc2_avf_audio::{
    AVSpeechBoundary, AVSpeechSynthesisVoice, AVSpeechSynthesizer, AVSpeechUtterance,
};
use objc2_foundation::{NSString, ns_string};
use std::{collections::HashMap, fs, path::PathBuf};

struct Voice(Option<Reading>);

impl Global for Voice {}

pub(crate) struct Reading {
    pub reader: Reader,
    command: String,
    audio: Audio<Mac, Dictation>,
    switch: SavedSwitch,
    hub: Option<Hub>,
    repositories: HashMap<Option<String>, Vec<String>>,
    level: u8,
    mute_path: PathBuf,
    playback: Playback,
}

impl Reading {
    fn start(command: &str) -> Option<Self> {
        let path = config::default_path().with_file_name("voice.lock");
        let mut playback = Playback::open(&path)
            .inspect_err(|error| eprintln!("Could not lock voice playback: {error}"))
            .ok()?;
        playback.acquire();
        let mute_path = path.with_file_name("voice.muted");
        let mut audio = Audio::new(Mac(None), Dictation::default());
        audio.mute(mute_path.try_exists().unwrap_or(true));
        menu::set_muted(audio.muted());
        Some(Self {
            reader: Reader::new(crate::sidebar::now()),
            command: command.to_owned(),
            audio,
            switch: SavedSwitch::default(),
            hub: None,
            repositories: HashMap::new(),
            level: 0,
            mute_path,
            playback,
        })
    }

    pub fn listed(&mut self, machine: Option<&str>, panel: &Panel, agents: &[Agent], now: f64) {
        self.reader.listed(machine, panel, agents, now);
        self.hints(machine, panel, agents);
    }

    fn hints(&mut self, machine: Option<&str>, panel: &Panel, agents: &[Agent]) {
        let names = agents
            .iter()
            .filter(|a| a.role() == Some(Role::Controller))
            .map(|a| panel.group(a))
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .collect();
        self.repositories.insert(machine.map(str::to_owned), names);
        let mut hints: Vec<_> = self.repositories.values().flatten().cloned().collect();
        hints.sort();
        hints.dedup();
        self.audio.input.repositories = hints;
    }

    /// Driven by this Mac's sidebar, even while a remote machine is on screen.
    /// Returns true when the ear needs redrawing.
    pub fn poll(&mut self, corral: &str, panel: &Panel) -> bool {
        if self.hub.is_none() {
            self.hints(None, panel, &panel.agents);
        }
        let hub = self.hub.get_or_insert_with(|| {
            Hub::open(
                corral,
                config::default_path().with_file_name("voice"),
                &self.reader,
            )
        });
        for message in hub.notices.try_iter() {
            self.reader.say(message);
        }
        if let Some(text) = self.audio.poll(&mut self.reader, &self.command) {
            hub.send(text);
        }
        let level = self.audio.input.level();
        update_level(
            &mut self.level,
            level,
            level > 0 && crate::reduce_motion::on(),
        )
    }

    fn stop(&mut self) {
        self.reader.stop(&mut self.audio);
    }
}

fn update_level(previous: &mut u8, level: u8, reduced: bool) -> bool {
    let level = if reduced && level > 0 { 10 } else { level };
    std::mem::replace(previous, level) != level
}

#[test]
fn notify_sidebar_only_when_the_ear_changes() {
    let mut level = 0;
    assert!(!update_level(&mut level, 0, false));
    assert!(update_level(&mut level, 3, false));
    assert!(!update_level(&mut level, 3, false));
    assert!(update_level(&mut level, 4, true));
    assert!(!update_level(&mut level, 8, true));
    assert!(update_level(&mut level, 0, true));
}

pub(crate) fn muted(cx: &App) -> Option<bool> {
    Some(cx.try_global::<Voice>()?.0.as_ref()?.audio.muted())
}

pub(crate) fn level(cx: &App) -> u8 {
    cx.try_global::<Voice>()
        .and_then(|v| v.0.as_ref())
        .map_or(0, |v| v.level)
}

fn set_muted(muted: bool, cx: &mut App) {
    if let Some(reading) = &mut cx.global_mut::<Voice>().0 {
        reading.audio.mute(muted);
        reading.level = 0;
        menu::set_muted(muted);
        cx.refresh_windows();
    }
}

/// A second window can mute the owner. A mute survives handoff until explicit unmute.
pub(crate) fn toggle_mute(cx: &mut App) {
    let Some(voice) = cx.try_global::<Voice>().and_then(|v| v.0.as_ref()) else {
        return;
    };
    let path = &voice.mute_path;
    let muted = !voice.audio.muted();
    if let Err(error) = save_mute(path, muted) {
        eprintln!("Could not change microphone mute: {error}");
        return;
    }
    set_muted(muted, cx);
}

fn save_mute(path: &std::path::Path, muted: bool) -> std::io::Result<()> {
    use std::io::ErrorKind;
    let (result, already_set) = if muted {
        (
            fs::File::create_new(path).map(|_| ()),
            ErrorKind::AlreadyExists,
        )
    } else {
        (fs::remove_file(path), ErrorKind::NotFound)
    };
    match result {
        Err(error) if error.kind() == already_set => Ok(()),
        other => other,
    }
}

#[test]
fn another_window_can_have_already_applied_the_same_mute() {
    let path = std::env::temp_dir().join(format!("paddock-mute-{}", std::process::id()));
    save_mute(&path, true).unwrap();
    let again = save_mute(&path, true);
    assert!(path.exists());
    save_mute(&path, false).unwrap();
    again.unwrap();
    save_mute(&path, false).unwrap();
    assert!(!path.exists());
}

fn enabled(cx: &App) -> bool {
    cx.try_global::<Voice>()
        .is_some_and(|voice| voice.0.is_some())
}

pub(crate) fn reading(cx: &mut App) -> Option<&mut Reading> {
    if !enabled(cx)
        || cx
            .try_global::<crate::diagnostics::Startup>()
            .is_some_and(|s| s.login_path == Some(crate::launch::LoginPath::Loading))
    {
        return None;
    }
    let reading = cx.global_mut::<Voice>().0.as_mut()?;
    let off = !reading.switch.enabled(&config::default_path());
    if off || reading.playback.stopped() {
        reading.stop();
        if off {
            cx.set_global(Voice(None));
            menu::set_voice(false, cx);
            cx.refresh_windows();
            return None;
        }
    }
    let muted = reading.mute_path.try_exists().unwrap_or(true);
    if muted != reading.audio.muted() {
        set_muted(muted, cx);
    }
    let reading = cx.global_mut::<Voice>().0.as_mut()?;
    if !reading.playback.held() {
        if !reading.playback.acquire() {
            return None;
        }
        // Another main window closed. Start with fresh arrivals only.
        reading.reader = Reader::new(crate::sidebar::now());
    }
    Some(reading)
}

pub fn install(config: &Config, cx: &mut App) {
    cx.set_global(Voice(None));
    apply(config, cx);
    cx.on_action(|_: &menu::MuteMicrophone, cx| toggle_mute(cx));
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
