//! A paragraph of a chat (DESIGN §13 P5-237): words in their styles folded to a width, inline code
//! on a rounded ground of its own. GPUI folds text as English is, and may begin a line with a
//! Chinese comma or closing bracket; here no such mark begins a line, nor does an opening one end
//! it. The words themselves stay as they are, so what is copied has no line break of the folding.
use gpui::{
    App, AvailableSpace, Bounds, Element, ElementId, Font, GlobalElementId, Hsla,
    InspectorElementId, IntoElement, LayoutId, Pixels, Point, ShapedLine, SharedString, Style,
    TextAlign, TextRun, UnderlineStyle, Window, fill, point, px, size,
};
use std::{cell::RefCell, ops::Range, rc::Rc};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthChar;

/// Marks that never begin a line, whatever is before them.
const NOT_FIRST: &str = "，。、；：？！…‥·）】》」』〉〕〗］｝’”％‰℃々ー";
/// Nor these, unless a space is.
const NOT_FIRST_CLOSE: &str = ")]},.;:!?%'\"";
/// Marks that never end one.
const NOT_LAST: &str = "（【《「『〈〔〖［｛‘“([{'\"¥￥";

/// Whether a line may end between two letters: at a space, or beside a letter as wide as a Chinese
/// one, but never before a closing mark or after an opening one. A path may be cut after a slash.
fn may_fold(before: char, after: char) -> bool {
    let space = |c: char| c.is_whitespace() && !matches!(c, '\u{a0}' | '\u{202f}' | '\u{2007}');
    let wide = |c: char| c.width() == Some(2);
    if space(after) || NOT_FIRST.contains(after) {
        return false;
    }
    if space(before) {
        return true;
    }
    if NOT_FIRST_CLOSE.contains(after) || NOT_LAST.contains(before) {
        return false;
    }
    wide(before) || wide(after) || before == '/' && after.is_alphanumeric()
}

/// A letter, by the byte it is at, and where it begins and ends while all is in one line, with the
/// room its style keeps at either side.
#[derive(Clone, Copy, Debug)]
struct Cell {
    at: usize,
    from: Pixels,
    to: Pixels,
}

/// The lines `text` takes when none is wider than `width`, by their bytes: as much in each as goes,
/// a word cut only when it is wider than a line. Spaces at an end hang over it. No more than `most`.
fn fold(text: &str, cells: &[Cell], width: Pixels, most: usize) -> Vec<Range<usize>> {
    let mut lines = Vec::new();
    // The first letter of the line, and the last one it may end before.
    let (mut start, mut stop) = (0, 0);
    let mut before = None;
    for (n, cell) in cells.iter().enumerate() {
        let to = cells.get(n + 1).map_or(text.len(), |next| next.at);
        let mut letters = text[cell.at..to].chars();
        let letter = letters.next().unwrap_or_default();
        if before.is_some_and(|before| may_fold(before, letter)) {
            stop = n;
        }
        while n > start && !letter.is_whitespace() && cell.to - cells[start].from > width {
            let at = if stop > start { stop } else { n };
            lines.push(cells[start].at..cells[at].at);
            if lines.len() == most {
                return lines;
            }
            start = at;
        }
        before = letters.last().or(Some(letter));
    }
    lines.push(cells.get(start).map_or(0, |cell| cell.at)..text.len());
    lines
}

/// Words in one style, `len` bytes of the text.
#[derive(Clone)]
pub struct Run {
    pub len: usize,
    pub font: Font,
    pub size: Pixels,
    pub color: Hsla,
    pub underline: bool,
    /// Inline code: its ground, with [`PAD`] of it at either side.
    pub ground: Option<Hsla>,
}

/// The room at either side of inline code on its ground, by its size, and how round that is.
const PAD: f32 = 0.42;
const ROUND: f32 = 0.35;

impl Run {
    fn pad(&self) -> Pixels {
        match self.ground {
            Some(_) => self.size * PAD,
            None => px(0.0),
        }
    }

    fn shape(&self, text: &str, window: &Window) -> ShapedLine {
        let run = TextRun {
            len: text.len(),
            font: self.font.clone(),
            color: self.color,
            background_color: None,
            underline: self.underline.then(|| UnderlineStyle {
                thickness: px(1.0),
                color: Some(self.color.opacity(0.5)),
                wavy: false,
            }),
            strikethrough: None,
        };
        let text = text.to_owned().into();
        window
            .text_system()
            .shape_line(text, self.size, &[run], None)
    }
}

/// A part of a line in one style: its bytes, where it is drawn from and its letters.
struct Part {
    range: Range<usize>,
    x: Pixels,
    run: usize,
    line: ShapedLine,
}

/// The lines words were folded into, for the mouse to find its place in them. Those out of view
/// have no parts.
#[derive(Default)]
pub struct Folded {
    lines: Vec<(Range<usize>, Vec<Part>)>,
    height: Pixels,
    /// How far in each line begins, where they end at the right.
    aside: Vec<Pixels>,
}

impl Folded {
    /// The byte nearest `position`, from the words' top left corner.
    pub fn at(&self, position: Point<Pixels>) -> usize {
        let line = (position.y / self.height).floor().max(0.0) as usize;
        let line = line.min(self.lines.len().saturating_sub(1));
        let Some((range, parts)) = self.lines.get(line) else {
            return 0;
        };
        let x = position.x - self.aside.get(line).copied().unwrap_or_default();
        let part = parts.iter().find(|part| x < part.x + part.line.width());
        let Some(part) = part else {
            return if parts.is_empty() {
                range.start
            } else {
                range.end
            };
        };
        part.range.start + part.line.closest_index_for_x(x - part.x)
    }

    /// The byte under `position`, from the words' top left corner; none beside them.
    pub fn under(&self, position: Point<Pixels>) -> Option<usize> {
        let line = (position.y / self.height).floor();
        let line = (line >= 0.0).then_some(line as usize)?;
        let (_, parts) = self.lines.get(line)?;
        let x = position.x - self.aside.get(line).copied().unwrap_or_default();
        let part = parts.iter().rfind(|part| x >= part.x)?;
        Some(part.range.start + part.line.index_for_x(x - part.x)?)
    }

    /// Where byte `at` is in the line `parts` make.
    fn x(parts: &[Part], at: usize) -> Pixels {
        let part = parts.iter().find(|part| at <= part.range.end);
        let Some(part) = part.or(parts.last()) else {
            return px(0.0);
        };
        let at = at.clamp(part.range.start, part.range.end) - part.range.start;
        part.x + part.line.x_for_index(at)
    }
}

/// What is told where the words are once they are drawn.
type Told = Box<dyn FnOnce(Rc<Folded>, Bounds<Pixels>)>;

/// Words in their styles, folded to the room there is.
pub struct Words {
    text: SharedString,
    runs: Rc<Vec<Run>>,
    line: Pixels,
    most: usize,
    right: bool,
    selected: Option<(Range<usize>, Hsla)>,
    told: Option<Told>,
}

/// Each line as written, by its bytes and its letters.
type Cells = Vec<(Range<usize>, Vec<Cell>)>;

impl Words {
    /// `text` in `runs`, which are as long as it is, its lines `line` high.
    pub fn new(text: impl Into<SharedString>, runs: Vec<Run>, line: Pixels) -> Self {
        Words {
            text: text.into(),
            runs: Rc::new(runs),
            line,
            most: usize::MAX,
            right: false,
            selected: None,
            told: None,
        }
    }

    pub fn len(&self) -> usize {
        self.text.len()
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// No more than `most` lines.
    pub fn most(mut self, most: usize) -> Self {
        self.most = most;
        self
    }

    /// The lines end at the right.
    pub fn right(mut self, right: bool) -> Self {
        self.right = right;
        self
    }

    /// What is selected, by its bytes, and its ground.
    pub fn selected(mut self, selected: Option<(Range<usize>, Hsla)>) -> Self {
        self.selected = selected;
        self
    }

    /// `told` is told where the words are.
    pub fn told(mut self, told: impl FnOnce(Rc<Folded>, Bounds<Pixels>) + 'static) -> Self {
        self.told = Some(Box::new(told));
        self
    }

    /// The lines they take in `width`.
    pub fn count(&self, width: Pixels, window: &Window) -> usize {
        let cells = cells(&self.text, &self.runs, window);
        folds(&self.text, &cells, width, self.most).len()
    }
}

/// The styles in `range` of the text, each by its place in `runs` and its bytes.
fn within(runs: &[Run], range: Range<usize>) -> impl Iterator<Item = (usize, Range<usize>)> + '_ {
    let mut end = 0;
    runs.iter().enumerate().filter_map(move |(at, run)| {
        let from = end;
        end += run.len;
        let part = from.max(range.start)..end.min(range.end);
        (!part.is_empty()).then_some((at, part))
    })
}

fn cells(text: &str, runs: &[Run], window: &Window) -> Cells {
    let mut from = 0;
    let lines = text.split('\n').map(|line| {
        let range = from..from + line.len();
        from = range.end + 1;
        let (mut cells, mut x) = (Vec::new(), px(0.0));
        for (run, part) in within(runs, range.clone()) {
            let (run, start) = (&runs[run], part.start);
            let words = &text[part];
            let (line, pad) = (run.shape(words, window), run.pad());
            x += pad;
            let mut from = px(0.0);
            for (at, letter) in words.grapheme_indices(true) {
                let to = line.x_for_index(at + letter.len());
                cells.push(Cell {
                    at: start + at,
                    from: x + from - pad,
                    to: x + to + pad,
                });
                from = to;
            }
            x += line.width() + pad;
        }
        (range, cells)
    });
    lines.collect()
}

/// The lines `text` takes in `width`, no more than `most`, and how wide the widest is.
fn folds(text: &str, cells: &Cells, width: Pixels, most: usize) -> Vec<(Range<usize>, Pixels)> {
    let mut lines = Vec::new();
    for (range, cells) in cells {
        let first = range.start;
        let near: Vec<Cell> = cells
            .iter()
            .map(|cell| Cell {
                at: cell.at - first,
                ..*cell
            })
            .collect();
        let words = &text[range.clone()];
        for line in fold(words, &near, width, most - lines.len()) {
            let shown = line.start + words[line.clone()].trim_end().len();
            let from = near.partition_point(|cell| cell.at < line.start);
            let to = near.partition_point(|cell| cell.at < shown);
            let wide = match to > from {
                true => near[to - 1].to - near[from].from,
                false => px(0.0),
            };
            lines.push((first + line.start..first + line.end, wide));
        }
        if lines.len() == most {
            break;
        }
    }
    lines
}

/// The letters as set, once in a frame.
#[derive(Default)]
pub struct Known(RefCell<Option<Cells>>);

impl IntoElement for Words {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for Words {
    type RequestLayoutState = Rc<Known>;
    type PrepaintState = Rc<Folded>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        _: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let known: Self::RequestLayoutState = Rc::default();
        let (text, runs, shaped) = (self.text.clone(), self.runs.clone(), known.clone());
        let (line, most) = (self.line, self.most);
        let id = window.request_measured_layout(Style::default(), move |given, room, window, _| {
            let width = given.width.unwrap_or(match room.width {
                AvailableSpace::Definite(width) => width,
                _ => Pixels::MAX,
            });
            let mut shaped = shaped.0.borrow_mut();
            let cells = shaped.get_or_insert_with(|| cells(&text, &runs, window));
            let lines = folds(&text, cells, width + SLACK, most);
            let widest = lines.iter().map(|(_, wide)| *wide);
            let widest = widest.fold(px(0.0), Pixels::max).ceil();
            size(
                given.width.unwrap_or(widest.min(width)),
                line * lines.len() as f32,
            )
        });
        (id, known)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        known: &mut Self::RequestLayoutState,
        window: &mut Window,
        _: &mut App,
    ) -> Rc<Folded> {
        let mut known = known.0.borrow_mut();
        let cells = known.get_or_insert_with(|| cells(&self.text, &self.runs, window));
        let lines = folds(&self.text, cells, bounds.size.width + SLACK, self.most);
        let seen = window.content_mask().bounds;
        let mut folded = Folded {
            height: self.line,
            ..Folded::default()
        };
        for (at, (range, wide)) in lines.into_iter().enumerate() {
            let top = bounds.top() + self.line * at as f32;
            let (mut parts, mut x) = (Vec::new(), px(0.0));
            if top < seen.bottom() && top + self.line > seen.top() {
                for (run, range) in within(&self.runs, range.clone()) {
                    let line = self.runs[run].shape(&self.text[range.clone()], window);
                    x += self.runs[run].pad();
                    let end = x + line.width() + self.runs[run].pad();
                    parts.push(Part {
                        range,
                        x: std::mem::replace(&mut x, end),
                        run,
                        line,
                    });
                }
            }
            folded.lines.push((range, parts));
            folded.aside.push(match self.right {
                true => bounds.size.width - wide,
                false => px(0.0),
            });
        }
        Rc::new(folded)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        folded: &mut Rc<Folded>,
        window: &mut Window,
        cx: &mut App,
    ) {
        // Every letter stands on its line's one base, that of the words around code: another font
        // in a line, Chinese beside English say, does not move it.
        let around = self.runs.iter().find(|run| run.ground.is_none());
        let Some(around) = around.or(self.runs.first()) else {
            return;
        };
        let text = window.text_system().clone();
        // How far up and down its letters go: a font tells the second below nought.
        let tall = |run: &Run| {
            let font = text.resolve_font(&run.font);
            let down = text.descent(font, run.size).abs();
            (text.ascent(font, run.size), down)
        };
        let (up, down) = tall(around);
        let base = (self.line - up - down) / 2.0 + up;
        for (at, (range, parts)) in folded.lines.iter().enumerate() {
            let left = bounds.left() + folded.aside[at];
            let top = bounds.top() + self.line * at as f32;
            for part in parts {
                let run = &self.runs[part.run];
                if let Some(ground) = run.ground {
                    let (up, down) = tall(run);
                    let ground = fill(
                        Bounds::from_corners(
                            point(left + part.x - run.pad(), top + base - up - px(1.0)),
                            point(
                                left + part.x + part.line.width() + run.pad(),
                                top + base + down + px(1.0),
                            ),
                        ),
                        ground,
                    );
                    window.paint_quad(ground.corner_radii(run.size * ROUND));
                }
            }
            if let Some((selected, ground)) = &self.selected {
                let part = selected.start.max(range.start)..selected.end.min(range.end);
                if !part.is_empty() && !parts.is_empty() {
                    let x = |at| left + Folded::x(parts, at);
                    let part = Bounds::from_corners(
                        point(x(part.start), top),
                        point(x(part.end), top + self.line),
                    );
                    window.paint_quad(fill(part, *ground));
                }
            }
            for part in parts {
                let line = &part.line;
                // Where it would put its base itself.
                let own = (self.line - line.ascent - line.descent) / 2.0 + line.ascent;
                let origin = point(left + part.x, top + base - own);
                let _ = line.paint(origin, self.line, TextAlign::Left, None, window, cx);
            }
        }
        if let Some(told) = self.told.take() {
            told(folded.clone(), bounds);
        }
    }
}

/// Their own width, told back rounded, still has them in the lines they were in.
const SLACK: Pixels = px(0.5);

#[cfg(test)]
mod tests {
    use super::*;

    /// `text` folded to `columns`, its letters one or two of them wide as a terminal has them.
    fn folded(text: &str, columns: usize) -> Vec<&str> {
        let mut x = 0.0;
        let cells = text.grapheme_indices(true).map(|(at, letter)| {
            let from = x;
            x += letter.chars().next().and_then(|c| c.width()).unwrap_or(0) as f32;
            Cell {
                at,
                from: px(from),
                to: px(x),
            }
        });
        let cells: Vec<Cell> = cells.collect();
        let lines = fold(text, &cells, px(columns as f32), usize::MAX);
        lines.into_iter().map(|line| &text[line]).collect()
    }

    /// A comma, a full stop or a closing bracket goes with the letter before it, and an opening one
    /// with the letter after.
    #[test]
    fn no_line_begins_with_a_closing_mark_or_ends_with_an_opening_one() {
        assert_eq!(folded("先写测试，再改", 8), ["先写测", "试，再改"]);
        assert_eq!(folded("改好了。提交吧", 6), ["改好", "了。提", "交吧"]);
        assert_eq!(folded("看（一）这里", 6), ["看", "（一）", "这里"]);
        for text in [
            "先写测试，确认它现在会失败。然后改（见上文），改完“再跑一次”：都过了！",
            "说明、理由；《设计》里写了「为什么」……是吗？是。(ok), 100%完成",
        ] {
            for columns in 6..40 {
                let lines = folded(text, columns);
                assert_eq!(lines.concat(), text);
                for line in &lines[1..] {
                    let first = line.chars().next().unwrap();
                    assert!(!NOT_FIRST.contains(first), "{columns}: {lines:?}");
                }
                for line in &lines[..lines.len() - 1] {
                    let last = line.chars().last().unwrap();
                    assert!(!NOT_LAST.contains(last), "{columns}: {lines:?}");
                }
            }
        }
    }

    /// English stays whole words, a space hangs over the end of its line, and what is longer than a
    /// line is cut: a path after a slash, else anywhere.
    #[test]
    fn words_stay_whole_where_they_go_in_a_line() {
        assert_eq!(
            folded("see (the docs), then don’t", 9),
            ["see (the ", "docs), ", "then ", "don’t"]
        );
        assert_eq!(
            folded("改 load_all() 这里", 8),
            ["改 ", "load_all", "() 这里"]
        );
        assert_eq!(folded("a /usr/local/bin", 8), ["a /usr/", "local/", "bin"]);
        assert_eq!(folded("in .gitignore", 10), ["in ", ".gitignore"]);
        assert_eq!(folded("", 8), [""]);
    }
}
