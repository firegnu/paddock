//! The page of a swarm split into groups (DESIGN §13 P5-279), as the mockup
//! `docs/设计稿/P5-279-swarm分组/swarm.html` has it (its 甲): a small table for each group and the
//! leads' under them, and beside them what each group said last, until the leads have a board.
use super::*;
use crate::{
    swarm_groups::{self, Group, TOP},
    swarm_table::{Overview, ROWS, SAYS, Small},
};

/// Somebody at a small table.
struct Seat<'a> {
    id: &'a str,
    leader: bool,
    tone: Tone,
    /// Ranch has yet to open it, or nobody sits there yet.
    empty: bool,
    /// The agent a click shows.
    opens: Option<String>,
    tip: String,
}

/// A small table.
struct Round<'a> {
    part: &'a str,
    seats: Vec<Seat<'a>>,
    size: Small,
    name: &'a str,
    stage: String,
    /// How much of its time is gone, and the tone of how it stands.
    gone: f32,
    says: (String, Tone),
    /// Who of it is not there.
    lacks: Option<String>,
    /// There is something to turn to.
    there: bool,
    wide: f32,
}

impl SwarmView {
    /// All of a split swarm in the stage `wide` and `tall`.
    pub(super) fn overview(
        &self,
        swarm: &Swarm,
        (wide, tall): (f32, f32),
        look: &Look,
        cx: &mut Context<Self>,
    ) -> Div {
        let ui = &look.ui;
        let groups = swarm.groups();
        let side = SIDE.min(wide * 0.04);
        let room = (wide - 2.0 * side, tall - HEADS - 2.0 * ROWS);
        let of = Overview::new(groups.len(), room.0, room.1);
        let tables = groups.iter().map(|group| {
            let round = Round {
                part: group.part(),
                seats: Self::seats_of(swarm, group),
                size: of.group,
                name: group.name(),
                stage: swarm.stage_of(group),
                gone: group.gone(swarm.minutes, self.facts.now),
                says: match self.kept(group) {
                    true => ("Earlier conclusion stands".into(), Tone::Good),
                    false => swarm.says_of(group),
                },
                lacks: group.lacks(),
                there: true,
                wide: of.cell,
            };
            self.round(swarm, round, look, cx)
        });
        let tables: Vec<_> = tables.collect();
        let leads = self.leads(swarm, &of, room.0, look, cx);
        div().absolute().inset_0().pt(ui.px(HEADS)).child(
            div()
                .id("swarm-tables")
                .track_scroll(&self.tables)
                .size_full()
                .overflow_y_scroll()
                .child(
                    div()
                        .min_h_full()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(ui.px(ROWS))
                        .py(ui.px(ROWS))
                        .child(
                            div()
                                .w(ui.px(of.cell * of.across as f32 + 1.0))
                                .flex()
                                .flex_wrap()
                                .justify_center()
                                .gap_y(ui.px(ROWS))
                                .children(tables),
                        )
                        .child(leads),
                ),
        )
    }

    fn seats_of<'a>(swarm: &Swarm, group: &'a Group) -> Vec<Seat<'a>> {
        let seats = group.seats().into_iter();
        seats
            .map(|member| Seat {
                id: &member.id,
                leader: member.leader(),
                tone: group.tone(member),
                empty: member.unopened(),
                opens: Self::opens(swarm, member).then(|| member.agent.clone()),
                tip: {
                    let word = swarm.word(member);
                    let word = match member.state.as_str() {
                        "waiting" if !group.live() && !swarm.closed() => "Done",
                        _ => word,
                    };
                    Self::tip(member, word)
                },
            })
            .collect()
    }

    fn tip(member: &Member, word: &str) -> String {
        let why = member.problem.as_deref().filter(|why| !why.is_empty());
        let why = why.map_or(String::new(), |why| format!("\n{why}"));
        format!("{}: {word}{why}", member.name())
    }

    /// Whether `group` was sent back to what it came to and came to nothing new: only its own
    /// board tells.
    fn kept(&self, group: &Group) -> bool {
        let own = self.facts.parts.get(group.part());
        let own = own.and_then(|own| own.swarm.as_ref());
        !group.live() && own.is_some_and(|own| own.fruitless())
    }

    /// The leads' table: in dashes until they meet, with those of the groups still in it.
    fn leads(
        &self,
        swarm: &Swarm,
        of: &Overview,
        wide: f32,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let wide = wide.min(320.0);
        let base = Round {
            part: TOP,
            seats: Vec::new(),
            size: of.leads,
            name: "Leads",
            stage: "Not yet".into(),
            gone: 0.0,
            says: (swarm.meets_when(), Tone::Plain),
            lacks: None,
            there: false,
            wide,
        };
        let round = match &swarm.meeting {
            Some(meeting) => {
                let own = self
                    .facts
                    .parts
                    .get(TOP)
                    .and_then(|part| part.swarm.as_ref());
                let minutes = own.map_or(swarm_groups::MEETING, |own| own.minutes);
                Round {
                    seats: Self::seats_of(swarm, meeting),
                    stage: swarm.stage_of(meeting),
                    gone: meeting.gone(minutes, self.facts.now),
                    says: swarm.says_of(meeting),
                    lacks: meeting.lacks(),
                    there: true,
                    ..base
                }
            }
            None => {
                let empty = |id| Seat {
                    id,
                    leader: id == swarm_groups::HEAD,
                    tone: Tone::Plain,
                    empty: true,
                    opens: None,
                    tip: swarm::name(id).to_owned(),
                };
                let mut head = empty(swarm_groups::HEAD);
                // The one who is there already shows when something is wrong with them.
                if let Some(member) = swarm.head_apart() {
                    head.tone = swarm.tone(member);
                    head.empty = !matches!(head.tone, Tone::Wait | Tone::Bad);
                    head.opens = Self::opens(swarm, member).then(|| member.agent.clone());
                    head.tip = Self::tip(member, swarm.word(member));
                }
                let groups = swarm.groups().iter().filter(|group| !group.fruitless());
                let groups = groups.map(|group| empty(group.part()));
                Round {
                    seats: [head].into_iter().chain(groups).collect(),
                    ..base
                }
            }
        };
        self.round(swarm, round, look, cx)
    }

    /// A small table with its seats and the line under it. A click turns to its part, one on a
    /// seat shows that agent's window.
    fn round(
        &self,
        swarm: &Swarm,
        round: Round,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (ui, ink) = (&look.ui, look.ink);
        let (size, there) = (round.size, round.there);
        let rim = match round.says.1 {
            Tone::Plain | Tone::Work => ink.accent,
            tone => toned(tone, ink),
        };
        let (gone, unit) = (round.gone, ui.scale(1.0));
        let count = round.seats.len();
        let seats: Vec<_> = (round.seats.into_iter().enumerate())
            .map(|(at, seat)| {
                let (x, y) = size.place(at, count);
                let corner = (x - size.seat / 2.0, y - size.seat / 2.0);
                self.small_seat(swarm, round.part, seat, size.seat, look, cx)
                    .absolute()
                    .left(ui.px(corner.0))
                    .top(ui.px(corner.1))
            })
            .collect();
        let middle = div()
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .whitespace_nowrap()
            .child(
                div()
                    .text_size(ui.px(13.0))
                    .line_height(ui.px(17.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if there { ink.bright } else { ink.dim })
                    .child(round.name.to_owned()),
            )
            .when(!round.stage.is_empty(), |middle| {
                middle.child(
                    div()
                        .text_size(ui.px(11.5))
                        .line_height(ui.px(15.0))
                        .text_center()
                        .text_color(ink.dim)
                        .child(round.stage),
                )
            });
        let (words, tone) = round.says;
        let part = round.part.to_owned();
        let selector = match tone {
            Tone::Bad => format!("swarm-failed-{part}"),
            _ => format!("swarm-says-{part}"),
        };
        let lacks = format!("swarm-lacks-{part}");
        let says = div()
            .max_w_full()
            .h(ui.px(SAYS))
            .flex()
            .items_center()
            .gap(ui.px(6.0))
            .px(ui.px(4.0))
            .text_size(ui.px(SMALL))
            .line_height(ui.px(18.0))
            .whitespace_nowrap()
            .child(
                div()
                    .debug_selector(move || selector)
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .text_ellipsis()
                    .text_color(toned(tone, ink))
                    .when(tone == Tone::Wait, |says| {
                        says.font_weight(FontWeight::SEMIBOLD)
                    })
                    .child(words),
            )
            .children(round.lacks.map(|words| {
                div()
                    .debug_selector(move || lacks)
                    .flex_shrink_0()
                    .text_color(ink.red)
                    .child(format!("· {words}"))
            }));
        let id = format!("swarm-group-{part}");
        let tip = Tip::new(
            format!("Open {}", swarm_groups::part_name(&part)),
            &self.theme,
            ui,
        );
        div()
            .id(SharedString::from(id.clone()))
            .debug_selector(move || id)
            .flex_shrink_0()
            .w(ui.px(round.wide))
            .flex()
            .flex_col()
            .items_center()
            .child(
                div()
                    .relative()
                    .flex_shrink_0()
                    .size(ui.px(size.side()))
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, _, window, _| {
                                let rim = (gone, rim);
                                swarm_table::paint_small(
                                    size, rim, !there, ink, bounds, unit, window,
                                )
                            },
                        )
                        .absolute()
                        .inset_0(),
                    )
                    .child(middle)
                    .children(seats),
            )
            .child(says)
            .when(there, |round| {
                round
                    .rounded(ui.px(14.0))
                    .cursor_pointer()
                    .hover(move |round| round.bg(ink.text.opacity(0.05)))
                    .tooltip(move |_, cx| cx.new(|_| tip.clone()).into())
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.show_part(Some(&part), cx)
                    }))
            })
            .into_any_element()
    }

    /// An icon at a small table, or the number of the group somebody speaks for, in a ring that
    /// says how it stands.
    fn small_seat(
        &self,
        swarm: &Swarm,
        part: &str,
        seat: Seat,
        size: f32,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (ui, ink) = (&look.ui, look.ink);
        let closed = swarm.closed();
        let leads = seat.leader && !closed && !seat.empty;
        let color = toned(seat.tone, ink);
        let ring = match seat.tone {
            _ if closed => None,
            _ if seat.empty => Some(ink.text.opacity(0.2)),
            Tone::Work | Tone::Wait | Tone::Bad => Some(color),
            _ => None,
        };
        let glow = matches!(seat.tone, Tone::Work | Tone::Wait) && !closed;
        let own = match (leads, seat.empty) {
            (true, _) => Some(on(ink.accent, ink)),
            (_, true) => Some(ink.dimmer),
            _ => None,
        };
        let icon = look.seated(swarm, seat.id, size * 0.5, &self.theme, own);
        let tip = Tip::new(seat.tip, &self.theme, ui);
        let id = format!("swarm-seat-{part}/{}", seat.id);
        let faint = match (seat.empty, seat.tone) {
            (true, _) => 0.6,
            (_, Tone::Bad) => 0.6,
            _ => 1.0,
        };
        div()
            .id(SharedString::from(id.clone()))
            .debug_selector(move || id)
            .size(ui.px(size))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .map(|field| match (leads, seat.empty) {
                (true, _) => field.bg(ink.accent),
                (_, true) => field.bg(ink.ground),
                _ => field.bg(ink.ground.blend(ink.text.opacity(0.10))),
            })
            .when_some(ring, |field, ring| {
                let wide = if seat.empty { 1.0 } else { 2.0 };
                field.border(ui.px(wide)).border_color(ring)
            })
            .when(glow, |field| {
                field.shadow(vec![BoxShadow {
                    color: color.opacity(0.5),
                    offset: point(px(0.0), px(0.0)),
                    blur_radius: ui.px(9.0),
                    spread_radius: ui.px(1.5),
                    inset: false,
                }])
            })
            .child(div().opacity(faint).child(icon))
            .tooltip(move |_, cx| cx.new(|_| tip.clone()).into())
            .when_some(seat.opens, |field, agent| {
                field
                    .cursor_pointer()
                    .hover(|field| field.opacity(0.8))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        // Not to its table as well.
                        cx.stop_propagation();
                        this.open(&agent, cx)
                    }))
            })
    }

    /// What each group said last, in the board's place until the leads have one. A click turns to
    /// the group.
    pub(super) fn latest(
        &self,
        swarm: &Swarm,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let ui = &look.ui;
        let rows = swarm.groups().iter().enumerate().map(|(at, group)| {
            let row = self.latest_of(swarm, group, look, cx);
            row.when(at == 0, |row| row.mt(ui.px(6.0)))
        });
        let rows: Vec<_> = rows.collect();
        div()
            .id("swarm-latest")
            .track_scroll(&self.latest)
            .size_full()
            .overflow_y_scroll()
            .px(ui.px(12.0))
            .pb(ui.px(8.0))
            .children(rows)
    }

    fn latest_of(
        &self,
        swarm: &Swarm,
        group: &Group,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (ui, ink) = (&look.ui, look.ink);
        let part = group.part().to_owned();
        let own = self.facts.parts.get(&part);
        let last = own
            .and_then(|own| own.swarm.as_ref())
            .and_then(|own| Some((own, own.messages.last()?)));
        let from = last.map(|(_, message)| {
            let from = match message.role.as_str() {
                "user" => "You",
                _ => swarm::name(&message.from),
            };
            format!("{from} · #{}", message.n)
        });
        let words = |color: Hsla| {
            div()
                .text_size(ui.px(SAID))
                .line_height(relative(1.55))
                .text_color(color)
        };
        // All it has to say of itself is how it ended.
        let lost = group.fruitless().then(|| {
            let why = format!("Did not finish. {}", group.why_none());
            let more = if swarm.live() {
                " The others go on without it."
            } else {
                ""
            };
            let red = HighlightStyle {
                color: Some(ink.red),
                ..HighlightStyle::default()
            };
            let text = StyledText::new(format!("{why}{more}"));
            words(ink.text).child(text.with_highlights([(0..why.len(), red)]))
        });
        let said = last.filter(|_| lost.is_none()).map(|(board, message)| {
            let text = message
                .text
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            let marks = swarm::marks(&text, &board.members, board.read());
            let marks = marks
                .into_iter()
                .filter(|(_, mark)| *mark != swarm::Mark::Place);
            let accent = HighlightStyle {
                color: Some(ink.accent),
                ..HighlightStyle::default()
            };
            let marks: Vec<_> = marks.map(|(range, _)| (range, accent)).collect();
            let text = StyledText::new(text).with_highlights(marks);
            words(ink.text).line_clamp(3).text_ellipsis().child(text)
        });
        let ready = group.has_conclusion.then(|| {
            let words = words(ink.green);
            words.child("Conclusion ready.")
        });
        // Nothing said yet, or not read so far.
        let still = (lost.is_none() && said.is_none() && ready.is_none())
            .then(|| words(ink.dim).child(group.says().0));
        let trouble = own.and_then(|own| own.trouble.as_ref()).map(|trouble| {
            let why = match trouble {
                Trouble::Unread(why) => why.clone(),
                _ => "ranch has no board of it.".into(),
            };
            words(ink.red).child(format!("Couldn’t read it: {why}"))
        });
        let id = format!("swarm-latest-{part}");
        div()
            .id(SharedString::from(id.clone()))
            .debug_selector(move || id)
            .flex()
            .items_start()
            .gap(ui.px(12.0))
            .px(ui.px(8.0))
            .py(ui.px(10.0))
            .rounded(ui.px(10.0))
            .cursor_pointer()
            .hover(move |row| row.bg(ink.text.opacity(0.05)))
            .child(self.face(&part, false, look))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .child(
                        div()
                            .flex()
                            .gap(ui.px(8.0))
                            .mb(ui.px(2.0))
                            .line_height(ui.px(20.0))
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(ui.px(SAID))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(ink.bright)
                                    .child(group.name().to_owned()),
                            )
                            .children(from.filter(|_| lost.is_none()).map(|from| {
                                div()
                                    .text_size(ui.px(TINY))
                                    .text_color(ink.dimmer)
                                    .child(from)
                            })),
                    )
                    .children(lost)
                    .children(said)
                    .children(ready)
                    .children(still)
                    .children(trouble),
            )
            .on_click(
                cx.listener(move |this, _: &ClickEvent, _, cx| this.show_part(Some(&part), cx)),
            )
    }
}
