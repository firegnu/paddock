//! What the Overview shows (DESIGN §13 P5-216), worked out apart from drawing so it can be tested:
//! the sentence at its top, what the waiting agents ask, which controller each belongs to, and
//! what each has done in the last hours. It reads what the sidebars already have from corral, and
//! `corral history` for the hours before. Drawing, opening and closing are `window_overview.rs`'s.
use crate::{
    agents::{Panel, Status},
    attention,
    card::{Pick, short_time},
    corral::{Agent, Client, History, NoHistory, Role, Run, Segment, StartedBy},
    integrations, kanban,
    markdown::{self, Block as Said},
    quota::Limit,
    window::session_topic,
};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

/// How far back the timeline goes, in seconds.
pub const SPAN: f64 = 6.0 * 3600.0;
/// How far back the runs are read, for the picture there is without agents (P5-242).
pub const DAY: f64 = 24.0 * 3600.0;
/// The most runs that are bright stars in it, and how long one worked at the least, in seconds.
const STARS: usize = 12;
/// The most of them that are horses in it.
const HERD: usize = 7;
const LEAST_WORK: f64 = 60.0;
/// How long an agent stops at the least for a gap in its line, in seconds.
const PAUSE: f64 = 5.0 * 60.0;

/// How an agent is doing, the most urgent first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    Waiting,
    Error,
    /// At work, but nothing has come out of it for long.
    Quiet,
    Working,
    /// Idle, with a reply nobody has looked at.
    Reply,
    Idle,
}

/// What an agent counts as in the sentence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tally {
    NeedsYou,
    Working,
    Idle,
}

impl State {
    /// `status` as the cards show it, and whether it has an unread reply; none once it exited.
    pub fn of(status: Status, unread: bool) -> Option<State> {
        Some(match status {
            Status::Waiting => State::Waiting,
            Status::Error | Status::Failed => State::Error,
            Status::Stalled => State::Quiet,
            Status::Working | Status::Starting => State::Working,
            Status::Idle | Status::Unknown | Status::Paused if unread => State::Reply,
            Status::Idle | Status::Unknown | Status::Paused => State::Idle,
            Status::Exited => return None,
        })
    }

    pub fn tally(self) -> Tally {
        match self {
            State::Waiting | State::Error => Tally::NeedsYou,
            State::Quiet | State::Working => Tally::Working,
            State::Reply | State::Idle => Tally::Idle,
        }
    }

    pub fn color(self) -> Pick {
        match self {
            State::Waiting => |t| t.agents_yellow,
            State::Error => |t| t.agents_red,
            State::Quiet => |t| t.agent_stalled,
            State::Working => |t| t.agents_blue,
            State::Reply => |t| t.agents_purple,
            // Colours are for what goes on (P5-247).
            State::Idle => |t| t.agents_dim,
        }
    }
}

/// An agent by its machine (`None` for this Mac) and its full name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Who {
    pub machine: Option<String>,
    pub name: String,
}

/// A stretch of time in one state, `from` and `to` in seconds before now.
#[derive(Clone, Debug, PartialEq)]
pub struct Stretch {
    pub from: f64,
    pub to: f64,
    pub state: State,
    /// It is what the agent is doing now.
    pub now: bool,
}

/// An agent's line in the timeline.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lane {
    /// When it ran, from and to in seconds before now, the oldest first: more than once when it
    /// was started again under its name. None when nobody says since when it runs.
    pub runs: Vec<(f64, f64)>,
    /// When it worked or waited, the oldest first.
    pub stretches: Vec<Stretch>,
}

impl Lane {
    /// When it first ran, in seconds before now.
    pub fn began(&self) -> Option<f64> {
        self.runs.first().map(|(from, _)| *from)
    }
}

/// A task an agent has ended, on its controller's line.
#[derive(Clone, Debug, PartialEq)]
pub struct Done {
    /// The task's id; its agent's own name where another agent here is or was on the same task.
    pub id: String,
    pub from: f64,
    pub to: f64,
    pub stretches: Vec<Stretch>,
}

/// An agent's line.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub who: Who,
    pub state: State,
    /// The state in words.
    pub words: &'static str,
    /// For how long; empty when corral does not say.
    pub time: String,
    /// The program it is, by corral's name for it.
    pub kind: Option<String>,
    /// Its own name, without its repository's.
    pub name: String,
    /// Its `task` label.
    pub id: Option<String>,
    /// The task's title; empty when no task file gives one.
    pub title: String,
    /// What it is busy with, from its terminal's title.
    pub topic: Option<String>,
    /// The tool it runs, how its last reply opens, or what is the matter.
    pub now: String,
    pub file: Option<PathBuf>,
    pub lane: Lane,
}

/// A repository's controller, none when it has none, and the agents under it.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub name: String,
    pub lead: Option<Row>,
    /// The tasks ended under it, the oldest first.
    pub done: Vec<Done>,
    /// The last started first, so that the lines from the controller's do not cross.
    pub rows: Vec<Row>,
}

impl Block {
    /// What `row` under it goes by where there is room for one word: its task, or its own name
    /// when it has none or another agent here is on the same one.
    pub fn called<'a>(&self, row: &'a Row) -> &'a str {
        let same = self.rows.iter().filter(|other| other.id == row.id).count();
        row.id.as_deref().filter(|_| same < 2).unwrap_or(&row.name)
    }
}

/// Pictures waiting to be looked at (P5-221).
#[derive(Clone, Debug, PartialEq)]
pub struct Pictures {
    /// Where they are, which tells them from others.
    pub folder: PathBuf,
    /// `P5-219 in paddock`.
    pub label: String,
    /// Since when, in seconds.
    pub since: f64,
    pub line: String,
    /// How many there are, or what is the matter.
    pub small: String,
}

/// Someone waiting for the user.
#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    /// The agent; `None` when corral itself cannot be read, and for pictures.
    pub who: Option<Who>,
    /// The pictures to look at, by their folder, and the smaller words about them (P5-221).
    pub look: Option<(PathBuf, String)>,
    pub label: String,
    /// It stopped with an error, rather than waiting.
    pub error: bool,
    pub time: String,
    /// The questions, each with the answers offered; or the one line that says what it wants.
    pub asks: Vec<(String, Vec<String>)>,
    /// The command to approve, or what went wrong.
    pub code: Option<String>,
    /// corral cut what it asks short.
    pub cut: bool,
}

/// Another machine's agents.
#[derive(Clone, Debug, PartialEq)]
pub struct Machine {
    pub label: String,
    pub rows: Vec<Row>,
}

/// How it all goes, in a sentence: its pieces, those that count in their state's colour; and a
/// smaller line under it, empty when there is nothing to add.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sentence {
    pub pieces: Vec<(String, Option<State>)>,
    pub under: String,
    /// `under` for where those waiting and how many are idle stand beside it anyway: the menu
    /// bar's panel (P5-217). Empty when nothing is left of it.
    pub brief: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub sentence: Sentence,
    pub asks: Vec<Ask>,
    pub blocks: Vec<Block>,
    pub machines: Vec<Machine>,
    /// What is left of the agents' limits on this Mac, which the window puts in (P5-224).
    pub limits: Vec<Limit>,
}

impl Page {
    /// Every agent once, from the top down.
    pub fn rows(&self) -> impl Iterator<Item = &Row> {
        let here = self
            .blocks
            .iter()
            .flat_map(|b| b.lead.iter().chain(&b.rows));
        here.chain(self.machines.iter().flat_map(|machine| &machine.rows))
    }

    /// Whether there is nobody and nothing to show, so that there is a picture instead (P5-242);
    /// `read` once this Mac's agents have been read and can be.
    pub fn empty(&self, read: bool) -> bool {
        read && self.asks.is_empty() && self.rows().next().is_none()
    }

    /// The agent after `from`, or before it: round from the last to the first, and from the edge
    /// when `from` is nobody here.
    pub fn next(&self, from: Option<&Who>, down: bool) -> Option<&Who> {
        let rows: Vec<&Who> = self.rows().map(|row| &row.who).collect();
        let last = rows.len().checked_sub(1)?;
        let at = from.and_then(|from| rows.iter().position(|who| *who == from));
        let next = match (at, down) {
            (None, true) => 0,
            (None, false) => last,
            (Some(at), true) => (at + 1) % rows.len(),
            (Some(at), false) => at.checked_sub(1).unwrap_or(last),
        };
        Some(rows[next])
    }
}

/// Another machine as its sidebar has it.
pub struct Away<'a> {
    pub name: &'a str,
    pub label: String,
    pub panel: &'a Panel,
    pub past: Option<&'a Past>,
}

/// What a machine's agents have done, as read from its corral.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Past {
    pub history: History,
    /// How far that machine's clock is ahead of this one's, in seconds.
    pub ahead: f64,
    /// The main worktrees of the directories of those that have ended, where one is still there.
    pub places: HashMap<String, PathBuf>,
    /// What worked in the last day, further back than `history` goes (P5-242).
    pub worked: Vec<Worked>,
}

/// A run that worked in the last day.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Worked {
    /// Tells the run from every other one for good: its instance.
    pub id: String,
    pub kind: Option<String>,
    /// When it began, and when it last stopped working, by the clock there.
    pub began: f64,
    pub stopped: f64,
    /// How long it worked in all, in seconds.
    pub long: f64,
    /// Started only to try something, and the voice hub.
    test: bool,
    hub: bool,
}

/// `run` by what it did in the last day before `now`, the time there; none when it did not work.
fn worked_in(run: &Run, now: f64) -> Option<Worked> {
    let since = now - DAY;
    let mut long = 0.0;
    let mut stopped = f64::NEG_INFINITY;
    for segment in run.segments.iter().filter(|s| s.state == "working") {
        // Read before it ended: as far as it was seen to work.
        let end = segment.end.or(run.ended).unwrap_or(now).min(now);
        if end > since {
            long += (end - segment.start.max(since)).max(0.0);
            stopped = stopped.max(end);
        }
    }
    let began = run.started.or(run.segments.first().map(|s| s.start))?;
    let label = |key: &str| run.labels.get(key).and_then(|value| value.as_str());
    (long > 0.0).then(|| Worked {
        id: match &run.instance {
            Some(instance) => instance.clone(),
            None => format!("{} {began}", run.name),
        },
        kind: run.kind.clone(),
        began,
        stopped,
        long,
        test: label("role") == Some("test"),
        hub: label("voice") == Some("hub"),
    })
}

/// What the picture tells of the last day (P5-242).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Quiet {
    /// For how long nobody has worked, in seconds: [`DAY`] when nobody has in that time, `None`
    /// when no history was read.
    pub ago: Option<f64>,
    /// The runs that are bright stars, the first begun first.
    pub stars: Vec<Worked>,
}

/// The `most` of `runs` that worked longest, the first begun first.
fn pick(mut runs: Vec<&Worked>, most: usize) -> Vec<&Worked> {
    runs.sort_by(|a, b| b.long.total_cmp(&a.long).then_with(|| a.id.cmp(&b.id)));
    runs.truncate(most);
    runs.sort_by(|a, b| a.began.total_cmp(&b.began).then_with(|| a.id.cmp(&b.id)));
    runs
}

impl Quiet {
    /// The runs that are horses in it (P5-256), the first begun first; without any, one that is
    /// nobody's.
    pub fn herd(&self) -> Vec<Option<&Worked>> {
        let herd = pick(self.stars.iter().collect(), HERD);
        match herd.is_empty() {
            true => vec![None],
            false => herd.into_iter().map(Some).collect(),
        }
    }
}

/// The last day by what each machine's agents did, each with whether its voice hub is kept off the
/// page, which then does not count here either.
pub fn quiet<'a>(pasts: impl Iterator<Item = (&'a Past, bool)>, now: f64) -> Quiet {
    let mut ago = None;
    let mut stars: Vec<&Worked> = Vec::new();
    for (past, tucked) in pasts {
        let ago = ago.get_or_insert(DAY);
        for run in past.worked.iter().filter(|run| !(tucked && run.hub)) {
            *ago = (now + past.ahead - run.stopped).clamp(0.0, *ago);
            if run.long >= LEAST_WORK && !run.test {
                stars.push(run);
            }
        }
    }
    Quiet {
        ago,
        stars: pick(stars, STARS).into_iter().cloned().collect(),
    }
}

impl Past {
    /// What `history` tells, read for the last day. The timeline goes by its own hours alone, as
    /// corral tells of them when asked for no more.
    pub fn new(mut history: History) -> Past {
        let now = history.now;
        let worked = history.agents.iter().filter_map(|run| worked_in(run, now));
        let worked = worked.collect();
        let recent = |end: Option<f64>| end.unwrap_or(now) > now - SPAN;
        history.agents.retain_mut(|run| {
            if run.segments.is_empty() {
                return recent(run.ended);
            }
            run.segments.retain(|segment| recent(segment.end));
            !run.segments.is_empty()
        });
        Past {
            history,
            worked,
            ..Past::default()
        }
    }

    /// Reads the last day from `client`'s corral; blocks, so off the UI thread.
    pub fn read(client: &Client) -> Result<Past, NoHistory> {
        let clock = crate::sidebar::now;
        let read = client.history(clock() - DAY, &AtomicBool::new(false))?;
        let ahead = read.now - clock();
        let past = Past::new(read);
        let ended = past.history.agents.iter().filter(|run| run.ended.is_some());
        let places = ended
            .filter(|_| client.remote.is_none())
            .filter_map(|run| {
                let cwd = run.cwd.as_ref()?;
                Some((cwd.clone(), main_worktree(Path::new(cwd))?))
            })
            .collect();
        Ok(Past {
            ahead,
            places,
            ..past
        })
    }
}

/// The main worktree of the repository `directory` is in, by Git's own files.
pub(crate) fn main_worktree(directory: &Path) -> Option<PathBuf> {
    let directory = directory.canonicalize().ok()?;
    let (at, git) = directory
        .ancestors()
        .map(|at| (at, at.join(".git")))
        .find(|(_, git)| git.exists())?;
    if git.is_dir() {
        return Some(at.to_owned());
    }
    // A linked worktree's says where its own part is: `<main>/.git/worktrees/<name>`.
    let text = std::fs::read_to_string(git).ok()?;
    let own = at.join(text.strip_prefix("gitdir:")?.trim());
    let held = own.parent().filter(|at| at.ends_with(".git/worktrees"))?;
    let main = held.parent()?.parent()?;
    main.canonicalize().ok()
}

/// A task file: its title and where it is.
#[derive(Clone, Debug, PartialEq)]
pub struct TaskFile {
    pub title: String,
    pub path: PathBuf,
}

/// Tasks by the main worktree whose files are looked through and their id.
pub type Wanted = BTreeSet<(PathBuf, String)>;
pub type Files = HashMap<(PathBuf, String), TaskFile>;

fn controllers(panel: &Panel) -> impl Iterator<Item = &Agent> {
    panel.agents.iter().filter(|a| is_controller(a))
}

/// The controller that started an agent, if it is one now: whatever repository either is in and
/// whether it has been started again since.
fn starter<'a>(panel: &'a Panel, by: Option<&StartedBy>) -> Option<&'a Agent> {
    let by = by?;
    controllers(panel).find(|a| a.name == by.name)
}

/// The controller `agent` belongs to: the one that started it; else the controller of its
/// repository. None for a controller itself and where there is none.
pub fn owner<'a>(panel: &'a Panel, agent: &Agent) -> Option<&'a Agent> {
    if is_controller(agent) {
        return None;
    }
    starter(panel, agent.started_by.as_ref()).or_else(|| {
        let repository = panel.repository(agent);
        controllers(panel)
            .filter(|a| match (repository, panel.repository(a)) {
                (Some(own), Some(its)) => own == its,
                // Git has not told of one of them: by the group both are listed in.
                _ => panel.group(agent) == panel.group(a),
            })
            .min_by(|a, b| a.name.cmp(&b.name))
    })
}

/// [`owner`] of a run that has ended: nobody's when its repository cannot be told any more.
fn owner_of_ended<'a>(panel: &'a Panel, run: &Run, past: &Past) -> Option<&'a Agent> {
    starter(panel, run.started_by.as_ref()).or_else(|| {
        let place = past.places.get(run.cwd.as_ref()?)?;
        controllers(panel)
            .filter(|a| panel.repository(a) == Some(place))
            .min_by(|a, b| a.name.cmp(&b.name))
    })
}

fn is_controller(agent: &Agent) -> bool {
    agent.role() == Some(Role::Controller)
}

fn task(labels: &serde_json::Map<String, serde_json::Value>) -> Option<&str> {
    let id = labels.get("task")?.as_str()?.trim();
    (!id.is_empty()).then_some(id)
}

/// Where the task file of `agent` can be: its own repository, then its controller's.
fn places<'a>(panel: &'a Panel, agent: &Agent) -> impl Iterator<Item = &'a Path> {
    let own = panel.repository(agent);
    let its = owner(panel, agent).and_then(|a| panel.repository(a));
    own.into_iter().chain(its)
}

/// The task files this Mac's agents are labelled with.
pub fn wanted(panel: &Panel) -> Wanted {
    let mut wanted = Wanted::new();
    for agent in panel.agents.iter().filter(|a| panel.listed(a)) {
        if let Some(id) = task(&agent.labels) {
            for place in places(panel, agent) {
                wanted.insert((place.to_owned(), id.to_owned()));
            }
        }
    }
    wanted
}

/// Reads the titles of `wanted`; blocks, so off the UI thread.
pub fn read_files(wanted: &Wanted) -> Files {
    let mut files = Files::new();
    let mut listed: HashMap<&Path, Vec<String>> = HashMap::new();
    for (repository, id) in wanted {
        let directory = repository.join(kanban::TASKS);
        let names = listed.entry(repository).or_insert_with(|| {
            let entries = std::fs::read_dir(&directory).into_iter().flatten();
            let mut names: Vec<String> = entries
                .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
                .filter(|name| name.ends_with(".md"))
                .collect();
            names.sort();
            names
        });
        let Some(name) = names
            .iter()
            .find(|name| kanban::task_id(name).as_deref() == Some(id))
        else {
            continue;
        };
        let path = directory.join(name);
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        if let Some(task) = kanban::parse(name, &text) {
            let title = plain_title(&task.title, id);
            files.insert((repository.clone(), id.clone()), TaskFile { title, path });
        }
    }
    files
}

/// `title` without code marks and without the task's `id` in brackets at its end, which stands
/// before it anyway.
fn plain_title(title: &str, id: &str) -> String {
    let title = title.replace('`', "");
    let title = title.trim();
    [format!("（{id}）"), format!("({id})")]
        .iter()
        .find_map(|end| title.strip_suffix(end.as_str()))
        .unwrap_or(title)
        .trim_end()
        .to_owned()
}

/// What `agent` says it is busy with; none when its title only names its program or directory.
fn topic(panel: &Panel, agent: &Agent) -> Option<String> {
    let topic = session_topic(agent.title.as_deref()?)?;
    let topic = topic.strip_prefix("π - ").unwrap_or(&topic).trim();
    let kind = agent.kind.as_deref().unwrap_or_default();
    let directory = agent.cwd.as_deref().map(Path::new);
    let directory = directory.and_then(|cwd| cwd.file_name()?.to_str());
    let program = integrations::name(kind);
    let plain = [kind, &program, "π", panel.group(agent)];
    let names_only = plain
        .into_iter()
        .chain(directory)
        .any(|name| name.to_lowercase() == topic.to_lowercase());
    (!topic.is_empty() && !names_only).then(|| topic.to_owned())
}

/// When what `agent` shows as `status` began.
fn since(agent: &Agent, status: Status) -> Option<f64> {
    match status {
        Status::Working => agent.turn_started,
        Status::Stalled => agent.last_output,
        Status::Starting => agent.started,
        Status::Paused => agent.paused_at,
        _ => agent.state_started,
    }
}

/// `name` without the prefix that only repeats its `repository`.
fn short<'a>(name: &'a str, repository: &str) -> &'a str {
    name.strip_prefix(repository)
        .and_then(|rest| rest.strip_prefix('/'))
        .unwrap_or(name)
}

const ERROR: &str = "Stopped with an error";
const COMMAND: &str = "Wants to run a command";
const INPUT: &str = "Waiting for input";
const UNREAD: &str = "Can’t read the agents";

/// What a waiting `agent` asks, each question with the answers it offers.
fn questions(agent: &Agent) -> Vec<(String, Vec<String>)> {
    let items = agent.questions.iter().flat_map(|q| &q.items);
    let asked: Vec<_> = items
        .map(|item| {
            let text = [&item.question, &item.header]
                .into_iter()
                .find(|text| !text.trim().is_empty())
                .map_or(INPUT, |text| text.trim());
            let options = item.options.iter().map(|option| option.label.clone());
            (text.to_owned(), options.collect())
        })
        .collect();
    if !asked.is_empty() {
        return asked;
    }
    let line = if agent.command.is_some() {
        COMMAND
    } else {
        INPUT
    };
    vec![(line.to_owned(), Vec::new())]
}

/// Whether corral cut what a waiting `agent` asks short.
fn cut(agent: &Agent) -> bool {
    agent.command.as_ref().is_some_and(|c| c.truncated)
        || agent.questions.as_ref().is_some_and(|q| q.truncated)
}

/// What a waiting agent asks, for the Inbox (P5-222).
#[derive(Clone, PartialEq)]
pub struct Asked {
    /// The questions, each with the answers offered; or the one line that says what it wants.
    pub asks: Vec<(String, Vec<String>)>,
    /// The command to approve.
    pub code: Option<String>,
    /// corral cut it short.
    pub cut: bool,
    /// All of it in one line: the first question, or the command.
    pub line: String,
}

/// What `agent` asks while it waits; none when corral gives neither questions nor a command.
pub fn asked(agent: &Agent) -> Option<Asked> {
    let one_line = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let command = agent.command.as_ref();
    let command = command.filter(|command| !command.text.trim().is_empty());
    let asks = questions(agent);
    let line = if agent
        .questions
        .as_ref()
        .is_some_and(|q| !q.items.is_empty())
    {
        one_line(&asks[0].0)
    } else {
        let command = command?;
        let more = if command.truncated { "…" } else { "" };
        format!("Wants to run {}{more}", one_line(&command.text))
    };
    Some(Asked {
        asks,
        code: command.map(|command| command.text.clone()),
        cut: cut(agent),
        line,
    })
}

/// The first `most` lines of a command, and how many more there are: all of it is in the pane.
pub fn command_lines(code: &str, most: usize) -> (Vec<&str>, usize) {
    let mut lines: Vec<&str> = code.trim().lines().collect();
    let more = lines.len().saturating_sub(most);
    lines.truncate(most);
    (lines, more)
}

/// How a reply opens, without its Markdown marks and code: enough for two lines.
fn opening(reply: &str) -> String {
    const ENOUGH: usize = 280;
    let start: String = reply.chars().take(4 * ENOUGH).collect();
    let mut opening = String::new();
    for said in markdown::blocks(&start) {
        let (Said::Heading(_, spans) | Said::Paragraph(spans) | Said::Item { spans, .. }) = said
        else {
            continue;
        };
        if opening.chars().count() > ENOUGH {
            break;
        }
        for word in spans.iter().flat_map(|span| span.text.split_inclusive(' ')) {
            opening.push_str(word);
        }
        opening.push(' ');
    }
    opening.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What heads a block: the repository, by its name and its main worktree, and the controller.
type Head<'a> = (&'a str, Option<&'a Path>, Option<&'a str>);

/// The state a segment of history shows as; none for one that is only the thin line.
fn past_state(segment: &Segment) -> Option<State> {
    match segment.state.as_str() {
        "starting" | "working" | "exiting" => Some(State::Working),
        "blocked" => Some(State::Waiting),
        _ => None,
    }
}

/// When a run worked or waited, as far as `until`, where one still going on is taken to end;
/// `now` the time there. A pause shorter than [`PAUSE`] does not break what goes on.
fn stretches(segments: &[Segment], until: f64, now: f64) -> Vec<Stretch> {
    let mut stretches: Vec<Stretch> = Vec::new();
    let mut last_end = f64::NEG_INFINITY;
    for segment in segments {
        let end = segment.end.unwrap_or(until).min(until);
        let Some(state) = past_state(segment).filter(|_| end > segment.start) else {
            continue;
        };
        let to = (now - end).max(0.0);
        match stretches.last_mut() {
            Some(last) if last.state == state && segment.start - last_end < PAUSE => last.to = to,
            _ => stretches.push(Stretch {
                from: now - segment.start,
                to,
                state,
                now: false,
            }),
        }
        last_end = end;
    }
    stretches.retain(|stretch| stretch.to < SPAN);
    stretches
}

/// The agents of `panel` that run, a tucked voice hub left out, and how each is doing.
fn running(panel: &Panel, now: f64) -> impl Iterator<Item = (&Agent, State)> {
    let agents = panel.agents.iter().filter(|a| panel.listed(a));
    agents.filter_map(move |a| {
        let status = panel.shown(a, now);
        Some((a, State::of(status, panel.unread.contains(&a.name))?))
    })
}

/// How many of `panel`'s agents wait for the user or are in error, as the page counts them.
pub fn needs_you(panel: &Panel, now: f64) -> usize {
    running(panel, now)
        .filter(|(_, state)| state.tally() == Tally::NeedsYou)
        .count()
}

/// A machine's agents as the page reads them.
struct Source<'a> {
    machine: Option<&'a str>,
    panel: &'a Panel,
    past: Option<&'a Past>,
    files: &'a Files,
    now: f64,
}

impl Source<'_> {
    fn who(&self, agent: &Agent) -> Who {
        Who {
            machine: self.machine.map(str::to_owned),
            name: agent.name.clone(),
        }
    }

    fn agents(&self) -> impl Iterator<Item = (&Agent, State)> {
        running(self.panel, self.now)
    }

    fn age(&self, agent: &Agent) -> Option<f64> {
        since(agent, self.panel.shown(agent, self.now)).map(|at| (self.now - at).max(0.0))
    }

    fn time(&self, agent: &Agent) -> String {
        self.age(agent)
            .map_or_else(String::new, |age| short_time(Some(age)))
    }

    /// `agent`'s line in the timeline. What it does now is by its status, whatever the history's
    /// last segment says; what the history does not tell is left out.
    fn lane(&self, agent: &Agent, state: State) -> Lane {
        let now = self.now + self.past.map_or(0.0, |past| past.ahead);
        let named = self.past.into_iter().flat_map(|past| {
            let runs = past.history.agents.iter();
            runs.filter(|run| run.name == agent.name)
        });
        let (current, before): (Vec<&Run>, Vec<&Run>) =
            named.partition(|run| run.instance == agent.instance);
        let current = current.first();
        // Since when it does what it does now.
        let since = match self.panel.shown(agent, self.now) {
            Status::Paused => agent.paused_at,
            _ => agent
                .state_started
                .or_else(|| Some(current?.segments.last()?.start)),
        };
        let started = agent.started.or_else(|| current?.started);
        let mut lane = Lane::default();
        for run in before {
            let read = self.past.map_or(now, |past| past.history.now);
            // Read before it ended: as far as it was seen to run.
            let ended = run.ended.unwrap_or(read);
            if now - ended < SPAN {
                let from = run.started.unwrap_or(ended);
                lane.runs.push((now - from, (now - ended).max(0.0)));
                lane.stretches.extend(stretches(&run.segments, ended, now));
            }
        }
        lane.runs
            .extend(started.map(|at| ((now - at).max(0.0), 0.0)));
        if let Some(run) = current {
            let until = since.unwrap_or(now);
            lane.stretches.extend(stretches(&run.segments, until, now));
        }
        if let Some(since) = since.filter(|_| state.tally() != Tally::Idle) {
            lane.stretches.push(Stretch {
                from: (now - since).max(0.0),
                to: 0.0,
                state,
                now: true,
            });
        }
        lane.runs.sort_by(|a, b| b.0.total_cmp(&a.0));
        lane.stretches.sort_by(|a, b| b.from.total_cmp(&a.from));
        lane
    }

    /// The tasks that ended in the last hours, each with its agent's own name, by the controller
    /// each belonged to, the oldest first. Another machine's have no controller's line to be on.
    fn done(&self) -> HashMap<&str, Vec<(String, Done)>> {
        let mut done: HashMap<&str, Vec<(String, Done)>> = HashMap::new();
        let Some(past) = self.past.filter(|_| self.machine.is_none()) else {
            return done;
        };
        let now = self.now + past.ahead;
        let running: HashSet<&str> = self.agents().map(|(a, _)| a.name.as_str()).collect();
        for run in &past.history.agents {
            let (Some(ended), Some(id)) = (run.ended, task(&run.labels)) else {
                continue;
            };
            // One started again under its name has its earlier runs on its own line.
            if running.contains(run.name.as_str()) || now - ended >= SPAN {
                continue;
            }
            let Some(lead) = owner_of_ended(self.panel, run, past) else {
                continue;
            };
            let name = short(&run.name, self.panel.group(lead)).to_owned();
            let task = Done {
                id: id.to_owned(),
                from: now - run.started.unwrap_or(ended),
                to: (now - ended).max(0.0),
                stretches: stretches(&run.segments, ended, now),
            };
            done.entry(&lead.name).or_default().push((name, task));
        }
        for done in done.values_mut() {
            done.sort_by(|(_, a), (_, b)| b.from.total_cmp(&a.from));
        }
        done
    }

    /// `agent` as listed under `repository`.
    fn row(&self, agent: &Agent, state: State, repository: &str) -> Row {
        let status = self.panel.shown(agent, self.now);
        let words = match (state, status) {
            (State::Waiting, _) => "Needs you",
            (State::Error, _) => "Error",
            (State::Quiet, _) => "No output",
            (State::Reply, _) => "New reply",
            (_, Status::Starting) => "Starting",
            (State::Working, _) => "Working",
            (_, Status::Paused) => "Paused",
            (_, Status::Unknown) => "Unknown",
            (State::Idle, _) => "Idle",
        };
        let time = self.time(agent);
        let said = || {
            let said = self.panel.said(agent, self.now);
            said.map(|said| opening(&said.reply.text))
                .filter(|line| !line.is_empty())
        };
        let now = match state {
            State::Waiting => questions(agent).remove(0).0,
            State::Error => attention::problem(agent).unwrap_or_else(|| ERROR.into()),
            State::Quiet if time.is_empty() => "No output".into(),
            State::Quiet => format!("No output for {time}"),
            State::Working => agent
                .last_tool
                .clone()
                .or_else(said)
                .unwrap_or_else(|| words.into()),
            State::Reply | State::Idle => match status {
                Status::Paused => words.into(),
                _ => said().unwrap_or_else(|| "No reply yet".into()),
            },
        };
        let id = task(&agent.labels);
        let file = id.and_then(|id| {
            places(self.panel, agent).find_map(|place| self.files.get(&(place.into(), id.into())))
        });
        Row {
            who: self.who(agent),
            state,
            words,
            time,
            kind: agent.kind.clone(),
            name: short(&agent.name, repository).to_owned(),
            id: id.map(str::to_owned),
            title: file.map(|file| file.title.clone()).unwrap_or_default(),
            topic: topic(self.panel, agent),
            now,
            file: file.map(|file| file.path.clone()),
            lane: self.lane(agent, state),
        }
    }

    /// The agents waiting or in error, each with for how long, called what `label` says.
    fn asks(&self, label: impl Fn(&Agent) -> String) -> Vec<(f64, Ask)> {
        self.agents()
            .filter(|(_, state)| state.tally() == Tally::NeedsYou)
            .map(|(agent, state)| {
                let error = state == State::Error;
                let failed = self.panel.shown(agent, self.now) == Status::Failed;
                let command = agent.command.as_ref().filter(|_| !error);
                let ask = Ask {
                    who: Some(self.who(agent)),
                    look: None,
                    label: label(agent),
                    error,
                    time: self.time(agent),
                    asks: if failed {
                        vec![(agent.failure_reason().into(), Vec::new())]
                    } else if error {
                        vec![(ERROR.into(), Vec::new())]
                    } else {
                        questions(agent)
                    },
                    code: if failed {
                        agent.failure_message()
                    } else if error {
                        attention::problem(agent)
                    } else {
                        command.map(|command| command.text.clone())
                    },
                    cut: !error && cut(agent),
                };
                (self.age(agent).unwrap_or(0.0), ask)
            })
            .collect()
    }

    /// The agents as the sentence counts them, each by the name `name` gives.
    fn count(&self, name: impl Fn(&Agent) -> String) -> Vec<Counted> {
        self.agents()
            .map(|(agent, state)| Counted {
                state,
                age: self.age(agent),
                name: name(agent),
            })
            .collect()
    }

    /// The blocks, by name whatever goes on in them.
    fn blocks(&self) -> Vec<Block> {
        // By the controller at the head, or by the repository where there is none.
        let mut held: BTreeMap<Head, Vec<(&Agent, State)>> = BTreeMap::new();
        for (agent, state) in self.agents() {
            let lead = match is_controller(agent) {
                true => Some(agent),
                false => owner(self.panel, agent).filter(|lead| self.runs(lead)),
            };
            let at = lead.unwrap_or(agent);
            let key = (
                self.panel.group(at),
                self.panel.repository(at),
                lead.map(|lead| lead.name.as_str()),
            );
            held.entry(key).or_default().push((agent, state));
        }
        let mut leads: HashMap<&str, usize> = HashMap::new();
        for (group, _, lead) in held.keys() {
            *leads.entry(group).or_default() += usize::from(lead.is_some());
        }
        let mut done = self.done();
        let block = |((group, _, lead), agents): (&Head, &Vec<(&Agent, State)>)| {
            let name = match lead {
                Some(lead) if leads[group] > 1 => format!("{group} · {}", short(lead, group)),
                _ => (*group).to_owned(),
            };
            let (heads, mut rows): (Vec<Row>, Vec<Row>) = agents
                .iter()
                .map(|(agent, state)| self.row(agent, *state, group))
                .partition(|row| Some(row.who.name.as_str()) == *lead);
            newest_first(&mut rows);
            let done = lead.and_then(|lead| done.remove(lead)).unwrap_or_default();
            let mut on: HashMap<String, usize> = HashMap::new();
            let ended = done.iter().map(|(_, done)| &done.id);
            for id in ended.chain(rows.iter().filter_map(|row| row.id.as_ref())) {
                *on.entry(id.clone()).or_default() += 1;
            }
            let done = done.into_iter().map(|(name, done)| match on[&done.id] {
                1 => done,
                _ => Done { id: name, ..done },
            });
            Block {
                name,
                lead: heads.into_iter().next(),
                done: done.collect(),
                rows,
            }
        };
        held.iter().map(block).collect()
    }

    /// Whether `agent` is among those shown.
    fn runs(&self, agent: &Agent) -> bool {
        self.agents().any(|(a, _)| a.name == agent.name)
    }
}

/// The last started first, one that nobody says of last.
fn newest_first(rows: &mut [Row]) {
    let began = |row: &Row| row.lane.began().unwrap_or(f64::INFINITY);
    rows.sort_by(|a, b| {
        let by_start = began(a).total_cmp(&began(b));
        by_start.then_with(|| a.who.name.cmp(&b.who.name))
    });
}

/// `count` in words, up to twelve.
fn number(count: usize) -> String {
    const WORDS: [&str; 13] = [
        "No one", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Ten",
        "Eleven", "Twelve",
    ];
    WORDS
        .get(count)
        .map_or_else(|| count.to_string(), |word| (*word).to_owned())
}

/// How long in words: `4 minutes`.
pub(crate) fn long_time(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    let (count, unit) = match s {
        0..60 => (s, "second"),
        60..3600 => (s / 60, "minute"),
        3600..172_800 => (s / 3600, "hour"),
        _ => (s / 86400, "day"),
    };
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} {unit}{plural}")
}

/// An agent as the sentence counts it: its state, for how long, and its name.
struct Counted {
    state: State,
    age: Option<f64>,
    name: String,
}

/// How `all` are doing; `unread` when corral could not be read, which is never all quiet.
fn sentence(all: &[Counted], unread: bool) -> Sentence {
    let of = |tally: Tally| all.iter().filter(move |one| one.state.tally() == tally);
    let (needs, working) = (of(Tally::NeedsYou).count(), of(Tally::Working).count());
    let idle = of(Tally::Idle).count();
    let be = |count: usize| if count > 1 { "are" } else { "is" };
    let mut pieces = Vec::new();
    if of(Tally::NeedsYou).any(|one| one.state == State::Waiting) {
        pieces.push((number(needs), Some(State::Waiting)));
        let need = if needs > 1 { "need" } else { "needs" };
        pieces.push((format!(" {need} you."), None));
    } else if needs > 0 {
        pieces.push((number(needs), Some(State::Error)));
        pieces.push((" stopped with an error.".into(), None));
    }
    if working > 0 {
        if needs > 0 {
            pieces.push((" ".into(), None));
        }
        pieces.push((number(working), Some(State::Working)));
        pieces.push((format!(" {} working.", be(working)), None));
    }
    if pieces.is_empty() {
        pieces.push(match unread {
            true => (format!("{UNREAD}."), Some(State::Error)),
            false => ("All quiet.".into(), None),
        });
    }
    let last = of(Tally::Idle)
        .filter_map(|one| Some((one.age?, &one.name)))
        .min_by(|(a, _), (b, _)| a.total_cmp(b));
    // What the line under it says apart from `brief`, before it.
    let nothing = String::new;
    let (first, brief): (String, String) = if needs > 0 {
        let ages = of(Tally::NeedsYou).filter_map(|one| one.age);
        let longest = ages.max_by(f64::total_cmp).map_or_else(String::new, |age| {
            format!("The longest has waited {}. ", long_time(age))
        });
        let idle = format!("{longest}{} {} idle.", number(idle), be(idle));
        (idle, nothing())
    } else if working > 0 {
        (nothing(), "No one is waiting for you.".into())
    } else if unread {
        (nothing(), "Trying again by itself.".into())
    } else {
        match (all.len(), last) {
            (0, _) => (nothing(), "No agents are running.".into()),
            (1, Some((age, _))) => {
                let stopped = format!("One agent, idle. It stopped {} ago.", long_time(age));
                (nothing(), stopped)
            }
            (1, None) => (nothing(), "One agent, idle.".into()),
            (count, Some((age, name))) => (
                format!("{} agents, all idle. ", number(count)),
                format!("{name} was the last to stop, {} ago.", long_time(age)),
            ),
            (count, None) => (nothing(), format!("{} agents, all idle.", number(count))),
        }
    };
    Sentence {
        pieces,
        under: format!("{first}{brief}"),
        brief,
    }
}

/// The Overview of this Mac (`here`, why its corral could not be read, and what its agents have
/// done) and the machines `away`.
pub fn page(
    here: &Panel,
    error: Option<&str>,
    past: Option<&Past>,
    away: &[Away],
    files: &Files,
    now: f64,
) -> Page {
    page_with(here, error, past, away, files, &[], now)
}

/// [`page`], and the `pictures` waiting to be looked at among those waiting: listed, and counted in
/// the sentence (P5-221).
pub fn page_with(
    here: &Panel,
    error: Option<&str>,
    past: Option<&Past>,
    away: &[Away],
    files: &Files,
    pictures: &[Pictures],
    now: f64,
) -> Page {
    let none = Files::new();
    let local = Source {
        machine: None,
        panel: here,
        past,
        files,
        now,
    };
    let blocks = local.blocks();
    // What each is called by itself, and in a line that says where it is.
    let mut names: HashMap<&str, (String, String)> = HashMap::new();
    for block in &blocks {
        if let Some(row) = &block.lead {
            names.insert(&row.who.name, (block.name.clone(), block.name.clone()));
        }
        for row in &block.rows {
            let name = block.called(row);
            let there = format!("{name} in {}", block.name);
            names.insert(&row.who.name, (name.to_owned(), there));
        }
    }
    let called = |agent: &Agent| names[agent.name.as_str()].clone();
    let mut asks = local.asks(|agent| called(agent).1);
    let mut all = local.count(|agent| called(agent).0);
    let mut machines = Vec::new();
    for machine in away {
        let source = Source {
            machine: Some(machine.name),
            panel: machine.panel,
            past: machine.past,
            files: &none,
            now,
        };
        // Whole names: no block says whose they are.
        all.extend(source.count(|agent| agent.name.clone()));
        asks.extend(source.asks(|agent| format!("{} on {}", agent.name, machine.label)));
        let mut rows: Vec<Row> = source
            .agents()
            .map(|(agent, state)| source.row(agent, state, ""))
            .collect();
        newest_first(&mut rows);
        if !rows.is_empty() {
            machines.push(Machine {
                label: machine.label.clone(),
                rows,
            });
        }
    }
    for look in pictures {
        let age = (now - look.since).max(0.0);
        all.push(Counted {
            state: State::Waiting,
            age: Some(age),
            name: look.label.clone(),
        });
        let ask = Ask {
            who: None,
            look: Some((look.folder.clone(), look.small.clone())),
            label: look.label.clone(),
            error: false,
            time: short_time(Some(age)),
            asks: vec![(look.line.clone(), Vec::new())],
            code: None,
            cut: false,
        };
        asks.push((age, ask));
    }
    asks.sort_by(|(a, _), (b, _)| b.total_cmp(a));
    let unread = error.map(|error| Ask {
        who: None,
        look: None,
        label: "corral".into(),
        error: true,
        time: String::new(),
        asks: vec![(UNREAD.into(), Vec::new())],
        code: Some(error.to_owned()),
        cut: false,
    });
    Page {
        sentence: sentence(&all, error.is_some()),
        asks: unread
            .into_iter()
            .chain(asks.into_iter().map(|(_, ask)| ask))
            .collect(),
        blocks,
        machines,
        limits: Vec::new(),
    }
}
