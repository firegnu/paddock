//! The swarms over the list (DESIGN §13 P5-265): a row for each, which stands for all its agents,
//! whose cards are not in the list then. The window tells which ([`Sidebar::set_swarms`]).
use super::*;
use crate::{
    swarm::{self, Swarm},
    swarm_groups,
    swarm_view::Trouble,
};
use std::collections::HashSet;

/// Sizes at the base interface size: an agent's tile, its icon and the room between two.
const HEAD: f32 = 22.0;
const HEAD_ICON: f32 = 13.0;
const HEAD_GAP: f32 = 5.0;
/// The most tiles in a row; with more agents the last is how many are left out.
const HEADS: usize = 8;

/// The room of what closes it, in the place of its time.
const CLOSE: f32 = 20.0;

/// What is under a row's topic: how it stands in one line; or a sentence to be read whole, in its
/// color, with what tests know it by.
enum Second {
    Line(String),
    Whole(String, Hsla, &'static str),
}

/// A swarm as its row has it.
#[derive(Clone, PartialEq)]
pub struct SwarmRow {
    /// As ranch told of it last, or made of its agents alone.
    pub swarm: Rc<Swarm>,
    /// Ranch does not tell of it now: still to come, or why not (P5-281).
    pub unread: Option<Option<Trouble>>,
    /// The active pane shows its table.
    pub active: bool,
    /// Its agents are being ended; and why the last time not all of them were (P5-268).
    pub closing: bool,
    pub unclosed: Option<String>,
}

impl SwarmRow {
    /// How it stands, in a line.
    fn says(&self) -> (String, swarm::Tone) {
        let bad = |words: &str| (words.to_owned(), swarm::Tone::Bad);
        match &self.unread {
            None => self.swarm.summary(),
            Some(None) => ("Starting…".into(), swarm::Tone::Plain),
            Some(Some(Trouble::Old)) => bad("This ranch has no swarm command"),
            Some(Some(Trouble::NoSuch)) => bad("ranch has no record of it"),
            Some(Some(Trouble::Unread(_))) => bad("Couldn’t read it"),
        }
    }
}

fn toned(theme: &Theme, tone: swarm::Tone) -> Hsla {
    let pick: Pick = match tone {
        swarm::Tone::Plain => |t| t.agents_dim,
        swarm::Tone::Work => |t| t.agents_blue,
        swarm::Tone::Wait => |t| t.agents_yellow,
        swarm::Tone::Bad => |t| t.agents_red,
        swarm::Tone::Good => |t| t.agents_green,
    };
    hsla(theme.fg(pick), 1.0)
}

impl Sidebar {
    /// The swarms with a row, and the names of the agents these stand for.
    pub fn set_swarms(
        &mut self,
        swarms: Vec<SwarmRow>,
        gathered: HashSet<String>,
        cx: &mut Context<Self>,
    ) {
        if self.swarms != swarms || self.listing.panel.gathered != gathered {
            let over = |id: &String| {
                let mut rows = swarms.iter();
                rows.any(|row| row.swarm.id == *id && !row.swarm.live() && !row.closing)
            };
            self.swarm_asked.take_if(|id| !over(id));
            let builds = swarms.iter().filter(|row| row.swarm.builds());
            let writers = builds.flat_map(|row| row.swarm.members.iter());
            self.listing.panel.writers = writers.map(|member| member.agent.clone()).collect();
            self.swarms = swarms;
            self.listing.panel.gathered = gathered;
            cx.notify();
        }
    }

    #[cfg(test)]
    pub fn swarm_rows_told(&self) -> &[SwarmRow] {
        &self.swarms
    }

    /// The rows on one ground, under a title as a workspace's with the way to past ones (P5-270).
    pub(super) fn swarm_rows(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.swarms.is_empty() {
            return None;
        }
        let ui = UiFont::get(cx);
        let (dimmer, bright) = (
            hsla(self.theme.fg(|t| t.agents_dimmer), 1.0),
            hsla(self.theme.fg(|t| t.bright), 1.0),
        );
        let lit = self.grounds().row_hovered;
        let tip = Tip {
            text: "Past swarms".into(),
            size: ui.px(NOTE_SIZE),
            color: hsla(self.given.fg(|t| t.agents_text), 1.0),
            background: hsla(self.given.bg(|t| t.agents_bg), 1.0),
            border: hsla(self.given.fg(|t| t.agents_rule), 1.0),
        };
        let past = div()
            .id("swarm-past")
            .debug_selector(|| "swarm-past".into())
            .flex_shrink_0()
            .p(ui.px(3.0))
            .rounded(ui.px(6.0))
            .cursor_pointer()
            .text_color(dimmer)
            .hover(move |past| past.bg(lit).text_color(bright))
            .tooltip(move |_, cx| cx.new(|_| tip.clone()).into())
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(SidebarEvent::PastSwarms)))
            .child(footer_icon::as_text(Icon::Past, ui.scale(14.0)));
        let title = div()
            .flex()
            .items_center()
            .justify_between()
            .h(ui.px(workspaces_view::TITLE))
            .px(px(ROW_X))
            .text_size(ui.px(workspaces_view::TITLE_NAME))
            .font_weight(FontWeight::MEDIUM)
            .text_color(dimmer)
            .child("Swarm")
            .child(past);
        let rows: Vec<AnyElement> = self
            .swarms
            .iter()
            .map(|row| self.swarm_row(row, &ui, cx))
            .collect();
        let ground = self.ground(true).child(title).children(rows);
        Some(ground.into_any_element())
    }

    fn swarm_row(&self, row: &SwarmRow, ui: &UiFont, cx: &mut Context<Self>) -> AnyElement {
        let fg = |pick: Pick| hsla(self.theme.fg(pick), 1.0);
        let swarm = &row.swarm;
        let grounds = self.grounds();
        let (summary, tone) = row.says();
        let color = toned(&self.theme, tone);
        let topic = swarm.topic.trim().lines().next().unwrap_or_default();
        let id = swarm.id.clone();
        let selector = format!("swarm-row-{id}");
        let asked = self.swarm_asked.as_ref() == Some(&id);
        // Ranch closes none that goes on.
        let closes = !swarm.live() && !asked && !row.closing;
        let timed = !(swarm.phase.is_empty() || swarm.builds() && swarm.elapsed <= 0.0);
        let hover = SharedString::from(selector.clone());
        let second = if asked {
            Second::Whole(swarm.closes(), fg(|t| t.agents_text), "swarm-row-asks")
        } else if row.closing {
            Second::Whole("Closing…".into(), fg(|t| t.agents_dim), "swarm-row-closing")
        } else if let Some(why) = &row.unclosed {
            Second::Whole(why.clone(), fg(|t| t.agents_red), "swarm-row-unclosed")
        } else {
            Second::Line(summary)
        };
        let standing = row.unread.as_ref().map(|why| match why {
            None => "swarm-row-starting",
            Some(_) => "swarm-row-unread",
        });
        let one_line = |line: Div| line.overflow_hidden().whitespace_nowrap().text_ellipsis();
        div()
            .id(SharedString::from(selector.clone()))
            .debug_selector(move || selector)
            .group(hover.clone())
            .flex()
            .items_start()
            .gap(ui.px(ROW_MARK_GAP))
            .px(px(ROW_X))
            .py(px(ROW_Y))
            .rounded(px(ROW_RADIUS))
            .cursor_pointer()
            .map(|line| match row.active {
                true => line.bg(grounds.row_selected),
                false => line.hover(move |line| line.bg(grounds.row_hovered)),
            })
            .on_click(
                cx.listener(move |_, _: &ClickEvent, _, cx| {
                    cx.emit(SidebarEvent::Swarm(id.clone()))
                }),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .w(ui.px(ROW_MARK))
                    .flex()
                    .justify_center()
                    .child(footer_icon::sized(Icon::Swarm, color, ui.scale(19.0))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(ui.px(MARK_GAP))
                            .child(
                                one_line(div().flex_1().min_w(px(0.0)))
                                    .text_size(ui.px(ROW_NAME))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(fg(|t| t.bright))
                                    .child(topic.to_owned()),
                            )
                            .child(
                                div()
                                    .relative()
                                    .flex_shrink_0()
                                    .min_w(ui.px(CLOSE))
                                    .text_right()
                                    .text_size(ui.px(ROW_TIME))
                                    .text_color(fg(|t| t.agents_dimmer))
                                    .child(
                                        div()
                                            .when(closes, |time| {
                                                time.group_hover(hover.clone(), |time| {
                                                    time.opacity(0.0)
                                                })
                                            })
                                            // Ranch has not told yet, or nobody writes yet.
                                            .when(timed, |time| {
                                                time.child(format!("{}m", swarm.took()))
                                            }),
                                    )
                                    .children(
                                        closes.then(|| self.swarm_close(&swarm.id, hover, ui, cx)),
                                    ),
                            ),
                    )
                    .map(|row| match second {
                        Second::Line(words) => row.child(
                            one_line(div())
                                .when_some(standing, |line, name| {
                                    line.debug_selector(move || name.into())
                                })
                                .mt(px(2.0))
                                .text_size(ui.px(SECOND_SIZE))
                                .text_color(color)
                                .child(words),
                        ),
                        Second::Whole(words, color, selector) => row.child(
                            div()
                                .debug_selector(move || selector.into())
                                .mt(px(2.0))
                                .text_size(ui.px(SECOND_SIZE))
                                .text_color(color)
                                .child(words),
                        ),
                    })
                    .child(match asked {
                        true => self.swarm_sure(&swarm.id, ui, cx),
                        false if swarm.grouped() => self.swarm_groups(swarm, ui),
                        false => self.swarm_heads(row, ui, cx),
                    }),
            )
            .into_any_element()
    }

    /// What closes it, in the place of its time while the mouse is on its row.
    fn swarm_close(
        &self,
        id: &str,
        hover: SharedString,
        ui: &UiFont,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let (dim, bright) = (
            hsla(self.theme.fg(|t| t.agents_dim), 1.0),
            hsla(self.theme.fg(|t| t.bright), 1.0),
        );
        let lit = hsla(self.theme.fg(|t| t.agents_text), 0.14);
        let tip = Tip {
            text: "Close swarm".into(),
            size: ui.px(NOTE_SIZE),
            color: hsla(self.given.fg(|t| t.agents_text), 1.0),
            background: hsla(self.given.bg(|t| t.agents_bg), 1.0),
            border: hsla(self.given.fg(|t| t.agents_rule), 1.0),
        };
        let selector = format!("swarm-x-{id}");
        let id = id.to_owned();
        div()
            .id(SharedString::from(selector.clone()))
            .debug_selector(move || selector)
            .absolute()
            .top_0()
            .bottom_0()
            .my_auto()
            .right(ui.px(-2.0))
            .size(ui.px(CLOSE))
            .flex()
            .items_center()
            .justify_center()
            .rounded(ui.px(6.0))
            .cursor_pointer()
            .text_color(dim)
            .opacity(0.0)
            .group_hover(hover, |close| close.opacity(1.0))
            .hover(move |close| close.bg(lit).text_color(bright))
            .tooltip(move |_, cx| cx.new(|_| tip.clone()).into())
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                // Not to its table as well.
                cx.stop_propagation();
                this.swarm_asked = Some(id.clone());
                cx.notify();
            }))
            .child(footer_icon::as_text(Icon::Close, ui.scale(14.0)))
    }

    /// Yes and no, under what closing it does.
    fn swarm_sure(&self, id: &str, ui: &UiFont, cx: &mut Context<Self>) -> Div {
        let text = hsla(self.theme.fg(|t| t.agents_text), 1.0);
        let bright = hsla(self.theme.fg(|t| t.bright), 1.0);
        let button = |selector: &'static str, words: &'static str| {
            div()
                .id(selector)
                .debug_selector(move || selector.into())
                .flex_shrink_0()
                .px(ui.px(11.0))
                .py(ui.px(3.0))
                .rounded(ui.px(8.0))
                .bg(text.opacity(0.09))
                .hover(move |button| button.bg(text.opacity(0.16)))
                .cursor_pointer()
                .text_size(ui.px(SECOND_SIZE))
                .font_weight(FontWeight::MEDIUM)
                .text_color(bright)
                .child(words)
        };
        let id = id.to_owned();
        let yes = button("swarm-row-yes", "Close them").on_click(cx.listener(
            move |this, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.swarm_asked = None;
                cx.emit(SidebarEvent::CloseSwarm(id.clone()));
                cx.notify();
            },
        ));
        let no = button("swarm-row-no", "Cancel").on_click(cx.listener(
            |this, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.swarm_asked = None;
                cx.notify();
            },
        ));
        div()
            .flex()
            .flex_wrap()
            .gap(ui.px(7.0))
            .mt(ui.px(6.0))
            .mb(ui.px(2.0))
            .child(yes)
            .child(no)
    }

    /// Its agents, small: those who wait come after the others when there are many. Each opens
    /// its agent while there is no table to do it from.
    fn swarm_heads(&self, row: &SwarmRow, ui: &UiFont, cx: &mut Context<Self>) -> Div {
        let swarm = &row.swarm;
        let mut members: Vec<_> = swarm.members.iter().collect();
        // Of one that writes, others take the place of those who left (P5-274b).
        if swarm.builds() && swarm.live() {
            members.retain(|member| member.leader() || member.here());
        }
        let all = members.len();
        let more = members.len() > HEADS;
        if more {
            members.sort_by_key(|member| member.state == "waiting");
            members.truncate(HEADS - 1);
        }
        let left = all - members.len();
        let (text, dimmer) = (
            hsla(self.theme.fg(|t| t.agents_text), 1.0),
            hsla(self.theme.fg(|t| t.agents_dimmer), 1.0),
        );
        let heads = members.into_iter().map(|member| {
            let tone = swarm.tone(member);
            let color = toned(&self.theme, tone);
            let (ground, ink) = match tone {
                swarm::Tone::Wait => (color, hsla(self.theme.bg(|t| t.agents_bg), 1.0)),
                swarm::Tone::Plain => (text.opacity(0.09), dimmer),
                _ => (color.opacity(0.2), color),
            };
            let icon = kind_icon::of(swarm::kind(&member.id));
            let selector = format!("swarm-head-{}", member.id);
            let agents = &self.listing.panel.agents;
            let agent = agents.iter().find(|agent| agent.name == member.agent);
            let opens = agent.filter(|_| row.unread.is_some()).map(|agent| {
                let metadata = AgentMetadata {
                    cwd: agent.cwd.clone(),
                    instance: agent.instance.clone(),
                };
                (agent.name.clone(), metadata)
            });
            div()
                .id(SharedString::from(format!("{selector}-{}", swarm.id)))
                .when_some(opens, |head, (name, metadata)| {
                    head.debug_selector(move || selector)
                        .cursor_pointer()
                        .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                            // Not to its table as well.
                            cx.stop_propagation();
                            cx.emit(SidebarEvent::Attach {
                                name: name.clone(),
                                metadata: metadata.clone(),
                            });
                        }))
                })
                .flex_shrink_0()
                .size(ui.px(HEAD))
                .flex()
                .items_center()
                .justify_center()
                .rounded(ui.px(7.0))
                .bg(ground)
                .children(icon.map(|icon| icon.render(ui.px(HEAD_ICON), ink)))
        });
        div()
            .flex()
            .items_center()
            .gap(ui.px(HEAD_GAP))
            .mt(ui.px(5.0))
            .children(heads.collect::<Vec<_>>())
            .when(more, |heads| {
                heads.child(
                    div()
                        .text_size(ui.px(SECOND_SIZE))
                        .text_color(dimmer)
                        .child(format!("+{left}")),
                )
            })
    }

    /// The groups of a split one and its leads, each in the tone of how it stands (P5-279): its
    /// agents would be too many.
    fn swarm_groups(&self, swarm: &Swarm, ui: &UiFont) -> Div {
        let (text, dimmer) = (
            hsla(self.theme.fg(|t| t.agents_text), 1.0),
            hsla(self.theme.fg(|t| t.agents_dimmer), 1.0),
        );
        let closed = swarm.closed();
        let tile = |part: &str, words: String, tone: swarm::Tone| {
            let color = toned(&self.theme, tone);
            let (ground, ink) = match tone {
                swarm::Tone::Wait => (color, hsla(self.theme.bg(|t| t.agents_bg), 1.0)),
                _ if closed => (text.opacity(0.09), dimmer),
                swarm::Tone::Plain => (text.opacity(0.09), dimmer),
                _ => (color.opacity(0.2), color),
            };
            let selector = format!("swarm-tile-{part}");
            div()
                .debug_selector(move || selector)
                .flex_shrink_0()
                .h(ui.px(HEAD))
                .min_w(ui.px(24.0))
                .px(ui.px(6.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(ui.px(7.0))
                .bg(ground)
                .text_size(ui.px(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(ink)
                .child(words)
        };
        let groups = swarm.groups().iter().map(|group| {
            let part = group.part();
            let words = swarm_groups::number(part).map_or(part.to_owned(), |n| n.to_string());
            tile(part, words, swarm.says_of(group).1)
        });
        let meeting = swarm.meeting.as_ref();
        let leads = meeting.map_or(swarm::Tone::Plain, |meeting| swarm.says_of(meeting).1);
        let leads = tile(swarm_groups::TOP, "Leads".into(), leads);
        div()
            .flex()
            .flex_wrap()
            .gap(ui.px(HEAD_GAP))
            .mt(ui.px(5.0))
            .children(groups.chain([leads]).collect::<Vec<_>>())
    }

    /// The collapsed strip's: a tile for each, over the agents'.
    pub(super) fn swarm_tiles(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let ui = UiFont::get(cx);
        let grounds = self.grounds();
        let accent = hsla(self.theme.fg(|t| t.agents_accent), 1.0);
        let tiles = self.swarms.iter().map(|row| {
            let (summary, tone) = row.says();
            let topic = row.swarm.topic.trim().lines().next().unwrap_or_default();
            let tip = Tip {
                text: format!("{topic}: {summary}").into(),
                size: ui.px(NOTE_SIZE),
                color: hsla(self.given.fg(|t| t.agents_text), 1.0),
                background: hsla(self.given.bg(|t| t.agents_bg), 1.0),
                border: hsla(self.given.fg(|t| t.agents_rule), 1.0),
            };
            let id = row.swarm.id.clone();
            let color = toned(&self.theme, tone);
            div()
                .id(SharedString::from(format!("swarm-tile-{id}")))
                .flex_shrink_0()
                .size(ui.px(TILE))
                .my(ui.px(TILE_GAP))
                .flex()
                .items_center()
                .justify_center()
                .rounded(ui.px(TILE_RADIUS))
                .cursor_pointer()
                .border_1()
                .map(|tile| match row.active {
                    true => tile.bg(grounds.tile_selected).border_color(accent),
                    false => tile
                        .bg(grounds.tile)
                        .border_color(grounds.tile_edge)
                        .hover(move |tile| tile.bg(grounds.tile_hovered)),
                })
                .tooltip(move |_, cx| cx.new(|_| tip.clone()).into())
                .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                    cx.emit(SidebarEvent::Swarm(id.clone()))
                }))
                .child(footer_icon::sized(Icon::Swarm, color, ui.scale(17.0)))
                .into_any_element()
        });
        tiles.collect()
    }
}
