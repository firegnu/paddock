//! The left sidebar's activity grid (DESIGN §13 P5-32): a small rounded panel under the agents'
//! list, one cell a day and a column a week, as many weeks as the sidebar is wide for, each cell
//! hotter for more commits that day (`activity.rs`). The first time it shows its cells pop in
//! along the diagonal, today's cell breathes and a light sweeps the days with commits every few
//! seconds (P5-34), a cell whose commits rose at a refresh swells once, and a hovered day shows its
//! card; clicking the header folds it to one line. With the system's Reduce Motion on, nothing
//! moves. Colours are the theme's: solid steps from the accent deep in the sidebar's colour to the
//! accent white-hot. Nothing glows and the panel has no edge (P5-227): it moves by its colours.
use crate::{
    activity::{self, Ask, Counts, Day, Poller},
    fonts::UiFont,
    motion, popover, reduce_motion,
    theme::Theme,
    view::hsla,
};
use gpui::{
    Anchor, Animation, AnimationExt, AnyElement, BoxShadow, ClickEvent, Context, Div, EventEmitter,
    Font, FontWeight, Hsla, IntoElement, Render, Stateful, Window, anchored, deferred, div, point,
    prelude::*, px, relative,
};
use std::{
    rc::Rc,
    time::{Duration, Instant},
};

/// What the sidebar tells the panel every time it draws.
pub struct Frame {
    /// The sidebar's width, in points.
    pub width: f32,
    /// The column's colours.
    pub theme: Rc<Theme>,
    /// The system's sidebar material shows through the column.
    pub frosted: bool,
    /// The terminal's font, for the numbers.
    pub mono: Font,
    /// The window is the active one.
    pub active: bool,
    /// An agent in the list is working.
    pub working: bool,
}

/// The panel was folded (`true`) or opened: save it with the layout.
pub struct Folded(pub bool);

impl EventEmitter<Folded> for ActivityView {}

// Sizes, in points at the base interface size.
/// Apart from the sidebar's edges, as the cards are.
const MARGIN_X: f32 = 10.0;
const PAD_X: f32 = 13.0;
const PAD_TOP: f32 = 11.0;
const PAD_BOTTOM: f32 = 10.0;
const FOLDED_Y: f32 = 9.0;
const RADIUS: f32 = 14.0;
const ROW_GAP: f32 = 8.0;
/// A line's height for its text's size, as the sidebar sets it.
const LINE: f32 = 1.3;
/// The panel's ground, over the list's end: this opaque, so the cards under it show faintly
/// (P5-70). Nothing fades out above it: GPUI has no mask, so a fade was a square block of the
/// ground, dark over the lighter cards (P5-73).
const SEE_THROUGH: f32 = 0.78;
/// How far the panel's ground goes from that of the list's workspaces under it (P5-227): towards
/// black on a dark sidebar, towards white on a light one, and there its shadow's share of black.
const ABOVE_DARK: f32 = 0.35;
const ABOVE_LIGHT: f32 = 0.8;
const SHADOW: f32 = 0.07;
const CELL: f32 = 11.0;
const GAP: f32 = 3.0;
/// A cell's corners, as a share of its size.
const CELL_ROUND: f32 = 0.27;
const MONTHS_HEIGHT: f32 = 12.0;
const LABEL_SIZE: f32 = 10.5;
const SUM_SIZE: f32 = 11.5;
const SMALL_SIZE: f32 = 10.0;
const SWATCH: f32 = 9.0;
/// The folded line's week of cells, and the panel width from which it has room.
const MINI: f32 = 7.0;
const MINI_FROM: f32 = 250.0;
/// The room inside the panel from which the header and foot say everything.
const ROOMY: f32 = 230.0;
/// How far above its cell a day's card hangs.
const CARD_LIFT: f32 = 7.0;
/// A day without commits: the text this far into the sidebar's colour, or over the material this
/// many times its `lit`.
const EMPTY: f32 = 0.12;
const EMPTY_FROSTED: f32 = 1.2;
/// The two deep levels: the accent this far into the sidebar's colour.
const DEEP: [f32; 2] = [0.3, 0.62];
/// The busiest level: the accent this far towards the text.
const HOT: f32 = 0.6;
/// How much brighter than the accent the busiest level is at least (WCAG luminance ratio): where
/// the text is hardly brighter than the accent (Kanagawa's carpYellow on fujiWhite), it goes on
/// towards white until it is.
const HOT_STEP: f32 = 1.18;
/// A cell the sweep lights at its brightest: this far towards [`FLASH`].
const SWEEP_LIFT: f32 = 0.7;
/// The sweep's light: the accent this far towards the text, whiter than the busiest level.
const FLASH: f32 = 0.85;
/// How often the sweep is drawn as it crosses the grid.
const SWEEP_FPS: f32 = 30.0;
/// How often a finished read is looked for.
const TICK: Duration = Duration::from_millis(250);
/// The repositories a day's card names before the rest are put together.
const NAMED: usize = 3;
/// Today's ring without motion, part way through a breath.
const STILL: f32 = 0.4;
/// How often today's breath is drawn: it never stops, and a slow one needs few frames.
const BREATH_FPS: f32 = 15.0;
/// Today's ring: how far from its cell, and how wide; and how strong at a breath's end.
const HALO_GAP: f32 = 1.0;
const HALO_WIDTH: f32 = 1.25;
const HALO_FAINT: f32 = 0.6;

/// The theme's colours the panel uses.
#[derive(Clone, Copy)]
struct Colors {
    ground: Hsla,
    /// The panel's own ground, as see-through: a step further than that of the list's
    /// workspaces, which it lies over (P5-227).
    panel: Hsla,
    /// The panel's faint shadow on a light theme, where its ground alone hardly stands out.
    shadow: Option<Hsla>,
    /// The five levels, no commits to the busiest (see [`ramp`]).
    levels: [Hsla; 5],
    accent: Hsla,
    /// The accent white-hot: the busiest level, today's ring.
    hot: Hsla,
    /// The sweep's light.
    flash: Hsla,
    text: Hsla,
    dim: Hsla,
    dimmer: Hsla,
}

impl Colors {
    fn of(theme: &Theme, frosted: bool) -> Self {
        let fg =
            |pick: fn(&crate::preset::Theme) -> crate::preset::Color| hsla(theme.fg(pick), 1.0);
        let text = fg(|t| t.agents_text);
        let accent = fg(|t| t.agents_accent);
        let base = hsla(theme.bg(|t| t.agents_bg), 1.0);
        // The panel lies over the list's end (P5-70) and lets what scrolls under it show faintly.
        let (tint, frost) = if frosted {
            let lit = theme.frost().lit;
            (lit * 0.35, Some(lit))
        } else {
            (0.025, None)
        };
        // Over the material on a light theme (P5-175) the ground is whole: GPUI adds a
        // see-through layer's alpha to the sidebar's wash's, which would grey a light one.
        let see_through = if frosted && theme.is_light() {
            1.0
        } else {
            SEE_THROUGH
        };
        let ground = motion::mix(base, text, tint).opacity(see_through);
        let levels = ramp(base, accent, text, frost, theme.is_light());
        let (far, share) = if theme.is_light() {
            (gpui::white(), ABOVE_LIGHT)
        } else {
            (gpui::black(), ABOVE_DARK)
        };
        Self {
            ground,
            panel: motion::mix(crate::sidebar::well(theme, base), far, share).opacity(see_through),
            shadow: theme.is_light().then(|| gpui::black().opacity(SHADOW)),
            levels,
            accent,
            hot: levels[4],
            flash: white_hot(accent, text, FLASH, theme.is_light()),
            text,
            dim: fg(|t| t.agents_dim),
            dimmer: fg(|t| t.agents_dimmer),
        }
    }

    /// A cell at `level`, 0 (none) to 4.
    fn level(&self, level: usize) -> Hsla {
        self.levels[level.min(4)]
    }
}

/// The accent `share` of the way towards the text, then towards white as far as it takes to stand
/// [`HOT_STEP`] above the accent: the busiest level, and the sweep's light, which must not dim it.
/// On a `light` theme (P5-175) the busiest level is the darkest: towards the dark text, then
/// towards black as far as it takes to stand [`HOT_STEP`] below the accent.
fn white_hot(accent: Hsla, text: Hsla, share: f32, light: bool) -> Hsla {
    fn luminance(color: Hsla) -> f32 {
        let c = gpui::Rgba::from(color);
        let linear = |v: f32| {
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
    }
    let hot = motion::mix(accent, text, share);
    let accent = luminance(accent) + 0.05;
    let (far, bound) = if light {
        (gpui::black(), accent / HOT_STEP - 0.05)
    } else {
        (gpui::white(), accent * HOT_STEP - 0.05)
    };
    let apart = |level: Hsla| {
        if light {
            luminance(level) <= bound
        } else {
            luminance(level) >= bound
        }
    };
    let mut toward = 0.0;
    let mut level = hot;
    while !apart(level) && toward < 1.0 {
        toward += 0.02;
        level = motion::mix(hot, far, toward);
    }
    level
}

/// The five levels' colours: a day without commits a little lighter than the ground, so each day
/// shows as a cell; then solid steps from the accent deep in the sidebar's colour `base`, through
/// the accent, to the accent white-hot towards the `text`. Over the material (`frost`, its `lit`)
/// the sidebar's colour is not what lies under a cell, so there the deep steps let the accent
/// through over whatever does, which mixes it into that all the same. On a `light` theme the dark
/// text makes the steps go darker instead, to the darkest at the busiest.
fn ramp(base: Hsla, accent: Hsla, text: Hsla, frost: Option<f32>, light: bool) -> [Hsla; 5] {
    let empty = match frost {
        Some(lit) => text.opacity(lit * EMPTY_FROSTED),
        None => motion::mix(base, text, EMPTY),
    };
    let deep = |share: f32| match frost {
        Some(_) => accent.opacity(share),
        None => motion::mix(base, accent, share),
    };
    [
        empty,
        deep(DEEP[0]),
        deep(DEEP[1]),
        accent,
        white_hot(accent, text, HOT, light),
    ]
}

/// The cells' sizes for this width and interface size.
#[derive(Clone, Copy)]
struct Sizes {
    weeks: usize,
    cell: f32,
    gap: f32,
}

impl Sizes {
    fn step(&self) -> f32 {
        self.cell + self.gap
    }
}

pub struct ActivityView {
    poller: Poller,
    /// The latest reading, once there is one.
    counts: Option<Rc<Counts>>,
    theme: Rc<Theme>,
    colors: Colors,
    frosted: bool,
    mono: Font,
    /// As the latest frame said: the window is active, an agent is working.
    active: bool,
    working: bool,
    width: f32,
    weeks: usize,
    /// The agents' directories, from the sidebar's listing.
    cwds: Vec<String>,
    folded: bool,
    hovered: Option<Day>,
    /// When the cells began popping in: the first reading, or opening the panel again.
    shown_at: Option<Instant>,
    /// The days whose commits rose at the latest refresh, and when.
    rose: Option<(Instant, Vec<Day>)>,
    /// The draw already asked for while the sweep runs, so each is asked for once.
    wake: Option<Instant>,
}

impl ActivityView {
    /// The panel's see-through ground, which the sidebar's footer under it takes too (P5-70b).
    pub fn ground(&self) -> Hsla {
        self.colors.ground
    }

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
        let mut view = Self {
            poller: Poller::start("git".into(), activity::repos_path(), activity::EVERY),
            counts: None,
            colors: Colors::of(&theme, false),
            theme,
            frosted: false,
            mono,
            active: false,
            working: false,
            width,
            weeks: 0,
            cwds: Vec::new(),
            folded: false,
            hovered: None,
            shown_at: None,
            rose: None,
            wake: None,
        };
        view.weeks = view.sizes(&UiFont::get(cx)).weeks;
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

    /// Folded to one line, as the layout saved it.
    pub fn set_folded(&mut self, folded: bool, cx: &mut Context<Self>) {
        if self.folded != folded {
            self.folded = folded;
            cx.notify();
        }
    }

    /// Folded to one line.
    pub fn folded(&self) -> bool {
        self.folded
    }

    /// The sidebar's latest: asks for the weeks that fit, redraws only when something here
    /// changed.
    pub fn frame(&mut self, frame: Frame, cx: &mut Context<Self>) {
        let mut changed = false;
        if !Rc::ptr_eq(&frame.theme, &self.theme) || frame.frosted != self.frosted {
            self.colors = Colors::of(&frame.theme, frame.frosted);
            self.theme = frame.theme;
            self.frosted = frame.frosted;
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
        if frame.width != self.width {
            self.width = frame.width;
            changed = true;
        }
        let weeks = self.sizes(&UiFont::get(cx)).weeks;
        if weeks != self.weeks {
            self.weeks = weeks;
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
        let now = Instant::now();
        match &self.counts {
            // Days already read whose commits rose since swell once.
            Some(old) => {
                let rose: Vec<Day> = counts
                    .days
                    .keys()
                    .copied()
                    .filter(|&day| {
                        day >= old.first
                            && day <= old.today
                            && counts.commits(day) > old.commits(day)
                    })
                    .collect();
                if !rose.is_empty() {
                    self.rose = Some((now, rose));
                }
            }
            None => self.shown_at = Some(now),
        }
        self.counts = Some(Rc::new(counts));
        cx.notify();
    }

    fn toggle(&mut self, cx: &mut Context<Self>) {
        self.folded = !self.folded;
        self.hovered = None;
        if !self.folded && self.counts.is_some() {
            // Opened again: the cells pop in again.
            self.shown_at = Some(Instant::now());
        }
        cx.emit(Folded(self.folded));
        cx.notify();
    }

    fn hover(&mut self, day: Day, hovered: bool, cx: &mut Context<Self>) {
        let now = if hovered {
            Some(day)
        } else if self.hovered == Some(day) {
            None
        } else {
            return;
        };
        if now != self.hovered {
            self.hovered = now;
            cx.notify();
        }
    }

    /// Draws again at `at` for the sweep, unless a draw before then is already coming.
    fn wake(&mut self, at: Instant, now: Instant, cx: &mut Context<Self>) {
        if self.wake.is_some_and(|wake| wake > now && wake <= at) {
            return;
        }
        self.wake = Some(at);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(at - now).await;
            this.update(cx, |view, cx| {
                // One asked for since, sooner, takes over from this one.
                if view.wake == Some(at) {
                    view.wake = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// The room inside the panel.
    fn inner(&self, ui: &UiFont) -> f32 {
        inner(self.width, ui)
    }

    /// Whether the header and foot have room for all their words, or keep to the numbers.
    fn roomy(&self, ui: &UiFont) -> bool {
        self.inner(ui) >= ui.scale(ROOMY)
    }

    fn sizes(&self, ui: &UiFont) -> Sizes {
        sizes(self.width, ui)
    }

    /// The header: `Activity`, then the commits and weeks shown, or why there are none.
    /// `total` is the count shown now, counting up as the cells pop in, and the whole count.
    fn head(
        &self,
        ui: &UiFont,
        total: Option<(u32, u32)>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let c = self.colors;
        let summary = match total {
            None => div(),
            Some((_, 0)) => div().text_color(c.dim).child("No activity yet"),
            Some((total, _)) => div()
                .flex()
                .items_baseline()
                .text_color(c.dim)
                .child(
                    div()
                        .font(self.mono.clone())
                        .text_color(c.text)
                        .child(thousands(total)),
                )
                .child(format!(" {}", plural(total, "commit")))
                .when(self.roomy(ui), |line| {
                    line.child(format!(" · {} weeks", self.weeks))
                }),
        };
        header(ui, c)
            .justify_between()
            .gap(ui.px(8.0))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle(cx)))
            .child(summary.text_size(ui.px(SUM_SIZE)).whitespace_nowrap())
    }

    /// Folded: one line, `Activity · 29 today · 12-day streak`, and the last seven days' cells when
    /// there is room.
    fn folded_line(&self, ui: &UiFont, cx: &mut Context<Self>) -> Stateful<Div> {
        let c = self.colors;
        let words = match &self.counts {
            None => div(),
            Some(k) if k.total(k.first) == 0 => div().child("· No activity yet"),
            Some(k) => {
                let streak = k.streak();
                div()
                    .flex()
                    .items_baseline()
                    .child("· ")
                    .child(
                        div()
                            .font(self.mono.clone())
                            .text_color(c.text)
                            .child(k.commits(k.today).to_string()),
                    )
                    .child(" today")
                    .when(streak > 0 && self.roomy(ui), |line| {
                        line.child(" · ")
                            .child(
                                div()
                                    .font(self.mono.clone())
                                    .text_color(c.text)
                                    .child(streak.to_string()),
                            )
                            .child("-day streak")
                    })
            }
        };
        let week = self
            .counts
            .as_ref()
            .filter(|_| self.inner(ui) + 2.0 * ui.scale(PAD_X) >= ui.scale(MINI_FROM))
            .map(|k| {
                let first = k.today - 6;
                let busiest = k.busiest(activity::first_day(k.today, self.weeks));
                div()
                    .flex_shrink_0()
                    .self_center()
                    .flex()
                    .gap(ui.px(2.0))
                    .children((first..first + 7).map(|day| {
                        let cell = div()
                            .size(ui.px(MINI))
                            .rounded(ui.px(MINI * CELL_ROUND))
                            .bg(c.level(activity::level(k.commits(day), busiest)));
                        if day == k.today {
                            cell.shadow(vec![ring(c.accent, ui.scale(1.0))])
                        } else {
                            cell
                        }
                    }))
            });
        header(ui, c)
            .gap(ui.px(6.0))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle(cx)))
            .child(
                words
                    .flex_1()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_size(ui.px(SUM_SIZE))
                    .text_color(c.dim),
            )
            .children(week)
    }

    /// One day's cell: `col` weeks in, `row` days into its week. `sweep` is how long since the
    /// sweeps began, while they run.
    #[allow(clippy::too_many_arguments)]
    fn cell(
        &self,
        counts: Option<&Counts>,
        day: Day,
        (col, row): (usize, usize),
        sizes: Sizes,
        (today, busiest): (Day, u32),
        (now, still, glowing, sweep): (Instant, bool, bool, Option<Duration>),
        ui: &UiFont,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = self.colors;
        let slot = div()
            .id(("activity-day", day as u64))
            .flex_shrink_0()
            .size(px(sizes.cell))
            .relative()
            .flex()
            .items_center()
            .justify_center();
        if day > today {
            return slot.into_any_element();
        }
        let commits = counts.map_or(0, |k| k.commits(day));
        let level = activity::level(commits, busiest);
        let (mut scale, opacity) = match self.shown_at {
            _ if still => (1.0, 1.0),
            None => motion::cell_in(None),
            Some(at) => {
                let turn = at + motion::CELL_STAGGER * (col + row) as u32;
                motion::cell_in(now.checked_duration_since(turn))
            }
        };
        if !still
            && let Some((at, days)) = &self.rose
            && days.contains(&day)
        {
            scale *= motion::bump(now - *at);
        }
        let size = sizes.cell * scale;
        let hovered = self.hovered == Some(day);
        // A day with commits lights up as the sweep passes, but today breathes.
        let lit = match sweep {
            Some(since) if level > 0 && day != today => motion::sweep(since, col + row),
            _ => 0.0,
        };
        let color = motion::mix(c.level(level), c.flash, SWEEP_LIFT * lit);
        let edge = hovered.then(|| ring(c.text.opacity(0.85), ui.scale(1.0)));
        let inner = div()
            .size(px(size))
            .rounded(px(size * CELL_ROUND))
            .bg(Hsla {
                a: color.a * opacity,
                ..color
            })
            .shadow(edge.into_iter().collect());
        // Today's ring, a little apart from the cell: laid first, under the cell.
        let halo = (day == today && opacity >= 1.0).then(|| {
            let reach = ui.scale(HALO_GAP + HALO_WIDTH);
            let ring = div()
                .absolute()
                .top(px(-reach))
                .left(px(-reach))
                .size(px(sizes.cell + 2.0 * reach))
                .rounded(px(sizes.cell * CELL_ROUND + reach))
                .border(ui.px(HALO_WIDTH));
            let hot = c.hot;
            if glowing {
                ring.with_animation(
                    "activity-today",
                    Animation::new(motion::GLOW)
                        .repeat()
                        .with_max_fps(BREATH_FPS),
                    move |ring, t| halo(ring, hot, motion::glow(t)),
                )
                .into_any_element()
            } else {
                halo(ring, hot, STILL).into_any_element()
            }
        });
        let card = (hovered && counts.is_some()).then(|| {
            div()
                .absolute()
                .top_0()
                .left(px(sizes.cell / 2.0))
                .size(px(0.0))
                .child(deferred(
                    anchored()
                        .anchor(Anchor::BottomCenter)
                        .offset(point(px(0.0), -ui.px(CARD_LIFT)))
                        .snap_to_window_with_margin(px(8.0))
                        .child(self.card(counts.expect("read"), day, ui)),
                ))
        });
        let on_hover =
            cx.listener(move |this, hovered: &bool, _, cx| this.hover(day, *hovered, cx));
        slot.on_hover(on_hover)
            .children(halo)
            .child(inner)
            .children(card)
            .into_any_element()
    }

    /// A day's card: its date and commits, its busiest repositories, and the tasks wrapped up.
    fn card(&self, counts: &Counts, day: Day, ui: &UiFont) -> Div {
        let c = self.colors;
        let commits = counts.commits(day);
        let number = |n: u32| {
            div()
                .font(self.mono.clone())
                .text_color(c.text)
                .child(n.to_string())
        };
        let repos = counts.repos_on(day);
        let repos = activity::grouped(&repos, NAMED);
        let wrapped = counts.wrapped(day);
        let line = || div().flex().items_baseline().text_color(c.dim);
        popover::panel(&self.theme, ui)
            .px(ui.px(9.0))
            .py(ui.px(6.0))
            .gap(ui.px(2.0))
            .text_size(ui.px(SUM_SIZE))
            .child(
                line()
                    .child(div().text_color(c.text).child(activity::label(day)))
                    .child(" · ")
                    .child(number(commits))
                    .child(format!(" {}", plural(commits, "commit"))),
            )
            .when(!repos.is_empty(), |card| {
                card.child(
                    line()
                        .gap(ui.px(8.0))
                        .children(repos.into_iter().map(|(name, n)| {
                            div()
                                .flex()
                                .items_baseline()
                                .gap(ui.px(4.0))
                                .child(name.unwrap_or("others").to_owned())
                                .child(number(n))
                        })),
                )
            })
            .when(wrapped > 0, |card| {
                card.child(
                    line()
                        .gap(ui.px(5.0))
                        .child(
                            div()
                                .size(ui.px(6.0))
                                .rounded_full()
                                .bg(c.accent)
                                .flex_shrink_0(),
                        )
                        .child(number(wrapped))
                        .child(format!(
                            "{} wrapped up",
                            if wrapped == 1 { "task" } else { "tasks" }
                        )),
                )
            })
    }
}

impl Render for ActivityView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().flex().flex_col().child(self.panel(window, cx))
    }
}

impl ActivityView {
    /// The panel, over the list's end: the mouse does not reach the cards under it.
    fn panel(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let ui = UiFont::get(cx);
        let c = self.colors;
        let panel = div()
            .id("activity")
            .occlude()
            .flex_shrink_0()
            .mx(px(MARGIN_X))
            .line_height(relative(LINE))
            .rounded(ui.px(RADIUS))
            .bg(c.panel)
            .when_some(c.shadow, |panel, color| {
                panel.shadow(vec![BoxShadow {
                    color,
                    offset: point(px(0.0), px(1.0)),
                    blur_radius: ui.px(10.0),
                    spread_radius: px(0.0),
                    inset: false,
                }])
            })
            .flex()
            .flex_col()
            .px(ui.px(PAD_X));
        if self.folded {
            return panel.py(ui.px(FOLDED_Y)).child(self.folded_line(&ui, cx));
        }
        let still = reduce_motion::on();
        let now = Instant::now();
        let sizes = self.sizes(&ui);
        let today = self
            .counts
            .as_ref()
            .map_or_else(activity::today, |k| k.today);
        let first = activity::first_day(today, sizes.weeks);
        let counts = self.counts.clone();
        let busiest = counts.as_ref().map_or(0, |k| k.busiest(first));
        // The cells pop in, then today's starts breathing; a risen cell swells.
        let popped = self
            .shown_at
            .map(|at| at + motion::CELL_STAGGER * (sizes.weeks + 6) as u32 + motion::CELL_IN);
        let popping = !still && popped.is_some_and(|end| now < end);
        let swelling = !still
            && self
                .rose
                .as_ref()
                .is_some_and(|(at, _)| now < *at + motion::BUMP);
        if !swelling {
            self.rose = None;
        }
        if popping || swelling {
            window.request_animation_frame();
        }
        let glowing =
            breathes(self.active, self.working, still) && !popping && self.shown_at.is_some();
        // In front, a sweep crosses the grid every few seconds from when the cells have popped in,
        // drawn as it goes and not again until the next; unlike the breath it needs no agent working.
        let sweep = popped
            .filter(|_| sweeps(self.active, still) && !popping && self.shown_at.is_some())
            .map(|end| now.saturating_duration_since(end));
        if let Some(since) = sweep {
            let frame = Duration::from_secs_f32(1.0 / SWEEP_FPS);
            let wait = motion::sweep_wake(since, sizes.weeks + 6, frame);
            self.wake(now + wait, now, cx);
        }
        // The total counts up as the cells pop in, on their curve.
        let total = counts.as_ref().map(|k| {
            let total = k.total(first);
            let shown = match (self.shown_at, popped) {
                (Some(at), Some(end)) if popping => {
                    let t = (now - at).as_secs_f32() / (end - at).as_secs_f32();
                    let (_, eased) = motion::cell_in(Some(motion::CELL_IN.mul_f32(t)));
                    (total as f32 * eased).round() as u32
                }
                _ => total,
            };
            (shown, total)
        });

        let months = div()
            .relative()
            .h(ui.px(MONTHS_HEIGHT))
            .text_size(ui.px(SMALL_SIZE))
            .text_color(c.dimmer)
            .whitespace_nowrap()
            .children(
                activity::months(first, sizes.weeks)
                    .into_iter()
                    .map(|(col, name)| {
                        div()
                            .absolute()
                            .top_0()
                            .left(px(col as f32 * sizes.step()))
                            .child(name)
                    }),
            );
        let mut grid = div().flex().gap(px(sizes.gap));
        for col in 0..sizes.weeks {
            let mut column = div().flex().flex_col().gap(px(sizes.gap));
            for row in 0..7 {
                let day = first + (col * 7 + row) as i64;
                column = column.child(self.cell(
                    counts.as_deref(),
                    day,
                    (col, row),
                    sizes,
                    (today, busiest),
                    (now, still, glowing, sweep),
                    &ui,
                    cx,
                ));
            }
            grid = grid.child(column);
        }
        let streak = counts.as_deref().map_or(0, Counts::streak);
        let roomy = self.roomy(&ui);
        let foot = div()
            .h(px(line(&ui, SMALL_SIZE)))
            .flex()
            .items_center()
            .justify_between()
            .gap(ui.px(8.0))
            .text_size(ui.px(SMALL_SIZE))
            .text_color(c.dimmer)
            .whitespace_nowrap()
            .child(if streak > 0 {
                div()
                    .flex()
                    .items_baseline()
                    .child(
                        div()
                            .font(self.mono.clone())
                            .text_color(c.dim)
                            .child(streak.to_string()),
                    )
                    .child("-day streak")
            } else {
                div().child(if counts.is_some() {
                    "No streak yet"
                } else {
                    ""
                })
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(ui.px(3.0))
                    .when(roomy, |legend| {
                        legend.child(div().mr(ui.px(2.0)).child("Less"))
                    })
                    .children((0..5).map(|level| {
                        div()
                            .size(ui.px(SWATCH))
                            .rounded(ui.px(SWATCH * CELL_ROUND))
                            .bg(c.level(level))
                    }))
                    .when(roomy, |legend| {
                        legend.child(div().ml(ui.px(2.0)).child("More"))
                    }),
            );
        panel
            .pt(ui.px(PAD_TOP))
            .pb(ui.px(PAD_BOTTOM))
            .gap(ui.px(ROW_GAP))
            .child(self.head(&ui, total, cx))
            .child(months)
            .child(grid)
            .child(foot)
    }
}

/// Whether today's ring breathes: only while the window is the `active` one and an agent is
/// `working`, and never with Reduce Motion on (`still`). Otherwise it shows still and asks for no
/// frames, so an idle window is not drawn again and again.
pub fn breathes(active: bool, working: bool, still: bool) -> bool {
    active && working && !still
}

/// Whether the sweep crosses the grid: whenever the window is the `active` one, busy agents or not
/// (between sweeps it asks for no frames), and never with Reduce Motion on (`still`).
pub fn sweeps(active: bool, still: bool) -> bool {
    active && !still
}

/// The room inside the panel, at the sidebar's `width`.
fn inner(width: f32, ui: &UiFont) -> f32 {
    width - 2.0 * MARGIN_X - 2.0 * ui.scale(PAD_X)
}

/// As many weeks as fit, the cells grown a little to fill the width exactly.
fn sizes(width: f32, ui: &UiFont) -> Sizes {
    let (cell, gap) = (ui.scale(CELL), ui.scale(GAP));
    let inner = inner(width, ui).max(cell);
    let weeks = activity::weeks_for(inner, cell, gap);
    Sizes {
        weeks,
        cell: ((inner + gap) / weeks as f32 - gap).min(cell * 1.25),
        gap,
    }
}

/// A line of text `size` points high at the base interface size: GPUI rounds a line's height to
/// whole points.
fn line(ui: &UiFont, size: f32) -> f32 {
    (LINE * ui.scale(size)).round()
}

/// The panel's height at the sidebar's `width`: the sidebar keeps this much room, and a gap, at
/// the end of the list it lies over (P5-70). Each row is drawn this high.
pub fn height(width: f32, ui: &UiFont, folded: bool) -> f32 {
    if folded {
        return 2.0 * ui.scale(FOLDED_Y) + line(ui, SUM_SIZE);
    }
    let sizes = sizes(width, ui);
    let grid = 7.0 * sizes.cell + 6.0 * sizes.gap;
    ui.scale(PAD_TOP)
        + line(ui, SUM_SIZE)
        + ui.scale(MONTHS_HEIGHT)
        + grid
        + line(ui, SMALL_SIZE)
        + 3.0 * ui.scale(ROW_GAP)
        + ui.scale(PAD_BOTTOM)
}

/// Where the card's outer edge is, from the sidebar's left edge: its margin.
pub fn card_left() -> f32 {
    MARGIN_X
}

/// Where the card's words start (`Activity`, the summary), from the sidebar's left edge: past its
/// margin and its side.
pub fn text_left(ui: &UiFont) -> f32 {
    MARGIN_X + ui.scale(PAD_X)
}

/// The clickable header row both shapes start with: `Activity`, brighter under the mouse.
fn header(ui: &UiFont, c: Colors) -> Stateful<Div> {
    div()
        .id("activity-head")
        .group("activity-head")
        // As high as `height` counts it.
        .h(px(line(ui, SUM_SIZE)))
        .flex()
        .items_baseline()
        .cursor_pointer()
        .child(
            div()
                .flex_shrink_0()
                .text_size(ui.px(LABEL_SIZE))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c.dimmer)
                .group_hover("activity-head", |s| s.text_color(c.dim))
                .child("Activity"),
        )
}

/// A thin ring around a cell.
fn ring(color: Hsla, width: f32) -> BoxShadow {
    BoxShadow {
        color,
        offset: point(px(0.0), px(0.0)),
        blur_radius: px(0.0),
        spread_radius: px(width),
        inset: false,
    }
}

/// Today's ring, white-hot (`hot`), `swell` (0 to 1) of the way through a breath: brighter.
fn halo(ring: Div, hot: Hsla, swell: f32) -> Div {
    ring.border_color(hot.opacity(HALO_FAINT + (1.0 - HALO_FAINT) * swell))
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
    fn each_level_is_a_step_further_than_the_last() {
        // `top` laid over the opaque `under`.
        fn over(top: Hsla, under: gpui::Rgba) -> gpui::Rgba {
            let top = gpui::Rgba::from(top);
            let at = |t: f32, u: f32| t * top.a + u * (1.0 - top.a);
            gpui::Rgba {
                r: at(top.r, under.r),
                g: at(top.g, under.g),
                b: at(top.b, under.b),
                a: 1.0,
            }
        }
        fn luminance(c: gpui::Rgba) -> f32 {
            let linear = |v: f32| {
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
        }
        for name in crate::preset::Preset::ALL.map(crate::preset::Preset::name) {
            let theme = Theme::from_config(&crate::config::Config {
                theme: Some(name.into()),
                ..crate::config::Config::default()
            })
            .unwrap();
            let base = hsla(theme.bg(|t| t.agents_bg), 1.0);
            // Over the material: about the grey under a selected card, washed with the
            // sidebar's colour as the column is; the material's light look on a light theme, as
            // a screenshot shows it (P5-175).
            let light = theme.is_light();
            let material = if light { 0xe6e6e6 } else { 0x45494a };
            let washed = motion::mix(gpui::rgb(material).into(), base, theme.frost().wash);
            for (column, frosted) in [(base, false), (washed, true)] {
                let c = Colors::of(&theme, frosted);
                // See-through as it was, but whole over the material on a light theme.
                let whole = frosted && light;
                let alpha = if whole { 1.0 } else { SEE_THROUGH };
                assert_eq!(c.panel.a, alpha, "{name}, frosted {frosted}");
                let ground = over(c.panel, column.into());
                // Over a workspace's ground it stands out as a layer on it: darker on a dark
                // theme, lighter on a light one, where a faint shadow helps it (P5-227).
                let list = over(
                    crate::sidebar::well(&theme, gpui::transparent_black()),
                    column.into(),
                );
                let sum = |c: gpui::Rgba| c.r + c.g + c.b;
                let (under, panel) = (sum(list), sum(over(c.panel, list)));
                if light {
                    assert!(panel > under, "{name}, frosted {frosted}");
                } else {
                    assert!(panel < under * 0.85, "{name}, frosted {frosted}");
                }
                assert_eq!(c.shadow.is_some(), light, "{name}, frosted {frosted}");
                // The panel's ground, then the five levels: a day without commits shows as a
                // cell, and each level stands well apart from the one below, brighter on a dark
                // theme, darker on a light one.
                let lum: Vec<f32> = std::iter::once(ground)
                    .chain(c.levels.iter().map(|&level| over(level, ground)))
                    .map(luminance)
                    .collect();
                let steps: Vec<f32> = lum
                    .windows(2)
                    .map(|pair| {
                        let (from, to) = if light {
                            (pair[1], pair[0])
                        } else {
                            (pair[0], pair[1])
                        };
                        (to + 0.05) / (from + 0.05)
                    })
                    .collect();
                assert!(
                    steps.iter().all(|&step| step >= 1.15),
                    "{name}, frosted {frosted}: {steps:.2?}"
                );
            }
        }
    }

    #[test]
    fn white_hot_goes_towards_white_only_where_the_text_is_too_dim() {
        let colors = |name: &str| {
            let theme = Theme::from_config(&crate::config::Config {
                theme: Some(name.into()),
                ..crate::config::Config::default()
            })
            .unwrap();
            Colors::of(&theme, false)
        };
        // Dune, Tide and Lagoon keep the accent mixed towards the text, the sweep's light too.
        for name in ["dune", "tide", "lagoon"] {
            let c = colors(name);
            assert_eq!(c.hot, motion::mix(c.accent, c.text, HOT), "{name}");
            assert_eq!(c.flash, motion::mix(c.accent, c.text, FLASH), "{name}");
        }
        // Kanagawa's text is hardly brighter than its accent: the busiest level goes past it.
        let c = colors("kanagawa");
        let toward_text = motion::mix(c.accent, c.text, HOT);
        assert_ne!(c.hot, toward_text);
        let rgba = |color: Hsla| gpui::Rgba::from(color);
        assert!(rgba(c.hot).g > rgba(toward_text).g && rgba(c.hot).b > rgba(toward_text).b);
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

    #[test]
    fn the_sweep_runs_in_front_whatever_the_agents_do() {
        assert!(sweeps(true, false));
        // In the background, or with Reduce Motion on: no sweep.
        assert!(!sweeps(false, false));
        assert!(!sweeps(true, true));
    }
}
