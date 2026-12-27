//! A chat with an agent (DESIGN §13 P5-230), the part that needs no window: the conversation put
//! together from the sections `corral transcript` gives (ranch R71), the rows it is shown in, the
//! steps between two messages folded into one line, and what each step and line says.
//! `chat_view.rs` draws it. What was said is held in memory alone: never logged, never kept on disk.
use crate::card::how_long;
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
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
    /// The steps between two messages, in one line; `live` for the last ones while it works.
    Steps {
        live: bool,
    },
    Command,
    /// Something that happened, in one faint line.
    Note,
    /// What was sent from here and is not in the conversation yet, by its place in [`Talk::sent`].
    Sent(usize),
}

/// A row on show, and the items in it, by their places in [`Talk::items`]; none for the line that
/// says the agent works before its first step.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub kind: Kind,
    pub items: Range<usize>,
}

/// A line of the list the conversation is shown in: a row's own, or one of its steps' under it
/// while the row is open. Each step has its own, so that of a long turn only those in view are
/// drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub row: Row,
    /// The step's place in [`Talk::items`]; none for the row's own line.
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
        self.step.is_some() == other.step.is_some()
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

/// A step in words.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    /// `None` for a thought.
    pub action: Option<Action>,
    pub verb: String,
    /// What it was used on, in one line.
    pub target: String,
    /// The lines added and removed.
    pub changed: Option<(u64, u64)>,
    /// How it ended and how long it took.
    pub right: String,
    pub failed: bool,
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
        Action::Other => tool,
    };
    let failed = status == Progress::Failed;
    let changed = match lines {
        (None, None) => None,
        (added, removed) => Some((added.unwrap_or(0), removed.unwrap_or(0))),
    }
    .filter(|_| !failed);
    let time = seconds.map(took);
    let right = match (failed, time) {
        (true, Some(time)) => format!("failed · {time}"),
        (true, None) => "failed".into(),
        (false, Some(time)) if changed.is_none() => time,
        _ => String::new(),
    };
    Some(Step {
        action: Some(action),
        verb: verb.to_owned(),
        target: short(&one_line(target.as_deref().unwrap_or_default()), cwd, home),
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
    sent: Vec<Sent>,
    sends: u64,
    /// The message each send came in, by its number.
    landed: HashMap<u64, String>,
    /// The messages that what was left in the agent's input box went with.
    merged: HashSet<String>,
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

    /// Whether anything has been read, if only that there is nothing yet.
    pub fn read(&self) -> bool {
        self.read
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

    /// The rows on show; `working` while the agent works, whose last steps are still going on.
    pub fn rows(&self, working: bool) -> Vec<Row> {
        let mut rows = Vec::new();
        let mut steps: Option<usize> = None;
        let fold = |steps: &mut Option<usize>, to: usize, live: bool, rows: &mut Vec<Row>| {
            if let Some(from) = steps.take()
                && self.items[from..to].iter().any(Item::step)
            {
                rows.push(Row {
                    kind: Kind::Steps { live },
                    items: from..to,
                });
            }
        };
        for (at, item) in self.items.iter().enumerate() {
            let kind = match &item.what {
                What::User { .. } => Kind::You,
                What::Assistant { .. } => Kind::Agent,
                What::Command { .. } => Kind::Command,
                What::Event { .. } => Kind::Note,
                What::Thinking { .. } | What::Tool { .. } | What::Other => {
                    steps.get_or_insert(at);
                    continue;
                }
            };
            fold(&mut steps, at, false, &mut rows);
            rows.push(Row {
                kind,
                items: at..at + 1,
            });
        }
        let end = self.items.len();
        fold(&mut steps, end, working, &mut rows);
        let live = Kind::Steps { live: true };
        let started = rows.last().is_some_and(|row| row.kind == live);
        rows.extend((0..self.sent.len()).map(|at| Row {
            kind: Kind::Sent(at),
            items: end..end,
        }));
        if working && !started {
            rows.push(Row {
                kind: live,
                items: end..end,
            });
        }
        rows
    }

    /// The rows on show in lines: a row of steps has each of them under it while it is live, or
    /// when one of them is in `open`.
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
                _ => (id(items.first()), id(items.last())),
            };
            entries.push(Entry {
                step: None,
                last: false,
                ends,
                row: row.clone(),
            });
            if self.is_open(&row, open) {
                let steps = row.items.clone().filter(|&at| self.items[at].step());
                entries.extend(steps.map(|at| Entry {
                    row: row.clone(),
                    step: Some(at),
                    last: false,
                    ends: (id(self.items.get(at)), id(self.items.get(at))),
                }));
            }
            if let Some(entry) = entries.last_mut() {
                entry.last = true;
            }
        }
        entries
    }

    /// Whether a row of steps shows them.
    pub fn is_open(&self, row: &Row, open: &HashSet<String>) -> bool {
        match row.kind {
            Kind::Steps { live } => {
                live || self.steps(row).iter().any(|item| open.contains(&item.id))
            }
            _ => false,
        }
    }

    /// The steps in a row.
    pub fn steps(&self, row: &Row) -> Vec<&Item> {
        let items = self.items[row.items.clone()].iter();
        items.filter(|item| item.step()).collect()
    }

    /// Whether all there is in a row of steps is thinking, over by now: there is nothing to open.
    pub fn only_thought(&self, row: &Row) -> bool {
        let thinking = |item: &&Item| matches!(item.what, What::Thinking { .. });
        row.kind == Kind::Steps { live: false } && self.steps(row).iter().all(thinking)
    }

    /// The line a row of steps is folded into, at `now`: from what the user said right before, or
    /// else the first step, to the end of the last one. Of thinking alone, how long that was in
    /// all, as far as it is known.
    pub fn worked(&self, row: &Row, now: f64) -> String {
        let live = row.kind == Kind::Steps { live: true };
        let steps = self.steps(row);
        if self.only_thought(row) {
            let long = steps.iter().filter_map(|item| match item.what {
                What::Thinking { seconds } => seconds,
                _ => None,
            });
            return match long.sum::<f64>() {
                long @ 1.0.. => format!("Thought for {}", how_long(long)),
                _ => "Thought".into(),
            };
        }
        let before = row.items.start.checked_sub(1).map(|at| &self.items[at]);
        let asked = before
            // Not since then when what it works on is still on its way.
            .filter(|_| !steps.is_empty() || self.sent.is_empty())
            .filter(|item| steps.is_empty() || matches!(item.what, What::User { .. }))
            .and_then(|item| item.at);
        let began = asked.or_else(|| {
            let first = steps.first()?;
            match first.what {
                What::Thinking { seconds } => Some(first.at? - seconds.unwrap_or(0.0)),
                _ => first.at,
            }
        });
        let ended = if live {
            Some(now)
        } else {
            let ends = steps.iter().filter_map(|item| match item.what {
                What::Tool { seconds, .. } => Some(item.at? + seconds.unwrap_or(0.0)),
                _ => item.at,
            });
            ends.reduce(f64::max)
        };
        let verb = if live { "Working" } else { "Worked" };
        let time = began.zip(ended).map(|(from, to)| how_long(to - from));
        let mut line = time.map_or(verb.to_owned(), |time| format!("{verb} for {time}"));
        match steps.len() {
            0 => {}
            1 => line.push_str(" · 1 step"),
            many => line.push_str(&format!(" · {many} steps")),
        }
        line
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
