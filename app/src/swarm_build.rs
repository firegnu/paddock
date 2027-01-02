//! A swarm that writes a task instead of discussing one (DESIGN §13 P5-274b): `mode` is `build`.
//! Its lead splits the task into parts once it read the code, and waits; nobody writes before the
//! user starts the plan. From then on it takes the parts in one after another, adds some, drops
//! some and finds others for them, and asks the user ([`Ask`]) only when it wants more agents or
//! more time than it was given. What is here is how all that is told in words; what ranch calls a
//! phase or a state paddock does not know is shown by ranch's own word.
//!
//! In ranch's words a part is `parts[]`. Here it is a [`Job`], for a part of a swarm already is
//! one of the groups of a split one ([`crate::swarm_groups`]).
use crate::swarm::{
    Listed, Member, Message, Refusal, Step, Swarm, TIMEOUT, Tone, USER, call, name,
};
use serde::{Deserialize, Deserializer, de::DeserializeOwned};
use serde_json::Value;
use std::{ops::RangeInclusive, sync::atomic::AtomicBool, time::Duration};

/// What `mode` says of one.
const MODE: &str = "build";

/// How many may write at once, and for how many minutes, as far as the page's own buttons go.
pub const AGENTS: RangeInclusive<usize> = 1..=10;
pub const MINUTES: RangeInclusive<u32> = 15..=240;
pub const MINUTES_STEP: u32 = 15;

/// How long ending one agent or all of them may take, which it does before it answers.
const ENDING: Duration = Duration::from_secs(180);

/// What the lead is told when the user leaves the limits as they are.
pub const STAY: &str = "先不加";

/// A value, or its default where ranch says `null` or something else than is known here.
pub(crate) fn soft<'de, D, T>(from: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned + Default,
{
    let value = Value::deserialize(from)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// What the lead waits for the user to decide: one thing at a time.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Ask {
    /// One more each time it asks.
    pub n: usize,
    /// `plan`: how the task is split. `limit`: it wants to go over what it was given.
    pub kind: String,
    /// Why.
    pub text: String,
    /// Of a `limit`, how many in all it wants; what is to stay is as it is.
    #[serde(deserialize_with = "soft")]
    pub agents: usize,
    #[serde(deserialize_with = "soft")]
    pub minutes: f64,
}

/// A part of the task.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Job {
    pub n: usize,
    pub title: String,
    #[serde(deserialize_with = "soft")]
    pub detail: String,
    /// Who does it; none while nobody does.
    pub member: Option<String>,
    /// Those that have to be in before it.
    pub after: Vec<usize>,
    /// What the lead thinks it will change, and what it says it is changing now.
    pub files_hint: Vec<String>,
    pub files: Vec<String>,
    /// Only whether there is one is gone by: the first plan's have none.
    #[serde(deserialize_with = "soft")]
    pub added_at: Value,
    /// `waiting`, `working`, `submitted`, `collected`, `stuck`, `dropped` or `stopped`.
    pub state: String,
    #[serde(deserialize_with = "soft")]
    pub problem: String,
    /// The members it waits for: for a word, or to be done with a file.
    pub waiting_for: Vec<String>,
    /// How many times the lead sent it back.
    pub returns: usize,
    /// None before it was begun.
    pub branch: Option<String>,
    /// What its writer said when handing it in.
    #[serde(deserialize_with = "soft")]
    pub report: String,
    /// Each time somebody wrote it, in order (R99); none with an older ranch.
    #[serde(deserialize_with = "soft")]
    pub runs: Option<Vec<Run>>,
}

/// A time somebody wrote a part, in Unix seconds.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Run {
    pub member: String,
    pub started_at: f64,
    /// When it was handed in.
    pub submitted_at: Option<f64>,
    pub ended_at: Option<f64>,
    /// How it ended: `collected`, `returned`, `conflict`, `dropped`, `left` or `stopped`.
    pub result: Option<String>,
}

impl Job {
    /// Whom it waits for: `codex, pi`.
    fn whom(&self) -> String {
        let whom: Vec<_> = self.waiting_for.iter().map(|id| name(id)).collect();
        whom.join(", ")
    }

    pub fn later(&self) -> bool {
        !self.added_at.is_null()
    }

    pub fn dropped(&self) -> bool {
        self.state == "dropped"
    }

    pub fn collected(&self) -> bool {
        self.state == "collected"
    }

    /// How often it was sent back, once it is in.
    pub fn sent_back(&self) -> Option<String> {
        match self.returns {
            _ if !self.collected() => None,
            0 => None,
            1 => Some("sent back once".into()),
            2 => Some("sent back twice".into()),
            times => Some(format!("sent back {times} times")),
        }
    }
}

/// What closing left where it was.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Kept {
    pub worktrees: Vec<KeptTree>,
    pub branches: Vec<KeptBranch>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct KeptTree {
    pub member: String,
    pub path: String,
    #[serde(deserialize_with = "soft")]
    pub message: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct KeptBranch {
    pub n: usize,
    pub name: String,
}

/// What became of telling the agent that opened a swarm that it is over.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Notice {
    /// `waiting`, `sent`, `unconfirmed`, `gone`, `lost` or `none`.
    pub state: String,
    /// In Unix seconds.
    #[serde(deserialize_with = "soft")]
    pub at: Option<f64>,
}

/// The limits that are to be others than they are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bounds {
    pub agents: Option<usize>,
    pub minutes: Option<u32>,
}

impl Bounds {
    pub fn is_none(&self) -> bool {
        self.agents.is_none() && self.minutes.is_none()
    }
}

/// What the user decides about one that goes on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    /// Yes to the ask `n`; a plan under other limits than it was made for, which go first.
    Approve(usize, Bounds),
    /// No to it, and what to do instead.
    Reject(usize, String),
    Limit(Bounds),
    /// Ends this one's agent.
    StopOne(String),
}

/// What the lead asks for, when it is allowed `agents` and `minutes`.
fn wants(ask: &Ask, agents: usize, minutes: f64) -> String {
    let more = ask.agents.saturating_sub(agents);
    let longer = (ask.minutes - minutes).max(0.0).ceil();
    match (ask.kind.as_str(), more) {
        ("plan", _) => "Look at the plan".into(),
        ("limit", 1..) if longer > 0.0 => "Wants more agents and time".into(),
        ("limit", 1) => "Wants one more agent".into(),
        ("limit", 1..) => format!("Wants {more} more agents"),
        ("limit", 0) if longer > 0.0 => format!("Wants {longer} more minutes"),
        _ => "Wants an answer".into(),
    }
}

/// How one ended that got `done` of `all` parts in.
fn ended(reason: Option<&str>, (done, all): (usize, usize)) -> (String, Tone) {
    let words = match reason {
        Some("done") if done > 0 && done == all => {
            return ("All parts are in".into(), Tone::Good);
        }
        Some("done") if done > 0 => {
            return (format!("Finished with {done} of {all} in"), Tone::Bad);
        }
        Some("done") => "Finished with nothing in",
        Some("timeout") => "Ran out of time",
        Some("stopped") => "Stopped",
        Some("halted") => "The lead called it off",
        Some("failed") => "Couldn’t go on",
        Some(other) => other,
        None => "Ended",
    };
    (words.into(), Tone::Bad)
}

fn parts_done((done, all): (usize, usize)) -> (String, Tone) {
    (format!("{done} of {all} parts done"), Tone::Work)
}

impl Swarm {
    /// Whether it writes a task.
    pub fn builds(&self) -> bool {
        self.mode.as_deref() == Some(MODE)
    }

    /// Everybody but the lead, those who left too.
    pub fn writers(&self) -> impl Iterator<Item = &Member> {
        self.members.iter().filter(|member| !member.leader())
    }

    /// How many parts are in, and of how many: one that was dropped is not missing.
    pub fn done_of(&self) -> (usize, usize) {
        let counted = self.jobs.iter().filter(|job| !job.dropped());
        let done = counted.clone().filter(|job| job.collected()).count();
        (done, counted.count())
    }

    pub fn job(&self, n: usize) -> Option<&Job> {
        self.jobs.iter().find(|job| job.n == n)
    }

    /// How many agents the plan has.
    pub fn needs(&self) -> usize {
        self.writers().filter(|member| member.here()).count()
    }

    /// What the lead waits for the user to decide, while ranch still takes an answer.
    pub fn asks(&self) -> Option<&Ask> {
        let ask = self.ask.as_ref().filter(|_| self.builds());
        ask.filter(|_| self.live() && !self.lost())
    }

    /// The plan is there, and nobody writes yet.
    pub fn planned(&self) -> bool {
        self.asks().is_some_and(|ask| ask.kind == "plan")
    }

    /// The parts that could be begun, if somebody were on them.
    pub fn unowned(&self) -> Vec<&Job> {
        let jobs = self.jobs.iter().filter(|_| self.live());
        jobs.filter(|job| job.state == "waiting" && job.member.is_none())
            .filter(|job| job.waiting_for.is_empty() && self.before(job).is_empty())
            .collect()
    }

    /// The parts that have to be in before `job`, and are not.
    fn before(&self, job: &Job) -> Vec<usize> {
        let missing = |n: &&usize| !self.job(**n).is_some_and(Job::collected);
        job.after.iter().filter(missing).copied().collect()
    }

    /// Who has `job` in hand.
    pub fn on(&self, job: &Job) -> Option<&Member> {
        let member = self.member(job.member.as_deref()?)?;
        (member.job == Some(job.n)).then_some(member)
    }

    /// Whether who has `job` in hand stopped until another is done with a file or answers. Some
    /// write on meanwhile.
    pub fn held(&self, job: &Job) -> bool {
        let member = job.member.as_deref().and_then(|id| self.member(id));
        let still = member.is_some_and(|member| member.state != "thinking");
        job.state == "working" && !job.waiting_for.is_empty() && still
    }

    /// What is not in of those that were begun: where each is kept.
    pub fn unfinished(&self) -> Vec<&str> {
        let left = self.jobs.iter();
        let left = left.filter(|job| !job.collected() && !job.dropped());
        left.filter_map(|job| job.branch.as_deref()).collect()
    }

    /// What is kept once the user saw what the lead waits for, as [`Swarm::question_key`].
    pub fn ask_key(&self) -> Option<String> {
        Some(format!("{}!{}", self.id, self.asks()?.n))
    }

    /// What the Inbox says of it.
    pub(crate) fn ask_notice(&self) -> Option<String> {
        let ask = self.asks()?;
        let why = ask.text.trim();
        Some(match ask.kind.as_str() {
            "plan" => format!("The plan is ready. {why}"),
            _ => format!("{}. {why}", self.wanted(ask)),
        })
    }

    /// `The lead wants one more agent`.
    fn wanted(&self, ask: &Ask) -> String {
        let words = wants(ask, self.most, self.minutes);
        words.replacen('W', "The lead w", 1)
    }

    /// How it stands in few words, over as if it were not closed.
    pub(crate) fn build_summary(&self) -> (String, Tone) {
        if !self.live() {
            return ended(self.end_reason.as_deref(), self.done_of());
        }
        if self.lost() {
            return ("Not running".into(), Tone::Bad);
        }
        if let Some(ask) = self.asks() {
            return (wants(ask, self.most, self.minutes), Tone::Wait);
        }
        if let Some(stuck) = self.stuck().first() {
            return (format!("{} needs you", stuck.name()), Tone::Wait);
        }
        match self.phase.as_str() {
            "planning" => ("Reading the code".into(), Tone::Work),
            "building" => parts_done(self.done_of()),
            "finishing" => ("Checking it all".into(), Tone::Work),
            other => (other.into(), Tone::Work),
        }
    }

    /// The large words, as [`Swarm::headline`] has them.
    pub(crate) fn build_headline(&self) -> (String, String, Tone) {
        let plain = |words: String| (String::new(), words, Tone::Plain);
        if !self.live() {
            return plain(format!("{}.", self.build_summary().0));
        }
        if self.lost() {
            return plain("Nobody will be called any more.".into());
        }
        if self.planned() {
            return plain("Have a look at the plan.".into());
        }
        if let Some(ask) = self.asks() {
            return (format!("{}.", self.wanted(ask)), String::new(), Tone::Wait);
        }
        if let Some(stuck) = self.stuck().first() {
            return (stuck.name().into(), " needs you.".into(), Tone::Wait);
        }
        match self.phase.as_str() {
            "planning" => return plain("The lead is reading the code.".into()),
            "finishing" => return plain("The lead is checking it all.".into()),
            "building" => {}
            other => return plain(format!("{other}.")),
        }
        if let Some(question) = self.open_questions().first() {
            let whom = question.to.as_deref().unwrap_or("an answer");
            return plain(format!("The lead is waiting for {whom}."));
        }
        match self.unowned().as_slice() {
            [] => {}
            [one] => return plain(format!("Part {} needs someone.", one.n)),
            all => return plain(format!("{} parts need someone.", all.len())),
        }
        let count = |held: bool| {
            let begun = self.jobs.iter().filter(|job| job.state == "working");
            let those = begun.filter(|job| self.held(job) == held);
            let mut who: Vec<_> = those.filter_map(|job| job.member.as_deref()).collect();
            who.sort();
            who.dedup();
            who.len()
        };
        let checks = self.jobs.iter().any(|job| job.state == "submitted");
        plain(match (count(false), count(true)) {
            (0, _) if checks => "The lead is checking.".into(),
            (0, 0) => "Nobody is writing yet.".into(),
            (0, 1) => "1 agent is waiting.".into(),
            (0, held) => format!("{held} agents are waiting."),
            (1, _) => "1 agent is writing.".into(),
            (writing, _) => format!("{writing} agents are writing."),
        })
    }

    pub(crate) fn build_steps(&self) -> Vec<Step> {
        let names = ["Plan", "Writing", "Checking it all", "Finished"].map(str::to_owned);
        if !self.live() {
            let (why, tone) = self.build_summary();
            if tone != Tone::Good {
                return vec![Step::End(why, false)];
            }
            let [plan, writing, checking, finished] = names;
            let was = [plan, writing, checking].map(Step::Was);
            return was.into_iter().chain([Step::End(finished, true)]).collect();
        }
        let phases = ["planning", "building", "finishing"];
        let Some(now) = phases.iter().position(|phase| *phase == self.phase) else {
            return vec![Step::Now(self.phase.clone())];
        };
        let names = names.into_iter().enumerate();
        names
            .map(|(at, name)| match at.cmp(&now) {
                std::cmp::Ordering::Less => Step::Was(name),
                std::cmp::Ordering::Equal => Step::Now(name),
                std::cmp::Ordering::Greater => Step::Next(name),
            })
            .collect()
    }

    /// How many parts are in, once it is over: `All 5 parts are in`, `2 of 5 parts are in`.
    pub fn came_in(&self) -> String {
        match self.done_of() {
            (1, 1) => "The one part is in".into(),
            (done, all) if done == all && all > 0 => format!("All {all} parts are in"),
            (done, all) => format!("{done} of {all} parts are in"),
        }
    }

    /// The agent that opened it, by its name in corral; none when the user did.
    pub fn opener(&self) -> Option<&str> {
        let by = self.opened_by.trim();
        (!by.is_empty() && by != USER).then_some(by)
    }

    fn noticed(&self) -> &str {
        self.notice.as_ref().map_or("", |notice| &notice.state)
    }

    /// Whether who opened it is still to be told that it is over.
    pub fn telling(&self) -> bool {
        self.noticed() == "waiting"
    }

    /// Whether nobody was told, nor will be: it is the user's to send.
    pub fn untold(&self) -> bool {
        matches!(self.noticed(), "gone" | "lost" | "none")
    }

    /// The agent that opened it, unless that has ended since.
    pub fn reviewer(&self) -> Option<&str> {
        self.opener().filter(|_| self.noticed() != "gone")
    }

    /// Who goes on with it once it is over, and whether they know (P5-286): the first words, the
    /// rest, and the tone of the first. `clock` is how a time is written.
    pub fn goes_on(&self, clock: impl Fn(f64) -> String) -> (String, String, Tone) {
        let (done, all) = self.done_of();
        let at = self.notice.as_ref().and_then(|notice| notice.at);
        let (strong, mut rest, tone) = match (self.noticed(), self.opener()) {
            ("none", _) => (
                "Nobody has been told.".into(),
                " Send it to an agent to review.".into(),
                Tone::Plain,
            ),
            ("sent", Some(by)) => {
                let strong = match done == all && all > 0 {
                    true => format!("{by} reviews it next."),
                    false => format!("{by} takes it from here."),
                };
                let told = at.map(|at| format!(" Told at {}.", clock(at)));
                (strong, told.unwrap_or_default(), Tone::Plain)
            }
            ("waiting", Some(by)) => (
                format!("Waiting to tell {by}."),
                " It’s busy. It reviews this next.".into(),
                Tone::Plain,
            ),
            ("unconfirmed", Some(by)) => (
                format!("{by} may not have been told."),
                " ranch can’t tell if it arrived. Check its pane.".into(),
                Tone::Wait,
            ),
            ("gone", Some(by)) => (
                format!("{by} wasn’t told."),
                " It’s no longer running. Send this to another agent.".into(),
                Tone::Wait,
            ),
            ("lost", Some(by)) => (
                format!("{by} wasn’t told."),
                " Send this to it yourself.".into(),
                Tone::Wait,
            ),
            (_, by) => {
                let by = match by {
                    Some(by) => by,
                    None if self.opened_by.trim().is_empty() => "Someone",
                    None => "You",
                };
                (
                    format!("{by} opened this swarm."),
                    String::new(),
                    Tone::Plain,
                )
            }
        };
        match all - done {
            0 => {}
            1 => rest += " 1 part isn’t in.",
            left => rest += &format!(" {left} parts aren’t in."),
        }
        (strong, rest, tone)
    }

    pub(crate) fn build_notice(&self, detail: bool) -> String {
        let (why, tone) = self.build_summary();
        let parts = self.came_in();
        let kept = match self.unfinished().is_empty() {
            true => "",
            false => " What was begun of the rest is kept.",
        };
        match (tone, detail) {
            (Tone::Good, false) => parts,
            (Tone::Good, true) => format!("{parts}, on branch {}.", self.branch),
            (_, false) => format!("{why} · {parts}"),
            (_, true) => format!("{why}. {parts}.{kept}"),
        }
    }

    /// What a part is at, as its row says it.
    pub fn stands(&self, job: &Job) -> (String, Tone) {
        let on = self.on(job).filter(|_| self.live());
        if on.is_some_and(Member::stuck) {
            return ("Needs you".into(), Tone::Wait);
        }
        let (words, tone) = match job.state.as_str() {
            "waiting" => {
                let before = self.before(job);
                if !before.is_empty() {
                    let before: Vec<_> = before.iter().map(usize::to_string).collect();
                    return (format!("After {}", before.join(", ")), Tone::Plain);
                }
                if !job.waiting_for.is_empty() {
                    return (format!("Waiting for {}", job.whom()), Tone::Plain);
                }
                match job.member {
                    Some(_) => ("Next", Tone::Plain),
                    None => ("Nobody on it", Tone::Bad),
                }
            }
            "working" if self.held(job) => {
                return (format!("Waiting for {}", job.whom()), Tone::Plain);
            }
            "working" => ("Writing", Tone::Work),
            "submitted" => ("Lead is checking", Tone::Work),
            "collected" => ("Done", Tone::Good),
            "stuck" => ("Stuck", Tone::Bad),
            "dropped" => ("Dropped", Tone::Plain),
            "stopped" if job.branch.is_none() => ("Not begun", Tone::Bad),
            "stopped" => ("Not finished", Tone::Bad),
            other => (other, Tone::Plain),
        };
        (words.into(), tone)
    }

    /// What `member` is at, as the small words after its name say it; empty for nothing to say.
    pub fn at(&self, member: &Member) -> (String, Tone) {
        let plain = |words: &str| (words.to_owned(), Tone::Plain);
        if !self.live() {
            return plain(match (member.leader(), self.end_reason.as_deref()) {
                (true, Some("done")) => "done",
                (true, _) => "stopped",
                _ => "",
            });
        }
        match member.state.as_str() {
            "needs_you" => return ("needs you".into(), Tone::Wait),
            "gone" => return ("gone".into(), Tone::Bad),
            "stuck" if member.leader() => return ("stuck".into(), Tone::Bad),
            "stuck" | "waiting" | "thinking" => {}
            other => return plain(other),
        }
        if member.leader() {
            let checks = self.jobs.iter().filter(|job| job.state == "submitted");
            let checks: Vec<_> = checks.map(|job| job.n).collect();
            return plain(match (self.phase.as_str(), checks.as_slice()) {
                _ if self.lost() => "",
                ("planning", _) => "reading",
                (_, [one]) => return plain(&format!("checking {one}")),
                (_, [_, ..]) => return plain(&format!("checking {} parts", checks.len())),
                ("finishing", _) => "checking it all",
                _ if !self.open_questions().is_empty() => "waiting",
                _ if !self.unowned().is_empty() => "finding someone",
                _ => "watching",
            });
        }
        let job = member.job.and_then(|n| self.job(n));
        let stuck = member.state == "stuck";
        match job {
            Some(job) if stuck || job.state == "stuck" => {
                (format!("stuck on {}", job.n), Tone::Bad)
            }
            _ if stuck => ("stuck".into(), Tone::Bad),
            Some(job) if job.state == "submitted" => plain(&format!("waiting on {}", job.n)),
            Some(job) if self.held(job) => plain(&format!("waiting for {}", job.whom())),
            Some(job) => plain(&format!("on {}", job.n)),
            None if member.unborn() => plain("not open yet"),
            None => plain("free"),
        }
    }
}

impl Member {
    /// Still one of them: neither gone by itself nor let go (P5-274b).
    pub fn here(&self) -> bool {
        !matches!(self.state.as_str(), "gone" | "dismissed")
    }

    /// Ranch has yet to open it, as one of a swarm that writes says it.
    pub fn unborn(&self) -> bool {
        self.instance.as_deref() == Some("")
    }
}

impl Listed {
    /// How one that writes stands, in few words; none of a discussion.
    pub fn built(&self) -> Option<(String, Tone)> {
        if self.mode.as_deref() != Some(MODE) {
            return None;
        }
        let done = (self.collected, self.parts);
        if matches!(self.phase.as_str(), "ended" | "closed") {
            return Some(ended(self.end_reason.as_deref(), done));
        }
        if self.postman == "lost" {
            return Some(("Not running".into(), Tone::Bad));
        }
        if let Some(ask) = &self.ask {
            return Some((wants(ask, self.most, self.minutes), Tone::Wait));
        }
        Some(match self.phase.as_str() {
            "planning" => ("Reading the code".into(), Tone::Work),
            "building" => parts_done(done),
            "finishing" => ("Checking it all".into(), Tone::Work),
            other => (other.into(), Tone::Work),
        })
    }
}

/// Has ranch do what the user decided in the swarm `id`. A plan's other limits go before the yes to
/// it, so that nobody begins under those it had; not taken, the plan is not started either.
pub fn decide(
    program: &str,
    id: &str,
    decision: &Decision,
    cancel: &AtomicBool,
) -> Result<(), Refusal> {
    let run = |args: &[&str], wait| call::<Value>(program, args, wait, cancel).map(|_| ());
    let limit = |bounds: &Bounds| {
        let agents = bounds.agents.map(|agents| agents.to_string());
        let minutes = bounds.minutes.map(|minutes| minutes.to_string());
        let agents = agents.iter().flat_map(|agents| ["--agents", agents]);
        let minutes = minutes.iter().flat_map(|minutes| ["--minutes", minutes]);
        let args: Vec<&str> = ["limit", id]
            .into_iter()
            .chain(agents)
            .chain(minutes)
            .collect();
        match bounds.is_none() {
            true => Ok(()),
            false => run(&args, TIMEOUT),
        }
    };
    match decision {
        Decision::Approve(n, bounds) => {
            limit(bounds)?;
            run(&["approve", id, &n.to_string()], TIMEOUT)
        }
        Decision::Reject(n, why) => run(&["reject", id, &n.to_string(), why], TIMEOUT),
        Decision::Limit(bounds) => limit(bounds),
        Decision::StopOne(member) => run(&["stop", &format!("{id}/{member}")], ENDING),
    }
}

/// Ends all of it. With the program behind it gone this takes a while.
pub fn stop(program: &str, id: &str, cancel: &AtomicBool) -> Result<(), Refusal> {
    call::<Value>(program, &["stop", id], ENDING, cancel).map(|_| ())
}

/// Whether `message`, which ranch wrote down itself, says that the user started the plan; the rest of
/// it is why the plan is as it is.
pub fn starts(message: &Message) -> bool {
    noted(message) && message.text.trim_end().ends_with("分法已通过，开始计时")
}

/// Whether the program wrote `message` down itself, of something that was done.
pub fn noted(message: &Message) -> bool {
    // Ranch does not tell these from what is said, so that only these beginnings do.
    let begins: &[&str] = match message.role.as_str() {
        "leader" => &["加人 ", "加活 ", "把第 ", "放弃第 ", "请走 "],
        "user" => &["用户同意第 ", "用户不同意第 ", "用户改上限为 ", "单独停止 "],
        "opener" => &["单独停止 "],
        _ => &[],
    };
    begins.iter().any(|begin| message.text.starts_with(begin))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Two writers and their lead, with these parts: a number, a state, who does it and what it is
    /// after.
    fn swarm(phase: &str, jobs: &[(usize, &str, Option<&str>, &[usize])], with: Value) -> Swarm {
        let jobs: Vec<Value> = (jobs.iter())
            .map(|(n, state, member, after)| {
                json!({"n": n, "title": format!("Part {n}"), "detail": null, "member": member,
                    "after": after, "files_hint": [], "files": [], "added_at": null,
                    "state": state, "problem": null, "waiting_for": [], "returns": 0,
                    "branch": format!("p9-4.{n}"), "report": null})
            })
            .collect();
        let member = |id: &str, role: &str, part: Option<usize>| {
            json!({"id": id, "role": role, "agent": format!("swarm/270103-1/{id}"),
                "instance": "i", "state": "waiting", "turns_left": null, "problem": null,
                "part": part, "worktree": null})
        };
        let mut swarm = json!({"ok": true, "id": "270103-1", "mode": "build", "topic": "Pages",
            "repo": "/work/app", "cwd": "/work/trees/p9-4", "branch": "p9-4", "task": "P9-4",
            "phase": phase, "end_reason": null, "postman": "running", "turns": null,
            "agents": 4, "agents_now": 2, "minutes": 60, "elapsed": 720, "ask": null,
            "parts": jobs, "repo_changes": [], "questions": [], "conclusion": null,
            "members": [member("claude", "member", Some(1)), member("codex", "member", Some(2)),
                member("组长", "leader", None)]});
        for (key, value) in with.as_object().into_iter().flatten() {
            swarm[key] = value.clone();
        }
        serde_json::from_value(swarm).unwrap()
    }

    fn says(swarm: &Swarm) -> (String, String) {
        let (who, rest, _) = swarm.headline();
        (swarm.summary().0, who + &rest)
    }

    #[test]
    fn parts_are_counted_as_they_come_go_and_come_back() {
        let plan: [(usize, &str, Option<&str>, &[usize]); 3] = [
            (1, "collected", Some("claude"), &[]),
            (2, "working", Some("codex"), &[1]),
            (3, "waiting", Some("claude"), &[2]),
        ];
        let now = swarm("building", &plan, json!({}));
        assert_eq!(now.done_of(), (1, 3));
        assert_eq!(says(&now).0, "1 of 3 parts done");
        assert_eq!(says(&now).1, "1 agent is writing.");

        // Two more came in; one was given up, and no longer counts.
        let mut more = plan.to_vec();
        more[2].1 = "dropped";
        more.push((4, "submitted", Some("claude"), &[]));
        more.push((5, "working", Some("codex-2"), &[]));
        let mut now = swarm("building", &more, json!({}));
        now.jobs[4].added_at = json!("2027-01-03T02:10:00Z");
        assert_eq!(now.done_of(), (1, 4));
        let words = |n| now.stands(now.job(n).unwrap());
        assert_eq!(words(1), ("Done".into(), Tone::Good));
        assert_eq!(words(2), ("Writing".into(), Tone::Work));
        assert_eq!(words(3), ("Dropped".into(), Tone::Plain));
        assert_eq!(words(4), ("Lead is checking".into(), Tone::Work));
        assert!(now.jobs[4].later() && !now.jobs[1].later());
        assert_eq!(says(&now).1, "2 agents are writing.");

        // Sent back, it is written again; what is in stays in.
        now.jobs[3].state = "working".into();
        now.jobs[3].returns = 1;
        assert_eq!(now.done_of(), (1, 4));
        assert_eq!(now.stands(&now.jobs[3]).0, "Writing");
        assert_eq!(now.jobs[3].sent_back(), None);
        now.jobs[3].state = "collected".into();
        assert_eq!(now.done_of(), (2, 4));
        assert_eq!(now.jobs[3].sent_back().unwrap(), "sent back once");

        // All in, it is checked as a whole; a part added then sets it to writing again.
        let last = [(1, "collected", Some("claude"), &[][..])];
        let now = swarm("finishing", &last, json!({}));
        assert_eq!(says(&now).0, "Checking it all");
        let again = [last[0], (2, "working", Some("codex"), &[][..])];
        let now = swarm("building", &again, json!({}));
        assert_eq!(says(&now).0, "1 of 2 parts done");
        assert_eq!(
            now.steps(),
            [
                Step::Was("Plan".into()),
                Step::Now("Writing".into()),
                Step::Next("Checking it all".into()),
                Step::Next("Finished".into()),
            ]
        );
    }

    #[test]
    fn a_part_says_what_it_waits_for() {
        let now = swarm(
            "building",
            &[
                (1, "collected", Some("claude"), &[]),
                (2, "working", Some("codex"), &[]),
                (3, "waiting", Some("claude"), &[1, 2]),
                (4, "waiting", Some("claude"), &[1]),
                (5, "waiting", None, &[1]),
                (6, "stuck", Some("codex"), &[]),
                (7, "polishing", Some("codex"), &[]),
            ],
            json!({}),
        );
        let words = |n| now.stands(now.job(n).unwrap());
        // Only what is not in yet.
        assert_eq!(words(3), ("After 2".into(), Tone::Plain));
        assert_eq!(words(4), ("Next".into(), Tone::Plain));
        assert_eq!(words(5), ("Nobody on it".into(), Tone::Bad));
        assert_eq!(words(6), ("Stuck".into(), Tone::Bad));
        assert_eq!(words(7), ("polishing".into(), Tone::Plain));
        assert_eq!(says(&now).1, "Part 5 needs someone.");
    }

    #[test]
    fn one_who_waits_for_a_file_does_not_look_as_if_it_wrote() {
        let parts: [(usize, &str, Option<&str>, &[usize]); 2] = [
            (1, "working", Some("claude"), &[]),
            (2, "working", Some("codex"), &[]),
        ];
        // What claude and codex are at, and for whom their parts wait.
        let now = |states: [&str; 2], waits: [&[&str]; 2]| {
            let mut now = swarm("building", &parts, json!({}));
            for (i, (state, waits)) in states.into_iter().zip(waits).enumerate() {
                now.members[i].state = state.into();
                now.jobs[i].waiting_for = waits.iter().map(|id| id.to_string()).collect();
            }
            now
        };
        let codex = |now: &Swarm| (now.stands(&now.jobs[1]), now.at(&now.members[1]).0);

        // claude has the file codex needs, which stopped until then.
        let one = now(["thinking", "waiting"], [&[], &["claude"]]);
        let waits = ("Waiting for claude".into(), Tone::Plain);
        assert_eq!(codex(&one), (waits, "waiting for claude".into()));
        assert_eq!(says(&one).1, "1 agent is writing.");

        // It writes something else of its part meanwhile.
        let both = now(["thinking", "thinking"], [&[], &["claude"]]);
        let writes = ("Writing".into(), Tone::Work);
        assert_eq!(codex(&both), (writes, "on 2".into()));
        assert_eq!(says(&both).1, "2 agents are writing.");

        // Each has what the other needs.
        let none = now(["waiting", "waiting"], [&["codex"], &["claude"]]);
        assert_eq!(says(&none).1, "2 agents are waiting.");

        // What the user has to do comes first.
        let asks = now(["thinking", "needs_you"], [&[], &["claude"]]);
        assert_eq!(codex(&asks).0, ("Needs you".into(), Tone::Wait));
    }

    #[test]
    fn what_waits_for_the_user_is_told_apart_from_what_is_broken() {
        let parts: [(usize, &str, Option<&str>, &[usize]); 2] = [
            (1, "working", Some("claude"), &[]),
            (2, "working", Some("codex"), &[]),
        ];
        let plan = json!({"n": 1, "kind": "plan", "text": "Why", "agents": null, "minutes": null});
        let waits = json!({"ask": plan, "elapsed": 0, "agents_now": 0});
        let now = swarm("planning", &parts, waits);
        assert_eq!(now.summary(), ("Look at the plan".into(), Tone::Wait));
        assert_eq!(says(&now).1, "Have a look at the plan.");
        assert_eq!((now.needs(), now.worst()), (2, Tone::Wait));
        assert_eq!(now.ask_key().unwrap(), "270103-1!1");
        let now = swarm("planning", &[], json!({}));
        assert_eq!(now.summary(), ("Reading the code".into(), Tone::Work));
        assert_eq!(now.ask_key(), None);

        let wants = |agents: usize, minutes: usize| {
            let ask = json!({"n": 3, "kind": "limit", "text": "Why", "agents": agents,
                "minutes": minutes});
            swarm("building", &parts, json!({"ask": ask}))
        };
        let words = |swarm: Swarm| swarm.summary();
        assert_eq!(
            words(wants(5, 60)),
            ("Wants one more agent".into(), Tone::Wait)
        );
        assert_eq!(words(wants(7, 60)).0, "Wants 3 more agents");
        assert_eq!(words(wants(4, 90)).0, "Wants 30 more minutes");
        assert_eq!(words(wants(5, 90)).0, "Wants more agents and time");
        // Raised by the user meanwhile, it asks no more than it has.
        assert_eq!(words(wants(4, 60)).0, "Wants an answer");

        let mut now = swarm("building", &parts, json!({}));
        now.members[1].state = "needs_you".into();
        assert_eq!(now.summary(), ("codex needs you".into(), Tone::Wait));
        assert_eq!(now.stands(&now.jobs[1]), ("Needs you".into(), Tone::Wait));
        assert_eq!(now.at(&now.members[1]), ("needs you".into(), Tone::Wait));
        now.members[1].state = "stuck".into();
        now.jobs[1].state = "stuck".into();
        assert_eq!(now.stands(&now.jobs[1]).1, Tone::Bad);
        assert_eq!(now.at(&now.members[1]), ("stuck on 2".into(), Tone::Bad));
        assert_eq!((now.worst(), now.summary().1), (Tone::Bad, Tone::Work));
        // What the lead asks who started it is nobody else's to wait for.
        let question = json!([{"n": 1, "text": "Shells too?", "to": "app/main",
            "state": "waiting", "expires_at": null, "answered_by": null}]);
        let now = swarm("building", &parts, json!({"questions": question}));
        assert_eq!(now.open_questions().len(), 1);
        assert_eq!(now.question_key(), None);
        assert_eq!(now.summary().1, Tone::Work);
        assert_eq!(says(&now).1, "The lead is waiting for app/main.");
    }

    #[test]
    fn one_that_ran_out_of_time_says_what_is_in_and_what_is_not() {
        let parts: [(usize, &str, Option<&str>, &[usize]); 5] = [
            (1, "collected", Some("claude"), &[]),
            (2, "stopped", Some("codex"), &[]),
            (3, "collected", Some("claude"), &[]),
            (4, "dropped", None, &[]),
            (5, "stopped", None, &[2]),
        ];
        let mut over = json!({"end_reason": "timeout", "postman": "exited", "elapsed": 3600});
        let mut now = swarm("ended", &parts, over.clone());
        now.jobs[4].branch = None;
        // Ranch ended them all: nobody is at fault.
        for member in &mut now.members {
            (member.state, member.problem) = ("gone".into(), Some("已停止".into()));
        }
        assert_eq!(now.summary(), ("Ran out of time".into(), Tone::Bad));
        assert_eq!(says(&now).1, "Ran out of time.");
        assert_eq!(now.worst(), Tone::Plain);
        assert_eq!(now.stands(&now.jobs[1]), ("Not finished".into(), Tone::Bad));
        assert_eq!(now.stands(&now.jobs[4]), ("Not begun".into(), Tone::Bad));
        assert_eq!(
            now.build_notice(false),
            "Ran out of time · 2 of 4 parts are in"
        );
        assert_eq!(
            now.build_notice(true),
            "Ran out of time. 2 of 4 parts are in. What was begun of the rest is kept."
        );
        assert_eq!(
            now.steps().last(),
            Some(&Step::End("Ran out of time".into(), false))
        );
        for (reason, words) in [
            ("stopped", "Stopped"),
            ("halted", "The lead called it off"),
            ("failed", "Couldn’t go on"),
            ("eclipse", "eclipse"),
        ] {
            over["end_reason"] = json!(reason);
            let now = swarm("ended", &parts, over.clone());
            assert_eq!(now.summary(), (words.into(), Tone::Bad));
        }

        let all = [parts[0], parts[2], parts[3]];
        over["end_reason"] = json!("done");
        let now = swarm("ended", &all, over);
        assert_eq!(now.summary(), ("All parts are in".into(), Tone::Good));
        assert_eq!(now.build_notice(false), "All 2 parts are in");
        assert!(!now.takes_question());
    }

    #[test]
    fn its_line_in_ranchs_list_says_the_same() {
        let line = |more: Value| {
            let mut line = json!({"id": "a-1", "mode": "build", "task": "P9-4", "cwd": "/work",
                "phase": "building", "end_reason": null, "postman": "running", "parts": 5,
                "collected": 2, "agents": 4, "agents_now": 3, "ask": null,
                "started_at": 1000.0, "ended_at": null, "has_conclusion": false});
            for (key, value) in more.as_object().unwrap() {
                line[key] = value.clone();
            }
            serde_json::from_value::<Listed>(line).unwrap()
        };
        let says = |more: Value| {
            let line = line(more);
            let talk = line.talk().unwrap();
            assert_eq!((talk.words.clone(), talk.tone), line.built().unwrap());
            (talk.words, talk.tone, talk.needs)
        };
        let plan = json!({"n": 1, "kind": "plan", "text": "Why"});
        let waits = json!({"phase": "planning", "parts": 0, "collected": 0, "ask": plan});
        assert_eq!(says(waits), ("Look at the plan".into(), Tone::Wait, true));
        assert_eq!(
            says(json!({})),
            ("2 of 5 parts done".into(), Tone::Work, false)
        );
        let done = json!({"phase": "closed", "end_reason": "done", "collected": 5});
        assert_eq!(says(done).0, "All parts are in");
        let none = json!({"phase": "closed", "end_reason": "timeout"});
        assert_eq!(says(none), ("Ran out of time".into(), Tone::Bad, false));
        // A discussion's is as it was.
        assert_eq!(line(json!({"mode": null})).built(), None);
    }
}
