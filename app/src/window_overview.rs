//! The Overview (DESIGN §13 P5-216): every agent at a glance over the whole window, by the
//! approved mock-up (`docs/设计稿/P5-216-总览页/`, A). What it says is `overview.rs`'s; here it opens
//! and closes as the window's other popups do, gives the keyboard back, and is drawn. It only
//! shows and goes to panes. Nothing of it is drawn or read while it is closed.
use super::*;
use crate::{
    crown::crown,
    overview::{self, Ask, Away, Block, Files, Page, Row, State, Wanted, Who},
    reduce_motion,
    sidebar::{SPIN_ARC, SPIN_TRACK},
};
use gpui::{FontFeatures, Transformation, WeakFocusHandle, percentage, svg};

/// The window the mock-up is drawn for, and the most the page grows in a larger one.
const DRAWN: (f32, f32) = (1440.0, 880.0);
const GROWN: f32 = 1.4;
/// Sizes of the mock-up, at the base interface size. The page's sides; the blocks' columns.
const SIDE: f32 = 34.0;
const COLUMNS: usize = 3;
const GAP: f32 = 14.0;
/// A block's room above its heading and round its lines; its heading's lines and the room under
/// them. All fixed, so the lines from the crown are drawn without measuring.
const BLOCK_TOP: f32 = 14.0;
const BLOCK_PAD: f32 = 8.0;
const HEAD: f32 = 24.0;
const TOPIC: f32 = 22.0;
const SUB: f32 = 18.0;
const HEAD_END: f32 = 11.0;
/// An agent's lines: the room above, the two of them, the room below; how far in they start.
const ROW_TOP: f32 = 8.0;
const ROW_FIRST: f32 = 20.0;
const ROW_SECOND: f32 = 18.0;
const ROW: f32 = ROW_TOP + ROW_FIRST + ROW_SECOND + 9.0;
const INDENT: f32 = 33.0;
/// The room at the sides of a heading and of an agent's lines; a crown and a state's mark across,
/// and where the text under either starts.
const LINE_PAD: f32 = 9.0;
const CROWN: f32 = 15.0;
const MARK: f32 = 14.0;
const UNDER: f32 = 24.0;
/// The line from a crown: its corner, and a flowing dash and the room after it.
const CORNER: f32 = 10.0;
const DASH: f32 = 3.0;
const DASH_EVERY: f32 = 12.0;
/// How opaque what a block with nothing going on holds is, and its ground beside another's.
const RESTING: f32 = 0.84;
const GROUND: f32 = 0.035;
const GROUND_RESTING: f32 = 0.018;
/// How many are listed as cards before they take a line each; and how much of the window what
/// waits may take before it scrolls, so that the blocks keep some room.
const CARDS: usize = 2;
const ASKS_MOST: f32 = 0.42;

/// The page while it is open.
pub(super) struct Open {
    focus: FocusHandle,
    /// What had the keyboard as it opened, and the active pane then: the keyboard goes back there
    /// if both still stand.
    back: Option<WeakFocusHandle>,
    pane: PaneId,
    /// The agent under the mouse, in the strip or below it.
    hovered: Option<Who>,
    blocks: ScrollHandle,
    /// The tasks whose files were last asked for, and the read.
    wanted: Wanted,
    reading: Option<Task<()>>,
}

impl Open {
    fn lit(&self, who: &Who) -> bool {
        self.hovered.as_ref() == Some(who)
    }
}

/// How much larger than drawn for the page is in a window `width` by `height`.
fn growth(width: f32, height: f32) -> f32 {
    (width / DRAWN.0).min(height / DRAWN.1).clamp(1.0, GROWN)
}

/// Digits all as wide as each other.
fn even() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

/// How tall a block is, unscaled.
fn block_height(block: &Block) -> f32 {
    head_height(block) + ROW * block.rows.len() as f32 + BLOCK_PAD
}

/// A block's height above its first agent, unscaled.
fn head_height(block: &Block) -> f32 {
    let lines = match &block.lead {
        Some(lead) => SUB + lead.topic.as_ref().map_or(0.0, |_| TOPIC),
        None => 0.0,
    };
    BLOCK_TOP + HEAD + lines + HEAD_END
}

/// Which column each of the blocks, `heights` tall, goes in: one after another, the shortest.
fn columns(heights: &[f32]) -> [Vec<usize>; COLUMNS] {
    let mut columns: [Vec<usize>; COLUMNS] = Default::default();
    let mut tall = [0.0; COLUMNS];
    for (index, height) in heights.iter().enumerate() {
        let shortest = (1..COLUMNS).fold(0, |a, b| if tall[b] < tall[a] { b } else { a });
        columns[shortest].push(index);
        tall[shortest] += height + GAP;
    }
    columns
}

/// The line from a crown to one agent: down from `top`, round a corner and on to `end`.
#[derive(Clone, Copy)]
struct Wire {
    top: Point<f32>,
    end: Point<f32>,
    corner: f32,
}

impl Wire {
    /// How far down it goes before the corner.
    fn drop(&self) -> f32 {
        (self.end.y - self.corner - self.top.y).max(0.0)
    }

    fn bend(&self) -> f32 {
        self.corner * std::f32::consts::FRAC_PI_2
    }

    fn length(&self) -> f32 {
        self.drop() + self.bend() + (self.end.x - self.top.x - self.corner).max(0.0)
    }

    /// The point `along` it from the crown.
    fn at(&self, along: f32) -> Point<f32> {
        let (drop, bend) = (self.drop(), self.bend());
        if along <= drop {
            return point(self.top.x, self.top.y + along);
        }
        if along >= drop + bend {
            let on = along - drop - bend;
            return point(self.top.x + self.corner + on, self.end.y);
        }
        let (sin, cos) = ((along - drop) / self.corner).sin_cos();
        point(
            self.top.x + self.corner * (1.0 - cos),
            self.end.y - self.corner * (1.0 - sin),
        )
    }

    /// The stretch from `from` to `to` along it, as a line `width` wide from `origin`.
    fn stretch(&self, from: f32, to: f32, path: &mut gpui::PathBuilder, origin: Point<Pixels>) {
        let steps = ((to - from) / 2.0).ceil().max(1.0) as usize;
        let place = |along: f32| {
            let at = self.at(along);
            origin + point(px(at.x), px(at.y))
        };
        path.move_to(place(from));
        for step in 1..=steps {
            path.line_to(place(from + (to - from) * step as f32 / steps as f32));
        }
    }

    /// Where its dashes are, those that begin at `from` or later, `phase` of a dash's round along.
    fn dashes(&self, from: f32, phase: f32, scale: f32) -> Vec<(f32, f32)> {
        let (every, dash, length) = (DASH_EVERY * scale, DASH * scale, self.length());
        let mut dashes = Vec::new();
        let mut at = phase * every + (from / every).floor() * every;
        while at < length {
            if at >= from {
                dashes.push((at, (at + dash).min(length)));
            }
            at += every;
        }
        dashes
    }
}

/// `path` painted in `color`.
fn paint(path: gpui::PathBuilder, color: Hsla, window: &mut Window) {
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

impl PaddockWindow {
    /// ⌘⇧O, the title bar's button and the menu: opens the Overview, or closes it.
    pub(super) fn toggle_overview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.popup == Some(Popup::Overview) {
            self.close_popup(window, cx);
            return;
        }
        // Another popup's field goes with it: then the active pane has the keyboard after.
        let back = window.focused(cx).filter(|_| self.popup.is_none());
        self.let_go(Some(Popup::Overview));
        self.palette = None;
        self.chooser = Chooser::default();
        self.new_task = None;
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        self.overview = Some(Open {
            focus,
            back: back.map(|focus| focus.downgrade()),
            pane: self.workspace.active_pane(),
            hovered: None,
            blocks: ScrollHandle::new(),
            wanted: Wanted::new(),
            reading: None,
        });
        self.popup = Some(Popup::Overview);
        cx.notify();
    }

    /// Where the keyboard goes as the Overview closes: where it was, unless that has gone or
    /// another pane is the active one by now.
    pub(super) fn overview_back(&self) -> Option<FocusHandle> {
        let open = self.overview.as_ref()?;
        let back = open.back.as_ref()?.upgrade()?;
        (open.pane == self.workspace.active_pane()).then_some(back)
    }

    /// The Overview's own hold on the keyboard while it is open: a pane made or closed behind it
    /// does not take it.
    pub(super) fn overview_focus(&self) -> Option<FocusHandle> {
        let open = self.overview.as_ref()?;
        (self.popup == Some(Popup::Overview)).then(|| open.focus.clone())
    }

    /// A command about what the page covers: it closes first, then the command goes on.
    fn leave_overview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_popup(window, cx);
        cx.propagate();
    }

    /// Closes the page and shows `who` in a pane, as a click in its machine's sidebar would.
    pub(super) fn open_from_overview(
        &mut self,
        who: &Who,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(seat) = self.machine_seat(who.machine.as_deref()) else {
            return;
        };
        self.let_go(None);
        self.popup = None;
        self.switch(seat, window, cx);
        let metadata = self.sidebar.read(cx).metadata(&who.name);
        self.show_agent(&who.name, metadata, window, cx);
    }

    /// The agents behind the page are not looked at: a reply that comes to the active pane's
    /// stays new.
    pub(super) fn cover_sidebars(&self, cx: &mut Context<Self>) {
        let covered = self.popup == Some(Popup::Overview);
        for seat in 0..self.seats.len() {
            let sidebar = self.parts(seat).0.clone();
            sidebar.update(cx, |sidebar, _| sidebar.set_covered(covered));
        }
    }

    /// Reads the task files of the agents on show when they are labelled with others than last
    /// time, off the UI thread.
    fn read_task_files(&mut self, cx: &mut Context<Self>) {
        let wanted = overview::wanted(self.local_sidebar().read(cx).panel());
        let Some(open) = self.overview.as_mut().filter(|open| open.wanted != wanted) else {
            return;
        };
        open.wanted = wanted.clone();
        open.reading = Some(cx.spawn(async move |this, cx| {
            let read = cx.background_spawn(async move { overview::read_files(&wanted) });
            let files: Files = read.await;
            this.update(cx, |this, cx| {
                this.task_files = files;
                cx.notify();
            })
            .ok();
        }));
    }

    /// What the page says now.
    fn overview_page(&self, cx: &gpui::App) -> Page {
        let here = self.local_sidebar().read(cx);
        let away: Vec<Away> = (1..self.seats.len())
            .filter_map(|seat| {
                let link = self.machines.link(seat)?;
                let label = match switcher_status(link, Instant::now()).0 {
                    Some(trouble) => format!("{} · {trouble}", link.label()),
                    None => link.label(),
                };
                Some(Away {
                    name: &link.name,
                    label,
                    panel: self.parts(seat).0.read(cx).panel(),
                })
            })
            .collect();
        overview::page(
            here.panel(),
            here.read_error(),
            &away,
            &self.task_files,
            now(),
        )
    }

    /// The Overview, over the whole window.
    pub(super) fn overview_panel(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        self.read_task_files(cx);
        let page = self.overview_page(cx);
        let open = self.overview.as_ref()?;
        let window_size = window.viewport_size().map(f32::from);
        let base = UiFont::get(cx);
        let ui = UiFont {
            size: base.size * growth(window_size.width, window_size.height),
            ..base.clone()
        };
        let ground = hsla(self.theme.bg(|t| t.agents_bg), 1.0);
        let most = window_size.height * ASKS_MOST;
        let body = div()
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .gap(ui.px(16.0))
            .px(ui.px(SIDE))
            .pb(ui.px(20.0))
            .child(self.overview_asks(&page.asks, open, most, &ui, cx))
            .child(self.overview_blocks(&page, open, ground, &ui, cx))
            .children(self.overview_foot(&page, open, &ui, cx));
        let panel = div()
            .id("overview")
            .track_focus(&open.focus)
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .flex_col()
            .bg(ground)
            .text_size(ui.px(13.0))
            .line_height(relative(1.45))
            .text_color(self.fg(|t| t.agents_text))
            .on_action(
                cx.listener(|this, _: &menu::ClosePane, window, cx| this.close_popup(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &menu::CloseTab, window, cx| this.close_popup(window, cx)),
            );
        macro_rules! closes_first {
            ($panel:expr, $($action:ident),*) => {
                $panel$(.on_action(cx.listener(|this, _: &menu::$action, window, cx| {
                    this.leave_overview(window, cx)
                })))*
            };
        }
        let panel = closes_first!(
            panel,
            NewShell,
            StopAgent,
            ShowVoiceHub,
            NewWorkspace,
            ToggleFold,
            ToggleSortByName,
            ToggleSidebar,
            ToggleRightSidebar,
            ZoomPane,
            NextTab,
            PreviousTab,
            Tab1,
            Tab2,
            Tab3,
            Tab4,
            Tab5,
            Tab6,
            Tab7,
            Tab8,
            Tab9
        );
        Some(
            panel
                .child(self.overview_bar(window.is_fullscreen(), &base, &ui, cx))
                .child(self.overview_pulse(&page, open, &ui, cx))
                .child(body),
        )
    }

    /// Its title bar: the window is moved by it, and the way back at its right. Its height and where
    /// its title starts go by the traffic lights, so by the interface font as it is, `base`; what
    /// the bar would have grown is left under it.
    fn overview_bar(
        &self,
        full_screen: bool,
        base: &UiFont,
        ui: &UiFont,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let pet = self.pet.is_some();
        let cap = self.fg(|t| t.agents_text).opacity(0.1);
        let lit = self.fg(|t| t.agents_text).opacity(0.06);
        div()
            .id("overview-bar")
            .flex_shrink_0()
            .flex()
            .items_center()
            .h(px(title_bar_height(base, pet)))
            .mb(px(title_bar_height(ui, pet) - title_bar_height(base, pet)))
            .pl(px(sidebar::title_start(full_screen, base)))
            .pr(ui.px(18.0))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, _| {
                    this.dragging = event.click_count < 2;
                    if event.click_count == 2 {
                        window.titlebar_double_click();
                    }
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.dragging = false),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, _| {
                if this.dragging && event.pressed_button == Some(MouseButton::Left) {
                    this.dragging = false;
                    window.start_window_move();
                }
            }))
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(self.fg(|t| t.bright))
                    .child("Overview"),
            )
            .child(
                div()
                    .id("overview-back")
                    .flex()
                    .items_center()
                    .gap(ui.px(6.0))
                    .px(ui.px(6.0))
                    .py(ui.px(3.0))
                    .rounded(ui.px(6.0))
                    .cursor_pointer()
                    .hover(move |style| style.bg(lit))
                    .text_size(ui.px(11.5))
                    .text_color(self.fg(|t| t.agents_dim))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .px(ui.px(6.0))
                            .rounded(ui.px(5.0))
                            .bg(cap)
                            .text_size(ui.px(11.0))
                            .child("esc"),
                    )
                    .child("Back to panes")
                    .on_click(
                        cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.close_popup(window, cx)
                        }),
                    ),
            )
    }

    /// The three numbers and the strip.
    fn overview_pulse(&self, page: &Page, open: &Open, ui: &UiFont, cx: &mut Context<Self>) -> Div {
        let dim = self.fg(|t| t.agents_dim);
        let number = |count: usize, words: &'static str, state: State| {
            let none = count == 0;
            div()
                .flex_shrink_0()
                .flex()
                .items_baseline()
                .gap(ui.px(9.0))
                .child(
                    div()
                        .text_size(ui.px(46.0))
                        .line_height(relative(1.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .font_features(even())
                        .text_color(if none {
                            self.fg(|t| t.agents_faint)
                        } else {
                            self.fg(state.color())
                        })
                        .child(count.to_string()),
                )
                .child(
                    div()
                        .text_size(ui.px(14.0))
                        .text_color(if none {
                            self.fg(|t| t.agents_dimmer)
                        } else {
                            dim
                        })
                        .child(words),
                )
        };
        let cells = page.strip.iter().enumerate().map(|(index, cell)| {
            let color = self.fg(cell.state.color());
            let lit = open.lit(&cell.who);
            let quiet = cell.state == State::Idle && !lit;
            let who = cell.who.clone();
            let tip = BarTip {
                text: cell.label.clone().into(),
                keys: String::new(),
                size: ui.px(11.5),
                color: self.fg(|t| t.agents_text),
                dim,
                background: hsla(self.theme.bg(|t| t.agents_bg), 1.0),
                border: self.fg(|t| t.agents_rule),
            };
            // Taller than it looks, so that it is easy to point at.
            div()
                .id(("overview-cell", index))
                .flex_1()
                .min_w(px(0.0))
                .h_full()
                .flex()
                .items_center()
                .on_hover(self.overview_hover(who, cx))
                .tooltip(move |_, cx| cx.new(|_| tip.clone()).into())
                .child(
                    div()
                        .w_full()
                        .h(ui.px(if lit { 12.0 } else { 8.0 }))
                        .rounded(ui.px(4.0))
                        .bg(color.opacity(if quiet { 0.4 } else { 1.0 })),
                )
        });
        let needs = if page.needs == 1 {
            "needs you"
        } else {
            "need you"
        };
        div()
            .flex_shrink_0()
            .flex()
            .items_end()
            .gap(ui.px(34.0))
            .px(ui.px(SIDE))
            .pt(ui.px(8.0))
            .pb(ui.px(18.0))
            .child(number(page.needs, needs, State::Waiting))
            .child(number(page.working, "working", State::Working))
            .child(number(page.idle, "idle", State::Idle))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .items_center()
                    .gap(ui.px(3.0))
                    .h(ui.px(20.0))
                    .mb(ui.px(4.0))
                    .children(cells),
            )
    }

    /// The mouse came onto something of `who`'s, or left it.
    fn overview_hover(
        &self,
        who: Who,
        cx: &mut Context<Self>,
    ) -> impl Fn(&bool, &mut Window, &mut gpui::App) + 'static {
        cx.listener(move |this, on: &bool, _, cx| {
            let Some(open) = &mut this.overview else {
                return;
            };
            let next = match on {
                true => Some(who.clone()),
                false if open.lit(&who) => None,
                false => return,
            };
            if open.hovered != next {
                open.hovered = next;
                cx.notify();
            }
        })
    }

    /// What a click on something of `who`'s does: its pane.
    fn overview_go(
        &self,
        who: Who,
        cx: &mut Context<Self>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static {
        cx.listener(move |this, _: &ClickEvent, window, cx| {
            cx.stop_propagation();
            this.open_from_overview(&who, window, cx)
        })
    }

    /// Who waits for the user: one or two as cards, more as a line each.
    fn overview_asks(
        &self,
        asks: &[Ask],
        open: &Open,
        most: f32,
        ui: &UiFont,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if asks.is_empty() {
            return div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(ui.px(9.0))
                .text_color(self.fg(|t| t.agents_dim))
                .child(
                    div()
                        .size(ui.px(8.0))
                        .rounded_full()
                        .bg(self.fg(State::Idle.color())),
                )
                .child("Nobody is waiting for you.")
                .into_any_element();
        }
        let area = div()
            .id("overview-asks")
            .flex_shrink_0()
            .max_h(px(most))
            .overflow_y_scroll();
        if asks.len() <= CARDS {
            let cards = asks
                .iter()
                .enumerate()
                .map(|(index, ask)| self.overview_card(index, ask, open, ui, cx));
            let cards: Vec<_> = cards.collect();
            return area
                .flex()
                .items_start()
                .gap(ui.px(12.0))
                .children(cards)
                // One alone is as wide as each of two.
                .when(asks.len() == 1, |area| area.child(div().flex_1()))
                .into_any_element();
        }
        let amber = self.fg(State::Waiting.color());
        let lines = asks
            .iter()
            .enumerate()
            .map(|(index, ask)| self.overview_line(index, ask, open, ui, cx));
        let lines: Vec<_> = lines.collect();
        area.border_1()
            .border_color(amber.opacity(0.42))
            .rounded(ui.px(14.0))
            .bg(amber.opacity(0.08))
            .p(ui.px(5.0))
            .children(lines)
            .into_any_element()
    }

    /// The colour of someone waiting, or in error.
    fn ask_tone(&self, ask: &Ask) -> Hsla {
        let state = if ask.error {
            State::Error
        } else {
            State::Waiting
        };
        self.fg(state.color())
    }

    /// Marks what corral cut short.
    fn incomplete(&self, tone: Hsla, ui: &UiFont) -> Div {
        div()
            .flex_shrink_0()
            .px(ui.px(6.0))
            .rounded(ui.px(5.0))
            .bg(tone.opacity(0.16))
            .text_size(ui.px(11.0))
            .text_color(tone)
            .child("Incomplete")
    }

    /// A small filled button, `Open pane` for someone waiting.
    fn ask_button(
        &self,
        index: usize,
        ask: &Ask,
        ui: &UiFont,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let who = ask.who.clone()?;
        let ink = hsla(self.theme.bg(|t| t.agents_bg), 1.0);
        Some(
            div()
                .id(("overview-ask-open", index))
                .flex_shrink_0()
                .px(ui.px(13.0))
                .py(ui.px(4.0))
                .rounded(ui.px(8.0))
                .bg(self.ask_tone(ask))
                .cursor_pointer()
                .hover(|style| style.opacity(0.88))
                .text_size(ui.px(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(ink)
                .child("Open pane")
                .on_click(self.overview_go(who, cx)),
        )
    }

    fn overview_card(
        &self,
        index: usize,
        ask: &Ask,
        open: &Open,
        ui: &UiFont,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let tone = self.ask_tone(ask);
        let lit = ask.who.as_ref().is_some_and(|who| open.lit(who));
        let wash = |share: f32| tone.opacity(share);
        let asked = ask.asks.iter().map(|(text, options)| {
            div()
                .flex()
                .flex_col()
                .gap(ui.px(8.0))
                .child(
                    div()
                        .text_size(ui.px(15.0))
                        .text_color(self.fg(|t| t.bright))
                        .child(text.clone()),
                )
                .when(!options.is_empty(), |asked| {
                    asked.child(div().flex().flex_wrap().gap(ui.px(7.0)).children(
                        options.iter().map(|option| {
                            div()
                                .max_w_full()
                                .px(ui.px(10.0))
                                .py(ui.px(3.0))
                                .rounded(ui.px(8.0))
                                .border_1()
                                .border_color(wash(0.32))
                                .text_size(ui.px(12.0))
                                .text_color(self.fg(|t| t.agents_text))
                                .child(option.clone())
                        }),
                    ))
                })
        });
        let code = ask.code.as_ref().map(|code| {
            let text = if ask.cut {
                format!("{code}…")
            } else {
                code.clone()
            };
            div().flex().child(
                div()
                    .min_w(px(0.0))
                    .px(ui.px(9.0))
                    .py(ui.px(5.0))
                    .rounded(ui.px(7.0))
                    .bg(gpui::black().opacity(self.theme.shade(0.32)))
                    .font(mono_font(&self.template))
                    .text_size(ui.px(13.0))
                    .text_color(tone)
                    .child(text),
            )
        });
        div()
            .id(("overview-ask", index))
            .flex_1()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .gap(ui.px(9.0))
            .pt(ui.px(13.0))
            .px(ui.px(16.0))
            .pb(ui.px(14.0))
            .border_1()
            .border_color(wash(if lit { 0.9 } else { 0.42 }))
            .rounded(ui.px(14.0))
            .bg(gpui::linear_gradient(
                180.0,
                gpui::linear_color_stop(wash(0.15), 0.0),
                gpui::linear_color_stop(wash(0.07), 1.0),
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(ui.px(8.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(tone)
                    .child(self.ask_mark(("overview-ask-mark", index).into(), ask, ui))
                    .child(div().min_w(px(0.0)).truncate().child(ask.label.clone()))
                    .when(ask.cut, |who| who.child(self.incomplete(tone, ui)))
                    .child(div().flex_1())
                    .child(
                        div()
                            .flex_shrink_0()
                            .font_features(even())
                            .child(ask.time.clone()),
                    ),
            )
            .children(asked)
            .children(code)
            .child(
                div()
                    .flex()
                    .justify_end()
                    .children(self.ask_button(index, ask, ui, cx)),
            )
    }

    fn overview_line(
        &self,
        index: usize,
        ask: &Ask,
        open: &Open,
        ui: &UiFont,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let tone = self.ask_tone(ask);
        let lit = ask.who.as_ref().is_some_and(|who| open.lit(who));
        let hover = tone.opacity(0.1);
        let (first, more) = match ask.asks.split_first() {
            Some(((text, _), [])) => (text.clone(), String::new()),
            Some(((text, _), rest)) => (text.clone(), format!("+{} more", rest.len())),
            None => Default::default(),
        };
        let code = ask.code.as_ref().map(|code| {
            // One line: the whole of it, its line breaks as spaces.
            let line = code.split_whitespace().collect::<Vec<_>>().join(" ");
            div()
                .min_w(px(0.0))
                .flex_shrink(1.0)
                .truncate()
                .font(mono_font(&self.template))
                .text_size(ui.px(12.0))
                .text_color(tone)
                .child(if ask.cut { format!("{line}…") } else { line })
        });
        div()
            .id(("overview-ask", index))
            .flex()
            .items_center()
            .gap(ui.px(10.0))
            .h(ui.px(36.0))
            .pl(ui.px(10.0))
            .pr(ui.px(6.0))
            .rounded(ui.px(9.0))
            .when(lit, |line| line.bg(hover))
            .hover(move |style| style.bg(hover))
            .child(self.ask_mark(("overview-ask-mark", index).into(), ask, ui))
            .child(
                div()
                    .flex_shrink_0()
                    .w(ui.px(190.0))
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(tone)
                    .child(ask.label.clone()),
            )
            .child(
                div()
                    .min_w(px(0.0))
                    // The question gives way; the few words before a command do not.
                    .flex_shrink(if code.is_some() { 0.0 } else { 1.0 })
                    .truncate()
                    .text_color(self.fg(|t| t.bright))
                    .child(first),
            )
            .children(code)
            .when(!more.is_empty(), |line| {
                line.child(
                    div()
                        .flex_shrink_0()
                        .text_size(ui.px(12.0))
                        .text_color(self.fg(|t| t.agents_dim))
                        .child(more),
                )
            })
            .when(ask.cut, |line| line.child(self.incomplete(tone, ui)))
            .child(div().flex_1())
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(ui.px(12.0))
                    .font_features(even())
                    .text_color(tone)
                    .child(ask.time.clone()),
            )
            .children(self.ask_button(index, ask, ui, cx))
    }

    fn ask_mark(&self, id: gpui::ElementId, ask: &Ask, ui: &UiFont) -> AnyElement {
        let state = if ask.error {
            State::Error
        } else {
            State::Waiting
        };
        self.state_mark(id, state, ui)
    }

    /// A state's mark: the turning ring of one at work, the beating dot of one that waits, a
    /// smaller dot for the rest.
    fn state_mark(&self, id: gpui::ElementId, state: State, ui: &UiFont) -> AnyElement {
        let color = self.fg(state.color());
        let size = ui.px(MARK);
        let still = reduce_motion::on();
        let every = |ms| {
            Animation::new(Duration::from_millis(ms))
                .repeat_synced()
                .with_max_fps(30.0)
        };
        let mark = div()
            .flex_shrink_0()
            .relative()
            .size(size)
            .flex()
            .items_center()
            .justify_center();
        let ring = |data| svg().data(data).absolute().size(size);
        match state {
            State::Working => {
                let arc = ring(SPIN_ARC).text_color(color);
                mark.child(ring(SPIN_TRACK).text_color(color.opacity(0.25)))
                    .child(if still {
                        arc.into_any_element()
                    } else {
                        arc.with_animation(id, every(1100), |arc, turn| {
                            arc.with_transformation(Transformation::rotate(percentage(turn)))
                        })
                        .into_any_element()
                    })
            }
            State::Waiting => {
                let dot = div().size(ui.px(12.0)).rounded_full().bg(color);
                let reach = ui.scale(5.0);
                mark.child(if still {
                    dot.into_any_element()
                } else {
                    dot.with_animation(id, every(1600), move |dot, at| {
                        let out = ease_in_out(1.0 - (2.0 * at - 1.0).abs());
                        dot.shadow(vec![BoxShadow {
                            color: color.opacity(0.2),
                            offset: point(px(0.0), px(0.0)),
                            blur_radius: px(0.0),
                            spread_radius: px(reach * out),
                            inset: false,
                        }])
                    })
                    .into_any_element()
                })
            }
            _ => mark.child(div().size(ui.px(8.0)).rounded_full().bg(color)),
        }
        .into_any_element()
    }

    /// The repositories with something going on, in three columns that scroll together.
    fn overview_blocks(
        &self,
        page: &Page,
        open: &Open,
        ground: Hsla,
        ui: &UiFont,
        cx: &mut Context<Self>,
    ) -> Div {
        let heights: Vec<f32> = page.blocks.iter().map(block_height).collect();
        let columns = columns(&heights).map(|column| {
            let blocks: Vec<_> = column
                .into_iter()
                .map(|index| self.overview_block(index, &page.blocks[index], open, ui, cx))
                .collect();
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(ui.px(GAP))
                .children(blocks)
        });
        let more = open.blocks.max_offset().y + open.blocks.offset().y > px(1.0);
        div()
            .relative()
            .flex_1()
            .min_h(px(0.0))
            .when(page.strip.is_empty(), |area| {
                area.text_color(self.fg(|t| t.agents_dimmer))
                    .child("No agents are running.")
            })
            .child(
                div()
                    .id("overview-blocks")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&open.blocks)
                    .child(div().flex().items_start().gap(ui.px(GAP)).children(columns)),
            )
            // What goes on below fades out.
            .when(more, |area| {
                area.child(
                    div()
                        .absolute()
                        .bottom_0()
                        .left_0()
                        .w_full()
                        .h(ui.px(46.0))
                        .bg(gpui::linear_gradient(
                            180.0,
                            gpui::linear_color_stop(ground.opacity(0.0), 0.0),
                            gpui::linear_color_stop(ground, 1.0),
                        )),
                )
            })
    }

    fn overview_block(
        &self,
        index: usize,
        block: &Block,
        open: &Open,
        ui: &UiFont,
        cx: &mut Context<Self>,
    ) -> Div {
        let text = self.fg(|t| t.agents_text);
        // Fainter with nothing going on, until the mouse is on it or on one of its cells.
        let rests = block.rests() && !block.members().any(|row| open.lit(&row.who));
        let group: SharedString = format!("overview-block-{index}").into();
        let border = if block.has(State::Error) {
            self.fg(State::Error.color()).opacity(0.5)
        } else if block.has(State::Waiting) {
            self.fg(State::Waiting.color()).opacity(0.5)
        } else {
            self.fg(|t| t.agents_rule)
        };
        let rows: Vec<_> = block
            .rows
            .iter()
            .enumerate()
            .map(|(at, row)| self.overview_row((index, at), row, open, ui, cx))
            .collect();
        let head = match &block.lead {
            Some(lead) => self.overview_lead(index, &block.name, lead, open, ui, cx),
            None => div()
                .id(("overview-lead", index))
                .px(ui.px(LINE_PAD))
                .child(self.block_name(&block.name, ui).h(ui.px(HEAD))),
        };
        div()
            .relative()
            .h(px(ui.scale(block_height(block)) + 2.0))
            .overflow_hidden()
            .border_1()
            .border_color(border)
            .rounded(ui.px(16.0))
            .bg(text.opacity(if rests { GROUND_RESTING } else { GROUND }))
            .group(group.clone())
            .child(
                div()
                    .relative()
                    .size_full()
                    .pt(ui.px(BLOCK_TOP))
                    .px(ui.px(BLOCK_PAD))
                    .when(rests, |inside| {
                        inside
                            .opacity(RESTING)
                            .group_hover(group, |style| style.opacity(1.0))
                    })
                    .when(block.lead.is_some() && !block.rows.is_empty(), |inside| {
                        inside.child(self.overview_wires(index, block, open, ui))
                    })
                    .child(head.h(ui.px(head_height(block) - BLOCK_TOP)))
                    .child(
                        div()
                            .when(block.lead.is_some(), |rows| rows.pl(ui.px(INDENT)))
                            .children(rows),
                    ),
            )
    }

    fn block_name(&self, name: &str, ui: &UiFont) -> Div {
        div()
            .min_w(px(0.0))
            .truncate()
            .text_size(ui.px(18.0))
            .line_height(ui.px(HEAD))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(self.fg(|t| t.bright))
            .child(name.to_owned())
    }

    /// Which program runs an agent.
    fn kind_chip(&self, row: &Row, ui: &UiFont) -> Option<Div> {
        let kind = row.kind.as_ref()?;
        Some(
            div()
                .flex_shrink_0()
                .px(ui.px(5.0))
                .rounded(ui.px(5.0))
                .border_1()
                .border_color(self.fg(|t| t.agents_rule))
                .text_size(ui.px(11.0))
                .line_height(ui.px(15.0))
                .text_color(self.fg(|t| t.agents_dimmer))
                .child(kind.clone()),
        )
    }

    /// The controller at a block's head: the repository's name beside its crown, how it is doing,
    /// what it is busy with and the tool it runs or its last reply.
    fn overview_lead(
        &self,
        index: usize,
        name: &str,
        lead: &Row,
        open: &Open,
        ui: &UiFont,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let accent = self.fg(|t| t.agents_accent);
        let wash = accent.opacity(0.09);
        let words = match lead.time.as_str() {
            "" => lead.words.to_owned(),
            time => format!("{} {time}", lead.words),
        };
        let line = |high: f32| {
            div()
                .h(ui.px(high))
                .line_height(ui.px(high))
                .pl(ui.px(UNDER))
                .truncate()
        };
        div()
            .id(("overview-lead", index))
            .px(ui.px(LINE_PAD))
            .rounded(ui.px(10.0))
            .cursor_pointer()
            .when(open.lit(&lead.who), |head| head.bg(wash))
            .hover(move |style| style.bg(wash))
            .on_hover(self.overview_hover(lead.who.clone(), cx))
            .on_click(self.overview_go(lead.who.clone(), cx))
            .child(
                div()
                    .h(ui.px(HEAD))
                    .flex()
                    .items_center()
                    .gap(ui.px(9.0))
                    .child(crown(accent, Some(accent), ui.scale(CROWN)))
                    .child(self.block_name(name, ui))
                    .children(self.kind_chip(lead, ui))
                    .child(div().flex_1())
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap(ui.px(7.0))
                            .text_size(ui.px(12.0))
                            .font_features(even())
                            .text_color(self.fg(lead.state.color()))
                            .child(self.state_mark(
                                ("overview-lead-mark", index).into(),
                                lead.state,
                                ui,
                            ))
                            .child(words),
                    ),
            )
            .children(
                lead.topic
                    .as_ref()
                    .map(|topic| line(TOPIC).child(topic.clone())),
            )
            .child(
                line(SUB)
                    .text_size(ui.px(12.0))
                    .text_color(self.fg(|t| t.agents_dimmer))
                    .child(lead.now.clone()),
            )
    }

    /// An agent under its controller: its task, how long, and the tool it runs or its last reply;
    /// under the mouse, the ways to its pane and its task file instead of the time.
    fn overview_row(
        &self,
        (block, at): (usize, usize),
        row: &Row,
        open: &Open,
        ui: &UiFont,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let id = |part: &str| -> SharedString { format!("overview-{part}-{block}-{at}").into() };
        let accent = self.fg(|t| t.agents_accent);
        let lit = open.lit(&row.who);
        let color = self.fg(row.state.color());
        let button = |part: &str, words: &'static str| {
            div()
                .id(id(part))
                .flex_shrink_0()
                .flex()
                .items_center()
                .h(ui.px(ROW_FIRST))
                .px(ui.px(8.0))
                .rounded(ui.px(6.0))
                .border_1()
                .cursor_pointer()
                .hover(|style| style.opacity(0.88))
                .text_size(ui.px(11.5))
                .child(words)
        };
        let right = div().flex_shrink_0().flex().items_center();
        let right = if lit {
            right
                .gap(ui.px(6.0))
                .child(
                    button("open", "Open pane")
                        .border_color(accent)
                        .bg(accent)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(hsla(self.theme.bg(|t| t.agents_bg), 1.0))
                        .on_click(self.overview_go(row.who.clone(), cx)),
                )
                .children(row.file.clone().map(|file| {
                    button("file", "Task file")
                        .border_color(self.fg(|t| t.agents_rule))
                        .bg(accent.opacity(0.1))
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            cx.open_with_system(&file);
                        })
                }))
        } else {
            let time = if row.time.is_empty() {
                row.words.to_owned()
            } else {
                row.time.clone()
            };
            right
                .gap(ui.px(8.0))
                .children(self.kind_chip(row, ui))
                .child(
                    div()
                        .text_size(ui.px(12.0))
                        .font_features(even())
                        .text_color(color)
                        .child(time),
                )
        };
        div()
            .id(id("row"))
            .h(ui.px(ROW))
            .pt(ui.px(ROW_TOP))
            .px(ui.px(LINE_PAD))
            .rounded(ui.px(10.0))
            .cursor_pointer()
            .when(lit, |line| line.bg(accent.opacity(0.09)))
            .on_hover(self.overview_hover(row.who.clone(), cx))
            .on_click(self.overview_go(row.who.clone(), cx))
            .child(
                div()
                    .h(ui.px(ROW_FIRST))
                    .flex()
                    .items_center()
                    .gap(ui.px(8.0))
                    .child(self.state_mark(id("mark").into(), row.state, ui))
                    .children(row.id.as_ref().map(|task| {
                        div()
                            .flex_shrink_0()
                            .text_size(ui.px(12.0))
                            .font_features(even())
                            .text_color(self.fg(|t| t.agents_dim))
                            .child(task.clone())
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .truncate()
                            .text_color(self.fg(|t| t.bright))
                            .child(row.title.clone()),
                    )
                    .child(right),
            )
            .child(
                div()
                    .h(ui.px(ROW_SECOND))
                    .line_height(ui.px(ROW_SECOND))
                    .pl(ui.px(UNDER))
                    .truncate()
                    .text_size(ui.px(12.0))
                    .text_color(self.fg(|t| t.agents_dimmer))
                    .child(row.now.clone()),
            )
    }

    /// The lines from the crown to each agent under it, flowing to those at work; under the text.
    fn overview_wires(&self, index: usize, block: &Block, open: &Open, ui: &UiFont) -> AnyElement {
        let s = ui.scale(1.0);
        let top = point(
            (BLOCK_PAD + LINE_PAD + CROWN / 2.0) * s,
            (BLOCK_TOP + (HEAD + CROWN) / 2.0 + 4.0) * s,
        );
        let first = head_height(block) + ROW_TOP + ROW_FIRST / 2.0;
        let end = BLOCK_PAD + INDENT + LINE_PAD - 5.0;
        let wires: Vec<(Wire, State, bool)> = block
            .rows
            .iter()
            .enumerate()
            .map(|(at, row)| {
                let end = point(end * s, (first + ROW * at as f32) * s);
                let corner = CORNER * s;
                (Wire { top, end, corner }, row.state, open.lit(&row.who))
            })
            .collect();
        let trunk = self.fg(|t| t.agents_rule);
        let blue = self.fg(State::Working.color());
        let arms: Vec<(Wire, Hsla, f32)> = wires
            .iter()
            .map(|(wire, state, lit)| {
                let color = match state {
                    State::Working => blue.opacity(0.3),
                    State::Idle | State::Reply => self.fg(|t| t.agents_faint),
                    _ => self.fg(state.color()),
                };
                (*wire, color, if *lit { 3.0 } else { 1.6 } * s)
            })
            .collect();
        let still = canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                if let Some((last, ..)) = arms.last() {
                    let mut path = gpui::PathBuilder::stroke(px(1.6 * s));
                    last.stretch(0.0, last.drop(), &mut path, bounds.origin);
                    paint(path, trunk, window);
                }
                for (wire, color, width) in &arms {
                    let mut path = gpui::PathBuilder::stroke(px(*width));
                    wire.stretch(wire.drop(), wire.length(), &mut path, bounds.origin);
                    paint(path, *color, window);
                }
            },
        )
        .size_full();
        let layer = || div().absolute().top_0().left_0().size_full();
        // Down the trunk once, as far as the last at work; then out along each arm.
        let working: Vec<Wire> = wires
            .into_iter()
            .filter(|(_, state, _)| *state == State::Working)
            .map(|(wire, ..)| wire)
            .collect();
        let flow = move |phase: Option<f32>| {
            let working = working.clone();
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    let mut path = gpui::PathBuilder::stroke(px(2.2 * s));
                    for (at, wire) in working.iter().enumerate() {
                        let from = if at + 1 == working.len() {
                            0.0
                        } else {
                            wire.drop()
                        };
                        match phase {
                            Some(phase) => {
                                for (a, b) in wire.dashes(from, phase, s) {
                                    wire.stretch(a, b, &mut path, bounds.origin);
                                }
                            }
                            // Without motion, only the colour says it.
                            None => wire.stretch(from, wire.length(), &mut path, bounds.origin),
                        }
                    }
                    paint(path, blue, window);
                },
            )
            .size_full()
        };
        let any = block.rows.iter().any(|row| row.state == State::Working);
        layer()
            .child(still)
            .when(any, |wires| {
                if reduce_motion::on() {
                    return wires.child(layer().child(flow(None)));
                }
                wires.child(
                    layer().with_animation(
                        ("overview-flow", index),
                        Animation::new(Duration::from_secs(1))
                            .repeat_synced()
                            .with_max_fps(30.0),
                        move |layer, phase| layer.child(flow(Some(phase))),
                    ),
                )
            })
            .into_any_element()
    }

    /// The foot: the other machines, a line each; nothing without one.
    fn overview_foot(
        &self,
        page: &Page,
        open: &Open,
        ui: &UiFont,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let mut lines: Vec<Div> = Vec::new();
        for (at, machine) in page.machines.iter().enumerate() {
            let chips: Vec<_> = machine
                .rows
                .iter()
                .enumerate()
                .map(|(index, row)| self.remote_chip((at, index), row, open, ui, cx))
                .collect();
            lines.push(self.foot_line(format!("Remote · {}", machine.label), chips, ui));
        }
        (!lines.is_empty()).then(|| {
            div()
                .flex_shrink_0()
                .flex()
                .flex_col()
                .gap(ui.px(9.0))
                .children(lines)
        })
    }

    fn foot_line(&self, label: String, chips: Vec<Stateful<Div>>, ui: &UiFont) -> Div {
        div()
            .flex()
            .items_start()
            .gap(ui.px(8.0))
            .child(
                div()
                    .flex_shrink_0()
                    .w(ui.px(128.0))
                    .py(ui.px(5.0))
                    .text_color(self.fg(|t| t.agents_dimmer))
                    .child(label),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_wrap()
                    .gap(ui.px(8.0))
                    .children(chips),
            )
    }

    fn foot_chip(&self, id: SharedString, lit: bool, ui: &UiFont) -> Stateful<Div> {
        let text = self.fg(|t| t.agents_text);
        let edge = self.fg(|t| t.agents_dimmer);
        div()
            .id(id)
            .max_w_full()
            .flex()
            .items_center()
            .gap(ui.px(8.0))
            .px(ui.px(11.0))
            .py(ui.px(4.0))
            .rounded(ui.px(9.0))
            .border_1()
            .border_color(if lit {
                self.fg(|t| t.agents_accent)
            } else {
                self.fg(|t| t.agents_rule)
            })
            .bg(text.opacity(0.03))
            .text_color(self.fg(|t| t.agents_dim))
            .cursor_pointer()
            .when(!lit, |chip| {
                chip.hover(move |style| style.border_color(edge))
            })
    }

    fn remote_chip(
        &self,
        (machine, index): (usize, usize),
        row: &Row,
        open: &Open,
        ui: &UiFont,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let id = format!("overview-remote-{machine}-{index}");
        self.foot_chip(id.clone().into(), open.lit(&row.who), ui)
            .on_hover(self.overview_hover(row.who.clone(), cx))
            .on_click(self.overview_go(row.who.clone(), cx))
            .child(self.state_mark(
                SharedString::from(format!("{id}-mark")).into(),
                row.state,
                ui,
            ))
            .child(
                div()
                    .min_w(px(0.0))
                    .truncate()
                    .text_color(self.fg(|t| t.agents_text))
                    .child(row.label()),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .font_features(even())
                    .child(if row.time.is_empty() {
                        row.words.to_owned()
                    } else {
                        row.time.clone()
                    }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_grows_with_the_window_to_a_point_and_never_shrinks() {
        for (width, height, grown) in [
            (1440.0, 880.0, 1.0),
            (1000.0, 1200.0, 1.0),
            (1728.0, 1100.0, 1.2),
            (2560.0, 968.0, 1.1),
            (2045.0, 1275.0, 1.4),
            (5120.0, 2880.0, 1.4),
        ] {
            assert!(
                (growth(width, height) - grown).abs() < 1e-3,
                "{width} × {height}"
            );
        }
    }

    #[test]
    fn a_block_goes_in_the_shortest_column() {
        assert_eq!(
            columns(&[300.0, 100.0, 200.0, 50.0, 10.0]),
            [vec![0], vec![1, 3, 4], vec![2]]
        );
    }

    #[test]
    fn a_line_goes_from_the_crown_to_its_agent_and_its_dashes_stay_on_it() {
        let wire = Wire {
            top: point(10.0, 20.0),
            end: point(40.0, 100.0),
            corner: 10.0,
        };
        assert_eq!(wire.at(0.0), wire.top);
        let end = wire.at(wire.length());
        assert!((end.x - 40.0).abs() < 0.01 && (end.y - 100.0).abs() < 0.01);
        for phase in [0.0, 0.4, 0.99] {
            let dashes = wire.dashes(wire.drop(), phase, 1.0);
            assert!(!dashes.is_empty());
            for (from, to) in dashes {
                assert!(from >= wire.drop() && to <= wire.length() && from < to);
            }
        }
    }
}
