//! The words of a chat (DESIGN §13 P5-230): selected with the mouse across messages and opened
//! steps, and copied. Only what is in view is drawn, so what is selected is kept by the item and
//! the place in its words rather than by where it is on screen.
use crate::{
    chat::{Line, Tone},
    chat_words::{Folded, Words},
    markdown::{self, Block},
};
use gpui::{
    App, Bounds, Canvas, Font, Hsla, Pixels, Point, ShapedLine, Styled, TextAlign, TextRun, Window,
    canvas, fill, point, px, size,
};
use std::{
    cell::{Cell, RefCell},
    cmp::Ordering,
    ops::Range,
    rc::Rc,
};
use unicode_segmentation::UnicodeSegmentation;

/// A place in the words: the item, which of its pieces (a paragraph, a cell, a line of output),
/// and the byte in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spot {
    pub item: String,
    pub piece: usize,
    pub at: usize,
}

/// What is selected: from where the mouse was pressed to where it is, whichever comes first.
#[derive(Clone, Debug, Default)]
pub struct Selection {
    ends: Option<(Spot, Spot)>,
    pub dragging: bool,
}

impl Selection {
    pub fn start(&mut self, spot: Spot) {
        self.ends = Some((spot.clone(), spot));
        self.dragging = true;
    }

    /// The end moves to `spot`; whether that changed anything.
    pub fn drag(&mut self, spot: Spot) -> bool {
        match &mut self.ends {
            Some((_, end)) if *end != spot => {
                *end = spot;
                true
            }
            _ => false,
        }
    }

    /// Selects `range` of the piece `spot` is in.
    pub fn set(&mut self, spot: &Spot, range: Range<usize>) {
        let at = |at| Spot { at, ..spot.clone() };
        self.ends = Some((at(range.start), at(range.end)));
    }

    /// Whether anything was selected before.
    pub fn clear(&mut self) -> bool {
        self.dragging = false;
        self.ends.take().is_some()
    }

    pub fn is_empty(&self) -> bool {
        self.ends.as_ref().is_none_or(|(from, to)| from == to)
    }

    /// The items its two ends are in.
    pub fn ids(&self) -> impl Iterator<Item = &str> {
        let ends = self.ends.iter();
        ends.flat_map(|(from, to)| [from.item.as_str(), to.item.as_str()])
    }

    /// Both ends in the order they are read, each with its item's place in the conversation; none
    /// once an item is gone.
    fn ordered(&self, place: impl Fn(&str) -> Option<usize>) -> Option<(End<'_>, End<'_>)> {
        let (from, to) = self.ends.as_ref()?;
        let from = (place(&from.item)?, from);
        let to = (place(&to.item)?, to);
        let before = |a: &End, b: &End| (a.0, a.1.piece, a.1.at).cmp(&(b.0, b.1.piece, b.1.at));
        Some(match before(&from, &to) {
            Ordering::Greater => (to, from),
            _ => (from, to),
        })
    }

    /// What is selected of the item at `item`'s piece `piece`, `len` bytes long.
    pub fn within(
        &self,
        (item, piece, len): (usize, usize, usize),
        place: impl Fn(&str) -> Option<usize>,
    ) -> Option<Range<usize>> {
        let ((first, from), (last, to)) = self.ordered(place)?;
        let here = (item, piece);
        if here < (first, from.piece) || here > (last, to.piece) {
            return None;
        }
        let start = if here == (first, from.piece) {
            from.at
        } else {
            0
        };
        let end = if here == (last, to.piece) { to.at } else { len };
        (start < end.min(len)).then(|| start..end.min(len))
    }

    /// The words selected, for the clipboard: `pieces` gives an item's, each with what follows it.
    /// Items apart are set apart by an empty line.
    pub fn copied(
        &self,
        place: impl Fn(&str) -> Option<usize>,
        pieces: impl Fn(usize) -> Vec<(String, char)>,
    ) -> String {
        let Some(((first, _), (last, _))) = self.ordered(&place) else {
            return String::new();
        };
        let mut items = Vec::new();
        for item in first..=last {
            let mut words = String::new();
            for (piece, (text, after)) in pieces(item).into_iter().enumerate() {
                match self.within((item, piece, text.len()), &place) {
                    Some(range) => {
                        words.push_str(text.get(range).unwrap_or_default());
                        words.push(after);
                    }
                    // An empty line between two that are selected.
                    None if text.is_empty() && !words.is_empty() => words.push(after),
                    None => {}
                }
            }
            let words = words.trim_end_matches(['\n', '\t']);
            if !words.is_empty() {
                items.push(words.to_owned());
            }
        }
        items.join("\n\n")
    }
}

/// A message's words in the order `chat_draw.rs` draws them, each with what follows it when copied: a tab between a table's cells, else a line break.
pub fn pieces(blocks: &[Block]) -> Vec<(String, char)> {
    let words = |spans: &[markdown::Span]| -> String {
        spans.iter().map(|span| span.text.as_str()).collect()
    };
    let mut pieces = Vec::new();
    for block in blocks {
        match block {
            Block::Heading(_, spans) | Block::Paragraph(spans) | Block::Item { spans, .. } => {
                pieces.push((words(spans), '\n'));
            }
            Block::Code(text) => pieces.push((text.clone(), '\n')),
            Block::Table { head, rows } => {
                let columns = markdown::shares(head, rows).len();
                for row in std::iter::once(head).chain(rows) {
                    for column in 0..columns {
                        let text = row.get(column).map(|cell| words(cell)).unwrap_or_default();
                        pieces.push((text, if column + 1 < columns { '\t' } else { '\n' }));
                    }
                }
            }
        }
    }
    pieces
}

/// The word around byte `at` in `text`.
pub fn word(text: &str, at: usize) -> Range<usize> {
    let mut words = text.split_word_bound_indices();
    let found = words.find(|(start, word)| at < start + word.len());
    found.map_or(text.len()..text.len(), |(start, word)| {
        start..start + word.len()
    })
}

/// An end of what is selected, with its item's place in the conversation.
type End<'a> = (usize, &'a Spot);

enum Shape {
    Words(Rc<Folded>),
    /// One line, from its left end.
    Line(Box<ShapedLine>, Point<Pixels>),
}

struct Piece {
    item: String,
    piece: usize,
    bounds: Bounds<Pixels>,
    shape: Shape,
}

/// The pieces in view as last drawn, for the mouse to find its place in them.
#[derive(Clone, Default)]
pub struct Drawn(Rc<RefCell<Vec<Piece>>>);

impl Drawn {
    pub fn clear(&self) {
        self.0.borrow_mut().clear();
    }

    /// The place in the words nearest `position`; none when there are no words in view.
    pub fn spot(&self, position: Point<Pixels>) -> Option<Spot> {
        let away = |from: Pixels, to: Pixels, at: Pixels| (from - at).max(at - to).max(px(0.0));
        let drawn = self.0.borrow();
        let piece = drawn.iter().min_by(|a, b| {
            let far = |piece: &Piece| {
                let bounds = piece.bounds;
                (
                    f32::from(away(bounds.top(), bounds.bottom(), position.y)),
                    f32::from(away(bounds.left(), bounds.right(), position.x)),
                )
            };
            far(a).partial_cmp(&far(b)).unwrap_or(Ordering::Equal)
        })?;
        let at = match &piece.shape {
            Shape::Words(folded) => folded.at(position - piece.bounds.origin),
            Shape::Line(line, origin) => line.closest_index_for_x(position.x - origin.x),
        };
        Some(Spot {
            item: piece.item.clone(),
            piece: piece.piece,
            at,
        })
    }

    /// The place in the words `position` is right over; none beside them.
    pub fn under(&self, position: Point<Pixels>) -> Option<Spot> {
        self.0.borrow().iter().find_map(|piece| {
            let Shape::Words(folded) = &piece.shape else {
                return None;
            };
            let at = folded.under(position - piece.bounds.origin)?;
            Some(Spot {
                item: piece.item.clone(),
                piece: piece.piece,
                at,
            })
        })
    }

    /// `words`, found by the mouse as `item`'s piece `piece`.
    pub fn words(&self, item: &str, piece: usize, words: Words) -> Words {
        let (drawn, item) = (self.clone(), item.to_owned());
        words.told(move |folded, bounds| {
            drawn.0.borrow_mut().push(Piece {
                item,
                piece,
                bounds,
                shape: Shape::Words(folded),
            })
        })
    }
}

/// The colours an opened step's lines are drawn in.
#[derive(Clone, Copy)]
pub struct Inks {
    pub text: Hsla,
    pub faint: Hsla,
    pub added: Hsla,
    pub removed: Hsla,
    pub selected: Hsla,
}

/// How an opened step's lines are set.
#[derive(Clone)]
pub struct Set {
    pub font: Font,
    pub size: Pixels,
    pub line: Pixels,
    /// The room at a line's left.
    pub side: Pixels,
    pub inks: Inks,
}

/// How far an opened step is scrolled sideways, and how far it can be.
pub type Aside = Rc<Cell<(Pixels, Pixels)>>;

/// An opened step's `lines`, `item`'s pieces: one under another, not folded, each as wide as it is.
/// Only those in view are set, however many there are. `selected` gives what is selected of one.
pub fn lines(
    item: String,
    lines: Rc<Vec<Line>>,
    shown: usize,
    set: Set,
    aside: Aside,
    selected: impl Fn(usize, usize) -> Option<Range<usize>> + 'static,
    drawn: Drawn,
) -> Canvas<Vec<(usize, ShapedLine)>> {
    let height = set.line * shown as f32;
    let shaped = set.clone();
    let source = lines.clone();
    let reach = aside.clone();
    canvas(
        move |bounds: Bounds<Pixels>, window: &mut Window, _: &mut App| {
            let seen = window.content_mask().bounds.intersect(&bounds);
            let from = ((seen.top() - bounds.top()) / shaped.line).floor().max(0.0) as usize;
            let to = ((seen.bottom() - bounds.top()) / shaped.line)
                .ceil()
                .max(0.0) as usize;
            let mut widest = px(0.0);
            let set: Vec<(usize, ShapedLine)> = (from..to.min(shown))
                .map(|at| {
                    let line = &source[at];
                    let run = TextRun {
                        len: line.text.len(),
                        font: shaped.font.clone(),
                        color: if line.tone == Tone::Faint {
                            shaped.inks.faint
                        } else {
                            shaped.inks.text
                        },
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    };
                    let text = window.text_system();
                    let line = text.shape_line(line.text.clone(), shaped.size, &[run], None);
                    widest = widest.max(line.width());
                    (at, line)
                })
                .collect();
            let (x, before) = reach.get();
            let most = (widest + shaped.side * 2.0 - bounds.size.width).max(px(0.0));
            // Not less far than it is: a longer line out of view may have let it.
            reach.set((x, if x > px(0.0) { most.max(before) } else { most }));
            set
        },
        move |bounds, shaped, window, cx| {
            for (at, line) in shaped {
                let top = bounds.top() + set.line * at as f32;
                let row = Bounds::new(point(bounds.left(), top), size(bounds.size.width, set.line));
                let ground = match lines[at].tone {
                    Tone::Added => Some(set.inks.added),
                    Tone::Removed => Some(set.inks.removed),
                    Tone::Plain | Tone::Faint => None,
                };
                if let Some(ground) = ground {
                    window.paint_quad(fill(row, ground));
                }
                let origin = point(bounds.left() + set.side - aside.get().0, top);
                if let Some(range) = selected(at, lines[at].text.len()) {
                    let x = |at| origin.x + line.x_for_index(at);
                    let part = Bounds::from_corners(
                        point(x(range.start), top),
                        point(x(range.end), top + set.line),
                    );
                    window.paint_quad(fill(part, set.inks.selected));
                }
                let _ = line.paint(origin, set.line, TextAlign::Left, None, window, cx);
                drawn.0.borrow_mut().push(Piece {
                    item: item.clone(),
                    piece: at,
                    bounds: row,
                    shape: Shape::Line(Box::new(line), origin),
                });
            }
        },
    )
    .w_full()
    .h(height)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spot(item: &str, piece: usize, at: usize) -> Spot {
        Spot {
            item: item.into(),
            piece,
            at,
        }
    }

    /// Two messages with steps between them that are not open, dragged either way.
    #[test]
    fn what_is_selected_across_messages_is_copied_in_the_order_it_is_read() {
        let place = |id: &str| ["u1", "c1", "a1"].iter().position(|known| *known == id);
        let said = markdown::blocks(
            "It loads **all** of it.\n\n- one\n- two\n\n| a | b |\n|-|-|\n| c | d |",
        );
        let words = |item: usize| match item {
            0 => vec![("Why so slow?".to_owned(), '\n')],
            2 => pieces(&said),
            _ => Vec::new(),
        };
        let (from, to) = (spot("u1", 0, 4), spot("a1", 5, 1));
        for (from, to) in [(from.clone(), to.clone()), (to, from)] {
            let mut selection = Selection::default();
            selection.start(from);
            assert!(selection.is_empty());
            assert!(selection.drag(to));
            assert!(!selection.is_empty());
            assert_eq!(
                selection.copied(place, words),
                "so slow?\n\nIt loads all of it.\none\ntwo\na\tb\nc"
            );
            assert_eq!(selection.within((0, 0, 12), place), Some(4..12));
            assert_eq!(selection.within((2, 0, 19), place), Some(0..19));
            assert_eq!(selection.within((2, 5, 1), place), Some(0..1));
            assert_eq!(selection.within((2, 6, 1), place), None);
        }
        // An item that is gone takes the selection with it.
        let mut selection = Selection::default();
        selection.start(spot("u1", 0, 0));
        selection.drag(spot("gone", 0, 2));
        assert_eq!(selection.copied(place, words), "");
    }

    #[test]
    fn a_double_click_selects_the_word_under_it() {
        let text = "runs cargo-test 导出";
        assert_eq!(&text[word(text, 6)], "cargo");
        assert_eq!(&text[word(text, 0)], "runs");
        assert_eq!(word(text, text.len()), text.len()..text.len());
    }
}
