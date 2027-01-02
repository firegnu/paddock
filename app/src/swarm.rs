//! A discussion several agents hold (DESIGN §13 P5-265), as `ranch swarm` runs it: paddock only
//! shows it and passes on what the person says. Everything goes through ranch's public commands,
//! as ranch's `docs/CONTRACT.md` sets them out (R86, R91): `start`, `tell`, `ask`, `stop`, `close`,
//! `show` and `ls`, for who can take part `kinds` and `models` (R95), and `answer` to a question of
//! the head lead's (R97b), each one line of JSON. The
//! discussion goes on without paddock. A phase, a role, a state or a reason ranch adds later is
//! shown by its own name, and a field it adds is left alone.
//!
//! What is written goes to ranch as an argument or in a file, never through a shell. Every call
//! blocks, so call them off the UI thread.
use crate::{
    corral::Agent,
    swarm_build::{self, Ask, Job, Kept, Notice},
    swarm_groups::{self, Group, Question, Waits},
    swarm_roster::{Choice, Handed, Row},
};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::Value;
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet, HashMap},
    ffi::OsString,
    fmt, fs,
    io::Write,
    ops::{Range, RangeInclusive},
    os::unix::fs::OpenOptionsExt,
    path::PathBuf,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::Duration,
};

/// The command, found on PATH.
pub const PROGRAM: &str = crate::dispatch::PROGRAM;
/// The label corral lists a swarm's agents with, its value the swarm's number; and the one that says
/// which group of a split one each is in, `g1` or `top` (P5-279).
pub const LABEL: &str = "swarm";
const GROUP: &str = "group";
/// The one that runs it, as ranch names it: `@组长` reaches it.
pub const LEADER: &str = "组长";
/// How it names the user.
pub const USER: &str = "用户";

/// How long a call may take: reading or writing a small file, and one that ends its agents.
pub(crate) const TIMEOUT: Duration = Duration::from_secs(15);
const CLOSING: Duration = Duration::from_secs(180);
/// Asking a follow-up, for which it first looks at each of its agents.
const ASKING: Duration = Duration::from_secs(60);
/// Opening the agents one after another; ended midway, ranch would leave those it opened.
const OPENING: Duration = Duration::from_secs(900);

/// A number ranch can be asked about: `261231-1`. Nothing that would read as an option.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && !id.starts_with('-')
        && !id.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// Only the numbers of results already seen, beside the layout (P5-269).
fn read_path() -> Option<PathBuf> {
    crate::layout_state::default_path().map(|path| path.with_file_name("swarm-read.json"))
}

pub(crate) fn load_read() -> BTreeSet<String> {
    read_path()
        .and_then(|path| fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub(crate) fn save_read(ids: &BTreeSet<String>) -> std::io::Result<()> {
    let Some(path) = read_path() else {
        return Ok(());
    };
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let temporary = path.with_extension("json.saving");
    fs::write(&temporary, serde_json::to_vec(ids)?)?;
    fs::rename(temporary, path)
}

/// The number of the swarm corral says `agent` is in.
pub fn of(agent: &Agent) -> Option<&str> {
    agent.labels.get(LABEL)?.as_str().filter(|id| valid_id(id))
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Member {
    pub id: String,
    /// `member` or `leader`.
    pub role: String,
    /// Its name in corral.
    pub agent: String,
    pub instance: Option<String>,
    /// `waiting`, `thinking`, `needs_you`, `failed` or `gone`; `starting` while ranch has yet to
    /// open it, which it says in the groups of a split swarm only.
    pub state: String,
    /// None for the leader.
    pub turns_left: Option<usize>,
    /// Why, for the last three states.
    pub problem: Option<String>,
    /// What was chosen for it when it was started; none where it runs as it is set to itself.
    pub model: Option<String>,
    pub effort: Option<String>,
    /// The number of the part it has in hand, where the swarm writes (P5-274b).
    #[serde(rename = "part", deserialize_with = "swarm_build::soft")]
    pub job: Option<usize>,
}

impl Member {
    pub fn leader(&self) -> bool {
        self.role == "leader"
    }

    pub fn thinking(&self) -> bool {
        self.state == "thinking"
    }

    pub fn stuck(&self) -> bool {
        self.state == "needs_you"
    }

    /// Ranch has yet to open it.
    pub fn unopened(&self) -> bool {
        self.state == "starting"
    }

    /// The tone of its state in a discussion that is `live`, or `closed`.
    pub(crate) fn tone(&self, live: bool, closed: bool) -> Tone {
        match self.state.as_str() {
            _ if closed => Tone::Plain,
            "thinking" if live => Tone::Work,
            "needs_you" => Tone::Wait,
            "failed" | "gone" | "stuck" => Tone::Bad,
            _ => Tone::Plain,
        }
    }

    /// A trust prompt is possible only while this same agent is still starting. Go by corral's
    /// state even after a long start shows as Stalled, and respect its 30s human input window.
    pub(crate) fn starting(&self, agents: &[Agent], now: f64) -> bool {
        self.stuck()
            && agents.iter().any(|a| {
                a.name == self.agent
                    && (self.instance.is_none() || self.instance == a.instance)
                    && a.state
                        .as_deref()
                        .map_or(a.starting, |state| state == "starting")
                    && !a.paused
                    && !a.incompatible
                    && a.error.is_none()
                    && a.last_human_input.is_none_or(|at| now - at >= 30.0)
            })
    }

    pub fn name(&self) -> &str {
        name(&self.id)
    }

    pub fn kind(&self) -> &str {
        kind(&self.id)
    }

    /// The model and the effort it was started with.
    fn setup(&self) -> String {
        match (&self.model, &self.effort) {
            (None, None) => "Default model and effort".into(),
            (Some(model), None) => model.clone(),
            (model, Some(effort)) => {
                format!("{} · {effort}", model.as_deref().unwrap_or("Default model"))
            }
        }
    }
}

/// How a participant is called on the page.
pub fn name(id: &str) -> &str {
    match id {
        LEADER => "Lead",
        swarm_groups::HEAD => "Head lead",
        _ => swarm_groups::name(id).unwrap_or(id),
    }
}

/// Its kind of agent, whose icon it has: the leader is a Claude Code, and so is who leads a group
/// or the leads' meeting.
pub fn kind(id: &str) -> &str {
    if id == LEADER || id == swarm_groups::HEAD || swarm_groups::number(id).is_some() {
        return "claude";
    }
    // `claude-2`: the second of its kind.
    match id.rsplit_once('-') {
        Some((kind, n)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => kind,
        _ => id,
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Message {
    pub n: usize,
    pub from: String,
    /// `member`, `leader`, `user` or `opener`; `conclusion` for a group's, which ranch puts on the
    /// leads' board.
    pub role: String,
    /// In Unix seconds.
    pub at: f64,
    pub text: String,
}

/// One time round of a discussion: the first, or a follow-up asked once there was a conclusion.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Round {
    /// None for the first.
    pub question: Option<String>,
    /// The number of its first message: a follow-up's is the question.
    pub first_n: usize,
    /// None while it goes on.
    pub end_reason: Option<String>,
    /// What it came to itself.
    pub conclusion: Option<String>,
}

/// A conclusion, or the draft until there is one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sheet<'a> {
    /// The round it is of, from 0.
    pub round: usize,
    pub text: &'a str,
    pub draft: bool,
}

/// `ranch swarm show`.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Swarm {
    pub id: String,
    pub topic: String,
    pub cwd: String,
    /// The task it is on, when it was started on one (P5-266).
    pub task: Option<String>,
    pub phase: String,
    pub end_reason: Option<String>,
    /// `running`, `lost` or `exited`.
    pub postman: String,
    /// Who started it: an agent by its name in corral, or [`USER`].
    #[serde(deserialize_with = "swarm_build::soft")]
    pub opened_by: String,
    /// What became of telling them that it is over; none before that, nor with a ranch that does
    /// not say (before R101).
    #[serde(deserialize_with = "swarm_build::soft")]
    pub notice: Option<Notice>,
    /// In Unix seconds.
    pub started_at: f64,
    pub ended_at: Option<f64>,
    /// Seconds gone by in this round, those the Mac slept left out.
    pub elapsed: f64,
    pub minutes: f64,
    /// How many times each may speak; of no meaning to one that writes.
    #[serde(deserialize_with = "swarm_build::soft")]
    pub turns: usize,
    pub members: Vec<Member>,
    pub messages: Vec<Message>,
    /// This round's.
    pub draft: Option<String>,
    /// The last there was: it stands until a follow-up has its own.
    pub conclusion: Option<String>,
    /// Which round it is in, from 1. None with a ranch that takes no follow-ups (before R91).
    pub round: Option<usize>,
    pub round_started_at: Option<f64>,
    pub rounds: Vec<Round>,
    /// The groups it was split into, which have the members and what they said; none when it is all
    /// at one table (P5-279).
    pub groups: Option<Vec<Group>>,
    /// The leads' meeting, from when the groups are done.
    pub meeting: Option<Group>,
    /// Who runs that meeting, from the start, and what they asked the user or the controller; none
    /// with a ranch whose head lead cannot ask (before R97b).
    pub head: Option<Member>,
    pub questions: Option<Vec<Question>>,
    /// What holds the meeting up: `question`, or the group sent back to it, `g2`.
    pub waiting_for: Option<String>,
    /// `build` for one that writes its task (P5-274b), which alone has all of these: the branch
    /// its result is on, how many may write at once and how many there are, what the lead waits
    /// for the user to decide, the parts, and what changed meanwhile in the main worktree.
    pub mode: Option<String>,
    #[serde(deserialize_with = "swarm_build::soft")]
    pub branch: String,
    #[serde(rename = "agents", deserialize_with = "swarm_build::soft")]
    pub most: usize,
    #[serde(rename = "agents_now", deserialize_with = "swarm_build::soft")]
    pub here: usize,
    #[serde(deserialize_with = "swarm_build::soft")]
    pub ask: Option<Ask>,
    #[serde(rename = "parts", deserialize_with = "swarm_build::soft")]
    pub jobs: Vec<Job>,
    #[serde(deserialize_with = "swarm_build::soft")]
    pub repo_changes: Vec<String>,
    /// What closing it left where it was, which only the answer to that says.
    #[serde(skip)]
    pub kept: Option<Kept>,
    /// How many of a split one's agents corral lists, as the window counted them.
    #[serde(skip)]
    pub listed: usize,
}

/// The phases a discussion goes through, in order, and how each is called.
pub const PHASES: [(&str, &str); 5] = [
    ("first_round", "First round"),
    ("discussing", "Discussion"),
    ("concluding", "Draft"),
    ("reviewing", "Review"),
    ("revising", "Final"),
];

/// What a word about a swarm is drawn in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Work,
    Wait,
    Bad,
    Good,
}

/// A step of the row that says how far the discussion is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Was(String),
    Now(String),
    Next(String),
    /// It ended: as it should, or not.
    End(String, bool),
}

impl Swarm {
    /// Takes in what a later `show --after` said: all of it is as it says, and its messages come
    /// after those there are. One read already is not taken twice.
    pub fn take(&mut self, next: Swarm) {
        let mut messages = std::mem::take(&mut self.messages);
        let last = messages.last().map_or(0, |message| message.n);
        messages.extend(next.messages.into_iter().filter(|message| message.n > last));
        *self = Swarm {
            messages: Vec::new(),
            listed: self.listed,
            kept: self.kept.take(),
            ..next
        };
        self.messages = messages;
    }

    /// What to ask `show` for next: the messages after this one.
    pub fn read(&self) -> usize {
        self.messages.last().map_or(0, |message| message.n)
    }

    /// The swarm `id` by its agents alone, until ranch tells of it (P5-281).
    pub fn of_agents<'a>(id: &str, agents: impl Iterator<Item = &'a Agent>) -> Self {
        let mut groups: BTreeMap<usize, Vec<Member>> = BTreeMap::new();
        let mut split = false;
        let mut members = Vec::new();
        for agent in agents {
            let name = agent.name.rsplit('/').next().unwrap_or_default();
            let leads = name == "leader";
            let state = match agent.state.as_deref() {
                Some("working") => "thinking",
                Some("blocked") => "needs_you",
                _ => "waiting",
            };
            let member = Member {
                id: if leads { LEADER } else { name }.into(),
                role: if leads { "leader" } else { "member" }.into(),
                agent: agent.name.clone(),
                state: state.into(),
                ..Member::default()
            };
            // Each group of a split one has its own `claude` (P5-279).
            let group = agent.labels.get(GROUP).and_then(Value::as_str);
            split |= group.is_some();
            match group.and_then(swarm_groups::number) {
                Some(group) => groups.entry(group).or_default().push(member),
                // Whoever leads the meeting is at no group's table.
                None if group.is_some() => {}
                None => members.push(member),
            }
        }
        members.sort_by_key(Member::leader);
        let groups = groups.into_iter().map(|(group, mut members)| {
            members.sort_by_key(Member::leader);
            Group {
                id: format!("{id}/g{group}"),
                members,
                ..Group::default()
            }
        });
        Self {
            id: id.into(),
            topic: format!("Swarm {id}"),
            members,
            groups: split.then(|| groups.collect()),
            ..Self::default()
        }
    }

    pub fn closed(&self) -> bool {
        self.phase == "closed"
    }

    /// Neither ended nor closed. A phase ranch added since is one of a discussion that goes on.
    pub fn live(&self) -> bool {
        !self.closed() && self.phase != "ended"
    }

    /// The program that calls the agents quit: nobody is called any more.
    pub fn lost(&self) -> bool {
        self.live() && self.postman == "lost"
    }

    /// How many follow-ups were asked; the last of them is the round it is in.
    pub fn follow_ups(&self) -> usize {
        self.round.map_or(0, |round| round.saturating_sub(1))
    }

    /// What the round `at` is, from 0, called: `Follow-up`, with a number where there are several.
    pub fn round_name(&self, at: usize) -> String {
        match (at, self.follow_ups()) {
            (0, _) => "First".into(),
            (_, ..=1) => "Follow-up".into(),
            _ => format!("Follow-up {at}"),
        }
    }

    /// The follow-up it is in, or was last; none before any was asked.
    fn follow_up(&self) -> Option<&Round> {
        match self.follow_ups() {
            0 => None,
            at => self.rounds.get(at),
        }
    }

    /// The follow-up whose question the message `n` is.
    pub fn asked_at(&self, n: usize) -> Option<usize> {
        let mut rounds = self.rounds.iter().enumerate().skip(1);
        rounds
            .find(|(_, round)| round.first_n == n)
            .map(|(at, _)| at)
    }

    /// Who asked the follow-up `at`, when that was not the person.
    pub fn asker(&self, at: usize) -> Option<&str> {
        let n = self.rounds.get(at)?.first_n;
        let question = self.messages.iter().find(|message| message.n == n)?;
        (question.role != "user").then(|| name(&question.from))
    }

    /// The number of the first message of the round it is in.
    pub fn first_n(&self) -> usize {
        self.follow_up().map_or(1, |round| round.first_n)
    }

    /// Whether its last follow-up is over without a conclusion of its own. Ranch says `done` of
    /// such a swarm still, for the one from before stands.
    pub fn fruitless(&self) -> bool {
        let none = |round: &Round| {
            round
                .conclusion
                .as_deref()
                .is_none_or(|s| s.trim().is_empty())
        };
        !self.live() && self.follow_up().is_some_and(none)
    }

    /// Why the round it was in last ended.
    pub fn reason(&self) -> Option<&str> {
        let own = self
            .follow_up()
            .and_then(|round| round.end_reason.as_deref());
        own.or(self.end_reason.as_deref())
    }

    /// What is kept once its end was seen: its number, with the round after the first.
    pub fn read_key(&self) -> String {
        match self.follow_ups() {
            0 => self.id.clone(),
            at => format!("{}#{}", self.id, at + 1),
        }
    }

    /// Whether a follow-up can be asked: over with a conclusion, and its agents still there. Ranch
    /// takes none for a part of a split one, and for all of it since R97b, if the leads met.
    pub fn takes_question(&self) -> bool {
        let whole = match self.grouped() {
            true => self.questions.is_some() && self.meeting.is_some(),
            false => self.part().is_none(),
        };
        whole && self.round.is_some() && self.phase == "ended" && self.concluded()
    }

    /// What there is to read, the newest last: each round's conclusion, and the draft of the one
    /// that goes on.
    pub fn sheets(&self) -> Vec<Sheet<'_>> {
        if self.follow_ups() == 0 {
            let draft = !self.concluded();
            let sheet = |text| Sheet {
                round: 0,
                text,
                draft,
            };
            return self.paper().map(sheet).into_iter().collect();
        }
        let there = |text: &Option<String>| text.as_ref().is_some_and(|s| !s.trim().is_empty());
        let rounds = self.rounds.iter().enumerate();
        let finals = rounds.filter(|(_, round)| there(&round.conclusion));
        let finals = finals.map(|(round, of)| (round, &of.conclusion, false));
        let draft =
            (self.live() && there(&self.draft)).then_some((self.follow_ups(), &self.draft, true));
        let all = finals.chain(draft);
        all.map(|(round, text, draft)| Sheet {
            round,
            text: text.as_deref().unwrap_or_default(),
            draft,
        })
        .collect()
    }

    pub fn member(&self, id: &str) -> Option<&Member> {
        self.members.iter().find(|member| member.id == id)
    }

    /// The seats round the table: the leader's first, the others' as ranch lists them.
    pub fn seats(&self) -> Vec<&Member> {
        let (mut seats, others): (Vec<_>, Vec<_>) =
            self.members.iter().partition(|member| member.leader());
        seats.extend(others);
        seats
    }

    pub fn thinking(&self) -> Vec<&Member> {
        let live = self.live() && !self.lost();
        let members = self.members.iter();
        members.filter(|m| live && m.thinking()).collect()
    }

    pub fn stuck(&self) -> Vec<&Member> {
        let live = self.live();
        self.members.iter().filter(|m| live && m.stuck()).collect()
    }

    /// The word for what `member` is doing.
    pub fn word<'a>(&self, member: &'a Member) -> &'a str {
        match member.state.as_str() {
            _ if self.closed() => "Closed",
            "waiting" if !self.live() => "Done",
            "waiting" => "Waiting",
            "thinking" => "Thinking",
            "needs_you" => "Needs you",
            "starting" => "Not open yet",
            "failed" | "stuck" => "Stopped working",
            "gone" => "Gone",
            "dismissed" => "Let go",
            other => other,
        }
    }

    /// All there is to say of `member`, a line each: what it does, what it runs on and what is
    /// wrong. A model ranch does not check is the first thing to look at when it stopped.
    pub fn about(&self, member: &Member) -> String {
        let mut about = format!("{}: {}", member.name(), self.word(member));
        if let Some(left) = member.turns_left.filter(|_| self.live()) {
            about.push_str(&format!(", {left} left"));
        }
        about.push_str(&format!("\n{}", member.setup()));
        if member.state == "failed" && member.model.is_some() {
            about.push_str("\nStopped on an error. Check the model’s name.");
        } else if let Some(problem) = &member.problem {
            about.push_str(&format!("\n{problem}"));
        }
        about
    }

    /// The tone of `member`'s state; plain once the swarm is closed.
    pub fn tone(&self, member: &Member) -> Tone {
        // Ranch ends them all with one that writes, and one who left it meanwhile has no part any
        // more: what is wrong then is the part's (P5-274b).
        let left = !self.live() || !member.leader() && !member.here();
        member.tone(self.live(), self.closed() || self.builds() && left)
    }

    /// The tone of the one among the agents that matters most, for the tab's dot.
    pub fn worst(&self) -> Tone {
        let own = self.members.iter().map(|m| self.tone(m));
        let asks = self.asks().map(|_| Tone::Wait);
        let tones: Vec<Tone> = own.chain(self.split_tones()).chain(asks).collect();
        let first = [Tone::Wait, Tone::Bad, Tone::Work];
        let found = first.into_iter().find(|tone| tones.contains(tone));
        found.unwrap_or(Tone::Plain)
    }

    /// How the sidebar's row says it stands.
    pub fn summary(&self) -> (String, Tone) {
        if self.closed() {
            return ("Closed".into(), Tone::Plain);
        }
        if self.builds() {
            return self.build_summary();
        }
        if self.fruitless() {
            return ("No result".into(), Tone::Bad);
        }
        if !self.live() {
            return match self.conclusion {
                Some(_) if self.follow_ups() > 0 => ("New conclusion ready".into(), Tone::Good),
                Some(_) => ("Conclusion ready".into(), Tone::Good),
                None => ("No conclusion".into(), Tone::Bad),
            };
        }
        if self.lost() {
            return ("Not running".into(), Tone::Bad);
        }
        if let Some(Waits::User(_)) = self.waits() {
            return ("Has a question for you".into(), Tone::Wait);
        }
        let (who, rest, tone) = self.now();
        (format!("{who}{rest}"), tone)
    }

    /// Who the discussion is at, what about them, and the tone of the first.
    fn now(&self) -> (String, String, Tone) {
        if self.grouped() {
            return self.split_now();
        }
        let one = |member: &Member| member.name().to_owned();
        match (self.stuck().as_slice(), self.thinking().as_slice()) {
            ([first, ..], _) => (one(first), " needs you".into(), Tone::Wait),
            _ if let Some((opened, all)) = self.opening() => {
                let words = format!("Opening {opened} of {all}");
                (String::new(), words, Tone::Plain)
            }
            (_, [first]) => (one(first), " is thinking".into(), Tone::Work),
            (_, []) => ("Waiting".into(), String::new(), Tone::Plain),
            (_, all) => (all.len().to_string(), " are thinking".into(), Tone::Work),
        }
    }

    /// The large words over the table: those in the tone, and the rest.
    pub fn headline(&self) -> (String, String, Tone) {
        let plain = |words: &str| (String::new(), words.to_owned(), Tone::Plain);
        if self.closed() {
            return plain("Closed.");
        }
        if self.builds() {
            return self.build_headline();
        }
        if self.fruitless() {
            return plain(&match self.sent_back() {
                Some(group) => format!("{group} keeps its conclusion."),
                None => "The follow-up has no result.".into(),
            });
        }
        if let Some(part) = self.part().filter(|_| !self.live()) {
            let what = match part {
                swarm_groups::TOP => "The leads’ meeting",
                group => name(group),
            };
            return plain(&match self.concluded() {
                true => format!("{what} is done."),
                false => format!("{what} did not finish."),
            });
        }
        if !self.live() {
            return match self.conclusion {
                Some(_) if self.follow_ups() > 0 => plain("The new conclusion is ready."),
                Some(_) => plain("The conclusion is ready."),
                None => plain("It ended without a conclusion."),
            };
        }
        if self.lost() {
            return plain("Nobody will be called any more.");
        }
        let (who, rest, tone) = self.now();
        if self.part() == Some(swarm_groups::TOP) && tone == Tone::Work {
            return plain("The leads are meeting.");
        }
        // Of one in a group the name alone stands out.
        let (who, rest) = match who.split_once(" in ").filter(|_| self.grouped()) {
            Some((who, group)) => (who.to_owned(), format!(" in {group}{rest}")),
            None => (who, rest),
        };
        let end = if rest == swarm_groups::OPENING {
            "…"
        } else {
            "."
        };
        (who, format!("{rest}{end}"), tone)
    }

    /// The phase as it is called.
    pub fn phase_name(&self) -> &str {
        let known = PHASES.iter().find(|(phase, _)| *phase == self.phase);
        known.map_or(&self.phase, |(_, name)| name)
    }

    /// The steps over the board; one alone for a phase this paddock does not know. A follow-up has
    /// no first round.
    pub fn steps(&self) -> Vec<Step> {
        if self.grouped() {
            return self.split_steps();
        }
        if self.builds() {
            return self.build_steps();
        }
        let phases = match self.follow_ups() {
            0 => &PHASES[..],
            _ => &PHASES[1..],
        };
        let names = phases.iter().map(|(_, name)| (*name).to_owned());
        if !self.live() {
            let done = self.reason() == Some("done");
            let end = match self.fruitless() && self.sent_back().is_some() {
                // Its conclusion stands: nothing of the group failed.
                true => Step::Was(self.why().to_owned()),
                false => Step::End(self.why().to_owned(), done),
            };
            let was = names.filter(|_| done).map(Step::Was);
            return was.chain([end]).collect();
        }
        let Some(now) = phases.iter().position(|(phase, _)| *phase == self.phase) else {
            return vec![Step::Now(self.phase.clone())];
        };
        names
            .enumerate()
            .map(|(at, name)| match at.cmp(&now) {
                std::cmp::Ordering::Less => Step::Was(name),
                std::cmp::Ordering::Equal => Step::Now(name),
                std::cmp::Ordering::Greater => Step::Next(name),
            })
            .collect()
    }

    /// Why it ended, in a word or two.
    pub fn why(&self) -> &str {
        match self.reason() {
            Some("done") => "Finished",
            Some("stopped") => "You stopped it",
            Some("timeout") => "Ran out of time",
            Some("failed") => "It couldn’t go on",
            Some(other) => other,
            None => "Ended",
        }
    }

    /// Why there is no conclusion, in a sentence.
    pub fn why_none(&self) -> &str {
        match self.end_reason.as_deref() {
            Some("stopped") => "You stopped it before it had one.",
            Some("timeout") => "Time ran out before the Lead handed one in.",
            Some("failed") => {
                "The Lead never handed in the final version, or too few agents were left."
            }
            Some(other) => other,
            None => "",
        }
    }

    /// [`Self::why_none`], of a split one too.
    pub fn why_not(&self) -> Cow<'_, str> {
        match self.grouped() {
            true => self.split_why_none().into(),
            false => self.why_none().into(),
        }
    }

    /// Why its last follow-up has no result, and that there is a conclusion all the same.
    fn why_fruitless(&self) -> String {
        let why = match self.reason() {
            Some("stopped") => "You stopped the follow-up.".to_owned(),
            Some("timeout") => "The follow-up ran out of time.".to_owned(),
            Some("failed") => "The follow-up couldn’t go on.".to_owned(),
            Some(other) => format!("{other}."),
            None => "The follow-up ended.".to_owned(),
        };
        format!("{why} The conclusion from before still stands.")
    }

    /// The Inbox row, or its longer explanation when the row is selected.
    pub(crate) fn result_notice(&self, detail: bool) -> String {
        if self.builds() {
            return self.build_notice(detail);
        }
        if self.fruitless() {
            return match detail {
                true => format!("No result. {}", self.why_fruitless()),
                false => format!("Follow-up has no result · {}", self.why()),
            };
        }
        if self.concluded() {
            return match self.follow_ups() {
                0 => "Conclusion ready".into(),
                _ => "New conclusion ready".into(),
            };
        }
        let draft = self.paper().is_some();
        if detail && matches!(self.end_reason.as_deref(), Some("timeout" | "failed")) {
            let more = if draft { " There is a draft." } else { "" };
            format!("No conclusion. {}{more}", self.why_not())
        } else {
            let more = if draft { "\nDraft available" } else { "" };
            format!("No conclusion · {}{more}", self.why())
        }
    }

    /// The last conclusion, or the draft until there is one: what it came to so far. What there
    /// is to read while a follow-up goes on is in [`Self::sheets`].
    pub fn paper(&self) -> Option<&str> {
        let there = |text: &&String| !text.trim().is_empty();
        let paper = self.conclusion.as_ref().filter(there);
        paper.or(self.draft.as_ref().filter(there)).map(|s| &**s)
    }

    /// Whether [`Self::paper`] is a conclusion.
    pub fn concluded(&self) -> bool {
        let conclusion = self.conclusion.as_deref().unwrap_or_default();
        !conclusion.trim().is_empty()
    }

    /// How many of its agents are still there, in words: `5 agents`.
    fn agents(&self) -> (usize, String) {
        let left = match self.grouped() {
            // Ranch does not say which of them were never opened.
            true => self.listed,
            false => self.members.iter().filter(|m| m.state != "gone").count(),
        };
        let plural = if left == 1 { "" } else { "s" };
        (left, format!("{left} agent{plural}"))
    }

    /// What closing it does, to be asked about before it is done.
    pub fn closes(&self) -> String {
        if self.builds() {
            return "Deletes their worktrees and branches, but nothing that isn’t in.".into();
        }
        let kept = match self.paper() {
            Some(_) if self.grouped() => "The boards and conclusions are kept.",
            None if self.grouped() => "The boards are kept.",
            Some(_) if self.concluded() => "The board and conclusion are kept.",
            Some(_) => "The board and draft are kept.",
            None => "The board is kept.",
        };
        match self.agents() {
            (0, _) => kept.to_owned(),
            (_, agents) => format!("Closes its {agents}. {kept}"),
        }
    }

    /// How it stands once it is over, for the bar under its table: the first words apart.
    pub fn over(&self) -> (&'static str, String) {
        if self.fruitless() {
            return ("No result.", format!(" {}", self.why_fruitless()));
        }
        let still = match self.agents() {
            (0, _) => String::new(),
            (1, agents) => format!(" Its {agents} is still open."),
            (_, agents) => format!(" Its {agents} are still open."),
        };
        if self.concluded() {
            return ("Finished.", still);
        }
        let why = match self.paper() {
            Some(_) => "There is a draft.".into(),
            None => self.why_not(),
        };
        let gap = if why.is_empty() { "" } else { " " };
        ("No conclusion.", format!("{gap}{why}{still}"))
    }

    /// The minutes of the round it is in, at least one.
    pub fn took(&self) -> u64 {
        ((self.elapsed / 60.0).round() as u64).max(1)
    }

    /// How far it is, for the middle of the table.
    pub fn time(&self) -> String {
        let took = self.took();
        let time = match (self.closed(), self.live()) {
            (true, _) => format!("Closed · took {took} min"),
            (_, false) if self.fruitless() => format!("No result · took {took} min"),
            (_, false) => format!("Finished · took {took} min"),
            _ => {
                let phase = self.phase_name();
                let gone = (self.elapsed / 60.0) as u64;
                format!("{phase} · {gone} of {} min", self.minutes)
            }
        };
        match self.follow_ups() {
            0 => time,
            at => format!("{} · {time}", self.round_name(at)),
        }
    }

    /// Whether something can be said now, and why not once it is too late.
    pub fn takes_words(&self) -> bool {
        let open = !self.grouped() || self.split_takes_words();
        self.live() && !self.lost() && self.phase != "revising" && open
    }

    /// As its task's card shows it; none without a task. Unlike [`Listed::talk`] it knows of an
    /// agent that waits for the user, and of a follow-up that came to nothing.
    pub fn talk(&self) -> Option<Talk> {
        let mut talk = Listed {
            id: self.id.clone(),
            phase: self.phase.clone(),
            cwd: Some(self.cwd.clone()),
            task: self.task.clone(),
            end_reason: self.end_reason.clone(),
            postman: self.postman.clone(),
            started_at: self.started_at,
            ended_at: self.ended_at,
            has_conclusion: self.concluded(),
            round: self.round,
            round_started_at: self.round_started_at,
            ..Listed::default()
        }
        .talk()?;
        let at_it = if talk.live { self.at_it() } else { Vec::new() };
        let stuck = at_it.into_iter().find(|(_, member)| member.stuck());
        if let (Some((name, _)), false) = (stuck, self.lost()) {
            (talk.words, talk.tone) = (format!("{name} needs you"), Tone::Wait);
        }
        if self.builds() {
            (talk.words, talk.tone) = self.build_summary();
            talk.needs = talk.tone == Tone::Wait;
        }
        if let Some(Waits::User(_)) = self.waits() {
            (talk.words, talk.tone) = ("Has a question for you".into(), Tone::Wait);
        }
        if self.fruitless() && !self.closed() {
            (talk.words, talk.tone) = ("No result".into(), Tone::Plain);
        }
        Some(talk)
    }
}

/// A discussion of a task, as the task's card on the board shows it (P5-266).
#[derive(Clone, Debug, PartialEq)]
pub struct Talk {
    pub id: String,
    pub task: String,
    pub cwd: String,
    pub started_at: f64,
    /// How it stands.
    pub words: String,
    pub tone: Tone,
    /// Neither ended nor closed.
    pub live: bool,
    /// What its time is counted from: when its round was started, or ended once it has.
    pub since: f64,
    /// It is one that writes the task and waits for the user: so does the task (P5-274b).
    pub needs: bool,
}

/// `ls`' line for a swarm, as far as paddock goes by it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Listed {
    pub id: String,
    pub topic: String,
    pub phase: String,
    /// None where ranch did not keep it.
    pub cwd: Option<String>,
    /// The task it is on, when it was started on one (P5-266).
    pub task: Option<String>,
    pub end_reason: Option<String>,
    pub postman: String,
    /// In Unix seconds.
    pub started_at: f64,
    pub ended_at: Option<f64>,
    /// Who takes part, by their numbers in `show`; the leader too.
    pub members: Vec<String>,
    pub has_conclusion: bool,
    /// Into how many groups it was split, the members by theirs: `g1/claude` (P5-279).
    pub groups: Option<usize>,
    /// As in [`Swarm`].
    pub round: Option<usize>,
    pub round_started_at: Option<f64>,
    /// As in [`Swarm`], for one that writes; the parts only how many there are, and how many of
    /// them are in.
    pub mode: Option<String>,
    #[serde(deserialize_with = "swarm_build::soft")]
    pub ask: Option<Ask>,
    #[serde(rename = "agents", deserialize_with = "swarm_build::soft")]
    pub most: usize,
    #[serde(deserialize_with = "swarm_build::soft")]
    pub minutes: f64,
    #[serde(deserialize_with = "swarm_build::soft")]
    pub parts: usize,
    #[serde(deserialize_with = "swarm_build::soft")]
    pub collected: usize,
}

impl Listed {
    /// The kinds of those who took part, the leads left out: each one's, or in a split one, where
    /// they are many, each kind once.
    pub fn kinds(&self) -> Vec<&str> {
        let ids = self.members.iter().map(|id| match self.groups {
            Some(_) => id.rsplit('/').next().unwrap_or_default(),
            None => id.as_str(),
        });
        let kinds = ids
            .filter(|id| ![LEADER, swarm_groups::HEAD].contains(id))
            .map(kind);
        let mut all: Vec<&str> = Vec::new();
        for kind in kinds {
            if self.groups.is_none() || !all.contains(&kind) {
                all.push(kind);
            }
        }
        all
    }

    /// How it ended, or that it did not yet.
    pub fn end(&self) -> (&str, Tone) {
        let closed = self.phase == "closed";
        if !closed && self.phase != "ended" && self.postman != "lost" {
            return ("Going on", Tone::Work);
        }
        if !closed {
            return ("Still open", Tone::Good);
        }
        let tone = match self.has_conclusion {
            true => Tone::Plain,
            false => Tone::Bad,
        };
        let words = match self.end_reason.as_deref() {
            None | Some("done") if self.has_conclusion => "Conclusion",
            Some("done") => "Finished",
            Some("stopped") => "Stopped",
            Some("timeout") => "Ran out of time",
            Some("failed") => "Couldn’t go on",
            Some(other) => other,
            None => "Closed",
        };
        (words, tone)
    }

    /// As its task's card shows it; none without a task, or where it is not known which
    /// repository's.
    pub fn talk(&self) -> Option<Talk> {
        let (task, cwd) = (self.task.clone()?, self.cwd.clone()?);
        let closed = self.phase == "closed";
        let live = !closed && self.phase != "ended";
        let (words, tone) = match self.has_conclusion {
            _ if live && self.postman == "lost" => ("Not running", Tone::Bad),
            _ if live => ("Discussing", Tone::Work),
            true => ("Conclusion ready", Tone::Good),
            false if closed => (self.end().0, Tone::Plain),
            false => ("No conclusion", Tone::Plain),
        };
        let (words, tone) = self.built().unwrap_or((words.to_owned(), tone));
        let ended = self.ended_at.filter(|_| !live);
        Some(Talk {
            id: self.id.clone(),
            task,
            cwd,
            started_at: self.started_at,
            needs: self.mode.is_some() && live && tone == Tone::Wait,
            words,
            tone,
            live,
            since: ended.or(self.round_started_at).unwrap_or(self.started_at),
        })
    }

    /// How long it took; with follow-ups how many, for the time between them is not known.
    pub fn length(&self, now: f64) -> String {
        match self.round.unwrap_or(1) {
            ..=1 => format!("{} min", self.took(now)),
            2 => "1 follow-up".into(),
            round => format!("{} follow-ups", round - 1),
        }
    }

    /// Its minutes by the clock, up to `now` while it goes on; at least one.
    pub fn took(&self, now: f64) -> u64 {
        let elapsed = self.ended_at.unwrap_or(now) - self.started_at;
        ((elapsed / 60.0).round() as u64).max(1)
    }
}

/// What an agent is doing and for how long, from what corral says of it: `show` does not.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Doing {
    pub since: Option<f64>,
    pub what: Option<String>,
}

/// What each of `agents` that works is doing, by its name.
pub fn doings(agents: &[Agent]) -> HashMap<String, Doing> {
    let works = agents
        .iter()
        .filter(|agent| of(agent).is_some() && agent.state.as_deref() == Some("working"));
    works
        .map(|agent| {
            let doing = Doing {
                since: agent.state_started.or(agent.turn_started),
                what: agent.last_tool.clone(),
            };
            (agent.name.clone(), doing)
        })
        .collect()
}

/// `41s`, `1m 11s`.
pub fn seconds(seconds: f64) -> String {
    let seconds = seconds.max(0.0) as u64;
    match seconds / 60 {
        0 => format!("{seconds}s"),
        minutes => format!("{minutes}m {}s", seconds % 60),
    }
}

/// What a stretch of a message is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// `@codex`: one of them.
    Name,
    /// `#7`: that message.
    Message(usize),
    /// `g1 #7`: that message of another board, the group's of this number (P5-279).
    Elsewhere(usize, usize),
    /// `window.rs:9244-48`: a place in a file.
    Place,
}

/// Files whose names are places without a line after them.
const SOURCES: [&str; 23] = [
    "rs", "md", "toml", "ts", "tsx", "js", "jsx", "py", "swift", "html", "css", "json", "sh",
    "yml", "yaml", "txt", "c", "h", "cpp", "go", "java", "kt", "sql",
];

/// Whose names a text has among its words, and which messages it means by their numbers.
#[derive(Clone, Copy, Debug, Default)]
pub struct Scope<'a> {
    pub members: &'a [Member],
    /// Whether `@用户` is a name too, as on the board of a swarm that writes (P5-284).
    pub user: bool,
    /// The last message on the board `#7` is of, and the group whose board that is when it is not
    /// the one at hand.
    pub last: usize,
    pub of: Option<usize>,
    /// The last one of each group, for `g1 #7`; none where no group is meant.
    pub groups: &'a [usize],
}

/// The marks in `text`, in order: names of `members`, `#n` up to `last`, and places in files.
pub fn marks(text: &str, members: &[Member], last: usize) -> Vec<(Range<usize>, Mark)> {
    let scope = Scope {
        members,
        last,
        ..Scope::default()
    };
    marks_in(text, scope)
}

/// [`marks`] in a text that may mean other boards too.
pub fn marks_in(text: &str, scope: Scope) -> Vec<(Range<usize>, Mark)> {
    let mut marks = Vec::new();
    let mut at = 0;
    while let Some(letter) = text[at..].chars().next() {
        let rest = &text[at..];
        let found = match letter {
            '@' => {
                let mut found = scope.members.iter().filter_map(|m| {
                    // A group is called by its name on the leads' board.
                    let group = swarm_groups::name(&m.id);
                    let ids = [Some(m.id.as_str()), group].into_iter().flatten();
                    ids.into_iter().find(|id| names(&rest[1..], id))
                });
                let user = Some(USER).filter(|id| scope.user && names(&rest[1..], id));
                found.next().or(user).map(|id| (1 + id.len(), Mark::Name))
            }
            '#' => {
                let digits = digits(&rest[1..]);
                let n = rest[1..1 + digits].parse().ok();
                n.filter(|n| (1..=scope.last).contains(n)).map(|n| {
                    let mark = match scope.of {
                        Some(group) => Mark::Elsewhere(group, n),
                        None => Mark::Message(n),
                    };
                    (1 + digits, mark)
                })
            }
            'g' | 'G' if let Some((len, group, n)) = cited(rest, scope.groups) => {
                Some((len, Mark::Elsewhere(group, n)))
            }
            _ if in_path(letter) => {
                let word = rest.find(|c| !in_path(c)).unwrap_or(rest.len());
                match place(rest, word) {
                    Some(len) => Some((len, Mark::Place)),
                    // On past the whole word, so that its tail is not looked at alone.
                    None => {
                        at += word;
                        continue;
                    }
                }
            }
            _ => None,
        };
        match found {
            Some((len, mark)) => {
                marks.push((at..at + len, mark));
                at += len;
            }
            None => at += letter.len_utf8(),
        }
    }
    marks
}

/// `g1 #7` or `Group 1 #7` where `text` begins: how long that is, the group and the number. `groups`
/// has the last of each.
fn cited(text: &str, groups: &[usize]) -> Option<(usize, usize, usize)> {
    let name = text.strip_prefix("Group ").or(text.strip_prefix('g'))?;
    let group: usize = name[..digits(name)].parse().ok()?;
    let after = &name[digits(name)..];
    let number = after.trim_start_matches(' ').strip_prefix('#')?;
    let n: usize = number[..digits(number)].parse().ok()?;
    let last = *groups.get(group.checked_sub(1)?)?;
    let len = text.len() - number.len() + digits(number);
    (1..=last).contains(&n).then_some((len, group, n))
}

/// Whether `text` begins with `id` and not with a longer name, as ranch tells `@claude-2` from
/// `@claude`. Another script may follow at once.
fn names(text: &str, id: &str) -> bool {
    let more = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_');
    let after = text.strip_prefix(id).filter(|_| !id.is_empty());
    after.is_some_and(|after| !(id.ends_with(more) && after.starts_with(more)))
}

fn in_path(letter: char) -> bool {
    letter.is_ascii_alphanumeric() || matches!(letter, '_' | '/' | '.' | '-' | '~')
}

fn digits(text: &str) -> usize {
    text.bytes().take_while(u8::is_ascii_digit).count()
}

/// How much of `text` is a file's name, `word` bytes of it, with the lines after it if any.
fn place(text: &str, word: usize) -> Option<usize> {
    let name = text[..word].trim_end_matches('.');
    let (stem, extension) = name.rsplit_once('.')?;
    let starts = extension.starts_with(|c: char| c.is_ascii_alphabetic());
    if stem.is_empty() || !starts || !extension.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    let after = &text[name.len()..];
    let first = after.strip_prefix(':').map_or(0, digits);
    if first == 0 {
        return SOURCES.contains(&extension).then_some(name.len());
    }
    let mut len = name.len() + 1 + first;
    // `9244-48`, `9244–48`.
    for dash in ["-", "–"] {
        let more = text[len..].strip_prefix(dash).map_or(0, digits);
        if more > 0 {
            len += dash.len() + more;
            break;
        }
    }
    Some(len)
}

/// Why a call did not do what it was asked: ranch's own words and its code, empty when ranch could
/// not be run or its answer could not be read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Refusal {
    pub code: String,
    pub message: String,
    pub exit: Option<i32>,
    /// `close`: the agents, by their names in corral, that could not be ended.
    pub failed: Vec<String>,
}

impl Refusal {
    /// To a question put as this ranch should take it: it knows no `swarm`.
    pub fn no_swarm(&self) -> bool {
        self.exit == Some(2) && self.code == "usage"
    }

    /// There is no such swarm.
    pub fn no_such(&self) -> bool {
        self.exit == Some(3)
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

/// The names the agents ranch could not end are called by on the page: `swarm/261231-1/leader`.
pub fn called(agents: &[String], members: &[Member]) -> String {
    let names: Vec<&str> = agents
        .iter()
        .map(|agent| {
            let member = members.iter().find(|member| member.agent == *agent);
            member.map_or(agent.as_str(), Member::name)
        })
        .collect();
    names.join(", ")
}

pub(crate) fn call<T: DeserializeOwned>(
    program: &str,
    args: &[&str],
    timeout: Duration,
    cancel: &AtomicBool,
) -> Result<T, Refusal> {
    let all: Vec<&str> = [&["swarm"], args].concat();
    // Started from an agent, paddock has its name; what the person says here is the person's.
    let theirs = ["CORRAL_NAME", "CORRAL_INSTANCE"].map(OsString::from);
    let output = crate::command::run_without_env(program, &all, None, &theirs, timeout, cancel)
        .map_err(|error| Refusal {
            message: format!("ranch did not run: {error:#}"),
            ..Refusal::default()
        })?;
    let exit = output.status.code();
    let unreadable = |why: String| Refusal {
        message: match why.trim() {
            "" => "ranch's answer could not be read".into(),
            why => format!("ranch's answer could not be read: {why}"),
        },
        exit,
        ..Refusal::default()
    };
    let said = || String::from_utf8_lossy(&output.stderr).trim().to_owned();
    let value: Value = serde_json::from_slice(&output.stdout).map_err(|_| unreadable(said()))?;
    if output.status.success() && value.get("ok") == Some(&Value::Bool(true)) {
        return serde_json::from_value(value).map_err(|error| unreadable(error.to_string()));
    }
    let text = |key| value.get(key).and_then(Value::as_str).map(str::to_owned);
    let (code, message) = (text("error"), text("message"));
    if code.is_none() && message.is_none() {
        return Err(unreadable(said()));
    }
    let failed = value.get("failed").and_then(Value::as_array);
    Err(Refusal {
        message: message.or_else(|| code.clone()).unwrap_or_default(),
        code: code.unwrap_or_default(),
        exit,
        failed: failed
            .into_iter()
            .flatten()
            .filter_map(|agent| agent.as_str().map(str::to_owned))
            .collect(),
    })
}

/// Every swarm there is, those closed too, the newest first.
pub fn list(program: &str, cancel: &AtomicBool) -> Result<Vec<Listed>, Refusal> {
    #[derive(Deserialize)]
    struct Swarms {
        swarms: Vec<Listed>,
    }
    call(program, &["ls"], TIMEOUT, cancel).map(|all: Swarms| all.swarms)
}

/// How the swarm `id` stands, with its messages after the one numbered `after`.
pub fn show(program: &str, id: &str, after: usize, cancel: &AtomicBool) -> Result<Swarm, Refusal> {
    let after = after.to_string();
    call(program, &["show", id, "--after", &after], TIMEOUT, cancel)
}

/// How often each member may speak and how many minutes they talk: what paddock lets be chosen.
/// Ranch itself sets no most (P5-267).
pub const TURNS: RangeInclusive<u32> = 1..=12;
pub const MINUTES: RangeInclusive<u32> = 5..=60;
/// How many minutes − and + take off or add.
pub const MINUTES_STEP: u32 = 5;

/// How long a swarm may go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// How often each member may speak, the first round included.
    pub turns: u32,
    /// How many minutes they talk before the leader wraps up.
    pub minutes: u32,
}

/// Ranch's own, when it is told none.
impl Default for Limits {
    fn default() -> Self {
        Limits {
            turns: 4,
            minutes: 20,
        }
    }
}

impl Limits {
    /// What Settings has.
    pub fn of(config: &crate::config::Config) -> Limits {
        Limits {
            turns: config.swarm_turns,
            minutes: config.swarm_minutes,
        }
    }
}

/// What a swarm is started with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Start {
    pub topic: String,
    pub with: Vec<Row>,
    pub cwd: String,
    pub limits: Limits,
}

/// A file with what was typed or chosen in it, only the person's to read, gone once it is dropped.
struct Topic(PathBuf);

impl Topic {
    fn new(text: &str) -> std::io::Result<Topic> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("paddock-swarm-{}-{n}.md", std::process::id());
        let path = std::env::temp_dir().join(name);
        let mut options = fs::OpenOptions::new();
        let mut file = options
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)?;
        // Dropped from here on, so gone too when it could not be written.
        let topic = Topic(path);
        file.write_all(text.as_bytes())?;
        Ok(topic)
    }
}

impl Drop for Topic {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// How ranch would split those chosen (P5-279).
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Plan {
    pub grouped: bool,
    /// How many agents it would open in all, those that lead counted too.
    pub agents: usize,
    /// Each group's, without its lead.
    pub groups: Vec<Vec<String>>,
}

fn passed(what: &str, text: &str) -> Result<Topic, Refusal> {
    Topic::new(text).map_err(|error| Refusal {
        message: format!("The {what} could not be passed on: {error}"),
        ..Refusal::default()
    })
}

/// Who takes part as ranch is told of it: an option and its value, and the file that is in, if it is
/// in one, to be kept until ranch has read it.
fn handed(with: &[Row], leader: &Choice) -> Result<(&'static str, String, Option<Topic>), Refusal> {
    Ok(match Handed::of(with, leader) {
        Handed::With(kinds) => ("--with", kinds, None),
        Handed::Roster(json) => {
            let roster = passed("agents", &json)?;
            let path = roster.0.to_string_lossy().into_owned();
            ("--roster", path, Some(roster))
        }
    })
}

/// Asks how those chosen would be split; nothing is opened.
pub fn plan(
    program: &str,
    with: &[Row],
    leader: &Choice,
    cancel: &AtomicBool,
) -> Result<Plan, Refusal> {
    let (option, value, _roster) = handed(with, leader)?;
    call(program, &["plan", option, &value], TIMEOUT, cancel)
}

/// Opens the agents and starts them on the topic; back once all are there. The topic goes in a
/// file: as an argument ranch would take one that begins with `-` for an option.
pub fn start(program: &str, start: &Start, cancel: &AtomicBool) -> Result<Swarm, Refusal> {
    start_on(program, start, &Choice::default(), None, None, cancel)
}

/// As [`start`], with what the leader runs on, and on the task `task` if there is one: ranch keeps
/// it with the swarm (P5-266). `advisor` is the controller its head lead can ask (P5-279b), by its
/// name in corral.
pub fn start_on(
    program: &str,
    start: &Start,
    leader: &Choice,
    task: Option<&str>,
    advisor: Option<&str>,
    cancel: &AtomicBool,
) -> Result<Swarm, Refusal> {
    let topic = passed("topic", &start.topic)?;
    let file = topic.0.to_string_lossy();
    let (option, with, _roster) = handed(&start.with, leader)?;
    let turns = start.limits.turns.to_string();
    let minutes = start.limits.minutes.to_string();
    let mut args = vec![
        "start",
        "--file",
        &file,
        option,
        &with,
        "--cwd",
        &start.cwd,
        "--turns",
        &turns,
        "--minutes",
        &minutes,
    ];
    args.extend(task.into_iter().flat_map(|task| ["--task", task]));
    args.extend((advisor.into_iter()).flat_map(|advisor| ["--advisor", advisor]));
    call(program, &args, OPENING, cancel)
}

/// Puts `text` on the board as it is.
pub fn tell(program: &str, id: &str, text: &str, cancel: &AtomicBool) -> Result<(), Refusal> {
    call::<Value>(program, &["tell", id, text], TIMEOUT, cancel).map(|_| ())
}

/// Asks those of a swarm that has a conclusion one thing more; back once they are at it.
pub fn ask(program: &str, id: &str, question: &str, cancel: &AtomicBool) -> Result<Swarm, Refusal> {
    call(program, &["ask", id, question], ASKING, cancel)
}

/// Answers the question `n` of the head lead's in the split swarm `id`; ranch takes the first
/// answer alone.
pub fn answer(
    program: &str,
    id: &str,
    n: usize,
    text: &str,
    cancel: &AtomicBool,
) -> Result<(), Refusal> {
    let args = ["answer", id, &n.to_string(), text];
    call::<Value>(program, &args, TIMEOUT, cancel).map(|_| ())
}

/// Calls nobody any more; there will be no conclusion.
pub fn stop(program: &str, id: &str, cancel: &AtomicBool) -> Result<(), Refusal> {
    call::<Value>(program, &["stop", id], TIMEOUT, cancel).map(|_| ())
}

/// Ends its agents. Those it could not end are in the refusal, and it can be asked again. What one
/// that wrote leaves where it is comes back (P5-274b).
pub fn close(program: &str, id: &str, cancel: &AtomicBool) -> Result<Kept, Refusal> {
    let closed: Value = call(program, &["close", id], CLOSING, cancel)?;
    Ok(serde_json::from_value(closed["kept"].clone()).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{os::unix::fs::PermissionsExt, path::Path};

    fn swarm(value: Value) -> Swarm {
        serde_json::from_value(value).unwrap()
    }

    fn sample() -> Swarm {
        swarm(json!({
            "ok": true, "id": "261231-1", "topic": "Which pane?", "cwd": "/demo",
            "phase": "discussing", "end_reason": null, "postman": "running",
            "opened_by": "用户", "started_at": 1798690000.0, "ended_at": null,
            "elapsed": 372, "minutes": 20, "turns": 4,
            "members": [
                {"id": "claude", "role": "member", "agent": "swarm/261231-1/claude",
                 "instance": "68fce5f1984e", "state": "waiting", "turns_left": 2, "problem": null},
                {"id": "codex", "role": "member", "agent": "swarm/261231-1/codex",
                 "instance": "0c1d2e3f4a5b", "state": "thinking", "turns_left": 2, "problem": null},
                {"id": "组长", "role": "leader", "agent": "swarm/261231-1/leader",
                 "instance": "1a2b3c4d5e6f", "state": "waiting", "turns_left": null, "problem": null}],
            "messages": [
                {"n": 1, "from": "claude", "role": "member", "at": 1798690100.0, "text": "one"},
                {"n": 2, "from": "组长", "role": "leader", "at": 1798690120.0, "text": "two"}],
            "last_n": 2, "draft": null, "conclusion": null
        }))
    }

    /// A `ranch` that keeps each argument it was given, whole, and the file after `--file`, then
    /// answers with `answer`.
    fn fake(name: &str, answer: &str, exit: i32) -> (PathBuf, String) {
        let dir = std::env::temp_dir().join(format!("paddock-swarm-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("answer"), answer).unwrap();
        let script = format!(
            r#"#!/bin/sh
cd '{}'
n=0
last=
for a in "$@"; do
  n=$((n+1))
  printf '%s' "$a" > "arg$n"
  [ "$last" = --file ] && cp "$a" topic && printf '%s' "$a" > topic-path
  last=$a
done
printf '%s' "$n" > count
printf '%s/%s' "$CORRAL_NAME" "$CORRAL_INSTANCE" > who
/bin/cat answer
exit {exit}
"#,
            dir.display()
        );
        let program = dir.join("ranch");
        fs::write(&program, script).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        (dir.clone(), program.display().to_string())
    }

    fn args(dir: &Path) -> Vec<String> {
        let count: usize = fs::read_to_string(dir.join("count"))
            .unwrap()
            .parse()
            .unwrap();
        (1..=count)
            .map(|n| fs::read_to_string(dir.join(format!("arg{n}"))).unwrap())
            .collect()
    }

    static NEVER: AtomicBool = AtomicBool::new(false);

    #[test]
    fn the_list_says_how_each_ended() {
        let lines = json!([
            {"id": "a-9", "topic": "t", "cwd": null, "task": null, "phase": "discussing",
                "end_reason": null, "postman": "running", "started_at": 1000.0, "ended_at": null,
                "members": ["claude", "组长"], "has_conclusion": false, "mood": 1},
            {"phase": "voting", "postman": "resting"},
            {"phase": "discussing", "postman": "lost"},
            {"phase": "ended", "end_reason": "done", "has_conclusion": true},
            {"phase": "closed", "end_reason": "done", "has_conclusion": true,
                "started_at": 1000.0, "ended_at": 1370.0},
            {"phase": "closed", "end_reason": "timeout"},
            {"phase": "closed", "end_reason": "stopped"},
            {"phase": "closed", "end_reason": "failed"},
            {"phase": "closed", "end_reason": "power_cut"},
            {"phase": "closed", "end_reason": "eclipse", "has_conclusion": true},
        ]);
        let lines: Vec<Listed> = serde_json::from_value(lines).unwrap();
        let ends: Vec<_> = lines.iter().map(Listed::end).collect();
        assert_eq!(
            ends,
            [
                ("Going on", Tone::Work),
                ("Going on", Tone::Work),
                ("Still open", Tone::Good),
                ("Still open", Tone::Good),
                ("Conclusion", Tone::Plain),
                ("Ran out of time", Tone::Bad),
                ("Stopped", Tone::Bad),
                ("Couldn’t go on", Tone::Bad),
                ("power_cut", Tone::Bad),
                ("eclipse", Tone::Plain),
            ]
        );
        // Until now while it goes on.
        assert_eq!((lines[0].took(1600.0), lines[4].took(9e9)), (10, 6));
        assert_eq!(lines[0].took(1001.0), 1);
    }

    #[test]
    fn a_tasks_card_says_how_its_swarm_stands() {
        let on = |more: Value| {
            let mut line = json!({"id": "a-1", "task": "P1-1", "cwd": "/demo",
                "phase": "closed", "started_at": 1000.0, "ended_at": 1370.0});
            for (key, value) in more.as_object().unwrap() {
                line[key] = value.clone();
            }
            let line: Listed = serde_json::from_value(line).unwrap();
            line.talk()
        };
        let says = |more| {
            let talk = on(more).unwrap();
            (talk.words, talk.tone, talk.live, talk.since)
        };
        let live = json!({"phase": "voting", "postman": "running", "ended_at": null});
        assert_eq!(says(live), ("Discussing".into(), Tone::Work, true, 1000.0));
        let lost = json!({"phase": "discussing", "postman": "lost", "ended_at": null});
        assert_eq!(says(lost), ("Not running".into(), Tone::Bad, true, 1000.0));
        for phase in ["ended", "closed"] {
            let done = json!({"phase": phase, "has_conclusion": true, "end_reason": "done"});
            assert_eq!(
                says(done),
                ("Conclusion ready".into(), Tone::Good, false, 1370.0)
            );
        }
        let none = json!({"phase": "ended", "end_reason": "timeout"});
        assert_eq!(says(none).0, "No conclusion");
        for (reason, words) in [
            ("timeout", "Ran out of time"),
            ("stopped", "Stopped"),
            ("failed", "Couldn’t go on"),
            ("eclipse", "eclipse"),
        ] {
            let (said, tone, ..) = says(json!({"end_reason": reason}));
            assert_eq!((said.as_str(), tone), (words, Tone::Plain));
        }
        // On none, or nobody knows which repository's.
        assert_eq!(on(json!({"task": null})), None);
        assert_eq!(on(json!({"cwd": null})), None);

        // Followed, it is known who waits for the user; not once the postman is lost or it is over.
        let mut swarm = sample();
        swarm.task = Some("P1-1".into());
        swarm.postman = "running".into();
        swarm.phase = "discussing".into();
        swarm.members[0].state = "needs_you".into();
        let name = swarm.members[0].name().to_owned();
        let talk = swarm.talk().unwrap();
        assert_eq!(
            (talk.words, talk.tone),
            (format!("{name} needs you"), Tone::Wait)
        );
        swarm.postman = "lost".into();
        assert_eq!(swarm.talk().unwrap().words, "Not running");
    }

    #[test]
    fn what_is_typed_reaches_ranch_as_it_is() {
        let texts = [
            "-n 先不管远端",
            "--after 3",
            "它说 \"别抢\"，'真的'？ $(touch oops) `id` $HOME \\n",
            "first line\nsecond line\n\n  last, indented ",
        ];
        for (n, text) in texts.into_iter().enumerate() {
            let (dir, ranch) = fake(&format!("tell{n}"), r#"{"ok":true,"id":"a-1","n":3}"#, 0);
            tell(&ranch, "a-1", text, &NEVER).unwrap();
            assert_eq!(args(&dir), ["swarm", "tell", "a-1", text]);
            assert_eq!(fs::read_to_string(dir.join("who")).unwrap(), "/");

            let answer = sample();
            let shown = json!({"ok": true, "id": answer.id, "topic": text});
            let (at, ranch) = fake(&format!("start{n}"), &shown.to_string(), 0);
            let asked = Start {
                topic: text.into(),
                with: vec!["claude".into(), "agy".into()],
                cwd: "/a folder/it's".into(),
                limits: Limits {
                    turns: 12,
                    minutes: 5,
                },
            };
            assert_eq!(start(&ranch, &asked, &NEVER).unwrap().topic, text);
            let args = args(&at);
            assert_eq!(args[..3], ["swarm", "start", "--file"]);
            assert_eq!(
                args[4..],
                [
                    "--with",
                    "claude,agy",
                    "--cwd",
                    "/a folder/it's",
                    "--turns",
                    "12",
                    "--minutes",
                    "5"
                ]
            );
            assert_eq!(fs::read_to_string(at.join("topic")).unwrap(), text);
            // The file it went in is gone.
            assert!(!Path::new(&args[3]).exists());
            for dir in [dir, at] {
                assert!(!dir.join("oops").exists());
                fs::remove_dir_all(dir).unwrap();
            }
        }
    }

    #[test]
    fn what_ranch_refuses_comes_back_in_its_words() {
        let refused = r#"{"ok":false,"error":"denied","message":"组长已开始改定，不能再插话"}"#;
        let (dir, ranch) = fake("refused", refused, 4);
        let why = tell(&ranch, "a-1", "wait", &NEVER).unwrap_err();
        assert_eq!(why.to_string(), "组长已开始改定，不能再插话");
        assert!(!why.no_swarm() && !why.no_such());
        assert_eq!(stop(&ranch, "a-1", &NEVER).unwrap_err(), why);
        fs::remove_dir_all(dir).unwrap();

        let part = r#"{"ok":false,"error":"close_failed","message":"还有 agent 没关掉，请重试解散","id":"261231-1","closed":["swarm/261231-1/claude"],"failed":["swarm/261231-1/codex","swarm/261231-1/leader"]}"#;
        let (dir, ranch) = fake("part", part, 1);
        let why = close(&ranch, "261231-1", &NEVER).unwrap_err();
        assert_eq!(called(&why.failed, &sample().members), "codex, Lead");
        fs::remove_dir_all(dir).unwrap();

        // An older ranch knows no such command; one that is not there is told apart from it.
        let old = r#"{"ok":false,"error":"usage","message":"unknown command"}"#;
        let (dir, ranch) = fake("old", old, 2);
        assert!(list(&ranch, &NEVER).unwrap_err().no_swarm());
        fs::remove_dir_all(dir).unwrap();
        let why = list("/nowhere/ranch", &NEVER).unwrap_err();
        assert!(!why.no_swarm() && why.message.starts_with("ranch did not run"));
        let (dir, ranch) = fake("noise", "not json", 0);
        let why = show(&ranch, "a-1", 0, &NEVER).unwrap_err();
        assert_eq!(why.message, "ranch's answer could not be read");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn messages_only_come_after_those_there_are() {
        let mut now = sample();
        assert_eq!(now.read(), 2);
        // One it asked for again, one that is new, and everything else as it is now.
        let mut next = sample();
        next.phase = "concluding".into();
        next.elapsed = 400.0;
        next.messages = vec![
            Message {
                n: 2,
                text: "two".into(),
                ..Message::default()
            },
            Message {
                n: 3,
                text: "three".into(),
                ..Message::default()
            },
        ];
        now.take(next);
        let told: Vec<_> = now.messages.iter().map(|m| (m.n, &*m.text)).collect();
        assert_eq!(told, [(1, "one"), (2, "two"), (3, "three")]);
        assert_eq!(
            (&*now.phase, now.elapsed, now.read()),
            ("concluding", 400.0, 3)
        );
        // Nothing new.
        now.take(Swarm {
            messages: Vec::new(),
            ..sample()
        });
        assert_eq!(now.messages.len(), 3);
    }

    #[test]
    fn what_ranch_adds_later_is_shown_by_its_own_name() {
        let mut later = serde_json::to_value(json!({
            "ok": true, "id": "270101-1", "topic": "t", "cwd": "/d", "phase": "voting",
            "end_reason": null, "postman": "resting", "elapsed": 61.5, "minutes": 20, "turns": 4,
            "ballots": {"claude": 1},
            "members": [
                {"id": "codex", "role": "member", "agent": "swarm/270101-1/codex",
                 "state": "splitting_work", "turns_left": 1, "mood": "fine"},
                {"id": "judge", "role": "judge", "agent": "swarm/270101-1/judge",
                 "state": "waiting", "turns_left": null}],
            "messages": [{"n": 1, "from": "judge", "role": "judge", "at": 1.0, "text": "vote", "to": []}],
            "last_n": 1
        }))
        .unwrap();
        let now = swarm(later.clone());
        assert!(now.live() && now.takes_words());
        assert_eq!(now.steps(), [Step::Now("voting".into())]);
        assert_eq!(now.phase_name(), "voting");
        assert_eq!(now.word(&now.members[0]), "splitting_work");
        assert_eq!(now.tone(&now.members[0]), Tone::Plain);
        assert_eq!(
            (now.members[1].name(), now.members[1].kind()),
            ("judge", "judge")
        );
        assert_eq!(now.headline().1, ".");
        assert_eq!(now.summary().0, "Waiting");
        assert_eq!(now.messages[0].role, "judge");

        later["phase"] = json!("ended");
        later["end_reason"] = json!("power_cut");
        let now = swarm(later);
        assert_eq!(now.steps(), [Step::End("power_cut".into(), false)]);
        assert_eq!(now.why_none(), "power_cut");
        assert_eq!(now.headline().1, "It ended without a conclusion.");
    }

    #[test]
    fn how_it_stands_is_said_in_a_few_words() {
        let mut now = sample();
        let said = |now: &Swarm| {
            let (who, rest, tone) = now.headline();
            (format!("{who}{rest}"), tone, now.summary().0)
        };
        let is = |words: &str, tone, row: &str| (words.to_owned(), tone, row.to_owned());
        assert_eq!(
            said(&now),
            is("codex is thinking.", Tone::Work, "codex is thinking")
        );
        assert_eq!(now.worst(), Tone::Work);
        now.members[0].state = "thinking".into();
        assert_eq!(
            said(&now),
            is("2 are thinking.", Tone::Work, "2 are thinking")
        );
        now.members[2].state = "needs_you".into();
        assert_eq!(
            said(&now),
            is("Lead needs you.", Tone::Wait, "Lead needs you")
        );
        assert_eq!(now.worst(), Tone::Wait);
        now.postman = "lost".into();
        assert_eq!(
            said(&now),
            is(
                "Nobody will be called any more.",
                Tone::Plain,
                "Not running"
            )
        );
        assert!(!now.takes_words());
        now.phase = "ended".into();
        now.end_reason = Some("failed".into());
        assert_eq!(
            said(&now),
            is(
                "It ended without a conclusion.",
                Tone::Plain,
                "No conclusion"
            )
        );
        assert_eq!(now.paper(), None);
        now.draft = Some("## a".into());
        assert_eq!(now.paper(), Some("## a"));
        now.conclusion = Some("## b".into());
        now.end_reason = Some("done".into());
        assert_eq!(now.paper(), Some("## b"));
        assert_eq!(
            said(&now),
            is("The conclusion is ready.", Tone::Plain, "Conclusion ready")
        );
        assert_eq!(now.steps().len(), 6);
        now.phase = "closed".into();
        assert_eq!(said(&now), is("Closed.", Tone::Plain, "Closed"));
        assert_eq!(now.word(&now.members[0]), "Closed");
        assert_eq!(now.worst(), Tone::Plain);
        // The leader sits first, whatever its place in the list.
        let seats: Vec<_> = now.seats().iter().map(|seat| seat.name()).collect();
        assert_eq!(seats, ["Lead", "claude", "codex"]);
    }

    #[test]
    fn names_messages_and_places_are_found_in_the_words() {
        let mut members = sample().members;
        members.push(Member {
            id: "codex-2".into(),
            ..Member::default()
        });
        let found = |text: &str| -> Vec<(String, Mark)> {
            let marks = marks(text, &members, 12);
            let words = |(range, mark): (Range<usize>, Mark)| (text[range].to_owned(), mark);
            marks.into_iter().map(words).collect()
        };
        let named = |text: &str, mark| (text.to_owned(), mark);
        assert_eq!(
            found(
                "@组长 看 #7、#99：（viewer.rs:47-52），@codex-2 和@codex 见 app/src/layout.rs。"
            ),
            [
                named("@组长", Mark::Name),
                named("#7", Mark::Message(7)),
                named("viewer.rs:47-52", Mark::Place),
                named("@codex-2", Mark::Name),
                named("@codex", Mark::Name),
                named("app/src/layout.rs", Mark::Place),
            ]
        );
        assert_eq!(
            found("See Makefile.am:12, window.rs:9244–48."),
            [
                named("Makefile.am:12", Mark::Place),
                named("window.rs:9244–48", Mark::Place)
            ]
        );
        assert!(found("v1.5 at 11:47, e.g. a.m. or 3/4; @nobody #0 #x ...").is_empty());
    }

    #[test]
    fn a_longer_name_is_not_taken_for_a_shorter_one() {
        let member = |id: &str| Member {
            id: id.into(),
            ..Member::default()
        };
        let one = [member("claude"), member(LEADER)];
        assert!(marks("@claude-2 and @claudette", &one, 0).is_empty());
        let two = [member("claude"), member("claude-2"), member(LEADER)];
        let text = "@claude-2请接话，@claude，轮到你了 @组长a @claude-20";
        let marks: Vec<_> = marks(text, &two, 0).into_iter().collect();
        let found: Vec<&str> = marks.into_iter().map(|(at, _)| &text[at]).collect();
        assert_eq!(found, ["@claude-2", "@claude", "@组长"]);
    }

    #[test]
    fn what_each_runs_on_is_said_and_a_chosen_model_is_suspected() {
        let mut now = sample();
        assert_eq!(
            now.about(&now.members[1]),
            "codex: Thinking, 2 left\nDefault model and effort"
        );
        now.members[1].state = "failed".into();
        now.members[1].problem = Some("出错停下了".into());
        assert_eq!(
            now.about(&now.members[1]),
            "codex: Stopped working, 2 left\nDefault model and effort\n出错停下了"
        );
        now.members[1].effort = Some("high".into());
        assert!(
            now.about(&now.members[1])
                .contains("\nDefault model · high\n")
        );
        now.members[1].model = Some("gpt-7".into());
        assert_eq!(
            now.about(&now.members[1]),
            "codex: Stopped working, 2 left\ngpt-7 · high\nStopped on an error. Check the model’s name."
        );
    }

    #[test]
    fn a_number_is_nothing_ranch_could_take_for_an_option() {
        assert!(valid_id("261231-1"));
        for bad in ["", "-1", "--file", "a b", "a\nb"] {
            assert!(!valid_id(bad), "{bad:?}");
        }
        assert_eq!(
            (kind("组长"), kind("agy-2"), kind("canter")),
            ("claude", "agy", "canter")
        );
        assert_eq!(
            (seconds(9.9), seconds(71.0)),
            ("9s".into(), "1m 11s".into())
        );
    }

    #[test]
    fn closing_says_what_is_kept() {
        let closes = |conclusion: Option<&str>, draft: Option<&str>| {
            let member = Member {
                state: "waiting".into(),
                ..Member::default()
            };
            let swarm = Swarm {
                members: vec![member.clone(), member],
                conclusion: conclusion.map(str::to_owned),
                draft: draft.map(str::to_owned),
                ..Swarm::default()
            };
            swarm.closes()
        };
        assert_eq!(
            closes(Some("By pane."), Some("By pane?")),
            "Closes its 2 agents. The board and conclusion are kept."
        );
        assert_eq!(
            closes(None, Some("By pane?")),
            "Closes its 2 agents. The board and draft are kept."
        );
        assert_eq!(
            closes(None, Some(" \n")),
            "Closes its 2 agents. The board is kept."
        );
        assert_eq!(
            closes(None, None),
            "Closes its 2 agents. The board is kept."
        );
    }

    /// [`sample`] in its second round, changed by `with`; `reason` and `conclusion` are that
    /// round's, as ranch tells of them (R91).
    fn followed(phase: &str, reason: Option<&str>, conclusion: Option<&str>, with: Value) -> Swarm {
        let mut value = json!({
            "id": "261231-1", "topic": "Which pane?", "cwd": "/demo", "task": "P1-1",
            "phase": phase, "end_reason": (phase == "ended").then_some("done"),
            "postman": "running", "started_at": 1000.0, "ended_at": null,
            "elapsed": 90, "minutes": 10, "turns": 2, "round": 2, "round_started_at": 9000.0,
            "rounds": [
                {"round": 1, "question": null, "first_n": 1, "started_at": 1000.0,
                    "ended_at": 1900.0, "end_reason": "done", "conclusion": "By pane."},
                {"round": 2, "question": "And beyond?", "first_n": 3, "started_at": 9000.0,
                    "ended_at": null, "end_reason": reason, "conclusion": conclusion}],
            "draft": null, "conclusion": conclusion.unwrap_or("By pane.")
        });
        for (key, more) in with.as_object().unwrap() {
            value[key] = more.clone();
        }
        swarm(value)
    }

    #[test]
    fn a_follow_up_without_a_result_is_not_called_finished() {
        let said = |swarm: &Swarm| {
            let (who, rest, _) = swarm.headline();
            let ((row, tone), (strong, more)) = (swarm.summary(), swarm.over());
            (format!("{who}{rest}"), row, tone, format!("{strong}{more}"))
        };
        let good = followed("ended", Some("done"), Some("By name."), json!({}));
        let (head, row, tone, bar) = said(&good);
        assert_eq!(head, "The new conclusion is ready.");
        assert_eq!((&*row, tone), ("New conclusion ready", Tone::Good));
        assert_eq!(bar, "Finished.");
        assert_eq!(good.result_notice(false), "New conclusion ready");
        assert_eq!(good.time(), "Follow-up · Finished · took 2 min");
        // No first round in it.
        let steps = good.steps();
        assert_eq!(steps[0], Step::Was("Discussion".into()));
        assert_eq!(steps.last(), Some(&Step::End("Finished".into(), true)));

        let stands = "The conclusion from before still stands.";
        for (reason, word, why) in [
            ("stopped", "You stopped it", "You stopped the follow-up."),
            (
                "timeout",
                "Ran out of time",
                "The follow-up ran out of time.",
            ),
            (
                "failed",
                "It couldn’t go on",
                "The follow-up couldn’t go on.",
            ),
            ("eclipse", "eclipse", "eclipse."),
        ] {
            let bad = followed("ended", Some(reason), None, json!({"draft": "By name?"}));
            let (head, row, tone, bar) = said(&bad);
            assert_eq!(head, "The follow-up has no result.");
            assert_eq!((&*row, tone), ("No result", Tone::Bad));
            assert_eq!(bar, format!("No result. {why} {stands}"));
            assert_eq!(bad.steps(), [Step::End(word.into(), false)]);
            assert_eq!(bad.time(), "Follow-up · No result · took 2 min");
            assert_eq!(
                bad.result_notice(false),
                format!("Follow-up has no result · {word}")
            );
            // Nor once it is closed.
            let closed = followed("closed", Some(reason), None, json!({}));
            assert_eq!(closed.steps(), [Step::End(word.into(), false)]);
        }
    }

    #[test]
    fn a_follow_ups_time_is_counted_from_its_own_start() {
        let live = followed("discussing", None, None, json!({}));
        assert_eq!(live.time(), "Follow-up · Discussion · 1 of 10 min");
        assert_eq!(
            live.steps(),
            [
                Step::Now("Discussion".into()),
                Step::Next("Draft".into()),
                Step::Next("Review".into()),
                Step::Next("Final".into())
            ]
        );
        let talk = live.talk().unwrap();
        assert_eq!((&*talk.words, talk.since), ("Discussing", 9000.0));
        let mut line = json!({"id": "a-1", "task": "P1-1", "cwd": "/demo", "phase": "discussing",
            "postman": "running", "started_at": 1000.0, "round": 2, "round_started_at": 9000.0,
            "ended_at": null, "has_conclusion": true});
        let talk = |line: &Value| -> Talk {
            let line: Listed = serde_json::from_value(line.clone()).unwrap();
            line.talk().unwrap()
        };
        assert_eq!(talk(&line).since, 9000.0);
        (line["phase"], line["ended_at"]) = (json!("ended"), json!(9500.0));
        assert_eq!(talk(&line).since, 9500.0);
        // An older ranch tells of no rounds.
        for key in ["round", "round_started_at", "ended_at"] {
            line[key] = Value::Null;
        }
        line["phase"] = json!("discussing");
        assert_eq!(talk(&line).since, 1000.0);
    }
}
