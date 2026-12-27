//! Markdown's blocks (`markdown.rs`) drawn, as the Kanban task dialog's Preview and the Inbox's
//! reply show them; and the table alone for the Cairn tab, which draws the rest of its text its
//! own way.
use crate::{
    fonts::UiFont,
    markdown::{self, Block, Marker, Span},
    popover,
    theme::Theme,
    view::hsla,
};
use gpui::{
    AnyElement, Div, Font, FontStyle, FontWeight, HighlightStyle, Hsla, SharedString, StyledText,
    UnderlineStyle, div, prelude::*, px, relative,
};
use std::ops::Range;

/// The colours the blocks are drawn in.
#[derive(Clone, Copy)]
pub struct Colors {
    /// Headings, and a table's head.
    pub bright: Hsla,
    /// Everything else's words.
    pub text: Hsla,
    /// List markers.
    pub marker: Hsla,
    /// Links.
    pub link: Hsla,
    /// The ground under code.
    pub code: Hsla,
    /// The lines between a table's rows.
    pub rule: Hsla,
}

impl Colors {
    pub fn of(theme: &Theme) -> Self {
        let fg =
            |pick: fn(&crate::preset::Theme) -> crate::preset::Color| hsla(theme.fg(pick), 1.0);
        Colors {
            bright: fg(|t| t.bright),
            text: fg(|t| t.agents_branch),
            marker: fg(|t| t.agents_dimmer),
            link: fg(|t| t.agents_accent),
            code: popover::lit(theme),
            rule: fg(|t| t.agents_rule),
        }
    }
}

/// `blocks` one under another, their words wrapping; empty for none.
pub fn blocks(blocks: &[Block], mono: &Font, colors: Colors, ui: &UiFont) -> Div {
    blocks_by(blocks, mono, colors, ui, &mut plain(&mono.family, colors))
}

/// Words to draw in a block's place for them: in their styles, or a code block's lines.
pub enum Words<'a> {
    Styled(&'a [Span]),
    Code(&'a str),
}

/// The words as they are, for what only shows them.
fn plain(mono: &SharedString, colors: Colors) -> impl FnMut(Words) -> AnyElement {
    move |words| match words {
        Words::Styled(spans) => {
            styled(spans, mono, colors.code, colors.link, None).into_any_element()
        }
        Words::Code(text) => text.to_owned().into_any_element(),
    }
}

/// [`blocks`], each block's words drawn by `words`, asked in the order they are read: a chat's can
/// be selected (`chat_text.rs`).
pub fn blocks_by(
    blocks: &[Block],
    mono: &Font,
    colors: Colors,
    ui: &UiFont,
    words: &mut dyn FnMut(Words) -> AnyElement,
) -> Div {
    let mut out = div()
        .flex()
        .flex_col()
        .gap(ui.px(6.0))
        .text_size(ui.px(13.0))
        .line_height(relative(1.55))
        .text_color(colors.text);
    for (n, block) in blocks.iter().enumerate() {
        out = out.child(match block {
            Block::Heading(level, spans) => div()
                .when(n > 0, |heading| heading.mt(ui.px(6.0)))
                .text_size(ui.px(match level {
                    1 => 16.0,
                    2 => 14.5,
                    _ => 13.5,
                }))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.bright)
                .child(words(Words::Styled(spans))),
            Block::Paragraph(spans) => div().child(words(Words::Styled(spans))),
            Block::Item {
                depth,
                marker,
                spans,
            } => {
                let marker = match marker {
                    Some(Marker::Bullet) if *depth == 0 => "•".to_owned(),
                    Some(Marker::Bullet) => "◦".to_owned(),
                    Some(Marker::Number(n)) => format!("{n}."),
                    None => String::new(),
                };
                div()
                    .flex()
                    .gap(ui.px(8.0))
                    .pl(ui.px(18.0 * *depth as f32))
                    .child(
                        div()
                            .flex_shrink_0()
                            .min_w(ui.px(12.0))
                            .text_color(colors.marker)
                            .child(marker),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .child(words(Words::Styled(spans))),
                    )
            }
            Block::Code(text) => div()
                .px(ui.px(10.0))
                .py(ui.px(8.0))
                .rounded(ui.px(6.0))
                .bg(colors.code)
                .font(mono.clone())
                .text_size(ui.px(12.0))
                .child(words(Words::Code(text))),
            Block::Table { head, rows } => table_by(head, rows, colors, ui, words),
        });
    }
    out
}

/// A table: its head in bold on a faint ground, a thin line between its rows, and each cell's
/// words wrapping in its column, so it is never wider than its place. The columns share the
/// width as [`markdown::shares`] says.
pub fn table(
    head: &[Vec<Span>],
    rows: &[Vec<Vec<Span>>],
    mono: &SharedString,
    colors: Colors,
    ui: &UiFont,
) -> Div {
    table_by(head, rows, colors, ui, &mut plain(mono, colors))
}

fn table_by(
    head: &[Vec<Span>],
    rows: &[Vec<Vec<Span>>],
    colors: Colors,
    ui: &UiFont,
    words: &mut dyn FnMut(Words) -> AnyElement,
) -> Div {
    let shares = markdown::shares(head, rows);
    let mut line = |cells: &[Vec<Span>]| {
        let mut row = div().flex().items_start();
        for (column, share) in shares.iter().enumerate() {
            let spans = cells.get(column).map(Vec::as_slice).unwrap_or_default();
            row = row.child(
                div()
                    .flex_shrink_0()
                    .w(relative(*share))
                    .min_w(px(0.0))
                    .px(ui.px(8.0))
                    .py(ui.px(5.0))
                    .child(words(Words::Styled(spans))),
            );
        }
        row
    };
    div()
        .flex()
        .flex_col()
        .rounded(ui.px(6.0))
        .border_1()
        .border_color(colors.rule)
        .overflow_hidden()
        .child(
            line(head)
                .bg(colors.code.opacity(0.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.bright),
        )
        .children(
            rows.iter()
                .map(|row| line(row).border_t_1().border_color(colors.rule)),
        )
}

/// Markdown's words in their styles: bold, italic, inline code in `mono` on `code`, and links in
/// `link`, underlined; what is `selected`, by its bytes, on that ground.
pub fn styled(
    spans: &[Span],
    mono: &SharedString,
    code: Hsla,
    link: Hsla,
    selected: Option<(Range<usize>, Hsla)>,
) -> StyledText {
    let mut text = String::new();
    let (mut highlights, mut fonts) = (Vec::new(), Vec::new());
    for span in spans {
        let start = text.len();
        text.push_str(&span.text);
        let range = start..text.len();
        let mut style = HighlightStyle::default();
        if span.bold {
            style.font_weight = Some(FontWeight::BOLD);
        }
        if span.italic {
            style.font_style = Some(FontStyle::Italic);
        }
        if span.link {
            style.color = Some(link);
            style.underline = Some(UnderlineStyle {
                thickness: px(1.0),
                color: Some(link),
                wavy: false,
            });
        }
        if span.code {
            style.background_color = Some(code);
            fonts.push((range.clone(), mono.clone()));
        }
        if style != HighlightStyle::default() {
            highlights.push((range, style));
        }
    }
    if let Some((range, ground)) = selected {
        highlights = on(highlights, range, ground);
    }
    StyledText::new(text)
        .with_highlights(highlights)
        .with_font_family_overrides(fonts)
}

/// `highlights`, in order and apart, with `range` on `ground` whatever was under it.
fn on(
    highlights: Vec<(Range<usize>, HighlightStyle)>,
    range: Range<usize>,
    ground: Hsla,
) -> Vec<(Range<usize>, HighlightStyle)> {
    let lit = |style: HighlightStyle| HighlightStyle {
        background_color: Some(ground),
        ..style
    };
    let mut out = Vec::new();
    let mut at = range.start;
    for (part, style) in highlights {
        let (from, to) = (part.start.max(range.start), part.end.min(range.end));
        if from >= to {
            if part.start >= range.end && at < range.end {
                out.push((at..range.end, lit(HighlightStyle::default())));
                at = range.end;
            }
            out.push((part, style));
            continue;
        }
        out.push((at..from, lit(HighlightStyle::default())));
        out.push((part.start..from, style));
        out.push((from..to, lit(style)));
        out.push((to..part.end, style));
        at = to;
    }
    out.push((at..range.end, lit(HighlightStyle::default())));
    // A part before the selection begins ahead of the words between them.
    out.retain(|(range, _)| !range.is_empty());
    out.sort_by_key(|(range, _)| range.start);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_words_take_their_ground_over_the_styles_in_them() {
        let style = |weight| HighlightStyle {
            font_weight: Some(weight),
            ..HighlightStyle::default()
        };
        let (bold, code) = (style(FontWeight::BOLD), style(FontWeight::LIGHT));
        let ground = gpui::red();
        let highlights = vec![(0..3, bold), (5..9, code), (12..14, bold)];
        let grounds = |range: Range<usize>| -> Vec<(Range<usize>, bool, Option<FontWeight>)> {
            on(highlights.clone(), range, ground)
                .into_iter()
                .map(|(range, style)| {
                    (
                        range,
                        style.background_color == Some(ground),
                        style.font_weight,
                    )
                })
                .collect()
        };
        let (bold, code) = (Some(FontWeight::BOLD), Some(FontWeight::LIGHT));
        assert_eq!(
            grounds(2..7),
            [
                (0..2, false, bold),
                (2..3, true, bold),
                (3..5, true, None),
                (5..7, true, code),
                (7..9, false, code),
                (12..14, false, bold),
            ]
        );
        assert_eq!(
            grounds(9..12),
            [
                (0..3, false, bold),
                (5..9, false, code),
                (9..12, true, None),
                (12..14, false, bold),
            ]
        );
        assert_eq!(grounds(14..20).last(), Some(&(14..20, true, None)));
    }
}
