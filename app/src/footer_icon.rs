//! paddock's icons: Lucide's, with a faint tint in their closed parts, and two drawn in its manner
//! (`assets/icons/`, DESIGN §13 P5-219). Each is drawn from its SVG as shapes rather than as a
//! picture, so its parts can move (`motion.rs`) and small ones can keep their weight.
use crate::fonts::UiFont;
use gpui::{
    App, Bounds, FillOptions, Hsla, IntoElement, PathBuilder, PathStyle, Pixels, Point, Styled,
    Window, canvas, point, px,
};
use resvg::{
    tiny_skia::{self, LineCap, LineJoin, PathSegment, Stroke},
    usvg,
};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

/// The icons' square, in points, at the base interface size.
pub const SIZE: f32 = 16.0;
/// The grid the SVGs are drawn on, and its units in a point of `SIZE`.
const GRID: f32 = 24.0;
const UNIT: f32 = GRID / SIZE;
/// An icon smaller than this, in points at the base interface size, keeps the line it has at this
/// size, so it looks as heavy as the icons beside it.
const FULL_WEIGHT: f32 = 14.0;
/// Where the bell hangs from: it swings about this point.
const BELL_PIVOT: (f32, f32) = (12.0, 3.0);
/// The middle of the grid, and of `Search`'s lens.
const CENTRE: (f32, f32) = (12.0, 12.0);
const LENS: (f32, f32) = (11.0, 11.0);
/// The radius of `StopAgent`'s corners at rest, and how far in from the grid its sides are.
const STOP_CORNER: f32 = 2.0;
const STOP_INSET: f32 = 3.0;
/// The ends of `Actions`' rails.
const RAILS: (f32, f32) = (3.0, 21.0);
/// Where `Actions` starts drawing, in from its square's left side: its rails' round ends.
pub const ACTIONS_LEFT: f32 = 17.0 / 12.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    /// An up and a down arrow side by side.
    Sort,
    /// A square with a bar across: fold everything.
    Fold,
    /// A circled plus.
    NewAgent,
    /// A terminal window with a `>_` prompt.
    NewShell,
    /// Three sheets stacked, a plus at the bottom right: New Workspace….
    NewWorkspace,
    /// A rounded square: a stop that is not a card's.
    Stop,
    /// The same square: a card's Stop…, which presses in.
    StopAgent,
    /// Two rounded squares, one behind and up to the left of the other: copy.
    Copy,
    /// The window's own: a cross, for closing a tab or a pane.
    Close,
    /// A plus: a new tab.
    Plus,
    /// A frame cut into two halves by a seam that stands out of it, the right one tinted: split
    /// the pane.
    Split,
    /// A frame cut into two equal halves, the right one tinted: a split tab, after its title, and
    /// split to the right.
    Panes,
    /// The same cut across, the lower half tinted: split down.
    Rows,
    /// `Panes` with the left half tinted: split to the left.
    LeftPane,
    /// `Rows` with the upper half tinted: split up.
    TopPane,
    /// A frame with a tinted strip along its top: in a new tab.
    TopStrip,
    /// Arrows to two corners: zoom the pane.
    Zoom,
    /// Arrows in from two corners: restore the zoomed pane.
    Restore,
    /// A bell: the sidebar header's Attention badge.
    Bell,
    Ear {
        muted: bool,
    },
    /// A magnifier: the title bar's Search and the command palette's field.
    Search,
    /// Three sliders: Settings' General page, in its sidebar and the command palette.
    Settings,
    /// A chevron: a command in the command palette.
    Command,
    /// Three sliders: the sidebar's button for its menu of actions.
    Actions,
    /// A cogwheel: Settings in that menu.
    Gear,
    /// A tick: a menu item that is on.
    Check,
    /// The same tick: a card's Copy once it has copied, which grows in.
    Copied,
    /// A panel with a narrow tinted column on its left: collapse the sidebar. The mirror of
    /// `RightSidebar`.
    LeftSidebar,
    /// A panel with a narrow tinted column on its right: open or close the right sidebar.
    RightSidebar,
    /// A page with a plus over a minus: the right sidebar's Changes.
    Changes,
    /// A globe: the right sidebar's Browser.
    Browser,
    /// A chevron pointing left: the Browser's Back.
    Back,
    /// A chevron pointing right: the Browser's Forward.
    Forward,
    /// A circle open at its top right, an arrowhead at the gap: the Browser's Reload.
    Reload,
    /// A box with an arrow out of its top right corner: open the page in the default browser.
    External,
    /// Three bars of different lengths hanging in a frame: the right sidebar's Kanban.
    Kanban,
    /// Three flat stones, one on another, each smaller than the one under it: the right sidebar's
    /// Cairn.
    Cairn,
    /// A page with its corner folded and two lines: a Kanban card's task file.
    Document,
    /// A folder: the repository the Kanban shows.
    Folder,
    /// A chevron pointing down: an open group.
    Down,
    /// A chevron pointing up: an agent card's open details, to close (P5-74).
    Up,
    /// Two upright bars: pause an agent, or every agent.
    Pause,
    /// A triangle pointing right: resume a paused agent, or every agent.
    Resume,
    /// A palette with its dots of paint: Settings' Appearance.
    Palette,
    /// A robot's head, an aerial on top: Settings' Agents.
    Agent,
    /// A pulse line: Settings' Diagnostics.
    Pulse,
    /// A screen on a stand: Settings' Machines (P5-123).
    Machine,
    /// A triangle round an exclamation mark: the config file changed on disk.
    Warning,
    /// A padlock: Settings' Sandbox (DESIGN §13 P5-120).
    Lock {
        open: bool,
    },
    /// Two nodes joined to a third under them: Settings' Dispatch (DESIGN §13 P5-161).
    Dispatch,
    /// A speech bubble, its tail at the bottom left: Settings' Chat (DESIGN §13 P5-147).
    Chat,
    /// A sound wave: Settings' Voice (P5-205a).
    Voice,
    /// A tree of lines, two branches from its trunk: the title bar's Overview (P5-216).
    Overview,
    /// Two arrows round a circle: the Kanban's Loop.
    Loop,
    /// A pencil: edit, rename, a draft.
    Pencil,
    /// Angle brackets: a worktree, a code block.
    Brackets,
    /// Lines, an arrow into the last: queue a draft.
    Queue,
    /// A page with a pencil: move a queued task back to a draft.
    MoveToDraft,
    /// A dustbin: delete.
    Bin,
    /// A struck circle: drop a task.
    Struck,
    /// Two links of a chain: a task waits for another.
    Link,
    /// A pin: a thing kept at the top.
    Pin,
    /// An arrow turning back: undo, bring back.
    TurnBack,
    /// An arrow down and into the right: under the one above.
    Into,
    /// A star, filled when `on`: a workspace kept at the top.
    Star {
        on: bool,
    },
    /// A box with an arrow out of its top: put an archived workspace back.
    PutBack,
    /// Three sheets stacked: a workspace.
    Layers,
    /// Three dots: more.
    Dots,
    /// A laptop: This Mac.
    ThisMac,
    /// Two units of a rack: another machine.
    OtherMachine,
    /// An arrow up: send, start.
    ArrowUp,
    /// An arrow down: a finished download.
    ArrowDown,
    /// A minus: a stepper's less.
    Minus,
    /// Arrows from above and below meeting: fold everything.
    FoldAll,
    /// Arrows leaving up and down: unfold everything.
    UnfoldAll,
    /// Chevrons up and down: show the lines between.
    Unfold,
    /// A square with two lines across: a diff in one column.
    Unified,
    /// A branch leaving its line: a git branch.
    Branch,
    /// The Return key's arrow: a chat's send (P5-230).
    Return,
    /// A brain: a step an agent spent thinking (P5-230).
    Thought,
    /// Three cells of a comb: a swarm (P5-265).
    Swarm,
    /// A clock turned back: the swarms there were (P5-270).
    Past,
}

/// How far an icon's parts are from where they rest, for its hover motion (`motion.rs`), in the
/// icon's own points at `SIZE`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pose {
    Rest,
    /// `Bell`: the body and the clapper turned clockwise about the top, in degrees.
    Swing {
        body: f32,
        clapper: f32,
    },
    /// `Copy`: the front square moved up and to the left by this much.
    Nudge(f32),
    /// `StopAgent`: the square scaled about the centre, its corners this round before scaling.
    Press {
        scale: f32,
        radius: f32,
    },
    /// `Actions`: each knob moved right (left when negative) along its rail, top to bottom.
    Slide([f32; 3]),
    /// `Copied`: the tick scaled about the centre.
    Grow(f32),
    /// `LeftSidebar`, `RightSidebar`: the column's edge moved right (left when negative), its tint
    /// stretched after it; `Resume`: the triangle moved right.
    Shift(f32),
    /// `Plus` about its centre, `Search` about the lens: turned clockwise, in degrees.
    Turn(f32),
    /// `Split`: each half moved this far out from the seam.
    Part(f32),
    /// `Pause`: both bars moved down by this much.
    Dip(f32),
}

impl Icon {
    fn svg(self) -> &'static str {
        match self {
            Icon::Sort => {
                include_str!("../assets/icons/arrow-up-down.svg")
            }
            Icon::Fold => {
                include_str!("../assets/icons/square-minus.svg")
            }
            Icon::NewAgent => {
                include_str!("../assets/icons/circle-plus.svg")
            }
            Icon::NewShell => {
                include_str!("../assets/icons/square-terminal.svg")
            }
            Icon::NewWorkspace => {
                include_str!("../assets/icons/layers-plus.svg")
            }
            Icon::Stop | Icon::StopAgent => {
                include_str!("../assets/icons/square.svg")
            }
            Icon::Copy => {
                include_str!("../assets/icons/copy.svg")
            }
            Icon::Close => {
                include_str!("../assets/icons/x.svg")
            }
            Icon::Plus => {
                include_str!("../assets/icons/plus.svg")
            }
            Icon::Split => {
                include_str!("../assets/icons/square-split-horizontal.svg")
            }
            Icon::Panes => {
                include_str!("../assets/icons/columns-2.svg")
            }
            Icon::Rows => {
                include_str!("../assets/icons/rows-2.svg")
            }
            Icon::LeftPane => {
                include_str!("../assets/icons/columns-2-left.svg")
            }
            Icon::TopPane => {
                include_str!("../assets/icons/rows-2-top.svg")
            }
            Icon::TopStrip => {
                include_str!("../assets/icons/panel-top.svg")
            }
            Icon::Zoom => {
                include_str!("../assets/icons/maximize-2.svg")
            }
            Icon::Restore => {
                include_str!("../assets/icons/minimize-2.svg")
            }
            Icon::Bell => {
                include_str!("../assets/icons/bell.svg")
            }
            Icon::Ear { muted: false } => {
                include_str!("../assets/icons/ear.svg")
            }
            Icon::Ear { muted: true } => {
                include_str!("../assets/icons/ear-off.svg")
            }
            Icon::Search => {
                include_str!("../assets/icons/search.svg")
            }
            Icon::Settings | Icon::Actions => {
                include_str!("../assets/icons/sliders.svg")
            }
            Icon::Command | Icon::Forward => {
                include_str!("../assets/icons/chevron-right.svg")
            }
            Icon::Gear => {
                include_str!("../assets/icons/settings.svg")
            }
            Icon::Check | Icon::Copied => {
                include_str!("../assets/icons/check.svg")
            }
            Icon::LeftSidebar => {
                include_str!("../assets/icons/panel-left.svg")
            }
            Icon::RightSidebar => {
                include_str!("../assets/icons/panel-right.svg")
            }
            Icon::Changes => {
                include_str!("../assets/icons/file-diff.svg")
            }
            Icon::Browser => {
                include_str!("../assets/icons/globe.svg")
            }
            Icon::Back => {
                include_str!("../assets/icons/chevron-left.svg")
            }
            Icon::Reload => {
                include_str!("../assets/icons/rotate-cw.svg")
            }
            Icon::External => {
                include_str!("../assets/icons/external-link.svg")
            }
            Icon::Kanban => {
                include_str!("../assets/icons/square-kanban.svg")
            }
            Icon::Cairn => {
                include_str!("../assets/icons/cairn.svg")
            }
            Icon::Document => {
                include_str!("../assets/icons/file-text.svg")
            }
            Icon::Folder => {
                include_str!("../assets/icons/folder.svg")
            }
            Icon::Down => {
                include_str!("../assets/icons/chevron-down.svg")
            }
            Icon::Up => {
                include_str!("../assets/icons/chevron-up.svg")
            }
            Icon::Pause => {
                include_str!("../assets/icons/pause.svg")
            }
            Icon::Resume => {
                include_str!("../assets/icons/play.svg")
            }
            Icon::Palette => {
                include_str!("../assets/icons/palette.svg")
            }
            Icon::Agent => {
                include_str!("../assets/icons/bot.svg")
            }
            Icon::Pulse => {
                include_str!("../assets/icons/activity.svg")
            }
            Icon::Machine => {
                include_str!("../assets/icons/monitor.svg")
            }
            Icon::Warning => {
                include_str!("../assets/icons/triangle-alert.svg")
            }
            Icon::Lock { open: false } => {
                include_str!("../assets/icons/lock.svg")
            }
            Icon::Lock { open: true } => {
                include_str!("../assets/icons/lock-open.svg")
            }
            Icon::Dispatch => {
                include_str!("../assets/icons/git-fork.svg")
            }
            Icon::Chat => {
                include_str!("../assets/icons/message-circle.svg")
            }
            Icon::Voice => {
                include_str!("../assets/icons/audio-lines.svg")
            }
            Icon::Overview => {
                include_str!("../assets/icons/list-tree.svg")
            }
            Icon::Loop => {
                include_str!("../assets/icons/refresh-cw.svg")
            }
            Icon::Pencil => {
                include_str!("../assets/icons/pencil.svg")
            }
            Icon::Brackets => {
                include_str!("../assets/icons/code.svg")
            }
            Icon::Queue => {
                include_str!("../assets/icons/list-end.svg")
            }
            Icon::MoveToDraft => {
                include_str!("../assets/icons/file-pen.svg")
            }
            Icon::Bin => {
                include_str!("../assets/icons/trash-2.svg")
            }
            Icon::Struck => {
                include_str!("../assets/icons/ban.svg")
            }
            Icon::Link => {
                include_str!("../assets/icons/link.svg")
            }
            Icon::Pin => {
                include_str!("../assets/icons/pin.svg")
            }
            Icon::TurnBack => {
                include_str!("../assets/icons/undo-2.svg")
            }
            Icon::Into => {
                include_str!("../assets/icons/corner-down-right.svg")
            }
            Icon::Star { on: false } => {
                include_str!("../assets/icons/star.svg")
            }
            Icon::Star { on: true } => {
                include_str!("../assets/icons/star-on.svg")
            }
            Icon::PutBack => {
                include_str!("../assets/icons/archive-restore.svg")
            }
            Icon::Layers => {
                include_str!("../assets/icons/layers.svg")
            }
            Icon::Dots => {
                include_str!("../assets/icons/ellipsis.svg")
            }
            Icon::ThisMac => {
                include_str!("../assets/icons/laptop.svg")
            }
            Icon::OtherMachine => {
                include_str!("../assets/icons/server.svg")
            }
            Icon::ArrowUp => {
                include_str!("../assets/icons/arrow-up.svg")
            }
            Icon::ArrowDown => {
                include_str!("../assets/icons/arrow-down.svg")
            }
            Icon::Minus => {
                include_str!("../assets/icons/minus.svg")
            }
            Icon::FoldAll => {
                include_str!("../assets/icons/fold-vertical.svg")
            }
            Icon::UnfoldAll => {
                include_str!("../assets/icons/unfold-vertical.svg")
            }
            Icon::Unfold => {
                include_str!("../assets/icons/chevrons-up-down.svg")
            }
            Icon::Unified => {
                include_str!("../assets/icons/square-equal.svg")
            }
            Icon::Branch => {
                include_str!("../assets/icons/git-branch.svg")
            }
            Icon::Return => {
                include_str!("../assets/icons/corner-down-left.svg")
            }
            Icon::Swarm => {
                include_str!("../assets/icons/hive.svg")
            }
            Icon::Past => {
                include_str!("../assets/icons/history.svg")
            }
            Icon::Thought => {
                include_str!("../assets/icons/brain.svg")
            }
        }
    }
}

/// `icon` in `color`, `SIZE` points square times `scale` (the interface size over the base).
pub fn icon(icon: Icon, color: Hsla, scale: f32) -> impl IntoElement {
    posed(icon, Pose::Rest, color, scale)
}

/// `icon` as [`icon`] draws it, its parts moved as `pose` says.
pub fn posed(icon: Icon, pose: Pose, color: Hsla, scale: f32) -> impl IntoElement {
    let size = px(SIZE * scale);
    canvas(
        |_, _, _| {},
        move |bounds, _, window, cx| paint(icon, pose, 0.0, color, None, bounds, window, cx),
    )
    .flex_shrink_0()
    .size(size)
}

/// `icon` in `color`, `size` points square.
pub fn sized(icon: Icon, color: Hsla, size: f32) -> impl IntoElement {
    leaning(icon, 0.0, color, size)
}

/// `icon` `size` points square in the colour of the text around it, which its button may change
/// under the pointer.
pub fn as_text(icon: Icon, size: f32) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, cx| {
            let color = window.text_style().color;
            paint(icon, Pose::Rest, 0.0, color, None, bounds, window, cx)
        },
    )
    .flex_shrink_0()
    .size(px(size))
}

/// `icon` `size` points square, turned clockwise about its middle by `degrees`.
pub fn leaning(icon: Icon, degrees: f32, color: Hsla, size: f32) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, cx| {
            paint(icon, Pose::Rest, degrees, color, None, bounds, window, cx)
        },
    )
    .flex_shrink_0()
    .size(px(size))
}

/// A padlock `size` points square in `color`, closed or `open`, its body filled with `fill`
/// instead of the tint when there is one: the sandbox's mark (DESIGN §13 P5-120).
pub fn lock(open: bool, color: Hsla, fill: Option<Hsla>, size: f32) -> impl IntoElement {
    let icon = Icon::Lock { open };
    canvas(
        |_, _, _| {},
        move |bounds, _, window, cx| paint(icon, Pose::Rest, 0.0, color, fill, bounds, window, cx),
    )
    .flex_shrink_0()
    .size(px(size))
}

/// Paints `icon` over `bounds`, a square: `fill`, or `color` as faint as the SVG says, in its
/// closed parts, and its lines over that in `color`.
#[allow(clippy::too_many_arguments)]
fn paint(
    icon: Icon,
    pose: Pose,
    degrees: f32,
    color: Hsla,
    fill: Option<Hsla>,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &App,
) {
    let size = f32::from(bounds.size.width);
    let thicker = (UiFont::get(cx).scale(FULL_WEIGHT) / size).max(1.0);
    let unit = size / GRID;
    let at = |p: tiny_skia::Point| -> Point<Pixels> {
        let (x, y) = turned(degrees, CENTRE, (p.x, p.y));
        bounds.origin + point(px(x * unit), px(y * unit))
    };
    for (outline, opacity) in drawing(icon, pose, thicker).iter() {
        let mut path = PathBuilder::default().with_style(PathStyle::Fill(
            FillOptions::non_zero().with_tolerance(0.05),
        ));
        for segment in outline.segments() {
            match segment {
                PathSegment::MoveTo(to) => path.move_to(at(to)),
                PathSegment::LineTo(to) => path.line_to(at(to)),
                PathSegment::QuadTo(ctrl, to) => path.curve_to(at(to), at(ctrl)),
                PathSegment::CubicTo(a, b, to) => path.cubic_bezier_to(at(to), at(a), at(b)),
                PathSegment::Close => path.close(),
            }
        }
        if let Ok(path) = path.build() {
            let ink = match opacity {
                Some(opacity) => fill.unwrap_or(color.opacity(*opacity)),
                None => color,
            };
            window.paint_path(path, ink);
        }
    }
}

/// One element of an icon's SVG, in the order they stand there.
struct Part {
    path: tiny_skia::Path,
    /// How strongly its inside is filled, when it is.
    fill: Option<f32>,
    /// Its line's width, when it has one.
    line: Option<f32>,
}

/// What to fill to draw an icon, on the grid: its closed parts, each with how strongly, then all
/// its lines as one shape, so where two cross a faint colour is not laid twice.
type Drawing = Rc<Vec<(tiny_skia::Path, Option<f32>)>>;

/// `icon` in `pose`, its lines `thicker` times the SVG's; kept once made when it is at rest.
fn drawing(icon: Icon, pose: Pose, thicker: f32) -> Drawing {
    thread_local! {
        static PARTS: RefCell<HashMap<Icon, Rc<Vec<Part>>>> = RefCell::default();
        static RESTING: RefCell<HashMap<(Icon, u32), Drawing>> = RefCell::default();
    }
    let parts = || {
        PARTS.with_borrow_mut(|kept| {
            kept.entry(icon)
                .or_insert_with(|| Rc::new(parts(icon)))
                .clone()
        })
    };
    if pose != Pose::Rest {
        return Rc::new(outlines(icon, pose, thicker, &parts()));
    }
    RESTING.with_borrow_mut(|kept| {
        kept.entry((icon, thicker.to_bits()))
            .or_insert_with(|| Rc::new(outlines(icon, pose, thicker, &parts())))
            .clone()
    })
}

fn outlines(
    icon: Icon,
    pose: Pose,
    thicker: f32,
    parts: &[Part],
) -> Vec<(tiny_skia::Path, Option<f32>)> {
    // The tick's line grows with it; Stop's keeps its weight as it presses in.
    let thicker = match pose {
        Pose::Grow(by) => thicker * by,
        _ => thicker,
    };
    let mut drawing = Vec::new();
    let mut lines = tiny_skia::PathBuilder::new();
    for (index, part) in parts.iter().enumerate() {
        let Some(path) = moved(&part.path, |at| shifted(icon, pose, index, at)) else {
            continue;
        };
        if let Some(width) = part.line {
            let stroke = Stroke {
                width: width * thicker,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            // Fine enough for the largest icons on a Retina screen.
            if let Some(line) = path.stroke(&stroke, 4.0) {
                lines.push_path(&line);
            }
        }
        if let Some(opacity) = part.fill {
            drawing.push((path, Some(opacity)));
        }
    }
    drawing.extend(lines.finish().map(|lines| (lines, None)));
    drawing
}

/// The parts of `icon`'s SVG.
fn parts(icon: Icon) -> Vec<Part> {
    fn collect(group: &usvg::Group, parts: &mut Vec<Part>) {
        for node in group.children() {
            match node {
                usvg::Node::Group(group) => collect(group, parts),
                usvg::Node::Path(path) => parts.push(Part {
                    path: path.data().clone(),
                    fill: path.fill().map(|fill| fill.opacity().get()),
                    line: path.stroke().map(|stroke| stroke.width().get()),
                }),
                _ => {}
            }
        }
    }
    let tree = usvg::Tree::from_str(icon.svg(), &usvg::Options::default())
        .expect("the icons' SVGs are part of the source");
    let mut parts = Vec::new();
    collect(tree.root(), &mut parts);
    parts
}

/// `path` with every point, its curves' too, moved by `to`.
fn moved(path: &tiny_skia::Path, to: impl Fn((f32, f32)) -> (f32, f32)) -> Option<tiny_skia::Path> {
    let to = |p: tiny_skia::Point| to((p.x, p.y));
    let mut moved = tiny_skia::PathBuilder::new();
    for segment in path.segments() {
        match segment {
            PathSegment::MoveTo(p) => {
                let (x, y) = to(p);
                moved.move_to(x, y);
            }
            PathSegment::LineTo(p) => {
                let (x, y) = to(p);
                moved.line_to(x, y);
            }
            PathSegment::QuadTo(a, p) => {
                let ((ax, ay), (x, y)) = (to(a), to(p));
                moved.quad_to(ax, ay, x, y);
            }
            PathSegment::CubicTo(a, b, p) => {
                let ((ax, ay), (bx, by), (x, y)) = (to(a), to(b), to(p));
                moved.cubic_to(ax, ay, bx, by, x, y);
            }
            PathSegment::Close => moved.close(),
        }
    }
    moved.finish()
}

/// Where `pose` puts a point of the part `index` of `icon`, by the SVG's order; on the grid.
fn shifted(icon: Icon, pose: Pose, index: usize, (x, y): (f32, f32)) -> (f32, f32) {
    match (icon, pose) {
        // The clapper, then the body.
        (Icon::Bell, Pose::Swing { body, clapper }) => {
            turned(if index == 0 { clapper } else { body }, BELL_PIVOT, (x, y))
        }
        // The front square, then the back one.
        (Icon::Copy, Pose::Nudge(by)) if index == 0 => (x - by * UNIT, y - by * UNIT),
        (Icon::StopAgent, Pose::Press { scale, radius }) => {
            // Rounder corners: what lies within a corner of a side goes further in along it.
            let rounder = radius * UNIT / STOP_CORNER;
            let round = |v: f32| {
                let (near, far) = (v - STOP_INSET, GRID - STOP_INSET - v);
                if near <= STOP_CORNER {
                    STOP_INSET + near * rounder
                } else if far <= STOP_CORNER {
                    GRID - STOP_INSET - far * rounder
                } else {
                    v
                }
            };
            scaled(scale, (round(x), round(y)))
        }
        // Each rail, then its knob; the rail's ends beside the knob go with it.
        (Icon::Actions, Pose::Slide(by)) => {
            let by = by[index / 2] * UNIT;
            if index % 2 == 1 || (RAILS.0 < x && x < RAILS.1) {
                (x + by, y)
            } else {
                (x, y)
            }
        }
        (Icon::Copied, Pose::Grow(by)) => scaled(by, (x, y)),
        // The column's tint, the frame, then the column's edge.
        (Icon::LeftSidebar, Pose::Shift(by)) => match index {
            0 => (3.0 + (x - 3.0) * (6.0 + by * UNIT) / 6.0, y),
            2 => (x + by * UNIT, y),
            _ => (x, y),
        },
        (Icon::RightSidebar, Pose::Shift(by)) => match index {
            0 => (21.0 - (21.0 - x) * (6.0 - by * UNIT) / 6.0, y),
            2 => (x + by * UNIT, y),
            _ => (x, y),
        },
        (Icon::Resume, Pose::Shift(by)) => (x + by * UNIT, y),
        (Icon::Plus, Pose::Turn(degrees)) => turned(degrees, CENTRE, (x, y)),
        // The handle, then the lens, which turning about its centre leaves where it is.
        (Icon::Search, Pose::Turn(degrees)) if index == 0 => turned(degrees, LENS, (x, y)),
        // The seam, then the right half and the left one.
        (Icon::Split, Pose::Part(by)) => match index {
            1 => (x + by * UNIT, y),
            2 => (x - by * UNIT, y),
            _ => (x, y),
        },
        (Icon::Pause, Pose::Dip(by)) => (x, y + by * UNIT),
        _ => (x, y),
    }
}

/// The point turned clockwise by `degrees` about `pivot`.
fn turned(degrees: f32, pivot: (f32, f32), (x, y): (f32, f32)) -> (f32, f32) {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let (dx, dy) = (x - pivot.0, y - pivot.1);
    (pivot.0 + dx * cos - dy * sin, pivot.1 + dx * sin + dy * cos)
}

/// The point as far from the middle as `by` times now.
fn scaled(by: f32, (x, y): (f32, f32)) -> (f32, f32) {
    (
        CENTRE.0 + (x - CENTRE.0) * by,
        CENTRE.1 + (y - CENTRE.1) * by,
    )
}
