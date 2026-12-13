use super::*;
use crate::voice::{
    engine::{Mode, tests::Fake},
    listen::Transcript,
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
