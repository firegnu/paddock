use super::*;
use crate::voice::{
    Reader,
    engine::{self, Mode, tests::Fake},
    listen::{Audio, Transcript},
    tests::Fake as Speaker,
};

#[derive(Default)]
struct Mic {
    chunks: Vec<Chunk>,
    apple: bool,
    changed: bool,
    open: bool,
    retried: Vec<usize>,
    answer: Option<String>,
    pending: bool,
}

impl Input for Mic {
    fn poll(&mut self, _: Instant) -> Option<Heard> {
        self.apple = true;
        None
    }
    fn pause(&mut self, _: bool) {
        self.chunks.clear();
    }
    fn close(&mut self) {
        self.open = false;
        self.chunks.clear();
    }
}

impl Source for Mic {
    fn capture(&mut self) -> Result<(Vec<Chunk>, bool), &'static str> {
        self.open = true;
        Ok((
            std::mem::take(&mut self.chunks),
            std::mem::take(&mut self.changed),
        ))
    }
    fn retry(&mut self, pcm: &[u8]) -> Result<Option<String>, &'static str> {
        self.retried.push(pcm.len());
        if self.pending {
            return Ok(None);
        }
        self.answer.take().map(Some).ok_or("请重说")
    }
    fn cancel_retry(&mut self) {}
}

fn setup() -> (Listening<Mic>, Fake, Instant) {
    let (engine, child) = Fake::new(Mode::Asr);
    child.ready();
    (
        Listening::new(Mic::default(), engine),
        child,
        Instant::now(),
    )
}

impl Listening<Mic> {
    fn step(&mut self, now: Instant, voice: bool) -> Option<Heard> {
        self.mic.chunks.push(Chunk {
            start: now - Duration::from_millis(100),
            end: now,
            voiced: voice,
            pcm: vec![if voice { 1 } else { 0 }; 3200],
        });
        let notice = self.tick(now).map(Heard::Notice);
        notice.or(self.poll(now))
    }

    fn assert_stopped(&mut self, start: Instant) {
        assert!(self.step(start, false).is_none());
        assert!(matches!(self.step(start, true), Some(Heard::Pending)));
        let end = start + SILENCE;
        assert!(self.step(end, false).is_none());
        assert!(self.mic.open && !self.mic.apple && self.mic.retried.is_empty());
        assert!(self.flashing(end + Duration::from_millis(599)));
        assert!(!self.flashing(end + Duration::from_millis(600)));
    }
}

#[test]
fn onset_keeps_only_the_last_half_second_and_only_with_voiceprint() {
    for enrolled in [true, false] {
        let (engine, child) = Fake::new(Mode::Asr);
        child.ready_v2(enrolled);
        let mut input = Listening::new(Mic::default(), engine);
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        // The oldest retained block straddles the half-second boundary.
        for n in 1..=3 {
            input.mic.chunks.push(Chunk {
                start: at((n - 1) * 200),
                end: at(n * 200),
                voiced: false,
                pcm: vec![n as u8; 6400],
            });
        }
        input.step(at(700), true);
        input.step(at(1300), false);
        let pcm = child.request(1);
        let prefix = if enrolled { 16000 } else { 0 };
        assert_eq!(pcm.len(), prefix + 6400);
        if enrolled {
            assert_eq!(
                &pcm[..prefix],
                [vec![1; 3200], vec![2; 6400], vec![3; 6400]].concat()
            );
        }
        assert_eq!(&pcm[prefix..], [vec![1; 3200], vec![0; 3200]].concat());
    }
}

#[test]
fn onset_discards_pre_roll_on_pause_and_clear() {
    for unexpected in [true, false] {
        let (engine, child) = Fake::new(Mode::Asr);
        child.ready_v2(true);
        let mut input = Listening::new(Mic::default(), engine);
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        input.step(at(100), false);
        input.pause(unexpected);
        input.step(at(2000), false);
        input.step(at(2100), true);
        input.step(at(2700), false);
        assert_eq!(child.request(1).len(), 3 * 3200);
        child.reject(1, "no_speech");
        input.step(at(2800), true);
        input.step(at(3400), false);
        assert_eq!(child.request(2).len(), 2 * 3200);
    }
}

#[test]
fn onset_reopens_after_300_ms_only_with_voiceprint() {
    use crate::voice::Speaker as _;
    for (enrolled, delay) in [(Some(true), 300), (Some(false), 1000), (None, 1000)] {
        let (engine, child) = Fake::new(Mode::Asr);
        match enrolled {
            Some(enabled) => child.ready_v2(enabled),
            None => child.ready(),
        }
        let mut audio = Audio::new(Speaker::default(), Listening::new(Mic::default(), engine));
        let mut reader = Reader::default();
        audio.speak("继续吗？");
        let end = Instant::now();
        audio.poll_at(&mut reader, "", end);
        audio.speaker.stop();
        audio.poll_at(&mut reader, "", end);
        let reopen = end + Duration::from_millis(delay);
        audio.poll_at(&mut reader, "", reopen - Duration::from_millis(1));
        assert!(!audio.input.mic.open);
        audio.poll_at(&mut reader, "", reopen);
        assert!(audio.input.mic.open);
        assert_eq!(audio.input.reopened, Some(reopen));
    }
}

#[test]
fn onset_log_records_events_without_speech_or_transcripts() {
    use crate::voice::Speaker as _;
    let dir = std::env::temp_dir().join(format!("paddock-voice-log-{}", std::process::id()));
    let path = dir.join("voice.log");
    let (engine, child) = Fake::new(Mode::Asr);
    child.ready_v2(true);
    let mut audio = Audio::new(Speaker::default(), Listening::new(Mic::default(), engine));
    audio.input.log_path = Some(path.clone());
    let mut reader = Reader::default();
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    audio.speak("不应记下播报");
    audio.poll_at(&mut reader, "", at(0));
    audio.poll_at(&mut reader, "", at(100));
    audio.speaker.stop();
    audio.poll_at(&mut reader, "", at(200));
    audio.poll_at(&mut reader, "", at(500));

    let input = &mut audio.input;
    for id in 1..=5 {
        let end = 11000 + u64::from(id) * 2000;
        input.step(at(end - 100), false);
        input.step(at(end), true);
        input.step(at(end + 600), false);
        assert_eq!(child.request(id).len(), 9600);
        match id {
            1 => child.done(id, "私密。"),
            2 => child.done(id, "嗯。"),
            3 => child.reject(id, "no_speech"),
            4 => child.reject(id, "speaker_mismatch"),
            _ => child.fail(id),
        }
        let now = at(end + 1000);
        input.tick(now);
        input.poll(now);
    }
    assert!(path.is_file(), "missing voice event log");
    let log = std::fs::read_to_string(&path).unwrap();
    std::fs::remove_dir_all(dir).unwrap();
    let events: Vec<_> = log
        .lines()
        .map(|line| {
            let (time, event) = line.split_once(' ').unwrap();
            assert_eq!(time.len(), "00:00:00.000".len());
            assert!(
                time.bytes()
                    .all(|b| b.is_ascii_digit() || b == b':' || b == b'.')
            );
            event
        })
        .collect();
    let request = "TRANSCRIBE audio_ms=300 pre_roll_ms=100";
    assert_eq!(
        events,
        [
            "PLAYBACK_START",
            "PLAYBACK_END",
            "MIC_REOPEN",
            request,
            "DONE chars=3",
            "DROP reason=short_outside_window",
            request,
            "DONE chars=2",
            "DROP reason=filler",
            request,
            "REJECTED reason=no_speech",
            request,
            "REJECTED reason=speaker_mismatch",
            request,
            "FAILED reason=inference",
        ]
    );
}

#[test]
fn onset_log_rotates_over_one_megabyte_replacing_the_old_copy() {
    use std::fs;
    let dir = std::env::temp_dir().join(format!("paddock-voice-rotate-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("voice.log");
    let old = dir.join("voice.log.1");
    fs::write(&old, "older").unwrap();
    let data = vec![b'x'; 1024 * 1024 + 1];
    fs::write(&path, &data).unwrap();
    let (mut input, child, start) = setup();
    input.log_path = Some(path.clone());
    input.step(start, true);
    input.step(start + SILENCE, false);
    child.request(1);
    let current = fs::read_to_string(path).unwrap();
    let previous = fs::read(old).unwrap();
    let count = fs::read_dir(&dir).unwrap().count();
    fs::remove_dir_all(dir).unwrap();
    assert!(current.ends_with(" TRANSCRIBE audio_ms=200 pre_roll_ms=0\n"));
    assert_eq!(previous, data);
    assert_eq!(count, 2);
}

#[test]
fn invalid_voiceprint_blocks_apple_and_speaks_once_across_restarts() {
    let program = engine::tests::fake_program("invalid-asr");
    let marker = program.with_extension("voiceprint");
    for first in [true, false] {
        let engine = Engine::open(program.to_str().unwrap(), Mode::Asr);
        let mut input = Listening::new(Mic::default(), engine);
        input.remember_voiceprint(marker.clone());
        let mut audio = Audio::new(Speaker::default(), input);
        let mut reader = Reader::default();
        let start = Instant::now();
        while audio.input.status() == engine::Status::Starting {
            assert!(start.elapsed() < Duration::from_secs(3));
            assert!(audio.poll(&mut reader, "").is_none());
            std::thread::sleep(Duration::from_millis(5));
        }
        if first {
            assert_eq!(audio.speaker.heard, ["声纹文件读不了，请重新录声纹。"]);
        } else {
            assert!(audio.speaker.heard.is_empty());
        }
        audio
            .input
            .assert_stopped(Instant::now() + Duration::from_secs(2));
        assert!(!marker.exists());
    }
    engine::wait_for_exit();
}

#[test]
fn voiceprint_rejection_clears_the_recording_without_apple_or_replay() {
    for reason in ["no_speech", "speaker_mismatch"] {
        let (engine, child) = Fake::new(Mode::Asr);
        child.ready_v2(true);
        let mut input = Listening::new(Mic::default(), engine);
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        input.step(at(100), true);
        input.step(at(700), false);
        child.request(1);
        child.reject(1, reason);
        assert!(input.step(at(800), false).is_none());
        assert!(input.mic.retried.is_empty());
        assert!(!input.mic.apple);
        assert_eq!(input.flashing(at(800)), reason == "speaker_mismatch");
        assert_eq!(input.flashing(at(1399)), reason == "speaker_mismatch");
        assert!(!input.flashing(at(1400)));
        child.quiet();

        for n in 1..=10 {
            input.step(at(800 + n * 100), true);
        }
        input.step(at(2400), false);
        // Only the fresh quiet block from the rejection tick precedes the new speech.
        assert_eq!(child.request(2).len(), 12 * 3200);
        child.done(2, "继续。");
        let Some(Heard::Words(line)) = input.step(at(2800), false) else {
            panic!()
        };
        assert_eq!(line.first, at(800));
        assert_eq!(line.text, "继续。");
    }
}

#[test]
fn voiceprint_late_rejection_after_continuation_does_not_flash_or_drop_new_speech() {
    let (engine, child) = Fake::new(Mode::Asr);
    child.ready_v2(true);
    let mut input = Listening::new(Mic::default(), engine);
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    input.step(at(100), true);
    input.step(at(700), false);
    child.request(1);
    input.step(at(800), true);
    child.cancelled(1);
    child.reject(1, "speaker_mismatch");
    for n in 9..=16 {
        input.step(at(n * 100), true);
        assert!(!input.flashing(at(n * 100)));
    }
    input.step(at(2200), false);
    child.request(2);
    child.done(2, "可以继续。");
    let Some(Heard::Words(line)) = input.step(at(2600), false) else {
        panic!()
    };
    assert_eq!(line.first, start);
    assert_eq!(line.text, "可以继续。");
}

#[test]
fn voiceprint_filters_only_filler_phrases_and_leaves_unenrolled_text_alone() {
    for (enrolled, apple, text, filtered) in [
        (Some(true), false, "嗯", true),
        (Some(true), false, "  啊，呃、哦…「唔」！\n", true),
        (Some(true), false, "嗯, ... 啊?!", true),
        (Some(true), false, "嗯，可以。", false),
        (Some(true), false, "那个。", false),
        (Some(false), true, "嗯。", false),
        (Some(false), false, "嗯。", false),
        (None, false, "嗯。", false),
    ] {
        let (engine, child) = Fake::new(Mode::Asr);
        match enrolled {
            Some(enabled) => child.ready_v2(enabled),
            None => child.ready(),
        }
        let mut input = Listening::new(Mic::default(), engine);
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let chunks = if apple || enrolled != Some(true) {
            1
        } else {
            10
        };
        for n in 1..=chunks {
            input.step(at(n * 100), true);
        }
        input.step(at(1600), false);
        child.request(1);
        if apple {
            child.fail(1);
            input.mic.answer = Some(text.into());
        } else {
            child.done(1, text);
        }
        let heard = input.step(at(4000), false);
        if filtered {
            assert!(heard.is_none(), "{text}");
        } else {
            assert!(
                matches!(heard, Some(Heard::Words(line)) if line.text == text),
                "{text}"
            );
        }
        assert_eq!(input.flashing(at(4000)), filtered, "{text}");
    }
}

#[test]
fn voiceprint_short_replies_use_voiced_time_and_start_within_ten_seconds_of_reopening() {
    use crate::voice::Speaker as _;
    for (reply_ms, voiced_ms, text, accepted) in [
        (None, 999, "好。", false),
        (None, 1000, "行。", true),
        (Some(0), 300, "可以。", true),
        (Some(2500), 300, "好。", true),
        (Some(5000), 300, "对。", true),
        (Some(9999), 300, "行。", true),
        (Some(10000), 300, "可以。", false),
        (Some(11000), 1000, "可以。", true),
        (Some(500), 300, "嗯。", false),
    ] {
        let (engine, child) = Fake::new(Mode::Asr);
        child.ready_v2(true);
        let mut audio = Audio::new(Speaker::default(), Listening::new(Mic::default(), engine));
        let mut reader = Reader::default();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        if reply_ms.is_some() {
            audio.speak("继续吗？");
            audio.poll_at(&mut reader, "", start);
            audio.speaker.stop();
            audio.poll_at(&mut reader, "", start);
            audio.poll_at(&mut reader, "", at(299));
            assert!(!audio.input.mic.open);
            audio.poll_at(&mut reader, "", at(300));
            assert!(audio.input.mic.open);
        }
        let first = at(300 + reply_ms.unwrap_or(500));
        // Pre-roll must neither move the onset into the window nor make 999 ms long.
        if first >= at(800) {
            audio.input.mic.chunks.push(Chunk {
                start: first - Duration::from_millis(500),
                end: first,
                voiced: false,
                pcm: vec![0; 16000],
            });
        }
        // A pause in the middle doesn't count towards the one second of speech.
        let mut end = first;
        for (ms, voiced) in [(100, true), (400, false), (voiced_ms - 100, true)] {
            let start = end;
            end += Duration::from_millis(ms);
            audio.input.mic.chunks.push(Chunk {
                start,
                end,
                voiced,
                pcm: vec![u8::from(voiced); ms as usize * 32],
            });
            assert!(audio.poll_at(&mut reader, "", end).is_none());
        }
        audio.poll_at(&mut reader, "", end + SILENCE);
        child.request(1);
        child.done(1, text);
        let now = end + Duration::from_secs(1);
        let line = audio.poll_at(&mut reader, "", now);
        assert_eq!(
            line,
            accepted.then(|| Transcript {
                text: text.into(),
                first
            }),
            "{reply_ms:?}, {voiced_ms}, {text}"
        );
        assert_eq!(audio.input.flashing(now), !accepted);
        assert!(audio.input.mic.retried.is_empty());
    }
}

#[test]
fn voiceprint_short_reply_window_stays_closed_if_playback_never_starts() {
    use crate::voice::Speaker as _;
    for cancel in [false, true] {
        let (engine, child) = Fake::new(Mode::Asr);
        child.ready_v2(true);
        let mut audio = Audio::new(Speaker::default(), Listening::new(Mic::default(), engine));
        let mut reader = Reader::default();
        audio.speak("没能开播");
        audio.speaker.stop();
        if cancel {
            reader.stop(&mut audio);
        }
        let timeout = Instant::now() + Duration::from_secs(10);
        audio.poll_at(&mut reader, "", timeout);
        let start = timeout + Duration::from_secs(1);
        audio.poll_at(&mut reader, "", start);
        audio.input.step(start + Duration::from_millis(100), true);
        audio.input.step(start + Duration::from_millis(700), false);
        child.request(1);
        child.done(1, "可以。");
        let now = start + Duration::from_millis(1100);
        assert!(audio.poll_at(&mut reader, "", now).is_none());
        assert!(audio.input.flashing(now));
    }
}

#[test]
fn continuation_replaces_pending_words_and_counts_from_last_voice() {
    let (mut input, child, start) = setup();
    let at = |n| start + Duration::from_millis(n);
    assert!(matches!(input.step(at(100), true), Some(Heard::Pending)));
    for n in 2..=6 {
        input.step(at(n * 100), false);
        child.quiet();
    }
    input.step(at(700), false);
    assert_eq!(child.request(1).len(), 7 * 3200);
    input.step(at(800), true);
    child.cancelled(1);
    child.done(1, "可以。");
    for n in 9..=14 {
        assert!(matches!(
            input.step(at(n * 100), false),
            Some(Heard::Pending)
        ));
    }
    assert_eq!(child.request(2).len(), 14 * 3200);
    child.done(1, "迟到");
    child.done(2, "可以再看看。");
    assert!(matches!(input.step(at(1799), false), Some(Heard::Pending)));
    let Some(Heard::Words(line)) = input.step(at(1800), false) else {
        panic!()
    };
    assert_eq!(
        line,
        Transcript {
            text: "可以再看看。".into(),
            first: start
        }
    );
    assert!(input.step(at(1900), false).is_none());
    assert!(!input.mic.apple);
}

#[test]
fn long_speech_commits_a_prefix_without_resetting_first_or_blocking_replies() {
    let (mut input, child, start) = setup();
    let at = |n: u64| start + Duration::from_millis(n * 100);
    for n in 1..=280 {
        let heard = input.step(at(n), true);
        assert_eq!(matches!(heard, Some(Heard::Pending)), n < 150);
    }
    assert_eq!(child.request(1).len(), 28 * 32000);
    input.step(at(281), true);
    child.done(1, "先看");
    input.step(at(282), true);
    for n in 283..=288 {
        input.step(at(n), false);
    }
    assert_eq!(child.request(2).len(), 8 * 3200);
    child.done(2, "后面。");
    let Some(Heard::Words(line)) = input.step(at(292), false) else {
        panic!()
    };
    assert_eq!(
        line,
        Transcript {
            text: "先看后面。".into(),
            first: start
        }
    );
}

#[test]
fn pause_retains_an_early_phrase_but_does_not_count_playback_as_silence() {
    let (mut input, child, start) = setup();
    let at = |ms| start + Duration::from_millis(ms);
    input.step(at(100), true);
    input.step(at(700), false);
    child.request(1);
    child.done(1, "可以，");
    input.step(at(800), false);
    input.pause(false);
    assert!(input.step(at(20000), false).is_none());
    input.step(at(20100), true);
    input.step(at(20700), false);
    child.request(2);
    child.done(2, "等等。");
    let Some(Heard::Words(line)) = input.step(at(21100), false) else {
        panic!()
    };
    assert_eq!(
        line,
        Transcript {
            text: "可以，等等。".into(),
            first: start
        }
    );
}

#[test]
fn mute_and_unexpected_playback_discard_text_and_pcm_in_flight() {
    for mute in [true, false] {
        let (mut input, child, start) = setup();
        let at = |ms| start + Duration::from_millis(ms);
        input.step(at(100), true);
        input.step(at(700), false);
        child.request(1);
        if mute {
            input.close();
        } else {
            input.pause(true);
        }
        assert_eq!(input.mic.open, !mute);
        child.cancelled(1);
        child.done(1, "过期。");
        assert!(input.step(at(2000), false).is_none());
        input.step(at(2100), true);
        input.step(at(2700), false);
        assert_eq!(child.request(2).len(), 6400);
        child.done(2, "新的。");
        let Some(Heard::Words(line)) = input.step(at(3100), false) else {
            panic!()
        };
        assert_eq!(line.first, at(2000));
        assert_eq!(line.text, "新的。");
    }
}

#[test]
fn voiceprint_failed_request_drops_the_phrase_and_keeps_listening_locally() {
    let (engine, child) = Fake::new(Mode::Asr);
    child.ready_v2(true);
    let mut audio = Audio::new(Speaker::default(), Listening::new(Mic::default(), engine));
    let mut reader = Reader::default();
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    audio.input.step(at(100), true);
    audio.input.step(at(700), false);
    child.request(1);
    child.fail(1);
    audio.input.mic.answer = Some("嗯。".into());
    assert!(audio.poll_at(&mut reader, "", at(1100)).is_none());
    assert!(audio.input.mic.retried.is_empty());
    assert!(!audio.input.mic.apple);
    assert_eq!(audio.speaker.heard, ["没听清，请再说一遍。"]);

    let input = &mut audio.input;
    input.step(at(2000), true);
    input.step(at(2600), false);
    assert_eq!(child.request(2).len(), 6400);
    child.done(2, "可以。");
    assert!(input.step(at(3000), false).is_none());
    assert!(input.flashing(at(3000)));
}

#[test]
fn failed_recognition_retries_complete_audio_once_or_asks_for_repetition() {
    for recover in [true, false] {
        let (mut input, child, start) = setup();
        let at = |ms| start + Duration::from_millis(ms);
        input.step(at(100), true);
        input.step(at(700), false);
        child.request(1);
        child.fail(1);
        if recover {
            input.mic.answer = Some("重试。".into());
        }
        let result = input.step(at(1100), false);
        if recover {
            assert!(
                matches!(result,Some(Heard::Words(line)) if line.first==start && line.text=="重试。")
            );
        } else {
            assert!(matches!(result, Some(Heard::Notice(_))));
        }
        assert_eq!(input.mic.retried, [9600]);
        assert!(input.step(at(4000), false).is_none());
        input.step(at(4100), true);
        input.step(at(4700), false);
        child.request(2);
    }
}

#[test]
fn voiceprint_drops_each_warmup_phrase_even_if_ready_arrives_mid_phrase() {
    let marker = std::env::temp_dir().join(format!("paddock-warmup-{}", std::process::id()));
    std::fs::File::create_new(&marker).unwrap();
    let (engine, child) = Fake::new(Mode::Asr);
    let mut input = Listening::new(Mic::default(), engine);
    input.remember_voiceprint(marker.clone());
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    assert!(input.step(at(0), false).is_none());
    for ms in [100, 1100] {
        input.step(at(ms), true);
        if ms == 1100 {
            child.ready_v2(true);
        }
        let heard = input.step(at(ms + 600), false);
        assert!(input.mic.retried.is_empty() && !input.mic.apple);
        assert!(matches!(
            heard,
            Some(Heard::Notice("声纹还没就绪，这段没送。"))
        ));
        child.quiet();
    }
    std::fs::remove_file(marker).unwrap();
    input.step(at(2000), true);
    input.step(at(2600), false);
    assert_eq!(child.request(1).len(), 6400);
    child.done(1, "嗯。");
    assert!(input.step(at(3000), false).is_none());
    assert!(input.flashing(at(3000)));
}

#[test]
fn voiceprint_ready_discards_a_pending_apple_retry_or_result() {
    for pending in [true, false] {
        let (engine, child) = Fake::new(Mode::Asr);
        let mut input = Listening::new(Mic::default(), engine);
        let start = Instant::now();
        input.mic.pending = pending;
        input.mic.answer = Some("苹果。".into());
        input.step(start, true);
        assert!(matches!(
            input.step(start + SILENCE, false),
            Some(Heard::Pending)
        ));
        assert_eq!(input.mic.retried.len(), 1);
        child.ready_v2(true);
        input.mic.pending = false;
        let heard = input.step(start + Duration::from_secs(1), false);
        assert_eq!(input.mic.retried.len(), 1);
        assert!(matches!(
            heard,
            Some(Heard::Notice("声纹还没就绪，这段没送。"))
        ));
        assert!(!input.mic.apple);
        child.quiet();
    }
}

#[test]
fn before_ready_apple_transcribes_even_if_ready_arrives_mid_phrase() {
    let (engine, child) = Fake::new(Mode::Asr);
    let mut input = Listening::new(Mic::default(), engine);
    let start = Instant::now();
    input.step(start, true);
    child.ready();
    input.mic.answer = Some("苹果。".into());
    assert!(matches!(
        input.step(start + Duration::from_secs(1), false),
        Some(Heard::Words(_))
    ));
    child.quiet();
    assert_eq!(input.mic.retried.len(), 1);
}

#[test]
fn input_route_change_does_not_count_the_gap_as_a_pause() {
    let (mut input, child, start) = setup();
    let at = |ms| start + Duration::from_millis(ms);
    input.step(at(100), true);
    input.mic.changed = true;
    assert!(matches!(input.step(at(900), false), Some(Heard::Pending)));
    child.quiet();
    input.step(at(1000), true);
    input.step(at(1600), false);
    child.request(1);
    child.done(1, "换设备继续。");
    let Some(Heard::Words(line)) = input.step(at(2000), false) else {
        panic!()
    };
    assert_eq!(line.first, start);
    assert_eq!(line.text, "换设备继续。");
}

#[test]
fn failure_after_a_cut_never_submits_a_partial_phrase() {
    for prefix in ["前半句", ""] {
        let (mut input, child, start) = setup();
        for n in 1..=280 {
            input.step(start + Duration::from_millis(n * 100), true);
        }
        child.request(1);
        child.done(1, prefix);
        input.step(start + Duration::from_millis(28100), true);
        input.step(start + Duration::from_millis(28700), false);
        child.request(2);
        child.fail(2);
        input.mic.answer = Some("不完整。".into());
        assert!(matches!(
            input.step(start + Duration::from_secs(29), false),
            Some(Heard::Notice(_))
        ));
        assert!(input.mic.retried.is_empty());
        assert!(input.step(start + Duration::from_secs(33), false).is_none());
    }
}

#[test]
fn voiceprint_blocks_retry_and_live_dictation_when_asr_stops_during_a_request() {
    for failure in ["timeout", "busy", "exit"] {
        for enrolled in [Some(true), Some(false), None] {
            let (engine, child) = Fake::new(Mode::Asr);
            match enrolled {
                Some(enabled) => child.ready_v2(enabled),
                None => child.ready(),
            }
            let mut input = Listening::new(Mic::default(), engine);
            let start = Instant::now();
            input.step(start, true);
            input.step(start + SILENCE, false);
            child.request(1);
            match failure {
                "busy" => child.busy(1),
                "exit" => drop(child),
                _ => {}
            }
            input.mic.answer = Some("完整重试。".into());
            let heard = input.step(start + Duration::from_secs(4), false);
            let next = start + Duration::from_secs(5);
            if enrolled == Some(true) {
                assert!(
                    matches!(
                        heard,
                        Some(Heard::Notice("本机识别停了，重开 Voice 再试。"))
                    ),
                    "{failure}"
                );
                input.assert_stopped(next);
            } else {
                assert!(matches!(heard, Some(Heard::Words(line)) if line.text == "完整重试。"));
                input.step(next, false);
                assert_eq!(input.mic.retried.len(), 1);
                assert!(input.mic.apple);
            }
        }
    }
}

#[test]
fn voiceprint_marker_blocks_live_dictation_if_asr_cannot_start() {
    let marker = std::env::temp_dir().join(format!("paddock-asr-{}", std::process::id()));
    for enrolled in [false, true] {
        let engine = Engine::open("/nonexistent/paddock-voice", Mode::Asr);
        if enrolled {
            std::fs::File::create_new(&marker).unwrap();
        }
        let mut input = Listening::new(Mic::default(), engine);
        input.remember_voiceprint(marker.clone());
        let start = Instant::now();
        assert!(input.step(start, false).is_none());
        assert_eq!(input.mic.apple, !enrolled);
        if enrolled {
            std::fs::remove_file(&marker).unwrap();
            input.step(start, true);
            assert!(matches!(
                input.step(start + SILENCE, false),
                Some(Heard::Notice("本机识别停了，重开 Voice 再试。"))
            ));
            input.close();
            input.assert_stopped(start + Duration::from_secs(2));
        }
    }
}

/// P5-206: the Overview's `Hearing you` goes by the same onset as recognition.
#[test]
fn the_user_is_heard_from_the_onset_of_a_phrase_until_it_is_taken_or_dropped() {
    let (mut input, child, start) = setup();
    let at = |ms| start + Duration::from_millis(ms);
    assert!(!input.hearing());
    input.step(at(100), false);
    assert!(!input.hearing(), "a sound that is no voice");
    input.step(at(200), true);
    assert!(input.hearing());
    input.step(at(900), false);
    child.request(1);
    assert!(input.hearing(), "being recognized");
    child.done(1, "好。");
    input.step(at(1000), false);
    assert!(input.hearing(), "may go on");
    assert!(matches!(input.step(at(1300), false), Some(Heard::Words(_))));
    assert!(!input.hearing());
    input.step(at(2000), true);
    input.close();
    assert!(!input.hearing());

    let mut audio = Audio::new(Speaker::default(), input);
    audio.input.step(at(3000), true);
    assert!(audio.hearing());
    crate::voice::Speaker::speak(&mut audio, "提示");
    assert!(!audio.hearing(), "the microphone waits while it speaks");
    audio.mute(true);
    assert!(!audio.hearing());
}
