//! How much is left of what each agent may use (DESIGN §13 P5-224), worked out apart from the
//! drawing so it can be tested: `corral quota` (ranch R68) for Claude, Codex and agy, and `canter
//! balance --json` (canter P2-341) for DeepSeek; what to say of each, and when to ask again. It
//! reads those two commands and nothing else. `window_quota.rs` has them read in the background,
//! and draws them in the Overview; `menubar_view.rs` in the menu bar's panel.
use crate::{
    activity::{WEEKDAYS, day_of, weekday},
    overview::long_time,
};
use serde::Deserialize;
use serde_json::Value;
use std::{
    io,
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};

/// canter, found on PATH.
pub const CANTER: &str = "canter";
/// How long a call may take: canter itself waits up to ten seconds for the network.
pub const CORRAL_LIMIT: Duration = Duration::from_secs(15);
pub const CANTER_LIMIT: Duration = Duration::from_secs(25);

/// Those shown, in this order: the first three as `corral quota` names them, then canter's.
const NAMES: [(&str, &str); 4] = [
    ("claude", "Claude"),
    ("codex", "Codex"),
    ("agy", "agy"),
    ("deepseek", "DeepSeek"),
];
const DEEPSEEK: usize = 3;

/// From how much of it used, in percent, a limit is running low.
const LOW: u32 = 80;
/// How old a number is, in seconds, when it no longer says how it is now.
const OLD: f64 = 3600.0;

/// One of a provider's limits: so much in so long.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Span {
    pub id: String,
    /// The models it is for (agy).
    pub group: Option<String>,
    pub minutes: Option<f64>,
    /// None when it is not known, which is not nought.
    pub used_percent: Option<f64>,
    pub resets_at: Option<f64>,
    /// When the provider gave the number, not when it was asked for.
    pub at: f64,
}

/// What is left on an account, in one currency; the amounts as canter writes them.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Balance {
    pub currency: String,
    pub total: String,
    pub granted: String,
    pub topped_up: String,
}

/// What is known of a provider.
#[derive(Clone, Debug, PartialEq)]
pub enum Known {
    /// Not on this Mac, not set up, or its command is from before it could say: not shown.
    Absent,
    /// Nothing yet, and why.
    Nothing(String),
    Spans(Vec<Span>),
    Money {
        /// It is enough to go on.
        available: bool,
        balances: Vec<Balance>,
        at: f64,
    },
}

/// Why a command gave no answer.
enum Failed {
    /// There is no such command here.
    Missing,
    Unanswered,
}

/// What `program` with `args` writes; its exit code says nothing the text does not.
fn ask(program: &str, args: &[&str], limit: Duration) -> Result<Vec<u8>, Failed> {
    let output = crate::command::run(program, args, None, limit, &AtomicBool::new(false));
    output.map(|output| output.stdout).map_err(|error| {
        let kind = error.downcast_ref::<io::Error>().map(io::Error::kind);
        match kind {
            Some(io::ErrorKind::NotFound) => Failed::Missing,
            _ => Failed::Unanswered,
        }
    })
}

/// `corral quota`: Claude, Codex and agy; or why it could not be read. Blocks for up to `limit`.
pub fn read_corral(program: &str, limit: Duration) -> Result<[Known; 3], String> {
    const ABSENT: [Known; 3] = [Known::Absent, Known::Absent, Known::Absent];
    let said = match ask(program, &["quota"], limit) {
        Ok(said) => said,
        Err(Failed::Missing) => return Ok(ABSENT),
        Err(Failed::Unanswered) => return Err("corral didn’t answer".into()),
    };
    let unreadable = || "Can’t read what corral answered".to_owned();
    let said: Value = serde_json::from_slice(&said).map_err(|_| unreadable())?;
    if said["error"] == "usage" {
        return Ok(ABSENT);
    }
    let providers = said["providers"].as_array().ok_or_else(unreadable)?;
    Ok([0, 1, 2].map(|place| {
        let (id, name) = NAMES[place];
        let own = providers.iter().find(|provider| provider["name"] == id);
        own.map_or(Known::Absent, |own| spans(own, name))
    }))
}

/// A provider as `corral quota` has it.
fn spans(provider: &Value, name: &str) -> Known {
    let spans = Vec::<Span>::deserialize(&provider["windows"]);
    match (spans, provider["reason"].as_str()) {
        (Ok(spans), _) if !spans.is_empty() => Known::Spans(spans),
        (_, Some("not_installed")) => Known::Absent,
        (_, Some("no_data")) => Known::Nothing(next(name)),
        _ => Known::Nothing(format!("Couldn’t read {name}’s limits")),
    }
}

/// When there is a number again: agy's are fetched beside the read, the others' come with replies.
fn next(name: &str) -> String {
    match name {
        "agy" => "Shows after the next read".into(),
        _ => format!("Shows after {name}’s next reply"),
    }
}

/// `canter balance --json`; blocks for up to `limit`. Never without `--json`: an older canter would
/// take `balance` for a message and send it to a model.
pub fn read_canter(program: &str, limit: Duration) -> Known {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Money {
        available: bool,
        balances: Vec<Balance>,
        fetched_at: f64,
    }
    let said = match ask(program, &["balance", "--json"], limit) {
        Ok(said) => said,
        Err(Failed::Missing) => return Known::Absent,
        Err(Failed::Unanswered) => return Known::Nothing("canter didn’t answer".into()),
    };
    // One from before the option says so in words.
    let Ok(said) = serde_json::from_slice::<Value>(&said) else {
        return Known::Absent;
    };
    if matches!(
        said["code"].as_str(),
        Some("notConfigured" | "serverTooOld")
    ) {
        return Known::Absent;
    }
    if let Some(message) = said["message"].as_str() {
        return Known::Nothing(message.to_owned());
    }
    match Money::deserialize(&said) {
        Ok(money) if !money.balances.is_empty() => Known::Money {
            available: money.available,
            balances: money.balances,
            at: money.fetched_at / 1000.0,
        },
        _ => Known::Nothing("Can’t read what canter answered".into()),
    }
}

/// What the last reads found, in the order shown; none before the first.
#[derive(Debug, Default)]
pub struct Quota([Option<Known>; 4]);

impl Quota {
    /// What this read did not find stays as last read, and grows old.
    fn take(&mut self, place: usize, read: Known) {
        let last = &mut self.0[place];
        let had = matches!(last, Some(Known::Spans(_) | Known::Money { .. }));
        if !(had && matches!(read, Known::Nothing(_))) {
            *last = Some(read);
        }
    }

    pub fn take_corral(&mut self, read: Result<[Known; 3], String>) {
        match read {
            Ok(read) => {
                for (place, read) in read.into_iter().enumerate() {
                    self.take(place, read);
                }
            }
            // It says nothing of any of them.
            Err(why) => {
                for last in &mut self.0[..DEEPSEEK] {
                    last.get_or_insert_with(|| Known::Nothing(why.clone()));
                }
            }
        }
    }

    pub fn take_canter(&mut self, read: Known) {
        self.take(DEEPSEEK, read);
    }

    /// What to show at `now`, Unix seconds; `offset` is how far east of UTC it is at a time.
    pub fn limits(&self, now: f64, offset: fn(i64) -> i64) -> Vec<Limit> {
        let known = self.0.iter().zip(NAMES);
        known
            .filter_map(|(known, (_, name))| match known.as_ref()? {
                Known::Absent => None,
                Known::Nothing(why) => Some(unknown(name, why.clone())),
                Known::Spans(spans) => Some(fullest(name, spans, now, offset)),
                Known::Money {
                    available,
                    balances,
                    at,
                } => Some(left(name, *available, balances, now - at)),
            })
            .collect()
    }
}

fn unknown(name: &'static str, note: String) -> Limit {
    Limit {
        name,
        level: Level::Unknown,
        amount: "Not known yet".into(),
        note,
        ..Limit::default()
    }
}

/// How long ago, short: `3h ago`.
fn ago(age: f64) -> String {
    let hours = (age / 3600.0) as u64;
    match hours {
        0..48 => format!("{hours}h ago"),
        _ => format!("{}d ago", hours / 24),
    }
}

fn read_ago(age: f64) -> String {
    match age {
        ..60.0 => "Read just now".into(),
        _ => format!("Read {} ago", long_time(age)),
    }
}

impl Span {
    /// How much of it is used at `now`; none once it has started again since, as corral has it.
    fn used(&self, now: f64) -> Option<f64> {
        let end = match (self.resets_at, self.minutes) {
            (Some(resets), _) => resets,
            (None, Some(minutes)) => self.at + minutes * 60.0,
            (None, None) => f64::INFINITY,
        };
        self.used_percent.filter(|_| now < end)
    }

    /// The models it is for: `Gemini`.
    fn models(&self) -> Option<&str> {
        let group = self.group.as_deref()?;
        let mut words = [" Models", " models"].into_iter();
        Some(
            words
                .find_map(|word| group.strip_suffix(word))
                .unwrap_or(group),
        )
    }

    /// `5 hours`, `Gemini, week`.
    fn name(&self) -> String {
        let count = |minutes: f64, one: f64| (minutes % one == 0.0).then_some(minutes / one);
        let many = |count: f64, unit: &str| match count {
            1.0 => unit.to_owned(),
            _ => format!("{count} {unit}s"),
        };
        let long = self.minutes.filter(|minutes| *minutes > 0.0);
        let long = long.map(|minutes| {
            let units = [(10080.0, "week"), (1440.0, "day"), (60.0, "hour")];
            let mut units = units.into_iter();
            units
                .find_map(|(one, unit)| Some(many(count(minutes, one)?, unit)))
                .unwrap_or_else(|| many(minutes, "minute"))
        });
        let long = long.unwrap_or_else(|| self.id.clone());
        match self.models() {
            Some(models) => format!("{models}, {long}"),
            None => {
                let mut letters = long.chars();
                let first = letters.next().map(|first| first.to_ascii_uppercase());
                first.into_iter().chain(letters).collect()
            }
        }
    }
}

/// In whole percent; a hundred only when nothing is left.
fn percent(used: f64) -> u32 {
    match used {
        100.0.. => 100,
        _ => (used.round() as u32).min(99),
    }
}

/// The one of `spans` that counts: with the most used, of those as full the one that starts again
/// first. Models are used up until all of theirs that is has started again; of more than one
/// group of them it is the first to be back.
fn fullest(name: &'static str, spans: &[Span], now: f64, offset: fn(i64) -> i64) -> Limit {
    // The clock today, and after that the day; `whole` with the clock as well.
    let when = |time: f64, whole: bool| {
        let time = time as i64;
        let (east, now) = (offset(time), now as i64);
        let minute = (time + east).rem_euclid(86400) / 60;
        let clock = format!("{:02}:{:02}", minute / 60, minute % 60);
        let day = day_of(time, east);
        if day == day_of(now, offset(now)) {
            return clock;
        }
        let day = WEEKDAYS[weekday(day)];
        if whole {
            format!("{day} {clock}")
        } else {
            day.to_owned()
        }
    };
    let row = |span: &Span| {
        let (used, resets) = match span.used(now) {
            Some(used) => (format!("{}%", percent(used)), span.resets_at),
            None => ("Not known".into(), None),
        };
        let resets = resets.map(|time| format!("resets {}", when(time, true)));
        [span.name(), used, resets.unwrap_or_default()]
    };
    let rows = spans.iter().map(row).collect();
    let known = spans
        .iter()
        .filter_map(|span| Some((span, span.used(now)?)));
    let resets = |span: &Span| span.resets_at.unwrap_or(f64::INFINITY);
    let mut groups: Vec<_> = spans.iter().map(|span| &span.group).collect();
    groups.sort();
    groups.dedup();
    let out = groups.iter().filter_map(|group| {
        let own = known.clone().filter(|(span, _)| span.group == **group);
        own.filter(|(_, used)| percent(*used) == 100)
            .max_by(|(a, _), (b, _)| resets(a).total_cmp(&resets(b)))
    });
    let some_left = out.clone().count() < groups.len();
    let back = out.min_by(|(a, _), (b, _)| resets(a).total_cmp(&resets(b)));
    let most = back.or_else(|| {
        known.min_by(|(a, used_a), (b, used_b)| {
            used_b
                .total_cmp(used_a)
                .then(resets(a).total_cmp(&resets(b)))
        })
    });
    let Some((span, used)) = most else {
        return Limit {
            rows,
            ..unknown(name, next(name))
        };
    };
    let percent = percent(used);
    let level = match percent {
        100 => Level::UsedUp,
        LOW.. => Level::Low,
        _ => Level::Plenty,
    };
    let models = span.models().filter(|_| back.is_some() && some_left);
    let back = span.resets_at.map(|time| when(time, false));
    let back = back.unwrap_or_default();
    let age = now - span.at;
    let old = age > OLD;
    // Nothing comes from one used up, whose number stays true until it starts again.
    let aged = old && (level != Level::UsedUp || back.is_empty());
    let when = match level {
        _ if aged || back.is_empty() => String::new(),
        Level::UsedUp => format!("back {back}"),
        _ => format!("resets {back}"),
    };
    Limit {
        name,
        models: models.unwrap_or_default().to_owned(),
        level,
        old,
        used: Some((used / 100.0).clamp(0.0, 1.0) as f32),
        amount: match level {
            Level::UsedUp => "Used up".into(),
            _ => format!("{percent}% used"),
        },
        when,
        age: if aged { ago(age) } else { String::new() },
        back,
        rows,
        note: read_ago(age),
    }
}

/// `amount` of `currency`: `¥86.20`.
fn sum(currency: &str, amount: &str) -> String {
    match currency {
        "CNY" => format!("¥{amount}"),
        "USD" => format!("${amount}"),
        _ => format!("{currency} {amount}"),
    }
}

/// What is left on an account, read `age` seconds ago: in yuan if there are any.
fn left(name: &'static str, available: bool, balances: &[Balance], age: f64) -> Limit {
    let mut balances: Vec<&Balance> = balances.iter().collect();
    balances.sort_by_key(|balance| balance.currency != "CNY");
    let shown = balances[0];
    let number = |amount: &str| amount.parse::<f64>().ok();
    let few = match &*shown.currency {
        "CNY" => 20.0,
        "USD" => 3.0,
        _ => 0.0,
    };
    let level = match number(&shown.total) {
        _ if !available => Level::UsedUp,
        Some(total) if total < few => Level::Low,
        _ => Level::Plenty,
    };
    let row = |what: &str, balance: &Balance, amount: &str| {
        [what.into(), sum(&balance.currency, amount), String::new()]
    };
    let rows = balances.iter().flat_map(|balance| {
        let granted = number(&balance.granted) != Some(0.0) && !balance.granted.is_empty();
        let granted = granted.then(|| row("Granted", balance, &balance.granted));
        [row("Topped up", balance, &balance.topped_up)]
            .into_iter()
            .chain(granted)
    });
    let old = age > OLD;
    Limit {
        name,
        level,
        old,
        amount: match level {
            Level::UsedUp => "Used up".into(),
            _ => format!("{} left", sum(&shown.currency, &shown.total)),
        },
        age: if old { ago(age) } else { String::new() },
        rows: rows.collect(),
        note: read_ago(age),
        ..Limit::default()
    }
}

/// How it stands with a limit, which gives it its colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Level {
    #[default]
    Plenty,
    Low,
    UsedUp,
    Unknown,
}

/// A provider as it is shown.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Limit {
    pub name: &'static str,
    /// The models that are used up while others of its own are left: `Gemini`.
    pub models: String,
    pub level: Level,
    /// The number is more than an hour old.
    pub old: bool,
    /// How much of it is used, of 1, for the thin line; none for money and the unknown.
    pub used: Option<f32>,
    /// `62% used`, `¥86.20 left`, `Used up`, `Not known yet`.
    pub amount: String,
    /// When it starts again: `resets 15:40`, `back Mon`; empty when nobody says.
    pub when: String,
    /// `3h ago`, for an old number, in the place of `when`.
    pub age: String,
    /// When what is used up comes back: `15:40`.
    pub back: String,
    /// All there is, for the mouse over it: what, how much, and when it starts again.
    pub rows: Vec<[String; 3]>,
    /// Under them: when it was read, or why nothing is known.
    pub note: String,
}

impl Limit {
    /// What it goes by: `Claude`, or `agy Gemini` when only those models are used up.
    pub fn label(&self) -> String {
        match &*self.models {
            "" => self.name.to_owned(),
            models => format!("{} {models}", self.name),
        }
    }

    /// Known as an amount of money, which has no line.
    pub fn is_money(&self) -> bool {
        self.used.is_none() && self.level != Level::Unknown
    }
}

/// What the Overview adds under its sentence: who is used up, to stand out, and the rest.
pub fn used_up(limits: &[Limit]) -> Vec<(String, String)> {
    let out = limits.iter().filter(|limit| limit.level == Level::UsedUp);
    out.map(|limit| {
        let until = match &*limit.back {
            "" => ".".into(),
            back => format!(" until {back}."),
        };
        let who = match &*limit.models {
            "" => format!("{} is used up", limit.name),
            models => format!("{}’s {models} models are used up", limit.name),
        };
        (who, until)
    })
    .collect()
}

/// How often a command is asked while the Overview or the menu bar's panel is open, and else.
pub struct Often {
    pub open: Duration,
    pub shut: Duration,
}

pub const CORRAL_OFTEN: Often = Often {
    open: Duration::from_secs(60),
    shut: Duration::from_secs(300),
};
/// Never closer: canter asks DeepSeek anew each time.
pub const CANTER_OFTEN: Often = Often {
    open: Duration::from_secs(300),
    shut: Duration::from_secs(300),
};

/// When a command was last asked, and whether it is still out.
#[derive(Debug, Default)]
pub struct Pace {
    /// By the clock that stops while the computer sleeps, and by the one on the wall.
    begun: Option<(Instant, f64)>,
    out: bool,
}

impl Pace {
    /// Whether to ask now, the time by both clocks; if so it counts as begun, until [`Self::done`].
    pub fn begin(&mut self, often: &Often, open: bool, now: (Instant, f64)) -> bool {
        let every = if open { often.open } else { often.shut };
        let soon = self.begun.is_some_and(|begun| {
            // It may have slept, or its clock been set.
            let past = now.0.duration_since(begun.0).as_secs_f64();
            past.max(now.1 - begun.1) < every.as_secs_f64()
        });
        if self.out || soon {
            return false;
        }
        self.begun = Some(now);
        self.out = true;
        true
    }

    pub fn done(&mut self) {
        self.out = false;
    }
}
