//! The chat with an agent (DESIGN §13 P5-230) without a window: corral's sections put together, the
//! steps between two messages in one line, what a new section does to the rows on show, and which
//! agents' chats the layout file keeps. Everything said here is made up.
mod common;
use paddock::{
    chat::{self, Ask, Kind, Section, Talk},
    corral::{Agent, Client},
    layout::{Shown, Workspace},
    layout_state::{Content, Layout, Store},
};
use serde_json::{Value, json};
use std::{collections::HashSet, sync::atomic::AtomicBool};

fn section(items: Value, after: &str, before: Option<&str>) -> Section {
    Section::read(json!({
        "ok": true, "name": "demo/main", "instance": "i", "session": "s", "reset": false,
        "items": items, "after": after, "before": before, "more": false,
    }))
    .unwrap()
}

fn reset(items: Value, after: &str, before: Option<&str>) -> Section {
    Section {
        reset: true,
        ..section(items, after, before)
    }
}

fn user(id: &str, at: f64, text: &str) -> Value {
    json!({"id": id, "kind": "user", "at": at, "text": text, "truncated": false, "images": 0})
}

fn said(id: &str, at: f64, text: &str) -> Value {
    json!({"id": id, "kind": "assistant", "at": at, "text": text, "truncated": false})
}

fn thought(id: &str, at: f64, seconds: f64) -> Value {
    json!({"id": id, "kind": "thinking", "at": at, "seconds": seconds})
}

fn ran(id: &str, at: f64, status: &str, seconds: Option<f64>) -> Value {
    json!({"id": id, "kind": "tool", "at": at, "tool": "Bash", "action": "run",
        "target": "cargo test", "truncated": false, "status": status, "seconds": seconds,
        "added": null, "removed": null})
}

fn after(talk: &mut Talk, items: Value) {
    let ask = talk.next();
    talk.take(&ask, section(items, "A", None));
}

/// The rows in words: whose each is, and the ids in it.
fn rows(talk: &Talk, working: bool) -> Vec<String> {
    talk.rows(working)
        .iter()
        .map(|row| {
            let ids: Vec<&str> = talk.items()[row.items.clone()]
                .iter()
                .map(|item| item.id.as_str())
                .collect();
            let kind = match row.kind {
                Kind::You => "you",
                Kind::Agent => "agent",
                Kind::Steps { live: false } => "worked",
                Kind::Steps { live: true } => "working",
                Kind::Command => "command",
                Kind::Note => "note",
                Kind::Sent(at) => return format!("sent {}", talk.sent()[at].text),
            };
            format!("{kind} {}", ids.join(" ")).trim_end().to_owned()
        })
        .collect()
}

#[test]
fn a_changed_item_takes_the_place_of_the_one_with_its_id() {
    let mut talk = Talk::default();
    assert_eq!(talk.next(), Ask::Last);
    talk.take(
        &Ask::Last,
        section(
            json!([
                user("u1", 100.0, "Run the tests"),
                ran("c1", 104.0, "running", None)
            ]),
            "A1",
            Some("B1"),
        ),
    );
    assert_eq!(talk.next(), Ask::After("A1".into()));
    let took = talk.take(
        &Ask::After("A1".into()),
        section(
            json!([
                ran("c1", 104.0, "ok", Some(3.0)),
                said("a1", 109.0, "They pass.")
            ]),
            "A2",
            Some("not ours"),
        ),
    );
    assert_eq!(
        (took.changed, took.new),
        (vec!["c1".into()], vec!["a1".into()])
    );
    let ids: Vec<&str> = talk.items().iter().map(|item| item.id.as_str()).collect();
    assert_eq!(ids, ["u1", "c1", "a1"]);
    assert!(!talk.items()[1].running());
    // Given again as it was, there is more in it all the same: a command's output came.
    let same = section(json!([ran("c1", 104.0, "ok", Some(3.0))]), "A3", None);
    let took = talk.take(&Ask::After("A2".into()), same);
    assert_eq!((took.changed, took.new), (vec!["c1".into()], vec![]));
}

/// Each cursor comes from the read that goes its way: the other in the answer is of that section,
/// not of all that was read.
#[test]
fn reading_back_leaves_where_it_reads_on_from() {
    let mut talk = Talk::default();
    let last = section(json!([user("u2", 100.0, "Now")]), "A1", Some("B2"));
    talk.take(&Ask::Last, last);
    let before = section(json!([user("u1", 50.0, "Then")]), "not ours", Some("B1"));
    talk.take(&Ask::Before("B2".into()), before);
    assert_eq!(talk.next(), Ask::After("A1".into()));
    assert_eq!(talk.older(), Some(Ask::Before("B1".into())));
    let after = section(json!([said("a2", 101.0, "Yes.")]), "A2", Some("not ours"));
    talk.take(&Ask::After("A1".into()), after);
    let before = section(json!([user("u0", 5.0, "Hello")]), "not ours", None);
    talk.take(&Ask::Before("B1".into()), before);
    assert_eq!(talk.next(), Ask::After("A2".into()));
    assert_eq!(talk.older(), None);
    assert_eq!(
        rows(&talk, false),
        ["you u0", "you u1", "you u2", "agent a2"]
    );
}

/// What was typed while the agent worked has the time it was typed, before that of what it comes
/// after: the order is corral's.
#[test]
fn items_stay_in_the_order_they_are_given_whatever_their_times() {
    let mut talk = Talk::default();
    let last = json!([
        ran("c1", 100.0, "ok", Some(1.0)),
        user("u1", 90.0, "Also this")
    ]);
    talk.take(&Ask::Last, section(last, "A1", Some("B1")));
    // Typed before anything that was read, and the first call since goes on.
    let after = json!([
        ran("c1", 100.0, "ok", Some(9.0)),
        said("a1", 110.0, "Yes."),
        user("u2", 80.0, "And that"),
        ran("c2", 112.0, "running", None)
    ]);
    let took = talk.take(&Ask::After("A1".into()), section(after, "A2", None));
    assert_eq!(took.new, ["a1", "u2", "c2"]);
    let ids = |talk: &Talk| -> Vec<String> { talk.items().iter().map(|i| i.id.clone()).collect() };
    assert_eq!(ids(&talk), ["c1", "u1", "a1", "u2", "c2"]);
    // Not given before, between two that were.
    let after = json!([
        said("a1", 110.0, "Yes."),
        said("a3", 105.0, "Both."),
        user("u2", 80.0, "And that")
    ]);
    talk.take(&Ask::After("A2".into()), section(after, "A3", None));
    assert_eq!(ids(&talk), ["c1", "u1", "a1", "a3", "u2", "c2"]);
    // A call from before what was read has ended: it comes with the section it is in.
    let after = json!([ran("c0", 40.0, "ok", Some(80.0))]);
    talk.take(&Ask::After("A3".into()), section(after, "A4", None));
    assert_eq!(ids(&talk).len(), 6);
    let before = json!([user("u0", 95.0, "Go"), ran("c0", 40.0, "ok", Some(80.0))]);
    talk.take(&Ask::Before("B1".into()), section(before, "not ours", None));
    assert_eq!(ids(&talk), ["u0", "c0", "c1", "u1", "a1", "a3", "u2", "c2"]);
}

/// What is sent shows at once after all that was read, and the conversation's own takes its place:
/// it is never there twice, nor missing.
#[test]
fn what_is_sent_shows_until_the_conversation_has_it() {
    let mut talk = Talk::default();
    after(
        &mut talk,
        json!([user("u1", 10.0, "ok"), ran("c1", 12.0, "running", None)]),
    );
    let ok = talk.send("ok");
    talk.went(ok, false);
    assert_eq!(rows(&talk, true), ["you u1", "working c1", "sent ok"]);
    // The one read before is another.
    after(&mut talk, json!([ran("c1", 12.0, "ok", Some(4.0))]));
    assert_eq!(rows(&talk, true), ["you u1", "working c1", "sent ok"]);
    // The same words again, and only one of them is there yet.
    let again = talk.send("ok");
    after(&mut talk, json!([user("u2", 20.0, "ok")]));
    assert_eq!(
        rows(&talk, true),
        ["you u1", "worked c1", "you u2", "sent ok", "working"]
    );
    after(&mut talk, json!([user("u3", 21.0, "ok\n")]));
    talk.went(again, false);
    assert_eq!(
        rows(&talk, false),
        ["you u1", "worked c1", "you u2", "you u3"]
    );
    // Two that went into its turn come in one, with what was left in its input box before them.
    let two = [talk.send("Also the  docs"), talk.send("And tests")];
    talk.went(two[0], true);
    talk.went(two[1], false);
    let both = user("u4", 30.0, "half a line Also the docs\nAnd tests");
    after(&mut talk, json!([both]));
    assert_eq!(rows(&talk, false).last().unwrap(), "you u4");
    assert!(talk.merged("u4") && !talk.merged("u3"));
}

#[test]
fn what_was_not_taken_comes_back_and_what_never_came_goes_with_the_turn() {
    let mut talk = Talk::default();
    after(&mut talk, json!([user("u1", 10.0, "Go")]));
    let refused = talk.send("Not now");
    assert_eq!(talk.back(refused), Some("Not now".into()));
    assert_eq!(rows(&talk, false), ["you u1"]);
    // corral did not answer, but it is there: not to be sent again.
    let lost = talk.send("Then this");
    after(&mut talk, json!([user("u2", 20.0, "Then this")]));
    assert_eq!(talk.back(lost), None);
    // It never came as it was sent. One still on its way stays.
    let never = talk.send("Other words");
    talk.went(never, false);
    talk.send("On its way");
    talk.over();
    assert_eq!(rows(&talk, false), ["you u1", "you u2", "sent On its way"]);
    // A new session does not take it away either.
    let ask = talk.next();
    talk.take(&ask, reset(json!([user("n1", 30.0, "New")]), "A", None));
    assert_eq!(rows(&talk, false), ["you n1", "sent On its way"]);
}

/// corral takes nothing for half a minute after someone typed; it says when that was, not how long
/// is left.
#[test]
fn a_send_waits_until_nobody_typed_for_half_a_minute() {
    assert_eq!(chat::wait(Some(100.0), 112.4), 18);
    assert_eq!(chat::wait(Some(100.0), 100.0), 30);
    // Not said, or said by a clock that is not this one's, or over by now though corral refused.
    for last in [None, Some(500.0), Some(60.0)] {
        assert_eq!(chat::wait(last, 100.0), 30);
    }
}

#[test]
fn commands_are_not_sent() {
    for text in ["/clear", "!ls", "  /model opus"] {
        assert!(chat::command(text), "{text}");
    }
    for text in ["See src/a.rs", "Go!", ""] {
        assert!(!chat::command(text), "{text}");
    }
}

#[test]
fn a_reset_clears_what_was_read_whichever_way_it_was_reading() {
    for ask in [Ask::After("A1".into()), Ask::Before("B1".into())] {
        let mut talk = Talk::default();
        talk.take(
            &Ask::Last,
            section(
                json!([user("u1", 100.0, "Old"), said("a1", 101.0, "Old")]),
                "A1",
                Some("B1"),
            ),
        );
        let took = talk.take(
            &ask,
            reset(json!([user("n1", 200.0, "New")]), "A9", Some("B9")),
        );
        assert!(took.reset);
        assert_eq!(rows(&talk, false), ["you n1"]);
        assert_eq!(talk.next(), Ask::After("A9".into()));
        assert_eq!(talk.older(), Some(Ask::Before("B9".into())));
    }
}

#[test]
fn an_agent_with_no_session_yet_is_asked_for_its_last_section_again() {
    let mut talk = Talk::default();
    let none = json!({"ok": true, "name": "demo/main", "instance": "i", "session": null,
        "reset": false, "items": [], "after": null, "before": null, "more": false});
    talk.take(&Ask::Last, Section::read(none).unwrap());
    assert!(talk.read() && talk.items().is_empty());
    assert_eq!(talk.next(), Ask::Last);
}

#[test]
fn an_item_of_a_kind_not_known_or_not_readable_leaves_the_rest() {
    let mut talk = Talk::default();
    talk.take(
        &Ask::Last,
        section(
            json!([
                user("u1", 1.0, "Hello"),
                {"id": "x1", "kind": "hologram", "at": 2.0, "text": "?"},
                {"kind": "user"},
                {"id": "x2", "kind": "other", "at": 3.0, "text": null},
                {"id": "c1", "kind": "tool", "at": 4.0, "tool": "Fly", "action": "levitate",
                 "target": null, "truncated": false, "status": "adrift", "seconds": null,
                 "added": null, "removed": null},
                said("a1", 5.0, "Hi"),
            ]),
            "A",
            None,
        ),
    );
    // What is not drawn neither makes a row nor counts as a step.
    assert_eq!(
        rows(&talk, false),
        ["you u1", "worked x1 x2 c1", "agent a1"]
    );
    assert_eq!(talk.steps(&talk.rows(false)[1]).len(), 1);
}

#[test]
fn what_is_between_two_messages_is_one_line() {
    let mut talk = Talk::default();
    talk.take(
        &Ask::Last,
        section(
            json!([
                user("u1", 100.0, "Look into it"),
                thought("t1", 112.0, 12.0),
                ran("c1", 113.0, "ok", Some(2.0)),
                said("a1", 116.0, "Found it."),
                ran("c2", 120.0, "failed", Some(3.2)),
                ran("c3", 340.0, "ok", Some(12.0)),
                {"id": "e1", "kind": "event", "at": 360.0, "event": "compacted", "text": null},
                ran("c4", 370.0, "ok", Some(5.0)),
                {"id": "s1", "kind": "command", "at": 400.0, "source": "shell",
                 "text": "git status", "truncated": false},
                ran("c5", 410.0, "ok", None),
            ]),
            "A",
            None,
        ),
    );
    let drawn = [
        "you u1",
        "worked t1 c1",
        "agent a1",
        "worked c2 c3",
        "note e1",
        "worked c4",
        "command s1",
    ];
    let quiet: Vec<&str> = drawn.into_iter().chain(["worked c5"]).collect();
    assert_eq!(rows(&talk, false), quiet);
    // At work, the last of them is going on.
    let busy: Vec<&str> = drawn.into_iter().chain(["working c5"]).collect();
    assert_eq!(rows(&talk, true), busy);
    let words = |row: usize| talk.worked(&talk.rows(false)[row], 1000.0);
    // From what was said to the end of the last step…
    assert_eq!(words(1), "Worked for 15s · 2 steps");
    // …or from the first step, when nothing of the user's came right before it.
    assert_eq!(words(3), "Worked for 3m 52s · 2 steps");
    assert_eq!(words(5), "Worked for 5s · 1 step");
    let live = talk.rows(true);
    let live = live.last().unwrap();
    assert_eq!(talk.worked(live, 478.0), "Working for 1m 8s · 1 step");
}

/// Thinking with no tool beside it says how long it thought in all, not from when to when; and only
/// that it did when that is not known or was no time.
#[test]
fn thinking_alone_says_how_long_it_thought() {
    let line = |steps: Value, working: bool| {
        let mut talk = Talk::default();
        let mut items = vec![user("u1", 100.0, "Why?")];
        items.extend(steps.as_array().unwrap().iter().cloned());
        after(&mut talk, Value::Array(items));
        let row = talk.rows(working).pop().unwrap();
        (talk.only_thought(&row), talk.worked(&row, 200.0))
    };
    let unknown = json!({"id": "t9", "kind": "thinking", "at": 130.0, "seconds": null});
    for (steps, words) in [
        (json!([thought("t1", 100.2, 12.4)]), "Thought for 12s"),
        (
            json!([
                thought("t1", 110.0, 50.6),
                unknown,
                thought("t2", 180.0, 14.0)
            ]),
            "Thought for 1m 4s",
        ),
        (json!([thought("t1", 110.0, 0.9)]), "Thought"),
        (json!([unknown]), "Thought"),
    ] {
        assert_eq!(line(steps, false), (true, words.into()));
    }
    // With a tool, or still at it, as ever.
    let (think, run) = (thought("t1", 103.0, 3.0), ran("c1", 104.0, "ok", Some(6.0)));
    let worked = "Worked for 10s · 2 steps".to_owned();
    assert_eq!(line(json!([think, run]), false), (false, worked));
    let working = "Working for 1m 40s · 1 step".to_owned();
    assert_eq!(line(json!([think]), true), (false, working));
}

/// What is pasted into Claude Code has some blank lines before and after it in the conversation.
#[test]
fn blank_lines_around_what_was_said_are_left_out() {
    for (text, shown) in [
        (
            "\n\n\nFirst\n\n    then\n  last\n\n",
            "First\n\n    then\n  last",
        ),
        (" \n\t\r\n    in a bit\nout\n  \n", "    in a bit\nout"),
        ("as it is", "as it is"),
        ("\n \n", ""),
        ("", ""),
    ] {
        assert_eq!(chat::trimmed(text), shown, "{text:?}");
    }
}

#[test]
fn at_work_with_no_step_yet_a_line_says_so_at_the_end() {
    let mut talk = Talk::default();
    talk.take(
        &Ask::Last,
        section(json!([user("u1", 100.0, "Go on")]), "A", None),
    );
    assert_eq!(rows(&talk, true), ["you u1", "working"]);
    let live = talk.rows(true).pop().unwrap();
    assert_eq!(talk.worked(&live, 103.0), "Working for 3s");
}

#[test]
fn steps_say_what_they_did_to_what_and_for_how_long() {
    let tool = |action: &str, status: &str, seconds: Option<f64>, lines: (Value, Value)| {
        let item = json!([{"id": "c", "kind": "tool", "at": 1.0, "tool": "Search", "action": action,
            "target": "/home/me/demo/src/lib.rs", "truncated": false, "status": status,
            "seconds": seconds, "added": lines.0, "removed": lines.1}]);
        let mut talk = Talk::default();
        talk.take(&Ask::Last, section(item, "A", None));
        let step = chat::step(&talk.items()[0], Some("/home/me/demo"), Some("/home/me")).unwrap();
        (step.verb, step.target, step.changed, step.right)
    };
    let none = || (Value::Null, Value::Null);
    let words = |verb: &str, changed, right: &str| {
        (
            verb.to_owned(),
            "src/lib.rs".to_owned(),
            changed,
            right.to_owned(),
        )
    };
    assert_eq!(
        tool("read", "ok", Some(0.12), none()),
        words("Read", None, "0.1s")
    );
    assert_eq!(
        tool("edit", "ok", Some(0.3), (json!(18), json!(9))),
        words("Edited", Some((18, 9)), "")
    );
    assert_eq!(
        tool("run", "failed", Some(3.21), none()),
        words("Ran", None, "failed · 3.2s")
    );
    assert_eq!(
        tool("run", "running", None, none()),
        words("Running", None, "")
    );
    assert_eq!(
        tool("agent", "ok", Some(72.0), none()),
        words("Agent", None, "1m 12s")
    );
    assert_eq!(
        tool("other", "ok", Some(48.0), none()),
        words("Search", None, "48s")
    );
}

/// Reading further back puts rows in over the first one on show, and the line of steps that was
/// cut by the section's start is the same line with more in it: nothing on show is replaced, so
/// nothing moves.
#[test]
fn older_rows_come_in_over_the_ones_on_show() {
    let closed = HashSet::new();
    let mut talk = Talk::default();
    talk.take(
        &Ask::Last,
        section(
            json!([ran("c2", 20.0, "ok", Some(1.0)), said("a1", 22.0, "Done.")]),
            "A",
            Some("B1"),
        ),
    );
    let before = talk.entries(false, &closed);
    talk.take(
        &Ask::Before("B1".into()),
        section(
            json!([
                user("u0", 1.0, "First"),
                said("a0", 2.0, "Yes."),
                user("u1", 10.0, "Then"),
                ran("c1", 12.0, "ok", Some(1.0)),
            ]),
            "not ours",
            None,
        ),
    );
    assert_eq!(
        rows(&talk, false),
        ["you u0", "agent a0", "you u1", "worked c1 c2", "agent a1"]
    );
    assert_eq!(
        chat::change(&before, &talk.entries(false, &closed)),
        (0..0, 3)
    );
    // New at the end, the live steps each in a line of their own: only what is new comes in.
    let before = talk.entries(true, &closed);
    talk.take(
        &Ask::After("A".into()),
        section(
            json!([user("u2", 30.0, "And"), ran("c3", 31.0, "running", None)]),
            "A2",
            None,
        ),
    );
    let after = talk.entries(true, &closed);
    assert_eq!(chat::change(&before, &after), (5..6, 3));
    talk.take(
        &Ask::After("A2".into()),
        section(json!([ran("c4", 33.0, "running", None)]), "A3", None),
    );
    assert_eq!(
        chat::change(&after, &talk.entries(true, &closed)),
        (8..8, 1)
    );
}

/// Opened, a row of steps has a line for each after its own; the part of it read later comes
/// in between, and those on show stay the same lines.
#[test]
fn an_open_rows_steps_each_have_a_line_of_their_own() {
    let mut talk = Talk::default();
    talk.take(
        &Ask::Last,
        section(
            json!([
                ran("c2", 20.0, "ok", Some(1.0)),
                ran("c3", 21.0, "ok", Some(1.0)),
                said("a1", 22.0, "Done."),
                ran("c4", 23.0, "running", None),
            ]),
            "A",
            Some("B1"),
        ),
    );
    let lines = |talk: &Talk, working: bool, open: &HashSet<String>| -> Vec<String> {
        let entries = talk.entries(working, open);
        let line = entries.iter().map(|entry| {
            let what = match entry.step {
                Some(at) => format!("step {}", talk.items()[at].id),
                None => "row".into(),
            };
            format!("{what}{}", if entry.last { "." } else { "" })
        });
        line.collect()
    };
    let (closed, open) = (HashSet::new(), HashSet::from(["c3".to_owned()]));
    assert_eq!(lines(&talk, false, &closed), ["row.", "row.", "row."]);
    // The steps of the turn it works on are always out.
    assert_eq!(
        lines(&talk, true, &closed),
        ["row.", "row.", "row", "step c4."]
    );
    assert_eq!(
        lines(&talk, false, &open),
        ["row", "step c2", "step c3.", "row.", "row."]
    );
    let shut = talk.entries(false, &closed);
    let before = talk.entries(false, &open);
    assert_eq!(chat::change(&shut, &before), (1..1, 2));
    talk.take(
        &Ask::Before("B1".into()),
        section(
            json!([user("u1", 10.0, "Then"), ran("c1", 12.0, "ok", Some(1.0))]),
            "not ours",
            None,
        ),
    );
    let after = talk.entries(false, &open);
    assert_eq!(chat::change(&before, &after), (0..1, 3));
    assert!(before[0].same(&after[1]) && !before[0].same(&before[1]));
}

#[test]
fn the_jump_list_has_what_the_user_said_and_finding_looks_in_both_sides() {
    let mut talk = Talk::default();
    talk.take(
        &Ask::Last,
        section(
            json!([
                user("u1", 1.0, "Why does the export\nneed so much memory?"),
                said("a1", 2.0, "It loads the whole table with `load_all` first."),
                user("u2", 3.0, "Write it by page"),
            ]),
            "A",
            Some("B"),
        ),
    );
    let ids = |query: &str| -> Vec<(String, String)> {
        let found = talk.jumps(query).into_iter();
        found.map(|jump| (jump.id, jump.text)).collect()
    };
    let all = [
        ("u1", "Why does the export need so much memory?"),
        ("u2", "Write it by page"),
    ];
    let own = |list: &[(&str, &str)]| -> Vec<(String, String)> {
        list.iter()
            .map(|(id, text)| ((*id).into(), (*text).into()))
            .collect()
    };
    assert_eq!(ids(""), own(&all));
    assert_eq!(ids("  "), own(&all));
    assert_eq!(ids("PAGE"), own(&all[1..]));
    let found = ids("load_ALL");
    assert_eq!(found.len(), 1);
    assert!(
        found[0].0 == "a1" && found[0].1.contains("load_all"),
        "{found:?}"
    );
    assert!(ids("nowhere").is_empty());
}

/// The client asks corral as its contract has it (ranch R71), and hands on its refusal.
#[test]
fn a_transcript_and_an_items_detail_are_read_with_corral() {
    let temp = common::tempdir();
    let calls = temp.path().join("calls");
    let corral = common::script(
        temp.path(),
        "corral",
        &format!(
            r#"#!/bin/sh
printf '%s\n' "$*" >> '{}'
case "$*" in
*"--item c1") printf '%s\n' '{{"ok":true,"item":{{"id":"c1","kind":"other"}},"detail":{{"input":{{"text":"cargo test","truncated":false}},"output":{{"text":"6 passed","truncated":true}},"changes":[{{"file":"a.rs","old":{{"text":"a\n","truncated":false}},"new":{{"text":"b\n","truncated":false}}}}],"text":null}}}}' ;;
*"--item gone") echo '{{"ok":false,"error":"item_not_found","message":"no such item"}}'; exit 1 ;;
*) echo '{{"ok":true,"session":"s","reset":false,"items":[{{"id":"u1","kind":"user","at":1,"text":"Hi","truncated":false,"images":2}}],"after":"A","before":null,"more":true}}' ;;
esac
"#,
            calls.display()
        ),
    );
    let client = Client::local(corral);
    let cancel = AtomicBool::new(false);
    for ask in [Ask::Last, Ask::After("A 1".into()), Ask::Before("B".into())] {
        let section = client.transcript("demo/main", &ask, 50, &cancel).unwrap();
        assert!(section.more && section.items.len() == 1);
    }
    let detail = client.item("demo/main", "c1", &cancel).unwrap();
    assert_eq!(detail.input.unwrap().text, "cargo test");
    assert!(detail.output.unwrap().truncated);
    let changes = detail.changes.unwrap();
    assert_eq!(changes[0].file.as_deref(), Some("a.rs"));
    assert_eq!(changes[0].new.as_ref().unwrap().text, "b\n");
    let gone = client.item("demo/main", "gone", &cancel).unwrap_err();
    assert!(gone.to_string().contains("no such item"), "{gone}");
    assert_eq!(
        std::fs::read_to_string(calls)
            .unwrap()
            .lines()
            .collect::<Vec<_>>(),
        [
            "transcript demo/main --limit 50",
            "transcript demo/main --after A 1 --limit 50",
            "transcript demo/main --before B --limit 50",
            "transcript demo/main --item c1",
            "transcript demo/main --item gone",
        ]
    );
}

/// Whether there is a chat is what corral says of the agent, never its kind; and a status that
/// could not be read says nothing.
#[test]
fn an_agent_has_a_chat_when_corral_says_so() {
    let agent = |more: Value| -> Agent {
        let mut agent = json!({"name": "demo/main", "kind": "claude", "state": "idle"});
        agent
            .as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        serde_json::from_value(agent).unwrap()
    };
    let yes = json!({"supports": {"transcript": true, "answer": false}});
    assert_eq!(agent(yes.clone()).has_transcript(), Some(true));
    assert_eq!(
        agent(json!({"supports": {"transcript": false}})).has_transcript(),
        Some(false)
    );
    // An older corral.
    assert_eq!(agent(json!({})).has_transcript(), Some(false));
    let mut other = agent(yes);
    other.kind = Some("someone-elses".into());
    assert_eq!(other.has_transcript(), Some(true));
    other.error = Some("status: timed out".into());
    assert_eq!(other.has_transcript(), None);
    assert_eq!(agent(json!({"starting": true})).has_transcript(), None);
}

/// Who shows its chat is kept by machine and name; a file from before opens every pane on its
/// terminal, and none is written while nobody chose a chat.
#[test]
fn the_agents_showing_their_chat_are_saved_and_older_files_show_terminals() {
    let temp = common::tempdir();
    let path = temp.path().join("layout.json");
    let (workspace, _) = Workspace::new(Shown::Agent("demo/main".into()));
    let layout = Layout::of(&workspace, |_| Content::Agent {
        name: "demo/main".into(),
        cwd: None,
        instance: None,
    });
    let (mut store, _) = Store::open(Some(path.clone()));
    store.save(&layout);
    let old: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert!(old.get("chats").is_none());
    let (store, saved) = Store::open(Some(path.clone()));
    assert!(store.problem().is_none() && saved.unwrap().chats.is_empty());
    let mut with = layout.clone();
    with.chats.insert((None, "demo/main".into()));
    with.chats
        .insert((Some("studio".into()), "demo/main".into()));
    let (mut store, _) = Store::open(Some(path.clone()));
    store.save(&with);
    let (store, saved) = Store::open(Some(path));
    assert!(store.problem().is_none());
    assert_eq!(saved.unwrap(), with);
}

/// An opened step in lines: a file's changes with a few lines around each, a command and what came
/// of it without its colours, and that corral cut it short where it did.
#[test]
fn an_opened_step_shows_its_changes_or_its_output() {
    let item = |kind: &str, action: &str| -> chat::Item {
        serde_json::from_value(json!({"id": "c", "kind": kind, "at": 1.0, "tool": "T",
            "action": action, "target": "x", "status": "ok", "source": "shell", "text": "git log"}))
        .unwrap()
    };
    let shown = |item: &chat::Item, detail: Value| -> Vec<String> {
        let detail = serde_json::from_value(detail).unwrap();
        chat::lines(item, &detail)
            .iter()
            .map(|line| {
                let mark = match line.tone {
                    chat::Tone::Plain => ' ',
                    chat::Tone::Faint => '.',
                    chat::Tone::Added => '+',
                    chat::Tone::Removed => '-',
                };
                format!("{mark}|{}", line.text)
            })
            .collect()
    };
    let text = |text: &str, truncated: bool| json!({"text": text, "truncated": truncated});
    let old: String = (1..=20).map(|n| format!("line {n}\n")).collect();
    let new = old.replace("line 10\n", "line ten\n\tand more\n");
    let changes = json!({"changes": [{"file": "/w/a.rs", "old": text(&old, false),
        "new": text(&new, false)}]});
    let edit = item("tool", "edit");
    assert_eq!(
        shown(&edit, changes),
        [
            ".|  line 7",
            ".|  line 8",
            ".|  line 9",
            "-|- line 10",
            "+|+ line ten",
            "+|+     and more",
            ".|  line 11",
            ".|  line 12",
            ".|  line 13",
        ]
    );
    // A new file, cut short, and a second one: each under its name.
    let two = json!({"changes": [
        {"file": "a.rs", "old": null, "new": text("one\n", true)},
        {"file": "b.rs", "old": text("two\n", false), "new": text("", false)}]});
    assert_eq!(
        shown(&edit, two),
        [
            ".|a.rs",
            "+|+ one",
            ".|Cut short: corral gives no more of it.",
            ".|b.rs",
            "-|- two"
        ]
    );
    // What it was given is JSON: of a command only that, of another tool what it says.
    let run = item("tool", "run");
    let given = |value: Value| text(&value.to_string(), false);
    let detail = json!({"input": given(json!({"command": "cargo test\ncargo fmt", "timeout": 5})),
        "output": text("\u{1b}[1;32mok\u{1b}[0m 6 passed\r\n\ndone\n", true)});
    assert_eq!(
        shown(&run, detail),
        [
            ".|$ cargo test",
            ".|cargo fmt",
            " |ok 6 passed",
            " |",
            " |done",
            ".|Cut short: corral gives no more of it."
        ]
    );
    // Cut short it is JSON no more: what it was used on says it.
    let detail = json!({"input": text("{\"command\":\"x and mo", true), "output": text("", false)});
    assert_eq!(
        shown(&run, detail),
        [
            ".|$ x",
            ".|Cut short: corral gives no more of it.",
            ".|No output to show."
        ]
    );
    let agent = item("tool", "agent");
    let detail = json!({"input": given(json!({"file": "x", "prompt": "Look\nwell", "depth": 2})),
        "output": text("Found.", false)});
    assert_eq!(
        shown(&agent, detail),
        [".|prompt: Look", ".|well", ".|depth: 2", " |Found."]
    );
    // A picture read gives none, and a call still going on none yet.
    let read = item("tool", "read");
    let detail = || json!({"input": given(json!({"file_path": "x"})), "output": null});
    assert_eq!(shown(&read, detail()), [".|No output to show."]);
    let mut running = read.clone();
    if let chat::What::Tool { status, .. } = &mut running.what {
        *status = chat::Progress::Running;
    }
    assert_eq!(shown(&running, detail()), [".|Nothing yet."]);
    let command = item("command", "run");
    assert_eq!(
        shown(&command, json!({"output": text("clean\n", false)})),
        [" |clean"]
    );
    assert_eq!(
        shown(&command, json!({"output": null})),
        [".|No output to show."]
    );
}
