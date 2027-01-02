//! The right sidebar's Kanban tab, what it knows: each task file in `docs/任务/` on the focused
//! repository's main is a card, and where it stands is read from Git and corral, never stored
//! (DESIGN §13 P5-29). Git is read in the background with read-only commands (`read`); the agents
//! come from the left sidebar's listing (`Seen`); `board` puts the two together. Nothing here
//! acts on an agent. Four things write: a new draft (`create_draft`), never over a file that is
//! there; taking a `待用户：` line out of a task file on main with a commit of that file alone
//! (`clear_asks`); a task's `优先：` line, committed the same way (`set_priority`) or, in a draft,
//! only written (`set_draft_priority`); and the task dialog's edit of a queued task file, its head's
//! own lines and its body, committed the same way (`save_task`) or, in a draft, only written
//! (`save_draft`).
use crate::{agents::Status, card, git, task_plan};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

/// Where the task files are, in every repository.
pub const TASKS: &str = "docs/任务";
/// The branch the task files are read from, and branches are measured against.
pub const MAIN: &str = "main";
/// How many DONE cards are listed, newest first, until all are asked for.
pub const DONE_KEPT: usize = 5;
/// How far back main's history is read for merges and wrap-ups.
const HISTORY: &str = "5000";

/// A task file, as its text says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    /// From the start of the file's name, such as `P5-29a`.
    pub id: String,
    /// The first line after `# 任务：`, or the rest of the file's name.
    pub title: String,
    /// The file's name within `docs/任务/`.
    pub file: String,
    /// From the `- worktree：` line of 「在哪里干活」.
    pub worktree: Option<String>,
    pub branch: Option<String>,
    /// From an optional `依赖：` line: the task this one waits for.
    pub depends: Option<String>,
    /// From an optional `待用户：` line at the head of the file: what the user is waited on for.
    pub asks: Option<String>,
    /// From an optional `执行：` line at the head of the file; without one, the controller decides.
    pub doer: Doer,
    /// From an optional `优先：` line at the head of the file; without one, medium.
    pub priority: Priority,
    /// What in the text the board or the controller could read wrong.
    pub problems: Vec<Problem>,
}

/// A task's priority: `优先：高` or `优先：低` at the head of its file, or medium without the line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Priority {
    High,
    #[default]
    Medium,
    Low,
}

impl Priority {
    pub const ALL: [Priority; 3] = [Priority::High, Priority::Medium, Priority::Low];

    pub fn label(self) -> &'static str {
        match self {
            Priority::High => "High",
            Priority::Medium => "Medium",
            Priority::Low => "Low",
        }
    }

    /// The word its line says.
    fn word(self) -> &'static str {
        match self {
            Priority::High => "高",
            Priority::Medium => "中",
            Priority::Low => "低",
        }
    }

    fn of(word: &str) -> Option<Priority> {
        Priority::ALL.into_iter().find(|p| p.word() == word)
    }
}

/// Who does a task: `执行：主控` or `执行：派出` at the head of its file, or, without the line, the
/// controller decides (DESIGN §13 P5-69); `执行：swarm` for several agents that write it together, split
/// as its `## 拆法` says (P5-274, [`task_plan`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Doer {
    #[default]
    Decides,
    Controller,
    Agent,
    Swarm,
}

impl Doer {
    pub const ALL: [Doer; 4] = [Doer::Decides, Doer::Controller, Doer::Agent, Doer::Swarm];

    pub fn label(self) -> &'static str {
        match self {
            Doer::Decides => "Controller decides",
            Doer::Controller => "Controller",
            Doer::Agent => "Agent",
            Doer::Swarm => "Swarm",
        }
    }

    /// The word its line says; none when the controller decides.
    fn word(self) -> Option<&'static str> {
        match self {
            Doer::Decides => None,
            Doer::Controller => Some("主控"),
            Doer::Agent => Some("派出"),
            Doer::Swarm => Some("swarm"),
        }
    }

    fn of(word: &str) -> Option<Doer> {
        Doer::ALL.into_iter().find(|d| d.word() == Some(word))
    }
}

/// What in a task file the board or the controller could read wrong.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// The first line is not `# 任务：<title>`.
    Title,
    /// A `优先：` line says something other than 高, 中 or 低: read as medium.
    Priority(String),
    /// More than one `优先：` line at the head: the first counts.
    Priorities,
    /// An `执行：` line says something other than 主控 or 派出: the controller decides.
    Doer(String),
    /// More than one `执行：` line at the head: the first counts.
    Doers,
    /// `执行：swarm` without a `## 拆法` section, and with one that cannot be read, and why (P5-274).
    NoPlan,
    Plan(String),
    /// `依赖：` names a task with no file in `docs/任务/`.
    Depends(String),
    /// `依赖：` names no task here: on a private one (`kanban_private`, P5-253).
    NoTask(String),
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Problem::Title => write!(f, "The first line isn't \u{201c}# 任务：<title>\u{201d}"),
            Problem::Priority(said) => write!(
                f,
                "\u{201c}优先：{said}\u{201d} isn't 高, 中 or 低, so it's sorted as medium"
            ),
            Problem::Priorities => write!(f, "More than one 优先： line; the first one counts"),
            Problem::Doer(said) => write!(
                f,
                "\u{201c}执行：{said}\u{201d} isn't 主控, 派出 or swarm, so the controller decides"
            ),
            Problem::Doers => write!(f, "More than one 执行： line; the first one counts"),
            Problem::NoPlan => write!(
                f,
                "\u{201c}执行：swarm\u{201d} needs a {} section",
                task_plan::HEADING
            ),
            Problem::Plan(why) => write!(f, "{} can\u{2019}t be read: {why}", task_plan::HEADING),
            Problem::Depends(id) => write!(f, "依赖： {id} has no task file in {TASKS}"),
            Problem::NoTask(id) => write!(f, "依赖： {id} isn't a task here"),
        }
    }
}

/// What a task file's text gives, apart from its name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Text {
    title: Option<String>,
    worktree: Option<String>,
    branch: Option<String>,
    depends: Option<String>,
    asks: Option<String>,
    doer: Doer,
    priority: Priority,
    /// What the text alone shows to be wrong.
    problems: Vec<Problem>,
    /// It has a `## 完成记录` section.
    record: bool,
    /// How many parts it is split into, when several agents write it and that can be read.
    parts: Option<usize>,
}

/// The id a task file's name starts with: a first part of capitals and digits (`P5`, `M0`,
/// `T76`), then parts that start with a digit (`29a`) or a capital followed by a digit (`T1`).
pub fn task_id(file: &str) -> Option<String> {
    let stem = file.strip_suffix(".md").unwrap_or(file);
    let mut parts = stem.split('-');
    let first = parts.next()?;
    let letters = first.bytes().take_while(u8::is_ascii_uppercase).count();
    let digits = first[letters..]
        .bytes()
        .take_while(u8::is_ascii_digit)
        .count();
    if letters == 0
        || digits == 0
        || !first[letters + digits..]
            .bytes()
            .all(|b| b.is_ascii_lowercase())
    {
        return None;
    }
    let mut id = first.to_owned();
    for part in parts {
        let bytes = part.as_bytes();
        let more = match bytes {
            [b'0'..=b'9', ..] => part.bytes().all(|b| b.is_ascii_alphanumeric()),
            [b'A'..=b'Z', b'0'..=b'9', ..] => part.bytes().all(|b| b.is_ascii_alphanumeric()),
            _ => false,
        };
        if !more {
            break;
        }
        id.push('-');
        id.push_str(part);
    }
    Some(id)
}

/// The task in `file`, or `None` for a file whose name has no id.
pub fn parse(file: &str, text: &str) -> Option<Task> {
    task(file, &read_text(text))
}

fn task(file: &str, text: &Text) -> Option<Task> {
    task_id(file).map(|id| entry(file, id, text))
}

/// A draft: shown even when its name has no id, then with an empty id and its name for a title.
pub fn draft(file: &str, text: &str) -> Task {
    entry(file, task_id(file).unwrap_or_default(), &read_text(text))
}

fn entry(file: &str, id: String, text: &Text) -> Task {
    let title = text.title.clone().unwrap_or_else(|| {
        let stem = file.strip_suffix(".md").unwrap_or(file);
        let rest = stem[id.len()..].trim_start_matches('-');
        if rest.is_empty() {
            id.clone()
        } else {
            rest.to_owned()
        }
    });
    Task {
        id,
        title,
        file: file.to_owned(),
        worktree: text.worktree.clone(),
        branch: text.branch.clone(),
        depends: text.depends.clone(),
        asks: text.asks.clone(),
        doer: text.doer,
        priority: text.priority,
        problems: text.problems.clone(),
    }
}

/// Whether the file has a completion record: a `## 完成记录` heading.
pub fn has_record(text: &str) -> bool {
    read_text(text).record
}

fn read_text(text: &str) -> Text {
    let mut out = Text::default();
    let first = text.lines().next().unwrap_or_default().trim_end();
    let titled = ["# 任务：", "# 任务:"]
        .iter()
        .find_map(|prefix| first.strip_prefix(prefix))
        .is_some_and(|title| !title.trim().is_empty());
    if !titled {
        out.problems.push(Problem::Title);
    }
    let mut section = "";
    let (mut prioritized, mut assigned) = (false, false);
    for line in text.lines() {
        let line = line.trim_end();
        if out.title.is_none()
            && let Some(rest) = line.strip_prefix("# ")
        {
            out.title = Some(heading(rest));
            continue;
        }
        if let Some(name) = line.strip_prefix("## ") {
            section = name.trim();
            if section == "完成记录" {
                out.record = true;
            }
            continue;
        }
        if out.depends.is_none()
            && let Some(depends) = depends_value(line)
        {
            out.depends = depends;
            continue;
        }
        // Only at the head, before any section: a record that quotes the line does not count.
        if section.is_empty()
            && out.asks.is_none()
            && let Some(rest) = line
                .strip_prefix("待用户：")
                .or_else(|| line.strip_prefix("待用户:"))
        {
            out.asks = Some(rest.trim().to_owned());
            continue;
        }
        // Also only at the head; the first counts, and one it cannot read leaves it to the
        // controller.
        if section.is_empty()
            && let Some(rest) = doer_value(line)
        {
            if assigned {
                if !out.problems.contains(&Problem::Doers) {
                    out.problems.push(Problem::Doers);
                }
            } else {
                assigned = true;
                out.doer = Doer::of(rest).unwrap_or_else(|| {
                    out.problems.push(Problem::Doer(rest.to_owned()));
                    Doer::Decides
                });
            }
            continue;
        }
        // Also only at the head; the first counts, and one it cannot read is medium.
        if section.is_empty()
            && let Some(rest) = priority_value(line)
        {
            if prioritized {
                if !out.problems.contains(&Problem::Priorities) {
                    out.problems.push(Problem::Priorities);
                }
            } else {
                prioritized = true;
                out.priority = Priority::of(rest).unwrap_or_else(|| {
                    out.problems.push(Problem::Priority(rest.to_owned()));
                    Priority::Medium
                });
            }
            continue;
        }
        // The first worktree line of 「在哪里干活」: an earlier mention, such as a prototype's
        // branch in the background, is not this task's.
        if section == "在哪里干活"
            && out.worktree.is_none()
            && out.branch.is_none()
            && let Some(rest) = line
                .strip_prefix("- worktree：")
                .or_else(|| line.strip_prefix("- worktree:"))
        {
            let quoted: Vec<&str> = rest.split('`').skip(1).step_by(2).collect();
            out.worktree = quoted
                .first()
                .map(|path| path.trim_end_matches('/').to_owned())
                .filter(|path| !path.is_empty());
            out.branch = rest
                .find("分支")
                .and_then(|at| rest[at..].split('`').nth(1))
                .map(str::to_owned)
                .filter(|branch| !branch.is_empty());
        }
    }
    if out.doer == Doer::Swarm {
        match task_plan::parts_in(&text[head(text).len()..]) {
            Some(Ok(parts)) => out.parts = Some(parts),
            Some(Err(why)) => out.problems.push(Problem::Plan(why)),
            None => out.problems.push(Problem::NoPlan),
        }
    }
    out
}

/// The task a `依赖：` line names, for a line that is one: the id it starts with, if any.
fn depends_value(line: &str) -> Option<Option<String>> {
    let rest = line
        .strip_prefix("依赖：")
        .or_else(|| line.strip_prefix("依赖:"))?;
    let token: String = rest
        .trim()
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    Some(task_id(token.trim_end_matches('-')))
}

/// What a `优先：` line says, for a line that is one.
fn priority_value(line: &str) -> Option<&str> {
    line.strip_prefix("优先：")
        .or_else(|| line.strip_prefix("优先:"))
        .map(str::trim)
}

/// What an `执行：` line says, for a line that is one.
fn doer_value(line: &str) -> Option<&str> {
    line.strip_prefix("执行：")
        .or_else(|| line.strip_prefix("执行:"))
        .map(str::trim)
}

/// A title line's words after `任务：` (and any id before it, as in `任务 P3-1：`).
fn heading(rest: &str) -> String {
    let rest = rest.trim();
    let Some(after) = rest.strip_prefix("任务") else {
        return rest.to_owned();
    };
    match after.find(['：', ':']) {
        Some(at) => {
            let colon = after[at..].chars().next().map_or(1, char::len_utf8);
            after[at + colon..].trim().to_owned()
        }
        None => after.trim().to_owned(),
    }
}

/// The id at the start of a commit subject after `prefix` (`收尾:`, `合并`): the whole of it, so
/// `P5-24a` is never taken for `P5-24`.
fn subject_id<'a>(subject: &'a str, prefixes: &[&str]) -> Option<&'a str> {
    let rest = prefixes
        .iter()
        .find_map(|prefix| subject.strip_prefix(prefix))?
        .trim_start();
    let end = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .unwrap_or(rest.len());
    let id = rest[..end].trim_end_matches('-');
    (!id.is_empty()).then_some(id)
}

/// The id a wrap-up commit (`收尾: <id> …`) is for.
pub fn wrapped_id(subject: &str) -> Option<&str> {
    subject_id(subject, &["收尾:", "收尾："])
}

/// Why a wrap-up commit drops its task (`收尾: <id> 不做：<why>`), when it does.
pub fn dropped(subject: &str) -> Option<&str> {
    let id = wrapped_id(subject)?;
    let rest = subject[subject.find(id)? + id.len()..].trim_start();
    let why = rest
        .strip_prefix("不做：")
        .or_else(|| rest.strip_prefix("不做:"))?;
    Some(why.trim())
}

/// The id a merge commit (`合并 <id>：…`) is for.
pub fn merged_id(subject: &str) -> Option<&str> {
    subject_id(subject, &["合并 ", "合并"])
}

/// The board's five columns, in their order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Column {
    Queued,
    InProgress,
    ToReview,
    Merged,
    Done,
}

impl Column {
    pub const ALL: [Column; 5] = [
        Column::Queued,
        Column::InProgress,
        Column::ToReview,
        Column::Merged,
        Column::Done,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Column::Queued => "Queued",
            Column::InProgress => "In progress",
            Column::ToReview => "To review",
            Column::Merged => "Merged",
            Column::Done => "Done",
        }
    }

    /// What the group holds, shown when the mouse is on its header.
    pub fn note(self) -> &'static str {
        match self {
            Column::Queued => "Not started",
            Column::InProgress => "",
            Column::ToReview => "Not merged",
            Column::Merged => "Not wrapped up",
            Column::Done => "Last 5",
        }
    }
}

/// The groups folded when nothing says otherwise: DONE.
pub fn folded_default() -> Vec<Column> {
    vec![Column::Done]
}

/// A branch as Git has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Branch {
    /// When its tip was committed, in seconds since the epoch.
    pub time: i64,
    /// Merged into main: its tip is reachable from main but not on main's own line, so a branch
    /// just made from main, with nothing of its own, is not taken for merged.
    pub merged: bool,
}

/// What Git says about one repository.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    /// The main worktree, where the task files are opened.
    pub repo: PathBuf,
    /// Its directory's name.
    pub name: String,
    /// The task files on main, in natural order of their ids.
    pub tasks: Vec<Task>,
    /// Task files in the main worktree that main does not have, untracked or only staged, in
    /// natural order of their ids.
    pub drafts: Vec<Task>,
    /// Ids with a wrap-up commit on main, and its time.
    pub wrapped: HashMap<String, i64>,
    /// Ids whose latest wrap-up drops them (`收尾: <id> 不做：<why>`), and why.
    pub dropped: HashMap<String, String>,
    /// Ids with a merge commit on main, and its time.
    pub merges: HashMap<String, i64>,
    pub branches: HashMap<String, Branch>,
    /// Each worktree's path and the branch it has out.
    pub worktrees: Vec<(String, Option<String>)>,
    /// Ids whose task file has a completion record: on its branch, or on main when the branch
    /// is not there.
    pub records: HashSet<String>,
    /// Lines added and deleted since main, by id, for tasks not yet merged: in its worktree,
    /// committed or not, else on its branch.
    pub lines: HashMap<String, (u64, u64)>,
    /// How many parts a task is split into, by its file, for those several agents write together
    /// (P5-274).
    pub parts: HashMap<String, usize>,
}

impl Facts {
    /// The task's worktree is there: its path, or its branch checked out somewhere.
    pub fn worktree(&self, task: &Task) -> Option<&str> {
        self.worktrees
            .iter()
            .find(|(path, branch)| {
                task.worktree.as_deref() == Some(path.as_str())
                    || (task.branch.is_some() && branch.as_deref() == task.branch.as_deref())
            })
            .map(|(path, _)| path.as_str())
    }

    /// The task's branch, when it is there and is not main.
    fn branch(&self, task: &Task) -> Option<&Branch> {
        let name = task.branch.as_deref().filter(|b| *b != MAIN)?;
        self.branches.get(name)
    }
}

/// What reading a repository found.
#[derive(Clone, Debug, PartialEq)]
pub enum Read {
    NotRepository,
    /// A repository without a main branch.
    NoMain {
        name: String,
    },
    /// Main has no task files; `repo` is the main worktree, where New task writes the first.
    NoTasks {
        name: String,
        repo: PathBuf,
    },
    Board(Box<Facts>),
    /// Git could not be run or failed.
    Failed,
}

/// Task files' texts as read, by blob id, so a file is read only when it changes.
pub type Cache = Mutex<HashMap<String, Text>>;

pub fn cache() -> Cache {
    Mutex::new(HashMap::new())
}

/// Reads the repository `cwd` is in: its main worktree's task files on main and its drafts, main's
/// merges and wrap-ups, its branches and worktrees, and for each task not yet merged its
/// completion record and changed lines. Only read-only Git commands, through [`git::git`]'s
/// options; the drafts are read from disk.
pub fn read(program: &str, cwd: &str, cache: &Cache, cancel: &AtomicBool) -> Read {
    let Some((top, _)) = git::repository(program, cwd, cancel) else {
        return Read::NotRepository;
    };
    let run = |dir: &Path, args: &[&str]| -> Option<Vec<u8>> {
        let out = git::git(program, dir, args, cancel)?;
        out.status.success().then_some(out.stdout)
    };
    let text = |dir: &Path, args: &[&str]| -> Option<String> {
        run(dir, args).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
    };
    let Some(list) = text(&top, &["worktree", "list", "--porcelain"]) else {
        return Read::Failed;
    };
    let worktrees = worktrees(&list);
    // The first worktree listed is the main one.
    let repo = worktrees
        .first()
        .map(|(path, _)| PathBuf::from(path))
        .unwrap_or_else(|| top.clone());
    let name = repo
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let main = format!("refs/heads/{MAIN}");
    if run(
        &repo,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{main}^{{commit}}"),
        ],
    )
    .is_none()
    {
        return if cancel.load(Ordering::Relaxed) {
            Read::Failed
        } else {
            Read::NoMain { name }
        };
    }
    let Some(listing) = run(&repo, &["ls-tree", "-z", &main, "--", &format!("{TASKS}/")]) else {
        return Read::Failed;
    };
    let files: Vec<(String, String)> = listing
        .split(|b| *b == 0)
        .filter_map(|entry| {
            let entry = std::str::from_utf8(entry).ok()?;
            let (meta, path) = entry.split_once('\t')?;
            let mut meta = meta.split(' ');
            let (_, kind, oid) = (meta.next()?, meta.next()?, meta.next()?);
            let file = path.strip_prefix(TASKS)?.strip_prefix('/')?;
            (kind == "blob" && file.ends_with(".md") && !file.contains('/'))
                .then(|| (file.to_owned(), oid.to_owned()))
        })
        .collect();
    // Those not read before, all with one command: one each would take seconds in a repository
    // with a couple of hundred (P5-112). Any it does not give are read on their own below.
    let unread: Vec<&str> = match cache.lock() {
        Ok(kept) => files
            .iter()
            .map(|(_, oid)| oid.as_str())
            .filter(|oid| !kept.contains_key(*oid))
            .collect(),
        Err(_) => Vec::new(),
    };
    if !unread.is_empty() {
        let input: Vec<u8> = unread
            .iter()
            .flat_map(|oid| [oid.as_bytes(), b"\n"])
            .flatten()
            .copied()
            .collect();
        let out = git::git_input(program, &repo, &["cat-file", "--batch"], input, cancel)
            .filter(|out| out.status.success());
        if let (Some(out), Ok(mut kept)) = (out, cache.lock()) {
            for (oid, bytes) in batch(&out.stdout) {
                kept.insert(oid, read_text(&String::from_utf8_lossy(bytes)));
            }
        }
    }
    let blob = |oid: &str| -> Option<Text> {
        if let Some(text) = cache.lock().ok()?.get(oid) {
            return Some(text.clone());
        }
        let bytes = run(&repo, &["cat-file", "blob", oid])?;
        let text = read_text(&String::from_utf8_lossy(&bytes));
        cache.lock().ok()?.insert(oid.to_owned(), text.clone());
        Some(text)
    };
    let (mut tasks, mut parts) = (Vec::new(), HashMap::new());
    let mut main_records = HashSet::new();
    for (file, oid) in &files {
        let Some(text) = blob(oid) else {
            return Read::Failed;
        };
        if let Some(task) = task(file, &text) {
            if text.record {
                main_records.insert(task.id.clone());
            }
            parts.extend(text.parts.map(|count| (file.clone(), count)));
            tasks.push(task);
        }
    }
    // Drafts: the main worktree's task files main does not have, read as they are on disk. A
    // main worktree Git cannot list (a bare repository) has none.
    let on_main: HashSet<&str> = files.iter().map(|(file, _)| file.as_str()).collect();
    let listed = run(
        &repo,
        &[
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
            "--",
            &format!("{TASKS}/"),
        ],
    )
    .unwrap_or_default();
    let mut drafts: Vec<Task> = listed
        .split(|b| *b == 0)
        .filter_map(|path| {
            let path = std::str::from_utf8(path).ok()?;
            let file = path.strip_prefix(TASKS)?.strip_prefix('/')?;
            if !file.ends_with(".md") || file.contains('/') || on_main.contains(file) {
                return None;
            }
            let text = std::fs::read_to_string(repo.join(path)).ok()?;
            let count = read_text(&text).parts;
            parts.extend(count.map(|count| (file.to_owned(), count)));
            Some(draft(file, &text))
        })
        .collect();
    drafts.sort_by(|a, b| natural(&a.id, &b.id).then_with(|| a.file.cmp(&b.file)));
    if tasks.is_empty() && drafts.is_empty() {
        return if cancel.load(Ordering::Relaxed) {
            Read::Failed
        } else {
            Read::NoTasks { name, repo }
        };
    }
    tasks.sort_by(|a, b| natural(&a.id, &b.id).then_with(|| a.file.cmp(&b.file)));
    // Main's own line: its merges and wrap-ups, newest first, and the commits on it.
    let Some(log) = text(
        &repo,
        &[
            "log",
            "--first-parent",
            "-n",
            HISTORY,
            "--format=%H%x1f%ct%x1f%s%x1e",
            &main,
            "--",
        ],
    ) else {
        return Read::Failed;
    };
    let mut line = HashSet::new();
    let (mut wrapped, mut merges, mut dropped_ids) =
        (HashMap::new(), HashMap::new(), HashMap::new());
    for record in log.split('\x1e') {
        let mut fields = record.trim_start_matches('\n').splitn(3, '\x1f');
        let (Some(hash), Some(time), Some(subject)) = (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let time: i64 = time.parse().unwrap_or(0);
        line.insert(hash.to_owned());
        // Newest first: the latest wrap-up says whether it was dropped.
        if let Some(id) = wrapped_id(subject)
            && !wrapped.contains_key(id)
        {
            wrapped.insert(id.to_owned(), time);
            if let Some(why) = dropped(subject) {
                dropped_ids.insert(id.to_owned(), why.to_owned());
            }
        }
        if let Some(id) = merged_id(subject) {
            merges.entry(id.to_owned()).or_insert(time);
        }
    }
    let Some(refs) = text(
        &repo,
        &[
            "for-each-ref",
            "--format=%(refname:short)%1f%(objectname)%1f%(committerdate:unix)",
            "refs/heads/",
        ],
    ) else {
        return Read::Failed;
    };
    let Some(merged) = text(
        &repo,
        &["branch", "--merged", &main, "--format=%(refname:short)"],
    ) else {
        return Read::Failed;
    };
    let merged: HashSet<&str> = merged.lines().collect();
    let branches: HashMap<String, Branch> = refs
        .lines()
        .filter_map(|row| {
            let mut fields = row.split('\x1f');
            let (name, oid, time) = (fields.next()?, fields.next()?, fields.next()?);
            Some((
                name.to_owned(),
                Branch {
                    time: time.parse().unwrap_or(0),
                    merged: merged.contains(name) && !line.contains(oid),
                },
            ))
        })
        .collect();
    let mut facts = Facts {
        repo: repo.clone(),
        name,
        tasks,
        drafts,
        wrapped,
        dropped: dropped_ids,
        merges,
        branches,
        worktrees,
        records: HashSet::new(),
        lines: HashMap::new(),
        parts,
    };
    // What only the tasks still open need: their completion records and changed lines.
    let open: Vec<Task> = facts
        .tasks
        .iter()
        .filter(|t| {
            !facts.wrapped.contains_key(&t.id)
                && !facts.merges.contains_key(&t.id)
                && !facts.branch(t).is_some_and(|b| b.merged)
        })
        .cloned()
        .collect();
    for task in &open {
        if cancel.load(Ordering::Relaxed) {
            return Read::Failed;
        }
        let record = match (facts.branch(task), &task.branch) {
            (Some(_), Some(branch)) => {
                let path = format!("{TASKS}/{}", task.file);
                run(&repo, &["ls-tree", "-z", branch, "--", &path])
                    .and_then(|entry| {
                        let entry = String::from_utf8_lossy(&entry).into_owned();
                        let oid = entry.split('\t').next()?.split(' ').nth(2)?.to_owned();
                        blob(&oid)
                    })
                    .is_some_and(|text| text.record)
            }
            _ => main_records.contains(&task.id),
        };
        if record {
            facts.records.insert(task.id.clone());
        }
        let lines = match (facts.worktree(task), &task.branch) {
            (Some(path), _) => git::lines_since(program, Path::new(path), &main, cancel),
            (None, Some(branch)) if facts.branch(task).is_some() => {
                git::branch_lines(program, &repo, &main, branch, cancel)
            }
            _ => None,
        };
        if let Some(lines) = lines.filter(|(added, deleted)| added + deleted > 0) {
            facts.lines.insert(task.id.clone(), lines);
        }
    }
    if cancel.load(Ordering::Relaxed) {
        return Read::Failed;
    }
    Read::Board(Box::new(facts))
}

/// `git cat-file --batch`'s output: each blob it gave, by its id. One it could not give
/// (`<oid> missing`) is left out; anything it cannot make sense of ends the reading there.
fn batch(out: &[u8]) -> Vec<(String, &[u8])> {
    let mut blobs = Vec::new();
    let mut rest = out;
    while let Some(end) = rest.iter().position(|b| *b == b'\n') {
        let head = String::from_utf8_lossy(&rest[..end]).into_owned();
        rest = &rest[end + 1..];
        let mut fields = head.split(' ');
        let (Some(oid), Some(kind)) = (fields.next(), fields.next()) else {
            break;
        };
        let Some(size) = fields.next().and_then(|size| size.parse::<usize>().ok()) else {
            // `missing`, `ambiguous`: no contents follow.
            continue;
        };
        // The contents, then a newline.
        if rest.len() <= size || rest[size] != b'\n' {
            break;
        }
        if kind == "blob" {
            blobs.push((oid.to_owned(), &rest[..size]));
        }
        rest = &rest[size + 1..];
    }
    blobs
}

/// `git worktree list --porcelain`: each worktree's path and the branch it has out.
fn worktrees(list: &str) -> Vec<(String, Option<String>)> {
    let mut out = Vec::new();
    for block in list.split("\n\n") {
        let mut path = None;
        let mut branch = None;
        for line in block.lines() {
            if let Some(rest) = line.strip_prefix("worktree ") {
                path = Some(rest.trim_end_matches('/').to_owned());
            } else if let Some(rest) = line.strip_prefix("branch ") {
                branch = Some(rest.strip_prefix("refs/heads/").unwrap_or(rest).to_owned());
            }
        }
        if let Some(path) = path {
            out.push((path, branch));
        }
    }
    out
}

/// Ids compared with their numbers as numbers: `P5-9` before `P5-10`.
pub fn natural(a: &str, b: &str) -> std::cmp::Ordering {
    fn chunks(s: &str) -> Vec<(bool, &str)> {
        let mut out = Vec::new();
        let mut start = 0;
        let bytes = s.as_bytes();
        for i in 1..=bytes.len() {
            if i == bytes.len() || bytes[i].is_ascii_digit() != bytes[start].is_ascii_digit() {
                out.push((bytes[start].is_ascii_digit(), &s[start..i]));
                start = i;
            }
        }
        out
    }
    let (a, b) = (chunks(a), chunks(b));
    for (x, y) in a.iter().zip(&b) {
        let order = match (x, y) {
            ((true, x), (true, y)) => x
                .parse::<u64>()
                .unwrap_or(0)
                .cmp(&y.parse::<u64>().unwrap_or(0))
                .then_with(|| x.cmp(y)),
            ((_, x), (_, y)) => x.cmp(y),
        };
        if order.is_ne() {
            return order;
        }
    }
    a.len().cmp(&b.len())
}

/// Where an id is already taken by a task file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// On a local branch, main or another.
    Branch(String),
    /// In the main worktree's `docs/任务/` on disk, committed or not.
    Worktree,
}

/// Every id a task file has in the repository whose main worktree is `repo`, and the first place
/// it was found: main, then the main worktree on disk, then the other local branches. `None` when
/// Git could not be read. Only read-only Git commands, through [`git::git`]'s options.
pub fn taken(program: &str, repo: &Path, cancel: &AtomicBool) -> Option<HashMap<String, Place>> {
    let run = |args: &[&str]| -> Option<Vec<u8>> {
        let out = git::git(program, repo, args, cancel)?;
        out.status.success().then_some(out.stdout)
    };
    let refs = run(&["for-each-ref", "--format=%(refname:short)", "refs/heads/"])?;
    let refs = String::from_utf8_lossy(&refs);
    let branches: Vec<&str> = refs.lines().collect();
    let files = |branch: &str| -> Option<Vec<String>> {
        let listing = run(&[
            "ls-tree",
            "-z",
            "--name-only",
            &format!("refs/heads/{branch}"),
            "--",
            &format!("{TASKS}/"),
        ])?;
        Some(
            listing
                .split(|b| *b == 0)
                .filter_map(|path| {
                    let path = std::str::from_utf8(path).ok()?;
                    Some(path.strip_prefix(TASKS)?.strip_prefix('/')?.to_owned())
                })
                .collect(),
        )
    };
    let on_disk: Vec<String> = std::fs::read_dir(repo.join(TASKS))
        .map(|dir| {
            dir.filter_map(|entry| entry.ok()?.file_name().into_string().ok())
                .collect()
        })
        .unwrap_or_default();
    // Main first, so an id there is told as main's; then the worktree; then the other branches.
    let mut places = Vec::new();
    if branches.contains(&MAIN) {
        places.push((Place::Branch(MAIN.to_owned()), files(MAIN)?));
    }
    places.push((Place::Worktree, on_disk));
    for branch in branches.iter().filter(|b| **b != MAIN) {
        places.push((Place::Branch((*branch).to_owned()), files(branch)?));
    }
    let mut ids = HashMap::new();
    for (place, files) in places {
        for file in files.iter().filter(|f| f.ends_with(".md")) {
            if let Some(id) = task_id(file) {
                ids.entry(id).or_insert_with(|| place.clone());
            }
        }
    }
    Some(ids)
}

/// The id offered for a new task: the next number in the highest series that numbers its tasks
/// (`P5-29c`, `P5-10-11` → `P5-30`); with no such series, the one after the highest id of one part
/// (`M3` → `M4`); `None` with no ids at all.
pub fn next_id<'a>(ids: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let mut series: Option<(&str, u64)> = None;
    let mut single: Option<&str> = None;
    for id in ids {
        let mut parts = id.split('-');
        let Some(first) = parts.next() else {
            continue;
        };
        let number = parts.next().and_then(|part| {
            let end = part
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(part.len());
            part[..end].parse::<u64>().ok()
        });
        match (number, series) {
            (Some(n), Some((top, most))) => match natural(first, top) {
                std::cmp::Ordering::Greater => series = Some((first, n)),
                std::cmp::Ordering::Equal if n > most => series = Some((first, n)),
                _ => {}
            },
            (Some(n), None) => series = Some((first, n)),
            (None, _) if first == id && single.is_none_or(|s| natural(id, s).is_gt()) => {
                single = Some(id);
            }
            (None, _) => {}
        }
    }
    if let Some((first, most)) = series {
        return Some(format!("{first}-{}", most + 1));
    }
    let single = single?;
    let letters = single.bytes().take_while(u8::is_ascii_uppercase).count();
    let digits = single[letters..]
        .bytes()
        .take_while(u8::is_ascii_digit)
        .count();
    let number: u64 = single[letters..letters + digits].parse().ok()?;
    Some(format!("{}{}", &single[..letters], number + 1))
}

/// How much of the title goes into the file's name, in characters.
const NAME_TITLE: usize = 80;

/// The new task file's name: `<id>-<title>.md`, the title's spaces, control characters and what a
/// file name cannot hold (`/ \ : * ? " < > |`) turned into `-`, runs of `-` made one and none left
/// at either end. Just `<id>.md` when nothing is left, or when the title's start would be read as
/// more of the id (`3D view` after `P5-30`).
pub fn draft_file(id: &str, title: &str) -> String {
    let mut words = String::new();
    for c in title.chars().take(NAME_TITLE) {
        let c = if c.is_whitespace() || c.is_control() || r#"/\:*?"<>|"#.contains(c) {
            '-'
        } else {
            c
        };
        if !(c == '-' && (words.is_empty() || words.ends_with('-'))) {
            words.push(c);
        }
    }
    let words = words.trim_matches(['-', '.']);
    let named = format!("{id}-{words}.md");
    if words.is_empty() || task_id(&named).as_deref() != Some(id) {
        format!("{id}.md")
    } else {
        named
    }
}

/// What the task dialog asks for: the lines paddock writes at the head of a task file, and the
/// body under them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fields {
    pub title: String,
    /// The task this one waits for: its `依赖：` line.
    pub depends: Option<String>,
    /// Its `执行：` line, none when the controller decides.
    pub doer: Doer,
    /// Its `优先：` line, none for medium.
    pub priority: Priority,
    /// From the first section (`## `) to the end of the file.
    pub body: String,
}

/// The body a new task starts with: the sections every task file has.
pub const BODY: &str = "## 用户原话\n\n## 要做的\n\n## 怎么算做完\n";

/// A new task file's head: its title line, the day it was made (`date`, `YYYY-MM-DD`), and the
/// `依赖：`, `执行：` and `优先：` lines when there is something to say.
pub fn new_head(fields: &Fields, date: &str) -> String {
    let mut head = format!(
        "# 任务：{}\n\n{date}，用户在看板上新建。\n",
        one_line(&fields.title)
    );
    if let Some(depends) = &fields.depends {
        head.push_str(&format!("依赖：{depends}\n"));
    }
    if let Some(line) = doer_line(fields.doer) {
        head.push_str(&format!("{line}\n"));
    }
    if let Some(line) = priority_line(fields.priority) {
        head.push_str(&format!("{line}\n"));
    }
    head
}

/// What a new draft holds: its head, a blank line, and the body.
pub fn draft_text(fields: &Fields, date: &str) -> String {
    let head = new_head(fields, date);
    match body_text(&fields.body, "\n") {
        body if body.is_empty() => head,
        body => format!("{head}\n{body}"),
    }
}

/// A body as written into a file whose lines end with `eol`, ending with one unless empty.
fn body_text(body: &str, eol: &str) -> String {
    if body.is_empty() {
        return String::new();
    }
    let mut body = body.replace("\r\n", "\n");
    if !body.ends_with('\n') {
        body.push('\n');
    }
    if eol == "\n" {
        body
    } else {
        body.replace('\n', eol)
    }
}

/// Why a draft was not created.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    BadId,
    NoTitle,
    Taken(String, Place),
    Exists(String),
    /// A file where a folder of `docs/任务` should be, as a path under the repository.
    NotFolder(String),
    NoGit,
    Write(String),
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refused::BadId => write!(f, "Not a task ID: use the form P5-30"),
            Refused::NoTitle => write!(f, "Enter a title"),
            Refused::Taken(id, Place::Branch(branch)) => write!(f, "{id} is already on {branch}"),
            Refused::Taken(id, Place::Worktree) => {
                write!(f, "{id} is already in the main worktree")
            }
            Refused::Exists(file) => write!(f, "{file} already exists"),
            Refused::NotFolder(path) => write!(f, "{path} is a file, not a folder"),
            Refused::NoGit => write!(f, "Git couldn't be read, so nothing was created"),
            Refused::Write(why) => write!(f, "Couldn't write the file: {why}"),
        }
    }
}

/// Writes a new task file for `id` and `fields` in the main worktree `repo`'s `docs/任务/`, as
/// [`draft_text`] has it on `date`: not added to Git, and never over a file that is there. Refused
/// for an id [`task_id`] would not read whole, an empty title, or an id that a task file has on any
/// local branch or in the main worktree. The folders of `docs/任务` that are missing are made
/// first; a file in their place is refused. The new file's path.
pub fn create_draft(
    program: &str,
    repo: &Path,
    id: &str,
    fields: &Fields,
    date: &str,
    cancel: &AtomicBool,
) -> Result<PathBuf, Refused> {
    use std::io::Write;
    let id = id.trim();
    let title = one_line(&fields.title);
    if task_id(id).as_deref() != Some(id) {
        return Err(Refused::BadId);
    }
    if title.is_empty() {
        return Err(Refused::NoTitle);
    }
    let ids = taken(program, repo, cancel).ok_or(Refused::NoGit)?;
    if let Some(place) = ids.get(id) {
        return Err(Refused::Taken(id.to_owned(), place.clone()));
    }
    // Only the missing levels, one at a time, so a file in the way is told by its path.
    let mut dir = repo.to_path_buf();
    for part in TASKS.split('/') {
        dir.push(part);
        match std::fs::metadata(&dir) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => {
                let at = dir.strip_prefix(repo).unwrap_or(&dir);
                return Err(Refused::NotFolder(at.display().to_string()));
            }
            Err(_) => std::fs::create_dir(&dir).map_err(|e| Refused::Write(e.to_string()))?,
        }
    }
    let file = draft_file(id, &title);
    let path = repo.join(TASKS).join(&file);
    let mut out = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::AlreadyExists => Refused::Exists(format!("{TASKS}/{file}")),
            _ => Refused::Write(e.to_string()),
        })?;
    out.write_all(draft_text(fields, date).as_bytes())
        .map_err(|e| Refused::Write(e.to_string()))?;
    Ok(path)
}

/// A title as one line: control characters made spaces, and trimmed.
fn one_line(title: &str) -> String {
    let title: String = title
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    title.trim().to_owned()
}

/// A task file as the task dialog edits it: its title, the `依赖：`, `执行：` and `优先：` lines at its
/// head, and its body from the first section on. `None` when its first line is not `# 任务：<title>`.
pub fn editable(text: &str) -> Option<Fields> {
    let read = read_text(text);
    if read.problems.contains(&Problem::Title) {
        return None;
    }
    Some(Fields {
        title: read.title.unwrap_or_default(),
        depends: head_depends(text),
        doer: read.doer,
        priority: read.priority,
        body: text[head(text).len()..].replace("\r\n", "\n"),
    })
}

/// The task the first `依赖：` line at the head of `text` names.
fn head_depends(text: &str) -> Option<String> {
    head(text)
        .lines()
        .filter_map(|line| depends_value(line.trim_end()))
        .flatten()
        .next()
}

/// `text` with `fields` written in: its title line, the `依赖：`, `执行：` and `优先：` lines at its
/// head, and its body; the rest of the head as it was. The title, `依赖：` and `执行：` lines are
/// written only when they say something else; the `优先：` lines as [`with_priority`] writes them.
/// For a text [`editable`] reads.
pub fn edited(text: &str, fields: &Fields) -> String {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut out = text.to_owned();
    let title = one_line(&fields.title);
    if read_text(text).title.as_deref() != Some(title.as_str()) {
        let end = out.find('\n').map_or(out.len(), |at| at + 1);
        let ending = out[out[..end].trim_end_matches(['\r', '\n']).len()..end].to_owned();
        out = format!("# 任务：{title}{ending}{}", &out[end..]);
    }
    if head_depends(&out) != fields.depends {
        let written = fields.depends.as_ref().map(|id| format!("依赖：{id}"));
        out = with_head_line(&out, |line| depends_value(line).is_some(), written);
    }
    if read_text(&out).doer != fields.doer {
        out = with_head_line(
            &out,
            |line| doer_value(line).is_some(),
            doer_line(fields.doer),
        );
    }
    out = with_priority(&out, fields.priority);
    let body = if Doer::Swarm == fields.doer || Doer::Swarm == read_text(text).doer {
        // Only the plan may have changed (P5-274): the rest stays to the letter.
        kept_lines(&text[head(text).len()..], &fields.body, eol)
    } else {
        body_text(&fields.body, eol)
    };
    let mut head = head(&out).to_owned();
    // No section before: the body goes after a blank line.
    if head.len() == out.len() && !body.is_empty() {
        if !head.ends_with('\n') {
            head.push_str(eol);
        }
        if !head.ends_with(&format!("{eol}{eol}")) {
            head.push_str(eol);
        }
    }
    head + &body
}

/// `body` as [`body_text`] writes it, but for the lines at its start and its end that are those of
/// `was`, which stay as they are there, however they end.
fn kept_lines(was: &str, body: &str, eol: &str) -> String {
    let old: Vec<&str> = was.split_inclusive('\n').collect();
    let new: Vec<&str> = body.split_inclusive('\n').collect();
    let same = |(old, new): &(&&str, &&str)| old.replace("\r\n", "\n") == **new;
    let first = old.iter().zip(&new).take_while(same).count();
    let (rest_old, rest_new) = (&old[first..], &new[first..]);
    let last = (rest_old.iter().rev())
        .zip(rest_new.iter().rev())
        .take_while(same)
        .count();
    let changed = &rest_new[..rest_new.len() - last];
    let kept = &rest_old[rest_old.len() - last..];
    format!(
        "{}{}{}",
        old[..first].concat(),
        body_text(&changed.concat(), eol),
        kept.concat()
    )
}

/// A task file's head: up to its first section.
pub fn head(text: &str) -> &str {
    let mut at = 0;
    for raw in text.split_inclusive('\n') {
        if raw.trim_end().starts_with("## ") {
            break;
        }
        at += raw.len();
    }
    &text[..at]
}

/// Saves the task dialog's `fields` to a committed task: in the main worktree `repo`, on main,
/// writes the task file `file` as [`edited`] makes it and commits that file alone (`<id>：编辑任务
/// 文件`), as [`commit_task_file`] does. Refused when the file is no longer the `opened` text; nothing
/// is committed when nothing changes.
pub fn save_task(
    program: &str,
    repo: &Path,
    file: &str,
    opened: &str,
    fields: &Fields,
    cancel: &AtomicBool,
) -> Result<(), NotChanged> {
    if one_line(&fields.title).is_empty() {
        return Err(NotChanged::NoTitle);
    }
    let path = format!("{TASKS}/{file}");
    commit_task_file(program, repo, file, cancel, |text| {
        if text != opened {
            return Err(NotChanged::Stale(path));
        }
        let after = edited(text, fields);
        let id = task_id(file).unwrap_or_default();
        Ok((after != text).then(|| (after, vec![format!("{id}：编辑任务文件")])))
    })
}

/// Saves the task dialog's `fields` to a draft: writes the main worktree `repo`'s task file `file`
/// as [`edited`] makes it, committing nothing. Refused when the file is no longer the `opened`
/// text.
pub fn save_draft(
    repo: &Path,
    file: &str,
    opened: &str,
    fields: &Fields,
) -> Result<(), NotChanged> {
    if one_line(&fields.title).is_empty() {
        return Err(NotChanged::NoTitle);
    }
    let path = repo.join(TASKS).join(file);
    let text = std::fs::read_to_string(&path).map_err(|e| NotChanged::Write(e.to_string()))?;
    if text != opened {
        return Err(NotChanged::Stale(format!("{TASKS}/{file}")));
    }
    let after = edited(&text, fields);
    if after != text {
        std::fs::write(&path, after).map_err(|e| NotChanged::Write(e.to_string()))?;
    }
    Ok(())
}

/// Where the `待用户：` line at the head of a task file is, as [`parse`] finds it: its bytes with
/// the line's end, and the line as written, without it.
pub fn asks_line(text: &str) -> Option<(std::ops::Range<usize>, &str)> {
    let (mut at, mut titled, mut section) = (0, false, "");
    for raw in text.split_inclusive('\n') {
        let start = at;
        at += raw.len();
        let line = raw.trim_end();
        if !titled && line.starts_with("# ") {
            titled = true;
            continue;
        }
        if let Some(name) = line.strip_prefix("## ") {
            section = name.trim();
            continue;
        }
        if section.is_empty() && (line.starts_with("待用户：") || line.starts_with("待用户:"))
        {
            let written = raw.strip_suffix('\n').unwrap_or(raw);
            return Some((start..at, written.strip_suffix('\r').unwrap_or(written)));
        }
    }
    None
}

/// Why a task file was not changed: its `待用户：` line not cleared, its priority not set, the
/// task dialog's edit not saved, a draft not deleted, or a task not dropped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotChanged {
    NoTitle,
    /// The main worktree has another branch out, or none.
    NotMain(Option<String>),
    /// A merge, rebase, cherry-pick or revert is in progress there.
    Busy(&'static str),
    /// The task file has changes not committed, staged or not.
    Changed(String),
    /// Main's task file no longer has the line.
    Gone(String),
    /// Main has no such task file.
    NotOnMain(String),
    /// The task file changed after the task dialog read it.
    Stale(String),
    /// Main has the task file by now: it is no longer a draft.
    Committed(String),
    NoGit,
    Write(String),
    Commit(String),
    /// The Trash did not take the file, and why.
    Trash(String),
    /// A draft cannot be committed for dropping: its name has no id, or its first line is not
    /// its title.
    Unnamed(String),
    /// A draft being dropped was committed, and the wrap-up commit then failed, and why.
    Half(String),
}

impl std::fmt::Display for NotChanged {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NotChanged::NoTitle => write!(f, "Enter a title"),
            NotChanged::NotMain(Some(branch)) => {
                write!(f, "The main worktree is on {branch}, not {MAIN}")
            }
            NotChanged::NotMain(None) => write!(f, "The main worktree isn't on {MAIN}"),
            NotChanged::Busy(what) => write!(f, "A {what} is in progress in the main worktree"),
            NotChanged::Changed(file) => write!(f, "{file} has uncommitted changes"),
            NotChanged::Gone(file) => write!(f, "{file} on {MAIN} no longer has the line"),
            NotChanged::NotOnMain(file) => write!(f, "{file} isn't on {MAIN}"),
            NotChanged::Stale(file) => write!(f, "{file} changed after it was opened here"),
            NotChanged::Committed(file) => write!(f, "{file} is on {MAIN} now, no longer a draft"),
            NotChanged::NoGit => write!(f, "Git couldn't be read, so nothing was changed"),
            NotChanged::Write(why) => write!(f, "Couldn't write the file: {why}"),
            NotChanged::Commit(why) => write!(f, "Couldn't commit: {why}"),
            NotChanged::Trash(why) => write!(f, "Couldn't move the file to the Trash: {why}"),
            NotChanged::Unnamed(file) => write!(
                f,
                "{file} needs an id in its name and a first line \u{201c}# 任务：<title>\u{201d}"
            ),
            NotChanged::Half(why) => {
                write!(
                    f,
                    "The draft is on {MAIN} now, but it wasn't dropped: {why}"
                )
            }
        }
    }
}

/// Clears what the user was waited on for: in the main worktree `repo`, on main, takes the
/// `待用户：` line saying `asks` out of the task file `file` and commits that file alone (`<id>：用户
/// 已处理 待用户`, the line as the message's body), as [`commit_task_file`] does.
pub fn clear_asks(
    program: &str,
    repo: &Path,
    file: &str,
    asks: &str,
    cancel: &AtomicBool,
) -> Result<(), NotChanged> {
    let path = format!("{TASKS}/{file}");
    commit_task_file(program, repo, file, cancel, |text| {
        let Some((range, line)) = asks_line(text).filter(|(_, line)| {
            let rest = line
                .strip_prefix("待用户：")
                .or_else(|| line.strip_prefix("待用户:"));
            rest.map(str::trim) == Some(asks.trim())
        }) else {
            return Err(NotChanged::Gone(path));
        };
        let after = format!("{}{}", &text[..range.start], &text[range.end..]);
        let id = task_id(file).unwrap_or_default();
        Ok(Some((
            after,
            vec![format!("{id}：用户已处理 待用户"), line.to_owned()],
        )))
    })
}

/// Sets a committed task's priority: in the main worktree `repo`, on main, writes the task file
/// `file`'s `优先：` line as [`with_priority`] does and commits that file alone (`<id>：优先级改为
/// 高`), as [`commit_task_file`] does. Nothing is committed when the file already says so.
pub fn set_priority(
    program: &str,
    repo: &Path,
    file: &str,
    priority: Priority,
    cancel: &AtomicBool,
) -> Result<(), NotChanged> {
    commit_task_file(program, repo, file, cancel, |text| {
        let after = with_priority(text, priority);
        let id = task_id(file).unwrap_or_default();
        Ok((after != text).then(|| (after, vec![format!("{id}：优先级改为{}", priority.word())])))
    })
}

/// Sets a draft's priority: writes the main worktree `repo`'s task file `file` as [`with_priority`]
/// does, committing nothing.
pub fn set_draft_priority(repo: &Path, file: &str, priority: Priority) -> Result<(), NotChanged> {
    let path = repo.join(TASKS).join(file);
    let text = std::fs::read_to_string(&path).map_err(|e| NotChanged::Write(e.to_string()))?;
    let after = with_priority(&text, priority);
    if after != text {
        std::fs::write(&path, after).map_err(|e| NotChanged::Write(e.to_string()))?;
    }
    Ok(())
}

/// Deletes a draft: moves the main worktree `repo`'s task file `file` to the Trash with `trash`,
/// committing nothing and touching nothing else, the index included. A file no longer there is as
/// good as deleted. Refused, with the file left where it is, when main has it by now, when Git
/// cannot say, or when `trash` fails.
pub fn delete_draft(
    program: &str,
    repo: &Path,
    file: &str,
    cancel: &AtomicBool,
    trash: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), NotChanged> {
    let path = format!("{TASKS}/{file}");
    let on_disk = repo.join(&path);
    if matches!(on_disk.symlink_metadata(), Err(e) if e.kind() == std::io::ErrorKind::NotFound) {
        return Ok(());
    }
    // A draft as `read` tells one: main does not have it.
    let main = format!("refs/heads/{MAIN}");
    let tree = git::git(
        program,
        repo,
        &["ls-tree", "-z", "--name-only", &main, "--", &path],
        cancel,
    )
    .filter(|out| out.status.success())
    .ok_or(NotChanged::NoGit)?;
    if !tree.stdout.is_empty() {
        return Err(NotChanged::Committed(path));
    }
    trash(&on_disk).map_err(NotChanged::Trash)
}

/// Drops a queued task: in the main worktree `repo`, on main, adds the empty wrap-up commit
/// `收尾: <id> 不做：<why>` for the task file `file` (`未写原因` when `why` is blank), which puts its
/// card in DONE, dropped. The commit has the tree of the one before it, so whatever is staged stays
/// staged and out of it, and the working tree is not touched. Never pushes. Refused, with nothing
/// changed, off main, while a merge, rebase, cherry-pick or revert is in progress, when main has
/// no such file, or when Git fails.
pub fn drop_task(
    program: &str,
    repo: &Path,
    file: &str,
    why: &str,
    cancel: &AtomicBool,
) -> Result<(), NotChanged> {
    let run = |args: &[&str]| git::git(program, repo, args, cancel).ok_or(NotChanged::NoGit);
    let path = format!("{TASKS}/{file}");
    settled_on_main(program, repo, cancel)?;
    let tree = run(&["ls-tree", "-z", "--name-only", "HEAD", "--", &path])?;
    if !tree.status.success() {
        return Err(NotChanged::NoGit);
    }
    let Some(id) = task_id(file).filter(|_| !tree.stdout.is_empty()) else {
        return Err(NotChanged::NotOnMain(path));
    };
    wrap_up_dropped(program, repo, &id, why, cancel)
}

/// Adds the empty wrap-up commit that drops the task `id` (`收尾: <id> 不做：<why>`, `未写原因`
/// when `why` is blank) to the branch the main worktree `repo` has out.
fn wrap_up_dropped(
    program: &str,
    repo: &Path,
    id: &str,
    why: &str,
    cancel: &AtomicBool,
) -> Result<(), NotChanged> {
    let run = |args: &[&str]| git::git(program, repo, args, cancel).ok_or(NotChanged::NoGit);
    let head = run(&["rev-parse", "--verify", "--quiet", "HEAD^{commit}"])?;
    if !head.status.success() {
        return Err(NotChanged::NoGit);
    }
    let head = String::from_utf8_lossy(&head.stdout).trim_end().to_owned();
    let why = one_line(why);
    let why = if why.is_empty() { "未写原因" } else { &why };
    let subject = format!("收尾: {id} 不做：{why}");
    // Git's own `commit` takes what is staged with it; this commit is made of HEAD's tree, and
    // main moved to it only if it is still where it was.
    let write = |args: &[&str]| match git::git_write(program, repo, args, cancel) {
        Some(out) if out.status.success() => Ok(out),
        failed => Err(NotChanged::Commit(why_failed(failed))),
    };
    let commit = write(&[
        "commit-tree",
        &format!("{head}^{{tree}}"),
        "-p",
        &head,
        "-m",
        &subject,
    ])?;
    let commit = String::from_utf8_lossy(&commit.stdout)
        .trim_end()
        .to_owned();
    let reflog = format!("commit: {subject}");
    write(&["update-ref", "-m", &reflog, "HEAD", &commit, &head])?;
    Ok(())
}

/// The entries to rebuild from the task directory up to the repository root.
fn task_tree_levels<'a>(mut directory: &'a str, mut name: &'a str) -> Vec<(&'a str, &'a str)> {
    let mut levels = vec![(directory, name)];
    while !directory.is_empty() {
        (directory, name) = directory.rsplit_once('/').unwrap_or(("", directory));
        levels.push((directory, name));
    }
    levels
}

/// Untracks one queued task on main, leaving its working copy intact. Never pushes.
pub fn move_to_draft(
    program: &str,
    repo: &Path,
    file: &str,
    cancel: &AtomicBool,
) -> Result<(), NotChanged> {
    settled_on_main(program, repo, cancel)?;
    let path = format!("{TASKS}/{file}");
    let run = |args: &[&str]| git::git(program, repo, args, cancel).ok_or(NotChanged::NoGit);
    let tree = run(&["ls-tree", "-z", "--name-only", "HEAD", "--", &path])?;
    if !tree.status.success() {
        return Err(NotChanged::NoGit);
    }
    let Some(id) = task_id(file).filter(|_| !tree.stdout.is_empty()) else {
        return Err(NotChanged::NotOnMain(path));
    };
    std::fs::metadata(repo.join(&path)).map_err(|_| NotChanged::Gone(path.clone()))?;
    let head = run(&["rev-parse", "--verify", "HEAD"])?;
    if !head.status.success() {
        return Err(NotChanged::NoGit);
    }
    let head = String::from_utf8_lossy(&head.stdout).trim().to_owned();
    let staged = run(&["ls-files", "--stage", "-z", "--", &path])?;
    if !staged.status.success() {
        return Err(NotChanged::NoGit);
    }
    // Build from HEAD, not the index or working copy. commit --only would put the file
    // back in the commit even after untracking it, because it still exists on disk.
    let mut replacement = None;
    for (directory, name) in task_tree_levels(TASKS, file) {
        let spec = if directory.is_empty() {
            head.clone()
        } else {
            format!("{head}:{directory}")
        };
        let entries = run(&["ls-tree", "-z", &spec])?;
        if !entries.status.success() {
            return Err(NotChanged::NoGit);
        }
        let mut entries: Vec<u8> = entries
            .stdout
            .split(|b| *b == 0)
            .filter(|entry| !entry.is_empty())
            .filter(|entry| entry.splitn(2, |b| *b == b'\t').nth(1) != Some(name.as_bytes()))
            .flat_map(|entry| entry.iter().copied().chain(std::iter::once(0)))
            .collect();
        if let Some(tree) = replacement {
            entries.extend_from_slice(format!("040000 tree {tree}\t{name}\0").as_bytes());
        }
        let tree = match git::git_input(program, repo, &["mktree", "-z"], entries, cancel) {
            Some(out) if out.status.success() => out,
            failed => return Err(NotChanged::Commit(why_failed(failed))),
        };
        replacement = Some(String::from_utf8_lossy(&tree.stdout).trim().to_owned());
    }
    let write = |args: &[&str]| match git::git_write(program, repo, args, cancel) {
        Some(out) if out.status.success() => Ok(out),
        failed => Err(NotChanged::Commit(why_failed(failed))),
    };
    let subject = format!("{id}：退回草稿");
    let commit = write(&[
        "commit-tree",
        &replacement.unwrap(),
        "-p",
        &head,
        "-m",
        &subject,
    ])?;
    let commit = String::from_utf8_lossy(&commit.stdout).trim().to_owned();
    write(&["update-index", "--force-remove", "--", &path])?;
    if let Err(why) = write(&[
        "update-ref",
        "-m",
        &format!("commit: {subject}"),
        "HEAD",
        &commit,
        &head,
    ]) {
        // Restore this path's original staged entry, including staged edits; never stage
        // its working copy or disturb any other path.
        let _ = git::git_input(
            program,
            repo,
            &["update-index", "-z", "--index-info"],
            staged.stdout,
            &AtomicBool::new(false),
        );
        return Err(why);
    }
    Ok(())
}

/// Queues a draft by committing its task file alone on main. Never pushes.
pub fn queue_draft(
    program: &str,
    repo: &Path,
    file: &str,
    cancel: &AtomicBool,
) -> Result<(), NotChanged> {
    commit_draft(program, repo, file, cancel).map(|_| ())
}

/// Drops a draft, so that it leaves a record: in the main worktree `repo`, on main, commits the
/// task file `file` alone (`任务: <id> <title>`), leaving whatever else is staged staged, then
/// adds the wrap-up commit [`drop_task`] does. Never pushes. Refused, with nothing committed, off
/// main, while a merge, rebase, cherry-pick or revert is in progress, when main has the file by
/// now, when its name has no id or its first line is not its title, or when Git fails. When only
/// the wrap-up fails the file stays on main, a queued task that can be dropped again.
pub fn drop_draft(
    program: &str,
    repo: &Path,
    file: &str,
    why: &str,
    cancel: &AtomicBool,
) -> Result<(), NotChanged> {
    let id = commit_draft(program, repo, file, cancel)?;
    wrap_up_dropped(program, repo, &id, why, cancel).map_err(|why| {
        NotChanged::Half(match why {
            NotChanged::Commit(why) => why,
            other => other.to_string(),
        })
    })
}

/// Commits one draft, preserving other staged paths, and returns its task id.
fn commit_draft(
    program: &str,
    repo: &Path,
    file: &str,
    cancel: &AtomicBool,
) -> Result<String, NotChanged> {
    let run = |args: &[&str]| git::git(program, repo, args, cancel).ok_or(NotChanged::NoGit);
    let path = format!("{TASKS}/{file}");
    settled_on_main(program, repo, cancel)?;
    let tree = run(&["ls-tree", "-z", "--name-only", "HEAD", "--", &path])?;
    if !tree.status.success() {
        return Err(NotChanged::NoGit);
    }
    if !tree.stdout.is_empty() {
        return Err(NotChanged::Committed(path));
    }
    let text =
        std::fs::read_to_string(repo.join(&path)).map_err(|e| NotChanged::Write(e.to_string()))?;
    let (Some(id), Some(fields)) = (task_id(file), editable(&text)) else {
        return Err(NotChanged::Unnamed(path));
    };
    // Git commits a path only once it knows it: a draft not staged is, and is taken back out of
    // the index when the commit fails.
    let staged = run(&["ls-files", "-z", "--cached", "--", &path])?;
    if !staged.status.success() {
        return Err(NotChanged::NoGit);
    }
    let write = |args: &[&str]| match git::git_write(program, repo, args, cancel) {
        Some(out) if out.status.success() => Ok(()),
        failed => Err(NotChanged::Commit(why_failed(failed))),
    };
    let added = staged.stdout.is_empty();
    if added {
        write(&["add", "--", &path])?;
    }
    let subject = format!("任务: {id} {}", one_line(&fields.title));
    let commit = [
        "commit",
        "--quiet",
        "--only",
        "--cleanup=verbatim",
        "-m",
        &subject,
        "--",
        &path,
    ];
    if let Err(why) = write(&commit) {
        if added {
            let _ = write(&["reset", "--quiet", "--", &path]);
        }
        return Err(why);
    }
    Ok(id)
}

/// Whether the main worktree `repo` can take a commit from the board: it has main out, and no
/// merge, rebase, cherry-pick or revert is in progress there.
fn settled_on_main(program: &str, repo: &Path, cancel: &AtomicBool) -> Result<(), NotChanged> {
    let run = |args: &[&str]| git::git(program, repo, args, cancel).ok_or(NotChanged::NoGit);
    let head = run(&["symbolic-ref", "--quiet", "--short", "HEAD"])?;
    let branch = String::from_utf8_lossy(&head.stdout).trim_end().to_owned();
    if !head.status.success() {
        return Err(match head.status.code() {
            Some(1) => NotChanged::NotMain(None),
            _ => NotChanged::NoGit,
        });
    }
    if branch != MAIN {
        return Err(NotChanged::NotMain(Some(branch)));
    }
    let busy = [
        ("MERGE_HEAD", "merge"),
        ("rebase-merge", "rebase"),
        ("rebase-apply", "rebase"),
        ("CHERRY_PICK_HEAD", "cherry-pick"),
        ("REVERT_HEAD", "revert"),
    ];
    let mut args = vec!["rev-parse", "--path-format=absolute"];
    for (name, _) in busy {
        args.extend(["--git-path", name]);
    }
    let paths = run(&args)?;
    if !paths.status.success() {
        return Err(NotChanged::NoGit);
    }
    let paths = String::from_utf8_lossy(&paths.stdout).into_owned();
    if let Some((_, what)) = paths
        .lines()
        .zip(busy)
        .map(|(at, (_, what))| (at, what))
        .find(|(at, _)| Path::new(at).exists())
    {
        return Err(NotChanged::Busy(what));
    }
    Ok(())
}

/// Why a Git command that writes did not: the first line it said, or that it could not be run.
fn why_failed(failed: Option<crate::command::Output>) -> String {
    failed.map_or_else(
        || "Git couldn't be run".to_owned(),
        |out| {
            let err = String::from_utf8_lossy(&out.stderr);
            err.lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .unwrap_or("Git failed")
                .to_owned()
        },
    )
}

/// `text` with its priority line saying `priority`: the first `优先：` line at the head written
/// over where it is and any others taken out; a new one put at the end of the head, before the
/// blank lines above the first section; none for medium.
pub fn with_priority(text: &str, priority: Priority) -> String {
    with_head_line(
        text,
        |line| priority_value(line).is_some(),
        priority_line(priority),
    )
}

/// The `优先：` line for `priority`: none for medium.
fn priority_line(priority: Priority) -> Option<String> {
    (priority != Priority::Medium).then(|| format!("优先：{}", priority.word()))
}

/// The `执行：` line for `doer`: none when the controller decides.
fn doer_line(doer: Doer) -> Option<String> {
    doer.word().map(|word| format!("执行：{word}"))
}

/// `text` with the lines at its head that `is` picks made `written`: the first written over where
/// it is and any others taken out; a new one put at the end of the head, before the blank lines
/// above the first section; with `written` `None`, all of them taken out.
fn with_head_line(text: &str, is: impl Fn(&str) -> bool, written: Option<String>) -> String {
    let mut lines: Vec<String> = text.split_inclusive('\n').map(str::to_owned).collect();
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    // The head: up to the first section, as `read_text` reads it.
    let mut titled = false;
    let mut head = lines.len();
    let mut found = Vec::new();
    for (at, raw) in lines.iter().enumerate() {
        let line = raw.trim_end();
        if !titled && line.starts_with("# ") {
            titled = true;
            continue;
        }
        if line.starts_with("## ") {
            head = at;
            break;
        }
        if is(line) {
            found.push(at);
        }
    }
    let keep = found.first().copied().filter(|_| written.is_some());
    for at in found.iter().rev() {
        if Some(*at) == keep {
            let raw = &lines[*at];
            let ending = &raw[raw.trim_end_matches(['\r', '\n']).len()..];
            lines[*at] = format!("{}{ending}", written.as_deref().unwrap_or_default());
        } else {
            lines.remove(*at);
            head -= 1;
        }
    }
    if let Some(written) = written.filter(|_| keep.is_none()) {
        let mut at = head;
        while at > 0 && lines[at - 1].trim().is_empty() {
            at -= 1;
        }
        if let Some(before) = at.checked_sub(1).map(|b| &mut lines[b])
            && !before.ends_with('\n')
        {
            before.push_str(eol);
        }
        lines.insert(at, format!("{written}{eol}"));
    }
    lines.concat()
}

/// In the main worktree `repo`, on main, writes the task file `file` as `edit` makes it from its
/// text, and commits that file alone with `edit`'s message, one paragraph each, leaving whatever
/// else is staged staged. `edit` may refuse, or say there is nothing to change. Never pushes.
/// Refused, with nothing changed, off main, while a merge, rebase, cherry-pick or revert is in
/// progress, when main has no such file, when the file has changes of its own, or when Git fails;
/// the file is put back as it was when the commit fails.
fn commit_task_file(
    program: &str,
    repo: &Path,
    file: &str,
    cancel: &AtomicBool,
    edit: impl FnOnce(&str) -> Result<Option<(String, Vec<String>)>, NotChanged>,
) -> Result<(), NotChanged> {
    let run = |args: &[&str]| git::git(program, repo, args, cancel).ok_or(NotChanged::NoGit);
    let path = format!("{TASKS}/{file}");
    settled_on_main(program, repo, cancel)?;
    let tree = run(&["ls-tree", "-z", "--name-only", "HEAD", "--", &path])?;
    if !tree.status.success() {
        return Err(NotChanged::NoGit);
    }
    if tree.stdout.is_empty() {
        return Err(NotChanged::NotOnMain(path));
    }
    let status = run(&[
        "status",
        "--porcelain=v1",
        "-z",
        "--untracked-files=no",
        "--",
        &path,
    ])?;
    if !status.status.success() {
        return Err(NotChanged::NoGit);
    }
    if !status.stdout.is_empty() {
        return Err(NotChanged::Changed(path));
    }
    let on_disk = repo.join(&path);
    let before = std::fs::read(&on_disk).map_err(|e| NotChanged::Write(e.to_string()))?;
    let text = std::str::from_utf8(&before).map_err(|_| NotChanged::Gone(path.clone()))?;
    let Some((after, message)) = edit(text)? else {
        return Ok(());
    };
    std::fs::write(&on_disk, &after).map_err(|e| NotChanged::Write(e.to_string()))?;
    let mut args = vec!["commit", "--quiet", "--only", "--cleanup=verbatim"];
    for paragraph in &message {
        args.extend(["-m", paragraph]);
    }
    args.extend(["--", &path]);
    match git::git_write(program, repo, &args, cancel) {
        Some(out) if out.status.success() => Ok(()),
        failed => {
            // Put back what was there; the commit did not happen.
            let _ = std::fs::write(&on_disk, &before);
            Err(NotChanged::Commit(why_failed(failed)))
        }
    }
}

/// An agent as the left sidebar lists it, as far as the board needs.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub name: String,
    pub kind: Option<String>,
    pub cwd: Option<String>,
    /// Its `task` label.
    pub task: Option<String>,
    pub status: Status,
    /// Idle, its last reply ending in DONE.
    pub said_done: bool,
    /// When its state began, in seconds since the epoch.
    pub since: Option<f64>,
    /// Labelled `role=controller`.
    pub controller: bool,
}

impl Seen {
    /// From the sidebar's agent, its status and, while idle, its last reply.
    pub fn of(agent: &crate::corral::Agent, status: Status, reply: Option<&str>) -> Self {
        Seen {
            name: agent.name.clone(),
            kind: agent.kind.clone(),
            cwd: agent.cwd.clone(),
            task: agent
                .labels
                .get("task")
                .and_then(|v| v.as_str())
                .map(str::to_owned),
            status: if status == Status::Failed && agent.paused {
                Status::Paused
            } else {
                status
            },
            said_done: status == Status::Idle
                && reply.is_some_and(|reply| reply.trim_end().ends_with("DONE")),
            since: agent.state_started,
            controller: agent.role() == Some(crate::corral::Role::Controller),
        }
    }
}

/// The task's agent: the one labelled `task=<id>`, else the one working in its worktree; none
/// when neither is there. Names are never guessed (corral adds `-1` and the like to them).
pub fn agent_for<'a>(task: &Task, agents: &'a [Seen]) -> Option<&'a Seen> {
    // Of several, one still running before one that has exited.
    let best = |found: Vec<&'a Seen>| {
        found
            .iter()
            .find(|a| a.status != Status::Exited)
            .or(found.first())
            .copied()
    };
    let labelled: Vec<&Seen> = agents
        .iter()
        .filter(|a| a.task.as_deref() == Some(task.id.as_str()))
        .collect();
    if !labelled.is_empty() {
        return best(labelled);
    }
    // By directory, only among agents not labelled for another task.
    let worktree = task.worktree.as_deref()?;
    best(
        agents
            .iter()
            .filter(|a| {
                a.task.is_none()
                    && a.cwd.as_deref().map(|c| c.trim_end_matches('/')) == Some(worktree)
            })
            .collect(),
    )
}

/// The repository's controller: an agent labelled `role=controller` working in the main worktree
/// `repo` or a directory under it, the first of them not exited; none without one.
pub fn controller_for<'a>(repo: &Path, agents: &'a [Seen]) -> Option<&'a Seen> {
    controllers_for(repo, agents).into_iter().next()
}

/// Every controller of the repository whose main worktree is `repo`, as [`controller_for`] tells
/// one, in the agents' order.
pub fn controllers_for<'a>(repo: &Path, agents: &'a [Seen]) -> Vec<&'a Seen> {
    agents
        .iter()
        .filter(|a| {
            a.controller
                && a.status != Status::Exited
                && a.cwd
                    .as_deref()
                    .is_some_and(|cwd| Path::new(cwd).starts_with(repo))
        })
        .collect()
}

/// Where the task stands, judged from the last column back, the first that holds. When it cannot
/// be told, it stays in the earlier column.
pub fn column(task: &Task, facts: &Facts, agent: Option<&Seen>) -> Column {
    if facts.wrapped.contains_key(&task.id) {
        Column::Done
    } else if facts.merges.contains_key(&task.id) || facts.branch(task).is_some_and(|b| b.merged) {
        Column::Merged
    } else if facts.records.contains(&task.id) || agent.is_some_and(|a| a.said_done) {
        Column::ToReview
    } else if facts.worktree(task).is_some() || agent.is_some() {
        Column::InProgress
    } else {
        Column::Queued
    }
}

/// How a card's state words are coloured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Dim,
    /// The agent's status colour.
    Agent,
    Review,
    Merged,
}

/// One card, ready to draw.
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub id: String,
    pub title: String,
    pub file: String,
    pub column: Column,
    /// How long ago it last moved, as the sidebar writes ages; empty when unknown.
    pub age: String,
    pub agent: Option<Seen>,
    /// The repository's controller, on a card to review.
    pub controller: Option<Seen>,
    pub state: Option<(String, Tone)>,
    pub branch: Option<String>,
    pub lines: Option<(u64, u64)>,
    /// A task file not yet on main.
    pub draft: bool,
    /// Its agent is waiting on the user, or its task file says what the user is waited on for.
    pub needs_you: bool,
    /// What its task file's `待用户：` line says the user is waited on for.
    pub asks: Option<String>,
    /// On a queued card, a draft's too: the task its `依赖：` line names, until that is wrapped up.
    pub waits: Option<String>,
    /// Wrapped up without being done, and why.
    pub dropped: Option<String>,
    /// Its priority, on a queued card (a draft's too); `None` in the other columns.
    pub priority: Option<Priority>,
    /// What in its task file could be read wrong, on a card not yet merged.
    pub problems: Vec<Problem>,
    /// How many agents write it together, as its task file splits it, on a card not yet merged.
    pub parts: Option<usize>,
    /// When it last moved, for ordering.
    pub(crate) time: i64,
}

/// Where a card's task file is edited.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Editing {
    /// In the task dialog.
    Dialog,
    /// In the user's own editor: its head cannot be read for the dialog.
    Editor,
}

impl Card {
    /// The user can clear it: it needs them because its task file on main says so, not only
    /// because its agent is waiting.
    pub fn clearable(&self) -> bool {
        self.asks.is_some() && !self.draft
    }

    /// The user can delete it: a draft, its task file not on main.
    pub fn deletable(&self) -> bool {
        self.draft
    }

    /// The priority its left edge is striped for: high or low, on a queued card (a draft's too).
    pub fn stripe(&self) -> Option<Priority> {
        self.priority.filter(|p| *p != Priority::Medium)
    }

    /// Where its task file is edited: a queued card's, a draft's too, in the task dialog, unless
    /// its first line is not the title; `None` for a card under way or done.
    pub fn editing(&self) -> Option<Editing> {
        (self.column == Column::Queued).then(|| {
            if self.problems.contains(&Problem::Title) {
                Editing::Editor
            } else {
                Editing::Dialog
            }
        })
    }
}

/// The words for lines added and deleted: a side with none is left out, never `+0` or `−0`.
pub fn line_words((added, deleted): (u64, u64)) -> (Option<String>, Option<String>) {
    (
        (added > 0).then(|| format!("+{added}")),
        (deleted > 0).then(|| format!("−{deleted}")),
    )
}

/// The board: the repository, and the cards in each column.
#[derive(Clone, Debug, PartialEq)]
pub struct Board {
    pub name: String,
    pub repo: PathBuf,
    pub columns: [Vec<Card>; 5],
}

impl Board {
    pub fn cards(&self, column: Column) -> &[Card] {
        &self.columns[column as usize]
    }

    /// The cards a group lists: all of them, but DONE only its last few and any that need the
    /// user, unless `all` asks for every one.
    pub fn listed(&self, column: Column, all: bool) -> Vec<&Card> {
        let cards = self.cards(column).iter();
        if column != Column::Done || all {
            return cards.collect();
        }
        cards
            .enumerate()
            .filter(|(at, card)| *at < DONE_KEPT || card.needs_you)
            .map(|(_, card)| card)
            .collect()
    }

    /// The count a group's header shows: how many it lists, and of how many when that is not
    /// all of them (`5 of 73`).
    pub fn count(&self, column: Column, all: bool) -> String {
        let (listed, total) = (self.listed(column, all).len(), self.cards(column).len());
        if listed == total {
            total.to_string()
        } else {
            format!("{listed} of {total}")
        }
    }

    /// The user can drop `card`: it is still queued, with no worktree and no agent, and no other
    /// task file, a draft's either, has its id: the wrap-up commit names the id alone, and would
    /// take them all. A draft is committed first, so its first line must be its title too.
    pub fn droppable(&self, card: &Card) -> bool {
        let same = |other: &&Card| other.id == card.id;
        card.column == Column::Queued
            && !card.id.is_empty()
            && !(card.draft && card.problems.contains(&Problem::Title))
            && self.columns.iter().flatten().filter(same).count() == 1
    }

    /// How many cards need the user.
    pub fn need_you(&self) -> usize {
        self.columns
            .iter()
            .flatten()
            .filter(|c| c.needs_you)
            .count()
    }
}

/// The board for `facts` and the agents now listed, at `now` (seconds since the epoch).
pub fn board(facts: &Facts, agents: &[Seen], now: f64) -> Board {
    let mut columns: [Vec<Card>; 5] = Default::default();
    let controller = controller_for(&facts.repo, agents);
    // The ids with a task file in `docs/任务/`, on main or a draft, for what `依赖：` names.
    let ids: HashSet<&str> = facts
        .tasks
        .iter()
        .chain(&facts.drafts)
        .map(|task| task.id.as_str())
        .filter(|id| !id.is_empty())
        .collect();
    // What could be read wrong, on a card not yet merged.
    let problems = |task: &Task, column: Column| -> Vec<Problem> {
        if !matches!(
            column,
            Column::Queued | Column::InProgress | Column::ToReview
        ) {
            return Vec::new();
        }
        let mut problems = task.problems.clone();
        problems.extend(
            task.depends
                .as_ref()
                .filter(|dep| !ids.contains(dep.as_str()))
                .map(|dep| Problem::Depends(dep.clone())),
        );
        problems
    };
    // What a queued card, a draft's too, waits for, until that is wrapped up.
    let waiting = |task: &Task| {
        task.depends
            .clone()
            .filter(|dep| !facts.wrapped.contains_key(dep))
    };
    let waits = |task: &Task| waiting(task).map(|dep| (format!("Waits for {dep}"), Tone::Dim));
    for task in &facts.tasks {
        let agent = agent_for(task, agents);
        let column = column(task, facts, agent);
        // A task the controller does itself shows it while under way, as its agent would show;
        // only the task's own agent moves the card on.
        let doer = agent
            .or(controller
                .filter(|_| task.doer == Doer::Controller && column == Column::InProgress));
        let branch_time = facts.branch(task).map(|b| b.time);
        let since = agent.and_then(|a| a.since).map(|s| s as i64);
        let time = match column {
            Column::Done => facts.wrapped.get(&task.id).copied(),
            Column::Merged => facts.merges.get(&task.id).copied().or(branch_time),
            Column::ToReview | Column::InProgress => branch_time.max(since),
            Column::Queued => None,
        };
        let worktree = facts.worktree(task).is_some();
        let state = match column {
            Column::Queued => waits(task),
            Column::InProgress => Some(match doer {
                Some(a) => (card::look(a.status).label.to_owned(), Tone::Agent),
                None => ("No agent".to_owned(), Tone::Dim),
            }),
            Column::ToReview => Some(if agent.is_some_and(|a| a.said_done) {
                ("Done".to_owned(), Tone::Review)
            } else {
                ("Completion record".to_owned(), Tone::Review)
            }),
            Column::Merged => Some((
                if worktree {
                    "Merged · worktree still there".to_owned()
                } else {
                    "Merged".to_owned()
                },
                Tone::Merged,
            )),
            Column::Done => None,
        };
        let shows_branch = matches!(
            column,
            Column::InProgress | Column::ToReview | Column::Merged
        );
        columns[column as usize].push(Card {
            id: task.id.clone(),
            title: task.title.clone(),
            file: task.file.clone(),
            column,
            age: time.map_or_else(String::new, |t| card::short_time(Some(now - t as f64))),
            agent: doer.filter(|_| column != Column::Done).cloned(),
            controller: controller.filter(|_| column == Column::ToReview).cloned(),
            state,
            branch: task.branch.clone().filter(|_| shows_branch),
            lines: matches!(column, Column::InProgress | Column::ToReview)
                .then(|| facts.lines.get(&task.id).copied())
                .flatten(),
            draft: false,
            needs_you: task.asks.is_some()
                || doer.is_some_and(|a| matches!(a.status, Status::Waiting | Status::Failed)),
            asks: task.asks.clone(),
            waits: waiting(task).filter(|_| column == Column::Queued),
            dropped: facts
                .dropped
                .get(&task.id)
                .filter(|_| column == Column::Done)
                .cloned(),
            priority: (column == Column::Queued).then_some(task.priority),
            problems: problems(task, column),
            parts: (facts.parts.get(&task.file).copied())
                .filter(|_| !matches!(column, Column::Merged | Column::Done)),
            time: time.unwrap_or(0),
        });
    }
    // Drafts are not dispatched and do not count as needing the user; their reason is still read
    // so Queued can group drafts that say what they wait for (P5-191).
    for task in &facts.drafts {
        columns[Column::Queued as usize].push(Card {
            id: task.id.clone(),
            title: task.title.clone(),
            file: task.file.clone(),
            column: Column::Queued,
            age: String::new(),
            agent: None,
            controller: None,
            state: waits(task),
            branch: None,
            lines: None,
            draft: true,
            needs_you: false,
            asks: task.asks.clone(),
            waits: waiting(task),
            dropped: None,
            priority: Some(task.priority),
            problems: problems(task, Column::Queued),
            parts: facts.parts.get(&task.file).copied(),
            time: 0,
        });
    }
    for (column, cards) in Column::ALL.iter().zip(columns.iter_mut()) {
        // Queued by priority, then drafts first, then in the order of their ids (as read); the
        // rest most recent first.
        if *column == Column::Queued {
            cards.sort_by_key(|c| (c.priority, !c.draft));
        } else {
            cards.sort_by(|a, b| b.time.cmp(&a.time).then_with(|| natural(&a.id, &b.id)));
        }
    }
    Board {
        name: facts.name.clone(),
        repo: facts.repo.clone(),
        columns,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_tree_levels_follow_directory_depth() {
        let file = "P5-155-任务.md";
        assert_eq!(
            task_tree_levels(TASKS, file),
            vec![("docs/任务", file), ("docs", "任务"), ("", "docs")]
        );
        assert_eq!(
            task_tree_levels("tasks", file),
            vec![("tasks", file), ("", "tasks")]
        );
        assert_eq!(
            task_tree_levels("project/docs/任务", file),
            vec![
                ("project/docs/任务", file),
                ("project/docs", "任务"),
                ("project", "docs"),
                ("", "project")
            ]
        );
    }

    #[test]
    fn a_batch_of_blobs_is_cut_by_its_heads() {
        let out =
            b"aaa blob 5\nhello\nbbb missing\nccc blob 0\n\nddd tree 3\nxyz\neee blob 2\nhi\n";
        let blobs = batch(out);
        assert_eq!(
            blobs,
            [
                ("aaa".to_owned(), &b"hello"[..]),
                ("ccc".to_owned(), &b""[..]),
                ("eee".to_owned(), &b"hi"[..]),
            ]
        );
        // Cut short: what came whole is kept.
        assert_eq!(batch(b"aaa blob 5\nhello\nbbb blob 9\nshort\n").len(), 1);
        assert!(batch(b"").is_empty());
    }

    #[test]
    fn ids_come_from_the_start_of_the_name() {
        assert_eq!(
            task_id("P5-29a-Kanban只读流水线看板.md").as_deref(),
            Some("P5-29a")
        );
        assert_eq!(
            task_id("P5-21-New-Agent记下模型和强度.md").as_deref(),
            Some("P5-21")
        );
        assert_eq!(task_id("P1-T2-主题系统.md").as_deref(), Some("P1-T2"));
        assert_eq!(
            task_id("P5-10-11-侧栏底部按钮与收起.md").as_deref(),
            Some("P5-10-11")
        );
        assert_eq!(task_id("M0-迁移Saddle代码.md").as_deref(), Some("M0"));
        assert_eq!(task_id("T76-GPUI终端原型.md").as_deref(), Some("T76"));
        assert_eq!(task_id("P5-3-Command-palette.md").as_deref(), Some("P5-3"));
        assert_eq!(task_id("README.md"), None);
        assert_eq!(task_id("说明.md"), None);
    }

    #[test]
    fn a_task_file_gives_its_title_place_and_dependency() {
        let text = "# 任务：右侧栏 Kanban 标签\n\n2026-10-07，paddock/main 交给 paddock/dev-kanban。\n\
            依据：本轮做只读看板。\n依赖：P5-28a\n\n## 背景\n原型分支 `p5-13r-browser`。\n\
            - worktree：`/old/place`，分支 `old`\n\n## 在哪里干活\n\
            - worktree：`/w/p5-29a-kanban/`，分支 `p5-29a-kanban`（已从 main 建好）。\n\
            - worktree：`/w/other`，分支 `other`\n";
        let task = parse("P5-29a-Kanban只读流水线看板.md", text).unwrap();
        assert_eq!(
            task,
            Task {
                id: "P5-29a".into(),
                title: "右侧栏 Kanban 标签".into(),
                file: "P5-29a-Kanban只读流水线看板.md".into(),
                worktree: Some("/w/p5-29a-kanban".into()),
                branch: Some("p5-29a-kanban".into()),
                depends: Some("P5-28a".into()),
                asks: None,
                doer: Doer::Decides,
                priority: Priority::Medium,
                problems: Vec::new(),
            }
        );
        assert!(!has_record(text));
        assert!(has_record(&format!("{text}\n## 完成记录\n做了。\n")));
        // A title with the id before the colon, as the early files have.
        let early = parse("P3-1-Settings.md", "# 任务 P3-1：Settings 设置页\n").unwrap();
        assert_eq!(early.title, "Settings 设置页");
        // Lines missing: the title from the name, no place, no dependency.
        let bare = parse("P9-1-Something-new.md", "Some notes.\n").unwrap();
        assert_eq!(bare.title, "Something-new");
        assert_eq!(
            (bare.worktree, bare.branch, bare.depends),
            (None, None, None)
        );
        let only_id = parse("P9-2.md", "").unwrap();
        assert_eq!(only_id.title, "P9-2");
        // A worktree line without a branch keeps the path.
        let path_only = parse(
            "P9-3-x.md",
            "# 任务：x\n## 在哪里干活\n- worktree：`/w/x`。\n",
        )
        .unwrap();
        assert_eq!(path_only.worktree.as_deref(), Some("/w/x"));
        assert_eq!(path_only.branch, None);
        assert_eq!(parse("notes.md", "# 任务：x\n"), None);
    }

    #[test]
    fn commit_subjects_name_whole_ids() {
        assert_eq!(wrapped_id("收尾: P5-24a 窄条换种类 logo"), Some("P5-24a"));
        assert_eq!(wrapped_id("收尾：P5-24、P5-25 一起"), Some("P5-24"));
        assert_eq!(wrapped_id("收尾: P5-10-11-侧栏"), Some("P5-10-11"));
        assert_eq!(wrapped_id("合并 P5-24：x"), None);
        assert_eq!(merged_id("合并 P5-28a：右侧栏 Browser"), Some("P5-28a"));
        assert_eq!(merged_id("合并P5-28a：x"), Some("P5-28a"));
        assert_eq!(merged_id("收尾: P5-28a"), None);
        assert_ne!(wrapped_id("收尾: P5-24a 窄条"), Some("P5-24"));
    }

    #[test]
    fn a_line_at_the_head_says_what_the_user_is_waited_on_for() {
        let head = "# 任务：x\n\n依据：y\n依赖：P5-1\n待用户：实测 hover 的样子\n\n## 要做的\n";
        let task = parse("P5-2-x.md", head).unwrap();
        assert_eq!(task.asks.as_deref(), Some("实测 hover 的样子"));
        assert_eq!(
            parse("P5-2-x.md", "# 任务：x\n待用户: 回答 Q1\n")
                .unwrap()
                .asks
                .as_deref(),
            Some("回答 Q1")
        );
        // None at the head, though a section quotes it at a line's start.
        let quoted = "# 任务：x\n依据：y\n\n## 完成记录\n待用户：只是举例\n";
        assert_eq!(parse("P5-2-x.md", quoted).unwrap().asks, None);
        assert_eq!(parse("P5-2-x.md", "# 任务：x\n").unwrap().asks, None);
    }

    #[test]
    fn the_line_to_clear_is_the_one_parse_reads() {
        let head = "# 任务：x\n\n依据：y\n待用户：实测\n待用户：第二行\n\n## 要做的\n";
        let (range, line) = asks_line(head).unwrap();
        assert_eq!(&head[range], "待用户：实测\n");
        assert_eq!(line, "待用户：实测");
        // Its end goes with it, whichever it is; the last line may have none.
        let crlf = "# 任务：x\r\n待用户: 回答 Q1  \r\n依据：y\r\n";
        let (range, line) = asks_line(crlf).unwrap();
        assert_eq!(&crlf[range], "待用户: 回答 Q1  \r\n");
        assert_eq!(line, "待用户: 回答 Q1  ");
        let last = "# 任务：x\n待用户：最后";
        assert_eq!(
            asks_line(last),
            Some((last.find('待').unwrap()..last.len(), "待用户：最后"))
        );
        // None where parse finds none: in a section, or not at a line's start.
        for text in [
            "# 任务：x\n## 完成记录\n待用户：只是举例\n",
            "# 任务：x\n 待用户：缩进\n",
            "# 任务：x\n",
        ] {
            assert_eq!(asks_line(text), None, "{text}");
            assert_eq!(parse("P5-2-x.md", text).unwrap().asks, None, "{text}");
        }
    }

    #[test]
    fn a_wrap_up_can_drop_its_task() {
        assert_eq!(
            dropped("收尾: P5-7 不做：已被 P5-9 取代"),
            Some("已被 P5-9 取代")
        );
        assert_eq!(dropped("收尾：P5-7 不做: 重复"), Some("重复"));
        assert_eq!(dropped("收尾: P5-7 做完了"), None);
        assert_eq!(dropped("合并 P5-7：不做：x"), None);
        assert_eq!(wrapped_id("收尾: P5-7 不做：x"), Some("P5-7"));
    }

    #[test]
    fn a_side_with_no_lines_is_left_out() {
        assert_eq!(line_words((3, 0)), (Some("+3".into()), None));
        assert_eq!(line_words((0, 2)), (None, Some("−2".into())));
        assert_eq!(line_words((4, 1)), (Some("+4".into()), Some("−1".into())));
    }

    fn bare(id: &str, asks: Option<&str>) -> Task {
        Task {
            id: id.into(),
            title: id.into(),
            file: format!("{id}-x.md"),
            worktree: None,
            branch: None,
            depends: None,
            asks: asks.map(str::to_owned),
            doer: Doer::Decides,
            priority: Priority::Medium,
            problems: Vec::new(),
        }
    }

    #[test]
    fn a_failed_agent_needs_the_user_even_if_its_last_reply_ended_in_done() {
        let facts = Facts {
            tasks: vec![bare("P1-1", None)],
            ..Default::default()
        };
        let mut agent = crate::corral::Agent::default();
        agent.labels.insert("task".into(), "P1-1".into());
        let failed = Seen::of(&agent, Status::Failed, Some("Earlier reply. DONE"));
        let board = board(&facts, &[failed], 1_000.0);
        assert!(board.cards(Column::InProgress)[0].needs_you);
    }

    #[test]
    fn cards_that_need_the_user_say_so_and_stay_in_sight() {
        // Seven done, the oldest waiting on the user; one queued whose agent is waiting; a draft.
        let mut facts = Facts {
            tasks: (1..=7)
                .map(|n| bare(&format!("P1-{n}"), (n == 1).then_some("看一眼")))
                .chain([bare("P2-1", None), bare("P2-2", None)])
                .collect(),
            drafts: vec![draft("P3-1-新的.md", "# 任务：新的活\n")],
            ..Default::default()
        };
        for n in 1..=7 {
            facts.wrapped.insert(format!("P1-{n}"), 100 + n);
        }
        facts.dropped.insert("P1-7".into(), "重复了".into());
        let agents = [seen("p/dev", None, Some("P2-2"), Status::Waiting)];
        let board = board(&facts, &agents, 1_000.0);
        let done: Vec<&str> = board
            .listed(Column::Done, false)
            .iter()
            .map(|c| c.id.as_str())
            .collect();
        assert_eq!(done, ["P1-7", "P1-6", "P1-5", "P1-4", "P1-3", "P1-1"]);
        // The header counts what is listed, of all.
        assert_eq!(board.count(Column::Done, false), "6 of 7");
        assert_eq!(board.count(Column::Done, true), "7");
        assert_eq!(board.listed(Column::Done, true).len(), 7);
        let card = |id: &str| {
            Column::ALL
                .iter()
                .flat_map(|c| board.cards(*c))
                .find(|c| c.id == id)
                .unwrap()
        };
        assert!(card("P1-1").needs_you);
        assert_eq!(card("P1-1").asks.as_deref(), Some("看一眼"));
        assert_eq!(card("P1-7").dropped.as_deref(), Some("重复了"));
        assert_eq!(card("P1-6").dropped, None);
        // The waiting agent starts its task, and it needs the user.
        assert_eq!(card("P2-2").column, Column::InProgress);
        assert!(card("P2-2").needs_you);
        assert_eq!(card("P2-2").asks, None);
        assert!(!card("P2-1").needs_you);
        assert_eq!(board.need_you(), 2);
        // The draft first in Queued.
        let queued: Vec<(&str, bool)> = board
            .cards(Column::Queued)
            .iter()
            .map(|c| (c.id.as_str(), c.draft))
            .collect();
        assert_eq!(queued, [("P3-1", true), ("P2-1", false)]);
    }

    #[test]
    fn a_draft_without_an_id_goes_by_its_name() {
        let task = draft("想法.md", "随手记的\n");
        assert_eq!((task.id.as_str(), task.title.as_str()), ("", "想法"));
        let titled = draft("想法.md", "# 任务：整理右侧栏\n");
        assert_eq!(titled.title, "整理右侧栏");
        assert_eq!(draft("P9-1-x.md", "# 任务：y\n").id, "P9-1");
    }

    #[test]
    fn a_new_task_is_offered_the_next_number_of_the_highest_series() {
        let ids = [
            "M0", "M3", "T76", "P1-T2", "P4-3", "P5-9", "P5-10-11", "P5-29c", "P5-29r2", "P5-3",
        ];
        assert_eq!(next_id(ids).as_deref(), Some("P5-30"));
        assert_eq!(next_id(["P5-9", "P10-1"]).as_deref(), Some("P10-2"));
        // Only ids of one part: the one after the highest.
        assert_eq!(next_id(["M0", "M3", "M12"]).as_deref(), Some("M13"));
        assert_eq!(next_id(["P1-T2"]), None);
        assert_eq!(next_id([]), None);
    }

    #[test]
    fn a_draft_file_is_named_by_its_id_and_title() {
        assert_eq!(draft_file("P5-30", "Kanban 新建"), "P5-30-Kanban-新建.md");
        // What a file name cannot hold, spaces and control characters become one `-`.
        assert_eq!(
            draft_file("P5-30", r#" a/b\c:d*e?f"g<h>i|j  k	l "#),
            "P5-30-a-b-c-d-e-f-g-h-i-j-k-l.md"
        );
        assert_eq!(draft_file("P5-30", "../x"), "P5-30-x.md");
        assert_eq!(draft_file("P5-30", "///"), "P5-30.md");
        // A title that would be read as more of the id stays out of the name.
        assert_eq!(draft_file("P5-30", "3D view"), "P5-30.md");
        assert_eq!(draft_file("P5-30", "T1 主题"), "P5-30.md");
        assert_eq!(draft_file("P5-30", "Tab 顺序"), "P5-30-Tab-顺序.md");
        // Long titles are cut.
        let long = draft_file("P5-30", &"长".repeat(200));
        assert_eq!(
            long.chars().count(),
            "P5-30-".len() + NAME_TITLE + ".md".len()
        );
        for name in ["P5-30-Kanban-新建.md", "P5-30.md"] {
            assert_eq!(task_id(name).as_deref(), Some("P5-30"));
        }
    }

    #[test]
    fn ids_sort_by_their_numbers() {
        let mut ids = vec!["P5-10", "P5-9", "P5-29a", "P5-29", "P4-2", "M1"];
        ids.sort_by(|a, b| natural(a, b));
        assert_eq!(ids, ["M1", "P4-2", "P5-9", "P5-10", "P5-29", "P5-29a"]);
    }

    fn seen(name: &str, cwd: Option<&str>, task: Option<&str>, status: Status) -> Seen {
        Seen {
            name: name.into(),
            kind: Some("claude".into()),
            cwd: cwd.map(str::to_owned),
            task: task.map(str::to_owned),
            status,
            said_done: false,
            since: None,
            controller: false,
        }
    }

    fn controller(name: &str, cwd: &str, status: Status) -> Seen {
        Seen {
            controller: true,
            ..seen(name, Some(cwd), None, status)
        }
    }

    #[test]
    fn the_controller_is_labelled_so_and_works_in_the_repository() {
        let repo = Path::new("/w/paddock");
        let main = controller("paddock/main", "/w/paddock/", Status::Idle);
        let below = controller("paddock/main-1", "/w/paddock/app", Status::Working);
        // Not a controller by its name alone; not one in another repository or a worktree.
        let unlabelled = seen("paddock/main", Some("/w/paddock"), None, Status::Idle);
        let elsewhere = controller("ranch/main", "/w/ranch", Status::Idle);
        let worktree = controller("x/main", "/w/paddock-worktrees/p5-1", Status::Idle);
        let exited = controller("paddock/main-2", "/w/paddock", Status::Exited);
        assert_eq!(
            controller_for(repo, &[unlabelled.clone(), main.clone()]),
            Some(&main)
        );
        assert_eq!(
            controller_for(repo, std::slice::from_ref(&below)),
            Some(&below)
        );
        // Of several, the first not exited.
        assert_eq!(
            controller_for(repo, &[exited.clone(), below.clone(), main.clone()]),
            Some(&below)
        );
        assert_eq!(
            controller_for(repo, &[unlabelled, elsewhere, worktree, exited]),
            None
        );
        assert_eq!(controller_for(repo, &[]), None);
    }

    #[test]
    fn only_a_card_to_review_shows_the_controller() {
        let place = |id: &str| Task {
            worktree: Some(format!("/w/{id}")),
            branch: Some(id.to_lowercase()),
            ..bare(id, None)
        };
        let mut facts = Facts {
            repo: PathBuf::from("/w/paddock"),
            tasks: ["P1-1", "P1-2", "P1-3", "P1-4", "P1-5"].map(place).to_vec(),
            ..Default::default()
        };
        // P1-1 queued; P1-2 in progress; P1-3 to review; P1-4 merged; P1-5 done.
        facts
            .worktrees
            .push(("/w/P1-2".into(), Some("p1-2".into())));
        facts.records.insert("P1-3".into());
        facts.merges.insert("P1-4".into(), 10);
        facts.wrapped.insert("P1-5".into(), 20);
        let main = controller("paddock/main", "/w/paddock", Status::Idle);
        let dev = seen("paddock/dev-a", None, Some("P1-3"), Status::Idle);
        let board = board(&facts, &[main.clone(), dev.clone()], 1_000.0);
        for column in Column::ALL {
            let cards = board.cards(column);
            assert_eq!(cards.len(), 1, "{column:?}");
            let want = (column == Column::ToReview).then_some(&main);
            assert_eq!(cards[0].controller.as_ref(), want, "{column:?}");
        }
        // The card's own agent stays the dev agent.
        assert_eq!(board.cards(Column::ToReview)[0].agent.as_ref(), Some(&dev));
        // No controller, no line.
        let without = super::board(&facts, std::slice::from_ref(&dev), 1_000.0);
        assert_eq!(without.cards(Column::ToReview)[0].controller, None);
    }

    #[test]
    fn a_line_at_the_head_says_who_does_the_task() {
        let doer = |text: &str| {
            let task = parse("P5-2-x.md", text).unwrap();
            (task.doer, task.problems)
        };
        // Old tasks: no line, the controller decides; or the controller does it itself.
        assert_eq!(
            doer("# 任务：x\n依据：y\n\n## 要做的\n"),
            (Doer::Decides, vec![])
        );
        let head = "# 任务：x\n\n依据：\n- 用户：y\n执行：主控\n\n## 要做的\n";
        assert_eq!(doer(head), (Doer::Controller, vec![]));
        assert_eq!(doer("# 任务：x\n执行: 主控 \n"), (Doer::Controller, vec![]));
        // Dispatched to an agent.
        assert_eq!(doer("# 任务：x\n执行：派出\n"), (Doer::Agent, vec![]));
        assert_eq!(doer("# 任务：x\n执行:派出\n"), (Doer::Agent, vec![]));
        // Not when a section quotes it.
        let quoted = "# 任务：x\n依据：y\n\n## 完成记录\n执行：主控\n执行：dev\n";
        assert_eq!(doer(quoted), (Doer::Decides, vec![]));
        // One it cannot read: the controller decides, and the card says so.
        assert_eq!(
            doer("# 任务：x\n执行：dev\n"),
            (Doer::Decides, vec![Problem::Doer("dev".into())])
        );
        assert_eq!(
            doer("# 任务：x\n执行：\n"),
            (Doer::Decides, vec![Problem::Doer(String::new())])
        );
        // Several: the first counts, and the card says so.
        assert_eq!(
            doer("# 任务：x\n执行：派出\n依据：y\n执行：主控\n执行：派出\n"),
            (Doer::Agent, vec![Problem::Doers])
        );
        assert_eq!(
            doer("# 任务：x\n执行：急\n执行：主控\n"),
            (
                Doer::Decides,
                vec![Problem::Doer("急".into()), Problem::Doers]
            )
        );
        assert_eq!(
            Problem::Doer("dev".into()).to_string(),
            "\u{201c}执行：dev\u{201d} isn't 主控, 派出 or swarm, so the controller decides"
        );
        assert_eq!(
            Problem::Doers.to_string(),
            "More than one 执行： line; the first one counts"
        );
    }

    #[test]
    fn the_controller_shows_on_a_card_in_progress_it_does_itself() {
        let ours = |id: &str| Task {
            worktree: Some(format!("/w/{id}")),
            branch: Some(id.to_lowercase()),
            doer: Doer::Controller,
            ..bare(id, None)
        };
        let mut facts = Facts {
            repo: PathBuf::from("/w/paddock"),
            // P1-1 not started; P1-2 under way; P1-3 under way by a dev agent after all; P1-4
            // dispatched (执行：派出) and P1-5 left to the controller (no line), neither with its
            // agent yet.
            tasks: vec![
                ours("P1-1"),
                ours("P1-2"),
                ours("P1-3"),
                Task {
                    doer: Doer::Agent,
                    ..ours("P1-4")
                },
                Task {
                    doer: Doer::Decides,
                    ..ours("P1-5")
                },
            ],
            ..Default::default()
        };
        for id in ["P1-2", "P1-3", "P1-4", "P1-5"] {
            facts
                .worktrees
                .push((format!("/w/{id}"), Some(id.to_lowercase())));
        }
        let main = Seen {
            said_done: true,
            ..controller("paddock/main", "/w/paddock", Status::Working)
        };
        let dev = seen("paddock/dev-a", None, Some("P1-3"), Status::Idle);
        let board = board(&facts, &[main.clone(), dev.clone()], 1_000.0);
        // Not started: still queued, no one on it.
        let queued = board.cards(Column::Queued);
        assert_eq!(queued.len(), 1);
        assert_eq!(queued[0].agent, None);
        // Its reply ending in DONE does not move the card on.
        let going = board.cards(Column::InProgress);
        let card = |id: &str| going.iter().find(|c| c.id == id).unwrap();
        assert_eq!(card("P1-2").agent.as_ref(), Some(&main));
        assert_eq!(
            card("P1-2").state,
            Some((card::look(Status::Working).label.to_owned(), Tone::Agent))
        );
        assert_eq!(card("P1-3").agent.as_ref(), Some(&dev));
        for id in ["P1-4", "P1-5"] {
            assert_eq!(card(id).agent, None, "{id}");
            assert_eq!(
                card(id).state,
                Some(("No agent".to_owned(), Tone::Dim)),
                "{id}"
            );
        }
        // Waiting on the user, so is its card.
        let waiting = controller("paddock/main", "/w/paddock", Status::Waiting);
        let board = super::board(&facts, std::slice::from_ref(&waiting), 1_000.0);
        let going = board.cards(Column::InProgress);
        assert!(going.iter().find(|c| c.id == "P1-2").unwrap().needs_you);
    }

    #[test]
    fn a_task_finds_its_agent_by_label_then_by_directory() {
        let task = parse(
            "P5-29a-Kanban.md",
            "# 任务：Kanban\n## 在哪里干活\n- worktree：`/w/p5-29a`，分支 `p5-29a`\n",
        )
        .unwrap();
        let by_dir = seen(
            "paddock/dev-kanban-1",
            Some("/w/p5-29a/"),
            None,
            Status::Working,
        );
        let by_label = seen(
            "paddock/dev-other",
            Some("/elsewhere"),
            Some("P5-29a"),
            Status::Idle,
        );
        let wrong_label = seen(
            "paddock/dev-x",
            Some("/w/p5-29a"),
            Some("P5-29"),
            Status::Idle,
        );
        let agents = [by_dir.clone(), by_label.clone()];
        assert_eq!(agent_for(&task, &agents), Some(&by_label));
        assert_eq!(
            agent_for(&task, std::slice::from_ref(&by_dir)),
            Some(&by_dir)
        );
        // One labelled for another task is not taken by its directory.
        assert_eq!(
            agent_for(&task, &[wrong_label.clone(), by_dir.clone()]),
            Some(&by_dir)
        );
        assert_eq!(agent_for(&task, &[wrong_label]), None);
        // Neither: no agent, even with a name that looks right.
        let named = seen(
            "paddock/dev-kanban",
            Some("/w/other"),
            None,
            Status::Working,
        );
        assert_eq!(agent_for(&task, &[named]), None);
        // Of two labelled, the running one.
        let exited = seen("paddock/dev-a", None, Some("P5-29a"), Status::Exited);
        let running = seen("paddock/dev-a-1", None, Some("P5-29a"), Status::Working);
        assert_eq!(agent_for(&task, &[exited, running.clone()]), Some(&running));
    }

    #[test]
    fn an_idle_agent_said_done_when_its_reply_ends_so() {
        let agent = crate::corral::Agent {
            name: "paddock/dev-a".into(),
            ..Default::default()
        };
        assert!(Seen::of(&agent, Status::Idle, Some("All done.\n\nDONE\n")).said_done);
        assert!(!Seen::of(&agent, Status::Idle, Some("DONE? not yet")).said_done);
        assert!(!Seen::of(&agent, Status::Working, Some("DONE")).said_done);
        assert!(!Seen::of(&agent, Status::Idle, None).said_done);
    }

    #[test]
    fn a_line_at_the_head_gives_the_priority_and_none_is_medium() {
        let read = |text: &str| {
            let task = parse("P5-2-x.md", text).unwrap();
            (task.priority, task.problems)
        };
        // An old task, without the line: medium, nothing wrong.
        let old = "# 任务：x\n\n依据：y\n依赖：P5-1\n\n## 要做的\n";
        assert_eq!(read(old), (Priority::Medium, vec![]));
        assert_eq!(
            read("# 任务：x\n依据：y\n优先：高\n\n## 要做的\n"),
            (Priority::High, vec![])
        );
        assert_eq!(read("# 任务：x\n优先: 低 \n"), (Priority::Low, vec![]));
        assert_eq!(read("# 任务：x\n优先：中\n"), (Priority::Medium, vec![]));
        // A value it cannot read: medium, and said so.
        assert_eq!(
            read("# 任务：x\n优先：急\n"),
            (Priority::Medium, vec![Problem::Priority("急".into())])
        );
        // Several: the first counts.
        assert_eq!(
            read("# 任务：x\n优先：低\n依据：y\n优先：高\n"),
            (Priority::Low, vec![Problem::Priorities])
        );
        // Not when a section quotes it.
        assert_eq!(
            read("# 任务：x\n依据：y\n\n## 完成记录\n优先：高\n优先：急\n"),
            (Priority::Medium, vec![])
        );
    }

    #[test]
    fn the_first_line_must_be_the_task_title() {
        let problems = |text: &str| draft("P5-2-x.md", text).problems;
        assert_eq!(problems("# 任务：x\n"), []);
        assert_eq!(problems("# 任务: x\n"), []);
        for text in [
            "",
            "\n# 任务：x\n",
            "依据：y\n# 任务：x\n",
            "# 任务 P3-1：x\n",
            "# 任务：\n",
            "# x\n",
        ] {
            assert_eq!(problems(text), [Problem::Title], "{text:?}");
        }
    }

    #[test]
    fn queued_goes_by_priority_then_drafts_then_id() {
        let at = |id: &str, priority: Priority| Task {
            priority,
            ..bare(id, None)
        };
        let mut facts = Facts {
            tasks: vec![
                at("P1-1", Priority::Low),
                at("P1-2", Priority::Medium),
                at("P1-3", Priority::High),
                at("P1-10", Priority::Medium),
                at("P1-5", Priority::High),
            ],
            drafts: vec![
                draft("想法.md", "# 任务：想法\n优先：低\n"),
                draft("P2-1-x.md", "# 任务：x\n优先：高\n"),
                draft("P2-2-x.md", "# 任务：x\n"),
            ],
            ..Default::default()
        };
        facts.wrapped.insert("P1-5".into(), 10);
        let board = board(&facts, &[], 1_000.0);
        let queued: Vec<(&str, bool, Option<Priority>)> = board
            .cards(Column::Queued)
            .iter()
            .map(|c| (c.id.as_str(), c.draft, c.priority))
            .collect();
        let (high, medium, low) = (
            Some(Priority::High),
            Some(Priority::Medium),
            Some(Priority::Low),
        );
        assert_eq!(
            queued,
            [
                ("P2-1", true, high),
                ("P1-3", false, high),
                ("P2-2", true, medium),
                ("P1-2", false, medium),
                ("P1-10", false, medium),
                ("", true, low),
                ("P1-1", false, low),
            ]
        );
        // Done: no priority shown.
        assert_eq!(board.cards(Column::Done)[0].priority, None);
    }

    #[test]
    fn queued_cards_high_or_low_get_a_stripe() {
        let at = |id: &str, priority: Priority| Task {
            priority,
            worktree: Some(format!("/w/{id}")),
            branch: Some(id.to_lowercase()),
            ..bare(id, None)
        };
        let mut facts = Facts {
            tasks: vec![
                at("P1-1", Priority::High),
                at("P1-2", Priority::Medium),
                at("P1-3", Priority::Low),
                // Under way, and done: high and low, but no stripe.
                at("P1-4", Priority::High),
                at("P1-5", Priority::Low),
            ],
            drafts: vec![
                draft("P2-1-x.md", "# 任务：x\n优先：高\n"),
                draft("P2-2-x.md", "# 任务：x\n"),
                draft("P2-3-x.md", "# 任务：x\n优先：低\n"),
            ],
            ..Default::default()
        };
        facts
            .worktrees
            .push(("/w/P1-4".into(), Some("p1-4".into())));
        facts.wrapped.insert("P1-5".into(), 10);
        let board = board(&facts, &[], 1_000.0);
        let stripes: HashMap<&str, Option<Priority>> = board
            .columns
            .iter()
            .flatten()
            .map(|c| (c.id.as_str(), c.stripe()))
            .collect();
        let want = [
            ("P1-1", Some(Priority::High)),
            ("P1-2", None),
            ("P1-3", Some(Priority::Low)),
            ("P1-4", None),
            ("P1-5", None),
            ("P2-1", Some(Priority::High)),
            ("P2-2", None),
            ("P2-3", Some(Priority::Low)),
        ];
        assert_eq!(stripes, HashMap::from(want));
        assert_eq!(board.cards(Column::InProgress)[0].id, "P1-4");
        assert_eq!(board.cards(Column::Done)[0].id, "P1-5");
    }

    #[test]
    fn problems_show_only_on_cards_not_yet_merged() {
        // Each one's first line is wrong and it waits for a task with no file.
        let wrong = |id: &str| Task {
            worktree: Some(format!("/w/{id}")),
            branch: Some(id.to_lowercase()),
            depends: Some("P9-9".into()),
            problems: vec![Problem::Title],
            ..bare(id, None)
        };
        let mut facts = Facts {
            repo: PathBuf::from("/w/paddock"),
            tasks: ["P1-1", "P1-2", "P1-3", "P1-4", "P1-5"].map(wrong).to_vec(),
            drafts: vec![draft("P2-1-x.md", "依据：x\n依赖：P9-9\n")],
            ..Default::default()
        };
        // P1-1 queued; P1-2 in progress; P1-3 to review; P1-4 merged; P1-5 done.
        facts
            .worktrees
            .push(("/w/P1-2".into(), Some("p1-2".into())));
        facts.records.insert("P1-3".into());
        facts.merges.insert("P1-4".into(), 10);
        facts.wrapped.insert("P1-5".into(), 20);
        let board = board(&facts, &[], 1_000.0);
        let both = vec![Problem::Title, Problem::Depends("P9-9".into())];
        for column in Column::ALL {
            for card in board.cards(column) {
                let want = match column {
                    Column::Queued | Column::InProgress | Column::ToReview => both.clone(),
                    Column::Merged | Column::Done => vec![],
                };
                assert_eq!(card.problems, want, "{column:?} {}", card.file);
            }
        }
        assert_eq!(board.cards(Column::Queued).len(), 2);
    }

    #[test]
    fn a_dependency_on_a_task_file_there_is_no_problem() {
        let on = |id: &str, dep: &str| Task {
            depends: Some(dep.into()),
            ..bare(id, None)
        };
        let mut facts = Facts {
            // On a task on main, wrapped up or not, and on a draft.
            tasks: vec![bare("P1-1", None), on("P1-2", "P1-1"), on("P1-3", "P2-1")],
            drafts: vec![
                draft("P2-1-x.md", "# 任务：x\n依赖：P1-2\n"),
                draft("P2-2-x.md", "# 任务：x\n依赖：P1-1\n"),
            ],
            ..Default::default()
        };
        facts.wrapped.insert("P1-1".into(), 10);
        let board = board(&facts, &[], 1_000.0);
        let queued = board.cards(Column::Queued);
        assert!(queued.iter().all(|c| c.problems.is_empty()), "{queued:?}");
        // A draft says what it waits for, as a task on main does; not once that is wrapped up.
        let state = |id: &str| {
            queued
                .iter()
                .find(|c| c.id == id)
                .unwrap()
                .state
                .clone()
                .map(|(words, _)| words)
        };
        assert_eq!(state("P2-1").as_deref(), Some("Waits for P1-2"));
        assert_eq!(state("P1-3").as_deref(), Some("Waits for P2-1"));
        assert_eq!(state("P2-2"), None);
    }

    #[test]
    fn the_priority_line_goes_at_the_end_of_the_head() {
        let cases = [
            // Added after the last line of the head, before the blank line above the first section.
            (
                "# 任务：x\n\n依据：y\n待用户：z\n\n## 要做的\n- a\n",
                Priority::High,
                "# 任务：x\n\n依据：y\n待用户：z\n优先：高\n\n## 要做的\n- a\n",
            ),
            (
                "# 任务：x\n## a\n",
                Priority::Low,
                "# 任务：x\n优先：低\n## a\n",
            ),
            // No section: at the end, the blank lines kept after it.
            (
                "# 任务：x\n依据：y",
                Priority::Low,
                "# 任务：x\n依据：y\n优先：低\n",
            ),
            ("# 任务：x\n\n", Priority::High, "# 任务：x\n优先：高\n\n"),
            ("", Priority::High, "优先：高\n"),
            // The file's line ends.
            (
                "# 任务：x\r\n依据：y\r\n\r\n## a\r\n",
                Priority::High,
                "# 任务：x\r\n依据：y\r\n优先：高\r\n\r\n## a\r\n",
            ),
            // Written over where it is; one in a section left alone.
            (
                "# 任务：x\n优先：低\n依据：y\n\n## a\n优先：低\n",
                Priority::High,
                "# 任务：x\n优先：高\n依据：y\n\n## a\n优先：低\n",
            ),
            (
                "# 任务：x\r\n优先：高\r\n",
                Priority::Low,
                "# 任务：x\r\n优先：低\r\n",
            ),
            // The others taken out.
            (
                "# 任务：x\n优先：急\n依据：y\n优先: 高\n\n## a\n",
                Priority::Low,
                "# 任务：x\n优先：低\n依据：y\n\n## a\n",
            ),
            // Medium: no line at all.
            (
                "# 任务：x\n优先：高\n依据：y\n优先：低\n\n## a\n",
                Priority::Medium,
                "# 任务：x\n依据：y\n\n## a\n",
            ),
            (
                "# 任务：x\n依据：y\n\n## a\n",
                Priority::Medium,
                "# 任务：x\n依据：y\n\n## a\n",
            ),
            ("# 任务：x\n优先：中\n", Priority::Medium, "# 任务：x\n"),
            // Already so: as it was.
            (
                "# 任务：x\n优先：高\n\n## a\n",
                Priority::High,
                "# 任务：x\n优先：高\n\n## a\n",
            ),
        ];
        for (text, priority, want) in cases {
            let written = with_priority(text, priority);
            assert_eq!(written, want, "{text:?} {priority:?}");
            let task = draft("P5-2-x.md", &written);
            assert_eq!(task.priority, priority, "{written:?}");
            assert!(
                !task
                    .problems
                    .iter()
                    .any(|p| matches!(p, Problem::Priority(_) | Problem::Priorities)),
                "{written:?}"
            );
        }
    }

    fn fields(title: &str, depends: Option<&str>, priority: Priority, body: &str) -> Fields {
        Fields {
            title: title.to_owned(),
            depends: depends.map(str::to_owned),
            doer: Doer::Decides,
            priority,
            body: body.to_owned(),
        }
    }

    #[test]
    fn a_new_task_file_is_its_head_then_its_body() {
        let made = "# 任务：Kanban 卡片拖动纠正\n\n2026-10-09，用户在看板上新建。\n";
        let cases = [
            (None, Doer::Decides, Priority::Medium, ""),
            (
                Some("P5-60a"),
                Doer::Decides,
                Priority::Medium,
                "依赖：P5-60a\n",
            ),
            (None, Doer::Decides, Priority::High, "优先：高\n"),
            (None, Doer::Decides, Priority::Low, "优先：低\n"),
            (
                Some("P5-60a"),
                Doer::Decides,
                Priority::High,
                "依赖：P5-60a\n优先：高\n",
            ),
            (
                Some("P5-60a"),
                Doer::Decides,
                Priority::Low,
                "依赖：P5-60a\n优先：低\n",
            ),
            (None, Doer::Controller, Priority::Medium, "执行：主控\n"),
            (None, Doer::Agent, Priority::Medium, "执行：派出\n"),
            (
                Some("P5-60a"),
                Doer::Controller,
                Priority::High,
                "依赖：P5-60a\n执行：主控\n优先：高\n",
            ),
            (
                Some("P5-60a"),
                Doer::Agent,
                Priority::Low,
                "依赖：P5-60a\n执行：派出\n优先：低\n",
            ),
        ];
        for (depends, doer, priority, lines) in cases {
            let new = Fields {
                doer,
                ..fields("Kanban 卡片拖动纠正", depends, priority, BODY)
            };
            assert_eq!(new_head(&new, "2026-10-09"), format!("{made}{lines}"));
            let text = draft_text(&new, "2026-10-09");
            assert_eq!(
                text,
                format!("{made}{lines}\n## 用户原话\n\n## 要做的\n\n## 怎么算做完\n")
            );
            // Read back as written: the board sees no problem, and the dialog the same fields.
            let task = draft("P5-69-x.md", &text);
            assert_eq!(task.title, "Kanban 卡片拖动纠正");
            assert_eq!(task.depends.as_deref(), depends);
            assert_eq!(task.doer, doer);
            assert_eq!(task.priority, priority);
            assert_eq!(task.problems, []);
            assert_eq!(editable(&text), Some(new));
        }
        // The title on one line; a body ending without a line end gets one; no body, the head alone.
        let new = fields(" a\tb\n ", None, Priority::Medium, "## a\n- b");
        assert_eq!(
            draft_text(&new, "2026-10-09"),
            "# 任务：a b\n\n2026-10-09，用户在看板上新建。\n\n## a\n- b\n"
        );
        let new = fields("a", None, Priority::Medium, "");
        assert_eq!(
            draft_text(&new, "2026-10-09"),
            "# 任务：a\n\n2026-10-09，用户在看板上新建。\n"
        );
    }

    /// A task file as the controller writes them, with the lines the dialog never touches.
    const WRITTEN: &str = "# 任务：旧标题\n\n2026-10-09，paddock/main 交给 paddock/dev-x。\n\
        类型：功能变更\n依据：\n- 用户 10-09：“原话”\n依赖：P5-1（等它合并）\n待用户：实测 hover\n\
        执行：主控\n\n## 用户原话\n原话\n依赖：P5-9\n\n## 要做的\n- a  \n";

    #[test]
    fn the_dialog_reads_the_title_the_head_lines_and_the_body() {
        assert_eq!(
            editable(WRITTEN),
            Some(Fields {
                doer: Doer::Controller,
                ..fields(
                    "旧标题",
                    Some("P5-1"),
                    Priority::Medium,
                    "## 用户原话\n原话\n依赖：P5-9\n\n## 要做的\n- a  \n"
                )
            })
        );
        // Who does it, as the board reads it: the first line; one it cannot read, the controller
        // decides.
        for (text, doer) in [
            ("# 任务：x\n执行：派出\n执行：主控\n\n## a\n", Doer::Agent),
            ("# 任务：x\n执行：dev\n", Doer::Decides),
            ("# 任务：x\n\n## a\n执行：主控\n", Doer::Decides),
        ] {
            assert_eq!(editable(text).map(|f| f.doer), Some(doer), "{text:?}");
        }
        assert_eq!(head(WRITTEN), WRITTEN.split_once("## 用户原话").unwrap().0);
        // The first priority line, read as the board reads it; one it cannot read is medium.
        let text = "# 任务: x\n优先：低\n优先：高\n\n## a\n";
        assert_eq!(
            editable(text),
            Some(fields("x", None, Priority::Low, "## a\n"))
        );
        let text = "# 任务：x\n优先：急\n";
        assert_eq!(
            editable(text),
            Some(fields("x", None, Priority::Medium, ""))
        );
        // Only the head's 依赖： counts; a body read with Windows line ends gets plain ones.
        let text = "# 任务：x\r\n依据：y\r\n\r\n## a\r\n依赖：P5-2\r\n";
        assert_eq!(
            editable(text),
            Some(fields("x", None, Priority::Medium, "## a\n依赖：P5-2\n"))
        );
        // A first line that is not the title: not for the dialog.
        for text in [
            "# P5-1 老格式\n\n## a\n",
            "任务：x\n",
            "",
            "# 任务：  \n",
            "\n# 任务：x\n",
        ] {
            assert_eq!(editable(text), None, "{text:?}");
        }
    }

    #[test]
    fn an_edit_changes_only_its_own_lines() {
        let opened = editable(WRITTEN).unwrap();
        // Nothing changed: byte for byte, the 依赖： line's note too.
        assert_eq!(edited(WRITTEN, &opened), WRITTEN);
        let with = |change: &dyn Fn(&mut Fields)| {
            let mut fields = opened.clone();
            change(&mut fields);
            edited(WRITTEN, &fields)
        };
        assert_eq!(
            with(&|f| f.title = " 新标题 ".into()),
            WRITTEN.replace("# 任务：旧标题", "# 任务：新标题")
        );
        assert_eq!(
            with(&|f| f.depends = Some("P5-2".into())),
            WRITTEN.replace("依赖：P5-1（等它合并）", "依赖：P5-2")
        );
        assert_eq!(
            with(&|f| f.depends = None),
            WRITTEN.replace("依赖：P5-1（等它合并）\n", "")
        );
        assert_eq!(
            with(&|f| f.priority = Priority::High),
            WRITTEN.replace("执行：主控\n", "执行：主控\n优先：高\n")
        );
        assert_eq!(
            with(&|f| f.body = "## 要做的\n- b".into()),
            format!("{}## 要做的\n- b\n", head(WRITTEN))
        );
        // Who does it: the 执行： line written over where it is, or taken out when the controller
        // decides.
        assert_eq!(
            with(&|f| f.doer = Doer::Agent),
            WRITTEN.replace("执行：主控\n", "执行：派出\n")
        );
        assert_eq!(
            with(&|f| f.doer = Doer::Decides),
            WRITTEN.replace("执行：主控\n", "")
        );
        // All at once: the date, 类型, 依据, 待用户 and 执行 lines as they were.
        let all = with(&|f| {
            f.title = "新标题".into();
            f.depends = Some("P5-60a".into());
            f.priority = Priority::Low;
            f.body = "## 用户原话\n新的\n".into();
        });
        assert_eq!(
            all,
            "# 任务：新标题\n\n2026-10-09，paddock/main 交给 paddock/dev-x。\n类型：功能变更\n\
             依据：\n- 用户 10-09：“原话”\n依赖：P5-60a\n待用户：实测 hover\n执行：主控\n优先：低\n\n\
             ## 用户原话\n新的\n"
        );
        assert_eq!(
            editable(&all),
            Some(Fields {
                doer: Doer::Controller,
                ..fields(
                    "新标题",
                    Some("P5-60a"),
                    Priority::Low,
                    "## 用户原话\n新的\n"
                )
            })
        );
    }

    #[test]
    fn an_edit_adds_tidies_or_keeps_the_doer_line() {
        let to = |text: &str, doer: Doer| {
            let mut fields = editable(text).unwrap();
            fields.doer = doer;
            edited(text, &fields)
        };
        // None yet: at the end of the head, after the other lines there; the rest as it was.
        let text = "# 任务：x\n\n2026-10-07。\n依据：y\n依赖：P5-3\n优先：高\n\n## a\n执行：主控\n";
        assert_eq!(
            to(text, Doer::Controller),
            text.replace("优先：高\n", "优先：高\n执行：主控\n")
        );
        assert_eq!(
            to(text, Doer::Agent),
            text.replace("优先：高\n", "优先：高\n执行：派出\n")
        );
        assert_eq!(to(text, Doer::Decides), text);
        // Several, changed: one line where the first was. Not changed: left as they are.
        let text = "# 任务：x\n执行：主控\n依据：y\n执行: 派出\n\n## a\n";
        assert_eq!(
            to(text, Doer::Agent),
            "# 任务：x\n执行：派出\n依据：y\n\n## a\n"
        );
        assert_eq!(to(text, Doer::Decides), "# 任务：x\n依据：y\n\n## a\n");
        assert_eq!(to(text, Doer::Controller), text);
        // One it cannot read, read as the controller deciding: left as it is unless changed.
        let text = "# 任务：x\r\n执行：dev\r\n\r\n## a\r\n";
        assert_eq!(to(text, Doer::Decides), text);
        assert_eq!(
            to(text, Doer::Agent),
            "# 任务：x\r\n执行：派出\r\n\r\n## a\r\n"
        );
        // Written as written, the board reads it back.
        let task = draft("P5-2-x.md", &to(text, Doer::Controller));
        assert_eq!((task.doer, task.problems), (Doer::Controller, vec![]));
    }

    #[test]
    fn an_edit_adds_puts_in_order_and_tidies_the_head_lines() {
        // No 依赖： or 优先： yet: both at the end of the head, 依赖： first.
        let text = "# 任务：x\n\n2026-10-07。\n依据：y\n\n## a\nb\n";
        assert_eq!(
            edited(
                text,
                &fields("x", Some("P5-3"), Priority::High, "## a\nb\n")
            ),
            "# 任务：x\n\n2026-10-07。\n依据：y\n依赖：P5-3\n优先：高\n\n## a\nb\n"
        );
        // Several 优先： lines, or one it cannot read: one line, or none for medium.
        let text = "# 任务：x\n优先：急\n依据：y\n优先：高\n\n## a\n";
        assert_eq!(
            edited(text, &editable(text).unwrap()),
            "# 任务：x\n依据：y\n\n## a\n"
        );
        assert_eq!(
            edited(text, &fields("x", None, Priority::High, "## a\n")),
            "# 任务：x\n优先：高\n依据：y\n\n## a\n"
        );
        // The title line kept as written while the title is the same.
        let text = "# 任务: x\n\n## a\n";
        assert_eq!(edited(text, &editable(text).unwrap()), text);
        // No section yet: a body goes after a blank line.
        let text = "# 任务：x\n依据：y\n";
        assert_eq!(
            edited(text, &fields("x", None, Priority::Medium, "## a\n")),
            "# 任务：x\n依据：y\n\n## a\n"
        );
        assert_eq!(edited(text, &fields("x", None, Priority::Medium, "")), text);
        // The file's line ends, in the body too.
        let text = "# 任务：x\r\n依据：y\r\n\r\n## a\r\n";
        assert_eq!(
            edited(text, &fields("y", None, Priority::High, "## a\nb\n")),
            "# 任务：y\r\n依据：y\r\n优先：高\r\n\r\n## a\r\nb\r\n"
        );
    }
}
