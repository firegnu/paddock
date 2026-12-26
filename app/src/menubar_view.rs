//! The panel under paddock's menu bar icon as it is drawn (DESIGN §13 P5-217), by the approved
//! mock-up (`docs/设计稿/P5-217-菜单栏面板/menubar.html`): the Overview's sentence, who waits and
//! what they ask, new replies, those at work, Quit (P5-220) and the way to the Overview.
//! What it lists is `menubar.rs`'s; its window and actions are `menubar_item.rs`'s.
use crate::{
    fonts::UiFont,
    menu,
    menubar::{Asking, Go, Line, Panel},
    overview::State,
    quota::Limit,
    quota_view,
    theme::Theme,
    view::hsla,
};
use gpui::{
    ClickEvent, Context, Div, EventEmitter, FocusHandle, Focusable, Font, FontFeatures, FontWeight,
    HighlightStyle, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render,
    ScrollHandle, Stateful, StatefulInteractiveElement as _, Styled as _, StyledText, Window,
    canvas, div, prelude::FluentBuilder as _, px, relative,
};
use std::rc::Rc;

/// How wide the panel is, at the base interface size.
pub const WIDTH: f32 = 364.0;
/// A row's sides inside the panel's.
const PAD: f32 = 10.0;

/// What the panel is drawn with.
pub struct Look {
    pub panel: Panel,
    pub theme: Rc<Theme>,
    /// The terminal's font, for commands.
    pub mono: Font,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PanelEvent {
    /// What is in it is of another height now: [`PanelView::height`].
    Height,
    /// Esc.
    Close,
    /// The keyboard went elsewhere.
    Left,
    /// Mouse only, never one of the keyboard's destinations.
    Quit,
    Go(Go),
}

pub struct PanelView {
    look: Look,
    focus: FocusHandle,
    /// The way the keys chose.
    chosen: Option<Go>,
    /// The tallest it may be; past that it scrolls.
    most: Pixels,
    height: Option<Pixels>,
    list: ScrollHandle,
    /// The limit under the mouse.
    over: Option<usize>,
}

impl EventEmitter<PanelEvent> for PanelView {}

impl Focusable for PanelView {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl PanelView {
    pub fn new(look: Look, most: Pixels, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_window_activation(window, |_, window, cx| {
            if !window.is_window_active() {
                cx.emit(PanelEvent::Left);
            }
        })
        .detach();
        PanelView {
            look,
            focus: cx.focus_handle(),
            chosen: None,
            most,
            height: None,
            list: ScrollHandle::new(),
            over: None,
        }
    }

    /// How tall what is in it is, once drawn.
    pub fn height(&self) -> Option<Pixels> {
        self.height
    }

    /// Shows `panel` from now on; drawn again only when it says something else.
    pub fn fill(&mut self, panel: Panel, cx: &mut Context<Self>) {
        if self.look.panel != panel {
            self.look.panel = panel;
            cx.notify();
        }
    }

    fn choose(&mut self, down: bool, cx: &mut Context<Self>) {
        let next = self.look.panel.next(self.chosen.as_ref(), down);
        // Its place in the list, whose headings and lines are one child each.
        let ways = self.look.panel.ways();
        // The foot is always on show.
        let listed = ways
            .iter()
            .position(|way| *way == next && next != Go::Overview);
        if let Some(at) = listed {
            self.list.scroll_to_item(self.child_of(at));
        }
        self.chosen = Some(next);
        cx.notify();
    }

    /// The child of the scrolled list that is the `at`th way.
    fn child_of(&self, at: usize) -> usize {
        let panel = &self.look.panel;
        let deaf = panel.asks.iter().filter(|ask| ask.go().is_none()).count();
        let asks = panel.asks.len() - deaf;
        let replies = panel.replies.len();
        let headed = |some: bool| usize::from(some);
        let mut child = at + deaf;
        if at >= asks {
            child += headed(replies > 0);
        }
        if at >= asks + replies {
            child += headed(!panel.working.is_empty());
        }
        child
    }

    fn fg(&self, pick: crate::card::Pick) -> Hsla {
        hsla(self.look.theme.fg(pick), 1.0)
    }

    fn sentence(&self, ui: &UiFont) -> Div {
        let mut text = String::new();
        let mut colored = Vec::new();
        for (piece, state) in &self.look.panel.sentence {
            let from = text.len();
            text.push_str(piece);
            if let Some(state) = state {
                let color = HighlightStyle {
                    color: Some(self.fg(state.color())),
                    ..HighlightStyle::default()
                };
                colored.push((from..text.len(), color));
            }
        }
        let under = &self.look.panel.under;
        div()
            .flex_shrink_0()
            .px(ui.px(PAD))
            .child(
                div()
                    .text_size(ui.px(18.5))
                    .line_height(relative(1.28))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(self.fg(|t| t.bright))
                    .child(StyledText::new(text).with_highlights(colored)),
            )
            .when(!under.is_empty(), |sentence| {
                sentence.child(
                    div()
                        .mt(ui.px(3.0))
                        .text_size(ui.px(12.5))
                        .text_color(self.fg(|t| t.agents_dim))
                        .child(under.clone()),
                )
            })
    }

    /// `row` leading to `go`: lit under the mouse and when the keys chose it.
    fn way(&self, row: Stateful<Div>, go: Go, lit: Hsla, cx: &mut Context<Self>) -> Stateful<Div> {
        row.cursor_pointer()
            .when(self.chosen.as_ref() == Some(&go), |row| row.bg(lit))
            .hover(move |row| row.bg(lit))
            .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                cx.emit(PanelEvent::Go(go.clone()));
            }))
    }

    /// The ground of a row under the mouse.
    fn lit(&self) -> Hsla {
        self.fg(|t| t.agents_accent).opacity(0.09)
    }

    fn ask(
        &self,
        index: usize,
        ask: &Asking,
        ui: &UiFont,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let state = if ask.error {
            State::Error
        } else {
            State::Waiting
        };
        let tone = self.fg(state.color());
        let card = div()
            .id(("menubar-ask", index))
            .flex_shrink_0()
            .when(index > 0, |card| card.mt(ui.px(6.0)))
            .px(ui.px(11.0))
            .pt(ui.px(9.0))
            .pb(ui.px(10.0))
            .rounded(ui.px(11.0))
            .bg(tone.opacity(0.12))
            .child(
                div()
                    .flex()
                    .gap(ui.px(8.0))
                    .text_size(ui.px(12.0))
                    .text_color(tone)
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .truncate()
                            .child(ask.label.clone()),
                    )
                    .when(ask.cut, |line| line.child("Incomplete"))
                    .child(
                        div()
                            .flex_shrink_0()
                            .font_features(even())
                            .child(ask.time.clone()),
                    ),
            )
            .child(
                div()
                    .mt(ui.px(2.0))
                    .text_size(ui.px(14.0))
                    .line_height(relative(1.38))
                    .text_color(self.fg(|t| t.bright))
                    .overflow_hidden()
                    .text_ellipsis()
                    .line_clamp(2)
                    .child(ask.question.clone()),
            )
            .when(!ask.more.is_empty(), |card| {
                card.child(
                    div()
                        .text_size(ui.px(12.0))
                        .text_color(self.fg(|t| t.agents_dim))
                        .child(ask.more.clone()),
                )
            })
            .children(ask.code.as_ref().map(|code| {
                div()
                    .mt(ui.px(3.0))
                    .truncate()
                    .font(self.look.mono.clone())
                    .text_size(ui.px(12.0))
                    .text_color(tone)
                    .child(code.clone())
            }));
        match ask.go() {
            Some(go) => self.way(card, go, tone.opacity(0.19), cx),
            None => card,
        }
    }

    fn heading(&self, words: &'static str, first: bool, ui: &UiFont) -> Div {
        div()
            .flex_shrink_0()
            .when(!first, |heading| heading.mt(ui.px(14.0)))
            .mb(ui.px(3.0))
            .px(ui.px(PAD))
            .text_size(ui.px(12.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(self.fg(|t| t.agents_dimmer))
            .child(words)
    }

    fn line(
        &self,
        id: (&'static str, usize),
        line: &Line,
        ui: &UiFont,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (dim, text) = (self.fg(|t| t.agents_dim), self.fg(|t| t.agents_text));
        let color = self.fg(line.state.color());
        let two = line.state == State::Reply;
        let name = div().flex_shrink_0().max_w_full().truncate();
        let name = if line.task {
            name.font_features(even()).text_color(dim)
        } else {
            name.font_weight(FontWeight::SEMIBOLD).text_color(text)
        };
        let first = div()
            .flex()
            .gap(ui.px(7.0))
            .child(name.child(line.name.clone()))
            .child(
                div()
                    .min_w(px(0.0))
                    .truncate()
                    .text_color(text)
                    .child(line.title.clone()),
            );
        let row = div()
            .id(id)
            .flex_shrink_0()
            .flex()
            .gap(ui.px(9.0))
            .px(ui.px(PAD))
            .rounded(ui.px(8.0));
        let row = if two {
            row.items_start().py(ui.px(6.0))
        } else {
            row.items_center().h(ui.px(29.0))
        };
        let row = row
            .child(
                div()
                    .flex_shrink_0()
                    .size(ui.px(7.0))
                    .rounded_full()
                    .bg(color)
                    .when(two, |dot| dot.mt(ui.px(6.0))),
            )
            .child(div().flex_1().min_w(px(0.0)).child(first).when(
                !line.reply.is_empty(),
                |words| {
                    words.child(
                        div()
                            .text_size(ui.px(12.5))
                            .line_height(relative(1.4))
                            .text_color(dim)
                            .overflow_hidden()
                            .text_ellipsis()
                            .line_clamp(2)
                            .child(line.reply.clone()),
                    )
                },
            ))
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(ui.px(12.5))
                    .font_features(even())
                    .text_color(match line.state {
                        State::Quiet => color,
                        _ => dim,
                    })
                    .child(line.time.clone()),
            );
        self.way(row, Go::Agent(line.who.clone()), self.lit(), cx)
    }

    /// Who waits, new replies and those at work: what scrolls when there is too much of it.
    fn list(&self, ui: &UiFont, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let panel = &self.look.panel;
        if panel.asks.is_empty() && panel.replies.is_empty() && panel.working.is_empty() {
            return None;
        }
        let list = div()
            .id("menubar-list")
            .flex()
            .flex_col()
            .flex_shrink(1.0)
            .min_h(px(0.0))
            .mt(ui.px(if panel.asks.is_empty() { 14.0 } else { 13.0 }))
            .overflow_y_scroll()
            .track_scroll(&self.list);
        let asks: Vec<_> = panel
            .asks
            .iter()
            .enumerate()
            .map(|(index, ask)| self.ask(index, ask, ui, cx))
            .collect();
        let list = list.children(asks);
        let list = if panel.replies.is_empty() {
            list
        } else {
            let lines: Vec<_> = panel
                .replies
                .iter()
                .enumerate()
                .map(|(index, line)| self.line(("menubar-reply", index), line, ui, cx))
                .collect();
            list.child(self.heading("New replies", panel.asks.is_empty(), ui))
                .children(lines)
        };
        if panel.working.is_empty() {
            return Some(list);
        }
        let first = panel.asks.is_empty() && panel.replies.is_empty();
        let lines: Vec<_> = panel
            .working
            .iter()
            .enumerate()
            .map(|(index, line)| self.line(("menubar-working", index), line, ui, cx))
            .collect();
        let more = (panel.more > 0).then(|| {
            let row = div()
                .id("menubar-more")
                .flex_shrink_0()
                .flex()
                .items_center()
                .h(ui.px(29.0))
                .pl(ui.px(PAD + 16.0))
                .rounded(ui.px(8.0))
                .text_color(self.fg(|t| t.agents_dim))
                .child(format!("{} more in the Overview", panel.more));
            self.way(row, Go::More, self.lit(), cx)
        });
        Some(
            list.child(self.heading("Working", first, ui))
                .children(lines)
                .children(more),
        )
    }

    /// What is left of the agents' limits (P5-224): always on show, and only to be seen.
    fn limits(&self, ui: &UiFont, cx: &mut Context<Self>) -> Option<Div> {
        let limits = &self.look.panel.limits;
        if limits.is_empty() {
            return None;
        }
        let limits = limits.iter().enumerate();
        let limits: Vec<_> = limits
            .map(|(index, limit)| self.limit(index, limit, ui, cx))
            .collect();
        Some(
            div()
                .flex_shrink_0()
                .pb(ui.px(2.0))
                .child(self.heading("Limits", false, ui))
                .children(limits),
        )
    }

    fn limit(
        &self,
        index: usize,
        limit: &Limit,
        ui: &UiFont,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = &self.look.theme;
        let dimmer = self.fg(|t| t.agents_dimmer);
        let row = div()
            .id(("menubar-limit", index))
            .debug_selector(move || format!("menubar-limit-{index}"))
            .relative()
            .flex()
            .items_center()
            .gap(ui.px(10.0))
            .h(ui.px(24.0))
            .px(ui.px(PAD))
            .text_size(ui.px(12.5))
            .whitespace_nowrap()
            .font_features(even())
            .child(div().min_w(ui.px(70.0)).child(limit.label()));
        let amount = div()
            .text_color(quota_view::tone(theme, limit))
            .child(limit.amount.clone());
        let later = if limit.age.is_empty() {
            &limit.when
        } else {
            &limit.age
        };
        let later = div().text_color(dimmer).child(later.clone());
        let row = if limit.used.is_some() {
            row.child(quota_view::line(theme, ui, limit).flex_1())
                .child(amount.w(ui.px(68.0)).text_right())
                .child(later.w(ui.px(82.0)).text_right())
        } else {
            row.child(div().flex_1())
                .child(amount)
                .when(!limit.age.is_empty(), |row| row.child(later))
        };
        row.on_hover(cx.listener(move |this, on: &bool, _, cx| {
            // Another may have been told of first.
            if *on || this.over == Some(index) {
                this.over = on.then_some(index);
                cx.notify();
            }
        }))
        .when(self.over == Some(index), |row| {
            row.child(quota_view::all(theme, ui, limit))
        })
    }

    fn foot(&self, ui: &UiFont, cx: &mut Context<Self>) -> Div {
        let accent = self.fg(|t| t.agents_accent);
        let idle = self.look.panel.idle;
        let button = |id: &'static str| {
            div()
                .id(id)
                .flex_shrink_0()
                .px(ui.px(9.0))
                .py(ui.px(4.0))
                .rounded(ui.px(7.0))
        };
        let lit = self.lit();
        let quit = button("menubar-quit")
            .debug_selector(|| "menubar-quit".into())
            .text_color(self.fg(|t| t.agents_dim))
            .cursor_pointer()
            .hover(move |button| button.bg(lit))
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(PanelEvent::Quit)))
            .child("Quit paddock");
        let overview = button("menubar-overview")
            .font_weight(FontWeight::MEDIUM)
            .text_color(accent)
            .child("Open Overview");
        div()
            .flex_shrink_0()
            .flex()
            .items_center()
            .mt(ui.px(9.0))
            .mx(ui.px(2.0))
            .pt(ui.px(7.0))
            .border_t_1()
            .border_color(accent.opacity(0.11))
            .text_size(ui.px(12.5))
            .text_color(self.fg(|t| t.agents_dimmer))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .truncate()
                    .pl(ui.px(8.0))
                    .children(
                        // Those with a new reply are listed above, and not counted here.
                        (idle > 0).then(|| format!("{idle} idle")),
                    ),
            )
            .child(quit)
            .child(self.way(overview, Go::Overview, lit, cx))
    }
}

/// Figures of one width, for times that count up in place.
fn even() -> FontFeatures {
    FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)]))
}

impl Render for PanelView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = UiFont::get(cx);
        let view = cx.entity().downgrade();
        let measure = canvas(
            move |bounds, _, cx| {
                let height = bounds.size.height.ceil();
                let _ = view.update(cx, |view, cx| {
                    if view.height != Some(height) {
                        view.height = Some(height);
                        cx.emit(PanelEvent::Height);
                    }
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        let panel = div()
            .absolute()
            .top_0()
            .left_0()
            .w_full()
            .max_h(self.most)
            .flex()
            .flex_col()
            .pt(ui.px(16.0))
            .px(ui.px(8.0))
            .pb(ui.px(7.0))
            .child(measure)
            .child(self.sentence(&ui))
            .children(self.list(&ui, cx))
            .children(self.limits(&ui, cx))
            .child(self.foot(&ui, cx));
        ui.apply(div())
            .id("menubar-panel")
            .key_context(menu::DIALOG)
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(hsla(self.look.theme.bg(|t| t.agents_bg), 1.0))
            .text_size(ui.px(13.0))
            .line_height(relative(1.45))
            .text_color(self.fg(|t| t.agents_text))
            .on_action(cx.listener(|this, _: &menu::SelectNext, _, cx| this.choose(true, cx)))
            .on_action(cx.listener(|this, _: &menu::SelectPrevious, _, cx| this.choose(false, cx)))
            .on_action(cx.listener(|this, _: &menu::OpenSelected, _, cx| {
                // One that has gone since it was chosen leads nowhere.
                let ways = this.look.panel.ways();
                if let Some(go) = this.chosen.clone().filter(|go| ways.contains(go)) {
                    cx.emit(PanelEvent::Go(go));
                }
            }))
            .on_action(cx.listener(|_, _: &menu::Cancel, _, cx| cx.emit(PanelEvent::Close)))
            .child(panel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{config::Config, overview::Who};
    use std::cell::RefCell;

    fn who(name: &str) -> Who {
        Who {
            machine: None,
            name: name.into(),
        }
    }

    fn working(name: &str) -> Line {
        Line {
            who: who(name),
            state: State::Working,
            name: name.into(),
            task: false,
            title: String::new(),
            time: "4m".into(),
            reply: String::new(),
        }
    }

    /// The keys and the mouse say where to go, Esc that it closes; it is as tall as what is in it,
    /// up to the most it may be.
    #[gpui::test]
    fn the_keys_choose_and_it_says_how_tall_it_is(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| cx.bind_keys(menu::bindings()));
        let panel = |count: usize| Panel {
            sentence: vec![("All quiet.".into(), None)],
            working: (0..count).map(|i| working(&format!("a{i}"))).collect(),
            ..Panel::default()
        };
        let look = Look {
            panel: panel(2),
            theme: Rc::new(Theme::from_config(&Config::default()).unwrap()),
            mono: gpui::font("Menlo"),
        };
        let (view, cx) =
            cx.add_window_view(|window, cx| PanelView::new(look, px(400.0), window, cx));
        let heard = Rc::new(RefCell::new(Vec::new()));
        cx.update(|window, cx| {
            window.focus(&view.read(cx).focus_handle(cx), cx);
            let heard = heard.clone();
            cx.subscribe(&view, move |_, event: &PanelEvent, _| {
                if *event != PanelEvent::Height {
                    heard.borrow_mut().push(event.clone());
                }
            })
            .detach();
        });
        let agent = |name: &str| PanelEvent::Go(Go::Agent(who(name)));
        // ↵ with nobody chosen does nothing.
        cx.simulate_keystrokes("enter down down enter down enter escape");
        assert_eq!(
            heard.take(),
            [agent("a1"), PanelEvent::Go(Go::Overview), PanelEvent::Close]
        );
        // Quit is between the count and Overview, outside the keys' circuit.
        cx.simulate_keystrokes("down enter up enter");
        assert_eq!(heard.take(), [agent("a0"), PanelEvent::Go(Go::Overview)]);
        let quit = cx.debug_bounds("menubar-quit").expect("Quit paddock");
        cx.simulate_click(quit.center(), gpui::Modifiers::none());
        assert_eq!(heard.take(), [PanelEvent::Quit]);
        let height = |cx: &mut gpui::VisualTestContext| {
            cx.run_until_parked();
            view.read_with(cx, |view, _| view.height().unwrap())
        };
        let two = height(cx);
        view.update(cx, |view, cx| view.fill(panel(5), cx));
        assert_eq!(height(cx) - two, px(3.0 * 29.0));
        view.update(cx, |view, cx| view.fill(panel(50), cx));
        assert_eq!(height(cx), px(400.0));
    }
}
