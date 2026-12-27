//! The Inbox (DESIGN §13 P5-87): whom it lists and where, whether a reply can be typed, what a
//! fake corral is sent, and what counts as read.
mod common;
use paddock::{
    agents::{Panel, Status},
    attention::{self, Urgency},
    corral::{Agent, Client, Reply},
    inbox::{self, Group, Open, Outcome, Row, Sent, Way},
};
use std::sync::atomic::AtomicBool;

fn agent(name: &str, state: &str) -> Agent {
    Agent {
        name: name.into(),
        instance: Some("123".into()),
        state: Some(state.into()),
        ..Default::default()
    }
}

fn controller(name: &str, state: &str) -> Agent {
    let mut agent = agent(name, state);
    agent.labels.insert("role".into(), "controller".into());
    agent
}

/// The rows as `(group, agent)`, a failed read as `corral`.
fn listed(rows: &[Row]) -> Vec<(Group, &str)> {
    rows.iter()
        .map(|row| (row.group, row.agent.as_deref().unwrap_or("corral")))
        .collect()
}

/// Controllers idle, with a new reply, working and paused; other agents waiting, in error, with a
/// new reply and idle; and a controller waiting.
fn panel() -> Panel {
    let mut panel = Panel::default();
    panel.absorb(
        vec![
            controller("c/ask", "blocked"),
            controller("c/new", "idle"),
            Agent {
                paused: true,
                ..controller("c/paused", "idle")
            },
            controller("c/read", "idle"),
            controller("c/work", "working"),
            agent("w/ask", "blocked"),
            Agent {
                error: Some("status failed".into()),
                ..agent("w/broken", "idle")
            },
            agent("w/quiet", "idle"),
            agent("w/replied", "idle"),
        ],
        None,
        100.0,
    );
    panel
        .unread
        .extend(["c/new".to_owned(), "w/replied".to_owned()]);
    panel
}

#[test]
fn failed_turns_need_attention_even_after_reading_and_can_be_answered() {
    let mut panel = Panel::default();
    let mut a = agent("p/dev", "working");
    panel.absorb(vec![a.clone()], None, 10.0);
    paddock::corral::merge(
        &mut a,
        Ok(serde_json::json!({
            "state": "idle", "state_started": 20, "turn_started": 10,
            "failure": {"category": "network", "message": "Test link down", "truncated": true}
        })),
    );
    panel.absorb(vec![a.clone()], None, 20.0);
    let status = inbox::status(&panel, &a, None, 20.0);
    assert_eq!(paddock::card::look(status).label, "Error");
    assert_eq!(inbox::composer(Some(status), false), Ok(Way::Reply));
    assert!(panel.unread.is_empty());
    let spell = panel.replies_to_read(20.0).pop().unwrap();
    panel.absorb_reply(
        spell,
        Some(Reply {
            text: "Earlier answer. DONE".into(),
            at: Some(5.0),
        }),
    );
    let said = panel.said(&a, 20.0).unwrap();
    assert_eq!(said.reply.text, "Earlier answer. DONE");
    assert!(!said.current);
    assert!(!paddock::kanban::Seen::of(&a, status, panel.reply(&a, 20.0)).said_done);
    panel.absorb(vec![a.clone()], Some("p/dev"), 21.0);
    let rows = inbox::rows(&panel, None, 21.0);
    assert_eq!(listed(&rows), [(Group::Needs, "p/dev")]);
    assert_eq!(
        attention::bell(&inbox::ringing(&panel, None, 21.0)),
        (1, Urgency::Failed)
    );
    assert_eq!(
        inbox::line(&panel, &rows[0], None, None, 21.0).text,
        "Network problem"
    );
    let sent = Sent {
        text: "Try again".into(),
        at: 22.0,
        instance: a.instance.clone(),
    };
    assert_eq!(
        inbox::status(&panel, &a, Some(&sent), 22.0),
        Status::Working
    );
    a.paused = true;
    assert_eq!(panel.shown(&a, 23.0), Status::Paused);
    a.paused = false;
    assert_eq!(panel.shown(&a, 24.0), status);
    a.state = Some("working".into());
    panel.absorb(vec![a.clone()], None, 25.0);
    assert_eq!(panel.shown(&a, 25.0), Status::Working);
    assert!(inbox::ringing(&panel, None, 25.0).is_empty());
    a.error = Some("status unavailable".into());
    assert_eq!(
        inbox::composer(Some(panel.shown(&a, 26.0)), false),
        Err("Can't reply while it is in error")
    );
}

#[test]
fn every_need_is_listed_but_only_controllers_replies() {
    let panel = panel();
    let rows = inbox::rows(&panel, Some("corral: timed out"), 100.0);
    assert_eq!(
        listed(&rows),
        [
            // Waiting, then in error, then the failed read, whatever the role.
            (Group::Needs, "c/ask"),
            (Group::Needs, "w/ask"),
            (Group::Needs, "w/broken"),
            (Group::Needs, "corral"),
            (Group::New, "c/new"),
            // The other controllers by name; the other agents not at all, new reply or not.
            (Group::Read, "c/paused"),
            (Group::Read, "c/read"),
            (Group::Read, "c/work"),
        ]
    );
    // The bell counts what the first two groups list, in the colour of the most urgent.
    let ringing = inbox::ringing(&panel, Some("corral: timed out"), 100.0);
    assert_eq!(attention::bell(&ringing), (5, Urgency::Needs));
    // Nothing to list: no group at all.
    let mut quiet = Panel::default();
    quiet.absorb(vec![agent("w/quiet", "idle")], None, 100.0);
    quiet.unread.insert("w/quiet".into());
    assert!(inbox::rows(&quiet, None, 100.0).is_empty());
    assert_eq!(
        attention::bell(&inbox::ringing(&quiet, None, 100.0)),
        (0, Urgency::Quiet)
    );
}

#[test]
fn while_open_a_row_keeps_its_group_and_new_replies_still_come_in() {
    let mut panel = panel();
    let mut open = Open::new(&panel, None, 100.0);
    // Opened on its first row.
    assert_eq!(open.selected().unwrap().agent.as_deref(), Some("c/ask"));
    open.select(3);
    assert_eq!(open.selected().unwrap().agent.as_deref(), Some("c/new"));
    // Its reply read, and the waiting ones answered in their panes: nothing moves.
    panel.unread.remove("c/new");
    let mut agents = panel.agents.clone();
    for a in &mut agents {
        if a.name.ends_with("/ask") {
            a.state = Some("working".into());
        }
    }
    panel.absorb(agents, None, 101.0);
    open.refresh(&panel, None, 101.0);
    let before = [
        (Group::Needs, "c/ask"),
        (Group::Needs, "w/ask"),
        (Group::Needs, "w/broken"),
        (Group::New, "c/new"),
        (Group::Read, "c/paused"),
        (Group::Read, "c/read"),
        (Group::Read, "c/work"),
    ];
    assert_eq!(listed(open.rows()), before);
    // A controller's turn ends: its new reply joins New replies, after the row already there, and
    // the selection stays on the row it was on.
    let mut agents = panel.agents.clone();
    for a in &mut agents {
        if a.name == "c/work" {
            a.state = Some("idle".into());
        }
    }
    panel.absorb(agents, None, 102.0);
    assert!(panel.unread.contains("c/work"));
    open.refresh(&panel, None, 102.0);
    assert_eq!(
        listed(open.rows()),
        [
            (Group::Needs, "c/ask"),
            (Group::Needs, "w/ask"),
            (Group::Needs, "w/broken"),
            (Group::New, "c/new"),
            (Group::New, "c/work"),
            (Group::Read, "c/paused"),
            (Group::Read, "c/read"),
        ]
    );
    assert_eq!(open.selected().unwrap().agent.as_deref(), Some("c/new"));
    // Moving stops at either end.
    open.step(-10);
    assert_eq!(open.index(), 0);
    open.step(10);
    assert_eq!(open.selected().unwrap().agent.as_deref(), Some("c/read"));
    // Closed and opened again, it is sorted as things stand: the worker that was asking is not a
    // controller and is gone, the read reply is under Read.
    assert_eq!(
        listed(&inbox::rows(&panel, None, 102.0)),
        [
            (Group::Needs, "w/broken"),
            (Group::New, "c/work"),
            (Group::Read, "c/ask"),
            (Group::Read, "c/new"),
            (Group::Read, "c/paused"),
            (Group::Read, "c/read"),
        ]
    );
}

#[test]
fn only_an_idle_agent_can_be_replied_to_and_the_box_says_why_not() {
    // Without steering (an older corral): only while it idles.
    assert_eq!(inbox::composer(Some(Status::Idle), false), Ok(Way::Reply));
    for (status, why) in [
        (
            Status::Working,
            "Working… you can reply when this turn ends (upgrade it to reply while it works)",
        ),
        (
            Status::Stalled,
            "Working… you can reply when this turn ends (upgrade it to reply while it works)",
        ),
        (Status::Paused, "Paused… resume it to reply"),
        (
            Status::Waiting,
            "Can't reply here while a prompt is showing",
        ),
        (Status::Error, "Can't reply while it is in error"),
        (Status::Starting, "Starting… you can reply once it is ready"),
        (Status::Exited, "It's no longer running"),
    ] {
        assert_eq!(inbox::composer(Some(status), false), Err(why), "{status:?}");
    }
    // No longer listed at all.
    assert_eq!(inbox::composer(None, false), Err("It's no longer running"));
    assert_eq!(inbox::composer(None, true), Err("It's no longer running"));

    // It can steer (P5-199): an idle one is replied to as before, a working one gets the words
    // added to its turn; everything else is as before.
    assert_eq!(inbox::composer(Some(Status::Idle), true), Ok(Way::Reply));
    assert_eq!(inbox::composer(Some(Status::Working), true), Ok(Way::Steer));
    assert_eq!(inbox::composer(Some(Status::Stalled), true), Ok(Way::Steer));
    for status in [
        Status::Paused,
        Status::Waiting,
        Status::Error,
        Status::Starting,
        Status::Exited,
    ] {
        assert_eq!(
            inbox::composer(Some(status), true),
            inbox::composer(Some(status), false),
            "{status:?}"
        );
    }
    assert_eq!(inbox::placeholder("p/main", Way::Reply), "Reply to p/main…");
    assert_eq!(
        inbox::placeholder("p/main", Way::Steer),
        "Add to its current turn…"
    );

    // As the cards show it: a paused agent takes nothing, whatever it was doing.
    let panel = panel();
    let status = |name: &str, sent: Option<&Sent>| {
        let agent = panel.agents.iter().find(|a| a.name == name).unwrap();
        inbox::status(&panel, agent, sent, 100.0)
    };
    assert_eq!(status("c/paused", None), Status::Paused);
    assert_eq!(status("c/read", None), Status::Idle);
    // Just replied to, before corral's next listing says so: it is working on it.
    let sent = Sent {
        text: "go on".into(),
        at: 100.0,
        instance: Some("123".into()),
    };
    assert_eq!(status("c/read", Some(&sent)), Status::Working);
    // Its next turn has ended, or it is another instance: the reply sent is behind it.
    let ended = Agent {
        state_started: Some(130.0),
        ..controller("c/read", "idle")
    };
    assert!(!sent.awaited(&ended));
    assert!(sent.awaited(&controller("c/read", "working")));
    let again = Agent {
        instance: Some("456".into()),
        ..controller("c/read", "working")
    };
    assert!(!sent.awaited(&again));
}

/// A fake corral that writes down what it was given, one argument in brackets a line, and answers
/// by the agent's name.
fn fake_corral(dir: &std::path::Path) -> String {
    common::script(
        dir,
        "corral",
        r##"#!/bin/sh
out="$(dirname "$0")/args"
printf '%s\n' "$#" > "$out"
for arg in "$@"; do printf '[%s]\n' "$arg" >> "$out"; done
case "$2" in
  p/main) echo '{"ok":true,"name":"p/main","instance":"123","confirmed":true}' ;;
  p/busy) echo '{"ok":false,"error":"not_idle","message":"p/busy is not idle","name":"p/busy","state":"working"}'; exit 7 ;;
  p/typing) echo '{"ok":false,"error":"human_active","message":"someone typed in an attached window recently"}'; exit 8 ;;
  p/gone) echo '{"ok":false,"error":"not_found","message":"p/gone is not running"}'; exit 2 ;;
  p/paused) echo '{"ok":false,"error":"paused","message":"p/paused is paused; corral resume p/paused first"}'; exit 10 ;;
  *) echo 'not json'; exit 1 ;;
esac
"##,
    )
}

#[test]
fn a_reply_goes_to_corral_send_as_typed_and_a_refusal_says_why() {
    let temp = common::tempdir();
    let client = Client::local(fake_corral(temp.path()));
    let cancel = AtomicBool::new(false);
    let text = "line one\n\"quoted\" 'single' $HOME `x` \\n\n  --force 第二行";
    assert_eq!(client.send("p/main", text, &cancel), Ok(()));
    // `send`, the full name and the text as one argument, untouched; nothing else, no `--force`.
    let args = std::fs::read_to_string(temp.path().join("args")).unwrap();
    assert_eq!(args, format!("3\n[send]\n[p/main]\n[{text}]\n"));

    let why = |name: &str| inbox::refusal(&client.send(name, "hello", &cancel).unwrap_err());
    assert_eq!(why("p/busy"), "It's busy — try again when this turn ends");
    assert_eq!(
        why("p/typing"),
        "You typed in its pane a moment ago — try again shortly"
    );
    assert_eq!(why("p/gone"), "It's no longer running");
    // Anything else: what corral said.
    assert_eq!(
        why("p/paused"),
        "p/paused is paused; corral resume p/paused first"
    );
    // No answer to read, or no corral to run: something is said, and not the reply back.
    let garbled = why("p/odd");
    assert!(
        !garbled.is_empty() && !garbled.contains("hello"),
        "{garbled}"
    );
    let missing = Client::local(temp.path().join("nowhere").to_str().unwrap());
    let none = inbox::refusal(&missing.send("p/main", "hello", &cancel).unwrap_err());
    assert!(!none.is_empty() && !none.contains("hello"), "{none}");
}

/// A fake corral answering `send NAME TEXT --steer` as ranch R57b does, by the agent's name, and
/// writing down what it was given.
fn steering_corral(dir: &std::path::Path) -> String {
    common::script(
        dir,
        "corral",
        r##"#!/bin/sh
out="$(dirname "$0")/args"
printf '%s\n' "$#" > "$out"
for arg in "$@"; do printf '[%s]\n' "$arg" >> "$out"; done
case "$2" in
  p/main) echo '{"ok":true,"name":"p/main","instance":"123","request_id":"r1","confirmed":true,"merged_with_draft":false}' ;;
  p/draft) echo '{"ok":false,"error":"draft_not_submitted","message":"text was written but the submit key was withheld; inspect the draft, do not resend","reason":"state_changed","written":true}'; exit 3 ;;
  p/lost) echo '{"ok":false,"error":"not_delivered","message":"no input event matched","request_id":"r2"}'; exit 3 ;;
  p/prompt) echo '{"ok":false,"error":"not_idle","message":"p/prompt is blocked","state":"blocked"}'; exit 7 ;;
  p/changed) echo '{"ok":false,"error":"state_changed","message":"state changed before input"}'; exit 7 ;;
  p/typing) echo '{"ok":false,"error":"human_active","message":"someone typed in an attached window recently"}'; exit 8 ;;
  p/pi) echo '{"ok":false,"error":"unsupported_steer","message":"pi does not support working input"}'; exit 9 ;;
  p/old-pen) echo '{"ok":false,"error":"unsupported","message":"this pen does not support --steer; wait for idle and use ordinary send"}'; exit 9 ;;
  p/slash) echo '{"ok":false,"error":"usage","message":"working input must be ordinary text, without command prefixes or control keys"}'; exit 1 ;;
  p/old-cli) echo '{"ok":false,"error":"usage","message":"unrecognized argument --steer"}'; exit 1 ;;
  p/busy) echo '{"ok":false,"error":"not_idle","message":"p/busy is not idle","state":"working"}'; exit 7 ;;
  *) echo 'not json'; exit 1 ;;
esac
"##,
    )
}

#[test]
fn a_reply_to_a_working_agent_is_added_to_its_turn_and_what_corral_says_is_kept_apart() {
    let temp = common::tempdir();
    let client = Client::local(steering_corral(temp.path()));
    let cancel = AtomicBool::new(false);
    let text = "use the other branch\n  --force 第二行";
    assert_eq!(client.steer("p/main", text, &cancel), Ok(()));
    // `send`, the full name, the text as one argument untouched, then `--steer`; no `--force`.
    let args = std::fs::read_to_string(temp.path().join("args")).unwrap();
    assert_eq!(args, format!("4\n[send]\n[p/main]\n[{text}]\n[--steer]\n"));
    // A reply to an idle one is the plain send it always was.
    assert_eq!(client.send("p/main", "hello", &cancel), Ok(()));
    let args = std::fs::read_to_string(temp.path().join("args")).unwrap();
    assert_eq!(args, "3\n[send]\n[p/main]\n[hello]\n");

    let steered =
        |name: &str| inbox::outcome(client.steer(name, "hello", &cancel), Way::Steer, true);
    assert_eq!(steered("p/main"), Outcome::Taken);
    // Written but not submitted: never left in the box to go again.
    assert_eq!(steered("p/draft"), Outcome::Unsent);
    let kept = |name: &str| match steered(name) {
        Outcome::Refused(why) => why,
        other => panic!("{name}: {other:?}"),
    };
    // Sent but not confirmed: as a plain send's, corral's own words.
    assert_eq!(kept("p/lost"), "no input event matched");
    assert_eq!(
        kept("p/prompt"),
        "It can't take input right now — try again when it's ready"
    );
    assert_eq!(
        kept("p/changed"),
        "It changed state as this went — nothing was sent, try again"
    );
    assert_eq!(
        kept("p/typing"),
        "You typed in its pane a moment ago — try again shortly"
    );
    assert_eq!(
        kept("p/pi"),
        "This agent can't take a message while it works yet — send it when this turn ends"
    );
    assert_eq!(
        kept("p/old-pen"),
        "It can't take a message while it works until it is upgraded — send it when this turn ends"
    );
    assert_eq!(
        kept("p/slash"),
        "While it works, a message can't start with / or ! — send it when this turn ends"
    );
    assert_eq!(
        kept("p/old-cli"),
        "This corral is too old to add to a turn — send it when this turn ends"
    );

    // A plain reply that found it had just started working: send again and it goes into the turn.
    assert_eq!(
        inbox::outcome(client.send("p/busy", "hello", &cancel), Way::Reply, true),
        Outcome::Refused("It just started working — send again to add this to its turn".into())
    );
    // One that can't take it while it works: as before.
    assert_eq!(
        inbox::outcome(client.send("p/busy", "hello", &cancel), Way::Reply, false),
        Outcome::Refused("It's busy — try again when this turn ends".into())
    );
    assert_eq!(
        inbox::outcome(client.send("p/main", "hello", &cancel), Way::Reply, true),
        Outcome::Taken
    );
    // Not a word of the reply in what is said.
    let garbled = kept("p/odd");
    assert!(
        !garbled.is_empty() && !garbled.contains("hello"),
        "{garbled}"
    );
}

#[test]
fn a_reply_shown_is_read_and_the_bell_counts_what_is_left() {
    let mut panel = panel();
    let bell = |panel: &Panel| attention::bell(&inbox::ringing(panel, None, 100.0));
    // Two waiting, one in error, one controller's new reply.
    assert_eq!(bell(&panel), (4, Urgency::Needs));
    let mut open = Open::new(&panel, None, 100.0);
    // A row with nothing unread changes nothing.
    assert!(!inbox::read(&mut panel, open.selected().unwrap()));
    assert_eq!(bell(&panel), (4, Urgency::Needs));
    open.select(3);
    assert!(inbox::read(&mut panel, open.selected().unwrap()));
    assert!(!panel.unread.contains("c/new"));
    assert_eq!(bell(&panel), (3, Urgency::Needs));
    // Another agent's new reply never counted, and stays unread for its card and its tab.
    assert!(panel.unread.contains("w/replied"));

    // Only new replies: the accent; all read: quiet.
    let mut replies = Panel::default();
    replies.absorb(
        vec![controller("c/a", "idle"), controller("c/b", "idle")],
        None,
        100.0,
    );
    replies.unread.extend(["c/a".to_owned(), "c/b".to_owned()]);
    assert_eq!(bell(&replies), (2, Urgency::Replies));
    for row in inbox::rows(&replies, None, 100.0) {
        inbox::read(&mut replies, &row);
    }
    assert_eq!(bell(&replies), (0, Urgency::Quiet));
}

#[test]
fn the_last_reply_is_read_while_waiting_too_and_kept_while_the_agent_works_on() {
    let since = |name: &str, state: &str, since: f64| Agent {
        state_started: Some(since),
        ..controller(name, state)
    };
    let mut panel = Panel::default();
    let listing = |idle: Agent| vec![since("c/ask", "blocked", 90.0), idle];
    panel.absorb(listing(since("c/main", "idle", 95.0)), None, 100.0);
    let asked: Vec<String> = panel
        .replies_to_read(100.0)
        .into_iter()
        .map(|spell| {
            let text = format!("**Done** with `{}`. Next: the review.\n\n- one", spell.name);
            let name = spell.name.clone();
            panel.absorb_reply(
                spell,
                Some(Reply {
                    text,
                    at: Some(94.0),
                }),
            );
            name
        })
        .collect();
    assert_eq!(asked, ["c/ask", "c/main"]);
    let said = |panel: &Panel, name: &str, now: f64| {
        let agent = panel.agents.iter().find(|a| a.name == name).unwrap();
        panel
            .said(agent, now)
            .map(|said| (said.reply.text.clone(), said.reply.at, said.current))
    };
    let main = "**Done** with `c/main`. Next: the review.\n\n- one".to_owned();
    assert_eq!(
        said(&panel, "c/main", 100.0),
        Some((main.clone(), Some(94.0), true))
    );
    assert!(said(&panel, "c/ask", 100.0).is_some_and(|said| said.2));
    // The row's line: the reply's first sentence, its Markdown marks gone.
    assert_eq!(inbox::first_sentence(&main), "Done with c/main.");
    assert_eq!(
        inbox::first_sentence("## 结果\n\nP5-86 做完了，已合并；重开就能用。样子没人看过。"),
        "结果"
    );
    assert_eq!(
        inbox::first_sentence("P5-86 做完了，已合并；重开就能用。样子没人看过。"),
        "P5-86 做完了，已合并；重开就能用。"
    );
    assert_eq!(inbox::first_sentence("v1.2 is out\nmore"), "v1.2 is out");
    assert_eq!(inbox::first_sentence(""), "");
    // Replied to and working on it: the reply before stays, as an earlier one.
    panel.absorb(listing(since("c/main", "working", 101.0)), None, 102.0);
    assert!(panel.replies_to_read(102.0).is_empty());
    assert_eq!(
        said(&panel, "c/main", 102.0),
        Some((main, Some(94.0), false))
    );
    // What was sent to it stays on show under that reply while it works, and after its turn until
    // the reply of that turn is read; then it goes.
    let sent = Sent {
        text: "go on".into(),
        at: 100.5,
        instance: Some("123".into()),
    };
    let shown = |panel: &Panel, now: f64| {
        let agent = panel.agents.iter().find(|a| a.name == "c/main").unwrap();
        sent.shown(panel, agent, now)
    };
    assert!(shown(&panel, 102.0));
    panel.absorb(listing(since("c/main", "idle", 110.0)), None, 111.0);
    assert!(shown(&panel, 111.0));
    for spell in panel.replies_to_read(111.0) {
        panel.absorb_reply(spell, Some("Reviewed.".to_owned()));
    }
    assert!(!shown(&panel, 111.0));
    // Another instance under the name: nothing of the one before.
    let again = Agent {
        instance: Some("456".into()),
        ..since("c/main", "working", 113.0)
    };
    panel.absorb(listing(again), None, 114.0);
    assert_eq!(said(&panel, "c/main", 114.0), None);
    assert!(!shown(&panel, 114.0));
}

#[test]
fn what_the_kanban_loop_says_has_rows_of_its_own_while_it_says_it() {
    let panel = panel();
    let notice = |text: &str, needs: bool| inbox::Notice {
        repo: "/w/paddock".into(),
        name: "paddock".into(),
        text: text.into(),
        needs,
    };
    let stuck = notice("Stuck: P5-1 not wrapped up, controller idle 15m", true);
    let finished = notice("Loop finished · 2 done", false);
    let sources = [inbox::Source::here(&panel, None)];
    let rows = inbox::rows_of(&sources, &[stuck.clone(), finished.clone()], 100.0);
    let loop_rows: Vec<(usize, Group)> = rows
        .iter()
        .enumerate()
        .filter(|(_, row)| row.notice.is_some())
        .map(|(at, row)| (at, row.group))
        .collect();
    // What needs the user after the agents that do; what is only to be read after the new replies.
    assert_eq!(loop_rows, [(3, Group::Needs), (5, Group::New)]);
    assert!(
        rows.iter()
            .all(|row| row.notice.is_none() || row.agent.is_none())
    );
    // A loop row is not the failed read's, though neither has an agent.
    let failed = Row {
        group: Group::Needs,
        agent: None,
        machine: None,
        notice: None,
    };
    assert!(!rows[3].same(&failed));
    // Open, its rows stay while the loop says them, and go once it no longer does.
    let mut open = Open::of(&sources, &[stuck.clone(), finished.clone()], 100.0);
    open.select(5);
    open.refresh_of(&sources, &[stuck.clone(), finished.clone()], 101.0);
    assert_eq!(
        open.selected().and_then(|r| r.notice.clone()),
        Some(finished.clone())
    );
    open.refresh_of(&sources, std::slice::from_ref(&finished), 102.0);
    assert!(
        open.rows()
            .iter()
            .all(|row| row.notice.as_ref() != Some(&stuck))
    );
    assert_eq!(
        open.selected().and_then(|r| r.notice.clone()),
        Some(finished)
    );
}

/// What a waiting agent asks is on its row (P5-222): the question's words or the command, in one
/// line; without either, what the row always said; and once it no longer waits, nothing of it.
#[test]
fn a_waiting_row_says_what_its_agent_asks() {
    let line = |state: &str, more: serde_json::Value| {
        let mut json = serde_json::json!({"name": "p/dev", "instance": "1", "state": state});
        for (key, value) in more.as_object().unwrap() {
            json[key] = value.clone();
        }
        let mut panel = Panel::default();
        panel.absorb(vec![serde_json::from_value(json).unwrap()], None, 10.0);
        let row = Row {
            group: Group::Needs,
            agent: Some("p/dev".into()),
            machine: None,
            notice: None,
        };
        let line = inbox::line(&panel, &row, None, None, 10.0);
        (line.text, line.tone)
    };
    let waits = |text: &str| (text.to_owned(), inbox::Tone::Waiting);
    let question = serde_json::json!({"questions": {"items": [
        {"header": "Orb", "question": "Where should\nthe orb sit?", "options": [{"label": "Here"}]},
        {"header": "Size", "question": "How large?", "options": []},
    ]}});
    let command = |text: &str, truncated: bool| serde_json::json!({"command": {"text": text, "truncated": truncated}});
    assert_eq!(
        line("blocked", question.clone()),
        waits("Where should the orb sit?")
    );
    assert_eq!(
        line(
            "blocked",
            command("cargo test \\\n  --all-targets\n", false)
        ),
        waits("Wants to run cargo test \\ --all-targets")
    );
    assert_eq!(
        line("blocked", command("cat <<END", true)),
        waits("Wants to run cat <<END…")
    );
    for nothing in [
        serde_json::json!({}),
        serde_json::json!({"questions": null, "command": null}),
        serde_json::json!({"questions": {"items": []}}),
        serde_json::json!({"questions": "?", "command": 3}),
    ] {
        assert_eq!(line("blocked", nothing), waits("Waiting for input"));
    }
    assert_eq!(
        line("working", question),
        ("Working".to_owned(), inbox::Tone::Working)
    );
}

#[test]
fn an_agent_whose_kind_takes_nothing_while_it_works_is_not_told_to_upgrade() {
    let of = |capabilities: &str, supports: &str| {
        let json =
            format!(r#"{{"name":"p/pi","capabilities":{capabilities},"supports":{supports}}}"#);
        serde_json::from_str::<Agent>(&json).unwrap()
    };
    let pi = of(r#"{"steer":1}"#, r#"{"steer":false}"#);
    for status in [Status::Working, Status::Stalled] {
        assert_eq!(
            inbox::composer_of(&pi, status),
            Err("Working… you can reply when this turn ends")
        );
    }
    assert_eq!(inbox::composer_of(&pi, Status::Idle), Ok(Way::Reply));
    // With an old pen it may be that alone; before ranch R75 corral does not say.
    let old = of("{}", r#"{"steer":false}"#);
    assert_eq!(
        inbox::composer_of(&old, Status::Working),
        inbox::composer(Some(Status::Working), false)
    );
    let unsaid = of(r#"{"steer":1}"#, r#"{"transcript":true}"#);
    assert_eq!(inbox::composer_of(&unsaid, Status::Working), Ok(Way::Steer));
}

/// Taken by corral, but not known to have arrived (ranch R75, P5-239): told apart from one it
/// confirmed and from a corral that does not say.
#[test]
fn a_send_corral_cannot_confirm_is_neither_taken_nor_refused() {
    let temp = common::tempdir();
    let client = Client::local(common::script(
        temp.path(),
        "corral",
        r##"#!/bin/sh
case "$2" in
  p/pi) echo '{"ok":true,"name":"p/pi","request_id":"r1","confirmed":false,"message":"sent; pi reports no input event for this"}' ;;
  p/main) echo '{"ok":true,"name":"p/main","confirmed":true}' ;;
  p/old) echo '{"ok":true,"name":"p/old"}' ;;
  *) echo '{"ok":false,"error":"not_delivered","message":"no input event matched","confirmed":false}'; exit 3 ;;
esac
"##,
    ));
    let cancel = AtomicBool::new(false);
    let sent =
        |name: &str| inbox::outcome_of(client.deliver(name, "!ls", &cancel), Way::Reply, false);
    assert_eq!(sent("p/pi"), Outcome::Unconfirmed);
    assert_eq!(sent("p/main"), Outcome::Taken);
    assert_eq!(sent("p/old"), Outcome::Taken);
    // Not delivered stays what it was.
    assert_eq!(
        sent("p/lost"),
        Outcome::Refused("no input event matched".into())
    );
}
