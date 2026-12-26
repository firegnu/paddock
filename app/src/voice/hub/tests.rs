use super::*;
use crate::{
    agents::Panel,
    voice::{
        Reader,
        listen::tests::{across_playback, fake_playback},
        tests::Fake as FakeSpeaker,
    },
};
use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf, time::SystemTime};

fn transcript(text: &str, first: Instant) -> Transcript {
    Transcript {
        text: text.into(),
        first,
    }
}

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
    elif test -f collision; then echo '{"agents":[{"name":"voice/hub"}]}'
    else echo '{"agents":[{"name":"paddock/other","instance":"one","labels":{"voice":"hub"}}]}'; fi ;;
  start)
    shift
    printf '%s\n' "$@" >> started
    rm missing
    echo '{"ok":true,"name":"voice/hub"}' ;;
  status)
    test "$2" = paddock/other
    if test -f busy; then
      rm busy
      echo '{"instance":"one","labels":{"voice":"hub"},"state":"working","capabilities":{"steer":1}}'
    elif test -f question; then
      echo '{"instance":"one","labels":{"voice":"hub"},"state":"idle","state_started":2,"turn_started":1}'
    elif test -f failed; then
      echo '{"instance":"one","labels":{"voice":"hub"},"state":"idle","last_event":"StopFailure","state_started":2,"turn_started":1}'
    elif test -f fresh; then
      echo '{"instance":"one","labels":{"voice":"hub"},"state":"idle","state_started":2}'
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
            Some(text) => worker.batch(
                std::iter::once(transcript(text, Instant::now())),
                &mut |_| {},
            ),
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
fn failed_hub_does_not_read_an_old_answer_or_wait_for_playback() {
    let f = Fake::new("failed");
    f.mark("failed");
    let (mut worker, _) = f.worker();
    let mut reader = Reader::new(worker.enabled_at);
    worker.reply = reader.hub_reply.clone();
    let mut panel = Panel::default();
    let agents = f.client.collect().unwrap();
    reader.listed(None, &panel, &agents, 2.);
    panel.absorb(agents, None, 2.);
    let spell = panel.replies_to_read(2.).pop().unwrap();
    reader.received(
        None,
        &panel,
        &spell,
        Some(&"Old answer".to_owned().into()),
        2.,
    );
    let mut speaker = FakeSpeaker::default();
    reader.poll(&mut speaker, "");
    assert!(speaker.heard.is_empty());
    worker.batch(
        std::iter::once(transcript("再试", Instant::now())),
        &mut |_| panic!("unexpected wait for playback"),
    );
    assert!(f.read("sent").ends_with("再试\n"));
}

#[test]
fn only_the_voice_label_identifies_a_hub() {
    let mut agent = Agent {
        name: NAME.into(),
        ..Agent::default()
    };
    assert_eq!(Panel::default().group(&agent), "voice");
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
        "voice/hub\n--cwd\n{}\n--label\nvoice=hub\n--\ncanter\n--yolo\n",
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
    worker.batch(
        std::iter::once(transcript("对", Instant::now())),
        &mut |_| {
            polls += 1;
            if polls == 2 {
                worker.cancel.store(true, Ordering::Relaxed);
            }
        },
    );
    assert!(f.read("sent").is_empty());
    assert_eq!(polls, 2);
}

fn pending_question(worker: &mut Worker) -> (Reader, Panel, Spell) {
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
    (reader, panel, spell)
}

#[test]
fn a_queued_yes_waits_for_the_question_and_its_echo_even_past_the_timeout() {
    let f = Fake::new("spoken");
    f.mark("question");
    let (mut worker, _) = f.worker();
    let (mut reader, panel, spell) = pending_question(&mut worker);
    let question = "我跟 demo 说 '继续'，对吗？";
    let mut play = fake_playback();
    let start = Instant::now();
    let clock = std::cell::Cell::new(start);
    let mut step = 0;
    worker
        .deliver(
            &transcript("对", start),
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
    assert_eq!(f.read("sent"), "paddock/other|（问题念完前听到的）对\n");
}

#[test]
fn a_new_hub_with_no_turn_receives_the_first_words_immediately_unmarked() {
    let f = Fake::new("first-words");
    f.mark("fresh");
    let (worker, _) = f.worker();
    worker.batch(
        std::iter::once(transcript("对", Instant::now())),
        &mut |_| panic!("nothing to read"),
    );
    assert_eq!(f.read("sent"), "paddock/other|对\n");
}

#[test]
fn blank_or_stopped_before_receipt_releases_the_turn_immediately_but_marks_it() {
    for stopped in [false, true] {
        let f = Fake::new("no-text");
        f.mark("question");
        let (mut worker, _) = f.worker();
        let (mut reader, panel, spell) = pending_question(&mut worker);
        let text = if stopped {
            reader.stop(&mut FakeSpeaker::default());
            "迟来的问题？"
        } else {
            " \n　"
        };
        reader.received(None, &panel, &spell, Some(&text.to_owned().into()), 2.);
        assert!(reader.queue.is_empty());
        worker.batch(
            std::iter::once(transcript("对", Instant::now())),
            &mut |_| panic!("nothing left to read"),
        );
        assert_eq!(f.read("sent"), "paddock/other|（问题念完前听到的）对\n");
    }
}

#[test]
fn skipping_a_queued_or_playing_question_marks_even_words_heard_after_the_stop() {
    for playing in [false, true] {
        let f = Fake::new("skipped");
        f.mark("question");
        let (mut worker, _) = f.worker();
        let (mut reader, panel, spell) = pending_question(&mut worker);
        reader.received(None, &panel, &spell, Some(&"对吗？".to_owned().into()), 2.);
        let mut speaker = FakeSpeaker::default();
        if playing {
            reader.poll(&mut speaker, "");
        }
        reader.stop(&mut speaker);
        let start = Instant::now();
        let end = start + Duration::from_secs(1);
        worker.reply.idle(end);
        let lines = [
            transcript("对", start),
            transcript(" 好 ", end + Duration::from_secs(1)),
        ];
        worker.batch(lines.into_iter(), &mut |_| panic!("already stopped"));
        assert_eq!(
            f.read("sent"),
            "paddock/other|（问题念完前听到的）对\npaddock/other|（问题念完前听到的） 好 \n"
        );
        assert_eq!(worker.reply.0.lock().unwrap().last_end, Some(end));
    }
}

#[test]
fn a_turn_started_before_voice_never_waits_and_unspoken_questions_are_marked() {
    let start = Instant::now();
    // Voice opened either after the hub became idle or midway through its turn.
    for enabled_at in [3., 1.5] {
        let f = Fake::new("old-question");
        f.mark("question");
        let (mut worker, _) = f.worker();
        worker.enabled_at = enabled_at;
        worker.batch(std::iter::once(transcript("对", start)), &mut |_| {
            panic!("old turn")
        });
        assert_eq!(f.read("sent"), "paddock/other|（问题念完前听到的）对\n");
    }
}

#[test]
fn only_words_started_strictly_before_the_end_of_the_echo_are_marked() {
    let f = Fake::new("boundary");
    f.mark("question");
    let (worker, _) = f.worker();
    let start = Instant::now();
    let end = start + Duration::from_secs(5);
    for (since, finished) in [(1., start), (2., end)] {
        let spell = Spell::new(&Agent {
            name: "paddock/other".into(),
            instance: Some("one".into()),
            state_started: Some(since),
            ..Agent::default()
        });
        worker.reply.queued(&spell);
        worker.reply.started(&spell);
        worker.reply.idle(finished);
    }
    // Later idle ticks must not move the boundary.
    worker.reply.idle(end + Duration::from_secs(2));
    let lines = [
        transcript("对", end - Duration::from_millis(1)),
        transcript("正好", end),
        transcript(" 对。 ", end + Duration::from_millis(1)),
    ];
    worker.batch(lines.into_iter(), &mut |_| panic!("already read"));
    assert_eq!(
        f.read("sent"),
        "paddock/other|（问题念完前听到的）对\npaddock/other|正好\npaddock/other| 对。 \n"
    );
}

#[test]
fn words_spanning_playback_keep_the_first_timestamp_and_exact_text_on_retry() {
    let f = Fake::new("spanning");
    let (mut worker, _) = f.worker();
    let mut reader = Reader::new(worker.enabled_at);
    worker.reply = reader.hub_reply.clone();
    let line = across_playback(&mut reader, Instant::now());
    fs::write(f.dir.join("refused"), "not_idle").unwrap();
    worker.batch(std::iter::once(line), &mut |_| {});
    assert_eq!(f.read("calls").matches("send").count(), 2);
    assert_eq!(
        f.read("sent"),
        "paddock/other|（问题念完前听到的） 对，再等等。 \n"
    );
}

#[test]
fn completion_is_specific_to_the_instance_and_the_idle_spell() {
    let progress = ReplyProgress::default();
    let line = transcript("对", Instant::now());
    let ready = |spell: &Spell, elapsed| {
        progress
            .message(&line, spell, Some(1.), 0.5, elapsed)
            .is_some()
    };
    let mut agent = Agent {
        name: "paddock/other".into(),
        instance: Some("one".into()),
        state_started: Some(2.),
        ..Agent::default()
    };
    let previous = Spell::new(&agent);
    progress.queued(&previous);
    progress.started(&previous);
    progress.idle(Instant::now());
    assert!(ready(&previous, Duration::ZERO));
    agent.instance = Some("two".into());
    assert!(!ready(&Spell::new(&agent), Duration::ZERO));
    agent.instance = Some("one".into());
    agent.state_started = Some(3.);
    let current = Spell::new(&agent);
    assert!(!ready(&current, Duration::ZERO));
    progress.queued(&current);
    progress.started(&previous);
    progress.idle(Instant::now());
    assert!(!ready(&current, Duration::from_secs(20)));
    // Stop Speaking clears queued lines. Still wait for audio to return to idle.
    progress.stopped();
    assert!(!ready(&current, Duration::from_secs(20)));
    progress.idle(Instant::now());
    assert!(ready(&current, Duration::ZERO));
}

#[test]
fn an_unreadable_reply_holds_delivery_for_fifteen_seconds() {
    for listed in [false, true] {
        let f = Fake::new("unreadable");
        f.mark("question");
        let (mut worker, _) = f.worker();
        worker.enabled_at = 1.;
        if listed {
            let (mut reader, panel, spell) = pending_question(&mut worker);
            reader.received(None, &panel, &spell, None, 2.);
        }
        let start = Instant::now();
        let clock = std::cell::Cell::new(start);
        worker
            .deliver(
                &transcript("对", start),
                &mut false,
                &mut |delay| {
                    clock.set(clock.get() + delay);
                    assert!(clock.get() <= start + Duration::from_secs(15));
                },
                || clock.get(),
            )
            .unwrap();
        assert_eq!(clock.get() - start, Duration::from_secs(15));
        assert_eq!(f.read("sent"), "paddock/other|（问题念完前听到的）对\n");
    }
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
        "（问题念完前听到的）",
        "绝不算对你上一个问题的确认",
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
        transcript(line, Instant::now())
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
    worker.batch(
        std::iter::once(transcript("新一批", Instant::now())),
        &mut |delay| {
            assert_eq!(delay, Duration::from_secs(30));
            worker.cancel.store(true, Ordering::Relaxed);
        },
    );
    assert_eq!(rx.try_iter().count(), 1);
    assert!(!f.read("sent").contains("新一批"));
}

#[test]
fn failed_audio_marks_only_a_playing_reply_unheard_after_the_echo() {
    let progress = ReplyProgress::default();
    let spell = Spell::new(&Agent::default());
    let end = Instant::now();
    let line = transcript("可以", end + Duration::from_secs(1));
    let message = || progress.message(&line, &spell, Some(1.), 0.5, Duration::ZERO);
    progress.queued(&spell);
    progress.playback_failed();
    progress.idle(end);
    assert!(message().is_none());
    progress.started(&spell);
    progress.playback_failed();
    assert!(message().is_none());
    progress.idle(end);
    assert_eq!(message().as_deref(), Some("（问题念完前听到的）可以"));
}

#[test]
fn a_failure_during_the_next_line_cannot_undo_a_completed_hub_reply() {
    for another_line in [false, true] {
        let mut reader = Reader::default();
        let spell = Spell::new(&Agent::default());
        reader.hub_reply.queued(&spell);
        reader
            .queue
            .push_back(crate::voice::Line::Hub(spell.clone(), "确认吗".into()));
        let start = Instant::now();
        crate::voice::listen::tests::fail_audio(&mut reader, another_line, start);
        let line = transcript("可以", start + Duration::from_secs(2));
        let message = reader
            .hub_reply
            .message(&line, &spell, Some(1.), 0.5, Duration::ZERO)
            .unwrap();
        assert_eq!(
            message,
            if another_line {
                "可以"
            } else {
                "（问题念完前听到的）可以"
            }
        );
    }
}

/// P5-206: what the Overview shows as thinking begins as the words go to the hub and ends with its
/// reply, or without one.
#[test]
fn the_hub_thinks_until_its_reply_is_heard_or_it_stops_without_one() {
    let hub = |since: f64, status: Status| {
        let agent = Agent {
            state_started: Some(since),
            ..Agent::default()
        };
        Some((Spell::new(&agent), status))
    };
    let spell = |since: f64| hub(since, Status::Idle).unwrap().0;
    let start = Instant::now();
    let at = |seconds: u64| start + Duration::from_secs(seconds);
    // Told, delivered to a hub that idled since 1, and at work.
    let told = || {
        let progress = ReplyProgress::default();
        assert!(!progress.thinking(hub(1., Status::Idle), false, at(0)));
        progress.asked(None);
        assert!(progress.thinking(hub(1., Status::Idle), false, at(0)));
        progress.asked(Some(spell(1.)));
        // Not seen at work yet.
        assert!(progress.thinking(hub(1., Status::Idle), false, at(1)));
        progress
    };
    let worked = || {
        let progress = told();
        for minute in 0..10 {
            assert!(progress.thinking(hub(2., Status::Working), false, at(2 + 60 * minute)));
        }
        progress
    };
    let done = at(545);

    // The reply is read, waits for its turn and is synthesized; then it is heard.
    let progress = worked();
    progress.awaiting_text(&spell(3.));
    assert!(progress.thinking(hub(3., Status::Idle), false, done));
    progress.queued(&spell(3.));
    assert!(progress.thinking(hub(3., Status::Idle), true, at(700)));
    progress.started(&spell(3.));
    assert!(progress.thinking(hub(3., Status::Idle), false, at(701)));
    assert!(!progress.thinking(hub(3., Status::Idle), true, at(702)));
    assert!(!progress.thinking(hub(3., Status::Idle), false, at(703)));

    // Its text never comes, or there is none.
    let progress = worked();
    progress.awaiting_text(&spell(3.));
    assert!(progress.thinking(hub(3., Status::Idle), false, done));
    assert!(!progress.thinking(hub(3., Status::Idle), false, at(560)));
    let progress = worked();
    progress.awaiting_text(&spell(3.));
    progress.blank(&spell(3.));
    assert!(!progress.thinking(hub(3., Status::Idle), false, done));
    // Skipped with ⌥⌘S before it was heard.
    let progress = worked();
    progress.queued(&spell(3.));
    progress.stopped();
    assert!(!progress.thinking(hub(3., Status::Idle), false, done));

    // It stops with nothing to read, asks, fails, is paused or is gone.
    for status in [
        Status::Idle,
        Status::Waiting,
        Status::Failed,
        Status::Error,
        Status::Paused,
        Status::Exited,
    ] {
        assert!(!worked().thinking(hub(3., status), false, done));
    }
    assert!(!worked().thinking(None, false, done));
    // Without a word for long it does not look like thinking; it may go on.
    let progress = worked();
    assert!(!progress.thinking(hub(2., Status::Stalled), false, done));
    assert!(progress.thinking(hub(2., Status::Working), false, done));

    // Never delivered, or nothing came of it.
    let progress = told();
    progress.refused();
    assert!(!progress.thinking(hub(1., Status::Idle), false, at(1)));
    assert!(!told().thinking(hub(1., Status::Idle), false, at(20)));
    // A whole turn between two looks at it.
    let progress = told();
    progress.queued(&spell(3.));
    assert!(progress.thinking(hub(3., Status::Idle), false, at(2)));
    assert!(!told().thinking(hub(3., Status::Idle), false, at(2)));
}
