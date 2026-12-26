//! The Overview (DESIGN §13 P5-216): how agents are counted, whose they are, what a waiting one
//! asks, which repositories fold away, and what a fake corral's answers make of it.
mod common;
use paddock::{
    agents::Panel,
    corral::{Agent, Client},
    git::{Head, Summary},
    overview::{self, Ask, Away, Files, Page, State, Who},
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
    overview::page(panel, None, &[], &Files::new(), NOW)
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
fn every_agent_counts_once_in_one_of_three_numbers_and_the_strip_goes_by_urgency() {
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
    assert_eq!((page.needs, page.working, page.idle), (2, 3, 3));
    let strip: Vec<_> = page
        .strip
        .iter()
        .map(|cell| (cell.state, cell.who.name.as_str()))
        .collect();
    assert_eq!(
        strip,
        [
            (State::Waiting, "a/ask"),
            (State::Error, "a/broken"),
            (State::Quiet, "a/quiet"),
            (State::Working, "a/start"),
            (State::Working, "a/work"),
            (State::Reply, "a/said"),
            (State::Idle, "a/idle"),
            (State::Idle, "a/paused"),
        ]
    );
    let row = |name: &str| {
        let row = page.blocks[0].rows.iter().find(|r| r.who.name == name);
        let row = row.unwrap();
        (row.words, row.time.as_str(), row.now.as_str())
    };
    assert_eq!(row("a/work"), ("Working", "4m", "Bash"));
    assert_eq!(row("a/quiet"), ("No output", "18m", "No output for 18m"));
    assert_eq!(row("a/broken"), ("Error", "4m", "status failed"));
    assert_eq!(row("a/said"), ("New reply", "4m", "No reply yet"));
    assert_eq!(row("a/paused"), ("Paused", "1m", "Paused"));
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
fn blocks_stand_by_name_with_their_agents_by_task_and_every_agent_is_there_once() {
    let task = |id: &str| json!({"labels": {"task": id}, "started_by": {"name": "p/main"}});
    let mut hub = agent(
        "voice/hub",
        "v",
        "idle",
        json!({"labels": {"voice": "hub"}}),
    );
    hub.cwd = None;
    let agents = vec![
        agent("p/ten", "elsewhere", "working", task("P5-10")),
        agent("p/nine", "p", "idle", task("P5-9")),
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
            ("p", Some("p/main"), vec!["p/nine", "p/ten", "p/bare"]),
            ("z · one", Some("z/one"), vec![]),
            ("z · two", Some("z/two"), vec![]),
        ]
    );
    assert_eq!(page.strip.len(), 7);
    let labels: Vec<String> = page.blocks[1].rows.iter().map(|r| r.label()).collect();
    assert_eq!(labels, ["P5-9 nine", "P5-10 ten", "bare"]);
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
    assert_eq!(ask.label, "dev · p");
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
    let page = overview::page(&panel, Some("corral: not found"), &[], &Files::new(), NOW);
    let labels: Vec<_> = page.asks.iter().map(|ask| ask.label.as_str()).collect();
    assert_eq!(labels, ["corral", "b · p", "p controller", "a · p"]);
    assert_eq!(page.asks[0].who, None);
    assert_eq!(page.asks[0].code.as_deref(), Some("corral: not found"));
    assert_eq!(page.needs, 3);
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
fn a_block_rests_while_all_its_agents_are_idle_and_have_nothing_new() {
    let rests = |state: &str, more: Value, unread: bool| {
        let mut panel = panel(vec![
            controller("p/main", "p", "idle"),
            agent("p/dev", "p", state, more),
        ]);
        if unread {
            panel.unread.insert("p/dev".into());
        }
        page(&panel).blocks[0].rests()
    };
    assert!(rests("idle", json!({}), false));
    assert!(!rests("idle", json!({}), true));
    assert!(!rests("blocked", json!({}), false));
    assert!(!rests("working", json!({}), false));
    assert!(!rests(
        "working",
        json!({"last_output": NOW - 1080.0}),
        false
    ));
    assert!(!rests("idle", json!({"error": "status failed"}), false));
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
    let orb = tasks("a", "P5-206-orb.md", "# 任务：Desktop voice orb\n");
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
    let page = overview::page(&panel, None, &[], &files, NOW);
    let rows: Vec<_> = page.blocks[0]
        .rows
        .iter()
        .map(|row| (row.label(), row.file.as_deref()))
        .collect();
    assert_eq!(
        rows,
        [
            (
                "P5-206 Desktop voice orb".to_owned(),
                Some::<&Path>(orb.as_path())
            ),
            ("R61 Started by".to_owned(), Some(own.as_path())),
            ("R99 b/none".to_owned(), None),
        ]
    );
}

#[test]
fn another_machines_agents_have_a_line_of_their_own_and_wait_with_the_rest() {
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
        },
        Away {
            name: "spare",
            label: "spare".into(),
            panel: &none,
        },
    ];
    let page = overview::page(&here, None, &away, &Files::new(), NOW);
    assert_eq!((page.needs, page.working, page.idle), (1, 2, 0));
    assert_eq!(shape(&page), [("p", Some("p/main"), vec![])]);
    assert_eq!(page.machines.len(), 1);
    assert_eq!(page.machines[0].label, "linux-box");
    let names: Vec<_> = page.machines[0].rows.iter().map(|r| r.label()).collect();
    assert_eq!(names, ["web/dev", "web/main"]);
    assert_eq!(page.asks[0].label, "web/dev · linux-box");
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
