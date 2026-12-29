//! Private Kanban tasks (P5-253) in throwaway repositories, one whose hooks turn every commit away,
//! with a fake `corral`: chosen, made, handed over by the Loop and done, the repository left as it
//! was. Never the real corral, nor the user's own state directory.
mod common;
use paddock::{
    agents::Status,
    corral::Client,
    kanban::{Column, Fields, Priority, Read, Seen, cache},
    kanban_loop::{self, Delivery, Loop, Loops, Stand, Timing},
    kanban_private::{self, Choice, Found, Private, Said, Tasks, create, said},
};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::AtomicBool,
};

const T: Timing = Timing {
    stuck: 900.0,
    retry: 30.0,
};
const DAY: &str = "2026-12-29";

// Fixture setup only; isolated from the user's Git config so commits never sign or prompt.
fn run_git(dir: &Path, args: &[&str]) -> Output {
    Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c"])
        .arg("commit.gpgsign=false")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap()
}

fn git(dir: &Path, args: &[&str]) -> String {
    let output = run_git(dir, args);
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

/// A repository others share, on a branch of its own name, whose hooks turn plain commits away.
fn shared_repository(temp: &Path) -> PathBuf {
    let repo = temp.join("global-mesh");
    fs::create_dir_all(repo.join("plans")).unwrap();
    git(&repo, &["init", "-q", "-b", "develop"]);
    fs::write(repo.join("README.md"), "mesh\n").unwrap();
    fs::write(repo.join("plans/export-csv.md"), "plan\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "start"]);
    let hooks = repo.join(".git/hooks");
    fs::create_dir_all(&hooks).unwrap();
    common::script(
        &hooks,
        "pre-commit",
        "#!/bin/sh\necho 'needs a ticket' >&2\nexit 1\n",
    );
    let refused = run_git(&repo, &["commit", "-q", "--allow-empty", "-m", "x"]);
    assert!(!refused.status.success(), "the hook lets commits through");
    repo
}

/// All Git has of a repository: what is not committed, every ref and every commit.
fn state_of(repo: &Path) -> [String; 3] {
    [
        git(repo, &["status", "--porcelain", "--ignored"]),
        git(repo, &["for-each-ref"]),
        git(repo, &["log", "--all", "--format=%H %s"]),
    ]
}

fn find(repo: &Path, private: &Private) -> Found {
    let no = AtomicBool::new(false);
    kanban_private::read(
        "git",
        repo.to_str().unwrap(),
        &cache(),
        &private.places(),
        &no,
    )
}

fn tasks_of(repo: &Path, private: &Private) -> Tasks {
    match find(repo, private) {
        Found::Private(tasks) => tasks,
        other => panic!("{other:?}"),
    }
}

fn fields(title: &str, priority: Priority, body: &str) -> Fields {
    Fields {
        title: title.into(),
        priority,
        body: body.into(),
        ..Default::default()
    }
}

fn controller(repo: &Path, status: Status, since: f64) -> Seen {
    Seen {
        name: "global-mesh/main".into(),
        kind: Some("claude".into()),
        cwd: Some(repo.display().to_string()),
        task: None,
        status,
        said_done: false,
        since: Some(since),
        controller: true,
    }
}

fn reply(text: &str) -> Vec<Said> {
    said("global-mesh/main", text).into_iter().collect()
}

/// Which column each id is in.
fn stands(private: &Private, repo: &Path) -> Vec<(String, Column)> {
    let board = private.board(&tasks_of(repo, private), &[], 0.0);
    let mut all: Vec<_> = board
        .columns
        .iter()
        .flatten()
        .map(|card| (card.id.clone(), card.column))
        .collect();
    all.sort_by(|a, b| a.0.cmp(&b.0));
    all
}

/// A private repository with these tasks queued.
fn with_tasks(temp: &Path, ids: &[&str]) -> (PathBuf, Private) {
    let repo = shared_repository(temp);
    let mut private = Private::load(Some(temp.join("state/kanban-private.json")));
    private.choose(&repo, Choice::Private);
    let folder = private.folder(&repo).unwrap();
    for id in ids {
        create(&folder, id, &fields(id, Priority::Medium, ""), DAY).unwrap();
    }
    (repo, private)
}

#[test]
fn private_tasks_go_through_the_loop_and_the_repository_is_left_as_it_was() {
    let temp = common::tempdir();
    let repo = shared_repository(temp.path());
    let before = state_of(&repo);
    let state = temp.path().join("state");
    let mut private = Private::load(Some(state.join("kanban-private.json")));

    // Nothing there and nothing chosen: it can be asked, even with no main branch.
    let found = find(&repo, &private);
    assert!(
        matches!(&found, Found::Git { read: Read::NoMain { .. }, empty: Some(at) } if *at == repo),
        "{found:?}"
    );
    assert_eq!(private.which(&found), None);
    private.choose(&repo, Choice::Private);
    let empty = tasks_of(&repo, &private);
    assert_eq!((empty.name.as_str(), empty.tasks.len()), ("global-mesh", 0));

    // Two made: the second's details have no section of their own, and are all sent still.
    let folder = private.folder(&repo).unwrap();
    assert!(folder.starts_with(&state), "{folder:?}");
    let body = "## 要做的\n- 导出 CSV\n\n## 怎么算做完\n- 能打开\n";
    create(
        &folder,
        "GM-1",
        &fields("Export", Priority::Medium, body),
        DAY,
    )
    .unwrap();
    let plain = fields("Last editor", Priority::High, "看得到最后是谁改的\n");
    create(&folder, "GM-2", &plain, DAY).unwrap();
    assert!(create(&folder, "GM-2", &plain, DAY).is_err());
    let board = private.board(&tasks_of(&repo, &private), &[], 0.0);
    let queued: Vec<_> = board
        .cards(Column::Queued)
        .iter()
        .map(|card| (card.id.as_str(), card.draft, card.priority))
        .collect();
    // High first, and neither a draft.
    assert_eq!(
        queued,
        [
            ("GM-2", false, Some(Priority::High)),
            ("GM-1", false, Some(Priority::Medium))
        ]
    );

    // The fake corral takes a send and keeps its arguments.
    let calls = temp.path().join("calls");
    let corral = common::script(
        temp.path(),
        "corral",
        &format!(
            "#!/bin/sh\nprintf '%s\\0' \"$@\" >> '{}'\necho '{{\"ok\":true}}'\n",
            calls.display()
        ),
    );
    let client = Client::local(corral);
    let mut loops = Loops::load(Some(state.join("kanban-loops.json")));
    let mut lp = Loop::default();
    assert!(lp.add("GM-1") && lp.add("GM-2") && lp.turn(true));
    loops.put(&repo, lp);
    // One round as the view does it: hear, settle, look, and hand over what it says to.
    let round = |private: &mut Private, loops: &mut Loops, agents: &[Seen], told: &[Said], now| {
        private.hear(agents, told, now);
        let tasks = tasks_of(&repo, private);
        let board = private.board(&tasks, agents, now);
        let mut lp = loops.get(&repo);
        kanban_loop::settle(&mut lp, &board);
        let stand = kanban_private::look(&lp, &board, agents, now, &T, None, false);
        if let Stand::Send {
            id,
            title,
            file,
            to,
        } = &stand
        {
            let text = fs::read_to_string(tasks.folder.join(file)).unwrap();
            let words = kanban_private::start_words(id, title, &text);
            assert_eq!(
                kanban_loop::deliver(&client, to, &words, &AtomicBool::new(false)),
                Delivery::Taken { merged: false }
            );
            lp.tasks.retain(|task| task != id);
            lp.sent = Some(kanban_loop::Sent {
                id: id.clone(),
                at: now,
                nudged: None,
            });
            private.begin(&repo, id, now);
        }
        loops.put(&repo, lp);
        stand
    };

    let idle = |since| [controller(&repo, Status::Idle, since)];
    let sent = round(&mut private, &mut loops, &idle(50.0), &[], 100.0);
    assert!(
        matches!(&sent, Stand::Send { id, .. } if id == "GM-1"),
        "{sent:?}"
    );
    let working = [controller(&repo, Status::Working, 101.0)];
    assert_eq!(
        round(&mut private, &mut loops, &working, &[], 110.0),
        Stand::Working {
            id: "GM-1".into(),
            begun: true
        }
    );
    // It says so: to review, and there the loop waits for the user, however long.
    let done = reply("导出好了。\n\nPlan: plans/export-csv.md\nDONE GM-1\n");
    for now in [200.0, 100_000.0] {
        let stand = round(&mut private, &mut loops, &idle(190.0), &done, now);
        assert_eq!(stand, Stand::ToMark { id: "GM-1".into() });
        assert!(stand.needs_you());
        let face = kanban_loop::face(&stand, Some(true), 1, &T);
        assert_eq!(
            face.top,
            kanban_loop::Top::Now(kanban_loop::Doing::Says(
                "Waiting for you to mark it done".into()
            ))
        );
    }
    let tasks = tasks_of(&repo, &private);
    let board = private.board(&tasks, &idle(190.0), 200.0);
    let review = &board.cards(Column::ToReview)[0];
    assert!(review.needs_you && review.id == "GM-1");
    let plan = private.plan(&repo, "GM-1").unwrap();
    assert_eq!(plan, "plans/export-csv.md");
    assert_eq!(
        tasks.plans.get(plan),
        Some(&repo.join("plans/export-csv.md"))
    );
    // Done, by the user: the next goes, and after it nothing is left.
    private.finish(&repo, "GM-1", 100_100.0);
    let next = round(&mut private, &mut loops, &idle(190.0), &done, 100_101.0);
    assert!(
        matches!(&next, Stand::Send { id, .. } if id == "GM-2"),
        "{next:?}"
    );
    let done = reply("DONE GM-2");
    round(&mut private, &mut loops, &idle(100_200.0), &done, 100_201.0);
    private.finish(&repo, "GM-2", 100_300.0);
    assert_eq!(
        round(&mut private, &mut loops, &idle(100_200.0), &done, 100_301.0),
        Stand::Off {
            tasks: 0,
            finished: Some(2)
        }
    );

    // Two sends, in order: what is to be done in them, and no path to look it up at.
    let calls = fs::read_to_string(&calls).unwrap();
    let calls: Vec<&str> = calls.split_terminator('\0').collect();
    let [send, to, first, send_2, to_2, second] = calls.as_slice() else {
        panic!("{calls:?}");
    };
    assert_eq!([*send, *to], ["send", "global-mesh/main"]);
    assert_eq!([*send_2, *to_2], ["send", "global-mesh/main"]);
    assert!(first.starts_with("开始做 GM-1（Export）。"), "{first}");
    assert!(first.contains("\nDONE GM-1\n"), "{first}");
    assert!(first.contains(body.trim_end()), "{first}");
    assert!(first.ends_with("— paddock loop"), "{first}");
    assert!(second.contains("看得到最后是谁改的"), "{second}");
    for words in [first, second] {
        assert!(!words.contains("docs/任务"), "{words}");
        assert!(!words.contains(state.to_str().unwrap()), "{words}");
        assert!(!words.contains("用户在看板上新建"), "{words}");
    }
    assert_eq!(state_of(&repo), before);
}

#[test]
fn what_was_chosen_and_how_far_each_is_are_there_again_and_nothing_goes_twice() {
    let temp = common::tempdir();
    let (repo, mut private) = with_tasks(temp.path(), &["GM-1", "GM-2", "GM-3", "GM-4"]);
    let state = temp.path().join("state");
    private.begin(&repo, "GM-1", 100.0);
    private.finish(&repo, "GM-1", 150.0);
    private.begin(&repo, "GM-2", 200.0);
    let idle = [controller(&repo, Status::Idle, 210.0)];
    private.hear(&idle, &reply("Plan: gone.md\nDONE GM-2"), 211.0);
    private.begin(&repo, "GM-3", 300.0);
    let mut loops = Loops::load(Some(state.join("kanban-loops.json")));
    loops.put(
        &repo,
        Loop {
            on: true,
            tasks: vec!["GM-4".into()],
            sent: Some(kanban_loop::Sent {
                id: "GM-3".into(),
                at: 300.0,
                nudged: None,
            }),
            ..Default::default()
        },
    );

    // As on opening paddock again.
    let private = Private::load(Some(state.join("kanban-private.json")));
    let loops = Loops::load(Some(state.join("kanban-loops.json")));
    assert_eq!(private.choice(&repo), Some(Choice::Private));
    let there = |id: &str, column| (id.to_owned(), column);
    assert_eq!(
        stands(&private, &repo),
        [
            there("GM-1", Column::Done),
            there("GM-2", Column::ToReview),
            there("GM-3", Column::InProgress),
            there("GM-4", Column::Queued),
        ]
    );
    // The plan's name is kept; the file is not there to open.
    let tasks = tasks_of(&repo, &private);
    assert_eq!(private.plan(&repo, "GM-2"), Some("gone.md"));
    assert!(tasks.plans.is_empty());
    let mut lp = loops.get(&repo);
    assert!(lp.on && lp.tasks == ["GM-4"]);
    let board = private.board(&tasks, &idle, 310.0);
    assert!(!kanban_loop::settle(&mut lp, &board).changed);
    assert_eq!(
        kanban_private::look(&lp, &board, &idle, 310.0, &T, None, false),
        Stand::Working {
            id: "GM-3".into(),
            begun: true
        }
    );
}

#[test]
fn only_done_with_its_own_id_counts_and_once_to_review_it_stays() {
    let temp = common::tempdir();
    let (repo, mut private) = with_tasks(temp.path(), &["GM-1", "GM-2", "GM-11"]);
    private.begin(&repo, "GM-1", 100.0);
    let mut hear = |status, since, text: &str| {
        private.hear(&[controller(&repo, status, since)], &reply(text), 500.0);
        stands(&private, &repo)
            .into_iter()
            .find(|(id, _)| id == "GM-1")
            .unwrap()
            .1
    };
    for text in [
        "DONE",
        "DONE GM-2",
        "DONE GM-11",
        "DONE GM-1a",
        "NOT DONE GM-1",
        "DONE GM-1\n还有一处要问你",
        "写完再说 DONE GM-1",
    ] {
        assert_eq!(
            hear(Status::Idle, 200.0, text),
            Column::InProgress,
            "{text}"
        );
    }
    // Said before it was handed over, as when it is started a second time.
    assert_eq!(hear(Status::Idle, 90.0, "DONE GM-1"), Column::InProgress);
    assert_eq!(
        hear(Status::Idle, 210.0, "好了\nDONE GM-1 \n"),
        Column::ToReview
    );
    // What it says or does next does not take it back.
    assert_eq!(hear(Status::Working, 220.0, ""), Column::ToReview);
    assert_eq!(hear(Status::Idle, 230.0, "顺手看了别的"), Column::ToReview);
    assert_eq!(hear(Status::Idle, 240.0, "DONE GM-2"), Column::ToReview);
    // One never handed over is not moved by its id alone.
    assert_eq!(
        stands(&private, &repo).last(),
        Some(&("GM-2".to_owned(), Column::Queued))
    );
}

#[test]
fn it_cannot_be_changed_with_task_files_in_git_nor_with_private_tasks_open() {
    let temp = common::tempdir();
    let mut private = Private::load(Some(temp.path().join("state/kanban-private.json")));
    let already = Some("Tasks are already in Git here".to_owned());
    // On main, or only a draft: shared, without asking, and not to be made private.
    for (name, committed) in [("committed", true), ("draft", false)] {
        let repo = temp.path().join(name);
        fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["commit", "-q", "--allow-empty", "-m", "start"]);
        fs::create_dir_all(repo.join("docs/任务")).unwrap();
        fs::write(repo.join("docs/任务/P1-1-x.md"), "# 任务：x\n").unwrap();
        if committed {
            git(&repo, &["add", "."]);
            git(&repo, &["commit", "-q", "-m", "x"]);
        }
        let found = find(&repo, &private);
        assert_eq!(private.which(&found), Some(Choice::Shared), "{name}");
        assert_eq!(private.fixed(&found, Choice::Private), already, "{name}");
        assert_eq!(private.fixed(&found, Choice::Shared), None, "{name}");
    }
    // Private, with two not done, then one, then none.
    let repo = shared_repository(temp.path());
    private.choose(&repo, Choice::Private);
    let folder = private.folder(&repo).unwrap();
    for id in ["GM-1", "GM-2"] {
        create(&folder, id, &fields(id, Priority::Medium, ""), DAY).unwrap();
    }
    let why = |private: &Private| private.fixed(&find(&repo, private), Choice::Shared);
    assert_eq!(
        why(&private).as_deref(),
        Some("Finish or delete the 2 open tasks first")
    );
    private.begin(&repo, "GM-1", 1.0);
    private.finish(&repo, "GM-1", 2.0);
    assert_eq!(
        why(&private).as_deref(),
        Some("Finish or delete the 1 open task first")
    );
    fs::remove_file(folder.join("GM-2.md")).unwrap();
    assert_eq!(why(&private), None);
    // Changed: Git's reading as ever, with nothing in the way of changing back.
    private.choose(&repo, Choice::Shared);
    let found = find(&repo, &private);
    assert!(
        matches!(
            found,
            Found::Git {
                read: Read::NoMain { .. },
                ..
            }
        ),
        "{found:?}"
    );
    assert_eq!(private.which(&found), Some(Choice::Shared));
    assert_eq!(private.fixed(&found, Choice::Private), None);
}

#[test]
fn back_to_queued_lets_go_of_the_loops_task_as_skip_does() {
    let temp = common::tempdir();
    let (repo, mut private) = with_tasks(temp.path(), &["GM-1", "GM-2"]);
    private.begin(&repo, "GM-1", 100.0);
    let mut lp = Loop {
        on: true,
        tasks: vec!["GM-2".into()],
        sent: Some(kanban_loop::Sent {
            id: "GM-1".into(),
            at: 100.0,
            nudged: None,
        }),
        ..Default::default()
    };
    let agents = [controller(&repo, Status::Idle, 90.0)];
    kanban_private::put_back(&mut private, &mut lp, &repo, "GM-1");
    // Out of the loop, back in Queued, and the loop goes on with the next.
    assert_eq!(
        (lp.sent.clone(), lp.tasks.clone()),
        (None, vec!["GM-2".into()])
    );
    let board = private.board(&tasks_of(&repo, &private), &agents, 200.0);
    let queued: Vec<_> = board
        .cards(Column::Queued)
        .iter()
        .map(|c| c.id.as_str())
        .collect();
    assert_eq!(queued, ["GM-1", "GM-2"]);
    assert!(!kanban_loop::settle(&mut lp, &board).changed);
    let stand = kanban_private::look(&lp, &board, &agents, 200.0, &T, None, false);
    assert!(
        matches!(&stand, Stand::Send { id, .. } if id == "GM-2"),
        "{stand:?}"
    );
    // One the loop did not send leaves the loop's own alone.
    private.begin(&repo, "GM-1", 300.0);
    private.begin(&repo, "GM-2", 301.0);
    lp.tasks.clear();
    lp.sent = Some(kanban_loop::Sent {
        id: "GM-2".into(),
        at: 301.0,
        nudged: None,
    });
    kanban_private::put_back(&mut private, &mut lp, &repo, "GM-1");
    assert_eq!(lp.sent.as_ref().map(|s| s.id.as_str()), Some("GM-2"));
}
