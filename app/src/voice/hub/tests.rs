use super::*;
use crate::{
    agents::Panel,
    voice::{Reader, listen::tests::fake_playback},
};
use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf, time::SystemTime};

struct Fake {
    dir: PathBuf,
    client: Client,
}

impl Fake {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("paddock-hub-{}-{name}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let program = dir.join("corral");
        fs::write(&program, r#"#!/bin/sh
set -eu
cd "$(dirname "$0")"
echo "$1" >> calls
case "$1" in
  ls)
    if test -f missing; then echo '{"agents":[]}'
    elif test -f collision; then echo '{"agents":[{"name":"paddock/voice"}]}'
    else echo '{"agents":[{"name":"paddock/other","instance":"one","labels":{"voice":"hub"}}]}'; fi ;;
  start)
    shift
    printf '%s\n' "$@" >> started
    rm missing
    echo '{"ok":true,"name":"paddock/voice"}' ;;
  status)
    test "$2" = paddock/other
    if test -f busy; then
      rm busy
      echo '{"instance":"one","labels":{"voice":"hub"},"state":"working","capabilities":{"steer":1}}'
    elif test -f question; then
      echo '{"instance":"one","labels":{"voice":"hub"},"state":"idle","state_started":2,"turn_started":1}'
    else echo '{"labels":{"voice":"hub"},"state":"idle","state_started":0}'; fi ;;
  send)
    test "$#" = 3
    if test -f refused; then
      code=$(cat refused)
      rm refused
      echo "{\"ok\":false,\"error\":\"$code\"}"
      exit 7
    fi
    printf '%s|%s\n' "$2" "$3" >> sent
    echo '{"ok":true}' ;;
  *) exit 1 ;;
esac
"#).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).unwrap();
        Self {
            dir,
            client: Client::local(program.to_str().unwrap()),
        }
    }

    fn worker(&self) -> (Worker, mpsc::Receiver<&'static str>) {
        let (tx, rx) = mpsc::channel();
        (
            Worker {
                client: self.client.clone(),
                dir: self.dir.join("voice"),
                cancel: Arc::new(AtomicBool::new(false)),
                notices: tx,
                enabled_at: 0.5,
                reply: ReplyProgress::default(),
            },
            rx,
        )
    }

    fn send(&self, text: Option<&str>) -> Vec<&'static str> {
        let (worker, rx) = self.worker();
        match text {
            Some(text) => worker.batch(std::iter::once(text.to_owned()), &mut |_| {}),
            None => worker.open(),
        }
        rx.try_iter().collect()
    }

    fn read(&self, file: &str) -> String {
        fs::read_to_string(self.dir.join(file)).unwrap_or_default()
    }

    fn mark(&self, file: &str) {
        fs::write(self.dir.join(file), "").unwrap();
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.dir).unwrap();
    }
}

#[test]
fn only_the_voice_label_identifies_a_hub() {
    let mut agent = Agent {
        name: "paddock/voice".into(),
        ..Agent::default()
    };
    assert!(!is_hub(&agent));
    agent.name = "anything".into();
    agent.labels.insert("voice".into(), "hub".into());
    assert!(is_hub(&agent));
    let f = Fake::new("collision");
    f.mark("collision");
    assert!(!f.send(Some("私下的话")).is_empty());
    assert_eq!(f.read("calls"), "ls\n");
}

#[test]
fn starts_only_if_missing_and_restarts_after_an_external_stop() {
    let f = Fake::new("start");
    f.mark("missing");
    assert!(f.send(None).is_empty());
    let expected = format!(
        "paddock/voice\n--cwd\n{}\n--label\nvoice=hub\n--\ncanter\n--yolo\n",
        f.dir.join("voice").display()
    );
    assert_eq!(f.read("started"), expected);
    let rules = f.dir.join("voice/AGENTS.md");
    let canonical = fs::read_to_string(&rules).unwrap();
    assert!(canonical.contains("corral send"));
    let stamp = SystemTime::UNIX_EPOCH;
    fs::File::open(&rules).unwrap().set_modified(stamp).unwrap();
    assert!(f.send(None).is_empty());
    assert_eq!(f.read("started"), expected);
    f.mark("missing");
    assert!(f.send(Some("原话")).is_empty());
    assert_eq!(f.read("started"), expected.repeat(2));
    assert_eq!(fs::metadata(&rules).unwrap().modified().unwrap(), stamp);
    fs::write(&rules, "old").unwrap();
    assert!(f.send(None).is_empty());
    assert_eq!(fs::read_to_string(&rules).unwrap(), canonical);
    assert_eq!(f.read("started"), expected.repeat(2));
    assert_eq!(f.read("sent"), "paddock/other|原话\n");
}

#[test]
fn always_waits_for_idle_and_preserves_the_exact_argument() {
    let f = Fake::new("delivery");
    f.mark("busy");
    assert!(f.send(Some(" 有空吗？ ' $x ")).is_empty());
    assert_eq!(f.read("calls").matches("status").count(), 2);
    assert!(f.send(Some("然后。")).is_empty());
    assert_eq!(
        f.read("sent"),
        "paddock/other| 有空吗？ ' $x \npaddock/other|然后。\n"
    );
    assert!(f.read("started").is_empty());
}

#[test]
fn idle_alone_does_not_release_a_queued_confirmation() {
    let f = Fake::new("question");
    f.mark("busy");
    f.mark("question");
    let (worker, _) = f.worker();
    let mut polls = 0;
    worker.batch(std::iter::once("对".into()), &mut |_| {
        polls += 1;
        if polls == 2 {
            worker.cancel.store(true, Ordering::Relaxed);
        }
    });
    assert!(f.read("sent").is_empty());
    assert_eq!(polls, 2);
}

#[test]
fn a_queued_yes_waits_for_the_question_and_its_echo_even_past_the_timeout() {
    let f = Fake::new("spoken");
    f.mark("question");
    let (mut worker, _) = f.worker();
    let mut reader = Reader::new(worker.enabled_at);
    worker.reply = reader.hub_reply.clone();
    let mut panel = Panel::default();
    let mut agent = Agent {
        name: "paddock/other".into(),
        instance: Some("one".into()),
        state: Some("working".into()),
        turn_started: Some(1.),
        ..Agent::default()
    };
    agent.labels.insert("voice".into(), "hub".into());
    panel.absorb(vec![agent.clone()], None, 1.);
    agent.state = Some("idle".into());
    agent.state_started = Some(2.);
    reader.listed(None, &panel, std::slice::from_ref(&agent), 2.);
    panel.absorb(vec![agent], None, 2.);
    let spell = panel.replies_to_read(2.).pop().unwrap();
    let question = "我跟 demo 说 '继续'，对吗？";
    let mut play = fake_playback();
    let start = Instant::now();
    let clock = std::cell::Cell::new(start);
    let mut step = 0;
    worker
        .deliver(
            "对",
            &mut false,
            &mut |_| {
                assert!(f.read("sent").is_empty());
                step += 1;
                let at = |ms| start + Duration::from_millis(ms);
                match step {
                    1 => {
                        // The sidebar saw the reply after the worker first saw idle.
                        reader.received(
                            None,
                            &panel,
                            &spell,
                            Some(&question.to_owned().into()),
                            2.,
                        );
                        clock.set(at(16_000));
                    }
                    2 => {
                        // Taken, but it was still in the reader's queue until this tick.
                        assert_eq!(
                            play(&mut reader, clock.get(), false).as_deref(),
                            Some(question)
                        );
                        clock.set(at(32_000));
                        assert_eq!(
                            play(&mut reader, clock.get(), false).as_deref(),
                            Some(question)
                        );
                    }
                    3 => {
                        play(&mut reader, clock.get(), true);
                        clock.set(at(32_999));
                        play(&mut reader, clock.get(), false);
                    }
                    4 => {
                        clock.set(at(33_000));
                        play(&mut reader, clock.get(), false);
                    }
                    _ => panic!("still waiting after the question ended"),
                }
            },
            || clock.get(),
        )
        .unwrap();
    assert_eq!(step, 4);
    assert_eq!(f.read("calls").matches("status").count(), 5);
    assert_eq!(f.read("sent"), "paddock/other|对\n");
}

#[test]
fn completion_is_specific_to_the_instance_and_the_idle_spell() {
    let progress = ReplyProgress::default();
    let mut agent = Agent {
        name: "paddock/other".into(),
        instance: Some("one".into()),
        state_started: Some(2.),
        ..Agent::default()
    };
    let previous = Spell::new(&agent);
    progress.queued(&previous);
    progress.started(&previous);
    progress.idle();
    assert!(progress.ready(&previous, Duration::ZERO));
    agent.instance = Some("two".into());
    assert!(!progress.ready(&Spell::new(&agent), Duration::ZERO));
    agent.instance = Some("one".into());
    agent.state_started = Some(3.);
    let current = Spell::new(&agent);
    assert!(!progress.ready(&current, Duration::ZERO));
    progress.queued(&current);
    progress.started(&previous);
    progress.idle();
    assert!(!progress.ready(&current, Duration::from_secs(20)));
    // Stop Speaking clears queued lines. Still wait for audio to return to idle.
    progress.stopped();
    assert!(!progress.ready(&current, Duration::from_secs(20)));
    progress.idle();
    assert!(progress.ready(&current, Duration::ZERO));
}

#[test]
fn an_unreadable_reply_holds_delivery_for_fifteen_seconds() {
    let f = Fake::new("unreadable");
    f.mark("question");
    let (worker, _) = f.worker();
    let start = Instant::now();
    let clock = std::cell::Cell::new(start);
    worker
        .deliver(
            "对",
            &mut false,
            &mut |delay| {
                clock.set(clock.get() + delay);
                assert!(clock.get() <= start + Duration::from_secs(15));
            },
            || clock.get(),
        )
        .unwrap();
    assert_eq!(clock.get() - start, Duration::from_secs(15));
    assert_eq!(f.read("sent"), "paddock/other|对\n");
}

#[test]
fn rules_require_a_fresh_confirmation_from_the_user_and_no_force() {
    for rule in [
        "别的 agent",
        "不算用户确认",
        "告诉用户",
        "不加 `--force`",
        "隔了很久",
        "说了别的",
        "重新问",
    ] {
        assert!(RULES.contains(rule), "{rule}");
    }
}

#[test]
fn a_draft_is_announced_once_and_not_resent() {
    let f = Fake::new("draft");
    fs::write(f.dir.join("refused"), "draft_not_submitted").unwrap();
    assert_eq!(
        f.send(Some("原话")),
        ["这句话留在大主控输入框里，会跟下一句一起送出"]
    );
    assert_eq!(f.read("calls").matches("send").count(), 1);
    assert!(f.read("sent").is_empty());
}

#[test]
fn retries_not_idle_but_does_not_override_a_pause_or_resend_uncertain_text() {
    let f = Fake::new("refused");
    for (code, reason) in [
        ("not_idle", "空下来"),
        ("not_delivered", "无法确认"),
        ("paused", "暂停"),
    ] {
        fs::write(f.dir.join("refused"), code).unwrap();
        let notices = f.send(Some(code));
        assert_eq!(notices.len(), 1);
        assert!(notices[0].contains(reason));
    }
    assert_eq!(f.read("sent"), "paddock/other|not_idle\n");
}

#[test]
fn retries_after_recent_input_in_order_and_warns_only_once_per_batch() {
    let f = Fake::new("human");
    let (worker, rx) = f.worker();
    let refuse = || fs::write(f.dir.join("refused"), "human_active").unwrap();
    let mut delays = Vec::new();
    refuse();
    let lines = ["第一句", "第二句"].into_iter().map(|line| {
        if line == "第二句" {
            refuse();
        }
        line.to_owned()
    });
    worker.batch(lines, &mut |delay| delays.push(delay));
    assert_eq!(delays, [Duration::from_secs(30); 2]);
    assert_eq!(
        rx.try_iter().collect::<Vec<_>>(),
        ["刚才有人操作了大主控，等三十秒再送。"]
    );
    assert_eq!(
        f.read("sent"),
        "paddock/other|第一句\npaddock/other|第二句\n"
    );
    refuse();
    worker.batch(std::iter::once("新一批".to_owned()), &mut |delay| {
        assert_eq!(delay, Duration::from_secs(30));
        worker.cancel.store(true, Ordering::Relaxed);
    });
    assert_eq!(rx.try_iter().count(), 1);
    assert!(!f.read("sent").contains("新一批"));
}
