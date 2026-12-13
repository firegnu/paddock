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
        self.tick(now);
        self.poll(now)
    }
}

#[test]
fn invalid_voiceprint_switches_to_apple_and_speaks_once_across_restarts() {
    let program = engine::tests::fake_program("invalid-asr");
    for first in [true, false] {
        let engine = Engine::open(program.to_str().unwrap(), Mode::Asr);
        let input = Listening::new(Mic::default(), engine);
        let mut audio = Audio::new(Speaker::default(), input);
        let mut reader = Reader::default();
        let start = Instant::now();
        while !audio.input.mic.apple {
            assert!(start.elapsed() < Duration::from_secs(3));
            assert!(audio.poll(&mut reader, "").is_none());
            std::thread::sleep(Duration::from_millis(5));
        }
        if first {
            assert_eq!(audio.speaker.heard, ["声纹文件读不了，请重新录声纹。"]);
        } else {
            assert!(audio.speaker.heard.is_empty());
        }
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
        assert_eq!(child.request(2).len(), 11 * 3200);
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
fn voiceprint_filters_only_filler_phrases_and_never_filters_apple_or_unenrolled_text() {
    for (enrolled, apple, text, filtered) in [
        (Some(true), false, "嗯", true),
        (Some(true), false, "  啊，呃、哦…「唔」！\n", true),
        (Some(true), false, "嗯, ... 啊?!", true),
        (Some(true), false, "嗯，可以。", false),
        (Some(true), false, "那个。", false),
        (Some(true), true, "嗯。", false),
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
            audio.poll_at(&mut reader, "", at(999));
            assert!(!audio.input.mic.open);
            audio.poll_at(&mut reader, "", at(1000));
            assert!(audio.input.mic.open);
        }
        let first = at(1000 + reply_ms.unwrap_or(0));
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
fn process_timeout_retries_once_and_then_routes_new_speech_to_dictation() {
    let (mut input, child, start) = setup();
    input.step(start, true);
    input.step(start + Duration::from_millis(600), false);
    child.request(1);
    input.mic.answer = Some("完整重试。".into());
    assert!(matches!(
        input.step(start + Duration::from_secs(4), false),
        Some(Heard::Words(_))
    ));
    input.step(start + Duration::from_secs(5), false);
    assert_eq!(input.mic.retried.len(), 1);
    assert!(input.mic.apple);
}
