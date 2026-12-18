//! Only counts, durations and fixed event/reason codes reach the file.
use std::{
    fs,
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::Path,
    time::SystemTime,
};

pub(crate) enum LogEvent {
    PlaybackStart,
    PlaybackEnd,
    MicReopen,
    Transcribe {
        audio_ms: usize,
        pre_roll_ms: usize,
    },
    Done(usize),
    Rejected(&'static str),
    Failed(&'static str),
    Dropped(&'static str),
    /// The clone voice failed before READY; Serena starts instead.
    Serena(&'static str),
    /// This side is off until Voice opens again.
    Down {
        side: &'static str,
        speaker: Option<&'static str>,
        stage: &'static str,
        reason: &'static str,
    },
    /// How a child that failed (or was replaced by Serena) ended.
    Exit {
        side: &'static str,
        how: String,
    },
    SpeakFailed {
        reason: &'static str,
        then: &'static str,
    },
    SpeakApple(&'static str),
}

impl LogEvent {
    pub(crate) fn write(self, path: &Path) -> io::Result<()> {
        let event = match self {
            Self::PlaybackStart => "PLAYBACK_START".into(),
            Self::PlaybackEnd => "PLAYBACK_END".into(),
            Self::MicReopen => "MIC_REOPEN".into(),
            Self::Transcribe {
                audio_ms,
                pre_roll_ms,
            } => {
                format!("TRANSCRIBE audio_ms={audio_ms} pre_roll_ms={pre_roll_ms}")
            }
            Self::Done(chars) => format!("DONE chars={chars}"),
            Self::Rejected(reason) => format!("REJECTED reason={reason}"),
            Self::Failed(reason) => format!("FAILED reason={reason}"),
            Self::Dropped(reason) => format!("DROP reason={reason}"),
            Self::Serena(reason) => format!("SERENA side=tts reason={reason}"),
            Self::Down {
                side,
                speaker,
                stage,
                reason,
            } => {
                let speaker = speaker.map(|s| format!(" speaker={s}")).unwrap_or_default();
                format!("DOWN side={side}{speaker} stage={stage} reason={reason}")
            }
            Self::Exit { side, how } => format!("EXIT side={side} {how}"),
            Self::SpeakFailed { reason, then } => {
                format!("SPEAK_FAILED reason={reason} then={then}")
            }
            Self::SpeakApple(reason) => format!("SPEAK_APPLE reason={reason}"),
        };
        append(path, &event)
    }
}

/// One timestamped line, rotating to `<name>.1` past 1 MB.
pub(crate) fn append(path: &Path, line: &str) -> io::Result<()> {
    // Rotation is check-then-rename: two writers past 1 MB must not both rotate.
    static WRITING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _writing = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let now = SystemTime::now();
    let time = crate::diagnostics::clock(now);
    let ms = now
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .subsec_millis();
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path.parent().unwrap())?;
    if fs::metadata(path).is_ok_and(|m| m.len() > 1024 * 1024) {
        let mut old = path.as_os_str().to_owned();
        old.push(".1");
        fs::rename(path, old)?;
    }
    let mut file = fs::File::options()
        .create(true)
        .append(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)?;
    // One write per line: with O_APPEND, concurrent writers (both sides' stderr, the
    // reapers) cannot interleave inside a line.
    file.write_all(format!("{time}.{ms:03} {line}\n").as_bytes())
}

#[test]
fn lines_from_concurrent_writers_never_interleave() {
    // The ASR and TTS stderr readers and the reapers append to the same files.
    let dir = std::env::temp_dir().join(format!(
        "paddock-log-interleave-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let path = dir.join("voice-engine.log");
    let writers: Vec<_> = ["asr", "tts", "asr2", "tts2"]
        .into_iter()
        .map(|side| {
            let path = path.clone();
            std::thread::spawn(move || {
                for n in 0..300 {
                    append(&path, &format!("{side} line {n} end")).unwrap();
                }
            })
        })
        .collect();
    for writer in writers {
        writer.join().unwrap();
    }
    let text = fs::read_to_string(&path).unwrap();
    assert_eq!(text.lines().count(), 1200);
    for line in text.lines() {
        let (_, rest) = line.split_once(' ').unwrap();
        let words: Vec<&str> = rest.split(' ').collect();
        assert!(
            matches!(words[..], [_, "line", _, "end"]),
            "interleaved: {line:?}"
        );
    }
    let _ = fs::remove_dir_all(dir);
}
