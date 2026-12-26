//! Application-wide voice switch and the macOS speaker. The sidebar supplies the Inbox events.
mod loudness;
mod player;
mod speech_end;
use speech_end::SpeechEnd;

use crate::{
    agents::Panel,
    config::{self, Config},
    corral::{Agent, Role},
    menu,
    voice::{
        Playback, Reader, Speaker,
        engine::{self, Engine, Mode, Status},
        hub::Hub,
        listen::{Audio, Listening, Microphone, SavedSwitch},
        output::Output,
    },
    voice_wave::{Signals, loud},
};
use gpui::{App, Global};
use objc2::rc::Retained;
use objc2_avf_audio::{
    AVSpeechBoundary, AVSpeechSynthesisVoice, AVSpeechSynthesizer, AVSpeechUtterance,
};
use objc2_foundation::{NSString, ns_string};
use std::{collections::HashMap, fs, path::PathBuf, time::Instant};

struct Voice(Option<Reading>);

impl Global for Voice {}

pub(crate) struct Reading {
    pub reader: Reader,
    command: String,
    program: String,
    audio: Audio<Output<Mac, player::Playback>, Listening<Microphone>>,
    switch: SavedSwitch,
    hub: Option<Hub>,
    repositories: HashMap<Option<String>, Vec<String>>,
    ear: Ear,
    thinking: bool,
    mute_path: PathBuf,
    playback: Playback,
}

fn new_audio(program: &str) -> Audio<Output<Mac, player::Playback>, Listening<Microphone>> {
    let log = (!program.is_empty() && !cfg!(test))
        .then(std::env::home_dir)
        .flatten()
        .map(|home| home.join("Library/Logs/paddock/voice.log"));
    let mut audio = Audio::new(
        Output::new(
            Mac(None),
            player::Playback::default(),
            Engine::open_logged(program, Mode::Tts, log.clone()),
        ),
        Listening::new(
            Microphone::default(),
            Engine::open_logged(program, Mode::Asr, log.clone()),
        ),
    );
    audio.input.log_path = log;
    audio
}

impl Reading {
    fn start(config: &Config, path: PathBuf) -> Option<Self> {
        let playback = Playback::open(&path)
            .inspect_err(|error| eprintln!("Could not lock voice playback: {error}"))
            .ok()?;
        let mute_path = path.with_file_name("voice.muted");
        let mut audio = new_audio("");
        audio.mute(mute_path.try_exists().unwrap_or(true));
        menu::set_muted(audio.muted());
        let mut reading = Self {
            reader: Reader::default(),
            command: config.voice_summary_command.clone(),
            program: config.voice_engine.trim().to_owned(),
            audio,
            switch: SavedSwitch::default(),
            hub: None,
            repositories: HashMap::new(),
            ear: Ear::default(),
            thinking: false,
            mute_path,
            playback,
        };
        reading.acquire();
        Some(reading)
    }

    fn acquire(&mut self) -> bool {
        if !self.program.is_empty() {
            // A replaced lock file no longer excludes the other windows.
            let path = self.mute_path.with_file_name("voice.lock");
            if !self.playback.current(&path) {
                self.stop();
                self.hub = None;
                let muted = self.audio.muted();
                self.audio = new_audio("");
                self.audio.mute(muted);
                self.ear = Ear::default();
                let Ok(playback) = Playback::open(&path) else {
                    return false;
                };
                self.playback = playback;
            }
        }
        if self.playback.held() {
            return true;
        }
        if !self.playback.acquire() {
            return false;
        }
        if !self.program.is_empty() {
            let muted = self.audio.muted();
            self.audio = new_audio(&self.program);
            self.audio
                .input
                .remember_voiceprint(self.mute_path.with_file_name("voice.voiceprint"));
            self.audio.mute(muted);
        }
        // Another main window closed. Start with fresh arrivals only.
        self.reader = Reader::new(crate::sidebar::now());
        true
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
        self.audio.input.mic.apple.repositories = hints;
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
        if let Some(line) = self.audio.poll(&mut self.reader, &self.command) {
            hub.send(line);
        }
        let sounded = self.audio.sounded();
        self.thinking = self.reader.thinking(panel, sounded, crate::sidebar::now());
        let level = self.audio.input.mic.level();
        let voice = (!self.program.is_empty() && self.playback.held())
            .then(|| (self.audio.input.status(), self.audio.speaker.status()));
        self.ear.update(
            level,
            level > 0 && crate::reduce_motion::on(),
            self.audio.input.flashing(Instant::now()),
            voice,
        )
    }

    fn stop(&mut self) {
        self.reader.stop(&mut self.audio);
    }

    fn signals(&self) -> Signals {
        let speaking = self.audio.speaker.audible();
        let level = if speaking {
            self.audio.speaker.level()
        } else {
            Some(loud(f32::from(self.audio.input.mic.level()) / 10.0))
        };
        Signals {
            speaking,
            hearing: self.audio.hearing(),
            thinking: self.thinking,
            muted: self.audio.muted(),
            starting: self.ear.starting(),
            level,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct Ear {
    pub level: u8,
    pub flashing: bool,
    /// Recognition and speech, while this window runs the local voice (P5-208).
    pub voice: Option<(Status, Status)>,
}

impl Ear {
    pub fn starting(&self) -> bool {
        self.voice
            .is_some_and(|(asr, tts)| asr == Status::Starting || tts == Status::Starting)
    }

    /// The ear's second hover line: which voice is in use.
    pub fn voice_line(&self) -> Option<String> {
        let (asr, tts) = self.voice?;
        if self.starting() {
            return Some("Voice starting…".into());
        }
        let mut line = match tts {
            Status::Ready => "Voice: clone",
            Status::Serena => "Voice: Serena (clone didn't start)",
            Status::Off | Status::Stopped | Status::Starting => {
                "Voice: Apple (local voice unavailable)"
            }
        }
        .to_owned();
        if asr == Status::Off {
            line.push_str("\nListening: Apple (local recognition unavailable)");
        }
        Some(line)
    }

    fn update(
        &mut self,
        level: u8,
        reduced: bool,
        flashing: bool,
        voice: Option<(Status, Status)>,
    ) -> bool {
        let level = if flashing {
            0
        } else if reduced && level > 0 {
            10
        } else {
            level
        };
        let next = Self {
            level,
            flashing,
            voice,
        };
        std::mem::replace(self, next) != next
    }
}

#[test]
fn notify_sidebar_only_when_the_ear_changes() {
    let mut ear = Ear::default();
    assert!(!ear.update(0, false, false, None));
    assert!(ear.update(3, false, false, None));
    assert!(!ear.update(3, false, false, None));
    assert!(ear.update(4, true, false, None));
    assert!(!ear.update(8, true, false, None));
    assert!(ear.update(0, true, false, None));
    for reduced in [true, false] {
        assert!(ear.update(0, reduced, true, None));
        assert!(!ear.update(7, reduced, true, None));
        assert!(ear.flashing);
        assert_eq!(ear.level, 0);
        assert!(ear.update(0, reduced, false, None));
        assert!(!ear.flashing);
    }
}

#[test]
fn the_ear_says_when_the_local_voice_is_starting_and_which_voice_speaks() {
    use Status::*;
    let mut ear = Ear::default();
    assert_eq!(ear.voice_line(), None);
    assert!(!ear.starting());
    assert!(ear.update(0, false, false, Some((Starting, Ready))));
    assert!(ear.starting());
    assert_eq!(ear.voice_line().as_deref(), Some("Voice starting…"));
    assert!(ear.update(0, false, false, Some((Ready, Starting))));
    assert!(ear.starting());
    assert!(!ear.update(0, false, false, Some((Ready, Starting))));
    for (voice, line) in [
        ((Ready, Ready), "Voice: clone"),
        ((Ready, Serena), "Voice: Serena (clone didn't start)"),
        ((Ready, Off), "Voice: Apple (local voice unavailable)"),
        (
            (Off, Ready),
            "Voice: clone\nListening: Apple (local recognition unavailable)",
        ),
    ] {
        assert!(ear.update(0, false, false, Some(voice)));
        assert!(!ear.starting());
        assert_eq!(ear.voice_line().as_deref(), Some(line));
    }
    assert!(ear.update(0, false, false, None));
    assert_eq!(ear.voice_line(), None);
}

pub(crate) fn muted(cx: &App) -> Option<bool> {
    Some(cx.try_global::<Voice>()?.0.as_ref()?.audio.muted())
}

pub(crate) fn ear(cx: &App) -> Ear {
    cx.try_global::<Voice>()
        .and_then(|v| v.0.as_ref())
        .map_or_else(Ear::default, |v| v.ear)
}

/// What the voice does this moment, for the Overview (P5-206); `None` with Voice off, or while
/// another window's process has it.
pub(crate) fn signals(cx: &App) -> Option<Signals> {
    let reading = cx.try_global::<Voice>()?.0.as_ref()?;
    reading.playback.held().then(|| reading.signals())
}

fn set_muted(muted: bool, cx: &mut App) {
    if let Some(reading) = &mut cx.global_mut::<Voice>().0 {
        reading.audio.mute(muted);
        reading.ear = Ear::default();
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
    reading.acquire().then_some(reading)
}

pub fn install(config: &Config, cx: &mut App) {
    cx.set_global(Voice(None));
    cx.on_app_quit(|cx| {
        if let Some(mut reading) = cx.global_mut::<Voice>().0.take() {
            reading.stop();
        }
        engine::wait_for_exit();
        async {}
    })
    .detach();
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
        cx.set_global(Voice(Reading::start(
            config,
            config::default_path().with_file_name("voice.lock"),
        )));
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

#[test]
fn voiceprint_marker_tracks_only_valid_asr_ready_from_the_lock_holder() {
    use crate::voice::listen::Input;
    use std::time::Duration;

    let fake = engine::tests::fake_program("marker");
    let dir = fake.with_extension("config");
    fs::create_dir(&dir).unwrap();
    let lock = dir.join("voice.lock");
    let marker = dir.join("voice.voiceprint");
    for (name, ready, enrolled) in [
        ("enrolled-asr", true, true),
        ("zero-flag-asr", false, true),
        ("v2-asr", true, false),
    ] {
        let program = dir.join(name);
        std::os::unix::fs::symlink(&fake, &program).unwrap();
        let mut config = Config {
            voice_engine: program.to_str().unwrap().to_owned(),
            read_replies_aloud: true,
            ..Config::default()
        };
        let mut holder = Reading::start(&config, lock.clone()).unwrap();
        // A hang guard only: under the full parallel suite both fake children
        // queue behind the shared launch lock and can take over 3 s together.
        let start = Instant::now();
        while holder.audio.input.status() == Status::Starting {
            assert!(start.elapsed() < Duration::from_secs(30));
            holder.audio.input.tick(Instant::now());
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(
            holder.audio.input.status() == Status::Ready,
            ready,
            "{name}"
        );
        // A later TTS READY must not erase the ASR marker.
        let start = Instant::now();
        while holder.audio.speaker.status() == Status::Starting {
            assert!(start.elapsed() < Duration::from_secs(30));
            holder.audio.speaker.tick(Instant::now());
            std::thread::sleep(Duration::from_millis(5));
        }
        let ear = Ear {
            voice: Some((holder.audio.input.status(), holder.audio.speaker.status())),
            ..Ear::default()
        };
        assert_eq!(ear.voice_line().as_deref(), Some("Voice: clone"), "{name}");
        assert_eq!(marker.exists(), enrolled, "{name}");
        if enrolled {
            assert_eq!(fs::metadata(&marker).unwrap().len(), 0);
            drop(holder);
            config.voice_engine.clear();
            let apple = Reading::start(&config, lock.clone()).unwrap();
            assert_eq!(apple.audio.input.status(), Status::Off);
            assert!(marker.exists());
        }
    }
    engine::wait_for_exit();
}

#[test]
fn only_the_lock_holder_starts_children_and_reaps_them_on_handoff_or_off() {
    use std::time::{Duration, Instant};
    let program = engine::tests::fake_program("lock");
    let path = program.with_file_name("voice.lock");
    let config = Config {
        voice_engine: program.to_str().unwrap().to_owned(),
        read_replies_aloud: true,
        ..Config::default()
    };
    let pids = |count| {
        let start = Instant::now();
        loop {
            let ids: Vec<i32> = ["asr", "tts"]
                .into_iter()
                .flat_map(|mode| {
                    fs::read_to_string(program.with_extension(mode))
                        .unwrap_or_default()
                        .lines()
                        .filter_map(|line| line.parse().ok())
                        .collect::<Vec<_>>()
                })
                .collect();
            if ids.len() >= count {
                assert_eq!(ids.len(), count);
                return ids;
            }
            assert!(
                start.elapsed() < Duration::from_secs(3),
                "children: {ids:?}"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    let mut holder = Reading::start(&config, path.clone()).unwrap();
    let mut other = Reading::start(&config, path.clone()).unwrap();
    assert!(!other.acquire());
    let first = pids(2);
    holder.audio.mute(true);
    holder.audio.mute(false);
    assert_eq!(pids(2), first);
    drop(holder);
    engine::wait_for_exit();
    assert!(other.acquire());
    let all = pids(4);
    fs::remove_file(&path).unwrap();
    let mut replacement = Playback::open(&path).unwrap();
    assert!(replacement.acquire());
    assert!(!other.acquire());
    engine::wait_for_exit();
    for pid in all {
        // SAFETY: check existence only, using the PID reported by our fake.
        assert_eq!(unsafe { libc::kill(pid, 0) }, -1);
        assert_eq!(
            std::io::Error::last_os_error().raw_os_error(),
            Some(libc::ESRCH)
        );
    }
    drop(replacement);
    assert!(other.acquire());
    pids(6);
    drop(other);
    engine::wait_for_exit();
}

/// The Overview draws nothing of a voice that is off, or that another window's process has.
#[gpui::test]
fn only_the_lock_holder_shows_its_voice(cx: &mut gpui::TestAppContext) {
    let dir = std::env::temp_dir().join(format!("paddock-signals-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let start = || Reading::start(&Config::default(), dir.join("voice.lock")).unwrap();
    cx.update(|cx| {
        assert!(signals(cx).is_none());
        cx.set_global(Voice(None));
        assert!(signals(cx).is_none());
        let holder = start();
        cx.set_global(Voice(Some(start())));
        assert!(signals(cx).is_none());
        drop(holder);
        cx.set_global(Voice(Some(start())));
        let quiet = Signals {
            level: Some(0.0),
            ..Signals::default()
        };
        assert_eq!(signals(cx), Some(quiet));
        cx.global_mut::<Voice>()
            .0
            .as_mut()
            .unwrap()
            .audio
            .mute(true);
        assert!(signals(cx).unwrap().muted);
        cx.set_global(Voice(None));
        assert!(signals(cx).is_none());
    });
    fs::remove_dir_all(dir).unwrap();
}
