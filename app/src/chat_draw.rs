//! How a chat is drawn (DESIGN §13 P5-230), as the mockup has it: the messages in a column, the
//! steps between them in one line that opens, and the messages to jump to at the right.
use super::*;
use crate::{
    activity,
    card::{self, how_long},
    chat::{Action, Happened, Source, Step},
    chat_text::{Inks, Set},
    fonts::UiFont,
    footer_icon::{self, Icon},
    integrations, kind_icon,
    markdown_view::{self, Words},
    popover,
};
use gpui::{
    Animation, AnimationExt as _, AnyElement, BoxShadow, ClickEvent, Div, FontWeight,
    HighlightStyle, Hsla, Render, ScrollWheelEvent, SharedString, Stateful, StyledText, canvas,
    div, list, point, relative, uniform_list,
};
use std::ops::Range;

/// Sizes, in points at the base interface size.
const COLUMN: f32 = 760.0;
const BESIDE: f32 = 48.0;
const AVATAR: f32 = 30.0;
const GAP: f32 = 14.0;
const TEXT: f32 = 14.0;
const LINE: f32 = 1.6;
/// Over the first line and under the last.
const OVER: f32 = 14.0;
const UNDER: f32 = 26.0;
/// An opened step's lines, and the most of them seen at once.
const CODE: f32 = 12.5;
const CODE_LINE: f32 = 19.0;
const BOX_PAD: f32 = 9.0;
const BOX_MOST: f32 = 360.0;
/// The marks at the right, the list that comes out of them and its rows.
const MARKS: f32 = 26.0;
const JUMPS: f32 = 310.0;
const JUMP_ROW: f32 = 28.0;
const JUMP_ROWS: usize = 12;
/// Where a message is typed, and what an agent asks over it.
const TYPED: f32 = 790.0;
const TYPED_BESIDE: f32 = 33.0;
const TYPED_LINES: f32 = 8.0;
const ASKED_MOST: f32 = 300.0;

/// The chat's colours.
#[derive(Clone, Copy)]
struct Ink {
    ground: Hsla,
    text: Hsla,
    bright: Hsla,
    dim: Hsla,
    dimmer: Hsla,
    accent: Hsla,
    /// The ground of what stands on the chat's.
    up: Hsla,
    line: Hsla,
    green: Hsla,
    blue: Hsla,
    yellow: Hsla,
    red: Hsla,
    selected: Hsla,
}

/// The local clock at `time`, Unix seconds: `9:05`.
fn clock(time: f64) -> String {
    let time = time as i64;
    let minute = (time + activity::local_offset(time)).rem_euclid(86400) / 60;
    format!("{}:{:02}", minute / 60, minute % 60)
}

/// What an agent of `kind` goes by in its chat.
fn called(kind: Option<&str>) -> String {
    match kind {
        Some("claude") => "Claude".into(),
        Some(kind) => integrations::name(kind),
        None => "Agent".into(),
    }
}

fn step_icon(step: &Step) -> Icon {
    match step.action {
        None => Icon::Thought,
        Some(Action::Read) => Icon::Document,
        Some(Action::Edit) => Icon::Pencil,
        Some(Action::Run) => Icon::NewShell,
        Some(Action::Agent) => Icon::Dispatch,
        Some(Action::Other) => Icon::Dots,
    }
}

impl ChatView {
    fn ink(&self) -> Ink {
        let theme = &*self.theme;
        let ink = |pick| hsla(theme.fg(pick), 1.0);
        Ink {
            ground: hsla(theme.terminal().background, 1.0),
            text: ink(|t| t.agents_text),
            bright: ink(|t| t.bright),
            dim: ink(|t| t.agents_dim),
            dimmer: ink(|t| t.agents_dimmer),
            accent: ink(|t| t.agents_accent),
            up: popover::ground(theme),
            line: ink(|t| t.agents_rule),
            green: ink(|t| t.agents_green),
            blue: ink(|t| t.agents_blue),
            yellow: ink(|t| t.agents_yellow),
            red: ink(|t| t.agents_red),
            selected: hsla(theme.fg(|t| t.focus), 0.3),
        }
    }

    /// What is selected of the piece of the item at `at`, by the piece and how long it is.
    fn selected(&self, at: usize) -> impl Fn(usize, usize) -> Option<Range<usize>> + 'static {
        let selection = self.selection.clone();
        let places: HashMap<String, usize> = selection
            .ids()
            .filter_map(|id| Some((id.to_owned(), self.talk.place(id)?)))
            .collect();
        move |piece, len| selection.within((at, piece, len), |id| places.get(id).copied())
    }

    /// A line of the conversation, `at` in the list.
    fn entry(&mut self, at: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(entry) = self.entries.get(at).cloned() else {
            return div().into_any_element();
        };
        let (ui, ink) = (UiFont::get(cx), self.ink());
        let over = match at.checked_sub(1).map(|at| &self.entries[at]) {
            None => OVER,
            Some(_) if entry.step.is_some() && self.entries[at - 1].step.is_none() => 6.0,
            Some(_) if entry.step.is_some() => 0.0,
            Some(before) => match before.row.kind {
                Kind::You | Kind::Agent => 22.0,
                Kind::Steps { .. } | Kind::Command => 20.0,
                Kind::Note | Kind::Sent(_) => 22.0,
            },
        };
        let last = at + 1 == self.entries.len();
        let line = match (entry.step, entry.row.kind) {
            (Some(step), _) => self.step(step, at, &ui, ink, cx),
            (None, Kind::You | Kind::Agent) => self.message(&entry, at, &ui, ink, cx),
            (None, Kind::Steps { live }) => self.steps(&entry, at, live, &ui, ink, cx),
            (None, Kind::Command) => self.command(&entry, at, &ui, ink, cx),
            (None, Kind::Note) => self.note(&entry, &ui, ink),
            (None, Kind::Sent(at)) => self.sent(at, &ui, ink),
        };
        div()
            .w_full()
            .flex()
            .justify_center()
            .px(ui.px(BESIDE))
            .pt(ui.px(over))
            .when(last, |line| line.pb(ui.px(UNDER)))
            .child(div().w_full().max_w(ui.px(COLUMN)).child(line))
            .into_any_element()
    }

    /// What one side said: who and when, and the words.
    fn message(
        &mut self,
        entry: &Entry,
        at: usize,
        ui: &UiFont,
        ink: Ink,
        cx: &mut Context<Self>,
    ) -> Div {
        let place = entry.row.items.start;
        let item = self.talk.items()[place].clone();
        let you = entry.row.kind == Kind::You;
        let selected = self.selected(place);
        let words = if you {
            let text = self.text(&item).0.to_owned();
            let on = selected(0, text.len()).map(|range| (range, on(ink.selected)));
            let words = StyledText::new(text).with_highlights(on);
            div().child(self.drawn.words(&item.id, 0, words))
        } else {
            let blocks = self.blocks(place);
            let colors = markdown_view::Colors {
                text: ink.text,
                bright: ink.bright,
                ..markdown_view::Colors::of(&self.theme)
            };
            let (family, mut piece) = (self.mono.family.clone(), 0);
            let mut words = |words: Words| {
                let words = match words {
                    Words::Styled(spans) => {
                        let len = spans.iter().map(|span| span.text.len()).sum();
                        let on = selected(piece, len).map(|range| (range, ink.selected));
                        markdown_view::styled(spans, &family, colors.code, colors.link, on)
                    }
                    Words::Code(text) => {
                        let on = selected(piece, text.len());
                        let on = on.map(|range| (range, self::on(ink.selected)));
                        StyledText::new(text.to_owned()).with_highlights(on)
                    }
                };
                piece += 1;
                let words = self.drawn.words(&item.id, piece - 1, words);
                words.into_any_element()
            };
            markdown_view::blocks_by(&blocks, &self.mono, colors, ui, &mut words)
                .gap(ui.px(9.0))
                .text_size(ui.px(TEXT))
                .line_height(relative(LINE))
        };
        let images = match item.what {
            What::User { images, .. } => images,
            _ => 0,
        };
        let faint = || div().text_size(ui.px(12.5)).text_color(ink.dimmer);
        let group = SharedString::from(format!("chat-said-{at}"));
        let who = if you {
            you_mark(ui, ink)
        } else {
            let kind = self.facts.kind.as_deref().unwrap_or_default();
            let color = hsla(self.theme.fg(card::brand(kind).color), 1.0);
            div()
                .rounded(ui.px(9.0))
                .bg(ink.text.opacity(0.06))
                .children(kind_icon::of(kind).map(|icon| icon.render(ui.px(19.0), color)))
        };
        let name = match you {
            true => "You".to_owned(),
            false => called(self.facts.kind.as_deref()),
        };
        let id = item.id.clone();
        div()
            .group(group.clone())
            .debug_selector(|| format!("chat-{}", item.id))
            .flex()
            .gap(ui.px(GAP))
            .child(
                who.flex_shrink_0()
                    .size(ui.px(AVATAR))
                    .flex()
                    .items_center()
                    .justify_center(),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .h(ui.px(AVATAR))
                            .flex()
                            .items_center()
                            .gap(ui.px(8.0))
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(ink.bright)
                                    .child(name),
                            )
                            .children(item.at.map(|time| {
                                div()
                                    .text_size(ui.px(12.0))
                                    .text_color(ink.dimmer)
                                    .opacity(0.0)
                                    .group_hover(group, |time| time.opacity(1.0))
                                    .child(clock(time))
                            })),
                    )
                    .child(words.cursor_text())
                    .when(images > 0, |said| {
                        let s = if images == 1 { "" } else { "s" };
                        said.child(faint().child(format!("{images} image{s}")))
                    })
                    .when(self.talk.merged(&item.id), |said| {
                        said.child(merged(ui, ink))
                    })
                    .children(self.cut(&item, ui).map(|(words, asks)| {
                        faint()
                            .id(("chat-rest", at))
                            .when(asks, |rest| {
                                rest.cursor_pointer()
                                    .hover(|rest| rest.text_color(ink.text))
                                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                        this.seen.remove(&id);
                                        this.toggle_item(id.clone(), cx)
                                    }))
                            })
                            .child(words)
                    })),
            )
    }

    /// What was sent and is not in the conversation yet: as a message, fainter.
    fn sent(&self, at: usize, ui: &UiFont, ink: Ink) -> Div {
        let sent = &self.talk.sent()[at];
        div()
            .debug_selector(|| format!("chat-sent-{at}"))
            .flex()
            .gap(ui.px(GAP))
            .child(
                you_mark(ui, ink)
                    .opacity(0.5)
                    .flex_shrink_0()
                    .size(ui.px(AVATAR))
                    .flex()
                    .items_center()
                    .justify_center(),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .h(ui.px(AVATAR))
                            .flex()
                            .items_center()
                            .gap(ui.px(8.0))
                            .text_color(ink.dimmer)
                            .child(div().font_weight(FontWeight::SEMIBOLD).child("You"))
                            .when(!sent.taken, |who| {
                                who.child(div().text_size(ui.px(12.0)).child("Sending…"))
                            }),
                    )
                    .child(
                        div()
                            .text_color(ink.dim)
                            .child(chat::trimmed(&sent.text).to_owned()),
                    )
                    .when(sent.merged, |said| said.child(merged(ui, ink))),
            )
    }

    /// Under a message corral cut short: how to have the rest, and whether a click asks for it.
    fn cut(&self, item: &Item, _: &UiFont) -> Option<(String, bool)> {
        if !self.text(item).1 {
            return None;
        }
        Some(match self.seen.get(&item.id) {
            Some(Seen::Text(_)) => ("Cut short: corral gives no more of it.".into(), false),
            Some(Seen::Failed(why)) => (format!("Couldn't read the rest: {why} · Try again"), true),
            Some(_) => ("Reading the rest…".into(), false),
            None => ("Cut short · Show the rest".into(), true),
        })
    }

    /// The steps between two messages in one line; while the agent works, its last ones, always
    /// out under it.
    fn steps(
        &self,
        entry: &Entry,
        at: usize,
        live: bool,
        ui: &UiFont,
        ink: Ink,
        cx: &mut Context<Self>,
    ) -> Div {
        let line = self.talk.worked(&entry.row, now());
        let (worked, count) = match line.split_once(" · ") {
            Some((worked, count)) => (worked.to_owned(), format!(" · {count}")),
            None => (line, String::new()),
        };
        let open = self.talk.is_open(&entry.row, &self.open);
        let line = div()
            .id(("chat-steps", at))
            .debug_selector(|| if live { "chat-live" } else { "chat-steps" }.into())
            .flex()
            .items_center()
            .gap(ui.px(7.0))
            .px(ui.px(8.0))
            .py(ui.px(2.0))
            .rounded(ui.px(7.0))
            .when(live, |line| {
                line.text_color(ink.blue).child(self.pulse(ink.blue, ui))
            })
            .child(
                div()
                    .flex()
                    .whitespace_nowrap()
                    .child(worked)
                    .child(div().text_color(ink.dimmer).child(count)),
            )
            .when(!live && !self.talk.only_thought(&entry.row), |line| {
                line.child(chevron(open, ink.dim, ui))
                    .cursor_pointer()
                    .hover(|line| line.bg(ink.text.opacity(0.06)).text_color(ink.text))
                    .on_click(
                        cx.listener(move |this, _: &ClickEvent, _, cx| this.toggle_steps(at, cx)),
                    )
            });
        aside(ui, ink).flex().child(line)
    }

    /// The dot of a turn that goes on, breathing unless motion is reduced.
    fn pulse(&self, color: Hsla, ui: &UiFont) -> AnyElement {
        let dot = div()
            .flex_shrink_0()
            .size(ui.px(8.0))
            .rounded_full()
            .bg(color);
        if crate::reduce_motion::on() {
            return dot.into_any_element();
        }
        dot.with_animation(
            "chat-live",
            Animation::new(Duration::from_millis(1600))
                .repeat_synced()
                .with_max_fps(15.0),
            |dot, delta| dot.opacity(0.675 + 0.325 * (delta * std::f32::consts::TAU).cos()),
        )
        .into_any_element()
    }

    /// A step: what was done, to what, and how it went; opened, its changes or its output.
    fn step(&self, place: usize, at: usize, ui: &UiFont, ink: Ink, cx: &mut Context<Self>) -> Div {
        let item = &self.talk.items()[place];
        let facts = &self.facts;
        let Some(step) = chat::step(item, facts.cwd.as_deref(), facts.home.as_deref()) else {
            return div();
        };
        let mut right = div().flex().gap(ui.px(4.0));
        if let Some((added, removed)) = step.changed {
            right = right
                .child(div().text_color(ink.green).child(format!("+{added}")))
                .when(removed > 0, |right| {
                    right.child(div().text_color(ink.red).child(format!("−{removed}")))
                });
        } else if item.running()
            && let Some(at) = item.at
        {
            right = right.child(div().text_color(ink.blue).child(how_long(now() - at)));
        } else if step.failed {
            let time = step
                .right
                .strip_prefix("failed")
                .unwrap_or_default()
                .to_owned();
            right = right
                .child(div().text_color(ink.red).child("failed"))
                .child(time.trim_start().to_owned());
        } else {
            right = right.child(step.right.clone());
        }
        let line = div()
            .debug_selector(|| format!("chat-step-{}", item.id))
            .child(footer_icon::icon(step_icon(&step), ink.dim, ui.scale(1.0)))
            .child(
                div()
                    .flex_shrink_0()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(ink.text)
                    .child(step.verb.clone()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .text_ellipsis()
                    .font(self.mono.clone())
                    .text_size(ui.px(CODE))
                    .child(step.target.clone()),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(ui.px(12.0))
                    .text_color(ink.dimmer)
                    .child(right),
            );
        // A thought says nothing more.
        let opens = step.action.is_some();
        aside(ui, ink)
            .child(self.opener(line, opens.then(|| item.id.clone()), at, ui, ink, cx))
            .children(self.inside(place, ui, ink, cx))
    }

    /// What the user typed to run: opened, what came of it.
    fn command(
        &self,
        entry: &Entry,
        at: usize,
        ui: &UiFont,
        ink: Ink,
        cx: &mut Context<Self>,
    ) -> Div {
        let place = entry.row.items.start;
        let item = &self.talk.items()[place];
        let What::Command { source, text } = &item.what else {
            return div();
        };
        let text = chat::one_line(text);
        let line = div()
            .debug_selector(|| format!("chat-command-{}", item.id))
            .child(footer_icon::icon(Icon::NewShell, ink.dim, ui.scale(1.0)))
            .child(
                div()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .text_ellipsis()
                    .font(self.mono.clone())
                    .text_size(ui.px(CODE))
                    .text_color(ink.text)
                    .child(match source {
                        Source::Shell => format!("! {text}"),
                        Source::Slash => text,
                    }),
            )
            .child(chevron(self.seen.contains_key(&item.id), ink.dim, ui));
        aside(ui, ink)
            .child(self.opener(line, Some(item.id.clone()), at, ui, ink, cx))
            .children(self.inside(place, ui, ink, cx))
    }

    /// `line` as wide as the column, opening the item `id` when there is one.
    fn opener(
        &self,
        line: Div,
        id: Option<String>,
        at: usize,
        ui: &UiFont,
        ink: Ink,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        line.id(("chat-open", at))
            .flex()
            .items_center()
            .gap(ui.px(9.0))
            .px(ui.px(8.0))
            .py(ui.px(4.0))
            .rounded(ui.px(7.0))
            .whitespace_nowrap()
            .when_some(id, |line, id| {
                line.cursor_pointer()
                    .hover(|line| line.bg(ink.text.opacity(0.05)))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.toggle_item(id.clone(), cx)
                    }))
            })
    }

    /// Under an opened item: its lines, as many as fit, the rest scrolled to.
    fn inside(
        &self,
        place: usize,
        ui: &UiFont,
        ink: Ink,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let item = &self.talk.items()[place];
        let inside = div()
            .id(SharedString::from(format!("chat-inside-{}", item.id)))
            .mt(ui.px(3.0))
            .mb(ui.px(9.0))
            .ml(ui.px(31.0))
            .mr(ui.px(8.0))
            .rounded(ui.px(9.0))
            .border_1()
            .border_color(ink.line)
            .bg(ink.up)
            .overflow_hidden();
        let words = |words: String| {
            div()
                .px(ui.px(13.0))
                .py(ui.px(BOX_PAD))
                .text_size(ui.px(CODE))
                .text_color(ink.dimmer)
                .child(words)
        };
        let (lines, across, down) = match self.seen.get(&item.id)? {
            Seen::Reading => return Some(inside.child(words("Reading…".into()))),
            Seen::Failed(why) => {
                return Some(inside.child(words(format!("Couldn't read it: {why}"))));
            }
            Seen::Text(_) => return None,
            Seen::Lines(lines, across, down) => (lines.clone(), across.clone(), down.clone()),
        };
        let set = Set {
            font: self.mono.clone(),
            size: ui.px(CODE),
            line: ui.px(CODE_LINE),
            side: ui.px(13.0),
            inks: Inks {
                text: ink.text,
                faint: ink.dimmer,
                added: ink.green.opacity(0.14),
                removed: ink.red.opacity(0.14),
                selected: ink.selected,
            },
        };
        let all = set.line * lines.len() as f32 + ui.px(2.0 * BOX_PAD);
        let height = all.min(ui.px(BOX_MOST));
        let most = all - height;
        down.set(down.get().min(most));
        let drawn = chat_text::lines(
            item.id.clone(),
            lines.clone(),
            lines.len(),
            set,
            across.clone(),
            self.selected(place),
            self.drawn.clone(),
        );
        let top = ui.px(BOX_PAD) - down.get();
        let wheel = cx.listener(move |_, event: &ScrollWheelEvent, _, cx| {
            let delta = event.delta.pixel_delta(px(20.0));
            let moved = if delta.x.abs() > delta.y.abs() {
                let (x, most) = across.get();
                across.set(((x - delta.x).clamp(px(0.0), most), most));
                true
            } else {
                // At its end the conversation goes on.
                let to = (down.get() - delta.y).clamp(px(0.0), most);
                down.replace(to) != to
            };
            if moved {
                cx.stop_propagation();
                cx.notify();
            }
        });
        Some(
            inside
                .debug_selector(|| format!("chat-inside-{}", item.id))
                .h(height + px(2.0))
                .relative()
                .cursor_text()
                .on_scroll_wheel(wheel)
                .child(drawn.absolute().left_0().top(top)),
        )
    }

    /// Something that happened, in one faint line.
    fn note(&self, entry: &Entry, ui: &UiFont, ink: Ink) -> Div {
        let item = &self.talk.items()[entry.row.items.start];
        let What::Event { event, text } = &item.what else {
            return div();
        };
        let mut words = match event {
            Happened::Compacted => "Earlier conversation compacted".to_owned(),
            Happened::Interrupted => "Interrupted".to_owned(),
            Happened::Error => match text.as_deref().map(chat::one_line) {
                Some(text) if !text.is_empty() => format!("Error: {text}"),
                _ => "Error".to_owned(),
            },
        };
        if let Some(time) = item.at {
            words.push_str(&format!(" · {}", clock(time)));
        }
        let rule = || div().flex_1().min_w(ui.px(12.0)).h(px(1.0)).bg(ink.line);
        div()
            .debug_selector(|| format!("chat-note-{}", item.id))
            .flex()
            .items_center()
            .gap(ui.px(12.0))
            .text_size(ui.px(12.0))
            .text_color(ink.dimmer)
            .child(rule())
            .child(div().min_w(px(0.0)).text_center().child(words))
            .child(rule())
    }

    /// The conversation: only the lines in view are drawn.
    fn conversation(&self, ui: &UiFont, ink: Ink, cx: &mut Context<Self>) -> Stateful<Div> {
        let lines = cx.processor(|this, at, _, cx| this.entry(at, cx));
        let laid_out = {
            let this = cx.weak_entity();
            canvas(
                |_, _, _| (),
                move |_, _, _, cx| {
                    cx.defer(move |cx| {
                        let _ = this.update(cx, |this, cx| this.laid_out(cx));
                    })
                },
            )
            .absolute()
            .size_0()
        };
        let empty = self.entries.is_empty().then(|| match &self.problem {
            Some(why) => format!("Can't read the conversation: {why}"),
            None if self.talk.read() => "Nothing has been said yet.".into(),
            None if self.facts.away.is_some() => String::new(),
            None => "Reading the conversation…".into(),
        });
        let back = !self.entries.is_empty() && !self.list.is_following_tail();
        let earlier = self.top == 0
            && self.jumps.is_none()
            && self.reading.as_ref().is_some_and(|(older, _)| *older);
        let float = || div().absolute().left_0().right_0().flex().justify_center();
        div()
            .id("chat-log")
            .debug_selector(|| "chat-log".into())
            .relative()
            .flex_1()
            .min_h(px(0.0))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .on_mouse_move(cx.listener(Self::drag))
            .child(list(self.list.clone(), lines).size_full())
            .child(laid_out)
            .children(empty.map(|words| {
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .px(ui.px(BESIDE))
                    .text_center()
                    .text_size(ui.px(13.0))
                    .text_color(ink.dimmer)
                    .child(words)
            }))
            .when(earlier, |log| {
                log.child(
                    float().top(ui.px(6.0)).child(
                        self.pill(ui, ink)
                            .text_color(ink.dimmer)
                            .child("Reading earlier messages…"),
                    ),
                )
            })
            .when(back, |log| {
                log.child(
                    float().bottom(ui.px(12.0)).child(
                        self.pill(ui, ink)
                            .id("chat-latest")
                            .debug_selector(|| "chat-latest".into())
                            .cursor_pointer()
                            .hover(|pill| pill.text_color(ink.bright))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.go_to_end(cx)))
                            .child(footer_icon::sized(Icon::ArrowDown, ink.dim, ui.scale(12.0)))
                            .child("Latest"),
                    ),
                )
            })
            .child(self.jump_marks(ui, ink, cx))
    }

    /// What floats over the conversation.
    fn pill(&self, ui: &UiFont, ink: Ink) -> Div {
        div()
            .occlude()
            .h(ui.px(28.0))
            .px(ui.px(12.0))
            .flex()
            .items_center()
            .gap(ui.px(6.0))
            .rounded_full()
            .border_1()
            .border_color(ink.line)
            .bg(ink.up)
            .shadow(vec![BoxShadow {
                color: gpui::black().opacity(self.theme.shade(0.3)),
                offset: point(px(0.0), ui.px(4.0)),
                blur_radius: ui.px(14.0),
                spread_radius: px(0.0),
                inset: false,
            }])
            .text_size(ui.px(12.5))
            .text_color(ink.text)
    }

    /// The marks at the right, one for each thing the user said; under the pointer, the list of
    /// them comes out, to go to one or to find words in the conversation.
    fn jump_marks(&self, ui: &UiFont, ink: Ink, cx: &mut Context<Self>) -> Stateful<Div> {
        let now = self.said_at();
        // As many as there is room for, around the one in view.
        let height = f32::from(self.list.viewport_bounds().size.height) / ui.scale(1.0);
        let room = (((height - 48.0) / 11.0).max(0.0) as usize).max(1);
        let from = now.unwrap_or(0).saturating_sub(room / 2);
        let from = from.min(self.said.len().saturating_sub(room));
        let marks = (from..self.said.len().min(from + room)).map(|at| {
            let here = Some(at) == now;
            div()
                .flex_shrink_0()
                .h(ui.px(2.0))
                .w(ui.px(if here { 17.0 } else { 11.0 }))
                .rounded_full()
                .bg(if here {
                    ink.accent
                } else {
                    ink.text.opacity(0.28)
                })
        });
        div()
            .id("chat-jump")
            .debug_selector(|| "chat-jump".into())
            .absolute()
            .right_0()
            .top(ui.px(12.0))
            .bottom(ui.px(12.0))
            .flex()
            .items_center()
            .justify_end()
            .on_hover(
                cx.listener(|this, over: &bool, window, cx| match (&this.jumps, over) {
                    (None, true) if !this.said.is_empty() && !this.selection.dragging => {
                        this.open_jumps(false, cx)
                    }
                    (Some(jumps), false) if !jumps.stays => this.close_jumps(window, cx),
                    _ => {}
                }),
            )
            .children(
                self.jumps
                    .as_ref()
                    .map(|jumps| self.jump_list(jumps, ui, ink, cx)),
            )
            .child(
                div()
                    .debug_selector(|| "chat-marks".into())
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .w(ui.px(MARKS))
                    .h_full()
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .items_end()
                    .gap(ui.px(9.0))
                    .pr(ui.px(9.0))
                    .children(marks),
            )
    }

    fn jump_list(
        &self,
        jumps: &Jumps,
        ui: &UiFont,
        ink: Ink,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let typed = !jumps.field.read(cx).text().trim().is_empty();
        let count = jumps.found.len();
        // Not all of it is read: what is not there may be further back.
        let foot = match (&self.problem, self.older()) {
            (Some(why), Some(_)) => Some(format!("Can't read further back: {why}")),
            (None, Some(_)) => Some("Still reading earlier messages…".into()),
            _ if count == 0 && typed => Some("Nothing found.".into()),
            _ => None,
        };
        let rows = uniform_list(
            "chat-jumps",
            count,
            cx.processor(move |this, range: Range<usize>, _, cx| {
                let ui = UiFont::get(cx);
                range.map(|at| this.jump_row(at, &ui, ink, cx)).collect()
            }),
        )
        .track_scroll(&jumps.rows)
        .h(ui.px(JUMP_ROW * count.min(JUMP_ROWS) as f32));
        div()
            .id("chat-jump-list")
            .debug_selector(|| "chat-jump-list".into())
            .occlude()
            .w(ui.px(JUMPS))
            .max_h_full()
            .overflow_hidden()
            .flex()
            .flex_col()
            .p(ui.px(6.0))
            .rounded(ui.px(12.0))
            .border_1()
            .border_color(ink.line)
            .bg(ink.up)
            .shadow(vec![BoxShadow {
                color: gpui::black().opacity(self.theme.shade(0.35)),
                offset: point(px(0.0), ui.px(12.0)),
                blur_radius: ui.px(34.0),
                spread_radius: px(0.0),
                inset: false,
            }])
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down_out(cx.listener(|this, event: &MouseDownEvent, window, cx| {
                // The marks are its own: they opened it.
                let marks = UiFont::get(cx).px(MARKS);
                if event.position.x < this.list.viewport_bounds().right() - marks {
                    this.close_jumps(window, cx)
                }
            }))
            .child(
                div()
                    .key_context(menu::FIND)
                    .on_action(
                        cx.listener(|this, _: &menu::FindNext, _, cx| this.step_found(1, cx)),
                    )
                    .on_action(
                        cx.listener(|this, _: &menu::FindPrevious, _, cx| this.step_found(-1, cx)),
                    )
                    .on_action(cx.listener(|this, _: &menu::CloseFind, window, cx| {
                        this.close_jumps(window, cx)
                    }))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(ui.px(8.0))
                    .px(ui.px(9.0))
                    .pt(ui.px(5.0))
                    .pb(ui.px(7.0))
                    .mb(ui.px(5.0))
                    .border_b_1()
                    .border_color(ink.line)
                    .text_size(ui.px(12.5))
                    .child(footer_icon::sized(Icon::Search, ink.dimmer, ui.scale(13.0)))
                    .child(div().flex_1().min_w(px(0.0)).child(jumps.field.clone())),
            )
            .child(rows)
            .children(foot.map(|words| {
                div()
                    .flex_shrink_0()
                    .px(ui.px(9.0))
                    .py(ui.px(5.0))
                    .text_size(ui.px(12.0))
                    .text_color(ink.dimmer)
                    .child(words)
            }))
    }

    fn jump_row(&self, at: usize, ui: &UiFont, ink: Ink, cx: &mut Context<Self>) -> Stateful<Div> {
        let jumps = self.jumps.as_ref();
        let Some((jumps, jump)) = jumps.and_then(|jumps| Some((jumps, jumps.found.get(at)?)))
        else {
            return div().id(("chat-jump-row", at));
        };
        let here = match &jumps.at {
            Some(id) => *id == jump.id,
            None => self
                .said_at()
                .is_some_and(|said| self.said[said].1 == jump.id),
        };
        let id = jump.id.clone();
        div()
            .id(("chat-jump-row", at))
            .debug_selector(|| format!("chat-to-{}", jump.id))
            .h(ui.px(JUMP_ROW))
            .w_full()
            .flex()
            .items_center()
            .gap(ui.px(10.0))
            .px(ui.px(9.0))
            .rounded(ui.px(7.0))
            .text_size(ui.px(12.5))
            .text_color(if here { ink.bright } else { ink.dim })
            .when(here, |row| row.bg(ink.accent.opacity(0.13)))
            .cursor_pointer()
            .hover(|row| row.bg(ink.accent.opacity(0.13)).text_color(ink.bright))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.jump(id.clone(), cx)))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(jump.text.clone()),
            )
            .children(jump.at.map(|time| {
                div()
                    .flex_shrink_0()
                    .text_color(ink.dimmer)
                    .child(clock(time))
            }))
    }

    /// `Open Terminal`: where what cannot be done here is done.
    fn to_terminal(&self, ui: &UiFont, ink: Ink, cx: &mut Context<Self>) -> Stateful<Div> {
        div()
            .id("chat-terminal")
            .debug_selector(|| "chat-terminal".into())
            .flex_shrink_0()
            .px(ui.px(13.0))
            .py(ui.px(4.0))
            .rounded(ui.px(8.0))
            .bg(ink.text.opacity(0.09))
            .text_size(ui.px(13.0))
            .text_color(ink.text)
            .whitespace_nowrap()
            .cursor_pointer()
            .hover(|button| button.bg(ink.text.opacity(0.15)))
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(ChatEvent::Terminal)))
            .child("Open Terminal")
    }

    /// What a waiting agent asks, only to be read (P5-222): it is answered in its terminal.
    fn asked(&self, ui: &UiFont, ink: Ink, cx: &mut Context<Self>) -> Option<Div> {
        if self.facts.status != Some(Status::Waiting) {
            return None;
        }
        let agent = called(self.facts.kind.as_deref());
        let asked = self.facts.asked.as_ref();
        let command = asked.and_then(|asked| asked.code.as_ref());
        // Without a question, corral's one line for a command says no more than the title.
        let asks: Vec<_> = asked.map_or(Vec::new(), |asked| {
            let asks = asked.asks.iter();
            asks.filter(|(_, options)| command.is_none() || !options.is_empty())
                .collect()
        });
        let title = match (asked, asks.is_empty()) {
            (None, _) => format!("{agent} is waiting for you"),
            (Some(_), true) => format!("{agent} wants to run a command"),
            (Some(_), false) => format!("{agent} is asking"),
        };
        let cut = asked.is_some_and(|asked| asked.cut);
        let questions = asks.iter().map(|(question, options)| {
            div()
                .flex()
                .flex_col()
                .gap(ui.px(3.0))
                .child(
                    div()
                        .text_size(ui.px(14.5))
                        .text_color(ink.bright)
                        .child(question.clone()),
                )
                .children(options.iter().map(|option| {
                    div()
                        .flex()
                        .gap(ui.px(8.0))
                        .text_size(ui.px(13.5))
                        .child(div().flex_shrink_0().text_color(ink.dimmer).child("–"))
                        .child(div().min_w(px(0.0)).child(option.clone()))
                }))
        });
        let count = asks.len();
        let command = command.map(|command| {
            let end = if cut { "…" } else { "" };
            div()
                .px(ui.px(12.0))
                .py(ui.px(8.0))
                .rounded(ui.px(8.0))
                .bg(ink.ground)
                .font(self.mono.clone())
                .text_size(ui.px(CODE))
                .child(format!("{}{end}", command.trim()))
        });
        let short = cut && command.is_none();
        let card = div()
            .debug_selector(|| "chat-asked".into())
            .w_full()
            .max_w(ui.px(COLUMN))
            .flex()
            .flex_col()
            .gap(ui.px(10.0))
            .px(ui.px(16.0))
            .pt(ui.px(13.0))
            .pb(ui.px(14.0))
            .rounded(ui.px(12.0))
            .bg(ink.yellow.opacity(0.1))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .text_size(ui.px(13.0))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(ink.yellow)
                            .child(title),
                    )
                    .when(count > 1, |head| {
                        let count = div()
                            .text_color(ink.dim)
                            .child(format!("{count} questions"));
                        head.child(count)
                    }),
            )
            .when(count > 0 || command.is_some(), |card| {
                card.child(
                    div()
                        .id("chat-asks")
                        .max_h(ui.px(ASKED_MOST))
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap(ui.px(12.0))
                        .children(questions)
                        .children(command)
                        .when(short, |asks| {
                            let more = "There is more: corral cut it short.";
                            asks.child(div().text_color(ink.dim).child(more))
                        }),
                )
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(ui.px(12.0))
                    .text_size(ui.px(13.0))
                    .text_color(ink.dim)
                    .child("Answer it in the terminal.")
                    .child(self.to_terminal(ui, ink, cx)),
            );
        Some(
            div()
                .flex_shrink_0()
                .flex()
                .justify_center()
                .px(ui.px(BESIDE))
                .pt(ui.px(4.0))
                .pb(ui.px(12.0))
                .child(card),
        )
    }

    /// Why what is in the box does not go, over it: a command, someone typing in the terminal, or
    /// what corral said.
    fn word(&self, ui: &UiFont, ink: Ink, cx: &mut Context<Self>) -> Option<Div> {
        let facts = &self.facts;
        let line = |name: &'static str, words: String| {
            div()
                .debug_selector(|| name.into())
                .flex()
                .items_center()
                .justify_between()
                .gap(ui.px(12.0))
                .px(ui.px(14.0))
                .pb(ui.px(6.0))
                .text_size(ui.px(12.5))
                .text_color(ink.yellow)
                .child(div().min_w(px(0.0)).child(words))
        };
        if facts.held {
            let line = line("chat-unsent", inbox::UNSENT.into());
            return Some(line.child(self.to_terminal(ui, ink, cx)));
        }
        if let Some(left) = self.left(cx) {
            let words = format!("Someone just typed in its terminal. This goes in {left}s");
            let cancel = div()
                .id("chat-wait-cancel")
                .debug_selector(|| "chat-wait-cancel".into())
                .flex_shrink_0()
                .px(ui.px(13.0))
                .py(ui.px(4.0))
                .rounded(ui.px(8.0))
                .bg(ink.text.opacity(0.09))
                .text_color(ink.text)
                .cursor_pointer()
                .hover(|button| button.bg(ink.text.opacity(0.15)))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.take_back(cx)))
                .child("Cancel");
            return Some(line("chat-wait", words).child(cancel));
        }
        if let Some(why) = &self.refused {
            return Some(line("chat-refused", why.clone()));
        }
        if self.typing() && chat::command(self.input.read(cx).text()) {
            let words = "Commands with / or ! are typed in the terminal.".into();
            let line = line("chat-command-note", words);
            return Some(line.child(self.to_terminal(ui, ink, cx)));
        }
        None
    }

    /// Where a message is typed, with what the agent runs on and where under it.
    fn foot(&self, window: &Window, ui: &UiFont, ink: Ink, cx: &mut Context<Self>) -> Div {
        let (facts, input) = (&self.facts, self.input.read(cx));
        let typing = self.typing();
        let lit = typing && input.focus_handle(cx).is_focused(window);
        let text = input.text();
        let ready = typing
            && self.sending.is_none()
            && !facts.busy
            && !text.trim().is_empty()
            && !chat::command(text);
        let field = if typing {
            div()
                .id("chat-input")
                .debug_selector(|| "chat-input".into())
                .track_scroll(&self.typed)
                .max_h(ui.px(TEXT * LINE * TYPED_LINES))
                .overflow_y_scroll()
                .cursor_text()
                .child(self.input.clone())
        } else {
            let shut = match (&self.waits, facts.way) {
                (Some(_), _) | (None, Some(_)) => text.to_owned(),
                (None, None) => facts.shut.clone(),
            };
            div()
                .id("chat-shut")
                .debug_selector(|| "chat-shut".into())
                .max_h(ui.px(TEXT * LINE * TYPED_LINES))
                .overflow_hidden()
                .text_color(ink.dim)
                .child(shut)
        };
        let part = |icon: Option<Icon>, words: String| {
            div()
                .min_w(px(0.0))
                .flex()
                .items_center()
                .gap(ui.px(5.0))
                .children(icon.map(|icon| footer_icon::sized(icon, ink.dim, ui.scale(13.0))))
                .child(
                    div()
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(words),
                )
        };
        let dir = facts.cwd.as_deref();
        let dir = dir.map(|dir| crate::window::short_dir(dir, facts.home.as_deref()));
        let model = Some(facts.model.clone()).filter(|model| !model.is_empty());
        let stop = self.can_stop().then(|| {
            div()
                .id("chat-stop")
                .debug_selector(|| "chat-stop".into())
                .flex_shrink_0()
                .h(ui.px(30.0))
                .px(ui.px(11.0))
                .flex()
                .items_center()
                .gap(ui.px(7.0))
                .rounded(ui.px(9.0))
                .bg(ink.text.opacity(0.1))
                .text_color(ink.text)
                .map(|stop| match self.stopping {
                    0 => stop
                        .cursor_pointer()
                        .hover(|stop| stop.bg(ink.text.opacity(0.16)))
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.stop_agent(cx))),
                    _ => stop.opacity(0.5),
                })
                .child(footer_icon::sized(Icon::Stop, ink.text, ui.scale(12.0)))
                .child("Stop")
                // The key is the box's.
                .when(typing, |stop| {
                    stop.child(div().text_color(ink.dimmer).child("esc"))
                })
        });
        let send = div()
            .id("chat-send")
            .debug_selector(|| "chat-send".into())
            .flex_shrink_0()
            .size(ui.px(30.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(ui.px(9.0))
            .map(|send| match ready {
                true => send
                    .bg(ink.accent)
                    .cursor_pointer()
                    .hover(|send| send.opacity(0.9))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.send(cx))),
                false => send.bg(ink.text.opacity(0.08)),
            })
            .child(footer_icon::sized(
                Icon::Return,
                if ready { ink.ground } else { ink.dimmer },
                ui.scale(15.0),
            ));
        let bar = div()
            .mt(ui.px(8.0))
            .h(ui.px(30.0))
            .flex()
            .items_center()
            .gap(ui.px(16.0))
            .text_size(ui.px(12.5))
            .text_color(ink.dim)
            .whitespace_nowrap()
            .children(model.map(|model| part(None, model).flex_shrink_0()))
            .children(dir.map(|dir| part(Some(Icon::Folder), dir)))
            .children(
                facts
                    .branch
                    .clone()
                    .map(|branch| part(Some(Icon::Branch), branch)),
            )
            .child(div().flex_1())
            .children(stop)
            .child(send);
        let well = div()
            .debug_selector(|| "chat-box".into())
            .flex()
            .flex_col()
            .pt(ui.px(12.0))
            .pr(ui.px(12.0))
            .pb(ui.px(10.0))
            .pl(ui.px(16.0))
            .rounded(ui.px(14.0))
            .border_1()
            .border_color(if lit {
                ink.accent.opacity(0.55)
            } else {
                ink.line
            })
            .bg(ink.up)
            .child(field)
            .child(bar);
        div()
            .flex_shrink_0()
            .flex()
            .justify_center()
            .px(ui.px(TYPED_BESIDE))
            .pb(ui.px(16.0))
            .child(
                div()
                    .w_full()
                    .max_w(ui.px(TYPED))
                    .children(self.word(ui, ink, cx))
                    .child(well),
            )
    }

    /// An agent whose conversation corral cannot read.
    fn unsupported(&self, ui: &UiFont, ink: Ink, cx: &mut Context<Self>) -> Div {
        div()
            .debug_selector(|| "chat-none".into())
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(ui.px(8.0))
            .px(ui.px(24.0))
            .text_center()
            .text_color(ink.dim)
            .child(
                div()
                    .text_size(ui.px(15.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(ink.bright)
                    .child("No chat for this agent yet"),
            )
            .child("paddock can’t read its conversation. It works as usual in the terminal.")
            .child(self.to_terminal(ui, ink, cx))
    }

    /// Over the conversation while it cannot be read on: what was read stays.
    fn strip(&self, ui: &UiFont, ink: Ink) -> Option<Div> {
        let words = match (&self.facts.away, &self.problem) {
            (Some(machine), _) => {
                format!("Disconnected from {machine} — the chat goes on once it is back")
            }
            (None, Some(why)) if !self.entries.is_empty() => {
                format!("Can't read on: {why} — trying again")
            }
            _ => return None,
        };
        Some(
            div()
                .debug_selector(|| "chat-strip".into())
                .flex_shrink_0()
                .px(ui.px(14.0))
                .py(ui.px(4.0))
                .bg(ink.yellow.opacity(0.1))
                .text_size(ui.px(11.5))
                .text_color(ink.yellow)
                .child(words),
        )
    }
}

/// Selected words' ground.
fn on(ground: Hsla) -> HighlightStyle {
    HighlightStyle {
        background_color: Some(ground),
        ..HighlightStyle::default()
    }
}

/// The user's mark beside what they said.
fn you_mark(ui: &UiFont, ink: Ink) -> Div {
    div()
        .rounded_full()
        .bg(ink.accent.opacity(0.24))
        .text_size(ui.px(12.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(ink.accent)
        .child("Y")
}

/// Under a message that took with it what was left in the agent's input box.
fn merged(ui: &UiFont, ink: Ink) -> Div {
    let words = "What was left unsent in its terminal’s input box went with it.";
    div()
        .debug_selector(|| "chat-merged".into())
        .text_size(ui.px(12.5))
        .text_color(ink.yellow)
        .child(words)
}

/// The room of what is between messages: in line with their words, its own words' edge.
fn aside(ui: &UiFont, ink: Ink) -> Div {
    div()
        .ml(ui.px(AVATAR + GAP - 8.0))
        .text_size(ui.px(13.0))
        .text_color(ink.dim)
}

fn chevron(open: bool, color: Hsla, ui: &UiFont) -> AnyElement {
    let degrees = if open { 90.0 } else { 0.0 };
    footer_icon::leaning(Icon::Forward, degrees, color, ui.scale(12.0)).into_any_element()
}

impl Render for ChatView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (ui, ink) = (UiFont::get(cx), self.ink());
        // The box was shut or opened, or the conversation clicked: the keys go where they belong.
        let (keys, input) = (self.focus_handle(cx), self.input.read(cx).focus_handle(cx));
        if !keys.is_focused(window) && (input.is_focused(window) || self.focus.is_focused(window)) {
            window.focus(&keys, cx);
        }
        self.drawn.clear();
        let chat = div()
            .id("chat")
            .debug_selector(|| "chat".into())
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .bg(ink.ground)
            .text_size(ui.px(TEXT))
            .line_height(relative(LINE))
            .text_color(ink.text)
            .capture_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::find))
            .on_action(cx.listener(Self::enter))
            .on_action(cx.listener(Self::escape));
        if self.facts.reads == Some(false) {
            return chat.child(self.unsupported(&ui, ink, cx));
        }
        chat.children(self.strip(&ui, ink))
            .child(self.conversation(&ui, ink, cx))
            .children(self.asked(&ui, ink, cx))
            .child(self.foot(window, &ui, ink, cx))
    }
}
