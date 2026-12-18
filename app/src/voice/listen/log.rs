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
    writeln!(file, "{time}.{ms:03} {line}")
}
