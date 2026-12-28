//! A chat with an agent (DESIGN §13 P5-230), the part that needs no window: the conversation put
//! together from the sections `corral transcript` gives (ranch R71), the rows it is shown in, the
//! steps of a turn and the short words on its way folded into one line (P5-237), and what each step
//! and line says. `chat_view.rs` draws it. What was said is held in memory alone: never logged,
//! never kept on disk.
use crate::{card::how_long, markdown};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    fmt,
    ops::Range,
    path::{Path, PathBuf},
};

/// Which part of a conversation to read: its last section, what is new or changed since a cursor,
/// or the section before one. corral gives the cursors, and takes them back as they are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    Last,
    After(String),
    Before(String),
}

/// One thing in a conversation. Its id stays its own: read again, it takes the place of the one
/// with that id.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Item {
    pub id: String,
    /// Unix seconds.
    #[serde(default)]
    pub at: Option<f64>,
    #[serde(flatten)]
    pub what: What,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum What {
    User {
        text: String,
        #[serde(default)]
        truncated: bool,
        /// How many pictures went with it; what is in them is not given.
        #[serde(default)]
        images: u64,
    },
    Assistant {
        text: String,
        #[serde(default)]
        truncated: bool,
    },
    Thinking {
        #[serde(default)]
        seconds: Option<f64>,
    },
    Tool {
        /// The agent's own name for it.
        tool: String,
        action: Action,
        /// What it was used on: a path, or a command.
        #[serde(default)]
        target: Option<String>,
        status: Progress,
        #[serde(default)]
        seconds: Option<f64>,
        /// Lines, of a file it changed.
        #[serde(default)]
        added: Option<u64>,
        #[serde(default)]
        removed: Option<u64>,
    },
    /// A command the user typed: `!` and a shell command, or a `/` command.
    Command { source: Source, text: String },
    Event {
        event: Happened,
        #[serde(default)]
        text: Option<String>,
    },
    /// Of the conversation, but nothing paddock knows how to show.
    #[serde(other)]
    Other,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Read,
    Edit,
    Run,
    Agent,
    #[serde(other)]
    Other,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Progress {
    Running,
    Ok,
    Failed,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Shell,
    #[serde(other)]
    Slash,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Happened {
    Compacted,
    Interrupted,
    #[serde(other)]
    Error,
}

impl Item {
    /// A tool still at work.
    pub fn running(&self) -> bool {
        matches!(
            self.what,
            What::Tool {
                status: Progress::Running,
                ..
            }
        )
    }

    /// One of the steps between two messages.
    fn step(&self) -> bool {
        matches!(self.what, What::Thinking { .. } | What::Tool { .. })
    }

    /// A step there is something to say of: not thinking that was no time, or nobody knows how
    /// long.
    fn counts(&self) -> bool {
        match self.what {
            What::Thinking { seconds } => seconds.is_some_and(|seconds| seconds >= 1.0),
            _ => self.step(),
        }
    }

    fn said(&self) -> bool {
        matches!(self.what, What::Assistant { .. })
    }

    /// Something short the agent said, one paragraph: on its way to what it says in the end, it
    /// goes in with the steps.
    fn brief(&self) -> bool {
        let What::Assistant {
            text,
            truncated: false,
        } = &self.what
        else {
            return false;
        };
        let text = text.trim();
        text.chars().nth(BRIEF).is_none()
            && matches!(markdown::blocks(text)[..], [markdown::Block::Paragraph(_)])
    }

    /// When it was over.
    fn ended(&self) -> Option<f64> {
        match self.what {
            What::Tool { seconds, .. } => Some(self.at? + seconds.unwrap_or(0.0)),
            _ => self.at,
        }
    }
}

/// The most letters of what is said short.
const BRIEF: usize = 120;
/// The steps out under the line of a turn that goes on.
const OUT: usize = 3;
/// Between two turns this far apart the time is written, in seconds.
const APART: f64 = 1800.0;

/// The model an agent runs on and how hard it thinks, each as far as it is known.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Runs {
    pub model: Option<String>,
    pub effort: Option<String>,
}

/// The words for an effort that a model's name may end in.
const EFFORTS: [&str; 7] = ["none", "minimal", "low", "medium", "high", "xhigh", "max"];

impl Runs {
    /// The two as the chat shows them: what corral read, and for what it did not the label the
    /// agent was started with.
    pub fn told(&self, labels: &Runs) -> Runs {
        let some = |said: &Option<String>| said.clone().filter(|said| !said.is_empty());
        let model = some(&self.model);
        // agy has the effort in the model's name: the label's may be that of another.
        let named = model
            .as_deref()
            .and_then(|model| model.rsplit_once('-'))
            .is_some_and(|(_, end)| EFFORTS.contains(&end));
        Runs {
            effort: some(&self.effort).or_else(|| some(&labels.effort).filter(|_| !named)),
            model: model
                .or_else(|| some(&labels.model))
                .map(|model| called(&model)),
        }
    }
}

/// A model's name without whose it is; `claude-opus-5-6` is `Opus 5.6`.
fn called(model: &str) -> String {
    let model = model.rsplit('/').next().unwrap_or(model);
    claude(model).unwrap_or_else(|| model.to_owned())
}

/// The name of a model of Claude's: its family, its version, and maybe the day it is of.
fn claude(model: &str) -> Option<String> {
    let digits = |part: &&str| part.bytes().all(|b| b.is_ascii_digit());
    let mut parts: Vec<&str> = model.strip_prefix("claude-")?.split('-').collect();
    parts.pop_if(|part| part.len() == 8 && digits(&&**part));
    let (family, version) = parts.split_first()?;
    let known = !version.is_empty() && version.iter().all(|part| !part.is_empty() && digits(part));
    let first = family.chars().next().filter(char::is_ascii_alphabetic)?;
    known.then(|| {
        let rest = &family[1..];
        format!("{}{rest} {}", first.to_ascii_uppercase(), version.join("."))
    })
}

/// A part of a conversation, the oldest first, as corral answered.
#[derive(Clone, Debug, Default)]
pub struct Section {
    /// What was read before no longer goes with this: another session, or an earlier message
    /// taken back.
    pub reset: bool,
    pub items: Vec<Item>,
    pub after: Option<String>,
    /// None at the start of the conversation.
    pub before: Option<String>,
    /// There is more after this.
    pub more: bool,
    /// As it stands now, whichever part this is; an older corral does not say.
    pub runs: Runs,
}

impl Section {
    /// corral's answer; an item that cannot be read is left out, not the rest with it.
    pub fn read(value: Value) -> anyhow::Result<Section> {
        #[derive(Deserialize)]
        struct Said {
            #[serde(default)]
            reset: bool,
            items: Vec<Value>,
            #[serde(default)]
            after: Option<String>,
            #[serde(default)]
            before: Option<String>,
            #[serde(default)]
            more: bool,
            #[serde(default)]
            model: Option<String>,
            #[serde(default)]
            effort: Option<String>,
        }
        let said: Said = serde_json::from_value(value)
            // serde's words may quote what was said.
            .map_err(|_| anyhow::anyhow!("corral's answer could not be read"))?;
        let items = said.items.into_iter();
        Ok(Section {
            reset: said.reset,
            items: items
                .filter_map(|i| serde_json::from_value(i).ok())
                .collect(),
            after: said.after,
            before: said.before,
            more: said.more,
            runs: Runs {
                model: said.model,
                effort: said.effort,
            },
        })
    }
}

/// Some text of an item's detail, and whether corral cut it short.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Text {
    pub text: String,
    #[serde(default)]
    pub truncated: bool,
}

/// What an item did in full, read only when it is opened.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Detail {
    pub input: Option<Text>,
    pub output: Option<Text>,
    pub changes: Option<Vec<Change>>,
    /// More of a message that was cut short in the list.
    pub text: Option<Text>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Change {
    pub file: Option<String>,
    pub old: Option<Text>,
    pub new: Option<Text>,
}

/// What a section did to the conversation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Took {
    /// All that was there before is gone.
    pub reset: bool,
    /// The ids at the end that were not there before.
    pub new: Vec<String>,
    /// The ids that were there and were given again: the item is another now, or there is more in
    /// its detail.
    pub changed: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    You,
    Agent,
    /// The steps of a turn and the short words between them, in one line; `live` for those of the
    /// turn it works on.
    Steps {
        live: bool,
    },
    Command,
    /// The time, over the first thing in a turn long after the one before.
    Time,
    /// Something that happened, in one faint line.
    Note,
    /// What was sent from here and is not in the conversation yet, by its place in [`Talk::sent`].
    Sent(usize),
}

/// A row on show, and the items in it, by their places in [`Talk::items`]; none for the line that
/// says the agent works before its first step, nor for a time, which is over the item it is at.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub kind: Kind,
    pub items: Range<usize>,
}

/// A line of the list the conversation is shown in: a row's own, or that of a step or a word in it
/// while the row is open. Each has its own, so that of a long turn only those in view are drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub row: Row,
    /// The place of the step, or of the word between them, in [`Talk::items`]; none for the row's
    /// own line.
    pub step: Option<usize>,
    /// The last line of its row.
    pub last: bool,
    /// The ids at the row's ends, or the step's own.
    ends: (String, String),
}

impl Entry {
    /// Whether it is the same line, whatever was read before, after or into it: steps go on in
    /// the same row at either end.
    pub fn same(&self, other: &Entry) -> bool {
        // A word said on the way stood alone until a step came after it.
        let steps = |entry: &Entry| matches!(entry.row.kind, Kind::Steps { .. });
        self.step.is_some() == other.step.is_some()
            && steps(self) == steps(other)
            && (self.ends.0 == other.ends.0 || self.ends.1 == other.ends.1)
    }

    /// The id of its first item, or of its step.
    pub fn id(&self) -> &str {
        &self.ends.0
    }
}

/// What went from `old` to `new`: the old lines replaced, and by how many. Those at either side
/// are the same lines still, whatever is in them.
pub fn change(old: &[Entry], new: &[Entry]) -> (Range<usize>, usize) {
    let front = old.iter().zip(new).take_while(|(a, b)| a.same(b)).count();
    let (old, new) = (&old[front..], &new[front..]);
    let back = old.iter().rev().zip(new.iter().rev());
    let back = back.take_while(|(a, b)| a.same(b)).count();
    (front..front + old.len() - back, new.len() - back)
}

/// A message to go to from the jump list.
#[derive(Clone, Debug, PartialEq)]
pub struct Jump {
    pub id: String,
    pub text: String,
    pub at: Option<f64>,
}

/// What the line of a row of steps says.
#[derive(Clone, Debug, PartialEq)]
pub struct Worked {
    /// How long it took; empty when that is not known and there is more to say.
    pub time: String,
    pub did: Vec<Did>,
}

/// A number in that line, of what can be told from the steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Did {
    /// The files changed, and the lines added and removed in them.
    Changed(usize, Option<(u64, u64)>),
    Read(usize),
    Commands(usize),
    Steps(usize),
}

impl Did {
    /// In words, without the lines.
    pub fn words(self) -> String {
        let of = |count: usize, one: &str| match count {
            1 => format!("1 {one}"),
            _ => format!("{count} {one}s"),
        };
        match self {
            Did::Changed(files, _) => of(files, "file"),
            Did::Read(files) => format!("{} read", of(files, "file")),
            Did::Commands(count) => of(count, "command"),
            Did::Steps(count) => of(count, "step"),
        }
    }
}

impl fmt::Display for Worked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let did = self.did.iter().map(|did| match did {
            Did::Changed(_, Some((added, removed))) => {
                format!("{} +{added} −{removed}", did.words())
            }
            _ => did.words(),
        });
        let time = Some(self.time.clone()).filter(|time| !time.is_empty());
        let parts: Vec<String> = time.into_iter().chain(did).collect();
        f.write_str(&parts.join(" · "))
    }
}

/// A step in words.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    /// `None` for a thought.
    pub action: Option<Action>,
    pub verb: String,
    /// What it was used on, in one line; of a file its name.
    pub target: String,
    /// Where that file is.
    pub path: Option<String>,
    /// The lines added and removed.
    pub changed: Option<(u64, u64)>,
    /// How it ended and how long it took.
    pub right: String,
    pub failed: bool,
}

/// A tool's name in words when it is written as code is, `likeThis`: canter names its own so. Any
/// other is as its agent writes it.
fn in_words(tool: &str) -> String {
    let code = tool.starts_with(|c: char| c.is_ascii_lowercase())
        && tool.chars().any(|c| c.is_ascii_uppercase())
        && tool.chars().all(|c| c.is_ascii_alphanumeric());
    if !code {
        return tool.to_owned();
    }
    let mut words = String::new();
    for (at, letter) in tool.char_indices() {
        if letter.is_ascii_uppercase() {
            words.push(' ');
        }
        words.push(match at {
            0 => letter.to_ascii_uppercase(),
            _ => letter.to_ascii_lowercase(),
        });
    }
    words
}

/// A step in words; none for an item that is not one. Paths are given from the agent's directory
/// or `home`.
pub fn step(item: &Item, cwd: Option<&str>, home: Option<&str>) -> Option<Step> {
    let (tool, action, target, status, seconds, lines) = match &item.what {
        What::Thinking { seconds } => {
            return Some(Step {
                action: None,
                verb: "Thought".into(),
                target: String::new(),
                path: None,
                changed: None,
                right: seconds.map(took).unwrap_or_default(),
                failed: false,
            });
        }
        What::Tool {
            tool,
            action,
            target,
            status,
            seconds,
            added,
            removed,
        } => (tool, *action, target, *status, *seconds, (*added, *removed)),
        _ => return None,
    };
    let running = status == Progress::Running;
    let verb = match action {
        Action::Read if running => "Reading",
        Action::Read => "Read",
        Action::Edit if running => "Editing",
        Action::Edit => "Edited",
        Action::Run if running => "Running",
        Action::Run => "Ran",
        Action::Agent => "Agent",
        Action::Other => &in_words(tool),
    };
    let failed = status == Progress::Failed;
    let changed = match lines {
        (None, None) => None,
        (added, removed) => Some((added.unwrap_or(0), removed.unwrap_or(0))),
    };
    // Not `0.0s`.
    let time = seconds.filter(|&seconds| seconds >= 0.05).map(took);
    let right = match (failed, time) {
        (true, Some(time)) => format!("failed · {time}"),
        (true, None) => "failed".into(),
        (false, Some(time)) if changed.is_none() => time,
        _ => String::new(),
    };
    let target = one_line(target.as_deref().unwrap_or_default());
    let name = match action {
        Action::Read | Action::Edit => target.rsplit('/').find(|part| !part.is_empty()),
        _ => None,
    };
    Some(Step {
        action: Some(action),
        verb: verb.to_owned(),
        path: name.map(|_| short(&target, None, home)),
        target: match name {
            Some(name) => name.to_owned(),
            None => short(&target, cwd, home),
        },
        changed,
        right,
        failed,
    })
}

/// A path from the agent's directory, or from `~`; anything else as it is.
fn short(target: &str, cwd: Option<&str>, home: Option<&str>) -> String {
    let within = |root: Option<&str>| {
        let root = root.map(|root| root.trim_end_matches('/'))?;
        let rest = target.strip_prefix(root).filter(|_| !root.is_empty())?;
        rest.strip_prefix('/').filter(|rest| !rest.is_empty())
    };
    match (within(cwd), within(home)) {
        (Some(rest), _) => rest.to_owned(),
        (None, Some(rest)) => format!("~/{rest}"),
        (None, None) => target.to_owned(),
    }
}

/// How long a step took: tenths under ten seconds.
fn took(seconds: f64) -> String {
    match seconds {
        ..10.0 => format!("{:.1}s", seconds.max(0.0)),
        _ => how_long(seconds),
    }
}

/// How long a turn took, to read at a glance: `9s`, `1m 08s`, `1h 05m`.
fn long(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    match s {
        0..60 => format!("{s}s"),
        60..3600 => format!("{}m {:02}s", s / 60, s % 60),
        _ => format!("{}h {:02}m", s / 3600, s % 3600 / 60),
    }
}

/// `text` in one line, its spaces and line breaks each one space.
pub fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `text` without the blank lines before and after it; those within it and each line's indent stay.
pub fn trimmed(text: &str) -> &str {
    let blank = text.len() - text.trim_start().len();
    let first = text[..blank].rfind('\n').map_or(0, |at| at + 1);
    text[first..].trim_end()
}

/// The words around where `query` (lower case) is in `text`, in one line; none when it is not.
fn around(text: &str, query: &str) -> Option<String> {
    const BEFORE: usize = 24;
    const ALL: usize = 160;
    let line = one_line(text);
    // Letter by letter, as lower case may take another number of bytes.
    let (mut lower, mut from) = (String::new(), Vec::new());
    for (at, c) in line.char_indices() {
        for c in c.to_lowercase() {
            lower.push(c);
            from.extend(std::iter::repeat_n(at, c.len_utf8()));
        }
    }
    let found = from[lower.find(query)?];
    let mut starts = line[..found].char_indices().rev();
    let start = starts.nth(BEFORE - 1).map_or(0, |(at, _)| at);
    let words: String = line[start..].chars().take(ALL).collect();
    Some(if start > 0 {
        format!("…{words}")
    } else {
        words
    })
}

/// Something sent from here that the conversation does not have yet.
#[derive(Clone, Debug, PartialEq)]
pub struct Sent {
    pub text: String,
    number: u64,
    /// corral took it; it is still on its way before that.
    pub taken: bool,
    /// What was left in the agent's input box went with it.
    pub merged: bool,
}

/// The seconds until corral takes a send again after it refused one because someone typed in the
/// terminal (`human_active`), who last did at `last`, by that machine's clock.
pub fn wait(last: Option<f64>, now: f64) -> u32 {
    const QUIET: f64 = 30.0;
    let since = last.map(|last| now - last);
    let since = since.filter(|since| (0.0..QUIET).contains(since));
    (QUIET - since.unwrap_or(0.0)).ceil() as u32
}

/// Whether `text` is a command for the agent's own terminal, `/` or `!`, not something to say.
pub fn command(text: &str) -> bool {
    text.trim_start().starts_with(['/', '!'])
}

/// The conversation as far as it was read.
#[derive(Default)]
pub struct Talk {
    items: Vec<Item>,
    places: HashMap<String, usize>,
    after: Option<String>,
    before: Option<String>,
    read: bool,
    runs: Runs,
    sent: Vec<Sent>,
    sends: u64,
    /// The message each send came in, by its number.
    landed: HashMap<u64, String>,
    /// The messages that what was left in the agent's input box went with.
    merged: HashSet<String>,
    /// Since when the turn it works on runs, as far as that is known.
    began: Option<f64>,
    /// The agent's directory: files are given from it, or in full.
    cwd: PathBuf,
}

impl Talk {
    /// What was sent and is not in the conversation yet, in order.
    pub fn sent(&self) -> &[Sent] {
        &self.sent
    }

    /// `text` is on its way: it shows after all that was read. The number is for [`Self::went`] or
    /// [`Self::back`].
    pub fn send(&mut self, text: &str) -> u64 {
        self.sends += 1;
        self.sent.push(Sent {
            text: text.to_owned(),
            number: self.sends,
            taken: false,
            merged: false,
        });
        self.sends
    }

    /// corral took it, with what was left in the agent's input box if `merged`.
    pub fn went(&mut self, number: u64, merged: bool) {
        if let Some(sent) = self.sent.iter_mut().find(|sent| sent.number == number) {
            (sent.taken, sent.merged) = (true, merged);
        } else if let Some(id) = self.landed.get(&number).filter(|_| merged) {
            self.merged.insert(id.clone());
        }
    }

    /// corral did not take it: what to put back in the box; none when it got there all the same.
    pub fn back(&mut self, number: u64) -> Option<String> {
        let at = self.sent.iter().position(|sent| sent.number == number)?;
        Some(self.sent.remove(at).text)
    }

    /// The agent's turn ended and all of it was read: what was taken and did not come is not to
    /// come as it was sent.
    pub fn over(&mut self) {
        self.sent.retain(|sent| !sent.taken);
    }

    /// Whether what was left in the agent's input box went with the message `id`.
    pub fn merged(&self, id: &str) -> bool {
        self.merged.contains(id)
    }

    /// The messages `new` came: what was sent of them is no longer on its way. One can have
    /// several, sent while the agent worked, and what was left in its input box.
    fn land(&mut self, new: &[String]) {
        for id in new {
            let Some(What::User {
                text, truncated, ..
            }) = self.place(id).map(|at| &self.items[at].what)
            else {
                continue;
            };
            let (mut text, truncated) = (one_line(text), *truncated);
            self.sent.retain(|sent| {
                let words = one_line(&sent.text);
                match text.find(&words) {
                    Some(at) => text.replace_range(at..at + words.len(), ""),
                    None if truncated && words.starts_with(&text) => {}
                    None => return true,
                }
                if sent.merged {
                    self.merged.insert(id.clone());
                }
                self.landed.insert(sent.number, id.clone());
                false
            });
        }
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// Since when the agent has been at its turn, as corral tells: what came before is over.
    pub fn began(&mut self, at: Option<f64>) {
        self.began = at;
    }

    /// The agent's directory, which it may give its files from.
    pub fn works_in(&mut self, cwd: Option<&str>) {
        self.cwd = cwd.unwrap_or_default().into();
    }

    /// Whether anything has been read, if only that there is nothing yet.
    pub fn read(&self) -> bool {
        self.read
    }

    /// What the agent runs on, as corral said last.
    pub fn runs(&self) -> &Runs {
        &self.runs
    }

    /// Where the item is.
    pub fn place(&self, id: &str) -> Option<usize> {
        self.places.get(id).copied()
    }

    /// What to read to have what is new.
    pub fn next(&self) -> Ask {
        self.after.clone().map_or(Ask::Last, Ask::After)
    }

    /// What to read to have what was before; none at the start of the conversation.
    pub fn older(&self) -> Option<Ask> {
        self.before.clone().map(Ask::Before)
    }

    /// Takes in what corral answered to `ask`, in the order it gave: a message typed while the
    /// agent worked has an earlier time than what it comes after. The answer's cursors are of its
    /// own section: only the one on the side read to is where this conversation ends now.
    pub fn take(&mut self, ask: &Ask, section: Section) -> Took {
        let mut took = Took {
            reset: section.reset && self.read,
            ..Took::default()
        };
        self.read = true;
        self.runs = section.runs;
        if section.reset || *ask == Ask::Last {
            self.items.clear();
            self.places.clear();
            (self.after, self.before) = (section.after, section.before);
        } else if let Ask::After(_) = ask {
            self.after = section.after.or(self.after.take());
        } else {
            self.before = section.before;
        }
        let back = matches!(ask, Ask::Before(_)) && !section.reset;
        // A call or a command from before what was read, which went on since: it comes with the
        // section it is in. Those have the time they were made, in order.
        let made = |item: &Item| match item.what {
            What::Tool { .. } | What::Command { .. } => item.at,
            _ => None,
        };
        let first = self
            .items
            .iter()
            .find_map(made)
            .filter(|_| self.before.is_some());
        let earlier = |item: &Item| made(item).zip(first).is_some_and(|(at, first)| at < first);
        // Those not there yet, each run of them with the place of the one it comes before.
        let mut fresh: Vec<(usize, Vec<Item>)> = Vec::new();
        let mut run = Vec::new();
        for item in section.items {
            match self.places.get(&item.id) {
                Some(&at) => {
                    fresh.push((at, std::mem::take(&mut run)));
                    if !back || self.items[at] != item {
                        took.changed.push(item.id.clone());
                        self.items[at] = item;
                    }
                }
                None if !back && earlier(&item) => {}
                None => run.push(item),
            }
        }
        fresh.push((if back { 0 } else { self.items.len() }, run));
        for (at, run) in fresh.into_iter().rev() {
            if !back {
                took.new
                    .splice(0..0, run.iter().map(|item| item.id.clone()));
            }
            self.items.splice(at..at, run);
        }
        let places = self.items.iter().enumerate();
        self.places = places.map(|(at, item)| (item.id.clone(), at)).collect();
        if !self.sent.is_empty() {
            self.land(&took.new);
        }
        took
    }

    /// Where what the agent does now begins: at its last steps and the short words between them,
    /// after what the user said last and what it said at length.
    fn live(&self) -> usize {
        // Sent since, and nothing more is known: what it said last was the end of its turn.
        let over = self.began.is_none()
            && !self.sent.is_empty()
            && self.items.last().is_some_and(Item::said);
        // The clocks of its log and of corral are not the same to the second.
        let since = |item: &Item| match item.at.zip(self.began) {
            Some((at, began)) => at >= began - 1.0,
            None => true,
        };
        let now = self.items.iter().rev().take_while(|item| {
            let on = item.step() || item.what == What::Other || item.brief();
            on && !over && since(item)
        });
        self.items.len() - now.count()
    }

    /// The words said on the way, by their places before `live`: short, with a step after them in
    /// the turn and something said later in it.
    fn on_the_way(&self, live: usize) -> HashSet<usize> {
        let mut words = HashSet::new();
        // From the end, of the turn so far: a step, and something said.
        let (mut step, mut said) = (false, false);
        for (at, item) in self.items.iter().enumerate().rev() {
            match item.what {
                What::User { .. } | What::Command { .. } => (step, said) = (false, false),
                What::Assistant { .. } => {
                    if at < live && step && said && item.brief() {
                        words.insert(at);
                    }
                    said = true;
                }
                _ => step |= item.counts(),
            }
        }
        words
    }

    /// The rows on show; `working` while the agent works, whose last steps are still going on.
    pub fn rows(&self, working: bool) -> Vec<Row> {
        let end = self.items.len();
        let live = if working { self.live() } else { end };
        let words = self.on_the_way(live);
        let mut rows = Vec::new();
        // The end of the turn so far, and whether the next thing the user does starts another.
        let mut ended: Option<f64> = None;
        let mut at = 0;
        while at < live {
            let item = &self.items[at];
            let kind = match &item.what {
                What::User { .. } => Kind::You,
                What::Assistant { .. } if !words.contains(&at) => Kind::Agent,
                What::Command { .. } => Kind::Command,
                What::Event { .. } => Kind::Note,
                _ => {
                    let on = |at: &usize| {
                        let item = &self.items[*at];
                        item.step() || item.what == What::Other || words.contains(at)
                    };
                    let to = at + (at..live).take_while(on).count();
                    self.fold(at..to, &words, &mut rows);
                    ended = self.ended(at..to, ended);
                    at = to;
                    continue;
                }
            };
            if matches!(kind, Kind::You | Kind::Command) {
                let long = item.at.zip(ended).is_some_and(|(at, to)| at - to >= APART);
                if long {
                    rows.push(Row {
                        kind: Kind::Time,
                        items: at..at,
                    });
                }
                ended = None;
            }
            ended = self.ended(at..at + 1, ended);
            rows.push(Row {
                kind,
                items: at..at + 1,
            });
            at += 1;
        }
        let now = Row {
            kind: Kind::Steps { live: true },
            items: live..end,
        };
        let started = live < end
            && self.items[live..]
                .iter()
                .any(|item| !matches!(item.what, What::Other));
        if started {
            rows.push(now.clone());
        }
        rows.extend((0..self.sent.len()).map(|at| Row {
            kind: Kind::Sent(at),
            items: end..end,
        }));
        if working && !started {
            rows.push(Row {
                items: end..end,
                ..now
            });
        }
        rows
    }

    /// The steps and the words in `items` as rows: one for them all, or without a step to go in
    /// with, each word its own.
    fn fold(&self, items: Range<usize>, words: &HashSet<usize>, rows: &mut Vec<Row>) {
        let mut row = |kind: Kind, items: Range<usize>| rows.push(Row { kind, items });
        let steps = Kind::Steps { live: false };
        if self.items[items.clone()].iter().any(Item::counts) {
            return row(steps, items);
        }
        let mut from = items.start;
        for at in items.clone().chain([items.end]) {
            let word = words.contains(&at) && at < items.end;
            if !word && at < items.end {
                continue;
            }
            if self.items[from..at].iter().any(Item::step) {
                row(steps, from..at);
            }
            if word {
                row(Kind::Agent, at..at + 1);
            }
            from = at + 1;
        }
    }

    /// When the last of `items` was over, or `before` that.
    fn ended(&self, items: Range<usize>, before: Option<f64>) -> Option<f64> {
        let ends = self.items[items].iter().filter_map(Item::ended);
        ends.chain(before).reduce(f64::max)
    }

    /// The rows on show in lines: a row of steps has each of them under it, with the words between
    /// them, when one of them is in `open`; while it is live, else what was said last and the last
    /// steps.
    pub fn entries(&self, working: bool, open: &HashSet<String>) -> Vec<Entry> {
        let id = |item: Option<&Item>| item.map_or(String::new(), |item| item.id.clone());
        let mut entries = Vec::new();
        for row in self.rows(working) {
            let items = &self.items[row.items.clone()];
            let ends = match row.kind {
                Kind::Sent(at) => {
                    let name = format!("sent {}", self.sent[at].number);
                    (name.clone(), name)
                }
                Kind::Time => {
                    let name = format!("time {}", id(self.items.get(row.items.start)));
                    (name.clone(), name)
                }
                _ => (id(items.first()), id(items.last())),
            };
            entries.push(Entry {
                step: None,
                last: false,
                ends,
                row: row.clone(),
            });
            entries.extend(self.under(&row, open).into_iter().map(|at| Entry {
                row: row.clone(),
                step: Some(at),
                last: false,
                ends: (id(self.items.get(at)), id(self.items.get(at))),
            }));
            if let Some(entry) = entries.last_mut() {
                entry.last = true;
            }
        }
        entries
    }

    /// What is out under a row, in the order it was.
    fn under(&self, row: &Row, open: &HashSet<String>) -> Vec<usize> {
        let Kind::Steps { live } = row.kind else {
            return Vec::new();
        };
        let all = row.items.clone();
        let all = all.filter(|&at| self.items[at].counts() || self.items[at].said());
        if self.is_open(row, open) {
            return all.collect();
        }
        if !live {
            return Vec::new();
        }
        let (words, steps): (Vec<usize>, Vec<usize>) = all.partition(|&at| self.items[at].said());
        let mut out = steps[steps.len().saturating_sub(OUT)..].to_vec();
        out.extend(words.last());
        out.sort_unstable();
        out
    }

    /// Whether a row of steps shows them all.
    pub fn is_open(&self, row: &Row, open: &HashSet<String>) -> bool {
        matches!(row.kind, Kind::Steps { .. })
            && self.items[row.items.clone()]
                .iter()
                .any(|item| open.contains(&item.id))
    }

    /// The steps and the words in a row there is something to say of.
    pub fn within(&self, row: &Row) -> usize {
        let items = self.items[row.items.clone()].iter();
        items.filter(|item| item.counts() || item.said()).count()
    }

    /// Whether all there is in a row of steps is thinking, over by now: there is nothing to open.
    pub fn only_thought(&self, row: &Row) -> bool {
        let thinking = |item: &Item| matches!(item.what, What::Thinking { .. } | What::Other);
        row.kind == Kind::Steps { live: false }
            && self.items[row.items.clone()].iter().all(thinking)
    }

    /// The line a row of steps is folded into, at `now`: how long it took, from what the user said
    /// right before, or else the first thing in it, to the end of the last one, and what was done.
    /// Of thinking alone, how long that was in all, as far as it is known.
    pub fn worked(&self, row: &Row, now: f64) -> Worked {
        let items = &self.items[row.items.clone()];
        if self.only_thought(row) {
            let long = items.iter().filter_map(|item| match item.what {
                What::Thinking { seconds } => seconds,
                _ => None,
            });
            return Worked {
                time: match long.sum::<f64>() {
                    long @ 1.0.. => format!("Thought for {}", how_long(long)),
                    _ => "Thought".into(),
                },
                did: Vec::new(),
            };
        }
        let before = row.items.start.checked_sub(1).map(|at| &self.items[at]);
        let asked = before
            // Not since then when what it works on is still on its way.
            .filter(|_| !items.is_empty() || self.sent.is_empty())
            .filter(|item| items.is_empty() || matches!(item.what, What::User { .. }))
            .and_then(|item| item.at);
        let began = asked.or_else(|| {
            let first = items.first()?;
            match first.what {
                What::Thinking { seconds } => Some(first.at? - seconds.unwrap_or(0.0)),
                _ => first.at,
            }
        });
        if row.kind == (Kind::Steps { live: true }) {
            let time = began.map(|from| format!("Working {}", long(now - from)));
            return Worked {
                time: time.unwrap_or("Working".into()),
                did: Vec::new(),
            };
        }
        let ended = self.ended(row.items.clone(), None);
        let time = began.zip(ended).map(|(from, to)| long(to - from));
        let did = did(items, &self.cwd);
        Worked {
            time: match time {
                None if did.is_empty() => "Worked".into(),
                time => time.unwrap_or_default(),
            },
            did,
        }
    }

    /// What the jump list has: each thing the user said, or with a `query` each message on either
    /// side that has it, in the words around it.
    pub fn jumps(&self, query: &str) -> Vec<Jump> {
        let query = one_line(&query.to_lowercase());
        let found = self.items.iter().filter_map(|item| {
            let text = match &item.what {
                What::User { text, .. } if query.is_empty() => {
                    one_line(text).chars().take(160).collect()
                }
                What::User { text, .. } | What::Assistant { text, .. } if !query.is_empty() => {
                    around(text, &query)?
                }
                _ => return None,
            };
            Some(Jump {
                id: item.id.clone(),
                text,
                at: item.at,
            })
        });
        found.collect()
    }
}

/// What was done in `items`, by what each step is and never by its tool's name; what cannot be
/// told from them is left out. The same file counts once, given from `cwd` or in full; one that was
/// changed only in part failed, and has its lines.
fn did(items: &[Item], cwd: &Path) -> Vec<Did> {
    let (mut changed, mut read) = (HashSet::new(), HashSet::new());
    // The lines in all the files; whether each is known, and each file.
    let (mut lines, mut all, mut named) = ((0, 0), true, true);
    let mut commands = 0;
    for item in items {
        let What::Tool {
            action,
            target,
            status,
            added,
            removed,
            ..
        } = &item.what
        else {
            continue;
        };
        let file = target.as_deref().filter(|target| !target.trim().is_empty());
        let file = file.map(|file| cwd.join(file));
        let counted = added.is_some() || removed.is_some();
        let done = !matches!(status, Progress::Failed | Progress::Running);
        match action {
            Action::Run => commands += 1,
            Action::Edit if done || counted => {
                all &= counted;
                named &= file.is_some();
                changed.extend(file);
                lines.0 += added.unwrap_or(0);
                lines.1 += removed.unwrap_or(0);
            }
            Action::Read if done => read.extend(file),
            _ => {}
        }
    }
    let mut did = Vec::new();
    if named && !changed.is_empty() {
        did.push(Did::Changed(changed.len(), all.then_some(lines)));
    } else if named && !read.is_empty() {
        did.push(Did::Read(read.len()));
    }
    if commands > 0 {
        did.push(Did::Commands(commands));
    }
    let steps = items.iter().filter(|item| item.counts()).count();
    if did.is_empty() && steps > 0 {
        did.push(Did::Steps(steps));
    }
    did
}

/// How a line of an opened step is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Faint,
    Added,
    Removed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub text: gpui::SharedString,
    pub tone: Tone,
}

/// The most of one line that is drawn: some output is a single endless one.
const LINE: usize = 2000;
/// The lines around a change.
const AROUND: usize = 3;
const CUT: &str = "Cut short: corral gives no more of it.";

/// An opened step in lines: the changes to its files, or what it was given and what came of it.
pub fn lines(item: &Item, detail: &Detail) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut push = |text: &str, tone: Tone| {
        let text = plain(text);
        let cut = text.char_indices().nth(LINE).map(|(at, _)| at);
        let text = cut.map_or(text.clone(), |at| format!("{}…", &text[..at]));
        lines.push(Line {
            text: text.into(),
            tone,
        });
    };
    let changes = detail.changes.as_deref().unwrap_or_default();
    for change in changes {
        if let Some(file) = change.file.as_ref().filter(|_| changes.len() > 1) {
            push(file, Tone::Faint);
        }
        let text = |side: &Option<Text>| side.clone().unwrap_or_default();
        let (old, new) = (text(&change.old), text(&change.new));
        let diff = similar::TextDiff::configure()
            .timeout(std::time::Duration::from_millis(500))
            .diff_lines(&old.text, &new.text);
        for (at, group) in diff.grouped_ops(AROUND).iter().enumerate() {
            if at > 0 {
                push("⋯", Tone::Faint);
            }
            for change in group.iter().flat_map(|op| diff.iter_changes(op)) {
                let (mark, tone) = match change.tag() {
                    similar::ChangeTag::Equal => (' ', Tone::Faint),
                    similar::ChangeTag::Insert => ('+', Tone::Added),
                    similar::ChangeTag::Delete => ('-', Tone::Removed),
                };
                push(
                    &format!("{mark} {}", change.value().trim_end_matches('\n')),
                    tone,
                );
            }
        }
        if old.truncated || new.truncated {
            push(CUT, Tone::Faint);
        }
    }
    if changes.is_empty() {
        if let Some(input) = &detail.input {
            given(item, input)
                .lines()
                .for_each(|line| push(line, Tone::Faint));
            if input.truncated {
                push(CUT, Tone::Faint);
            }
        }
        // None of a picture that was read, say.
        let output = detail.output.as_ref();
        match output.filter(|output| !output.text.trim().is_empty() || output.truncated) {
            Some(output) => {
                let text = output.text.trim_end().lines();
                text.for_each(|line| push(line, Tone::Plain));
                if output.truncated {
                    push(CUT, Tone::Faint);
                }
            }
            None if item.running() => push("Nothing yet.", Tone::Faint),
            None => push("No output to show.", Tone::Faint),
        }
    }
    if lines.is_empty() {
        lines.push(Line {
            text: "Nothing changed in it.".into(),
            tone: Tone::Faint,
        });
    }
    lines
}

/// What a tool was given, in words: corral gives it as JSON, which it is no more where it was cut
/// short. Of a command only that; of another tool each part but the one its line says already.
fn given(item: &Item, input: &Text) -> String {
    let What::Tool { action, target, .. } = &item.what else {
        return input.text.clone();
    };
    let target = target.as_deref().unwrap_or_default();
    let parts = match serde_json::from_str(&input.text) {
        Ok(Value::Object(parts)) => parts,
        _ if *action == Action::Run && !target.is_empty() => return format!("$ {target}"),
        _ => return input.text.clone(),
    };
    if let (Action::Run, Some(Value::String(command))) = (action, parts.get("command")) {
        return format!("$ {command}");
    }
    let parts = parts.iter().filter_map(|(name, value)| match value {
        Value::String(value) if value == target => None,
        Value::String(value) => Some(format!("{name}: {value}")),
        value => Some(format!("{name}: {value}")),
    });
    parts.collect::<Vec<_>>().join("\n")
}

/// A line of output as a terminal would leave it: without its colours, and what was written over
/// gone.
fn plain(line: &str) -> String {
    let line = line.trim_end_matches('\r');
    let line = line.rsplit('\r').next().unwrap_or_default();
    let mut out = String::with_capacity(line.len());
    let mut letters = line.chars().peekable();
    while let Some(c) = letters.next() {
        match c {
            '\u{1b}' => match letters.next() {
                Some('[') => {
                    letters.by_ref().find(|c| ('@'..='~').contains(c));
                }
                Some(']') => {
                    // Up to its bell, or the escape before its `\`.
                    let end = letters.by_ref().find(|c| matches!(c, '\u{7}' | '\u{1b}'));
                    letters.next_if(|_| end == Some('\u{1b}'));
                }
                _ => {}
            },
            '\t' => out.push_str("    "),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}
