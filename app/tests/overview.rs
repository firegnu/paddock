//! The Overview (DESIGN §13 P5-216): what its sentence says, whose agents are whose, what a waiting
//! one asks, what `corral history` makes of the timeline, and what a fake corral's answers do.
mod common;
use paddock::{
    agents::Panel,
    corral::{Agent, Client, History, NoHistory},
    git::{Head, Summary},
    overview::{self, Ask, Away, Files, Lane, Page, Past, SPAN, State, Who},
};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const NOW: f64 = 10_000.0;

/// An agent in repository `/r/<repo>`, as corral's JSON has it, `more` over it.
fn agent(name: &str, repo: &str, state: &str, more: Value) -> Agent {
    let mut json = json!({
        "name": name, "kind": "claude", "instance": "i1", "state": state, "cwd": format!("/r/{repo}"),
        "turn_started": NOW - 240.0, "state_started": NOW - 240.0, "last_output": NOW - 1.0,
    });
    for (key, value) in more.as_object().unwrap() {
        json[key] = value.clone();
    }
    serde_json::from_value(json).unwrap()
}

fn controller(name: &str, repo: &str, state: &str) -> Agent {
    agent(name, repo, state, json!({"labels": {"role": "controller"}}))
}

fn by(name: &str) -> Value {
    json!({"started_by": {"name": name, "instance": "i1"}})
}

/// The agents listed, each directory read as its own repository.
fn panel(agents: Vec<Agent>) -> Panel {
    let mut panel = Panel::default();
    let git = agents
        .iter()
        .filter_map(|a| a.cwd.clone())
        .map(|cwd| {
            let summary = Summary {
                main_repository: Some(PathBuf::from(&cwd)),
                head: Head::Branch("main".into()),
                ahead: None,
                changes: None,
                untracked: None,
            };
            (cwd, Some(summary))
        })
        .collect();
    panel.absorb(agents, None, NOW);
    panel.absorb_git(git);
    panel
}

fn page(panel: &Panel) -> Page {
    overview::page(panel, None, None, &[], &Files::new(), NOW)
}

/// The blocks as `(name, controller, agents under it)`.
fn shape(page: &Page) -> Vec<(&str, Option<&str>, Vec<&str>)> {
    page.blocks
        .iter()
        .map(|block| {
            (
                block.name.as_str(),
                block.lead.as_ref().map(|row| row.who.name.as_str()),
                block.rows.iter().map(|row| row.who.name.as_str()).collect(),
            )
        })
        .collect()
}

fn owner(agents: Vec<Agent>, name: &str) -> Option<String> {
    let panel = panel(agents);
    let agent = panel.agents.iter().find(|a| a.name == name).unwrap();
    overview::owner(&panel, agent).map(|a| a.name.clone())
}

#[test]
fn failed_turns_show_the_reason_and_keep_the_message_in_needs_you() {
    for (category, reason) in [
        ("limit", "Hit a usage or rate limit"),
        ("auth", "Sign-in or permission problem"),
        ("network", "Network problem"),
        ("server", "Server error"),
        ("request", "Request rejected"),
        ("unknown", "Stopped with an error"),
        ("future", "Stopped with an error"),
    ] {
        let failure = json!({"category": category, "message": "Example text", "truncated": true});
        let a = agent("a/dev", "a", "idle", json!({"failure": failure}));
        assert!(!format!("{a:?}").contains("Example text"));
        let page = page(&panel(vec![a]));
        let row = page.rows().next().unwrap();
        assert_eq!((row.state, row.now.as_str()), (State::Error, reason));
        assert_eq!(page.asks[0].asks[0].0, reason);
        assert_eq!(page.asks[0].code.as_deref(), Some("Example text…"));
    }
}

#[test]
fn older_and_malformed_failures_on_another_machine() {
    for more in [
        json!({"last_event": "StopFailure"}),
        json!({"failure": {"category": 7}}),
        json!({"failure": false, "last_event": "StopFailure"}),
    ] {
        let remote = panel(vec![agent("a/dev", "a", "idle", more)]);
        let away = Away {
            name: "office",
            label: "Office".into(),
            panel: &remote,
            past: None,
        };
        let page = overview::page(&Panel::default(), None, None, &[away], &Files::new(), NOW);
        let row = page.rows().next().unwrap();
        assert_eq!(row.state, State::Error);
        assert_eq!(row.now, "Stopped with an error");
        assert_eq!(page.asks[0].code, None);
    }
    for more in [json!({}), json!({"failure": null, "last_event": "Stop"})] {
        let page = page(&panel(vec![agent("a/dev", "a", "idle", more)]));
        assert_eq!(page.rows().next().unwrap().state, State::Idle);
        assert!(page.asks.is_empty());
    }
}

#[test]
fn every_agent_that_runs_has_a_line_with_its_state_and_for_how_long() {
    let mut panel = panel(vec![
        agent("a/ask", "a", "blocked", json!({})),
        agent("a/broken", "a", "idle", json!({"error": "status failed"})),
        agent(
            "a/quiet",
            "a",
            "working",
            json!({"last_output": NOW - 1080.0}),
        ),
        agent("a/work", "a", "working", json!({"last_tool": "Bash"})),
        agent("a/start", "a", "starting", json!({"started": NOW - 5.0})),
        agent("a/said", "a", "idle", json!({})),
        agent("a/idle", "a", "idle", json!({})),
        agent(
            "a/paused",
            "a",
            "working",
            json!({"paused": true, "paused_at": NOW - 60.0}),
        ),
        agent("a/gone", "a", "exited", json!({})),
    ]);
    panel.unread.insert("a/said".into());
    let page = page(&panel);
    assert_eq!(page.rows().count(), 8);
    let row = |name: &str| {
        let row = page.rows().find(|r| r.who.name == name).unwrap();
        (row.state, row.words, row.time.as_str(), row.now.as_str())
    };
    let waits = (State::Waiting, "Needs you", "4m", "Waiting for input");
    assert_eq!(row("a/ask"), waits);
    assert_eq!(row("a/start").0, State::Working);
    assert_eq!(row("a/work"), (State::Working, "Working", "4m", "Bash"));
    let quiet = (State::Quiet, "No output", "18m", "No output for 18m");
    assert_eq!(row("a/quiet"), quiet);
    assert_eq!(
        row("a/broken"),
        (State::Error, "Error", "4m", "status failed")
    );
    assert_eq!(
        row("a/said"),
        (State::Reply, "New reply", "4m", "No reply yet")
    );
    assert_eq!(row("a/idle").0, State::Idle);
    assert_eq!(row("a/paused"), (State::Idle, "Paused", "1m", "Paused"));
}

#[test]
fn an_agent_belongs_to_the_controller_that_started_it_whatever_its_repository() {
    let started = || agent("b/dev", "b", "working", by("a/main"));
    let both = || {
        vec![
            controller("a/main", "a", "working"),
            controller("b/main", "b", "working"),
        ]
    };
    let with = |agent: Agent| both().into_iter().chain([agent]).collect::<Vec<_>>();
    assert_eq!(owner(with(started()), "b/dev").as_deref(), Some("a/main"));
    // Started again under its name since: its agents stay with it.
    let mut again = with(started());
    again[0].instance = Some("i2".into());
    assert_eq!(owner(again, "b/dev").as_deref(), Some("a/main"));
    // Nobody said, somebody gone, and an agent that is no controller: its repository's.
    let other = agent("a/other", "a", "working", json!({}));
    for by in [json!({"started_by": null}), json!({}), by("a/gone")] {
        let agents = with(agent("b/dev", "b", "working", by));
        assert_eq!(owner(agents, "b/dev").as_deref(), Some("b/main"));
    }
    let mut agents = with(agent("b/dev", "b", "working", by("a/other")));
    agents.push(other);
    assert_eq!(owner(agents, "b/dev").as_deref(), Some("b/main"));
    // A controller is nobody's, even one another started; and without one there is none.
    let mut second = controller("c/main", "c", "working");
    second.started_by = started().started_by;
    assert_eq!(owner(with(second), "c/main"), None);
    assert_eq!(
        owner(vec![agent("b/dev", "b", "working", json!({}))], "b/dev"),
        None
    );
}

#[test]
fn blocks_stand_by_name_with_the_last_started_first_and_every_agent_is_there_once() {
    let task = |id: &str, started: f64| json!({"labels": {"task": id}, "started_by": {"name": "p/main"}, "started": started});
    let mut hub = agent(
        "voice/hub",
        "v",
        "idle",
        json!({"labels": {"voice": "hub"}}),
    );
    hub.cwd = None;
    let agents = vec![
        agent("p/ten", "elsewhere", "working", task("P5-10", 30.0)),
        agent("p/nine", "p", "idle", task("P5-9", 20.0)),
        controller("p/main", "p", "idle"),
        agent("p/bare", "p", "working", json!({})),
        agent("lone/a", "lone", "working", json!({})),
        controller("z/one", "z", "working"),
        controller("z/two", "z", "working"),
        hub,
    ];
    let mut panel = panel(agents);
    let with_hub = page(&panel);
    assert_eq!(with_hub.blocks.len(), 5);
    panel.tucked = true;
    let page = page(&panel);
    assert_eq!(
        shape(&page),
        [
            ("lone", None, vec!["lone/a"]),
            ("p", Some("p/main"), vec!["p/ten", "p/nine", "p/bare"]),
            ("z · one", Some("z/one"), vec![]),
            ("z · two", Some("z/two"), vec![]),
        ]
    );
    assert_eq!(page.rows().count(), 7);
}

#[test]
fn a_waiting_agent_says_what_it_asks() {
    let asks = |more: Value| -> Ask {
        let waiting = agent("p/dev", "p", "blocked", more);
        page(&panel(vec![waiting])).asks.remove(0)
    };
    let questions = |truncated: bool| {
        json!({"questions": {"truncated": truncated, "items": [
            {"header": "Place", "question": "Where should the orb sit?", "multi_select": false,
             "options": [{"label": "Menu bar", "description": "d"}, {"label": "Pointer"}]},
            {"header": "Size", "question": "", "options": []},
        ]}})
    };
    let ask = asks(questions(false));
    assert_eq!(ask.label, "dev in p");
    assert_eq!(
        (ask.time.as_str(), ask.error, ask.cut),
        ("4m", false, false)
    );
    assert_eq!(
        ask.asks,
        [
            (
                "Where should the orb sit?".to_owned(),
                vec!["Menu bar".to_owned(), "Pointer".to_owned()]
            ),
            ("Size".to_owned(), vec![]),
        ]
    );
    assert!(asks(questions(true)).cut);

    let ask = asks(json!({"command": {"text": "cargo test", "truncated": false}}));
    assert_eq!(ask.asks, [("Wants to run a command".to_owned(), vec![])]);
    assert_eq!((ask.code.as_deref(), ask.cut), (Some("cargo test"), false));
    assert!(asks(json!({"command": {"text": "cargo", "truncated": true}})).cut);

    // Nothing said of it, or in a shape not known: that it waits, never an error.
    for more in [
        json!({}),
        json!({"questions": null, "command": null}),
        json!({"questions": "?", "command": 3, "started_by": []}),
    ] {
        let ask = asks(more);
        assert_eq!(ask.asks, [("Waiting for input".to_owned(), vec![])]);
        assert_eq!((ask.code, ask.error, ask.cut), (None, false, false));
    }

    let ask = asks(json!({"error": "Model request failed"}));
    assert_eq!(ask.asks, [("Stopped with an error".to_owned(), vec![])]);
    assert_eq!(ask.code.as_deref(), Some("Model request failed"));
    assert!(ask.error);
}

#[test]
fn the_longest_wait_comes_first_after_a_corral_that_cannot_be_read() {
    let since = |s: f64| json!({"state_started": NOW - s});
    let panel = panel(vec![
        agent("p/a", "p", "blocked", since(60.0)),
        agent("p/b", "p", "blocked", since(600.0)),
        controller("p/main", "p", "blocked"),
    ]);
    let page = overview::page(
        &panel,
        Some("corral: not found"),
        None,
        &[],
        &Files::new(),
        NOW,
    );
    let labels: Vec<_> = page.asks.iter().map(|ask| ask.label.as_str()).collect();
    assert_eq!(labels, ["corral", "b in p", "p", "a in p"]);
    assert_eq!(page.asks[0].who, None);
    assert_eq!(page.asks[0].code.as_deref(), Some("corral: not found"));
}

#[test]
fn a_repository_stays_a_block_in_its_place_while_an_agent_runs_in_it() {
    let mut panel = panel(vec![
        agent("b/dev", "b", "idle", json!({})),
        agent("a/dev", "a", "idle", json!({})),
        controller("a/main", "a", "idle"),
        controller("c/main", "c", "idle"),
        agent("d/gone", "d", "exited", json!({})),
    ]);
    let blocks = [
        ("a", Some("a/main"), vec!["a/dev"]),
        ("b", None, vec!["b/dev"]),
        ("c", Some("c/main"), vec![]),
    ];
    assert_eq!(shape(&page(&panel)), blocks);
    panel.unread.insert("c/main".into());
    panel.agents[0].state = Some("working".into());
    assert_eq!(shape(&page(&panel)), blocks);
}

#[test]
fn a_topic_is_the_title_without_its_mark_unless_it_only_names_the_program_or_directory() {
    let topic = |kind: &str, title: Value| {
        let mut lead = controller("p/main", "p", "working");
        lead.kind = Some(kind.into());
        lead.title = title.as_str().map(str::to_owned);
        let page = page(&panel(vec![lead]));
        page.blocks[0].lead.as_ref().unwrap().topic.clone()
    };
    assert_eq!(
        topic("claude", json!("✳ Overview page")).as_deref(),
        Some("Overview page")
    );
    for (kind, title) in [
        ("claude", json!(null)),
        ("claude", json!("✳ ")),
        ("claude", json!("✳ Claude Code")),
        ("codex", json!("⠋ codex")),
        ("codex", json!("p")),
        ("pi", json!("π - p")),
    ] {
        assert_eq!(topic(kind, title.clone()), None, "{title}");
    }
    assert_eq!(
        topic("pi", json!("π - Fix it - p")).as_deref(),
        Some("Fix it - p")
    );
}

#[test]
fn a_task_file_gives_its_title_from_the_agents_repository_or_its_controllers() {
    let dir = common::tempdir();
    let tasks = |repo: &str, file: &str, text: &str| {
        let tasks = dir.path().join(repo).join("docs/任务");
        std::fs::create_dir_all(&tasks).unwrap();
        std::fs::write(tasks.join(file), text).unwrap();
        tasks.join(file)
    };
    let orb = tasks(
        "a",
        "P5-206-orb.md",
        "# 任务：`Desktop` voice orb（P5-206）\n",
    );
    let own = tasks("b", "R61-own.md", "# 任务：Started by\n");
    let at = |name: &str, repo: &str, more: Value| {
        let mut agent = agent(name, repo, "working", more);
        agent.cwd = Some(dir.path().join(repo).display().to_string());
        agent
    };
    let task = |id: &str| json!({"labels": {"task": id}, "started_by": {"name": "a/main"}});
    let panel = panel(vec![
        at("a/main", "a", json!({"labels": {"role": "controller"}})),
        at("b/orb", "b", task("P5-206")),
        at("b/own", "b", task("R61")),
        at("b/none", "b", task("R99")),
    ]);
    let files = overview::read_files(&overview::wanted(&panel));
    let page = overview::page(&panel, None, None, &[], &files, NOW);
    let rows: Vec<_> = page.blocks[0]
        .rows
        .iter()
        .map(|row| {
            let id = row.id.as_deref().unwrap();
            (
                row.name.as_str(),
                id,
                row.title.as_str(),
                row.file.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("b/none", "R99", "", None),
            (
                "b/orb",
                "P5-206",
                "Desktop voice orb",
                Some::<&Path>(orb.as_path())
            ),
            ("b/own", "R61", "Started by", Some(own.as_path())),
        ]
    );
}

#[test]
fn another_machines_agents_come_last_under_its_name_and_wait_with_the_rest() {
    let here = panel(vec![controller("p/main", "p", "working")]);
    let there = panel(vec![
        controller("web/main", "web", "working"),
        agent("web/dev", "web", "blocked", json!({})),
    ]);
    let none = Panel::default();
    let away = [
        Away {
            name: "box",
            label: "linux-box".into(),
            panel: &there,
            past: None,
        },
        Away {
            name: "spare",
            label: "spare".into(),
            panel: &none,
            past: None,
        },
    ];
    let page = overview::page(&here, None, None, &away, &Files::new(), NOW);
    assert_eq!(said(&page).0, "One needs you. Two are working.");
    assert_eq!(shape(&page), [("p", Some("p/main"), vec![])]);
    assert_eq!(page.machines.len(), 1);
    assert_eq!(page.machines[0].label, "linux-box");
    let names: Vec<_> = page.rows().map(|r| r.who.name.as_str()).collect();
    assert_eq!(names, ["p/main", "web/dev", "web/main"]);
    assert_eq!(page.asks[0].label, "web/dev on linux-box");
    assert_eq!(
        page.asks[0].who,
        Some(Who {
            machine: Some("box".into()),
            name: "web/dev".into()
        })
    );
}

#[test]
fn what_corral_says_reaches_the_page() {
    let dir = common::tempdir();
    let corral = common::script(
        dir.path(),
        "corral",
        r#"case "$1 $2" in
"ls ") echo '{"ok":true,"agents":[{"name":"p/dev","cwd":"/r/q","started_by":{"name":"p/main","instance":"old"}},{"name":"p/main","cwd":"/r/p","started_by":null}]}' ;;
"status p/dev") echo '{"ok":true,"instance":"i1","kind":"codex","state":"blocked","last_tool":"Bash","command":{"text":"cargo test","truncated":false},"questions":null,"started_by":{"name":"p/main","instance":"old"}}' ;;
*) echo '{"ok":true,"instance":"new","kind":"claude","state":"working","labels":{"role":"controller"},"title":"✳ Merging"}' ;;
esac"#,
    );
    let agents = Client::local(corral).collect().unwrap();
    let page = page(&panel(agents));
    assert_eq!(shape(&page), [("p", Some("p/main"), vec!["p/dev"])]);
    assert_eq!(page.asks[0].code.as_deref(), Some("cargo test"));
    assert_eq!(page.blocks[0].rows[0].now, "Wants to run a command");
    assert_eq!(
        page.blocks[0].lead.as_ref().unwrap().topic.as_deref(),
        Some("Merging")
    );
}

/// The sentence as it reads, and the line under it.
fn said(page: &Page) -> (String, &str) {
    let pieces = page.sentence.pieces.iter().map(|(text, _)| text.as_str());
    (pieces.collect(), &page.sentence.under)
}

#[test]
fn the_sentence_says_who_waits_and_who_works() {
    let since = |s: f64| json!({"state_started": NOW - s, "turn_started": NOW - s});
    let broken = |s: f64| json!({"error": "failed", "state_started": NOW - s});
    let of = |agents: Vec<Agent>| {
        let page = page(&panel(agents));
        let (sentence, under) = said(&page);
        (sentence, under.to_owned())
    };
    let says = |agents: Vec<Agent>, sentence: &str, under: &str| {
        assert_eq!(of(agents), (sentence.to_owned(), under.to_owned()));
    };
    let wait = |name: &str, s: f64| agent(name, "p", "blocked", since(s));
    let work = |name: &str| agent(name, "p", "working", since(37.0));
    let idle = |name: &str, s: f64| agent(name, "p", "idle", since(s));
    says(
        vec![wait("p/a", 360.0), work("p/b"), idle("p/c", 5.0)],
        "One needs you. One is working.",
        "The longest has waited 6 minutes. One is idle.",
    );
    // An error counts with those that wait, and by itself says what it is.
    says(
        vec![
            wait("p/a", 60.0),
            agent("p/b", "p", "idle", broken(7300.0)),
            work("p/c"),
            work("p/d"),
        ],
        "Two need you. Two are working.",
        "The longest has waited 2 hours. No one is idle.",
    );
    says(
        vec![
            agent("p/b", "p", "idle", broken(240.0)),
            idle("p/c", 5.0),
            idle("p/d", 5.0),
        ],
        "One stopped with an error.",
        "The longest has waited 4 minutes. Two are idle.",
    );
    says(
        vec![work("p/a"), idle("p/b", 5.0)],
        "One is working.",
        "No one is waiting for you.",
    );
    // Who stopped last goes by its repository, its task or its name.
    let mut lead = controller("p/main", "p", "idle");
    lead.state_started = Some(NOW - 28.0);
    let mut task = idle("p/t", 1.0);
    task.labels.insert("task".into(), json!("P5-9"));
    says(
        vec![lead.clone(), idle("p/c", 90.0)],
        "All quiet.",
        "Two agents, all idle. p was the last to stop, 28 seconds ago.",
    );
    says(
        vec![lead, task],
        "All quiet.",
        "Two agents, all idle. P5-9 was the last to stop, 1 second ago.",
    );
    says(
        vec![idle("p/c", 90.0)],
        "All quiet.",
        "One agent, idle. It stopped 1 minute ago.",
    );
    says(vec![], "All quiet.", "No agents are running.");
    let many = |n: usize| (0..n).map(|i| work(&format!("p/{i}"))).collect();
    says(
        many(12),
        "Twelve are working.",
        "No one is waiting for you.",
    );
    says(many(13), "13 are working.", "No one is waiting for you.");
    // The numbers alone have their state's colour.
    let page = page(&panel(vec![wait("p/a", 1.0), work("p/b")]));
    let coloured: Vec<_> = page
        .sentence
        .pieces
        .iter()
        .filter_map(|(text, state)| Some((text.as_str(), (*state)?)))
        .collect();
    assert_eq!(coloured, [("One", State::Waiting), ("One", State::Working)]);
}

#[test]
fn a_corral_that_cannot_be_read_is_never_all_quiet() {
    let of = |agents: Vec<Agent>| {
        let panel = panel(agents);
        let page = overview::page(&panel, Some("no corral"), None, &[], &Files::new(), NOW);
        assert_eq!(page.asks[0].who, None);
        said(&page).0
    };
    assert_eq!(of(vec![]), "Can’t read the agents.");
    let idle = agent("p/a", "p", "idle", json!({}));
    assert_eq!(of(vec![idle]), "Can’t read the agents.");
    let work = agent("p/a", "p", "working", json!({}));
    assert_eq!(of(vec![work]), "One is working.");
}

/// `corral history`'s agents as read here at `NOW`.
fn past(agents: Value) -> Past {
    let history = json!({"ok": true, "now": NOW, "oldest": 0.0, "agents": agents});
    Past {
        history: serde_json::from_value::<History>(history).unwrap(),
        ..Past::default()
    }
}

/// A run's segments, each `(state, start, end)` in seconds before `NOW`; one that has not ended
/// ends at a negative time.
fn segments(list: &[(&str, f64, f64)]) -> Value {
    let segment = |(state, start, end): &(&str, f64, f64)| {
        let end = (*end >= 0.0).then_some(NOW - end);
        json!({"state": state, "start": NOW - start, "end": end, "event": null})
    };
    list.iter().map(segment).collect()
}

/// A run of `name`, `from` and `to` in seconds before `NOW`, `more` over it.
fn run(name: &str, (from, to): (f64, f64), list: &[(&str, f64, f64)], more: Value) -> Value {
    let mut run = json!({
        "name": name, "instance": "i1", "kind": "claude", "cwd": "/r/p", "labels": {},
        "started": NOW - from, "started_by": null, "ended": (to >= 0.0).then_some(NOW - to),
        "ended_estimated": false, "segments": segments(list),
    });
    for (key, value) in more.as_object().unwrap() {
        run[key] = value.clone();
    }
    run
}

fn with_past(panel: &Panel, past: &Past) -> Page {
    overview::page(panel, None, Some(past), &[], &Files::new(), NOW)
}

/// A line's stretches as `(state, from, to, now)`.
fn worked(lane: &Lane) -> Vec<(State, f64, f64, bool)> {
    let stretches = lane.stretches.iter();
    stretches.map(|s| (s.state, s.from, s.to, s.now)).collect()
}

#[test]
fn a_line_has_what_the_agent_did_before_and_what_it_does_now() {
    use State::{Waiting, Working};
    let now = |state: &str, since: f64| json!({"state": state, "started": NOW - 30_000.0, "state_started": NOW - since});
    let lane = |now: Value, list: &[(&str, f64, f64)]| {
        let panel = panel(vec![agent("p/a", "p", "working", now)]);
        let past = past(json!([run("p/a", (30_000.0, -1.0), list, json!({}))]));
        with_past(&panel, &past).rows().next().unwrap().lane.clone()
    };
    // It began before the six hours: its line goes on past their edge, as does what it did over
    // it, and what ended before them is left out.
    let list = [
        ("starting", 30_000.0, 29_999.0),
        ("working", 29_999.0, SPAN + 400.0),
        ("idle", SPAN + 400.0, SPAN + 4.0),
        ("working", SPAN + 4.0, 9000.0),
        ("unknown", 9000.0, 8000.0),
        ("starting", 8000.0, 7000.0),
        ("working", 7000.0, 5000.0),
        ("blocked", 5000.0, 4000.0),
        ("exiting", 4000.0, 3000.0),
        ("idle", 3000.0, 600.0),
        ("working", 600.0, -1.0),
    ];
    let before = [
        (Working, SPAN + 4.0, 9000.0, false),
        (Working, 8000.0, 5000.0, false),
        (Waiting, 5000.0, 4000.0, false),
        (Working, 4000.0, 3000.0, false),
    ];
    let working = lane(now("working", 600.0), &list);
    assert_eq!(working.runs, [(30_000.0, 0.0)]);
    let and = |last: &[(State, f64, f64, bool)]| [&before[..], last].concat();
    assert_eq!(worked(&working), and(&[(Working, 600.0, 0.0, true)]));
    // What it does now is by its status: since stopped, since asking, since quiet, and at it for
    // longer than the history says.
    let after = (Working, 600.0, 100.0, false);
    let stopped = lane(now("idle", 100.0), &list);
    assert_eq!(worked(&stopped), and(&[after]));
    let asking = lane(now("blocked", 100.0), &list);
    assert_eq!(worked(&asking), and(&[after, (Waiting, 100.0, 0.0, true)]));
    let mut quiet = now("working", 600.0);
    quiet["last_output"] = json!(NOW - 300.0);
    let quiet = lane(quiet, &list);
    assert_eq!(worked(&quiet), and(&[(State::Quiet, 600.0, 0.0, true)]));
    let longer = lane(now("working", 3500.0), &list);
    let cut = (Working, 4000.0, 3500.0, false);
    assert_eq!(
        worked(&longer),
        [&before[..3], &[cut, (Working, 3500.0, 0.0, true)]].concat()
    );
    // Nobody says since when: since the history's last segment began.
    let mut bare = now("blocked", 0.0);
    bare["state_started"] = json!(null);
    let bare = lane(bare, &list);
    assert_eq!(worked(&bare), and(&[(Waiting, 600.0, 0.0, true)]));
    // Paused, it does nothing.
    let mut paused = now("working", 600.0);
    paused["paused"] = json!(true);
    paused["paused_at"] = json!(NOW - 100.0);
    assert_eq!(worked(&lane(paused, &list)), and(&[after]));
}

#[test]
fn a_short_pause_does_not_break_what_goes_on() {
    use State::{Waiting, Working};
    let now = json!({"state": "working", "started": NOW - 9000.0, "state_started": NOW - 100.0});
    let panel = panel(vec![
        controller("p/main", "p", "idle"),
        agent("p/a", "p", "working", now),
    ]);
    let list = [
        ("working", 9000.0, 8000.0),
        ("idle", 8000.0, 7701.0),
        ("starting", 7701.0, 7600.0),
        ("working", 7600.0, 7000.0),
        // Just as long as a gap is.
        ("idle", 7000.0, 6700.0),
        ("working", 6700.0, 6000.0),
        // Another state in between, and next to a pause.
        ("blocked", 6000.0, 5900.0),
        ("working", 5900.0, 5000.0),
        ("idle", 5000.0, 4900.0),
        ("blocked", 4900.0, 4800.0),
        ("idle", 4800.0, 4700.0),
        ("blocked", 4700.0, 4600.0),
        // What goes on now stands by itself.
        ("idle", 4600.0, 1000.0),
        ("working", 1000.0, 200.0),
        ("idle", 200.0, 100.0),
        ("working", 100.0, -1.0),
    ];
    let before = [("working", 9400.0, 9100.0)];
    let task = [
        ("working", 900.0, 800.0),
        ("idle", 800.0, 700.0),
        ("working", 700.0, 400.0),
    ];
    let by = json!({"labels": {"task": "P5-1"}, "started_by": {"name": "p/main"}});
    let past = past(json!([
        // Another run, which ended only just before.
        run("p/a", (9400.0, 9100.0), &before, json!({"instance": "i0"})),
        run("p/a", (9000.0, -1.0), &list, json!({})),
        run("p/old", (900.0, 400.0), &task, by),
    ]));
    let page = with_past(&panel, &past);
    let lane = &page.rows().find(|row| row.who.name == "p/a").unwrap().lane;
    assert_eq!(
        worked(lane),
        [
            (Working, 9400.0, 9100.0, false),
            (Working, 9000.0, 7000.0, false),
            (Working, 6700.0, 6000.0, false),
            (Waiting, 6000.0, 5900.0, false),
            (Working, 5900.0, 5000.0, false),
            (Waiting, 4900.0, 4600.0, false),
            (Working, 1000.0, 200.0, false),
            (Working, 100.0, 0.0, true),
        ]
    );
    let done = &page.blocks[0].done[0].stretches;
    assert_eq!(done.len(), 1);
    assert_eq!((done[0].from, done[0].to), (900.0, 400.0));
}

#[test]
fn without_a_history_a_line_goes_from_the_start_and_only_says_now() {
    let started = json!({"started": NOW - 500.0});
    let panel = panel(vec![
        agent("p/a", "p", "working", started.clone()),
        agent("p/b", "p", "idle", started),
        agent("p/c", "p", "idle", json!({})),
    ]);
    for past in [None, Some(past(json!([])))] {
        let page = overview::page(&panel, None, past.as_ref(), &[], &Files::new(), NOW);
        let lane = |name: &str| {
            let row = page.rows().find(|row| row.who.name == name).unwrap();
            assert_ne!(row.state, State::Error);
            row.lane.clone()
        };
        assert_eq!(lane("p/a").runs, [(500.0, 0.0)]);
        assert_eq!(worked(&lane("p/a")), [(State::Working, 240.0, 0.0, true)]);
        assert_eq!(lane("p/b").runs, [(500.0, 0.0)]);
        assert_eq!(worked(&lane("p/b")), []);
        assert_eq!(lane("p/c"), Lane::default());
    }
}

#[test]
fn an_agent_started_again_keeps_one_line_with_a_gap_between_its_runs() {
    let again = json!({"instance": "i2", "started": NOW - 1000.0, "state_started": NOW - 200.0});
    let panel = panel(vec![agent("p/a", "p", "idle", again)]);
    let past = past(json!([
        run(
            "p/a",
            (5000.0, 3000.0),
            &[("working", 5000.0, 4000.0), ("idle", 4000.0, 3000.0)],
            json!({"labels": {"task": "P5-1"}}),
        ),
        run(
            "p/a",
            (1000.0, -1.0),
            &[("working", 1000.0, 200.0), ("idle", 200.0, -1.0)],
            json!({"instance": "i2"}),
        ),
    ]));
    let page = with_past(&panel, &past);
    assert_eq!(page.rows().count(), 1);
    let lane = &page.rows().next().unwrap().lane;
    assert_eq!(lane.runs, [(5000.0, 3000.0), (1000.0, 0.0)]);
    assert_eq!(
        worked(lane),
        [
            (State::Working, 5000.0, 4000.0, false),
            (State::Working, 1000.0, 200.0, false),
        ]
    );
}

#[test]
fn a_task_that_ended_is_on_its_controllers_line_if_it_has_one() {
    let dir = common::tempdir();
    let place = |path: &str| {
        let path = dir.path().join(path);
        std::fs::create_dir_all(&path).unwrap();
        path.canonicalize().unwrap()
    };
    // A repository and a worktree of it, as Git lays them out.
    let main = place("p");
    place("p/.git/worktrees/w");
    let worktree = place("w");
    let link = format!("gitdir: {}\n", main.join(".git/worktrees/w").display());
    std::fs::write(worktree.join(".git"), link).unwrap();
    let inside = place("w/app");
    let bare = place("bare");

    let mut lead = controller("p/main", "p", "idle");
    lead.cwd = Some(main.display().to_string());
    let panel = panel(vec![lead, controller("q/main", "q", "idle")]);
    let by = |id: &str, by: Value, cwd: &Path| json!({"labels": {"task": id}, "started_by": by, "cwd": cwd});
    let main_by = json!({"name": "q/main", "instance": "before"});
    let gone = dir.path().join("gone");
    let ended =
        |name: &str, more: Value| run(name, (900.0, 300.0), &[("working", 900.0, 400.0)], more);
    let agents = json!([
        ended("p/dev-1", by("P5-1", json!(null), &worktree)),
        ended("p/dev-2", by("P5-2", json!({"name": "p/gone"}), &inside)),
        // Started by a controller, wherever it was.
        ended("p/dev-3", by("Q3", main_by, &gone)),
        // Its directory is gone, it is in no repository, or it has no task: nobody's.
        ended("p/dev-4", by("P5-4", json!(null), &gone)),
        ended("p/dev-5", by("P5-5", json!(null), &bare)),
        ended(
            "p/test",
            json!({"cwd": worktree, "labels": {"role": "test"}})
        ),
        // It ended before the six hours, or has not ended.
        run(
            "p/dev-6",
            (SPAN + 900.0, SPAN + 1.0),
            &[],
            by("P5-6", json!(null), &worktree)
        ),
        run(
            "p/dev-7",
            (900.0, -1.0),
            &[],
            by("P5-7", json!(null), &worktree)
        ),
        run(
            "p/dev-0",
            (SPAN + 900.0, 60.0),
            &[],
            by("P5-0", json!(null), &worktree)
        ),
    ]);
    let history = json!({"ok": true, "now": NOW, "agents": agents});
    let corral = common::script(dir.path(), "corral", &format!("echo '{history}'"));
    let past = Past::read(&Client::local(corral)).unwrap();
    let page = overview::page(
        &panel,
        None,
        Some(&Past { ahead: 0.0, ..past }),
        &[],
        &Files::new(),
        NOW,
    );
    let done = |block: usize| -> Vec<_> {
        let done = page.blocks[block].done.iter();
        done.map(|d| (d.id.as_str(), d.from, d.to)).collect()
    };
    assert_eq!(page.blocks[0].name, "p");
    assert_eq!(
        done(0),
        [
            ("P5-0", SPAN + 900.0, 60.0),
            ("P5-1", 900.0, 300.0),
            ("P5-2", 900.0, 300.0),
        ]
    );
    assert_eq!(done(1), [("Q3", 900.0, 300.0)]);
    let stretch = &page.blocks[1].done[0].stretches[0];
    assert_eq!(
        (stretch.from, stretch.to, stretch.now),
        (900.0, 400.0, false)
    );
}

/// Two agents on one task are told apart by their names; one alone goes by the task.
#[test]
fn agents_on_the_same_task_go_by_their_own_names() {
    let of = |id: &str| json!({"labels": {"task": id}, "started_by": {"name": "p/main"}});
    let ask = |name: &str, id: &str| agent(name, "p", "blocked", of(id));
    let panel = panel(vec![
        controller("p/main", "p", "idle"),
        ask("p/dev-1", "P5-1"),
        ask("p/review-1", "P5-1"),
        ask("p/dev-2", "P5-2"),
    ]);
    let ended = |name: &str, from: f64, id: &str| run(name, (from, 300.0), &[], of(id));
    let past = past(json!([
        ended("p/dev-3", 900.0, "P5-3"),
        ended("p/review-3", 800.0, "P5-3"),
        ended("p/dev-4", 700.0, "P5-4"),
        ended("p/old-2", 600.0, "P5-2"),
    ]));
    let page = with_past(&panel, &past);
    let done: Vec<_> = page.blocks[0].done.iter().map(|d| d.id.as_str()).collect();
    assert_eq!(done, ["dev-3", "review-3", "P5-4", "old-2"]);
    let mut labels: Vec<_> = page.asks.iter().map(|ask| ask.label.as_str()).collect();
    labels.sort();
    assert_eq!(labels, ["P5-2 in p", "dev-1 in p", "review-1 in p"]);
}

#[test]
fn another_machines_times_go_by_its_own_clock() {
    let ahead = 5000.0;
    let more = json!({"started": NOW + ahead - 900.0, "state_started": NOW + ahead - 60.0});
    let there = panel(vec![agent("web/a", "web", "blocked", more)]);
    let mut past = past(json!([run(
        "web/a",
        (900.0 - ahead, -1.0),
        &[("working", 900.0 - ahead, -1.0)],
        json!({}),
    )]));
    past.history.agents[0].segments[0].end = Some(NOW + ahead - 60.0);
    past.ahead = ahead;
    let away = [Away {
        name: "box",
        label: "box".into(),
        panel: &there,
        past: Some(&past),
    }];
    let here = Panel::default();
    let page = overview::page(&here, None, None, &away, &Files::new(), NOW);
    let lane = &page.rows().next().unwrap().lane;
    assert_eq!(lane.runs, [(900.0, 0.0)]);
    assert_eq!(
        worked(lane),
        [
            (State::Working, 900.0, 60.0, false),
            (State::Waiting, 60.0, 0.0, true),
        ]
    );
}

#[test]
fn a_corral_without_history_is_told_from_one_that_failed() {
    let dir = common::tempdir();
    let read =
        |name: &str, body: &str| Past::read(&Client::local(common::script(dir.path(), name, body)));
    let old = r#"echo '{"ok":false,"error":"usage","message":"unknown command"}'; exit 1"#;
    assert_eq!(read("old", old), Err(NoHistory::Old));
    assert_eq!(read("odd", "echo '{\"ok\":true}'"), Err(NoHistory::Failed));
    assert_eq!(read("broken", "exit 3"), Err(NoHistory::Failed));
    let missing = dir.path().join("none").display().to_string();
    assert_eq!(Past::read(&Client::local(missing)), Err(NoHistory::Failed));
}

#[test]
fn the_keys_go_from_line_to_line_and_round() {
    let started = |s: f64| json!({"started": s});
    let here = panel(vec![
        controller("a/main", "a", "idle"),
        agent("a/old", "a", "idle", started(10.0)),
        agent("a/new", "a", "idle", started(20.0)),
        agent("b/lone", "b", "idle", json!({})),
    ]);
    let there = panel(vec![agent("web/a", "web", "idle", json!({}))]);
    let away = [Away {
        name: "box",
        label: "box".into(),
        panel: &there,
        past: None,
    }];
    let page = overview::page(&here, None, None, &away, &Files::new(), NOW);
    let walk = |down: bool| {
        let mut at: Option<Who> = None;
        let mut names = Vec::new();
        for _ in 0..6 {
            at = page.next(at.as_ref(), down).cloned();
            names.push(at.as_ref().map_or("", |who| &who.name).to_owned());
        }
        names
    };
    assert_eq!(
        walk(true),
        ["a/main", "a/new", "a/old", "b/lone", "web/a", "a/main"]
    );
    assert_eq!(
        walk(false),
        ["web/a", "b/lone", "a/old", "a/new", "a/main", "web/a"]
    );
    // One that has gone: from the edge again.
    let gone = Who {
        machine: None,
        name: "a/gone".into(),
    };
    assert_eq!(page.next(Some(&gone), true).unwrap().name, "a/main");
    assert_eq!(self::page(&Panel::default()).next(None, true), None);
}

/// Whether there is a picture instead of agents (P5-242): of this Mac's `agents`, `read` or not.
fn pictured(here: &Panel, error: Option<&str>, away: &[Away], read: bool) -> bool {
    overview::page(here, error, None, away, &Files::new(), NOW).empty(read)
}

#[test]
fn there_is_a_picture_only_when_nobody_is_to_be_listed_and_corral_can_be_read() {
    let alone = |panel: &Panel| pictured(panel, None, &[], true);
    let nobody = Panel::default();
    assert!(alone(&nobody));
    // Not before the agents were first read, nor while corral cannot be.
    assert!(!pictured(&nobody, None, &[], false));
    assert!(!pictured(&nobody, Some("corral: not found"), &[], true));
    // All idle is a list; one that has exited is nobody.
    assert!(!alone(&panel(vec![agent("a/dev", "a", "idle", json!({}))])));
    assert!(alone(&panel(vec![agent(
        "a/dev",
        "a",
        "exited",
        json!({})
    )])));
    // The voice hub counts only while it is listed.
    let hub = json!({"labels": {"voice": "hub"}});
    let mut hub = panel(vec![agent("voice/hub", "v", "idle", hub)]);
    assert!(!alone(&hub));
    hub.tucked = true;
    assert!(alone(&hub));
    // Nobody on the other machines either, and no pictures waiting to be looked at.
    let there = panel(vec![agent("web/a", "web", "idle", json!({}))]);
    let away = |panel| Away {
        name: "box",
        label: "box".into(),
        panel,
        past: None,
    };
    assert!(!pictured(&nobody, None, &[away(&there)], true));
    assert!(pictured(&nobody, None, &[away(&nobody)], true));
    let look = overview::Pictures {
        folder: "/r/look".into(),
        label: "P1 in r".into(),
        since: NOW - 60.0,
        line: "Look".into(),
        small: "2 pictures".into(),
    };
    let page = overview::page_with(&nobody, None, None, &[], &Files::new(), &[look], NOW);
    assert!(!page.empty(true));
}

const HOUR: f64 = 3600.0;

/// A run on the instance `id` that worked from and to `list`'s times, in seconds before `NOW`.
fn worker(id: &str, list: &[(f64, f64)], more: Value) -> Value {
    let list: Vec<_> = list
        .iter()
        .map(|(from, to)| ("working", *from, *to))
        .collect();
    let (from, to) = (list[0].1, list[list.len() - 1].2);
    let mut run = run(&format!("p/{id}"), (from, to), &list, more);
    run["instance"] = json!(id);
    run
}

/// What the last day comes to for `agents`, whose history is that of this Mac.
fn quiet(agents: Value) -> overview::Quiet {
    let past = Past::new(past(agents).history);
    overview::quiet([(&past, false)].into_iter(), NOW)
}

fn stars(quiet: &overview::Quiet) -> Vec<&str> {
    quiet.stars.iter().map(|star| star.id.as_str()).collect()
}

#[test]
fn a_run_that_worked_a_minute_in_the_last_day_is_a_star() {
    let none = json!({});
    let day = quiet(json!([
        worker(
            "long",
            &[(20.0 * HOUR, 18.0 * HOUR), (9.0 * HOUR, 8.0 * HOUR)],
            json!({"kind": "codex"})
        ),
        worker(
            "short",
            &[
                (3.0 * HOUR, 3.0 * HOUR - 30.0),
                (2.0 * HOUR, 2.0 * HOUR - 29.0)
            ],
            none.clone()
        ),
        worker(
            "minute",
            &[
                (3.0 * HOUR, 3.0 * HOUR - 30.0),
                (2.0 * HOUR, 2.0 * HOUR - 30.0)
            ],
            none.clone()
        ),
        worker(
            "tried",
            &[(6.0 * HOUR, 5.0 * HOUR)],
            json!({"labels": {"role": "test"}})
        ),
        // Only a little of it lies in the last day.
        worker("before", &[(30.0 * HOUR, 24.0 * HOUR - 50.0)], none.clone()),
        run(
            "p/asked",
            (5.0 * HOUR, 4.0 * HOUR),
            &[("blocked", 5.0 * HOUR, 4.0 * HOUR)],
            json!({"instance": "asked"})
        ),
    ]));
    assert_eq!(stars(&day), ["long", "minute"]);
    let long = &day.stars[0];
    assert_eq!(
        (long.kind.as_deref(), long.long),
        (Some("codex"), 3.0 * HOUR)
    );
    // Started again under its name, it is another; the longest at work stay when there are too many.
    let many = |n: usize| {
        let at = 20.0 * HOUR - n as f64 * 600.0;
        worker(
            &format!("r{n}"),
            &[(at, at - 100.0 - n as f64)],
            json!({"name": "p/same"}),
        )
    };
    let day = quiet((0..15).map(many).collect());
    let last: Vec<String> = (3..15).map(|n| format!("r{n}")).collect();
    assert_eq!(stars(&day), last);
}

/// The horses of P5-256: the same runs as the stars, seven at the most, and one all the same when
/// nobody has worked or nobody knows.
#[test]
fn the_seven_that_worked_longest_in_the_last_day_are_the_herd() {
    let run = |n: usize, minutes: f64| {
        let at = 20.0 * HOUR - n as f64 * 3600.0;
        worker(&format!("r{n}"), &[(at, at - 60.0 * minutes)], json!({}))
    };
    let herd = |day: &overview::Quiet| -> Vec<Option<String>> {
        let ids = day.herd().into_iter();
        ids.map(|run| run.map(|run| run.id.clone())).collect()
    };
    let named = |ids: &[&str]| -> Vec<_> { ids.iter().map(|id| Some((*id).to_owned())).collect() };
    let long = [9.0, 30.0, 2.0, 40.0, 0.5, 8.0, 50.0, 7.0, 45.0, 6.0];
    let day = quiet(
        long.iter()
            .enumerate()
            .map(|(n, long)| run(n, *long))
            .collect(),
    );
    assert_eq!(
        herd(&day),
        named(&["r0", "r1", "r3", "r5", "r6", "r7", "r8"])
    );
    let few = quiet(json!([run(1, 5.0), run(2, 0.9), run(3, 1.0)]));
    assert_eq!(herd(&few), named(&["r1", "r3"]));
    let test = worker(
        "t",
        &[(9.0 * HOUR, HOUR)],
        json!({"labels": {"role": "test"}}),
    );
    assert_eq!(herd(&quiet(json!([test]))), [None]);
    assert_eq!(herd(&overview::Quiet::default()), [None]);
}

#[test]
fn it_is_quiet_since_the_last_one_on_any_machine_stopped_working() {
    let none = json!({});
    let ago = |agents| quiet(agents).ago;
    let one = worker("a", &[(9.0 * HOUR, 8.0 * HOUR)], none.clone());
    let idle = run("p/b", (HOUR, 60.0), &[("idle", HOUR, 60.0)], none.clone());
    assert_eq!(ago(json!([one, idle])), Some(8.0 * HOUR));
    // Nobody in the last day, which is not the same as not knowing.
    assert_eq!(ago(json!([idle])), Some(overview::DAY));
    assert_eq!(
        overview::quiet([].into_iter(), NOW),
        overview::Quiet::default()
    );
    // The voice hub's work counts only where it is listed; another machine's by its own clock.
    let of = |agents| Past::new(past(agents).history);
    let hub = of(json!([worker(
        "hub",
        &[(700.0, 300.0)],
        json!({"labels": {"voice": "hub"}})
    )]));
    let mut there = of(json!([worker("there", &[(5.0 * HOUR, HOUR)], none)]));
    there.ahead = 100.0;
    let both = |tucked| overview::quiet([(&hub, tucked), (&there, false)].into_iter(), NOW);
    assert_eq!((both(false).ago, both(false).stars.len()), (Some(300.0), 2));
    assert_eq!(
        (both(true).ago, stars(&both(true))),
        (Some(HOUR + 100.0), vec!["there"])
    );
}

/// The timeline shows what it did when only its own hours were read.
#[test]
fn reading_the_whole_day_changes_nothing_in_the_timeline() {
    let now = json!({"state": "working", "started": NOW - 90_000.0, "state_started": NOW - 60.0});
    let panel = panel(vec![
        controller("p/main", "p", "idle"),
        agent("p/a", "p", "working", now),
    ]);
    // Worked on over the edge with a short pause at it, which joins the two if both are read.
    let long = [
        ("working", 90_000.0, SPAN + 200.0),
        ("idle", SPAN + 200.0, SPAN),
        ("working", SPAN, 9000.0),
        ("idle", 9000.0, 60.0),
        ("working", 60.0, -1.0),
    ];
    let by =
        json!({"labels": {"task": "P5-1"}, "started_by": {"name": "p/main"}, "instance": "i5"});
    let gone =
        json!({"labels": {"task": "P5-2"}, "started_by": {"name": "p/main"}, "instance": "i6"});
    let whole = [
        run("p/a", (90_000.0, -1.0), &long, json!({})),
        run(
            "p/a",
            (80_000.0, 70_000.0),
            &[("working", 80_000.0, 70_000.0)],
            json!({"instance": "i0"}),
        ),
        run(
            "p/old",
            (30_000.0, 5000.0),
            &[("working", 30_000.0, 25_000.0), ("idle", 25_000.0, 5000.0)],
            by.clone(),
        ),
        run(
            "p/gone",
            (50_000.0, 40_000.0),
            &[("working", 50_000.0, 40_000.0)],
            gone,
        ),
    ];
    // What corral says since six hours ago: what ends after that.
    let hours = [
        run("p/a", (90_000.0, -1.0), &long[2..], json!({})),
        run(
            "p/old",
            (30_000.0, 5000.0),
            &[("idle", 25_000.0, 5000.0)],
            by,
        ),
    ];
    let read = Past::new(past(json!(whole)).history);
    let before = past(json!(hours));
    assert_eq!(read.history, before.history);
    assert_eq!(with_past(&panel, &read), with_past(&panel, &before));
    assert_eq!(read.worked.len(), 4);
}

#[test]
fn corral_is_asked_for_the_whole_day() {
    let dir = common::tempdir();
    // Says of one that stopped ten hours ago only when asked that far back, as corral does.
    let body = r#"now=$(date +%s); at=$((now - 36000)); list=
[ "$3" -lt "$at" ] && list='{"name":"p/a","instance":"i","started":'$((at - 900))',"ended":'$at',"segments":[{"state":"working","start":'$((at - 900))',"end":'$at'}]}'
[ "$((now - $3))" -gt 86390 ] || list=
echo '{"ok":true,"now":'$now',"agents":['$list']}'"#;
    let past = Past::read(&Client::local(common::script(dir.path(), "corral", body))).unwrap();
    assert!(past.history.agents.is_empty());
    assert_eq!(past.worked.len(), 1);
    assert_eq!(past.worked[0].long, 900.0);
}
