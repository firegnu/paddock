//! paddock in the menu bar (DESIGN §13 P5-217): what stands by the icon, what the panel lists and
//! leads to, and where it opens.
use paddock::{
    agents::Panel as Agents,
    config::Config,
    corral::Agent,
    git::{Head, Summary},
    menubar::{self, Go, Icon, Panel, Place, Rect, Screen},
    overview::{self, Away, Files, State, TaskFile, Who},
};
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

const NOW: f64 = 10_000.0;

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

fn lead(repo: &str, state: &str, title: &str) -> Agent {
    let more = json!({"labels": {"role": "controller"}, "title": title});
    agent(&format!("{repo}/main"), repo, state, more)
}

fn task(repo: &str, id: &str, state: &str, more: Value) -> Agent {
    let mut agent = agent(&format!("{repo}/{id}"), repo, state, more);
    agent.labels.insert("task".into(), json!(id));
    agent
}

fn agents(agents: Vec<Agent>) -> Agents {
    let mut panel = Agents::default();
    let git = agents.iter().filter_map(|a| a.cwd.clone()).map(|cwd| {
        let summary = Summary {
            main_repository: Some(PathBuf::from(&cwd)),
            head: Head::Branch("main".into()),
            ahead: None,
            changes: None,
            untracked: None,
        };
        (cwd, Some(summary))
    });
    let git = git.collect();
    panel.absorb(agents, None, NOW);
    panel.absorb_git(git);
    panel
}

fn unread(mut panel: Agents, names: &[&str]) -> Agents {
    panel
        .unread
        .extend(names.iter().map(|name| name.to_string()));
    panel
}

fn away(panel: &Agents) -> Away<'_> {
    Away {
        name: "box",
        label: "linux-box".into(),
        panel,
        past: None,
    }
}

fn listed(here: &Agents, error: Option<&str>, there: &[Away], files: &Files) -> Panel {
    Panel::of(&overview::page(here, error, None, there, files, NOW))
}

fn alone(here: &Agents) -> Panel {
    listed(here, None, &[], &Files::new())
}

fn words(panel: &Panel) -> String {
    panel
        .sentence
        .iter()
        .map(|(text, _)| text.as_str())
        .collect()
}

fn who(machine: Option<&str>, name: &str) -> Who {
    Who {
        machine: machine.map(str::to_owned),
        name: name.into(),
    }
}

#[test]
fn the_icon_has_the_number_of_those_that_need_the_user_and_nothing_else() {
    assert_eq!(menubar::icon(0, false), Icon::Plain);
    assert_eq!(menubar::icon(1, false), Icon::Count("1".into()));
    assert_eq!(menubar::icon(9, false), Icon::Count("9".into()));
    assert_eq!(menubar::icon(10, false), Icon::Count("9+".into()));
    for needs in [0, 3] {
        assert_eq!(menubar::icon(needs, true), Icon::Faded);
    }
}

#[test]
fn waiting_and_errors_count_on_every_machine_and_new_replies_do_not() {
    let here = agents(vec![
        lead("p", "working", ""),
        agent("p/a", "p", "blocked", json!({})),
        agent("p/b", "p", "idle", json!({})),
        agent(
            "p/c",
            "p",
            "idle",
            json!({"failure": {"category": "limit"}}),
        ),
    ]);
    let here = unread(here, &["p/b"]);
    let there = agents(vec![agent("w/a", "w", "blocked", json!({}))]);
    let quiet = unread(agents(vec![agent("q/a", "q", "idle", json!({}))]), &["q/a"]);
    let needs = |panel: &Agents| overview::needs_you(panel, NOW);
    assert_eq!((needs(&here), needs(&there), needs(&quiet)), (2, 1, 0));
    // As many as the Overview has waiting.
    let page = overview::page(&here, None, None, &[away(&there)], &Files::new(), NOW);
    assert_eq!(page.asks.len(), needs(&here) + needs(&there));
}

#[test]
fn a_test_run_never_has_an_icon_and_settings_can_take_it_away() {
    assert!(menubar::wanted(true, false));
    assert!(!menubar::wanted(false, false));
    assert!(!menubar::wanted(true, true));
    assert!(Config::default().menu_bar_icon);
    assert!(Config::parse("").unwrap().menu_bar_icon);
    assert!(
        !Config::parse("menu_bar_icon = false")
            .unwrap()
            .menu_bar_icon
    );
    assert!(Config::parse("menu_bar_icon = \"no\"").is_err());
}

#[test]
fn the_panel_lists_who_waits_new_replies_and_those_at_work() {
    let here = agents(vec![
        lead("canter", "working", "✳ Review session resume"),
        task("canter", "P2-204", "working", json!({})),
        task(
            "paddock",
            "P5-218",
            "working",
            json!({"last_output": NOW - 1080.0}),
        ),
        agent(
            "paddock/dev",
            "paddock",
            "blocked",
            json!({"command": {"text": "cargo test\n  --all-targets", "truncated": true}}),
        ),
        lead("paddock", "idle", ""),
        lead("voice", "idle", ""),
        agent("ranch/old", "ranch", "idle", json!({})),
    ]);
    let here = unread(here, &["voice/main"]);
    let title = TaskFile {
        title: "Resume after server restart".into(),
        path: "/r/canter/docs/任务/P2-204.md".into(),
    };
    let files = Files::from([(("/r/canter".into(), "P2-204".into()), title)]);
    let panel = listed(&here, None, &[], &files);
    assert_eq!(words(&panel), "One needs you. Three are working.");
    // How long and how many are idle stand below.
    assert_eq!((panel.under.as_str(), panel.idle), ("", 2));
    let ask = &panel.asks[0];
    assert_eq!(
        (ask.label.as_str(), ask.time.as_str()),
        ("dev in paddock", "4m")
    );
    assert_eq!(ask.question, "Wants to run a command");
    assert_eq!(ask.code.as_deref(), Some("cargo test --all-targets…"));
    assert!(ask.cut && !ask.error);
    let replies: Vec<_> = panel
        .replies
        .iter()
        .map(|l| (l.name.as_str(), l.task))
        .collect();
    assert_eq!(replies, [("voice", false)]);
    assert_eq!(panel.replies[0].reply, "No reply yet");
    let working: Vec<_> = panel
        .working
        .iter()
        .map(|l| (l.name.as_str(), l.title.as_str(), l.time.as_str(), l.state))
        .collect();
    assert_eq!(
        working,
        [
            ("canter", "Working", "4m", State::Working),
            (
                "P2-204",
                "Resume after server restart",
                "4m",
                State::Working
            ),
            ("P5-218", "P5-218", "No output 18m", State::Quiet),
        ]
    );
    assert_eq!(panel.more, 0);
}

/// A session keeps the title it began with, so it says nothing of what a controller does now.
#[test]
fn a_controller_says_what_it_does_and_not_its_sessions_title() {
    let mut busy = lead("p", "working", "Old title");
    busy.last_tool = Some("Bash".into());
    let here = unread(
        agents(vec![busy, lead("q", "idle", "Old title")]),
        &["q/main"],
    );
    let panel = alone(&here);
    let line = |l: &paddock::menubar::Line| (l.name.clone(), l.title.clone(), l.reply.clone());
    let own = |a: &str, b: &str, c: &str| (a.to_owned(), b.to_owned(), c.to_owned());
    assert_eq!(line(&panel.working[0]), own("p", "Bash", ""));
    // What it said stands under its name.
    assert_eq!(line(&panel.replies[0]), own("q", "", "No reply yet"));
}

#[test]
fn two_on_the_same_task_go_by_their_own_names() {
    let on = |name: &str, id: &str| agent(name, "p", "working", json!({"labels": {"task": id}}));
    let here = agents(vec![
        lead("p", "working", "Merging"),
        on("p/dev-1", "P5-1"),
        on("p/review-1", "P5-1"),
        on("p/dev-2", "P5-2"),
    ]);
    let title = |title: &str| TaskFile {
        title: title.into(),
        path: "/r/p/docs/任务/x.md".into(),
    };
    let files = Files::from([
        (("/r/p".into(), "P5-1".into()), title("Quota")),
        (("/r/p".into(), "P5-2".into()), title("Icons")),
    ]);
    let panel = listed(&here, None, &[], &files);
    let mut lines: Vec<_> = panel
        .working
        .iter()
        .map(|l| (l.name.as_str(), l.task, l.title.as_str()))
        .collect();
    lines.sort();
    assert_eq!(
        lines,
        [
            ("P5-2", true, "Icons"),
            ("dev-1", false, "Quota"),
            ("p", false, "Working"),
            ("review-1", false, "Quota"),
        ]
    );
}

#[test]
fn what_the_sentence_leaves_to_the_foot_is_not_said_twice() {
    let quiet = alone(&agents(vec![
        lead("ranch", "idle", ""),
        agent("p/a", "p", "idle", json!({"state_started": NOW - 900.0})),
    ]));
    assert_eq!(words(&quiet), "All quiet.");
    assert_eq!(quiet.under, "ranch was the last to stop, 4 minutes ago.");
    assert_eq!(quiet.idle, 2);
    assert_eq!(quiet.ways(), [Go::Overview]);
    let busy = alone(&agents(vec![lead("p", "working", "")]));
    assert_eq!(busy.under, "No one is waiting for you.");
    let none = alone(&agents(vec![]));
    assert_eq!(none.under, "No agents are running.");
}

#[test]
fn those_at_work_give_way_and_the_rest_are_counted() {
    let of = |waiting: usize, working: usize| {
        let waiting = (0..waiting).map(|i| agent(&format!("p/w{i}"), "p", "blocked", json!({})));
        let working = (0..working).map(|i| agent(&format!("p/a{i}"), "p", "working", json!({})));
        let panel = alone(&agents(waiting.chain(working).collect()));
        (panel.working.len(), panel.more)
    };
    assert_eq!(of(0, 6), (6, 0));
    assert_eq!(of(0, 7), (5, 2));
    assert_eq!(of(2, 7), (5, 2));
    assert_eq!(of(3, 3), (3, 0));
    assert_eq!(of(3, 4), (2, 2));
    assert_eq!(of(4, 15), (2, 13));
}

#[test]
fn a_corral_that_cannot_be_read_is_said_and_leads_nowhere() {
    let there = agents(vec![
        agent("w/dev", "w", "blocked", json!({})),
        agent("w/run", "w", "working", json!({"title": "Building"})),
        task("w", "W1", "working", json!({})),
    ]);
    let panel = listed(
        &Agents::default(),
        Some("no corral"),
        &[away(&there)],
        &Files::new(),
    );
    assert_eq!(words(&panel), "One needs you. Two are working.");
    let asks: Vec<_> = panel
        .asks
        .iter()
        .map(|ask| (ask.label.as_str(), ask.question.as_str(), ask.who.is_some()))
        .collect();
    assert_eq!(
        asks,
        [
            ("corral", "Can’t read the agents", false),
            ("w/dev on linux-box", "Waiting for input", true),
        ]
    );
    assert_eq!(panel.asks[0].code.as_deref(), Some("no corral"));
    let working: Vec<_> = panel
        .working
        .iter()
        .map(|l| (l.name.as_str(), l.title.as_str()))
        .collect();
    assert!(
        working.contains(&("w/run on linux-box", "Building")),
        "{working:?}"
    );
    assert!(
        working.contains(&("W1", "w/W1 on linux-box")),
        "{working:?}"
    );
    assert_eq!(panel.ways()[0], Go::Agent(who(Some("box"), "w/dev")));
    // Alone, it is the whole panel.
    let panel = listed(&Agents::default(), Some("no corral"), &[], &Files::new());
    assert_eq!(words(&panel), "Can’t read the agents.");
    assert_eq!(panel.under, "Trying again by itself.");
    assert_eq!(panel.ways(), [Go::Overview]);
}

#[test]
fn the_keys_go_round_every_way_and_stay_with_who_was_chosen() {
    let of = |waiting: &[&str], working: usize| {
        let waiting = waiting
            .iter()
            .map(|name| agent(name, "p", "blocked", json!({})));
        let working = (0..working).map(|i| agent(&format!("p/a{i}"), "p", "working", json!({})));
        alone(&agents(waiting.chain(working).collect()))
    };
    let panel = of(&["p/w"], 7);
    let ways = panel.ways();
    assert_eq!(ways.len(), 1 + 5 + 1 + 1);
    assert_eq!(ways[0], Go::Agent(who(None, "p/w")));
    assert_eq!(ways[6..], [Go::More, Go::Overview]);
    assert_eq!(panel.next(None, true), ways[0]);
    assert_eq!(panel.next(None, false), Go::Overview);
    assert_eq!(panel.next(Some(&Go::Overview), true), ways[0]);
    assert_eq!(panel.next(Some(&ways[0]), false), Go::Overview);
    // Another comes to wait before it: the next is still the one after it. Gone, from the edge.
    let more = of(&["p/0", "p/w"], 7);
    let at = |go: &Go| more.ways().iter().position(|way| way == go).unwrap();
    assert_eq!(at(&more.next(Some(&ways[0]), true)), at(&ways[0]) + 1);
    assert_eq!(
        of(&[], 1).next(Some(&ways[0]), true),
        Go::Agent(who(None, "p/a0"))
    );
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

/// A laptop's screen, and one to its right that stands higher, each with its menu bar.
fn screens() -> [Screen; 2] {
    [
        Screen {
            id: 1,
            frame: rect(0.0, 0.0, 1500.0, 1000.0),
            visible: rect(0.0, 80.0, 1500.0, 890.0),
        },
        Screen {
            id: 7,
            frame: rect(1500.0, 200.0, 1920.0, 1080.0),
            visible: rect(1500.0, 200.0, 1920.0, 1055.0),
        },
    ]
}

#[test]
fn the_panel_opens_under_the_icon_and_keeps_inside_the_screen() {
    let open = |x: f64| {
        let icon = rect(x, 970.0, 30.0, 30.0);
        menubar::place(icon, (x + 3.0, 1000.0), &screens(), 24.0, 364.0).unwrap()
    };
    assert_eq!(
        open(1000.0),
        Place {
            screen: 1,
            left: 1015.0 - 182.0,
            top: 36.0,
            most: 1000.0 - 36.0 - 80.0 - 10.0,
        }
    );
    assert_eq!(open(1450.0).left, 1500.0 - 10.0 - 364.0);
    assert_eq!(open(20.0).left, 10.0);
    // Over a full screen, whose menu bar only comes down over it.
    let mut full = screens();
    full[0].visible = full[0].frame;
    let icon = rect(1000.0, 963.0, 30.0, 37.0);
    let open = menubar::place(icon, (1010.0, 990.0), &full, 24.0, 364.0).unwrap();
    assert_eq!((open.top, open.most), (43.0, 1000.0 - 43.0 - 10.0));
}

#[test]
fn it_opens_on_the_screen_whose_icon_was_pressed() {
    let second = rect(3380.0, 1255.0, 30.0, 25.0);
    let there = menubar::place(second, (3390.0, 1270.0), &screens(), 24.0, 364.0).unwrap();
    assert_eq!(
        (there.screen, there.left, there.top),
        (7, 1920.0 - 10.0 - 364.0, 31.0)
    );
    // AppKit says where the icon is on the first screen while the second's was pressed.
    let first = rect(1000.0, 970.0, 30.0, 30.0);
    let there = menubar::place(first, (2500.0, 1270.0), &screens(), 24.0, 364.0).unwrap();
    assert_eq!((there.screen, there.left), (7, 1000.0 - 182.0));
    // Opened without the mouse, which is anywhere: under the icon.
    let there = menubar::place(first, (2500.0, 600.0), &screens(), 24.0, 364.0).unwrap();
    assert_eq!((there.screen, there.left), (1, 1015.0 - 182.0));
    assert_eq!(menubar::place(first, (0.0, 0.0), &[], 24.0, 364.0), None);
}

#[test]
fn the_press_that_closed_the_panel_does_not_open_it_again() {
    let closed = Instant::now();
    let after = |ms: u64| closed + Duration::from_millis(ms);
    assert!(menubar::only_closed(Some(closed), after(5)));
    assert!(!menubar::only_closed(Some(closed), after(1000)));
    assert!(!menubar::only_closed(None, closed));
}
