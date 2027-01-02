//! `Send to…` under a swarm's table (DESIGN §13 P5-268): what it came to, sent to an agent of
//! This Mac with a word from the person. It hangs from the bar under the table: the agents, the
//! controller of the swarm's repository picked where there is one, a note, and what will go. The
//! window runs `corral send`, as for a terminal's selection (`send_to.rs`), and nothing else comes
//! of it: no task, and the swarm stays open.
use crate::{agents::Status, card, chat_view::Ink};
use crate::{
    browser::cover,
    corral::{Refused, Role},
    fonts::UiFont,
    footer_icon::{self, Icon},
    inbox,
    kanban::{self, Seen},
    kind_icon, menu, overview, popover,
    send_to::{self, Listed, Target},
    sidebar::{Sidebar, now},
    swarm::{self, Swarm},
    text_input::{self, Changed, TextInput},
    theme::Theme,
    view::hsla,
};
use gpui::{
    AnyElement, App, Bounds, ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle,
    Focusable, FontWeight, MouseButton, MouseDownEvent, Pixels, Render, ScrollHandle, SharedString,
    Stateful, Subscription, Task, Window, div, prelude::*, px,
};
use std::{cell::Cell, collections::HashMap, path::Path, path::PathBuf, rc::Rc};

/// What goes last without a note, so that nobody sets to work on it.
pub const WAIT: &str = "Just read it for now. I’ll tell you what to do next.";
/// The same of one that wrote, to who opened it or the controller of its repository: the work goes
/// on (P5-286).
const REVIEW: &str = "Please review it as usual.";
/// What goes of one that wrote whose lead did not say what came of it.
const NO_REPORT: &str = "The lead wrote no report.";

/// Sizes, in points at the base interface size: the panel, what it keeps from the bar and from the
/// window's edges, a row and the most of them in view, and the most lines of a note.
const WIDTH: f32 = 430.0;
const GAP: f32 = 10.0;
const MARGIN: f32 = 8.0;
const ROW: f32 = 34.0;
const ROWS: f32 = 6.5;
const LINE: f32 = 20.0;
const LINES: f32 = 5.0;
/// How much of what goes is shown, in characters.
const GLIMPSE: usize = 76;

/// What a swarm came to, ready to go: its conclusion, or the draft it was left with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paper {
    id: String,
    topic: String,
    /// Where it was held, `~` for the home folder: the files a conclusion names are from there.
    /// Empty when not known.
    place: String,
    text: String,
    draft: bool,
    /// Of one that wrote.
    wrote: Option<Wrote>,
}

/// What is told of one that wrote its task in the place of its topic (P5-286).
#[derive(Clone, Debug, PartialEq, Eq)]
struct Wrote {
    task: Option<String>,
    branch: String,
    /// The agent that opened it and reviews it next, while there is one.
    by: Option<String>,
}

impl Paper {
    pub fn of(swarm: &Swarm) -> Option<Paper> {
        let wrote = swarm.builds().then(|| Wrote {
            task: swarm.task.clone(),
            branch: swarm.branch.clone(),
            by: swarm.reviewer().map(str::to_owned),
        });
        let text = match wrote {
            Some(_) if !swarm.concluded() => NO_REPORT,
            _ => swarm.paper()?,
        };
        Some(Paper {
            id: swarm.id.clone(),
            topic: swarm.topic.trim().to_owned(),
            place: card::tilde(&swarm.cwd, std::env::var("HOME").ok().as_deref()),
            text: text.to_owned(),
            draft: wrote.is_none() && !swarm.concluded(),
            wrote,
        })
    }

    fn name(&self) -> &'static str {
        match self.wrote {
            Some(_) => "result",
            None if self.draft => "draft",
            None => "conclusion",
        }
    }

    /// Whether `to` is who opened one that wrote.
    fn opened_by(&self, to: &str) -> bool {
        let by = self.wrote.as_ref().and_then(|wrote| wrote.by.as_deref());
        by == Some(to)
    }

    /// Its first line: which swarm, where, on what, and that it is a draft if it is one.
    fn lead(&self) -> String {
        if let Some(Wrote { task, branch, .. }) = &self.wrote {
            let task = task.as_ref().map(|task| format!(", task {task}"));
            let branch = (!branch.is_empty()).then(|| format!(", on branch {branch}"));
            let (task, branch) = (task.unwrap_or_default(), branch.unwrap_or_default());
            return format!("From swarm {}{task}{branch}:", self.id);
        }
        let draft = match self.draft {
            true => ". This is a draft, it was never finished",
            false => "",
        };
        let place = match self.place.as_str() {
            "" => String::new(),
            place => format!(" in {place}"),
        };
        format!("From swarm {}{place}, “{}”{draft}:", self.id, self.topic)
    }

    /// Where the rest of it is: what was said does not go (P5-272).
    fn more(&self) -> String {
        let all = match self.wrote {
            Some(_) => "all of it",
            None => "the whole discussion",
        };
        format!("To read {all}, run: ranch swarm show {}", self.id)
    }

    /// All that goes: the lead, the whole paper as it is, how to read the discussion, and `last`.
    fn message(&self, last: &str) -> String {
        let (lead, more) = (self.lead(), self.more());
        format!("{lead}\n\n{}\n\n{more}\n\n{last}", self.text)
    }

    /// How the paper begins, its headings left out.
    fn glimpse(&self) -> String {
        let lines = self.text.lines().map(str::trim);
        let lines: Vec<&str> = lines
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .collect();
        let words = lines.join(" ");
        match words.char_indices().nth(GLIMPSE) {
            Some((end, _)) => format!("{}…", words[..end].trim_end()),
            None => words,
        }
    }
}

/// Why `to` did not get it.
pub fn unsent(to: &str, refused: &Refused) -> String {
    match refused.code.as_deref() {
        Some("not_idle") => {
            format!("{to} is working and can’t take it now. Try again when it’s done.")
        }
        Some("not_found") => gone(to),
        Some("draft_not_submitted") => {
            format!("It was written into {to}’s input box but not submitted. Check it in its pane.")
        }
        _ => inbox::refusal(refused),
    }
}

fn gone(to: &str) -> String {
    format!("{to} is no longer running.")
}

/// What became of the last send, for the bar.
#[derive(Clone, Debug, PartialEq)]
pub struct Sent {
    pub to: String,
    /// In Unix seconds.
    pub at: f64,
    pub how: How,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum How {
    Taken,
    /// corral cannot tell whether it arrived.
    Unsure,
    /// Why not, the panel having been closed meanwhile.
    Not(String),
}

/// The repositories the controllers work in, by their names, and which of them are that of the
/// repository `cwd` is in, whichever worktree of it that is. Reads the disk.
fn controllers(cwd: &str, seen: Vec<Seen>) -> (HashMap<String, PathBuf>, Vec<String>) {
    let whole = |path: &str| Path::new(path).canonicalize().ok();
    let mut homes = HashMap::new();
    let seen: Vec<Seen> = seen
        .into_iter()
        .filter(|agent| agent.controller)
        .map(|agent| {
            let cwd = agent.cwd.as_deref();
            if let Some(home) = cwd.and_then(|cwd| overview::main_worktree(Path::new(cwd))) {
                homes.insert(agent.name.clone(), home);
            }
            // As the repository's path is: with no links in it.
            let cwd = cwd.and_then(whole).map(|cwd| cwd.display().to_string());
            Seen { cwd, ..agent }
        })
        .collect();
    let repo = overview::main_worktree(Path::new(cwd));
    let own = repo.map_or_else(Vec::new, |repo| {
        let own = kanban::controllers_for(&repo, &seen).into_iter();
        own.map(|agent| agent.name.clone())
            // Not one of another repository inside it.
            .filter(|name| homes.get(name) == Some(&repo))
            .collect()
    });
    (homes, own)
}

pub enum SendSwarmEvent {
    Send {
        to: String,
        words: String,
    },
    /// Esc, Cancel or a click beside it.
    Close,
}

pub struct SendSwarmView {
    theme: Rc<Theme>,
    paper: Paper,
    /// The swarm's own agents, which it does not go to.
    members: Vec<String>,
    sidebar: Entity<Sidebar>,
    /// Where the bar it hangs from was last drawn.
    at: Rc<Cell<Bounds<Pixels>>>,
    /// The swarm's directory, and the controllers last looked into.
    cwd: String,
    looked: Vec<Seen>,
    /// The repository each controller works in, and those of the swarm's own.
    homes: HashMap<String, PathBuf>,
    own: Vec<String>,
    /// To whom: nobody until it is clear who, or the person says.
    chosen: Option<String>,
    /// The controller that suggested the swarm (P5-277).
    by: Option<String>,
    input: Entity<TextInput>,
    typed: ScrollHandle,
    list: ScrollHandle,
    /// To whom it is on its way.
    sending: Option<String>,
    /// To whom it went last, and whether to be reviewed: what is shown of it stays so, whatever is
    /// found out after.
    went: Option<(String, bool)>,
    refused: Option<String>,
    done: bool,
    _watching: [Subscription; 2],
    finding: Task<()>,
}

impl EventEmitter<SendSwarmEvent> for SendSwarmView {}

impl Focusable for SendSwarmView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

fn colors(theme: &Theme) -> text_input::Colors {
    let ink = Ink::of(theme);
    text_input::Colors {
        text: ink.bright,
        placeholder: ink.dimmer,
        cursor: hsla(theme.fg(|t| t.focus), 1.0),
        selection: hsla(theme.fg(|t| t.focus), 0.3),
        faded: theme.is_faded(),
    }
}

impl SendSwarmView {
    pub fn new(
        paper: Paper,
        swarm: &Swarm,
        by: Option<String>,
        sidebar: Entity<Sidebar>,
        at: Rc<Cell<Bounds<Pixels>>>,
        theme: Rc<Theme>,
        cx: &mut Context<Self>,
    ) -> Self {
        let colors = colors(&theme);
        let input = cx.new(|cx| {
            TextInput::new("", "Add a note (optional)", colors, cx)
                .wrapping(true)
                .sending()
        });
        let typing = cx.subscribe(&input, |this, input, _: &Changed, cx| {
            if input.read(cx).at_end() {
                this.typed.scroll_to_bottom();
            }
            this.refused = None;
            cx.notify();
        });
        let listed = cx.observe(&sidebar, |this, _, cx| {
            this.find(cx);
            cx.notify();
        });
        let mut this = SendSwarmView {
            theme,
            paper,
            members: swarm.members.iter().map(|m| m.agent.clone()).collect(),
            sidebar,
            at,
            cwd: swarm.cwd.clone(),
            looked: Vec::new(),
            homes: HashMap::new(),
            own: Vec::new(),
            chosen: None,
            by,
            input,
            typed: ScrollHandle::new(),
            list: ScrollHandle::new(),
            sending: None,
            went: None,
            refused: None,
            done: false,
            _watching: [typing, listed],
            finding: Task::ready(()),
        };
        this.find(cx);
        this
    }

    /// Picks the controller that suggested the swarm (P5-277), if it is there. Finds that of the
    /// swarm's repository, and picks it unless one is picked: again once there are others.
    fn find(&mut self, cx: &mut Context<Self>) {
        let seen = self.sidebar.read(cx).seen();
        // Who opened one that wrote need not be a controller.
        let opened = |agent: &&Seen| self.paper.opened_by(&agent.name);
        if self.chosen.is_none()
            && let Some(by) = seen.iter().find(opened)
        {
            self.chosen = Some(by.name.clone());
        }
        let seen = seen.into_iter();
        let seen: Vec<Seen> = seen.filter(|agent| agent.controller).collect();
        let places = |seen: &[Seen]| -> Vec<(String, Option<String>)> {
            let places = seen.iter();
            places.map(|a| (a.name.clone(), a.cwd.clone())).collect()
        };
        if places(&seen) == places(&self.looked) {
            return;
        }
        self.looked = seen.clone();
        let by = self.by.as_ref().filter(|_| self.chosen.is_none());
        if by.is_some_and(|by| seen.iter().any(|agent| &agent.name == by)) {
            self.chosen = self.by.clone();
        }
        let cwd = self.cwd.clone();
        let found = cx.background_spawn(async move { controllers(&cwd, seen) });
        self.finding = cx.spawn(async move |this, cx| {
            let (homes, own) = found.await;
            let _ = this.update(cx, |this, cx| {
                // Of several none is more likely than the others.
                if let ([only], None) = (own.as_slice(), &this.chosen) {
                    this.chosen = Some(only.clone());
                }
                (this.homes, this.own) = (homes, own);
                cx.notify();
            });
        });
    }

    /// Whether it can be opened again for the swarm `id`, with what was typed in it.
    pub fn kept(&self, id: &str) -> bool {
        self.paper.id == id && !self.done
    }

    /// Opened again, from the bar `at`: what stood in the way then may not any more.
    pub fn reopen(&mut self, at: Rc<Cell<Bounds<Pixels>>>, cx: &mut Context<Self>) {
        (self.at, self.refused) = (at, None);
        cx.notify();
    }

    /// A follow-up came to something newer (P5-271).
    pub fn renew(&mut self, paper: Paper, cx: &mut Context<Self>) {
        if self.paper != paper {
            self.paper = paper;
            cx.notify();
        }
    }

    /// What became of it: taken, it is done with; else why not, all else as it was.
    pub fn went(&mut self, how: &How, cx: &mut Context<Self>) {
        self.sending = None;
        match how {
            How::Not(why) => (self.refused, self.went) = (Some(why.clone()), None),
            How::Taken | How::Unsure => self.done = true,
        }
        cx.notify();
    }

    pub fn set_theme(&mut self, theme: Rc<Theme>, cx: &mut Context<Self>) {
        let colors = colors(&theme);
        self.input
            .update(cx, |input, cx| input.set_colors(colors, cx));
        self.theme = theme;
        cx.notify();
    }

    pub fn note<'a>(&self, cx: &'a App) -> &'a str {
        self.input.read(cx).text()
    }

    /// Whom it can go to, the controller of the swarm's repository first; whether each works.
    fn targets(&self, cx: &App) -> Vec<(Target, bool)> {
        let panel = self.sidebar.read(cx).panel();
        let now = now();
        let agents = panel.ordered(now).into_iter();
        let agents = agents.filter(|agent| {
            !self.members.contains(&agent.name) && swarm::of(agent) != Some(&self.paper.id)
        });
        let listed: Vec<Listed> = agents
            .map(|agent| Listed {
                name: &agent.name,
                kind: agent.kind.as_deref(),
                status: panel.status(agent, now),
            })
            .collect();
        let works = |target: &Target| {
            let mut listed = listed.iter();
            listed.any(|agent| agent.name == target.name && agent.status == Status::Working)
        };
        let targets = send_to::targets(&listed, None).into_iter();
        let mut targets: Vec<(Target, bool)> = targets
            .map(|target| {
                let works = works(&target);
                (target, works)
            })
            .collect();
        targets.sort_by_key(|(target, _)| !self.own.contains(&target.name));
        targets
    }

    /// The row picked: none when the one chosen is not there any more.
    fn picked(&self, targets: &[(Target, bool)]) -> Option<usize> {
        let chosen = self.chosen.as_ref()?;
        targets
            .iter()
            .position(|(target, _)| target.name == *chosen)
    }

    /// Why it did not go, or cannot.
    pub fn trouble(&self, cx: &App) -> Option<String> {
        let left = || {
            let chosen = self.chosen.as_ref()?;
            let there = self.sending.is_some() || self.picked(&self.targets(cx)).is_some();
            (!there).then(|| gone(chosen))
        };
        self.refused.clone().or_else(left)
    }

    /// Whether `to` is asked to review it, without a note: of one that wrote, who opened it and the
    /// controllers of its repository, as far as they are found.
    fn reviews(&self, to: &str) -> bool {
        match &self.went {
            Some((went, reviews)) if went == to => *reviews,
            _ => {
                let own = || self.own.iter().any(|name| name == to);
                self.paper.opened_by(to) || self.paper.wrote.is_some() && own()
            }
        }
    }

    /// What goes last to `to`, and is shown to: the note as it was typed, unless there is nothing
    /// in it.
    fn asks<'a>(&self, to: &str, cx: &'a App) -> &'a str {
        let note = self.note(cx);
        match note.trim().is_empty() {
            true if self.reviews(to) => REVIEW,
            true => WAIT,
            false => note,
        }
    }

    /// [`Self::asks`] of the one picked, and whether its repository's controllers were found.
    #[cfg(test)]
    pub fn shown(&self, cx: &App) -> (String, bool) {
        let to = self.chosen.as_deref().unwrap_or_default();
        (self.asks(to, cx).to_owned(), !self.own.is_empty())
    }

    /// As a click on `to` and one on Send, at once.
    #[cfg(test)]
    pub fn send_now(&mut self, to: &str, cx: &mut Context<Self>) {
        self.choose(to.to_owned(), cx);
        self.send(cx);
    }

    fn choose(&mut self, name: String, cx: &mut Context<Self>) {
        (self.chosen, self.refused) = (Some(name), None);
        cx.notify();
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let targets = self.targets(cx);
        if self.input.read(cx).composing() || targets.is_empty() {
            return;
        }
        let end = targets.len() as isize - 1;
        let to = match self.picked(&targets) {
            Some(at) => (at as isize + by).clamp(0, end),
            None if by > 0 => 0,
            None => end,
        } as usize;
        self.list.scroll_to_item(to);
        self.choose(targets[to].0.name.clone(), cx);
    }

    fn send(&mut self, cx: &mut Context<Self>) {
        let targets = self.targets(cx);
        let Some(at) = self.picked(&targets).filter(|_| self.sending.is_none()) else {
            return;
        };
        let to = targets[at].0.name.clone();
        let words = self.paper.message(self.asks(&to, cx));
        self.went = Some((to.clone(), self.reviews(&to)));
        (self.sending, self.refused) = (Some(to.clone()), None);
        cx.emit(SendSwarmEvent::Send { to, words });
        cx.notify();
    }

    fn enter(&mut self, _: &menu::OpenSelected, _: &mut Window, cx: &mut Context<Self>) {
        if !self.input.read(cx).composing() {
            self.send(cx);
        }
    }

    fn cancel(&mut self, _: &menu::Cancel, _: &mut Window, cx: &mut Context<Self>) {
        if !self.input.read(cx).composing() {
            cx.emit(SendSwarmEvent::Close);
        }
    }

    /// One it can go to: its icon and name, whose controller it is, and whether it works.
    fn row(
        &self,
        (target, works): &(Target, bool),
        picked: bool,
        ui: &UiFont,
        ink: Ink,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let kind = target.kind.as_deref().unwrap_or_default();
        let own = hsla(self.theme.fg(card::brand(kind).color), 0.85);
        let icon: AnyElement = match kind_icon::of(kind) {
            Some(icon) => icon.render(ui.px(16.0), own),
            None => div()
                .size(ui.px(9.0))
                .rounded_full()
                .bg(ink.dimmer)
                .into_any_element(),
        };
        let role = self.controls(&target.name, cx).map(|role| {
            div()
                .flex_shrink(1.0)
                .min_w(px(0.0))
                .overflow_hidden()
                .text_ellipsis()
                .text_size(ui.px(12.5))
                .font_weight(FontWeight::NORMAL)
                .text_color(ink.dimmer)
                .child(role)
        });
        let working = works.then(|| {
            let of = target.name.clone();
            div()
                .debug_selector(move || format!("swarm-to-working-{of}"))
                .flex_shrink_0()
                .text_size(ui.px(12.5))
                .font_weight(FontWeight::NORMAL)
                .text_color(ink.blue)
                .child("working")
        });
        let tick = picked.then(|| {
            let of = target.name.clone();
            div()
                .debug_selector(move || format!("swarm-to-on-{of}"))
                .flex_shrink_0()
                .child(footer_icon::sized(Icon::Check, ink.accent, ui.scale(15.0)))
        });
        let lit = hsla(self.theme.bg(|t| t.agent_selected), 1.0);
        let selector = format!("swarm-to-{}", target.name);
        let name = target.name.clone();
        div()
            .id(SharedString::from(selector.clone()))
            .debug_selector(move || selector)
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(ui.px(9.0))
            .h(ui.px(ROW))
            .px(ui.px(9.0))
            .rounded(ui.px(9.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(if picked { ink.bright } else { ink.text })
            .cursor_pointer()
            .map(|row| match picked {
                true => row.bg(lit),
                false => row.hover(move |row| row.bg(lit.opacity(0.5))),
            })
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.choose(name.clone(), cx)))
            .child(
                div()
                    .flex_shrink_0()
                    .w(ui.px(16.0))
                    .flex()
                    .justify_center()
                    .child(icon),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .max_w(ui.px(240.0))
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(target.name.clone()),
            )
            .children(role)
            .child(div().flex_1())
            .children(working)
            .children(tick)
    }

    /// `controller of paddock`, or that it opened one that wrote.
    fn controls(&self, name: &str, cx: &App) -> Option<String> {
        if self.paper.opened_by(name) {
            return Some("opened this swarm".to_owned());
        }
        let agents = &self.sidebar.read(cx).panel().agents;
        let agent = agents.iter().find(|agent| agent.name == name)?;
        (agent.role() == Some(Role::Controller)).then_some(())?;
        let home = self.homes.get(name).and_then(|home| home.file_name());
        Some(match home {
            Some(home) => format!("controller of {}", home.to_string_lossy()),
            None => "controller".to_owned(),
        })
    }

    /// The words that will go, but for the most of the paper.
    fn goes(&self, to: &str, ui: &UiFont, ink: Ink, cx: &App) -> Div {
        let line = |lines| div().mt(ui.px(1.0)).text_ellipsis().line_clamp(lines);
        div()
            .flex_shrink_0()
            .px(ui.px(6.0))
            .pt(ui.px(3.0))
            .pb(ui.px(8.0))
            .text_size(ui.px(12.5))
            .line_height(ui.px(19.5))
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(ink.dim)
                    .child("What goes"),
            )
            .child(line(3).child(self.paper.lead()))
            .child(line(2).text_color(ink.dim).child(self.paper.glimpse()))
            .child(line(2).child(self.paper.more()))
            .child(line(4).child(self.asks(to, cx).to_owned()))
    }
}

impl Render for SendSwarmView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = UiFont::get(cx);
        let ink = Ink::of(&self.theme);
        let targets = self.targets(cx);
        let picked = self.picked(&targets);
        let sending = self.sending.is_some();
        let mut list = div()
            .id("swarm-to")
            .flex()
            .flex_col()
            .gap(ui.px(3.0))
            .min_h(ui.px(ROW))
            .max_h(ui.px(ROWS * (ROW + 3.0)))
            .overflow_y_scroll()
            .track_scroll(&self.list);
        for (at, target) in targets.iter().enumerate() {
            list = list.child(self.row(target, Some(at) == picked, &ui, ink, cx));
        }
        if targets.is_empty() {
            list = list.child(
                div()
                    .px(ui.px(9.0))
                    .py(ui.px(7.0))
                    .text_color(ink.dim)
                    .child("No agents to send to."),
            );
        }
        let note = div()
            .flex_shrink_0()
            .mt(ui.px(8.0))
            .mb(ui.px(4.0))
            .px(ui.px(12.0))
            .py(ui.px(8.0))
            .rounded(ui.px(10.0))
            .border_1()
            .border_color(ink.text.opacity(0.14))
            .bg(ink.float)
            .text_size(ui.px(14.0))
            .line_height(ui.px(LINE))
            .child(
                div()
                    .id("swarm-note")
                    .debug_selector(|| "swarm-note".into())
                    .track_scroll(&self.typed)
                    .max_h(ui.px(LINE * LINES))
                    .overflow_y_scroll()
                    .cursor_text()
                    .child(self.input.clone()),
            );
        let why = self.trouble(cx).map(|why| {
            div()
                .debug_selector(|| "swarm-unsent".into())
                .flex_shrink_0()
                .px(ui.px(6.0))
                .pb(ui.px(2.0))
                .text_size(ui.px(12.5))
                .line_height(ui.px(18.0))
                .text_color(ink.yellow)
                .child(why)
        });
        let to = picked.map_or("", |at| &targets[at].0.name);
        let hint = match self.note(cx).trim().is_empty() {
            true if self.reviews(to) => "With no note, it’s asked to review it.",
            true => "With no note, it’s asked to wait for you.",
            false => "Your note goes last.",
        };
        let button = |id: &'static str| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .flex_shrink_0()
                .px(ui.px(13.0))
                .py(ui.px(6.0))
                .rounded(ui.px(9.0))
                .font_weight(FontWeight::MEDIUM)
        };
        let cancel = button("swarm-send-cancel")
            .bg(ink.text.opacity(0.08))
            .text_color(ink.bright)
            .cursor_pointer()
            .hover(move |button| button.bg(ink.text.opacity(0.15)))
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(SendSwarmEvent::Close)))
            .child("Cancel");
        let send = button("swarm-send-go")
            .bg(ink.accent)
            .text_color(ink.on)
            .map(|send| match picked.is_some() && !sending {
                true => send
                    .cursor_pointer()
                    .hover(|send| send.opacity(0.9))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.send(cx))),
                false => send.opacity(0.4),
            })
            .child(if sending { "Sending…" } else { "Send" });
        let foot = div()
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(ui.px(8.0))
            .mt(ui.px(6.0))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .pl(ui.px(4.0))
                    .text_size(ui.px(12.0))
                    .line_height(ui.px(16.0))
                    .text_color(ink.dim)
                    .child(hint),
            )
            .child(cancel)
            .child(send);
        // Over the bar, right edges in line; under it where there is more room.
        let (bar, view) = (self.at.get(), window.viewport_size());
        let (gap, margin) = (ui.px(GAP), ui.px(MARGIN));
        let wide = ui.px(WIDTH).min(view.width - margin * 2.0);
        let left = (bar.right() - wide)
            .min(view.width - margin - wide)
            .max(margin);
        let over = bar.top() - gap - margin;
        let under = view.height - bar.bottom() - gap - margin;
        let panel = popover::panel(&self.theme, &ui)
            .id("send-swarm")
            .debug_selector(|| "send-swarm".into())
            .absolute()
            .left(left)
            .w(wide)
            .max_h(over.max(under))
            .map(|panel| match over >= under {
                true => panel.bottom(view.height - bar.top() + gap),
                false => panel.top(bar.bottom() + gap),
            })
            .overflow_hidden()
            .p(ui.px(12.0))
            .rounded(ui.px(14.0))
            .text_size(ui.px(13.0))
            .text_color(ink.text)
            .whitespace_normal()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex_shrink_0()
                    .px(ui.px(6.0))
                    .pb(ui.px(5.0))
                    .text_size(ui.px(12.5))
                    .text_color(ink.dim)
                    .child(format!("Send the {} to", self.paper.name())),
            )
            .child(list)
            .child(note)
            .child(self.goes(to, &ui, ink, cx))
            .children(why)
            .child(foot)
            .child(cover());
        // Only it takes clicks while it is open; one beside it closes it.
        div()
            .key_context(menu::PALETTE)
            .on_action(cx.listener(|this, _: &menu::SelectNext, _, cx| this.step(1, cx)))
            .on_action(cx.listener(|this, _: &menu::SelectPrevious, _, cx| this.step(-1, cx)))
            .on_action(cx.listener(Self::enter))
            .on_action(cx.listener(Self::cancel))
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _: &MouseDownEvent, _, cx| cx.emit(SendSwarmEvent::Close)),
            )
            .child(panel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paper(conclusion: Option<&str>, draft: Option<&str>) -> Option<Paper> {
        Paper::of(&Swarm {
            id: "261231-1".into(),
            topic: " Which pane? \n".into(),
            cwd: "/demo/repo".into(),
            conclusion: conclusion.map(str::to_owned),
            draft: draft.map(str::to_owned),
            ..Swarm::default()
        })
    }

    #[test]
    fn what_goes_is_the_swarm_then_the_whole_paper_then_the_note() {
        let whole = "## Answer\n\n-- by pane `x`\n";
        let more = "To read the whole discussion, run: ranch swarm show 261231-1";
        let done = paper(Some(whole), Some("old")).unwrap();
        assert_eq!(
            done.message(WAIT),
            format!(
                "From swarm 261231-1 in /demo/repo, “Which pane?”:\n\n{whole}\n\n{more}\n\n{WAIT}"
            )
        );
        assert_eq!(
            done.message("-n do it\n  so "),
            format!(
                "From swarm 261231-1 in /demo/repo, “Which pane?”:\n\n{whole}\n\n{more}\n\n-n do it\n  so "
            )
        );
        // An empty conclusion is none.
        for conclusion in [None, Some("  \n")] {
            let draft = paper(conclusion, Some("By pane?")).unwrap();
            assert_eq!(
                draft.message("Go on"),
                format!(
                    "From swarm 261231-1 in /demo/repo, “Which pane?”. This is a draft, it was \
                     never finished:\n\nBy pane?\n\n{more}\n\nGo on"
                )
            );
        }
        // Where it was held is left out when that is not known.
        let nowhere = Swarm {
            id: "a-1".into(),
            topic: "Why?".into(),
            conclusion: Some("So.".into()),
            ..Swarm::default()
        };
        let nowhere = Paper::of(&nowhere).unwrap().message(WAIT);
        assert!(nowhere.starts_with("From swarm a-1, “Why?”:\n\nSo."));
        assert_eq!(paper(None, None), None);
        assert_eq!(paper(Some(""), Some(" ")), None);
    }

    #[test]
    fn a_glimpse_is_how_it_begins_without_its_headings() {
        let short = paper(Some("## Answer\nBy pane.\n\n- one\n"), None).unwrap();
        assert_eq!(short.glimpse(), "By pane. - one");
        let long = paper(Some(&"长".repeat(200)), None).unwrap();
        assert_eq!(long.glimpse(), format!("{}…", "长".repeat(GLIMPSE)));
    }

    #[test]
    fn a_swarms_controller_is_its_repositorys_from_any_worktree() {
        let dir = std::env::temp_dir().join(format!("paddock-swarm-send-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let made = |path: &str| {
            let path = dir.join(path);
            std::fs::create_dir_all(&path).unwrap();
            path.display().to_string()
        };
        let own = made("repo/.git/worktrees/side");
        let (repo, inside, side) = (made("repo"), made("repo/app"), made("side/deep"));
        std::fs::write(dir.join("side/.git"), format!("gitdir: {own}\n")).unwrap();
        made("repo/vendor/.git");
        let (vendor, plain) = (made("repo/vendor"), made("plain"));
        // Reached through a link, it is the same place.
        std::os::unix::fs::symlink(&repo, dir.join("link")).unwrap();
        let link = dir.join("link/app").display().to_string();
        let seen = |name: &str, cwd: &str, controller| Seen {
            name: name.into(),
            kind: None,
            cwd: Some(cwd.into()),
            task: None,
            status: Status::Idle,
            said_done: false,
            since: None,
            controller,
        };
        let all = vec![
            seen("vendor", &vendor, true),
            seen("dev", &repo, false),
            seen("main", &link, true),
            seen("plain", &plain, true),
        ];
        for cwd in [&repo, &inside, &side] {
            let (homes, own) = controllers(cwd, all.clone());
            assert_eq!(own, ["main"], "{cwd}");
            let mut homes: Vec<_> = homes
                .iter()
                .map(|(name, home)| (name.as_str(), home.file_name().unwrap().to_str().unwrap()))
                .collect();
            homes.sort();
            assert_eq!(homes, [("main", "repo"), ("vendor", "vendor")]);
        }
        for cwd in [plain.as_str(), "/nowhere/at/all", ""] {
            assert!(controllers(cwd, all.clone()).1.is_empty(), "{cwd}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn why_it_was_not_taken_names_who() {
        let refused = |code: Option<&str>| Refused {
            code: code.map(str::to_owned),
            message: "corral's own words".into(),
        };
        let why = |code| unsent("demo/main", &refused(code));
        assert_eq!(
            why(Some("not_idle")),
            "demo/main is working and can’t take it now. Try again when it’s done."
        );
        assert_eq!(why(Some("not_found")), "demo/main is no longer running.");
        assert!(why(Some("draft_not_submitted")).contains("not submitted"));
        assert_eq!(why(Some("paused")), "corral's own words");
        assert_eq!(why(None), "corral's own words");
    }
}
