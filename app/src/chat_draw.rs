//! How a chat is drawn (DESIGN §13 P5-230, P5-237), as the mockups `refined.html` and `softer.html`
//! have it: what is said as on a page, the steps of a turn in one line that opens, and the
//! messages to jump to at the right.
use super::*;
use crate::{
    activity,
    card::{self, how_long},
    chat::{Action, Did, Happened, Source, Step},
    chat_text::{Inks, Set},
    chat_words::{Run, Words},
    fonts::UiFont,
    footer_icon::{self, Icon},
    integrations, kind_icon,
    markdown::{Block, Marker, Span},
    motion, palette,
    palette::Rgb,
    popover, preset,
    quota_view::even,
    right_panel::Tip,
    unfold::unfold,
};
use gpui::{
    Animation, AnimationExt as _, AnyElement, App, BoxShadow, Canvas, ClickEvent, Div,
    DragMoveEvent, FontStyle, FontWeight, HighlightStyle, Hsla, Render, ScrollWheelEvent,
    SharedString, Stateful, StyledText, canvas, div, linear_color_stop, linear_gradient, list,
    relative, uniform_list,
};
use unicode_segmentation::UnicodeSegmentation;

/// Sizes, in points at the base interface size. What is said, and its lines by that size.
const TEXT: f32 = 15.0;
const LINE: f32 = 1.8;
/// What the user said: its lines, the room in it, how round it is and how much of the column it
/// takes at most. Of more lines than `LONG`, `CUT` and a little are shown, fading out.
const SAID_LINE: f32 = 25.0;
const SAID_X: f32 = 16.0;
const SAID_ROUND: f32 = 18.0;
const SAID_MOST: f32 = 0.8;
const LONG: usize = 8;
const CUT: f32 = 146.0;
const CUT_FADE: f32 = 62.0;
/// Over the first line, under the last, and between two turns.
const OVER: f32 = 30.0;
const UNDER: f32 = 44.0;
const TURN: f32 = 38.0;
/// The line of a turn's steps, and each step under it.
const WORKED: f32 = 12.5;
const WORKED_LINE: f32 = 22.0;
const MARK: f32 = 15.0;
const STEP: f32 = 13.5;
const STEP_LINE: f32 = 29.0;
/// Small words: a time, what went wrong.
const SMALL: f32 = 12.0;
/// Code, and an opened step's lines and the most of them seen at once.
const CODE: f32 = 12.5;
const CODE_LINE: f32 = 21.0;
const BOX_LINE: f32 = 19.0;
const BOX_PAD: f32 = 10.0;
const BOX_MOST: f32 = 360.0;
/// How far the conversation fades out under the pane's header and over the box.
const FADE: f32 = 26.0;
const FADE_UNDER: f32 = 30.0;
/// The handles at either side of what is said: how wide each is felt, how far out it begins, and
/// the bar that shows in it.
const GRIP: f32 = 18.0;
const GRIP_OUT: f32 = 34.0;
const GRIP_BAR: f32 = 56.0;
/// The marks at the right, the list that comes out of them and its rows.
pub(super) const MARKS: f32 = 30.0;
const JUMPS: f32 = 310.0;
const JUMP_ROW: f32 = 28.0;
const JUMP_ROWS: usize = 12;
/// Where a message is typed: how much wider than what is said, its line and the most of them.
const TYPED: f32 = 36.0;
const TYPED_LINE: f32 = 24.0;
const TYPED_LINES: f32 = 8.0;
const ASKED_MOST: f32 = 300.0;

/// How much of the theme's text the chat's ground takes over the terminal's on a dark theme, and
/// how far towards white it goes on a light one.
const LIFT: f32 = 0.07;
const LIFT_LIGHT: f32 = 0.9;

/// A pane's ground while it shows its chat: a step lighter than its terminal's (P5-237), of the
/// theme's own colours.
pub fn ground(theme: &Theme) -> Hsla {
    hsla(theme.terminal().background, 1.0).blend(match theme.is_light() {
        true => gpui::white().opacity(LIFT_LIGHT),
        false => hsla(theme.fg(|t| t.agents_text), LIFT),
    })
}

/// The chat's colours.
#[derive(Clone, Copy)]
pub(crate) struct Ink {
    pub(crate) ground: Hsla,
    pub(crate) text: Hsla,
    pub(crate) bright: Hsla,
    pub(crate) dim: Hsla,
    pub(crate) dimmer: Hsla,
    pub(crate) accent: Hsla,
    /// What is written on the accent.
    pub(crate) on: Hsla,
    /// The ground of the list of messages, a panel like the others.
    pub(crate) up: Hsla,
    /// That of the box and of what floats over the conversation.
    pub(crate) float: Hsla,
    /// Of what the user said, of code in the words and of a block of it.
    pub(crate) said: Hsla,
    pub(crate) word: Hsla,
    pub(crate) code: Hsla,
    pub(crate) line: Hsla,
    pub(crate) green: Hsla,
    pub(crate) blue: Hsla,
    pub(crate) yellow: Hsla,
    pub(crate) red: Hsla,
    pub(crate) selected: Hsla,
}

fn rgb(color: Hsla) -> Rgb {
    let color = gpui::Rgba::from(color);
    let part = |part: f32| (part * 255.0).round() as u8;
    (part(color.r), part(color.g), part(color.b))
}

impl Ink {
    /// The theme's own, what is written moved only as far as it has to be to read on the chat's
    /// ground: small words too.
    pub(crate) fn of(theme: &Theme) -> Ink {
        let ground = ground(theme);
        let on = rgb(ground);
        let ink = |pick: fn(&preset::Theme) -> preset::Color, least| {
            hsla(palette::legible(theme.fg(pick), on, least), 1.0)
        };
        let text = ink(|t| t.agents_text, 7.0);
        let accent = ink(|t| t.agents_accent, 4.5);
        let light = theme.is_light();
        Ink {
            ground,
            text,
            bright: ink(|t| t.bright, 7.0),
            dim: ink(|t| t.agents_dim, 4.5),
            dimmer: ink(|t| t.agents_dimmer, 3.8),
            accent,
            on: hsla(palette::legible(on, rgb(accent), 4.5), 1.0),
            up: popover::ground(theme),
            float: match light {
                true => ground,
                false => ground.blend(text.opacity(0.045)),
            },
            said: ground.blend(accent.opacity(0.17)),
            word: text.opacity(0.07),
            code: match light {
                true => text.opacity(0.05),
                false => gpui::black().opacity(0.16),
            },
            line: ink(|t| t.agents_rule, 1.0),
            green: ink(|t| t.agents_green, 4.5),
            blue: ink(|t| t.agents_blue, 4.5),
            yellow: ink(|t| t.agents_yellow, 4.5),
            red: ink(|t| t.agents_red, 4.5),
            selected: hsla(theme.fg(|t| t.focus), 0.3),
        }
    }
}

/// How words are set.
#[derive(Clone, Copy)]
struct Look {
    size: f32,
    /// A line's height, by the size.
    line: f32,
    color: Hsla,
    weight: FontWeight,
}

/// What a line of the conversation is drawn with.
#[derive(Clone)]
struct Page {
    ui: UiFont,
    ink: Ink,
    /// The interface's font.
    font: Font,
    /// How wide what is said is.
    column: Pixels,
}

impl Page {
    /// The words `text` alone.
    fn plain(&self, text: String, look: Look, font: &Font) -> Words {
        let run = Run {
            len: text.len(),
            font: Font {
                weight: look.weight,
                ..font.clone()
            },
            size: self.ui.px(look.size),
            color: look.color,
            underline: false,
            ground: None,
        };
        Words::new(text, vec![run], self.ui.px(look.size * look.line))
    }

    /// Markdown's words in their styles. Code among them is in the same font as they are, a
    /// little heavier on a round ground.
    fn styled(&self, spans: &[Span], look: Look) -> Words {
        let ink = self.ink;
        let text: String = spans.iter().map(|span| span.text.as_str()).collect();
        let runs = spans
            .iter()
            .filter(|span| !span.text.is_empty())
            .map(|span| Run {
                len: span.text.len(),
                font: Font {
                    weight: match (span.bold, span.code) {
                        (true, _) => FontWeight::SEMIBOLD,
                        (_, true) if look.weight == FontWeight::NORMAL => FontWeight::MEDIUM,
                        _ => look.weight,
                    },
                    style: match span.italic {
                        true => FontStyle::Italic,
                        false => FontStyle::Normal,
                    },
                    ..self.font.clone()
                },
                size: self.ui.px(look.size * if span.code { 0.96 } else { 1.0 }),
                color: match (span.link, span.bold || span.code) {
                    (true, _) => ink.accent,
                    (_, true) if look.color == ink.text => ink.bright,
                    (_, true) if look.color == ink.dim => ink.text,
                    _ => look.color,
                },
                underline: span.link,
                ground: span.code.then_some(ink.word),
            });
        Words::new(text, runs.collect(), self.ui.px(look.size * look.line))
    }

    fn body(&self) -> Look {
        Look {
            size: TEXT,
            line: LINE,
            color: self.ink.text,
            weight: FontWeight::NORMAL,
        }
    }
}

/// The local clock at `time`, Unix seconds: `09:05`.
pub(crate) fn clock(time: f64) -> String {
    let time = time as i64;
    let minute = (time + activity::local_offset(time)).rem_euclid(86400) / 60;
    format!("{:02}:{:02}", minute / 60, minute % 60)
}

/// The day and the clock at `time`: `Today 09:05`, `Dec 26 09:05`.
fn dated(time: f64) -> String {
    let day = day(time);
    match day == activity::today() {
        true => format!("Today {}", clock(time)),
        false => {
            let (_, month, of) = activity::date(day);
            let month = activity::MONTHS[month as usize - 1];
            format!("{month} {of} {}", clock(time))
        }
    }
}

fn day(time: f64) -> activity::Day {
    activity::day_of(time as i64, activity::local_offset(time as i64))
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

/// Whether the cells of a table's column are numbers, which end at the right as in a ledger.
fn numbers(rows: &[Vec<Vec<Span>>], column: usize) -> bool {
    let number = |cell: &Vec<Span>| {
        let text: String = cell.iter().map(|span| span.text.as_str()).collect();
        let text = text.trim_start_matches(['+', '-', '−', '~', '$', '¥', '<', '>', ' ']);
        text.starts_with(|c: char| c.is_ascii_digit()) && text.chars().count() <= 12
    };
    let mut cells = rows.iter().filter_map(|row| row.get(column)).peekable();
    cells.peek().is_some() && cells.all(number)
}

/// The shadow under what floats over the conversation.
fn shadow(theme: &Theme, ui: &UiFont, alpha: f32, down: f32, blur: f32, spread: f32) -> BoxShadow {
    BoxShadow {
        color: gpui::black().opacity(theme.shade(alpha)),
        offset: point(px(0.0), ui.px(down)),
        blur_radius: ui.px(blur),
        spread_radius: ui.px(spread),
        inset: false,
    }
}

/// `ground` over what is behind it, from none to all of it, down or up, `tall` high: words go out
/// of sight under it. The ground is one colour throughout, so no edge of this shows.
fn fade(ground: Hsla, down: bool) -> Canvas<()> {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let angle = if down { 180.0 } else { 0.0 };
            let (clear, whole) = (ground.opacity(0.0), ground);
            window.paint_quad(gpui::fill(
                bounds,
                linear_gradient(
                    angle,
                    linear_color_stop(clear, 0.0),
                    linear_color_stop(whole, 0.92),
                ),
            ));
        },
    )
}

/// A dot between two things in a line.
fn dot(ui: &UiFont, color: Hsla) -> Div {
    div()
        .flex_shrink_0()
        .mx(ui.px(9.0))
        .size(ui.px(3.0))
        .rounded_full()
        .bg(color)
}

/// The lines added and removed, each in its colour.
fn plus_minus(ui: &UiFont, ink: Ink, (added, removed): (u64, u64)) -> Div {
    div()
        .flex()
        .gap(ui.px(5.0))
        .child(div().text_color(ink.green).child(format!("+{added}")))
        .when(removed > 0, |lines| {
            lines.child(div().text_color(ink.red).child(format!("−{removed}")))
        })
}

/// Words a light goes over, over and over: something is at work there.
fn sheen(id: &'static str, text: String, from: Hsla, to: Hsla) -> AnyElement {
    let letters: Vec<Range<usize>> = text
        .grapheme_indices(true)
        .map(|(at, letter)| at..at + letter.len())
        .collect();
    let count = letters.len() as f32;
    // How many letters it is wide, either side of its middle.
    let band = (count * 0.35).max(6.0);
    div()
        .overflow_hidden()
        .text_ellipsis()
        .with_animation(
            id,
            Animation::new(Duration::from_millis(2600))
                .repeat_synced()
                .with_max_fps(20.0),
            move |words, delta| {
                let middle = delta * (count + 2.0 * band) - band;
                let lit = letters.iter().enumerate().map(|(at, range)| {
                    let near = 1.0 - ((at as f32 - middle).abs() / band).min(1.0);
                    let color = motion::mix(from, to, near);
                    (range.clone(), HighlightStyle::color(color))
                });
                let lit: Vec<_> = lit.collect();
                words.child(StyledText::new(text.clone()).with_highlights(lit))
            },
        )
        .into_any_element()
}

impl ChatView {
    /// What is selected of the piece of the item at `at`, by the piece and how long it is.
    fn selected(&self, at: usize) -> impl Fn(usize, usize) -> Option<Range<usize>> + 'static {
        let selection = self.selection.clone();
        let places: HashMap<String, usize> = selection
            .ids()
            .filter_map(|id| Some((id.to_owned(), self.talk.place(id)?)))
            .collect();
        move |piece, len| selection.within((at, piece, len), |id| places.get(id).copied())
    }

    /// The room over line `at`: one turn is well apart from the next, a step close to the one
    /// before it.
    fn over(&self, at: usize) -> f32 {
        let entry = &self.entries[at];
        let Some(before) = at.checked_sub(1).map(|at| &self.entries[at]) else {
            return OVER;
        };
        if let Some(step) = entry.step {
            let word = matches!(self.talk.items()[step].what, What::Assistant { .. });
            let first = before.step.is_none();
            return match self.talk.is_open(&entry.row, &self.open) {
                true if first => 9.0,
                true => 0.0,
                false if word => 14.0,
                false => match first || !self.stepped(at - 1) {
                    true => 9.0,
                    false => 0.0,
                },
            };
        }
        match (entry.row.kind, before.row.kind) {
            (Kind::You | Kind::Command, Kind::Time) => 0.0,
            (Kind::Time, _) => TURN + 6.0,
            (Kind::You | Kind::Command | Kind::Sent(_), _) => TURN,
            (Kind::Agent, Kind::Steps { .. } | Kind::Agent) => 15.0,
            _ => 20.0,
        }
    }

    /// Whether line `at` is a step, not a word between them.
    fn stepped(&self, at: usize) -> bool {
        let step = self.entries.get(at).and_then(|entry| entry.step);
        step.is_some_and(|step| !matches!(self.talk.items()[step].what, What::Assistant { .. }))
    }

    /// A line of the conversation, `at` in the list.
    fn entry(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(entry) = self.entries.get(at).cloned() else {
            return div().into_any_element();
        };
        let ui = UiFont::get(cx);
        let page = Page {
            ink: Ink::of(&self.theme),
            font: window.text_style().font(),
            column: ui.px(self.wide(ui.scale(1.0))),
            ui,
        };
        let ui = &page.ui;
        let line = match (entry.step, entry.row.kind) {
            (Some(step), _) => self.under(step, &entry, at, &page, cx),
            (None, Kind::You) => self.you(&entry, at, &page, window, cx),
            (None, Kind::Agent) => self.agent(&entry, at, &page, cx),
            (None, Kind::Steps { live }) => self.steps(&entry, at, live, &page, cx),
            (None, Kind::Command) => self.command(&entry, at, &page, cx),
            (None, Kind::Note) => self.note(&entry, &page),
            (None, Kind::Time) => self.time(&entry, &page),
            (None, Kind::Sent(sent)) => self.sent(sent, &entry, &page, window, cx),
        };
        let last = at + 1 == self.entries.len();
        let over = ui.px(self.over(at));
        // The end of the turn before is told there, in the room between the two: the pointer in
        // it is still at that turn.
        let turn = |at: usize| {
            (
                self.entries[at].step.is_some(),
                self.entries[at].id().to_owned(),
            )
        };
        let points = |id: &'static str, at: usize, cx: &mut Context<Self>| {
            let name = turn(at);
            div().id((id, at)).on_hover(
                cx.listener(move |this, over: &bool, _, cx| this.point(name.clone(), *over, cx)),
            )
        };
        let pointed = self.pointed();
        let gap = match at.checked_sub(1) {
            Some(before) => points("chat-gap", before, cx).when(pointed == Some(before), |gap| {
                gap.children(self.foot_of(before, &page, cx))
            }),
            None => div().id(("chat-gap", at)),
        };
        let line = div()
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .px(ui.px(BESIDE))
            .child(
                gap.relative()
                    .w_full()
                    .max_w(page.column)
                    .h(over)
                    .flex_shrink_0(),
            )
            .child(
                points("chat-line", at, cx)
                    .w_full()
                    .max_w(page.column)
                    .child(line),
            )
            .when(last, |line| {
                line.child(
                    points("chat-end", at, cx)
                        .relative()
                        .w_full()
                        .max_w(page.column)
                        .h(ui.px(UNDER))
                        .flex_shrink_0()
                        .when(pointed == Some(at), |end| {
                            end.children(self.foot_of(at, &page, cx))
                        }),
                )
            });
        // A step that was just begun takes the place of the one that went from over it.
        if let Some(share) = self.share(&format!("new {}", entry.id())) {
            return line.opacity(share).into_any_element();
        }
        match self.share(&name(&entry)) {
            Some(share) => unfold(line.opacity(share), self.room.get(), share).into_any_element(),
            None => line.into_any_element(),
        }
    }

    /// The last line of the turn the pointer is at, once the turn is over.
    fn pointed(&self) -> Option<usize> {
        let (step, id) = self.over.as_ref()?;
        let there = |entry: &Entry| entry.step.is_some() == *step && entry.id() == id;
        let at = self.entries.iter().position(there)?;
        let turn = self.turn(at);
        let on =
            |entry: &Entry| matches!(entry.row.kind, Kind::Steps { live: true } | Kind::Sent(_));
        let over = !self.entries[turn.clone()].iter().any(on);
        over.then(|| turn.end - 1)
    }

    /// Under the turn that ends at line `at`: `Copy`, of what the agent said last in it, and when
    /// that was.
    fn foot_of(&self, at: usize, page: &Page, cx: &mut Context<Self>) -> Option<Div> {
        let (ui, ink) = (&page.ui, page.ink);
        let turn = &self.entries[self.turn(at)];
        let item = |entry: &Entry| &self.talk.items()[entry.row.items.start];
        let said = turn
            .iter()
            .rev()
            .find(|entry| entry.row.kind == Kind::Agent);
        let asked = turn.iter().find(|entry| place_of(entry).is_some());
        let time = item(said.or(asked)?).at;
        let copy = said.map(|entry| {
            let text = self.text(item(entry)).0.to_owned();
            self.copy_button(format!("turn {}", entry.id()), text, ui, ink, cx)
        });
        Some(
            div()
                .absolute()
                .left_0()
                .top(ui.px(9.0))
                .h(ui.px(20.0))
                .flex()
                .items_center()
                .gap(ui.px(14.0))
                .text_size(ui.px(SMALL))
                .line_height(ui.px(20.0))
                .text_color(ink.dimmer)
                .children(copy)
                .children(time.map(|time| {
                    let words = match day(time) == activity::today() {
                        true => clock(time),
                        false => dated(time),
                    };
                    div().font_features(even()).child(words)
                })),
        )
    }

    /// `Copy`, or for a moment `Copied`.
    fn copy_button(
        &self,
        name: String,
        text: String,
        ui: &UiFont,
        ink: Ink,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let copied = self.copied.as_ref().is_some_and(|(was, _)| *was == name);
        div()
            .id(SharedString::from(format!("chat-copy-{name}")))
            .debug_selector(|| "chat-copy".into())
            .text_size(ui.px(SMALL))
            .line_height(ui.px(20.0))
            .text_color(if copied { ink.dim } else { ink.dimmer })
            .cursor_pointer()
            .hover(|copy| copy.text_color(ink.bright))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.copy_text(name.clone(), text.clone(), cx)
            }))
            .child(if copied { "Copied" } else { "Copy" })
    }

    /// What the agent said in full: no name, no frame, the first of it a little brighter.
    fn agent(&mut self, entry: &Entry, at: usize, page: &Page, cx: &mut Context<Self>) -> Div {
        let place = entry.row.items.start;
        let item = self.talk.items()[place].clone();
        let words = self.prose(place, page.body(), true, page, cx);
        div()
            .debug_selector(|| format!("chat-{}", item.id))
            .w_full()
            .flex()
            .flex_col()
            .child(words.cursor_text())
            .children(self.rest(&item, at, page, cx))
    }

    /// Under a message corral cut short: how to have the rest.
    fn rest(
        &self,
        item: &Item,
        at: usize,
        page: &Page,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let (words, asks) = self.cut(item)?;
        let (id, ink) = (item.id.clone(), page.ink);
        Some(
            div()
                .id(("chat-rest", at))
                .mt(page.ui.px(6.0))
                .text_size(page.ui.px(WORKED))
                .line_height(relative(1.5))
                .text_color(ink.dimmer)
                .when(asks, |rest| {
                    rest.cursor_pointer()
                        .hover(|rest| rest.text_color(ink.bright))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.seen.remove(&id);
                            this.toggle_item(id.clone(), cx)
                        }))
                })
                .child(words),
        )
    }

    /// Its words, and whether a click asks for it.
    fn cut(&self, item: &Item) -> Option<(String, bool)> {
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

    /// What the agent said, its Markdown's blocks one under another; the first paragraph
    /// `leads` when it is a little brighter. The pieces are in the order of `chat_text::pieces`.
    fn prose(
        &mut self,
        place: usize,
        look: Look,
        leads: bool,
        page: &Page,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = self.talk.items()[place].id.clone();
        let blocks = self.blocks(place);
        let (ui, ink, selected) = (&page.ui, page.ink, self.selected(place));
        let mut piece = 0;
        let mut set = |words: Words| {
            let on = selected(piece, words.len()).map(|range| (range, ink.selected));
            piece += 1;
            self.drawn.words(&id, piece - 1, words.selected(on))
        };
        let mut out = div().w_full().flex().flex_col();
        for (n, block) in blocks.iter().enumerate() {
            let item = |block: Option<&Block>| matches!(block, Some(Block::Item { .. }));
            let near = item(Some(block)) && n > 0 && item(blocks.get(n - 1));
            let over = match n {
                0 => 0.0,
                _ if near => 7.0,
                _ => look.size - 1.0,
            };
            let block = match block {
                Block::Paragraph(spans) => {
                    let color = match n == 0 && leads {
                        true => ink.bright,
                        false => look.color,
                    };
                    div().child(set(page.styled(spans, Look { color, ..look })))
                }
                Block::Heading(level, spans) => {
                    let look = Look {
                        size: match level {
                            1 => 18.0,
                            2 => 16.5,
                            _ => 15.5,
                        },
                        line: 1.5,
                        color: ink.bright,
                        weight: FontWeight::SEMIBOLD,
                    };
                    let over = if n > 0 { 6.0 } else { 0.0 };
                    div().pt(ui.px(over)).child(set(page.styled(spans, look)))
                }
                Block::Item {
                    depth,
                    marker,
                    spans,
                } => {
                    let tall = ui.px(look.size * look.line);
                    let mark = match marker {
                        Some(Marker::Bullet) => div().h(tall).flex().items_center().child(
                            div()
                                .ml(ui.px(3.0))
                                .size(ui.px(4.0))
                                .rounded_full()
                                .map(|dot| match depth {
                                    0 => dot.bg(ink.text.opacity(0.4)),
                                    _ => dot.border_1().border_color(ink.text.opacity(0.45)),
                                }),
                        ),
                        Some(Marker::Number(n)) => div()
                            .text_size(ui.px(look.size))
                            .line_height(tall)
                            .text_color(ink.dimmer)
                            .font_features(even())
                            .pr(ui.px(7.0))
                            .child(format!("{n}.")),
                        None => div(),
                    };
                    div()
                        .flex()
                        .pl(ui.px(18.0 * *depth as f32))
                        .child(mark.flex_shrink_0().min_w(ui.px(18.0)))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .child(set(page.styled(spans, look))),
                        )
                }
                Block::Code(text) => {
                    let look = Look {
                        size: CODE,
                        line: CODE_LINE / CODE,
                        ..page.body()
                    };
                    let group = SharedString::from(format!("chat-code-{id}-{n}"));
                    let name = format!("code {n} {id}");
                    div()
                        .group(group.clone())
                        .relative()
                        .pt(ui.px(13.0))
                        .px(ui.px(17.0))
                        .pb(ui.px(14.0))
                        .rounded(ui.px(12.0))
                        .bg(ink.code)
                        .child(set(page.plain(text.clone(), look, &self.mono)))
                        .child(
                            div()
                                .absolute()
                                .top(ui.px(8.0))
                                .right(ui.px(13.0))
                                .opacity(0.0)
                                .group_hover(group, |copy| copy.opacity(1.0))
                                .child(self.copy_button(name, text.clone(), ui, ink, cx)),
                        )
                }
                Block::Table { head, rows } => self.table(head, rows, page, &mut set),
            };
            out = out.child(
                block
                    .w_full()
                    .when(over > 0.0, |block| block.mt(ui.px(over))),
            );
        }
        out
    }

    /// A table with a thin line over each row and nothing else round it.
    fn table(
        &self,
        head: &[Vec<Span>],
        rows: &[Vec<Vec<Span>>],
        page: &Page,
        set: &mut dyn FnMut(Words) -> Words,
    ) -> Div {
        let (ui, ink) = (&page.ui, page.ink);
        let shares = crate::markdown::shares(head, rows);
        // The first says what each row is of.
        let right = (0..shares.len()).map(|at| at > 0 && numbers(rows, at));
        let right: Vec<bool> = right.collect();
        let mut line = |cells: &[Vec<Span>], look: Look, over: f32, under: f32| {
            let mut row = div().w_full().flex().items_start();
            for (at, share) in shares.iter().enumerate() {
                let spans = cells.get(at).map(Vec::as_slice).unwrap_or_default();
                let color = match at {
                    0 if look.color == ink.text => ink.bright,
                    _ => look.color,
                };
                let words = page.styled(spans, Look { color, ..look }).right(right[at]);
                row = row.child(
                    div()
                        .flex_shrink_0()
                        .w(relative(*share))
                        .min_w(px(0.0))
                        .pt(ui.px(over))
                        .pb(ui.px(under))
                        .when(at + 1 < shares.len(), |cell| cell.pr(ui.px(16.0)))
                        .child(set(words)),
                );
            }
            row
        };
        let of = |size, line, color, weight| Look {
            size,
            line,
            color,
            weight,
        };
        let first = line(
            head,
            of(SMALL, 1.5, ink.dimmer, FontWeight::MEDIUM),
            0.0,
            7.0,
        );
        let look = of(14.0, 1.6, ink.text, FontWeight::NORMAL);
        div().flex().flex_col().child(first).children(
            rows.iter()
                .map(|row| {
                    line(row, look, 8.0, 8.0)
                        .border_t_1()
                        .border_color(ink.text.opacity(0.1))
                })
                .collect::<Vec<_>>(),
        )
    }

    /// What the user said, at the right on a ground of its own.
    fn you(
        &mut self,
        entry: &Entry,
        at: usize,
        page: &Page,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let (ui, ink) = (&page.ui, page.ink);
        let place = entry.row.items.start;
        let item = self.talk.items()[place].clone();
        let text = self.text(&item).0.to_owned();
        let on = self.selected(place)(0, text.len()).map(|range| (range, ink.selected));
        let (bubble, more) = self.bubble(&item.id, text, page, window, cx, |this, words| {
            this.drawn.words(&item.id, 0, words.selected(on))
        });
        let images = match item.what {
            What::User { images, .. } => images,
            _ => 0,
        };
        div()
            .w_full()
            .flex()
            .flex_col()
            .items_end()
            .child(bubble.debug_selector(|| format!("chat-{}", item.id)))
            .children(more)
            .when(images > 0, |said| {
                let s = if images == 1 { "" } else { "s" };
                let words = format!("{images} image{s}");
                said.child(beside(ui, ink.dimmer).child(words))
            })
            .when(self.talk.merged(&item.id), |said| {
                said.child(merged(ui, ink))
            })
            .children(self.rest(&item, at, page, cx))
    }

    /// What the user said, `text`, as `set` has its words; when it is long, a few lines of it
    /// fading out and what shows them all, or cuts it short again.
    fn bubble(
        &mut self,
        id: &str,
        text: String,
        page: &Page,
        window: &Window,
        cx: &mut Context<Self>,
        set: impl FnOnce(&Self, Words) -> Words,
    ) -> (Div, Option<Stateful<Div>>) {
        let (ui, ink) = (&page.ui, page.ink);
        let look = Look {
            line: SAID_LINE / TEXT,
            color: ink.bright,
            ..page.body()
        };
        let most = page.column * SAID_MOST;
        let room = most - ui.px(2.0 * SAID_X);
        let len = text.len();
        let words = page.plain(text, look, &page.font);
        let count = match self.lines.get(id) {
            Some(&(in_room, of, count)) if (in_room, of) == (room, len) => count,
            _ => {
                let count = words.count(room, window);
                self.lines.insert(id.to_owned(), (room, len, count));
                count
            }
        };
        let (long, whole) = (count > LONG, self.whole.contains(id));
        let bubble = div()
            .max_w(most)
            .px(ui.px(SAID_X))
            .pt(ui.px(9.0))
            .pb(ui.px(10.0))
            .rounded(ui.px(SAID_ROUND))
            .bg(ink.said)
            .cursor_text();
        if !long {
            return (bubble.child(set(self, words)), None);
        }
        // On its way from a few lines to all of them, or back.
        let (cut, all) = (ui.px(CUT), ui.px(SAID_LINE) * count as f32);
        let share = self.share(&format!("all {id}")).unwrap_or(1.0);
        let share = if whole { share } else { 1.0 - share };
        let tall = cut + (all - cut) * share;
        let words = match share > 0.0 {
            true => words,
            false => words.most((CUT / SAID_LINE).ceil() as usize),
        };
        let bubble = bubble.w(most).child(
            div()
                .relative()
                .h(tall)
                .overflow_hidden()
                .child(set(self, words))
                .when(share < 1.0, |text| {
                    text.child(
                        fade(ink.said, true)
                            .absolute()
                            .left_0()
                            .bottom_0()
                            .w_full()
                            .h(ui.px(CUT_FADE * (1.0 - share))),
                    )
                }),
        );
        let key = id.to_owned();
        let more = beside(ui, ink.dim)
            .id(SharedString::from(format!("chat-more-{id}")))
            .debug_selector(|| format!("chat-more-{id}"))
            .cursor_pointer()
            .hover(|more| more.text_color(ink.bright))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(
                cx.listener(move |this, _: &ClickEvent, _, cx| this.toggle_whole(key.clone(), cx)),
            )
            .child(match whole {
                true => "Show less".to_owned(),
                false => format!("Show all {count} lines"),
            });
        (bubble, Some(more))
    }

    /// What was sent and is not in the conversation yet: as what was said, fainter.
    fn sent(
        &mut self,
        at: usize,
        entry: &Entry,
        page: &Page,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let (ui, ink) = (&page.ui, page.ink);
        let sent = self.talk.sent()[at].clone();
        let text = chat::trimmed(&sent.text).to_owned();
        let id = entry.id().to_owned();
        let faint = Page {
            ink: Ink {
                said: ink.ground.blend(ink.accent.opacity(0.09)),
                bright: ink.dim,
                ..ink
            },
            ..page.clone()
        };
        let (bubble, more) = self.bubble(&id, text, &faint, window, cx, |_, words| words);
        div()
            .debug_selector(|| format!("chat-sent-{at}"))
            .w_full()
            .flex()
            .flex_col()
            .items_end()
            .child(bubble)
            .children(more)
            .when(!sent.taken, |said| {
                said.child(beside(ui, ink.dimmer).child("Sending…"))
            })
            .when(sent.merged, |said| said.child(merged(ui, ink)))
    }

    /// The line a turn's steps are folded into: whose it is, how long it took and what was done;
    /// while the agent works, that it does and for how long.
    fn steps(
        &self,
        entry: &Entry,
        at: usize,
        live: bool,
        page: &Page,
        cx: &mut Context<Self>,
    ) -> Div {
        let (ui, ink) = (&page.ui, page.ink);
        let worked = self.talk.worked(&entry.row, now());
        let open = self.talk.is_open(&entry.row, &self.open);
        // At work the last steps are out already: it opens when there are others.
        let shown = self.entries.iter().skip(at + 1);
        let shown = shown.take_while(|entry| entry.step.is_some()).count();
        let opens = match live {
            true => open || self.talk.within(&entry.row) > shown,
            false => !self.talk.only_thought(&entry.row),
        };
        let group = SharedString::from(format!("chat-worked-{at}"));
        let did = worked.did.iter().enumerate().map(|(n, did)| {
            let apart = n > 0 || !worked.time.is_empty();
            div()
                .flex()
                .items_center()
                .when(apart, |part| part.child(dot(ui, ink.text.opacity(0.28))))
                .child(did.words())
                .when_some(
                    match did {
                        Did::Changed(_, lines) => *lines,
                        _ => None,
                    },
                    |part, lines| part.child(plus_minus(ui, ink, lines).ml(ui.px(7.0))),
                )
        });
        let turned = self.share(&format!("row {}", entry.id()));
        let turned = turned.unwrap_or(if open { 1.0 } else { 0.0 });
        let line = div()
            .id(("chat-steps", at))
            .debug_selector(|| if live { "chat-live" } else { "chat-steps" }.into())
            .group(group.clone())
            .flex()
            .items_center()
            .min_h(ui.px(WORKED_LINE))
            .whitespace_nowrap()
            .font_features(even())
            .child(
                div()
                    .w(ui.px(MARK + 10.0))
                    .flex_shrink_0()
                    .child(self.mark(live, ui, ink)),
            )
            .when(!worked.time.is_empty(), |line| {
                line.child(
                    div()
                        .text_color(ink.dim)
                        .when(opens, |time| {
                            time.group_hover(group.clone(), |time| time.text_color(ink.bright))
                        })
                        .child(worked.time.clone()),
                )
            })
            .children(did)
            .when(opens, |line| {
                line.child(
                    div()
                        .ml(ui.px(7.0))
                        .when(!open, |arrow| {
                            arrow
                                .opacity(0.0)
                                .group_hover(group, |arrow| arrow.opacity(1.0))
                        })
                        .child(footer_icon::leaning(
                            Icon::Forward,
                            90.0 * turned,
                            ink.dimmer,
                            ui.scale(11.0),
                        )),
                )
                .cursor_pointer()
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.toggle_steps(at, cx)))
            });
        div()
            .flex()
            .text_size(ui.px(WORKED))
            .line_height(ui.px(WORKED_LINE))
            .text_color(ink.dimmer)
            .child(line)
    }

    /// The agent's own mark. While it works it fades and comes back, upright: most marks have a right
    /// way up.
    fn mark(&self, live: bool, ui: &UiFont, ink: Ink) -> AnyElement {
        let kind = self.facts.kind.as_deref().unwrap_or_default();
        let color = hsla(self.theme.fg(card::brand(kind).color), 1.0);
        let tall = ui.px(MARK);
        let place = div().size(tall).flex().items_center().justify_center();
        let Some(icon) = kind_icon::of(kind) else {
            let dot = div().size(ui.px(6.0)).rounded_full();
            return place
                .child(dot.bg(if live { ink.blue } else { ink.dimmer }))
                .into_any_element();
        };
        if !live || still() {
            return place.child(icon.render(tall, color)).into_any_element();
        }
        place
            .with_animation(
                "chat-mark",
                Animation::new(motion::GLOW)
                    .repeat_synced()
                    .with_max_fps(15.0),
                move |place, delta| {
                    let place = place.opacity(1.0 - 0.6 * motion::glow(delta));
                    place.child(icon.render(tall, color))
                },
            )
            .into_any_element()
    }

    /// A line under a turn's own: a step, or what was said between them. Opened, all of them hang
    /// on a thin line; at work the last few stand under it, the earlier the fainter.
    fn under(
        &mut self,
        place: usize,
        entry: &Entry,
        at: usize,
        page: &Page,
        cx: &mut Context<Self>,
    ) -> Div {
        let (ui, ink) = (&page.ui, page.ink);
        let open = self.talk.is_open(&entry.row, &self.open);
        let word = !self.stepped(at);
        let line = match word {
            true => {
                let id = self.talk.items()[place].id.clone();
                let look = match open {
                    true => Look {
                        size: STEP,
                        line: 1.65,
                        color: ink.dim,
                        ..page.body()
                    },
                    false => page.body(),
                };
                let words = self.prose(place, look, false, page, cx).cursor_text();
                let words = words.debug_selector(|| format!("chat-{id}"));
                div().when(open, |line| line.py(ui.px(5.0))).child(words)
            }
            false => self.step(place, at, page, cx),
        };
        if open {
            return div()
                .ml(ui.px(7.0))
                .pl(ui.px(18.0))
                .border_l_1()
                .border_color(ink.text.opacity(0.12))
                .when(entry.last, |line| line.pb(ui.px(3.0)))
                .child(line);
        }
        // How many steps came after it.
        let later = self.entries[at + 1..].iter().enumerate();
        let later = later.take_while(|(_, later)| later.step.is_some());
        let later = later.filter(|(n, _)| self.stepped(at + 1 + n)).count();
        let faint = match (word, later) {
            (true, _) | (_, 0) => 1.0,
            (_, 1) => 0.72,
            _ => 0.5,
        };
        line.when(faint < 1.0, |line| line.opacity(faint))
    }

    /// A step in words: what was done, to what, and how it went; opened, its changes or its
    /// output.
    fn step(&self, place: usize, at: usize, page: &Page, cx: &mut Context<Self>) -> Div {
        let (ui, ink) = (&page.ui, page.ink);
        let item = &self.talk.items()[place];
        let facts = &self.facts;
        let Some(step) = chat::step(item, facts.cwd.as_deref(), facts.home.as_deref()) else {
            return div();
        };
        let running = item.running();
        let right = if let Some(lines) = step.changed {
            let lines = plus_minus(ui, ink, lines);
            let failed = step
                .failed
                .then(|| div().text_color(ink.red).child("failed"));
            div().flex().gap(ui.px(8.0)).child(lines).children(failed)
        } else if running && let Some(at) = item.at {
            div().child(how_long(now() - at))
        } else if step.failed {
            let time = step.right.strip_prefix("failed").unwrap_or_default();
            let time = Some(time.trim_start().to_owned()).filter(|time| !time.is_empty());
            div()
                .flex()
                .gap(ui.px(4.0))
                .child(div().text_color(ink.red).child("failed"))
                .children(time)
        } else {
            div().child(step.right.clone())
        };
        let words = |words: String| {
            div()
                .min_w(px(0.0))
                .overflow_hidden()
                .text_ellipsis()
                .child(words)
        };
        let target = step.target.clone();
        // Of a tool with no more to say than its name, that is all there is to read.
        let named = target.is_empty();
        let what = match running && !still() {
            true => {
                let all = format!("{} {target}", step.verb).trim_end().to_owned();
                sheen("chat-sheen", all, ink.dim, ink.bright)
            }
            false => div()
                .min_w(px(0.0))
                .flex()
                .gap(ui.px(4.0))
                .child(div().flex_shrink_0().child(step.verb.clone()))
                .when(!named, |what| {
                    what.child(
                        words(target)
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if running { ink.bright } else { ink.text }),
                    )
                })
                .into_any_element(),
        };
        let icon = match (running, step.failed) {
            (true, _) => ink.blue,
            (_, true) => ink.red,
            _ => ink.dimmer,
        };
        let line = div()
            .debug_selector(|| format!("chat-step-{}", item.id))
            .child(footer_icon::sized(step_icon(&step), icon, ui.scale(14.0)))
            .child(div().flex_1().min_w(px(0.0)).child(what))
            .child(
                div()
                    .flex_shrink_0()
                    .font_features(even())
                    .text_color(ink.dimmer)
                    .child(right),
            );
        // A thought says nothing more.
        let opens = step.action.is_some();
        div()
            .flex()
            .flex_col()
            .child(self.opener(line, opens.then(|| item.id.clone()), at, page, cx))
            .children(self.inside(place, page, cx))
    }

    /// What the user typed to run, at the right as what they said: opened, what came of it.
    fn command(&self, entry: &Entry, at: usize, page: &Page, cx: &mut Context<Self>) -> Div {
        let (ui, ink) = (&page.ui, page.ink);
        let place = entry.row.items.start;
        let item = &self.talk.items()[place];
        let What::Command { source, text } = &item.what else {
            return div();
        };
        let text = chat::one_line(text);
        let text = match source {
            Source::Shell => format!("! {text}"),
            Source::Slash => text,
        };
        let id = item.id.clone();
        let line = div()
            .id(("chat-open", at))
            .debug_selector(|| format!("chat-command-{}", item.id))
            .max_w(page.column * SAID_MOST)
            .px(ui.px(14.0))
            .py(ui.px(5.0))
            .rounded(ui.px(SAID_ROUND))
            .bg(ink.said)
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_size(ui.px(STEP))
            .line_height(relative(1.6))
            .text_color(ink.bright)
            .cursor_pointer()
            .hover(|line| line.bg(ink.ground.blend(ink.accent.opacity(0.23))))
            .on_click(
                cx.listener(move |this, _: &ClickEvent, _, cx| this.toggle_item(id.clone(), cx)),
            )
            .child(text);
        div()
            .w_full()
            .flex()
            .flex_col()
            .child(div().flex().justify_end().child(line))
            .children(self.inside(place, page, cx))
    }

    /// `line` as wide as there is room, opening the item `id` when there is one.
    fn opener(
        &self,
        line: Div,
        id: Option<String>,
        at: usize,
        page: &Page,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (ui, ink) = (&page.ui, page.ink);
        line.id(("chat-open", at))
            .flex()
            .items_center()
            .gap(ui.px(10.0))
            .min_h(ui.px(STEP_LINE))
            .text_size(ui.px(STEP))
            .line_height(ui.px(STEP_LINE))
            .text_color(ink.dim)
            .whitespace_nowrap()
            .when_some(id, |line, id| {
                line.cursor_pointer()
                    .hover(|line| line.text_color(ink.bright))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.toggle_item(id.clone(), cx)
                    }))
            })
    }

    /// Under an opened item: its lines, as many as fit, the rest scrolled to.
    fn inside(&self, place: usize, page: &Page, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let (ui, ink) = (&page.ui, page.ink);
        let item = &self.talk.items()[place];
        let inside = div()
            .id(SharedString::from(format!("chat-inside-{}", item.id)))
            .mt(ui.px(3.0))
            .mb(ui.px(9.0))
            .rounded(ui.px(12.0))
            .bg(ink.code)
            .overflow_hidden();
        let words = |words: String| {
            div()
                .px(ui.px(14.0))
                .py(ui.px(BOX_PAD))
                .text_size(ui.px(CODE))
                .line_height(ui.px(BOX_LINE))
                .text_color(ink.dimmer)
                .child(words)
        };
        // What it had before what was read came, or once it is closed.
        let bare = ui.px(BOX_LINE + 2.0 * BOX_PAD);
        let share = self.share(&format!("box {}", item.id));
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
            line: ui.px(BOX_LINE),
            side: ui.px(14.0),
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
        // Coming, from the one line that stood there; going, to nothing.
        let closing = self.shut.iter().any(|(_, shut)| match shut {
            Shut::Item(id) => *id == item.id,
            Shut::Row(_) => false,
        });
        let shown = match (share, closing) {
            (None, _) => height,
            (Some(share), true) => height * share,
            (Some(share), false) => bare.min(height) + (height - bare.min(height)) * share,
        };
        Some(
            inside
                .debug_selector(|| format!("chat-inside-{}", item.id))
                .h(shown)
                .when_some(share, |inside, share| inside.opacity(share))
                .relative()
                .cursor_text()
                .on_scroll_wheel(wheel)
                .child(drawn.absolute().left_0().top(top)),
        )
    }

    /// Something that happened, in one faint line in the middle.
    fn note(&self, entry: &Entry, page: &Page) -> Div {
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
        middle(page)
            .debug_selector(|| format!("chat-note-{}", item.id))
            .when(*event == Happened::Error, |note| {
                note.text_color(page.ink.red)
            })
            .child(words)
    }

    /// When a turn began that is long after the one before; the day too when it is another.
    fn time(&self, entry: &Entry, page: &Page) -> Div {
        let at = entry.row.items.start;
        let time = |item: &Item| item.at;
        let items = self.talk.items();
        let Some(now) = items.get(at).and_then(time) else {
            return div();
        };
        let before = items[..at].iter().rev().find_map(time);
        let same = before.is_some_and(|before| day(before) == day(now));
        middle(page)
            .debug_selector(|| "chat-time".into())
            .pb(page.ui.px(20.0))
            .child(if same { clock(now) } else { dated(now) })
    }

    /// The conversation: only the lines in view are drawn.
    fn conversation(&self, ui: &UiFont, ink: Ink, cx: &mut Context<Self>) -> Stateful<Div> {
        let lines = cx.processor(|this, at, window, cx| this.entry(at, window, cx));
        // How wide it is, before its lines are laid out by it.
        let measured = {
            let (room, this) = (self.room.clone(), cx.weak_entity());
            canvas(
                move |bounds, _, cx| {
                    if room.replace(bounds.size.width) != bounds.size.width {
                        cx.defer(move |cx| {
                            let _ = this.update(cx, |_, cx| cx.notify());
                        })
                    }
                },
                |_, _, _, _| (),
            )
            .absolute()
            .size_full()
        };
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
            .child(measured)
            .child(list(self.list.clone(), lines).size_full())
            .child(laid_out)
            .child(
                fade(ink.ground, false)
                    .absolute()
                    .top_0()
                    .left_0()
                    .w_full()
                    .h(ui.px(FADE)),
            )
            .child(
                fade(ink.ground, true)
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .w_full()
                    .h(ui.px(FADE_UNDER)),
            )
            .children(empty.map(|words| {
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .px(ui.px(BESIDE))
                    .text_center()
                    .text_size(ui.px(STEP))
                    .text_color(ink.dimmer)
                    .child(words)
            }))
            .children(self.grips(ui, ink, cx))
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
                    float().bottom(ui.px(10.0)).child(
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

    /// The handles at either side of what is said, seen under the pointer: dragged, it gets wider
    /// or narrower on both sides; clicked twice, it is as wide as it was at first. None in a pane
    /// with no room to choose.
    fn grips(&self, ui: &UiFont, ink: Ink, cx: &mut Context<Self>) -> Option<Div> {
        if self.most(ui.scale(1.0)) <= LEAST {
            return None;
        }
        let grip = |right: bool, cx: &mut Context<Self>| {
            let name = if right {
                "chat-grip-right"
            } else {
                "chat-grip-left"
            };
            let held = self.grip.as_ref().is_some_and(|grip| grip.right == right);
            let bright = ink.accent.opacity(0.55);
            div()
                .id(name)
                .debug_selector(move || name.into())
                .group(name)
                .absolute()
                .top_0()
                .bottom_0()
                .w(ui.px(GRIP))
                .map(|grip| match right {
                    true => grip.right(ui.px(-GRIP_OUT)),
                    false => grip.left(ui.px(-GRIP_OUT)),
                })
                .flex()
                .items_center()
                .justify_center()
                .cursor_col_resize()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.hold_grip(event, right, cx);
                    }),
                )
                .on_drag(WidthDrag, |_, _, _, cx| cx.new(|_| gpui::EmptyView))
                .child(
                    div()
                        .w(ui.px(2.0))
                        .h(ui.px(GRIP_BAR))
                        .rounded_full()
                        .when(held, |bar| bar.bg(bright))
                        .group_hover(name, move |bar| bar.bg(bright)),
                )
        };
        Some(
            div()
                .absolute()
                .inset_0()
                .px(ui.px(BESIDE))
                .flex()
                .justify_center()
                .child(
                    div()
                        .relative()
                        .h_full()
                        .w_full()
                        .max_w(ui.px(self.width.unwrap_or(WIDTH)))
                        .child(grip(false, cx))
                        .child(grip(true, cx)),
                ),
        )
    }

    /// What floats over the conversation.
    fn pill(&self, ui: &UiFont, ink: Ink) -> Div {
        div()
            .occlude()
            .h(ui.px(28.0))
            .px(ui.px(13.0))
            .flex()
            .items_center()
            .gap(ui.px(6.0))
            .rounded_full()
            .border_1()
            .border_color(ink.text.opacity(0.09))
            .bg(ink.float)
            .shadow(vec![shadow(&self.theme, ui, 0.3, 6.0, 16.0, -4.0)])
            .text_size(ui.px(WORKED))
            .text_color(ink.dim)
    }

    /// The marks at the right, one for each thing the user said; under the pointer, the list of
    /// them comes out, to go to one or to find words in the conversation.
    fn jump_marks(&self, ui: &UiFont, ink: Ink, cx: &mut Context<Self>) -> Stateful<Div> {
        let now = self.said_at();
        // As many as there is room for, around the one in view.
        let height = f32::from(self.list.viewport_bounds().size.height) / ui.scale(1.0);
        let room = (((height - 48.0) / 9.5).max(0.0) as usize).max(1);
        let from = now.unwrap_or(0).saturating_sub(room / 2);
        let from = from.min(self.said.len().saturating_sub(room));
        let marks = (from..self.said.len().min(from + room)).map(|at| {
            let here = Some(at) == now;
            div()
                .flex_shrink_0()
                .h(ui.px(1.5))
                .w(ui.px(if here { 14.0 } else { 8.0 }))
                .rounded_full()
                .bg(if here {
                    ink.accent.opacity(0.85)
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
                    (None, true) if !this.said.is_empty() && !this.busy() => {
                        this.open_jumps(false, cx)
                    }
                    (Some(_), false) => this.leave_jumps(window, cx),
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
                    .gap(ui.px(8.0))
                    .pr(ui.px(12.0))
                    .children(marks),
            )
    }

    /// Whether the mouse is pressed for something else: selecting, or the width.
    fn busy(&self) -> bool {
        self.selection.dragging || self.grip.is_some()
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
            .track_scroll(&jumps.frame)
            // Over it the marks are not under the pointer any more.
            .on_hover(cx.listener(|this, over: &bool, window, cx| {
                if !over {
                    this.leave_jumps(window, cx)
                }
            }))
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
        button(ui, ink.text, "Open Terminal")
            .id("chat-terminal")
            .debug_selector(|| "chat-terminal".into())
            .text_color(ink.text)
            .hover(|button| button.bg(ink.text.opacity(0.15)))
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(ChatEvent::Terminal)))
    }

    /// What a waiting agent asks, only to be read (P5-222), where a message is typed at other
    /// times: it is answered in its terminal.
    fn asked(&self, ui: &UiFont, ink: Ink, cx: &mut Context<Self>) -> Div {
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
                .child(
                    div()
                        .pb(ui.px(4.0))
                        .text_size(ui.px(TEXT))
                        .line_height(relative(1.65))
                        .text_color(ink.bright)
                        .child(question.clone()),
                )
                .children(options.iter().map(|option| {
                    div()
                        .py(ui.px(2.0))
                        .text_size(ui.px(14.0))
                        .line_height(ui.px(22.0))
                        .child(option.clone())
                }))
        });
        let count = asks.len();
        let command = command.map(|command| {
            let end = if cut { "…" } else { "" };
            div()
                .px(ui.px(14.0))
                .py(ui.px(9.0))
                .rounded(ui.px(12.0))
                .bg(ink.code)
                .font(self.mono.clone())
                .text_size(ui.px(CODE))
                .line_height(ui.px(CODE_LINE))
                .text_color(ink.text)
                .child(format!("{}{end}", command.trim()))
        });
        let short = cut && command.is_none();
        div()
            .debug_selector(|| "chat-asked".into())
            .w_full()
            .flex()
            .flex_col()
            .px(ui.px(19.0))
            .pt(ui.px(15.0))
            .pb(ui.px(14.0))
            .rounded(ui.px(22.0))
            .border_1()
            .border_color(ink.yellow.opacity(0.22))
            .bg(ink.float)
            .shadow(vec![self.floats(ui)])
            .text_color(ink.dim)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(ui.px(8.0))
                    .text_size(ui.px(SMALL))
                    .line_height(ui.px(18.0))
                    .text_color(ink.yellow)
                    .child(
                        div()
                            .flex_shrink_0()
                            .size(ui.px(6.0))
                            .rounded_full()
                            .bg(ink.yellow),
                    )
                    .child(div().flex_1().min_w(px(0.0)).child(title))
                    .when(count > 1, |head| {
                        let count = div()
                            .text_color(ink.dimmer)
                            .child(format!("{count} questions"));
                        head.child(count)
                    }),
            )
            .when(count > 0 || command.is_some(), |card| {
                card.child(
                    div()
                        .id("chat-asks")
                        .mt(ui.px(5.0))
                        .max_h(ui.px(ASKED_MOST))
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap(ui.px(10.0))
                        .children(questions)
                        .children(command)
                        .when(short, |asks| {
                            let more = "There is more: corral cut it short.";
                            asks.child(div().text_size(ui.px(WORKED)).child(more))
                        }),
                )
            })
            .child(
                div().mt(ui.px(9.0)).flex().justify_end().child(
                    button(ui, ink.yellow, "Answer in Terminal")
                        .id("chat-terminal")
                        .debug_selector(|| "chat-terminal".into())
                        .h(ui.px(28.0))
                        .px(ui.px(14.0))
                        .bg(ink.yellow.opacity(0.15))
                        .text_color(ink.bright)
                        .hover(|button| button.bg(ink.yellow.opacity(0.24)))
                        .on_click(
                            cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(ChatEvent::Terminal)),
                        ),
                ),
            )
    }

    /// The shadow of what stands at the bottom, over the conversation.
    fn floats(&self, ui: &UiFont) -> BoxShadow {
        match self.theme.is_light() {
            true => shadow(&self.theme, ui, 0.3, 14.0, 34.0, -14.0),
            false => shadow(&self.theme, ui, 0.55, 16.0, 40.0, -14.0),
        }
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
                .px(ui.px(19.0))
                .pb(ui.px(8.0))
                .text_size(ui.px(WORKED))
                .line_height(relative(1.5))
                .text_color(ink.yellow)
                .child(div().min_w(px(0.0)).child(words))
        };
        if facts.held {
            let line = line("chat-unsent", inbox::UNSENT.into());
            // The card under it leads there too.
            let button = (!self.waiting()).then(|| self.to_terminal(ui, ink, cx));
            return Some(line.children(button));
        }
        if let Some(left) = self.left(cx) {
            let words = format!("Someone just typed in its terminal. This goes in {left}s");
            let cancel = button(ui, ink.text, "Cancel")
                .id("chat-wait-cancel")
                .debug_selector(|| "chat-wait-cancel".into())
                .text_color(ink.text)
                .hover(|button| button.bg(ink.text.opacity(0.15)))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.take_back(cx)));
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

    fn waiting(&self) -> bool {
        self.facts.status == Some(Status::Waiting)
    }

    /// Where a message is typed: a line high until there is more in it.
    fn composer(&self, window: &Window, ui: &UiFont, ink: Ink, cx: &mut Context<Self>) -> Div {
        let (facts, input) = (&self.facts, self.input.read(cx));
        let typing = self.typing();
        let lit = typing && input.focus_handle(cx).is_focused(window);
        let text = input.text();
        let blank = text.trim().is_empty();
        let ready =
            typing && self.sending.is_none() && !facts.busy && !blank && !chat::command(text);
        let most = ui.px(TYPED_LINE * TYPED_LINES);
        let field = if typing {
            div()
                .id("chat-input")
                .debug_selector(|| "chat-input".into())
                .track_scroll(&self.typed)
                .max_h(most)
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
                .max_h(most)
                .overflow_hidden()
                .text_color(ink.dim)
                .child(shut)
        };
        let round = |id: &'static str| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .flex_shrink_0()
                .size(ui.px(34.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
        };
        let stop = self.can_stop().then(|| {
            // The key is the box's.
            let words = if typing { "Stop · esc" } else { "Stop" };
            let tip = Tip::new(words, &self.theme, ui);
            round("chat-stop")
                .bg(ink.text.opacity(0.12))
                .tooltip(move |_, cx| cx.new(|_| tip.clone()).into())
                .map(|stop| match self.stopping {
                    0 => stop
                        .cursor_pointer()
                        .hover(|stop| stop.bg(ink.text.opacity(0.18)))
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.stop_agent(cx))),
                    _ => stop.opacity(0.5),
                })
                .child(footer_icon::sized(Icon::Stop, ink.bright, ui.scale(13.0)))
        });
        // At work, it comes with something to send.
        let send = (stop.is_none() || !blank).then(|| {
            let color = if ready { ink.on } else { ink.dimmer };
            round("chat-send")
                .map(|send| match ready {
                    true => send
                        .bg(ink.accent)
                        .cursor_pointer()
                        .hover(|send| send.opacity(0.9))
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.send(cx))),
                    false => send.bg(ink.text.opacity(0.06)),
                })
                .child(footer_icon::sized(Icon::ArrowUp, color, ui.scale(16.0)))
        });
        let ring = BoxShadow {
            color: ink.accent.opacity(0.07),
            offset: point(px(0.0), px(0.0)),
            blur_radius: px(0.0),
            spread_radius: ui.px(4.0),
            inset: false,
        };
        div()
            .debug_selector(|| "chat-box".into())
            .w_full()
            .flex()
            .items_end()
            .gap(ui.px(10.0))
            .p(ui.px(6.0))
            .pl(ui.px(18.0))
            .rounded(ui.px(24.0))
            .border_1()
            .border_color(match lit {
                true => ink.accent.opacity(0.3),
                false => ink.text.opacity(0.09),
            })
            .bg(ink.float)
            .shadow(
                lit.then_some(ring)
                    .into_iter()
                    .chain([self.floats(ui)])
                    .collect(),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .py(ui.px(5.0))
                    .text_size(ui.px(TEXT))
                    .line_height(ui.px(TYPED_LINE))
                    .child(field),
            )
            .children(stop)
            .children(send)
    }

    /// Whether the agent's directory and branch are told under the box: while the pointer is by it,
    /// or something is typed there. The keys are in it at other times too.
    fn tells(&self, window: &Window, cx: &App) -> bool {
        let input = self.input.read(cx);
        let lit = self.typing() && input.focus_handle(cx).is_focused(window);
        self.near || lit && !input.text().is_empty()
    }

    /// The bottom of the pane: where a message is typed, or what is asked in its place, with what
    /// the agent runs on under it, and where it works: that takes its room unseen too, so nothing
    /// moves.
    fn foot(
        &self,
        window: &Window,
        ui: &UiFont,
        ink: Ink,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let facts = &self.facts;
        let dir = facts.cwd.as_deref();
        let dir = dir.map(|dir| crate::window::short_dir(dir, facts.home.as_deref()));
        let runs = self.talk.runs().told(&facts.labels);
        let runs = div()
            .debug_selector(|| "chat-runs".into())
            .min_w(px(0.0))
            .flex()
            .gap(ui.px(6.0))
            .children(runs.model.map(|model| {
                div()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .text_ellipsis()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(ink.dim)
                    .child(model)
            }))
            .children(
                runs.effort
                    .map(|effort| div().flex_shrink_0().child(effort)),
            );
        let parts = [dir, facts.branch.clone()].into_iter().flatten();
        let parts = parts.enumerate().map(|(at, words)| {
            div()
                .min_w(px(0.0))
                .flex()
                .items_center()
                .when(at > 0, |part| part.child(dot(ui, ink.text.opacity(0.28))))
                .child(
                    div()
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(words),
                )
        });
        let told = if self.told { 1.0 } else { 0.0 };
        let mut place = div()
            .min_w(px(0.0))
            .overflow_hidden()
            .flex()
            .items_center()
            .opacity(self.share("meta").unwrap_or(told))
            .children(parts);
        // In a narrow pane this goes before the model is cut.
        place.style().flex_shrink = Some(1000.0);
        let meta = div()
            .debug_selector(|| "chat-meta".into())
            .mt(ui.px(9.0))
            .h(ui.px(16.0))
            .w_full()
            // As far in as the words in the box.
            .px(ui.px(19.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(ui.px(18.0))
            .text_size(ui.px(11.5))
            .line_height(ui.px(16.0))
            .text_color(ink.dimmer)
            .whitespace_nowrap()
            .child(runs)
            .child(place);
        div()
            .id("chat-foot")
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                this.near = *over;
                cx.notify();
            }))
            .flex_shrink_0()
            .flex()
            .justify_center()
            .px(ui.px(BESIDE - TYPED / 2.0))
            .pb(ui.px(13.0))
            .child(
                div()
                    .w_full()
                    .max_w(ui.px(self.width.unwrap_or(WIDTH) + TYPED))
                    .children(self.word(ui, ink, cx))
                    .child(match self.waiting() {
                        true => self.asked(ui, ink, cx),
                        false => self.composer(window, ui, ink, cx),
                    })
                    .child(meta),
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
            .text_size(ui.px(14.0))
            .text_color(ink.dim)
            .child(
                div()
                    .text_size(ui.px(TEXT))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(ink.bright)
                    .child("No chat for this agent yet"),
            )
            .child("paddock can’t read its conversation. It works as usual in the terminal.")
            .child(div().pt(ui.px(6.0)).child(self.to_terminal(ui, ink, cx)))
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
                .text_center()
                .text_size(ui.px(11.5))
                .text_color(ink.yellow)
                .child(words),
        )
    }
}

/// The drag of a handle at the side of what is said.
struct WidthDrag;

/// A quiet button of a `color` with `words` on it.
fn button(ui: &UiFont, color: Hsla, words: &'static str) -> Div {
    div()
        .flex_shrink_0()
        .h(ui.px(26.0))
        .px(ui.px(13.0))
        .flex()
        .items_center()
        .rounded_full()
        .bg(color.opacity(0.09))
        .text_size(ui.px(WORKED))
        .whitespace_nowrap()
        .cursor_pointer()
        .child(words)
}

/// A small word under what the user said, at the right.
fn beside(ui: &UiFont, color: Hsla) -> Div {
    div()
        .mt(ui.px(4.0))
        .mr(ui.px(14.0))
        .text_size(ui.px(WORKED))
        .line_height(relative(1.5))
        .text_color(color)
}

/// Under a message that took with it what was left in the agent's input box.
fn merged(ui: &UiFont, ink: Ink) -> Div {
    let words = "What was left unsent in its terminal’s input box went with it.";
    beside(ui, ink.yellow)
        .debug_selector(|| "chat-merged".into())
        .child(words)
}

/// A small word between turns, in the middle.
fn middle(page: &Page) -> Div {
    div()
        .w_full()
        .text_center()
        .text_size(page.ui.px(11.5))
        .line_height(relative(1.5))
        .text_color(page.ink.dimmer)
        .font_features(even())
}

impl Render for ChatView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (ui, ink) = (UiFont::get(cx), Ink::of(&self.theme));
        // The box was shut or opened, or the conversation clicked: the keys go where they belong.
        let (keys, input) = (self.focus_handle(cx), self.input.read(cx).focus_handle(cx));
        if !keys.is_focused(window) && (input.is_focused(window) || self.focus.is_focused(window)) {
            window.focus(&keys, cx);
        }
        let tells = self.tells(window, cx);
        if std::mem::replace(&mut self.told, tells) != tells {
            let from = if tells { 0.0 } else { 1.0 };
            self.go("meta".into(), from, 1.0 - from);
        }
        if self.moved() {
            window.request_animation_frame();
        }
        self.drawn.clear();
        // Its ground is the pane's, which lies under the pane's header too: [`ground`].
        let chat = div()
            .id("chat")
            .debug_selector(|| "chat".into())
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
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
        chat.on_drag_move(
            cx.listener(|this, event: &DragMoveEvent<WidthDrag>, _, cx| {
                let scale = UiFont::get(cx).scale(1.0);
                this.widen(event.event.position.x, scale, cx)
            }),
        )
        .capture_any_mouse_up(cx.listener(|this, _, _, cx| {
            if this.grip.is_some() {
                this.let_go(cx)
            }
        }))
        .children(self.strip(&ui, ink))
        .child(self.conversation(&ui, ink, cx))
        .child(self.foot(window, &ui, ink, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::contrast;

    /// In every theme a chat's ground is lighter than its terminal's, seen to be another one, and
    /// what is written on it reads, the smallest words too.
    #[test]
    fn a_chat_has_a_lighter_ground_than_its_terminal_and_reads_on_it() {
        for preset in preset::Preset::ALL {
            let name = preset.name();
            let config = crate::config::Config {
                theme: Some(name.into()),
                ..crate::config::Config::default()
            };
            let theme = Theme::from_config(&config).unwrap();
            let (terminal, chat) = (theme.terminal().background, rgb(ground(&theme)));
            let light = |color: Rgb| contrast(color, (0, 0, 0));
            assert!(
                light(chat) > light(terminal),
                "{name}: {chat:?} on {terminal:?}"
            );
            let apart = contrast(terminal, chat);
            assert!(apart >= 1.04, "{name}: {apart:.3}");
            let ink = Ink::of(&theme);
            for (what, color, ground, least) in [
                ("dim", ink.dim, ink.ground, 4.5),
                ("dimmer", ink.dimmer, ink.ground, 3.8),
                ("said", ink.bright, ink.said, 5.5),
                ("green", ink.green, ink.ground, 4.5),
                ("red", ink.red, ink.ground, 4.5),
                ("send", ink.on, ink.accent, 4.4),
            ] {
                let reads = contrast(rgb(color), rgb(ground));
                assert!(reads >= least - 0.02, "{name} {what}: {reads:.2} < {least}");
            }
        }
    }
}
