//! What the Agents panel shows for each agent, worked out apart from drawing so it can be tested.
//! Ages follow Saddle's Agents panel in `src/ui.rs` at commit `df1c727`; the rest is paddock's own
//! row (DESIGN §13 P5-18, P5-227): the repository or the name, the effort and how long; under it a
//! preview of what the agent is doing, asking or last said, or the branch it works on; and, opened,
//! the branch as chips, the rest in labelled cells, the full path and the instance.
use crate::{
    agents::{Panel, Rows, Status, group, rows},
    corral::Agent,
    git::{Head, Summary},
    kanban_repos,
    markdown::{self, Block, Span},
    preset::{Color, Theme},
    workspaces::Workspace,
};
use std::path::{Path, PathBuf};

/// A Saddle interface colour, as `Theme::fg/bg` take it.
pub type Pick = fn(&Theme) -> Color;

/// The status dot's colour, whether it breathes, and the status in words for the details.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub color: Pick,
    pub breathing: bool,
    pub label: &'static str,
}

/// Only a working agent's dot breathes.
pub fn look(status: Status) -> Look {
    let (label, color): (_, Pick) = match status {
        Status::Waiting => ("Waiting", |t| t.agents_yellow),
        Status::Error | Status::Failed => ("Error", |t| t.agents_red),
        Status::Stalled => ("Stalled", |t| t.agent_stalled),
        Status::Working => ("Working", |t| t.agents_blue),
        Status::Starting => ("Starting", |t| t.agent_starting),
        Status::Unknown => ("Unknown", |t| t.agents_dim),
        Status::Idle => ("Idle", |t| t.agents_green),
        Status::Paused => ("Paused", |t| t.agents_dim),
        Status::Exited => ("Exited", |t| t.agents_red),
    };
    Look {
        color,
        breathing: status == Status::Working,
        label,
    }
}

/// Whether a status is something going on: a row takes its colour then, and none otherwise
/// (P5-243).
pub fn lively(status: Status) -> bool {
    !matches!(status, Status::Idle | Status::Paused | Status::Unknown)
}

/// How bright a row's words and mark are (P5-243): the longer it has been idle the fainter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shade {
    /// Something is going on, it is unread or the active pane's, or it stopped just now.
    Bright,
    /// Idle for [`SOFT_AFTER`].
    Soft,
    /// Idle for [`FAINT_AFTER`].
    Faint,
}

/// How long an agent has been idle, in seconds, as its row turns a step fainter, and another.
const SOFT_AFTER: f64 = 5.0 * 60.0;
const FAINT_AFTER: f64 = 3600.0;

/// How bright the row of an agent in `status` is, idle since `since` (Unix seconds): `selected`,
/// the active pane's; `unread`, it finished a turn this window hasn't shown yet.
fn shade(status: Status, since: Option<f64>, selected: bool, unread: bool, now: f64) -> Shade {
    if status != Status::Idle || selected || unread {
        return Shade::Bright;
    }
    match since.map_or(0.0, |since| now - since) {
        idle if idle >= FAINT_AFTER => Shade::Faint,
        idle if idle >= SOFT_AFTER => Shade::Soft,
        _ => Shade::Bright,
    }
}

/// How a small mark in a folded stack stands for `a` (P5-243): its status, and as bright as its
/// row is.
pub fn marked(
    panel: &Panel,
    a: &Agent,
    selected: Option<&str>,
    here: &[String],
    now: f64,
) -> (Status, Shade) {
    let status = panel.shown(a, now);
    let selected = selected == Some(a.name.as_str());
    let unread = !here.contains(&a.name) && panel.unread.contains(&a.name);
    let shade = shade(status, origin(a, status), selected, unread, now);
    (status, shade)
}

/// The voice hub as the ear shows it (P5-209): enough to show it in a pane, its status in
/// words and colour, how long it has been so, and whether the ear wears its dot.
#[derive(Clone, Debug)]
pub struct HubMark {
    pub name: String,
    pub cwd: Option<String>,
    pub instance: Option<String>,
    pub look: Look,
    pub time: String,
    pub dot: bool,
}

/// The hub's mark, when there is a hub. The ear wears a dot only while the hub works, waits,
/// stalls, starts or fails: an idle or paused hub leaves the ear as it was.
pub fn hub_mark(panel: &Panel, now: f64) -> Option<HubMark> {
    let hub = panel.hub()?;
    let status = panel.shown(hub, now);
    let time = match origin(hub, status) {
        Some(since) => short_time(Some(now - since)),
        None => String::new(),
    };
    Some(HubMark {
        name: hub.name.clone(),
        cwd: hub.cwd.clone(),
        instance: hub.instance.clone(),
        look: look(status),
        time,
        dot: !matches!(status, Status::Idle | Status::Paused | Status::Unknown),
    })
}

/// The hub's line in the ear's hover note: its status, and for how long when the card says.
pub fn hub_tip(hub: Option<&HubMark>) -> String {
    match hub {
        None => "Hub: Not running".into(),
        Some(hub) if hub.time.is_empty() => format!("Hub: {}", hub.look.label),
        Some(hub) => format!("Hub: {} · {}", hub.look.label, hub.time),
    }
}

/// Since when the card's age counts: the turn while it works, the state while it is idle or
/// waits, the pause while paused; none otherwise.
fn origin(a: &Agent, status: Status) -> Option<f64> {
    match status {
        Status::Working | Status::Stalled if a.state.as_deref() == Some("working") => {
            a.turn_started
        }
        Status::Idle | Status::Waiting | Status::Failed => a.state_started,
        Status::Paused => a.paused_at,
        _ => None,
    }
}

/// Which agent program runs it, in the program's colour.
#[derive(Clone, Debug)]
pub struct Brand {
    pub kind: String,
    pub color: Pick,
}

pub fn brand(kind: &str) -> Brand {
    let color: Pick = match kind.to_ascii_lowercase().as_str() {
        "claude" => |t| t.claude,
        "codex" => |t| t.codex,
        "pi" => |t| t.pi,
        "omp" => |t| t.omp,
        "amp" => |t| t.amp,
        "agy" => |t| t.agy,
        "kimi" => |t| t.kimi,
        "canter" => |t| t.canter,
        _ => |t| t.agents_dim,
    };
    Brand {
        kind: kind.to_owned(),
        color,
    }
}

/// Ages: at most four characters, as in Saddle's time column.
pub fn short_time(value: Option<f64>) -> String {
    match value {
        Some(s) if s >= 1000.0 * 86400.0 => format!("{}y", (s / (365.0 * 86400.0)) as u64),
        Some(s) if s >= 100.0 * 3600.0 => format!("{}d", (s / 86400.0) as u64),
        Some(s) if s >= 36000.0 => format!("{}h", (s / 3600.0) as u64),
        Some(s) if s >= 3600.0 => format!("{:.1}h", s / 3600.0),
        Some(s) if s >= 60.0 => format!("{}m", (s / 60.0) as u64),
        Some(s) => format!("{}s", s.max(0.0) as u64),
        None => "—".into(),
    }
}

/// How long, for the details, in two units: `57s`, `4m 12s`, `1h 12m`, `3d 4h`; the second is left
/// out when it is nought.
pub fn how_long(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    let ((major, big), (minor, small)) = match s {
        0..60 => return format!("{s}s"),
        60..3600 => ((s / 60, 'm'), (s % 60, 's')),
        3600..86400 => ((s / 3600, 'h'), (s % 3600 / 60, 'm')),
        _ => ((s / 86400, 'd'), (s % 86400 / 3600, 'h')),
    };
    match minor {
        0 => format!("{major}{big}"),
        _ => format!("{major}{big} {minor}{small}"),
    }
}

/// How a note in the preview is coloured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// That it is starting: dim.
    Quiet,
    /// It waits for a person: amber.
    Waiting,
    /// An error or an exit: red.
    Problem,
}

/// What the row says under the name, in one line (up to six when open).
#[derive(Clone, Debug, PartialEq)]
pub enum Preview {
    /// Working or stalled: the tool, in the status's colour, then what its terminal title says it
    /// is doing.
    Busy {
        tool: Option<String>,
        title: Option<String>,
    },
    /// Starting, waiting, an error or an exit, in words.
    Note(String, Tone),
    /// Idle: the start of its last reply.
    Reply(String),
}

/// How a piece of the place line is coloured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    /// The directory.
    Dim,
    /// The `⎇` before the branch, and the untracked count.
    Dimmer,
    Branch,
    /// Lines added: green.
    Added,
    /// Lines deleted: red.
    Deleted,
    /// Commits ahead of the base: amber.
    Ahead,
}

/// `⎇ branch  +added -deleted ?untracked ↑ahead`, each count only when there is something to
/// count; the directory in the branch's place without one (P5-227).
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    /// The directory, with home written `~`.
    pub dir: String,
    /// `None` while Git is unread or unavailable.
    pub branch: Option<String>,
    /// Lines added and deleted, when the worktree has changes.
    pub changes: Option<(u64, u64)>,
    pub untracked: u64,
    pub ahead: u64,
}

impl Place {
    fn new(dir: String, git: Option<&Option<Summary>>) -> Self {
        let summary = git.and_then(Option::as_ref);
        Self {
            dir,
            branch: branch(git),
            changes: summary
                .and_then(|s| s.changes.as_ref())
                .filter(|c| c.added + c.deleted > 0)
                .map(|c| (c.added, c.deleted)),
            untracked: summary.and_then(|s| s.untracked).unwrap_or(0),
            ahead: summary.and_then(|s| s.ahead.as_ref()).map_or(0, |a| a.0),
        }
    }

    /// The line in pieces, each with its colour.
    pub fn spans(&self) -> Vec<(String, Ink)> {
        let mut spans = match &self.branch {
            Some(branch) => vec![("⎇ ".into(), Ink::Dimmer), (branch.clone(), Ink::Branch)],
            None => vec![(self.dir.clone(), Ink::Dim)],
        };
        let mut marks = Vec::new();
        if let Some((added, deleted)) = self.changes {
            marks.push((format!("+{added}"), Ink::Added));
            marks.push((format!("-{deleted}"), Ink::Deleted));
        }
        if self.untracked > 0 {
            marks.push((format!("?{}", self.untracked), Ink::Dimmer));
        }
        if self.ahead > 0 {
            marks.push((format!("↑{}", self.ahead), Ink::Ahead));
        }
        for (index, mark) in marks.into_iter().enumerate() {
            spans.push((if index == 0 { "  " } else { " " }.into(), Ink::Dimmer));
            spans.push(mark);
        }
        spans
    }

    pub fn text(&self) -> String {
        self.spans().into_iter().map(|(text, _)| text).collect()
    }

    /// The line as it fits: the branch is cut at its end, and its counts always stay. The
    /// directory gives way from its middle, but keeps its last level (`~/…/paddock`, then
    /// `…/paddock`), and only then that from its end.
    pub fn fit(&self, fits: &dyn Fn(&str) -> bool) -> Place {
        let with = |cut: &str| match &self.branch {
            Some(_) => Place {
                branch: Some(cut.to_owned()),
                ..self.clone()
            },
            None => Place {
                dir: cut.to_owned(),
                ..self.clone()
            },
        };
        let within = |cut: &str| fits(&with(cut).text());
        with(&match &self.branch {
            Some(branch) => elide(branch, &within),
            None => {
                let short = shorten(&self.dir, &within);
                let (lead, last) = match self.dir.rsplit_once('/') {
                    Some((above, last)) if above.contains('/') => ("…/", last),
                    _ => ("", self.dir.as_str()),
                };
                if short == self.dir || short.contains("/…/") {
                    short
                } else {
                    format!(
                        "{lead}{}",
                        elide(last, &|cut| within(&format!("{lead}{cut}")))
                    )
                }
            }
        })
    }
}

/// Working or stalled, the tool and the title; starting, waiting, errors and exits say so in words;
/// idle, the start of the last reply. `None` when there is nothing to say.
fn preview(
    a: &Agent,
    status: Status,
    title: Option<String>,
    reply: Option<&str>,
) -> Option<Preview> {
    let (text, tone) = match status {
        Status::Working | Status::Stalled => {
            let tool = a.last_tool.clone();
            return (tool.is_some() || title.is_some()).then_some(Preview::Busy { tool, title });
        }
        Status::Idle => {
            return reply
                .map(opening)
                .filter(|text| !text.is_empty())
                .map(Preview::Reply);
        }
        Status::Starting => ("Starting…".to_owned(), Tone::Quiet),
        Status::Paused => ("Paused".to_owned(), Tone::Quiet),
        Status::Waiting => match title {
            Some(title) => (format!("Waiting for you: {title}"), Tone::Waiting),
            None => ("Waiting for you".to_owned(), Tone::Waiting),
        },
        Status::Failed => (a.failure_reason().into(), Tone::Problem),
        Status::Error => {
            let text = match (&a.error, a.incompatible) {
                (Some(error), _) => format!("Error: {error}"),
                (None, true) => format!("Incompatible protocol ({})", a.proto.unwrap_or(0)),
                (None, false) => "Error".to_owned(),
            };
            (text, Tone::Problem)
        }
        Status::Exited => ("Exited".to_owned(), Tone::Problem),
        Status::Unknown => return None,
    };
    Some(Preview::Note(text, tone))
}

/// The terminal title without the spinner or mark a program puts before it; `None` when nothing is
/// left, or when it only names the group.
fn title(a: &Agent, prefix: &str) -> Option<String> {
    let title = a
        .title
        .as_deref()?
        .trim_start_matches(|c: char| c.is_whitespace() || spinner(c))
        .trim_end();
    (!title.is_empty() && title != prefix.trim_end_matches('/')).then(|| title.to_owned())
}

/// Spinner frames and marks before a title: Braille dots, geometric shapes, dingbats such as `✳`.
fn spinner(c: char) -> bool {
    matches!(c, '\u{2800}'..='\u{28ff}' | '\u{25a0}'..='\u{25ff}' | '\u{2700}'..='\u{27bf}' | '·' | '•' | '*')
}

/// The most of a reply a preview keeps; far more than six lines show.
const OPENING: usize = 800;

/// The start of a reply as one run of text: its words read as Markdown, without the marks (bold,
/// code, headings, list and quote markers, links by their words), its lines and spaces each one
/// space.
fn opening(text: &str) -> String {
    let words = |spans: &[Span]| spans.iter().map(|span| span.text.as_str()).collect();
    let pieces: Vec<String> = markdown::blocks(text)
        .into_iter()
        .flat_map(|block| match block {
            Block::Heading(_, spans) | Block::Paragraph(spans) | Block::Item { spans, .. } => {
                vec![words(&spans)]
            }
            Block::Code(code) => vec![code],
            Block::Table { head, rows } => head
                .iter()
                .chain(rows.iter().flatten())
                .map(|cell| words(cell))
                .collect(),
        })
        .collect();
    let words = pieces
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    match words.char_indices().nth(OPENING) {
        Some((at, _)) => words[..at].to_owned(),
        None => words,
    }
}

/// `path` with the home directory written `~`.
pub fn tilde(path: &str, home: Option<&str>) -> String {
    let Some(home) = home
        .map(|h| h.trim_end_matches('/'))
        .filter(|h| !h.is_empty())
    else {
        return path.to_owned();
    };
    match path.strip_prefix(home) {
        Some("") => "~".to_owned(),
        Some(rest) if rest.starts_with('/') => format!("~{rest}"),
        _ => path.to_owned(),
    }
}

/// A directory as it fits, shortened in the middle: first whole levels go, down to its start and
/// last level (`~/…/paddock`); then characters, keeping more of the end (`~/D…dock`), down to `…`.
pub fn shorten(path: &str, fits: &dyn Fn(&str) -> bool) -> String {
    if fits(path) {
        return path.to_owned();
    }
    let (head, rest) = match path.strip_prefix('/') {
        Some(rest) => ("", rest),
        None => path.split_once('/').unwrap_or((path, "")),
    };
    let levels: Vec<&str> = rest.split('/').filter(|l| !l.is_empty()).collect();
    let chars: Vec<char> = path.chars().collect();
    let mut keep = chars.len();
    for start in 1..levels.len() {
        let candidate = format!("{head}/…/{}", levels[start..].join("/"));
        if fits(&candidate) {
            return candidate;
        }
        keep = keep.min(candidate.chars().count());
    }
    while keep > 0 {
        keep -= 1;
        let front = keep / 3;
        let candidate: String = chars[..front]
            .iter()
            .chain(['…'].iter())
            .chain(chars[chars.len() - (keep - front)..].iter())
            .collect();
        if fits(&candidate) {
            return candidate;
        }
    }
    "…".to_owned()
}

/// `text` as it fits: whole, or cut at the end with `…`, down to the `…` alone.
pub fn elide(text: &str, fits: &dyn Fn(&str) -> bool) -> String {
    if fits(text) {
        return text.to_owned();
    }
    let mut kept: Vec<char> = text.chars().collect();
    while kept.pop().is_some() {
        let cut = format!("{}…", kept.iter().collect::<String>());
        if fits(&cut) {
            return cut;
        }
    }
    "…".to_owned()
}

/// The branch as the place line names it; `None` while Git is unread or unavailable.
fn branch(git: Option<&Option<Summary>>) -> Option<String> {
    match &git?.as_ref()?.head {
        Head::Branch(branch) => Some(branch.clone()),
        Head::Detached => Some("detached HEAD".into()),
        Head::Unknown => None,
    }
}

/// A chip of the open card, in coloured pieces.
pub type Chip = Vec<(String, Ink)>;

/// The branch and its changes as chips: the branch; lines added and deleted, with binary files;
/// untracked files; commits to push; or that the worktree is clean.
fn git_chips(s: &Summary) -> Vec<Chip> {
    let mut chips = Vec::new();
    let branch = match &s.head {
        Head::Branch(branch) => Some(branch.clone()),
        Head::Detached => Some("detached HEAD".into()),
        Head::Unknown => None,
    };
    if let Some(branch) = branch {
        chips.push(vec![("⎇ ".into(), Ink::Dimmer), (branch, Ink::Branch)]);
    }
    let mut clean = true;
    if let Some(c) = &s.changes
        && c.added + c.deleted + c.binary > 0
    {
        clean = false;
        let mut chip = vec![
            (format!("+{}", c.added), Ink::Added),
            (" ".into(), Ink::Dimmer),
            (format!("-{}", c.deleted), Ink::Deleted),
        ];
        if c.binary > 0 {
            chip.push((format!(", {} binary", c.binary), Ink::Dimmer));
        }
        chips.push(chip);
    }
    if let Some(untracked) = s.untracked
        && untracked > 0
    {
        clean = false;
        chips.push(vec![(format!("{untracked} untracked"), Ink::Dimmer)]);
    }
    if let Some((ahead, _)) = &s.ahead
        && *ahead > 0
    {
        chips.push(vec![(format!("↑{ahead} to push"), Ink::Ahead)]);
    }
    if clean && s.changes.is_some() && s.untracked.is_some() {
        chips.push(vec![("clean".into(), Ink::Dimmer)]);
    }
    chips
}

/// One of the open card's cells: a small label over its value.
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub label: &'static str,
    pub value: String,
}

/// What the open card adds.
#[derive(Clone, Debug, PartialEq)]
pub struct Details {
    /// Empty while Git is unread or unavailable.
    pub chips: Vec<Chip>,
    /// Two to a row.
    pub cells: Vec<Cell>,
    /// The directory in full, with home written `~`.
    pub path: Option<String>,
    /// The instance id as shown; the card keeps it whole.
    pub instance: Option<String>,
}

/// `origin` is when what the card's age counts began; `preview_names_tool` whether the preview line
/// already names `a.last_tool`.
#[allow(clippy::too_many_arguments)]
fn details(
    a: &Agent,
    status: Status,
    origin: Option<f64>,
    preview_names_tool: bool,
    git: Option<&Option<Summary>>,
    here: bool,
    home: Option<&str>,
    now: f64,
) -> Details {
    let cell = |label, value: String| Cell { label, value };
    let mut cells = Vec::new();
    let word = look(status).label;
    let mut state = match (status, &a.last_tool) {
        (Status::Working | Status::Stalled, Some(tool)) if !preview_names_tool => {
            format!("{word} · {tool}")
        }
        _ => word.to_owned(),
    };
    if let Some(origin) = origin {
        state = format!("{state} · {}", how_long(now - origin));
    }
    cells.push(cell("Status", state));
    let label = |key: &str| {
        a.labels
            .get(key)
            .and_then(|v| v.as_str())
            .filter(|v| !v.is_empty())
    };
    let model: Vec<&str> = [label("model"), label("effort")]
        .into_iter()
        .flatten()
        .collect();
    cells.push(cell(
        "Model",
        if model.is_empty() {
            "—".into()
        } else {
            model.join(" · ")
        },
    ));
    if let Some(started) = a.started {
        cells.push(cell("Up", how_long(now - started)));
    }
    if a.attached > 0 {
        let windows = a.attached.to_string();
        cells.push(cell(
            "Windows",
            if here {
                format!("{windows} · open here")
            } else {
                windows
            },
        ));
    }
    if let Some(source) = &a.last_input_source {
        let who = match source.as_str() {
            "human" => "You",
            "send" => "corral send",
            "agent" => "agent",
            other => other,
        };
        cells.push(cell(
            "Last input",
            match a.last_input_at {
                Some(at) => format!("{who} · {} ago", short_time(Some(now - at))),
                None => who.to_owned(),
            },
        ));
    }
    Details {
        chips: match git {
            Some(Some(summary)) => git_chips(summary),
            _ => Vec::new(),
        },
        cells,
        path: a.cwd.as_deref().map(|cwd| tilde(cwd, home)),
        instance: a.instance.clone(),
    }
}

/// A sandboxed agent's lock (DESIGN §13 P5-120): its profile and how much fence's wall stopped.
#[derive(Clone, Debug, PartialEq)]
pub struct Sandboxed {
    pub profile: String,
    /// The network and file-write blocks, and whether more may lie past what fence was asked
    /// for; none before fence has a record of the run.
    pub blocked: Option<(usize, bool)>,
    /// Why fence could not say what was stopped.
    pub problem: Option<String>,
}

impl Sandboxed {
    /// The yellow number beside the lock: none while nothing was stopped; `0+` when a full read
    /// had none of them, as older records were not read.
    pub fn count(&self) -> Option<String> {
        match self.blocked? {
            (0, false) => None,
            (n, true) => Some(format!("{n}+")),
            (n, false) => Some(n.to_string()),
        }
    }

    /// The lock's hover text: `Sandbox: dev`, with `· 3 blocked` once something was, and what a
    /// `+` means when only the latest records were read.
    pub fn tip(&self) -> String {
        match self.blocked {
            Some((n, true)) => format!(
                "Sandbox: {} · {n} blocked in its latest records",
                self.profile
            ),
            Some((n, false)) if n > 0 => format!("Sandbox: {} · {n} blocked", self.profile),
            _ => format!("Sandbox: {}", self.profile),
        }
    }

    /// The open card's Sandbox cell after the profile: `3 blocked ›`, `nothing blocked`, or that
    /// it can't be read.
    pub fn told(&self) -> String {
        match (self.count(), &self.problem) {
            (Some(count), _) => format!("{count} blocked ›"),
            (None, Some(_)) => "can't read what was blocked".into(),
            (None, None) => "nothing blocked".into(),
        }
    }
}

/// `a`'s lock, when it runs in a sandbox and fence is there: from what fence last said of the
/// run.
fn sandboxed(panel: &Panel, a: &Agent) -> Option<Sandboxed> {
    let sandbox = a.sandbox.as_ref().filter(|_| panel.fence.found.is_some())?;
    let read = a
        .instance
        .as_deref()
        .and_then(|instance| panel.fence.of(&a.name, instance));
    Some(Sandboxed {
        profile: sandbox.profile.clone(),
        blocked: crate::fence::count(read),
        problem: match read {
            Some(Err(refusal)) => Some(refusal.to_string()),
            _ => None,
        },
    })
}

/// Everything the panel shows for one agent.
#[derive(Clone, Debug)]
pub struct Card {
    pub name: String,
    /// Repository group name, falling back to the agent name's prefix.
    pub group: String,
    /// The name without its prefix, unless another card in its group has the same short name.
    pub short: String,
    /// What the row is headed: the repository's name on the row that stands for it, else the
    /// agent's short name (P5-227).
    pub title: String,
    /// Faint after the title: the effort, after the agent's short name on a repository's row
    /// (`main · high`).
    pub who: Option<String>,
    /// The row stands for its group, which has no heading: what the heading would say of the
    /// agents under it, and its fold and button (P5-227).
    pub lead: Option<Box<Heading>>,
    /// It lies under its group's controller, set in by a line (P5-227).
    pub under: bool,
    pub status: Status,
    /// Labelled `role=controller` (P5-182): a crown after the name, and the first place in its
    /// group.
    pub controller: bool,
    pub look: Look,
    /// Shown in the active pane: highlighted, and a click opens its details instead.
    pub selected: bool,
    /// The details show below the place line.
    pub expanded: bool,
    /// How bright its words and its kind's mark are.
    pub shade: Shade,
    /// Open in one of this window's panes: an accent ring after the name.
    pub here: bool,
    /// Finished a turn this window hasn't shown yet: an accent dot after the name.
    pub unread: bool,
    /// The kind, for the mark.
    pub brand: Option<Brand>,
    /// The `effort` label.
    pub effort: Option<String>,
    pub time: String,
    /// The age's colour: the status's, drawn lighter, while it works, waits or fails; `None` for
    /// the dim default.
    pub time_color: Option<Pick>,
    /// Under the name; `None` when there is nothing to say.
    pub preview: Option<Preview>,
    /// Where the agent works, under the name when there is no preview.
    pub place: Place,
    /// The directory in full, with home written `~`, and the branch under it: the row's hover
    /// note.
    pub tip: Option<String>,
    pub details: Details,
    pub instance: Option<String>,
    pub cwd: Option<String>,
    /// Paused by corral, whatever the status shows: its button resumes it.
    pub paused: bool,
    /// In a turn, as corral says: pausing it from the card asks first.
    pub working: bool,
    /// Its kind can't be paused and it isn't paused: the Pause button is off, and this says why
    /// on hover.
    pub pause_off: Option<String>,
    /// The workspace it is in (P5-89), for the details.
    pub workspace: Option<String>,
    /// The main worktree of the repository it works in, once Git has told: what its details'
    /// `Workspace` cell moves, all of it (P5-105). None for one that goes by its name's prefix,
    /// whose cell only says where it is.
    pub repo: Option<PathBuf>,
    /// Runs in a sandbox (P5-120): a lock after the effort, and a Sandbox cell when open.
    pub sandbox: Option<Sandboxed>,
    /// A controller's Delegates setting (P5-141): a mark after the effort while collapsed and
    /// set, and a Delegates cell when open.
    pub delegates: Option<crate::delegates::Delegates>,
}

/// Cuts the first line's words to `room`: first what is faint after the title, `gap` from it, down
/// to nothing, then the title itself. `title` and `who` measure them.
pub fn fit_title(
    card: &mut Card,
    room: f32,
    gap: f32,
    title: &dyn Fn(&str) -> f32,
    who: &dyn Fn(&str) -> f32,
) {
    let left = room - title(&card.title) - gap;
    card.who = (card.who.take())
        .map(|text| elide(&text, &|cut| who(cut) <= left))
        .filter(|text| text != "…");
    let taken = card.who.as_deref().map_or(0.0, |text| gap + who(text));
    card.title = elide(&card.title, &|cut| title(cut) <= room - taken);
}

/// What a click on a card does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    /// Show the agent.
    Open,
    /// Expand or collapse its details: it is already the one shown.
    Details,
}

pub fn click(card: &Card) -> Click {
    if card.selected {
        Click::Details
    } else {
        Click::Open
    }
}

/// A group's heading: its name, how many agents it has, and their statuses for its bar: those
/// waiting, working, stalled, the rest, then the idle. On a row that stands for its group
/// ([`Card::lead`]), of the agents under it alone.
#[derive(Clone, Debug, PartialEq)]
pub struct Heading {
    /// The group, as [`Panel::group`] names it: empty for the agents without one.
    pub group: String,
    /// The name shown and a `/`.
    pub title: String,
    pub count: usize,
    pub bar: Vec<Status>,
    /// Folded to this line: its cards are left out (P5-89).
    pub folded: bool,
    /// The active pane's agent is one of its own.
    pub showing: bool,
    /// The agents whose cards its folded heading stacks, by name, the front one first (P5-128),
    /// as a workspace's title does (P5-91): the active pane's when it is one of them, then the
    /// others as they are listed, [`MOST`] in all.
    pub stack: Vec<String>,
    /// The workspace it is in: a group of the same name may be in another, or in none, when two
    /// repositories have that name.
    pub workspace: Option<String>,
    /// What its button moves (P5-89). In a workspace, the whole repositories of its name there;
    /// in none, the repositories its agents work in, to add whole. None for a group that goes by
    /// its agents' prefix alone.
    pub repos: Vec<PathBuf>,
    /// It is all there is of its workspace, which has its name and writes no title of its own
    /// ([`Tray::one`]): whether that is starred.
    pub stands: Option<bool>,
}

/// A workspace's title (P5-89): its name, how many agents it has, and their statuses for the bar
/// it shows while folded.
#[derive(Clone, Debug, PartialEq)]
pub struct Tray {
    pub name: String,
    pub count: usize,
    pub bar: Vec<Status>,
    /// Folded to this line: its groups and cards are left out.
    pub folded: bool,
    /// The active pane's agent is one of its own.
    pub showing: bool,
    /// The agents whose cards its folded title stacks, by name, the front one first (P5-91): the
    /// active pane's when it is one of them, then the others as they are listed, [`MOST`] in all.
    pub stack: Vec<String>,
    /// Up and open with no agent, as it was opened from the list's foot or just made: a click on
    /// its title sends it back there rather than folding it (P5-134).
    pub opened: bool,
    /// Starred: a small star after its name (P5-201).
    pub starred: bool,
    /// Open, and all it holds is one repository of its own name, with agents (P5-243): its title
    /// is not written, and the repository's line stands for it ([`Heading::stands`]).
    pub one: bool,
}

/// A workspace with no agent on the Idle shelf (P5-134, P5-164, P5-201): its name, the names of
/// the repositories it holds, by name, whether it is starred, and when it was last in use, Unix
/// seconds.
#[derive(Clone, Debug, PartialEq)]
pub struct Idler {
    pub name: String,
    pub repos: Vec<String>,
    pub starred: bool,
    pub used: Option<u64>,
}

/// The workspaces with no agent but those opened (P5-134), as the Idle shelf lists them
/// (P5-201): the starred first, by name; then the rest, the one in use last first, and those
/// never in use last of all, by name.
pub fn idle(panel: &Panel) -> Vec<Idler> {
    let mut idle: Vec<Idler> = (panel.workspaces.list().iter())
        .filter(|workspace| {
            let name = workspace.name.as_str();
            !panel.opened(name)
                && !panel
                    .agents
                    .iter()
                    .any(|a| panel.workspace(a) == Some(name))
        })
        .map(|workspace| {
            let mut repos: Vec<String> = (workspace.repos.iter())
                .map(|repo| kanban_repos::name(repo))
                .collect();
            repos.sort();
            repos.dedup();
            Idler {
                name: workspace.name.clone(),
                repos,
                starred: workspace.starred,
                used: workspace.used,
            }
        })
        .collect();
    let by_name = |a: &Idler, b: &Idler| a.name.to_lowercase().cmp(&b.name.to_lowercase());
    idle.sort_by(|a, b| {
        use std::cmp::Ordering::{Greater, Less};
        match (a.starred, b.starred, a.used, b.used) {
            (true, false, ..) => Less,
            (false, true, ..) => Greater,
            (false, false, Some(_), None) => Less,
            (false, false, None, Some(_)) => Greater,
            (false, false, Some(at), Some(bt)) => bt.cmp(&at).then_with(|| by_name(a, b)),
            _ => by_name(a, b),
        }
    });
    idle
}

/// A workspace's repositories as its line on the Idle shelf says them (P5-201): ` · ` between
/// them, as many as `fits` takes, then ` · +N` for the rest; `Empty` for none. When not even
/// the first and the rest fit, that, for the drawing to cut.
pub fn holds(repos: &[String], fits: &dyn Fn(&str) -> bool) -> String {
    let Some(first) = repos.first() else {
        return "Empty".to_owned();
    };
    let all = repos.join(" · ");
    if fits(&all) {
        return all;
    }
    (1..repos.len())
        .rev()
        .map(|shown| {
            let rest = repos.len() - shown;
            format!("{} · +{rest}", repos[..shown].join(" · "))
        })
        .find(|line| fits(line))
        .unwrap_or_else(|| match repos.len() {
            1 => first.clone(),
            count => format!("{first} · +{}", count - 1),
        })
}

/// The most cards a folded workspace's title or a folded group's heading stacks, as a split tab's
/// mark.
pub const MOST: usize = 3;

/// The agents whose cards a folded title or heading of `agents` stacks: see [`Tray::stack`] and
/// [`Heading::stack`].
fn stacked(agents: &[&Agent], selected: Option<&str>) -> Vec<String> {
    let names = agents.iter().map(|a| a.name.as_str());
    let front = selected.filter(|selected| names.clone().any(|name| name == *selected));
    let behind = names.filter(|name| Some(*name) != front);
    front
        .into_iter()
        .chain(behind)
        .take(MOST)
        .map(str::to_owned)
        .collect()
}

/// A line of the panel.
#[derive(Clone, Debug)]
pub enum Line {
    /// Why the list could not be read.
    Error(String),
    /// A workspace's title; its lines follow, each saying it is in it.
    Workspace(Tray),
    Group(Heading),
    /// A whole repository of a workspace with no agent now, by its name.
    Vacant {
        workspace: String,
        repo: String,
    },
    /// Two or more of them in a workspace with agents, in one line after its groups, their names
    /// in order (P5-134); `open`, their own lines follow.
    Vacancies {
        workspace: String,
        repos: Vec<String>,
        open: bool,
    },
    /// A workspace with nothing to list, by its name.
    Empty(String),
    Agent(Box<Card>),
    /// The heading of the group at the list's foot of the workspaces with no agent (P5-134), how
    /// many; their lines follow, in [`idle`]'s order, or, folded, the starred ones alone, to be
    /// drawn as capsules (P5-201).
    Idle {
        count: usize,
        folded: bool,
    },
    /// A workspace with no agent in that group.
    IdleWorkspace(Idler),
}

/// Where a status goes in a group's bar.
fn bar_rank(status: Status) -> u8 {
    match status {
        Status::Waiting => 0,
        Status::Working => 1,
        Status::Stalled => 2,
        Status::Idle => 4,
        Status::Paused => 5,
        _ => 3,
    }
}

/// The panel's lines. `selected` is the active pane's agent and `here` every agent open in this
/// window; `home` the home directory, written `~`. Text is whole: the drawing fits it to the card.
/// The workspaces come first, by name, each with its groups; then the groups in none; then, under
/// the `Idle` shelf at the foot, the workspaces with no agent but those opened (P5-134, P5-164). A
/// group is listed as [`rows`] says: folded, it is its heading alone, or its controller's row
/// (P5-227); a folded workspace is its title.
pub fn lines(
    panel: &Panel,
    error: Option<&str>,
    selected: Option<&str>,
    here: &[String],
    home: Option<&str>,
    now: f64,
) -> Vec<Line> {
    listed(panel, error, selected, here, home, now, true)
}

/// [`lines`] with every card, whatever is folded, each group after its heading: the collapsed
/// strip's.
pub fn unfolded(
    panel: &Panel,
    error: Option<&str>,
    selected: Option<&str>,
    here: &[String],
    home: Option<&str>,
    now: f64,
) -> Vec<Line> {
    listed(panel, error, selected, here, home, now, false)
}

/// The lines; with `folds`, without what is folded away.
fn listed(
    panel: &Panel,
    error: Option<&str>,
    selected: Option<&str>,
    here: &[String],
    home: Option<&str>,
    now: f64,
    folds: bool,
) -> Vec<Line> {
    let mut lines: Vec<Line> = error
        .map(|e| Line::Error(e.to_owned()))
        .into_iter()
        .collect();
    // A tucked voice hub has no card and no group (P5-209), nor have a swarm's agents while a row
    // stands for them (P5-265).
    let ordered: Vec<&Agent> = (panel.ordered(now).into_iter())
        .filter(|a| panel.listed(a) && !panel.gathered.contains(&a.name))
        .collect();
    let mut short_counts = std::collections::HashMap::new();
    for agent in &ordered {
        let short = &agent.name[group(&agent.name).len()..];
        *short_counts.entry((panel.group(agent), short)).or_insert(0) += 1;
    }
    let bar = |agents: &[&Agent]| {
        let mut bar: Vec<Status> = agents.iter().map(|a| panel.shown(a, now)).collect();
        bar.sort_by_key(|status| bar_rank(*status));
        bar
    };
    let showing = |agents: &[&Agent]| agents.iter().any(|a| selected == Some(a.name.as_str()));
    // A group of `workspace`, or of none: its heading, unless its first agent's row stands for
    // it, and its cards but those folded away. `stands`: see [`Heading::stands`].
    let section = |lines: &mut Vec<Line>,
                   agents: &[&Agent],
                   workspace: Option<&Workspace>,
                   stands: Option<bool>| {
        let project = panel.group(agents[0]);
        let place = workspace.map(|workspace| workspace.name.as_str());
        let title = if project.is_empty() {
            "agents"
        } else {
            project
        };
        let repos = match workspace {
            Some(workspace) => workspace
                .repos
                .iter()
                .filter(|repo| kanban_repos::name(repo) == project)
                .cloned()
                .collect(),
            None => {
                let mut repos: Vec<PathBuf> = agents
                    .iter()
                    .filter_map(|a| panel.repository(a))
                    .map(Path::to_path_buf)
                    .collect();
                repos.sort();
                repos.dedup();
                repos
            }
        };
        let shape = if folds {
            rows(project, agents)
        } else {
            Rows::Headed
        };
        // Those the heading speaks of: all of them, or those under the row that stands for it.
        let headed = match shape {
            Rows::Headed => agents,
            Rows::Alone | Rows::Led => &agents[1..],
        };
        let folded = shape != Rows::Alone && panel.folded.group(place, project);
        let heading = Heading {
            group: project.to_owned(),
            title: format!("{title}/"),
            count: headed.len(),
            bar: bar(headed),
            folded,
            showing: showing(headed),
            stack: stacked(headed, selected),
            workspace: place.map(str::to_owned),
            repos,
            stands,
        };
        let drawn = |a: &Agent| {
            let mut card = card(panel, a, group(&a.name), selected, here, home, now);
            if short_counts[&(project, card.short.as_str())] > 1 {
                card.short.clone_from(&a.name);
                card.title.clone_from(&a.name);
            }
            card
        };
        if shape == Rows::Headed {
            lines.push(Line::Group(heading));
        } else {
            // A group's controllers are listed first.
            let mut card = drawn(agents[0]);
            project.clone_into(&mut card.title);
            card.who = Some(match &card.effort {
                Some(effort) => format!("{} · {effort}", card.short),
                None => card.short.clone(),
            });
            card.lead = Some(Box::new(heading));
            lines.push(Line::Agent(Box::new(card)));
        }
        if folded && folds {
            return;
        }
        for a in headed {
            let mut card = drawn(a);
            card.under = shape == Rows::Led;
            lines.push(Line::Agent(Box::new(card)));
        }
    };
    let same_group = |a: &&Agent, b: &&Agent| panel.group(a) == panel.group(b);
    // `ordered` has the workspaces' agents first, a workspace after another.
    let mut rest = &ordered[..];
    // The workspaces with no agent, but those opened, lie at the list's foot (P5-134).
    for workspace in panel.workspaces.list() {
        let name = workspace.name.as_str();
        let count = rest
            .iter()
            .take_while(|a| panel.workspace(a) == Some(name))
            .count();
        let (agents, after) = rest.split_at(count);
        rest = after;
        let opened = agents.is_empty() && panel.opened(name);
        if agents.is_empty() && !opened {
            continue;
        }
        // Opened, it is open whatever is kept of it.
        let folded = !opened && panel.folded.workspace(name);
        // One repository, its name, with agents: that is all of it, and says the name (P5-243).
        let one = match &workspace.repos[..] {
            [repo] if !folded && !opened => {
                let repo = kanban_repos::name(repo);
                repo.to_lowercase() == name.to_lowercase()
                    && agents.iter().all(|a| panel.group(a) == repo)
            }
            _ => false,
        };
        lines.push(Line::Workspace(Tray {
            name: name.to_owned(),
            count,
            bar: bar(agents),
            folded,
            showing: showing(agents),
            stack: stacked(agents, selected),
            opened,
            starred: workspace.starred,
            one,
        }));
        if folded && folds {
            continue;
        }
        // Its whole repositories with no agent now keep a line, after its groups (P5-227).
        let mut vacant: Vec<String> = workspace
            .repos
            .iter()
            .map(|repo| kanban_repos::name(repo))
            .filter(|repo| !agents.iter().any(|a| panel.group(a) == repo))
            .collect();
        vacant.sort();
        vacant.dedup();
        if agents.is_empty() && vacant.is_empty() {
            lines.push(Line::Empty(name.to_owned()));
            continue;
        }
        let empty = |repo: String| Line::Vacant {
            workspace: name.to_owned(),
            repo,
        };
        for agents in agents.chunk_by(same_group) {
            let stands = one.then_some(workspace.starred);
            section(&mut lines, agents, Some(workspace), stands);
        }
        // Two or more beside agents: in one line, opened out on a click (P5-134).
        if !agents.is_empty() && vacant.len() > 1 {
            let open = panel.folded.vacant_open(name);
            lines.push(Line::Vacancies {
                workspace: name.to_owned(),
                repos: vacant.clone(),
                open,
            });
            if open || !folds {
                lines.extend(vacant.into_iter().map(empty));
            }
            continue;
        }
        lines.extend(vacant.into_iter().map(empty));
    }
    for agents in rest.chunk_by(same_group) {
        section(&mut lines, agents, None, None);
    }
    let idle = idle(panel);
    if !idle.is_empty() {
        // Filtered, it is open whatever is kept of it (P5-201).
        let folded = panel.folded.idle && !panel.filtering;
        lines.push(Line::Idle {
            count: idle.len(),
            folded,
        });
        // Folded, the starred are still there, as capsules (P5-201).
        let shown = idle
            .into_iter()
            .filter(|idler| !folded || !folds || idler.starred);
        lines.extend(shown.map(Line::IdleWorkspace));
    }
    lines
}

fn card(
    panel: &Panel,
    a: &Agent,
    prefix: &str,
    selected: Option<&str>,
    here: &[String],
    home: Option<&str>,
    now: f64,
) -> Card {
    let status = panel.shown(a, now);
    let look = look(status);
    let short = a.name.strip_prefix(prefix).unwrap_or(&a.name).to_owned();
    let origin = origin(a, status);
    let git = a.cwd.as_ref().and_then(|cwd| panel.git.get(cwd));
    let place = match &a.cwd {
        Some(cwd) => Place::new(tilde(cwd, home), git),
        None => Place::new("—".into(), None),
    };
    let is_here = here.contains(&a.name);
    let is_selected = selected == Some(a.name.as_str());
    // Open in a pane here, it is in view: not unread.
    let unread = !is_here && panel.unread.contains(&a.name);
    let time_color = lively(status).then_some(look.color);
    let tip = a.cwd.as_deref().map(|cwd| {
        let dir = tilde(cwd, home);
        match branch(git) {
            Some(branch) => format!("{dir}\n⎇ {branch}"),
            None => dir,
        }
    });
    let effort = a
        .labels
        .get("effort")
        .and_then(|v| v.as_str())
        .filter(|v| !v.is_empty())
        .map(str::to_owned);
    let preview = preview(a, status, title(a, prefix), panel.reply(a, now));
    let preview_names_tool = matches!(preview, Some(Preview::Busy { tool: Some(_), .. }));
    let details = details(
        a,
        status,
        origin,
        preview_names_tool,
        git,
        is_here,
        home,
        now,
    );
    Card {
        name: a.name.clone(),
        group: panel.group(a).to_owned(),
        status,
        controller: a.role() == Some(crate::corral::Role::Controller),
        selected: is_selected,
        expanded: panel.expanded.contains(&a.name),
        here: is_here,
        unread,
        shade: shade(status, origin, is_selected, unread, now),
        brand: a.kind.as_deref().map(brand),
        title: short.clone(),
        who: effort.clone(),
        lead: None,
        under: false,
        effort,
        time: short_time(origin.map(|v| now - v)),
        time_color,
        preview,
        place,
        tip,
        details,
        look,
        short,
        instance: a.instance.clone(),
        cwd: a.cwd.clone(),
        paused: a.paused,
        working: a.state.as_deref() == Some("working"),
        pause_off: (!a.paused && !a.can_pause()).then(|| {
            let kind = a.kind.as_deref().unwrap_or("this agent");
            format!("Pausing isn't supported for {kind}")
        }),
        workspace: panel.workspace(a).map(str::to_owned),
        repo: panel.repository(a).map(Path::to_path_buf),
        sandbox: sandboxed(panel, a),
        delegates: crate::delegates::of(a, panel.fence.found.is_some(), &panel.delegates),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Changes;

    #[test]
    fn each_kind_is_in_its_own_colour() {
        let theme = Theme::default();
        let colour = |kind| (brand(kind).color)(&theme);
        assert_eq!(colour("agy"), theme.agy);
        assert_eq!(colour("Kimi"), theme.kimi);
        assert_eq!(colour("canter"), theme.canter);
        assert_eq!(colour("AMP"), theme.amp);
        assert_eq!(colour("other"), theme.agents_dim);
    }

    fn agent(name: &str, state: &str) -> Agent {
        Agent {
            name: name.into(),
            state: Some(state.into()),
            instance: Some("abcdef123".into()),
            cwd: Some(format!("/w/{name}")),
            ..Agent::default()
        }
    }

    fn cards(lines: &[Line]) -> Vec<&Card> {
        lines
            .iter()
            .filter_map(|line| match line {
                Line::Agent(card) => Some(card.as_ref()),
                _ => None,
            })
            .collect()
    }

    fn panel(agents: Vec<Agent>) -> Panel {
        let mut panel = Panel::default();
        panel.absorb(agents, None, 100.0);
        panel
    }

    #[test]
    fn groups_carry_their_counts_and_names_lose_the_prefix() {
        let panel = panel(vec![
            agent("p/a", "idle"),
            agent("p/b", "idle"),
            agent("q/c", "idle"),
            agent("solo", "idle"),
        ]);
        let lines = lines(&panel, None, None, &[], None, 100.0);
        let groups: Vec<_> = lines
            .iter()
            .filter_map(|line| match line {
                Line::Group(heading) => Some((heading.title.as_str(), heading.count)),
                _ => None,
            })
            .collect();
        // One agent alone has no heading: its row is titled with the group's name (P5-227).
        assert_eq!(groups, [("agents/", 1), ("p/", 2)]);
        let shorts: Vec<_> = cards(&lines).iter().map(|c| c.short.as_str()).collect();
        assert_eq!(shorts, ["solo", "a", "b", "c"]);
        let titles: Vec<_> = (cards(&lines).iter())
            .map(|c| (c.title.as_str(), c.who.as_deref(), c.lead.is_some()))
            .collect();
        assert_eq!(
            titles,
            [
                ("solo", None, false),
                ("a", None, false),
                ("b", None, false),
                ("q", Some("c"), true),
            ]
        );
    }

    fn summary(added: u64, deleted: u64) -> Option<Summary> {
        Some(Summary {
            main_repository: None,
            head: Head::Branch("p2d-render".into()),
            ahead: Some((2, "main".into())),
            changes: Some(Changes {
                added,
                deleted,
                binary: 0,
            }),
            untracked: Some(3),
        })
    }

    #[test]
    fn a_folded_groups_heading_stacks_its_agents_cards() {
        let panel = panel(vec![
            agent("p/a", "idle"),
            agent("p/b", "idle"),
            agent("p/c", "idle"),
            agent("p/d", "idle"),
            agent("q/e", "idle"),
            agent("q/f", "idle"),
        ]);
        let stacks = |selected: Option<&str>| -> Vec<(String, Vec<String>)> {
            lines(&panel, None, selected, &[], None, 100.0)
                .into_iter()
                .filter_map(|line| match line {
                    Line::Group(heading) => Some((heading.title, heading.stack)),
                    _ => None,
                })
                .collect()
        };
        let stack = |names: &[&str]| names.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
        // The agent the active pane shows leads; three at most, the rest as listed.
        assert_eq!(
            stacks(Some("p/c")),
            [
                ("p/".to_owned(), stack(&["p/c", "p/a", "p/b"])),
                ("q/".to_owned(), stack(&["q/e", "q/f"])),
            ]
        );
        // Its agent is not one of this group's: the group's first leads.
        assert_eq!(stacks(Some("q/e"))[0].1, stack(&["p/a", "p/b", "p/c"]));
        // Nothing shown: as listed.
        assert_eq!(stacks(None)[0].1, stack(&["p/a", "p/b", "p/c"]));
        assert_eq!(stacks(None)[1].1, stack(&["q/e", "q/f"]));
    }

    #[test]
    fn the_place_line_and_notes_say_where_the_agent_works_and_what_it_needs() {
        let working = Agent {
            cwd: Some("/home/me/code/paddock".into()),
            ..agent("p/work", "working")
        };
        let plain = Agent {
            cwd: Some("/tmp".into()),
            ..agent("p/plain", "idle")
        };
        let waiting = Agent {
            title: Some("Upgrade the dependencies?".into()),
            ..agent("p/ask", "blocked")
        };
        let asking = Agent {
            // A title that only repeats the group says nothing.
            title: Some("p".into()),
            ..agent("p/ask2", "blocked")
        };
        let broken = Agent {
            error: Some("status failed".into()),
            ..agent("p/broken", "idle")
        };
        let starting = Agent {
            starting: true,
            ..agent("p/new", "idle")
        };
        let mut panel = panel(vec![
            working,
            plain,
            waiting,
            asking,
            broken,
            starting,
            agent("p/gone", "exited"),
        ]);
        panel.absorb_git(vec![
            ("/home/me/code/paddock".into(), summary(1, 0)),
            ("/tmp".into(), None),
        ]);
        let lines = lines(&panel, None, None, &[], Some("/home/me"), 100.0);
        let cards = cards(&lines);
        let notes: Vec<(String, Option<Preview>)> = cards
            .iter()
            .map(|c| (c.short.clone(), c.preview.clone()))
            .collect();
        let note = |text: &str, tone| Some(Preview::Note(text.into(), tone));
        assert_eq!(
            notes,
            [
                (
                    "ask".into(),
                    note("Waiting for you: Upgrade the dependencies?", Tone::Waiting)
                ),
                ("ask2".into(), note("Waiting for you", Tone::Waiting)),
                ("broken".into(), note("Error: status failed", Tone::Problem)),
                ("work".into(), None),
                ("new".into(), note("Starting…", Tone::Quiet)),
                ("plain".into(), None),
                ("gone".into(), note("Exited", Tone::Problem)),
            ]
        );
        let place = |short: &str| &cards.iter().find(|c| c.short == short).unwrap().place;
        assert_eq!(
            place("work"),
            &Place {
                dir: "~/code/paddock".into(),
                branch: Some("p2d-render".into()),
                changes: Some((1, 0)),
                untracked: 3,
                ahead: 2,
            }
        );
        // No Git there: only the directory, never "git unavailable".
        assert_eq!(
            place("plain"),
            &Place {
                dir: "/tmp".into(),
                branch: None,
                changes: None,
                untracked: 0,
                ahead: 0,
            }
        );
    }

    #[test]
    fn a_kind_that_cannot_pause_has_its_button_off_and_says_why() {
        let canter = |a: Agent| Agent {
            kind: Some("canter".into()),
            unsupported: vec!["pause".into(), "sandbox".into()],
            ..a
        };
        let mut panel = panel(vec![
            canter(agent("p/c", "working")),
            agent("p/a", "idle"),
            canter(Agent {
                paused: true,
                ..agent("p/old", "idle")
            }),
        ]);
        // fence is there, so a lock would show for an agent in one of its profiles.
        panel.fence.found = Some(crate::fence::Version {
            version: "1".into(),
            contract: "1".into(),
            srt: None,
            node: None,
        });
        let lines = lines(&panel, None, None, &[], None, 100.0);
        let cards = cards(&lines);
        let of = |short: &str| cards.iter().find(|c| c.short == short).unwrap();
        assert_eq!(
            of("c").pause_off.as_deref(),
            Some("Pausing isn't supported for canter")
        );
        // No fence lock: corral says nothing of canter's own sandbox.
        assert!(of("c").sandbox.is_none());
        assert_eq!(of("a").pause_off, None);
        // A paused one still resumes.
        assert_eq!(of("old").pause_off, None);
    }

    #[test]
    fn exiting_and_unknown_are_unknown_not_working() {
        let panel = panel(vec![agent("p/x", "exiting"), agent("p/u", "unknown")]);
        let lines = lines(&panel, None, None, &[], None, 100.0);
        for card in cards(&lines) {
            assert_eq!(card.status, Status::Unknown, "{}", card.name);
            assert_eq!(card.look.label, "Unknown", "{}", card.name);
            assert!(!card.working, "{}", card.name);
            assert!(!card.look.breathing, "{}", card.name);
        }
        for a in &panel.agents {
            assert_eq!(panel.status(a, 100.0), Status::Unknown, "{}", a.name);
        }
    }

    #[test]
    fn paused_cards_say_so_and_sort_after_the_idle() {
        let paused = |a: Agent| Agent {
            paused: true,
            paused_at: Some(55.0),
            ..a
        };
        let panel = panel(vec![
            paused(Agent {
                last_tool: Some("Bash".into()),
                turn_started: Some(10.0),
                ..agent("p/busy", "working")
            }),
            paused(agent("p/asking", "blocked")),
            agent("p/idle", "idle"),
            agent("p/work", "working"),
            paused(agent("p/gone", "exited")),
            paused(Agent {
                error: Some("status failed".into()),
                ..agent("p/broken", "idle")
            }),
        ]);
        let lines = lines(&panel, None, None, &[], None, 100.0);
        let shown: Vec<(&str, &str)> = cards(&lines)
            .iter()
            .map(|c| (c.short.as_str(), c.look.label))
            .collect();
        // In place of what it was doing; an error or an exit still says so.
        assert_eq!(
            shown,
            [
                ("broken", "Error"),
                ("work", "Working"),
                ("idle", "Idle"),
                ("asking", "Paused"),
                ("busy", "Paused"),
                ("gone", "Exited"),
            ]
        );
        let cards = cards(&lines);
        let busy = cards.iter().find(|c| c.short == "busy").unwrap();
        assert_eq!(
            busy.preview,
            Some(Preview::Note("Paused".into(), Tone::Quiet))
        );
        assert!(!busy.look.breathing);
        // How long it has been paused, in the dim default.
        assert_eq!(busy.time, "45s");
        assert!(busy.time_color.is_none());
        assert_eq!(busy.details.cells[0].value, "Paused · 45s");
        // The group's bar puts them after the idle.
        let Line::Group(heading) = &lines[0] else {
            panic!()
        };
        assert_eq!(
            heading.bar,
            [
                Status::Working,
                Status::Error,
                Status::Exited,
                Status::Idle,
                Status::Paused,
                Status::Paused
            ]
        );
        // Everything else reads the state as corral gives it.
        let busy = panel.agents.iter().find(|a| a.name == "p/busy").unwrap();
        assert_eq!(panel.status(busy, 100.0), Status::Working);
    }

    fn place(dir: &str, branch: Option<&str>) -> Place {
        Place {
            dir: dir.into(),
            branch: branch.map(Into::into),
            changes: None,
            untracked: 0,
            ahead: 0,
        }
    }

    #[test]
    fn the_place_line_counts_only_what_there_is() {
        let full = Place {
            changes: Some((25, 3)),
            untracked: 2,
            ahead: 1,
            ..place("~/code/paddock", Some("main"))
        };
        assert_eq!(full.text(), "⎇ main  +25 -3 ?2 ↑1");
        let inks: Vec<Ink> = full.spans().into_iter().map(|(_, ink)| ink).collect();
        assert_eq!(
            inks,
            [
                Ink::Dimmer,
                Ink::Branch,
                Ink::Dimmer,
                Ink::Added,
                Ink::Dimmer,
                Ink::Deleted,
                Ink::Dimmer,
                Ink::Dimmer,
                Ink::Dimmer,
                Ink::Ahead,
            ]
        );
        // A clean worktree shows no counts; untracked files and commits ahead show alone.
        assert_eq!(place("~/x", Some("main")).text(), "⎇ main");
        let untracked = Place {
            untracked: 4,
            ..place("~/x", Some("main"))
        };
        assert_eq!(untracked.text(), "⎇ main  ?4");
        let ahead = Place {
            ahead: 3,
            ..place("~/x", Some("main"))
        };
        assert_eq!(ahead.text(), "⎇ main  ↑3");
        // Changes from Git: none counted means none shown; binary files stay in the details.
        let git = |added, deleted, binary| {
            Some(Summary {
                main_repository: None,
                head: Head::Branch("main".into()),
                ahead: Some((0, "origin/main".into())),
                changes: Some(Changes {
                    added,
                    deleted,
                    binary,
                }),
                untracked: Some(0),
            })
        };
        assert_eq!(
            Place::new("~/x".into(), Some(&git(0, 0, 2))).text(),
            "⎇ main"
        );
        assert_eq!(
            Place::new("~/x".into(), Some(&git(0, 7, 0))).text(),
            "⎇ main  +0 -7"
        );
        // No branch: the directory.
        assert_eq!(Place::new("~/x".into(), Some(&None)).text(), "~/x");
    }

    #[test]
    fn a_tight_place_line_keeps_the_counts_and_cuts_the_branch() {
        let within = |n: usize| move |text: &str| text.chars().count() <= n;
        let line = Place {
            changes: Some((12, 3)),
            ahead: 1,
            ..place("~/Developer/personal_projs/paddock", Some("p5-8-cards"))
        };
        let fit = |n| line.fit(&within(n)).text();
        assert_eq!(fit(80), "⎇ p5-8-cards  +12 -3 ↑1");
        // The branch from its end; the counts stay.
        assert_eq!(fit(18), "⎇ p5-8…  +12 -3 ↑1");
        assert_eq!(fit(1), "⎇ …  +12 -3 ↑1");
        // Without a branch, only the directory: whole levels go from its middle, and one with a
        // single level is cut from its end.
        assert_eq!(place("/opt/a/b/c", None).fit(&within(6)).text(), "/…/b/c");
        let project = place("~/Developer/paddock", None);
        assert_eq!(project.fit(&within(11)).text(), "~/…/paddock");
        assert_eq!(project.fit(&within(9)).text(), "…/paddock");
        assert_eq!(project.fit(&within(6)).text(), "…/pad…");
        assert_eq!(
            place("/tmp-very-long", None).fit(&within(6)).text(),
            "/tmp-…"
        );
    }

    #[test]
    fn long_directories_lose_their_middle_first() {
        let home = Some("/Users/me");
        let path = tilde("/Users/me/Developer/personal_projs/paddock", home);
        let within = |n: usize| move |text: &str| text.chars().count() <= n;
        assert_eq!(
            shorten(&path, &within(80)),
            "~/Developer/personal_projs/paddock"
        );
        assert_eq!(shorten(&path, &within(27)), "~/…/personal_projs/paddock");
        assert_eq!(shorten(&path, &within(12)), "~/…/paddock");
        assert_eq!(shorten(&path, &within(10)), "~/D…addock");
        assert_eq!(shorten(&path, &within(4)), "~…ck");
        assert_eq!(shorten(&path, &within(0)), "…");
        assert_eq!(shorten("/opt/a/b/c", &within(6)), "/…/b/c");
        assert_eq!(shorten("/opt/a/b/c", &within(5)), "/…/c");
        assert_eq!(shorten("~", &within(1)), "~");
        assert_eq!(tilde("/Users/me", home), "~");
        assert_eq!(tilde("/Users/melody/x", home), "/Users/melody/x");
    }

    #[test]
    fn marks_after_the_name_only_when_there_is_something_to_say() {
        // `b` finished a turn nobody here has seen; `c` did too but is open in a pane here.
        let mut panel = panel(vec![
            agent("p/a", "working"),
            agent("p/b", "working"),
            agent("p/c", "working"),
        ]);
        panel.absorb(
            vec![
                agent("p/a", "working"),
                agent("p/b", "idle"),
                agent("p/c", "idle"),
            ],
            None,
            101.0,
        );
        let here = ["p/c".to_owned()];
        let marks: Vec<(String, bool, bool)> =
            cards(&lines(&panel, None, None, &here, None, 101.0))
                .iter()
                .map(|c| (c.short.clone(), c.unread, c.here))
                .collect();
        assert_eq!(
            marks,
            [
                ("a".into(), false, false),
                ("b".into(), true, false),
                ("c".into(), false, true),
            ]
        );
        // Shown in the active pane, it is read.
        panel.absorb(
            vec![
                agent("p/a", "working"),
                agent("p/b", "idle"),
                agent("p/c", "idle"),
            ],
            Some("p/b"),
            102.0,
        );
        // Once no pane here shows it, an unseen turn shows again.
        let unread: Vec<String> = cards(&lines(&panel, None, None, &[], None, 102.0))
            .iter()
            .filter(|c| c.unread)
            .map(|c| c.short.clone())
            .collect();
        assert_eq!(unread, ["c"]);
    }

    #[test]
    fn the_card_names_the_tool_effort_and_colours_the_age() {
        let mut labels = serde_json::Map::new();
        labels.insert("effort".into(), "high".into());
        let working = Agent {
            last_tool: Some("Bash".into()),
            kind: Some("claude".into()),
            labels,
            ..agent("p/a", "working")
        };
        let idle = Agent {
            // The last tool of a finished turn is not shown.
            last_tool: Some("Edit".into()),
            ..agent("p/b", "idle")
        };
        let mut empty = serde_json::Map::new();
        empty.insert("effort".into(), "".into());
        let waiting = Agent {
            labels: empty,
            ..agent("p/c", "blocked")
        };
        let panel = panel(vec![working, idle, waiting]);
        let dune = crate::preset::Preset::Dune.theme();
        let lines = lines(&panel, None, None, &[], None, 100.0);
        let first: Vec<_> = cards(&lines)
            .iter()
            .map(|c| {
                (
                    c.short.clone(),
                    match &c.preview {
                        Some(Preview::Busy { tool, .. }) => tool.clone(),
                        _ => None,
                    },
                    c.effort.clone(),
                    c.time_color.map(|pick| pick(&dune)),
                )
            })
            .collect();
        assert_eq!(
            first,
            [
                ("c".into(), None, None, Some(dune.agents_yellow)),
                (
                    "a".into(),
                    Some("Bash".into()),
                    Some("high".into()),
                    Some(dune.agents_blue)
                ),
                ("b".into(), None, None, None),
            ]
        );
    }

    #[test]
    fn a_row_fades_in_three_steps_the_longer_it_is_idle_but_what_wants_eyes_stays_bright() {
        let now = 100_000.0;
        let idle = |ago: f64| shade(Status::Idle, Some(now - ago), false, false, now);
        // Under five minutes, under an hour, and from then on.
        assert_eq!(idle(0.0), Shade::Bright);
        assert_eq!(idle(299.0), Shade::Bright);
        assert_eq!(idle(300.0), Shade::Soft);
        assert_eq!(idle(3599.0), Shade::Soft);
        assert_eq!(idle(3600.0), Shade::Faint);
        assert_eq!(idle(90_000.0), Shade::Faint);
        // However long: something going on, unread, or in the active pane.
        let long = Some(now - 90_000.0);
        for status in [
            Status::Working,
            Status::Waiting,
            Status::Error,
            Status::Failed,
            Status::Stalled,
            Status::Starting,
        ] {
            assert_eq!(shade(status, long, false, false, now), Shade::Bright);
            assert!(lively(status), "{status:?}");
        }
        assert_eq!(shade(Status::Idle, long, true, false, now), Shade::Bright);
        assert_eq!(shade(Status::Idle, long, false, true, now), Shade::Bright);
        // Nothing going on takes no colour.
        for status in [Status::Idle, Status::Paused, Status::Unknown] {
            assert!(!lively(status), "{status:?}");
        }
    }

    #[test]
    fn what_is_faint_makes_room_for_the_title() {
        let mut labels = serde_json::Map::new();
        labels.insert("effort".into(), "xhigh".into());
        let a = Agent {
            labels,
            ..agent("p/builder", "working")
        };
        // Beside another, so its own name is its title.
        let panel = panel(vec![a, agent("p/other", "idle")]);
        let lines = lines(&panel, None, None, &[], None, 100.0);
        let card = (cards(&lines).into_iter())
            .find(|card| card.name == "p/builder")
            .unwrap()
            .clone();
        // A letter is 1 wide.
        let wide = |text: &str| text.chars().count() as f32;
        let kept = |room: f32| {
            let mut card = card.clone();
            fit_title(&mut card, room, 1.0, &wide, &wide);
            (card.title, card.who)
        };
        assert_eq!(kept(13.0), ("builder".into(), Some("xhigh".into())));
        assert_eq!(kept(11.0), ("builder".into(), Some("xh…".into())));
        assert_eq!(kept(9.0), ("builder".into(), None));
        assert_eq!(kept(5.0), ("buil…".into(), None));
    }

    #[test]
    fn long_names_are_cut_at_the_end() {
        let within = |n: usize| move |text: &str| text.chars().count() <= n;
        assert_eq!(elide("dev-buttons", &within(11)), "dev-buttons");
        assert_eq!(elide("dev-buttons", &within(8)), "dev-but…");
        assert_eq!(elide("dev-buttons", &within(0)), "…");
    }

    #[test]
    fn a_second_click_on_the_shown_agent_opens_its_details() {
        let mut panel = panel(vec![agent("p/a", "idle"), agent("p/b", "idle")]);
        let shown = |panel: &Panel, selected| -> Vec<(String, Click, bool)> {
            cards(&lines(panel, None, selected, &[], None, 100.0))
                .iter()
                .map(|c| (c.short.clone(), click(c), c.expanded))
                .collect()
        };
        // Every card starts folded; the first click only opens the agent.
        assert_eq!(
            shown(&panel, None),
            [
                ("a".into(), Click::Open, false),
                ("b".into(), Click::Open, false)
            ]
        );
        // Once it is the one shown, another click opens its details, and the next closes them.
        assert_eq!(
            shown(&panel, Some("p/a"))[0],
            ("a".into(), Click::Details, false)
        );
        panel.toggle_details("p/a");
        assert_eq!(
            shown(&panel, Some("p/a"))[0],
            ("a".into(), Click::Details, true)
        );
        // Details stay open while another agent is shown, until collapsed.
        panel.toggle_details("p/b");
        assert_eq!(
            shown(&panel, Some("p/b")),
            [
                ("a".into(), Click::Open, true),
                ("b".into(), Click::Details, true)
            ]
        );
        panel.collapse_all();
        assert!(shown(&panel, Some("p/b")).iter().all(|(_, _, open)| !open));
        panel.toggle_details("p/a");
        panel.absorb(vec![agent("p/b", "idle")], None, 101.0);
        panel.absorb(
            vec![agent("p/a", "idle"), agent("p/b", "idle")],
            None,
            102.0,
        );
        assert!(
            !panel.expanded.contains("p/a"),
            "an agent that went away comes back folded"
        );
    }

    #[test]
    fn the_preview_says_what_it_does_asks_or_last_said() {
        let titled = Agent {
            last_tool: Some("Edit".into()),
            // The spinner a program puts before its title goes.
            title: Some("⠐ P5-17 pane cards".into()),
            ..agent("p/titled", "working")
        };
        let untitled = Agent {
            last_tool: Some("Bash".into()),
            // A title that only names the group says nothing.
            title: Some("✳ p".into()),
            ..agent("p/untitled", "working")
        };
        let asking = Agent {
            title: Some("Upgrade the dependencies?".into()),
            ..agent("p/asking", "blocked")
        };
        let answered = Agent {
            state_started: Some(90.0),
            ..agent("p/answered", "idle")
        };
        let silent = Agent {
            state_started: Some(90.0),
            ..agent("p/silent", "idle")
        };
        let mut panel = panel(vec![
            titled,
            untitled,
            agent("p/quiet", "working"),
            asking,
            answered,
            silent,
        ]);
        for spell in panel.replies_to_read(100.0) {
            let text = (spell.name == "p/answered")
                .then(|| "Merged.\n\n  Tests pass,\tclippy is clean.\n".to_owned());
            panel.absorb_reply(spell, text);
        }
        let lines = lines(&panel, None, None, &[], None, 100.0);
        let previews: Vec<(String, Option<Preview>)> = cards(&lines)
            .iter()
            .map(|c| (c.short.clone(), c.preview.clone()))
            .collect();
        let busy = |tool: &str, title: Option<&str>| {
            Some(Preview::Busy {
                tool: Some(tool.into()),
                title: title.map(Into::into),
            })
        };
        assert_eq!(
            previews,
            [
                (
                    "asking".into(),
                    Some(Preview::Note(
                        "Waiting for you: Upgrade the dependencies?".into(),
                        Tone::Waiting
                    ))
                ),
                // Working with neither a tool nor a title: nothing to preview.
                ("quiet".into(), None),
                ("titled".into(), busy("Edit", Some("P5-17 pane cards"))),
                ("untitled".into(), busy("Bash", None)),
                (
                    "answered".into(),
                    Some(Preview::Reply(
                        "Merged. Tests pass, clippy is clean.".into()
                    ))
                ),
                ("silent".into(), None),
            ]
        );
    }

    #[test]
    fn a_reply_preview_keeps_the_words_without_their_markdown_marks() {
        // Bold, inline code, a heading, list items: the marks go, the words they hold stay.
        assert_eq!(
            opening("**改完再合并**，再推送。用 `canter/dev-readonly-1` 试过。"),
            "改完再合并，再推送。用 canter/dev-readonly-1 试过。"
        );
        assert_eq!(
            opening("# 结论\n\n**两条必须**先做：\n\n- 第一条\n- 第二条\n\n1. 合并\n2. 推送"),
            "结论 两条必须先做： 第一条 第二条 合并 推送"
        );
        assert_eq!(
            opening("*italic* and __bold__ and _also_; > not a quote"),
            "italic and bold and also; > not a quote"
        );
        assert_eq!(
            opening("> Quoted.\n\n* star item\n\nSee [the docs](https://example.com/a_b)."),
            "Quoted. star item See the docs."
        );
        // A code block keeps its lines, each run on with one space.
        assert_eq!(
            opening("Ran:\n\n```\ncargo test\nok\n```"),
            "Ran: cargo test ok"
        );
        // What only looks like a mark stays: `_` in names, `*` in sums, paths.
        assert_eq!(
            opening("Edited snake_case_name.rs and ~/a_b/c_d; 2 * 3 * 4 = 24, a*b."),
            "Edited snake_case_name.rs and ~/a_b/c_d; 2 * 3 * 4 = 24, a*b."
        );
        // Still at most a set length.
        assert_eq!(opening(&"**x** ".repeat(1000)).chars().count(), OPENING);
    }

    #[test]
    fn everything_the_card_showed_is_still_on_it_or_in_its_details() {
        let mut labels = serde_json::Map::new();
        labels.insert("model".into(), "opus".into());
        labels.insert("effort".into(), "high".into());
        let a = Agent {
            kind: Some("claude".into()),
            cwd: Some("/Users/me/code/paddock".into()),
            instance: Some("b18cda32ce36".into()),
            attached: 1,
            last_input_source: Some("human".into()),
            last_input_at: Some(100.0 - 150.0),
            last_tool: Some("Bash".into()),
            turn_started: Some(100.0 - 252.0),
            started: Some(100.0 - 1320.0),
            labels,
            ..agent("p/a", "working")
        };
        let b = Agent {
            state_started: Some(100.0 - 57.0),
            ..agent("p/b", "idle")
        };
        let mut panel = panel(vec![a, b]);
        panel.absorb_git(vec![("/Users/me/code/paddock".into(), summary(25, 3))]);
        let here = ["p/a".to_owned()];
        let lines = lines(&panel, None, None, &here, Some("/Users/me"), 100.0);
        let cards = cards(&lines);
        let card = cards[0];
        // On the card: status, kind, name, effort, open here, how long, the tool and the place.
        assert_eq!(card.look.label, "Working");
        assert_eq!(card.brand.as_ref().unwrap().kind, "claude");
        assert_eq!(card.short, "a");
        assert_eq!(card.effort.as_deref(), Some("high"));
        assert!(card.here);
        assert_eq!(card.time, "4m");
        assert_eq!(
            card.preview,
            Some(Preview::Busy {
                tool: Some("Bash".into()),
                title: None
            })
        );
        assert_eq!(card.place.text(), "⎇ p2d-render  +25 -3 ?3 ↑2");
        assert_eq!(card.tip.as_deref(), Some("~/code/paddock\n⎇ p2d-render"));
        // In its details: the branch and changes, the rest in cells, the full path, the instance.
        let chips = |card: &Card| -> Vec<String> {
            card.details
                .chips
                .iter()
                .map(|chip| chip.iter().map(|(text, _)| text.as_str()).collect())
                .collect()
        };
        let cells = |card: &Card| -> Vec<(&str, String)> {
            card.details
                .cells
                .iter()
                .map(|cell| (cell.label, cell.value.clone()))
                .collect()
        };
        assert_eq!(
            chips(card),
            ["⎇ p2d-render", "+25 -3", "3 untracked", "↑2 to push"]
        );
        assert_eq!(
            cells(card),
            [
                ("Status", "Working · 4m 12s".into()),
                ("Model", "opus · high".into()),
                ("Up", "22m".into()),
                ("Windows", "1 · open here".into()),
                ("Last input", "You · 2m ago".into()),
            ]
        );
        assert_eq!(card.details.path.as_deref(), Some("~/code/paddock"));
        assert_eq!(card.details.instance.as_deref(), Some("b18cda32ce36"));
        // With less to say: Git still loading, no model, input, start or windows.
        assert!(chips(cards[1]).is_empty());
        assert_eq!(
            cells(cards[1]),
            [("Status", "Idle · 57s".into()), ("Model", "—".into()),]
        );
        assert_eq!(cards[1].details.path.as_deref(), Some("/w/p/b"));
        let clean = Summary {
            main_repository: None,
            head: Head::Branch("main".into()),
            ahead: Some((1, "origin/main".into())),
            changes: Some(Changes {
                added: 0,
                deleted: 0,
                binary: 0,
            }),
            untracked: Some(0),
        };
        let texts: Vec<String> = git_chips(&clean)
            .iter()
            .map(|chip| chip.iter().map(|(text, _)| text.as_str()).collect())
            .collect();
        assert_eq!(texts, ["⎇ main", "↑1 to push", "clean"]);
    }

    #[test]
    fn only_a_working_dot_breathes() {
        let dune = crate::preset::Preset::Dune.theme();
        let expected = [
            (Status::Waiting, dune.agents_yellow),
            (Status::Error, dune.agents_red),
            (Status::Stalled, dune.agent_stalled),
            (Status::Working, dune.agents_blue),
            (Status::Starting, dune.agent_starting),
            (Status::Unknown, dune.agents_dim),
            (Status::Idle, dune.agents_green),
            (Status::Exited, dune.agents_red),
        ];
        for (status, color) in expected {
            let look = look(status);
            assert_eq!((look.color)(&dune), color, "{status:?}");
            assert_eq!(look.breathing, status == Status::Working, "{status:?}");
        }
    }

    #[test]
    fn ages_count_from_the_current_turn_or_state() {
        let working = Agent {
            turn_started: Some(40.0),
            kind: Some("codex".into()),
            ..agent("p/a", "working")
        };
        let idle = Agent {
            state_started: Some(100.0 - 7200.0),
            ..agent("p/b", "idle")
        };
        let panel = panel(vec![working, idle]);
        let lines = lines(&panel, None, None, &[], None, 100.0);
        let cards = cards(&lines);
        assert_eq!(cards[0].time, "1m");
        assert_eq!(cards[0].brand.as_ref().unwrap().kind, "codex");
        assert_eq!(cards[1].time, "2.0h");
    }

    #[test]
    fn sorting_switches_between_status_and_name() {
        let mut panel = panel(vec![
            agent("p/a", "idle"),
            agent("p/b", "working"),
            agent("p/c", "blocked"),
        ]);
        let names = |panel: &Panel| -> Vec<String> {
            cards(&lines(panel, None, None, &[], None, 100.0))
                .iter()
                .map(|c| c.short.clone())
                .collect()
        };
        assert_eq!(names(&panel), ["c", "b", "a"]);
        panel.by_name = true;
        assert_eq!(names(&panel), ["a", "b", "c"]);
    }

    #[test]
    fn a_sandboxed_card_counts_network_and_writes_once_fence_has_read_its_run() {
        use crate::fence::{Denial, Denials, Refusal, Update, Version};
        let mut panel = Panel::default();
        let mut a = agent("a", "running");
        a.sandbox = Some(crate::corral::Sandbox {
            profile: "dev".into(),
        });
        // Without fence there is no lock.
        assert_eq!(sandboxed(&panel, &a), None);
        panel.fence.absorb(Update::Found(Some(Version::default())));
        let lock = sandboxed(&panel, &a).unwrap();
        assert_eq!((lock.count(), lock.tip()), (None, "Sandbox: dev".into()));
        assert_eq!(lock.told(), "nothing blocked");
        let denial = |kind: &str| Denial {
            kind: kind.into(),
            ..Denial::default()
        };
        let read = |kinds: &[&str]| Update::Denials {
            agent: "a".into(),
            instance: "abcdef123".into(),
            result: Ok(Some(Denials {
                denials: kinds.iter().map(|kind| denial(kind)).collect(),
                ..Denials::default()
            })),
        };
        panel.fence.absorb(read(&[
            "network",
            "file-read",
            "file-write",
            "other",
            "network",
        ]));
        let lock = sandboxed(&panel, &a).unwrap();
        assert_eq!(lock.count().as_deref(), Some("3"));
        assert_eq!(lock.tip(), "Sandbox: dev · 3 blocked");
        assert_eq!(lock.told(), "3 blocked ›");
        // Only reads: nothing counted.
        panel.fence.absorb(read(&["file-read"]));
        assert_eq!(sandboxed(&panel, &a).unwrap().told(), "nothing blocked");
        // A read of another run is not this one's.
        a.instance = Some("other".into());
        assert_eq!(sandboxed(&panel, &a).unwrap().blocked, None);
        a.instance = Some("abcdef123".into());
        panel.fence.absorb(Update::Denials {
            agent: "a".into(),
            instance: "abcdef123".into(),
            result: Err(Refusal {
                code: "bad_log".into(),
                message: "unreadable".into(),
            }),
        });
        let lock = sandboxed(&panel, &a).unwrap();
        assert_eq!(lock.told(), "can't read what was blocked");
        assert_eq!(lock.problem.as_deref(), Some("bad_log: unreadable"));
        // Capped at what fence was asked for: there may be more.
        let capped = Sandboxed {
            profile: "dev".into(),
            blocked: Some((5000, true)),
            problem: None,
        };
        assert_eq!(capped.count().as_deref(), Some("5000+"));
        // The hover says what the `+` means (P5-145).
        assert_eq!(
            capped.tip(),
            "Sandbox: dev · 5000 blocked in its latest records"
        );
        // A full read with none of them counted: older ones may be, so not "nothing".
        let none_seen = Sandboxed {
            blocked: Some((0, true)),
            ..capped
        };
        assert_eq!(none_seen.count().as_deref(), Some("0+"));
        assert_eq!(none_seen.told(), "0+ blocked ›");
    }

    #[test]
    fn only_the_controller_label_wears_the_crown() {
        let mut controller = agent("p/main", "idle");
        controller.labels.insert("role".into(), "controller".into());
        let mut implementer = agent("p/dev", "working");
        implementer
            .labels
            .insert("role".into(), "implementer".into());
        // A name that says nothing: only the label counts.
        let named = agent("main", "idle");
        let panel = panel(vec![controller, implementer, named]);
        let lines = lines(&panel, None, None, &[], None, 100.0);
        let cards = cards(&lines);
        let crowned = |name: &str| {
            cards
                .iter()
                .find(|card| card.name == name)
                .unwrap()
                .controller
        };
        assert!(crowned("p/main"));
        assert!(!crowned("p/dev"));
        assert!(!crowned("main"));
    }

    #[test]
    fn a_controller_card_carries_its_delegates_setting_once_fence_is_here() {
        use crate::fence::{Update, Version};
        let mut controller = agent("p/main", "idle");
        controller.labels.insert("role".into(), "controller".into());
        controller.child_sandbox = Some(Some(crate::corral::Sandbox {
            profile: "dev".into(),
        }));
        let mut regular = agent("p/dev", "idle");
        regular.child_sandbox = Some(None);
        let mut panel = panel(vec![controller, regular]);
        let delegates = |panel: &Panel| {
            cards(&lines(panel, None, None, &[], None, 100.0))
                .iter()
                .map(|card| (card.name.clone(), card.delegates.clone().map(|d| d.value())))
                .collect::<Vec<_>>()
        };
        // No fence here (as on another machine's list): no setting on any card. The controller's
        // card comes first in its group (P5-182).
        assert_eq!(
            delegates(&panel),
            [("p/main".to_owned(), None), ("p/dev".to_owned(), None)]
        );
        panel.fence.absorb(Update::Found(Some(Version::default())));
        assert_eq!(
            delegates(&panel),
            [
                ("p/main".to_owned(), Some("In sandbox · dev".to_owned())),
                ("p/dev".to_owned(), None)
            ]
        );
    }

    fn hub(state: &str) -> Agent {
        let mut hub = agent("voice/hub", state);
        hub.labels.insert("voice".into(), "hub".into());
        hub
    }

    #[test]
    fn a_tucked_voice_hub_leaves_the_list_the_strip_and_the_count_alone() {
        let mut panel = panel(vec![agent("p/a", "idle"), hub("working")]);
        let names = |lines: &[Line]| {
            cards(lines)
                .iter()
                .map(|card| card.name.clone())
                .collect::<Vec<_>>()
        };
        let voice_group = |lines: &[Line]| {
            lines
                .iter()
                .any(|line| matches!(line, Line::Agent(card) if card.title == "voice"))
        };
        // Voice off: the hub has its own group, as before.
        let open = lines(&panel, None, None, &[], None, 100.0);
        assert_eq!(names(&open), ["p/a", "voice/hub"]);
        assert!(voice_group(&open));
        assert_eq!(panel.listed_count(), 2);

        panel.tucked = true;
        let open = lines(&panel, None, None, &[], None, 100.0);
        assert_eq!(names(&open), ["p/a"]);
        assert!(!voice_group(&open));
        assert_eq!(
            names(&unfolded(&panel, None, None, &[], None, 100.0)),
            ["p/a"]
        );
        assert_eq!(panel.listed_count(), 1);
        // Still there for the rest: the tabs, Search, the ear.
        assert_eq!(panel.agents.len(), 2);
        assert_eq!(panel.hub().map(|a| a.name.as_str()), Some("voice/hub"));
        // The arrows pass it by.
        panel.select(Some("p/a".into()));
        panel.move_selection(1, 100.0);
        assert_eq!(panel.selected.as_deref(), Some("p/a"));
    }

    #[test]
    fn the_ear_marks_the_hub_while_it_works_waits_or_fails_and_says_how_long() {
        assert_eq!(hub_tip(None), "Hub: Not running");
        assert!(hub_mark(&panel(vec![agent("p/a", "working")]), 100.0).is_none());

        let mut idle = hub("idle");
        idle.state_started = Some(40.0);
        let mark = hub_mark(&panel(vec![idle]), 100.0).unwrap();
        assert!(!mark.dot);
        assert_eq!(mark.look.label, "Idle");
        assert_eq!(hub_tip(Some(&mark)), "Hub: Idle · 1m");

        let mut working = hub("working");
        working.turn_started = Some(-20.0);
        let mark = hub_mark(&panel(vec![working]), 100.0).unwrap();
        assert!(mark.dot);
        assert_eq!(mark.name, "voice/hub");
        assert_eq!(hub_tip(Some(&mark)), "Hub: Working · 2m");

        let mut failed = hub("idle");
        failed.error = Some("gone".into());
        for (hub, label) in [(hub("blocked"), "Waiting"), (failed, "Error")] {
            let state = hub.state.clone().unwrap_or_default();
            let mark = hub_mark(&panel(vec![hub]), 100.0).unwrap();
            assert!(mark.dot, "{state}");
            assert_eq!(mark.look.label, label);
            // No time to tell: the status alone.
            assert_eq!(hub_tip(Some(&mark)), format!("Hub: {label}"));
        }
    }
}
