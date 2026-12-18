use super::*;
use crate::voice::engine::{Mode, tests::Fake};
use std::time::Duration;

#[derive(Default)]
struct Apple(Option<String>);
impl Speaker for Apple {
    fn speak(&mut self, text: &str) {
        assert!(self.0.is_none());
        self.0 = Some(text.to_owned());
    }
    fn speaking(&self) -> bool {
        self.0.is_some()
    }
    fn stop(&mut self) {
        self.0 = None;
    }
}

#[derive(Default)]
struct Queue {
    pending: usize,
    started: bool,
    refuse: bool,
}
impl Player for Queue {
    fn push(&mut self, _: &[u8]) -> bool {
        self.pending += 1;
        !self.refuse
    }
    fn audible(&self) -> bool {
        self.started
    }
    fn drained(&self) -> bool {
        self.pending == 0
    }
    fn stop(&mut self) {
        *self = Self::default();
    }
}

fn setup() -> (Output<Apple, Queue>, Fake) {
    let (engine, child) = Fake::new(Mode::Tts);
    (
        Output::new(Apple::default(), Queue::default(), engine),
        child,
    )
}

#[test]
fn uses_apple_until_ready_then_waits_for_both_done_and_played_back() {
    let (mut output, child) = setup();
    output.speak("加载");
    assert_eq!(output.apple.0.as_deref(), Some("加载"));
    child.ready();
    output.tick(Instant::now());
    output.stop();
    output.speak("本机");
    assert!(output.apple.0.is_none());
    assert_eq!(child.request(1), "本机".as_bytes());
    child.block(1);
    output.tick(Instant::now());
    assert_eq!(output.player.pending, 1);
    output.player.pending = 0;
    output.tick(Instant::now());
    assert!(output.speaking());
    child.block(1);
    child.done(1, "");
    output.tick(Instant::now());
    assert!(output.speaking() && !output.finished());
    output.player.pending = 0;
    output.tick(Instant::now());
    assert!(!output.speaking() && output.finished());
}

#[test]
fn failure_before_sound_hands_off_the_whole_reply_after_sound_skips_it() {
    for audible in [false, true] {
        let (mut output, child) = setup();
        child.ready();
        output.tick(Instant::now());
        output.speak("请确认");
        child.request(1);
        child.block(1);
        output.tick(Instant::now());
        output.player.started = audible;
        child.fail(1);
        assert_eq!(output.tick(Instant::now()), audible);
        assert_eq!(output.player.pending, 0);
        assert_eq!(output.apple.0.as_deref(), (!audible).then_some("请确认"));
        output.stop();
        output.speak("再试");
        assert_eq!(child.request(2), "再试".as_bytes());
    }
}

#[test]
fn first_block_timeout_disables_only_local_playback() {
    let (mut output, child) = setup();
    child.ready();
    output.tick(Instant::now());
    output.speak("别漏掉");
    assert!(!output.tick(Instant::now() + Duration::from_secs(3)));
    assert_eq!(output.apple.0.as_deref(), Some("别漏掉"));
    output.stop();
    output.speak("下一条");
    assert_eq!(output.apple.0.as_deref(), Some("下一条"));
}

#[test]
fn stop_flushes_buffers_and_uses_apple_during_cancellation() {
    let (mut output, child) = setup();
    child.ready();
    output.tick(Instant::now());
    output.speak("停");
    child.request(1);
    child.block(1);
    output.tick(Instant::now());
    assert_eq!(output.player.pending, 1);
    output.stop();
    child.cancelled(1);
    child.block(1);
    output.tick(Instant::now());
    assert!(!output.speaking());
    assert_eq!(output.player.pending, 0);
    output.speak("下一条");
    assert_eq!(output.apple.0.as_deref(), Some("下一条"));
    child.quiet();
    child.done(1, "");
    output.tick(Instant::now());
    output.stop();
    output.speak("第三条");
    child.request(2);
    child.block(1);
    child.done(1, "");
    output.tick(Instant::now());
    assert_eq!(output.player.pending, 0);
    assert!(output.speaking());
}

#[test]
fn long_reply_waits_for_each_done_and_plays_as_one() {
    let (mut output, child) = setup();
    child.ready();
    output.tick(Instant::now());
    let text = "首先。".to_owned() + &"继续！".repeat(510) + &"长".repeat(1400);
    output.speak(&text);
    let mut sent = String::new();
    for id in 1.. {
        let part = String::from_utf8(child.request(id)).unwrap();
        if id == 1 {
            assert!(part.ends_with('！'));
        }
        assert!((1..=4096).contains(&part.len()));
        sent += &part;
        child.block(id);
        output.tick(Instant::now());
        child.quiet();
        child.done(id, "");
        output.tick(Instant::now());
        assert!(output.speaking() && !output.finished());
        if sent.len() >= text.len() {
            break;
        }
    }
    assert_eq!(sent, text);
    output.player.pending = 0;
    output.tick(Instant::now());
    assert!(output.finished());
}

#[test]
fn apple_handoff_respects_the_original_start_deadline_even_during_cancel() {
    for cancelling in [false, true] {
        let (mut output, child) = setup();
        child.ready();
        output.tick(Instant::now());
        output.speak("第一条");
        if cancelling {
            output.stop();
            output.speak("正在取消时的新回复");
        } else {
            child.fail(1);
            output.tick(Instant::now());
        }
        let now = Instant::now();
        let pending = output.apple.0.take();
        assert!(pending.is_some());
        assert!(!output.tick(now + Duration::from_secs(9)));
        assert!(output.speaking());
        assert!(output.tick(now + Duration::from_secs(10)));
        assert!(output.finished() && !output.speaking());
    }
}

fn log_dir(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "paddock-output-log-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ))
}

fn logged() -> (Output<Apple, Queue>, Fake, std::path::PathBuf) {
    let log = log_dir("speak").join("voice.log");
    let (engine, child) = Fake::logged(Mode::Tts, log.clone());
    let output = Output::new(Apple::default(), Queue::default(), engine);
    (output, child, log)
}

fn events(log: &std::path::Path) -> Vec<String> {
    std::fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .map(|line| line.split_once(' ').unwrap().1.to_owned())
        .collect()
}

#[test]
fn each_reply_that_misses_the_local_voice_says_why() {
    let (mut output, child, log) = logged();
    output.speak("加载");
    output.stop();
    output.speak("  ");
    output.stop();
    child.ready();
    output.tick(Instant::now());
    for audible in [false, true] {
        output.speak("请确认");
        let id = if audible { 2 } else { 1 };
        child.request(id);
        child.block(id);
        output.tick(Instant::now());
        output.player.started = audible;
        child.fail(id);
        output.tick(Instant::now());
        output.stop();
    }
    output.speak("停");
    child.request(3);
    output.stop();
    child.cancelled(3);
    output.speak("取消中");
    output.stop();
    child.done(3, "");
    output.tick(Instant::now());
    output.player.refuse = true;
    output.speak("放不出");
    child.request(4);
    child.block(4);
    output.tick(Instant::now());
    output.stop();
    child.cancelled(4);
    child.done(4, "");
    output.tick(Instant::now());
    output.player.refuse = false;
    output.speak("超时");
    child.request(5);
    output.tick(Instant::now() + Duration::from_secs(3));
    output.stop();
    output.speak("之后");
    assert_eq!(
        events(&log),
        [
            "SPEAK_APPLE reason=starting",
            "SPEAK_FAILED reason=inference then=apple",
            "SPEAK_FAILED reason=inference then=skip",
            "SPEAK_APPLE reason=busy",
            "SPEAK_FAILED reason=player then=apple",
            "DOWN side=tts speaker=serena stage=request reason=timeout",
            "SPEAK_FAILED reason=timeout then=apple",
            "SPEAK_APPLE reason=down",
        ]
    );
    let _ = std::fs::remove_dir_all(log.parent().unwrap());
}

#[test]
fn without_a_configured_engine_speech_writes_no_log() {
    let log = log_dir("off").join("voice.log");
    let engine = crate::voice::engine::Engine::open_logged("", Mode::Tts, Some(log.clone()));
    let mut output = Output::new(Apple::default(), Queue::default(), engine);
    output.speak("苹果");
    assert_eq!(output.apple.0.as_deref(), Some("苹果"));
    output.tick(Instant::now());
    assert!(!log.parent().unwrap().exists());
}
