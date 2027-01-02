//! The Swarm tab of the task dialog (DESIGN §13 P5-274): how a task is split among those who write
//! it together, two lines for each part and one for the lead. It changes a [`Plan`] and nothing
//! else; the dialog reads it from the task file and writes it back. What can be chosen comes from
//! ranch and New Agent's lists, as in [`crate::new_swarm_view`]; while the plan is filled in and
//! stays as it is for a moment, ranch is asked whether it would take it. With a ranch that cannot
//! run one, and once the work has started, it can only be read.
use crate::{
    card,
    fonts::UiFont,
    footer_icon::{self, Icon},
    kind_icon, menu, models,
    popover::{self, Hang},
    right_panel::Tip,
    swarm::{self, Clash, Refusal},
    swarm_roster::{self, Choice, Defaults, Listed, Offer},
    task_plan::{self, Plan, Who},
    text_input::{self, Changed, TextInput},
    theme::Theme,
    view::hsla,
};
use gpui::{
    AnyElement, App, Bounds, ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle,
    Focusable, Font, FontWeight, Hsla, MouseButton, MouseDownEvent, Pixels, Render, SharedString,
    Stateful, Subscription, Window, canvas, div, prelude::*, px, relative,
};
use std::{
    cell::RefCell, collections::HashMap, path::PathBuf, rc::Rc, sync::atomic::AtomicBool,
    time::Duration,
};

/// Sizes, in points at the base interface size.
const BADGE: f32 = 21.0;
const PICKER: f32 = 27.0;
/// The widest a model's and a file's name get before they are cut.
const MODEL: f32 = 170.0;
const FILE: f32 = 190.0;
/// The menus, and the tallest their lists get before they scroll.
const KINDS: f32 = 190.0;
const MODELS: f32 = 270.0;
const EFFORTS: f32 = 170.0;
const FILES: f32 = 340.0;
const WAITS: f32 = 300.0;
const TALLEST: f32 = 240.0;
/// How faint what cannot be clicked is.
const OFF: f32 = 0.35;

/// How long the plan stays as it is before ranch is asked about it.
const SETTLING: Duration = Duration::from_millis(200);

type Pick = fn(&crate::preset::Theme) -> crate::preset::Color;

pub enum PlanEvent {
    /// Something in it was changed.
    Changed,
    /// The swarm of this number is to be shown.
    Open(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Menu {
    Kind(usize),
    Model(Who),
    Effort(Who),
    Files(usize),
    Waits(usize),
}

/// What ranch said of the plan.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Checked {
    /// It is being asked; what clashed before may still do.
    Asking(Option<Clash>),
    Good,
    Clash(Clash),
    Refused(String),
    /// It could not be asked: it is once more when the dialog saves.
    Unsaid,
}

/// What is typed of a part.
struct Typed {
    title: Entity<TextInput>,
    detail: Entity<TextInput>,
    /// The detail shows.
    open: bool,
    _typing: [Subscription; 2],
}

/// The work has started: how long ago, and its swarm's number while it runs or ran.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Started {
    pub swarm: Option<(String, String)>,
    /// It still goes on.
    pub live: bool,
}

pub struct PlanView {
    theme: Rc<Theme>,
    /// The code font, for files.
    mono: Font,
    plan: Plan,
    why: String,
    parts: Vec<Typed>,
    offer: Offer,
    defaults: Defaults,
    started: Option<Started>,
    open: Option<Menu>,
    /// Where what opens a menu was last drawn.
    spots: Rc<RefCell<HashMap<Menu, Bounds<Pixels>>>>,
    /// The model to find, or the file to add, in the open menu.
    typed: Entity<TextInput>,
    /// Who had the keyboard before the menu.
    back: Option<FocusHandle>,
    /// What ranch said, and of which plan.
    checked: Option<(Plan, Checked)>,
    _typing: Subscription,
    _checking: Subscription,
}

impl EventEmitter<PlanEvent> for PlanView {}

/// The colours of its fields.
fn colors(theme: &Theme) -> text_input::Colors {
    text_input::Colors {
        text: hsla(theme.fg(|t| t.bright), 1.0),
        placeholder: hsla(theme.fg(|t| t.agents_dimmer), 1.0),
        cursor: hsla(theme.fg(|t| t.focus), 1.0),
        selection: hsla(theme.fg(|t| t.focus), 0.3),
        faded: theme.is_faded(),
    }
}

/// A file by its own name, a folder with its `/`.
fn short(file: &str) -> &str {
    let inner = file.trim_end_matches('/');
    &file[inner.rfind('/').map_or(0, |at| at + 1)..]
}

impl PlanView {
    /// Two parts to fill in, until [`Self::set_plan`]; asks at once what can be chosen.
    pub fn new(theme: Rc<Theme>, mono: Font, cx: &mut Context<Self>) -> Self {
        let typed = cx.new(|cx| TextInput::new("", "", colors(&theme), cx));
        let typing = cx.observe(&typed, |_, _, cx| cx.notify());
        let mut this = PlanView {
            theme,
            mono,
            plan: Plan::new(),
            why: String::new(),
            parts: Vec::new(),
            offer: Offer::default(),
            defaults: Defaults::default(),
            started: None,
            open: None,
            spots: Rc::default(),
            typed,
            back: None,
            checked: None,
            _typing: typing,
            _checking: cx.observe_self(Self::recheck),
        };
        this.fields(cx);
        this.look(cx);
        this
    }

    pub fn set_plan(&mut self, plan: Plan, why: String, cx: &mut Context<Self>) {
        (self.plan, self.why, self.checked, self.open) = (plan, why, None, None);
        self.fields(cx);
        cx.notify();
    }

    pub fn plan(&self) -> &Plan {
        &self.plan
    }

    /// The fields of every part, as the plan has them.
    fn fields(&mut self, cx: &mut Context<Self>) {
        let parts = (0..self.plan.count()).map(|at| self.field(at, cx));
        self.parts = parts.collect();
    }

    fn field(&self, at: usize, cx: &mut Context<Self>) -> Typed {
        let colors = colors(&self.theme);
        let (title, detail) = (self.plan.title(at), self.plan.detail(at));
        let (title, detail) = (title.to_owned(), detail.to_owned());
        let title = cx.new(|cx| TextInput::new(title, "What this part does", colors, cx));
        let detail = cx.new(|cx| {
            let hint =
                "What its agent needs to know: how it is to fit the others, what to leave alone";
            TextInput::new(detail, hint, colors, cx).wrapping(true)
        });
        let typing = [&title, &detail].map(|input| {
            cx.subscribe(input, |this, input, _: &Changed, cx| {
                let words = input.read(cx).text().to_owned();
                let found = this.parts.iter().enumerate().find_map(|(at, part)| {
                    let titled = part.title == input;
                    (titled || part.detail == input).then_some((at, titled))
                });
                let Some((at, titled)) = found else { return };
                match titled {
                    true => this.plan.set_title(at, &words),
                    false => this.plan.set_detail(at, &words),
                }
                // Words do not change what ranch said, unless it was of them.
                if let Some((of, Checked::Good | Checked::Clash(_))) = &mut this.checked
                    && this.plan.filled()
                {
                    *of = this.plan.clone();
                }
                this.changed(cx);
            })
        });
        Typed {
            title,
            detail,
            open: false,
            _typing: typing,
        }
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        cx.emit(PlanEvent::Changed);
        cx.notify();
    }

    /// The fields the keyboard goes through.
    pub fn inputs(&self) -> Vec<Entity<TextInput>> {
        if !self.can_change() {
            return Vec::new();
        }
        let parts = self.parts.iter().flat_map(|part| {
            let detail = part.open.then(|| part.detail.clone());
            [part.title.clone()].into_iter().chain(detail)
        });
        parts.collect()
    }

    /// The work has started, or not any more.
    pub fn set_started(&mut self, started: Option<Started>, cx: &mut Context<Self>) {
        if self.started != started {
            self.started = started;
            self.open = None;
            cx.notify();
        }
    }

    /// Why no task can be split with this ranch; none while it can, or is not known yet.
    pub fn cannot(&self) -> Option<String> {
        (self.offer.builds() == Some(0)).then(|| match self.offer.refused() {
            Some(refusal) if !refusal.no_swarm() => {
                format!("ranch can\u{2019}t be asked now: {}", refusal.message)
            }
            _ => "This ranch can\u{2019}t split a task yet. Install a newer ranch.".into(),
        })
    }

    /// Whether ranch said that it can.
    pub fn can(&self) -> bool {
        self.offer.builds().is_some_and(|most| most > 0)
    }

    fn can_change(&self) -> bool {
        self.started.is_none() && self.can()
    }

    /// Ranch would not take the plan as it is now.
    pub fn refused(&self) -> bool {
        self.clash().is_some() || matches!(self.verdict(), Some(Checked::Refused(_)))
    }

    /// What ranch said of the plan as it is now.
    fn verdict(&self) -> Option<&Checked> {
        let (of, said) = self.checked.as_ref()?;
        (*of == self.plan).then_some(said)
    }

    /// The clash ranch told of, for as long as neither part's files have changed and neither
    /// waits for the other: it does not go and come back while something else is changed.
    fn clash(&self) -> Option<&Clash> {
        let (of, Checked::Clash(clash) | Checked::Asking(Some(clash))) = self.checked.as_ref()?
        else {
            return None;
        };
        let (one, other) = clash.parts;
        let now = &self.plan;
        let stands = of == now
            || of.count() <= now.count()
                && [one, other]
                    .iter()
                    .all(|n| of.files(n - 1) == now.files(n - 1))
                && !now.waits(one, other)
                && !now.waits(other, one);
        stands.then_some(clash)
    }

    /// Takes in what ranch said of the plan as it is now.
    pub fn take_check(&mut self, said: Result<(), &Refusal>, cx: &mut Context<Self>) {
        let count = self.plan.count();
        let said = match said {
            Ok(()) => Checked::Good,
            Err(refusal) => match &refusal.clash {
                Some(clash) if clash.parts.0 >= 1 && clash.parts.1 <= count => {
                    Checked::Clash(clash.clone())
                }
                // Not ranch's word on the plan: it did not run, or was not understood.
                _ if refusal.code.is_empty() => Checked::Unsaid,
                _ => Checked::Refused(refusal.message.clone()),
            },
        };
        self.checked = Some((self.plan.clone(), said));
        cx.notify();
    }

    /// Asks ranch about the plan as it is now, when that is not known and it is filled in.
    fn recheck(&mut self, cx: &mut Context<Self>) {
        if !self.can_change() || !self.plan.filled() {
            return;
        }
        if (self.checked.as_ref()).is_some_and(|(of, _)| *of == self.plan) {
            return;
        }
        let of = self.plan.clone();
        self.checked = Some((of.clone(), Checked::Asking(self.clash().cloned())));
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SETTLING).await;
            let still = |this: &Self| {
                matches!(&this.checked, Some((now, Checked::Asking(_))) if *now == of)
                    && this.plan == of
            };
            if !this.read_with(cx, |this, _| still(this)).unwrap_or(false) {
                return;
            }
            let json = of.json();
            let said = cx.background_spawn(async move {
                swarm::check_build(swarm::PROGRAM, &json, &AtomicBool::new(false))
            });
            let said = said.await;
            let _ = this.update(cx, |this, cx| {
                if still(this) {
                    this.take_check(said.as_ref().copied(), cx);
                }
            });
        })
        .detach();
    }

    /// Finds out what can be chosen and what each uses by itself.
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
                cx.notify();
            });
        })
        .detach();
    }

    /// Asks ranch for the models of `kind`, unless they are known or being asked for.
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
                cx.notify();
            });
        })
        .detach();
    }

    pub fn restyle(&mut self, theme: Rc<Theme>, cx: &mut Context<Self>) {
        let colors = colors(&theme);
        let parts = self
            .parts
            .iter()
            .flat_map(|part| [&part.title, &part.detail]);
        for input in parts.chain([&self.typed]) {
            input.update(cx, |input, cx| input.set_colors(colors, cx));
        }
        self.theme = theme;
        cx.notify();
    }

    fn fg(&self, pick: Pick) -> Hsla {
        hsla(self.theme.fg(pick), 1.0)
    }

    fn show(&mut self, menu: Menu, window: &mut Window, cx: &mut Context<Self>) {
        self.back = window.focused(cx);
        self.open = Some(menu);
        let hint = match menu {
            Menu::Model(who) => {
                let kind = self.plan.kind(who).to_owned();
                self.ask_models(&kind, cx);
                let listed = self.offer.listed(&kind);
                match matches!(listed, Some(Listed::There(all)) if !all.is_empty()) {
                    true => Some("Find or type a model"),
                    false => Some("Type a model"),
                }
            }
            Menu::Files(_) => Some("Add a file or folder"),
            _ => None,
        };
        if let Some(hint) = hint {
            self.typed.update(cx, |typed, cx| {
                typed.set_text("", cx);
                typed.set_placeholder(hint, cx);
            });
            window.focus(&self.typed.focus_handle(cx), cx);
        }
        cx.notify();
    }

    /// Closes the menu, the keyboard back where it was; whether one was open.
    pub fn shut(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let was = self.open.take().is_some();
        if was {
            if let Some(back) = self.back.take() {
                window.focus(&back, cx);
            }
            cx.notify();
        }
        was
    }

    /// What was typed in the open menu taken: a model, or one more file. Whether a menu was open;
    /// nothing is taken while an input method has the keys.
    pub fn take_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(open) = self.open else {
            return false;
        };
        if self.typed.read(cx).composing() {
            return true;
        }
        let typed = self.typed.read(cx).text().trim().to_owned();
        match open {
            Menu::Model(who) if !typed.is_empty() => {
                self.set_model(who, Some(typed), window, cx);
            }
            Menu::Files(at) if !typed.is_empty() => {
                self.plan.add_file(at, typed.trim_start_matches("./"));
                self.typed.update(cx, |typed, cx| typed.set_text("", cx));
                self.changed(cx);
            }
            _ => drop(self.shut(window, cx)),
        }
        true
    }

    fn set_choice(
        &mut self,
        who: Who,
        choice: &Choice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.plan.set_choice(who, choice);
        self.shut(window, cx);
        self.changed(cx);
    }

    fn set_model(
        &mut self,
        who: Who,
        model: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut choice = self.plan.choice(who);
        let kind = self.plan.kind(who).to_owned();
        self.offer.set_model(&kind, &mut choice, model);
        self.set_choice(who, &choice, window, cx);
    }

    fn remove(&mut self, at: usize, cx: &mut Context<Self>) {
        self.plan.remove_part(at);
        self.parts.remove(at);
        self.changed(cx);
    }

    fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.plan.add_part();
        let part = self.field(self.plan.count() - 1, cx);
        window.focus(&part.title.focus_handle(cx), cx);
        self.parts.push(part);
        self.changed(cx);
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

    /// What opens `menu`: only its words where nothing can be changed.
    fn picker(
        &self,
        menu: Menu,
        id: String,
        tip: Option<String>,
        ui: &UiFont,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let text = self.fg(|t| t.agents_text);
        let selector = id.clone();
        let tip = tip.map(|tip| Tip::new(tip, &self.theme, ui));
        div()
            .id(SharedString::from(id))
            .debug_selector(move || selector)
            .relative()
            .h(ui.px(PICKER))
            .px(ui.px(7.0))
            .flex()
            .items_center()
            .gap(ui.px(6.0))
            .rounded(ui.px(7.0))
            .whitespace_nowrap()
            .text_color(text)
            .when(self.can_change(), |picker| {
                picker
                    .cursor_pointer()
                    .when(self.open == Some(menu), |picker| {
                        picker.bg(text.opacity(0.08))
                    })
                    .hover(move |picker| picker.bg(text.opacity(0.08)))
                    .child(self.spot(menu))
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.show(menu, window, cx)
                    }))
            })
            .when_some(tip.filter(|_| self.open.is_none()), |picker, tip| {
                picker.tooltip(move |_, cx| cx.new(|_| tip.clone()).into())
            })
    }

    fn arrow(&self, ui: &UiFont) -> Option<impl IntoElement + use<>> {
        let dimmer = self.fg(|t| t.agents_dimmer);
        (self.can_change()).then(|| footer_icon::sized(Icon::Down, dimmer, ui.scale(12.0)))
    }

    fn kind_mark(&self, kind: &str, size: f32, ui: &UiFont) -> Option<AnyElement> {
        let color = self.fg(card::brand(kind).color);
        kind_icon::of(kind).map(|icon| icon.render(ui.px(size), color))
    }

    /// What is used where nothing is chosen, as far as it is known.
    fn usual(&self, who: Who, effort: bool) -> String {
        let kind = self.plan.kind(who);
        let (known, plain) = match effort {
            false => (self.defaults.model(kind), "Default model"),
            true => (self.defaults.effort(kind), "Default"),
        };
        known.map_or(plain.into(), |known| format!("Default ({known})"))
    }

    /// The model and the effort of `who`, the effort only where there is one to choose.
    fn setup(&self, who: Who, ui: &UiFont, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let dim = self.fg(|t| t.agents_dim);
        let choice = self.plan.choice(who);
        let key = match who {
            Who::Part(at) => format!("plan-{at}"),
            Who::Lead => "plan-lead".into(),
        };
        let words = |chosen: &Option<String>, usual: &'static str| {
            let words = chosen.clone().unwrap_or_else(|| usual.into());
            div()
                .min_w(px(0.0))
                .overflow_hidden()
                .text_ellipsis()
                .when(chosen.is_none(), |words| words.text_color(dim))
                .child(words)
        };
        let tip = choice
            .model
            .clone()
            .unwrap_or_else(|| self.usual(who, false));
        let model = self
            .picker(Menu::Model(who), format!("{key}-model"), Some(tip), ui, cx)
            .min_w(px(0.0))
            .max_w(ui.px(MODEL))
            .child(words(&choice.model, "Default model"))
            .children(self.arrow(ui));
        let efforts = self
            .offer
            .efforts(self.plan.kind(who), choice.model.as_deref());
        let effort = (choice.effort.is_some() || !efforts.is_empty()).then(|| {
            let tip = choice.effort.is_none().then(|| self.usual(who, true));
            self.picker(Menu::Effort(who), format!("{key}-effort"), tip, ui, cx)
                .flex_shrink_0()
                .child(words(&choice.effort, "Default"))
                .children(self.arrow(ui))
                .into_any_element()
        });
        [Some(model.into_any_element()), effort]
            .into_iter()
            .flatten()
            .collect()
    }

    /// A small square button at the end of a line.
    fn button(&self, id: String, icon: Icon, can: bool, ui: &UiFont) -> Stateful<Div> {
        let text = self.fg(|t| t.agents_text);
        let selector = id.clone();
        div()
            .id(SharedString::from(id))
            .debug_selector(move || selector)
            .flex_shrink_0()
            .size(ui.px(26.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(ui.px(7.0))
            .text_color(self.fg(|t| t.agents_dim))
            .child(footer_icon::as_text(icon, ui.scale(13.0)))
            .map(|button| match can {
                true => button
                    .cursor_pointer()
                    .hover(move |button| button.bg(text.opacity(0.08)).text_color(text)),
                false => button.opacity(OFF),
            })
    }

    /// The files of a part: the one it clashes over, or its first, and how many more.
    fn files(&self, at: usize, ui: &UiFont, cx: &mut Context<Self>) -> Stateful<Div> {
        let yellow = self.fg(|t| t.agents_yellow);
        let dim = self.fg(|t| t.agents_dim);
        let files = self.plan.files(at);
        let clash = self.clash().filter(|clash| {
            let (one, other) = clash.parts;
            at + 1 == one || at + 1 == other
        });
        let over = clash.and_then(|clash| clash.files.first());
        let shown = over.map(String::as_str).or(files.first().copied());
        let more = files.len().saturating_sub(1);
        let tip = (!files.is_empty()).then(|| files.join("\n"));
        let color = if clash.is_some() { yellow } else { dim };
        self.picker(Menu::Files(at), format!("plan-{at}-files"), tip, ui, cx)
            .min_w(px(0.0))
            .max_w(ui.px(FILE))
            .when(clash.is_some(), |files| files.text_color(yellow))
            .child(footer_icon::sized(Icon::Document, color, ui.scale(14.0)))
            .child(
                div()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .text_ellipsis()
                    .when(shown.is_none(), |files| files.text_color(dim))
                    .child(shown.map_or("No files yet", short).to_owned()),
            )
            .when(more > 0, |files| {
                files.child(div().flex_shrink_0().child(format!("+{more}")))
            })
            .children(self.arrow(ui))
    }

    fn waits(&self, at: usize, ui: &UiFont, cx: &mut Context<Self>) -> Stateful<Div> {
        let dim = self.fg(|t| t.agents_dim);
        let after: Vec<String> = self.plan.after(at).iter().map(usize::to_string).collect();
        let words = match after.is_empty() {
            true => "Starts right away".to_owned(),
            false => format!("After {}", after.join(", ")),
        };
        self.picker(Menu::Waits(at), format!("plan-{at}-waits"), None, ui, cx)
            .flex_shrink_0()
            .when(after.is_empty(), |waits| waits.text_color(dim))
            .child(footer_icon::sized(Icon::Link, dim, ui.scale(14.0)))
            .child(words)
            .children(self.arrow(ui))
    }

    /// A part: what it does, then who does it, which files are its own and what it waits for.
    fn part(&self, at: usize, ui: &UiFont, window: &Window, cx: &mut Context<Self>) -> Div {
        let (text, bright, dim) = (
            self.fg(|t| t.agents_text),
            self.fg(|t| t.bright),
            self.fg(|t| t.agents_dim),
        );
        let (accent, yellow) = (self.fg(|t| t.agents_accent), self.fg(|t| t.agents_yellow));
        let can = self.can_change();
        let typed = &self.parts[at];
        let hit = self.clash().is_some_and(|clash| {
            let (one, other) = clash.parts;
            at + 1 == one || at + 1 == other
        });
        let badge = div()
            .flex_shrink_0()
            .size(ui.px(BADGE))
            .flex()
            .items_center()
            .justify_center()
            .rounded(ui.px(7.0))
            .text_size(ui.px(12.0))
            .font_weight(FontWeight::SEMIBOLD)
            .map(|badge| match hit {
                true => badge.bg(yellow.opacity(0.24)).text_color(yellow),
                false => badge.bg(text.opacity(0.08)).text_color(bright),
            })
            .child((at + 1).to_string());
        let handle = typed.title.focus_handle(cx);
        let focused = handle.is_focused(window);
        let title = div()
            .flex_1()
            .min_w(px(0.0))
            .min_h(ui.px(28.0))
            .px(ui.px(7.0))
            .flex()
            .items_center()
            .rounded(ui.px(7.0))
            .border_1()
            .border_color(gpui::transparent_black())
            .font_weight(FontWeight::MEDIUM)
            .text_color(bright)
            .debug_selector(move || format!("plan-{at}-title"))
            .map(|title| match can {
                true => title
                    .overflow_hidden()
                    .cursor_text()
                    .when(focused, |title| {
                        title.border_color(accent).bg(text.opacity(0.06))
                    })
                    .hover(move |title| title.bg(text.opacity(0.06)))
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        window.focus(&handle, cx)
                    })
                    .child(typed.title.clone()),
                false => title.whitespace_normal().child(match self.plan.title(at) {
                    "" => "Untitled".to_owned(),
                    title => title.to_owned(),
                }),
            });
        // Out of sight until asked for; said so where there is something.
        let detailed = !self.plan.detail(at).is_empty();
        let words = match (typed.open, detailed) {
            (true, _) => "Hide details",
            (false, true) => "Details",
            (false, false) => "Add details",
        };
        let details = (can || detailed).then(|| {
            div()
                .id(("plan-details", at))
                .debug_selector(move || format!("plan-{at}-details"))
                .flex_shrink_0()
                .h(ui.px(24.0))
                .px(ui.px(8.0))
                .flex()
                .items_center()
                .rounded(ui.px(7.0))
                .text_size(ui.px(12.0))
                .text_color(if detailed { text } else { dim })
                .cursor_pointer()
                .hover(move |details| details.bg(text.opacity(0.08)).text_color(text))
                .child(words)
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    let part = &mut this.parts[at];
                    part.open = !part.open;
                    if part.open && this.can_change() {
                        window.focus(&this.parts[at].detail.focus_handle(cx), cx);
                    }
                    cx.notify();
                }))
        });
        let few = self.plan.count() <= 2;
        let remove = (self.started.is_none() && self.cannot().is_none()).then(|| {
            self.button(format!("plan-{at}-remove"), Icon::Close, can && !few, ui)
                .when(can && !few, |button| {
                    let tip = Tip::new("Remove", &self.theme, ui);
                    button
                        .tooltip(move |_, cx| cx.new(|_| tip.clone()).into())
                        .on_click(
                            cx.listener(move |this, _: &ClickEvent, _, cx| this.remove(at, cx)),
                        )
                })
        });
        let detail = typed.open.then(|| {
            let handle = typed.detail.focus_handle(cx);
            let focused = handle.is_focused(window);
            div()
                .id(("plan-detail", at))
                .debug_selector(move || format!("plan-{at}-detail"))
                .mx(ui.px(1.0))
                .my(ui.px(3.0))
                .px(ui.px(9.0))
                .py(ui.px(6.0))
                .min_h(ui.px(44.0))
                .max_h(ui.px(140.0))
                .overflow_y_scroll()
                .rounded(ui.px(8.0))
                .border_1()
                .border_color(text.opacity(0.14))
                .text_color(text)
                .line_height(ui.px(19.0))
                .map(|detail| match can {
                    true => detail
                        .cursor_text()
                        .when(focused, |detail| detail.border_color(accent))
                        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                            window.focus(&handle, cx)
                        })
                        .child(typed.detail.clone()),
                    false => detail
                        .whitespace_normal()
                        .child(self.plan.detail(at).to_owned()),
                })
        });
        let kind = self.plan.kind(Who::Part(at)).to_owned();
        let who = self
            .picker(Menu::Kind(at), format!("plan-{at}-kind"), None, ui, cx)
            .flex_shrink_0()
            .children(self.kind_mark(&kind, 16.0, ui))
            .child(match kind.is_empty() {
                true => "Choose an agent".to_owned(),
                false => kind,
            })
            .children(self.arrow(ui));
        let line = div()
            .flex()
            .items_center()
            .gap(ui.px(2.0))
            .min_w(px(0.0))
            .child(who)
            .children(self.setup(Who::Part(at), ui, cx))
            .child(div().flex_1())
            .child(self.files(at, ui, cx))
            .child(self.waits(at, ui, cx));
        div()
            .debug_selector(move || format!("plan-{at}"))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(ui.px(3.0))
            .pt(ui.px(9.0))
            .pb(ui.px(9.0))
            .pl(ui.px(12.0))
            .pr(ui.px(10.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(ui.px(2.0))
                    .child(badge)
                    .child(title)
                    .children(details)
                    .children(remove),
            )
            // Under the title's words, past the badge.
            .child(
                div()
                    .pl(ui.px(BADGE + 2.0))
                    .flex()
                    .flex_col()
                    .min_w(px(0.0))
                    .children(detail)
                    .child(line),
            )
    }

    /// The lead: its model and effort, and how long it all may take.
    fn lead(&self, ui: &UiFont, cx: &mut Context<Self>) -> Div {
        let (text, bright, dimmer) = (
            self.fg(|t| t.agents_text),
            self.fg(|t| t.bright),
            self.fg(|t| t.agents_dimmer),
        );
        let small = |words: String| {
            div()
                .flex_shrink_0()
                .text_size(ui.px(12.5))
                .text_color(dimmer)
                .child(words)
        };
        let minutes = self.plan.minutes();
        let (least, most) = (*task_plan::MINUTES.start(), *task_plan::MINUTES.end());
        let step = |id: &str, icon: Icon, can: bool, to: u64, cx: &mut Context<Self>| {
            let button = self.button(id.to_owned(), icon, can, ui);
            button.when(can, |button| {
                button.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.plan.set_minutes(to);
                    this.changed(cx);
                }))
            })
        };
        let time = match self.can_change() {
            true => div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .rounded(ui.px(8.0))
                .bg(text.opacity(0.075))
                .child(step(
                    "plan-less",
                    Icon::Minus,
                    minutes > least,
                    minutes.saturating_sub(task_plan::MINUTES_STEP).max(least),
                    cx,
                ))
                .child(
                    div()
                        .min_w(ui.px(54.0))
                        .flex()
                        .justify_center()
                        .text_color(bright)
                        .child(format!("{minutes} min")),
                )
                .child(step(
                    "plan-more",
                    Icon::Plus,
                    minutes < most,
                    (minutes + task_plan::MINUTES_STEP).min(most),
                    cx,
                )),
            false => small(format!("{minutes} min")).text_color(bright),
        };
        div()
            .debug_selector(|| "plan-lead".into())
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(ui.px(2.0))
            .whitespace_nowrap()
            .border_t_1()
            .border_color(self.fg(|t| t.agents_rule))
            .pt(ui.px(7.0))
            .pb(ui.px(7.0))
            .pl(ui.px(12.0))
            .pr(ui.px(10.0))
            .child(
                div()
                    .flex_shrink_0()
                    .mr(ui.px(5.0))
                    .flex()
                    .items_center()
                    .gap(ui.px(9.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(bright)
                    .child(footer_icon::sized(Icon::Swarm, text, ui.scale(17.0)))
                    .child("Lead"),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .px(ui.px(7.0))
                    .flex()
                    .items_center()
                    .gap(ui.px(6.0))
                    .children(self.kind_mark("claude", 16.0, ui))
                    .child("claude"),
            )
            .children(self.setup(Who::Lead, ui, cx))
            .child(small("checks, then gathers".into()))
            .child(div().flex_1())
            .child(small("Stops after".into()).mr(ui.px(5.0)))
            .child(time)
    }

    /// A strip over or under the parts, tinted.
    fn strip(&self, tint: Hsla, ui: &UiFont) -> Div {
        div()
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(ui.px(10.0))
            .py(ui.px(8.0))
            .pl(ui.px(14.0))
            .pr(ui.px(8.0))
            .bg(tint)
            .border_color(self.fg(|t| t.agents_rule))
    }

    /// What ranch has against the plan, and the way out where there is one.
    fn alert(&self, ui: &UiFont, cx: &mut Context<Self>) -> Option<Div> {
        let yellow = self.fg(|t| t.agents_yellow);
        let strip = self.strip(yellow.opacity(0.13), ui).border_t_1();
        let strip = strip.debug_selector(|| "plan-alert".into());
        let words = || div().flex_1().min_w(px(0.0)).whitespace_normal();
        match (self.clash(), self.verdict()) {
            (Some(clash), _) => {
                let (one, other) = clash.parts;
                let files: Vec<&str> = clash.files.iter().map(|file| short(file)).collect();
                let said = format!("Parts {one} and {other} both change {}.", files.join(", "));
                // The later one, unless the earlier waits for it already.
                let (first, last) = (one.min(other), one.max(other));
                let fix = div()
                    .id("plan-fix")
                    .debug_selector(|| "plan-fix".into())
                    .flex_shrink_0()
                    .h(ui.px(28.0))
                    .px(ui.px(11.0))
                    .flex()
                    .items_center()
                    .rounded(ui.px(8.0))
                    .bg(yellow)
                    .text_color(hsla(self.theme.bg(|t| t.agents_bg), 1.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .hover(move |fix| fix.bg(yellow.opacity(0.88)))
                    .child(format!("Let {last} wait for {first}"))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.plan.wait(last - 1, first, true);
                        this.changed(cx);
                    }));
                let fix = self.can_change().then_some(fix);
                Some(strip.child(words().child(said)).children(fix))
            }
            (None, Some(Checked::Refused(why))) => Some(strip.child(words().child(why.clone()))),
            _ => None,
        }
    }

    /// Over the parts: that the work has started, that ranch cannot do this, or why it is split so.
    fn over(&self, ui: &UiFont, cx: &mut Context<Self>) -> Vec<Div> {
        let (text, bright, blue) = (
            self.fg(|t| t.agents_text),
            self.fg(|t| t.bright),
            self.fg(|t| t.agents_blue),
        );
        let words = || div().flex_1().min_w(px(0.0)).whitespace_normal();
        let mut all = Vec::new();
        if let Some(started) = &self.started {
            let ago = started.swarm.as_ref().map(|(_, ago)| ago);
            let lead = match ago {
                Some(ago) => format!("Started {ago} ago."),
                None => "Work has started.".into(),
            };
            let rest = match started.live {
                true => "The plan can\u{2019}t change now. You can still step in at the table.",
                false => "The plan can\u{2019}t change now.",
            };
            let open = started.swarm.as_ref().map(|(id, _)| {
                let id = id.clone();
                div()
                    .id("plan-open")
                    .debug_selector(|| "plan-open".into())
                    .flex_shrink_0()
                    .h(ui.px(28.0))
                    .px(ui.px(11.0))
                    .flex()
                    .items_center()
                    .rounded(ui.px(8.0))
                    .bg(text.opacity(0.1))
                    .text_color(bright)
                    .cursor_pointer()
                    .hover(move |open| open.bg(text.opacity(0.16)))
                    .child("Open the swarm")
                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                        cx.emit(PlanEvent::Open(id.clone()));
                    }))
            });
            let said = div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_wrap()
                .gap_x(ui.px(5.0))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(blue)
                        .child(lead),
                )
                .child(rest);
            let strip = self.strip(blue.opacity(0.12), ui).border_b_1();
            all.push(
                strip
                    .debug_selector(|| "plan-started".into())
                    .min_h(ui.px(46.0))
                    .child(footer_icon::lock(false, blue, None, ui.scale(15.0)))
                    .child(said)
                    .children(open),
            );
        } else if let Some(why) = self.cannot() {
            let strip = self.strip(self.fg(|t| t.agents_accent).opacity(0.09), ui);
            all.push(
                strip
                    .debug_selector(|| "plan-cannot".into())
                    .border_b_1()
                    .child(words().child(why)),
            );
        }
        if !self.why.is_empty() {
            let why = self.strip(gpui::transparent_black(), ui).border_b_1();
            all.push(
                why.debug_selector(|| "plan-why".into())
                    .text_color(self.fg(|t| t.agents_dim))
                    .pr(ui.px(14.0))
                    .child(words().line_height(relative(1.5)).child(self.why.clone())),
            );
        }
        all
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
            row.text_color(self.fg(|t| t.agents_accent))
                .child(popover::tick(&self.theme, ui, true))
        })
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| act(this, window, cx)))
        .into_any_element()
    }

    /// The field of a menu, for a model or a file.
    fn finder(&self, ui: &UiFont, cx: &App) -> AnyElement {
        let handle = self.typed.focus_handle(cx);
        div()
            .debug_selector(|| "plan-typed".into())
            .flex_shrink_0()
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
            .child(self.typed.clone())
            .into_any_element()
    }

    fn list(&self, id: &'static str, rows: Vec<AnyElement>, ui: &UiFont) -> AnyElement {
        let list = div().id(id).max_h(ui.px(TALLEST)).overflow_y_scroll();
        list.children(rows).into_any_element()
    }

    fn model_rows(&self, who: Who, ui: &UiFont, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let dimmer = self.fg(|t| t.agents_dimmer);
        let chosen = self.plan.choice(who).model;
        let typed = self.typed.read(cx).text().trim().to_owned();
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
        let listed = self.offer.listed(self.plan.kind(who));
        let ids: Vec<&str> = match listed {
            Some(Listed::There(models)) => models.iter().map(|model| model.id.as_str()).collect(),
            _ => Vec::new(),
        };
        let mut rows = Vec::new();
        if typed.is_empty() {
            let usual = self.usual(who, false);
            rows.push(self.choose(
                "plan-pick-default".into(),
                usual,
                chosen.is_none(),
                ui,
                move |this, window, cx| this.set_model(who, None, window, cx),
                cx,
            ));
            // One typed before is not in the list.
            if let Some(own) = chosen.as_ref().filter(|own| !ids.contains(&own.as_str())) {
                let act = |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                    this.shut(window, cx);
                };
                rows.push(self.choose("plan-pick-own".into(), own.clone(), true, ui, act, cx));
            }
        } else if !ids.contains(&typed.as_str()) {
            rows.push(self.choose(
                "plan-pick-typed".into(),
                format!("Use \u{201c}{typed}\u{201d}"),
                false,
                ui,
                move |this, window, cx| {
                    this.take_typed(window, cx);
                },
                cx,
            ));
        }
        let wanted = typed.to_lowercase();
        let found = ids.iter().filter(|id| id.to_lowercase().contains(&wanted));
        let found: Vec<AnyElement> = found
            .map(|id| {
                let model = (*id).to_owned();
                self.choose(
                    format!("plan-pick-{id}"),
                    model.clone(),
                    chosen.as_deref() == Some(*id),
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
            Some(Listed::Failed(why)) => rows.push(note(format!(
                "Its models can’t be listed. Type a name instead.\n{why}"
            ))),
            _ => {}
        }
        let list = self.list("plan-models", rows, ui);
        vec![
            self.finder(ui, cx),
            div().h(ui.px(4.0)).into_any_element(),
            list,
        ]
    }

    fn effort_rows(&self, who: Who, ui: &UiFont, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let choice = self.plan.choice(who);
        let with = |effort: Option<&str>| Choice {
            effort: effort.map(str::to_owned),
            ..choice.clone()
        };
        let usual = with(None);
        let default = self.choose(
            "plan-pick-default".into(),
            self.usual(who, true),
            choice.effort.is_none(),
            ui,
            move |this, window, cx| this.set_choice(who, &usual, window, cx),
            cx,
        );
        let mut efforts = self
            .offer
            .efforts(self.plan.kind(who), choice.model.as_deref());
        // One the plan has that is not offered here is shown all the same.
        if let Some(own) = choice
            .effort
            .as_deref()
            .filter(|own| !efforts.contains(own))
        {
            efforts.insert(0, own);
        }
        let efforts = efforts.into_iter().map(|effort| {
            let own = with(Some(effort));
            self.choose(
                format!("plan-pick-{effort}"),
                effort.to_owned(),
                choice.effort.as_deref() == Some(effort),
                ui,
                move |this, window, cx| this.set_choice(who, &own, window, cx),
                cx,
            )
        });
        let efforts: Vec<AnyElement> = efforts.collect();
        let rule = popover::rule(&self.theme, ui).into_any_element();
        [default, rule].into_iter().chain(efforts).collect()
    }

    fn kind_rows(&self, at: usize, ui: &UiFont, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let own = self.plan.kind(Who::Part(at));
        let kinds = self.offer.free(&[]).into_iter().map(|kind| {
            let (id, to) = (format!("plan-pick-{kind}"), kind.to_owned());
            let selector = id.clone();
            popover::marked_row(
                &self.theme,
                ui,
                SharedString::from(id),
                div()
                    .w(ui.px(16.0))
                    .children(self.kind_mark(kind, 16.0, ui)),
                kind.to_owned(),
                popover::Tone::Plain,
            )
            .debug_selector(move || selector)
            .when(kind == own, |row| {
                row.text_color(self.fg(|t| t.agents_accent))
                    .child(popover::tick(&self.theme, ui, true))
            })
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.plan.set_kind(at, &to);
                this.shut(window, cx);
                this.changed(cx);
            }))
            .into_any_element()
        });
        kinds.collect()
    }

    fn file_rows(&self, at: usize, ui: &UiFont, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let heading = popover::heading(&self.theme, ui, "Only this part changes these");
        let files = self
            .plan
            .files(at)
            .into_iter()
            .enumerate()
            .map(|(n, file)| {
                let gone = file.to_owned();
                div()
                    .flex()
                    .items_center()
                    .gap(ui.px(8.0))
                    .pl(ui.px(9.0))
                    .font(self.mono.clone())
                    .text_size(ui.px(12.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .whitespace_normal()
                            .child(file.to_owned()),
                    )
                    .child(
                        self.button(format!("plan-file-{n}-remove"), Icon::Close, true, ui)
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.plan.remove_file(at, &gone);
                                this.changed(cx);
                            })),
                    )
                    .into_any_element()
            });
        let files = files.collect();
        vec![
            heading.into_any_element(),
            self.list("plan-files", files, ui),
            div().h(ui.px(4.0)).into_any_element(),
            self.finder(ui, cx),
        ]
    }

    fn wait_rows(&self, at: usize, ui: &UiFont, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (accent, dimmer) = (self.fg(|t| t.agents_accent), self.fg(|t| t.agents_dimmer));
        let ground = hsla(self.theme.bg(|t| t.agents_bg), 1.0);
        let after = self.plan.after(at);
        // Not itself, nor one that waits for it.
        let others =
            (1..=self.plan.count()).filter(|n| *n != at + 1 && !self.plan.waits(*n, at + 1));
        let rows: Vec<AnyElement> = others
            .map(|n| {
                let on = after.contains(&n);
                let title = match self.plan.title(n - 1).trim() {
                    "" => "Untitled",
                    title => title,
                };
                let mark = div()
                    .size(ui.px(15.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(ui.px(4.0))
                    .border_1()
                    .border_color(if on { accent } else { dimmer })
                    .when(on, |mark| {
                        mark.bg(accent).child(footer_icon::sized(
                            Icon::Check,
                            ground,
                            ui.scale(11.0),
                        ))
                    });
                let id = format!("plan-wait-{n}");
                let selector = id.clone();
                popover::marked_row(
                    &self.theme,
                    ui,
                    SharedString::from(id),
                    mark,
                    format!("{n}  {title}"),
                    popover::Tone::Plain,
                )
                .debug_selector(move || selector)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.plan.wait(at, n, !on);
                    this.changed(cx);
                }))
                .into_any_element()
            })
            .collect();
        let none = rows.is_empty().then(|| {
            div()
                .px(ui.px(9.0))
                .py(ui.px(5.0))
                .whitespace_normal()
                .text_color(dimmer)
                .child("The others all wait for this one.")
                .into_any_element()
        });
        let heading = popover::heading(&self.theme, ui, "Starts once these are done");
        let list = self.list("plan-waits", rows, ui);
        [heading.into_any_element(), list]
            .into_iter()
            .chain(none)
            .collect()
    }

    /// The open menu, for the dialog to draw over itself: hung under what opened it, over a layer
    /// that closes it when clicked. A file typed there is taken then, not lost.
    pub fn menu(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let menu = self.open?;
        let ui = &UiFont::get(cx);
        let (width, rows) = match menu {
            Menu::Kind(at) => (KINDS, self.kind_rows(at, ui, cx)),
            Menu::Model(who) => (MODELS, self.model_rows(who, ui, cx)),
            Menu::Effort(who) => (EFFORTS, self.effort_rows(who, ui, cx)),
            Menu::Files(at) => (FILES, self.file_rows(at, ui, cx)),
            Menu::Waits(at) => (WAITS, self.wait_rows(at, ui, cx)),
        };
        let hang = match menu {
            Menu::Files(_) | Menu::Waits(_) => Hang::BelowRight,
            _ => Hang::BelowLeft,
        };
        let anchor = self.spots.borrow().get(&menu).copied().unwrap_or_default();
        let view = window.viewport_size();
        let placed = popover::hang(anchor, ui.scale(width), hang, view, ui.scale(1.0));
        let panel = popover::panel(&self.theme, ui)
            .id("plan-menu")
            .debug_selector(|| "plan-menu".into())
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
            .text_color(self.fg(|t| t.agents_text))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .children(rows);
        let under = div()
            .id("plan-menu-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    if matches!(this.open, Some(Menu::Files(_))) {
                        this.take_typed(window, cx);
                    }
                    this.shut(window, cx);
                }),
            );
        Some(
            div()
                .absolute()
                .inset_0()
                .on_action(cx.listener(|this, _: &menu::OpenSelected, window, cx| {
                    this.take_typed(window, cx);
                }))
                .child(under)
                .child(panel),
        )
    }
}

impl Render for PlanView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = &UiFont::get(cx);
        let text = self.fg(|t| t.agents_text);
        let rule = self.fg(|t| t.agents_rule);
        let count = self.plan.count();
        let mut parts = Vec::new();
        for at in 0..count {
            let part = self.part(at, ui, window, cx);
            parts.push(part.when(at > 0, |part| part.border_t_1().border_color(rule)));
        }
        let more = self.can_change() && self.offer.builds().is_some_and(|most| count < most);
        let add = more.then(|| {
            let add = div()
                .id("plan-add")
                .debug_selector(|| "plan-add".into())
                .h(ui.px(30.0))
                .pl(ui.px(6.0))
                .pr(ui.px(9.0))
                .flex()
                .items_center()
                .gap(ui.px(8.0))
                .rounded(ui.px(8.0))
                .text_color(self.fg(|t| t.agents_dim))
                .cursor_pointer()
                .hover(move |add| add.bg(text.opacity(0.08)).text_color(text))
                .child(footer_icon::as_text(Icon::Plus, ui.scale(15.0)))
                .child("Add a part")
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.add(window, cx)));
            div()
                .flex_shrink_0()
                .flex()
                .px(ui.px(7.0))
                .py(ui.px(5.0))
                .child(add)
        });
        div()
            .flex_shrink(1.0)
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .text_size(ui.px(13.0))
            .text_color(text)
            .children(self.over(ui, cx))
            .child(
                div()
                    .id("plan-parts")
                    .flex_shrink(1.0)
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .children(parts)
                    .children(add),
            )
            .children(self.alert(ui, cx))
            .child(self.lead(ui, cx))
    }
}
