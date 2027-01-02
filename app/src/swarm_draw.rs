//! How a swarm's page is drawn (DESIGN §13 P5-265), as the mockup has it (its 乙2): the table at
//! the left with a line in large words over it, the board at the right; in a narrow pane one of
//! them, with a switch over it.
use super::*;
use crate::{
    card,
    chat_view::{Ink, clock},
    chat_words::{Run, Words},
    fonts::UiFont,
    footer_icon::{self, Icon},
    gallop, kind_icon,
    markdown::{Block, Marker, Span},
    markdown_view, palette,
    right_panel::Tip,
    swarm::{Member, Step, Tone},
    swarm_table::{self, Drawing, Seats, Table, Turns},
};
use gpui::{
    Animation, AnimationExt as _, AnyElement, App, BoxShadow, ClickEvent, Div, FontStyle,
    FontWeight, HighlightStyle, Hsla, Render, SharedString, Stateful, StyledText, canvas, deferred,
    div, list, point, relative,
};
use std::time::Duration;

#[path = "swarm_build_draw.rs"]
mod build;
#[path = "swarm_overview.rs"]
mod overview;
#[path = "swarm_pick_draw.rs"]
mod pick;
#[path = "swarm_time_draw.rs"]
mod time;

/// How many lines say who is thinking; more of them are counted in one.
pub(super) const MOST_THINKING: usize = 5;

/// Sizes, in points at the base interface size. The least the page takes to show the table and the
/// board, and how wide the board is: a share of it, from the one to the other.
const BOTH: f32 = 800.0;
const BOARD: f32 = 0.41;
const BOARD_WIDTH: (f32, f32) = (360.0, 460.0);
/// The large words, their line and what is over them; what they and the topic take of the stage.
const HEAD: f32 = 26.0;
const HEAD_LINE: f32 = 33.0;
const HEAD_TOP: f32 = 14.0;
const HEADS: f32 = 78.0;
/// The most of the page's height the head lead's questions take; they scroll in it.
const ASKED: f32 = 0.5;
/// The room at the page's sides.
const SIDE: f32 = 26.0;
const BOARD_SIDE: f32 = 18.0;
/// The bar under the page once it is over: its least height, what is under it, the least its words
/// take beside its buttons, and what it takes in all by how wide the page is, in one row or two.
const BAR: f32 = 52.0;
const BAR_UNDER: f32 = 16.0;
const BAR_WORDS: f32 = 190.0;
const BAR_ROW: f32 = 500.0;
const BAR_ROWS: (f32, f32) = (BAR + BAR_UNDER, 112.0);
/// What is said, and its lines by that size; the conclusion the same.
const SAID: f32 = 14.0;
const SAID_LINE: f32 = 1.68;
const PAPER_TEXT: f32 = 15.0;
const PAPER_LINE: f32 = 1.75;
const SMALL: f32 = 12.5;
const TINY: f32 = 12.0;
const FACE: f32 = 26.0;
/// A field's line, and the most of them.
const TYPED_LINE: f32 = 22.0;
const TYPED_LINES: f32 = 8.0;
const HORSE: f32 = 15.0;
/// How long the glow of one who thinks takes to breathe, and the dot to run along a call.
const BREATH: Duration = Duration::from_millis(2400);
const RUN: Duration = Duration::from_millis(1800);

type Pick = fn(&crate::preset::Theme) -> crate::preset::Color;

fn rgb(color: Hsla) -> palette::Rgb {
    let color = gpui::Rgba::from(color);
    let part = |part: f32| (part * 255.0).round() as u8;
    (part(color.r), part(color.g), part(color.b))
}

/// What is written on a ground of `color`.
fn on(color: Hsla, ink: Ink) -> Hsla {
    hsla(palette::legible(rgb(ink.ground), rgb(color), 4.5), 1.0)
}

fn toned(tone: Tone, ink: Ink) -> Hsla {
    match tone {
        Tone::Plain => ink.dim,
        Tone::Work => ink.blue,
        Tone::Wait => ink.yellow,
        Tone::Bad => ink.red,
        Tone::Good => ink.green,
    }
}

/// A button without its ground.
fn pill(
    id: impl Into<SharedString>,
    words: impl Into<SharedString>,
    ui: &UiFont,
    ink: Ink,
) -> Stateful<Div> {
    let id = id.into();
    let of = id.to_string();
    let words: SharedString = words.into();
    div()
        .id(id)
        .debug_selector(move || of)
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap(ui.px(6.0))
        .h(ui.px(30.0))
        .px(ui.px(13.0))
        .rounded(ui.px(9.0))
        .text_size(ui.px(13.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(ink.bright)
        .whitespace_nowrap()
        .cursor_pointer()
        .active(|button| button.opacity(0.8))
        .child(words)
}

pub(super) fn button(
    id: impl Into<SharedString>,
    words: impl Into<SharedString>,
    ui: &UiFont,
    ink: Ink,
) -> Stateful<Div> {
    pill(id, words, ui, ink)
        .bg(ink.text.opacity(0.08))
        .hover(move |button| button.bg(ink.text.opacity(0.15)))
}

/// The one button that matters most.
pub(super) fn chief(
    id: impl Into<SharedString>,
    words: impl Into<SharedString>,
    ui: &UiFont,
    ink: Ink,
) -> Stateful<Div> {
    pill(id, words, ui, ink)
        .bg(ink.accent)
        .text_color(ink.on)
        .hover(|button| button.opacity(0.9))
}

/// The horse of one who thinks, galloping unless less motion is asked for.
fn horse(id: impl Into<SharedString>, color: Hsla, ground: Hsla, ui: &UiFont) -> AnyElement {
    let high = ui.scale(HORSE);
    if crate::reduce_motion::on() {
        return gallop::horse(None, color, ground, high).into_any_element();
    }
    div()
        .flex_shrink_0()
        .with_animation(
            id.into(),
            Animation::new(gallop::STRIDE)
                .repeat_synced()
                .with_max_fps(20.0),
            move |field, t| field.child(gallop::horse(Some(t), color, ground, high)),
        )
        .into_any_element()
}

/// What is drawn with, throughout a frame.
#[derive(Clone)]
struct Look {
    ui: UiFont,
    ink: Ink,
    font: Font,
}

/// How words are set: their size, and a line's height by it.
#[derive(Clone, Copy)]
struct Set {
    size: f32,
    line: f32,
    color: Hsla,
    weight: FontWeight,
}

impl Look {
    fn run(&self, len: usize, set: Set) -> Run {
        Run {
            len,
            font: Font {
                weight: set.weight,
                ..self.font.clone()
            },
            size: self.ui.px(set.size),
            color: set.color,
            underline: false,
            ground: None,
        }
    }

    /// Markdown's words in their styles; code among them a little heavier on a ground of its own.
    fn runs(&self, spans: &[Span], set: Set) -> Vec<Run> {
        let ink = self.ink;
        let spans = spans.iter().filter(|span| !span.text.is_empty());
        spans
            .map(|span| {
                let mut run = self.run(span.text.len(), set);
                if span.bold || span.code {
                    run.color = ink.bright;
                    run.font.weight = match span.bold {
                        true => FontWeight::SEMIBOLD,
                        false => FontWeight::MEDIUM,
                    };
                }
                if span.italic {
                    run.font.style = FontStyle::Italic;
                }
                if span.code {
                    (run.size, run.ground) = (run.size * 0.96, Some(ink.word));
                }
                if span.link {
                    (run.color, run.underline) = (ink.accent, true);
                }
                run
            })
            .collect()
    }

    /// `runs` with the names, the numbers and the places among them set apart.
    fn marked(&self, text: &str, runs: Vec<Run>, scope: Scope) -> Vec<Run> {
        let ink = self.ink;
        let mut marks = swarm::marks_in(text, scope).into_iter().peekable();
        let (mut out, mut at) = (Vec::new(), 0);
        for run in runs {
            let end = at + run.len;
            while at < end {
                while marks.peek().is_some_and(|(range, _)| range.end <= at) {
                    marks.next();
                }
                let (to, mark) = match marks.peek() {
                    Some((range, mark)) if range.start <= at => (range.end.min(end), Some(*mark)),
                    Some((range, _)) => (range.start.min(end), None),
                    None => (end, None),
                };
                let mut part = Run {
                    len: to - at,
                    ..run.clone()
                };
                match mark {
                    Some(Mark::Name) => {
                        part.color = ink.accent;
                        part.font.weight = FontWeight::SEMIBOLD;
                    }
                    Some(Mark::Message(_)) | Some(Mark::Elsewhere(..)) => part.color = ink.accent,
                    Some(Mark::Place) => {
                        (part.color, part.size) = (ink.dimmer, run.size * 0.93);
                    }
                    None => {}
                }
                out.push(part);
                at = to;
            }
        }
        out
    }

    fn words(&self, text: String, runs: Vec<Run>, set: Set) -> Words {
        Words::new(text, runs, self.ui.px(set.size * set.line))
    }

    /// The icon of `id`'s kind, `size` tall, in the kind's colour unless `color` is another.
    fn icon(&self, id: &str, size: f32, theme: &Theme, color: Option<Hsla>) -> AnyElement {
        // Who speaks for a group is known by its number (P5-279).
        if let Some(n) = swarm_groups::number(id) {
            return div()
                .text_size(self.ui.px(size * 0.9))
                .line_height(self.ui.px(size))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color.unwrap_or(self.ink.bright))
                .child(n.to_string())
                .into_any_element();
        }
        let kind = swarm::kind(id);
        let own: Pick = card::brand(kind).color;
        let own = palette::legible(theme.fg(own), rgb(self.ink.ground), 3.0);
        let color = color.unwrap_or(hsla(own, 1.0));
        match kind_icon::of(kind) {
            Some(icon) => icon.render(self.ui.px(size), color),
            None => div()
                .flex_shrink_0()
                .size(self.ui.px(size * 0.6))
                .rounded_full()
                .border(self.ui.px(1.8))
                .border_color(color)
                .into_any_element(),
        }
    }

    /// [`Self::icon`] at the table, grey once the swarm is closed: nobody sits there any more.
    fn seated(
        &self,
        swarm: &Swarm,
        id: &str,
        size: f32,
        theme: &Theme,
        color: Option<Hsla>,
    ) -> AnyElement {
        if !swarm.closed() {
            return self.icon(id, size, theme, color);
        }
        match kind_icon::of(swarm::kind(id)).filter(|_| swarm_groups::number(id).is_none()) {
            Some(icon) => icon.greyed(true).render(self.ui.px(size), self.ink.dimmer),
            None => self.icon(id, size, theme, Some(self.ink.dimmer)),
        }
    }
}

impl SwarmView {
    /// Whether there is room for only one of the table and the board.
    pub(super) fn narrow(&self, cx: &App) -> bool {
        let wide = f32::from(self.room.get().width);
        wide > 0.0 && wide < UiFont::get(cx).scale(BOTH)
    }

    /// How `member` stands, in one line: for one that works what it does and for how long.
    fn doing(&self, member: &Member) -> (Option<String>, Option<String>) {
        let doing = self.facts.doings.get(&member.agent);
        let since = doing.and_then(|doing| doing.since);
        (
            since.map(|since| swarm::seconds(self.facts.now - since)),
            doing.and_then(|doing| doing.what.clone()),
        )
    }

    /// Whether its window can be shown.
    fn opens(swarm: &Swarm, member: &Member) -> bool {
        let open = member.state != "gone" && !member.unopened();
        !swarm.closed() && open && !member.agent.is_empty()
    }

    /// Those that wait for the person and whose windows are not beside the page, each with what
    /// opens its window; in a split swarm called by their groups too.
    fn stuck<'a>(
        &self,
        swarm: &'a Swarm,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> Vec<(String, &'a Member, Stateful<Div>)> {
        let (ui, ink) = (&look.ui, look.ink);
        let beside = self.beside();
        let live = swarm.live();
        let stuck = swarm.at_it().into_iter();
        stuck
            .filter(|(_, member)| live && member.stuck())
            .filter(|(_, member)| !beside.contains(member.agent.as_str()))
            .map(|(name, member)| {
                let agent = member.agent.clone();
                let (id, words) = match swarm.grouped() {
                    true => (format!("swarm-open-{agent}"), "Open it".to_owned()),
                    false => (
                        format!("swarm-open-{}", member.id),
                        format!("Open {}", member.name()),
                    ),
                };
                let open = pill(id, words, ui, ink)
                    .bg(ink.yellow)
                    .text_color(on(ink.yellow, ink))
                    .font_weight(FontWeight::SEMIBOLD)
                    .hover(|button| button.opacity(0.9))
                    .on_click(
                        cx.listener(move |this, _: &ClickEvent, _, cx| this.open(&agent, cx)),
                    );
                (name, member, open)
            })
            .collect()
    }

    /// The large words, and what it is all about under them.
    fn head(&self, swarm: &Swarm, look: &Look, cx: &mut Context<Self>) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        let whole = self.facts.whole.as_ref();
        let (who, rest, tone) = match whole.filter(|whole| whole.waits().is_some()) {
            Some(whole) => whole.headline(),
            None => swarm.headline(),
        };
        let color = match tone {
            Tone::Plain => ink.bright,
            tone => toned(tone, ink),
        };
        let words = StyledText::new(format!("{who}{rest}")).with_highlights([(
            0..who.len(),
            HighlightStyle {
                color: Some(color),
                ..HighlightStyle::default()
            },
        )]);
        let size = match self.narrow(cx) {
            true => HEAD * 0.85,
            false => HEAD,
        };
        // In a split one each is at its group's table, lit up.
        let stuck = match swarm.grouped() {
            true => Vec::new(),
            false => self.stuck(swarm, look, cx),
        };
        let stuck = stuck.into_iter().map(|(_, _, open)| open);
        let topic = swarm.topic.trim();
        let line = topic.lines().next().unwrap_or_default().to_owned();
        let tip = Tip::new(topic.to_owned(), &self.theme, ui);
        div()
            .flex_shrink_0()
            .px(ui.px(SIDE))
            .pt(ui.px(HEAD_TOP))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_x(ui.px(16.0))
                    .gap_y(ui.px(6.0))
                    .child(
                        div()
                            .debug_selector(|| "swarm-headline".into())
                            .text_size(ui.px(size))
                            .line_height(ui.px(HEAD_LINE))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(ink.bright)
                            .child(words),
                    )
                    .children(stuck),
            )
            .child(
                div()
                    .id("swarm-topic")
                    .mt(ui.px(3.0))
                    .text_size(ui.px(SAID))
                    .line_height(ui.px(20.0))
                    .text_color(ink.dim)
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .tooltip(move |_, cx| cx.new(|_| tip.clone()).into())
                    .child(line),
            )
    }

    /// The table with everybody round it, `wide` and `tall` the room of the stage it is in.
    fn table(
        &self,
        swarm: &Swarm,
        (wide, tall): (f32, f32),
        look: &Look,
        cx: &mut Context<Self>,
    ) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        let seats = swarm.seats();
        let table = Table::new(seats.len(), wide, tall, HEADS);
        let thinking = swarm.thinking();
        let at = |id: &str| seats.iter().position(|member| member.id == id);
        // Whoever spoke last, the person left out, called those who think now.
        // Not one of the round before.
        let said = swarm.messages.iter().rev();
        let said = said.take_while(|message| message.n >= swarm.first_n());
        let caller = said
            .map(|m| m.from.as_str())
            .find(|from| at(from).is_some());
        let caller = caller.filter(|_| swarm.live() && swarm.phase == "discussing");
        let calls = caller.and_then(at).map_or_else(Vec::new, |from| {
            let called = thinking.iter().filter_map(|member| at(&member.id));
            called
                .filter(|to| *to != from)
                .map(|to| table.call(from, to))
                .collect()
        });
        let ended = !swarm.live();
        let drawing = Drawing {
            table,
            gone: match ended || swarm.minutes <= 0.0 {
                true => 1.0,
                false => (swarm.elapsed / 60.0 / swarm.minutes) as f32,
            },
            rim: match (ended, &swarm.conclusion) {
                (false, _) => ink.accent,
                (true, Some(_)) if !swarm.fruitless() || swarm.sent_back().is_some() => ink.green,
                (true, _) => ink.red,
            },
            calls,
        };
        let unit = ui.scale(1.0);
        let light = self.theme.is_light();
        let runs = !drawing.calls.is_empty();
        let dots = (runs && !crate::reduce_motion::on()).then(|| {
            let drawing = drawing.clone();
            div().absolute().inset_0().with_animation(
                "swarm-calls",
                Animation::new(RUN).repeat().with_max_fps(24.0),
                move |field, t| {
                    let drawing = drawing.clone();
                    field.child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, _, window, _| {
                                let origin = bounds.origin;
                                swarm_table::paint_dots(&drawing, ink.blue, t, origin, unit, window)
                            },
                        )
                        .size_full(),
                    )
                },
            )
        });
        let middle = self.middle(swarm, &table, look);
        let seated: Vec<AnyElement> = seats
            .iter()
            .enumerate()
            .map(|(at, member)| {
                self.seat(swarm, member, at, &table, (tall, thinking.len()), look, cx)
            })
            .collect();
        div()
            .absolute()
            .inset_0()
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        swarm_table::paint(&drawing, ink, light, bounds.origin, unit, window)
                    },
                )
                .absolute()
                .inset_0(),
            )
            .children(dots)
            .child(middle)
            .children(seated)
    }

    /// In the middle of the table: how far it is, and what was said last.
    fn middle(&self, swarm: &Swarm, table: &Table, look: &Look) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        // While the leads wait their clock does not run.
        let time = match self.waits() {
            Some(waits) => waits.words(),
            None => swarm.time(),
        };
        let last = swarm.messages.last();
        let wide = table.radius * 1.5;
        let lines = if table.scale < 0.7 { 2 } else { 4 };
        let who = last.map(|message| {
            let person = message.role == "user";
            let name = match person {
                true => "You",
                false => swarm::name(&message.from),
            };
            div()
                .flex()
                .items_center()
                .gap(ui.px(7.0))
                .text_size(ui.px(SAID))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(ink.bright)
                .when(!person, |who| {
                    who.child(look.icon(&message.from, 15.0, &self.theme, None))
                })
                .child(name.to_owned())
        });
        let words = match last {
            Some(message) => message.text.trim().to_owned(),
            None => swarm.unsaid(),
        };
        let tall = 160.0;
        div()
            .absolute()
            .left(ui.px(table.centre.0 - wide / 2.0))
            .top(ui.px(table.centre.1 - tall / 2.0))
            .w(ui.px(wide))
            .h(ui.px(tall))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(ui.px(5.0))
            .text_center()
            .child(
                div()
                    .debug_selector(|| "swarm-time".into())
                    .text_size(ui.px(SMALL))
                    .line_height(ui.px(18.0))
                    .text_color(ink.dim)
                    .whitespace_nowrap()
                    .child(time),
            )
            .children(who.map(|who| who.mt(ui.px(7.0))))
            .child(
                div()
                    .w_full()
                    .text_size(ui.px(13.5))
                    .line_height(ui.px(21.5))
                    .text_color(ink.text)
                    .text_ellipsis()
                    .line_clamp(lines)
                    .child(words),
            )
    }

    /// One of them at the table: its icon in the ring of the times it may still speak, and what it
    /// is doing. A click shows its window.
    #[allow(clippy::too_many_arguments)]
    fn seat(
        &self,
        swarm: &Swarm,
        member: &Member,
        at: usize,
        table: &Table,
        (tall, thinking): (f32, usize),
        look: &Look,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (ui, ink) = (&look.ui, look.ink);
        let tone = swarm.tone(member);
        let works = tone == Tone::Work;
        let color = toned(tone, ink);
        let known = ["waiting", "thinking", "needs_you", "failed", "gone"];
        // Something to say in its state's own word: up with it, or not known to this paddock.
        let odd = !swarm.closed() && !known.contains(&member.state.as_str());
        let up = matches!(tone, Tone::Wait | Tone::Bad);
        let (x, y) = table.place(at);
        let seat = table.seat;
        let ring = member
            .turns_left
            .filter(|_| swarm.live())
            .map(|left| Turns {
                all: swarm.turns.max(left),
                left,
                color: match tone {
                    Tone::Wait => ink.yellow,
                    Tone::Work => ink.blue,
                    _ => ink.ground.blend(ink.text.opacity(0.75)),
                },
                used: ink.ground.blend(ink.text.opacity(0.16)),
            });
        let closed = swarm.closed();
        let ground = match member.leader() && !closed {
            true => ink.accent,
            false => ink.ground.blend(ink.text.opacity(0.10)),
        };
        let glow = |color: Hsla, blur: f32, spread: f32| BoxShadow {
            color,
            offset: point(px(0.0), px(0.0)),
            blur_radius: ui.px(blur),
            spread_radius: ui.px(spread),
            inset: false,
        };
        let halo = |shadow: BoxShadow| {
            div()
                .absolute()
                .inset(ui.px(seat * 0.08))
                .rounded_full()
                .shadow(vec![shadow])
        };
        let halo = match tone {
            Tone::Wait => Some(halo(glow(ink.yellow.opacity(0.55), 16.0, 5.0)).into_any_element()),
            Tone::Work if crate::reduce_motion::on() => {
                Some(halo(glow(ink.blue.opacity(0.3), 11.0, 2.0)).into_any_element())
            }
            Tone::Work => {
                let halo = halo(glow(ink.blue.opacity(0.38), 11.0, 3.0));
                let id = SharedString::from(format!("swarm-glow-{}", member.id));
                let breath = Animation::new(BREATH).repeat().with_max_fps(12.0);
                Some(
                    halo.with_animation(id, breath, |halo, t| {
                        halo.opacity(0.725 + 0.275 * (t * std::f32::consts::TAU).cos())
                    })
                    .into_any_element(),
                )
            }
            _ => None,
        };
        let icon = member.leader().then(|| on(ink.accent, ink));
        let icon = look.seated(swarm, &member.id, seat * 0.34, &self.theme, icon);
        let disc = div()
            .relative()
            .flex_shrink_0()
            .size(ui.px(seat))
            .flex()
            .items_center()
            .justify_center()
            .children(halo)
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        swarm_table::paint_seat(bounds, ground, ring, window)
                    },
                )
                .absolute()
                .inset_0(),
            )
            .child(div().relative().child(icon));
        let (time, what) = self.doing(member);
        let small = |color: Hsla| {
            div()
                .max_w_full()
                .text_size(ui.px(SMALL))
                .line_height(ui.px(17.0))
                .text_color(color)
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
        };
        let mut lines: Vec<Div> = Vec::new();
        let named = match table.seats {
            Seats::Bare => up || odd || works && thinking <= 4,
            _ => true,
        };
        if table.seats != Seats::Bare {
            if works {
                let id = format!("swarm-horse-{}", member.id);
                lines.push(
                    small(ink.blue)
                        .flex()
                        .items_center()
                        .gap(ui.px(5.0))
                        .child(horse(id, ink.blue, ink.ground, ui))
                        .children(time),
                );
            } else if up || odd {
                let color = if up { color } else { ink.dim };
                lines.push(small(color).child(swarm.word(member).to_owned()));
            }
        }
        if table.seats == Seats::Full {
            let more = match (works, up || odd) {
                (true, _) => what,
                (_, true) => member.problem.clone(),
                _ => Some(match member.turns_left.filter(|_| swarm.live()) {
                    Some(left) => format!("{left} left"),
                    None => swarm.word(member).to_owned(),
                }),
            };
            lines.extend(more.map(|more| small(ink.dim).child(more)));
        }
        let label = div()
            .max_w_full()
            .flex()
            .flex_col()
            .items_center()
            .when(named, |label| {
                label.child(
                    div()
                        .text_size(ui.px(SAID))
                        .line_height(ui.px(19.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(match table.seats {
                            Seats::Bare => color,
                            _ if closed => ink.dim,
                            _ => ink.bright,
                        })
                        .whitespace_nowrap()
                        .child(member.name().to_owned()),
                )
            })
            .children(lines);
        let tip = Tip::new(swarm.about(member), &self.theme, ui);
        let wide = table.seats.words();
        let (id, agent) = (member.id.clone(), member.agent.clone());
        let (left, top) = (x - wide / 2.0, y - seat / 2.0);
        let gap = ui.px(5.0);
        div()
            .id(SharedString::from(format!("swarm-seat-{id}")))
            .debug_selector(move || format!("swarm-seat-{id}"))
            .absolute()
            .left(ui.px(left))
            .w(ui.px(wide))
            .flex()
            .flex_col()
            .items_center()
            .gap(gap)
            // The one at the top has its name over it, out of the table's way.
            .map(|field| match at {
                0 => field
                    .bottom(ui.px(tall - top - seat))
                    .child(label)
                    .child(disc),
                _ => field.top(ui.px(top)).child(disc).child(label),
            })
            .tooltip(move |_, cx| cx.new(|_| tip.clone()).into())
            .when(Self::opens(swarm, member), |field| {
                field
                    .cursor_pointer()
                    .hover(|field| field.opacity(0.86))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.open(&agent, cx)))
            })
            .into_any_element()
    }

    /// Everybody in one row over the conclusion.
    fn strip(&self, swarm: &Swarm, look: &Look, cx: &mut Context<Self>) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        let cards = swarm.members.iter().map(|member| {
            let tone = swarm.tone(member);
            let color = toned(tone, ink);
            let edge = match tone {
                Tone::Plain => ink.text.opacity(0.1),
                _ => color.opacity(0.45),
            };
            let (time, _) = self.doing(member);
            let state = match tone {
                Tone::Work => div()
                    .flex()
                    .items_center()
                    .gap(ui.px(5.0))
                    .child(horse(
                        format!("swarm-strip-{}", member.id),
                        color,
                        ink.ground,
                        ui,
                    ))
                    .children(time),
                _ => div().child(swarm.word(member).to_owned()),
            };
            let agent = member.agent.clone();
            div()
                .id(SharedString::from(format!("swarm-card-{}", member.id)))
                .flex_1()
                .min_w(px(0.0))
                .px(ui.px(4.0))
                .py(ui.px(8.0))
                .flex()
                .flex_col()
                .items_center()
                .gap(ui.px(2.0))
                .rounded(ui.px(12.0))
                .border_1()
                .border_color(edge)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(ui.px(5.0))
                        .text_size(ui.px(SMALL))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if swarm.closed() { ink.dim } else { ink.bright })
                        .child(look.seated(swarm, &member.id, 14.0, &self.theme, None))
                        .child(member.name().to_owned()),
                )
                .child(
                    state
                        .text_size(ui.px(TINY))
                        .text_color(color)
                        .whitespace_nowrap(),
                )
                .when(Self::opens(swarm, member), |card| {
                    card.cursor_pointer()
                        .hover(|card| card.bg(ink.text.opacity(0.06)))
                        .on_click(
                            cx.listener(move |this, _: &ClickEvent, _, cx| this.open(&agent, cx)),
                        )
                })
        });
        let cards: Vec<_> = cards.collect();
        div().flex_shrink_0().flex().gap(ui.px(6.0)).children(cards)
    }

    /// The conclusion, or the draft until there is one, saying so.
    fn paper(&self, swarm: &Swarm, look: &Look, cx: &mut Context<Self>) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        let sheet = self.sheet();
        let note = sheet.is_some_and(|sheet| sheet.draft).then(|| {
            let why = match swarm.live() {
                true => "The others are still checking it.",
                false => swarm.why_none(),
            };
            let words = format!("Draft, not final. {why}");
            let bold = HighlightStyle {
                color: Some(ink.yellow),
                font_weight: Some(FontWeight::SEMIBOLD),
                ..HighlightStyle::default()
            };
            div()
                .debug_selector(|| "swarm-draft".into())
                .mb(ui.px(16.0))
                .px(ui.px(14.0))
                .py(ui.px(11.0))
                .rounded(ui.px(12.0))
                .bg(ink.yellow.opacity(0.13))
                .child(StyledText::new(words).with_highlights([(0..17, bold)]))
        });
        let sheets = self.sheets(swarm, look, cx);
        let before = sheet.and_then(|sheet| self.before(swarm, sheet, look));
        let question = sheet.and_then(|sheet| self.question(swarm, sheet.round, look));
        let sheet = ink.ground.blend(ink.text.opacity(0.04));
        let blocks = self.blocks.clone();
        div().flex_1().min_h(px(0.0)).flex().flex_col().child(
            div()
                .id("swarm-paper")
                .debug_selector(|| "swarm-paper".into())
                .track_scroll(&self.paper)
                .flex_1()
                .min_h(px(0.0))
                .overflow_y_scroll()
                .px(ui.px(30.0))
                .py(ui.px(22.0))
                .rounded(ui.px(16.0))
                .bg(sheet)
                .text_size(ui.px(PAPER_TEXT))
                .line_height(relative(PAPER_LINE))
                .text_color(ink.text)
                .map(|sheet| match self.over {
                    true => sheet.cursor_pointer(),
                    false => sheet.cursor_text(),
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &MouseDownEvent, _, cx| this.press(event, true, cx)),
                )
                .on_mouse_move(cx.listener(Self::drag))
                .on_mouse_up(MouseButton::Left, cx.listener(Self::release))
                .children(sheets)
                .children(note)
                .children(before)
                .children(question)
                .child(self.blocks(&blocks.1, look)),
        )
    }

    /// Which there are to read, where there are several.
    fn sheets(&self, swarm: &Swarm, look: &Look, cx: &mut Context<Self>) -> Option<Div> {
        let (ui, ink) = (&look.ui, look.ink);
        let sheets = swarm.sheets();
        let shown = self.sheet()?.round;
        if sheets.len() < 2 {
            return None;
        }
        let chips = sheets.into_iter().map(|sheet| {
            let (round, on) = (sheet.round, sheet.round == shown);
            let draft = if sheet.draft { " · draft" } else { "" };
            let id = format!("swarm-sheet-{round}");
            let of = id.clone();
            div()
                .id(SharedString::from(id))
                .debug_selector(move || of)
                .px(ui.px(12.0))
                .py(ui.px(4.0))
                .rounded_full()
                .text_size(ui.px(SMALL))
                .line_height(ui.px(20.0))
                .map(|chip| match on {
                    true => chip
                        .bg(ink.ground.blend(ink.accent.opacity(0.24)))
                        .text_color(ink.bright)
                        .font_weight(FontWeight::SEMIBOLD),
                    false => chip
                        .bg(ink.text.opacity(0.08))
                        .text_color(ink.dim)
                        .cursor_pointer()
                        .hover(|chip| chip.text_color(ink.bright)),
                })
                // Before the page takes the press for a selection.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(
                    cx.listener(move |this, _: &ClickEvent, _, cx| this.turn_sheet(round, cx)),
                )
                .child(format!("{}{draft}", swarm.round_name(round)))
        });
        let chips: Vec<_> = chips.collect();
        Some(
            div()
                .flex()
                .flex_wrap()
                .gap(ui.px(6.0))
                .mb(ui.px(14.0))
                .children(chips),
        )
    }

    /// That `sheet` is from before the last follow-up, and whether there is a newer one.
    fn before(&self, swarm: &Swarm, sheet: Sheet, look: &Look) -> Option<Div> {
        let (ui, ink) = (&look.ui, look.ink);
        if sheet.round >= swarm.follow_ups() {
            return None;
        }
        let newest = swarm.sheets().last().copied();
        let more = match newest {
            Some(newest) if newest.draft => "There is a newer draft.",
            Some(newest) if newest.round > sheet.round => "There is a newer one.",
            _ if swarm.live() && !swarm.lost() => "They’re working on a new one.",
            _ => "It still stands.",
        };
        let strong = match self.asker(swarm, swarm.follow_ups()) {
            _ if swarm.sent_back().is_some() => "From before the head lead asked again.",
            None => "From before your follow-up.",
            Some(_) => "From before the follow-up.",
        };
        let bold = HighlightStyle {
            color: Some(ink.bright),
            font_weight: Some(FontWeight::SEMIBOLD),
            ..HighlightStyle::default()
        };
        let words = StyledText::new(format!("{strong} {more}"));
        Some(
            div()
                .debug_selector(|| "swarm-before".into())
                .mb(ui.px(16.0))
                .px(ui.px(14.0))
                .py(ui.px(11.0))
                .rounded(ui.px(12.0))
                .bg(ink.text.opacity(0.08))
                .child(words.with_highlights([(0..strong.len(), bold)])),
        )
    }

    /// Who asked the follow-up `at`, when that was not the person: of a split one it is on the
    /// leads' board.
    fn asker<'a>(&'a self, swarm: &'a Swarm, at: usize) -> Option<&'a str> {
        let board = self.on_board().map_or(swarm, |board| board);
        board.asker(at)
    }

    /// What was asked in the follow-up `round`, over what it came to.
    fn question(&self, swarm: &Swarm, round: usize, look: &Look) -> Option<Div> {
        let (ui, ink) = (&look.ui, look.ink);
        let question = swarm.rounds.get(round)?.question.as_deref()?.trim();
        let strong = format!("{} asked:", self.asker(swarm, round).unwrap_or("You"));
        let bold = HighlightStyle {
            color: Some(ink.bright),
            font_weight: Some(FontWeight::SEMIBOLD),
            ..HighlightStyle::default()
        };
        let words = StyledText::new(format!("{strong} {question}"));
        Some(
            div()
                .debug_selector(|| "swarm-question".into())
                .mb(ui.px(18.0))
                .text_size(ui.px(SAID))
                .line_height(relative(SAID_LINE))
                .text_color(ink.dim)
                .child(words.with_highlights([(0..strong.len(), bold)])),
        )
    }

    /// The conclusion's blocks, their words to be selected and their numbers to be clicked.
    fn blocks(&self, blocks: &[Block], look: &Look) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        let item = self.messages().len();
        let body = Set {
            size: PAPER_TEXT,
            line: PAPER_LINE,
            color: ink.text,
            weight: FontWeight::NORMAL,
        };
        let mut piece = 0;
        let mut set = |text: String, runs: Vec<Run>, set: Set| {
            let len = text.len();
            let on = self
                .selection
                .within((item, piece, len), |id| self.place(id))
                .map(|range| (range, ink.selected));
            let words = look.words(text, runs, set).selected(on);
            let words = self.written.words(PAPER, piece, words);
            piece += 1;
            words
        };
        let mut styled = |spans: &[Span], how: Set| {
            let text: String = spans.iter().map(|span| span.text.as_str()).collect();
            let runs = look.marked(&text, look.runs(spans, how), self.scope(None));
            set(text, runs, how)
        };
        let mut out = div().flex().flex_col();
        for (n, block) in blocks.iter().enumerate() {
            out = out.child(match block {
                Block::Heading(level, spans) => {
                    let set = Set {
                        size: if *level == 1 { 17.0 } else { PAPER_TEXT },
                        color: ink.bright,
                        weight: FontWeight::SEMIBOLD,
                        ..body
                    };
                    div()
                        .when(n > 0, |heading| heading.mt(ui.px(20.0)))
                        .mb(ui.px(5.0))
                        .child(styled(spans, set))
                }
                Block::Paragraph(spans) => div().mb(ui.px(9.0)).child(styled(spans, body)),
                Block::Item {
                    depth,
                    marker,
                    spans,
                } => {
                    let marker = match marker {
                        Some(Marker::Bullet) if *depth == 0 => "•".to_owned(),
                        Some(Marker::Bullet) => "◦".to_owned(),
                        Some(Marker::Number(n)) => format!("{n}."),
                        None => String::new(),
                    };
                    div()
                        .flex()
                        .gap(ui.px(8.0))
                        .pl(ui.px(4.0 + 18.0 * *depth as f32))
                        .mb(ui.px(3.0))
                        .child(
                            div()
                                .flex_shrink_0()
                                .min_w(ui.px(12.0))
                                .text_color(ink.dimmer)
                                .child(marker),
                        )
                        .child(div().flex_1().min_w(px(0.0)).child(styled(spans, body)))
                }
                // A block of code and a table as everywhere else, in this page's words.
                block => {
                    let colors = markdown_view::Colors {
                        code: ink.code,
                        ..markdown_view::Colors::of(&self.theme)
                    };
                    let small = Set {
                        size: 13.0,
                        line: 1.55,
                        ..body
                    };
                    let words = &mut |words: markdown_view::Words| match words {
                        markdown_view::Words::Styled(spans) => {
                            styled(spans, small).into_any_element()
                        }
                        markdown_view::Words::Code(text) => {
                            let span = Span {
                                text: text.to_owned(),
                                ..Span::default()
                            };
                            styled(&[span], small).into_any_element()
                        }
                    };
                    let block = std::slice::from_ref(block);
                    let drawn = markdown_view::blocks_by(block, &self.mono, colors, ui, words);
                    div().mb(ui.px(9.0)).child(drawn)
                }
            });
        }
        out
    }

    /// How far it is, one after another.
    fn steps(&self, swarm: &Swarm, look: &Look) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        let mut row = div()
            .debug_selector(|| "swarm-steps".into())
            .flex()
            .flex_wrap()
            .items_center()
            .gap_y(ui.px(2.0))
            .text_size(ui.px(SMALL))
            .line_height(ui.px(18.0));
        for (n, step) in swarm.steps().into_iter().enumerate() {
            let (words, color, now) = match step {
                Step::Was(words) => (words, ink.dim, false),
                Step::Now(words) => (words, ink.blue, true),
                Step::Next(words) => (words, ink.dimmer, false),
                Step::End(words, true) => (words, ink.green, true),
                Step::End(words, false) => (words, ink.red, true),
            };
            // The dashes give way before a word goes on to the next line.
            let dash = div()
                .flex_1()
                .min_w(ui.px(18.0))
                .max_w(ui.px(28.0))
                .px(ui.px(6.0))
                .child(div().h(px(1.0)).bg(ink.text.opacity(0.16)));
            row = row.when(n > 0, |row| row.child(dash)).child(
                div()
                    .text_color(color)
                    .when(now, |step| step.font_weight(FontWeight::SEMIBOLD))
                    .whitespace_nowrap()
                    .child(words),
            );
        }
        row
    }

    /// The switch between what fills the page; none while there is only one.
    fn switch(&self, swarm: &Swarm, look: &Look, cx: &mut Context<Self>) -> Option<Div> {
        let (ui, ink) = (&look.ui, look.ink);
        let newest = swarm.sheets().last().copied();
        let paper = newest.map(|sheet| match sheet.draft {
            false => (Page::Paper, "Conclusion"),
            true => (Page::Paper, "Draft"),
        });
        let narrow = self.narrow(cx);
        let board = narrow.then_some((Page::Board, "Board"));
        let pages = match swarm.builds() {
            // Its parts are always there beside the board, whose place the report takes.
            true => [
                narrow.then_some((Page::Table, "Parts")),
                (!swarm.live()).then_some((Page::Paper, "Report")),
                Some((Page::Board, "Board")),
            ],
            false => [Some((Page::Table, "Table")), board, paper],
        };
        let pages: Vec<_> = pages.into_iter().flatten().collect();
        if pages.len() < 2 {
            return None;
        }
        // Beside the board, it is the table's place that turns.
        let shown = match self.page() {
            Page::Table if !narrow && swarm.builds() => Page::Board,
            Page::Board if !narrow && !swarm.builds() => Page::Table,
            page => page,
        };
        Some(
            div()
                .flex_shrink_0()
                .flex()
                .p(ui.px(2.0))
                .rounded(ui.px(9.0))
                .bg(ink.text.opacity(0.08))
                .children(pages.into_iter().map(|(page, words)| {
                    let on = page == shown;
                    let id = match page {
                        Page::Table => "swarm-page-table",
                        Page::Board => "swarm-page-board",
                        Page::Paper => "swarm-page-paper",
                    };
                    div()
                        .id(id)
                        .debug_selector(move || id.into())
                        .px(ui.px(11.0))
                        .py(ui.px(2.0))
                        .rounded(ui.px(7.0))
                        .text_size(ui.px(SMALL))
                        .line_height(ui.px(20.0))
                        .text_color(if on { ink.bright } else { ink.dim })
                        .when(on, |part| {
                            part.bg(ink.ground.blend(ink.accent.opacity(0.24)))
                                .font_weight(FontWeight::SEMIBOLD)
                        })
                        .when(!on, |part| {
                            part.cursor_pointer()
                                .hover(|part| part.text_color(ink.bright))
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    this.turn(page, cx)
                                }))
                        })
                        .child(words)
                })),
        )
    }

    /// What asks about `ending` once more: yes, and no.
    fn asked(
        &self,
        ending: Ending,
        (yes, no): (&'static str, &'static str),
        look: &Look,
        cx: &mut Context<Self>,
    ) -> [Stateful<Div>; 2] {
        let (ui, ink) = (&look.ui, look.ink);
        [
            button("swarm-yes", yes, ui, ink)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.end(ending, cx))),
            button("swarm-no", no, ui, ink)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.ask(None, cx))),
        ]
    }

    /// Stop while it goes on; asked about once more in its place.
    fn act(&self, swarm: &Swarm, look: &Look, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (ui, ink) = (&look.ui, look.ink);
        if swarm.builds() && !swarm.live() {
            return self.act_over(swarm, look, cx);
        }
        // The leads' meeting alone cannot be stopped.
        if !swarm.live() || swarm.part() == Some(swarm_groups::TOP) {
            return Vec::new();
        }
        let group = swarm.part().map(swarm::name);
        let small = || {
            let words = div().text_size(ui.px(SMALL));
            words.line_height(ui.px(15.0)).text_color(ink.dim)
        };
        if self.stopping {
            let words = small().debug_selector(|| "swarm-ending".into());
            return vec![words.child("Stopping…").into_any_element()];
        }
        if self.asking != Some(Ending::Stop) {
            let icon = footer_icon::sized(Icon::Stop, ink.bright, ui.scale(13.0));
            let words = group.map_or("Stop".into(), |group| format!("Stop {group}"));
            let stop = button("swarm-stop", words, ui, ink)
                // Before the word.
                .flex_row_reverse()
                .child(icon)
                .on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| this.ask(Some(Ending::Stop), cx)),
                );
            return vec![stop.into_any_element()];
        }
        let words = small().flex_1().min_w(px(0.0));
        let words = words.child(match group {
            Some(_) if swarm.sent_back().is_some() => {
                "Its conclusion from before stands. The leads go on."
            }
            Some(_) => "It won’t write a conclusion. The other groups go on.",
            None if swarm.builds() => "What is in stays on its branch, the rest is kept.",
            None => "No conclusion will be written.",
        });
        let buttons = self.asked(Ending::Stop, ("Stop it", "Keep going"), look, cx);
        let buttons = buttons.into_iter().map(IntoElement::into_any_element);
        [words.into_any_element()]
            .into_iter()
            .chain(buttons)
            .collect()
    }

    /// Under the page once it is over, whatever it shows: how it stands, `Close swarm`, and
    /// `Send to…` with something to send.
    fn bar(&self, swarm: &Swarm, look: &Look, cx: &mut Context<Self>) -> Option<Div> {
        let (ui, ink) = (&look.ui, look.ink);
        // A part is closed and sent with the whole of it; one that wrote is closed over its report.
        if swarm.live() || swarm.part().is_some() || swarm.builds() {
            return None;
        }
        let place = self.bar.clone();
        let measured = canvas(move |bounds, _, _| place.set(bounds), |_, _, _, _| ());
        let words = || div().flex_1().min_w(ui.px(BAR_WORDS));
        let row = div()
            .debug_selector(|| "swarm-end".into())
            .relative()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(ui.px(9.0))
            .min_h(ui.px(BAR))
            .pl(ui.px(18.0))
            .pr(ui.px(9.0))
            .py(ui.px(8.0))
            .rounded(ui.px(14.0))
            .bg(ink.text.opacity(0.08))
            .text_size(ui.px(SAID))
            .line_height(ui.px(20.0))
            .text_color(ink.text)
            .child(measured.absolute().inset_0());
        let buttons = || div().ml_auto().flex_shrink_0().flex().gap(ui.px(9.0));
        let closed = swarm.closed();
        let row = if self.facts.closing && !closed {
            let words = words().debug_selector(|| "swarm-ending".into());
            row.child(words.text_color(ink.dim).child("Closing…"))
        } else if self.asking == Some(Ending::Close) && !closed {
            let asked = self.asked(Ending::Close, ("Close them", "Cancel"), look, cx);
            row.child(words().child(swarm.closes()))
                .child(buttons().children(asked))
        } else {
            let (strong, rest, tone) = self.says();
            let sent = self
                .facts
                .sent
                .as_ref()
                .is_some_and(|sent| sent.how == How::Taken);
            // What it says is that it was sent.
            let tick = (sent && tone == Tone::Good && (closed || self.facts.unclosed.is_none()))
                .then(|| footer_icon::sized(Icon::Check, ink.green, ui.scale(15.0)));
            let bold = HighlightStyle {
                color: Some(match tone {
                    Tone::Plain => ink.bright,
                    tone => toned(tone, ink),
                }),
                font_weight: Some(FontWeight::SEMIBOLD),
                ..HighlightStyle::default()
            };
            let said = StyledText::new(format!("{strong}{rest}"))
                .with_highlights([(0..strong.len(), bold)]);
            let unclosed = self.facts.unclosed.is_some() && !closed;
            let words = words()
                .flex()
                .items_center()
                .gap(ui.px(7.0))
                .text_color(ink.dim)
                .when(unclosed, |words| {
                    words.debug_selector(|| "swarm-unended".into())
                })
                .children(tick)
                .child(div().flex_1().min_w(px(0.0)).child(said));
            let close = (!closed).then(|| {
                button("swarm-close", "Close swarm", ui, ink).on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| this.ask(Some(Ending::Close), cx)),
                )
            });
            let send = swarm.paper().map(|_| {
                let words = match swarm.concluded() {
                    true => "Send to…",
                    false => "Send draft to…",
                };
                let send = match sent {
                    true => button("swarm-send-to", words, ui, ink),
                    false => chief("swarm-send-to", words, ui, ink),
                };
                send.on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(SwarmEvent::Send)))
            });
            row.child(words)
                .child(buttons().children(close).children(send))
        };
        Some(
            div()
                .flex_shrink_0()
                .px(ui.px(SIDE))
                .pb(ui.px(BAR_UNDER))
                .child(row),
        )
    }

    /// A line in a box of its own, `strong` before the rest and in `color`.
    fn alert(&self, strong: &str, rest: &str, color: Hsla, look: &Look) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        let bold = HighlightStyle {
            color: Some(color),
            font_weight: Some(FontWeight::SEMIBOLD),
            ..HighlightStyle::default()
        };
        let words =
            StyledText::new(format!("{strong}{rest}")).with_highlights([(0..strong.len(), bold)]);
        div()
            .flex()
            .items_center()
            .gap(ui.px(10.0))
            .px(ui.px(13.0))
            .py(ui.px(9.0))
            .rounded(ui.px(11.0))
            .border_1()
            .border_color(color.opacity(0.8))
            .bg(color.opacity(0.12))
            .text_size(ui.px(13.0))
            .line_height(ui.px(19.0))
            .text_color(ink.text)
            .child(div().flex_1().min_w(px(0.0)).child(words))
    }

    /// Why there is nothing newer, under what there is, and what tries again.
    fn stale(&self, look: &Look, cx: &mut Context<Self>) -> Option<Div> {
        let (ui, ink) = (&look.ui, look.ink);
        let rest = match self.facts.trouble.as_ref()? {
            Trouble::Old => " The ranch installed has no swarm command.".to_owned(),
            Trouble::NoSuch => " ranch no longer has this swarm.".to_owned(),
            Trouble::Unread(why) => format!(" {why}"),
        };
        let again = button("swarm-again", "Try again", ui, ink)
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(SwarmEvent::Again)));
        let alert = self.alert("This may be out of date.", &rest, ink.yellow, look);
        Some(
            alert
                .debug_selector(|| "swarm-stale".into())
                .mb(ui.px(8.0))
                .child(again),
        )
    }

    /// The board: how far it is, what was said, and where the person says something too.
    fn board(&self, swarm: &Swarm, over: bool, look: &Look, cx: &mut Context<Self>) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        let lines = cx.processor(|this, at, window, cx| this.line(at, window, cx));
        // By itself it has no large words over it that say so.
        let stuck = match over {
            true => Vec::new(),
            false => self.stuck(swarm, look, cx),
        };
        let stuck: Vec<Div> = stuck
            .into_iter()
            .map(|(name, member, open)| {
                let why = member.problem.as_deref().filter(|why| !why.is_empty());
                let why = why.map_or(String::new(), |why| format!(" · {why}"));
                let strong = format!("{name} needs you");
                let alert = self.alert(&strong, &why, ink.yellow, look);
                alert.mb(ui.px(8.0)).child(open)
            })
            .collect();
        let most = self.room.get().height * ASKED;
        let asked = (!self.asked.read(cx).is_empty(cx)).then(|| {
            div()
                .id("swarm-asked")
                .max_h(most)
                .overflow_y_scroll()
                .mb(ui.px(8.0))
                .child(self.asked.clone())
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .when(over, |board| board.child(self.over_board(swarm, look, cx)))
            .child(
                div()
                    .id("swarm-board")
                    .debug_selector(|| "swarm-board".into())
                    .flex_1()
                    .min_h(px(0.0))
                    .map(|board| match self.over {
                        true => board.cursor_pointer(),
                        false => board.cursor_text(),
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, event: &MouseDownEvent, _, cx| {
                            this.press(event, false, cx)
                        }),
                    )
                    .on_mouse_move(cx.listener(Self::drag))
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::release))
                    .map(|board| match swarm.grouped() && swarm.meeting.is_none() {
                        true => board.child(self.latest(swarm, look, cx)),
                        false => board.child(list(self.list.clone(), lines).size_full()),
                    }),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .px(ui.px(16.0))
                    .pt(ui.px(8.0))
                    .pb(ui.px(14.0))
                    .children(stuck)
                    .children(self.stale(look, cx))
                    .children(asked)
                    .children(self.foot(swarm, look, cx)),
            )
            .text_color(ink.text)
    }

    /// Over the board: the steps, how many messages there are, the switch and Stop.
    fn over_board(&self, swarm: &Swarm, look: &Look, cx: &mut Context<Self>) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        let narrow = self.narrow(cx);
        let unended = self.unstopped.as_ref().map(|why| {
            div()
                .debug_selector(|| "swarm-unended".into())
                .pt(ui.px(6.0))
                .text_size(ui.px(SMALL))
                .line_height(ui.px(18.0))
                .text_color(ink.red)
                .child(why.clone())
        });
        // Closing one that wrote fails here too: it has no bar that says so.
        let unclosed = self.facts.unclosed.as_ref();
        let unclosed = unclosed.filter(|_| swarm.builds() && !swarm.closed());
        let unended = unended.or_else(|| {
            let why = div()
                .debug_selector(|| "swarm-unended".into())
                .pt(ui.px(6.0))
                .text_size(ui.px(SMALL))
                .line_height(ui.px(18.0))
                .text_color(ink.red);
            unclosed.map(|unclosed| why.child(unclosed.clone()))
        });
        // What Stop asks has the row to itself.
        let asking = self.asking == Some(Ending::Stop) || swarm.builds() && self.asking.is_some();
        let switch = (!asking).then(|| self.switch(swarm, look, cx));
        let titled = !swarm.builds() || swarm.live();
        // A split one has no board of its own: first its groups' latest, then the leads'.
        let (title, count) = match (swarm.grouped(), &swarm.meeting) {
            (false, _) => ("Board", Some(swarm.messages.len())),
            (true, None) => ("Latest from each group", None),
            (true, Some(_)) => ("Leads’ board", Some(self.messages().len())),
        };
        div()
            .flex_shrink_0()
            .px(ui.px(BOARD_SIDE))
            .pt(ui.px(14.0))
            .pb(ui.px(10.0))
            .border_b_1()
            .border_color(ink.text.opacity(0.08))
            .child(self.steps(swarm, look))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(ui.px(8.0))
                    .mt(ui.px(8.0))
                    .min_h(ui.px(31.0))
                    .when(!narrow && !asking && titled, |row| {
                        row.child(
                            div()
                                .text_size(ui.px(13.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(ink.bright)
                                .whitespace_nowrap()
                                .child(title),
                        )
                        .children(count.map(|count| {
                            div()
                                .debug_selector(|| "swarm-count".into())
                                .text_size(ui.px(13.0))
                                .text_color(ink.dimmer)
                                .child(count.to_string())
                        }))
                        .child(div().flex_1())
                    })
                    .children(switch.flatten())
                    .when((narrow || !titled) && !asking, |row| {
                        row.child(div().flex_1())
                    })
                    .children(self.act(swarm, look, cx)),
            )
            .children(unended)
    }

    /// The line `at` of the board: a message, or after them all who is thinking.
    fn line(&mut self, at: usize, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(swarm) = self.on_board().cloned() else {
            return div().into_any_element();
        };
        let look = self.look(cx);
        let ui = look.ui.clone();
        let line = div()
            .px(ui.px(20.0))
            .when(at == 0, |line| line.pt(ui.px(8.0)));
        let what = self.listed.get(at).copied();
        if let Some(what) = what.filter(|_| self.desk.timed) {
            let line = line.px(ui.px(14.0));
            let line = line.children(self.timed_line(&swarm, what, at, &look, window, cx));
            return line.into_any_element();
        }
        let said = match what {
            Some(Line::Said(said)) => swarm.messages.get(said).map(|message| (said, message)),
            _ => None,
        };
        match said {
            Some((_, message)) if swarm.builds() && swarm_build::noted(message) => line
                .child(self.note_line(message, &look))
                .into_any_element(),
            Some((at, message)) => line
                .children(self.round_line(&swarm, message, &look))
                .child(self.message(message, at, &look, cx))
                .into_any_element(),
            None => line
                .pb(ui.px(8.0))
                .child(self.waiting(&swarm, &look))
                .into_any_element(),
        }
    }

    /// The line over the question of a follow-up, where it begins.
    fn round_line(&self, swarm: &Swarm, message: &Message, look: &Look) -> Option<Div> {
        let (ui, ink) = (&look.ui, look.ink);
        let round = swarm.asked_at(message.n)?;
        let rule = || div().flex_1().h(px(1.0)).bg(ink.text.opacity(0.16));
        Some(
            div()
                .debug_selector(move || format!("swarm-round-{round}"))
                .flex()
                .items_center()
                .gap(ui.px(10.0))
                .pt(ui.px(16.0))
                .pb(ui.px(8.0))
                .text_size(ui.px(SMALL))
                .line_height(ui.px(18.0))
                .child(rule())
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(ink.text)
                        .child(swarm.round_name(round)),
                )
                .child(
                    div()
                        .text_size(ui.px(TINY))
                        .text_color(ink.dimmer)
                        .child(clock(message.at)),
                )
                .child(rule()),
        )
    }

    /// The words of a message in this size and colour, what is selected of them on its ground.
    fn said(&self, message: &Message, at: usize, (size, color): (f32, Hsla), look: &Look) -> Words {
        let set = Set {
            size,
            line: SAID_LINE,
            color,
            weight: FontWeight::NORMAL,
        };
        let text = message.text.clone();
        let selected = self
            .selection
            .within((at, 0, text.len()), |id| self.place(id))
            .map(|range| (range, look.ink.selected));
        let runs = vec![look.run(text.len(), set)];
        let runs = look.marked(&text, runs, self.scope(Some(message)));
        look.words(text, runs, set).selected(selected)
    }

    fn message(&self, message: &Message, at: usize, look: &Look, cx: &mut Context<Self>) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        let person = message.role == "user";
        // The head lead, on the board of a group they sent back to it: not its own lead (P5-279b).
        let board = self.on_board().and_then(|board| board.part());
        let visits = message.from == swarm_groups::HEAD && board != Some(swarm_groups::TOP);
        let leader = message.role == "leader" && !visits;
        let color = if person { ink.bright } else { ink.text };
        let words = self.said(message, at, (SAID, color), look);
        let words = self.drawn.words(&message.n.to_string(), 0, words);
        let small = |words: String| {
            div()
                .flex_shrink_0()
                .text_size(ui.px(TINY))
                .line_height(ui.px(20.0))
                .text_color(ink.dimmer)
                .child(words)
        };
        let time = clock(message.at);
        let flash = self.flash.is_some_and(|(n, _)| n == message.n);
        let n = message.n;
        let row = div()
            .debug_selector(move || format!("swarm-message-{n}"))
            .py(ui.px(10.0))
            .rounded(ui.px(10.0))
            .when(flash, |row| {
                row.bg(ink.accent.opacity(0.16))
                    .mx(ui.px(-8.0))
                    .px(ui.px(8.0))
            });
        if person {
            return row
                .flex()
                .justify_end()
                .items_end()
                .gap(ui.px(9.0))
                .child(small(format!("#{n} · {time}")))
                .child(
                    div()
                        .max_w(relative(0.8))
                        .px(ui.px(14.0))
                        .py(ui.px(8.0))
                        .rounded(ui.px(16.0))
                        .bg(ink.said)
                        .child(words),
                );
        }
        // A group's conclusion, in short: whole it is on that group's page (P5-279).
        let group = swarm_groups::number(&message.from).filter(|_| message.role == "conclusion");
        let whole = group.map(|group| {
            div()
                .id(SharedString::from(format!("swarm-whole-g{group}")))
                .debug_selector(move || format!("swarm-whole-g{group}"))
                .mt(ui.px(2.0))
                .text_size(ui.px(13.0))
                .line_height(ui.px(20.0))
                .text_color(ink.accent)
                .cursor_pointer()
                .hover(|link| link.underline())
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.turn_to(Cited { group, n: None }, cx)
                }))
                .child("Read all of it")
        });
        let again = |group: usize| {
            let from = swarm_groups::number(&message.from);
            let before = self.messages().iter().take_while(|one| one.n < message.n);
            let mut before = before.filter(|one| one.role == "conclusion");
            from == Some(group) && before.any(|one| one.from == message.from)
        };
        let role = match message.role.as_str() {
            _ if visits => Some("from the leads’ meeting".to_owned()),
            "opener" => Some("started this".to_owned()),
            "advisor" => Some("answers the head lead".to_owned()),
            // What it came to the second time, which can be nothing new.
            "conclusion" if group.is_some_and(again) => Some("After talking again".to_owned()),
            "conclusion" => Some("Its conclusion".to_owned()),
            "member" | "leader" => None,
            other => Some(other.to_owned()),
        };
        row.flex()
            .items_start()
            .gap(ui.px(12.0))
            .child(self.face(&message.from, leader, look))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .child(
                        div()
                            .flex()
                            .gap(ui.px(8.0))
                            .mb(ui.px(2.0))
                            .child(
                                div()
                                    .text_size(ui.px(SAID))
                                    .line_height(ui.px(20.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(ink.bright)
                                    .child(swarm::name(&message.from).to_owned()),
                            )
                            .children(role.map(small))
                            .child(small(time))
                            .child(small(format!("#{n}"))),
                    )
                    .child(words)
                    .children(whole),
            )
    }

    /// The icon of the one who said something, beside it.
    fn face(&self, from: &str, leader: bool, look: &Look) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        let (ground, icon) = match leader {
            true => (ink.accent, Some(on(ink.accent, ink))),
            false => (ink.text.opacity(0.08), None),
        };
        div()
            .flex_shrink_0()
            .size(ui.px(FACE))
            .flex()
            .items_center()
            .justify_center()
            .rounded(ui.px(8.0))
            .bg(ground)
            .child(look.icon(from, 16.0, &self.theme, icon))
    }

    /// Who is thinking, each with what it does; before anything was said, what will come.
    fn waiting(&self, swarm: &Swarm, look: &Look) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        let row = || {
            div()
                .flex()
                .items_center()
                .gap(ui.px(9.0))
                .py(ui.px(7.0))
                .pl(ui.px(38.0))
                .text_size(ui.px(13.0))
                .line_height(ui.px(19.0))
                .text_color(ink.blue)
        };
        let nothing = (swarm.messages.is_empty() && swarm.live()).then(|| {
            div()
                .py(ui.px(10.0))
                .text_size(ui.px(SAID))
                .line_height(relative(SAID_LINE))
                .text_color(ink.dim)
                .child(match swarm.builds() {
                    true => "Nothing said yet.",
                    false => {
                        "Each answers on its own first. Their answers show up here as they come."
                    }
                })
        });
        let thinking = match swarm.builds() {
            true => Vec::new(),
            false => swarm.thinking(),
        };
        let lines: Vec<Div> = match thinking.len() {
            0 => Vec::new(),
            count if count > MOST_THINKING => vec![
                row()
                    .child(horse("swarm-waits", ink.blue, ink.ground, ui))
                    .child(format!("{count} are thinking")),
            ],
            _ => thinking
                .into_iter()
                .map(|member| {
                    let (_, what) = self.doing(member);
                    let id = format!("swarm-waits-{}", member.id);
                    row()
                        .child(horse(id, ink.blue, ink.ground, ui))
                        .child(div().flex_shrink_0().child(member.name().to_owned()))
                        .children(what.map(|what| {
                            div()
                                .min_w(px(0.0))
                                .text_color(ink.dim)
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(what)
                        }))
                })
                .collect(),
        };
        div().children(nothing).children(lines)
    }

    /// Under the board: where the person says something while it goes on, or why nothing can be
    /// said; once it is over, where a follow-up is asked.
    fn foot(&self, swarm: &Swarm, look: &Look, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (ui, ink) = (&look.ui, look.ink);
        if !swarm.live() {
            let field = self.asks().then(|| self.composer(look, cx));
            return field.map(IntoElement::into_any_element);
        }
        if swarm.lost() {
            let rest = match swarm.part() {
                Some(_) => " The program behind this swarm quit. Stop and close it from All.",
                None => " The program behind this swarm quit. Stop it, then close it.",
            };
            let lost = self.alert("Nobody will be called any more.", rest, ink.red, look);
            return Some(
                lost.debug_selector(|| "swarm-lost".into())
                    .into_any_element(),
            );
        }
        if !swarm.takes_words() {
            let words = match (swarm.grouped(), &swarm.meeting) {
                (true, None) => "The groups are done. Their leads are about to meet.",
                (false, _) if swarm.part() != Some(swarm_groups::TOP) => {
                    "The Lead is writing the final version. It’s too late to add anything."
                }
                _ => "The head lead is writing the final version. It’s too late to add anything.",
            };
            let late = div()
                .debug_selector(|| "swarm-end".into())
                .min_h(ui.px(46.0))
                .flex()
                .items_center()
                .px(ui.px(16.0))
                .py(ui.px(10.0))
                .rounded(ui.px(13.0))
                .bg(ink.text.opacity(0.08))
                .text_size(ui.px(13.0))
                .line_height(ui.px(19.0))
                .text_color(ink.dim)
                .child(div().flex_1().min_w(px(0.0)).child(words));
            return Some(late.into_any_element());
        }
        Some(self.composer(look, cx).into_any_element())
    }

    fn composer(&self, look: &Look, cx: &mut Context<Self>) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        let blank = self.input.read(cx).text().trim().is_empty();
        let ready = !blank && self.sending.is_none();
        let names = self.names(cx).map(|(at, chosen, found)| {
            let found: Vec<String> = found.iter().map(|member| member.id.clone()).collect();
            (at, chosen, found)
        });
        let names = names.map(|(at, chosen, found)| {
            let rows = found.into_iter().enumerate().map(|(n, id)| {
                let selector = id.clone();
                div()
                    .id(SharedString::from(format!("swarm-name-{id}")))
                    .debug_selector(move || format!("swarm-name-{selector}"))
                    .flex()
                    .items_center()
                    .gap(ui.px(9.0))
                    .pl(ui.px(9.0))
                    .pr(ui.px(14.0))
                    .py(ui.px(5.0))
                    .rounded(ui.px(7.0))
                    .text_size(ui.px(13.0))
                    .line_height(ui.px(20.0))
                    .text_color(ink.text)
                    .cursor_pointer()
                    .when(n == chosen, |row| row.bg(ink.text.opacity(0.1)))
                    .hover(|row| row.bg(ink.text.opacity(0.1)))
                    .child(look.icon(&id, 15.0, &self.theme, None))
                    .child(swarm::name(&id).to_owned())
                    // Before the box loses the keyboard to it.
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            window.prevent_default();
                            cx.stop_propagation();
                            this.put_name(at, &id, cx)
                        }),
                    )
            });
            div()
                .id("swarm-names")
                .debug_selector(|| "swarm-names".into())
                .absolute()
                .left(ui.px(-4.0))
                .bottom_full()
                .mb(ui.px(6.0))
                .min_w(ui.px(150.0))
                .max_h(ui.px(260.0))
                .overflow_y_scroll()
                .p(ui.px(5.0))
                .rounded(ui.px(11.0))
                .border_1()
                .border_color(ink.text.opacity(0.14))
                .bg(ink.up)
                .shadow_lg()
                .occlude()
                .children(rows.collect::<Vec<_>>())
        });
        // A press beside its words is for it too, and does not go to an answer begun before.
        let keys = self.input.read(cx).focus_handle(cx);
        let answering = self.asked.read(cx).held(cx).is_some();
        let color = if ready { ink.on } else { ink.dimmer };
        let send = div()
            .id("swarm-send")
            .debug_selector(|| "swarm-send".into())
            .flex_shrink_0()
            .size(ui.px(30.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .map(|send| match ready {
                true => send
                    .bg(ink.accent)
                    .cursor_pointer()
                    .hover(|send| send.opacity(0.9))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.send(cx))),
                false => send.bg(ink.text.opacity(0.08)),
            })
            .child(footer_icon::sized(Icon::ArrowUp, color, ui.scale(16.0)));
        div()
            .relative()
            .children(self.refused.as_ref().map(|why| {
                if self.question {
                    let why = format!(" {why}");
                    let alert = self.alert("They can’t be asked.", &why, ink.red, look);
                    return alert
                        .debug_selector(|| "swarm-refused".into())
                        .mb(ui.px(8.0));
                }
                div()
                    .debug_selector(|| "swarm-refused".into())
                    .px(ui.px(4.0))
                    .pb(ui.px(6.0))
                    .text_size(ui.px(SMALL))
                    .line_height(ui.px(18.0))
                    .text_color(ink.red)
                    .child(format!("Not sent. {why}"))
            }))
            .child(
                div().relative().children(names).child(
                    div()
                        .flex()
                        .items_end()
                        .gap(ui.px(8.0))
                        .min_h(ui.px(44.0))
                        .pl(ui.px(18.0))
                        .pr(ui.px(7.0))
                        .py(ui.px(6.0))
                        .rounded(ui.px(22.0))
                        .border_1()
                        .border_color(ink.text.opacity(0.14))
                        .bg(ink.float)
                        .when(answering, |field| {
                            field.on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                window.prevent_default();
                                window.focus(&keys, cx);
                            })
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .py(ui.px(4.0))
                                .text_size(ui.px(SAID))
                                .line_height(ui.px(TYPED_LINE))
                                .child(
                                    div()
                                        .id("swarm-input")
                                        .debug_selector(|| "swarm-input".into())
                                        .track_scroll(&self.typed)
                                        .max_h(ui.px(TYPED_LINE * TYPED_LINES))
                                        .overflow_y_scroll()
                                        .cursor_text()
                                        .child(self.input.clone()),
                                ),
                        )
                        .child(send),
                ),
            )
    }

    /// The page while there is nothing to show yet, or nothing at all.
    fn nothing(&self, look: &Look, cx: &mut Context<Self>) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        let id = &self.id;
        let (strong, rest) = match &self.facts.trouble {
            None if id.contains('/') => ("Reading the board…".to_owned(), String::new()),
            None => ("Reading the swarm…".to_owned(), String::new()),
            Some(Trouble::Old) => (
                "This ranch has no swarm command yet.".to_owned(),
                "Install a newer ranch, then try again.".to_owned(),
            ),
            Some(Trouble::NoSuch) => (
                format!("ranch has no swarm {id}."),
                "Its record is gone. You can close this tab.".to_owned(),
            ),
            Some(Trouble::Unread(why)) => ("Couldn’t read this swarm.".to_owned(), why.clone()),
        };
        let again = self.facts.trouble.is_some().then(|| {
            button("swarm-again", "Try again", ui, ink)
                .mt(ui.px(12.0))
                .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(SwarmEvent::Again)))
        });
        div()
            .debug_selector(|| "swarm-nothing".into())
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(ui.px(4.0))
            .px(ui.px(40.0))
            .text_center()
            .child(
                div()
                    .text_size(ui.px(16.0))
                    .line_height(ui.px(24.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(ink.bright)
                    .child(strong),
            )
            .child(
                div()
                    .max_w(ui.px(460.0))
                    .text_size(ui.px(13.0))
                    .line_height(ui.px(20.0))
                    .text_color(ink.dim)
                    .child(rest),
            )
            .children(again)
    }

    fn look(&self, cx: &App) -> Look {
        let ui = UiFont::get(cx);
        let family = ui.family.clone();
        Look {
            font: gpui::font(family.unwrap_or_else(|| ".SystemUIFont".into())),
            ink: Ink::of(&self.theme),
            ui,
        }
    }
}

impl Render for SwarmView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = self.look(cx);
        let (ui, ink) = (&look.ui, look.ink);
        // What had the keyboard in here is not there any more; nor is the page that had it, once
        // another part of a split one shows.
        let input = self.input.read(cx).focus_handle(cx);
        if self.part_shown().is_none() && self.asked.read(cx).left(window) {
            // Until the keyboard is somewhere else, or the page is clicked.
            let over = cx.on_blur(&self.focus, window, |this, _, cx| {
                this.resting = None;
                cx.notify();
            });
            self.resting = Some(over);
            window.focus(&self.focus, cx);
        }
        let elsewhere = input.is_focused(window);
        (self.asked).update(cx, |asked, cx| asked.hold(elsewhere, window, cx));
        let keys = self.focus_handle(cx);
        let mut others = self
            .parts
            .values()
            .filter(|part| Some(*part) != self.part_shown());
        let other = others.any(|part| part.read(cx).focused(window, cx))
            || !self.shows_questions() && self.asked.read(cx).focused(window, cx);
        if !keys.is_focused(window)
            && (input.is_focused(window) || self.focus.is_focused(window) || other)
        {
            window.focus(&keys, cx);
        }
        if let Some(part) = self.part_shown() {
            return div().id("swarm").size_full().child(part.clone());
        }
        self.drawn.clear();
        self.written.clear();
        let measured = {
            let (room, this) = (self.room.clone(), cx.weak_entity());
            canvas(
                move |bounds, _, cx| {
                    if room.replace(bounds.size) != bounds.size {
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
        let context = match self.names(cx).is_some() {
            true => format!("{CONTEXT} {NAMES}"),
            false => CONTEXT.to_owned(),
        };
        let page = div()
            .id("swarm")
            .debug_selector(|| "swarm".into())
            .key_context(context.as_str())
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .text_size(ui.px(SAID))
            .text_color(ink.text)
            .capture_action(cx.listener(Self::copy))
            .capture_action(cx.listener(|this, _: &text_input::Up, _, cx| {
                if this.step_name(-1, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &text_input::Down, _, cx| {
                if this.step_name(1, cx) {
                    cx.stop_propagation();
                }
            }))
            .on_action(cx.listener(Self::enter))
            .on_action(cx.listener(Self::tab))
            .on_action(cx.listener(Self::escape))
            // The board's box has the keyboard again once the page is clicked.
            .when(self.resting.is_some(), |page| {
                page.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.resting = None;
                        cx.notify();
                    }),
                )
            })
            .child(measured);
        let Some(swarm) = self.facts.swarm.clone() else {
            return page.child(self.nothing(&look, cx));
        };
        let room = self.room.get();
        let scale = ui.scale(1.0);
        let (wide, tall) = (
            f32::from(room.width) / scale,
            f32::from(room.height) / scale,
        );
        if room.width <= px(0.0) {
            // Measured, it is drawn at once again.
            return page;
        }
        let narrow = self.narrow(cx);
        let shown = self.page();
        let viewport = window.viewport_size();
        // The table or the paper, in the room it has.
        let stage = |this: &mut Self, wide: f32, tall: f32, cx: &mut Context<Self>| {
            if swarm.builds() {
                return this.build(&swarm, wide, viewport, &look, cx);
            }
            let head = this.head(&swarm, &look, cx);
            if shown == Page::Paper {
                let few = swarm.members.len() <= 6 && !swarm.grouped();
                let strip = few.then(|| this.strip(&swarm, &look, cx));
                return div().size_full().flex().flex_col().child(head).child(
                    div()
                        .flex_1()
                        .min_h(px(0.0))
                        .flex()
                        .flex_col()
                        .gap(look.ui.px(12.0))
                        .px(look.ui.px(SIDE))
                        .pt(look.ui.px(18.0))
                        .pb(look.ui.px(if swarm.live() { 28.0 } else { 18.0 }))
                        .children(strip)
                        .child(this.paper(&swarm, &look, cx)),
                );
            }
            let table = match swarm.grouped() {
                true => this.overview(&swarm, (wide, tall), &look, cx),
                false => this.table(&swarm, (wide, tall), &look, cx),
            };
            div()
                .debug_selector(|| "swarm-table".into())
                .relative()
                .size_full()
                .overflow_hidden()
                .child(table)
                .child(div().absolute().top_0().left_0().right_0().child(head))
        };
        // What it takes from the stage, which is drawn that much smaller.
        let barless = swarm.live() || swarm.part().is_some() || swarm.builds();
        let barred = |wide: f32| match (barless, wide < BAR_ROW) {
            (true, _) => 0.0,
            (_, false) => BAR_ROWS.0,
            (_, true) => BAR_ROWS.1,
        };
        let bar = self.bar(&swarm, &look, cx);
        if narrow {
            let over = self.over_board(&swarm, &look, cx);
            // What it takes, as the steps may wrap: the stage is drawn a little small for it.
            let left = (tall - 78.0 - barred(wide)).max(0.0);
            let content = match shown {
                Page::Board => self.board(&swarm, false, &look, cx),
                Page::Paper if swarm.builds() => self.report(&swarm, &look, cx).size_full(),
                _ => stage(self, wide, left, cx),
            };
            return page.child(
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .child(over)
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_h(px(0.0))
                            .overflow_hidden()
                            .child(content),
                    )
                    .children(bar),
            );
        }
        let board = (wide * BOARD).clamp(BOARD_WIDTH.0, BOARD_WIDTH.1);
        let wide = wide - board;
        let stage = stage(self, wide, (tall - barred(wide)).max(0.0), cx);
        page.child(
            div()
                .size_full()
                .flex()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .h_full()
                        .flex()
                        .flex_col()
                        .child(div().relative().flex_1().min_h(px(0.0)).child(stage))
                        .children(bar),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .w(ui.px(board))
                        .h_full()
                        .border_l_1()
                        .border_color(ink.text.opacity(0.08))
                        .child(match swarm.builds() && shown == Page::Paper {
                            true => div()
                                .size_full()
                                .flex()
                                .flex_col()
                                .child(self.over_board(&swarm, &look, cx))
                                .child(self.report(&swarm, &look, cx)),
                            false => self.board(&swarm, true, &look, cx),
                        }),
                ),
        )
    }
}
