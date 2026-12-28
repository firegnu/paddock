//! The left sidebar's activity at its foot (DESIGN §13 P5-32, P5-243): each day's commits
//! (`activity.rs`) as three ridges one behind another, from the first day shown at the left edge to
//! today, a bright dot, at the right; the nearest over the fewest days, the brightest, and each
//! further one over more, flatter and fainter. It has no edge and no ground: the ridges run from
//! edge to edge and fade out behind the footer. High, how many commits in how many weeks stand over
//! them; low, one line does. It is low while the list above leaves no room for it high, or once
//! folded by a click on its words. A hovered day has a faint upright line, and says its commits in
//! place of the total, or on a small card while it is low. The first time it shows the ridges rise
//! from flat ground; with the system's Reduce Motion on, nothing moves.
use crate::{
    activity::{self, Ask, Counts, Day, Poller},
    fonts::UiFont,
    motion, popover, reduce_motion,
    theme::Theme,
    view::{hsla, tween::Tween},
};
use gpui::{
    Anchor, Animation, AnimationExt, Background, ClickEvent, Context, Div, EventEmitter, Font,
    FontWeight, Hsla, IntoElement, MouseMoveEvent, Path, PathBuilder, Pixels, Point, Render,
    Stateful, Window, anchored, canvas, deferred, div, linear_color_stop, linear_gradient, point,
    prelude::*, px, relative,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

/// What the sidebar tells the panel every time it draws.
pub struct Frame {
    /// The sidebar's width, in points.
    pub width: f32,
    /// How high the footer under it is: the ridges go on behind it.
    pub footer: f32,
    /// The column's colours.
    pub theme: Rc<Theme>,
    /// The terminal's font, for the numbers on a day's card.
    pub mono: Font,
    /// The window is the active one.
    pub active: bool,
    /// An agent in the list is working.
    pub working: bool,
}

/// It was folded to be low (`true`) or opened: save it with the layout.
pub struct Folded(pub bool);

impl EventEmitter<Folded> for ActivityView {}

// Sizes, in points at the base interface size; pairs are high and low.
/// Its height, down to the footer.
const HEIGHT: [f32; 2] = [221.0, 65.0];
/// Each ridge, the furthest first: where its ground lies, above the footer's button, and how far
/// over that a day as high as the nearest one's highest rises.
const RIDGES: [[(f32, f32); 2]; 3] = [
    [(179.0, 110.0), (49.0, 30.0)],
    [(200.0, 100.0), (55.0, 28.0)],
    [(217.0, 76.0), (61.0, 24.0)],
];
/// The most of that each ridge comes to: the further ones, over days much alike, are brought down
/// to it. So however the commits fall, all stay under the words, a hovered day's four lines too.
const MOST: [f32; 3] = [0.79, 0.85, 1.0];
/// How many days before and after a day its ridge's height there is over, the furthest first.
const REACH: [usize; 3] = [16, 8, 4];
/// Each ridge's line as a share of the accent, and its slope's from its top to the foot.
const LINES: [f32; 3] = [0.22, 0.34, 0.8];
const SLOPES: [(f32, f32); 3] = [(0.16, 0.0), (0.24, 0.02), (0.42, 0.05)];
/// The words: where they start, in line with the rows' marks (not scaled, as those); how far from
/// the top; and down to where the pointer is over them rather than over a day, all lines there may
/// be of them.
const WORDS_X: f32 = crate::sidebar::MARK_LEFT;
const WORDS_Y: [f32; 2] = [8.0, 4.0];
const SKY: [f32; 2] = [88.0, 21.0];
const TOTAL_SIZE: f32 = 27.0;
const SUM_SIZE: f32 = 11.5;
/// A line's height for its text's size, as the sidebar sets it, and the total's; and the gap
/// between two.
const LINE: f32 = 1.3;
const TOTAL_LINE: f32 = 1.1;
const WORDS_GAP: f32 = 1.0;
/// Where a hovered day's line starts, under its words.
const DAY_LINE_Y: [f32; 2] = [94.0, 21.0];
const DAY_LINE: f32 = 0.4;
/// Today's dot: how far from the right edge, how big, and its ring: how far from it, how wide.
const TODAY_X: f32 = 6.5;
const TODAY: f32 = 6.0;
const HALO_GAP: f32 = 1.0;
const HALO_WIDTH: f32 = 1.25;
/// The ring at its faintest, and without motion, part way through a breath.
const HALO_FAINT: f32 = 0.2;
const HALO_FULL: f32 = 0.6;
const STILL: f32 = 0.4;
/// How often today's breath is drawn: it never stops, and a slow one needs few frames.
const BREATH_FPS: f32 = 15.0;
/// How many weeks fit is as when each was a column of cells (P5-32): the sidebar's sides, a cell
/// and the gap between two.
const SIDE: f32 = 10.0;
const SIDE_PAD: f32 = 13.0;
const CELL: f32 = 11.0;
const GAP: f32 = 3.0;
/// The room for words from which `commits in 20 weeks · 135-day streak` goes in one line.
const ROOMY: f32 = 230.0;
/// How far above it a day's card hangs.
const CARD_LIFT: f32 = 4.0;
/// From high to low, or back.
const TURN: Duration = Duration::from_millis(200);
/// Once low for want of room, it goes high only with this much to spare.
const SLACK: f32 = 24.0;
/// How often a finished read is looked for.
const TICK: Duration = Duration::from_millis(250);
/// The repositories a day names before the rest are put together.
const NAMED: usize = 3;

/// The theme's colours it uses.
#[derive(Clone, Copy)]
struct Colors {
    accent: Hsla,
    text: Hsla,
    dim: Hsla,
    dimmer: Hsla,
}

impl Colors {
    fn of(theme: &Theme) -> Self {
        let fg =
            |pick: fn(&crate::preset::Theme) -> crate::preset::Color| hsla(theme.fg(pick), 1.0);
        Self {
            accent: fg(|t| t.agents_accent),
            text: fg(|t| t.agents_text),
            dim: fg(|t| t.agents_dim),
            dimmer: fg(|t| t.agents_dimmer),
        }
    }
}

/// The ridges' heights over the days shown, the furthest ridge first: each day's a share of the
/// nearest one's highest. Worked out again only for other counts or another number of weeks.
struct Land {
    counts: Option<Rc<Counts>>,
    weeks: usize,
    first: Day,
    ridges: [Vec<f32>; 3],
}

impl Land {
    fn of(counts: Option<Rc<Counts>>, weeks: usize) -> Self {
        let today = counts.as_ref().map_or_else(activity::today, |k| k.today);
        let first = activity::first_day(today, weeks);
        let days: Vec<f32> = (first..=today)
            .map(|day| counts.as_ref().map_or(0.0, |k| k.commits(day) as f32))
            .collect();
        let mut ridges = REACH.map(|reach| smooth(&days, reach));
        let top = ridges[2].iter().copied().fold(0.0, f32::max);
        for (ridge, most) in ridges.iter_mut().zip(MOST) {
            let own = ridge.iter().copied().fold(0.0, f32::max);
            let share = if top > 0.0 {
                (most / own).min(1.0 / top)
            } else {
                0.0
            };
            for height in ridge {
                *height *= share;
            }
        }
        Self {
            counts,
            weeks,
            first,
            ridges,
        }
    }

    fn days(&self) -> usize {
        self.ridges[0].len()
    }
}

/// Each of `days` averaged with those up to `reach` before and after it, the nearer the more.
fn smooth(days: &[f32], reach: usize) -> Vec<f32> {
    (0..days.len())
        .map(|day| {
            let from = day.saturating_sub(reach);
            let near = days[from..].iter().take(day + reach + 1 - from);
            let (sum, shares) = near.enumerate().fold((0.0, 0.0), |(sum, shares), (at, n)| {
                let share = 1.0 - (from + at).abs_diff(day) as f32 / (reach + 1) as f32;
                (sum + n * share, shares + share)
            });
            sum / shares
        })
        .collect()
}

/// How the ridges lie as they are drawn: how wide, how large, how low (0 to 1) and how far risen.
#[derive(Clone, Copy, PartialEq)]
struct Lie {
    width: f32,
    scale: f32,
    low: f32,
    rise: f32,
}

impl Lie {
    /// How far from the top the `ridge` is where it is `height` high.
    fn y(&self, ridge: usize, height: f32) -> f32 {
        let [high, low] = RIDGES[ridge];
        let ground = mix([high.0, low.0], self.low);
        let rise = mix([high.1, low.1], self.low);
        (ground - rise * height * self.rise) * self.scale
    }
}

/// A pair of high and low, `low` of the way.
fn mix([high, short]: [f32; 2], low: f32) -> f32 {
    high + (short - high) * low
}

/// The ridges' slopes and lines as last drawn, and for what: kept while neither changes.
type Drawn = Option<((Point<Pixels>, Lie), Vec<(Path<Pixels>, Path<Pixels>)>)>;

pub struct ActivityView {
    poller: Poller,
    /// The latest reading, once there is one.
    counts: Option<Rc<Counts>>,
    theme: Rc<Theme>,
    colors: Colors,
    mono: Font,
    /// As the latest frame said: the window is active, an agent is working.
    active: bool,
    working: bool,
    width: f32,
    footer: f32,
    weeks: usize,
    /// The agents' directories, from the sidebar's listing.
    cwds: Vec<String>,
    /// Folded by a click: low whatever room there is.
    folded: bool,
    /// Whether it is low, once the list has been laid out; and on its way there, 0 high, 1 low.
    low: Option<bool>,
    went: Tween,
    /// The height the list and it, high, want, and what there is for them, as last laid out.
    room: (f32, f32),
    hovered: Option<Day>,
    /// When the ridges began to rise: the first reading.
    shown_at: Option<Instant>,
    land: Rc<Land>,
    drawn: Rc<RefCell<Drawn>>,
    /// Its top left corner in the window, as last laid out.
    origin: Rc<Cell<Point<Pixels>>>,
}

impl ActivityView {
    /// `width` is the sidebar's; the repositories already listed are read at once.
    pub fn new(theme: Rc<Theme>, mono: Font, width: f32, cx: &mut Context<Self>) -> Self {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                if this.update(cx, |view, cx| view.tick(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        let weeks = weeks(width, &UiFont::get(cx));
        let mut view = Self {
            poller: Poller::start("git".into(), activity::repos_path(), activity::EVERY),
            counts: None,
            colors: Colors::of(&theme),
            theme,
            mono,
            active: false,
            working: false,
            width,
            footer: 0.0,
            weeks,
            cwds: Vec::new(),
            folded: false,
            low: None,
            went: Tween::at(0.0),
            room: (0.0, 0.0),
            hovered: None,
            shown_at: None,
            land: Rc::new(Land::of(None, weeks)),
            drawn: Rc::default(),
            origin: Rc::default(),
        };
        view.ask();
        view
    }

    /// The agents' directories as the sidebar last listed them: their repositories join the list.
    pub fn watch(&mut self, cwds: Vec<String>) {
        self.cwds = cwds;
        self.ask();
    }

    fn ask(&mut self) {
        self.poller.ask(Ask {
            cwds: self.cwds.clone(),
            weeks: self.weeks,
        });
    }

    /// Folded to be low, or not, as the layout saved it.
    pub fn set_folded(&mut self, folded: bool, cx: &mut Context<Self>) {
        if self.folded != folded {
            self.folded = folded;
            // There at once, when the list is next laid out.
            self.low = None;
            self.went = Tween::at(if folded { 1.0 } else { 0.0 });
            cx.notify();
        }
    }

    /// The list above it is laid out, `list` high as a whole, with `room` for both: whether it goes
    /// low or high, at once the first time.
    pub fn fit(&mut self, list: f32, room: f32, cx: &mut Context<Self>) {
        self.room = (list + height(&UiFont::get(cx), false), room);
        let low = goes_low(self.low, self.folded, self.room);
        if self.low.is_none() {
            self.low = Some(low);
            self.went = Tween::at(if low { 1.0 } else { 0.0 });
            cx.notify();
        } else {
            self.turn(low, cx);
        }
    }

    fn turn(&mut self, low: bool, cx: &mut Context<Self>) {
        if self.low == Some(low) {
            return;
        }
        self.low = Some(low);
        self.hovered = None;
        let to = if low { 1.0 } else { 0.0 };
        if reduce_motion::on() {
            self.went = Tween::at(to);
        } else {
            let curve = crate::view::tween::POP_CURVE;
            self.went.go(to, Instant::now(), TURN, curve);
        }
        cx.notify();
    }

    /// A click on its words: low from high, whatever room there is, and from low as high as there
    /// is room for.
    fn toggle(&mut self, cx: &mut Context<Self>) {
        let folded = self.low != Some(true);
        if self.folded != folded {
            self.folded = folded;
            cx.emit(Folded(folded));
        }
        self.turn(goes_low(Some(false), folded, self.room), cx);
    }

    /// The sidebar's latest: asks for the weeks that fit, redraws only when something here
    /// changed.
    pub fn frame(&mut self, frame: Frame, cx: &mut Context<Self>) {
        let mut changed = false;
        if !Rc::ptr_eq(&frame.theme, &self.theme) {
            self.colors = Colors::of(&frame.theme);
            self.theme = frame.theme;
            changed = true;
        }
        if (frame.active, frame.working) != (self.active, self.working) {
            (self.active, self.working) = (frame.active, frame.working);
            changed = true;
        }
        if frame.mono != self.mono {
            self.mono = frame.mono;
            changed = true;
        }
        if (frame.width, frame.footer) != (self.width, self.footer) {
            (self.width, self.footer) = (frame.width, frame.footer);
            changed = true;
        }
        let weeks = weeks(self.width, &UiFont::get(cx));
        if weeks != self.weeks {
            self.weeks = weeks;
            self.hovered = None;
            self.ask();
            changed = true;
        }
        if changed {
            cx.notify();
        }
    }

    /// Takes a finished reading; draws again only when it differs.
    fn tick(&mut self, cx: &mut Context<Self>) {
        let Some(counts) = self.poller.updates.try_iter().last() else {
            return;
        };
        if self.counts.as_deref() == Some(&counts) {
            return;
        }
        if self.counts.is_none() {
            self.shown_at = Some(Instant::now());
        }
        self.counts = Some(Rc::new(counts));
        cx.notify();
    }

    fn hover(&mut self, day: Option<Day>, cx: &mut Context<Self>) {
        if self.hovered != day {
            self.hovered = day;
            cx.notify();
        }
    }

    /// High: how many commits, large, then in how many weeks and the streak; or the hovered day's,
    /// its date, its repositories and the tasks wrapped up. `total` is the count shown now,
    /// counting up as the ridges rise.
    fn high_words(&self, ui: &UiFont, total: u32, counts: &Counts) -> Vec<Div> {
        let c = self.colors;
        let large = |n: u32| {
            div()
                .text_size(ui.px(TOTAL_SIZE))
                .line_height(relative(TOTAL_LINE))
                .font_weight(FontWeight::LIGHT)
                .font_features(crate::sidebar::tabular())
                .text_color(c.text)
                .child(thousands(n))
        };
        if let Some(day) = self.hovered {
            let commits = counts.commits(day);
            let mut words = vec![
                large(commits),
                div().child(format!(
                    "{} on {}",
                    plural(commits, "commit"),
                    activity::label(day)
                )),
            ];
            let repos = counts.repos_on(day);
            if !repos.is_empty() {
                words.push(self.repos(&repos, ui).text_color(c.dim));
            }
            let wrapped = counts.wrapped(day);
            if wrapped > 0 {
                words.push(self.wrapped(wrapped, ui).text_color(c.dim));
            }
            return words;
        }
        if counts.total(self.land.first) == 0 {
            return vec![div().child("No activity yet")];
        }
        let weeks = format!(
            "{} in {} {}",
            plural(total, "commit"),
            self.weeks,
            plural(self.weeks as u32, "week")
        );
        let streak = counts.streak();
        let mut words = vec![large(total)];
        if streak == 0 {
            words.push(div().child(weeks));
        } else if self.width - 2.0 * WORDS_X >= ui.scale(ROOMY) {
            words.push(div().child(format!("{weeks} · {streak}-day streak")));
        } else {
            words.push(div().child(weeks));
            words.push(div().child(format!("{streak}-day streak")));
        }
        words
    }

    /// Low: `29 today · 135-day streak`.
    fn low_words(&self, counts: &Counts) -> Div {
        if counts.total(counts.first) == 0 {
            return div().child("No activity yet");
        }
        let streak = counts.streak();
        div()
            .flex()
            .items_baseline()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(self.colors.text)
                    .child(thousands(counts.commits(counts.today))),
            )
            .child(" today")
            .when(streak > 0, |line| {
                line.child(format!(" · {streak}-day streak"))
            })
    }

    /// A day's repositories with their commits, the busiest first.
    fn repos(&self, repos: &[(&str, u32)], ui: &UiFont) -> Div {
        div().flex().items_baseline().gap(ui.px(8.0)).children(
            (activity::grouped(repos, NAMED).into_iter()).map(|(name, n)| {
                div()
                    .flex()
                    .items_baseline()
                    .gap(ui.px(4.0))
                    .child(name.unwrap_or("others").to_owned())
                    .child(self.number(n))
            }),
        )
    }

    /// How many tasks were wrapped up on a day.
    fn wrapped(&self, wrapped: u32, ui: &UiFont) -> Div {
        div()
            .flex()
            .items_baseline()
            .gap(ui.px(5.0))
            .child(
                div()
                    .size(ui.px(6.0))
                    .rounded_full()
                    .bg(self.colors.accent)
                    .flex_shrink_0(),
            )
            .child(self.number(wrapped))
            .child(format!("{} wrapped up", plural(wrapped, "task")))
    }

    fn number(&self, n: u32) -> Div {
        div()
            .font(self.mono.clone())
            .text_color(self.colors.text)
            .child(n.to_string())
    }

    /// A day's card, while it is low: its date and commits, its busiest repositories, and the
    /// tasks wrapped up.
    fn card(&self, counts: &Counts, day: Day, ui: &UiFont) -> Div {
        let c = self.colors;
        let commits = counts.commits(day);
        let repos = counts.repos_on(day);
        let wrapped = counts.wrapped(day);
        popover::panel(&self.theme, ui)
            .px(ui.px(9.0))
            .py(ui.px(6.0))
            .gap(ui.px(2.0))
            .text_size(ui.px(SUM_SIZE))
            .text_color(c.dim)
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .child(div().text_color(c.text).child(activity::label(day)))
                    .child(" · ")
                    .child(self.number(commits))
                    .child(format!(" {}", plural(commits, "commit"))),
            )
            .when(!repos.is_empty(), |card| card.child(self.repos(&repos, ui)))
            .when(wrapped > 0, |card| card.child(self.wrapped(wrapped, ui)))
    }

    /// The three ridges, from edge to edge and down to the sidebar's foot.
    fn ridges(&self, lie: Lie) -> impl IntoElement {
        let (land, drawn) = (self.land.clone(), self.drawn.clone());
        let origin = self.origin.clone();
        let accent = self.colors.accent;
        canvas(
            move |bounds, _, _| origin.set(bounds.origin),
            move |bounds, _, window, _| {
                let key = (bounds.origin, lie);
                let mut drawn = drawn.borrow_mut();
                if drawn.as_ref().is_none_or(|(of, _)| *of != key) {
                    let foot = bounds.size.height;
                    let paths = (0..RIDGES.len())
                        .filter_map(|ridge| outline(&land.ridges[ridge], ridge, lie, key.0, foot));
                    *drawn = Some((key, paths.collect()));
                }
                let paths = drawn.iter().flat_map(|(_, paths)| paths);
                for ((slope, line), (shown, (top, foot))) in
                    paths.zip(LINES.into_iter().zip(SLOPES))
                {
                    window.paint_path(slope.clone(), fade(accent, top, foot));
                    window.paint_path(line.clone(), accent.opacity(shown));
                }
            },
        )
        .size_full()
    }

    /// Today's dot on the nearest ridge, with its ring, breathing or still.
    fn today(&self, lie: Lie, ui: &UiFont, breathing: bool) -> Div {
        let text = self.colors.text;
        // As high as the ridge is there, between two days.
        let ridge = &self.land.ridges[2];
        let days = ridge.len() as f32;
        let at = (days * (1.0 - ui.scale(TODAY_X) / lie.width) - 0.5).clamp(0.0, days - 1.0);
        let (before, part) = (at as usize, at.fract());
        let height = mix([ridge[before], ridge[at.ceil() as usize]], part);
        let round = |size: f32| {
            div()
                .absolute()
                .right(px(ui.scale(TODAY_X - size / 2.0)))
                .top(px(lie.y(2, height) - ui.scale(size / 2.0)))
                .size(ui.px(size))
                .rounded_full()
        };
        let ring = round(TODAY + 2.0 * (HALO_GAP + HALO_WIDTH)).border(ui.px(HALO_WIDTH));
        let ring = if breathing {
            ring.with_animation(
                "activity-today",
                Animation::new(motion::GLOW)
                    .repeat()
                    .with_max_fps(BREATH_FPS),
                move |ring, t| halo(ring, text, motion::glow(t)),
            )
            .into_any_element()
        } else {
            halo(ring, text, STILL).into_any_element()
        };
        div()
            .absolute()
            .inset_0()
            .child(ring)
            .child(round(TODAY).bg(text))
    }
}

impl Render for ActivityView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = UiFont::get(cx);
        let c = self.colors;
        let (still, now) = (reduce_motion::on(), Instant::now());
        if self.land.weeks != self.weeks || !same(&self.land.counts, &self.counts) {
            self.land = Rc::new(Land::of(self.counts.clone(), self.weeks));
            self.drawn.take();
        }
        // Risen from flat ground, the total counting up on the same curve; flat until read.
        let rise = match self.shown_at {
            None => 0.0,
            Some(_) if still => 1.0,
            Some(at) => motion::rise(now - at),
        };
        let rising = self.shown_at.is_some() && rise < 1.0;
        if rising || self.went.moving(now) {
            window.request_animation_frame();
        }
        let low = self.went.value(now);
        let lie = Lie {
            width: self.width,
            scale: ui.scale(1.0),
            low,
            rise,
        };
        let high = ui.scale(mix(HEIGHT, low));
        let breathing = breathes(self.active, self.working, still) && self.shown_at.is_some();

        let counts = self.counts.clone();
        // On its way the words of one shape fade out before the other's fade in.
        let words = counts.as_deref().map(|counts| {
            let total = (counts.total(self.land.first) as f32 * rise).round() as u32;
            let (words, shown) = if low < 0.5 {
                (self.high_words(&ui, total, counts), 1.0 - 2.0 * low)
            } else {
                (vec![self.low_words(counts)], 2.0 * low - 1.0)
            };
            words_block(&ui, c)
                .top(ui.px(mix(WORDS_Y, low)))
                .opacity(shown)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle(cx)))
                .children(words.into_iter().map(|line| {
                    line.whitespace_nowrap()
                        .overflow_hidden()
                        .font_features(crate::sidebar::tabular())
                }))
        });
        let day = self.hovered.zip(counts.as_deref()).map(|(day, counts)| {
            let days = self.land.days() as f32;
            let x = ((day - self.land.first) as f32 + 0.5) / days * self.width;
            let card = (low >= 0.5).then(|| {
                deferred(
                    anchored()
                        .anchor(Anchor::BottomCenter)
                        .offset(point(px(0.0), -ui.px(CARD_LIFT)))
                        .snap_to_window_with_margin(px(8.0))
                        .child(self.card(counts, day, &ui)),
                )
            });
            div()
                .absolute()
                .left(px(x - 0.5))
                .top_0()
                .bottom_0()
                .w(px(1.0))
                .child(
                    div()
                        .absolute()
                        .top(ui.px(mix(DAY_LINE_Y, low)))
                        .bottom(px(-self.footer))
                        .w(px(1.0))
                        .bg(c.text.opacity(DAY_LINE)),
                )
                .children(card)
        });
        // The pointer over the ridges is over a day, behind the footer too; over the words, or the
        // footer's button in its corner, over none.
        let sky = ui.scale(mix(SKY, low));
        let over = cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
            let at = event.position - this.origin.get();
            let (x, y) = (f32::from(at.x), f32::from(at.y));
            let button = y > high && x < this.footer;
            let read = this.counts.is_some() && y >= sky && !button;
            let day = day_at(x, this.width, this.land.days());
            this.hover(read.then(|| this.land.first + day as Day), cx);
        });
        div()
            .relative()
            .flex_shrink_0()
            .w_full()
            .h(px(high))
            .line_height(relative(LINE))
            .child(
                div()
                    .id("activity-land")
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(high + self.footer))
                    .on_mouse_move(over)
                    .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                        if !hovered {
                            this.hover(None, cx);
                        }
                    }))
                    .child(self.ridges(lie)),
            )
            .children(day)
            .child(self.today(lie, &ui, breathing))
            .children(words)
    }
}

/// A ridge's slope, filled down to `foot`, and the line along its top, with `origin` its corner:
/// a point every other day, today's the last, the curve through each as steep as from the one
/// before it to the one after, but never over the highest the ridge may come.
fn outline(
    heights: &[f32],
    ridge: usize,
    lie: Lie,
    origin: Point<Pixels>,
    foot: Pixels,
) -> Option<(Path<Pixels>, Path<Pixels>)> {
    let last = heights.len().checked_sub(1)?;
    let at = |x: f32, height: f32| origin + point(px(x), px(lie.y(ridge, height)));
    let mut points = vec![at(0.0, heights[last % 2])];
    points.extend((last % 2..=last).step_by(2).map(|day| {
        let x = (day as f32 + 0.5) / heights.len() as f32 * lie.width;
        at(x, heights[day])
    }));
    points.push(at(lie.width, heights[last]));
    let top = at(0.0, MOST[ridge]).y;
    let under = |by: Point<Pixels>| point(by.x, by.y.max(top));
    let along = |path: &mut PathBuilder| {
        path.move_to(points[0]);
        for next in 1..points.len() {
            let (from, to) = (points[next - 1], points[next]);
            let before = points[next.saturating_sub(2)];
            let after = points[(next + 1).min(points.len() - 1)];
            let (leaves, comes) = (from + (to - before) / 6.0, to - (after - from) / 6.0);
            path.cubic_bezier_to(to, under(leaves), under(comes));
        }
    };
    let mut slope = PathBuilder::fill();
    along(&mut slope);
    slope.line_to(origin + point(px(lie.width), foot));
    slope.line_to(origin + point(px(0.0), foot));
    slope.close();
    let mut line = PathBuilder::stroke(px(1.0));
    along(&mut line);
    Some((slope.build().ok()?, line.build().ok()?))
}

/// A slope's colour: this much of the accent at its top, and at the foot.
fn fade(accent: Hsla, top: f32, foot: f32) -> Background {
    linear_gradient(
        180.0,
        linear_color_stop(accent.opacity(top), 0.0),
        linear_color_stop(accent.opacity(foot), 1.0),
    )
}

/// Both the same reading, or none.
fn same(a: &Option<Rc<Counts>>, b: &Option<Rc<Counts>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Rc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    }
}

/// Whether it is low, having been so or not (`was`, none before the list is first laid out): once
/// `folded`, or while `room`, what the list and it want and what there is, is short. Once low it
/// goes high only with [`SLACK`] to spare, so a list about as high as there is room for does not
/// send it back and forth.
fn goes_low(was: Option<bool>, folded: bool, room: (f32, f32)) -> bool {
    let (wants, room) = room;
    let slack = if was == Some(true) { SLACK } else { 0.0 };
    folded || wants + slack > room
}

/// The day under the pointer `x` from the left, of `days` that go from edge to edge of `width`:
/// 0 the first.
fn day_at(x: f32, width: f32, days: usize) -> usize {
    let day = (x / width * days as f32).max(0.0) as usize;
    day.min(days.saturating_sub(1))
}

/// Whether today's ring breathes: only while the window is the `active` one and an agent is
/// `working`, and never with Reduce Motion on (`still`). Otherwise it shows still and asks for no
/// frames, so an idle window is not drawn again and again.
pub fn breathes(active: bool, working: bool, still: bool) -> bool {
    active && working && !still
}

/// As many weeks as fit, a column of cells each.
fn weeks(width: f32, ui: &UiFont) -> usize {
    let (cell, gap) = (ui.scale(CELL), ui.scale(GAP));
    let inner = (width - 2.0 * SIDE - 2.0 * ui.scale(SIDE_PAD)).max(cell);
    activity::weeks_for(inner, cell, gap)
}

/// How high it is over the footer, `low` or high.
pub fn height(ui: &UiFont, low: bool) -> f32 {
    ui.scale(HEIGHT[usize::from(low)])
}

/// Its words, which a click takes low or high: brighter under the pointer.
fn words_block(ui: &UiFont, c: Colors) -> Stateful<Div> {
    div()
        .id("activity-head")
        .absolute()
        .left(px(WORDS_X))
        .max_w_full()
        .pr(px(2.0 * WORDS_X))
        .flex()
        .flex_col()
        .gap(ui.px(WORDS_GAP))
        .text_size(ui.px(SUM_SIZE))
        .text_color(c.dimmer)
        .hover(move |words| words.text_color(c.dim))
        .cursor_pointer()
}

/// Today's ring, `swell` (0 to 1) of the way through a breath: clearer.
fn halo(ring: Div, color: Hsla, swell: f32) -> Div {
    ring.border_color(color.opacity(HALO_FAINT + (HALO_FULL - HALO_FAINT) * swell))
}

/// `1,234`.
fn thousands(n: u32) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// `commit` or `commits`, for `n`.
fn plural(n: u32, word: &str) -> String {
    if n == 1 {
        word.to_owned()
    } else {
        format!("{word}s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{activity::Tally, fonts::BASE_SIZE};

    #[test]
    fn numbers_read_as_written() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1234), "1,234");
        assert_eq!(thousands(1_234_567), "1,234,567");
        assert_eq!(plural(1, "commit"), "commit");
        assert_eq!(plural(0, "commit"), "commits");
    }

    #[test]
    fn it_is_low_without_room_and_does_not_go_back_and_forth_at_the_edge() {
        let room = 600.0;
        // First laid out: high as soon as it fits.
        assert!(!goes_low(None, false, (600.0, room)));
        assert!(goes_low(None, false, (601.0, room)));
        // The list growing and shrinking a little about the edge takes it low once.
        let mut low = false;
        let mut turns = 0;
        for want in [598.0, 602.0, 599.0, 603.0, 590.0, 601.0, 580.0, 600.0] {
            let goes = goes_low(Some(low), false, (want, room));
            turns += usize::from(goes != low);
            low = goes;
        }
        assert_eq!((low, turns), (true, 1));
        // With room to spare it goes high again, and stays till there is none.
        assert!(!goes_low(Some(true), false, (room - SLACK, room)));
        assert!(!goes_low(Some(false), false, (room, room)));
    }

    #[test]
    fn folded_it_stays_low_whatever_room_there_is() {
        for was in [None, Some(false), Some(true)] {
            assert!(goes_low(was, true, (200.0, 2000.0)));
        }
    }

    #[test]
    fn the_pointer_is_over_the_day_that_far_across() {
        // The narrowest sidebar, twelve weeks and a day; a wide one.
        for (width, days) in [(220.0, 85), (560.0, 260)] {
            assert_eq!(day_at(0.0, width, days), 0);
            assert_eq!(day_at(width - 0.5, width, days), days - 1);
            assert_eq!(day_at(width / 2.0, width, days), days / 2);
            // Past either edge, the day at it.
            assert_eq!(day_at(-3.0, width, days), 0);
            assert_eq!(day_at(width + 3.0, width, days), days - 1);
            // In the middle of each day's share of the width, that day.
            for day in 0..days {
                let x = (day as f32 + 0.5) / days as f32 * width;
                assert_eq!(day_at(x, width, days), day);
            }
        }
    }

    /// Where the highest of the three lines comes, over `commits` a day, in base points.
    fn highest(commits: &dyn Fn(i64) -> u32, (width, scale, low): (f32, f32, f32)) -> f32 {
        let ui = UiFont {
            size: BASE_SIZE * scale,
            ..UiFont::default()
        };
        let (today, weeks) = (20_000, weeks(width, &ui));
        let first = activity::first_day(today, weeks);
        let days = (first..=today).map(|day| {
            let tally = Tally {
                by_repo: vec![commits(today - day)],
                wrapped: 0,
            };
            (day, tally)
        });
        let counts = Counts {
            today,
            first,
            repos: vec!["a".into()],
            days: days.collect(),
        };
        let land = Land::of(Some(Rc::new(counts)), weeks);
        let lie = Lie {
            width,
            scale,
            low,
            rise: 1.0,
        };
        let foot = px(400.0 * scale);
        let tops = (0..RIDGES.len()).map(|ridge| {
            let drawn = outline(
                &land.ridges[ridge],
                ridge,
                lie,
                point(px(0.0), px(0.0)),
                foot,
            );
            let (slope, line) = drawn.unwrap();
            f32::from(slope.bounds.origin.y.min(line.bounds.origin.y)) / scale
        });
        tops.fold(f32::MAX, f32::min)
    }

    #[test]
    fn no_ridge_comes_near_the_words_however_the_commits_fall() {
        // Busy weeks and quiet ones; every day alike; one day alone, the first, today or between;
        // a rush after nothing, and before it; every other week.
        let rough = |ago: i64| {
            let busy = [1, 1, 2, 2, 4, 7, 9, 8, 6, 3, 4, 6, 5, 8, 10, 11, 9, 10, 8];
            let luck = (ago as u64 * 2_654_435_761 % 97) % 11;
            busy[((130 - ago).max(0) / 7).min(18) as usize] * (3 + luck as u32) / 7
        };
        let falls: [&dyn Fn(i64) -> u32; 9] = [
            &rough,
            &|_| 3,
            &|ago| u32::from(ago == 0),
            &|ago| u32::from(ago == 40),
            &|ago| u32::from(ago == 84),
            &|ago| if ago < 30 { 40 } else { 0 },
            &|ago| if ago > 50 { 40 } else { 1 },
            &|ago| if ago / 7 % 2 == 0 { 12 } else { 0 },
            &|ago| if ago % 9 < 6 { 9 } else { 0 },
        ];
        // The large number and the three lines a hovered day may have under it; low, one line.
        let line = WORDS_GAP + SUM_SIZE * LINE;
        let high = WORDS_Y[0] + TOTAL_SIZE * TOTAL_LINE + 3.0 * line;
        let low = WORDS_Y[1] + SUM_SIZE * LINE;
        for (at, commits) in falls.into_iter().enumerate() {
            for width in [220.0, 334.0, 380.0, 560.0] {
                for scale in [1.0, 17.0 / BASE_SIZE] {
                    for (shape, words) in [(0.0, high), (1.0, low)] {
                        let top = highest(commits, (width, scale, shape));
                        let place = format!("{at}: {width} wide, {scale}, low {shape}");
                        assert!(top >= words + 5.0, "{place}: {top} under {words}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_ring_breathes_only_in_front_with_an_agent_working() {
        // In front with an agent working: it breathes.
        assert!(breathes(true, true, false));
        // In the background, or with no agent working, or both: still.
        assert!(!breathes(false, true, false));
        assert!(!breathes(true, false, false));
        assert!(!breathes(false, false, false));
        // Reduce Motion keeps it still even then.
        assert!(!breathes(true, true, true));
    }
}
