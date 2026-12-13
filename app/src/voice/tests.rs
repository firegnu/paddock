use super::*;
use std::time::Instant;
use std::{fs, os::unix::fs::PermissionsExt};

#[test]
fn separate_main_windows_have_one_speaker_and_can_stop_it_from_either() {
    let path = std::env::temp_dir().join(format!("paddock-voice-{}.lock", std::process::id()));
    let mut first = Playback::open(&path).unwrap();
    let mut second = Playback::open(&path).unwrap();
    assert!(first.acquire());
    assert!(!second.acquire());
    assert!(!first.stopped());
    second.stop();
    assert!(first.stopped());
    assert!(!first.stopped());
    drop(first);
    assert!(second.acquire());
    assert_eq!(fs::metadata(&path).unwrap().len(), 0);
    fs::remove_file(path).unwrap();
}

#[test]
fn canter_gets_one_prompt_and_the_reply_on_stdin_in_an_empty_directory() {
    let program = std::env::temp_dir().join(format!("fake canter-{}", std::process::id()));
    fs::write(
        &program,
        r#"#!/bin/sh
set -eu
test "$#" = 4
test "$1 $2 $3" = "exec --tag purpose=paddock-voice"
case "$4" in *编号*仓库名*问题*选项*选项比较多，请看屏幕*) ;; *) exit 1 ;; esac
case "$PWD" in */paddock-voice-*) ;; *) exit 1 ;; esac
test -z "$(ls -A)"
test "$(cat)" = 'P5-205a
$(echo 你好) --yolo'
echo 警告 >&2
echo '  摘要。  '
"#,
    )
    .unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).unwrap();
    let command =
        DEFAULT_COMMAND.replacen("canter", &shell_words::quote(program.to_str().unwrap()), 1);
    let result = summarize(
        &command,
        "P5-205a\n$(echo 你好) --yolo".into(),
        Duration::from_secs(5),
        &AtomicBool::new(false),
    );
    fs::remove_file(program).unwrap();
    assert_eq!(result.as_deref(), Some("摘要。"));
}

#[derive(Default)]
pub(super) struct Fake {
    pub(super) heard: Vec<String>,
    busy: bool,
}

impl Speaker for Fake {
    fn speak(&mut self, text: &str) {
        assert!(!self.busy, "interrupted speech");
        self.heard.push(text.to_owned());
        self.busy = true;
    }

    fn speaking(&self) -> bool {
        self.busy
    }

    fn stop(&mut self) {
        self.busy = false;
    }
}

fn controller(name: &str, state: &str, since: f64) -> Agent {
    let mut a = Agent {
        name: name.into(),
        state: Some(state.into()),
        state_started: Some(since),
        ..Agent::default()
    };
    a.labels.insert("role".into(), "controller".into());
    a
}

fn hub_agent(state: &str, since: f64) -> Agent {
    let mut agent = controller("demo/operator", state, since);
    agent.labels.clear();
    agent.labels.insert("voice".into(), "hub".into());
    agent
}

#[test]
fn a_stuck_starting_hub_gets_one_trust_prompt() {
    let mut reader = Reader::default();
    let mut speaker = Fake::default();
    let mut panel = Panel::default();
    let a = hub_agent("starting", 1.);
    for now in [1., 2., 9., 10.] {
        reader.listed(None, &panel, std::slice::from_ref(&a), now);
        panel.absorb(vec![a.clone()], None, now);
        reader.poll(&mut speaker, "");
        speaker.busy = false;
        if now < 5. {
            assert!(speaker.heard.is_empty());
        }
    }
    assert_eq!(speaker.heard, ["大主控在等你确认信任目录，要到屏幕上处理"]);
}

#[test]
fn a_hub_started_after_enabling_can_reply_before_its_first_poll() {
    let mut reader = Reader::new(5.);
    let mut speaker = Fake::default();
    for turn in [4., 6.] {
        let mut panel = Panel::default();
        let mut hub = hub_agent("idle", turn + 0.5);
        hub.turn_started = Some(turn);
        reader.listed(None, &panel, std::slice::from_ref(&hub), 7.);
        panel.absorb(vec![hub], None, 7.);
        let spell = panel.replies_to_read(7.).pop().unwrap();
        let reply = format!("收到 {turn}").into();
        reader.received(None, &panel, &spell, Some(&reply), 7.);
        reader.poll(&mut speaker, "");
        speaker.busy = false;
    }
    assert_eq!(speaker.heard, ["收到 6"]);
}

#[test]
fn blank_hub_replies_do_not_start_speech() {
    for text in ["", " \n\t　"] {
        let mut reader = Reader::default();
        let mut speaker = Fake::default();
        let mut panel = Panel::default();
        panel.absorb(vec![hub_agent("working", 1.)], None, 1.);
        let agents = vec![hub_agent("idle", 2.)];
        reader.listed(None, &panel, &agents, 2.);
        panel.absorb(agents, None, 2.);
        let spell = panel.replies_to_read(2.).pop().unwrap();
        reader.received(None, &panel, &spell, Some(&text.to_owned().into()), 2.);
        reader.poll(&mut speaker, "");
        assert!(speaker.heard.is_empty());
        assert!(reader.summary.is_none());
    }
}

#[test]
fn hub_reply_is_read_verbatim_once_without_a_summary() {
    let mut reader = Reader::default();
    let mut speaker = Fake::default();
    let mut panel = Panel::default();
    panel.absorb(vec![hub_agent("working", 1.)], None, 1.);
    let agents = vec![hub_agent("idle", 2.)];
    reader.listed(None, &panel, &agents, 2.);
    panel.absorb(agents, None, 2.);
    let spell = panel.replies_to_read(2.).pop().unwrap();
    let line = "我跟 demo 说 '继续 P1-6'，对吗？";
    let reply = line.to_owned().into();
    for _ in 0..2 {
        reader.received(None, &panel, &spell, Some(&reply), 2.);
        reader.poll(&mut speaker, "");
        speaker.busy = false;
        assert!(reader.summary.is_none());
    }
    assert_eq!(speaker.heard, [line]);
}

#[test]
fn only_new_controller_waits_ask_to_go_to_the_screen() {
    let mut reader = Reader::default();
    let mut speaker = Fake::default();
    let mut panel = Panel::default();
    let old = controller("old/main", "blocked", 1.);
    let mut before = vec![old.clone()];
    before.extend(
        ["demo/control", "worker/main", "paused/main", "bad/main"]
            .map(|name| controller(name, "working", 1.)),
    );
    panel.absorb(before, None, 1.);
    let mut worker = controller("worker/main", "blocked", 2.);
    worker.labels.clear();
    let mut paused = controller("paused/main", "blocked", 2.);
    paused.paused = true;
    let mut bad = controller("bad/main", "blocked", 2.);
    bad.error = Some("failed".into());
    let after = [
        old,
        worker,
        paused,
        bad,
        controller("demo/control", "blocked", 2.),
    ];
    reader.listed(None, &panel, &after, 2.);
    reader.poll(&mut speaker, "");
    assert_eq!(speaker.heard, ["demo 主控在等你批准，要到屏幕上处理"]);
}

#[test]
fn windows_share_one_fifo_and_stop_drops_the_rest_without_replaying() {
    let mut reader = Reader::default();
    let mut speaker = Fake::default();
    let mut panel = Panel::default();
    panel.absorb(vec![controller("demo/main", "working", 1.)], None, 1.);
    let waiting = [controller("demo/main", "blocked", 2.)];
    for machine in [None, None, Some("office"), Some("lab")] {
        reader.listed(machine, &panel, &waiting, 2.);
        reader.poll(&mut speaker, "");
    }
    assert_eq!(speaker.heard, ["demo 主控在等你批准，要到屏幕上处理"]);
    speaker.busy = false;
    reader.poll(&mut speaker, "");
    assert_eq!(
        speaker.heard[1],
        "office 的 demo 主控在等你批准，要到屏幕上处理"
    );
    reader.stop(&mut speaker);
    assert!(!speaker.busy);
    reader.listed(Some("lab"), &panel, &waiting, 2.);
    reader.poll(&mut speaker, "");
    assert_eq!(speaker.heard.len(), 2);
    reader.listed(None, &panel, &[controller("demo/main", "blocked", 3.)], 3.);
    reader.poll(&mut speaker, "");
    assert_eq!(speaker.heard.len(), 3);
}

fn listen(reader: &mut Reader, speaker: &mut Fake, command: &str) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !speaker.busy {
        reader.poll(speaker, command);
        assert!(Instant::now() < deadline, "nothing spoken");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn current_replies_only_even_when_open_in_two_windows_and_already_read() {
    let mut reader = Reader::default();
    let mut speaker = Fake::default();
    let mut panel = Panel::default();
    let mut worker = controller("worker/main", "idle", 2.);
    worker.labels.clear();
    let old = controller("old/main", "idle", 1.);
    let mut quick = controller("quick/main", "idle", 1.);
    quick.turn_started = Some(1.);
    let before = vec![
        old.clone(),
        quick.clone(),
        controller("worker/main", "working", 1.),
        controller("demo/main", "working", 1.),
    ];
    panel.absorb(before, None, 1.);
    quick.turn_started = Some(2.);
    quick.state_started = Some(3.);
    let after = vec![old, worker, quick, controller("demo/main", "idle", 3.)];
    for _ in 0..2 {
        reader.listed(Some("office"), &panel, &after, 3.);
    }
    panel.absorb(after, Some("demo/main"), 3.);
    assert!(!panel.unread.contains("demo/main"));
    let spells = panel.replies_to_read(3.);
    for name in [
        "old/main",
        "worker/main",
        "demo/main",
        "demo/main",
        "quick/main",
    ] {
        let spell = spells.iter().find(|s| s.name == name).unwrap();
        let reply = name.to_owned().into();
        reader.received(Some("office"), &panel, spell, Some(&reply), 3.);
    }
    let command = r#"sh -c 'printf "摘要 %s" "$(cat)"'"#;
    listen(&mut reader, &mut speaker, command);
    assert_eq!(speaker.heard, ["office 的 demo 主控：摘要 demo/main"]);
    reader.poll(&mut speaker, command);
    speaker.busy = false;
    listen(&mut reader, &mut speaker, command);
    assert_eq!(speaker.heard[1], "office 的 quick 主控：摘要 quick/main");
}

fn replied(reader: &mut Reader, since: f64) {
    let mut panel = Panel::default();
    panel.absorb(vec![controller("demo/main", "working", 1.)], None, 1.);
    let agents = vec![controller("demo/main", "idle", since)];
    reader.listed(None, &panel, &agents, since);
    panel.absorb(agents, None, since);
    let spell = panel.replies_to_read(since).pop().unwrap();
    let reply = "不能直接念的原文".to_owned().into();
    reader.received(None, &panel, &spell, Some(&reply), since);
}

#[test]
fn a_poll_after_enabling_cannot_replay_an_earlier_spell_or_earlier_text() {
    let mut reader = Reader::new(5.);
    let mut speaker = Fake::default();
    let mut panel = Panel::default();
    let names = ["old/main", "earlier/main", "waiting/main"];
    panel.absorb(
        names.map(|name| controller(name, "working", 1.)).into(),
        None,
        1.,
    );
    let agents = vec![
        controller("old/main", "idle", 4.),
        controller("earlier/main", "idle", 6.),
        controller("waiting/main", "blocked", 4.),
    ];
    reader.listed(None, &panel, &agents, 7.);
    panel.absorb(agents, None, 7.);
    for spell in panel.replies_to_read(7.) {
        let reply = Reply {
            text: "旧回复".into(),
            at: (spell.name == "earlier/main").then_some(4.),
        };
        reader.received(None, &panel, &spell, Some(&reply), 7.);
    }
    replied(&mut reader, 8.);
    listen(&mut reader, &mut speaker, "sh -c 'echo 摘要'");
    assert_eq!(speaker.heard, ["demo 主控：摘要"]);
}

#[test]
fn unsuccessful_empty_missing_or_timed_out_never_read_the_reply() {
    let mut reader = Reader::default();
    let mut speaker = Fake::default();
    for (i, command) in ["sh -c 'cat; exit 1'", "sh -c 'echo'", "/nonexistent/canter"]
        .iter()
        .enumerate()
    {
        replied(&mut reader, 2. + i as f64);
        listen(&mut reader, &mut speaker, command);
        assert_eq!(speaker.heard[i], "demo 主控有新回复");
        speaker.busy = false;
    }
    assert_eq!(
        summarize(
            "sh -c 'cat; exec sleep 5'",
            "原文".into(),
            Duration::from_millis(100),
            &AtomicBool::new(false)
        ),
        None
    );
}

#[test]
fn stop_discards_an_in_flight_summary_and_text_still_on_its_way() {
    let mut reader = Reader::default();
    let mut speaker = Fake::default();
    replied(&mut reader, 2.);
    reader.poll(&mut speaker, "sh -c 'echo 旧摘要'");
    let mut panel = Panel::default();
    panel.absorb(vec![controller("other/main", "working", 1.)], None, 1.);
    let agents = vec![controller("other/main", "idle", 3.)];
    reader.listed(None, &panel, &agents, 3.);
    reader.stop(&mut speaker);
    panel.absorb(agents, None, 3.);
    let spell = panel.replies_to_read(3.).pop().unwrap();
    reader.received(
        None,
        &panel,
        &spell,
        Some(&"迟到的正文".to_owned().into()),
        3.,
    );
    replied(&mut reader, 4.);
    listen(&mut reader, &mut speaker, "sh -c 'echo 新摘要'");
    assert_eq!(speaker.heard, ["demo 主控：新摘要"]);
}
