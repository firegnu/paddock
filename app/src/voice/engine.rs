//! The v1/v2 pipe protocol. Each side owns a separate child and a single request slot.
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

const TRANSCRIBE: u32 = 1;
const SPEAK: u32 = 2;
const CANCEL: u32 = 3;
const READY: u32 = 4;
const PCM: u32 = 5;
const DONE: u32 = 6;
const CANCELLED: u32 = 7;
const FAILED: u32 = 8;
const REJECTED: u32 = 9;

#[derive(Debug, PartialEq)]
struct Frame(u32, u32, Vec<u8>);

impl Frame {
    fn read(input: &mut impl Read) -> io::Result<Self> {
        let mut word = || {
            let mut bytes = [0; 4];
            input.read_exact(&mut bytes)?;
            Ok::<_, io::Error>(u32::from_le_bytes(bytes))
        };
        let (kind, id, len) = (word()?, word()?, word()?);
        if !(READY..=REJECTED).contains(&kind) || len > 1_048_576 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut data = vec![0; len as usize];
        input.read_exact(&mut data)?;
        let valid = match kind {
            READY => id == 0 && matches!(&data[..], [1 | 2, 0, 0, 0] | [2, 0, 0, 0, 1, 0, 0, 0]),
            PCM => id != 0 && len != 0 && len.is_multiple_of(2),
            DONE => id != 0 && str::from_utf8(&data).is_ok(),
            CANCELLED => id != 0 && len == 0,
            FAILED if id == 0 => true,
            FAILED => matches!(&data[..], b"busy" | b"inference" | b"invalid_request"),
            REJECTED => id != 0 && matches!(&data[..], b"no_speech" | b"speaker_mismatch"),
            _ => false,
        };
        if !valid {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(Self(kind, id, data))
    }

    fn write(&self, output: &mut impl Write) -> io::Result<()> {
        if self.2.len() > 1_048_576 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        for word in [self.0, self.1, self.2.len() as u32] {
            output.write_all(&word.to_le_bytes())?;
        }
        output.write_all(&self.2)?;
        output.flush()
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Mode {
    Asr,
    Tts,
}

#[derive(Debug, PartialEq)]
pub(crate) enum Event {
    Pcm(Vec<u8>),
    Done(String),
    NoSpeech,
    SpeakerMismatch,
    InvalidVoiceprint,
    Failed(&'static str),
}

struct Pipes {
    send: mpsc::Sender<Frame>,
    receive: mpsc::Receiver<Frame>,
    child: Option<Child>,
}

// Never wait for stdin (possibly full) or for process teardown on an audio/UI tick.
static REAPERS: Mutex<Vec<thread::JoinHandle<()>>> = Mutex::new(Vec::new());

pub(crate) fn wait_for_exit() {
    for handle in REAPERS.lock().unwrap().drain(..) {
        let _ = handle.join();
    }
}

impl Drop for Pipes {
    fn drop(&mut self) {
        let Some(mut child) = self.child.take() else {
            return;
        };
        let mut reapers = REAPERS.lock().unwrap();
        reapers.retain(|handle| !handle.is_finished());
        // Dropping send closes the writer's channel and hence the child's stdin.
        reapers.push(thread::spawn(move || {
            // The clone voice finishes its current segment (about 2 s) after stdin closes.
            let until = Instant::now() + Duration::from_secs(3);
            while Instant::now() < until {
                if let Ok(Some(_)) = child.try_wait() {
                    return;
                }
                thread::sleep(Duration::from_millis(10));
            }
            let _ = child.kill();
            let _ = child.wait();
        }));
    }
}

const CLONE: [&str; 4] = ["--speaker", "clone", "--effects", "off"];
const SERENA: [&str; 4] = ["--speaker", "serena", "--effects", "on"];

impl Pipes {
    fn open(program: &str, mode: Mode, speaker: [&str; 4]) -> Option<Self> {
        let home = std::env::home_dir()?;
        let path = Path::new(program);
        let path = path
            .strip_prefix("~")
            .or_else(|_| path.strip_prefix("$HOME"))
            .map_or_else(|_| path.to_owned(), |rest| home.join(rest));
        let mut command = Command::new(path);
        command
            .arg(if mode == Mode::Asr { "asr" } else { "tts" })
            .arg("--models")
            .arg(home.join(".local/share/paddock-voice/models"));
        if mode == Mode::Tts {
            command.args(speaker);
        }
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = crate::command::start(&mut command).ok()?;
        let mut input = child.stdin.take().unwrap();
        let mut output = child.stdout.take().unwrap();
        let mut errors = child.stderr.take().unwrap();
        let (send, requests) = mpsc::channel::<Frame>();
        let (responses, receive) = mpsc::sync_channel(16);
        thread::spawn(move || {
            for frame in requests {
                if frame.write(&mut input).is_err() {
                    break;
                }
            }
        });
        thread::spawn(move || {
            while let Ok(frame) = Frame::read(&mut output) {
                if responses.send(frame).is_err() {
                    break;
                }
            }
        });
        thread::spawn(move || {
            let _ = io::copy(&mut errors, &mut io::sink());
        });
        Some(Self {
            send,
            receive,
            child: Some(child),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Status {
    /// Apple takes over.
    Off,
    /// Local recognition stopped and enrollment rules out Apple.
    Stopped,
    Starting,
    Ready,
    Serena,
}

#[derive(PartialEq)]
enum Stage {
    Starting,
    Ready,
    Running,
    Cancelling,
}

pub(crate) struct Engine {
    mode: Mode,
    pipes: Option<Pipes>,
    stage: Stage,
    id: u32,
    progress: Instant,
    pcm: bool,
    voiceprint: bool,
    voiceprint_marker: Option<PathBuf>,
    /// Program to restart with Serena if the clone voice fails before READY.
    fallback: Option<String>,
}

impl Engine {
    pub fn open(program: &str, mode: Mode) -> Self {
        let progress = Instant::now();
        let pipes = if program.is_empty() {
            None
        } else {
            Pipes::open(program, mode, CLONE)
        };
        Self {
            mode,
            fallback: (mode == Mode::Tts && pipes.is_some()).then(|| program.to_owned()),
            pipes,
            stage: Stage::Starting,
            id: 0,
            progress,
            pcm: false,
            voiceprint: false,
            voiceprint_marker: None,
        }
    }

    /// The lock holder uses the last ASR handshake until this one succeeds.
    pub(super) fn remember_voiceprint(&mut self, path: PathBuf) {
        self.voiceprint = path.try_exists().unwrap_or(true);
        self.voiceprint_marker = Some(path);
    }

    pub fn enabled(&self) -> bool {
        self.pipes.is_some()
    }

    pub fn starting(&self) -> bool {
        self.enabled() && self.stage == Stage::Starting
    }

    pub fn ready(&self) -> bool {
        self.enabled() && self.stage == Stage::Ready
    }

    /// For the sidebar ear. `Serena` is a TTS engine that fell back from the clone voice.
    pub fn status(&self) -> Status {
        if !self.enabled() && self.voiceprint {
            Status::Stopped
        } else if !self.enabled() {
            Status::Off
        } else if self.stage == Stage::Starting {
            Status::Starting
        } else if self.mode == Mode::Tts && self.fallback.is_none() {
            Status::Serena
        } else {
            Status::Ready
        }
    }

    pub fn voiceprint(&self) -> bool {
        self.voiceprint
    }

    pub fn request(&mut self, data: Vec<u8>, now: Instant) -> bool {
        if !self.ready() {
            return false;
        }
        let Some(id) = self.id.checked_add(1) else {
            self.pipes = None;
            return false;
        };
        self.id = id;
        self.progress = now;
        self.stage = Stage::Running;
        self.pcm = false;
        self.send(
            if self.mode == Mode::Asr {
                TRANSCRIBE
            } else {
                SPEAK
            },
            data,
        )
    }

    fn send(&mut self, kind: u32, data: Vec<u8>) -> bool {
        if self
            .pipes
            .as_ref()
            .is_some_and(|pipes| pipes.send.send(Frame(kind, self.id, data)).is_ok())
        {
            true
        } else {
            self.pipes = None;
            false
        }
    }

    pub fn cancel(&mut self, now: Instant) {
        if self.stage == Stage::Running {
            self.stage = Stage::Cancelling;
            self.progress = now;
            self.send(CANCEL, Vec::new());
        }
    }

    pub fn poll(&mut self, now: Instant) -> Option<Event> {
        self.pipes.as_ref()?;
        let failure = loop {
            // Frames already received count first: a late poll is not a slow child.
            let frame = match self.pipes.as_ref()?.receive.try_recv() {
                Ok(frame) => frame,
                Err(mpsc::TryRecvError::Empty) => {
                    let timeout = match self.stage {
                        // Core ML may compile the speaker model on the first ASR
                        // launch. TTS gets the same (user, P5-208).
                        Stage::Starting => 120,
                        Stage::Running => 3,
                        Stage::Cancelling => 5,
                        Stage::Ready => return None,
                    };
                    if now.duration_since(self.progress).as_secs() < timeout {
                        return None;
                    }
                    break "timeout";
                }
                Err(mpsc::TryRecvError::Disconnected) => break "disconnected",
            };
            let Frame(kind, id, data) = frame;
            if self.stage == Stage::Starting {
                if self.mode == Mode::Asr
                    && kind == FAILED
                    && id == 0
                    && data == b"invalid_voiceprint"
                {
                    self.voiceprint = true;
                    self.pipes = None;
                    return Some(Event::InvalidVoiceprint);
                }
                if kind == FAILED {
                    // Startup payloads are unrestricted. Never log arbitrary child output.
                    break if data == b"missing_files" {
                        "missing_files"
                    } else {
                        "startup"
                    };
                }
                if kind != READY || self.mode == Mode::Tts && data.len() != 4 {
                    break "protocol";
                }
                self.voiceprint = data.len() == 8;
                if let Some(path) = self.voiceprint_marker.take() {
                    if self.voiceprint {
                        let _ = fs::File::create_new(path);
                    } else {
                        let _ = fs::remove_file(path);
                    }
                }
                self.stage = Stage::Ready;
                continue;
            }
            if id == 0 || id > self.id || kind == REJECTED && !self.voiceprint {
                break "protocol";
            }
            if id < self.id || self.stage == Stage::Ready {
                continue;
            }
            if kind == FAILED && data == b"busy" {
                break "busy";
            }
            if self.stage == Stage::Cancelling {
                if matches!(kind, DONE | FAILED | REJECTED | CANCELLED) {
                    self.stage = Stage::Ready;
                }
                continue;
            }
            match kind {
                PCM if self.mode == Mode::Tts => {
                    self.pcm = true;
                    self.progress = now;
                    return Some(Event::Pcm(data));
                }
                DONE if self.mode == Mode::Asr || self.pcm && data.is_empty() => {
                    self.stage = Stage::Ready;
                    return Some(Event::Done(
                        String::from_utf8(data).expect("validated DONE"),
                    ));
                }
                REJECTED => {
                    self.stage = Stage::Ready;
                    return Some(if data == b"no_speech" {
                        Event::NoSpeech
                    } else {
                        Event::SpeakerMismatch
                    });
                }
                FAILED => {
                    self.stage = Stage::Ready;
                    return Some(Event::Failed(if data == b"inference" {
                        "inference"
                    } else {
                        "invalid_request"
                    }));
                }
                _ => break "protocol",
            }
        };
        if self.stage == Stage::Starting
            && let Some(program) = self.fallback.take()
        {
            eprintln!("Clone voice did not start ({failure}); trying Serena");
            self.pipes = None;
            self.pipes = Pipes::open(&program, self.mode, SERENA);
            self.progress = now;
            if self.pipes.is_some() {
                return None;
            }
        }
        self.pipes = None;
        Some(Event::Failed(failure))
    }
}

#[cfg(test)]
pub(crate) mod tests;
