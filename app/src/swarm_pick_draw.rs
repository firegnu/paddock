//! Having others write than the plan says (DESIGN §13 P5-285), as the mockup
//! `docs/设计稿/P5-285-看分法时直接换agent/pick.html` has it: the writers over the plan's parts, the
//! name in each part, the menu of kinds under either, and what was picked in the lead's box.
use super::{build::amber, *};
use crate::{
    popover::{self, Hang},
    swarm_build::{Ask, Job},
    swarm_pick::{self, Change},
};
use gpui::{Anchor, anchored};

/// Sizes at the base interface size: a writer, a menu, and the most of the list of changes, which
/// scrolls.
const WRITER: f32 = 38.0;
const MENU: f32 = 258.0;
const CHANGES: f32 = 110.0;

/// `1`, `1 and 4`, `1, 4 and 5`.
fn listed(parts: &[usize]) -> String {
    let parts: Vec<_> = parts.iter().map(usize::to_string).collect();
    match parts.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

impl SwarmView {
    /// Who writes in the plan, and which parts: a click has another kind write all of them.
    pub(super) fn writers(&self, swarm: &Swarm, look: &Look, cx: &mut Context<Self>) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        let writers = swarm_pick::writers(swarm).map(|member| {
            let id = member.id.as_str();
            let parts = self.desk.picks.left(swarm, id);
            let now = self.desk.picks.instead(swarm, id);
            let (none, whose) = (parts.is_empty(), Whose::Writer(id.to_owned()));
            let parts: Vec<_> = parts.iter().map(usize::to_string).collect();
            let small = match none {
                true => "nothing left".to_owned(),
                false => parts.join(", "),
            };
            let kind = now.as_ref().map_or(id, |_| self.desk.picks.of_writer(id));
            let was = now.is_some().then_some(id);
            self.opener(format!("swarm-writer-{id}"), whose, !none, look, cx)
                .h(ui.px(WRITER))
                .gap(ui.px(8.0))
                .pl(ui.px(9.0))
                .pr(ui.px(11.0))
                .rounded(ui.px(11.0))
                .text_size(ui.px(13.5))
                .line_height(ui.px(20.0))
                .when(none, |writer| writer.opacity(0.7))
                .child(look.icon(kind, 18.0, &self.theme, None))
                .children(was.map(|was| struck(was, look)))
                .child(
                    div()
                        .flex_shrink_0()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if now.is_some() {
                            ink.yellow
                        } else {
                            ink.bright
                        })
                        .child(now.clone().unwrap_or_else(|| member.name().to_owned())),
                )
                .child(
                    div()
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .text_ellipsis()
                        .text_size(ui.px(SMALL))
                        .text_color(ink.dim)
                        .child(small),
                )
                .when(!none, |writer| writer.child(chevron(look)))
        });
        let writers: Vec<_> = writers.collect();
        div()
            .debug_selector(|| "swarm-writers".into())
            .flex_shrink_0()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(ui.px(8.0))
            .mb(ui.px(6.0))
            .text_size(ui.px(13.5))
            .text_color(ink.dim)
            .child(div().mr(ui.px(2.0)).child("Writers"))
            .children(writers)
    }

    /// Who writes `job`, which is the writer `id`'s in the plan: a click has another kind write
    /// this one alone.
    pub(super) fn part_writer(
        &self,
        swarm: &Swarm,
        job: &Job,
        id: &str,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (ui, ink) = (&look.ui, look.ink);
        let kind = self.desk.picks.of_part(job).unwrap_or(id);
        let now = (kind != swarm::kind(id)).then(|| {
            // All of the writer's goes to one of that name; who takes a part alone has none yet.
            let whole = self.desk.picks.left(swarm, id).contains(&job.n);
            let whole = whole.then(|| self.desk.picks.instead(swarm, id)).flatten();
            whole.unwrap_or_else(|| kind.to_owned())
        });
        // Which model another would run on is for the lead to say.
        let runs = swarm.member(id).filter(|_| now.is_none()).map(|member| {
            let set = [&member.model, &member.effort].into_iter().flatten();
            let set: Vec<&str> = set.map(String::as_str).collect();
            div()
                .min_w(px(0.0))
                .text_color(ink.dimmer)
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(match set.is_empty() {
                    true => "Default model".to_owned(),
                    false => set.join(" · "),
                })
        });
        let (was, key) = (now.is_some().then_some(id), format!("swarm-by-{}", job.n));
        self.opener(key, Whose::Part(job.n), true, look, cx)
            .min_w(px(0.0))
            .ml(ui.px(-7.0))
            .my(ui.px(-2.0))
            .px(ui.px(7.0))
            .py(ui.px(3.0))
            .gap(ui.px(6.0))
            .rounded(ui.px(8.0))
            .child(look.icon(kind, 13.0, &self.theme, None))
            .children(was.map(|was| struck(was, look)))
            .child(match &now {
                Some(now) => div()
                    .flex_shrink_0()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(ink.yellow)
                    .child(now.clone()),
                None => div().flex_shrink_0().child(swarm::name(id).to_owned()),
            })
            .children(runs)
            .child(chevron(look))
    }

    /// What opens the menu for `whose`, if it `can` and nothing is on its way; it notes where it is
    /// drawn, for the menu to hang from.
    fn opener(
        &self,
        id: String,
        whose: Whose,
        can: bool,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let ink = look.ink;
        let of = id.clone();
        let open = self.desk.picking.as_ref() == Some(&whose);
        // Those over the parts have a ground of their own.
        let (rest, lit) = match whose {
            Whose::Writer(_) => (0.08, 0.16),
            Whose::Part(_) => (0.0, 0.1),
        };
        let (spots, key) = (self.desk.spots.clone(), whose.clone());
        let spot = canvas(
            move |bounds, window, _| {
                let moved = spots.borrow_mut().insert(key, bounds) != Some(bounds);
                if moved && open {
                    window.request_animation_frame();
                }
            },
            |_, _, _, _| (),
        );
        div()
            .id(SharedString::from(id))
            .debug_selector(move || of)
            .relative()
            .max_w_full()
            .flex()
            .items_center()
            .whitespace_nowrap()
            .bg(ink.text.opacity(if open { lit } else { rest }))
            .when(can && self.desk.sending.is_none(), |opener| {
                opener
                    .cursor_pointer()
                    .hover(move |opener| opener.bg(ink.text.opacity(lit)))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        cx.stop_propagation();
                        this.hang_kinds((!open).then(|| whose.clone()), cx);
                    }))
            })
            .child(spot.absolute().inset_0())
    }

    /// The kinds that can write what `whose` does, hung in the window of this size from what opened
    /// them.
    pub(super) fn pick_menu(
        &self,
        swarm: &Swarm,
        whose: &Whose,
        window: Size<Pixels>,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (ui, ink) = (&look.ui, look.ink);
        let (ask, now) = match whose {
            Whose::Writer(id) => {
                let parts = listed(&self.desk.picks.left(swarm, id));
                (
                    format!("Who writes {parts}?"),
                    self.desk.picks.of_writer(id),
                )
            }
            Whose::Part(n) => {
                let now = swarm.job(*n).and_then(|job| self.desk.picks.of_part(job));
                let ask = format!("Who writes {n}? Only this part");
                (ask, now.unwrap_or_default())
            }
        };
        let words = |words: String| {
            div()
                .flex_shrink_0()
                .px(ui.px(9.0))
                .pt(ui.px(5.0))
                .pb(ui.px(6.0))
                .whitespace_normal()
                .text_size(ui.px(SMALL))
                .line_height(ui.px(18.0))
                .text_color(ink.dim)
                .child(words)
        };
        let rows: Vec<AnyElement> = match &self.desk.kinds {
            None => vec![words("Asking ranch…".into()).into_any_element()],
            Some(Err(why)) => vec![
                words(format!("Couldn’t ask ranch who can write. {why}"))
                    .debug_selector(|| "swarm-pick-failed".into())
                    .text_color(ink.red)
                    .into_any_element(),
            ],
            Some(Ok(kinds)) => {
                let rows = kinds.iter().map(|kind| {
                    let (id, whose, own) =
                        (format!("swarm-pick-{kind}"), whose.clone(), kind.clone());
                    let of = id.clone();
                    let icon = look.icon(kind, 16.0, &self.theme, None);
                    let icon = div().w(ui.px(18.0)).flex().justify_center().child(icon);
                    popover::marked_row(
                        &self.theme,
                        ui,
                        SharedString::from(id),
                        icon,
                        kind.clone(),
                        popover::Tone::Plain,
                    )
                    .debug_selector(move || of)
                    .when(now == kind, |row| {
                        row.child(popover::tick(&self.theme, ui, true))
                    })
                    .on_click(
                        cx.listener(move |this, _: &ClickEvent, _, cx| this.pick(&whose, &own, cx)),
                    )
                    .into_any_element()
                });
                rows.collect()
            }
        };
        let from = self.desk.spots.borrow().get(whose).copied();
        let from = from.unwrap_or_default();
        let placed = popover::hang(from, ui.scale(MENU), Hang::BelowLeft, window, ui.scale(1.0));
        let (corner, top) = match (placed.top, placed.bottom) {
            (None, Some(bottom)) => (Anchor::BottomLeft, f32::from(window.height) - bottom),
            (top, _) => (Anchor::TopLeft, top.unwrap_or_default()),
        };
        let panel = popover::panel(&self.theme, ui)
            .id("swarm-pick-menu")
            .debug_selector(|| "swarm-pick-menu".into())
            .w(px(placed.width))
            .max_h(px(placed.max_height))
            .overflow_y_scroll()
            .occlude()
            .cursor_default()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down_out(cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                // What opens it closes it too, by its own click.
                if !from.contains(&event.position) {
                    this.hang_kinds(None, cx);
                }
            }))
            .child(words(ask))
            .children(rows);
        let hung = anchored()
            .anchor(corner)
            .position(point(px(placed.left), px(top)))
            .snap_to_window();
        deferred(hung.child(panel))
            .with_priority(1)
            .into_any_element()
    }

    /// The lead's box once others were picked: whom, anything else, and only then to the lead.
    pub(super) fn ask_picks(
        &self,
        swarm: &Swarm,
        ask: &Ask,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> Div {
        let (ui, ink) = (&look.ui, look.ink);
        let n = ask.n;
        let changes = self.desk.picks.changes(swarm).into_iter();
        let changes = changes.map(|Change { whose, was, now }| {
            let (key, before) = match whose {
                Whose::Writer(id) => (id, format!("{was} → ")),
                Whose::Part(n) if now == was => (n.to_string(), format!("Part {n}: still ")),
                Whose::Part(n) => (n.to_string(), format!("Part {n}: {was} → ")),
            };
            div()
                .debug_selector(move || format!("swarm-picked-{key}"))
                .flex()
                .whitespace_nowrap()
                .child(before)
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(ink.bright)
                        .child(now),
                )
        });
        let changes = div()
            .id("swarm-picks")
            .max_h(ui.px(CHANGES))
            .overflow_y_scroll()
            .flex()
            .flex_wrap()
            .gap_x(ui.px(22.0))
            .children(changes);
        let field = self
            .words_field(look, cx)
            .on_action(
                cx.listener(move |this, _: &chat_view::SendMessage, _, cx| this.send_picks(n, cx)),
            )
            .on_action(cx.listener(|this, _: &chat_view::Escape, window, cx| {
                if this.desk.words.read(cx).composing() {
                } else if this.desk.picking.is_some() {
                    this.hang_kinds(None, cx);
                } else {
                    window.focus(&this.focus, cx);
                }
            }));
        let words = "The lead goes over it and shows you the plan again.";
        let acts = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(ui.px(8.0))
            .child(self.beside_acts(n, (words.to_owned(), ink.dim), look));
        let acts = match self.desk.sending.is_some() {
            true => acts.child(amber("swarm-picks-sending", "Sending…", ui, ink).opacity(0.6)),
            false => acts
                .child(button("swarm-picks-undo", "Undo", ui, ink).on_click(
                    cx.listener(|this, _: &ClickEvent, window, cx| this.undo_picks(window, cx)),
                ))
                .child(amber("swarm-picks-send", "Send changes", ui, ink).on_click(
                    cx.listener(move |this, _: &ClickEvent, _, cx| this.send_picks(n, cx)),
                )),
        };
        self.ask_box(n, look)
            .child(changes)
            .child(field)
            .child(acts)
    }
}

/// Who it was, before who it is now.
fn struck(was: &str, look: &Look) -> Div {
    div()
        .flex_shrink_0()
        .text_color(look.ink.dimmer)
        .line_through()
        .child(was.to_owned())
}

fn chevron(look: &Look) -> AnyElement {
    footer_icon::sized(Icon::Down, look.ink.dimmer, look.ui.scale(11.0)).into_any_element()
}
