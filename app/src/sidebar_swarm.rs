//! The swarms over the list (DESIGN §13 P5-265): a row for each, which stands for all its agents,
//! whose cards are not in the list then. The window tells which ([`Sidebar::set_swarms`]).
use super::*;
use crate::swarm::{self, Swarm};
use std::collections::HashSet;

/// Sizes at the base interface size: an agent's tile, its icon and the room between two.
const HEAD: f32 = 22.0;
const HEAD_ICON: f32 = 13.0;
const HEAD_GAP: f32 = 5.0;
/// The most tiles in a row; with more agents the last is how many are left out.
const HEADS: usize = 8;

/// A swarm as its row has it.
#[derive(Clone, PartialEq)]
pub struct SwarmRow {
    pub swarm: Rc<Swarm>,
    /// The active pane shows its table.
    pub active: bool,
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
            self.swarms = swarms;
            self.listing.panel.gathered = gathered;
            cx.notify();
        }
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
        let (summary, tone) = swarm.summary();
        let color = toned(&self.theme, tone);
        let topic = swarm.topic.trim().lines().next().unwrap_or_default();
        let id = swarm.id.clone();
        let selector = format!("swarm-row-{id}");
        let one_line = |line: Div| line.overflow_hidden().whitespace_nowrap().text_ellipsis();
        div()
            .id(SharedString::from(selector.clone()))
            .debug_selector(move || selector)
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
                                    .flex_shrink_0()
                                    .text_size(ui.px(ROW_TIME))
                                    .text_color(fg(|t| t.agents_dimmer))
                                    .child(format!("{}m", swarm.took())),
                            ),
                    )
                    .child(
                        one_line(div())
                            .mt(px(2.0))
                            .text_size(ui.px(SECOND_SIZE))
                            .text_color(color)
                            .child(summary),
                    )
                    .child(self.swarm_heads(swarm, ui)),
            )
            .into_any_element()
    }

    /// Its agents, small: those who wait come after the others when there are many.
    fn swarm_heads(&self, swarm: &Swarm, ui: &UiFont) -> Div {
        let mut members: Vec<_> = swarm.members.iter().collect();
        let more = members.len() > HEADS;
        if more {
            members.sort_by_key(|member| member.state == "waiting");
            members.truncate(HEADS - 1);
        }
        let left = swarm.members.len() - members.len();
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
            div()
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

    /// The collapsed strip's: a tile for each, over the agents'.
    pub(super) fn swarm_tiles(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let ui = UiFont::get(cx);
        let grounds = self.grounds();
        let accent = hsla(self.theme.fg(|t| t.agents_accent), 1.0);
        let tiles = self.swarms.iter().map(|row| {
            let (summary, tone) = row.swarm.summary();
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
