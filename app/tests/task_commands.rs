//! Private tasks through the headless CLI. Only temporary repositories and a private ctl socket.
mod common;
use paddock::{
    kanban::{self, Column},
    kanban_private::{self, Choice, Found, Private},
};
use serde_json::Value;
use std::{fs, path::Path, process::Command, sync::atomic::AtomicBool};

fn cli(home: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_paddock"));
    cmd.args(["ctl", "task"])
        .env("HOME", home)
        .env("XDG_RUNTIME_DIR", home)
        .env("XDG_STATE_HOME", home)
        .env_remove("PADDOCK_INSTANCE")
        .env_remove("PADDOCK_PANE")
        .env("CORRAL_NAME", "mesh/main")
        .env("CORRAL_INSTANCE", "test");
    cmd
}

#[test]
fn no_instance_means_no_task_is_queued() {
    let home = common::short_dir("ptask", 0o700);
    git(&home, &["init", "-q", "-b", "main"]);
    let output = cli(&home)
        .current_dir(&home)
        .args(["new", "--title", "Export"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let reply: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(reply["error"]["code"], "instance_unavailable", "{reply}");
    assert!(!home.join("paddock").exists());
    fs::remove_dir_all(home).unwrap();
}

fn git(repo: &Path, args: &[&str]) -> String {
    let result = Command::new("git")
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(repo)
        .output()
        .unwrap();
    assert!(result.status.success(), "{args:?}: {result:?}");
    String::from_utf8(result.stdout).unwrap()
}

fn tasks(private: &Private, repo: &Path) -> kanban_private::Tasks {
    let Found::Private(tasks) = kanban_private::read(
        "git",
        repo.to_str().unwrap(),
        &kanban::cache(),
        &private.places(),
        &AtomicBool::new(false),
    ) else {
        panic!("no private board")
    };
    tasks
}

#[test]
fn waiting_reason_is_on_the_card_and_survives_a_dialog_edit() {
    let temp = common::tempdir();
    let repo = temp.path().join("orchard");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    let mut private = Private::load(Some(temp.path().join("state/kanban-private.json")));
    private.choose(&repo, Choice::Private);
    let folder = private.folder(&repo).unwrap();
    fs::create_dir_all(&folder).unwrap();
    let text = "# 任务：Export\n\n2026-12-29，用户在看板上新建。\n待用户：CSV or JSON?\n\n正文\n";
    fs::write(folder.join("OR-1.md"), text).unwrap();
    let board = private.board(&tasks(&private, &repo), &[], 0.);
    let card = &board.cards(Column::Queued)[0];
    assert!(card.needs_you && card.clearable());
    assert_eq!(card.asks.as_deref(), Some("CSV or JSON?"));
    let mut fields = kanban_private::editable(text).unwrap();
    assert_eq!(fields.body, "正文\n");
    fields.title = "Export data".into();
    kanban_private::save(&folder, "OR-1.md", text, &fields).unwrap();
    let board = private.board(&tasks(&private, &repo), &[], 0.);
    assert_eq!(board.cards(Column::Queued)[0].asks, card.asks);
}

use paddock::{
    control::Server,
    control_ui::{self, Listed, Model, Plan},
    kanban_loop::{Loop, Sent, Stand, Timing},
    layout::{Shown, Workspace},
};
use std::{io::Write, path::PathBuf, process::Stdio, thread, time::Duration};

struct Board {
    home: PathBuf,
    server: Server,
    private: Private,
    lp: Loop,
    caller: PathBuf,
}

impl Board {
    // The real CLI, socket, request records and decision model. A synthetic corral listing
    // replaces the window's sidebar, with no reliance on the focused pane.
    fn call(&mut self, cwd: &Path, args: &[&str], stdin: &str) -> Value {
        let mut command = cli(&self.home);
        if self.caller.as_os_str().is_empty() {
            command.env_remove("CORRAL_INSTANCE");
        }
        command
            .current_dir(cwd)
            .args(args)
            .args(["--instance", &self.server.id])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        let mut client = command.spawn().unwrap();
        client
            .stdin
            .take()
            .unwrap()
            .write_all(stdin.as_bytes())
            .unwrap();
        let (workspace, _) = Workspace::new(Shown::Empty);
        let listed = [Listed {
            name: "mesh/main".into(),
            instance: Some("test".into()),
            cwd: self.caller.to_str().map(str::to_owned),
            error: false,
        }];
        let instance = self.server.id.clone();
        let model = Model {
            instance: &instance,
            workspace: &workspace,
            facts: &Default::default(),
            listed: &listed,
            startup_cwd: "/elsewhere",
            busy: None,
        };
        let output = thread::spawn(move || client.wait_with_output().unwrap());
        while !output.is_finished() {
            self.server.process_pending(|message, records| {
                match control_ui::plan(&model, message, records.values(), &mut Default::default()) {
                    Plan::Task { repo, task } => {
                        self.private.command(&repo, &task, &self.lp, &[], 5.)
                    }
                    Plan::Reply(value) => value,
                    other => panic!("{other:?}"),
                }
            });
            thread::sleep(Duration::from_millis(2));
        }
        let output = output.join().unwrap();
        let reply: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(output.status.success(), reply["ok"] == true, "{reply}");
        reply
    }
}

#[test]
fn from_cli_to_private_board() {
    // Isolate the server's runtime and state without changing the parallel test runner.
    const CHILD: &str = "PADDOCK_TASK_TEST_HOME";
    let Some(home) = std::env::var_os(CHILD) else {
        let temp = common::short_tempdir();
        let home = temp.path().join("home");
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&home)
            .unwrap();
        let output = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "from_cli_to_private_board", "--nocapture"])
            .env(CHILD, &home)
            .env("HOME", &home)
            .env("XDG_RUNTIME_DIR", &home)
            .env("XDG_STATE_HOME", &home)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    };
    use std::os::unix::fs::DirBuilderExt;
    let home = PathBuf::from(home);
    let repo = home.join("global-mesh");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["commit", "--allow-empty", "-qm", "first"]);
    let worktree = home.join("feature");
    git(
        &repo,
        &["worktree", "add", "-q", worktree.to_str().unwrap()],
    );
    let state = || {
        [
            git(&repo, &["status", "--porcelain", "--ignored"]),
            git(&repo, &["log", "--all", "--oneline"]),
        ]
    };
    let before = state();
    let mut board = Board {
        private: Private::load(kanban_private::kept_path()),
        server: Server::start().unwrap(),
        caller: repo.clone(),
        home,
        lp: Loop::default(),
    };
    let new = [
        "new",
        "--title",
        "Export",
        "--priority",
        "high",
        "--file",
        "-",
        "--request-id",
        "first",
    ];
    let body = "## 用户原话\n导出 CSV\n\n".repeat(1200);
    check_repository_boundary(&mut board, &repo, &worktree);
    board.private.choose(&repo, Choice::Private);
    let created = board.call(&worktree, &new, &body);
    assert_eq!(created["id"], "GM-1", "{created}");
    assert_eq!(board.call(&repo, &new, &body), created);
    let list = board.call(&repo, &["list"], "");
    assert_eq!(list["tasks"].as_array().unwrap().len(), 1);
    let card = &list["tasks"][0];
    assert_eq!(card["column"], "Queued");
    assert_eq!(card["priority"], "high");
    assert_eq!(card["in_loop"], false);
    assert!(card.get("body").is_none());
    let show = ["show", "GM-1"];
    let shown = board.call(&repo, &show, "");
    assert_eq!(shown["ok"], true, "{shown}");
    assert!(shown["task"]["body"] == body);
    let folder = board.private.folder(&repo).unwrap();
    let opened = fs::read_to_string(folder.join("GM-1.md")).unwrap();
    let by = "，mesh/main 新建。\n优先：高\n\n## 用户原话";
    assert!(opened.contains(by), "{opened:.200}");
    let fields = kanban_private::editable(&opened).unwrap();
    let edit = ["edit", "GM-1", "--title", "Export CSV"];
    assert_eq!(board.call(&repo, &edit, "")["ok"], true);
    assert!(matches!(
        kanban_private::save(&folder, "GM-1.md", &opened, &fields),
        Err(kanban::NotChanged::Stale(_))
    ));
    assert_eq!(board.call(&repo, &show, "")["task"]["title"], "Export CSV");
    let edited = fs::read_to_string(folder.join("GM-1.md")).unwrap();
    assert!(edited.contains(by), "{edited:.200}");
    let file = board.home.join("body.md");
    fs::write(&file, "Check CSV\n").unwrap();
    let next = board.call(
        &repo,
        &[
            "new",
            "--title",
            "Check",
            "--waits-for",
            "GM-1",
            "--file",
            file.to_str().unwrap(),
        ],
        "",
    );
    assert_eq!(next["id"], "GM-2");
    assert_eq!(
        board.call(&repo, &["show", "GM-2"], "")["task"]["body"],
        "Check CSV\n"
    );
    assert_eq!(board.call(&repo, &["start", "GM-2"], "")["ok"], false);
    assert_eq!(board.call(&repo, &["start", "GM-1"], "")["ok"], true);
    assert_eq!(board.call(&repo, &edit, "")["ok"], false);
    assert_eq!(
        board.call(&repo, &["ask", "GM-1", "Which columns?"], "")["ok"],
        true
    );
    let read = || Private::load(kanban_private::kept_path());
    let saved = read();
    let view = saved.board(&tasks(&saved, &repo), &[], 5.);
    assert_eq!(
        view.cards(Column::InProgress)[0].asks.as_deref(),
        Some("Which columns?")
    );
    assert_eq!(
        board.call(&repo, &["ask", "GM-1", "--clear"], "")["ok"],
        true
    );
    assert_eq!(board.call(&repo, &show, "")["task"]["needs_you"], false);
    board.lp = Loop {
        on: true,
        sent: Some(Sent {
            id: "GM-1".into(),
            at: 5.,
            nudged: None,
        }),
        tasks: vec!["GM-2".into()],
        ..Default::default()
    };
    assert_eq!(
        board.call(&repo, &["review", "GM-1", "--plan", "plan.md"], "")["ok"],
        true
    );
    let review = board.call(&repo, &show, "");
    assert_eq!(review["task"]["column"], "To review");
    assert_eq!(review["task"]["in_loop"], true);
    assert_eq!(read().plan(&repo, "GM-1"), Some("plan.md"));
    // A failed write must not let the next task go ahead on an in-memory Done.
    let blocked = kanban_private::kept_path()
        .unwrap()
        .with_extension("json.saving");
    fs::create_dir(&blocked).unwrap();
    assert_eq!(board.call(&repo, &["done", "GM-1"], "")["ok"], false);
    assert_eq!(board.call(&repo, &show, "")["task"]["column"], "To review");
    fs::remove_dir(blocked).unwrap();
    assert_eq!(board.call(&repo, &["done", "GM-1"], "")["ok"], true);
    let saved = read();
    let view = saved.board(&tasks(&saved, &repo), &[], 6.);
    assert_eq!(view.cards(Column::Done)[0].id, "GM-1");
    let agents = [kanban::Seen {
        name: "mesh/main".into(),
        cwd: repo.to_str().map(str::to_owned),
        controller: true,
        status: paddock::agents::Status::Idle,
        task: None,
        kind: None,
        since: None,
        said_done: false,
    }];
    paddock::kanban_loop::settle(&mut board.lp, &view);
    assert!(
        matches!(kanban_private::look(&board.lp, &view, &agents, 7., &Timing::DEFAULT, None, false),Stand::Send{id,..} if id=="GM-2")
    );
    assert_eq!(state(), before);
}

fn check_repository_boundary(board: &mut Board, repo: &Path, worktree: &Path) {
    let new = ["new", "--title", "Should not be created"];
    let other = board.home.join("other");
    fs::create_dir(&other).unwrap();
    git(&other, &["init", "-q", "-b", "main"]);
    board.private.choose(&other, Choice::Private);
    let snapshot = || fs::read(kanban_private::kept_path().unwrap()).unwrap();
    let before = snapshot();
    let response = board.call(repo, &new, "");
    assert_eq!(response["error"]["code"], "choose_tasks");
    for args in [&new[..], &["list"][..]] {
        assert_eq!(
            board.call(&other, args, "")["error"]["code"],
            "wrong_repository"
        );
    }
    board.caller.clear();
    assert_eq!(
        board.call(&other, &new, "")["error"]["code"],
        "caller_unresolved"
    );
    board.caller = worktree.to_owned();
    assert_eq!(
        board.call(repo, &["list"], "")["error"]["code"],
        "choose_tasks"
    );
    assert_eq!(snapshot(), before);
    assert!(!board.private.folder(&other).unwrap().exists());
    board.caller = repo.to_owned();
    board.private.choose(repo, Choice::Shared);
    let before = snapshot();
    let shared = board.call(repo, &new, "");
    assert_eq!(shared["error"]["code"], "shared_in_git");
    assert!(
        shared["error"]["message"]
            .as_str()
            .unwrap()
            .contains("docs/任务/")
    );
    assert_eq!(snapshot(), before);
    assert!(!board.private.folder(repo).unwrap().exists());

    // Already shared implicitly, even when the main worktree is on another branch.
    let shared = board.home.join("shared");
    fs::create_dir_all(shared.join("docs/任务")).unwrap();
    git(&shared, &["init", "-q", "-b", "main"]);
    git(&shared, &["commit", "--allow-empty", "-qm", "base"]);
    fs::write(shared.join("docs/任务/T1.md"), "# 任务：First\n").unwrap();
    git(&shared, &["add", "."]);
    git(&shared, &["commit", "-qm", "shared"]);
    git(&shared, &["switch", "-qc", "elsewhere", "HEAD~"]);
    board.caller = shared.clone();
    assert_eq!(
        board.call(&shared, &new, "")["error"]["code"],
        "shared_in_git"
    );
    board.caller = repo.to_owned();
}

#[test]
fn a_dropped_task_remains_in_done_after_reload() {
    let home = common::tempdir();
    let repo = home.path().join("orchard");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    let state = home.path().join("kanban-private.json");
    let mut private = Private::load(Some(state.clone()));
    private.choose(&repo, Choice::Private);
    kanban_private::create(
        &private.folder(&repo).unwrap(),
        "OR-1",
        &kanban::Fields {
            title: "Old".into(),
            ..Default::default()
        },
        "2026-12-29",
    )
    .unwrap();
    private.drop_task(&repo, "OR-1", "Duplicate", 1.);
    let private = Private::load(Some(state));
    let board = private.board(&tasks(&private, &repo), &[], 10.);
    assert_eq!(
        board.cards(Column::Done)[0].dropped.as_deref(),
        Some("Duplicate")
    );
}

#[test]
fn private_ids_come_from_the_name_then_the_largest_number() {
    use kanban_private::next_id;
    for (name, first) in [
        ("global-mesh", "GM-1"),
        ("orchard", "OR-1"),
        ("42-果园", "T-1"),
        ("one_two.three", "OTT-1"),
    ] {
        assert_eq!(next_id(name, std::iter::empty()), first);
    }
    assert_eq!(next_id("orchard", ["GM-001"].into_iter()), "GM-002");
    assert_eq!(
        next_id("orchard", ["GM-010", "GM-002", "GM-009"].into_iter()),
        "GM-011"
    );
    assert_eq!(next_id("orchard", ["P5-9", "P5-10"].into_iter()), "P5-11");
}

#[test]
fn install_tasks_separately_without_changing_the_original_skill() {
    let home = common::tempdir();
    let run = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_paddock"))
            .arg("install-skills")
            .args(args)
            .env("HOME", home.path())
            .env_remove("CLAUDE_CONFIG_DIR")
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        serde_json::from_slice::<Value>(&output.stdout).unwrap()
    };
    let dry = run(&["--dry-run"]);
    assert_eq!(dry["task_items"].as_array().map(Vec::len), Some(3));
    assert!(!home.path().join(".agents").exists());
    assert_eq!(run(&["--yes"])["written"], true);
    for agent in [".claude", ".agents", ".gemini/config"] {
        let dir = home.path().join(agent).join("skills");
        assert_eq!(
            fs::read_to_string(dir.join("paddock/SKILL.md")).unwrap(),
            include_str!("../resources/skills/paddock/SKILL.md")
        );
        let body = fs::read_to_string(dir.join("paddock-tasks/SKILL.md")).unwrap();
        assert!(body.contains("paddock ctl task list") && body.contains("To review"));
    }
    assert_eq!(run(&["--yes"])["written"], false);
    let user = home.path().join(".agents/skills/paddock-tasks/SKILL.md");
    fs::write(&user, "mine").unwrap();
    run(&["--remove", "--yes"]);
    assert_eq!(fs::read_to_string(user).unwrap(), "mine");
    assert!(
        !home
            .path()
            .join(".claude/skills/paddock-tasks/SKILL.md")
            .exists()
    );
}

#[test]
fn who_made_a_task_stays_when_the_dialog_saves_it() {
    let dir = common::short_tempdir();
    let folder = dir.path();
    for by in ["mesh/main 新建。", "用命令新建。", "用户在看板上新建。"] {
        let text = format!("# 任务：Export\n\n2026-12-29，{by}\n待用户：CSV or JSON?\n\n正文\n");
        fs::write(folder.join("OR-1.md"), &text).unwrap();
        let mut fields = kanban_private::editable(&text).unwrap();
        assert_eq!(fields.body, "正文\n");
        fields.priority = kanban::Priority::High;
        let head = format!("# 任务：Export\n\n2026-12-29，{by}\n优先：高\n待用户：CSV or JSON?\n");
        assert_eq!(
            kanban_private::head(Some(&text), &fields, "2027-01-01"),
            head
        );
        kanban_private::save(folder, "OR-1.md", &text, &fields).unwrap();
        let saved = fs::read_to_string(folder.join("OR-1.md")).unwrap();
        assert_eq!(saved, format!("{head}\n正文\n"));
    }
}
