//! The dialog that starts a swarm (DESIGN §13 P5-265): over the dimmed window, what they should
//! work out, who takes part and the folder they read from. Start (⌘↩) opens the agents in the
//! background, which takes a while: the dialog can be closed meanwhile, and the table opens once
//! they are there. One that could not be started keeps everything typed and chosen, with ranch's
//! reason. How often each may speak and how long they talk are Settings' own, to be changed for this
//! one only (P5-267). Opened from a card on the board it is on that task (P5-266): the topic and
//! the folder filled in, the task's id beside its title for as long as the folder is in the task's
//! repository.
use crate::{
    activity, card,
    fonts::UiFont,
    footer_icon::{self, Icon},
    kind_icon, menu,
    new_agent_view::hold_main_window,
    popover,
    right_panel::Tip,
    swarm::{self, Limits, Start},
    text_input::{self, Changed, TextInput},
    theme::Theme,
    view::hsla,
};
use gpui::{
    App, BoxShadow, ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, Font,
    FontWeight, Hsla, MouseButton, MouseDownEvent, PathPromptOptions, Render, ScrollHandle,
    SharedString, Stateful, Subscription, Window, div, point, prelude::*, px,
};
use std::{ops::RangeInclusive, path::PathBuf, rc::Rc, sync::atomic::AtomicBool};

/// The key context of the dialog: ⌘↩ starts, Esc closes.
pub const CONTEXT: &str = "PaddockNewSwarm";

/// Sizes, in points at the base interface size.
const WIDTH: f32 = 600.0;
const MARGIN: f32 = 16.0;
/// The dialog's top edge, as a share of the window's height.
const TOP: f32 = 0.18;
/// The topic's lines, and how tall its field is.
const LINE: f32 = 23.0;
const FIELD: f32 = 104.0;
/// The tallest a reason gets before it scrolls.
const REASON: f32 = 140.0;
/// How faint what cannot be clicked is.
const OFF: f32 = 0.45;

type Pick = fn(&crate::preset::Theme) -> crate::preset::Color;

pub enum NewSwarmEvent {
    /// It runs, by this number: show its table.
    Started(String),
    /// It could not be started, and why.
    Failed(String),
    /// Esc, ⌘W, the × or a click on the dimmed window.
    Close,
}

/// The task on the board a swarm is to discuss (P5-266).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    pub id: String,
    pub title: String,
    /// Its repository's main worktree.
    pub repo: PathBuf,
    /// Its task file, as those who read from the repository find it.
    pub file: String,
}

impl Task {
    /// What is asked about it, until the user writes something else.
    fn topic(&self) -> String {
        let Task {
            id, title, file, ..
        } = self;
        format!("{id} {title}\n先读 {file}。这件活该怎么做？列出可行的做法和各自的代价，推荐一种。")
    }
}

pub struct NewSwarmView {
    theme: Rc<Theme>,
    /// The code font, for the task's id.
    mono: Font,
    /// The task it was opened on, and whether the folder is in its repository: elsewhere the swarm
    /// is on no task.
    task: Option<Task>,
    inside: bool,
    topic: Entity<TextInput>,
    scroll: ScrollHandle,
    with: Vec<&'static str>,
    /// The folder they read from.
    cwd: String,
    /// How long it may go on, and what Settings had when it was last opened.
    limits: Limits,
    usual: Limits,
    starting: bool,
    /// It did: nothing more is to be done here.
    started: bool,
    failure: Option<String>,
    rise: f32,
    _typing: Subscription,
}

impl EventEmitter<NewSwarmEvent> for NewSwarmView {}

impl Focusable for NewSwarmView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.topic.focus_handle(cx)
    }
}

fn colors(theme: &Theme) -> text_input::Colors {
    text_input::Colors {
        text: hsla(theme.fg(|t| t.bright), 1.0),
        placeholder: hsla(theme.fg(|t| t.agents_dimmer), 1.0),
        cursor: hsla(theme.fg(|t| t.focus), 1.0),
        selection: hsla(theme.fg(|t| t.focus), 0.3),
        faded: theme.is_faded(),
    }
}

/// One of the two numbers in [`Limits`].
#[derive(Clone, Copy)]
enum Limit {
    Turns,
    Minutes,
}

impl Limit {
    fn of(self, limits: &mut Limits) -> &mut u32 {
        match self {
            Limit::Turns => &mut limits.turns,
            Limit::Minutes => &mut limits.minutes,
        }
    }

    fn range(self) -> RangeInclusive<u32> {
        match self {
            Limit::Turns => swarm::TURNS,
            Limit::Minutes => swarm::MINUTES,
        }
    }

    fn step(self) -> u32 {
        match self {
            Limit::Turns => 1,
            Limit::Minutes => swarm::MINUTES_STEP,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Limit::Turns => "turns",
            Limit::Minutes => "minutes",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Limit::Turns => "Turns each",
            Limit::Minutes => "Discussion",
        }
    }

    fn unit(self) -> Option<&'static str> {
        match self {
            Limit::Turns => None,
            Limit::Minutes => Some("min"),
        }
    }
}

impl NewSwarmView {
    pub fn new(
        theme: Rc<Theme>,
        mono: Font,
        task: Option<Task>,
        cwd: String,
        limits: Limits,
        cx: &mut Context<Self>,
    ) -> Self {
        let colors = colors(&theme);
        let words = task.as_ref().map(Task::topic).unwrap_or_default();
        let topic = cx.new(|cx| TextInput::new(words, "", colors, cx).wrapping(true));
        let typing = cx.subscribe(&topic, |this, topic, _: &Changed, cx| {
            if topic.read(cx).at_end() {
                this.scroll.scroll_to_bottom();
            }
            this.failure = None;
            cx.notify();
        });
        NewSwarmView {
            theme,
            mono,
            task,
            inside: true,
            topic,
            scroll: ScrollHandle::new(),
            with: swarm::KINDS[..3].to_vec(),
            cwd,
            limits,
            usual: limits,
            starting: false,
            started: false,
            failure: None,
            rise: 0.0,
            _typing: typing,
        }
    }

    /// Drawn `rise` points below its place, as it comes in over the window (P5-148a).
    pub fn set_rise(&mut self, rise: f32) {
        self.rise = rise;
    }

    pub fn restyle(&mut self, theme: Rc<Theme>, mono: Font, cx: &mut Context<Self>) {
        self.mono = mono;
        let colors = colors(&theme);
        self.topic
            .update(cx, |topic, cx| topic.set_colors(colors, cx));
        self.theme = theme;
        cx.notify();
    }

    /// Whether another one is to be made the next time it is asked for.
    pub fn started(&self) -> bool {
        self.started
    }

    /// Whether it was opened on `task`'s card.
    pub fn of_card(&self, task: &Task) -> bool {
        let own = self.task.as_ref();
        own.is_some_and(|own| (&own.repo, &own.file) == (&task.repo, &task.file))
    }

    /// Opened again on its card, whose title may be another by now: a topic not changed here has
    /// the new one.
    pub fn retitle(&mut self, task: Task, cx: &mut Context<Self>) {
        let was = self.task.as_ref().map(Task::topic);
        if !self.starting && was.as_deref() == Some(self.topic.read(cx).text()) {
            let words = task.topic();
            self.topic.update(cx, |topic, cx| topic.set_text(words, cx));
        }
        self.task = Some(task);
    }

    #[cfg(test)]
    pub fn filled(&self, cx: &App) -> (String, String) {
        (self.topic.read(cx).text().to_owned(), self.cwd.clone())
    }

    /// The task the swarm would be on.
    fn on_task(&self) -> Option<&Task> {
        self.task.as_ref().filter(|_| self.inside)
    }

    /// Opened again: the folder of the pane active now and what Settings has now, unless it holds
    /// something already, or is on a task; numbers not changed here follow Settings even then.
    pub fn reopen(&mut self, cwd: String, usual: Limits, cx: &mut Context<Self>) {
        if !self.starting {
            let empty = self.task.is_none() && self.topic.read(cx).text().is_empty();
            if empty {
                self.cwd = cwd;
            }
            if empty || self.limits == self.usual {
                self.limits = usual;
            }
            self.usual = usual;
        }
        cx.notify();
    }

    fn fg(&self, pick: Pick) -> Hsla {
        hsla(self.theme.fg(pick), 1.0)
    }

    fn can_start(&self, cx: &App) -> bool {
        !self.starting
            && !self.started
            && swarm::PICK.contains(&self.with.len())
            && !self.topic.read(cx).text().trim().is_empty()
    }

    fn start(&mut self, _: &menu::CreateAgent, _: &mut Window, cx: &mut Context<Self>) {
        if !self.can_start(cx) {
            return;
        }
        (self.starting, self.failure) = (true, None);
        cx.notify();
        let start = Start {
            topic: self.topic.read(cx).text().to_owned(),
            with: self.with.iter().map(|kind| (*kind).to_owned()).collect(),
            cwd: self.cwd.clone(),
            limits: self.limits,
        };
        let on = self.on_task().map(|task| task.id.clone());
        let noted = on.is_some();
        let task = cx.background_spawn(async move {
            let never = AtomicBool::new(false);
            swarm::start_on(swarm::PROGRAM, &start, on.as_deref(), &never)
        });
        // Kept until it is known how it went: another card's dialog may have taken its place.
        let this = cx.entity();
        cx.spawn(async move |_, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                this.starting = false;
                match result {
                    Ok(swarm) => {
                        this.started = true;
                        cx.emit(NewSwarmEvent::Started(swarm.id));
                    }
                    Err(refusal) => {
                        let why = match refusal.no_swarm() {
                            // It may only not know `--task` yet.
                            true if noted => {
                                "This ranch can’t start a swarm on a task yet. Install a newer ranch."
                                    .to_owned()
                            }
                            true => "This ranch has no swarm command yet. Install a newer ranch."
                                .to_owned(),
                            false => refusal.message,
                        };
                        this.failure = Some(why.clone());
                        cx.emit(NewSwarmEvent::Failed(why));
                    }
                }
                cx.notify();
            })
        })
        .detach();
    }

    fn cancel(&mut self, _: &menu::Cancel, _: &mut Window, cx: &mut Context<Self>) {
        cx.emit(NewSwarmEvent::Close);
    }

    fn pick(&mut self, kind: &'static str, cx: &mut Context<Self>) {
        if self.starting {
            return;
        }
        // In the order they are shown, whichever was clicked first.
        let had = self.with.contains(&kind);
        let kinds = swarm::KINDS.into_iter();
        self.with = kinds
            .filter(|one| (*one == kind) != self.with.contains(one))
            .collect();
        debug_assert_ne!(had, self.with.contains(&kind));
        self.failure = None;
        cx.notify();
    }

    /// The system's folder chooser.
    fn browse(&mut self, cx: &mut Context<Self>) {
        let repo = self.task.as_ref().map(|task| task.repo.clone());
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = paths.await
                && let Some(path) = paths.into_iter().next()
            {
                let cwd = path.display().to_string();
                let inside = match repo {
                    Some(repo) => {
                        let dir = cwd.clone();
                        let main = cx.background_spawn(async move {
                            activity::main_repository("git", &dir, &AtomicBool::new(false))
                        });
                        main.await == Some(repo)
                    }
                    None => true,
                };
                let _ = this.update(cx, |this, cx| {
                    (this.cwd, this.inside, this.failure) = (cwd, inside, None);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn label(&self, words: &'static str, more: &'static str, ui: &UiFont) -> Div {
        div()
            .flex()
            .gap(ui.px(4.0))
            .mb(ui.px(6.0))
            .text_size(ui.px(12.5))
            .line_height(ui.px(17.0))
            .text_color(self.fg(|t| t.agents_dim))
            .child(words)
            .child(div().text_color(self.fg(|t| t.agents_dimmer)).child(more))
    }

    fn who(&self, kind: &'static str, ui: &UiFont, cx: &mut Context<Self>) -> Stateful<Div> {
        let (text, accent) = (self.fg(|t| t.agents_text), self.fg(|t| t.agents_accent));
        let on = self.with.contains(&kind);
        let color = self.fg(card::brand(kind).color);
        div()
            .id(SharedString::from(format!("new-swarm-{kind}")))
            .debug_selector(move || format!("new-swarm-{kind}"))
            .flex_1()
            .flex()
            .items_center()
            .gap(ui.px(9.0))
            .px(ui.px(12.0))
            .py(ui.px(10.0))
            .rounded(ui.px(12.0))
            .border_1()
            .border_color(if on { accent } else { text.opacity(0.14) })
            .when(on, |who| who.bg(accent.opacity(0.11)))
            .text_color(match on {
                true => self.fg(|t| t.bright),
                false => self.fg(|t| t.agents_dim),
            })
            .font_weight(FontWeight::MEDIUM)
            .children(kind_icon::of(kind).map(|icon| icon.render(ui.px(18.0), color)))
            .child(kind)
            .map(|who| match self.starting {
                true => who.opacity(OFF),
                false => who
                    .cursor_pointer()
                    .hover(move |who| who.border_color(if on { accent } else { text.opacity(0.3) }))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.pick(kind, cx))),
            })
    }

    /// One of the two numbers: what it is, and − and + either side of it, as in Settings.
    fn limit(&self, limit: Limit, ui: &UiFont, cx: &mut Context<Self>) -> Div {
        let (text, dim) = (self.fg(|t| t.agents_text), self.fg(|t| t.agents_dim));
        let mut limits = self.limits;
        let value = *limit.of(&mut limits);
        let (range, step) = (limit.range(), limit.step());
        let button = |way: &'static str, icon: Icon, to: u32| {
            let id = format!("new-swarm-{}-{way}", limit.key());
            let can = !self.starting && to != value;
            div()
                .id(SharedString::from(id.clone()))
                .debug_selector(move || id)
                .flex_shrink_0()
                .w(ui.px(30.0))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(dim)
                .child(footer_icon::as_text(icon, ui.scale(14.0)))
                .map(|button| match can {
                    true => button
                        .cursor_pointer()
                        .hover(move |button| button.text_color(text))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            *limit.of(&mut this.limits) = to;
                            this.failure = None;
                            cx.notify();
                        })),
                    false => button.opacity(OFF),
                })
        };
        let less = value.saturating_sub(step).max(*range.start());
        let more = (value + step).min(*range.end());
        let stepper =
            div()
                .flex_shrink_0()
                .h(ui.px(32.0))
                .flex()
                .items_center()
                .rounded(ui.px(8.0))
                .bg(text.opacity(0.075))
                .child(button("less", Icon::Minus, less))
                .child(
                    div()
                        .min_w(ui.px(52.0))
                        .flex()
                        .justify_center()
                        .gap(ui.px(4.0))
                        .text_color(self.fg(|t| t.bright))
                        .child(value.to_string())
                        .children(limit.unit().map(|unit| {
                            div().text_color(self.fg(|t| t.agents_dimmer)).child(unit)
                        })),
                )
                .child(button("more", Icon::Plus, more));
        div()
            .flex_1()
            .flex()
            .items_center()
            .justify_between()
            .pl(ui.px(12.0))
            .pr(ui.px(6.0))
            .py(ui.px(5.0))
            .rounded(ui.px(12.0))
            .border_1()
            .border_color(text.opacity(0.14))
            .child(limit.label())
            .child(stepper)
    }

    /// The task's id, beside the dialog's title.
    fn chip(&self, task: &Task, ui: &UiFont) -> Stateful<Div> {
        let accent = self.fg(|t| t.agents_accent);
        let tip = Tip::new(task.title.clone(), &self.theme, ui);
        div()
            .id("new-swarm-task")
            .debug_selector(|| "new-swarm-task".into())
            .flex_shrink_0()
            .px(ui.px(7.0))
            .rounded(ui.px(6.0))
            .bg(accent.opacity(0.13))
            .font(self.mono.clone())
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(ui.px(12.0))
            .line_height(ui.px(20.0))
            .text_color(accent)
            .tooltip(move |_, cx| cx.new(|_| tip.clone()).into())
            .child(task.id.clone())
    }

    /// Why it could not be started, as ranch says it.
    fn failure(&self, why: &str, ui: &UiFont) -> Div {
        let (text, red) = (self.fg(|t| t.agents_text), self.fg(|t| t.agents_red));
        div()
            .debug_selector(|| "new-swarm-failure".into())
            .px(ui.px(12.0))
            .py(ui.px(9.0))
            .rounded(ui.px(10.0))
            .border_1()
            .border_color(red.opacity(0.28))
            .bg(red.opacity(0.08))
            .text_size(ui.px(12.5))
            .line_height(ui.px(18.0))
            .child(div().text_color(red).child("The swarm did not start:"))
            .child(
                div()
                    .id("new-swarm-why")
                    .max_h(ui.px(REASON))
                    .overflow_y_scroll()
                    .text_color(text)
                    .child(why.to_owned()),
            )
    }
}

impl Render for NewSwarmView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = UiFont::get(cx);
        let viewport = window.viewport_size();
        let (room_x, room_y) = (f32::from(viewport.width), f32::from(viewport.height));
        let margin = ui.scale(MARGIN);
        let width = ui.scale(WIDTH).min(room_x - 2.0 * margin).max(0.0);
        let top = (room_y * TOP).round();
        let tallest = (room_y - top - margin).max(ui.scale(160.0));
        let (text, bright, dim, accent) = (
            self.fg(|t| t.agents_text),
            self.fg(|t| t.bright),
            self.fg(|t| t.agents_dim),
            self.fg(|t| t.agents_accent),
        );
        let field = hsla(self.theme.bg(|t| t.agents_bg), 1.0);
        let focused = self.topic.focus_handle(cx).is_focused(window);
        let header = div()
            .flex()
            .items_center()
            .gap(ui.px(8.0))
            .child(footer_icon::sized(Icon::Swarm, bright, ui.scale(20.0)))
            .child(
                div()
                    .text_size(ui.px(18.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(bright)
                    .child("New swarm"),
            )
            .children(self.on_task().map(|task| self.chip(task, &ui)))
            .child(div().flex_1())
            .child(
                div()
                    .id("new-swarm-close")
                    .debug_selector(|| "new-swarm-close".into())
                    .size(ui.px(28.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(ui.px(7.0))
                    .cursor_pointer()
                    .hover(move |close| close.bg(text.opacity(0.08)))
                    .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(NewSwarmEvent::Close)))
                    .child(footer_icon::icon(Icon::Close, dim, ui.scale(1.0))),
            );
        let handle = self.topic.focus_handle(cx);
        let topic = div()
            .child(self.label("What should they work out?", "", &ui))
            .child(
                div()
                    .h(ui.px(FIELD))
                    .rounded(ui.px(12.0))
                    .border_1()
                    .border_color(if focused { accent } else { text.opacity(0.14) })
                    .bg(field)
                    .cursor_text()
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        window.focus(&handle, cx)
                    })
                    .child(
                        div()
                            .id("new-swarm-topic")
                            .debug_selector(|| "new-swarm-topic".into())
                            .track_scroll(&self.scroll)
                            .size_full()
                            .overflow_y_scroll()
                            .px(ui.px(13.0))
                            .py(ui.px(10.0))
                            .text_size(ui.px(14.5))
                            .line_height(ui.px(LINE))
                            .child(self.topic.clone()),
                    ),
            );
        let kinds: Vec<_> = swarm::KINDS
            .into_iter()
            .map(|kind| self.who(kind, &ui, cx))
            .collect();
        let who = div()
            .child(self.label("Who takes part", "· pick 2 to 4", &ui))
            .child(div().flex().gap(ui.px(8.0)).children(kinds));
        let home = std::env::var("HOME").ok();
        let folder = crate::card::tilde(&self.cwd, home.as_deref());
        let folder = div()
            .child(self.label("Folder they read from", "", &ui))
            .child(
                div()
                    .id("new-swarm-folder")
                    .debug_selector(|| "new-swarm-folder".into())
                    .flex()
                    .items_center()
                    .gap(ui.px(9.0))
                    .px(ui.px(12.0))
                    .py(ui.px(9.0))
                    .rounded(ui.px(12.0))
                    .border_1()
                    .border_color(text.opacity(0.14))
                    .bg(field)
                    .text_color(bright)
                    .child(footer_icon::icon(Icon::Folder, dim, ui.scale(1.0)))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(folder),
                    )
                    .child(footer_icon::icon(Icon::Down, dim, ui.scale(1.0)))
                    .when(!self.starting, |row| {
                        row.cursor_pointer()
                            .hover(move |row| row.border_color(text.opacity(0.3)))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.browse(cx)))
                    }),
            );
        let limits = div()
            .child(self.label("How long they talk", "", &ui))
            .child(
                div()
                    .flex()
                    .gap(ui.px(8.0))
                    .child(self.limit(Limit::Turns, &ui, cx))
                    .child(self.limit(Limit::Minutes, &ui, cx)),
            );
        let can = self.can_start(cx);
        let words = match self.starting {
            // The leader comes with them.
            true => format!("Opening {} agents…", self.with.len() + 1),
            false => "Start swarm".to_owned(),
        };
        let start = div()
            .id("new-swarm-start")
            .debug_selector(|| "new-swarm-start".into())
            .flex_shrink_0()
            .h(ui.px(32.0))
            .px(ui.px(14.0))
            .flex()
            .items_center()
            .rounded(ui.px(9.0))
            .bg(accent)
            .text_color(field)
            .font_weight(FontWeight::SEMIBOLD)
            .whitespace_nowrap()
            .child(words)
            .map(|start| match can {
                true => start
                    .cursor_pointer()
                    .hover(|start| start.opacity(0.9))
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.start(&menu::CreateAgent, window, cx)
                    })),
                false => start.opacity(OFF),
            });
        let note = "A Lead (Claude Code) joins to run it, and wraps up when time is out. \
                    They’re asked not to change any files, but nothing stops them.";
        let foot = div()
            .flex()
            .items_center()
            .gap(ui.px(16.0))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .text_size(ui.px(12.5))
                    .line_height(ui.px(18.0))
                    .text_color(dim)
                    .child(note),
            )
            .child(start);
        let failure = self.failure.as_ref().map(|why| self.failure(why, &ui));
        let panel = div()
            .id("new-swarm")
            .debug_selector(|| "new-swarm".into())
            .w(px(width))
            .max_h(px(tallest))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(ui.px(16.0))
            .px(ui.px(24.0))
            .pt(ui.px(20.0))
            .pb(ui.px(18.0))
            .rounded(ui.px(18.0))
            .border_1()
            .border_color(self.fg(|t| t.agents_rule))
            .bg(popover::ground(&self.theme))
            .shadow(vec![BoxShadow {
                color: gpui::black().opacity(self.theme.shade(0.5)),
                offset: point(px(0.0), ui.px(20.0)),
                blur_radius: ui.px(50.0),
                spread_radius: px(0.0),
                inset: false,
            }])
            .text_size(ui.px(14.0))
            .text_color(text)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(header)
            .child(topic)
            .child(who)
            .child(folder)
            .child(limits)
            .children(failure)
            .child(foot);
        hold_main_window(
            div()
                .key_context(CONTEXT)
                .on_action(cx.listener(Self::start))
                .on_action(cx.listener(Self::cancel))
                .on_action(
                    cx.listener(|_, _: &menu::CloseWindow, _, cx| cx.emit(NewSwarmEvent::Close)),
                ),
        )
        .absolute()
        .inset_0()
        .occlude()
        .bg(gpui::black().opacity(self.theme.shade(0.5)))
        .pt(px(top))
        .flex()
        .justify_center()
        .items_start()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|_, _: &MouseDownEvent, _, cx| cx.emit(NewSwarmEvent::Close)),
        )
        .child(div().relative().top(px(self.rise)).child(panel))
        // It dims the whole window, the Browser's page and all.
        .child(crate::browser::cover())
    }
}
