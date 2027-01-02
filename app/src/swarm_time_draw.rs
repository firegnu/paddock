//! The timeline of a swarm that writes its task, its parts in a row each, and its board, as the
//! mockup `docs/设计稿/P5-283-圆桌看得出并行和交流/swarm.html` has them (its 甲; DESIGN §13 P5-283).
//! Only where it is known who wrote when ([`Swarm::timed`]); else `swarm_build_draw.rs` draws it as
//! before. What stands for what is in `swarm_time.rs`.
use super::build::NUMBER_SMALL;
use super::*;
use crate::{
    swarm::{LEADER, USER},
    swarm_build::{Job, noted},
    swarm_time::{Arrow, Bar, How, Lane, Timeline, axis},
};
use gpui::{PathBuilder, fill, linear_color_stop, linear_gradient, size};

/// Sizes at the base interface size: the line with the minutes over the lanes, a lane and a bar on
/// it, and the same with more than so many lanes; who it is of, in a narrow stage less; and what is
/// left free at the right.
const AXIS: f32 = 26.0;
const LANE: f32 = 44.0;
const BAR_HIGH: f32 = 24.0;
const MANY: usize = 7;
const LANE_MANY: f32 = 34.0;
const BAR_MANY: f32 = 21.0;
const NAMES: f32 = 126.0;
const NAMES_LESS: f32 = 106.0;
const END: f32 = 16.0;
/// How wide a stage has room for it all.
const ROOMY: f32 = 520.0;
/// The least a bar is wide, and from where on it has its part's title too.
const BAR_LEAST: f32 = 3.0;
const TITLED: f32 = 58.0;
/// A minute's label.
const LABEL: f32 = 64.0;
/// How far apart arrows are at least that would be drawn over each other, how far from its own place
/// one is moved for that at most, and how near one the mouse is on it.
const APART: f32 = 7.0;
const MOVED: f32 = 21.0;
const NEAR: f32 = 6.0;
/// How many of the last messages stand out from those before.
const FRESH: usize = 6;
/// A message's lines before `Show more`.
const SHOWN: usize = 4;
/// A message on the board: what is left free at its sides, the room for who says it, and what is
/// between them and the words; from where on the words are, and all there is beside them, with what
/// the line leaves free.
const SIDE: f32 = 8.0;
const SAYS: f32 = 28.0;
const SAYS_GAP: f32 = 10.0;
const INSET: f32 = SIDE + SAYS + SAYS_GAP;
const BESIDE: f32 = 2.0 * 14.0 + INSET + SIDE;
/// How strongly the one that is lit has the colour of who says it.
const LIT: f32 = 0.17;
/// How long what is being written takes to glow and fade.
const GLOW: Duration = Duration::from_millis(3200);

/// An arrow as painted, from the timeline's top left corner: how far along, where it begins and
/// which way it goes, where each of its heads is, and its colour.
struct Stroke {
    x: f32,
    from: f32,
    to: Vec<f32>,
    color: Hsla,
    thick: f32,
}

/// Where the arrows are along the track: at their time, but next to one they would be drawn over.
fn spread(arrows: &[Arrow], along: impl Fn(f64) -> f32) -> Vec<f32> {
    let mut places: Vec<f32> = Vec::new();
    for (i, arrow) in arrows.iter().enumerate() {
        let own = along(arrow.at);
        let over = (0..i).filter(|j| meet(&arrows[*j], arrow));
        let free = over.map(|j| places[j] + APART).fold(own, f32::max);
        places.push(if free - own > MOVED { own } else { free });
    }
    places
}

/// Whether two arrows at one time would be drawn over each other.
fn meet(a: &Arrow, b: &Arrow) -> bool {
    let ((a_first, a_last), (b_first, b_last)) = (a.lanes(), b.lanes());
    let lone = a_first == a_last || b_first == b_last;
    match lone {
        true => a_first <= b_last && b_first <= a_last,
        false => a_first < b_last && b_first < a_last,
    }
}

/// Which of `bars` are beside each other because they are at one time: a row for each, and how many
/// rows there are.
fn rows(bars: &[Bar]) -> (Vec<usize>, usize) {
    let mut ends: Vec<f64> = Vec::new();
    let mut order: Vec<usize> = (0..bars.len()).collect();
    order.sort_by(|a, b| bars[*a].from.total_cmp(&bars[*b].from));
    let mut rows = vec![0; bars.len()];
    for at in order {
        let bar = bars[at];
        let free = ends.iter().position(|end| *end <= bar.from);
        let row = free.unwrap_or(ends.len());
        match ends.get_mut(row) {
            Some(end) => *end = bar.to,
            None => ends.push(bar.to),
        }
        rows[at] = row;
    }
    (rows, ends.len().max(1))
}

/// How one who speaks or is spoken to is called.
fn called(id: &str) -> &str {
    match id {
        USER => "You",
        _ => swarm::name(id),
    }
}

/// An arrow as on the timeline, lying, between who says something and whom it is to.
fn arrow(color: Hsla, ui: &UiFont) -> Div {
    let head = canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let mut head = PathBuilder::fill();
            head.move_to(bounds.origin);
            head.line_to(point(bounds.right(), bounds.center().y));
            head.line_to(bounds.bottom_left());
            head.close();
            if let Ok(head) = head.build() {
                window.paint_path(head, color);
            }
        },
    );
    div()
        .flex_shrink_0()
        .flex()
        .items_center()
        .child(
            div()
                .size(ui.px(7.5))
                .rounded_full()
                .border(ui.px(1.7))
                .border_color(color),
        )
        .child(div().w(ui.px(11.0)).h(ui.px(1.6)).bg(color))
        .child(head.w(ui.px(7.0)).h(ui.px(9.0)))
}

/// How wide a part's number is in a bar.
fn digits(n: usize) -> f32 {
    n.to_string().len() as f32 * 7.5
}

impl SwarmView {
    /// The colour of who speaks: an agent's is its kind's, and the lead has one of its own.
    fn speaks(&self, swarm: &Swarm, id: &str, ink: Ink) -> Hsla {
        if id == LEADER {
            return self.lead_color(ink);
        }
        if id == USER || swarm.member(id).is_none() {
            return ink.bright;
        }
        self.seen(card::brand(swarm::kind(id)).color, ink)
    }

    fn lead_color(&self, ink: Ink) -> Hsla {
        self.seen(|theme| theme.agents_purple, ink)
    }

    /// The theme's colour, moved as far as it has to be to be told from the ground.
    fn seen(&self, color: Pick, ink: Ink) -> Hsla {
        let color = palette::legible(self.theme.fg(color), rgb(ink.ground), 3.0);
        hsla(color, 1.0)
    }

    /// Who wrote what at the same time, and who said something to whom meanwhile.
    pub(super) fn timeline(
        &self,
        swarm: &Swarm,
        wide: f32,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        let line = swarm.timeline(self.facts.now);
        let names = if wide < ROOMY { NAMES_LESS } else { NAMES };
        let track = (wide - 2.0 - names - END).max(60.0);
        let many = line.lanes.len() > MANY;
        let (lane_high, bar_high) = match many {
            true => (LANE_MANY, BAR_MANY),
            false => (LANE, BAR_HIGH),
        };
        let (long, step) = axis(line.length, (track / LABEL) as usize);
        let along = |at: f64| names + (at / long) as f32 * track;
        let middle = |lane: usize| AXIS + (lane as f32 + 0.5) * lane_high;
        let bottom = AXIS + line.lanes.len() as f32 * lane_high;

        let ticks = (1..)
            .map(|n| n as f64 * step)
            .take_while(|at| *at < long - 1.0);
        let ticks: Vec<_> = ticks
            .flat_map(|at| {
                let rule = div()
                    .absolute()
                    .left(ui.px(along(at)))
                    .top(ui.px(AXIS - 2.0))
                    .h(ui.px(bottom - AXIS + 2.0))
                    .w(px(1.0))
                    .bg(ink.text.opacity(0.1));
                let label = div()
                    .absolute()
                    .left(ui.px(along(at) - LABEL / 2.0))
                    .top(ui.px(6.0))
                    .w(ui.px(LABEL))
                    .flex()
                    .justify_center()
                    .text_size(ui.px(11.0))
                    .line_height(ui.px(15.0))
                    .text_color(ink.dimmer)
                    .whitespace_nowrap()
                    .child(format!("{} min", (at / 60.0).round()));
                [rule, label]
            })
            .collect();
        let lanes: Vec<_> = (line.lanes.iter().enumerate())
            .map(|(i, lane)| {
                let top = middle(i);
                let free = div()
                    .absolute()
                    .left(ui.px(names))
                    .top(ui.px(top))
                    .w(ui.px(track))
                    .border_t_1()
                    .border_dashed()
                    .border_color(ink.text.opacity(0.14));
                let who = div()
                    .absolute()
                    .left(ui.px(5.0))
                    .top(ui.px(top - lane_high / 2.0 + 1.0))
                    .h(ui.px(lane_high - 2.0))
                    .w(ui.px(names - 11.0))
                    .flex()
                    .items_center()
                    .child(self.who(swarm, lane, look, cx));
                div().child(free).child(who)
            })
            .collect();
        let mut bars = Vec::new();
        for (i, lane) in line.lanes.iter().enumerate() {
            let (rows, count) = match i {
                0 => rows(&lane.bars),
                _ => (vec![0; lane.bars.len()], 1),
            };
            for (bar, row) in lane.bars.iter().zip(rows) {
                // Two that follow each other do not touch.
                let broad = (along(bar.to) - along(bar.from) - 2.0).max(BAR_LEAST);
                let high = match (i, count) {
                    (0, 1) => 15.0,
                    (0, count) => ((bar_high + 2.0) / count as f32 - 2.0).max(3.0),
                    _ => bar_high,
                };
                let all = count as f32 * (high + 2.0) - 2.0;
                let top = middle(i) - all / 2.0 + row as f32 * (high + 2.0);
                let what = match i {
                    0 => self.check_bar(swarm, &line, bar, (broad, high), look),
                    _ => self.wrote_bar(swarm, &line, bar, broad, look, cx),
                };
                bars.push(
                    what.absolute()
                        .left(ui.px(along(bar.from)))
                        .top(ui.px(top))
                        .w(ui.px(broad))
                        .h(ui.px(high)),
                );
            }
        }
        let now = swarm.live().then(|| {
            div()
                .absolute()
                .left(ui.px(along(line.length)))
                .top(ui.px(AXIS - 6.0))
                .h(ui.px(bottom - AXIS + 6.0))
                .w(px(1.5))
                .bg(ink.accent.opacity(0.75))
        });

        let places = spread(&line.arrows, along);
        // From beside a bar to beside another.
        let clear = bar_high / 2.0 + 1.0;
        let lit = (self.desk.lit).filter(|n| line.arrows.iter().any(|arrow| arrow.n == *n));
        let old = line.arrows.len().saturating_sub(FRESH);
        let mut strokes = Vec::new();
        let mut hits = Vec::new();
        for (i, arrow) in line.arrows.iter().enumerate() {
            let (x, y) = (places[i], middle(arrow.from));
            let own = lit == Some(arrow.n);
            let strong = match lit {
                Some(_) if own => 1.0,
                Some(_) => 0.16,
                None if i < old => 0.3,
                None => 0.8,
            };
            let of = &line.lanes[arrow.from].id;
            let to = arrow.to.iter().map(|lane| {
                let way = (middle(*lane) - y).signum();
                middle(*lane) - way * clear
            });
            let to: Vec<f32> = to.collect();
            let ends = to.iter().copied().chain([match to.first() {
                Some(to) => y + (to - y).signum() * clear,
                None => y + clear,
            }]);
            let (top, low) = ends.fold((f32::MAX, f32::MIN), |(top, low), end| {
                (top.min(end), low.max(end))
            });
            strokes.push((
                own,
                Stroke {
                    x,
                    from: y,
                    to,
                    color: self.speaks(swarm, of, ink).opacity(strong),
                    thick: if own { 2.6 } else { 1.6 },
                },
            ));
            // Halfway to the next one it would be drawn over, either side.
            let others = line.arrows.iter().zip(&places).enumerate();
            let (mut left, mut right) = (x - NEAR, x + NEAR);
            for (_, (_, other)) in others.filter(|(j, (other, _))| *j != i && meet(other, arrow)) {
                match *other < x {
                    true => left = left.max((x + other) / 2.0),
                    false => right = right.min((x + other) / 2.0),
                }
            }
            hits.push(
                self.arrow_hit(swarm, arrow, own, look, cx)
                    .left(ui.px(left))
                    .top(ui.px(top - 5.0))
                    .w(ui.px((right - left).max(2.0)))
                    .h(ui.px(low - top + 10.0)),
            );
        }
        strokes.sort_by_key(|(own, _)| *own);
        let (unit, ground) = (ui.scale(1.0), ink.ground);
        let arrows = canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                for (_, stroke) in &strokes {
                    paint(stroke, clear, ground, bounds.origin, unit, window);
                }
            },
        );
        div()
            .debug_selector(|| "swarm-timeline".into())
            .flex_shrink_0()
            .mt(ui.px(8.0))
            .mb(ui.px(10.0))
            .rounded(ui.px(12.0))
            .border_1()
            .border_color(ink.text.opacity(0.12))
            .child(
                div()
                    .id("swarm-lanes")
                    .relative()
                    .h(ui.px(bottom))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.light(None, cx)))
                    .children(ticks)
                    .children(lanes)
                    .children(bars)
                    .children(now)
                    .child(arrows.absolute().top_0().left_0().size_full())
                    .children(hits),
            )
            .child(self.legend(&line, look))
    }

    /// Whose lane it is and what they are at; a click opens their window.
    fn who(
        &self,
        swarm: &Swarm,
        lane: &Lane,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (ui, ink) = (&look.ui, look.ink);
        let member = swarm.member(&lane.id);
        let (words, tone) = member.map_or((String::new(), Tone::Plain), |one| swarm.at(one));
        let waits = tone == Tone::Wait;
        let left = swarm.live() && member.is_some_and(|member| !member.here());
        let free =
            swarm.live() && member.is_some_and(|member| !member.leader() && member.job.is_none());
        let color = (lane.talks || lane.id == LEADER).then(|| self.speaks(swarm, &lane.id, ink));
        let id = format!("swarm-who-{}", lane.id);
        let of = id.clone();
        let tip = member.map(|member| match words.is_empty() {
            true => swarm.about(member),
            false => format!("{}\n{words}", swarm.about(member)),
        });
        let tip = Tip::new(
            tip.unwrap_or_else(|| called(&lane.id).to_owned()),
            &self.theme,
            ui,
        );
        let open = member.filter(|member| Self::there(swarm, member));
        let open = open.map(|member| member.agent.clone());
        let line = || div().overflow_hidden().whitespace_nowrap().text_ellipsis();
        div()
            .id(SharedString::from(id))
            .debug_selector(move || of)
            .max_w_full()
            .flex()
            .items_center()
            .gap(ui.px(7.0))
            .px(ui.px(6.0))
            .py(ui.px(1.0))
            .rounded(ui.px(8.0))
            .border_1()
            .map(|who| match waits {
                true => who
                    .border_color(ink.yellow.opacity(0.8))
                    .bg(ink.yellow.opacity(0.13)),
                false => who.border_color(ink.text.opacity(0.0)),
            })
            .when(free || left, |who| who.opacity(0.62))
            .tooltip(move |_, cx| cx.new(|_| tip.clone()).into())
            .when_some(open, |who, agent| {
                who.cursor_pointer()
                    .hover(|who| who.bg(ink.text.opacity(0.1)))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        cx.stop_propagation();
                        this.open(&agent, cx)
                    }))
            })
            .child(look.icon(&lane.id, 15.0, &self.theme, color))
            .child(
                div()
                    .min_w(px(0.0))
                    .child(
                        line()
                            .text_size(ui.px(13.0))
                            .line_height(ui.px(16.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(ink.bright)
                            .child(called(&lane.id).to_owned()),
                    )
                    .when(!words.is_empty(), |who| {
                        who.child(
                            line()
                                .text_size(ui.px(11.0))
                                .line_height(ui.px(13.0))
                                .text_color(toned(tone, ink))
                                .child(words),
                        )
                    }),
            )
    }

    /// When something on the timeline was, by the clock.
    fn hours(line: &Timeline, bar: &Bar) -> String {
        let (from, to) = (line.from + bar.from, line.from + bar.to);
        format!("{}–{}", clock(from), clock(to))
    }

    /// A time somebody wrote a part: its number and its title as far as there is room. A click
    /// chooses its row.
    fn wrote_bar(
        &self,
        swarm: &Swarm,
        line: &Timeline,
        bar: &Bar,
        broad: f32,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (ui, ink) = (&look.ui, look.ink);
        let (n, run) = (bar.part, bar.run);
        let job = swarm.job(n);
        let title = job.map_or("", |job| job.title.as_str());
        let writes = bar.how == How::Writing;
        let held = writes && job.is_some_and(|job| swarm.held(job));
        let tone = job.filter(|_| writes).map(|job| swarm.stands(job).1);
        let solid = |color: Hsla, share: f32| ink.ground.blend(color.opacity(share));
        let (ground, edge, color) = match (bar.how, tone) {
            (_, Some(Tone::Wait)) => (solid(ink.yellow, 0.3), ink.yellow, ink.bright),
            (_, Some(Tone::Bad)) => (solid(ink.red, 0.3), ink.red.opacity(0.7), ink.bright),
            // It wrote before, and for how long it waits is not known: only that it does now.
            (How::Writing, _) if held => (solid(ink.blue, 0.14), ink.blue.opacity(0.6), ink.text),
            (How::Writing, _) => (solid(ink.blue, 0.5), ink.blue.opacity(0.0), ink.bright),
            (How::Sent, _) => (solid(ink.text, 0.24), ink.text.opacity(0.0), ink.bright),
            (How::Taken, _) => (solid(ink.green, 0.3), ink.green.opacity(0.0), ink.bright),
            (How::Ended, _) => (solid(ink.text, 0.05), ink.text.opacity(0.28), ink.dim),
        };
        let how = match job.and_then(|job| job.runs().get(run)?.result.as_deref()) {
            Some("collected") => "Done",
            Some("returned") => "Sent back",
            Some("conflict") => "Did not merge, sent back",
            Some("dropped") => "Dropped",
            Some("left") => "Left before it was done",
            Some("stopped") => "Stopped before it was done",
            Some(other) => other,
            None if bar.how == How::Sent => "Handed in",
            None if held => "Waiting",
            None if writes => "Writing",
            None => "Ended",
        };
        let who = job.and_then(|job| job.runs().get(run));
        let who = who.map_or("", |run| swarm::name(&run.member));
        let hours = Self::hours(line, bar);
        let tip = Tip::new(
            format!("{n} {title}\n{who} · {hours} · {how}"),
            &self.theme,
            ui,
        );
        let chosen = self.desk.open == Some(n);
        let titled = broad >= TITLED;
        let glow = (writes && !held && swarm.live() && broad > 30.0).then(|| {
            let light = ink.bright.opacity(0.26);
            let light = div()
                .absolute()
                .right_0()
                .top_0()
                .bottom_0()
                .w(ui.px(26.0))
                .bg(linear_gradient(
                    90.0,
                    linear_color_stop(light.opacity(0.0), 0.0),
                    linear_color_stop(light, 1.0),
                ));
            match crate::reduce_motion::on() {
                true => light.into_any_element(),
                false => light
                    .with_animation(
                        SharedString::from(format!("swarm-glow-{n}-{run}")),
                        Animation::new(GLOW).repeat_synced().with_max_fps(20.0),
                        |light, t| light.opacity(0.15 + 0.85 * (1.0 - (2.0 * t - 1.0).abs())),
                    )
                    .into_any_element(),
            }
        });
        div()
            .id(SharedString::from(format!("swarm-bar-{n}-{run}")))
            .debug_selector(move || format!("swarm-bar-{n}-{run}"))
            .overflow_hidden()
            .flex()
            .items_center()
            .gap(ui.px(6.0))
            .rounded(ui.px(f32::min(6.0, broad / 2.0)))
            .bg(ground)
            .border_1()
            .border_color(edge)
            .when(chosen, |bar| bar.border_2().border_color(ink.accent))
            .text_size(ui.px(12.0))
            .line_height(ui.px(16.0))
            .text_color(color)
            .whitespace_nowrap()
            .cursor_pointer()
            .hover(|bar| bar.opacity(0.85))
            .tooltip(move |_, cx| cx.new(|_| tip.clone()).into())
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.choose(n, cx)
            }))
            .children(glow)
            .map(|bar| match titled {
                true => bar.px(ui.px(7.0)),
                false => bar.justify_center(),
            })
            .when(broad >= digits(n) + 7.0, |bar| {
                bar.child(
                    div()
                        .flex_shrink_0()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(n.to_string()),
                )
            })
            .when(titled, |bar| {
                bar.child(div().min_w(px(0.0)).text_ellipsis().child(title.to_owned()))
            })
    }

    /// A time the lead had a part before them, or all of it at the end.
    fn check_bar(
        &self,
        swarm: &Swarm,
        line: &Timeline,
        bar: &Bar,
        (broad, high): (f32, f32),
        look: &Look,
    ) -> Stateful<Div> {
        let (ui, ink) = (&look.ui, look.ink);
        let n = bar.part;
        let hours = Self::hours(line, bar);
        let words = match swarm.job(n) {
            Some(job) => format!("Lead checking {n} {}\n{hours}", job.title),
            None => format!("Lead checking it all\n{hours}"),
        };
        let tip = Tip::new(words, &self.theme, ui);
        let ground = ink.ground.blend(self.lead_color(ink).opacity(0.6));
        div()
            .id(SharedString::from(format!("swarm-check-{n}-{}", bar.run)))
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .rounded(ui.px(f32::min(4.0, broad / 2.0)))
            .bg(ground)
            .text_size(ui.px(10.5))
            .line_height(ui.px(high))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(on(ground, ink))
            .tooltip(move |_, cx| cx.new(|_| tip.clone()).into())
            .when(n > 0 && broad >= digits(n) + 3.0 && high >= 11.0, |bar| {
                bar.child(n.to_string())
            })
    }

    /// What the mouse finds of an arrow: a click goes to its message.
    fn arrow_hit(
        &self,
        swarm: &Swarm,
        arrow: &Arrow,
        lit: bool,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let n = arrow.n;
        let message = swarm.messages.iter().find(|message| message.n == n);
        let tip = message.map(|message| {
            let text = message.text.trim();
            let some: String = text.chars().take(70).collect();
            let more = if some.len() < text.len() { "…" } else { "" };
            let whom: Vec<_> = swarm.whom(message).into_iter().map(called).collect();
            let to = match whom.is_empty() {
                true => String::new(),
                false => format!(" → {}", whom.join(", ")),
            };
            let (from, time) = (called(&message.from), clock(message.at));
            format!("{from}{to} · {time}\n{some}{more}")
        });
        let tip = Tip::new(tip.unwrap_or_default(), &self.theme, &look.ui);
        div()
            .id(("swarm-arrow", n))
            .debug_selector(move || format!("swarm-arrow-{n}"))
            .absolute()
            .block_mouse_except_scroll()
            .cursor_pointer()
            .tooltip(move |_, cx| cx.new(|_| tip.clone()).into())
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                match lit {
                    true => this.light(None, cx),
                    false => this.jump(n, cx),
                }
            }))
    }

    /// What the colours mean, of those there are.
    fn legend(&self, line: &Timeline, look: &Look) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        let solid = |color: Hsla, share: f32| ink.ground.blend(color.opacity(share));
        let ended = (line.lanes.iter().skip(1))
            .any(|lane| lane.bars.iter().any(|bar| bar.how == How::Ended));
        let mark = |ground: Hsla, edge: Hsla, words: &str| {
            div()
                .flex()
                .items_center()
                .gap(ui.px(5.0))
                .child(
                    div()
                        .w(ui.px(16.0))
                        .h(ui.px(8.0))
                        .rounded(ui.px(3.0))
                        .bg(ground)
                        .border_1()
                        .border_color(edge),
                )
                .child(words.to_owned())
        };
        let none = ink.text.opacity(0.0);
        div()
            .flex()
            .flex_wrap()
            .gap_x(ui.px(14.0))
            .gap_y(ui.px(2.0))
            .px(ui.px(12.0))
            .pt(ui.px(6.0))
            .pb(ui.px(8.0))
            .text_size(ui.px(11.5))
            .line_height(ui.px(16.0))
            .text_color(ink.dim)
            .child(mark(solid(ink.blue, 0.5), none, "Writing"))
            .child(mark(solid(ink.text, 0.24), none, "Handed in"))
            .child(mark(solid(ink.green, 0.3), none, "Done"))
            .when(ended, |legend| {
                let edge = ink.text.opacity(0.28);
                legend.child(mark(solid(ink.text, 0.05), edge, "Sent back or left"))
            })
            .child(mark(
                solid(self.lead_color(ink), 0.6),
                none,
                "Lead checking",
            ))
            .when(!line.arrows.is_empty(), |legend| {
                legend.child("○→ A message, in its sender’s color")
            })
    }

    /// Chooses the part `n` by its bar, and has its row in sight.
    fn choose(&mut self, n: usize, cx: &mut Context<Self>) {
        self.unfold(n, cx);
        let jobs = self.swarm().map(|swarm| swarm.jobs.iter());
        let row = jobs.and_then(|mut jobs| jobs.position(|job| job.n == n));
        if let Some(row) = row.filter(|_| self.desk.open == Some(n)) {
            // After how far it is, and the timeline.
            self.desk.rows.scroll_to_item(row + 2);
        }
    }

    /// One part in a line: its number, what it is, who does it, how far that is and for how long it
    /// was written; open, all there is.
    pub(super) fn job_row(
        &self,
        swarm: &Swarm,
        job: &Job,
        wide: f32,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (ui, ink) = (&look.ui, look.ink);
        let n = job.n;
        let (words, tone) = swarm.stands(job);
        let open = self.desk.open == Some(n);
        let roomy = wide >= ROOMY;
        let writes = job.state == "working" && tone == Tone::Work && swarm.live();
        let small = || {
            div()
                .flex_shrink_0()
                .text_size(ui.px(SMALL))
                .whitespace_nowrap()
        };
        let later = (job.later() && roomy).then(|| {
            small()
                .text_size(ui.px(TINY))
                .font_weight(FontWeight::MEDIUM)
                .text_color(ink.accent)
                .child("added later")
        });
        let title = div()
            // Not clipped: after Chinese its … is wider than GPUI makes room for.
            .min_w(px(0.0))
            .whitespace_nowrap()
            .text_ellipsis()
            .text_size(ui.px(14.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(if job.dropped() { ink.dim } else { ink.bright })
            .when(job.dropped(), |title| title.line_through())
            .child(job.title.clone());
        let who = small()
            .flex()
            .items_center()
            .gap(ui.px(6.0))
            .text_color(ink.text)
            .when(roomy, |who| who.w(ui.px(86.0)))
            .children(job.member.as_deref().map(|id| {
                div()
                    .flex()
                    .items_center()
                    .gap(ui.px(6.0))
                    .child(look.icon(id, 13.0, &self.theme, None))
                    .when(roomy, |who| who.child(swarm::name(id).to_owned()))
            }));
        let says = small()
            .flex()
            .items_center()
            .justify_end()
            .gap(ui.px(6.0))
            .when(roomy, |says| says.min_w(ui.px(120.0)))
            .font_weight(FontWeight::MEDIUM)
            .text_color(toned(tone, ink))
            .when(writes && roomy, |says| {
                says.child(horse(format!("swarm-writes-{n}"), ink.blue, ink.ground, ui))
            })
            .child(words);
        let wrote = job.wrote(swarm.till(self.facts.now));
        let wrote = wrote.map(|wrote| format!("{}m", ((wrote / 60.0).round() as u64).max(1)));
        let time = small()
            .w(ui.px(32.0))
            .flex()
            .justify_end()
            .text_color(ink.dim)
            .children(wrote);
        let arrow = if open { Icon::Up } else { Icon::Down };
        let note = self.part_note(swarm, job, open, look);
        let inset = NUMBER_SMALL + 10.0;
        div()
            .id(("swarm-part", n))
            .debug_selector(move || format!("swarm-part-{n}"))
            .flex_shrink_0()
            .px(ui.px(10.0))
            .py(ui.px(6.0))
            .rounded(ui.px(9.0))
            .border_1()
            .border_color(match tone {
                Tone::Wait => ink.yellow.opacity(0.8),
                Tone::Bad => ink.red.opacity(0.5),
                _ => ink.text.opacity(0.0),
            })
            .when(tone == Tone::Wait, |row| row.bg(ink.yellow.opacity(0.1)))
            .when(open, |row| row.bg(ink.text.opacity(0.06)))
            .when(job.dropped(), |row| row.opacity(0.7))
            .cursor_pointer()
            .hover(|row| row.bg(ink.text.opacity(0.06)))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.unfold(n, cx)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(ui.px(10.0))
                    .line_height(ui.px(NUMBER_SMALL))
                    .child(self.part_number(job, tone, NUMBER_SMALL, look))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .pr(ui.px(6.0))
                            .flex()
                            .items_center()
                            .gap(ui.px(8.0))
                            .child(title)
                            .children(later),
                    )
                    .child(who)
                    .child(says)
                    .child(time)
                    .child(footer_icon::sized(arrow, ink.dimmer, ui.scale(13.0))),
            )
            .children(note.map(|note| note.mt(ui.px(1.0)).ml(ui.px(inset))))
            .when(open, |row| {
                row.child(
                    self.part_more(swarm, job, look, cx)
                        .ml(ui.px(inset))
                        .mb(ui.px(4.0)),
                )
            })
    }

    /// A line of its board: what was said, by whom and to whom, or in small what was done.
    pub(super) fn timed_line(
        &self,
        swarm: &Swarm,
        line: Line,
        at: usize,
        look: &Look,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let ink = look.ink;
        let place = match line {
            Line::Done(job, run) => {
                let job = swarm.jobs.get(job)?;
                let run = job.runs().get(run)?;
                let (n, who) = (job.n, swarm::name(&run.member));
                let (icon, words) = match run.result.as_deref() {
                    Some("collected") => (
                        footer_icon::sized(Icon::Check, ink.green, look.ui.scale(12.0)),
                        format!("Lead took in {n} from {who}"),
                    ),
                    how => (
                        footer_icon::sized(Icon::Back, ink.dim, look.ui.scale(12.0)),
                        match how {
                            Some("conflict") => format!("{n} did not merge, back to {who}"),
                            _ => format!("Lead sent {n} back to {who}"),
                        },
                    ),
                };
                let icon = div().flex_shrink_0().mt(look.ui.px(3.0)).child(icon);
                let line = self.done_line(run.ended_at?, look).child(icon);
                let line = line.debug_selector(move || format!("swarm-done-{n}"));
                return Some(line.child(words).into_any_element());
            }
            Line::Said(place) => place,
        };
        let message = swarm.messages.get(place)?;
        let n = message.n;
        if !noted(message) {
            let said = self.timed_message(swarm, message, (place, at), look, window, cx);
            return Some(said.into_any_element());
        }
        let line = self
            .done_line(message.at, look)
            .rounded(look.ui.px(9.0))
            .when(self.desk.lit == Some(n), |line| {
                line.bg(self.speaks(swarm, &message.from, ink).opacity(LIT))
            })
            .debug_selector(move || format!("swarm-message-{n}"));
        if !swarm_build::starts(message) {
            let words = message.text.trim().to_owned();
            let words = div().flex_1().min_w(px(0.0)).child(words);
            return Some(line.child(words).into_any_element());
        }
        // The plan is long, and was read before it was started.
        let whole = self.desk.whole.contains(&n);
        let line = line
            .child(div().flex_1().child("You started the plan"))
            .child(self.more((n, at), ["Show plan", "Hide plan"], look, cx));
        let words = whole.then(|| {
            let words = self.said(message, place, (13.0, ink.dim), look);
            let words = self.drawn.words(&n.to_string(), 0, words);
            div()
                .pl(look.ui.px(INSET))
                .pr(look.ui.px(SIDE))
                .pb(look.ui.px(8.0))
                .child(words)
        });
        Some(div().child(line).children(words).into_any_element())
    }

    /// Something that was done, in small, with when it was, from where the words of a message are.
    fn done_line(&self, at: f64, look: &Look) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        div()
            .flex()
            .items_start()
            .gap(ui.px(8.0))
            .pl(ui.px(INSET))
            .pr(ui.px(SIDE))
            .py(ui.px(4.0))
            .text_size(ui.px(SMALL))
            .line_height(ui.px(18.0))
            .text_color(ink.dim)
            .child(
                div()
                    .flex_shrink_0()
                    .w(ui.px(36.0))
                    .text_color(ink.dimmer)
                    .child(clock(at)),
            )
    }

    /// What shows all of a message, or only its beginning again.
    fn more(
        &self,
        (n, at): (usize, usize),
        [more, less]: [&'static str; 2],
        look: &Look,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (ui, ink) = (&look.ui, look.ink);
        let whole = self.desk.whole.contains(&n);
        div()
            .id(("swarm-more", n))
            .debug_selector(move || format!("swarm-more-{n}"))
            .flex_shrink_0()
            .text_size(ui.px(SMALL))
            .line_height(ui.px(18.0))
            .text_color(ink.accent)
            .cursor_pointer()
            .hover(|link| link.underline())
            // Neither selects nor is a click on the message.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.open_words(n, at, cx)
            }))
            .child(if whole { less } else { more })
    }

    /// Who says something, large at its left: their icon, or a round with their first letter for
    /// one without.
    fn portrait(&self, id: &str, color: Hsla, look: &Look) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        let face = match kind_icon::of(swarm::kind(id)) {
            Some(_) => look.icon(id, FACE, &self.theme, Some(color)),
            None => div()
                .size(ui.px(23.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(color)
                .text_size(ui.px(12.0))
                .line_height(ui.px(14.0))
                .font_weight(FontWeight::BOLD)
                .text_color(on(color, ink))
                .children(
                    called(id)
                        .chars()
                        .next()
                        .map(|c| c.to_uppercase().to_string()),
                )
                .into_any_element(),
        };
        div()
            .flex_shrink_0()
            .size(ui.px(SAYS))
            .flex()
            .items_center()
            .justify_center()
            .child(face)
    }

    /// A message: who said it to whom, and the first of its lines. A click lights its arrow.
    fn timed_message(
        &self,
        swarm: &Swarm,
        message: &Message,
        (place, at): (usize, usize),
        look: &Look,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (ui, ink) = (&look.ui, look.ink);
        let n = message.n;
        let color = self.speaks(swarm, &message.from, ink);
        let words = self.said(message, place, (13.5, ink.text), look);
        let long = words.count(self.words_wide(ui, cx), window) > SHOWN;
        let whole = self.desk.whole.contains(&n);
        let words = match long && !whole {
            true => words.most(SHOWN),
            false => words,
        };
        let words = self.drawn.words(&n.to_string(), 0, words);
        let whom: Vec<_> = swarm.whom(message).into_iter().map(called).collect();
        let heads = div()
            .flex_1()
            .min_w(px(0.0))
            .flex()
            .items_start()
            .gap(ui.px(6.0))
            .text_size(ui.px(13.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(ink.bright)
            .child(
                div()
                    .flex_shrink_0()
                    .child(called(&message.from).to_owned()),
            )
            .when(!whom.is_empty(), |heads| {
                let whom = div()
                    .min_w(px(0.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(ink.dim)
                    .child(whom.join(", "));
                heads.child(arrow(color, ui).h(ui.px(20.0))).child(whom)
            });
        let lit = self.desk.lit == Some(n);
        div()
            .id(("swarm-said", n))
            .debug_selector(move || format!("swarm-message-{n}"))
            .my(ui.px(2.0))
            .px(ui.px(SIDE))
            .py(ui.px(9.0))
            .rounded(ui.px(10.0))
            .flex()
            .items_start()
            .gap(ui.px(SAYS_GAP))
            .map(|said| match lit {
                true => said.bg(color.opacity(LIT)),
                false => said.hover(|said| said.bg(ink.text.opacity(0.05))),
            })
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                // Words that were selected, or a number that leads elsewhere, are no click on it.
                if this.selection.is_empty() && this.pressed.is_none() {
                    let lit = this.desk.lit == Some(n);
                    this.light((!lit).then_some(n), cx);
                }
            }))
            .child(self.portrait(&message.from, color, look))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .gap(ui.px(8.0))
                            .mb(ui.px(2.0))
                            .line_height(ui.px(20.0))
                            .child(heads)
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(ui.px(TINY))
                                    .text_color(ink.dimmer)
                                    .child(format!("#{n} {}", clock(message.at))),
                            ),
                    )
                    .child(words)
                    .when(long, |said| {
                        let more = self.more((n, at), ["Show more", "Show less"], look, cx);
                        said.child(div().flex().child(more.mt(ui.px(2.0))))
                    }),
            )
    }

    /// How wide a message's words are on the board.
    fn words_wide(&self, ui: &UiFont, cx: &App) -> Pixels {
        let room = self.room.get().width;
        let board = match self.narrow(cx) {
            true => room,
            false => {
                let wide = f32::from(room) / ui.scale(1.0);
                // And the line at its left.
                ui.px((wide * BOARD).clamp(BOARD_WIDTH.0, BOARD_WIDTH.1)) - px(1.0)
            }
        };
        board - ui.px(BESIDE)
    }
}

/// Paints an arrow: a ring where it begins, a head at each it is to, a line between; with nobody
/// named only the ring.
fn paint(
    stroke: &Stroke,
    clear: f32,
    ground: Hsla,
    origin: gpui::Point<Pixels>,
    unit: f32,
    window: &mut Window,
) {
    let place = |x: f32, y: f32| origin + point(px(x * unit), px(y * unit));
    let color = ground.blend(stroke.color);
    let disc = |y: f32, reach: f32, color: Hsla, window: &mut Window| {
        let bounds = Bounds::new(
            place(stroke.x - reach, y - reach),
            size(px(2.0 * reach * unit), px(2.0 * reach * unit)),
        );
        window.paint_quad(fill(bounds, color).corner_radii(px(reach * unit)));
    };
    let mut begins: Vec<f32> = Vec::new();
    for to in &stroke.to {
        let way = (to - stroke.from).signum();
        let from = stroke.from + way * clear;
        let end = to - way * 5.0;
        let (top, low) = (from.min(end), from.max(end));
        let bounds = Bounds::new(
            place(stroke.x - stroke.thick / 2.0, top),
            size(px(stroke.thick * unit), px((low - top) * unit)),
        );
        window.paint_quad(fill(bounds, stroke.color));
        let mut head = PathBuilder::fill();
        head.move_to(place(stroke.x, *to));
        head.line_to(place(stroke.x - 4.5, to - way * 7.0));
        head.line_to(place(stroke.x + 4.5, to - way * 7.0));
        head.close();
        if let Ok(head) = head.build() {
            window.paint_path(head, color);
        }
        if !begins.contains(&from) {
            begins.push(from);
        }
    }
    if begins.is_empty() {
        begins.push(stroke.from + clear);
    }
    for from in begins {
        disc(from, 4.0, color, window);
        disc(from, 2.2, ground, window);
    }
}
