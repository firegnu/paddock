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
    Transcribe { audio_ms: usize, pre_roll_ms: usize },
    Done(usize),
    Rejected(&'static str),
    Failed(&'static str),
    Dropped(&'static str),
}

impl LogEvent {
    pub(super) fn write(self, path: &Path) -> io::Result<()> {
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
        };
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
            fs::rename(path, path.with_file_name("voice.log.1"))?;
        }
        let mut file = fs::File::options()
            .create(true)
            .append(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(path)?;
        writeln!(file, "{time}.{ms:03} {event}")
    }
}
