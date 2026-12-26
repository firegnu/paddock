//! How what is left looks (DESIGN §13 P5-224), by the approved mock-up
//! (`docs/设计稿/P5-224-额度显示/`): the colours, the thin line and what comes up under the mouse,
//! the same in the Overview (`window_quota.rs`) and in the menu bar's panel (`menubar_view.rs`).
//! What it says is `quota.rs`'s.
use crate::{
    card::Pick,
    fonts::UiFont,
    quota::{Level, Limit},
    theme::Theme,
    view::hsla,
};
use gpui::{
    Anchor, BoxShadow, Div, FontFeatures, FontWeight, Hsla, anchored, deferred, div, point,
    prelude::*, px, relative,
};
use std::sync::Arc;

/// Digits all as wide as each other.
pub fn even() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

fn fg(theme: &Theme, pick: Pick) -> Hsla {
    hsla(theme.fg(pick), 1.0)
}

/// The colour that says something is the matter; none while there is plenty.
fn alarm(theme: &Theme, limit: &Limit) -> Option<Hsla> {
    match limit.level {
        Level::Low => Some(fg(theme, |t| t.agents_yellow)),
        Level::UsedUp => Some(fg(theme, |t| t.agents_red)),
        Level::Plenty | Level::Unknown => None,
    }
}

/// The colour of the amount.
pub fn tone(theme: &Theme, limit: &Limit) -> Hsla {
    alarm(theme, limit).unwrap_or_else(|| match limit.level {
        Level::Plenty if !limit.old => fg(theme, |t| t.agents_text),
        _ => fg(theme, |t| t.agents_dimmer),
    })
}

/// The thin line, as much of it filled as is used.
pub fn line(theme: &Theme, ui: &UiFont, limit: &Limit) -> Div {
    let accent = fg(theme, |t| t.agents_accent);
    let fill = alarm(theme, limit).unwrap_or(accent.opacity(0.65));
    let fill = if limit.old { fill.opacity(0.4) } else { fill };
    div()
        .h(ui.px(2.0))
        .rounded(ui.px(1.0))
        .bg(accent.opacity(0.14))
        .child(
            div()
                .h_full()
                .w(relative(limit.used.unwrap_or_default()))
                .rounded(ui.px(1.0))
                .bg(fill),
        )
}

/// All there is of `limit`, over the right end of what it is a child of, as far as the window has
/// room there.
pub fn all(theme: &Theme, ui: &UiFont, limit: &Limit) -> Div {
    let dim = fg(theme, |t| t.agents_dim);
    let column = |at: usize| {
        let parts = limit.rows.iter().map(|row| {
            let part = div().h(ui.px(18.0)).child(row[at].clone());
            part.when(at == 1, |part| {
                part.font_weight(FontWeight::MEDIUM)
                    .text_color(fg(theme, |t| t.bright))
            })
        });
        div()
            .flex()
            .flex_col()
            .gap(ui.px(3.0))
            .when(at == 1, |column| column.items_end())
            .children(parts.collect::<Vec<_>>())
    };
    let ground = if theme.is_light() {
        gpui::white()
    } else {
        let accent = fg(theme, |t| t.agents_accent);
        hsla(theme.bg(|t| t.agents_bg), 1.0).blend(accent.opacity(0.13))
    };
    let card = div()
        .debug_selector(|| "limit-card".into())
        .max_w(ui.px(340.0))
        .pt(ui.px(10.0))
        .px(ui.px(14.0))
        .pb(ui.px(9.0))
        .rounded(ui.px(11.0))
        .bg(ground)
        .shadow(vec![BoxShadow {
            color: gpui::black().opacity(theme.shade(0.35)),
            offset: point(px(0.0), ui.px(10.0)),
            blur_radius: ui.px(30.0),
            spread_radius: px(0.0),
            inset: false,
        }])
        .text_size(ui.px(12.5))
        .line_height(ui.px(18.0))
        .font_features(even())
        .text_color(dim)
        .when(!limit.rows.is_empty(), |card| {
            card.child(
                div()
                    .flex()
                    .gap(ui.px(14.0))
                    .mb(ui.px(6.0))
                    .whitespace_nowrap()
                    .children((0..3).map(column).collect::<Vec<_>>()),
            )
        })
        .child(
            div()
                .whitespace_normal()
                .text_size(ui.px(11.5))
                .text_color(fg(theme, |t| t.agents_dimmer))
                .child(limit.note.clone()),
        );
    div()
        .absolute()
        .top_0()
        .right_0()
        .size(px(0.0))
        .child(deferred(
            anchored()
                .anchor(Anchor::BottomRight)
                .offset(point(px(0.0), -ui.px(9.0)))
                .snap_to_window_with_margin(px(8.0))
                .child(card),
        ))
}
