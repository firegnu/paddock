//! `Past Swarms…` (DESIGN §13 P5-270): every swarm ranch has kept, over the dimmed window like the
//! command palette. The newest come first, under the day they were started; typing finds them by
//! topic and folder, and ⏎ or a click shows one's table. Ranch is asked once, as it opens.
use crate::{
    activity::{self, Day},
    browser::cover,
    card,
    fonts::UiFont,
    footer_icon::{self, Icon},
    kind_icon, menu, popover, search,
    swarm::{self, Listed, Refusal, Tone},
    text_input::{self, Changed, TextInput},
    theme::Theme,
    view::hsla,
    window::short_dir,
};
use gpui::{
    AnyElement, App, BoxShadow, ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle,
    Focusable, FontWeight, Hsla, MouseButton, MouseDownEvent, Render, ScrollHandle, SharedString,
    Stateful, Subscription, Task, Window, div, point, prelude::*, px,
};
use std::{
    rc::Rc,
    sync::atomic::AtomicBool,
    time::{SystemTime, UNIX_EPOCH},
};

/// Sizes, in points at the base interface size: the panel, the tallest its list gets, and what is
/// left free under it.
const WIDTH: f32 = 680.0;
const LIST: f32 = 520.0;
const MARGIN: f32 = 16.0;
/// The field and the hints, which the list leaves room for.
const AROUND: f32 = 100.0;
/// How it ended, at a row's end.
const END: f32 = 108.0;

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

type Pick = fn(&crate::preset::Theme) -> crate::preset::Color;

pub enum PastSwarmsEvent {
    /// Show this one's table, by its number.
    Open(String),
    /// Start one, from the list that has none yet.
    New,
    /// Esc or a click beside it.
    Close,
}

pub struct PastSwarmsView {
    theme: Rc<Theme>,
    input: Entity<TextInput>,
    /// What was typed before an input method's words that are not picked yet.
    before: String,
    /// None until ranch has answered.
    read: Option<Result<Vec<Listed>, Refusal>>,
    /// The selected row, counting those found.
    index: usize,
    list: ScrollHandle,
    /// Its top edge, and how far below its place it is as it comes in (P5-148a).
    top: f32,
    _typing: Subscription,
    _reading: Task<()>,
}

impl EventEmitter<PastSwarmsEvent> for PastSwarmsView {}

impl Focusable for PastSwarmsView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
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

/// Whether every word of `needle` is in its topic or in its folder as the row has it: not in the
/// home folder's own name, which would be in all of them.
fn found(swarm: &Listed, needle: &str, home: Option<&str>) -> bool {
    let cwd = swarm.cwd.as_deref().unwrap_or_default();
    let text = format!("{} {}", swarm.topic, card::tilde(cwd, home));
    search::words_in(&text, needle)
}

/// The day a group is under: `Today`, `Yesterday`, `December 29`, with its year when not this one.
fn day_name(day: Day, today: Day) -> String {
    match today - day {
        0 => return "Today".into(),
        1 => return "Yesterday".into(),
        _ => {}
    }
    let (year, month, of) = activity::date(day);
    let name = format!("{} {of}", MONTHS[month as usize - 1]);
    match year == activity::date(today).0 {
        true => name,
        false => format!("{name}, {year}"),
    }
}

/// The time of day `seconds` after midnight: `5:19 PM`.
pub(crate) fn clock(seconds: i64) -> String {
    let (hour, minute) = (seconds / 3600, seconds / 60 % 60);
    let half = if hour < 12 { "AM" } else { "PM" };
    format!("{}:{minute:02} {half}", (hour + 11) % 12 + 1)
}

/// `swarms` in their order, under the days they were started on; `offset` is how far east of UTC
/// this machine is at a time.
fn by_day<'a>(
    swarms: impl Iterator<Item = &'a Listed>,
    offset: impl Fn(i64) -> i64,
) -> Vec<(Day, Vec<&'a Listed>)> {
    let mut days: Vec<(Day, Vec<&Listed>)> = Vec::new();
    for swarm in swarms {
        let started = swarm.started_at as i64;
        let on = activity::day_of(started, offset(started));
        match days.last_mut() {
            Some((day, rows)) if *day == on => rows.push(swarm),
            _ => days.push((on, vec![swarm])),
        }
    }
    days
}

/// Its topic in a line.
fn title(swarm: &Listed) -> &str {
    let line = swarm.topic.trim().lines().next();
    line.filter(|line| !line.is_empty()).unwrap_or(&swarm.id)
}

fn now() -> f64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0.0, |since| since.as_secs_f64())
}

fn home() -> Option<String> {
    std::env::var("HOME").ok()
}

impl PastSwarmsView {
    /// Asks ranch which there are, this once.
    pub fn new(theme: Rc<Theme>, cx: &mut Context<Self>) -> Self {
        let colors = colors(&theme);
        let input = cx.new(|cx| TextInput::new("", "Search past swarms", colors, cx));
        let typing = cx.subscribe(&input, |this, input, _: &Changed, cx| {
            let input = input.read(cx);
            if input.composing() {
                return;
            }
            this.before = input.text().to_owned();
            this.index = 0;
            this.list.set_offset(point(px(0.0), px(0.0)));
            cx.notify();
        });
        let read = cx
            .background_spawn(async move { swarm::list(swarm::PROGRAM, &AtomicBool::new(false)) });
        let reading = cx.spawn(async move |this, cx| {
            let read = read.await;
            let _ = this.update(cx, |this, cx| {
                this.read = Some(read);
                cx.notify();
            });
        });
        PastSwarmsView {
            theme,
            input,
            before: String::new(),
            read: None,
            index: 0,
            list: ScrollHandle::new(),
            top: 0.0,
            _typing: typing,
            _reading: reading,
        }
    }

    /// Where its top edge is, coming in over the window and once there.
    pub fn set_top(&mut self, top: f32) {
        self.top = top;
    }

    pub fn set_theme(&mut self, theme: Rc<Theme>, cx: &mut Context<Self>) {
        let colors = colors(&theme);
        self.input
            .update(cx, |input, cx| input.set_colors(colors, cx));
        self.theme = theme;
        cx.notify();
    }

    pub fn input(&self) -> &Entity<TextInput> {
        &self.input
    }

    /// Why there is no list, as the panel says it.
    pub fn trouble(&self) -> Option<String> {
        let refusal = self.read.as_ref()?.as_ref().err()?;
        Some(match refusal.no_swarm() {
            true => "This ranch has no swarm command yet. Install a newer ranch.".to_owned(),
            false => refusal.message.clone(),
        })
    }

    /// What they are found by.
    fn needle<'a>(&'a self, cx: &'a App) -> &'a str {
        let input = self.input.read(cx);
        match input.composing() {
            true => &self.before,
            false => input.text(),
        }
    }

    /// Those that what is typed finds, under their days.
    fn days(&self, cx: &App) -> Vec<(Day, Vec<&Listed>)> {
        let Some(Ok(all)) = &self.read else {
            return Vec::new();
        };
        let (home, needle) = (home(), self.needle(cx));
        let found = all
            .iter()
            .filter(|swarm| found(swarm, needle, home.as_deref()));
        by_day(found, activity::local_offset)
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        if self.input.read(cx).composing() {
            return;
        }
        let count = self.days(cx).iter().map(|(_, rows)| rows.len()).sum();
        let index = search::step(self.index, count, by);
        self.index = index;
        self.list.scroll_to_item(index);
        cx.notify();
    }

    fn open(&mut self, _: &menu::OpenSelected, _: &mut Window, cx: &mut Context<Self>) {
        if self.input.read(cx).composing() {
            return;
        }
        let days = self.days(cx);
        let selected = days.iter().flat_map(|(_, rows)| rows).nth(self.index);
        if let Some(id) = selected.map(|swarm| swarm.id.clone()) {
            cx.emit(PastSwarmsEvent::Open(id));
        }
    }

    fn cancel(&mut self, _: &menu::Cancel, _: &mut Window, cx: &mut Context<Self>) {
        if !self.input.read(cx).composing() {
            cx.emit(PastSwarmsEvent::Close);
        }
    }

    fn fg(&self, pick: Pick) -> Hsla {
        hsla(self.theme.fg(pick), 1.0)
    }

    fn field(&self, count: Option<usize>, ui: &UiFont) -> Div {
        div()
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(ui.px(10.0))
            .px(ui.px(10.0))
            .pt(ui.px(8.0))
            .pb(ui.px(10.0))
            .mb(ui.px(4.0))
            .border_b_1()
            .border_color(popover::edge_rule(&self.theme))
            .child(footer_icon::sized(
                Icon::Search,
                self.fg(|t| t.agents_dim),
                ui.scale(17.0),
            ))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .text_size(ui.px(15.0))
                    .child(self.input.clone()),
            )
            .children(count.map(|count| {
                div()
                    .flex_shrink_0()
                    .text_size(ui.px(12.0))
                    .text_color(self.fg(|t| t.agents_dimmer))
                    .child(count.to_string())
            }))
    }

    /// One of them: whether it has a conclusion, its topic over when and where, who took part and
    /// how it ended.
    fn row(
        &self,
        swarm: &Listed,
        index: usize,
        now: f64,
        ui: &UiFont,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let selected = index == self.index;
        let lit = hsla(self.theme.bg(|t| t.agent_selected), 1.0);
        let (dim, dimmer) = (self.fg(|t| t.agents_dim), self.fg(|t| t.agents_dimmer));
        let built = swarm.built();
        let builds = built.is_some();
        let (end, tone) = built.unwrap_or_else(|| {
            let (end, tone) = swarm.end();
            (end.to_owned(), tone)
        });
        let ink = match tone {
            Tone::Plain => dim,
            Tone::Work => self.fg(|t| t.agents_blue),
            Tone::Wait => self.fg(|t| t.agents_yellow),
            Tone::Bad => self.fg(|t| t.agents_red),
            Tone::Good => self.fg(|t| t.agents_green),
        };
        let (mark, color) = match swarm.has_conclusion {
            true => (Icon::Check, self.fg(|t| t.agents_green)),
            false if tone == Tone::Bad => (Icon::Minus, ink),
            false => (Icon::Minus, dimmer),
        };
        let started = swarm.started_at as i64;
        let time = clock((started + activity::local_offset(started)).rem_euclid(86_400));
        let mut facts = vec![time, swarm.length(now)];
        if let Some(cwd) = &swarm.cwd {
            facts.push(short_dir(cwd, home().as_deref()));
        }
        if let Some(groups) = swarm.groups {
            facts.insert(2, format!("{groups} groups"));
        }
        // How far one that wrote got, where its end does not say it.
        if builds && !matches!(tone, Tone::Work | Tone::Good) && swarm.parts > 0 {
            facts.insert(
                2,
                format!("{} of {} parts done", swarm.collected, swarm.parts),
            );
        }
        let kinds = swarm.kinds().into_iter().map(|kind| -> AnyElement {
            match kind_icon::of(kind) {
                Some(icon) => icon.render(ui.px(14.0), dimmer),
                None => div()
                    .size(ui.px(9.0))
                    .rounded_full()
                    .border(ui.px(1.6))
                    .border_color(dimmer)
                    .into_any_element(),
            }
        });
        let line = || {
            div()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(ui.px(12.5))
                .line_height(ui.px(18.0))
        };
        let id = swarm.id.clone();
        let selector = format!("past-swarm-{id}");
        div()
            .id(SharedString::from(selector.clone()))
            .debug_selector(move || selector)
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(ui.px(11.0))
            .px(ui.px(10.0))
            .py(ui.px(7.0))
            .rounded(ui.px(10.0))
            .cursor_pointer()
            .map(|row| match selected {
                true => row.bg(lit),
                false => row.hover(move |row| row.bg(lit.opacity(0.5))),
            })
            .child(footer_icon::sized(mark, color, ui.scale(15.0)))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .child(
                        line()
                            .text_size(ui.px(14.0))
                            .line_height(ui.px(20.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(self.fg(|t| t.bright))
                            .child(title(swarm).to_owned()),
                    )
                    .child(line().text_color(dim).child(facts.join(" · "))),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(ui.px(7.0))
                    .children(kinds),
            )
            .child(
                line()
                    .flex_shrink_0()
                    .map(|line| match builds {
                        true => line.min_w(ui.px(END)),
                        false => line.w(ui.px(END)),
                    })
                    .text_right()
                    .text_color(ink)
                    .when(matches!(tone, Tone::Good | Tone::Work), |end| {
                        end.font_weight(FontWeight::SEMIBOLD)
                    })
                    .child(end),
            )
            .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                cx.emit(PastSwarmsEvent::Open(id.clone()))
            }))
    }

    /// What is said in place of the rows.
    fn instead(&self, ui: &UiFont) -> Div {
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(ui.px(7.0))
            .px(ui.px(20.0))
            .pt(ui.px(38.0))
            .pb(ui.px(34.0))
            .text_center()
            .text_size(ui.px(13.0))
            .line_height(ui.px(20.0))
            .text_color(self.fg(|t| t.agents_dim))
    }

    /// There has never been one: what will be here, and the way to start one.
    fn never(&self, ui: &UiFont, cx: &mut Context<Self>) -> Div {
        let (bright, dim) = (self.fg(|t| t.bright), self.fg(|t| t.agents_dim));
        let start = div()
            .id("past-swarms-new")
            .debug_selector(|| "past-swarms-new".into())
            .mt(ui.px(9.0))
            .px(ui.px(13.0))
            .py(ui.px(6.0))
            .rounded(ui.px(9.0))
            .bg(self.fg(|t| t.agents_accent))
            .text_color(hsla(self.theme.bg(|t| t.agents_bg), 1.0))
            .font_weight(FontWeight::SEMIBOLD)
            .cursor_pointer()
            .hover(|start| start.opacity(0.9))
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(PastSwarmsEvent::New)))
            .child("New swarm");
        self.instead(ui)
            .child(footer_icon::sized(Icon::Swarm, dim, ui.scale(26.0)))
            .child(
                div()
                    .text_size(ui.px(15.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(bright)
                    .child("No swarms yet"),
            )
            .child("Every swarm you run is kept here, even after you close it.")
            .child(start)
    }
}

impl Render for PastSwarmsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = UiFont::get(cx);
        let now = now();
        let room = f32::from(window.viewport_size().height) - self.top - ui.scale(AROUND + MARGIN);
        let mut list = div()
            .id("past-swarms-list")
            .flex()
            .flex_col()
            .max_h(px(ui.scale(LIST).min(room).max(ui.scale(68.0))))
            .overflow_y_scroll()
            .track_scroll(&self.list);
        let mut count = None;
        let body = match &self.read {
            None => self
                .instead(&ui)
                .child("Reading past swarms…")
                .into_any_element(),
            Some(Err(_)) => self
                .instead(&ui)
                .debug_selector(|| "past-swarms-trouble".into())
                .child(
                    div()
                        .text_color(self.fg(|t| t.agents_red))
                        .child("Past swarms couldn’t be read."),
                )
                .children(self.trouble())
                .into_any_element(),
            Some(Ok(all)) if all.is_empty() => self.never(&ui, cx).into_any_element(),
            Some(Ok(_)) => {
                let now_day = now as i64;
                let today = activity::day_of(now_day, activity::local_offset(now_day));
                let mut index = 0;
                for (day, swarms) in self.days(cx) {
                    let mut name = Some(
                        div()
                            .flex_shrink_0()
                            .px(ui.px(10.0))
                            .pt(ui.px(9.0))
                            .pb(ui.px(3.0))
                            .text_size(ui.px(12.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(self.fg(|t| t.agents_dimmer))
                            .child(day_name(day, today)),
                    );
                    for swarm in swarms {
                        // The day's name is one child with its first row: scrolling shows both.
                        list = list.child(
                            div()
                                .flex_shrink_0()
                                .children(name.take())
                                .child(self.row(swarm, index, now, &ui, cx)),
                        );
                        index += 1;
                    }
                }
                count = Some(index);
                match index {
                    0 => {
                        let typed = self.needle(cx).trim();
                        self.instead(&ui)
                            .debug_selector(|| "past-swarms-none".into())
                            .child(format!("No swarm matches “{typed}”."))
                            .into_any_element()
                    }
                    _ => list.into_any_element(),
                }
            }
        };
        let hints = [("↑↓", "move"), ("↵", "open"), ("esc", "close")];
        let panel = div()
            .id("past-swarms")
            .debug_selector(|| "past-swarms".into())
            .w_full()
            .max_w(ui.px(WIDTH))
            .p(ui.px(8.0))
            .flex()
            .flex_col()
            .rounded(ui.px(14.0))
            .border_1()
            .border_color(self.fg(|t| t.agents_rule))
            .bg(popover::ground(&self.theme))
            .shadow(vec![BoxShadow {
                color: gpui::black().opacity(self.theme.shade(0.5)),
                offset: point(px(0.0), px(24.0)),
                blur_radius: px(60.0),
                spread_radius: px(0.0),
                inset: false,
            }])
            .text_color(self.fg(|t| t.agents_text))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(self.field(count, &ui))
            .child(body)
            .when(count.is_some(), |panel| {
                panel.child(popover::hints(&self.theme, &ui, &hints))
            });
        // Only it takes clicks while it is open; one beside it closes it.
        div()
            .key_context(menu::PALETTE)
            .on_action(cx.listener(|this, _: &menu::SelectNext, _, cx| this.step(1, cx)))
            .on_action(cx.listener(|this, _: &menu::SelectPrevious, _, cx| this.step(-1, cx)))
            .on_action(cx.listener(Self::open))
            .on_action(cx.listener(Self::cancel))
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .flex_col()
            .items_center()
            .pt(px(self.top))
            .px(ui.px(MARGIN))
            .bg(gpui::black().opacity(self.theme.shade(0.35)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _: &MouseDownEvent, _, cx| cx.emit(PastSwarmsEvent::Close)),
            )
            .child(panel)
            // It dims the whole window, the Browser's page and all.
            .child(cover())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(id: &str, started: f64) -> Listed {
        Listed {
            id: id.into(),
            started_at: started,
            ..Listed::default()
        }
    }

    #[test]
    fn swarms_are_under_the_days_they_started_on_here() {
        let hour = 3600.0;
        // 15:30 and 16:30 in Greenwich are two days eight hours to the east.
        let swarms = [
            at("c", 40.0 * hour + 0.5),
            at("b", 16.5 * hour),
            at("a", 15.5 * hour),
        ];
        let grouped = |offset: i64| -> Vec<(Day, Vec<&str>)> {
            let days = by_day(swarms.iter(), |_| offset).into_iter();
            days.map(|(day, all)| (day, all.iter().map(|one| &*one.id).collect()))
                .collect()
        };
        assert_eq!(grouped(0), [(1, vec!["c"]), (0, vec!["b", "a"])]);
        assert_eq!(
            grouped(8 * 3600),
            [(2, vec!["c"]), (1, vec!["b"]), (0, vec!["a"])]
        );
    }

    #[test]
    fn days_and_times_are_said_as_people_do() {
        // 2026-12-31.
        let today = 20818;
        assert_eq!(activity::date(today), (2026, 12, 31));
        let names = [0, 1, 2, 364, 365].map(|ago| day_name(today - ago, today));
        assert_eq!(
            names,
            [
                "Today",
                "Yesterday",
                "December 29",
                "January 1",
                "December 31, 2025"
            ]
        );
        let times = [0, 9 * 60, 11 * 3600 + 2400, 12 * 3600, 17 * 3600 + 1199];
        assert_eq!(
            times.map(clock),
            ["12:00 AM", "12:09 AM", "11:40 AM", "12:00 PM", "5:19 PM"]
        );
    }

    #[test]
    fn a_swarm_is_found_by_its_topic_and_its_folder() {
        let swarm = Listed {
            topic: "Which PANE has it?\n右侧栏的网页".into(),
            cwd: Some("/Users/me/work/paddock".into()),
            ..Listed::default()
        };
        let home = Some("/Users/me");
        for needle in [
            "",
            "pane",
            "has which",
            "网页",
            "paddock",
            "~/work",
            "pane padd",
        ] {
            assert!(found(&swarm, needle, home), "{needle:?}");
        }
        for needle in ["panes", "saddle", "pane saddle", "Users", "me"] {
            assert!(!found(&swarm, needle, home), "{needle:?}");
        }
        // Without a folder.
        assert!(found(&at("a", 0.0), "", home) && !found(&at("a", 0.0), "~", home));
    }
}
