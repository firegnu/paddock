//! Kanban tasks only the user sees (DESIGN §13 P5-253): in a repository the user chose `Private`
//! for, the task files are kept in paddock's state directory, never in the repository, and its
//! controller does each itself by that repository's own rules. Nothing about them is read from
//! Git: a task handed to the controller is in progress, one it says is done (`DONE <id>`) is to
//! review, and the user can mark it done directly or through the controller. [`Private::board`] makes the
//! same [`Board`] `kanban_view.rs` and `kanban_loop.rs` already work from. Git is only asked, with
//! a read-only command, which repository a directory is in.
use crate::{
    activity,
    agents::Status,
    card,
    kanban::{self, Board, Cache, Card, Column, Fields, NotChanged, Priority, Read, Seen, Task},
    kanban_loop::{self, Loop, Stand, Timing},
    kanban_repos, layout_state,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

#[path = "kanban_commands.rs"]
mod commands;

/// Who a repository's tasks are for, as the user chose.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Choice {
    /// Kept here, for the user alone.
    Private,
    /// Task files in Git, as `kanban.rs` reads them.
    Shared,
}

/// Where a private task stands once it has left Queued.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    InProgress,
    ToReview,
    Done,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Step {
    stage: Stage,
    /// When it was handed to the controller, in seconds since the epoch.
    sent: f64,
    /// When it came to this stage.
    since: f64,
    /// The plan file the controller named, as it wrote it.
    #[serde(default)]
    plan: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dropped: Option<String>,
}

/// One repository's, as kept.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Kept {
    tasks: Choice,
    /// Each task that has left Queued, by id.
    #[serde(default)]
    steps: BTreeMap<String, Step>,
}

/// What each repository's tasks were chosen to be and how far its private ones are, kept at
/// `kanban-private.json`; the task files are in folders beside it.
pub struct Private {
    path: Option<PathBuf>,
    repos: BTreeMap<PathBuf, Kept>,
    problem: Option<String>,
}

/// Each repository with private tasks: the folder they are in and the plans named for them, for
/// [`read`] in the background.
pub type Places = HashMap<PathBuf, (PathBuf, Vec<String>)>;

/// A repository's private tasks, as read from disk.
#[derive(Clone, Debug, PartialEq)]
pub struct Tasks {
    pub repo: PathBuf,
    pub name: String,
    pub folder: PathBuf,
    /// In natural order of their ids.
    pub tasks: Vec<Task>,
    /// The plans named for them that are files in the repository, and which.
    pub plans: HashMap<String, PathBuf>,
}

/// What reading a directory's repository found.
#[derive(Clone, Debug, PartialEq)]
pub enum Found {
    Private(Tasks),
    Git {
        read: Read,
        /// Its main worktree when it has no task files, drafts included: who its tasks are for
        /// can be chosen.
        empty: Option<PathBuf>,
    },
}

/// What a controller's last reply says of the user's private tasks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    /// The controller's.
    pub name: String,
    pub done: Option<String>,
    pub plan: Option<String>,
}

/// The `DONE <id>` its last line says, and the last `Plan: <path>` line, if either is there.
pub fn said(name: &str, reply: &str) -> Option<Said> {
    let last = reply.trim_end().lines().next_back()?.trim();
    let done = last
        .strip_prefix("DONE ")
        .map(str::trim)
        .filter(|id| task_id(id).as_deref() == Some(*id));
    let plan = reply.lines().rev().find_map(|line| {
        let line = line.trim();
        let path = line
            .strip_prefix("Plan:")
            .or_else(|| line.strip_prefix("Plan："))?
            .trim()
            .trim_matches('`');
        // A file's path, not a sentence that begins so.
        let kind = Path::new(path).extension()?.to_str()?;
        kind.bytes()
            .all(|b| b.is_ascii_alphanumeric())
            .then_some(path)
    });
    (done.is_some() || plan.is_some()).then(|| Said {
        name: name.to_owned(),
        done: done.map(str::to_owned),
        plan: plan.map(str::to_owned),
    })
}

/// The name a plan is shown by: its file's, without the extension.
pub fn plan_name(plan: &str) -> &str {
    Path::new(plan)
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or(plan)
}

/// The file `plan` names in the repository `repo`, when it is there: one outside it, or one that
/// can be run, is not opened as a plan.
fn plan_file(repo: &Path, plan: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let file = repo.join(plan).canonicalize().ok()?;
    let meta = file.metadata().ok()?;
    let read_only = meta.is_file() && meta.permissions().mode() & 0o111 == 0;
    (read_only && file.starts_with(repo.canonicalize().ok()?)).then_some(file)
}

/// The id a private task file's name starts with: as [`kanban::task_id`] reads one, or with
/// capitals alone before the first number (`GM-1`).
pub fn task_id(file: &str) -> Option<String> {
    kanban::task_id(file).or_else(|| {
        let at = file.bytes().take_while(u8::is_ascii_uppercase).count();
        let (letters, rest) = file.split_at(at);
        let mut id = kanban::task_id(&format!("{letters}0{rest}"))?;
        id.remove(at);
        id.contains('-').then_some(id)
    })
}

/// Where the choices and stages are kept, beside the loops:
/// `$XDG_STATE_HOME/paddock/kanban-private.json`.
pub fn kept_path() -> Option<PathBuf> {
    layout_state::default_path().map(|path| path.with_file_name("kanban-private.json"))
}

/// Reads what the repository `cwd` is in has: its private tasks when it is among `places`, else
/// as [`kanban::read`] does.
pub fn read(
    program: &str,
    cwd: &str,
    cache: &Cache,
    places: &Places,
    cancel: &AtomicBool,
) -> Found {
    if !places.is_empty()
        && let Some(repo) = activity::main_repository(program, cwd, cancel)
        && let Some((folder, plans)) = places.get(&repo)
    {
        return match tasks(&repo, folder, plans) {
            Some(tasks) => Found::Private(tasks),
            None => Found::Git {
                read: Read::Failed,
                empty: None,
            },
        };
    }
    let read = kanban::read(program, cwd, cache, cancel);
    let empty = match &read {
        Read::NoTasks { repo, .. } => Some(repo.canonicalize().unwrap_or_else(|_| repo.clone())),
        // Its task files cannot be read without main, but any on disk are Git's all the same.
        Read::NoMain { .. } => activity::main_repository(program, cwd, cancel)
            .filter(|repo| names(&repo.join(kanban::TASKS)).is_some_and(|names| names.is_empty())),
        _ => None,
    };
    Found::Git { read, empty }
}

/// The Markdown files in `folder`, none while it is not there; `None` when it cannot be read.
fn names(folder: &Path) -> Option<Vec<String>> {
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Some(Vec::new()),
        Err(_) => return None,
    };
    Some(
        entries
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .filter(|name| name.ends_with(".md"))
            .collect(),
    )
}

/// `repo`'s private tasks in `folder`, and which of `plans` are there. `None` when one cannot be
/// read, rather than a board without it.
fn tasks(repo: &Path, folder: &Path, plans: &[String]) -> Option<Tasks> {
    let mut tasks: Vec<Task> = Vec::new();
    for file in names(folder)? {
        let Some(id) = task_id(&file) else {
            continue;
        };
        let text = match std::fs::read(folder.join(&file)) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => return None,
        };
        let head = &text[..details_at(&text)];
        tasks.push(Task {
            id,
            depends: depends(head),
            ..kanban::draft(&file, head)
        });
    }
    tasks.sort_by(|a, b| kanban::natural(&a.id, &b.id).then_with(|| a.file.cmp(&b.file)));
    Some(Tasks {
        repo: repo.to_path_buf(),
        name: kanban_repos::name(repo),
        folder: folder.to_path_buf(),
        tasks,
        plans: plans
            .iter()
            .filter_map(|plan| Some((plan.clone(), plan_file(repo, plan)?)))
            .collect(),
    })
}

impl Found {
    /// The repository's name, when it is in one that was read.
    pub fn name(&self) -> Option<&str> {
        match self {
            Found::Private(tasks) => Some(&tasks.name),
            Found::Git { read, .. } => match read {
                Read::NoMain { name } | Read::NoTasks { name, .. } => Some(name),
                Read::Board(facts) => Some(&facts.name),
                Read::NotRepository | Read::Failed => None,
            },
        }
    }

    /// Git or the task files could not be read.
    pub fn failed(&self) -> bool {
        matches!(
            self,
            Found::Git {
                read: Read::Failed,
                ..
            }
        )
    }

    /// The repository whose tasks can be made private or shared: one without any in Git.
    pub fn repo(&self) -> Option<&Path> {
        match self {
            Found::Private(tasks) => Some(&tasks.repo),
            Found::Git { empty, .. } => empty.as_deref(),
        }
    }
}

impl Private {
    /// As kept at `path`; `None` keeps the choices only in memory, and no private tasks. A file
    /// that cannot be read gives none.
    pub fn load(path: Option<PathBuf>) -> Self {
        let repos = path
            .as_ref()
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Private {
            path,
            repos,
            problem: None,
        }
    }

    /// Why the last save failed, when it did.
    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    /// What `repo`'s tasks were chosen to be.
    pub fn choice(&self, repo: &Path) -> Option<Choice> {
        self.repos.get(repo).map(|kept| kept.tasks)
    }

    /// `repo`'s tasks are `tasks` from now on; its private ones stay where they are, and how far
    /// they got.
    pub fn choose(&mut self, repo: &Path, tasks: Choice) {
        self.repos
            .entry(repo.to_path_buf())
            .or_insert(Kept {
                tasks,
                steps: BTreeMap::new(),
            })
            .tasks = tasks;
        self.save();
    }

    /// Where `repo`'s private task files are: under `kanban-private/`, in the repository's own
    /// path, so that no two share a folder.
    pub fn folder(&self, repo: &Path) -> Option<PathBuf> {
        let root = self.path.as_ref()?.with_extension("");
        Some(root.join(repo.strip_prefix("/").unwrap_or(repo)))
    }

    /// The repositories whose tasks are private, for [`read`].
    pub fn places(&self) -> Places {
        self.repos
            .iter()
            .filter(|(_, kept)| kept.tasks == Choice::Private)
            .filter_map(|(repo, kept)| {
                let plans = kept.steps.values().filter_map(|step| step.plan.clone());
                Some((repo.clone(), (self.folder(repo)?, plans.collect())))
            })
            .collect()
    }

    /// Who the tasks of the repository `found` are for; `None` while that is to be chosen, or
    /// when no repository was read.
    pub fn which(&self, found: &Found) -> Option<Choice> {
        match found {
            Found::Private(_) => Some(Choice::Private),
            Found::Git {
                empty: Some(repo), ..
            } => self.choice(repo),
            Found::Git { .. } => found.name().map(|_| Choice::Shared),
        }
    }

    /// Why the tasks of the repository `found` cannot be made `to`, when they cannot.
    pub fn fixed(&self, found: &Found, to: Choice) -> Option<String> {
        match (found, to) {
            (Found::Git { empty: None, .. }, Choice::Private) => {
                Some("Tasks are already in Git here".to_owned())
            }
            (Found::Private(tasks), Choice::Shared) => {
                let done = |task: &&Task| self.stage(&tasks.repo, &task.id) == Some(Stage::Done);
                let open = tasks.tasks.len() - tasks.tasks.iter().filter(done).count();
                (open > 0).then(|| {
                    let s = if open == 1 { "" } else { "s" };
                    format!("Finish or delete the {open} open task{s} first")
                })
            }
            _ => None,
        }
    }

    fn stage(&self, repo: &Path, id: &str) -> Option<Stage> {
        self.repos.get(repo)?.steps.get(id).map(|step| step.stage)
    }

    pub(crate) fn queued(&self, repo: &Path, id: &str) -> bool {
        self.stage(repo, id).is_none()
    }

    /// The plan the controller named for `id`, as it wrote it.
    pub fn plan(&self, repo: &Path, id: &str) -> Option<&str> {
        self.repos.get(repo)?.steps.get(id)?.plan.as_deref()
    }

    /// The controller took `id`, handed to it at `at`: in progress.
    pub fn begin(&mut self, repo: &Path, id: &str, at: f64) {
        if let Some(kept) = self.repos.get_mut(repo) {
            let step = Step {
                stage: Stage::InProgress,
                sent: at,
                since: at,
                plan: None,
                dropped: None,
            };
            kept.steps.insert(id.to_owned(), step);
            self.save();
        }
    }

    /// The user dropped a queued task. Keep its file and its reason, without a commit.
    pub fn drop_task(&mut self, repo: &Path, id: &str, reason: &str, now: f64) {
        if let Some(kept) = self.repos.get_mut(repo)
            && kept.tasks == Choice::Private
            && !kept.steps.contains_key(id)
        {
            kept.steps.insert(
                id.to_owned(),
                Step {
                    stage: Stage::Done,
                    sent: now,
                    since: now,
                    plan: None,
                    dropped: Some(reason.trim().to_owned()),
                },
            );
            self.save();
        }
    }

    /// The user says `id` is done, whatever the controller said.
    pub fn finish(&mut self, repo: &Path, id: &str, now: f64) {
        let step = |kept: &mut Kept| {
            let step = kept.steps.get_mut(id)?;
            (step.stage, step.since) = (Stage::Done, now);
            Some(())
        };
        if self.repos.get_mut(repo).and_then(step).is_some() {
            self.save();
        }
    }

    /// Takes in what the controllers' last replies `said`: a task in progress one says is done is
    /// to review, and stays so whatever it says next; and the plan it names is kept, for the task
    /// it says is done or else the one it was handed last. Only a reply from after the task was
    /// handed over counts. The repositories where anything changed.
    pub fn hear(&mut self, agents: &[Seen], said: &[Said], now: f64) -> Vec<PathBuf> {
        let mut changed = Vec::new();
        for (repo, kept) in &mut self.repos {
            let before = kept.steps.clone();
            for agent in kanban::controllers_for(repo, agents) {
                let Some(said) = said
                    .iter()
                    .find(|said| said.name == agent.name && agent.status == Status::Idle)
                else {
                    continue;
                };
                let mut open: Vec<_> = kept
                    .steps
                    .iter_mut()
                    .filter(|(_, step)| {
                        step.stage != Stage::Done && agent.since.is_none_or(|at| at > step.sent)
                    })
                    .collect();
                let step = match &said.done {
                    Some(id) => open.into_iter().find(|(its, _)| *its == id),
                    None => {
                        open.retain(|(_, step)| step.stage == Stage::InProgress);
                        open.into_iter()
                            .max_by(|(_, a), (_, b)| a.sent.total_cmp(&b.sent))
                    }
                };
                let Some((_, step)) = step else {
                    continue;
                };
                if said.plan.is_some() {
                    step.plan = said.plan.clone();
                }
                if said.done.is_some() && step.stage == Stage::InProgress {
                    step.stage = Stage::ToReview;
                    step.since = agent.since.unwrap_or(now);
                }
            }
            if kept.steps != before {
                changed.push(repo.clone());
            }
        }
        if !changed.is_empty() {
            self.save();
        }
        changed
    }

    /// Forgets how far the tasks got whose files are no longer among `tasks`, so that a new one
    /// with the same id begins in Queued.
    pub fn prune(&mut self, tasks: &Tasks) {
        let Some(kept) = self.repos.get_mut(&tasks.repo) else {
            return;
        };
        let before = kept.steps.len();
        kept.steps
            .retain(|id, _| tasks.tasks.iter().any(|task| task.id == *id));
        if kept.steps.len() != before {
            self.save();
        }
    }

    /// The board of `tasks`, with the agents now listed, at `now`: the repository's controller
    /// does each one under way, and nothing is ever Merged.
    pub fn board(&self, tasks: &Tasks, agents: &[Seen], now: f64) -> Board {
        let mut columns: [Vec<Card>; 5] = Default::default();
        let controller = kanban::controller_for(&tasks.repo, agents);
        let ids: HashSet<&str> = tasks.tasks.iter().map(|task| task.id.as_str()).collect();
        let step = |id: &str| self.repos.get(&tasks.repo)?.steps.get(id);
        for task in &tasks.tasks {
            let its = step(&task.id);
            let column = match its.map(|step| step.stage) {
                None => Column::Queued,
                Some(Stage::InProgress) => Column::InProgress,
                Some(Stage::ToReview) => Column::ToReview,
                Some(Stage::Done) => Column::Done,
            };
            let agent = controller
                .filter(|_| matches!(column, Column::InProgress | Column::ToReview))
                .cloned();
            let waits = task.depends.clone().filter(|id| {
                column == Column::Queued && step(id).is_none_or(|step| step.stage != Stage::Done)
            });
            let dim = |words: &str| Some((words.to_owned(), kanban::Tone::Dim));
            let state = match (column, &agent) {
                (Column::Queued, _) => waits
                    .as_ref()
                    .and_then(|id| dim(&format!("Waits for {id}"))),
                (Column::InProgress, Some(agent)) => Some((
                    card::look(agent.status).label.to_owned(),
                    kanban::Tone::Agent,
                )),
                (Column::InProgress, None) => dim("No controller"),
                (Column::ToReview, Some(_)) => dim("says it's done"),
                (Column::ToReview, None) => dim("Said it's done"),
                _ => None,
            };
            let mut problems = Vec::new();
            if column == Column::Queued {
                problems.clone_from(&task.problems);
                let gone = waits.clone().filter(|id| !ids.contains(id.as_str()));
                problems.extend(gone.map(kanban::Problem::NoTask));
            }
            let since = its.map(|step| step.since);
            let dropped = its.and_then(|step| step.dropped.clone());
            let reason = task.asks.clone().filter(|_| dropped.is_none());
            let asks = |agent: &Seen| matches!(agent.status, Status::Waiting | Status::Failed);
            columns[column as usize].push(Card {
                id: task.id.clone(),
                title: task.title.clone(),
                file: task.file.clone(),
                column,
                age: since.map_or_else(String::new, |at| card::short_time(Some(now - at))),
                needs_you: reason.is_some()
                    || column == Column::ToReview
                    || agent.as_ref().is_some_and(asks),
                agent,
                controller: None,
                state,
                branch: None,
                lines: None,
                draft: false,
                asks: reason,
                waits,
                dropped,
                priority: (column == Column::Queued).then_some(task.priority),
                problems,
                swarm: false,
                time: since.unwrap_or(0.0) as i64,
            });
        }
        // Queued by priority, then in the order of their ids (as read); the rest most recent
        // first.
        columns[Column::Queued as usize].sort_by_key(|card| card.priority);
        for column in [Column::InProgress, Column::ToReview, Column::Done] {
            columns[column as usize].sort_by_key(|card| std::cmp::Reverse(card.time));
        }
        Board {
            name: tasks.name.clone(),
            repo: tasks.repo.clone(),
            columns,
        }
    }

    /// Written whole to a file beside it, then put in its place.
    fn save(&mut self) {
        let Some(path) = &self.path else {
            return;
        };
        let write = || -> std::io::Result<()> {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let bytes = serde_json::to_vec_pretty(&self.repos).map_err(std::io::Error::other)?;
            let temporary = path.with_extension("json.saving");
            std::fs::write(&temporary, bytes)?;
            std::fs::rename(&temporary, path)
        };
        self.problem = write()
            .err()
            .map(|error| format!("Couldn't save the private tasks: {error}"));
    }
}

/// Back to Queued: `id` is as if never handed over, the controller told nothing; and when it is
/// the one `repo`'s loop `lp` handed over, the loop lets go of it as [`Loop::skip`] does.
pub fn put_back(private: &mut Private, lp: &mut Loop, repo: &Path, id: &str) {
    if let Some(kept) = private.repos.get_mut(repo)
        && kept.steps.remove(id).is_some()
    {
        private.save();
    }
    if lp.sent.as_ref().is_some_and(|sent| sent.id == id) {
        lp.skip();
    }
}

/// Where a loop over private tasks stands: as [`kanban_loop::look`] says, but one the controller
/// says is done is never stuck, and waits only for the user to mark it so.
pub fn look(
    lp: &Loop,
    board: &Board,
    agents: &[Seen],
    now: f64,
    timing: &Timing,
    hold: Option<f64>,
    sending: bool,
) -> Stand {
    let to_mark = |id: &str| {
        let mut cards = board.cards(Column::ToReview).iter();
        cards.any(|card| card.id == id)
    };
    if lp.on
        && let Some(sent) = lp.sent.as_ref().filter(|sent| to_mark(&sent.id))
    {
        return Stand::ToMark {
            id: sent.id.clone(),
        };
    }
    match kanban_loop::look(lp, board, agents, now, timing, hold, sending) {
        Stand::Busy { id } if to_mark(&id) => Stand::ToMark { id },
        stand => stand,
    }
}

/// What the controller is told to start a private task: which, how, how to say it is done, and
/// what its file `text` says is to be done, so that it need not reach the file.
pub fn start_words(id: &str, title: &str, text: &str) -> String {
    let details = text[details_at(text)..].trim();
    let details = if details.is_empty() {
        String::new()
    } else {
        format!("下面是任务内容：\n\n{details}\n\n")
    };
    format!(
        "开始做 {id}（{title}）。照这个仓库自己的规矩做，你自己做，不用派人。\
         做完时可以在本机运行 paddock ctl task review {id}（有计划文件就加 --plan <路径>），\
         也可以在回复的最后写这两行：\n\
         Plan: <计划文件的路径>（没有就不写这行）\n\
         DONE {id}\n\n\
         {details}{}",
        kanban_loop::SIGNED
    )
}

/// The line that says when a task was made, and by whom, after the day: the user, on the board.
const MADE: &str = "用户在看板上新建。";
/// How the lines paddock writes for the dialog's fields begin.
const FIELDS: [&str; 8] = [
    "依赖：",
    "依赖:",
    "执行：",
    "执行:",
    "优先：",
    "优先:",
    "待用户：",
    "待用户:",
];

/// Where a private task's details begin in its file's `text`: after its title and the lines
/// paddock writes under it, whether or not they start with a section of their own.
fn details_at(text: &str) -> usize {
    let mut at = 0;
    for (n, raw) in text.split_inclusive('\n').enumerate() {
        let line = raw.trim_end();
        let title = n == 0 && line.starts_with("# ");
        let own = made_line(line).is_some() || FIELDS.iter().any(|field| line.starts_with(field));
        if !title && !own && !line.is_empty() {
            break;
        }
        at += raw.len();
        // A blank line after the creation date ends the header. Even a body beginning
        // with e.g. 待用户： is just text.
        if n >= 2 && line.is_empty() {
            break;
        }
    }
    at
}

/// The task the first `依赖：` line of `head` names.
fn depends(head: &str) -> Option<String> {
    let mut lines = head.lines();
    let id = lines.find_map(|line| {
        line.strip_prefix("依赖：")
            .or_else(|| line.strip_prefix("依赖:"))
    })?;
    Some(id.trim())
        .filter(|id| task_id(id).as_deref() == Some(*id))
        .map(str::to_owned)
}

/// The details a new private task starts with.
pub const BODY: &str = "## 要做的\n\n## 怎么算做完\n";

/// A private task file as the task dialog edits it; `None` when its first line is not
/// `# 任务：<title>`.
pub fn editable(text: &str) -> Option<Fields> {
    let (head, details) = text.split_at(details_at(text));
    Some(Fields {
        depends: depends(head),
        body: details.replace("\r\n", "\n"),
        ..kanban::editable(head)?
    })
}

/// The day and the maker in the line that says when a task was made (`2026-12-29，mesh/main 新建。`).
fn made_line(line: &str) -> Option<(&str, &str)> {
    let (date, by) = line.split_once('，')?;
    let day = date.bytes().all(|b| b.is_ascii_digit() || b == b'-');
    (day && by.ends_with("新建。")).then_some((date, by))
}

/// The day the task in `text` was made and by whom, as its file says.
fn made(text: &str) -> (&str, &str) {
    let mut lines = text[..details_at(text)].lines();
    lines.find_map(made_line).unwrap_or(("", MADE))
}

/// `text`, begun by [`kanban::new_head`] on `date`, saying it was made `by` whom it was.
fn made_by(text: &str, date: &str, by: &str) -> String {
    text.replacen(
        &format!("\n\n{date}，{MADE}"),
        &format!("\n\n{date}，{by}"),
        1,
    )
}

/// What paddock writes at the head of the file of a task of `fields`: a new one's on `date`, or
/// of the one `opened`, whose day and maker stay.
pub fn head(opened: Option<&str>, fields: &Fields, date: &str) -> String {
    let (date, by) = opened.map_or((date, MADE), made);
    let mut head = made_by(&kanban::new_head(fields, date), date, by);
    if let Some(text) = opened
        && let Some((_, line)) = kanban::asks_line(&text[..details_at(text)])
    {
        head.push_str(line);
        head.push('\n');
    }
    head
}

/// The ids of the private tasks in `folder`.
pub fn ids(folder: &Path) -> Vec<String> {
    let names = names(folder).unwrap_or_default();
    names.iter().filter_map(|name| task_id(name)).collect()
}

/// Keep the existing series and its zero padding. With no series, take the
/// initials of the repository name, or two letters of a single word.
pub fn next_id<'a>(name: &str, ids: impl Iterator<Item = &'a str>) -> String {
    let numbers = ids.filter_map(|id| {
        let at = id
            .find('-')
            .map_or_else(|| id.find(|c: char| c.is_ascii_digit()), |i| Some(i + 1))?;
        let (prefix, rest) = id.split_at(at);
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        Some((rest[..digits].parse::<u64>().ok()?, digits, prefix))
    });
    if let Some((number, width, prefix)) = numbers.max() {
        return format!("{prefix}{:0width$}", u128::from(number) + 1);
    }
    let mut words = name
        .split(|c: char| !c.is_ascii_alphabetic())
        .filter(|s| !s.is_empty());
    let first = words.next().unwrap_or("T");
    let mut prefix: String = words.filter_map(|word| word.chars().next()).collect();
    if prefix.is_empty() {
        prefix = first.chars().take(2).collect();
    } else {
        prefix.insert(0, first.as_bytes()[0] as char);
    }
    format!("{}-1", prefix.to_ascii_uppercase())
}

/// Writes a new private task into `folder`, as [`kanban::draft_text`] has it on `date`, named by
/// its id; refused for what is no id, no title, or an id that is there.
pub fn create(folder: &Path, id: &str, fields: &Fields, date: &str) -> Result<PathBuf, String> {
    create_by(folder, id, fields, date, MADE)
}

/// [`create`], saying in the file that it was made `by` someone else than the user on the board.
fn create_by(
    folder: &Path,
    id: &str,
    fields: &Fields,
    date: &str,
    by: &str,
) -> Result<PathBuf, String> {
    use std::io::Write;
    let id = id.trim();
    if task_id(id).as_deref() != Some(id) {
        return Err("Not a task ID: use the form GM-1".to_owned());
    }
    if fields.title.trim().is_empty() {
        return Err(NotChanged::NoTitle.to_string());
    }
    if ids(folder).iter().any(|there| there == id) {
        return Err(format!("{id} is already a task here"));
    }
    let failed = |error: std::io::Error| NotChanged::Write(error.to_string()).to_string();
    std::fs::create_dir_all(folder).map_err(failed)?;
    let path = folder.join(format!("{id}.md"));
    let text = made_by(&kanban::draft_text(fields, date), date, by);
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .map_err(failed)?;
    Ok(path)
}

/// Saves the task dialog's `fields` to the private task `file` in `folder`; refused when the file
/// is no longer the `opened` text.
pub fn save(folder: &Path, file: &str, opened: &str, fields: &Fields) -> Result<(), NotChanged> {
    if fields.title.trim().is_empty() {
        return Err(NotChanged::NoTitle);
    }
    let (date, by) = made(opened);
    let mut text = kanban::draft_text(fields, date);
    if let Some((_, line)) = kanban::asks_line(&opened[..details_at(opened)]) {
        text.insert_str(kanban::new_head(fields, date).len(), &format!("{line}\n"));
    }
    replace(folder, file, opened, &made_by(&text, date, by))
}

fn replace(folder: &Path, file: &str, opened: &str, text: &str) -> Result<(), NotChanged> {
    let path = folder.join(file);
    let failed = |error: std::io::Error| NotChanged::Write(error.to_string());
    if std::fs::read_to_string(&path).map_err(failed)? != opened {
        return Err(NotChanged::Stale(file.to_owned()));
    }
    std::fs::write(&path, text).map_err(failed)
}

/// Only change the waiting line, and only if the reason still matches the card.
pub fn set_ask(
    folder: &Path,
    file: &str,
    expected: Option<&str>,
    reason: Option<&str>,
) -> anyhow::Result<()> {
    let opened = std::fs::read_to_string(folder.join(file))?;
    let head = &opened[..details_at(&opened)];
    anyhow::ensure!(
        kanban::draft(file, head).asks.as_deref() == expected,
        "task changed"
    );
    let at = head.trim_end_matches(['\n', '\r']).len();
    let mut text = opened.clone();
    if let Some((range, _)) = kanban::asks_line(head) {
        let line = reason
            .map(|s| format!("待用户：{}\n", s.trim()))
            .unwrap_or_default();
        text.replace_range(range, &line);
    } else if let Some(reason) = reason {
        text.insert_str(at, &format!("\n待用户：{}", reason.trim()));
    }
    replace(folder, file, &opened, &text).map_err(|why| anyhow::anyhow!("{why}"))
}

/// Sets the priority of the private task `file` in `folder`.
pub fn set_priority(folder: &Path, file: &str, priority: Priority) -> Result<(), NotChanged> {
    let text = std::fs::read_to_string(folder.join(file))
        .map_err(|error| NotChanged::Write(error.to_string()))?;
    let fields = editable(&text).ok_or_else(|| NotChanged::Unnamed(file.to_owned()))?;
    save(folder, file, &text, &Fields { priority, ..fields })
}
