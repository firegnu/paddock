//! The chat with an agent (DESIGN §13 P5-230) without a window: corral's sections put together, the
//! steps between two messages in one line, what a new section does to the rows on show, and which
//! agents' chats the layout file keeps. Everything said here is made up.
mod common;
use paddock::{
    chat::{self, Ask, Kind, Runs, Section, Talk},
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
                Kind::Time => "time",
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
    assert_eq!(talk.within(&talk.rows(false)[1]), 1);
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
    let words = |row: usize| talk.worked(&talk.rows(false)[row], 1000.0).to_string();
    // From what was said to the end of the last step…
    assert_eq!(words(1), "15s · 1 command");
    // …or from the first step, when nothing of the user's came right before it.
    assert_eq!(words(3), "3m 52s · 2 commands");
    assert_eq!(words(5), "5s · 1 command");
    let live = talk.rows(true);
    let live = live.last().unwrap();
    assert_eq!(talk.worked(live, 478.0).to_string(), "Working 1m 08s");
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
        (
            talk.only_thought(&row),
            talk.worked(&row, 200.0).to_string(),
        )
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
    let worked = "10s · 1 command".to_owned();
    assert_eq!(line(json!([think, run]), false), (false, worked));
    let working = "Working 1m 40s".to_owned();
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
    assert_eq!(talk.worked(&live, 103.0).to_string(), "Working 3s");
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
        // The whole of a file's path is for when it is opened.
        let path = ["read", "edit"]
            .contains(&action)
            .then_some("~/demo/src/lib.rs");
        assert_eq!(step.path.as_deref(), path);
        (step.verb, step.target, step.changed, step.right)
    };
    let none = || (Value::Null, Value::Null);
    // Of a file its name; what else was given, from the agent's directory.
    let words = |verb: &str, changed, right: &str| {
        let file = ["Read", "Edited"].contains(&verb);
        let target = if file { "lib.rs" } else { "src/lib.rs" };
        (
            verb.to_owned(),
            target.to_owned(),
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
    // What took no time to speak of has none told: most of what Codex runs.
    assert_eq!(tool("run", "ok", Some(0.0), none()), words("Ran", None, ""));
    assert_eq!(
        tool("run", "failed", Some(0.04), none()),
        words("Ran", None, "failed")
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

/// A tool named the way code is, as canter names its own, is told in words; other names stay as
/// their agent writes them.
#[test]
fn a_tool_s_name_written_as_code_is_told_in_words() {
    let told = |tool: &str| {
        let mut talk = Talk::default();
        let item = json!({"id": "c1", "kind": "tool", "at": 1.0, "tool": tool, "action": "other",
            "target": null, "truncated": false, "status": "ok", "seconds": null, "added": null,
            "removed": null});
        talk.take(&Ask::Last, section(json!([item]), "A", None));
        chat::step(&talk.items()[0], None, None).unwrap().verb
    };
    assert_eq!(told("backgroundCommandAction"), "Background command action");
    assert_eq!(told("webSearch"), "Web search");
    for name in [
        "exec",
        "WebSearch",
        "search_web",
        "docs.getPage",
        "mcp__docs__getPage",
    ] {
        assert_eq!(told(name), name);
    }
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
    talk.began(Some(25.0));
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
    // The last steps of the turn it works on are always out, with what it said last.
    assert_eq!(
        lines(&talk, true, &closed),
        ["row", "step c2", "step c3", "step a1", "step c4."]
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

fn edited(id: &str, at: f64, file: Option<&str>, status: &str, lines: (Value, Value)) -> Value {
    json!({"id": id, "kind": "tool", "at": at, "tool": "Edit", "action": "edit", "target": file,
        "truncated": false, "status": status, "seconds": 0.1, "added": lines.0, "removed": lines.1})
}

fn read(id: &str, at: f64, file: &str) -> Value {
    json!({"id": id, "kind": "tool", "at": at, "tool": "Read", "action": "read", "target": file,
        "truncated": false, "status": "ok", "seconds": 0.1, "added": null, "removed": null})
}

/// A call there is no more to say of than its name, as Codex's are while they run.
fn called(id: &str, at: f64, tool: &str) -> Value {
    json!({"id": id, "kind": "tool", "at": at, "tool": tool, "action": "other", "target": null,
        "truncated": false, "status": "ok", "seconds": 1.0, "added": null, "removed": null})
}

fn talk(items: Value) -> Talk {
    let mut talk = Talk::default();
    after(&mut talk, items);
    talk
}

/// The lines of the list in words: a row by its kind, what is under it by its id.
fn lines(talk: &Talk, working: bool, open: &[&str]) -> Vec<String> {
    let open = open.iter().map(|id| (*id).to_owned()).collect();
    let entries = talk.entries(working, &open);
    let mut rows = rows(talk, working).into_iter();
    let line = |entry: &chat::Entry| match entry.step {
        Some(at) => format!("- {}", talk.items()[at].id),
        None => rows.next().unwrap(),
    };
    entries.iter().map(line).collect()
}

/// What the agent says on its way goes into the line of the turn's steps, opened in the order it
/// was said; what it said last stays out.
#[test]
fn a_word_on_the_way_goes_in_with_the_steps() {
    let talk = talk(json!([
        user("u1", 100.0, "改成一页一页写。"),
        said("a1", 101.0, "先写测试，确认它现在会失败。"),
        ran("c1", 102.0, "failed", Some(3.0)),
        said("a2", 106.0, "失败的原因对，开始改 `export()`。"),
        ran("c2", 107.0, "ok", Some(5.0)),
        said("a3", 113.0, "改好了。"),
        user("u2", 200.0, "提交吧"),
        ran("c3", 201.0, "ok", Some(1.0)),
        said("a4", 203.0, "提交好了。"),
    ]));
    assert_eq!(
        lines(&talk, false, &[]),
        [
            "you u1",
            "worked a1 c1 a2 c2",
            "agent a3",
            "you u2",
            "worked c3",
            "agent a4"
        ]
    );
    assert_eq!(
        lines(&talk, false, &["c2"])[1..7],
        [
            "worked a1 c1 a2 c2",
            "- a1",
            "- c1",
            "- a2",
            "- c2",
            "agent a3"
        ]
    );
}

/// An agent goes on by itself when something it left running ends: what it told the user before
/// has steps after it then, and must stay.
#[test]
fn only_a_short_word_goes_in_with_the_steps() {
    let long = "很".repeat(121);
    let edge = "短".repeat(120);
    for (text, stays) in [
        (edge.as_str(), false),
        ("看一下 `load_all()` 在哪里用。", false),
        ("One line\nand the next.", false),
        (long.as_str(), true),
        ("改好了。\n\n还没提交。", true),
        ("- 顺序一样\n- 内存小了", true),
        ("这样写：\n\n```\nfor page in pages {}\n```", true),
        ("```\ncargo test\n```", true),
        ("| a | b |\n|-|-|\n| c | d |", true),
        ("## 结论", true),
    ] {
        let talk = talk(json!([
            user("u1", 100.0, "Go"),
            ran("c1", 101.0, "ok", Some(1.0)),
            said("a1", 103.0, text),
            ran("c2", 104.0, "ok", Some(1.0)),
            said("a2", 106.0, "完成。"),
        ]));
        let shown = lines(&talk, false, &[]);
        let expected = match stays {
            true => vec!["you u1", "worked c1", "agent a1", "worked c2", "agent a2"],
            false => vec!["you u1", "worked c1 a1 c2", "agent a2"],
        };
        assert_eq!(shown, expected, "{text}");
    }
}

/// Stopped before it said what came of it, the last thing it said stays out where it was said; in
/// a turn that a long message cuts in two, a word before it goes in with the steps before.
#[test]
fn without_a_conclusion_the_last_word_stays_out() {
    for event in ["interrupted", "error"] {
        let talk = talk(json!([
            user("u1", 100.0, "Go"),
            said("a1", 101.0, "先看代码。"),
            ran("c1", 102.0, "ok", Some(1.0)),
            said("a2", 104.0, "找到了，开始改。"),
            ran("c2", 105.0, "ok", Some(1.0)),
            {"id": "e1", "kind": "event", "at": 107.0, "event": event, "text": null},
        ]));
        assert_eq!(
            lines(&talk, false, &[]),
            ["you u1", "worked a1 c1", "agent a2", "worked c2", "note e1"]
        );
    }
    let talk = talk(json!([
        user("u1", 100.0, "Go"),
        ran("c1", 102.0, "ok", Some(1.0)),
        said("a1", 104.0, "都看完了。"),
        said("a2", 105.0, "一、原因\n\n二、办法"),
        said("a3", 106.0, "开始改。"),
        ran("c2", 107.0, "ok", Some(1.0)),
        said("a4", 109.0, "好了。"),
    ]));
    assert_eq!(
        lines(&talk, false, &[]),
        [
            "you u1",
            "worked c1 a1",
            "agent a2",
            "worked a3 c2",
            "agent a4"
        ]
    );
}

/// At work: the word it said last and its last three steps are out under the line, all of them
/// once it is opened. A word is in the line once the next is said.
#[test]
fn at_work_the_last_word_and_three_steps_are_out() {
    let mut talk = talk(json!([
        user("u1", 100.0, "Go"),
        said("a1", 101.0, "先看代码。"),
        ran("c1", 102.0, "ok", Some(1.0)),
        ran("c2", 103.0, "ok", Some(1.0)),
        said("a2", 104.0, "开始改。"),
        ran("c3", 105.0, "ok", Some(1.0)),
    ]));
    let row = "working a1 c1 c2 a2 c3";
    assert_eq!(
        lines(&talk, true, &[]),
        ["you u1", row, "- c1", "- c2", "- a2", "- c3"]
    );
    assert_eq!(
        lines(&talk, true, &["c1"]),
        ["you u1", row, "- a1", "- c1", "- c2", "- a2", "- c3"]
    );
    after(
        &mut talk,
        json!([
            ran("c4", 106.0, "ok", Some(1.0)),
            ran("c5", 107.0, "running", None)
        ]),
    );
    assert_eq!(
        lines(&talk, true, &[])[2..],
        ["- a2", "- c3", "- c4", "- c5"]
    );
    after(&mut talk, json!([said("a3", 120.0, "都好了。")]));
    assert_eq!(
        lines(&talk, true, &[])[2..],
        ["- c3", "- c4", "- c5", "- a3"]
    );
    assert_eq!(
        lines(&talk, false, &[]),
        ["you u1", "worked a1 c1 c2 a2 c3 c4 c5", "agent a3"]
    );
    // Its next turn began, or something was sent and when it began is not known: what is there is
    // over.
    talk.began(Some(300.0));
    assert_eq!(
        lines(&talk, true, &[])[1..],
        ["worked a1 c1 c2 a2 c3 c4 c5", "agent a3", "working"]
    );
    talk.began(None);
    talk.send("And the docs");
    assert_eq!(
        lines(&talk, true, &[])[1..],
        [
            "worked a1 c1 c2 a2 c3 c4 c5",
            "agent a3",
            "sent And the docs",
            "working"
        ]
    );
}

/// The numbers in a turn's line come from what its steps are, by their action and never by a
/// tool's name; what cannot be told is left out.
#[test]
fn a_turns_line_says_what_was_done() {
    let none = || (Value::Null, Value::Null);
    let line = |steps: Value| {
        let mut items = vec![user("u1", 100.0, "Go")];
        items.extend(steps.as_array().unwrap().iter().cloned());
        let talk = talk(Value::Array(items));
        talk.worked(&talk.rows(false)[1], 1000.0).to_string()
    };
    // The same file twice is one, its lines added up; what was read is not said beside them.
    assert_eq!(
        line(json!([
            read("r1", 101.0, "src/export.rs"),
            edited(
                "e1",
                110.0,
                Some("tests/export.rs"),
                "ok",
                (json!(41), json!(0))
            ),
            edited(
                "e2",
                120.0,
                Some("src/export.rs"),
                "ok",
                (json!(10), json!(9))
            ),
            edited(
                "e3",
                130.0,
                Some("src/export.rs"),
                "ok",
                (json!(8), json!(0))
            ),
            edited("e4", 140.0, Some("src/other.rs"), "failed", none()),
            ran("c1", 150.0, "failed", Some(3.0)),
            ran("c2", 347.0, "ok", Some(5.0)),
        ])),
        "4m 12s · 2 files +59 −9 · 2 commands"
    );
    assert_eq!(
        line(json!([
            read("r1", 101.0, "a.rs"),
            read("r2", 102.0, "b.rs"),
            read("r3", 103.0, "a.rs"),
            ran("c1", 206.0, "ok", None),
        ])),
        "1m 46s · 2 files read · 1 command"
    );
    // Lines not given for one of them, or a file: neither is made up.
    assert_eq!(
        line(json!([
            edited("e1", 101.0, Some("a.rs"), "ok", (json!(1), json!(1))),
            edited("e2", 102.9, Some("b.rs"), "ok", none())
        ])),
        "3s · 2 files"
    );
    assert_eq!(
        line(json!([
            edited("e1", 101.0, None, "ok", (json!(1), json!(1))),
            ran("c1", 103.0, "ok", Some(0.2))
        ])),
        "3s · 1 command"
    );
    // Calls with nothing to tell of them are no commands; alone, they are steps.
    assert_eq!(
        line(json!([
            called("x1", 101.0, "exec"),
            ran("c1", 103.0, "ok", Some(1.0)),
            called("x2", 105.0, "wait"),
        ])),
        "6s · 1 command"
    );
    // Nor is thinking that was no time, or nobody knows how long.
    let unknown = json!({"id": "t2", "kind": "thinking", "at": 102.0, "seconds": null});
    assert_eq!(
        line(json!([
            thought("t1", 101.0, 0.4),
            unknown,
            called("x1", 103.0, "exec"),
            thought("t3", 108.0, 4.0),
            called("x2", 109.0, "wait"),
        ])),
        "10s · 3 steps"
    );
}

/// An item can become another under its id: a call that ended turns into the command it was, and
/// that into one that failed. The line and what is under it are of what it is now.
#[test]
fn the_numbers_follow_a_step_that_becomes_another() {
    let mut talk = talk(json!([
        user("u1", 100.0, "Go"),
        called("x1", 101.0, "exec"),
        called("x2", 102.0, "exec"),
        said("a1", 104.0, "Done."),
    ]));
    let line = |talk: &Talk| talk.worked(&talk.rows(false)[1], 1000.0).to_string();
    assert_eq!(line(&talk), "3s · 2 steps");
    after(&mut talk, json!([ran("x1", 101.0, "ok", Some(1.0))]));
    assert_eq!(line(&talk), "3s · 1 command");
    let lines = (json!(3), json!(1));
    after(
        &mut talk,
        json!([
            ran("x1", 101.0, "failed", Some(1.0)),
            edited("x2", 102.0, Some("a.rs"), "ok", lines)
        ]),
    );
    assert_eq!(line(&talk), "2s · 1 file +3 −1 · 1 command");
    after(
        &mut talk,
        json!([edited(
            "x2",
            102.0,
            Some("a.rs"),
            "failed",
            (Value::Null, Value::Null)
        )]),
    );
    assert_eq!(line(&talk), "2s · 1 command");
    assert_eq!(rows(&talk, false), ["you u1", "worked x1 x2", "agent a1"]);
}

/// Thinking that was no time, or nobody knows how long, is not among the opened steps.
#[test]
fn thinking_of_no_time_is_not_listed() {
    let unknown = json!({"id": "t2", "kind": "thinking", "at": 102.0, "seconds": null});
    let talk = talk(json!([
        user("u1", 100.0, "Go"),
        thought("t1", 101.0, 0.4),
        ran("c1", 102.0, "ok", Some(1.0)),
        unknown,
        thought("t3", 108.0, 4.0),
        said("a1", 109.0, "Done."),
    ]));
    assert_eq!(
        lines(&talk, false, &["c1"]),
        ["you u1", "worked t1 c1 t2 t3", "- c1", "- t3", "agent a1"]
    );
}

/// The time is written between two turns half an hour apart or more, counted from the end of the
/// one before.
#[test]
fn a_long_pause_between_two_turns_has_the_time_in_it() {
    let talk = talk(json!([
        user("u1", 1000.0, "First"),
        ran("c1", 1010.0, "ok", Some(600.0)),
        said("a1", 1620.0, "Done."),
        user("u2", 3419.0, "Soon"),
        said("a2", 3420.0, "Yes."),
        user("u3", 5220.0, "Later"),
    ]));
    assert_eq!(
        rows(&talk, false),
        [
            "you u1",
            "worked c1",
            "agent a1",
            "you u2",
            "agent a2",
            "time",
            "you u3"
        ]
    );
}

/// The chats' width is one for all, kept in the layout file; a file from before has none.
#[test]
fn the_chats_width_is_saved_with_the_layout() {
    let temp = common::tempdir();
    let path = temp.path().join("layout.json");
    let (workspace, _) = Workspace::new(Shown::Agent("demo/main".into()));
    let layout = Layout::of(&workspace, |_| Content::Empty);
    let (mut store, _) = Store::open(Some(path.clone()));
    store.save(&layout);
    let read = || -> Value { serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap() };
    let mut file = read();
    assert!(file.get("chat_width").is_none(), "none was set");
    file["chat_width"] = json!(860.0);
    std::fs::write(&path, file.to_string()).unwrap();
    let (mut store, saved) = Store::open(Some(path.clone()));
    assert!(store.problem().is_none());
    let mut saved = saved.unwrap();
    saved.sidebar_collapsed = true;
    store.save(&saved);
    assert_eq!(read()["chat_width"], json!(860.0));
}

/// A file changed only in part failed, and what was changed in it is told all the same: in its
/// step and in the turn's line. One nothing was changed in has no lines.
#[test]
fn a_file_changed_in_part_has_its_lines_and_failed() {
    let part = edited("e1", 101.0, Some("a.rs"), "failed", (json!(4), json!(1)));
    let not = edited(
        "e2",
        102.0,
        Some("b.rs"),
        "failed",
        (Value::Null, Value::Null),
    );
    let talk = talk(json!([user("u1", 100.0, "Go"), part, not]));
    let step = |at: usize| chat::step(&talk.items()[at], None, None).unwrap();
    assert_eq!((step(1).changed, step(1).failed), (Some((4, 1)), true));
    assert_eq!((step(2).changed, step(2).failed), (None, true));
    let line = talk.worked(&talk.rows(false)[1], 1000.0).to_string();
    assert_eq!(line, "2s · 1 file +4 −1");
}

/// omp gives a file from its directory when it writes it and in full when it edits it: that is
/// one file.
#[test]
fn a_file_given_in_full_and_from_the_agents_directory_is_one() {
    let one = || (json!(1), json!(0));
    let mut talk = talk(json!([
        user("u1", 100.0, "Go"),
        edited("e1", 101.0, Some("src/a.rs"), "ok", one()),
        edited("e2", 102.0, Some("./src/a.rs"), "ok", one()),
        edited("e3", 103.0, Some("/home/me/demo/src/a.rs"), "ok", one()),
        edited("e4", 104.0, Some("/home/me/other/src/a.rs"), "ok", one()),
    ]));
    talk.works_in(Some("/home/me/demo"));
    let line = talk.worked(&talk.rows(false)[1], 1000.0).to_string();
    assert_eq!(line, "4s · 2 files +4 −0");
}

fn runs(model: Option<&str>, effort: Option<&str>) -> Runs {
    Runs {
        model: model.map(str::to_owned),
        effort: effort.map(str::to_owned),
    }
}

#[test]
fn what_the_agent_runs_on_is_as_corral_said_last() {
    let answer = |model: Value, effort: Value| {
        Section::read(json!({
            "ok": true, "name": "demo/main", "instance": "i", "session": "s", "reset": false,
            "model": model, "effort": effort,
            "items": [], "after": "A", "before": "B", "more": false,
        }))
        .unwrap()
    };
    let mut talk = Talk::default();
    assert_eq!(talk.runs(), &Runs::default());
    talk.take(&Ask::Last, answer(json!("claude-opus-5-6"), json!("high")));
    assert_eq!(talk.runs(), &runs(Some("claude-opus-5-6"), Some("high")));
    // Another model with nothing new said, and one told while reading back.
    let next = talk.next();
    talk.take(&next, answer(json!("claude-sonnet-5-6"), json!("low")));
    assert_eq!(talk.runs(), &runs(Some("claude-sonnet-5-6"), Some("low")));
    let older = talk.older().unwrap();
    talk.take(&older, answer(json!("claude-haiku-5-5"), Value::Null));
    assert_eq!(talk.runs(), &runs(Some("claude-haiku-5-5"), None));
    // An older corral says nothing of it.
    after(&mut talk, json!([]));
    assert_eq!(talk.runs(), &Runs::default());
}

#[test]
fn a_model_is_told_by_a_short_name_and_what_is_not_known_by_its_label() {
    let told = |said: Runs, labels: Runs| {
        let told = said.told(&labels);
        (told.model, told.effort)
    };
    let shown = |model: &str, effort: &str| (Some(model.to_owned()), Some(effort.to_owned()));
    let none = Runs::default;
    for (model, name) in [
        ("claude-opus-5-6", "Opus 5.6"),
        ("claude-haiku-5-5-20260901", "Haiku 5.5"),
        ("claude-sonnet-5", "Sonnet 5"),
        ("anthropic/claude-opus-5-6", "Opus 5.6"),
        ("deepseek/deepseek-flash", "deepseek-flash"),
        ("deepseek-flash", "deepseek-flash"),
        ("gpt-6.3-astra", "gpt-6.3-astra"),
        ("gemini-4-neon-high", "gemini-4-neon-high"),
        // Not of the form known: as it is.
        ("claude-3-5-sonnet-20241022", "claude-3-5-sonnet-20241022"),
        ("claude-next", "claude-next"),
        ("opus[1m]", "opus[1m]"),
    ] {
        assert_eq!(
            told(runs(Some(model), None), none()),
            (Some(name.to_owned()), None)
        );
    }
    let labels = || runs(Some("opus[1m]"), Some("high"));
    assert_eq!(
        told(runs(Some("claude-sonnet-5-6"), Some("low")), labels()),
        shown("Sonnet 5.6", "low")
    );
    assert_eq!(told(none(), labels()), shown("opus[1m]", "high"));
    assert_eq!(
        told(runs(Some("claude-opus-5-6"), None), labels()),
        shown("Opus 5.6", "high")
    );
    assert_eq!(
        told(runs(None, Some("max")), labels()),
        shown("opus[1m]", "max")
    );
    assert_eq!(told(none(), none()), (None, None));
    assert_eq!(told(runs(Some(""), Some("")), none()), (None, None));
    // The effort is in the model's name: the label's, maybe of another, is not told as well.
    for model in ["gemini-4-neon-high", "gemini-4-neon-low"] {
        let read = runs(Some(model), None);
        assert_eq!(told(read, labels()), (Some(model.to_owned()), None));
    }
    // Only a name that ends like an effort: both were read.
    assert_eq!(
        told(runs(Some("gpt-6-max"), Some("high")), labels()),
        shown("gpt-6-max", "high")
    );
}
