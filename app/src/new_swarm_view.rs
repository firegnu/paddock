//! The dialog that starts a swarm (DESIGN §13 P5-265): over the dimmed window, what they should
//! work out, who takes part and the folder they read from. Who is a line for each setup: a kind, its
//! model and effort, and how many of it, with one more for the leader (P5-275, `swarm_roster.rs`).
//! Start (⌘↩) opens the agents in the
//! background, which takes a while: the dialog can be closed meanwhile, and the table opens once
//! they are there. One that could not be started keeps everything typed and chosen, with ranch's
//! reason. How often each may speak and how long they talk are Settings' own, to be changed for this
//! one only (P5-267). Opened from a card on the board it is on that task (P5-266): the topic and
//! the folder filled in, the task's id beside its title for as long as the folder is in the task's
//! repository. One a controller set up is filled in from that (P5-277), with who suggested it and
//! why over the rest, and can be refused; once the controller has another for it, what is here stays
//! and the other is offered. More of them than one table holds are split into groups, which ranch
//! works out and the dialog shows (P5-279).
use crate::{
    activity, card,
    fonts::UiFont,
    footer_icon::{self, Icon},
    kind_icon, menu, models,
    new_agent_view::hold_main_window,
    popover::{self, Hang},
    right_panel::Tip,
    swarm::{self, Limits, Plan, Start},
    swarm_groups,
    swarm_roster::{self, Choice, Defaults, Listed, Offer, Roster, Row},
    swarm_suggest::Suggestion,
    text_input::{self, Changed, TextInput},
    theme::Theme,
    view::hsla,
};
use gpui::{
    AnyElement, App, Bounds, BoxShadow, ClickEvent, Context, Div, Entity, EventEmitter,
    FocusHandle, Focusable, Font, FontWeight, Hsla, MouseButton, MouseDownEvent, PathPromptOptions,
    Pixels, Render, ScrollHandle, SharedString, Stateful, Subscription, Window, canvas, div, point,
    prelude::*, px,
};
use std::{
    cell::RefCell, collections::HashMap, ops::RangeInclusive, path::PathBuf, rc::Rc,
    sync::atomic::AtomicBool, time::Duration,
};

/// The key context of the dialog: ⌘↩ starts, Esc closes.
pub const CONTEXT: &str = "PaddockNewSwarm";
/// That of the field a model is found or typed in: ↩ takes it.
pub const MODEL: &str = "PaddockNewSwarmModel";

/// Sizes, in points at the base interface size.
const WIDTH: f32 = 680.0;
const MARGIN: f32 = 16.0;
/// The dialog's top edge, as a share of the window's height.
const TOP: f32 = 0.18;
/// The topic's lines, and how tall its field is.
const LINE: f32 = 23.0;
const FIELD: f32 = 104.0;
/// A line of who takes part: how tall it is, and its columns but for the model's, which has the
/// rest.
const ROW: f32 = 40.0;
const NAME: f32 = 88.0;
const EFFORT: f32 = 138.0;
const COUNT: f32 = 90.0;
const REMOVE: f32 = 24.0;
/// The menus of a line, and the tallest the models get before they scroll.
const MODELS: f32 = 270.0;
const EFFORTS: f32 = 170.0;
const ADD: f32 = 190.0;
const TALLEST: f32 = 262.0;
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
    /// The suggestion is not needed.
    Decline,
    /// The newer suggestion is to take the place of what is here.
    UseNewer,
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

/// Whose model and effort: those of a line, or the leader's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Who {
    Row(usize),
    Leader,
}

impl Who {
    /// What its controls are called by: two lines may be of one kind.
    fn key(self) -> String {
        match self {
            Who::Row(at) => format!("new-swarm-row-{at}"),
            Who::Leader => "new-swarm-lead".into(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Menu {
    Model(Who),
    Effort(Who),
    Add,
}

/// What the user can change: the topic, who takes part, the folder and how long.
type Filled = (String, Roster, String, Limits);

/// How long those chosen stay as they are before ranch is asked how it would split them.
const PLANNING: Duration = Duration::from_millis(200);

/// What ranch said of how it would split them.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Planned {
    Asking,
    There(Plan),
    Failed(String),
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
    roster: Roster,
    /// What can be chosen in it, and what is used where nothing is.
    offer: Offer,
    defaults: Defaults,
    /// How those chosen would be split, with whom that was asked of; none for one table. And the
    /// last answer there was, which shows until the next.
    planned: Option<(Roster, Planned)>,
    plan: Option<Plan>,
    open: Option<Menu>,
    /// Where what opens a menu was last drawn.
    spots: Rc<RefCell<HashMap<Menu, Bounds<Pixels>>>>,
    /// The model to find, or its name.
    model: Entity<TextInput>,
    /// The folder they read from.
    cwd: String,
    /// How long it may go on, and what Settings had when it was last opened.
    limits: Limits,
    usual: Limits,
    starting: bool,
    /// It did: nothing more is to be done here.
    started: bool,
    failure: Option<String>,
    /// The suggestion it was filled in from, and the one offered in place of what is here.
    from: Option<Suggestion>,
    newer: Option<Suggestion>,
    /// As it was filled in, to tell whether the user changed anything.
    first: Filled,
    rise: f32,
    _typing: [Subscription; 2],
    _planning: Subscription,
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
        let first = (words.clone(), Roster::default(), cwd.clone(), limits);
        let topic = cx.new(|cx| TextInput::new(words, "", colors, cx).wrapping(true));
        let typing = cx.subscribe(&topic, |this, topic, _: &Changed, cx| {
            if topic.read(cx).at_end() {
                this.scroll.scroll_to_bottom();
            }
            this.failure = None;
            cx.notify();
        });
        let model = cx.new(|cx| TextInput::new("", "", colors, cx));
        let finding = cx.observe(&model, |_, _, cx| cx.notify());
        let this = NewSwarmView {
            theme,
            mono,
            task,
            inside: true,
            topic,
            scroll: ScrollHandle::new(),
            roster: Roster::default(),
            offer: Offer::default(),
            defaults: Defaults::default(),
            planned: None,
            plan: None,
            open: None,
            spots: Rc::default(),
            model,
            cwd,
            limits,
            usual: limits,
            starting: false,
            started: false,
            failure: None,
            from: None,
            newer: None,
            first,
            rise: 0.0,
            _typing: [typing, finding],
            _planning: cx.observe_self(Self::replan),
        };
        this.look(cx);
        this
    }

    /// Filled in as `one` has it, the rest as Settings has it.
    pub fn suggested(
        theme: Rc<Theme>,
        mono: Font,
        one: Suggestion,
        usual: Limits,
        cx: &mut Context<Self>,
    ) -> Self {
        let on = one.asked.task.clone().zip(one.repo.clone());
        let task = on.map(|(id, repo)| Task {
            id,
            title: one.name(),
            repo,
            file: String::new(),
        });
        let cwd = one.asked.cwd.clone().unwrap_or_default();
        let mut this = Self::new(theme, mono, task, cwd, usual, cx);
        let words = one.asked.topic.trim().to_owned();
        this.topic.update(cx, |topic, cx| topic.set_text(words, cx));
        (this.roster, this.limits) = (one.asked.roster(), one.asked.limits(usual));
        this.from = Some(one);
        this.first = this.filled_in(cx);
        this
    }

    fn filled_in(&self, cx: &App) -> Filled {
        let topic = self.topic.read(cx).text().to_owned();
        (topic, self.roster.clone(), self.cwd.clone(), self.limits)
    }

    /// Whether the user changed anything in it, or it is starting: nothing takes its place then.
    pub fn changed(&self, cx: &App) -> bool {
        self.starting || self.filled_in(cx) != self.first
    }

    /// Does `change` for paddock: what the user changed is told from it still.
    fn by_itself(
        &mut self,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Self, &mut Context<Self>),
    ) {
        let changed = self.changed(cx);
        change(self, cx);
        if !changed {
            self.first = self.filled_in(cx);
        }
    }

    /// The suggestion it was filled in from.
    pub fn from(&self) -> Option<&Suggestion> {
        self.from.as_ref()
    }

    /// The suggestion that is decided with it: the newer one if there is one.
    pub fn stands_for(&self) -> Option<&str> {
        let one = self.newer.as_ref().or(self.from.as_ref());
        one.map(|one| one.id.as_str())
    }

    /// Offers `newer` in place of what is here, or nothing any more.
    pub fn offer(&mut self, newer: Option<Suggestion>, cx: &mut Context<Self>) {
        if self.newer != newer {
            self.newer = newer;
            cx.notify();
        }
    }

    pub fn task(&self) -> Option<&Task> {
        self.task.as_ref()
    }

    pub fn starting(&self) -> bool {
        self.starting
    }

    /// Finds out what can be chosen now and what each uses by itself: each time it is opened.
    fn look(&self, cx: &mut Context<Self>) {
        let read = cx.background_spawn(async {
            let config = crate::config::Config::load(&crate::config::default_path());
            let lists = models::load(&config.unwrap_or_default().agent_models);
            let home = std::env::var_os("HOME").map(PathBuf::from);
            (lists, home.map(|home| Defaults::read(&home)))
        });
        let kinds = cx.background_spawn(async {
            swarm_roster::kinds(swarm::PROGRAM, &AtomicBool::new(false))
        });
        cx.spawn(async move |this, cx| {
            let (lists, defaults) = read.await;
            let _ = this.update(cx, |this, cx| {
                this.offer.take_lists(&lists);
                this.defaults = defaults.unwrap_or_default();
                cx.notify();
            });
            let kinds = kinds.await;
            let _ = this.update(cx, |this, cx| {
                this.offer.take_kinds(kinds);
                if this.from.is_some() && !this.starting {
                    this.by_itself(cx, |this, _| this.offer.fit(&mut this.roster));
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Asks ranch how it would split those chosen now, when that is not known and they are too many
    /// for one table.
    fn replan(&mut self, cx: &mut Context<Self>) {
        if self.starting || self.started {
            return;
        }
        if !self.offer.splits(self.roster.count()) {
            (self.planned, self.plan) = (None, None);
            return;
        }
        if (self.planned.as_ref()).is_some_and(|(of, _)| *of == self.roster) {
            return;
        }
        let of = self.roster.clone();
        self.planned = Some((of.clone(), Planned::Asking));
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PLANNING).await;
            let still = |this: &Self| this.planned.as_ref().is_some_and(|(now, _)| *now == of);
            if !this.read_with(cx, |this, _| still(this)).unwrap_or(false) {
                return;
            }
            let (rows, leader) = (of.rows.clone(), of.leader.clone());
            let plan = cx.background_spawn(async move {
                swarm::plan(swarm::PROGRAM, &rows, &leader, &AtomicBool::new(false))
            });
            let plan = plan.await;
            let _ = this.update(cx, |this, cx| {
                // Of others meanwhile.
                if !still(this) {
                    return;
                }
                let said = match plan {
                    Ok(plan) => {
                        this.plan = Some(plan.clone());
                        Planned::There(plan)
                    }
                    Err(refusal) => {
                        this.plan = None;
                        Planned::Failed(refusal.message)
                    }
                };
                this.planned = Some((of.clone(), said));
                cx.notify();
            });
        })
        .detach();
    }

    /// Asks ranch for the models of `kind`, unless they are known or being asked for. Nothing
    /// waits for it: a name can be typed meanwhile, and when it fails.
    fn ask_models(&mut self, kind: &str, cx: &mut Context<Self>) {
        if !self.offer.to_ask(kind) {
            return;
        }
        self.offer.set_models(kind, Listed::Asking);
        let kind = kind.to_owned();
        let asked = kind.clone();
        let models = cx.background_spawn(async move {
            swarm_roster::models(swarm::PROGRAM, &asked, &AtomicBool::new(false))
        });
        cx.spawn(async move |this, cx| {
            let models = models.await;
            let _ = this.update(cx, |this, cx| {
                let listed = match models {
                    Ok(models) => Listed::There(models),
                    Err(refusal) => Listed::Failed(refusal.message),
                };
                this.offer.set_models(&kind, listed);
                // Of a model typed meanwhile more is known now.
                for row in this.roster.rows.iter_mut().filter(|row| row.kind == kind) {
                    this.offer.settle(&kind, &mut row.choice);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Drawn `rise` points below its place, as it comes in over the window (P5-148a).
    pub fn set_rise(&mut self, rise: f32) {
        self.rise = rise;
    }

    pub fn restyle(&mut self, theme: Rc<Theme>, mono: Font, cx: &mut Context<Self>) {
        self.mono = mono;
        let colors = colors(&theme);
        for input in [&self.topic, &self.model] {
            input.update(cx, |input, cx| input.set_colors(colors, cx));
        }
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
            self.by_itself(cx, |this, cx| {
                this.topic.update(cx, |topic, cx| topic.set_text(words, cx));
            });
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
    /// something already, or is on a task; numbers not changed here follow Settings even then. Who
    /// takes part is kept or not as the numbers are.
    pub fn reopen(&mut self, cwd: String, usual: Limits, cx: &mut Context<Self>) {
        // A suggestion is as it came until the user changes it, whatever could not be shown before.
        if let Some(one) = self.from.as_ref().filter(|_| !self.changed(cx)) {
            (self.roster, self.limits) = (one.asked.roster(), one.asked.limits(usual));
            self.first = self.filled_in(cx);
        }
        if !self.starting && self.from.is_none() {
            self.by_itself(cx, |this, cx| {
                let empty = this.task.is_none() && this.topic.read(cx).text().is_empty();
                if empty {
                    this.cwd = cwd;
                    this.roster = Roster::default();
                }
                if empty || this.limits == this.usual {
                    this.limits = usual;
                }
                this.usual = usual;
            });
        }
        self.open = None;
        self.look(cx);
        cx.notify();
    }

    fn fg(&self, pick: Pick) -> Hsla {
        hsla(self.theme.fg(pick), 1.0)
    }

    fn can_start(&self, cx: &App) -> bool {
        !self.starting
            && !self.started
            && self.enough()
            && !self.topic.read(cx).text().trim().is_empty()
    }

    /// Whether as many take part as ranch takes.
    fn enough(&self) -> bool {
        let (least, most) = self.offer.range();
        (least..=most).contains(&self.roster.count())
    }

    /// Whether ranch takes one more.
    fn room(&self) -> bool {
        !self.starting && self.roster.count() < self.offer.range().1
    }

    fn start(&mut self, _: &menu::CreateAgent, window: &mut Window, cx: &mut Context<Self>) {
        // A name half typed is part of it: taken first, to be seen.
        if let Some(Menu::Model(who)) = self.open {
            return self.take_typed(who, window, cx);
        }
        self.shut(window, cx);
        if !self.can_start(cx) {
            return;
        }
        (self.starting, self.failure) = (true, None);
        cx.notify();
        let start = Start {
            topic: self.topic.read(cx).text().to_owned(),
            with: self.roster.rows.clone(),
            cwd: self.cwd.clone(),
            limits: self.limits,
        };
        let on = self.on_task().map(|task| task.id.clone());
        let noted = on.is_some();
        let leader = self.roster.leader.clone();
        let count = self.roster.count();
        let from = self.from.as_ref();
        let advisor = from.filter(|_| self.offer.takes_advisor(count));
        let advisor = advisor.map(|one| one.by.name.clone());
        // One that knows its kinds knows the command: what it refuses then is the roster.
        let known = self.offer.known();
        let task = cx.background_spawn(async move {
            let never = AtomicBool::new(false);
            let (on, advisor) = (on.as_deref(), advisor.as_deref());
            swarm::start_on(swarm::PROGRAM, &start, &leader, on, advisor, &never)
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
                        let why = match refusal.no_swarm() && !known {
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

    /// Esc: an open menu first.
    fn cancel(&mut self, _: &menu::Cancel, window: &mut Window, cx: &mut Context<Self>) {
        if !self.shut(window, cx) {
            cx.emit(NewSwarmEvent::Close);
        }
    }

    /// Closes the menu, the keyboard back at the topic; whether one was open.
    fn shut(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let was = self.open.take();
        if was.is_some() {
            window.focus(&self.topic.focus_handle(cx), cx);
            cx.notify();
        }
        was.is_some()
    }

    fn show(&mut self, menu: Menu, window: &mut Window, cx: &mut Context<Self>) {
        self.open = Some(menu);
        if let Menu::Model(who) = menu {
            let kind = self.kind(who).to_owned();
            self.ask_models(&kind, cx);
            let some =
                matches!(self.offer.listed(&kind), Some(Listed::There(all)) if !all.is_empty());
            self.model.update(cx, |model, cx| {
                model.set_text("", cx);
                let hint = if some {
                    "Find or type a model"
                } else {
                    "Type a model"
                };
                model.set_placeholder(hint, cx);
            });
            window.focus(&self.model.focus_handle(cx), cx);
        }
        cx.notify();
    }

    fn kind(&self, who: Who) -> &str {
        match who {
            Who::Row(at) => &self.roster.rows[at].kind,
            Who::Leader => "claude",
        }
    }

    fn choice(&self, who: Who) -> &Choice {
        match who {
            Who::Row(at) => &self.roster.rows[at].choice,
            Who::Leader => &self.roster.leader,
        }
    }

    fn set_model(
        &mut self,
        who: Who,
        model: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let kind = self.kind(who).to_owned();
        let choice = match who {
            Who::Row(at) => &mut self.roster.rows[at].choice,
            Who::Leader => &mut self.roster.leader,
        };
        self.offer.set_model(&kind, choice, model);
        self.failure = None;
        self.shut(window, cx);
    }

    fn set_effort(
        &mut self,
        who: Who,
        effort: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match who {
            Who::Row(at) => self.roster.rows[at].choice.effort = effort,
            Who::Leader => self.roster.leader.effort = effort,
        }
        self.failure = None;
        self.shut(window, cx);
    }

    /// The name in the field as it was typed, whether or not it is in a list; nothing typed leaves
    /// the model as it is.
    fn take_typed(&mut self, who: Who, window: &mut Window, cx: &mut Context<Self>) {
        if self.model.read(cx).composing() {
            return;
        }
        let typed = self.model.read(cx).text().trim().to_owned();
        match typed.is_empty() {
            true => drop(self.shut(window, cx)),
            false => self.set_model(who, Some(typed), window, cx),
        }
    }

    fn confirm(&mut self, _: &menu::OpenSelected, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Menu::Model(who)) = self.open {
            self.take_typed(who, window, cx);
        }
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

    fn label(&self, words: &'static str, ui: &UiFont) -> Div {
        div()
            .flex()
            .gap(ui.px(4.0))
            .mb(ui.px(6.0))
            .text_size(ui.px(12.5))
            .line_height(ui.px(17.0))
            .text_color(self.fg(|t| t.agents_dim))
            .child(words)
    }

    /// How many take part, and how many can.
    fn total(&self) -> (String, bool) {
        let (least, most) = self.offer.range();
        let count = self.roster.count();
        let agents = if count == 1 { "agent" } else { "agents" };
        let words = match count {
            _ if count < least => format!("· pick at least {least}"),
            _ if count > most => format!("· {count} agents, {most} at most"),
            _ if count == most => format!("· {count} agents, the most there can be"),
            // Not known yet.
            _ if !self.offer.known() && self.offer.refused().is_none() => {
                format!("· {count} {agents}")
            }
            _ => format!("· {count} {agents}, up to {most}"),
        };
        (words, self.enough())
    }

    /// How they would be split into groups: who is in each and how many that opens in all. Without
    /// an answer why there is none; they can be started all the same.
    fn groups(&self, ui: &UiFont) -> Option<Div> {
        let (_, said) = self.planned.as_ref()?;
        let (text, dim) = (self.fg(|t| t.agents_text), self.fg(|t| t.agents_dim));
        let bright = self.fg(|t| t.bright);
        let small = || div().text_size(ui.px(12.5)).line_height(ui.px(18.0));
        let frame = div()
            .mt(ui.px(8.0))
            .px(ui.px(14.0))
            .py(ui.px(11.0))
            .rounded(ui.px(12.0))
            .border_1()
            .border_color(text.opacity(0.14))
            .flex()
            .flex_col()
            .gap(ui.px(9.0));
        if let Planned::Failed(why) = said {
            let words = "They split into groups. ranch can’t say which now; you can still start.";
            return Some(
                frame
                    .debug_selector(|| "new-swarm-unplanned".into())
                    .child(small().text_color(text).child(words))
                    .child(small().text_color(dim).child(why.clone())),
            );
        }
        let Some(plan) = &self.plan else {
            let words = small().text_color(dim).child("Working out the groups…");
            return Some(frame.child(words));
        };
        let groups = plan.groups.iter().enumerate().map(|(at, group)| {
            let mut kinds: Vec<(&str, usize)> = Vec::new();
            for id in group {
                let kind = swarm::kind(id);
                match kinds.iter_mut().find(|(of, _)| *of == kind) {
                    Some((_, count)) => *count += 1,
                    None => kinds.push((kind, 1)),
                }
            }
            let kinds = kinds.into_iter().map(|(kind, count)| {
                let color = self.fg(card::brand(kind).color);
                let icon = kind_icon::of(kind).map(|icon| icon.render(ui.px(15.0), color));
                let other = icon.is_none().then(|| small().child(kind.to_owned()));
                div()
                    .flex()
                    .items_center()
                    .gap(ui.px(2.0))
                    .children(icon)
                    .children(other)
                    .when(count > 1, |kind| {
                        kind.child(small().text_color(dim).child(count.to_string()))
                    })
            });
            div()
                .debug_selector(move || format!("new-swarm-group-{}", at + 1))
                .w(gpui::relative(1.0 / 3.0))
                .pr(ui.px(6.0))
                .flex()
                .items_center()
                .gap(ui.px(7.0))
                .child(
                    div()
                        .flex_shrink_0()
                        .min_w(ui.px(12.0))
                        .text_size(ui.px(12.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(bright)
                        .child((at + 1).to_string()),
                )
                .children(kinds)
        });
        let title = div()
            .flex()
            .justify_between()
            .text_size(ui.px(13.0))
            .line_height(ui.px(19.0))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(bright)
                    .child(format!("They split into {} groups", plan.groups.len())),
            )
            .child(
                div()
                    .text_color(dim)
                    .child(format!("{} agents open in all", plan.agents)),
            );
        let note = format!(
            "Each group has its own lead and talks for up to {} minutes. Then the leads meet for \
             up to {} and write one conclusion.",
            self.limits.minutes,
            swarm_groups::MEETING,
        );
        Some(
            frame
                .debug_selector(|| "new-swarm-groups".into())
                // What was so before the last change, until ranch says how it is now.
                .when(*said == Planned::Asking, |frame| frame.opacity(0.55))
                .child(title)
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_y(ui.px(6.0))
                        .children(groups.collect::<Vec<_>>()),
                )
                .child(small().text_color(dim).child(note)),
        )
    }

    /// Why only the kinds can be chosen.
    fn limited(&self, ui: &UiFont) -> Option<Div> {
        let refusal = self.offer.refused()?;
        let words = match refusal.no_swarm() {
            true => "Update ranch to choose models, efforts and how many of each.".to_owned(),
            false => format!(
                "Models, efforts and how many of each can’t be chosen now.\n{}",
                refusal.message
            ),
        };
        let accent = self.fg(|t| t.agents_accent);
        let notice = div()
            .debug_selector(|| "new-swarm-limited".into())
            .mt(ui.px(8.0))
            .px(ui.px(12.0))
            .py(ui.px(9.0))
            .rounded(ui.px(12.0))
            .bg(accent.opacity(0.09))
            .text_size(ui.px(12.5))
            .line_height(ui.px(18.0));
        Some(notice.child(words))
    }

    /// An empty layer over its parent that notes where the parent is drawn, for `menu` to hang
    /// from; an open one follows when it moves.
    fn spot(&self, menu: Menu) -> impl IntoElement + use<> {
        let spots = self.spots.clone();
        let open = self.open == Some(menu);
        canvas(
            move |bounds, window, _| {
                let moved = spots.borrow_mut().insert(menu, bounds) != Some(bounds);
                if moved && open {
                    window.request_animation_frame();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }

    /// The name of a line: its kind, or the leader's.
    fn name(&self, kind: &str, name: String, ui: &UiFont) -> Div {
        let color = self.fg(card::brand(kind).color);
        div()
            .flex_shrink_0()
            .w(ui.px(NAME))
            .flex()
            .items_center()
            .gap(ui.px(9.0))
            .text_color(self.fg(|t| t.bright))
            .font_weight(FontWeight::MEDIUM)
            .whitespace_nowrap()
            .child(
                div()
                    .w(ui.px(18.0))
                    .flex()
                    .justify_center()
                    .children(kind_icon::of(kind).map(|icon| icon.render(ui.px(18.0), color))),
            )
            .child(name)
    }

    /// What is used where nothing is chosen, as far as it is known, and whether it is.
    fn usual(&self, who: Who, effort: bool) -> (String, bool) {
        let kind = self.kind(who);
        match effort {
            false => match self.defaults.model(kind) {
                Some(model) => (format!("Default ({model})"), true),
                None => ("Default model".into(), false),
            },
            true => match self.defaults.effort(kind) {
                Some(effort) => (format!("Default ({effort})"), true),
                None => ("Default".into(), false),
            },
        }
    }

    /// The model or the effort of `who`: what is chosen, or what is used otherwise; a click shows
    /// what there is.
    fn picker(&self, who: Who, effort: bool, ui: &UiFont, cx: &mut Context<Self>) -> Div {
        let (text, dimmer) = (self.fg(|t| t.agents_text), self.fg(|t| t.agents_dimmer));
        let choice = self.choice(who);
        let (menu, part) = match effort {
            true => (Menu::Effort(who), "effort"),
            false => (Menu::Model(who), "model"),
        };
        let id = format!("{}-{part}", who.key());
        let selector = id.clone();
        let chosen = if effort {
            &choice.effort
        } else {
            &choice.model
        };
        let (usual, known) = self.usual(who, effort);
        let field = div()
            .id(SharedString::from(id))
            .debug_selector(move || selector)
            .relative()
            .w_full()
            .h(ui.px(30.0))
            .px(ui.px(8.0))
            .rounded(ui.px(8.0))
            .flex()
            .items_center()
            .gap(ui.px(6.0));
        let none = effort
            && self.offer.known()
            && (self.offer.efforts(self.kind(who), choice.model.as_deref())).is_empty();
        let (field, tip) = if none {
            let whose = choice.model.as_deref().unwrap_or(self.kind(who));
            let field = field.text_color(dimmer).child("–");
            (field, format!("{whose} has no effort to choose"))
        } else {
            let tip = match chosen {
                Some(chosen) => chosen.clone(),
                None if known => usual.clone(),
                None => "Whatever it is set to use itself".into(),
            };
            let field = field
                .text_color(match chosen {
                    Some(_) => self.fg(|t| t.bright),
                    None => self.fg(|t| t.agents_dim),
                })
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(chosen.clone().unwrap_or(usual)),
                )
                .child(footer_icon::sized(Icon::Down, dimmer, ui.scale(13.0)))
                .child(self.spot(menu))
                .when(self.open == Some(menu), |field| {
                    field.bg(text.opacity(0.08))
                })
                .when(!self.starting && self.offer.known(), |field| {
                    field
                        .cursor_pointer()
                        .hover(move |field| field.bg(text.opacity(0.08)))
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.show(menu, window, cx)
                        }))
                });
            (field, tip)
        };
        let tip = Tip::new(tip, &self.theme, ui);
        let field = field.when(self.open.is_none(), |field| {
            field.tooltip(move |_, cx| cx.new(|_| tip.clone()).into())
        });
        match effort {
            true => div().flex_shrink_0().w(ui.px(EFFORT)).child(field),
            false => div().flex_1().min_w(px(0.0)).child(field),
        }
    }

    /// A line of who takes part.
    fn row(&self, at: usize, row: &Row, ui: &UiFont, cx: &mut Context<Self>) -> Div {
        let (text, dimmer) = (self.fg(|t| t.agents_text), self.fg(|t| t.agents_dimmer));
        let who = Who::Row(at);
        let key = who.key();
        let remove = format!("{key}-remove");
        let selector = remove.clone();
        let limited = self.offer.refused().is_some();
        let count = row.count;
        let fewer = self.step(
            format!("{key}-less"),
            Icon::Minus,
            28.0,
            !self.starting && count > 1,
            ui,
            cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.roster.rows[at].count -= 1;
                this.failure = None;
                cx.notify();
            }),
        );
        let more = self.step(
            format!("{key}-more"),
            Icon::Plus,
            28.0,
            self.offer.known() && self.room(),
            ui,
            cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.roster.rows[at].count += 1;
                this.failure = None;
                cx.notify();
            }),
        );
        let stepper = div()
            .flex_shrink_0()
            .w(ui.px(COUNT))
            .h(ui.px(28.0))
            .flex()
            .items_center()
            .rounded(ui.px(8.0))
            .bg(text.opacity(0.075))
            .child(fewer)
            .child(
                div()
                    .flex_1()
                    .flex()
                    .justify_center()
                    .text_color(self.fg(|t| t.bright))
                    .child(count.to_string()),
            )
            .child(more);
        let tip = Tip::new("Remove", &self.theme, ui);
        self.line(ui)
            .child(self.name(&row.kind, row.kind.clone(), ui))
            .map(|line| match limited {
                true => line.child(
                    div()
                        .flex_1()
                        .px(ui.px(8.0))
                        .text_color(self.fg(|t| t.agents_dim))
                        .child("Default model"),
                ),
                false => line
                    .child(self.picker(who, false, ui, cx))
                    .child(self.picker(who, true, ui, cx))
                    .child(stepper),
            })
            .child(
                div()
                    .id(SharedString::from(remove))
                    .debug_selector(move || selector)
                    .flex_shrink_0()
                    .size(ui.px(REMOVE))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(ui.px(6.0))
                    .text_color(dimmer)
                    .child(footer_icon::as_text(Icon::Close, ui.scale(13.0)))
                    .map(|button| match self.starting {
                        true => button.opacity(OFF),
                        false => button
                            .cursor_pointer()
                            .hover(move |button| button.bg(text.opacity(0.08)).text_color(text))
                            .tooltip(move |_, cx| cx.new(|_| tip.clone()).into())
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.roster.rows.remove(at);
                                this.failure = None;
                                cx.notify();
                            })),
                    }),
            )
    }

    fn line(&self, ui: &UiFont) -> Div {
        div()
            .min_h(ui.px(ROW))
            .flex()
            .items_center()
            .gap(ui.px(3.0))
            .pl(ui.px(12.0))
            .pr(ui.px(6.0))
            .py(ui.px(4.0))
    }

    /// Who takes part, a line each, with what adds one more; under them the leader.
    fn who(&self, ui: &UiFont, cx: &mut Context<Self>) -> Div {
        let text = self.fg(|t| t.agents_text);
        let dim = self.fg(|t| t.agents_dim);
        let edge = text.opacity(0.14);
        let field = hsla(self.theme.bg(|t| t.agents_bg), 1.0);
        let frame = || {
            div()
                .rounded(ui.px(12.0))
                .border_1()
                .border_color(edge)
                .bg(field)
        };
        let can = self.room() && !self.offer.free(&self.roster.rows).is_empty();
        let add = div()
            .id("new-swarm-add")
            .debug_selector(|| "new-swarm-add".into())
            .relative()
            .h(ui.px(30.0))
            .pl(ui.px(5.0))
            .pr(ui.px(8.0))
            .flex()
            .items_center()
            .gap(ui.px(8.0))
            .rounded(ui.px(8.0))
            .text_color(dim)
            .child(footer_icon::as_text(Icon::Plus, ui.scale(15.0)))
            .child("Add agents")
            .child(self.spot(Menu::Add))
            .when(self.open == Some(Menu::Add), |add| {
                add.bg(text.opacity(0.08))
            })
            .map(|add| match can {
                true => add
                    .cursor_pointer()
                    .hover(move |add| add.bg(text.opacity(0.08)).text_color(text))
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.show(Menu::Add, window, cx)
                    })),
                false => add.opacity(OFF),
            });
        let rows = self.roster.rows.iter().enumerate();
        let rows: Vec<Div> = rows
            .map(|(at, row)| {
                self.row(at, row, ui, cx)
                    .border_b_1()
                    .border_color(text.opacity(0.08))
            })
            .collect();
        // Each group has one, set up the same, and the one over them.
        let split = self.planned.is_some();
        let (name, runs) = match split {
            true => ("Leads", "run it"),
            false => ("Lead", "runs it"),
        };
        let leader = self.offer.refused().is_none().then(|| {
            let runs = div()
                .flex_shrink_0()
                .w(ui.px(COUNT + 3.0 + REMOVE))
                .pl(ui.px(4.0))
                .text_size(ui.px(12.5))
                .text_color(self.fg(|t| t.agents_dimmer))
                .child(runs);
            let line = self
                .line(ui)
                .child(self.name("claude", name.into(), ui))
                .child(self.picker(Who::Leader, false, ui, cx))
                .child(self.picker(Who::Leader, true, ui, cx))
                .child(runs);
            frame().mt(ui.px(8.0)).child(line)
        });
        let (total, enough) = self.total();
        let label = self.label("Who takes part", ui).child(
            div()
                .text_color(match enough {
                    true => self.fg(|t| t.agents_dimmer),
                    false => self.fg(|t| t.agents_yellow),
                })
                .child(total),
        );
        let add = div().flex().px(ui.px(8.0)).py(ui.px(5.0)).child(add);
        div()
            .child(label)
            .child(frame().children(rows).child(add))
            .children(leader)
            .children(self.groups(ui))
            .children(self.limited(ui))
    }

    /// A row of a menu: what it stands for, ticked when it is chosen.
    fn choose(
        &self,
        id: String,
        words: String,
        on: bool,
        ui: &UiFont,
        act: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let selector = id.clone();
        popover::text_row(
            &self.theme,
            ui,
            SharedString::from(id),
            words,
            popover::Tone::Plain,
        )
        .debug_selector(move || selector)
        .gap(ui.px(8.0))
        .when(on, |row| {
            let accent = self.fg(|t| t.agents_accent);
            row.text_color(accent)
                .child(popover::tick(&self.theme, ui, true))
        })
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| act(this, window, cx)))
        .into_any_element()
    }

    /// The models of `who`: a field to find one or to type any name, the default, and the list.
    fn model_rows(&self, who: Who, ui: &UiFont, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (text, dimmer) = (self.fg(|t| t.agents_text), self.fg(|t| t.agents_dimmer));
        let chosen = self.choice(who).model.as_deref();
        let typed = self.model.read(cx).text().trim().to_owned();
        let handle = self.model.focus_handle(cx);
        let field = div()
            .key_context(MODEL)
            .debug_selector(|| "new-swarm-model".into())
            .flex_shrink_0()
            .mb(ui.px(4.0))
            .px(ui.px(9.0))
            .py(ui.px(6.0))
            .rounded(ui.px(8.0))
            .border_1()
            .border_color(self.fg(|t| t.agents_accent))
            .bg(hsla(self.theme.bg(|t| t.agents_bg), 1.0))
            .line_height(ui.px(18.0))
            .cursor_text()
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                window.focus(&handle, cx)
            })
            .child(self.model.clone());
        let note = |words: String| {
            div()
                .px(ui.px(9.0))
                .py(ui.px(5.0))
                .whitespace_normal()
                .text_size(ui.px(12.5))
                .line_height(ui.px(18.0))
                .text_color(dimmer)
                .child(words)
                .into_any_element()
        };
        let mut rows = Vec::new();
        let listed = self.offer.listed(self.kind(who));
        let ids: Vec<&str> = match listed {
            Some(Listed::There(models)) => models.iter().map(|model| model.id.as_str()).collect(),
            _ => Vec::new(),
        };
        if typed.is_empty() {
            let (usual, _) = self.usual(who, false);
            let id = "new-swarm-pick-default".to_owned();
            rows.push(self.choose(
                id,
                usual,
                chosen.is_none(),
                ui,
                move |this, window, cx| this.set_model(who, None, window, cx),
                cx,
            ));
            // One typed before is not in the list.
            if let Some(own) = chosen.filter(|own| !ids.contains(own)) {
                let id = "new-swarm-pick-own".to_owned();
                let act = |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                    this.shut(window, cx);
                };
                rows.push(self.choose(id, own.to_owned(), true, ui, act, cx));
            }
        } else if !ids.contains(&typed.as_str()) {
            let words = format!("Use “{typed}”");
            rows.push(self.choose(
                "new-swarm-pick-typed".into(),
                words,
                false,
                ui,
                move |this, window, cx| this.take_typed(who, window, cx),
                cx,
            ));
        }
        let wanted = typed.to_lowercase();
        let found = ids.iter().filter(|id| id.to_lowercase().contains(&wanted));
        let found: Vec<AnyElement> = found
            .map(|id| {
                let model = (*id).to_owned();
                let on = chosen == Some(*id);
                self.choose(
                    format!("new-swarm-pick-{id}"),
                    model.clone(),
                    on,
                    ui,
                    move |this, window, cx| this.set_model(who, Some(model.clone()), window, cx),
                    cx,
                )
            })
            .collect();
        if !found.is_empty() && !rows.is_empty() {
            rows.push(popover::rule(&self.theme, ui).into_any_element());
        }
        rows.extend(found);
        match listed {
            Some(Listed::Asking) => rows.push(note("Looking for its models…".into())),
            Some(Listed::Failed(why)) => rows.push(
                div()
                    .debug_selector(|| "new-swarm-unlisted".into())
                    .child(note(format!(
                        "Its models can’t be listed. Type a name instead.\n{why}"
                    )))
                    .into_any_element(),
            ),
            _ => {}
        }
        let list = div()
            .id("new-swarm-models")
            .max_h(ui.px(TALLEST))
            .overflow_y_scroll()
            .text_color(text)
            .children(rows);
        vec![field.into_any_element(), list.into_any_element()]
    }

    /// What is open, hung under what opened it (over it when there is more room there), over a
    /// layer that closes it when clicked.
    fn menu(&self, menu: Menu, ui: &UiFont, window: &Window, cx: &mut Context<Self>) -> Div {
        let (width, rows) = match menu {
            Menu::Model(who) => (MODELS, self.model_rows(who, ui, cx)),
            Menu::Effort(who) => {
                let choice = self.choice(who);
                let (usual, _) = self.usual(who, true);
                let efforts = self.offer.efforts(self.kind(who), choice.model.as_deref());
                let default = self.choose(
                    "new-swarm-pick-default".into(),
                    usual,
                    choice.effort.is_none(),
                    ui,
                    move |this, window, cx| this.set_effort(who, None, window, cx),
                    cx,
                );
                let rule = popover::rule(&self.theme, ui).into_any_element();
                let efforts = efforts.into_iter().map(|effort| {
                    let own = effort.to_owned();
                    self.choose(
                        format!("new-swarm-pick-{effort}"),
                        own.clone(),
                        choice.effort.as_deref() == Some(effort),
                        ui,
                        move |this, window, cx| this.set_effort(who, Some(own.clone()), window, cx),
                        cx,
                    )
                });
                let efforts: Vec<AnyElement> = efforts.collect();
                let rows = [default, rule].into_iter().chain(efforts);
                (EFFORTS, rows.collect())
            }
            Menu::Add => {
                let kinds = self.offer.free(&self.roster.rows).into_iter();
                let rows = kinds.map(|kind| {
                    let color = self.fg(card::brand(kind).color);
                    let icon = kind_icon::of(kind).map(|icon| icon.render(ui.px(16.0), color));
                    let (id, own) = (format!("new-swarm-add-{kind}"), kind.to_owned());
                    let selector = id.clone();
                    popover::marked_row(
                        &self.theme,
                        ui,
                        SharedString::from(id),
                        div().w(ui.px(16.0)).children(icon),
                        own.clone(),
                        popover::Tone::Plain,
                    )
                    .debug_selector(move || selector)
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.roster.rows.push(Row::from(own.as_str()));
                        this.failure = None;
                        this.shut(window, cx);
                    }))
                    .into_any_element()
                });
                (ADD, rows.collect())
            }
        };
        let anchor = self.spots.borrow().get(&menu).copied().unwrap_or_default();
        let placed = popover::hang(
            anchor,
            ui.scale(width),
            Hang::BelowLeft,
            window.viewport_size(),
            ui.scale(1.0),
        );
        let panel = popover::panel(&self.theme, ui)
            .id("new-swarm-menu")
            .debug_selector(|| "new-swarm-menu".into())
            .absolute()
            .left(px(placed.left))
            .map(|panel| match (placed.top, placed.bottom) {
                (Some(top), _) => panel.top(px(top)),
                (None, Some(bottom)) => panel.bottom(px(bottom)),
                _ => panel,
            })
            .w(px(placed.width))
            .max_h(px(placed.max_height))
            .overflow_y_scroll()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .children(rows);
        let under = div()
            .id("new-swarm-menu-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.shut(window, cx);
                }),
            );
        div().absolute().inset_0().child(under).child(panel)
    }

    /// A − or + beside a number, `wide` points wide.
    fn step(
        &self,
        id: String,
        icon: Icon,
        wide: f32,
        can: bool,
        ui: &UiFont,
        act: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Stateful<Div> {
        let (text, dim) = (self.fg(|t| t.agents_text), self.fg(|t| t.agents_dim));
        div()
            .id(SharedString::from(id.clone()))
            .debug_selector(move || id)
            .flex_shrink_0()
            .w(ui.px(wide))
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
                    .on_click(act),
                false => button.opacity(OFF),
            })
    }

    /// One of the two numbers: what it is, and − and + either side of it, as in Settings.
    fn limit(&self, limit: Limit, ui: &UiFont, cx: &mut Context<Self>) -> Div {
        let text = self.fg(|t| t.agents_text);
        let mut limits = self.limits;
        let value = *limit.of(&mut limits);
        let (range, step) = (limit.range(), limit.step());
        let button = |way: &'static str, icon: Icon, to: u32| {
            self.step(
                format!("new-swarm-{}-{way}", limit.key()),
                icon,
                30.0,
                !self.starting && to != value,
                ui,
                cx.listener(move |this, _: &ClickEvent, _, cx| {
                    *limit.of(&mut this.limits) = to;
                    this.failure = None;
                    cx.notify();
                }),
            )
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

    /// A strip over the rest about `one`, on `ground`: whose it is, and then what is put in it.
    fn strip(&self, one: &Suggestion, ground: Hsla, ui: &UiFont) -> Div {
        let kind = one.by.kind.as_deref().unwrap_or_default();
        let color = self.fg(card::brand(kind).color);
        let icon = match kind_icon::of(kind) {
            Some(icon) => icon.render(ui.px(18.0), color),
            None => footer_icon::sized(Icon::Swarm, color, ui.scale(18.0)).into_any_element(),
        };
        div()
            .flex_shrink_0()
            .flex()
            .gap(ui.px(10.0))
            .px(ui.px(14.0))
            .py(ui.px(11.0))
            .rounded(ui.px(12.0))
            .bg(ground)
            .line_height(ui.px(20.0))
            .child(
                div()
                    .flex_shrink_0()
                    .w(ui.px(20.0))
                    .pt(ui.px(1.0))
                    .child(icon),
            )
    }

    fn strong(&self, words: String) -> Div {
        div()
            .text_color(self.fg(|t| t.bright))
            .font_weight(FontWeight::SEMIBOLD)
            .child(words)
    }

    /// Who suggested what is here, how long ago and why.
    fn suggestion(&self, one: &Suggestion, ui: &UiFont) -> Div {
        let age = card::short_time(Some(models::now() as f64 - one.at));
        let age = div()
            .flex_shrink_0()
            .text_size(ui.px(12.5))
            .text_color(self.fg(|t| t.agents_dimmer))
            .child(format!("{age} ago"));
        let why = div()
            .id("new-swarm-reason")
            .mt(ui.px(2.0))
            .max_h(ui.px(REASON))
            .overflow_y_scroll()
            .child(one.asked.why.trim().to_owned());
        let who = self.strong(format!("{} suggests this", one.by.name));
        let first = div().flex().justify_between().gap(ui.px(10.0));
        let words = div()
            .flex_1()
            .min_w(px(0.0))
            .child(first.child(who).child(age))
            .child(why);
        let ground = self.fg(|t| t.agents_accent).opacity(0.10);
        self.strip(one, ground, ui)
            .child(words)
            .debug_selector(|| "new-swarm-suggested".into())
    }

    /// A newer one came while this was open or changed: the user says whether it takes its place.
    fn newer(&self, one: &Suggestion, ui: &UiFont, cx: &mut Context<Self>) -> Div {
        let what = match self.from {
            Some(_) => "changed its suggestion.",
            None => "set one up for this task.",
        };
        let words = div()
            .flex_1()
            .min_w(px(0.0))
            .flex()
            .flex_wrap()
            .gap_x(ui.px(5.0))
            .child(self.strong(format!("{} {what}", one.by.name)))
            .child("Yours is kept.");
        let button = self
            .second("new-swarm-use-newer", "Use the new one", ui)
            .when(!self.starting, |button| {
                button.on_click(
                    cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(NewSwarmEvent::UseNewer)),
                )
            });
        let ground = self.fg(|t| t.agents_yellow).opacity(0.14);
        self.strip(one, ground, ui)
            .child(words)
            .child(button)
            .items_center()
            .debug_selector(|| "new-swarm-newer".into())
    }

    /// A button beside the one that starts it, which is off while it starts.
    fn second(&self, id: &'static str, words: &'static str, ui: &UiFont) -> Stateful<Div> {
        let (text, bright) = (self.fg(|t| t.agents_text), self.fg(|t| t.bright));
        div()
            .id(id)
            .debug_selector(move || id.into())
            .flex_shrink_0()
            .h(ui.px(32.0))
            .px(ui.px(13.0))
            .flex()
            .items_center()
            .rounded(ui.px(9.0))
            .bg(text.opacity(0.075))
            .whitespace_nowrap()
            .child(words)
            .map(|button| match self.starting {
                true => button.opacity(OFF),
                false => button
                    .cursor_pointer()
                    .hover(move |button| button.text_color(bright)),
            })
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
            .flex_shrink_0()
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
            .child(self.label("What should they work out?", &ui))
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
        let who = self.who(&ui, cx);
        let home = std::env::var("HOME").ok();
        let folder = crate::card::tilde(&self.cwd, home.as_deref());
        let folder = div().child(self.label("Folder they read from", &ui)).child(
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
        let limits = div().child(self.label("How long they talk", &ui)).child(
            div()
                .flex()
                .gap(ui.px(8.0))
                .child(self.limit(Limit::Turns, &ui, cx))
                .child(self.limit(Limit::Minutes, &ui, cx)),
        );
        let can = self.can_start(cx);
        let words = match (self.starting, &self.planned) {
            (false, _) => "Start swarm".to_owned(),
            (true, Some((_, Planned::There(plan)))) => format!("Opening {} agents…", plan.agents),
            (true, Some(_)) => "Opening the agents…".to_owned(),
            // The leader comes with them.
            (true, None) => format!("Opening {} agents…", self.roster.count() + 1),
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
        let decline = self.from.is_some().then(|| {
            self.second("new-swarm-decline", "Not needed", &ui)
                .when(!self.starting, |button| {
                    button.on_click(
                        cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(NewSwarmEvent::Decline)),
                    )
                })
        });
        let note = match self.planned {
            Some(_) => "They’re asked not to change any files, but nothing stops them.",
            None => {
                "A Lead (Claude Code) joins to run it, and wraps up when time is out. \
                 They’re asked not to change any files, but nothing stops them."
            }
        };
        let foot = div()
            .flex_shrink_0()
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
            .children(decline)
            .child(start);
        let failure = self.failure.as_ref().map(|why| self.failure(why, &ui));
        let newer = self.newer.as_ref().map(|one| self.newer(one, &ui, cx));
        let suggested = self.from.as_ref().map(|one| self.suggestion(one, &ui));
        let panel = div()
            .id("new-swarm")
            .debug_selector(|| "new-swarm".into())
            .w(px(width))
            .max_h(px(tallest))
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
            .children(newer)
            .children(suggested)
            // Only this scrolls when there are more lines than room: Start stays in view.
            .child(
                div()
                    .id("new-swarm-form")
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(ui.px(16.0))
                    .child(topic.flex_shrink_0())
                    .child(who.flex_shrink_0())
                    .child(folder.flex_shrink_0())
                    .child(limits.flex_shrink_0()),
            )
            .children(failure.map(Styled::flex_shrink_0))
            .child(foot);
        let menu = self.open.filter(|_| !self.starting);
        let menu = menu.map(|menu| self.menu(menu, &ui, window, cx));
        hold_main_window(
            div()
                .key_context(CONTEXT)
                .on_action(cx.listener(Self::start))
                .on_action(cx.listener(Self::confirm))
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
        .children(menu)
        // It dims the whole window, the Browser's page and all.
        .child(crate::browser::cover())
    }
}
