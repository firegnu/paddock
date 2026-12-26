//! What the Overview shows (DESIGN §13 P5-216), worked out apart from drawing so it can be tested:
//! how every agent is doing, what the waiting ones ask, which controller each belongs to, and which
//! repositories have nothing going on. It reads what the sidebars already have from corral and
//! asks for nothing more. Drawing, opening and closing are `window_overview.rs`'s.
use crate::{
    agents::{Panel, Status},
    attention,
    card::{Pick, short_time},
    corral::{Agent, Role},
    inbox, integrations, kanban,
    window::session_topic,
};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::{Path, PathBuf},
};

/// How an agent is doing, in the strip's order.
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

/// Which of the three numbers an agent counts in.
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
            Status::Error => State::Error,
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
            State::Idle => |t| t.agents_green,
        }
    }
}

/// An agent by its machine (`None` for this Mac) and its full name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Who {
    pub machine: Option<String>,
    pub name: String,
}

/// An agent as its line, its controller's heading or its chip shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub who: Who,
    pub state: State,
    /// The state in words.
    pub words: &'static str,
    /// For how long; empty when corral does not say.
    pub time: String,
    pub kind: Option<String>,
    /// Its `task` label.
    pub id: Option<String>,
    /// The task's title, else its own name.
    pub title: String,
    /// What it is busy with, from its terminal's title.
    pub topic: Option<String>,
    /// The tool it runs, its last reply, or what is the matter.
    pub now: String,
    pub file: Option<PathBuf>,
}

impl Row {
    /// The task's id and title, or the agent's name.
    pub fn label(&self) -> String {
        match &self.id {
            Some(id) => format!("{id} {}", self.title),
            None => self.title.clone(),
        }
    }
}

/// A repository's controller, none when it has none, and the agents under it.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub name: String,
    pub lead: Option<Row>,
    pub rows: Vec<Row>,
}

impl Block {
    /// Its controller, then the others.
    pub fn members(&self) -> impl Iterator<Item = &Row> {
        self.lead.iter().chain(&self.rows)
    }

    /// Whether one of its agents is in `state`.
    pub fn has(&self, state: State) -> bool {
        self.members().any(|row| row.state == state)
    }
}

/// A repository with nothing going on: its agents, its controller first, and how long since the
/// last of them stopped.
#[derive(Clone, Debug, PartialEq)]
pub struct Resting {
    pub name: String,
    pub time: String,
    pub members: Vec<Row>,
}

/// Someone waiting for the user.
#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    /// The agent; `None` when corral itself cannot be read.
    pub who: Option<Who>,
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

/// An agent in the strip.
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub who: Who,
    pub state: State,
    pub label: String,
}

/// Another machine's agents, a line of chips.
#[derive(Clone, Debug, PartialEq)]
pub struct Machine {
    pub label: String,
    pub rows: Vec<Row>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub needs: usize,
    pub working: usize,
    pub idle: usize,
    /// Every agent once.
    pub strip: Vec<Cell>,
    pub asks: Vec<Ask>,
    pub blocks: Vec<Block>,
    pub resting: Vec<Resting>,
    pub machines: Vec<Machine>,
}

/// Another machine as its sidebar has it.
pub struct Away<'a> {
    pub name: &'a str,
    pub label: String,
    pub panel: &'a Panel,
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

/// The controller `agent` belongs to: the one that started it, whatever repository either is in
/// and whether it has been started again since; else the controller of its repository. None for a
/// controller itself and where there is none.
pub fn owner<'a>(panel: &'a Panel, agent: &Agent) -> Option<&'a Agent> {
    if is_controller(agent) {
        return None;
    }
    let controllers = || panel.agents.iter().filter(|a| is_controller(a));
    let starter = agent
        .started_by
        .as_ref()
        .and_then(|by| controllers().find(|a| a.name == by.name));
    starter.or_else(|| {
        let repository = panel.repository(agent);
        controllers()
            .filter(|a| match (repository, panel.repository(a)) {
                (Some(own), Some(its)) => own == its,
                // Git has not told of one of them: by the group both are listed in.
                _ => panel.group(agent) == panel.group(a),
            })
            .min_by(|a, b| a.name.cmp(&b.name))
    })
}

fn is_controller(agent: &Agent) -> bool {
    agent.role() == Some(Role::Controller)
}

fn task(agent: &Agent) -> Option<&str> {
    let id = agent.labels.get("task")?.as_str()?.trim();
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
        if let Some(id) = task(agent) {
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
            let title = task.title;
            files.insert((repository.clone(), id.clone()), TaskFile { title, path });
        }
    }
    files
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

/// What heads a block: the repository, by its name and its main worktree, and the controller.
type Head<'a> = (&'a str, Option<&'a Path>, Option<&'a str>);

/// A machine's agents as the page reads them.
struct Source<'a> {
    machine: Option<&'a str>,
    panel: &'a Panel,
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

    /// The agents that run, a tucked voice hub left out, and how each is doing.
    fn agents(&self) -> impl Iterator<Item = (&Agent, State)> {
        let agents = self.panel.agents.iter().filter(|a| self.panel.listed(a));
        agents.filter_map(|a| {
            let status = self.panel.shown(a, self.now);
            Some((a, State::of(status, self.panel.unread.contains(&a.name))?))
        })
    }

    fn age(&self, agent: &Agent) -> Option<f64> {
        since(agent, self.panel.shown(agent, self.now)).map(|at| (self.now - at).max(0.0))
    }

    fn time(&self, agent: &Agent) -> String {
        self.age(agent)
            .map_or_else(String::new, |age| short_time(Some(age)))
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
            said.map(|said| inbox::first_sentence(&said.reply.text))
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
        let id = task(agent);
        let file = id.and_then(|id| {
            places(self.panel, agent).find_map(|place| self.files.get(&(place.into(), id.into())))
        });
        Row {
            who: self.who(agent),
            state,
            words,
            time,
            kind: agent.kind.clone(),
            id: id.map(str::to_owned),
            title: match file {
                Some(file) => file.title.clone(),
                None => short(&agent.name, repository).to_owned(),
            },
            topic: topic(self.panel, agent),
            now,
            file: file.map(|file| file.path.clone()),
        }
    }

    /// The agent's name with its repository, for a line that stands by itself.
    fn label(&self, agent: &Agent, machine: Option<&str>) -> String {
        let group = self.panel.group(agent);
        match machine {
            _ if is_controller(agent) => {
                let lead = format!("{group} controller");
                machine.map_or(lead.clone(), |machine| format!("{lead} · {machine}"))
            }
            Some(machine) => format!("{} · {machine}", agent.name),
            None => format!("{} · {group}", short(&agent.name, group)),
        }
    }

    /// The agents waiting or in error, each with for how long.
    fn asks(&self, machine: Option<&str>) -> Vec<(f64, Ask)> {
        self.agents()
            .filter(|(_, state)| state.tally() == Tally::NeedsYou)
            .map(|(agent, state)| {
                let error = state == State::Error;
                let command = agent.command.as_ref().filter(|_| !error);
                let ask = Ask {
                    who: Some(self.who(agent)),
                    label: self.label(agent, machine),
                    error,
                    time: self.time(agent),
                    asks: if error {
                        vec![(ERROR.into(), Vec::new())]
                    } else {
                        questions(agent)
                    },
                    code: if error {
                        attention::problem(agent)
                    } else {
                        command.map(|command| command.text.clone())
                    },
                    cut: command.is_some_and(|command| command.truncated)
                        || !error && agent.questions.as_ref().is_some_and(|q| q.truncated),
                };
                (self.age(agent).unwrap_or(0.0), ask)
            })
            .collect()
    }

    /// The blocks by name, and the repositories with nothing going on.
    fn blocks(&self) -> (Vec<Block>, Vec<Resting>) {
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
        let (mut blocks, mut resting) = (Vec::new(), Vec::new());
        for ((group, _, lead), agents) in &held {
            let name = match lead {
                Some(lead) if leads[group] > 1 => format!("{group} · {}", short(lead, group)),
                _ => (*group).to_owned(),
            };
            let ages = agents.iter().filter_map(|(agent, _)| self.age(agent));
            let latest = ages.min_by(f64::total_cmp);
            let (heads, mut rows): (Vec<Row>, Vec<Row>) = agents
                .iter()
                .map(|(agent, state)| self.row(agent, *state, group))
                .partition(|row| Some(row.who.name.as_str()) == *lead);
            rows.sort_by(|a, b| {
                let ids = match (&a.id, &b.id) {
                    (Some(a), Some(b)) => kanban::natural(a, b),
                    (a, b) => b.is_some().cmp(&a.is_some()),
                };
                ids.then_with(|| a.who.name.cmp(&b.who.name))
            });
            let block = Block {
                name,
                lead: heads.into_iter().next(),
                rows,
            };
            if block.members().all(|row| row.state == State::Idle) {
                resting.push(Resting {
                    time: latest.map_or_else(String::new, |age| short_time(Some(age))),
                    members: block.members().cloned().collect(),
                    name: block.name,
                });
            } else {
                blocks.push(block);
            }
        }
        (blocks, resting)
    }

    /// Whether `agent` is among those shown.
    fn runs(&self, agent: &Agent) -> bool {
        self.agents().any(|(a, _)| a.name == agent.name)
    }
}

/// The Overview of this Mac (`here`, and why its corral could not be read) and the machines `away`.
pub fn page(here: &Panel, error: Option<&str>, away: &[Away], files: &Files, now: f64) -> Page {
    let none = Files::new();
    let local = Source {
        machine: None,
        panel: here,
        files,
        now,
    };
    let mut page = Page::default();
    let mut asks = local.asks(None);
    let strip = |source: &Source, page: &mut Page| {
        for (agent, state) in source.agents() {
            match state.tally() {
                Tally::NeedsYou => page.needs += 1,
                Tally::Working => page.working += 1,
                Tally::Idle => page.idle += 1,
            }
            page.strip.push(Cell {
                who: source.who(agent),
                state,
                label: agent.name.clone(),
            });
        }
    };
    strip(&local, &mut page);
    (page.blocks, page.resting) = local.blocks();
    for machine in away {
        let source = Source {
            machine: Some(machine.name),
            panel: machine.panel,
            files: &none,
            now,
        };
        strip(&source, &mut page);
        asks.extend(source.asks(Some(&machine.label)));
        let mut rows: Vec<Row> = source
            .agents()
            // Whole names: no block says whose they are.
            .map(|(agent, state)| source.row(agent, state, ""))
            .collect();
        rows.sort_by(|a, b| a.who.name.cmp(&b.who.name));
        if !rows.is_empty() {
            page.machines.push(Machine {
                label: machine.label.clone(),
                rows,
            });
        }
    }
    page.strip.sort_by(|a, b| {
        let key = |cell: &Cell| (cell.state, cell.who.machine.clone(), cell.who.name.clone());
        key(a).cmp(&key(b))
    });
    asks.sort_by(|(a, _), (b, _)| b.total_cmp(a));
    let unread = error.map(|error| Ask {
        who: None,
        label: "corral".into(),
        error: true,
        time: String::new(),
        asks: vec![("Can’t read the agents".into(), Vec::new())],
        code: Some(error.to_owned()),
        cut: false,
    });
    page.asks = unread
        .into_iter()
        .chain(asks.into_iter().map(|(_, ask)| ask))
        .collect();
    page
}
