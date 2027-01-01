//! Swarms a controller set up for the user to look over (DESIGN §13 P5-277), apart from the window
//! so it can be tested: what `paddock ctl swarm suggest` takes and what it refuses, who may, and
//! the suggestions kept until the user decides, with what became of them. Nothing here starts a
//! swarm: that is the dialog's, once the user presses Start.
use crate::{
    activity,
    control::Caller,
    corral::{Agent, Role},
    layout_state, models,
    swarm::{self, Limits},
    swarm_roster::{self, Choice, Offer, Roster, Row},
};
use serde::{Deserialize, Serialize};
use std::{
    ops::RangeInclusive,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

/// How many that are decided are kept, for their controllers to ask about.
const DECIDED: usize = 50;

/// What a controller hands over. What it leaves out is as the dialog has it by itself; who takes
/// part is written as in ranch's `--roster`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Asked {
    pub topic: String,
    /// Why it is set up so, for the user.
    pub why: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// The task on the board it is on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub members: Option<Vec<Member>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leader: Option<Leader>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turns: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minutes: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Member {
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u16>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Leader {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
}

impl Asked {
    /// Who takes part, the dialog's own where that is left out.
    pub fn roster(&self) -> Roster {
        let mut roster = Roster::default();
        if let Some(members) = &self.members {
            let rows = members.iter().map(|member| Row {
                kind: member.kind.clone(),
                choice: Choice {
                    model: member.model.clone(),
                    effort: member.effort.clone(),
                },
                count: member.count.unwrap_or(1).into(),
            });
            roster.rows = rows.collect();
        }
        if let Some(leader) = &self.leader {
            roster.leader = Choice {
                model: leader.model.clone(),
                effort: leader.effort.clone(),
            };
        }
        roster
    }

    /// How long it may go on, where that is left out as Settings has it.
    pub fn limits(&self, usual: Limits) -> Limits {
        Limits {
            turns: self.turns.unwrap_or(usual.turns),
            minutes: self.minutes.unwrap_or(usual.minutes),
        }
    }

    /// What is wrong with it by itself.
    fn wrong(&self) -> Option<String> {
        let blank = |text: &str| text.trim().is_empty();
        let out = |name: &str, value: Option<u32>, range: RangeInclusive<u32>| {
            let value = value.filter(|value| !range.contains(value))?;
            let (least, most) = (range.start(), range.end());
            Some(format!("{name} is {value}, not from {least} to {most}"))
        };
        if blank(&self.topic) {
            return Some("topic is empty".into());
        }
        if blank(&self.why) {
            return Some("why is empty".into());
        }
        if let Some(task) = self.task.as_deref().filter(|task| !swarm::valid_id(task)) {
            return Some(format!("task is not a task's id: {task:?}"));
        }
        let limits = out("turns", self.turns, swarm::TURNS)
            .or_else(|| out("minutes", self.minutes, swarm::MINUTES));
        if limits.is_some() {
            return limits;
        }
        let members = self.members.iter().flatten();
        for member in members {
            if blank(&member.kind) {
                return Some("a member has an empty kind".into());
            }
            if member.count == Some(0) {
                return Some(format!("count of {} is 0", member.kind));
            }
        }
        if self.members.as_ref().is_some_and(Vec::is_empty) {
            return Some("members is empty".into());
        }
        let members = self.members.iter().flatten();
        let setups = members.map(|member| (&member.model, &member.effort));
        let leader = self.leader.iter().map(|lead| (&lead.model, &lead.effort));
        let mut chosen = setups.chain(leader).flat_map(|(a, b)| [a, b]).flatten();
        chosen
            .any(|value| blank(value))
            .then(|| "a model or an effort is empty; leave it out for the default".into())
    }
}

/// `asked` with its folder filled in, `own` where it names none, and the repository that is in; or
/// what is wrong with it. Ranch not saying what can take part stands in nobody's way. Blocks: off
/// the UI thread.
pub fn check(
    mut asked: Asked,
    own: Option<String>,
    program: &str,
    lists: &models::Lists,
) -> Result<(Asked, Option<PathBuf>), String> {
    if let Some(wrong) = asked.wrong() {
        return Err(wrong);
    }
    let cwd = asked.cwd.take().or(own).ok_or("cwd is missing")?;
    let path = Path::new(&cwd);
    if !(path.is_absolute() && path.is_dir()) {
        return Err(format!("cwd is not a folder that is there: {cwd}"));
    }
    let never = AtomicBool::new(false);
    let mut offer = Offer::default();
    offer.take_lists(lists);
    offer.take_kinds(swarm_roster::kinds(program, &never));
    if let Some(wrong) = offer.refuses(&asked.roster()) {
        return Err(wrong);
    }
    let repo = activity::main_repository("git", &cwd, &never);
    if let (Some(task), None) = (&asked.task, &repo) {
        return Err(format!(
            "{task} has no board: {cwd} is not in a Git repository"
        ));
    }
    asked.cwd = Some(cwd);
    Ok((asked, repo))
}

/// Who suggested it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct By {
    pub name: String,
    pub instance: String,
    pub kind: Option<String>,
}

impl By {
    /// Its name without its repository's: `main`.
    pub fn short(&self) -> &str {
        self.name.rsplit('/').next().unwrap_or(&self.name)
    }
}

/// The controller `caller` is, as corral lists it in `agents`, and its folder; or why it may not
/// suggest anything.
pub fn by(agents: &[Agent], caller: &Caller) -> Result<(By, Option<String>), String> {
    let (Some(name), Some(instance)) = (&caller.name, &caller.corral_instance) else {
        return Err(
            "only a controller corral runs can suggest a swarm: CORRAL_NAME or CORRAL_INSTANCE is missing"
                .into(),
        );
    };
    let mut agents = agents.iter();
    let agent = agents.find(|agent| &agent.name == name && agent.error.is_none());
    let agent = agent.filter(|agent| agent.instance.as_ref() == Some(instance));
    let agent = agent
        .ok_or_else(|| format!("{name} with this CORRAL_INSTANCE is not in corral's listing"))?;
    if agent.role() != Some(Role::Controller) {
        return Err(format!(
            "{name} is not a controller (label role=controller)"
        ));
    }
    let by = By {
        name: name.clone(),
        instance: instance.clone(),
        kind: agent.kind.clone(),
    };
    Ok((by, agent.cwd.clone()))
}

/// What became of a suggestion.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum State {
    Waiting,
    /// As this swarm, by its number.
    Started {
        swarm: String,
    },
    Declined,
    /// By a later one of the same controller's on the same task.
    Replaced,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Suggestion {
    pub id: String,
    pub by: By,
    /// In Unix seconds.
    pub at: f64,
    /// Its folder is always there.
    pub asked: Asked,
    /// The main worktree of the repository that folder is in.
    pub repo: Option<PathBuf>,
    /// The user has had it open.
    pub seen: bool,
    #[serde(flatten)]
    pub state: State,
}

impl Suggestion {
    /// What it is about, in a line: the topic's first, after the task's id.
    pub fn name(&self) -> String {
        let topic = self.asked.topic.trim();
        let line = topic.lines().next().unwrap_or_default().trim();
        match &self.asked.task {
            Some(task) if !line.contains(task.as_str()) => format!("{task} {line}"),
            _ => line.to_owned(),
        }
    }

    /// Who suggests how many, for its row in the Inbox.
    pub fn line(&self) -> String {
        let count = self.asked.roster().count();
        format!("{} suggests {count} agents", self.by.short())
    }

    /// From the same controller, on the same task: the later stands. Those on no task each stand.
    fn same(&self, other: &Suggestion) -> bool {
        let task = self.asked.task.is_some() && self.asked.task == other.asked.task;
        task && self.by.name == other.by.name && self.repo == other.repo
    }
}

/// Where they are kept, beside the layout: `$XDG_STATE_HOME/paddock/swarm-suggestions.json`.
pub fn kept_path() -> Option<PathBuf> {
    layout_state::default_path().map(|path| path.with_file_name("swarm-suggestions.json"))
}

/// The suggestions, kept across restarts: those not decided, and the last that are, in the order
/// they came and were decided.
#[derive(Default)]
pub struct Suggestions {
    path: Option<PathBuf>,
    all: Vec<Suggestion>,
}

impl Suggestions {
    /// As kept at `path`; `None` keeps them only in memory. A file that cannot be read gives none.
    pub fn load(path: Option<PathBuf>) -> Self {
        let bytes = path.as_ref().and_then(|path| std::fs::read(path).ok());
        let all = bytes.and_then(|bytes| serde_json::from_slice(&bytes).ok());
        Suggestions {
            path,
            all: all.unwrap_or_default(),
        }
    }

    pub fn get(&self, id: &str) -> Option<&Suggestion> {
        self.all.iter().find(|one| one.id == id)
    }

    /// Those not decided yet, the oldest first.
    pub fn waiting(&self) -> impl DoubleEndedIterator<Item = &Suggestion> {
        self.all.iter().filter(|one| one.state == State::Waiting)
    }

    /// The last one for the task `id` of the repository `repo` that is not decided.
    pub fn for_task(&self, repo: &Path, id: &str) -> Option<&Suggestion> {
        self.waiting()
            .rev()
            .find(|one| one.repo.as_deref() == Some(repo) && one.asked.task.as_deref() == Some(id))
    }

    /// `one` if it is not decided, else what took its place and is not.
    pub fn latest(&self, one: &Suggestion) -> Option<&Suggestion> {
        self.waiting()
            .find(|other| other.id == one.id || other.same(one))
    }

    /// Who suggested the swarm numbered `swarm`.
    pub fn who_suggested(&self, swarm: &str) -> Option<&By> {
        let started =
            |one: &&Suggestion| matches!(&one.state, State::Started { swarm: id } if id == swarm);
        self.all.iter().find(started).map(|one| &one.by)
    }

    /// Takes `new` in, in place of the one before it. Nothing is taken that cannot be kept.
    pub fn add(&mut self, new: Suggestion) -> Result<(), String> {
        let before = self.all.clone();
        let replaced = self.waiting().filter(|one| one.same(&new));
        let replaced: Vec<String> = replaced.map(|one| one.id.clone()).collect();
        for id in replaced {
            self.put(&id, State::Replaced);
        }
        self.all.push(new);
        self.save().map_err(|error| {
            self.all = before;
            format!("the suggestion could not be saved: {error}")
        })
    }

    /// The user had it open.
    pub fn see(&mut self, id: &str) {
        let one = self.all.iter_mut().find(|one| one.id == id && !one.seen);
        if let Some(one) = one {
            one.seen = true;
            // Not kept, it counts once more the next time.
            let _ = self.save();
        }
    }

    pub fn decide(&mut self, id: &str, state: State) {
        self.put(id, state);
        // Not kept, it holds while paddock runs.
        let _ = self.save();
    }

    /// Puts it last among those decided and lets go of the first of them over [`DECIDED`].
    fn put(&mut self, id: &str, state: State) {
        let Some(at) = self.all.iter().position(|one| one.id == id) else {
            return;
        };
        let one = self.all.remove(at);
        self.all.push(Suggestion { state, ..one });
        let decided = |one: &Suggestion| one.state != State::Waiting;
        let mut over = self.all.iter().filter(|one| decided(one)).count();
        self.all.retain(|one| {
            let drop = decided(one) && over > DECIDED;
            over -= usize::from(drop);
            !drop
        });
    }

    fn save(&self) -> std::io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let saving = path.with_extension("json.saving");
        std::fs::write(&saving, serde_json::to_vec_pretty(&self.all)?)?;
        std::fs::rename(&saving, path)
    }
}
