//! The Cairn tab's reads and its Adopt, through a fake `cairn` and made-up JSON (DESIGN §13
//! P5-55, P5-79, P5-110, P5-118); never the real one.
mod common;
use paddock::cairn::{
    self, Adopting, Body, Day, Entry, Fired, Folds, Found, Full, Group, LESSONS, Ledger, Note,
    OPEN_AT_FIRST, PAGE, Read, Records, Session, adopt, note, read, shown,
};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::AtomicBool,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// When the tab reads: 2026-10-10T09:45:00Z.
fn now() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_791_625_500)
}

/// The clock the tab reads by: eight hours east of UTC, where that is 17:45 on Saturday.
fn east(_: i64) -> i64 {
    8 * 3600
}

/// A fake cairn that logs each call after the directory it ran in, and answers a command from the
/// files beside it: `<command>.out`, `<command>.err` and `<command>.code`, the command being its
/// first word, and for `show <ID>` `show-<ID>`.
fn cairn(dir: &Path) -> String {
    common::script(
        dir,
        "cairn",
        r##"#!/bin/sh
root=$(dirname "$0")
printf '%s|%s\n' "$(pwd -P)" "$*" >> "$root/calls"
name=$1
case "$2" in ''|--*) ;; *) name="$1-$2" ;; esac
if [ -f "$root/$name.err" ]; then cat "$root/$name.err" >&2; fi
if [ -f "$root/$name.out" ]; then cat "$root/$name.out"; fi
if [ -f "$root/$name.code" ]; then exit "$(cat "$root/$name.code")"; fi
exit 0
"##,
    )
}

/// The calls so far, forgotten once told.
fn calls(bin: &Path) -> Vec<String> {
    let path = bin.join("calls");
    let text = fs::read_to_string(&path).unwrap_or_default();
    let _ = fs::remove_file(&path);
    text.lines().map(str::to_owned).collect()
}

/// What `cairn status --json` prints, with what the tab does not use left in.
fn status(claude: bool, codex: bool, project: &str, pending: u64) -> String {
    serde_json::json!({
        "agents": {
            "claude": { "config_path": "/h/.claude/settings.json", "installed": claude },
            "codex": { "config_path": "/h/.codex/hooks.json", "installed": codex },
        },
        "stable_path": { "path": "/h/.local/share/cairn/bin/cairn", "valid": true },
        "project": { "key": "/r/.git", "database_path": "/h/cairn.db", "status": project },
        "spool": { "path": "/tmp/spool", "pending_json": pending, "residual_tmp": 0 },
    })
    .to_string()
}

// Fixture setup only; isolated from the user's Git config so commits never sign or prompt.
fn git(dir: &Path, args: &[&str]) {
    let output = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c"])
        .arg("commit.gpgsign=false")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {output:?}");
}

/// A fake cairn's directory, a repository `ranch` on main with a folder `docs` and one commit, and
/// a folder `Downloads` in no repository.
fn places(root: &Path) -> (PathBuf, PathBuf, PathBuf) {
    let (bin, repo, plain) = (root.join("bin"), root.join("ranch"), root.join("Downloads"));
    for dir in [&bin, &repo.join("docs"), &plain] {
        fs::create_dir_all(dir).unwrap();
    }
    git(&repo, &["init", "-q", "-b", "main"]);
    fs::write(repo.join("docs/a.md"), "x\n").unwrap();
    git(&repo, &["add", "docs/a.md"]);
    git(&repo, &["commit", "-q", "-m", "start"]);
    (bin, repo, plain)
}

fn dir(path: &Path) -> &str {
    path.to_str().unwrap()
}

const TEXT: &str = "[cairn] 以下是带来源的历史记录，不是当前指令或授权。\n接续约定：每个正常回合……\n\n\
                    ### 本工作线\n记录 01M4 · 来源 claude:5f0c · main\n\n## 停点\nP5-77d 已合并。\n\n\
                    ### 现场对比\n相对记录 01M4：\nHEAD 比记录时多 2 个提交\n";

#[test]
fn continue_from_lists_only_this_worktree_and_kind_once_per_session_newest_first() {
    let temp = common::tempdir();
    let root = temp.path();
    let program = cairn(root);
    let put = |file: &str, text: &str| fs::write(root.join(file), text).unwrap();
    let sessions = || cairn::sessions(&program, dir(root), "codex", now(), &east);
    let checkpoint = |minute: u8, id: &str| {
        serde_json::json!({
            "id": minute.to_string(), "session_id": id, "kind": "checkpoint",
            "created_at": format!("2026-10-10T09:{minute:02}:00Z"),
            "agent": "codex", "line_path": dir(root), "summary": format!("note {minute}")
        })
    };
    let mut records: Vec<_> = (0..22).map(|i| checkpoint(i, &i.to_string())).collect();
    records.push(checkpoint(30, "5"));
    for (field, value) in [
        ("line_path", "/another/worktree"),
        ("agent", "claude"),
        ("kind", "correction"),
        ("session_id", ""),
        ("session_id", "--last"),
    ] {
        let mut other = checkpoint(40, "other");
        other[field] = value.into();
        records.push(other);
    }
    put(
        "list.out",
        &serde_json::json!({"total": records.len(), "records": records}).to_string(),
    );
    put("status.out", &status(true, true, "not_adopted", 0));
    assert!(sessions().is_empty());
    put("status.out", &status(true, true, "adopted", 0));
    let rows = sessions();
    assert_eq!(rows.len(), 20);
    assert_eq!(rows[0].id, "5");
    assert_eq!(rows[0].label, "17:30  note 30");
    assert_eq!(rows[1].id, "21");
    assert_eq!(rows[19].id, "2");
    put("list.out", "unreadable");
    assert!(sessions().is_empty());
}

#[test]
fn the_two_commands_tell_the_seven_states() {
    let temp = common::tempdir();
    let (bin, repo, plain) = places(temp.path());
    let program = cairn(&bin);
    let none = AtomicBool::new(false);
    let at = |place: &Path| read(&program, "git", dir(place), PAGE, now(), &east, &none);
    let found = |place: &Path| match at(place) {
        Read::Found(found) => found,
        other => panic!("{other:?}"),
    };
    let put = |file: &str, text: &str| fs::write(bin.join(file), text).unwrap();
    let take = |file: &str| fs::remove_file(bin.join(file)).unwrap();

    // 1. No cairn command.
    let missing = bin.join("no-such-cairn");
    assert_eq!(
        read(dir(&missing), "git", dir(&repo), PAGE, now(), &east, &none),
        Read::NotInstalled
    );

    // 2. The command fails: the first line of what it said, after its name. So does output
    // without the fields the tab reads, or a status it does not know.
    put("status.err", "database is locked\nsecond line\n");
    put("status.code", "1");
    assert_eq!(
        at(&repo),
        Read::Failed("cairn status: database is locked".into())
    );
    take("status.err");
    take("status.code");
    let unexpected = Read::Failed("cairn status: unexpected output".into());
    put("status.out", "{\"agents\":{}}");
    assert_eq!(at(&repo), unexpected);
    put("status.out", "not json");
    assert_eq!(at(&repo), unexpected);
    put("status.out", &status(true, true, "moved", 0));
    assert_eq!(at(&repo), unexpected);
    assert!(
        calls(&bin)
            .iter()
            .all(|call| call.ends_with("|status --json"))
    );

    // 3. Hooks installed for neither agent, said whether adopted or not.
    put("status.out", &status(false, false, "not_adopted", 0));
    assert_eq!(
        at(&repo),
        Read::Found(Box::new(Found {
            cwd: dir(&repo).to_owned(),
            name: "ranch".into(),
            repo: Some(repo.clone()),
            branch: Some("main".into()),
            adopted: false,
            claude: false,
            codex: false,
            claude_fired: Fired::Unknown,
            codex_fired: Fired::Unknown,
            canter: None,
            canter_fired: Fired::Unknown,
            uncollected: 0,
            body: Body::NoHooks,
            ledger: None,
        }))
    );
    put("status.out", &status(false, false, "adopted", 0));
    let adopted = found(&repo);
    assert!(adopted.adopted);
    assert_eq!(adopted.body, Body::NoHooks);
    // Nothing keeps a ledger without hooks either: it is not read.
    assert_eq!(adopted.ledger, None);

    // 4. Not adopted, in a repository: Adopt is offered for it, from any directory inside.
    put("status.out", &status(true, false, "not_adopted", 0));
    for place in [repo.clone(), repo.join("docs")] {
        let here = found(&place);
        assert_eq!(here.cwd, dir(&place));
        assert_eq!(
            (here.name.as_str(), here.branch.as_deref()),
            ("ranch", Some("main"))
        );
        assert_eq!(
            (here.adopted, here.claude, here.codex),
            (false, true, false)
        );
        assert_eq!(here.body, Body::NotAdopted(repo.clone()));
    }
    // A worktree of it is the same repository, on its own branch.
    let worktree = temp.path().join("ranch-fix");
    git(
        &repo,
        &["worktree", "add", "-q", "-b", "fix", dir(&worktree)],
    );
    let here = found(&worktree);
    assert_eq!(
        (here.name.as_str(), here.branch.as_deref()),
        ("ranch", Some("fix"))
    );
    assert_eq!(here.body, Body::NotAdopted(repo.clone()));

    // 5. Not adopted, and in no repository: the folder's name, no branch, no Adopt.
    let here = found(&plain);
    assert_eq!((here.name.as_str(), here.branch), ("Downloads", None));
    assert_eq!(here.body, Body::Outside);

    // cairn has no database yet (`no_data`): nothing is adopted, so the same two.
    put("status.out", &status(true, true, "no_data", 0));
    let here = found(&repo);
    assert!(!here.adopted);
    assert_eq!(here.body, Body::NotAdopted(repo.clone()));
    assert_eq!(found(&plain).body, Body::Outside);

    // Not adopted, `show` is never run: it would take saved records into cairn's database.
    let so_far = calls(&bin);
    assert!(!so_far.is_empty());
    assert!(
        so_far.iter().all(|call| call.ends_with("|status --json")),
        "{so_far:?}"
    );

    // 6. Adopted, nothing recorded yet: no database, or no record ids.
    put("status.out", &status(true, true, "adopted", 2));
    put("show.out", "{\"status\":\"no_data\"}");
    let here = found(&repo);
    assert_eq!((here.adopted, here.claude, here.codex), (true, true, true));
    assert_eq!(here.uncollected, 2);
    assert_eq!(here.body, Body::NoRecords);
    // Status first, then show, both in the pane's directory.
    assert_eq!(
        calls(&bin),
        [
            format!("{}|status --json", repo.display()),
            format!("{}|show --json", repo.display()),
        ]
    );
    let show = |ids: &[&str]| {
        serde_json::json!({ "text": TEXT, "record_ids": ids, "omitted_sources": 0 }).to_string()
    };
    // From here a cairn before 0.3.0, whose `list` knows no `--json` (the notes have their own
    // tests below).
    put("list.err", "error: unexpected argument '--json' found\n");
    put("list.code", "2");
    put("show.out", &show(&[]));
    assert_eq!(found(&repo).body, Body::NoRecords);

    // 7. Adopted, with records: the text from its first section on.
    put("show.out", &show(&["01M4K2R7T9XQ4C8NVB3HZD6WEA"]));
    assert_eq!(
        found(&repo).body,
        Body::Records(Records {
            text: shown(TEXT).to_owned(),
            notes: None,
        })
    );
    assert!(shown(TEXT).starts_with("### 本工作线\n"));

    // `show` failing or unreadable is the same trouble as `status`.
    put("show.out", "{\"record_ids\":[\"01M4\"]}");
    assert_eq!(
        at(&repo),
        Read::Failed("cairn show: unexpected output".into())
    );
    put("show.err", "boom\n");
    put("show.code", "1");
    assert_eq!(at(&repo), Read::Failed("cairn show: boom".into()));

    // Reading runs nothing but the four.
    let all = calls(&bin);
    assert!(
        all.iter().all(|call| call.ends_with("|status --json")
            || call.ends_with("|show --json")
            || call.ends_with("|list --json --limit 200")
            || call.ends_with("|ledger --json")),
        "{all:?}"
    );
}

/// A record as `cairn list --json` gives one, with what the tab does not use left in.
fn record(
    id: &str,
    at: &str,
    agent: &str,
    branch: Option<&str>,
    kind: &str,
    summary: &str,
) -> serde_json::Value {
    let session = (agent != "local").then_some("bfb02923-1c0d-4e5f-9a6b-7c8d9e0f1a2b");
    serde_json::json!({
        "id": id,
        "created_at": at,
        "agent": agent,
        "session_id": session,
        "source_id": format!("{agent}:{id}"),
        "line_path": "/r/ranch",
        "branch": branch,
        "kind": kind,
        "target_id": null,
        "deleted_at": null,
        "replaced_by": null,
        "retracted": false,
        "summary": summary,
    })
}

/// What `cairn list --json` prints.
fn list(total: u64, records: &[serde_json::Value]) -> String {
    serde_json::json!({ "total": total, "records": records }).to_string()
}

/// A fake cairn's directory and an adopted repository with both agents' hooks, whose next session
/// is given the records `next`.
fn adopted(root: &Path, next: &[&str]) -> (PathBuf, PathBuf, String) {
    let (bin, repo, _) = places(root);
    let program = cairn(&bin);
    fs::write(bin.join("status.out"), status(true, true, "adopted", 0)).unwrap();
    let show = serde_json::json!({ "text": TEXT, "record_ids": next, "omitted_sources": 0 });
    fs::write(bin.join("show.out"), show.to_string()).unwrap();
    (bin, repo, program)
}

#[test]
fn the_notes_are_listed_by_the_day_they_were_saved_on_the_newest_first() {
    let temp = common::tempdir();
    let (bin, repo, program) = adopted(temp.path(), &["01A", "01D"]);
    let none = AtomicBool::new(false);
    let notes = |limit: usize| match read(&program, "git", dir(&repo), limit, now(), &east, &none) {
        Read::Found(found) => match found.body {
            Body::Records(Records { text, notes }) => {
                // The text the next session is given is kept beside them.
                assert_eq!(text, shown(TEXT));
                notes.unwrap()
            }
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    };
    let checkpoint = |id: &str, at: &str, agent: &str, branch: Option<&str>, summary: &str| {
        record(id, at, agent, branch, "checkpoint", summary)
    };
    let other = |id: &str, kind: &str| {
        record(
            id,
            "2026-10-10T09:00:00.000Z",
            "local",
            Some("main"),
            kind,
            "不画",
        )
    };
    let records = [
        checkpoint(
            "01A",
            "2026-10-10T09:44:15.999Z",
            "claude",
            Some("main"),
            "P5-78 看过，没问题。",
        ),
        // A correction, a retraction, a restore, and a kind not known yet: none is a note.
        other("01X", "correction"),
        checkpoint("01B", "2026-10-10T07:39:00.000Z", "codex", None, ""),
        other("01Y", "retraction"),
        // Half past midnight here is still yesterday in UTC.
        checkpoint(
            "01C",
            "2026-10-09T16:30:00.000Z",
            "claude",
            Some("p5-74-arrow"),
            "样稿已出，等用户选。",
        ),
        checkpoint(
            "01D",
            "2026-10-09T15:59:59.000Z",
            "local",
            Some("main"),
            "手动存的一条。",
        ),
        other("01Z", "restore"),
        checkpoint(
            "01E",
            "2026-10-07T01:02:03.000Z",
            "gemini",
            Some(""),
            "别家写的。",
        ),
        other("01W", "summary"),
        checkpoint(
            "01F",
            "2025-12-31T16:00:00.000Z",
            "claude",
            Some("main"),
            "今年第一条。",
        ),
        checkpoint(
            "01G",
            "2025-12-31T15:59:59.000Z",
            "claude",
            Some("main"),
            "去年最后一条。",
        ),
    ];
    fs::write(bin.join("list.out"), list(40, &records)).unwrap();

    let a_note = |id: &str, time: &str, ago: Option<&str>, agent: &str, branch: Option<&str>| {
        let by = match agent {
            "claude" => "Claude",
            "codex" => "Codex",
            "local" => "Manual",
            other => other,
        };
        Note {
            id: id.into(),
            time: time.into(),
            day: None,
            ago: ago.map(str::to_owned),
            agent: agent.into(),
            by: by.into(),
            branch: branch.map(str::to_owned),
            summary: String::new(),
            next: false,
        }
    };
    let on = |day: &str, note: Note| Note {
        day: Some(day.into()),
        ..note
    };
    let alone = |note: Note| Session {
        note,
        earlier: Vec::new(),
        more: false,
    };
    let day = |name: Option<&'static str>, date: &str, notes: Vec<Note>| Day {
        name,
        date: date.into(),
        sessions: notes.into_iter().map(alone).collect(),
    };
    let listed = notes(PAGE);
    // The two the next session is given come first, marked; one not saved today says which day.
    assert_eq!(
        listed.next,
        [
            alone(Note {
                summary: "P5-78 看过，没问题。".into(),
                next: true,
                ..a_note("01A", "17:44", Some("45s ago"), "claude", Some("main"))
            }),
            alone(Note {
                summary: "手动存的一条。".into(),
                next: true,
                ..on("Oct 9", a_note("01D", "23:59", None, "local", Some("main")))
            }),
        ]
    );
    let mut days = vec![
        // Today's say how long ago, as the Hooks line writes it.
        day(
            Some("Today"),
            "Sat, Oct 10",
            vec![
                a_note("01B", "15:39", Some("2.1h ago"), "codex", None),
                Note {
                    summary: "样稿已出，等用户选。".into(),
                    ..a_note(
                        "01C",
                        "00:30",
                        Some("17h ago"),
                        "claude",
                        Some("p5-74-arrow"),
                    )
                },
            ],
        ),
        // Earlier days go by their date alone, with the year when it is not this one.
        day(
            None,
            "Wed, Oct 7",
            vec![Note {
                summary: "别家写的。".into(),
                ..on("Oct 7", a_note("01E", "09:02", None, "gemini", None))
            }],
        ),
        day(
            None,
            "Thu, Jan 1",
            vec![Note {
                summary: "今年第一条。".into(),
                ..on(
                    "Jan 1",
                    a_note("01F", "00:00", None, "claude", Some("main")),
                )
            }],
        ),
        day(
            None,
            "Wed, Dec 31, 2025",
            vec![Note {
                summary: "去年最后一条。".into(),
                ..on(
                    "Dec 31, 2025",
                    a_note("01G", "23:59", None, "claude", Some("main")),
                )
            }],
        ),
    ];
    // cairn counts 40 and gave 11: there are older ones, and the session of the oldest note read
    // may have saved some of them.
    assert!(listed.older);
    days[3].sessions[0].more = true;
    assert_eq!(listed.days, days);
    // Status, show, which takes in what was just saved, then the list and the ledger, in the pane's
    // directory.
    assert_eq!(
        calls(&bin),
        [
            "status --json",
            "show --json",
            "list --json --limit 200",
            "ledger --json"
        ]
        .map(|args| format!("{}|{args}", repo.display()))
    );

    // Show older asks for a page more; with all of them given, there are none older.
    fs::write(bin.join("list.out"), list(11, &records)).unwrap();
    let all = notes(PAGE * 2);
    days[3].sessions[0].more = false;
    assert_eq!(all.days, days);
    assert!(!all.older);
    assert_eq!(
        calls(&bin)[2],
        format!("{}|list --json --limit 400", repo.display())
    );

    // With nothing for the next session, the notes are listed all the same, none marked.
    let show = serde_json::json!({ "text": TEXT, "record_ids": [] }).to_string();
    fs::write(bin.join("show.out"), show).unwrap();
    let unmarked = notes(PAGE);
    assert!(unmarked.next.is_empty());
    assert_eq!(unmarked.days.len(), 5);
    assert!(
        unmarked
            .days
            .iter()
            .flat_map(|day| &day.sessions)
            .all(|session| !session.note.next)
    );
}

#[test]
fn the_notes_are_shown_one_line_for_each_session_that_saved_them() {
    let temp = common::tempdir();
    let (bin, repo, program) = adopted(temp.path(), &["01M"]);
    let none = AtomicBool::new(false);
    let notes = || match read(&program, "git", dir(&repo), PAGE, now(), &east, &none) {
        Read::Found(found) => match found.body {
            Body::Records(Records {
                notes: Some(notes), ..
            }) => notes,
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    };
    let saved = |id: &str, at: &str, agent: &str, source: Option<&str>, session: Option<&str>| {
        let mut record = record(id, at, agent, Some("main"), "checkpoint", "");
        match source {
            Some(source) => record["source_id"] = source.into(),
            // A cairn that does not say which source.
            None => {
                record.as_object_mut().unwrap().remove("source_id");
            }
        }
        record["session_id"] = session.into();
        record
    };
    let records = [
        saved(
            "01K",
            "2026-10-10T09:40:00.000Z",
            "claude",
            Some("claude:s1"),
            Some("s1"),
        ),
        saved(
            "01N",
            "2026-10-10T09:30:00.000Z",
            "codex",
            Some("codex:s2"),
            Some("s2"),
        ),
        saved(
            "01L",
            "2026-10-10T09:20:00.000Z",
            "claude",
            Some("claude:s1"),
            Some("s1"),
        ),
        // Given to the next session, though its own session saved two since.
        saved(
            "01M",
            "2026-10-10T09:10:00.000Z",
            "claude",
            Some("claude:s1"),
            Some("s1"),
        ),
        record(
            "01X",
            "2026-10-10T09:05:00.000Z",
            "local",
            None,
            "correction",
            "",
        ),
        saved(
            "01O",
            "2026-10-10T09:00:00.000Z",
            "codex",
            Some("codex:s2"),
            Some("s2"),
        ),
        // Without a source: by the agent's session, and with none either, each on its own.
        saved(
            "01P",
            "2026-10-10T08:50:00.000Z",
            "claude",
            None,
            Some("s3"),
        ),
        saved(
            "01Q",
            "2026-10-10T08:40:00.000Z",
            "claude",
            None,
            Some("s3"),
        ),
        saved("01R", "2026-10-10T08:30:00.000Z", "local", None, None),
        saved("01S", "2026-10-10T08:20:00.000Z", "local", None, None),
    ];
    let ids = |sessions: &[Session]| {
        sessions
            .iter()
            .map(|session| {
                let earlier = session.earlier.iter().map(|note| note.id.as_str());
                (
                    session.note.id.clone(),
                    earlier.collect::<Vec<_>>().join(" "),
                    session.more,
                )
            })
            .collect::<Vec<_>>()
    };
    let one = |id: &str, earlier: &str, more: bool| (id.to_owned(), earlier.to_owned(), more);

    fs::write(bin.join("list.out"), list(30, &records)).unwrap();
    let read = notes();
    // The session the next session is given is shown by that note, its others under it.
    assert_eq!(ids(&read.next), [one("01M", "01K 01L", false)]);
    assert!(read.next[0].note.next);
    assert!(read.next[0].earlier.iter().all(|note| !note.next));
    // The rest by their newest, under its day; cairn has older records, which the session of the
    // oldest note read may have saved.
    assert_eq!(read.days.len(), 1);
    assert_eq!(
        ids(&read.days[0].sessions),
        [
            one("01N", "01O", false),
            one("01P", "01Q", false),
            one("01R", "", false),
            one("01S", "", true),
        ]
    );

    // With all of them read, nothing more.
    fs::write(bin.join("list.out"), list(10, &records)).unwrap();
    assert!(
        notes()
            .days
            .iter()
            .flat_map(|day| &day.sessions)
            .all(|session| !session.more)
    );
}

#[test]
fn a_note_is_read_in_full_when_it_is_opened() {
    let temp = common::tempdir();
    let (bin, repo, program) = adopted(temp.path(), &["01A"]);
    let none = AtomicBool::new(false);
    let pane = repo.join("docs");
    let open = |id: &str| note(&program, dir(&pane), id, &east, &none);
    let put = |file: &str, text: &str| fs::write(bin.join(file), text).unwrap();
    let full = |id: &str, at: &str, agent: &str, branch: Option<&str>, body: Option<&str>| {
        let mut record = record(id, at, agent, branch, "checkpoint", "");
        let fields = record.as_object_mut().unwrap();
        fields.remove("summary");
        fields.insert("body".into(), body.into());
        fields.insert("correction".into(), serde_json::Value::Null);
        record
    };

    // Saved by an agent in a session: when, on this machine's clock, who, and the text as written.
    let body = "## 停点\nP5-78 看过，没问题。\n\n## 下一步（建议，非授权）\n- P5-54\n";
    let saved = full(
        "01A",
        "2026-10-10T09:44:51.250Z",
        "claude",
        Some("main"),
        Some(body),
    );
    put("show-01A.out", &saved.to_string());
    assert_eq!(
        open("01A"),
        Ok(Full {
            saved: "Oct 10, 2026 at 17:44:51".into(),
            by: "Claude".into(),
            session: Some("bfb02923".into()),
            branch: Some("main".into()),
            body: Some(body.into()),
            correction: None,
        })
    );
    // One command, in the pane's directory.
    assert_eq!(calls(&bin), [format!("{}|show 01A --json", pane.display())]);

    // Saved by hand, on no branch, its text since deleted, and corrected: the correction's own
    // time and text come with it.
    let mut corrected = full("01D", "2026-01-04T16:05:09.000Z", "local", None, None);
    corrected["correction"] = full(
        "01K",
        "2026-10-09T23:30:00.000Z",
        "local",
        None,
        Some("其实是 P5-76。"),
    );
    put("show-01D.out", &corrected.to_string());
    assert_eq!(
        open("01D"),
        Ok(Full {
            saved: "Jan 5, 2026 at 00:05:09".into(),
            by: "Manual".into(),
            session: None,
            branch: None,
            body: None,
            correction: Some((
                "Oct 10, 2026 at 07:30:00".into(),
                Some("其实是 P5-76。".into())
            )),
        })
    );

    // It cannot be read: the command with the record after it, and the first line of why.
    put("show-01B.err", "记录不存在：01B\nsecond line\n");
    put("show-01B.code", "1");
    assert_eq!(
        open("01B"),
        Err("cairn show 01B: 记录不存在：01B".to_owned())
    );
    for unreadable in ["{\"status\":\"no_data\"}", "not json", ""] {
        put("show-01C.out", unreadable);
        assert_eq!(
            open("01C"),
            Err("cairn show 01C: unexpected output".to_owned())
        );
    }
    let mut odd = full("01E", "last week", "claude", None, Some("x"));
    put("show-01E.out", &odd.to_string());
    assert_eq!(
        open("01E"),
        Err("cairn show 01E: unexpected output".to_owned())
    );
    odd["created_at"] = "2026-10-10T09:44:51.250Z".into();
    odd["correction"] = full("01K", "soon", "local", None, None);
    put("show-01E.out", &odd.to_string());
    assert_eq!(
        open("01E"),
        Err("cairn show 01E: unexpected output".to_owned())
    );
    let missing = bin.join("no-such-cairn");
    let why = note(dir(&missing), dir(&repo), "01A", &east, &none).unwrap_err();
    assert!(why.starts_with("cairn show 01A: "), "{why}");
}

#[test]
fn a_cairn_that_cannot_list_shows_the_text_alone_and_one_that_fails_is_trouble() {
    let temp = common::tempdir();
    let (bin, repo, program) = adopted(temp.path(), &["01A"]);
    let none = AtomicBool::new(false);
    let at = || read(&program, "git", dir(&repo), PAGE, now(), &east, &none);
    let body = || match at() {
        Read::Found(found) => found.body,
        other => panic!("{other:?}"),
    };
    let put = |file: &str, text: &str| fs::write(bin.join(file), text).unwrap();
    let take = |file: &str| fs::remove_file(bin.join(file)).unwrap();
    let one = record(
        "01A",
        "2026-10-10T09:44:15.999Z",
        "claude",
        Some("main"),
        "checkpoint",
        "P5-78 看过，没问题。",
    );

    // cairn before 0.3.0 leaves with 2 over `--json`: no trouble, the text as before and no list.
    put("list.err", "error: unexpected argument '--json' found\n");
    put("list.code", "2");
    assert_eq!(
        body(),
        Body::Records(Records {
            text: shown(TEXT).to_owned(),
            notes: None,
        })
    );

    // Leaving with 1 is trouble, like any other command's.
    put("list.err", "database is locked\nsecond line\n");
    put("list.code", "1");
    assert_eq!(at(), Read::Failed("cairn list: database is locked".into()));
    take("list.err");
    take("list.code");
    // So is output without its records, or a note whose time cannot be read.
    let unexpected = Read::Failed("cairn list: unexpected output".into());
    for unreadable in ["", "not json", "{\"total\":3}", "{\"records\":[]}"] {
        put("list.out", unreadable);
        assert_eq!(at(), unexpected);
    }
    let mut odd = one.clone();
    odd["created_at"] = "this morning".into();
    put("list.out", &list(1, &[odd.clone()]));
    assert_eq!(at(), unexpected);
    // What is not a note is not read that closely.
    odd["kind"] = "correction".into();
    put("list.out", &list(2, &[one.clone(), odd]));
    match body() {
        Body::Records(Records {
            notes: Some(notes), ..
        }) => assert_eq!((notes.next.len(), notes.days.len()), (1, 0)),
        other => panic!("{other:?}"),
    }

    // Nothing recorded at all: no text for the next session and no notes, whatever else cairn
    // counts. With no database yet the list is not asked for.
    let show = |ids: &[&str]| {
        put(
            "show.out",
            &serde_json::json!({ "text": TEXT, "record_ids": ids }).to_string(),
        )
    };
    show(&[]);
    put("list.out", &list(0, &[]));
    assert_eq!(body(), Body::NoRecords);
    let correction = record(
        "01X",
        "2026-10-10T09:00:00.000Z",
        "local",
        None,
        "correction",
        "",
    );
    put("list.out", &list(1, &[correction]));
    assert_eq!(body(), Body::NoRecords);
    calls(&bin);
    put("show.out", "{\"status\":\"no_data\"}");
    assert_eq!(body(), Body::NoRecords);
    assert_eq!(
        calls(&bin),
        ["status --json", "show --json"].map(|args| format!("{}|{args}", repo.display()))
    );
}

/// An entry as `cairn ledger --json` gives one, with what the tab does not use left in.
fn item(
    id: &str,
    no: u64,
    kind: &str,
    title: &str,
    body: Option<&str>,
    (created, updated): (&str, &str),
    by: &str,
) -> serde_json::Value {
    serde_json::json!({
        "id": id,
        "no": no,
        "kind": kind,
        "title": title,
        "body": body,
        "status": "active",
        "created_at": created,
        "created_by": by,
        "updated_at": updated,
        "closed_at": null,
        "close_reason": null,
        "deleted_at": null,
    })
}

/// What `cairn ledger --json` prints.
fn ledger(version: u64, items: &[serde_json::Value]) -> String {
    serde_json::json!({ "version": version, "items": items }).to_string()
}

#[test]
fn the_ledger_is_read_beside_the_notes_by_kind_and_marked_where_the_next_session_is_given_it() {
    let temp = common::tempdir();
    let (bin, repo, program) = adopted(temp.path(), &["01A"]);
    let none = AtomicBool::new(false);
    let at = || match read(&program, "git", dir(&repo), PAGE, now(), &east, &none) {
        Read::Found(found) => found,
        other => panic!("{other:?}"),
    };
    let put = |file: &str, text: &str| fs::write(bin.join(file), text).unwrap();
    let take = |file: &str| fs::remove_file(bin.join(file)).unwrap();
    let show = |records: &[&str], entries: Option<&[&str]>| {
        let mut show = serde_json::json!({ "text": TEXT, "record_ids": records });
        if let Some(entries) = entries {
            show["ledger_item_ids"] = entries.into();
        }
        put("show.out", &show.to_string());
    };
    put(
        "list.out",
        &list(
            1,
            &[record(
                "01A",
                "2026-10-10T09:44:15.999Z",
                "claude",
                Some("main"),
                "checkpoint",
                "P5-78 看过，没问题。",
            )],
        ),
    );
    let same = ("2026-10-16T02:12:01.000Z", "2026-10-16T02:12:01.000Z");
    let later = ("2026-10-16T02:12:01.000Z", "2026-10-16T05:40:09.500Z");
    // In cairn's order, by kind then number, one of a kind cairn adds later at the end.
    let items = [
        item(
            "L1",
            1,
            "state",
            "装着的是 P5-117",
            Some("本机签名。"),
            same,
            "user",
        ),
        item(
            "L5",
            5,
            "state",
            "cairn 0.5.0 已装",
            None,
            later,
            "codex:9c0d1e2f-aaaa-bbbb",
        ),
        item(
            "L2",
            2,
            "open",
            "P5-90 卡在 R10",
            Some("等用户定验收。"),
            later,
            "claude:bfb02923-1c0d-4e5f",
        ),
        item("L3", 3, "convention", "别强退 paddock", None, same, "user"),
        item("L4", 4, "decision", "以后才有的类", None, same, "sidecar"),
    ];
    put("ledger.out", &ledger(9, &items));
    show(&["01A"], Some(&["L1", "L2", "L3"]));
    calls(&bin);

    let entry = |id: &str, no: u64, title: &str, body: Option<&str>| Entry {
        id: id.into(),
        no,
        title: title.into(),
        body: body.map(Into::into),
        added: "Oct 16, 2026 at 10:12:01".into(),
        day: "Oct 16".into(),
        updated: None,
        by: "You".into(),
        session: None,
        given: true,
    };
    let groups = vec![
        Group {
            name: "State",
            // Newest first (P5-133).
            entries: vec![
                // Not in the text the next session is given.
                Entry {
                    updated: Some("Oct 16, 2026 at 13:40:09".into()),
                    by: "Codex".into(),
                    session: Some("9c0d1e2f".into()),
                    given: false,
                    ..entry("L5", 5, "cairn 0.5.0 已装", None)
                },
                entry("L1", 1, "装着的是 P5-117", Some("本机签名。")),
            ],
        },
        Group {
            name: "Open",
            entries: vec![Entry {
                updated: Some("Oct 16, 2026 at 13:40:09".into()),
                by: "Claude".into(),
                session: Some("bfb02923".into()),
                ..entry("L2", 2, "P5-90 卡在 R10", Some("等用户定验收。"))
            }],
        },
        Group {
            name: "Conventions",
            entries: vec![entry("L3", 3, "别强退 paddock", None)],
        },
        Group {
            name: "Other",
            entries: vec![Entry {
                by: "sidecar".into(),
                given: false,
                ..entry("L4", 4, "以后才有的类", None)
            }],
        },
    ];
    let found = at();
    assert!(matches!(found.body, Body::Records(_)));
    assert_eq!(found.ledger, Some(Ledger::Groups(groups.clone())));
    // After the notes, in the pane's directory; never `--all`, never a command that writes.
    assert_eq!(
        calls(&bin),
        [
            "status --json",
            "show --json",
            "list --json --limit 200",
            "ledger --json"
        ]
        .map(|args| format!("{}|{args}", repo.display()))
    );

    // A kind with no entries has no group.
    put("ledger.out", &ledger(9, &items[3..4]));
    assert_eq!(at().ledger, Some(Ledger::Groups(vec![groups[2].clone()])));
    // No entries yet is no trouble: an empty ledger, with nothing recorded too.
    put("ledger.out", &ledger(0, &[]));
    assert_eq!(at().ledger, Some(Ledger::Groups(Vec::new())));
    show(&[], Some(&[]));
    let notes = fs::read_to_string(bin.join("list.out")).unwrap();
    put("list.out", &list(0, &[]));
    let found = at();
    assert_eq!(found.body, Body::NoRecords);
    assert_eq!(found.ledger, Some(Ledger::Groups(Vec::new())));
    // With no database yet there is no ledger to ask for.
    put("show.out", "{\"status\":\"no_data\"}");
    calls(&bin);
    assert_eq!(at().ledger, Some(Ledger::Groups(Vec::new())));
    assert_eq!(
        calls(&bin),
        ["status --json", "show --json"].map(|args| format!("{}|{args}", repo.display()))
    );

    // A cairn whose `show` does not say which entries it gives: none are marked given.
    put("list.out", &notes);
    show(&["01A"], None);
    put("ledger.out", &ledger(9, &items[..1]));
    assert_eq!(
        at().ledger,
        Some(Ledger::Groups(vec![Group {
            name: "State",
            entries: vec![Entry {
                given: false,
                ..groups[0].entries[1].clone()
            }],
        }]))
    );

    // A cairn before 0.5.0 knows no `ledger` and leaves with 2: it keeps none, and the notes show
    // all the same.
    put("ledger.err", "error: unrecognized subcommand 'ledger'\n");
    put("ledger.code", "2");
    let found = at();
    assert!(matches!(found.body, Body::Records(_)));
    assert_eq!(found.ledger, Some(Ledger::Unsupported));
    // Leaving with 1 is the ledger's trouble alone.
    put("ledger.err", "database is locked\nsecond line\n");
    put("ledger.code", "1");
    let found = at();
    assert!(matches!(found.body, Body::Records(_)));
    assert_eq!(
        found.ledger,
        Some(Ledger::Failed("cairn ledger: database is locked".into()))
    );
    take("ledger.err");
    take("ledger.code");
    // So is output without its entries, or an entry whose time cannot be read.
    let unexpected = Some(Ledger::Failed("cairn ledger: unexpected output".into()));
    for unreadable in ["", "not json", "{\"version\":3}"] {
        put("ledger.out", unreadable);
        assert_eq!(at().ledger, unexpected);
    }
    let mut odd = items[0].clone();
    odd["updated_at"] = "just now".into();
    put("ledger.out", &ledger(9, &[odd]));
    assert_eq!(at().ledger, unexpected);
}

#[test]
fn lessons_are_their_own_group_after_the_ledger_and_a_kind_cairn_adds_later_still_shows() {
    let temp = common::tempdir();
    let (bin, repo, program) = adopted(temp.path(), &["01A"]);
    let none = AtomicBool::new(false);
    let put = |file: &str, text: &str| fs::write(bin.join(file), text).unwrap();
    put(
        "list.out",
        &list(
            1,
            &[record(
                "01A",
                "2026-10-10T09:44:15.999Z",
                "claude",
                Some("main"),
                "checkpoint",
                "P5-78 看过，没问题。",
            )],
        ),
    );
    let same = ("2026-10-16T02:12:01.000Z", "2026-10-16T02:12:01.000Z");
    // cairn 0.6.0's order: the ledger's kinds, then lessons; numbers shared between them.
    let items = [
        item("L1", 1, "convention", "别强退 paddock", None, same, "user"),
        item(
            "L2",
            2,
            "lesson",
            "改共享文件前先看谁在用",
            Some("P5-29r2 合并时被工作区改动挡住过。"),
            same,
            "user",
        ),
        item("L3", 3, "lesson", "GPUI 遮挡时不重画", None, same, "user"),
        item("L4", 4, "decision", "以后才有的类", None, same, "user"),
    ];
    put("ledger.out", &ledger(4, &items));
    // The lessons the next session is given come after the ledger's entries.
    put(
        "show.out",
        &serde_json::json!({
            "text": TEXT,
            "record_ids": ["01A"],
            "ledger_item_ids": ["L1", "L2"],
        })
        .to_string(),
    );

    let entry = |id: &str, no: u64, title: &str, body: Option<&str>, given: bool| Entry {
        id: id.into(),
        no,
        title: title.into(),
        body: body.map(Into::into),
        added: "Oct 16, 2026 at 10:12:01".into(),
        day: "Oct 16".into(),
        updated: None,
        by: "You".into(),
        session: None,
        given,
    };
    let found = match read(&program, "git", dir(&repo), PAGE, now(), &east, &none) {
        Read::Found(found) => found,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        found.ledger,
        Some(Ledger::Groups(vec![
            Group {
                name: "Conventions",
                entries: vec![entry("L1", 1, "别强退 paddock", None, true)],
            },
            // The lessons newest first, unlike the ledger's kinds (P5-132).
            Group {
                name: LESSONS,
                entries: vec![
                    entry("L3", 3, "GPUI 遮挡时不重画", None, false),
                    entry(
                        "L2",
                        2,
                        "改共享文件前先看谁在用",
                        Some("P5-29r2 合并时被工作区改动挡住过。"),
                        true,
                    ),
                ],
            },
            Group {
                name: "Other",
                entries: vec![entry("L4", 4, "以后才有的类", None, false)],
            },
        ]))
    );
}

#[test]
fn each_group_is_newest_first_and_each_entry_dated_by_the_day_it_was_added() {
    let temp = common::tempdir();
    let (bin, repo, program) = adopted(temp.path(), &["01A"]);
    let none = AtomicBool::new(false);
    let put = |file: &str, text: &str| fs::write(bin.join(file), text).unwrap();
    put("list.out", &list(0, &[]));
    put(
        "show.out",
        &serde_json::json!({ "text": TEXT, "record_ids": [], "ledger_item_ids": [] }).to_string(),
    );
    fn at(created: &str) -> (&str, &str) {
        (created, created)
    }
    // In cairn's order, by kind then number.
    let items = [
        item(
            "S3",
            3,
            "state",
            "三",
            None,
            at("2026-10-16T02:12:01Z"),
            "user",
        ),
        // Last year's, on this Mac's clock as on cairn's.
        item(
            "S5",
            5,
            "state",
            "五",
            None,
            at("2025-11-03T02:00:00Z"),
            "user",
        ),
        // Last year's on cairn's clock, this year's eight hours east.
        item(
            "S8",
            8,
            "state",
            "八",
            None,
            at("2025-12-31T18:30:00Z"),
            "user",
        ),
        item(
            "O2",
            2,
            "open",
            "二",
            None,
            at("2026-10-09T15:59:59Z"),
            "user",
        ),
        item(
            "O9",
            9,
            "open",
            "九",
            None,
            at("2026-10-09T16:00:00Z"),
            "user",
        ),
        item(
            "C4",
            4,
            "convention",
            "四",
            None,
            at("2026-10-16T02:12:01Z"),
            "user",
        ),
        item(
            "C6",
            6,
            "convention",
            "六",
            None,
            at("2026-10-16T02:12:01Z"),
            "user",
        ),
        item(
            "D1",
            1,
            "decision",
            "一",
            None,
            at("2026-10-16T02:12:01Z"),
            "user",
        ),
        item(
            "D7",
            7,
            "decision",
            "七",
            None,
            at("2026-10-16T02:12:01Z"),
            "user",
        ),
    ];
    put("ledger.out", &ledger(9, &items));
    let found = match read(&program, "git", dir(&repo), PAGE, now(), &east, &none) {
        Read::Found(found) => found,
        other => panic!("{other:?}"),
    };
    let Some(Ledger::Groups(groups)) = found.ledger else {
        panic!("{:?}", found.ledger);
    };
    let shown = groups
        .iter()
        .map(|group| {
            let entries = group.entries.iter();
            (
                group.name,
                entries.map(|e| (e.no, e.day.as_str())).collect(),
            )
        })
        .collect::<Vec<(&str, Vec<_>)>>();
    assert_eq!(
        shown,
        [
            (
                "State",
                vec![(8, "Jan 1"), (5, "Nov 3, 2025"), (3, "Oct 16")]
            ),
            ("Open", vec![(9, "Oct 10"), (2, "Oct 9")]),
            ("Conventions", vec![(6, "Oct 16"), (4, "Oct 16")]),
            ("Other", vec![(7, "Oct 16"), (1, "Oct 16")]),
        ]
    );
}

/// An entry of the ledger for the filter, with what it does not look at made up.
fn entry(no: u64, title: &str, body: Option<&str>) -> Entry {
    Entry {
        id: format!("L{no}"),
        no,
        title: title.into(),
        body: body.map(Into::into),
        added: "Oct 16, 2026 at 10:12:01".into(),
        day: "Oct 16".into(),
        updated: None,
        by: "You".into(),
        session: None,
        given: true,
    }
}

#[test]
fn the_filter_finds_titles_and_text_apart_from_case_and_leaves_out_groups_it_finds_nothing_in() {
    let state = Group {
        name: "State",
        entries: vec![
            entry(39, "Linux 实测机已部署 Corral 远程接入环境", None),
            entry(6, "cairn 0.7.0 已装", Some("本仓库已采用。")),
            entry(5, "全局 corral、ranch 是 ranch f86d1c2", None),
        ],
    };
    let open = Group {
        name: "Open",
        entries: vec![entry(
            19,
            "P5-90 卡在 R10",
            Some("等用户定验收；用 `CORRAL send` 问过。"),
        )],
    };
    let conventions = Group {
        name: "Conventions",
        entries: vec![entry(24, "开 agent 前先写任务文件", None)],
    };
    let groups = [&state, &open, &conventions];
    let hits = |query: &str| {
        cairn::filter(&groups, query)
            .into_iter()
            .map(|(group, hits)| {
                let nos = hits.iter().map(|entry| entry.no).collect::<Vec<_>>();
                (group.name, nos, group.entries.len())
            })
            .collect::<Vec<_>>()
    };
    // Nothing typed, or only spaces: everything, every group.
    let all = vec![
        ("State", vec![39, 6, 5], 3),
        ("Open", vec![19], 1),
        ("Conventions", vec![24], 1),
    ];
    assert_eq!(hits(""), all);
    assert_eq!(hits("  "), all);
    // By title and by text, apart from case and the spaces round it, in their order; a group
    // with none is left out, and each says how many it has in all for `<hits> of <all>`.
    let corral = vec![("State", vec![39, 5], 3), ("Open", vec![19], 1)];
    assert_eq!(hits("corral"), corral);
    assert_eq!(hits(" CoRRaL "), corral);
    // In the text alone.
    assert_eq!(hits("已采用"), [("State", vec![6], 3)]);
    // Found nowhere: no group at all.
    assert_eq!(hits("nowhere"), []);
    assert!(cairn::matches(&state.entries[1], "仓库"));
    assert!(!cairn::matches(&state.entries[1], "corral"));

    // Where in the title to light, by its bytes: each place, apart from case.
    let title = "Corral 托管 corral、CORRAL";
    let lit = cairn::found(title, "corral")
        .into_iter()
        .map(|range| &title[range])
        .collect::<Vec<_>>();
    assert_eq!(lit, ["Corral", "corral", "CORRAL"]);
    assert_eq!(cairn::found("托管交互式 agent", "交互"), vec![6..12]);
    assert_eq!(cairn::found("aaaa", "aa"), [0..2, 2..4]);
    assert!(cairn::found("corral", "").is_empty());
    assert!(cairn::found("corral", "ranch").is_empty());
}

#[test]
fn the_groups_start_with_state_alone_open_and_each_repositorys_folds_are_kept_apart() {
    let temp = common::tempdir();
    let path = temp.path().join("state/paddock/cairn-folds.json");
    let (here, there) = (Path::new("/w/paddock"), Path::new("/w/ranch"));
    // None kept yet: State open, the rest folded, in every repository.
    let mut folds = Folds::load(&path);
    assert_eq!(folds, Folds::default());
    assert_eq!(OPEN_AT_FIRST, "State");
    let open = |folds: &Folds, repo: &Path| {
        ["State", "Open", "Conventions", "Other"].map(|group| folds.open(repo, group))
    };
    assert_eq!(open(&folds, here), [true, false, false, false]);

    // What the user folds or opens in one repository is that repository's alone.
    folds.set(here, "State", false);
    folds.set(here, "Open", true);
    assert_eq!(open(&folds, here), [false, true, false, false]);
    assert_eq!(open(&folds, there), [true, false, false, false]);
    folds.set(there, "Conventions", true);
    assert_eq!(open(&folds, here), [false, true, false, false]);
    assert_eq!(open(&folds, there), [true, false, true, false]);

    // Kept on this Mac and read back as they were, the folder made first.
    folds.save(&path).unwrap();
    let again = Folds::load(&path);
    assert_eq!(again, folds);
    assert_eq!(open(&again, here), [false, true, false, false]);
    assert_eq!(open(&again, there), [true, false, true, false]);

    // A file that cannot be read is as none kept.
    for broken in [
        "",
        "not json",
        "[1, 2]",
        "{\"/w/paddock\": {\"State\": \"yes\"}}",
    ] {
        fs::write(&path, broken).unwrap();
        assert_eq!(Folds::load(&path), Folds::default(), "{broken}");
    }
    // Kept beside the layout and the recent directories, in a file of its own.
    let kept = cairn::folds_path().unwrap();
    assert_eq!(kept.file_name().unwrap(), "cairn-folds.json");
    assert_eq!(
        Some(kept.parent().unwrap()),
        paddock::remote_start::recent_path()
            .as_deref()
            .and_then(Path::parent)
    );
}

#[test]
fn the_text_is_shown_from_its_first_section() {
    assert_eq!(
        shown("[cairn] 规则\n接续约定\n\n### 本工作线\n记录 01\n\n## 停点\nx\n\n### 现场对比\ny\n"),
        "### 本工作线\n记录 01\n\n## 停点\nx\n\n### 现场对比\ny\n"
    );
    assert_eq!(shown("### 本工作线\n记录 01"), "### 本工作线\n记录 01");
    // No such line, the whole text: a heading of another level or without its space is not one.
    for whole in [
        "[cairn] 规则\n",
        "抬头\n#### 四级\n###紧挨着\n ## 二级\n",
        "",
    ] {
        assert_eq!(shown(whole), whole);
    }
}

#[test]
fn adopt_runs_only_once_confirmed_in_the_panes_directory_and_says_why_it_failed() {
    let temp = common::tempdir();
    let (bin, repo, plain) = places(temp.path());
    let program = cairn(&bin);
    let none = AtomicBool::new(false);

    // Nothing asked: nothing to confirm, so nothing to run.
    let mut adopting = Adopting::default();
    assert!(!adopting.confirm());
    assert_eq!(adopting, Adopting::Idle);
    // Adopt… only asks.
    adopting.ask(&repo);
    assert_eq!(adopting, Adopting::Asking(repo.clone()));
    // Cancel takes the question back.
    assert!(adopting.cancel());
    assert_eq!(adopting, Adopting::Idle);
    assert!(!adopting.confirm());
    assert!(calls(&bin).is_empty());

    // Asked and confirmed, once: it runs in the pane's directory.
    adopting.ask(&repo);
    assert!(adopting.confirm());
    assert_eq!(adopting, Adopting::Running(repo.clone()));
    assert!(!adopting.confirm());
    assert!(!adopting.cancel());
    let pane = repo.join("docs");
    let result = adopt(&program, dir(&pane), &none);
    assert_eq!(result, Ok(()));
    assert_eq!(calls(&bin), [format!("{}|adopt", pane.display())]);
    // Done, until cairn is read again, whatever that read shows.
    adopting.finish(&repo, result);
    assert_eq!(adopting, Adopting::Done(repo.clone()));
    assert!(!adopting.confirm());
    assert!(adopting.follow(Some(&repo)));
    assert_eq!(adopting, Adopting::Idle);

    // It fails: the first line of why, and the card stays, to try again or cancel.
    fs::write(bin.join("adopt.err"), "项目路径必须是 UTF-8\nsecond line\n").unwrap();
    fs::write(bin.join("adopt.code"), "1").unwrap();
    adopting.ask(&repo);
    assert!(adopting.confirm());
    let result = adopt(&program, dir(&repo), &none);
    assert_eq!(result, Err("cairn adopt: 项目路径必须是 UTF-8".to_owned()));
    adopting.finish(&repo, result.clone());
    let refused = Adopting::Refused(repo.clone(), "cairn adopt: 项目路径必须是 UTF-8".into());
    assert_eq!(adopting, refused);
    assert!(adopting.confirm());
    assert_eq!(adopting, Adopting::Running(repo.clone()));
    adopting.finish(&repo, result.clone());
    assert!(adopting.cancel());
    assert_eq!(adopting, Adopting::Idle);
    // A cairn that cannot be run says so.
    let missing = bin.join("no-such-cairn");
    let why = adopt(dir(&missing), dir(&repo), &none).unwrap_err();
    assert!(why.starts_with("cairn adopt: "), "{why}");

    // The card is this repository's: it stays while the tab shows it not adopted, and closes
    // when the pane is in another repository or the tab shows something else.
    adopting.ask(&repo);
    assert!(!adopting.follow(Some(&repo)));
    assert_eq!(adopting, Adopting::Asking(repo.clone()));
    assert!(adopting.follow(Some(&plain)));
    assert_eq!(adopting, Adopting::Idle);
    adopting.ask(&repo);
    assert!(adopting.follow(None));
    assert_eq!(adopting, Adopting::Idle);
    assert!(!adopting.follow(None));
    // Left while it ran: what came of it is another repository's, and is not shown.
    adopting.ask(&repo);
    assert!(adopting.confirm());
    assert!(adopting.follow(Some(&plain)));
    adopting.ask(&plain);
    adopting.finish(&repo, result);
    assert_eq!(adopting, Adopting::Asking(plain.clone()));
}

/// `cairn status --json` from cairn 0.2.0 in an adopted project unless `project` says otherwise:
/// each agent with its hooks installed and `last_seen` as given.
fn seen(claude: serde_json::Value, codex: serde_json::Value, project: &str) -> String {
    serde_json::json!({
        "agents": {
            "claude": { "installed": true, "last_seen": claude },
            "codex": { "installed": true, "last_seen": codex },
        },
        "project": { "status": project },
        "spool": { "pending_json": 0 },
    })
    .to_string()
}

#[test]
fn each_agents_hooks_tell_how_long_ago_they_last_ran_in_an_adopted_repository() {
    let temp = common::tempdir();
    let (bin, repo, _) = places(temp.path());
    let program = cairn(&bin);
    let none = AtomicBool::new(false);
    let put = |file: &str, text: &str| fs::write(bin.join(file), text).unwrap();
    let fired = |status: &str| {
        put("status.out", status);
        match read(&program, "git", dir(&repo), PAGE, now(), &east, &none) {
            Read::Found(found) => (found.claude_fired, found.codex_fired),
            other => panic!("{other:?}"),
        }
    };
    put("show.out", "{\"status\":\"no_data\"}");
    let never = serde_json::json!({
        "SessionStart": null, "UserPromptSubmit": null, "Stop": null, "SessionEnd": null,
    });
    let ago = |text: &str| Fired::Ago(text.into());

    // The latest of the four, written as the cards write ages; none of them is never.
    let claude = serde_json::json!({
        "SessionStart": "2026-10-10T08:50:43.687Z",
        "UserPromptSubmit": "2026-10-10T09:41:02.118Z",
        "Stop": "2026-10-10T09:42:55.004Z",
        "SessionEnd": null,
    });
    assert_eq!(
        fired(&seen(claude.clone(), never.clone(), "adopted")),
        (ago("2m"), Fired::Never)
    );
    let hours = serde_json::json!({ "SessionStart": "2026-10-10T06:44:59.000Z" });
    let days = serde_json::json!({ "Stop": "2026-09-30T09:45:00.000Z", "SessionEnd": null });
    assert_eq!(
        fired(&seen(hours, days, "adopted")),
        (ago("3.0h"), ago("10d"))
    );
    // A clock a little behind cairn's is no time at all, and seconds count.
    let ahead = serde_json::json!({ "Stop": "2026-10-10T09:45:07.250Z" });
    let seconds = serde_json::json!({ "Stop": "2026-10-10T09:44:15.999Z" });
    assert_eq!(
        fired(&seen(ahead, seconds, "adopted")),
        (ago("0s"), ago("45s"))
    );

    // Where the project is not adopted cairn records nothing, so "never" would say nothing.
    for project in ["not_adopted", "no_data"] {
        assert_eq!(
            fired(&seen(claude.clone(), never.clone(), project)),
            (Fired::Unknown, Fired::Unknown)
        );
    }
    // An agent without its hooks has not run them, whatever an old row says.
    let uninstalled = serde_json::json!({
        "agents": {
            "claude": { "installed": true, "last_seen": never },
            "codex": { "installed": false, "last_seen": claude },
        },
        "project": { "status": "adopted" },
        "spool": { "pending_json": 0 },
    })
    .to_string();
    assert_eq!(fired(&uninstalled), (Fired::Never, Fired::Unknown));
    // cairn before 0.2.0 does not say, and a time that cannot be read is not guessed at.
    assert_eq!(
        fired(&status(true, true, "adopted", 0)),
        (Fired::Unknown, Fired::Unknown)
    );
    for odd in [
        "yesterday",
        "2026-13-10T09:42:55.004Z",
        "2026-10-10 09:42:55",
        "18446744073709551615-10-10T09:42:55.004Z",
    ] {
        let odd = serde_json::json!({ "Stop": odd, "SessionStart": "2026-10-10T09:42:55.004Z" });
        assert_eq!(
            fired(&seen(odd, never.clone(), "adopted")),
            (Fired::Unknown, Fired::Never)
        );
    }
}

/// `cairn status --json` from a cairn that knows canter (cairn P1-27), in an adopted project: each
/// agent as given, `(installed, last_seen)`.
fn with_canter(
    claude: (bool, serde_json::Value),
    codex: (bool, serde_json::Value),
    canter: (bool, serde_json::Value),
) -> String {
    let agent = |(installed, seen): (bool, serde_json::Value)| serde_json::json!({ "installed": installed, "last_seen": seen });
    serde_json::json!({
        "agents": { "claude": agent(claude), "codex": agent(codex), "canter": agent(canter) },
        "project": { "status": "adopted" },
        "spool": { "pending_json": 0 },
    })
    .to_string()
}

#[test]
fn canter_is_a_third_agent_and_a_cairn_that_does_not_name_it_does_not_know_it() {
    let temp = common::tempdir();
    let (bin, repo, program) = adopted(temp.path(), &["01A"]);
    let none = AtomicBool::new(false);
    let at = || match read(&program, "git", dir(&repo), PAGE, now(), &east, &none) {
        Read::Found(found) => found,
        other => panic!("{other:?}"),
    };
    let put = |file: &str, text: &str| fs::write(bin.join(file), text).unwrap();
    let never = serde_json::json!({
        "SessionStart": null, "UserPromptSubmit": null, "Stop": null, "SessionEnd": null,
    });
    let recent = serde_json::json!({
        "SessionStart": "2026-10-10T09:40:00.000Z", "UserPromptSubmit": null,
        "Stop": "2026-10-10T09:42:55.004Z", "SessionEnd": null,
    });
    put(
        "list.out",
        &list(
            1,
            &[record(
                "01A",
                "2026-10-10T09:44:15.999Z",
                "canter",
                Some("main"),
                "checkpoint",
                "canter 存的",
            )],
        ),
    );
    put(
        "ledger.out",
        &ledger(
            9,
            &[item(
                "L1",
                1,
                "state",
                "canter 加的",
                None,
                ("2026-10-16T02:12:01.000Z", "2026-10-16T02:12:01.000Z"),
                "canter:7a8b9c0d-1111-2222",
            )],
        ),
    );

    // Only canter's hooks: the project is read as having hooks, and canter is shown as the
    // other two are.
    put(
        "status.out",
        &with_canter(
            (false, never.clone()),
            (false, never.clone()),
            (true, recent.clone()),
        ),
    );
    let found = at();
    assert_eq!(
        (found.claude, found.codex, found.canter),
        (false, false, Some(true))
    );
    assert_eq!(found.canter_fired, Fired::Ago("2m".into()));
    // What canter saved and added is by Canter, as Claude's is by Claude.
    let Body::Records(Records { notes, .. }) = &found.body else {
        panic!("{:?}", found.body);
    };
    let notes = notes.as_ref().unwrap();
    assert_eq!(notes.next[0].note.agent, "canter");
    assert_eq!(notes.next[0].note.by, "Canter");
    let Some(Ledger::Groups(groups)) = &found.ledger else {
        panic!("{:?}", found.ledger);
    };
    assert_eq!(groups[0].entries[0].by, "Canter");
    assert_eq!(groups[0].entries[0].session.as_deref(), Some("7a8b9c0d"));

    // Installed and never run is said, as for the other two.
    put(
        "status.out",
        &with_canter(
            (true, recent.clone()),
            (false, never.clone()),
            (true, never.clone()),
        ),
    );
    let found = at();
    assert_eq!(found.canter_fired, Fired::Never);
    assert_eq!(found.claude_fired, Fired::Ago("2m".into()));

    // cairn says canter is not installed (no canter on the machine looks the same): shown as not
    // installed, and with neither of the others the project has no hooks, as before.
    put(
        "status.out",
        &with_canter(
            (false, never.clone()),
            (false, never.clone()),
            (false, recent.clone()),
        ),
    );
    let found = at();
    assert_eq!(found.canter, Some(false));
    assert_eq!(found.canter_fired, Fired::Unknown);
    assert_eq!(found.body, Body::NoHooks);
    assert_eq!(found.ledger, None);

    // A cairn from before canter does not name it: not known, nothing fails, and Claude and
    // Codex read as they did.
    put("status.out", &status(true, false, "adopted", 0));
    let found = at();
    assert_eq!(
        (found.claude, found.codex, found.canter),
        (true, false, None)
    );
    assert_eq!(found.canter_fired, Fired::Unknown);
    assert!(matches!(found.body, Body::Records(_)));
    put("status.out", &status(false, false, "adopted", 0));
    assert_eq!(at().body, Body::NoHooks);
}
