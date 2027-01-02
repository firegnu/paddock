//! The page of a swarm that writes its task (DESIGN §13 P5-274b), as the mockup
//! `docs/设计稿/P5-274b-圆桌上看分工/swarm.html` has it (its 甲): how far it is and who is there, a
//! row for each part, and under them what its lead waits for the user to decide; beside them the
//! board, or once it is over what came of it.
use super::*;
use crate::swarm_build::{AGENTS, Ask, Bounds, Decision, Job, MINUTES, MINUTES_STEP, STAY};

/// Sizes at the base interface size: what the rows keep from the page's right side, a row's number
/// and the arrow at its end, and the panel with the limits.
const RIGHT: f32 = 28.0;
const NUMBER: f32 = 26.0;
pub(super) const NUMBER_SMALL: f32 = 22.0;
const ARROW: f32 = 15.0;
const LIMITS: f32 = 300.0;
/// A line of why the lead asks, and the most of them; more of them scroll.
const WHY_LINE: f32 = 22.0;
const WHY_LINES: f32 = 6.0;

impl SwarmView {
    /// All but the board: the stage of one that writes.
    pub(super) fn build(
        &self,
        swarm: &Swarm,
        wide: f32,
        window: Size<Pixels>,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> Div {
        let ui = &look.ui;
        let timed = self.desk.timed;
        let wide = wide - SIDE - RIGHT;
        let asks = swarm.asks();
        let reading = swarm.live() && swarm.jobs.is_empty();
        let rows: Vec<_> = (swarm.jobs.iter())
            .map(|job| match timed {
                true => self.job_row(swarm, job, wide, look, cx),
                false => self.part_row(swarm, job, look, cx),
            })
            .collect();
        let under_way = (!swarm.planned() && !reading).then(|| self.under_way(swarm, look, cx));
        let writers = (swarm.planned()).then(|| self.writers(swarm, look, cx));
        let here = (!swarm.planned()).then(|| match timed {
            true => self.timeline(swarm, wide, look, cx),
            false => self.here(swarm, look, cx),
        });
        let asked = asks.map(|ask| match ask.kind.as_str() {
            "plan" if self.picked() => self.ask_picks(swarm, ask, look, cx),
            "plan" => self.ask_plan(swarm, ask, look, cx),
            _ => self.ask_more(swarm, ask, look, cx),
        });
        let menu = (self.desk.picking.as_ref().filter(|_| swarm.planned()))
            .map(|whose| self.pick_menu(swarm, whose, window, look, cx));
        div()
            .debug_selector(|| "swarm-table".into())
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .child(self.head(swarm, look, cx))
            .child(
                div()
                    .id("swarm-parts")
                    .track_scroll(&self.desk.rows)
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .pl(ui.px(SIDE))
                    .pr(ui.px(RIGHT))
                    .pt(ui.px(20.0))
                    .pb(ui.px(20.0))
                    .flex()
                    .flex_col()
                    .gap(ui.px(if timed { 1.0 } else { 8.0 }))
                    .children(writers)
                    .children(under_way)
                    .children(here)
                    .when(reading && asks.is_none(), |list| {
                        list.child(self.reading(swarm, look))
                    })
                    .children(rows),
            )
            .children(asked)
            .children(menu)
    }

    /// Before there is a plan.
    fn reading(&self, swarm: &Swarm, look: &Look) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        let high = ui.scale(34.0);
        let horse = match crate::reduce_motion::on() || swarm.lost() {
            true => gallop::horse(None, ink.blue, ink.ground, high).into_any_element(),
            false => div()
                .with_animation(
                    "swarm-reading",
                    Animation::new(gallop::STRIDE)
                        .repeat_synced()
                        .with_max_fps(20.0),
                    move |field, t| field.child(gallop::horse(Some(t), ink.blue, ink.ground, high)),
                )
                .into_any_element(),
        };
        div()
            .debug_selector(|| "swarm-reading".into())
            .pt(ui.px(96.0))
            .flex()
            .flex_col()
            .items_center()
            .text_center()
            .gap(ui.px(7.0))
            .text_size(ui.px(SAID))
            .line_height(ui.px(21.0))
            .text_color(ink.dim)
            .child(horse)
            .child(
                div()
                    .text_size(ui.px(15.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(ink.bright)
                    .child("Reading the code"),
            )
            .child("The plan shows up here. Nobody writes until you start it.")
    }

    /// How many parts are in, and how many agents and minutes that takes, which a click changes.
    fn under_way(&self, swarm: &Swarm, look: &Look, cx: &mut Context<Self>) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        let (done, all) = swarm.done_of();
        let share = match all {
            0 => 0.0,
            all => done as f32 / all as f32,
        };
        let gone = (swarm.elapsed / 60.0) as u64;
        let wrote = swarm.wrote(self.facts.now).filter(|_| self.desk.timed);
        let wrote = wrote.filter(|_| !swarm.live()).map(|wrote| {
            let took = swarm.took();
            let over = match swarm.end_reason.as_deref() {
                Some("done") => format!("finished in {took}"),
                Some("timeout") => format!("out of time after {}", swarm.minutes),
                _ => format!("stopped after {took}"),
            };
            div()
                .debug_selector(|| "swarm-wrote".into())
                .min_w(px(0.0))
                .child(format!("{wrote} min of writing, {over}"))
        });
        let time = match swarm.live() {
            false if wrote.is_some() => div().into_any_element(),
            false => div()
                .flex_shrink_0()
                .child(match swarm.end_reason.as_deref() {
                    Some("timeout") => format!("{} min, out of time", swarm.minutes),
                    _ => format!("Took {} min", swarm.took()),
                })
                .into_any_element(),
            // With the program behind it gone ranch takes no others.
            true if swarm.lost() => div()
                .flex_shrink_0()
                .child(format!("{gone} of {} min", swarm.minutes))
                .into_any_element(),
            true => {
                let open = self.desk.limits;
                let place = self.desk.pill.clone();
                let measured = canvas(move |bounds, _, _| place.set(bounds), |_, _, _, _| ());
                let words = format!(
                    "{} of {} agents · {gone} of {} min",
                    swarm.here, swarm.most, swarm.minutes
                );
                div()
                    .id("swarm-limits")
                    .debug_selector(|| "swarm-limits".into())
                    .relative()
                    .flex_shrink_0()
                    .px(ui.px(10.0))
                    .py(ui.px(3.0))
                    .rounded_full()
                    .bg(ink.text.opacity(if open { 0.16 } else { 0.08 }))
                    .text_color(ink.text)
                    .cursor_pointer()
                    .hover(|pill| pill.bg(ink.text.opacity(0.16)).text_color(ink.bright))
                    .on_click(
                        cx.listener(move |this, _: &ClickEvent, _, cx| this.hang_limits(!open, cx)),
                    )
                    .child(measured.absolute().inset_0())
                    .child(words)
                    .into_any_element()
            }
        };
        let panel = (self.desk.limits && swarm.live() && !swarm.lost())
            .then(|| deferred(self.limits_panel(swarm, look, cx)).with_priority(1));
        div()
            .debug_selector(|| "swarm-progress".into())
            .relative()
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(ui.px(10.0))
            .text_size(ui.px(13.0))
            .line_height(ui.px(20.0))
            .text_color(ink.dim)
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .gap(ui.px(4.0))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(ink.bright)
                            .child(format!("{done} of {all}")),
                    )
                    .child("done"),
            )
            .children(wrote)
            .child(match self.desk.timed {
                true => div().flex_1(),
                false => div()
                    .flex_1()
                    .min_w(ui.px(20.0))
                    .h(ui.px(5.0))
                    .rounded_full()
                    .bg(ink.text.opacity(0.16))
                    .child(
                        div()
                            .h_full()
                            .w(relative(share))
                            .rounded_full()
                            .bg(ink.green),
                    ),
            })
            .child(time)
            .children(panel)
    }

    /// Whether the window of `member` can be shown.
    pub(super) fn there(swarm: &Swarm, member: &Member) -> bool {
        Self::opens(swarm, member) && member.here() && !member.unborn()
    }

    /// Who is there and at what; a click opens their window.
    fn here(&self, swarm: &Swarm, look: &Look, cx: &mut Context<Self>) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        let seats = swarm.seats().into_iter();
        // Once it is over ranch has ended them all, and only those let go before are told apart.
        let seats = seats.filter(|member| match swarm.live() {
            true => member.leader() || member.here(),
            false => member.state != "dismissed",
        });
        let chips = seats.map(|member| {
            let (words, tone) = swarm.at(member);
            let waits = tone == Tone::Wait;
            let free = swarm.live() && !member.leader() && member.job.is_none();
            let agent = member.agent.clone();
            let id = format!("swarm-who-{}", member.id);
            let of = id.clone();
            let about = swarm.about(member);
            let tip = Tip::new(about, &self.theme, ui);
            div()
                .id(SharedString::from(id))
                .debug_selector(move || of)
                .flex()
                .items_center()
                .gap(ui.px(7.0))
                .pl(ui.px(7.0))
                .pr(ui.px(10.0))
                .py(ui.px(4.0))
                .rounded_full()
                .border_1()
                .map(|chip| match waits {
                    true => chip
                        .border_color(ink.yellow.opacity(0.8))
                        .bg(ink.yellow.opacity(0.13)),
                    false => chip
                        .border_color(ink.text.opacity(0.0))
                        .bg(ink.text.opacity(0.08)),
                })
                .when(free, |chip| chip.opacity(0.75))
                .text_size(ui.px(13.0))
                .line_height(ui.px(18.0))
                .text_color(ink.bright)
                .whitespace_nowrap()
                .tooltip(move |_, cx| cx.new(|_| tip.clone()).into())
                .when(Self::there(swarm, member), |chip| {
                    chip.cursor_pointer()
                        .hover(|chip| chip.bg(ink.text.opacity(0.16)))
                        .on_click(
                            cx.listener(move |this, _: &ClickEvent, _, cx| this.open(&agent, cx)),
                        )
                })
                .child(look.icon(&member.id, ARROW, &self.theme, None))
                .child(member.name().to_owned())
                .when(!words.is_empty(), |chip| {
                    chip.child(
                        div()
                            .text_size(ui.px(SMALL))
                            .text_color(toned(tone, ink))
                            .child(words),
                    )
                })
        });
        let chips: Vec<_> = chips.collect();
        div()
            .flex_shrink_0()
            .flex()
            .flex_wrap()
            .gap(ui.px(6.0))
            .mb(ui.px(4.0))
            .children(chips)
    }

    /// A part's number in the colour of how far it is, or that it is in.
    pub(super) fn part_number(&self, job: &Job, tone: Tone, size: f32, look: &Look) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        let color = toned(tone, ink);
        div()
            .flex_shrink_0()
            .size(ui.px(size))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .border(ui.px(1.5))
            .border_color(ink.text.opacity(0.0))
            .text_size(ui.px(SMALL))
            .line_height(ui.px(16.0))
            .font_weight(FontWeight::SEMIBOLD)
            .map(|number| match tone {
                _ if self.swarm().is_some_and(Swarm::planned) => {
                    number.bg(ink.text.opacity(0.08)).text_color(ink.dim)
                }
                Tone::Plain => number.bg(ink.text.opacity(0.08)).text_color(ink.dim),
                Tone::Work => number.border_color(ink.blue).text_color(ink.blue),
                Tone::Wait => number.bg(ink.yellow).text_color(on(ink.yellow, ink)),
                _ => number.bg(color.opacity(0.18)).text_color(color),
            })
            .map(|number| match job.collected() {
                true => number.child(footer_icon::sized(
                    Icon::Check,
                    ink.green,
                    ui.scale(size * 0.54),
                )),
                false => number.child(job.n.to_string()),
            })
    }

    /// One part: its number, what it is, who does it and how far that is; open, all there is.
    fn part_row(
        &self,
        swarm: &Swarm,
        job: &Job,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (ui, ink) = (&look.ui, look.ink);
        let planned = swarm.planned();
        let (words, tone) = swarm.stands(job);
        let waits = tone == Tone::Wait;
        let open = self.desk.open == Some(job.n);
        let color = toned(tone, ink);
        let n = job.n;
        let number = self.part_number(job, tone, NUMBER, look).mt(ui.px(7.0));
        let title = div()
            .text_size(ui.px(14.5))
            .line_height(ui.px(20.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(if job.dropped() { ink.dim } else { ink.bright })
            .when(job.dropped(), |title| title.line_through())
            .child(job.title.clone());
        let later = job.later().then(|| {
            div()
                .flex_shrink_0()
                .text_size(ui.px(TINY))
                .line_height(ui.px(20.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(ink.accent)
                .child("added later")
        });
        let (says, under) = match planned {
            true => {
                let after: Vec<_> = job.after.iter().map(usize::to_string).collect();
                let after = (!after.is_empty()).then(|| format!("after {}", after.join(", ")));
                let after = after.map(|after| div().text_color(ink.dim).child(after));
                (after, None)
            }
            false => {
                let begun = job.state == "working" && !swarm.held(job);
                let writes = begun && !waits;
                let says = div()
                    .flex()
                    .items_center()
                    .gap(ui.px(6.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(color)
                    .when(writes && swarm.live(), |says| {
                        says.child(horse(format!("swarm-writes-{n}"), ink.blue, ink.ground, ui))
                    })
                    .child(words);
                let member = swarm.on(job).filter(|_| begun);
                let since = member.and_then(|member| self.facts.doings.get(&member.agent)?.since);
                let time = since.map(|since| {
                    let gone = (self.facts.now - since).max(0.0) / 60.0;
                    format!("{}m", (gone as u64).max(1))
                });
                (Some(says), time.or_else(|| job.sent_back()))
            }
        };
        let note = self.part_note(swarm, job, open, look);
        let arrow = if open { Icon::Up } else { Icon::Down };
        let row = div()
            .id(("swarm-part", n))
            .debug_selector(move || format!("swarm-part-{n}"))
            .flex_shrink_0()
            .flex()
            .gap(ui.px(14.0))
            .pl(ui.px(13.0))
            .pr(ui.px(10.0))
            .py(ui.px(9.0))
            .rounded(ui.px(14.0))
            .border_1()
            .map(|row| match tone {
                _ if planned => row.border_color(ink.text.opacity(0.1)),
                Tone::Wait => row
                    .border_color(ink.yellow.opacity(0.8))
                    .bg(ink.yellow.opacity(0.1)),
                Tone::Bad => row.border_color(ink.red.opacity(0.5)),
                _ => row.border_color(ink.text.opacity(0.1)),
            })
            .when(job.dropped(), |row| row.opacity(0.7))
            .cursor_pointer()
            .when(!waits, |row| {
                row.hover(|row| row.bg(ink.text.opacity(0.05)))
            })
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.unfold(n, cx)));
        let small = || {
            div()
                .text_size(ui.px(SMALL))
                .line_height(ui.px(19.0))
                .text_color(ink.dim)
        };
        row.child(number).child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .child(
                    div()
                        .flex()
                        .gap(ui.px(12.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .gap_x(ui.px(8.0))
                                        .child(title)
                                        .children(later),
                                )
                                .child(self.part_by(swarm, job, look, cx)),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .flex_col()
                                .items_end()
                                .text_size(ui.px(13.0))
                                .line_height(ui.px(20.0))
                                .whitespace_nowrap()
                                .children(says)
                                .children(under.map(|under| small().child(under))),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .h(ui.px(39.0))
                                .flex()
                                .items_center()
                                .child(footer_icon::sized(arrow, ink.dimmer, ui.scale(ARROW))),
                        ),
                )
                .children(note)
                .children(open.then(|| self.part_more(swarm, job, look, cx))),
        )
    }

    /// Under a part's title: who does it, and in the plan what they run on.
    fn part_by(&self, swarm: &Swarm, job: &Job, look: &Look, cx: &mut Context<Self>) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        let line = div()
            .flex()
            .items_center()
            .gap(ui.px(6.0))
            .text_size(ui.px(SMALL))
            .line_height(ui.px(19.0))
            .text_color(ink.dim);
        let Some(id) = job.member.as_deref() else {
            return line.child(match swarm.live() && !swarm.planned() && !job.dropped() {
                true => "The lead is finding someone.",
                false => "Nobody yet",
            });
        };
        if swarm.planned() {
            return line.child(self.part_writer(swarm, job, id, look, cx));
        }
        line.child(look.icon(id, 13.0, &self.theme, None))
            .child(div().flex_shrink_0().child(swarm::name(id).to_owned()))
    }

    /// What is to be known of a part without opening it: that it waits for the user, what is wrong
    /// with it, and where what was not finished is.
    pub(super) fn part_note(
        &self,
        swarm: &Swarm,
        job: &Job,
        open: bool,
        look: &Look,
    ) -> Option<Div> {
        let (ui, ink) = (&look.ui, look.ink);
        let note = div()
            .mt(ui.px(5.0))
            .text_size(ui.px(13.0))
            .line_height(ui.px(19.0));
        if swarm.live() && swarm.on(job).is_some_and(Member::stuck) {
            let words = "It is asking something in its own window. Open it to answer.";
            return Some(note.text_color(ink.text).child(words));
        }
        let why = job.problem.trim();
        if !swarm.live() && job.state == "stopped" {
            let branch = job.branch.as_deref()?;
            let words = format!("Its work is kept on {branch}");
            return Some(note.text_color(ink.dim).child(words));
        }
        if why.is_empty() || job.collected() {
            return None;
        }
        // All of it once the row is open.
        let note = match job.state == "stuck" {
            true => note.text_color(ink.text),
            false => note.text_color(ink.dim),
        };
        Some(match open {
            true => note.child(why.to_owned()),
            false => note.line_clamp(2).child(why.to_owned()),
        })
    }

    /// The rest of a part, once its row is open, and what can be done about who does it.
    pub(super) fn part_more(
        &self,
        swarm: &Swarm,
        job: &Job,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        let fact = |label: &str, words: String| {
            div()
                .flex()
                .gap(ui.px(8.0))
                .child(
                    div()
                        .flex_shrink_0()
                        .w(ui.px(96.0))
                        .text_color(ink.dim)
                        .child(label.to_owned()),
                )
                .child(div().flex_1().min_w(px(0.0)).child(words))
        };
        let files = |label: &str, files: &[String]| {
            (!files.is_empty()).then(|| fact(label, files.join(", ")))
        };
        let detail = job.detail.trim();
        let report = job.report.trim();
        let member = swarm.on(job).filter(|member| Self::there(swarm, member));
        let acts = member.filter(|_| swarm.live()).map(|member| {
            let (id, name) = (member.id.clone(), member.name().to_owned());
            let agent = member.agent.clone();
            if self.desk.stopping.as_ref() == Some(&id) {
                return self.stop_one(id, &name, look, cx);
            }
            div()
                .flex()
                .gap(ui.px(8.0))
                .child(
                    button("swarm-one-open", format!("Open {name}"), ui, ink).on_click(
                        cx.listener(move |this, _: &ClickEvent, _, cx| {
                            cx.stop_propagation();
                            this.open(&agent, cx)
                        }),
                    ),
                )
                .when(!swarm.lost(), |acts| {
                    let stop = button("swarm-one-stop", format!("Stop {name}"), ui, ink);
                    acts.child(
                        stop.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            cx.stop_propagation();
                            this.ask_one(Some(id.clone()), cx)
                        })),
                    )
                })
        });
        div()
            .debug_selector(|| "swarm-part-more".into())
            .mt(ui.px(8.0))
            .pt(ui.px(8.0))
            .border_t_1()
            .border_color(ink.text.opacity(0.1))
            .flex()
            .flex_col()
            .gap(ui.px(5.0))
            .text_size(ui.px(13.0))
            .line_height(ui.px(20.0))
            .text_color(ink.text)
            .when(!detail.is_empty(), |more| more.child(detail.to_owned()))
            .children(
                (self.desk.timed)
                    .then(|| job.sent_back())
                    .flatten()
                    .map(|back| {
                        let back = back.replacen('s', "S", 1);
                        div().text_color(ink.dim).child(back)
                    }),
            )
            .children(files("Likely files", &job.files_hint))
            .children(files("Changing now", &job.files))
            .children(job.branch.clone().map(|branch| fact("Branch", branch)))
            .when(!report.is_empty(), |more| {
                more.child(fact("Handed in", report.to_owned()))
            })
            .children(acts.map(|acts| acts.mt(ui.px(4.0))))
    }

    /// Whether to end the agent of `member`, asked once more in the place of what asked.
    fn stop_one(&self, id: String, name: &str, look: &Look, cx: &mut Context<Self>) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        let sending = matches!(&self.desk.sending, Some(Decision::StopOne(one)) if *one == id);
        let refused = match &self.desk.refused {
            Some((Decision::StopOne(one), why)) if *one == id => Some(why),
            _ => None,
        };
        let (words, color) = match (sending, refused) {
            (true, _) => (format!("Stopping {name}…"), ink.dim),
            (_, Some(why)) => (format!("Couldn’t stop {name}. {why}"), ink.red),
            _ => {
                let words = "What it wrote is kept, and the lead finds someone else for its part.";
                (words.to_owned(), ink.dim)
            }
        };
        let words = div().flex_1().min_w(px(0.0)).text_color(color).child(words);
        let row = div().flex().items_center().gap(ui.px(8.0));
        row.child(words).when(!sending, |row| {
            row.child(
                button("swarm-one-yes", "Stop it", ui, ink).on_click(cx.listener(
                    move |this, _: &ClickEvent, _, cx| {
                        cx.stop_propagation();
                        this.decide(Decision::StopOne(id.clone()), cx)
                    },
                )),
            )
            .child(
                button("swarm-one-no", "Keep going", ui, ink).on_click(cx.listener(
                    |this, _: &ClickEvent, _, cx| {
                        cx.stop_propagation();
                        this.ask_one(None, cx)
                    },
                )),
            )
        })
    }

    /// The box under the parts with what the lead waits for.
    pub(super) fn ask_box(&self, n: usize, look: &Look) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        div()
            .debug_selector(move || format!("swarm-plan-{n}"))
            .flex_shrink_0()
            .ml(ui.px(SIDE))
            .mr(ui.px(RIGHT))
            .mb(ui.px(20.0))
            .px(ui.px(16.0))
            .py(ui.px(13.0))
            .flex()
            .flex_col()
            .gap(ui.px(11.0))
            .rounded(ui.px(16.0))
            .border_1()
            .border_color(ink.yellow.opacity(0.7))
            .bg(ink.yellow.opacity(0.09))
            .text_size(ui.px(SAID))
            .line_height(ui.px(WHY_LINE))
            .text_color(ink.text)
    }

    /// Why the lead asks, in its words.
    fn why(&self, ask: &Ask, ui: &UiFont) -> Option<Stateful<Div>> {
        let why = ask.text.trim();
        (!why.is_empty()).then(|| {
            div()
                .id("swarm-why")
                .max_h(ui.px(WHY_LINES * WHY_LINE))
                .overflow_y_scroll()
                .child(why.to_owned())
        })
    }

    /// What is under its buttons' left: what happened to the last answer, else `words`.
    pub(super) fn beside_acts(&self, n: usize, words: (String, Hsla), look: &Look) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        let undecided = self.undecided(n);
        let refused = undecided.is_some();
        let (words, color) = undecided.map_or(words, |why| (why, ink.red));
        div()
            .when(refused, |said| {
                said.debug_selector(|| "swarm-undecided".into())
            })
            .flex_1()
            .min_w(ui.px(190.0))
            .text_size(ui.px(13.0))
            .line_height(ui.px(19.0))
            .text_color(color)
            .child(words)
    }

    /// The plan: start it, perhaps under other limits, or have it made another way.
    fn ask_plan(&self, swarm: &Swarm, ask: &Ask, look: &Look, cx: &mut Context<Self>) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        let n = ask.n;
        let bounds = self.reset(swarm);
        let needs = swarm.needs();
        let few = self.limits(swarm).0 < needs;
        let sending = self.desk.sending.is_some();
        let limits = div()
            .flex()
            .flex_wrap()
            .gap_x(ui.px(22.0))
            .gap_y(ui.px(8.0))
            .children(self.steppers(swarm, MINUTES.start() / MINUTES_STEP, look, cx));
        let words = match few {
            true => {
                let words =
                    format!("This plan needs {needs} agents. The lead will split it again.");
                (words, ink.yellow)
            }
            false => ("Nobody writes until you start it.".to_owned(), ink.dim),
        };
        let row = || {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(ui.px(8.0))
                .child(self.beside_acts(n, words.clone(), look))
        };
        let split = self.desk.splitting;
        let acts = row()
            .when(!split, |row| {
                row.child(
                    button("swarm-split", "Split it another way…", ui, ink).on_click(cx.listener(
                        |this, _: &ClickEvent, window, cx| this.split_anew(true, window, cx),
                    )),
                )
            })
            .child(match (sending, few) {
                (true, _) => amber("swarm-start", "Sending…", ui, ink).opacity(0.6),
                // Only ranch's limit: with fewer agents than it needs the plan is void.
                (_, true) => amber("swarm-start", "Split it again", ui, ink).on_click(cx.listener(
                    move |this, _: &ClickEvent, _, cx| this.decide(Decision::Limit(bounds), cx),
                )),
                (_, false) => amber("swarm-start", "Start", ui, ink).on_click(cx.listener(
                    move |this, _: &ClickEvent, _, cx| {
                        this.decide(Decision::Approve(n, bounds), cx)
                    },
                )),
            });
        self.ask_box(n, look)
            .children(self.why(ask, ui))
            .children(split.then(|| self.split_field(n, look, cx)))
            .child(limits)
            .child(acts)
    }

    /// The box with what is typed about the plan.
    pub(super) fn words_field(&self, look: &Look, cx: &App) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        let keys = self.desk.words.focus_handle(cx);
        div()
            .flex()
            .items_end()
            .gap(ui.px(8.0))
            .pl(ui.px(12.0))
            .pr(ui.px(6.0))
            .py(ui.px(6.0))
            .rounded(ui.px(12.0))
            .border_1()
            .border_color(ink.text.opacity(0.14))
            .bg(ink.float)
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
                window.focus(&keys, cx);
            })
            .child(
                div()
                    .id("swarm-split-words")
                    .debug_selector(|| "swarm-split-words".into())
                    .flex_1()
                    .min_w(px(0.0))
                    .my(ui.px(4.0))
                    .max_h(ui.px(TYPED_LINE * 4.0))
                    .overflow_y_scroll()
                    .line_height(ui.px(TYPED_LINE))
                    .cursor_text()
                    .child(self.desk.words.clone()),
            )
    }

    /// Where it is typed what should be different about the plan `n`.
    fn split_field(&self, n: usize, look: &Look, cx: &mut Context<Self>) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        let words = self.desk.words.read(cx);
        let ready = !words.text().trim().is_empty() && self.desk.sending.is_none();
        let send = match ready {
            true => chief("swarm-split-send", "Send", ui, ink)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.send_split(n, cx))),
            false => button("swarm-split-send", "Send", ui, ink)
                .text_color(ink.dimmer)
                .cursor_default(),
        };
        self.words_field(look, cx)
            .on_action(
                cx.listener(move |this, _: &chat_view::SendMessage, _, cx| this.send_split(n, cx)),
            )
            .on_action(cx.listener(|this, _: &chat_view::Escape, window, cx| {
                if !this.desk.words.read(cx).composing() {
                    this.split_anew(false, window, cx);
                }
            }))
            .child(button("swarm-split-cancel", "Cancel", ui, ink).on_click(
                cx.listener(|this, _: &ClickEvent, window, cx| this.split_anew(false, window, cx)),
            ))
            .child(send)
    }

    /// More agents or more time: yes, or no more than there is.
    fn ask_more(&self, swarm: &Swarm, ask: &Ask, look: &Look, cx: &mut Context<Self>) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        let n = ask.n;
        let (most, minutes) = (swarm.most, swarm.minutes);
        let agents = (ask.agents > most).then_some(ask.agents);
        let longer = (ask.minutes > minutes).then_some(ask.minutes);
        let (title, stay, allow) = match (agents, longer) {
            (Some(agents), None) => (
                format!("The lead wants {agents} agents instead of {most}"),
                format!("Stay at {most}"),
                format!("Allow {agents}"),
            ),
            (None, Some(longer)) => (
                format!("The lead wants {longer} minutes instead of {minutes}"),
                format!("Stay at {minutes} min"),
                format!("Allow {longer} min"),
            ),
            (Some(agents), Some(longer)) => (
                format!("The lead wants {agents} agents and {longer} minutes"),
                format!("Stay at {most} and {minutes} min"),
                "Allow both".to_owned(),
            ),
            (None, None) => (
                "The lead asks for your OK".to_owned(),
                "No".to_owned(),
                "Allow it".to_owned(),
            ),
        };
        let meanwhile = match swarm.phase.as_str() {
            "planning" => "Nobody writes yet.",
            _ => "The others keep writing meanwhile.",
        };
        let sending = self.desk.sending.is_some();
        let acts = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(ui.px(8.0))
            .child(self.beside_acts(n, (meanwhile.to_owned(), ink.dim), look))
            .when(!sending, |row| {
                row.child(button("swarm-stay", stay, ui, ink).on_click(cx.listener(
                    move |this, _: &ClickEvent, _, cx| {
                        this.decide(Decision::Reject(n, STAY.into()), cx)
                    },
                )))
                .child(amber("swarm-allow", allow, ui, ink).on_click(cx.listener(
                    move |this, _: &ClickEvent, _, cx| {
                        this.decide(Decision::Approve(n, Bounds::default()), cx)
                    },
                )))
            })
            .when(sending, |row| {
                row.child(amber("swarm-allow", "Sending…", ui, ink).opacity(0.6))
            });
        self.ask_box(n, look)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(ui.px(3.0))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(ink.bright)
                            .child(title),
                    )
                    .children(self.why(ask, ui)),
            )
            .child(acts)
    }

    /// The two limits, each with − and + either side; no fewer minutes than `least` steps.
    fn steppers(&self, swarm: &Swarm, least: u32, look: &Look, cx: &mut Context<Self>) -> [Div; 2] {
        let (agents, minutes) = self.limits(swarm);
        // To the next whole step either way, whatever ranch was given.
        let fewer = (minutes.div_ceil(MINUTES_STEP) - 1).max(least) * MINUTES_STEP;
        let longer = ((minutes / MINUTES_STEP + 1) * MINUTES_STEP).min(*MINUTES.end());
        let less = (agents > *AGENTS.start()).then(|| (agents - 1, minutes));
        let more = (agents < *AGENTS.end()).then(|| (agents + 1, minutes));
        let less_time = (fewer < minutes).then_some((agents, fewer));
        let more_time = (longer > minutes).then_some((agents, longer));
        [
            self.stepper(
                "agents",
                "Agents, up to",
                agents.to_string(),
                [less, more],
                look,
                cx,
            ),
            self.stepper(
                "minutes",
                "Minutes",
                minutes.to_string(),
                [less_time, more_time],
                look,
                cx,
            ),
        ]
    }

    fn stepper(
        &self,
        key: &'static str,
        label: &'static str,
        value: String,
        [less, more]: [Option<(usize, u32)>; 2],
        look: &Look,
        cx: &mut Context<Self>,
    ) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        let sending = self.desk.sending.is_some();
        let step = |way: &str, icon: Icon, to: Option<(usize, u32)>| {
            let id = format!("swarm-{key}-{way}");
            let of = id.clone();
            let step = div()
                .id(SharedString::from(id))
                .debug_selector(move || of)
                .size(ui.px(28.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(ui.px(8.0))
                .text_color(ink.dim)
                .child(footer_icon::as_text(icon, ui.scale(14.0)));
            match to.filter(|_| !sending) {
                Some(to) => step
                    .cursor_pointer()
                    .hover(move |step| step.text_color(ink.bright))
                    .on_click(
                        cx.listener(move |this, _: &ClickEvent, _, cx| this.set_limits(to, cx)),
                    ),
                None => step.opacity(0.4),
            }
        };
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(ui.px(9.0))
            .text_size(ui.px(13.0))
            .line_height(ui.px(20.0))
            .text_color(ink.dim)
            .child(label)
            .child(
                div()
                    .flex()
                    .items_center()
                    .rounded(ui.px(9.0))
                    .bg(ink.text.opacity(0.08))
                    .child(step("less", Icon::Minus, less))
                    .child(
                        div()
                            .min_w(ui.px(30.0))
                            .flex()
                            .justify_center()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(ink.bright)
                            .child(value),
                    )
                    .child(step("more", Icon::Plus, more)),
            )
    }

    /// What changes the limits while it goes on, under what says them.
    fn limits_panel(&self, swarm: &Swarm, look: &Look, cx: &mut Context<Self>) -> Stateful<Div> {
        let (ui, ink) = (&look.ui, look.ink);
        // No fewer minutes than have gone by.
        let least = (swarm.elapsed / 60.0 + 1.0).max(1.0) as u32;
        let bounds = self.reset(swarm);
        let sending = matches!(self.desk.sending, Some(Decision::Limit(_)));
        let refused = match &self.desk.refused {
            Some((Decision::Limit(_), why)) => Some(format!("Not changed. {why}")),
            _ => None,
        };
        let here = swarm.here;
        let (words, color) = match refused {
            Some(why) => (why, ink.red),
            None if self.limits(swarm).0 < here => {
                let words =
                    format!("{here} are here now. None is closed, but the lead can’t add more.");
                (words, ink.dim)
            }
            None => {
                let words = "The lead adds agents on its own up to this.";
                (words.to_owned(), ink.dim)
            }
        };
        let pill = self.desk.pill.clone();
        let done = button(
            "swarm-limits-done",
            if sending { "Saving…" } else { "Done" },
            ui,
            ink,
        );
        let done =
            match sending {
                true => done.opacity(0.6),
                false => done.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    match bounds.is_none() {
                        true => this.hang_limits(false, cx),
                        false => this.decide(Decision::Limit(bounds), cx),
                    }
                })),
            };
        div()
            .id("swarm-limits-panel")
            .debug_selector(|| "swarm-limits-panel".into())
            .occlude()
            .absolute()
            .top(ui.px(32.0))
            .right_0()
            .w(ui.px(LIMITS))
            .p(ui.px(14.0))
            .flex()
            .flex_col()
            .gap(ui.px(11.0))
            .rounded(ui.px(14.0))
            .border_1()
            .border_color(ink.text.opacity(0.14))
            .bg(ink.float)
            .shadow_lg()
            .text_size(ui.px(13.0))
            .line_height(ui.px(19.0))
            .cursor_default()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down_out(cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                // What opens it closes it too, by its own click.
                if !pill.get().contains(&event.position) {
                    this.hang_limits(false, cx);
                }
            }))
            .children(self.steppers(swarm, least.div_ceil(MINUTES_STEP), look, cx))
            .child(div().text_color(color).child(words))
            .child(div().flex().justify_end().child(done))
    }

    /// What came of it once it is over, in the place of the board: where the result is, what is to
    /// be looked at, and the lead's words.
    pub(super) fn report(&self, swarm: &Swarm, look: &Look, cx: &mut Context<Self>) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        let box_of = |color: Hsla, strong: String| {
            div()
                .px(ui.px(14.0))
                .py(ui.px(11.0))
                .rounded(ui.px(13.0))
                .border_1()
                .border_color(color.opacity(0.14))
                .bg(color.opacity(0.06))
                .text_size(ui.px(13.5))
                .line_height(ui.px(21.0))
                .text_color(ink.text)
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(ink.bright)
                        .child(strong),
                )
        };
        let (done, all) = swarm.done_of();
        let parts = swarm.came_in();
        let left = swarm.unfinished();
        let came = match (done == all && all > 0, left.is_empty()) {
            (true, _) => {
                let next = "It still goes through review and merging, as any task does.";
                format!("{parts}. {next}")
            }
            (_, true) => format!("{parts}."),
            (_, false) => format!("{parts}. The rest is kept: {}", left.join(", ")),
        };
        let out = (!swarm.branch.is_empty()).then(|| {
            box_of(ink.text, format!("On branch {}.", swarm.branch))
                .debug_selector(|| "swarm-out".into())
                .child(came)
        });
        let changed = (!swarm.repo_changes.is_empty()).then(|| {
            let changes = swarm.repo_changes.iter().map(|path| {
                div().child(match path.as_str() {
                    "HEAD" => "The commit it is on".to_owned(),
                    path => path.to_owned(),
                })
            });
            box_of(
                ink.yellow,
                "Files changed in the main folder meanwhile".into(),
            )
            .debug_selector(|| "swarm-changed".into())
            .border_color(ink.yellow.opacity(0.6))
            .bg(ink.yellow.opacity(0.09))
            .children(changes)
            .child(
                div()
                    .text_color(ink.dim)
                    .child("It may have been you or another agent. Worth a look."),
            )
        });
        let kept = swarm.kept.as_ref();
        let kept = kept.filter(|kept| !kept.worktrees.is_empty() || !kept.branches.is_empty());
        let kept = kept.map(|kept| {
            let trees = kept.worktrees.iter().map(|tree| {
                let why = tree.message.trim();
                let why = match why.is_empty() {
                    true => String::new(),
                    false => format!(" · {why}"),
                };
                div().child(format!("{}{why}", tree.path))
            });
            let branches = kept
                .branches
                .iter()
                .map(|branch| div().child(format!("{} · part {}", branch.name, branch.n)));
            box_of(ink.text, "Not deleted".into())
                .debug_selector(|| "swarm-kept".into())
                .children(trees)
                .children(branches)
        });
        let said = match swarm.concluded() {
            true => self.blocks(&self.blocks.1, look),
            false => div()
                .debug_selector(|| "swarm-unsaid".into())
                .text_size(ui.px(SAID))
                .line_height(ui.px(22.0))
                .text_color(ink.dim)
                .child(self.unsaid(swarm)),
        };
        div().flex_1().min_h(px(0.0)).flex().flex_col().child(
            div()
                .id("swarm-paper")
                .debug_selector(|| "swarm-paper".into())
                .track_scroll(&self.paper)
                .flex_1()
                .min_h(px(0.0))
                .overflow_y_scroll()
                .px(ui.px(20.0))
                .pt(ui.px(14.0))
                .pb(ui.px(24.0))
                .flex()
                .flex_col()
                .gap(ui.px(10.0))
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
                .children(kept.map(|kept| kept.flex_shrink_0()))
                .children(out.map(|out| out.flex_shrink_0()))
                .children(changed.map(|changed| changed.flex_shrink_0()))
                .child(said.flex_shrink_0()),
        )
    }

    /// Why there are no words of the lead to read.
    fn unsaid(&self, swarm: &Swarm) -> String {
        let last = swarm.messages.last().filter(|_| {
            // Ranch writes down why, last of all.
            matches!(swarm.end_reason.as_deref(), Some("halted" | "failed"))
        });
        let none = "The lead wrote no conclusion.";
        match last {
            Some(message) => format!(
                "{none} The last words on the board: {}",
                message.text.trim()
            ),
            None => none.to_owned(),
        }
    }

    /// What ends one that is over, beside the switch over its report: `Close swarm`, asked about
    /// once more in its place.
    pub(super) fn act_over(
        &self,
        swarm: &Swarm,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let (ui, ink) = (&look.ui, look.ink);
        let small = |words: &str| {
            div()
                .text_size(ui.px(SMALL))
                .line_height(ui.px(16.0))
                .text_color(ink.dim)
                .child(words.to_owned())
        };
        if swarm.closed() {
            return vec![small("Closed").into_any_element()];
        }
        if self.facts.closing {
            let words = small("Closing…").debug_selector(|| "swarm-ending".into());
            return vec![words.into_any_element()];
        }
        if self.asking != Some(Ending::Close) {
            let close = button("swarm-close", "Close swarm", ui, ink).on_click(
                cx.listener(|this, _: &ClickEvent, _, cx| this.ask(Some(Ending::Close), cx)),
            );
            return vec![close.into_any_element()];
        }
        let words = small(&swarm.closes()).flex_1().min_w(px(0.0));
        let asked = self.asked(Ending::Close, ("Close it", "Cancel"), look, cx);
        let asked = asked.into_iter().map(IntoElement::into_any_element);
        let words = [words.into_any_element()];
        words.into_iter().chain(asked).collect()
    }

    /// What the program wrote down of something that was done: small, with dots before and after.
    pub(super) fn note_line(&self, message: &Message, look: &Look) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        let n = message.n;
        let rule = || {
            div()
                .flex_1()
                .min_w(ui.px(14.0))
                .h(px(1.0))
                .border_t_1()
                .border_dashed()
                .border_color(ink.text.opacity(0.2))
        };
        div()
            .debug_selector(move || format!("swarm-message-{n}"))
            .py(ui.px(8.0))
            .flex()
            .items_center()
            .gap(ui.px(10.0))
            .text_size(ui.px(SMALL))
            .line_height(ui.px(18.0))
            .text_color(ink.dim)
            .child(rule())
            .child(
                div()
                    .max_w(relative(0.8))
                    .text_center()
                    .child(message.text.trim().to_owned()),
            )
            .child(rule())
    }
}

/// A button for what waits for the user.
pub(super) fn amber(
    id: impl Into<SharedString>,
    words: impl Into<SharedString>,
    ui: &UiFont,
    ink: Ink,
) -> Stateful<Div> {
    pill(id, words, ui, ink)
        .bg(ink.yellow)
        .text_color(on(ink.yellow, ink))
        .font_weight(FontWeight::SEMIBOLD)
        .hover(|button| button.opacity(0.9))
}
