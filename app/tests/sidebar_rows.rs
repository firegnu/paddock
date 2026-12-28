//! Which rows a repository's agents take in the sidebar (P5-227): one alone, a controller with the
//! others under it, or a heading over them; where a repository with no agent lies; and which rows
//! the selection moves through.
use paddock::{
    agents::{Panel, Status},
    card::{self, Line},
    corral::Agent,
};
use std::path::Path;

/// Name, state, and whether it is a controller; each works in `/w/<prefix>`.
fn panel(entries: &[(&str, &str, bool)]) -> Panel {
    let mut panel = Panel::default();
    let agents = entries.iter().map(|(name, state, controller)| {
        let mut labels = serde_json::Map::new();
        if *controller {
            labels.insert("role".into(), "controller".into());
        }
        Agent {
            name: (*name).into(),
            cwd: Some(format!("/w/{}", name.split('/').next().unwrap())),
            state: Some((*state).into()),
            labels,
            ..Default::default()
        }
    });
    panel.absorb(agents.collect(), None, 100.0);
    panel
}

fn workspace(panel: &mut Panel, name: &str, repos: &[&str]) {
    let name = panel.workspaces.create(name).unwrap();
    for repo in repos {
        panel.workspaces.add_repo(&name, Path::new(repo));
    }
}

/// The rows from the top: `= title`, `# heading count`, an agent's full name, `- repository`.
fn rows(panel: &Panel) -> Vec<String> {
    card::lines(panel, None, None, &[], None, 100.0)
        .into_iter()
        .map(|line| match line {
            Line::Workspace(tray) => format!("= {}", tray.name),
            Line::Group(heading) => format!("# {} {}", heading.title, heading.count),
            Line::Agent(card) => card.name,
            Line::Vacant { repo, .. } => format!("- {repo}"),
            other => panic!("not here: {other:?}"),
        })
        .collect()
}

/// The agents the selection visits from the first, going down till it stays.
fn visited(panel: &mut Panel, first: &str) -> Vec<String> {
    panel.select(Some(first.into()));
    let mut names = vec![first.to_owned()];
    loop {
        panel.move_selection(1, 100.0);
        let at = panel.selected.clone().unwrap();
        if names.last() == Some(&at) {
            return names;
        }
        names.push(at);
    }
}

/// The user's own case: `cairn`, with no agent, lay between the workspace's title and `paddock`.
#[test]
fn a_repository_with_no_agent_lies_after_the_others_whatever_its_name() {
    let mut panel = panel(&[("paddock/main", "idle", true), ("ranch/main", "idle", true)]);
    workspace(
        &mut panel,
        "Agent-Tools",
        &["/w/cairn", "/w/paddock", "/w/ranch"],
    );
    assert_eq!(
        rows(&panel),
        ["= Agent-Tools", "paddock/main", "ranch/main", "- cairn"]
    );
}

#[test]
fn a_repository_with_one_agent_is_its_row_alone_and_cannot_be_folded_away() {
    let mut panel = panel(&[("paddock/main", "idle", true), ("tide/dev", "idle", false)]);
    assert_eq!(rows(&panel), ["paddock/main", "tide/dev"]);
    // Folded in a layout kept from when it had more: there still.
    panel.folded.toggle_group(None, "paddock");
    panel.folded.toggle_group(None, "tide");
    assert_eq!(rows(&panel), ["paddock/main", "tide/dev"]);
    assert_eq!(
        visited(&mut panel, "paddock/main"),
        ["paddock/main", "tide/dev"]
    );
}

#[test]
fn a_controller_heads_the_others_and_stays_when_they_are_folded_away() {
    let mut panel = panel(&[
        ("paddock/main", "idle", true),
        ("paddock/a", "working", false),
        ("paddock/b", "blocked", false),
        ("ranch/main", "idle", true),
    ]);
    let all = ["paddock/main", "paddock/b", "paddock/a", "ranch/main"];
    assert_eq!(rows(&panel), all);
    assert_eq!(visited(&mut panel, "paddock/main"), all);
    // Titled with the repository's name; those under it, set in, with their own.
    let titles = |panel: &Panel| -> Vec<(String, Option<String>, bool)> {
        card::lines(panel, None, None, &[], None, 100.0)
            .into_iter()
            .filter_map(|line| match line {
                Line::Agent(card) => Some((card.title, card.who, card.under)),
                _ => None,
            })
            .collect()
    };
    let titled =
        |title: &str, who: Option<&str>, under| (title.to_owned(), who.map(str::to_owned), under);
    assert_eq!(
        titles(&panel),
        [
            titled("paddock", Some("main"), false),
            titled("b", None, true),
            titled("a", None, true),
            titled("ranch", Some("main"), false),
        ]
    );
    // How many are under it, how they are doing, whether they are folded away and whether the
    // active pane's agent is one of them.
    let under = |panel: &Panel, selected| {
        card::lines(panel, None, selected, &[], None, 100.0)
            .into_iter()
            .find_map(|line| match line {
                Line::Agent(card) if card.name == "paddock/main" => card.lead,
                _ => None,
            })
            .map(|lead| (lead.count, lead.bar, lead.folded, lead.showing))
            .unwrap()
    };
    let bar = vec![Status::Waiting, Status::Working];
    assert_eq!(under(&panel, None), (2, bar.clone(), false, false));
    panel.folded.toggle_group(None, "paddock");
    assert_eq!(
        under(&panel, Some("paddock/a")),
        (2, bar.clone(), true, true)
    );
    assert_eq!(under(&panel, Some("paddock/main")), (2, bar, true, false));
    assert_eq!(rows(&panel), ["paddock/main", "ranch/main"]);
    assert_eq!(
        visited(&mut panel, "paddock/main"),
        ["paddock/main", "ranch/main"]
    );
    // From one folded away, up is to its controller.
    panel.select(Some("paddock/a".into()));
    panel.move_selection(-1, 100.0);
    assert_eq!(panel.selected.as_deref(), Some("paddock/main"));
}

#[test]
fn several_agents_without_one_controller_have_a_heading_and_so_do_those_of_no_repository() {
    let mut panel = panel(&[
        ("gull/docs", "idle", false),
        ("gull/parser", "idle", false),
        ("moss/one", "idle", true),
        ("moss/two", "idle", true),
        ("moss/dev", "idle", false),
        ("solo", "idle", false),
    ]);
    let all = [
        "# agents/ 1",
        "solo",
        "# gull/ 2",
        "gull/docs",
        "gull/parser",
        "# moss/ 3",
        "moss/one",
        "moss/two",
        "moss/dev",
    ];
    assert_eq!(rows(&panel), all);
    for group in ["", "gull", "moss"] {
        panel.folded.toggle_group(None, group);
    }
    assert_eq!(rows(&panel), ["# agents/ 1", "# gull/ 2", "# moss/ 3"]);
    panel.folded.toggle_group(None, "gull");
    assert_eq!(
        visited(&mut panel, "gull/docs"),
        ["gull/docs", "gull/parser"]
    );
}

/// Whether `name`'s title goes unwritten, and what the line that stands for its repository says
/// of its star.
fn once(panel: &Panel, name: &str) -> (bool, Option<bool>) {
    let lines = card::lines(panel, None, None, &[], None, 100.0);
    let one = lines.iter().any(|line| match line {
        Line::Workspace(tray) => tray.name == name && tray.one,
        _ => false,
    });
    let stands = lines.iter().find_map(|line| match line {
        Line::Group(heading) => heading.stands,
        Line::Agent(card) => card.lead.as_deref().and_then(|lead| lead.stands),
        _ => None,
    });
    (one, stands)
}

/// P5-243: the workspace `rein` with the repository `rein` alone says the name once.
#[test]
fn a_workspace_of_one_repository_with_its_name_writes_no_title() {
    let panel_of = |entries: &[(&str, &str, bool)], name: &str, repos: &[&str]| {
        let mut panel = panel(entries);
        workspace(&mut panel, name, repos);
        panel
    };
    let alone: &[(&str, &str, bool)] = &[("rein/main", "idle", true)];
    // Whatever the case; one agent, a controller with others under it, or a heading over several.
    let mut rein = panel_of(alone, "Rein", &["/w/rein"]);
    assert_eq!(once(&rein, "Rein"), (true, Some(false)));
    let led = [("rein/main", "idle", true), ("rein/dev", "idle", false)];
    assert_eq!(
        once(&panel_of(&led, "rein", &["/w/rein"]), "rein"),
        (true, Some(false))
    );
    let headed = [("rein/a", "idle", false), ("rein/b", "idle", false)];
    assert_eq!(
        once(&panel_of(&headed, "rein", &["/w/rein"]), "rein"),
        (true, Some(false))
    );
    // Its star is on that line.
    rein.workspaces.star("Rein", true);
    assert_eq!(once(&rein, "Rein"), (true, Some(true)));
    // Folded, it is a pile with its name.
    rein.folded.toggle_workspace("Rein");
    assert_eq!(once(&rein, "Rein"), (false, None));
    // Another name, or another repository in it, with an agent or without: the title is there.
    for (name, repos) in [
        ("Tools", &["/w/rein"][..]),
        ("rein", &["/w/rein", "/w/cairn"][..]),
    ] {
        assert_eq!(once(&panel_of(alone, name, repos), name), (false, None));
    }
    let two = [("rein/main", "idle", true), ("ranch/main", "idle", true)];
    let two = panel_of(&two, "rein", &["/w/rein", "/w/ranch"]);
    assert_eq!(once(&two, "rein"), (false, None));
}
