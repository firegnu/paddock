//! The window's root view: the title bar, where the tabs share the traffic lights' row; below it
//! the Agents sidebar on the left and the active tab's panes on the right, each a card, a split
//! pane's header at its top. `layout.rs` holds the rules; this file draws them and keeps one
//! terminal view per pane.
use crate::{
    agents::{Folds, Panel, Status},
    browser::{self, Owner, cover},
    browser_view::{BrowserView, Handoff, Visited},
    cairn_view::{self, CairnView},
    card,
    changes::{self, ChangesView, Follow, Frame},
    config::Config,
    corral::{Agent, Role},
    diagnostics::{Report, Startup},
    find,
    fonts::UiFont,
    footer_icon::{self, Icon},
    frost::Frost,
    kanban_view::{self, KanbanEvent, KanbanView, TaskDialog, TaskDialogEvent},
    kind_icon,
    layout::{self, Axis, Direction, Node, PaneId, Placement, Shown, Workspace},
    layout_state::{Board, Content, Layout, Store, WindowSize},
    local_only::{self, Ask, Only, Step},
    look_view::LookView,
    menu,
    motion::{self, HoverMotion},
    new_agent::{self, Place, Started},
    new_agent_view::{NewAgentEvent, NewAgentView, Seed},
    pause,
    pet::PetView,
    popover::{self, Hang, Placed, Tone},
    remote,
    remote_agent_view::{RemoteAgentEvent, RemoteAgentView},
    right_panel::{self, RightPanel, Room, Tab as RightTab},
    roster::Roster,
    search::{self, Lead, Mode, Target},
    seating::Seating,
    settings::{Conflict, Draft, MachineEdit, Saved},
    sidebar::{self, Sidebar, SidebarEvent, status_dot},
    tab_fit::{self, Bar, TabSize, Title},
    tab_stack::{self, Face, Inks},
    text_input::{self, Changed, TextInput},
    theme::{Theme, Translucency},
    to_tag,
    view::{
        AttachEnded, Launch, OpenLink, Options, SendSelection, SignalsChanged, TerminalView, hsla,
        links, zoom,
    },
    viewer::AgentMetadata,
    windows,
};
use gpui::{
    Animation, AnimationExt, AnyElement, AnyView, Bounds, BoxShadow, ClickEvent, Context, Div,
    DragMoveEvent, Entity, ExternalPaths, FocusHandle, Focusable, Font, FontWeight, HighlightStyle,
    Hsla, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, PromptLevel, Render,
    ScrollHandle, SharedString, Size, Stateful, StyleRefinement, StyledText, Task, TextRun, Window,
    WindowBackgroundAppearance, canvas, div, ease_in_out, point, prelude::*, px, relative, size,
};
use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::{NSView, NSWindow};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashMap, HashSet},
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

/// What "New shell" and the `Shell` choice start, and the `paddock ctl` instance their
/// `PADDOCK_INSTANCE` names.
pub struct NewShell {
    pub program: String,
    pub cwd: String,
    pub instance: String,
    /// Why `paddock ctl` did not start (then `instance` is empty), shown once at startup.
    pub ctl_problem: Option<String>,
}

/// When the latest normal-window resize is ready to save.
const WINDOW_SIZE_SAVE_PAUSE: Duration = Duration::from_millis(500);

#[derive(Default)]
struct WindowSizeSave {
    due: Option<Instant>,
}

impl WindowSizeSave {
    fn changed(&mut self, now: Instant) {
        self.due = Some(now + WINDOW_SIZE_SAVE_PAUSE);
    }

    fn take_due(&mut self, now: Instant) -> bool {
        if self.due.is_some_and(|due| now >= due) {
            self.due = None;
            true
        } else {
            false
        }
    }
}

/// GPUI does not expose the native minimum size or miniaturized state.
pub(crate) fn native_window(window: &Window) -> Option<Retained<NSWindow>> {
    MainThreadMarker::new()?;
    let handle = HasWindowHandle::window_handle(window).ok()?;
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
        return None;
    };
    // SAFETY: GPUI's live NSView, read on the main thread while `window` is borrowed.
    let view = unsafe { appkit.ns_view.cast::<NSView>().as_ref() };
    view.window()
}

/// Restores only the main window's size, centred in its screen's usable area. Explicit
/// `--bounds` bypasses this. Keep AppKit's existing minimum rather than setting a new one.
pub fn restore_size(window: &mut Window, saved: WindowSize, cx: &mut gpui::App) {
    let Some(native) = native_window(window) else {
        return;
    };
    let Some(screen) = native.screen() else {
        return;
    };
    let available = screen.visibleFrame();
    let minimum = native.minSize();
    let restored = saved.for_startup(
        WindowSize {
            width: available.size.width as f32,
            height: available.size.height as f32,
        },
        WindowSize {
            width: minimum.width as f32,
            height: minimum.height as f32,
        },
    );
    let mut frame = native.frame();
    frame.size.width = restored.width as f64;
    frame.size.height = restored.height as f64;
    frame.origin.x = available.origin.x + (available.size.width - frame.size.width) / 2.0;
    frame.origin.y = available.origin.y + (available.size.height - frame.size.height) / 2.0;
    native.setFrame_display(frame, false);
    // The native resize happened during construction, before GPUI can dispatch to this window.
    window.bounds_changed(cx);
}

/// The small panel open over the window.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Popup {
    /// Choose what the new tab shows, from the `+`.
    NewTab,
    /// Choose the side and what the new pane shows in one go, from the pane's split button or
    /// the title bar's split icon.
    Split(Direction),
    /// The Inbox, the bell's panel (the Attention list before P5-87).
    Attention,
    /// The command palette.
    Palette,
    /// The sidebar's menu of actions, over its button.
    Actions,
    /// The Kanban tab's task dialog, new or editing, over the dimmed window.
    NewTask,
    /// The tabs with no room in the title bar, from its `+N`.
    Overflow,
    /// The New Agent panel over the dimmed window.
    NewAgent,
    /// The New Agent dialog for another machine over the dimmed window (P5-124).
    RemoteAgent,
    /// The dialog that starts a swarm over the dimmed window (P5-265).
    NewSwarm,
    /// Every swarm there was, over the dimmed window (P5-270).
    PastSwarms,
    /// What a swarm came to, to send to an agent, from the bar under its table (P5-268).
    SendSwarm,
    /// A terminal's selection to send to an agent, from the selection's bar (P5-148c).
    Send,
    /// Every agent at a glance, over the whole window (P5-216).
    Overview,
    /// The pictures from before and after a change, over the dimmed window (P5-221).
    Look,
}

/// What dragging the divider carries: nothing, only that it is the divider.
struct SidebarDrag;

/// The released sidebar width, formatted for the settings draft.
fn finish_sidebar_width(width: &mut f32) -> String {
    *width = width.round();
    width.to_string()
}

/// What dragging the right sidebar's divider carries.
struct RightDrag;

/// What dragging the seam between split panes carries.
struct SplitDrag;

/// A seam between split panes being dragged: its split, named by the pane after it.
struct Splitting {
    after: PaneId,
    axis: Axis,
    /// The first part's share and the mouse along the axis when it was pressed.
    from: f32,
    grab: f32,
    /// The split's length along the axis, and the least each part may keep.
    length: f32,
    least: (f32, f32),
}

/// The command palette while it is open.
struct Palette {
    input: Entity<TextInput>,
    /// The selected row, counting every group's rows in order.
    index: usize,
    list: ScrollHandle,
    /// The menu bar's commands.
    commands: Vec<search::Row>,
    /// What the last text search found, and the one waiting for typing to pause.
    text: Option<TextResults>,
    searching: Option<Task<()>>,
}

/// A text search's matches in the open panes, newest first, for the text it looked for.
struct TextResults {
    needle: String,
    /// The panes with matches, the active one first: its matches, and whether it has more.
    panes: Vec<(PaneId, Vec<find::Hit>, bool)>,
}

/// How long typing pauses before the palette searches the panes' text.
const PAUSE: Duration = Duration::from_millis(120);

/// A close waiting on an answer, by a pane in it, so it still finds its target if the layout
/// changes meanwhile.
#[derive(Clone, Copy)]
enum Closing {
    Pane(PaneId),
    /// The tab holding this pane.
    Tab(PaneId),
}

/// The system prompt before live shells end.
#[derive(Debug, PartialEq)]
pub struct Question {
    pub message: String,
    pub detail: String,
    pub confirm: &'static str,
}

impl Question {
    /// Shows it; resolves to whether the confirming button was chosen.
    fn ask(
        &self,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> impl std::future::Future<Output = bool> + use<> {
        let answer = window.prompt(
            PromptLevel::Warning,
            &self.message,
            Some(&self.detail),
            &[self.confirm, "Cancel"],
            cx,
        );
        async move { matches!(answer.await, Ok(0)) }
    }
}

/// A shell's line in the question: its title and what runs in it.
pub fn shell_line(title: &str, programs: &[String]) -> String {
    format!("{title} — {}", programs.join(", "))
}

/// What to ask before closing ends `shells` (each a `shell_line`, for the shells with something
/// running in them) and detaches `agents` views, or quitting does: `None` when nothing runs in
/// the shells that would end, so nothing needs asking (P5-66; Saddle asked for every live shell).
pub fn close_question(shells: &[String], agents: usize, quit: bool) -> Option<Question> {
    if shells.is_empty() {
        return None;
    }
    let (them, closes, button) = if shells.len() == 1 {
        ("shell", "The shell closes too.", "End Shell")
    } else {
        ("shells", "The shells close too.", "End Shells")
    };
    let message = if quit {
        format!("Quit paddock and end what runs in the {them}?")
    } else {
        format!("End what runs in the {them}?")
    };
    let mut detail = shells.join("\n");
    detail.push_str("\n\n");
    detail.push_str(closes);
    if agents > 0 {
        detail.push_str(" Agent views only detach; the agents keep running.");
    }
    Some(Question {
        message,
        detail,
        confirm: if quit { "Quit" } else { button },
    })
}

/// Something to open in a new tab or pane.
#[derive(Clone, Debug, PartialEq)]
enum Choice {
    AgentShell,
    Shell,
    /// The New Agent panel, to start one there.
    NewAgent,
    Agent(String),
}

/// The new tab and split panels while open: the field the new tab panel filters its agents with,
/// and the selected row.
#[derive(Default)]
struct Chooser {
    input: Option<Entity<TextInput>>,
    index: usize,
    list: ScrollHandle,
}

/// The child of the chooser's list that shows row `index`: after the first heading, and in the
/// new tab panel after the agents' heading too.
fn chooser_child(new_tab: bool, index: usize) -> usize {
    if new_tab && index >= 3 {
        index + 2
    } else {
        index + 1
    }
}

/// What a panel can hang from, or a seam is dragged across, as last drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Spot {
    /// The title bar's `+`.
    NewTab,
    /// The title bar's split icon.
    Split,
    /// The Attention bell, in the title bar while the sidebar is expanded.
    Bell,
    /// The title bar's `+N`.
    Overflow,
    Pane(PaneId),
    /// The split whose seam comes just before this pane.
    Seam(PaneId),
    /// The tab's panes, the whole of where they are laid out (P5-148a).
    Tab,
    /// A pane's place in the split while it grows to fill the tab or goes back.
    Slot(PaneId),
    /// The active tab in the title bar, inside its ring (P5-165).
    ActiveTab,
}

/// Which part of the title bar's capsule the pointer is over (P5-171 rework 2): that part fills
/// whole, and the lines either side of it give way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CapsulePart {
    Split,
    Search,
    Overview,
    Right,
}

/// Every word of `query` in the agent's full name (its project, then its own), ignoring case.
fn agent_matches(name: &str, query: &str) -> bool {
    let name = name.to_lowercase();
    query
        .split_whitespace()
        .all(|word| name.contains(&word.to_lowercase()))
}

/// The new tab and split panels' rows: Shell, Agent… and Agent shell, then the agents (`names`, sorted)
/// that match what is typed.
fn choices(names: &[String], query: &str) -> Vec<Choice> {
    let agents = names
        .iter()
        .filter(|name| agent_matches(name, query))
        .map(|name| Choice::Agent(name.clone()));
    [Choice::Shell, Choice::NewAgent, Choice::AgentShell]
        .into_iter()
        .chain(agents)
        .collect()
}

/// The row selected as the list changes: Shell before anything is typed, then the first agent
/// that matches, as that is what typing looks for.
fn first_choice(query: &str, choices: &[Choice]) -> usize {
    if query.trim().is_empty() {
        return 0;
    }
    choices
        .iter()
        .position(|choice| matches!(choice, Choice::Agent(_)))
        .unwrap_or(0)
}

/// How the split panel was asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
enum SplitAsk {
    /// One of the pane header's split buttons: side by side (Right) or one above the other (Down).
    Button(Direction),
    /// The title bar's split icon.
    Bar,
    /// A shortcut or menu item for that side.
    Side(Direction),
}

/// The popup after asking for the split panel while `open` is: a pane's split button opens it on
/// its side, the title bar's icon on Right; a side's shortcut opens it on that side, switches an
/// open one to it, and closes it when it is already there.
fn split_popup(open: Option<Popup>, ask: SplitAsk) -> Option<Popup> {
    match ask {
        SplitAsk::Button(direction) => Some(Popup::Split(direction)),
        SplitAsk::Bar => Some(Popup::Split(Direction::Right)),
        SplitAsk::Side(direction) if open == Some(Popup::Split(direction)) => None,
        SplitAsk::Side(direction) => Some(Popup::Split(direction)),
    }
}

/// What the split panel hangs from.
#[derive(Clone, Copy, Debug, PartialEq)]
enum SplitFrom {
    /// The title bar's split icon.
    Bar,
    /// The active pane's split button, in its header.
    Pane,
}

/// What the split panel hangs from after asking for it, `hanging` from where it is when already
/// open, with or without pane headers: each button from itself; a shortcut or the menu from the
/// active pane's button, or from the title bar's icon when no pane has a header. Switching the
/// side of an open panel leaves it where it hangs.
fn split_from(ask: SplitAsk, hanging: Option<SplitFrom>, header: bool) -> SplitFrom {
    match ask {
        SplitAsk::Bar => SplitFrom::Bar,
        SplitAsk::Button(_) => SplitFrom::Pane,
        SplitAsk::Side(_) => hanging.unwrap_or(if header {
            SplitFrom::Pane
        } else {
            SplitFrom::Bar
        }),
    }
}

/// The split panel's heading over what to open, for the side chosen.
fn open_where(direction: Direction) -> &'static str {
    match direction {
        Direction::Left => "Open on the left",
        Direction::Right => "Open on the right",
        Direction::Up => "Open above",
        Direction::Down => "Open below",
    }
}

/// How long a tab's × takes to fade in or out.
const FADE: Duration = Duration::from_millis(150);
/// A tab's × at its brightest.
const CLOSE_SHOWN: f32 = 0.75;

type Pick = fn(&crate::preset::Theme) -> crate::preset::Color;

const GAP: f32 = 6.0;
/// The title bar's height at the base interface size: the traffic lights' row, which holds the
/// tabs. It grows with larger interface sizes, never shrinks below this.
pub const TITLE_BAR: f32 = 40.0;
/// The title bar with the pet shown: room for it at twice its pixel size, standing on the
/// terminal's top edge.
pub const PET_TITLE_BAR: f32 = 48.0;
/// The room between the cards, and between them and the window's right and bottom edges (and the
/// strip); their corners' radius.
const CARD_GAP: f32 = 8.0;
const CARD_RADIUS: f32 = 10.0;
/// How opaque a card's rim is, drawn in the text's colour.
const RIM: f32 = 0.05;
/// The panes' panels on the darker frame: their corners' radius, and their rims as the cards'
/// are drawn, the active pane's among several a step brighter (P5-59).
const PANEL_RADIUS: f32 = 12.0;
const PANEL_RIM: f32 = 0.09;
const PANEL_RIM_ACTIVE: f32 = 0.20;
/// The line a grip lights up under the mouse and while dragged, and the room on each side of it
/// the mouse can take it by.
const DIVIDER: f32 = 1.0;
const GRIP: f32 = 3.0;
/// What the dimmed panes are covered with: the terminal's background, this opaque.
const DIM: f32 = 0.42;
/// How far down a paused agent's pane its Paused panel hangs, as a share of the pane.
const PAUSED_AT: f32 = 0.58;
/// A pane's header: its height, the room before its icon, between its parts and after its last
/// button, its text's size, its buttons, and how strongly the buttons of a pane not active show
/// until it is hovered.
const PANE_HEADER: f32 = 34.0;
const PANE_HEADER_START: f32 = 14.0;
const PANE_HEADER_GAP: f32 = 8.0;
const PANE_HEADER_END: f32 = 6.0;
const PANE_HEADER_TEXT: f32 = 12.0;
const PANE_BUTTON: f32 = 28.0;
const PANE_BUTTONS_FAINT: f32 = 0.4;
/// The active pane's name tag (P5-77, P5-77c, see `to_tag`), at rest and then lit: its height,
/// the room before its first part and after its last and between its parts, and the size of its
/// text and of its icon. How far in from the terminal's sides it stays. At rest, how opaque its
/// rim is, drawn in the text's colour, and its icon; lit, on the accent, how opaque `To` and the
/// topic are, drawn in the terminal's ground.
const TO_TAG: [f32; 2] = [22.0, 28.0];
const TO_TAG_PAD: [(f32, f32); 2] = [(7.0, 9.0), (10.0, 14.0)];
const TO_TAG_GAP: [f32; 2] = [6.0, 7.0];
const TO_TAG_TEXT: [f32; 2] = [11.0, 13.0];
const TO_TAG_ICON: [f32; 2] = [11.0, 14.0];
const TO_TAG_END: f32 = 10.0;
const TO_TAG_RIM: f32 = 0.14;
const TO_TAG_ICON_REST: f32 = 0.5;
const TO_TAG_INK: f32 = 0.8;
/// After the name of a swarm's table, the task it is on (P5-266): the padding of its chip.
const TASK_CHIP_X: f32 = 7.0;
/// Another machine's mark before the name in its pane's header (P5-122): its height, the room at
/// its ends, its dot and the room after it, its text's size and how much of its colour its ground
/// takes. In the name tag, the machine after the name: the room at its ends, its corners and its
/// ground, in the terminal's ground on the lit tag and in the text colour at rest.
const MACHINE_CHIP: f32 = 18.0;
const MACHINE_CHIP_X: f32 = 7.0;
const MACHINE_DOT: f32 = 6.0;
const MACHINE_DOT_GAP: f32 = 5.0;
const MACHINE_TEXT: f32 = 11.0;
const MACHINE_GROUND: f32 = 0.14;
const MACHINE_TAG_X: f32 = 5.0;
const MACHINE_TAG_RADIUS: f32 = 4.0;
const MACHINE_TAG_GROUND: [f32; 2] = [0.08, 0.18];
/// How far apart in hue another machine's colour keeps from the accent: the theme's blue when it
/// is this far, else its purple when that is further.
const MACHINE_APART: f32 = 30.0 / 360.0;
/// The kind icon in a pane's header and the lists, and the status dot on its corner.
const BADGE_ICON: f32 = 13.0;
const BADGE_DOT: f32 = 6.0;
/// A kind icon and a status dot, in points.
#[derive(Clone, Copy)]
struct Badge {
    icon: f32,
    dot: f32,
}
const BADGE: Badge = Badge {
    icon: BADGE_ICON,
    dot: BADGE_DOT,
};
/// In a tab, beside its title (P5-165 rework 2, larger again in 2b, and again in P5-167): the icon,
/// and the status dot after the title (P5-172), which once sat on the icon's corner; a split tab's
/// stack of cards as high as the icon.
const TAB_BADGE: Badge = Badge {
    icon: 18.0,
    dot: 6.0,
};
/// How far below its middle a tab's status dot sits, so it lines up with the lower-case letters'
/// middle rather than the line box's (P5-172; the design's 6 pt dot drops 2 pt), in points.
const TAB_DOT_DROP: f32 = 2.0;
const TAB_STACK: f32 = TAB_BADGE.icon / tab_stack::CARD;
/// What a command palette row's hover brightens: this name on each row.
const PALETTE_ROW: &str = "palette-row";
/// The title bar's `+`; and its capsule at the right end (P5-171 rework 2, P5-173): its height and
/// corners, the buttons either side of Search (the Overview's took its room from Search, P5-216),
/// and the line between its parts. The capsule has no ring now, so its parts take the room the ring
/// had, the lines drawn over their edges and taking no room; unscaled.
const BAR_BUTTON: f32 = 28.0;
const CAPSULE_HEIGHT: f32 = 28.0;
const CAPSULE_RADIUS: f32 = 8.0;
const CAPSULE_SIDE: f32 = 31.0;
const CAPSULE_SEARCH: f32 = 177.0;
const CAPSULE_RULE: f32 = 1.0;
const CAPSULE_RULE_HEIGHT: f32 = 14.0;
/// The capsule across as drawn, unscaled: its four parts.
const CAPSULE: f32 = 3.0 * CAPSULE_SIDE + CAPSULE_SEARCH;
/// The room between the title bar's tabs and buttons, and at either end of the part after the
/// sidebar; unscaled.
const BAR_GAP: f32 = 4.0;
const BAR_END: f32 = 10.0;
/// A tab's capsule: its height; its title's size; the room either side of what it holds, and after
/// its badge; the badge's box a point wider than its icon either side; its ×, where it is taken
/// and the cross drawn in it; its ring, drawn clear where it has none so every title sits alike,
/// and the room between tabs, both unscaled; every tab's width while there is room, and the least
/// they narrow to (P5-165 rework 1: every tab as wide as the others). Rework 2 set the cross 9 in
/// from the tab's right edge, itself 7.5 across in a line a little thinner than the footer's
/// icons'. P5-167 centred what a tab holds in its whole width, clear of the ×: the room either
/// side is the ×'s box and a little clear after it, the icon 18, its dot 6, the title 15 and the
/// room after the icon 7.
const TAB_HEIGHT: f32 = 28.0;
const TAB_TEXT: f32 = 15.0;
const TAB_GAP: f32 = 6.0;
const ACTIVE_TAB_END: f32 = 4.0;
const TAB_CLOSE: f32 = 16.0;
const TAB_CROSS: f32 = 7.5;
/// The room a tab keeps either side of what it holds (P5-167): the ×'s box and a little clear
/// after it, so the icon, title and marks centre in the tab's whole width and never reach it.
const TAB_SIDE: f32 = ACTIVE_TAB_END + TAB_CLOSE + 6.0;
/// The tabs not active and the `+N`, flat on the bar (P5-165 rework 1): the faint ground under the
/// mouse, as strong a tint of the text's colour as the sidebar's cards' edge (P5-97), and its
/// corners.
const FLAT_LIT: f32 = 0.07;
const FLAT_RADIUS: f32 = 8.0;
pub(crate) const TAB_RING: f32 = 1.0;
const TAB_SPACING: f32 = 6.0;
const TAB_WIDTH: f32 = 180.0;
const TAB_LEAST: f32 = 110.0;
/// How strongly the active tab's ring shows, the accent round a neutral one and its status colour
/// round a tinted one.
pub(crate) const RING_ACTIVE: f32 = 0.5;
const RING_TINTED: f32 = 0.6;
/// A capsule's grounds over the title bar, at rest, lit and active: how far a neutral one steps
/// towards the text colour, and how strongly a tinted one's status colour washes it; and how much
/// of that colour its name takes, an inactive one's lifted from the muted colour this far towards
/// the text colour first, so it reads on the brighter grounds.
const CAPSULE_NEUTRAL: [f32; 3] = [0.10, 0.15, 0.17];
const CAPSULE_TINTED: [f32; 3] = [0.18, 0.25, 0.30];
const CAPSULE_TEXT_TINT: f32 = 0.35;
pub(crate) const NAME_LIFT: f32 = 0.5;
/// The same on a light theme (P5-175; see [`capsule_steps`] and [`name_lift`]): the least that
/// still stands a capsule off the bar and keeps its name readable on each step.
const CAPSULE_NEUTRAL_LIGHT: [f32; 3] = [0.13, 0.17, 0.20];
const CAPSULE_TINTED_LIGHT: [f32; 3] = [0.15, 0.17, 0.20];
const NAME_LIFT_LIGHT: f32 = 0.85;
/// A paused agent's tab: how strongly it shows, and its pause mark's scale.
const PAUSED_TAB: f32 = 0.55;
const PAUSE_MARK: f32 = 0.7;
/// The `+N` capsule for the tabs with no room in the bar: its count's size, the room at its ends
/// and before its amber dot and chevron, the dot, and the chevron's scale.
const MORE_TEXT: f32 = 12.5;
const MORE_START: f32 = 12.0;
const MORE_GAP: f32 = 5.0;
const MORE_END: f32 = 10.0;
const MORE_DOT: f32 = 6.0;
const MORE_ICON: f32 = 0.7;
/// How far under the title bar the strip draws the Attention bell, for the list to hang from it.
const RAIL_BELL: f32 = 10.0;
/// The room the title bar keeps after the sidebar's header row, or after the expand button.
const HEAD_END: f32 = 10.0;

/// Where the traffic lights go in a title bar `height` points tall: in from the left edge, and
/// centred on the row (AppKit's buttons are 14 points tall).
pub fn traffic_lights(height: f32) -> Point<Pixels> {
    point(px(14.0), px(((height - 14.0) / 2.0).max(0.0)))
}

/// How wide `text` is in the interface font at `size` points (scaled as the interface is) and
/// `weight`.
fn ui_text_width(window: &Window, ui: &UiFont, text: &str, size: f32, weight: FontWeight) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let family = ui.family.clone().unwrap_or_else(|| ".SystemUIFont".into());
    let run = TextRun {
        len: text.len(),
        font: Font {
            weight,
            ..gpui::font(family)
        },
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window
        .text_system()
        .shape_line(text.to_owned().into(), ui.px(size), &[run], None);
    f32::from(line.width)
}

/// A tab's width around its title (see [`TabSize`]), in points: for one holding `panes` panes, the
/// active one `empty` or not, its agent `paused` or not, the interface `s` times its base size. A
/// split tab has its panes' stack where another has its one icon, or its bare dot when it is empty;
/// a status dot follows every title but the one of an empty pane alone (P5-172). What a tab holds
/// centres in its whole width, so the room either side is alike and its × takes none of its
/// title's (P5-167).
fn tab_chrome(panes: usize, empty: bool, paused: bool, s: f32) -> f32 {
    let badge = match panes {
        1 if empty => 7.0,
        1 => TAB_BADGE.icon + 2.0,
        _ => tab_stack::width(panes) * TAB_STACK,
    };
    // The room the status dot takes after the title, with the gap before it; the bare dot in an
    // empty pane's icon place is the only mark that tab has.
    let dot = if panes == 1 && empty {
        0.0
    } else {
        TAB_GAP + TAB_BADGE.dot
    };
    let pause = if paused {
        TAB_GAP + footer_icon::SIZE * PAUSE_MARK
    } else {
        0.0
    };
    (2.0 * TAB_SIDE + badge + TAB_GAP + dot + pause) * s + 2.0 * TAB_RING
}

fn title_bar_height(ui: &UiFont, pet: bool) -> f32 {
    let base = if pet { PET_TITLE_BAR } else { TITLE_BAR };
    base.max(ui.scale(base))
}

/// How far below the bar's middle what the bar holds sits, the tabs and the `+` (P5-165 rework 2)
/// and the capsule at its right end with them (P5-173): the room over what the joined active tab
/// holds, halved, less a point.
fn bar_drop(ui: &UiFont, pet: bool) -> f32 {
    (title_bar_height(ui, pet) - ui.scale(TAB_HEIGHT)) / 4.0 - ui.scale(1.0)
}

/// The room the title bar's tabs fit in, `window` points across: less its left part, the room at
/// either end and between what it holds, the pet's little more, and the capsule at its right end
/// (P5-171 rework 2), in points at `scale`.
fn tabs_room(window: f32, left: f32, inset: f32, scale: f32) -> f32 {
    window - left - 2.0 * BAR_END - inset - 3.0 * BAR_GAP - GAP - CAPSULE * scale
}

/// How wide the title bar's left part is, before the divider's line or the tabs: the sidebar's
/// width, with its header row in it; collapsed to the strip, the traffic lights (none in full
/// screen) and the expand button.
fn bar_left(collapsed: bool, full_screen: bool, sidebar_width: f32, ui: &UiFont) -> f32 {
    if collapsed {
        sidebar::head_start(full_screen) + sidebar::toggle_room(ui) + HEAD_END
    } else {
        sidebar_width
    }
}

/// The sidebar's column in a window `window` big under a title bar `bar_height` tall: as wide as
/// the sidebar `sidebar_width`, from the top edge, title bar and all, to the bottom; collapsed,
/// the strip from the title bar's bottom edge.
fn sidebar_column(
    collapsed: bool,
    sidebar_width: f32,
    bar_height: f32,
    window: Size<Pixels>,
    ui: &UiFont,
) -> Bounds<Pixels> {
    let (top, width) = if collapsed {
        (bar_height, ui.scale(sidebar::RAIL))
    } else {
        (0.0, sidebar_width)
    };
    Bounds::new(
        point(px(0.0), px(top)),
        size(px(width), window.height - px(top)),
    )
}

/// What a layer under everything is drawn in.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Under {
    /// The sidebar's colour.
    Sidebar,
    /// The sidebar's colour over the system's sidebar material, as opaque as
    /// [`Translucency::sidebar`]: faintly, by default.
    Wash,
    /// The darker frame around the panes' panels (P5-59).
    Frame,
    /// The frame over the system's sidebar material, as opaque as [`Translucency::frame`]: by
    /// default mostly, a step darker than the sidebar beside it (P5-95c).
    Shade,
}

/// The window's own background while the system's material is under it: opaque in full screen,
/// where there is nothing behind to show; else see-through, for the material. `Blurred` has GPUI
/// put a colourless material of its own under everything (P5-170), but on macOS 27 that one has no
/// blur layer and shows nothing; the blur is the system's material's own, kept whole while only
/// its tint thins (P5-174).
fn background(full_screen: bool) -> WindowBackgroundAppearance {
    if full_screen {
        WindowBackgroundAppearance::Opaque
    } else {
        WindowBackgroundAppearance::Blurred
    }
}

/// The layers under everything in a window `window` big, by the sidebar's `column`: expanded, the
/// sidebar's colour over its column and the frame beside it; collapsed, one frame under the title
/// bar, strip and panes alike (P5-192). Over the system's material these are washed or shaded.
fn under(
    column: Bounds<Pixels>,
    frosted: bool,
    window: Size<Pixels>,
) -> Vec<(Under, Bounds<Pixels>)> {
    let (sidebar, frame) = if frosted {
        (Under::Wash, Under::Shade)
    } else {
        (Under::Sidebar, Under::Frame)
    };
    if column.top() > px(0.0) {
        return vec![(frame, Bounds::new(point(px(0.0), px(0.0)), window))];
    }
    vec![
        (sidebar, column),
        (
            frame,
            Bounds::new(
                point(column.right(), px(0.0)),
                size(window.width - column.right(), window.height),
            ),
        ),
    ]
}

/// Where the cards sit across the window, in points from its left edge.
#[derive(Debug, PartialEq)]
struct Across {
    /// Where the panes' card starts: a seam after the sidebar or the strip, on the frame.
    panes: f32,
    /// The middle of the seam after the sidebar, which its grip takes; none beside the strip.
    left_grip: Option<f32>,
    /// The middle of the seam before the right sidebar's card, when it is open.
    right_grip: Option<f32>,
}

/// The cards in a window `window` wide, the sidebar `sidebar` wide (the strip's width when
/// `collapsed`), and the right sidebar `right` wide when it is open.
fn across(window: f32, sidebar: f32, collapsed: bool, right: Option<f32>) -> Across {
    let half = CARD_GAP / 2.0;
    Across {
        panes: sidebar + CARD_GAP,
        left_grip: (!collapsed).then_some(sidebar + half),
        right_grip: right.map(|width| window - CARD_GAP - width - half),
    }
}

/// What a pane shows, as far as its tab and its header name it.
#[derive(Clone, Debug, PartialEq)]
pub enum Subject {
    Agent(String),
    /// A shell: the program and the directory it started in.
    Shell {
        program: String,
        cwd: String,
    },
    /// A program started with `-- PROGRAM ARG…`, as typed.
    Command(String),
    /// A swarm's table (P5-265): its number, and what it works out and where it reads once known.
    Swarm {
        id: String,
        topic: String,
        cwd: Option<String>,
    },
    Empty,
}

/// A tab as the title bar draws it: which, its width (every tab's the same), its title
/// (the group to draw faint, and the rest), and its whole title to show on hover when that is
/// shortened.
struct ShownTab {
    index: usize,
    width: f32,
    title: (Option<String>, String),
    whole: Option<String>,
}

/// The tabs in the title bar, in order; the ones waiting behind its `+N`, and that button's width;
/// whether one of those has an agent waiting for a person; and each tab's marks.
struct TabsFit {
    shown: Vec<ShownTab>,
    hidden: Vec<usize>,
    more: f32,
    waiting: bool,
    marks: Vec<TabMarks>,
}

/// The last part of a path: `paddock` for `/Users/me/paddock`, `/` for the root.
pub(crate) fn last_part(path: &str) -> &str {
    match path.trim_end_matches('/').rsplit('/').next() {
        Some(part) if !part.is_empty() => part,
        _ => "/",
    }
}

/// An agent's name as the tabs, the split panes' headers and the Changes header show it: the
/// group before the short name (with its `/`, for drawing faint) only when another agent open in
/// the window (`open`) has the same short name, then the short name. A name without a group, or
/// with nothing after it, is shown whole.
pub fn agent_name(name: &str, open: &[String]) -> (Option<String>, String) {
    match name.rsplit_once('/') {
        Some((group, short)) if !group.is_empty() && !short.is_empty() => {
            let clash = open
                .iter()
                .any(|other| other != name && other.rsplit('/').next() == Some(short));
            (clash.then(|| format!("{group}/")), short.to_owned())
        }
        _ => (None, name.to_owned()),
    }
}

/// A tab's title, for the pane it shows, as the group to draw faint and the rest: an agent as
/// [`agent_name`] has it; a shell as `zsh · paddock`.
pub fn tab_label(subject: &Subject, open: &[String]) -> (Option<String>, String) {
    match subject {
        Subject::Agent(name) => agent_name(name, open),
        Subject::Shell { program, cwd } => {
            (None, format!("{} · {}", last_part(program), last_part(cwd)))
        }
        Subject::Command(command) => (None, command.clone()),
        Subject::Swarm { topic, .. } => (None, topic.clone()),
        Subject::Empty => (None, "empty".into()),
    }
}

/// A tab's title in one piece, as the command palette lists it.
pub fn tab_title(subject: &Subject, open: &[String]) -> String {
    let (group, name) = tab_label(subject, open);
    group.unwrap_or_default() + &name
}

/// The faint count after a tab's title in the command palette for the panes it holds besides the
/// one named.
pub fn more_panes(panes: usize) -> Option<String> {
    (panes > 1).then(|| format!("+{}", panes - 1))
}

/// The hover text of a split tab's stack of cards: how many panes it holds.
pub fn panes_tip(panes: usize) -> Option<String> {
    (panes > 1).then(|| format!("{panes} panes"))
}

/// A name as [`agent_name`] gives it: the group, when there is one, in `faint` and the regular
/// weight, then the name as the text around it is drawn.
pub fn grouped((group, name): (Option<String>, String), faint: Hsla) -> StyledText {
    let lead = group.as_ref().map_or(0, String::len);
    let highlight = (lead > 0).then(|| {
        (
            0..lead,
            HighlightStyle {
                color: Some(faint),
                font_weight: Some(FontWeight::NORMAL),
                ..HighlightStyle::default()
            },
        )
    });
    StyledText::new(group.unwrap_or_default() + &name).with_highlights(highlight)
}

/// A directory, short: `~` for home, and only the last part of anything deeper, as `~/…/paddock`.
pub fn short_dir(path: &str, home: Option<&str>) -> String {
    let path = path.trim_end_matches('/');
    let (root, rest) = match home.map(|home| home.trim_end_matches('/')) {
        Some(home) if !home.is_empty() && path == home => return "~".into(),
        Some(home) if !home.is_empty() && path.starts_with(&format!("{home}/")) => {
            ("~/", &path[home.len() + 1..])
        }
        _ => ("/", path.trim_start_matches('/')),
    };
    match rest.split('/').count() {
        _ if rest.is_empty() => root.into(),
        1 => format!("{root}{rest}"),
        _ => format!("{root}…/{}", last_part(rest)),
    }
}

/// The machine a pane's header and name tag mark (P5-122): `machine`, the one on show when not
/// this Mac, for a pane that shows one of its agents; none on this Mac.
fn machine_mark<'a>(machine: Option<&'a str>, shown: &Shown) -> Option<&'a str> {
    machine.filter(|_| matches!(shown, Shown::Agent(_)))
}

/// The colour another machine is marked in (P5-122), set apart from the `accent`: the theme's
/// `blue`, or its `purple` when the blue is near the accent in hue and the purple further.
pub(crate) fn machine_ink(accent: Hsla, blue: Hsla, purple: Hsla) -> Hsla {
    let apart = |color: Hsla| {
        let turn = (color.h - accent.h).abs();
        turn.min(1.0 - turn)
    };
    if apart(blue) >= MACHINE_APART || apart(purple) <= apart(blue) {
        blue
    } else {
        purple
    }
}

/// A pane's header, and the Changes header: the name, an agent's as [`agent_name`] has it
/// among the agents `open` in the window, and the directory, short, when there is one.
pub fn pane_name(
    subject: &Subject,
    agent_cwd: Option<&str>,
    home: Option<&str>,
    open: &[String],
) -> ((Option<String>, String), Option<String>) {
    match subject {
        Subject::Agent(name) => (
            agent_name(name, open),
            agent_cwd.map(|cwd| short_dir(cwd, home)),
        ),
        Subject::Shell { program, cwd } => (
            (None, last_part(program).to_owned()),
            Some(short_dir(cwd, home)),
        ),
        Subject::Command(command) => ((None, command.clone()), None),
        Subject::Swarm { id, cwd, .. } => {
            let dir = cwd.as_deref().map(|cwd| short_dir(cwd, home));
            let place = dir.map_or_else(|| id.clone(), |dir| format!("{id} · {dir}"));
            ((None, "Swarm".into()), Some(place))
        }
        Subject::Empty => ((None, "empty".into()), None),
    }
}

/// Every pane has a header, one alone in its tab too, and a zoomed one (DESIGN §13 P5-59; before,
/// only a split tab's panes had one).
pub fn header_shown(_panes_in_tab: usize) -> bool {
    true
}

/// The topic of an agent's session, from the title its program set for the terminal (Claude Code
/// and Codex set it to the session's topic): without the status marks it starts with (a spinner's
/// frame, `✳`, `◐`, `·`) and the spaces after them; none when nothing is left.
pub fn session_topic(title: &str) -> Option<String> {
    // Arrows to dingbats and braille (spinners, ✳, ◐, ⏺), and the middle dots.
    let mark =
        |c: char| c.is_whitespace() || ('\u{2190}'..='\u{2BFF}').contains(&c) || "·•∙*".contains(c);
    let topic = title.trim_start_matches(mark).trim_end();
    (!topic.is_empty()).then(|| topic.to_owned())
}

/// What a shell pane's header names: the program running in it, else the shell.
pub fn shell_shows(program: &str, running: &[String]) -> String {
    running
        .first()
        .cloned()
        .unwrap_or_else(|| last_part(program).to_owned())
}

/// A pane header's topic and directory, `gap` apart, in the `room` points its name (whole, always)
/// leaves them, as `width` measures text: the topic is cut in the middle first, and goes once
/// fewer than three of its letters would show; only then the directory, cut at its start.
pub fn fit_header(
    topic: Option<&str>,
    dir: Option<&str>,
    room: f32,
    gap: f32,
    width: impl Fn(&str) -> f32,
) -> (Option<String>, Option<String>) {
    // Shown whole, or with at least three of its letters around the `…`.
    let kept = |text: &str, cut: String| (cut == text || cut.chars().count() > 3).then_some(cut);
    let dir_width = dir.map_or(0.0, |dir| gap + width(dir));
    let topic = topic.and_then(|topic| {
        kept(
            topic,
            tab_fit::middle(topic, room - gap - dir_width, &width),
        )
    });
    let room = room - topic.as_deref().map_or(0.0, |topic| gap + width(topic)) - gap;
    let dir = dir.and_then(|dir| {
        let letters: Vec<char> = dir.chars().collect();
        let cut = (0..letters.len())
            .map(|drop| match drop {
                0 => dir.to_owned(),
                _ => ['…'].iter().chain(&letters[drop + 1..]).collect(),
            })
            .find(|cut| width(cut) <= room)
            .unwrap_or_default();
        kept(dir, cut)
    });
    (topic, dir)
}

/// The panes on screen besides the active one are dimmed; one alone is never.
pub fn dimmed(panes_shown: usize, active: bool) -> bool {
    panes_shown > 1 && !active
}

/// What a title bar tab's capsule shows of its agents: one of them needs a person (Attention's
/// Needs you); the agent it shows is paused; and the colour that agent's status gives it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TabMarks {
    pub waiting: bool,
    pub paused: bool,
    pub tone: TabTone,
}

/// The colour a tab's capsule takes from the agent of the pane it is named after: working, waiting
/// for a person, with a reply nobody has read, or in error; neutral for anything else, a shell, a
/// paused agent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabTone {
    #[default]
    Neutral,
    Working,
    Waiting,
    Reply,
    Error,
}

impl TabTone {
    /// The tone of an agent the cards show as `status`, `unread` with a reply.
    fn of(status: Status, unread: bool) -> TabTone {
        match status {
            Status::Waiting => TabTone::Waiting,
            Status::Error | Status::Failed | Status::Exited => TabTone::Error,
            Status::Working => TabTone::Working,
            Status::Paused => TabTone::Neutral,
            _ if unread => TabTone::Reply,
            _ => TabTone::Neutral,
        }
    }

    /// The theme's status colour, as the status dot has it; none for a neutral capsule.
    fn color(self) -> Option<Pick> {
        let status = match self {
            TabTone::Neutral => return None,
            TabTone::Working => Status::Working,
            TabTone::Waiting => Status::Waiting,
            TabTone::Reply => Status::Idle,
            TabTone::Error => Status::Error,
        };
        Some(card::look(status).color)
    }
}

/// [`TabMarks`] for each of `workspace`'s tabs: waiting when any of its panes shows an agent
/// `needs` names; paused, and its tone, by the agent `agents` lists in the pane it is named after,
/// `unread` naming the agents with a reply nobody has read.
pub fn tab_marks(
    workspace: &Workspace,
    agents: &[Agent],
    needs: &[String],
    unread: &[String],
    now: f64,
) -> Vec<TabMarks> {
    let agent = |pane: PaneId| match workspace.shown(pane) {
        Shown::Agent(name) => Some(name),
        _ => None,
    };
    workspace
        .tabs
        .iter()
        .map(|tab| {
            let named = agent(tab.active).and_then(|name| agents.iter().find(|a| &a.name == name));
            TabMarks {
                waiting: tab
                    .panes()
                    .into_iter()
                    .filter_map(agent)
                    .any(|name| needs.contains(name)),
                paused: named.is_some_and(|a| a.paused),
                tone: match named {
                    Some(a) if !a.paused => {
                        TabTone::of(Panel::default().shown(a, now), unread.contains(&a.name))
                    }
                    _ => TabTone::Neutral,
                },
            }
        })
        .collect()
}

/// A title bar capsule's grounds, solid, so the × drawn over an inactive one's title can hide the
/// text: at rest, under the mouse (or lit), and the active tab's.
#[derive(Clone, Copy)]
pub(crate) struct Grounds {
    pub(crate) rest: Hsla,
    pub(crate) lit: Hsla,
    pub(crate) chosen: Hsla,
}

/// [`Grounds`] over the title `bar`: steps towards its `text` for a neutral capsule, washes of its
/// `tint` for one with a status colour; on a `light` theme the steps of [`capsule_steps`] there.
pub(crate) fn capsule_grounds(bar: Hsla, text: Hsla, tint: Option<Hsla>, light: bool) -> Grounds {
    let color = tint.unwrap_or(text);
    let [rest, lit, chosen] = capsule_steps(tint.is_some(), light);
    Grounds {
        rest: bar.blend(color.opacity(rest)),
        lit: bar.blend(color.opacity(lit)),
        chosen: bar.blend(color.opacity(chosen)),
    }
}

/// [`Grounds`] seen through over the system's sidebar material (P5-97): the same steps as
/// [`capsule_grounds`], laid over what is under them rather than over the bar's colour, as the
/// sidebar's card faces there.
pub(crate) fn capsule_faces(text: Hsla, tint: Option<Hsla>, light: bool) -> Grounds {
    let color = tint.unwrap_or(text);
    let [rest, lit, chosen] = capsule_steps(tint.is_some(), light);
    Grounds {
        rest: color.opacity(rest),
        lit: color.opacity(lit),
        chosen: color.opacity(chosen),
    }
}

/// A capsule's three steps, `tinted` or neutral: on a `light` theme (P5-175) the dark text's steps
/// a little stronger, to stand off the light bar as plainly, and the status colours' a little
/// weaker, so the dark name still reads on them.
fn capsule_steps(tinted: bool, light: bool) -> [f32; 3] {
    match (tinted, light) {
        (true, false) => CAPSULE_TINTED,
        (false, false) => CAPSULE_NEUTRAL,
        (true, true) => CAPSULE_TINTED_LIGHT,
        (false, true) => CAPSULE_NEUTRAL_LIGHT,
    }
}

/// How far an inactive capsule's name is lifted from the muted colour towards the text:
/// [`NAME_LIFT`], or further on a `light` theme, where the muted colour stands nearer the ground.
pub(crate) fn name_lift(light: bool) -> f32 {
    if light { NAME_LIFT_LIGHT } else { NAME_LIFT }
}

/// A capsule's name, `base` faintly in its `tint`.
fn capsule_text(base: Hsla, tint: Option<Hsla>) -> Hsla {
    match tint {
        Some(tint) => base.blend(tint.opacity(CAPSULE_TEXT_TINT)),
        None => base,
    }
}

/// A pane showing an agent, as checked against corral's listing.
pub struct AgentPane {
    pub pane: PaneId,
    pub name: String,
    /// The instance the pane attached to, when known.
    pub instance: Option<String>,
    /// Its attach is under way or running.
    pub attached: bool,
}

/// How a machine's connection stands in the switcher: the words beside its name (none while it
/// answers, where a dot says so), whether they tell of a problem, and the hover note: why, and
/// what to do.
fn switcher_status(link: &remote::Link, now: Instant) -> (Option<String>, bool, String) {
    let snapshot = link.snapshot();
    match snapshot.status {
        remote::Status::Online => {
            let version = snapshot
                .version
                .map(|(version, _)| format!(" · corral {version}"))
                .unwrap_or_default();
            (None, false, format!("{}{version}", link.target))
        }
        remote::Status::Connecting => (
            Some("Connecting…".into()),
            false,
            format!("Connecting to {}…", link.target),
        ),
        remote::Status::Down { problem, retry } => {
            let label = if problem.transient() {
                match retry.saturating_duration_since(now).as_secs_f32().ceil() as u64 {
                    0 => "Reconnecting…".to_owned(),
                    wait => format!("Reconnecting in {wait}s"),
                }
            } else {
                problem.label()
            };
            (Some(label), true, problem.advice(&link.target))
        }
    }
}

/// While a machine is down, what the banner over its list says (P5-122): what stands, with its
/// name, and what to do.
fn trouble(link: &remote::Link) -> Option<(String, String)> {
    match link.snapshot().status {
        remote::Status::Down { problem, .. } => Some((
            problem.headline(&link.label()),
            problem.next_step(&link.target),
        )),
        remote::Status::Online | remote::Status::Connecting => None,
    }
}

/// The agent panes of `workspace`, as their views have them.
fn agent_panes(
    workspace: &Workspace,
    panes: &HashMap<PaneId, Entity<TerminalView>>,
    cx: &gpui::App,
) -> Vec<AgentPane> {
    workspace
        .agent_panes()
        .into_iter()
        .filter_map(|(pane, name)| {
            let view = panes.get(&pane)?.read(cx);
            Some(AgentPane {
                pane,
                name,
                instance: view.agent_metadata().instance,
                attached: view.attaching(),
            })
        })
        .collect()
}

/// The panes to close because their agent has ended, by `agents`, a listing corral has just given:
/// it lists the agent as exited, no longer lists it, or lists another instance under its name
/// (stopped and started again). Only panes whose attach has ended count, so a listing read just
/// before an agent started never closes its new pane. A paused agent has not ended.
pub fn ended_panes(panes: &[AgentPane], agents: &[Agent]) -> Vec<PaneId> {
    panes
        .iter()
        .filter(|p| !p.attached)
        .filter(|p| match agents.iter().find(|a| a.name == p.name) {
            None => true,
            Some(a) => {
                a.state.as_deref() == Some("exited")
                    || p.instance
                        .as_ref()
                        .zip(a.instance.as_ref())
                        .is_some_and(|(shown, listed)| shown != listed)
            }
        })
        .map(|p| p.pane)
        .collect()
}

pub struct PaddockWindow {
    /// The colours drawn in: [`Self::chosen`], faded while another application is in front.
    theme: Rc<Theme>,
    /// The colours Settings chose.
    chosen: Rc<Theme>,
    sidebar: Entity<Sidebar>,
    workspace: Workspace,
    panes: HashMap<PaneId, Entity<TerminalView>>,
    /// Who the typing went to when the keyboard was last given to the active pane (`to_tag`).
    typing_to: to_tag::Target,
    /// Font, size and corral program for new panes; its launch is replaced each time.
    template: Options,
    new_shell: NewShell,
    popup: Option<Popup>,
    /// What the split panel hangs from while it is open.
    split_from: SplitFrom,
    tabs: ScrollHandle,
    /// The pet in the tab strip's spare room, unless turned off.
    pet: Option<Entity<PetView>>,
    /// The View menu as last set and the Agent menu's microphone state (None with Voice off).
    menu_state: Option<(bool, bool, bool, bool, Option<bool>)>,
    /// The pet as configured: shown, and which.
    pet_setting: (bool, crate::pet::Pet),
    /// What a file ⌘-clicked in a terminal opens with (`open_files_with`; P5-143b).
    open_files_with: String,
    /// A close or quit question is showing.
    asking: bool,
    /// Which agents' panes show their chat, and the chats (P5-230).
    chats: chat_part::Chats,
    /// This Mac's swarms: what is known of each, their tables and the dialog that starts one
    /// (P5-265).
    swarms: swarm_part::Swarms,
    /// The Inbox: its list and reply box while it is open, and what was typed and sent in it.
    inbox: inbox_panel::Inbox,
    /// The new tab or split panel's field and selected row.
    chooser: Chooser,
    /// The panel sending a terminal's selection to an agent while it is open (P5-148c).
    send: Option<send_panel::SendPanel>,
    /// The Overview while it is open, and the task files as last read for it (P5-216).
    overview: Option<overview_page::Open>,
    task_files: crate::overview::Files,
    /// While the menu bar's panel is open: the tasks whose files were last asked for, and the
    /// read (P5-217).
    menubar_titles: Option<(crate::overview::Wanted, Task<()>)>,
    /// What is left of the agents' limits, for both (P5-224).
    quotas: quota_part::Quotas,
    /// The Kanban tab's task dialog while it is open.
    new_task: Option<Entity<TaskDialog>>,
    /// The pictures on show, and all there is to look at (P5-221).
    look: Option<Entity<LookView>>,
    looks: look_part::Looks,
    /// The New Agent panel, kept with what was typed while it is closed, until it starts an agent.
    new_agent: Option<Entity<NewAgentView>>,
    /// The New Agent dialog for another machine (P5-124), kept while it starts an agent there after
    /// it was closed, so that the agent still opens.
    remote_agent: Option<Entity<RemoteAgentView>>,
    /// Where the `+`, the split icon and the panes were last drawn, for the panels that hang from
    /// them.
    spots: Rc<RefCell<HashMap<Spot, Bounds<Pixels>>>>,
    /// What the active tab joins this frame, worked out once the panes are laid out (P5-165),
    /// and whether it joined one last frame, for what is chosen before that.
    joint: Rc<Cell<Option<join::Joint>>>,
    joined: Rc<Cell<bool>>,
    /// The tab under the mouse and since when, and the one it last left and when: their ×
    /// fades in and out.
    tab_hover: Option<(usize, Instant)>,
    tab_left: Option<(usize, Instant)>,
    /// The title bar capsule's part under the mouse, if any (P5-171 rework 2).
    capsule_hover: Option<CapsulePart>,
    /// Where the layout is saved.
    store: Store,
    /// Last normal window size, kept while fullscreen or miniaturized.
    window_size: WindowSize,
    window_size_save: WindowSizeSave,
    window_size_save_task: Option<Task<()>>,
    /// The config came from its file at startup, rather than defaults.
    config_from_file: bool,
    /// The command palette while it is open.
    palette: Option<Palette>,
    /// The sidebar's width when expanded, which the title bar leaves empty before the tabs.
    sidebar_width: f32,
    /// The sidebar is collapsed to its strip; saved with the layout.
    collapsed: bool,
    /// The sidebar's activity panel is folded to one line; saved with the layout.
    activity_folded: bool,
    /// The sidebar's groups folded to their heading; saved with the layout.
    sidebar_folded: Folds,
    /// The divider is being dragged: the width and the mouse's x when it was pressed.
    resizing: Option<(f32, f32)>,
    /// A seam between split panes is being dragged.
    splitting: Option<Splitting>,
    /// The right sidebar: open or not, its width, its tab; saved with the layout.
    right: RightPanel,
    /// The right sidebar's Changes tab, following the focused pane.
    changes: Entity<ChangesView>,
    /// The right sidebar's Browser tab, this window's web page.
    browser: Entity<BrowserView>,
    /// The right sidebar's Kanban tab, the focused pane's repository's task files.
    kanban: Entity<KanbanView>,
    /// The right sidebar's Cairn tab, what cairn has for the focused pane's directory.
    cairn: Entity<CairnView>,
    /// A press on the title bar's empty part: moving now drags the window.
    dragging: bool,
    /// The title bar height the traffic lights were last centred on.
    lights: Option<f32>,
    /// The window is in full screen, where it is opaque: there is nothing behind it to see.
    full_screen: bool,
    /// The system's sidebar material under the left column; none when it could not be put there,
    /// and the window stays opaque.
    frost: Option<Frost>,
    /// How opaque the ground lies over the material, and how strong the material's tint is: as
    /// the config sets them, or as a Settings slider shows them while dragged (P5-96, P5-169,
    /// P5-174).
    translucency: Translucency,
    /// What `paddock ctl` asked for and is still under way.
    ctl: ctl::Ctl,
    /// The other machines the config names and shows, in its order (DESIGN §13 P5-90, P5-123),
    /// and the saved boards of those it hides or no longer names, kept for when they come back;
    /// none, and the window is as it was before them.
    machines: Roster,
    /// The machine in the fields, its seat `here()`: 0 for this Mac, else `machines.link(here())`.
    /// Its sidebar, layout and panes are the fields above; each other machine's wait in `seats`,
    /// still connected. It is the one on show, except while [`Self::on_local`] brings this Mac's in
    /// for a moment.
    seats: Seating<Seat>,
    /// What the switcher and the bell last said of the machines not on show.
    switcher_said: (Vec<sidebar::MachineTab>, Vec<crate::attention::Item>),
    /// The switcher counts down to a machine's next try, once there has been a machine.
    ticking: bool,
    /// What moves: popups coming and going, a pane zoomed, the sidebars, the rim (P5-148a).
    motion: moving::Motion,
}

/// A machine's sidebar, layout and panes while another machine is on show (DESIGN §13 P5-90).
struct Seat {
    sidebar: Entity<Sidebar>,
    workspace: Workspace,
    panes: HashMap<PaneId, Entity<TerminalView>>,
    typing_to: to_tag::Target,
    folded: Folds,
}

#[path = "window_chat.rs"]
mod chat_part;
#[path = "window_ctl.rs"]
mod ctl;
#[path = "window_inbox.rs"]
mod inbox_panel;
#[path = "window_join.rs"]
mod join;
#[path = "window_look.rs"]
mod look_part;
#[path = "window_menubar.rs"]
mod menubar_part;
#[path = "window_motion.rs"]
mod moving;
#[path = "window_orbit.rs"]
mod orbit;
#[path = "window_overview.rs"]
mod overview_page;
#[path = "window_quota.rs"]
mod quota_part;
#[path = "window_send.rs"]
mod send_panel;
#[path = "window_signals.rs"]
mod signals;
#[path = "window_swarm.rs"]
mod swarm_part;

impl PaddockWindow {
    pub fn new(
        config: &Config,
        theme: Theme,
        options: Options,
        new_shell: NewShell,
        // Where the layout is saved, and the saved layout to open.
        (store, saved): (Store, Option<Layout>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let theme = Rc::new(theme);
        crate::corral_colors::sync(&theme, &options.corral, cx);
        let translucency = Translucency::of(config, &theme);
        let mono = mono_font(&options);
        let sidebar = {
            let theme = theme.clone();
            let (width, corral) = (config.sidebar_width, options.corral.clone());
            let refresh = std::time::Duration::from_millis(config.refresh_ms);
            cx.new(|cx| Sidebar::new(theme, width, mono, corral, refresh, None, window, cx))
        };
        Self::follow_sidebar(&sidebar, window, cx);
        let collapsed = saved
            .as_ref()
            .is_some_and(|layout| layout.sidebar_collapsed);
        sidebar.update(cx, |sidebar, cx| sidebar.set_collapsed(collapsed, cx));
        let activity_folded = saved.as_ref().is_some_and(|layout| layout.activity_folded);
        sidebar.update(cx, |sidebar, cx| {
            sidebar.set_activity_folded(activity_folded, cx)
        });
        let sidebar_folded = saved
            .as_ref()
            .map(|layout| layout.sidebar_folded.clone())
            .unwrap_or_default();
        sidebar.update(cx, |sidebar, cx| {
            sidebar.set_folds(sidebar_folded.clone(), cx)
        });
        let right = RightPanel::new(
            &saved
                .as_ref()
                .map(|layout| layout.right_sidebar.clone())
                .unwrap_or_default(),
        );
        let changes = {
            let (theme, mono) = (theme.clone(), mono_font(&options));
            let (scope, split) = (right.scope, right.split);
            cx.new(|cx| ChangesView::new("git".into(), theme, mono, scope, split, cx))
        };
        cx.subscribe(&changes, |this, changes, _: &changes::Changed, cx| {
            let changes = changes.read(cx);
            (this.right.scope, this.right.split) = (changes.scope, changes.split);
            this.save_layout(cx);
        })
        .detach();
        let browser = {
            let (theme, url) = (theme.clone(), right.url.clone());
            cx.new(|cx| BrowserView::new(theme, url, cx))
        };
        cx.subscribe(&browser, |this, _, visited: &Visited, cx| {
            this.right.url = visited.0.clone();
            this.save_layout(cx);
        })
        .detach();
        cx.subscribe_in(
            &browser,
            window,
            |this, _, handoff: &Handoff, window, cx| match handoff {
                Handoff::Dismiss => {
                    if this.popup.is_some() {
                        this.close_popup(window, cx);
                    }
                }
                Handoff::ToPane => {
                    browser::take_keys(window);
                    this.focus_active(window, cx);
                }
            },
        )
        .detach();
        let kanban = {
            let (theme, mono) = (theme.clone(), mono_font(&options));
            let folded = right.kanban_folded.clone();
            cx.new(|cx| KanbanView::new(theme, mono, folded, window, cx))
        };
        cx.subscribe_in(&kanban, window, Self::on_kanban).detach();
        let cairn = {
            let (theme, mono) = (theme.clone(), mono_font(&options));
            cx.new(|cx| CairnView::new(theme, mono, cx))
        };
        let shown = match &options.launch {
            Launch::Empty => Shown::Empty,
            Launch::Agent { name, .. } => Shown::Agent(name.clone()),
            Launch::Shell { .. } | Launch::Command { .. } => Shown::Shell,
        };
        let (workspace, restored) = match &saved {
            Some(layout) => {
                let (workspace, contents) = layout.workspace();
                (workspace, Some(contents))
            }
            None => (Workspace::new(shown).0, None),
        };
        let motion = moving::Motion::new(collapsed, right.open);
        let light = theme.is_light();
        let mut this = Self {
            chosen: theme.clone(),
            theme,
            sidebar,
            workspace,
            panes: HashMap::new(),
            typing_to: to_tag::Target::default(),
            template: Options {
                launch: Launch::Empty,
                ..options.clone()
            },
            new_shell,
            popup: None,
            split_from: SplitFrom::Pane,
            tabs: ScrollHandle::new(),
            pet: config
                .mascot_enabled
                .then(|| cx.new(|cx| PetView::new(config.mascot, light, cx))),
            menu_state: None,
            pet_setting: (config.mascot_enabled, config.mascot),
            open_files_with: config.open_files_with.clone(),
            asking: false,
            chats: chat_part::Chats::of(saved.as_ref()),
            swarms: swarm_part::Swarms::new(config),
            inbox: inbox_panel::Inbox::default(),
            chooser: Chooser::default(),
            send: None,
            overview: None,
            menubar_titles: None,
            quotas: quota_part::Quotas::new(cx),
            task_files: Default::default(),
            new_task: None,
            look: None,
            looks: look_part::Looks::new(cx),
            new_agent: None,
            remote_agent: None,
            spots: Rc::default(),
            joint: Rc::default(),
            joined: Rc::default(),
            tab_hover: None,
            tab_left: None,
            capsule_hover: None,
            palette: None,
            sidebar_width: config.sidebar_width,
            collapsed,
            activity_folded,
            sidebar_folded,
            resizing: None,
            splitting: None,
            right,
            changes,
            browser,
            kanban,
            cairn,
            dragging: false,
            lights: None,
            store,
            window_size: WindowSize {
                width: window.bounds().size.width.into(),
                height: window.bounds().size.height.into(),
            },
            window_size_save: WindowSizeSave::default(),
            window_size_save_task: None,
            // It opens windowed (`main.rs`).
            full_screen: false,
            config_from_file: crate::config::default_path().exists(),
            frost: Frost::install(window),
            translucency,
            ctl: ctl::Ctl::default(),
            machines: Roster::default(),
            seats: Seating::default(),
            switcher_said: Default::default(),
            ticking: false,
            motion,
        };
        this.seat_machines(config, saved.as_ref(), window, cx);
        // The column shows the material through the window, which is see-through for it.
        if this.frost.is_some() {
            window.set_background_appearance(background(false));
            this.sidebar
                .update(cx, |sidebar, cx| sidebar.set_frosted(true, cx));
        }
        // Full screen has nothing behind it to show: the window turns opaque there, and back after.
        cx.observe_window_bounds(window, |this, window, cx| {
            let full_screen = window.is_fullscreen();
            if !full_screen
                && !window.is_simple_fullscreen()
                && native_window(window).is_some_and(|native| !native.isMiniaturized())
            {
                let size = window.bounds().size;
                let size = WindowSize {
                    width: size.width.into(),
                    height: size.height.into(),
                };
                if size != this.window_size {
                    this.window_size = size;
                    this.window_size_save.changed(Instant::now());
                    // Replacing the task cancels the previous wait; only the last resize saves.
                    this.window_size_save_task = Some(cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(WINDOW_SIZE_SAVE_PAUSE).await;
                        let _ = this.update(cx, |this, cx| {
                            if this.window_size_save.take_due(Instant::now()) {
                                this.save_layout(cx);
                            }
                        });
                    }));
                }
            }
            if full_screen != this.full_screen {
                this.full_screen = full_screen;
                if this.frost.is_some() {
                    window.set_background_appearance(background(full_screen));
                }
                let frosted = this.frosted();
                this.sidebar
                    .update(cx, |sidebar, cx| sidebar.set_frosted(frosted, cx));
                cx.notify();
            }
        })
        .detach();
        // While another application is in front, the window draws in its colours faded; not
        // while one of paddock's own windows is over it (P5-162).
        cx.observe_global_in::<crate::unfocused::Front>(window, |this, _, cx| {
            this.fade(!crate::unfocused::in_front(cx), cx)
        })
        .detach();
        this.fade(!crate::unfocused::in_front(cx), cx);
        match restored {
            Some(contents) => this.restore(contents, window, cx),
            None => {
                let first = this.workspace.active_pane();
                let view = this.view(first, options.launch, window, cx);
                this.panes.insert(first, view);
            }
        }
        if let Some(problem) = this.store.problem() {
            this.sidebar
                .update(cx, |sidebar, cx| sidebar.note(problem, true, cx));
        }
        if let Some(problem) = this.new_shell.ctl_problem.clone() {
            this.sidebar
                .update(cx, |sidebar, cx| sidebar.note(problem, true, cx));
        }
        this.sync(cx);
        this
    }

    /// Opens the saved panes: shells start afresh in their directories, agents attach again
    /// (panes of agents gone or restarted meanwhile then close), empty panes stay empty.
    fn restore(
        &mut self,
        contents: Vec<(PaneId, Content)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for (pane, content) in contents {
            let launch = match &content {
                Content::Shell { cwd } => Launch::Shell {
                    agent_shell: false,
                    program: self.new_shell.program.clone(),
                    cwd: cwd.clone(),
                    env: Vec::new(),
                },
                Content::Empty | Content::Agent { .. } => Launch::Empty,
            };
            let view = self.view(pane, launch, window, cx);
            self.panes.insert(pane, view);
            if let Content::Agent {
                name,
                cwd,
                instance,
            } = content
            {
                let metadata = AgentMetadata { cwd, instance };
                self.attach(pane, &name, metadata, cx);
            }
        }
        self.focus_active(window, cx);
    }

    /// Follows a machine's sidebar: what it asks, by the seat it has then (seats move as machines
    /// are hidden and shown, P5-123), and the Inbox and the switcher as its agents are read.
    fn follow_sidebar(sidebar: &Entity<Sidebar>, window: &mut Window, cx: &mut Context<Self>) {
        cx.subscribe_in(sidebar, window, move |this, sidebar, event, window, cx| {
            if let Some(seat) = (0..this.seats.len()).find(|&seat| this.parts(seat).0 == sidebar) {
                this.on_seat_sidebar(seat, event, window, cx)
            }
        })
        .detach();
        // The Inbox follows the agents as they are read; with other machines, the switcher and the
        // bell too, drawn again only when what they say changed.
        cx.observe_in(sidebar, window, |this, _, window, cx| {
            this.follow_swarms(window, cx);
            this.sync_inbox(window, cx);
            this.tell_menubar(cx);
            if this.popup == Some(Popup::Overview) {
                cx.notify();
            }
            if !this.machines.is_empty() {
                let said = (this.machine_tabs(cx), this.rung_elsewhere(cx));
                if said != this.switcher_said {
                    this.switcher_said = said;
                    cx.notify();
                }
            }
        })
        .detach();
    }

    /// The other machines the config names and shows (DESIGN §13 P5-90, P5-123): each its own
    /// connection, sidebar and layout as saved, whose agents attach once it answers. A hidden
    /// one's saved layout waits for it.
    fn seat_machines(
        &mut self,
        config: &Config,
        saved: Option<&Layout>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let boards = saved
            .map(|layout| layout.machines.clone())
            .unwrap_or_default();
        self.machines = Roster::new(boards);
        for machine in config.machines.iter().filter(|machine| machine.show) {
            self.seat_machine(machine, config, window, cx);
        }
        if let Some(problem) = config.machines_problem.clone() {
            self.sidebar
                .update(cx, |sidebar, cx| sidebar.note(problem, true, cx));
        }
    }

    /// Seats `machine`, at its place in `config`'s order: its own connection, sidebar and layout as
    /// saved, whose agents attach once it answers.
    fn seat_machine(
        &mut self,
        machine: &crate::config::Machine,
        config: &Config,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let link = Arc::new(remote::Link::new(machine));
        let sidebar = {
            let theme = self.theme.clone();
            let (width, corral) = (self.sidebar_width, self.template.corral.clone());
            let mono = mono_font(&self.template);
            let refresh = Duration::from_millis(config.refresh_ms);
            let link = Some(link.clone());
            cx.new(|cx| Sidebar::new(theme, width, mono, corral, refresh, link, window, cx))
        };
        Self::follow_sidebar(&sidebar, window, cx);
        let order: Vec<&str> = config.machines.iter().map(|m| m.name.as_str()).collect();
        let (seat, board) = self.machines.seat(link, &order);
        let folded = board
            .as_ref()
            .map(|board| board.folded.clone())
            .unwrap_or_default();
        sidebar.update(cx, |sidebar, cx| sidebar.set_folds(folded.clone(), cx));
        let (workspace, contents) = match &board {
            Some(board) => board.workspace(),
            None => (Workspace::new(Shown::Empty).0, Vec::new()),
        };
        self.seats.insert(
            seat,
            Seat {
                sidebar,
                workspace,
                panes: HashMap::new(),
                typing_to: to_tag::Target::default(),
                folded,
            },
        );
        self.fill_seat(seat, contents, window, cx);
        self.tick_machines(cx);
    }

    /// The switcher counts down to the next try while a machine is not answering: once there is a
    /// machine, every second.
    fn tick_machines(&mut self, cx: &mut Context<Self>) {
        if self.ticking {
            return;
        }
        self.ticking = true;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let ticked = this.update(cx, |this, cx| {
                    let waiting = this.machines.links().iter().any(|link| {
                        matches!(
                            link.snapshot().status,
                            remote::Status::Down { problem, .. } if problem.transient()
                        )
                    });
                    if waiting {
                        cx.notify();
                    }
                });
                if ticked.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// Takes machine `name` out of the window, hidden (`keep`: its panes as they are now are
    /// saved for when it is shown again) or removed (they are forgotten), P5-123: This Mac comes
    /// on show first if it was on show; its panes close and it is not connected or read any more.
    /// Nothing on the machine is touched: its agents go on.
    fn unseat_machine(
        &mut self,
        name: &str,
        keep: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(seat) = self.machines.seat_of(name) else {
            if !keep {
                self.machines.remove(name);
                self.save_layout(cx);
            }
            return;
        };
        if self.seats.here() == seat {
            self.switch(0, window, cx);
        }
        let board = {
            let folded = match self.seats.parked(seat) {
                Some(parked) => parked.folded.clone(),
                None => self.sidebar_folded.clone(),
            };
            let (_, workspace, _) = self.parts(seat);
            Board::of(workspace, |pane| self.content(seat, pane, cx), folded)
        };
        let Some(parked) = self.seats.remove(seat) else {
            return;
        };
        for view in parked.panes.into_values() {
            view.update(cx, |view, cx| view.close(cx));
        }
        if keep {
            self.machines.hide(name, board);
        } else {
            self.machines.remove(name);
        }
        self.save_layout(cx);
        self.sync_inbox(window, cx);
        cx.notify();
    }

    /// Machine `name` was changed in config.toml from paddock (P5-123): in effect at once.
    /// Renamed, it is shown by its new name everywhere; hidden or removed, it leaves the window;
    /// shown again, it comes back in its place with its saved panes.
    pub fn machine_edited(
        &mut self,
        name: &str,
        edit: &MachineEdit,
        config: &Config,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let machine = config.machines.iter().find(|machine| machine.name == name);
        match edit {
            MachineEdit::Rename(_) => {
                let seated = self
                    .machines
                    .seat_of(name)
                    .and_then(|seat| self.machines.link(seat));
                if let (Some(link), Some(machine)) = (seated, machine) {
                    link.relabel(machine.shown_name());
                }
                for sidebar in self.sidebars() {
                    sidebar.update(cx, |_, cx| cx.notify());
                }
                self.sync_inbox(window, cx);
            }
            MachineEdit::Show(false) => self.unseat_machine(name, true, window, cx),
            MachineEdit::Remove => self.unseat_machine(name, false, window, cx),
            MachineEdit::Show(true) => {
                if let Some(machine) = machine
                    && self.machines.seat_of(name).is_none()
                {
                    self.seat_machine(machine, config, window, cx);
                    self.save_layout(cx);
                }
            }
        }
        cx.notify();
    }

    /// How machine `name` stands, for Settings › Machines; `None` while it is not seated.
    pub fn machine_standing(&self, name: &str, cx: &gpui::App) -> Option<windows::Standing> {
        let seat = self.machines.seat_of(name)?;
        let link = self.machines.link(seat)?;
        Some(match switcher_status(link, Instant::now()) {
            (None, _, _) => {
                windows::Standing::Online(self.parts(seat).0.read(cx).panel().agents.len())
            }
            (Some(words), true, _) => windows::Standing::Down(words),
            (Some(words), false, _) => windows::Standing::Waiting(words),
        })
    }

    /// The machine on show, when another than this Mac.
    fn remote(&self) -> Option<&Arc<remote::Link>> {
        self.machines.link(self.seats.here())
    }

    /// Machine `seat`'s sidebar, layout and panes: the fields while it is on show, else where it
    /// waits.
    fn parts(
        &self,
        seat: usize,
    ) -> (
        &Entity<Sidebar>,
        &Workspace,
        &HashMap<PaneId, Entity<TerminalView>>,
    ) {
        match self.seats.parked(seat) {
            Some(parked) => (&parked.sidebar, &parked.workspace, &parked.panes),
            None => (&self.sidebar, &self.workspace, &self.panes),
        }
    }

    fn parts_mut(
        &mut self,
        seat: usize,
    ) -> (&mut Workspace, &mut HashMap<PaneId, Entity<TerminalView>>) {
        match self.seats.parked_mut(seat) {
            Some(parked) => (&mut parked.workspace, &mut parked.panes),
            None => (&mut self.workspace, &mut self.panes),
        }
    }

    /// This Mac's sidebar, whichever machine is on show: what reads this Mac goes by it.
    fn local_sidebar(&self) -> &Entity<Sidebar> {
        self.parts(0).0
    }

    /// Every machine's sidebar.
    fn sidebars(&self) -> Vec<Entity<Sidebar>> {
        (0..self.seats.len())
            .map(|seat| self.parts(seat).0.clone())
            .collect()
    }

    /// Every machine's panes.
    fn all_panes(&self) -> Vec<Entity<TerminalView>> {
        (0..self.seats.len())
            .flat_map(|seat| self.parts(seat).2.values().cloned())
            .collect()
    }

    /// Puts machine `seat`'s sidebar, layout and panes in the fields, and the ones there where it
    /// waited. Nothing else changes: [`Self::switch`] and [`Self::on_local`] go by it.
    fn bring(&mut self, seat: usize) {
        let mut seats = std::mem::take(&mut self.seats);
        seats.bring(seat, |parked| {
            std::mem::swap(&mut self.sidebar, &mut parked.sidebar);
            std::mem::swap(&mut self.workspace, &mut parked.workspace);
            std::mem::swap(&mut self.panes, &mut parked.panes);
            std::mem::swap(&mut self.typing_to, &mut parked.typing_to);
            std::mem::swap(&mut self.sidebar_folded, &mut parked.folded);
        });
        self.seats = seats;
    }

    /// `f` on this Mac's sidebar, layout and panes, whichever machine is on show: for what acts on
    /// this Mac alone (`paddock ctl`, the quit question). While another machine is on show, this
    /// Mac's seat is in the fields for `f` and goes back to waiting after; what `f` opens, closes
    /// or makes active there is what the user finds on switching back, and the keyboard stays
    /// where the user has it (P5-90 rework). Nothing is drawn meanwhile.
    fn on_local<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        self.on_seat(0, f)
    }

    /// [`Self::on_local`] for machine `seat`: an agent started there from its New Agent dialog
    /// opens among its panes whichever machine is on show by then (P5-124).
    fn on_seat<R>(&mut self, seat: usize, f: impl FnOnce(&mut Self) -> R) -> R {
        let away = self.seats.here();
        if away == seat {
            return f(self);
        }
        self.bring(seat);
        let result = f(self);
        self.bring(away);
        result
    }

    /// The switcher's click: machine `seat` on show, and one that could not be read is tried
    /// again at once.
    fn pick_machine(&mut self, seat: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(link) = self.machines.link(seat)
            && matches!(link.snapshot().status, remote::Status::Down { .. })
        {
            self.parts(seat).0.read(cx).refresh();
        }
        self.switch(seat, window, cx);
    }

    /// Machine `seat`'s sidebar and panes on show; the ones on show wait, still connected.
    fn switch(&mut self, seat: usize, window: &mut Window, cx: &mut Context<Self>) {
        if seat == self.seats.here() || seat >= self.seats.len() {
            return;
        }
        if self.popup.is_some() {
            self.close_popup(window, cx);
        }
        // What the user sees changes machine: only the one on show reads replies by looking.
        self.sidebar
            .update(cx, |sidebar, _| sidebar.set_on_show(false));
        self.bring(seat);
        self.seats.look();
        self.sidebar
            .update(cx, |sidebar, _| sidebar.set_on_show(true));
        // What the pointer was doing was over the other machine's tabs and panes.
        (self.tab_hover, self.tab_left, self.splitting) = (None, None, None);
        // As the window has it now.
        let (collapsed, frosted) = (self.collapsed, self.frosted());
        let (theme, width) = (self.theme.clone(), self.sidebar_width);
        self.sidebar.update(cx, |sidebar, cx| {
            sidebar.set_collapsed(collapsed, cx);
            sidebar.set_frosted(frosted, cx);
            sidebar.restyle(theme, width, cx);
        });
        self.fill(window, cx);
        self.focus_active(window, cx);
    }

    /// Views for machine `seat`'s panes that have none, as [`Self::fill`] makes them for the one
    /// on show: this Mac's shells start where ⌘N starts one; another machine has no shells, and its
    /// agents in `contents` wait for it to answer and list them as before, then attach.
    fn fill_seat(
        &mut self,
        seat: usize,
        contents: Vec<(PaneId, Content)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let missing: Vec<PaneId> = {
            let (_, workspace, panes) = self.parts(seat);
            workspace
                .tabs
                .iter()
                .flat_map(|tab| tab.panes())
                .filter(|pane| !panes.contains_key(pane))
                .collect()
        };
        for pane in missing {
            let shell = self.parts(seat).1.shown(pane) == &Shown::Shell;
            let Some(machine) = self.machines.link(seat).map(|link| link.label()) else {
                let launch = if shell { self.shell() } else { Launch::Empty };
                let view = self.view_on(seat, pane, launch, window, cx);
                self.parts_mut(seat).1.insert(pane, view);
                continue;
            };
            let view = self.view_on(seat, pane, Launch::Empty, window, cx);
            let saved = contents.iter().find(|(id, _)| *id == pane);
            if let Some((
                _,
                Content::Agent {
                    name,
                    cwd,
                    instance,
                },
            )) = saved
            {
                let metadata = AgentMetadata {
                    cwd: cwd.clone(),
                    instance: instance.clone(),
                };
                view.update(cx, |view, cx| {
                    view.wait(name.clone(), metadata, &machine, cx)
                });
            }
            let (workspace, panes) = self.parts_mut(seat);
            if shell {
                workspace.set_shown(pane, Shown::Empty);
            }
            panes.insert(pane, view);
        }
    }

    /// Machine `seat`'s agents were read while another is on show: as [`Self::on_sidebar`] does
    /// for the one on show, its panes let go of agents that ended, and a lost attach goes again.
    fn settle_parked(
        &mut self,
        seat: usize,
        names: &[String],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (sidebar, workspace, panes) = self.parts(seat);
        let sidebar = sidebar.read(cx);
        let agents = sidebar.agents();
        let listed_at = sidebar.listed_at();
        let ended = ended_panes(&agent_panes(workspace, panes, cx), &agents);
        let changes: Vec<(Entity<TerminalView>, bool)> = panes
            .values()
            .map(|view| {
                let target = view.read(cx).target();
                (
                    view.clone(),
                    target.is_some_and(|name| sidebar.paused(name)),
                )
            })
            .collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        for (view, paused) in changes {
            view.update(cx, |view, cx| {
                view.disappeared(&names);
                if seat != 0 {
                    view.listed(&agents, listed_at, cx);
                }
                if view.paused() != paused {
                    view.set_paused(paused, cx);
                }
            });
        }
        if ended.is_empty() {
            return;
        }
        let (workspace, panes) = self.parts_mut(seat);
        let gone: Vec<Entity<TerminalView>> = ended
            .into_iter()
            .flat_map(|pane| workspace.close_pane(pane))
            .filter_map(|pane| panes.remove(&pane))
            .collect();
        for view in gone {
            view.update(cx, |view, cx| view.close(cx));
        }
        self.fill_seat(seat, Vec::new(), window, cx);
        self.save_layout(cx);
        cx.notify();
    }

    /// A machine's sidebar asked something: the one on show as before; another's only reads.
    fn on_seat_sidebar(
        &mut self,
        seat: usize,
        event: &SidebarEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if seat == self.seats.here() {
            self.on_sidebar(event, window, cx);
            return;
        }
        match event {
            SidebarEvent::Alive(names) => self.settle_parked(seat, names, window, cx),
            SidebarEvent::Folds(folds) => {
                if let Some(parked) = self.seats.parked_mut(seat) {
                    parked.folded = folds.clone();
                }
                self.save_layout(cx);
            }
            _ => {}
        }
    }

    /// The switcher over the sidebar, one tab per machine (none without other machines): how
    /// many of its agents want the user, as its bell counts them, and how its connection stands.
    fn machine_tabs(&self, cx: &gpui::App) -> Vec<sidebar::MachineTab> {
        if self.machines.is_empty() {
            return Vec::new();
        }
        let now = Instant::now();
        (0..self.seats.len())
            .map(|seat| {
                let sidebar = self.parts(seat).0.read(cx);
                let attention = crate::attention::capsule(&sidebar.ringing());
                let agents = sidebar::agents_written(seat, sidebar.panel().agents.len());
                let (id, name, status, problem, mut tip, trouble) = match self.machines.link(seat) {
                    None => (
                        None,
                        "This Mac".to_owned(),
                        None,
                        false,
                        "This Mac's corral".into(),
                        None,
                    ),
                    Some(link) => {
                        let (status, problem, tip) = switcher_status(link, now);
                        // The whole name over the rest, as the capsule may cut it short.
                        let label = link.label();
                        let tip = format!("{label}\n{tip}");
                        let id = Some(link.name.clone());
                        (id, label, status, problem, tip, trouble(link))
                    }
                };
                if let Some(attention) = &attention {
                    tip.push('\n');
                    tip.push_str(&attention.line);
                }
                sidebar::MachineTab {
                    id,
                    name,
                    agents,
                    attention,
                    status,
                    problem,
                    tip,
                    trouble,
                    shown: seat == self.seats.here(),
                }
            })
            .collect()
    }

    /// The other machines' rows that ring, for the bell on show: it counts every machine's.
    /// Loop and swarm notices ring it too, whichever machine is on show.
    fn rung_elsewhere(&self, cx: &gpui::App) -> Vec<crate::attention::Item> {
        let notices = self.inbox_notices(cx).into_iter();
        let notices = notices.filter(|notice| notice.rings()).map(|notice| {
            use crate::attention::{Item, Kind};
            Item {
                failed_turn: false,
                kind: if notice.needs {
                    Kind::Waiting
                } else {
                    Kind::Reply
                },
                agent: None,
                label: notice.title(),
                note: notice.text,
            }
        });
        (0..self.seats.len())
            .filter(|seat| *seat != self.seats.here())
            .flat_map(|seat| self.parts(seat).0.read(cx).ringing())
            .chain(notices)
            .collect()
    }

    /// The home directory paths on the machine on show are written `~` by: another machine's own
    /// `$HOME`, once it has said it, never this Mac's.
    fn home(&self) -> Option<String> {
        match self.remote() {
            Some(link) => link.snapshot().home,
            None => std::env::var("HOME").ok(),
        }
    }

    /// corral on the machine on show.
    fn client(&self) -> crate::corral::Client {
        crate::corral::Client {
            program: self.template.corral.clone(),
            remote: self.remote().cloned(),
        }
    }

    /// ` on <machine>` for another machine's question; nothing for this Mac's.
    fn on_machine(&self) -> String {
        self.remote()
            .map(|link| format!(" on {}", link.label()))
            .unwrap_or_default()
    }

    /// Whether `only` waits for This Mac: while another machine is on show, the sidebar offers to
    /// switch to This Mac and do it there (DESIGN §13 P5-90, P5-122).
    fn only_here(&mut self, only: Only, cx: &mut Context<Self>) -> bool {
        match local_only::ask(self.seats.here(), only) {
            Ask::Go => false,
            Ask::Offer(only) => {
                self.sidebar
                    .update(cx, |sidebar, cx| sidebar.offer(only, cx));
                true
            }
        }
    }

    /// `Switch to This Mac` on that offer: This Mac on show as the switcher shows it, then what
    /// was asked for, there.
    fn take_offer(&mut self, only: Only, window: &mut Window, cx: &mut Context<Self>) {
        for step in local_only::take(only) {
            match step {
                Step::Show(seat) => self.switch(seat, window, cx),
                Step::Then(Only::NewShell) => self.new_shell(window, cx),
                Step::Then(Only::NewWorkspace) => self.new_workspace(window, cx),
                Step::Then(Only::NewSwarm) => self.new_swarm(window, cx),
                Step::Then(Only::PastSwarms) => self.past_swarms(window, cx),
            }
        }
    }

    /// A choice in machine `name`'s capsule menu (P5-123), made once this window is done with the
    /// event: Hide here at once, the rest in Settings › Machines.
    fn machine_menu(&mut self, name: &str, ask: sidebar::MachineAsk, cx: &mut Context<Self>) {
        let (name, this) = (name.to_owned(), cx.entity().downgrade());
        cx.defer(move |cx| match ask {
            // Opened at once, by [`Self::new_agent_on`].
            sidebar::MachineAsk::NewAgent => {}
            sidebar::MachineAsk::Rename => windows::rename_machine(&name, cx),
            sidebar::MachineAsk::Remove => windows::remove_machine(&name, cx),
            sidebar::MachineAsk::Settings => {
                windows::open_settings_at(crate::settings::Page::Machines, cx)
            }
            sidebar::MachineAsk::Hide => {
                if let Err(error) = windows::edit_machine(&name, &MachineEdit::Show(false), cx) {
                    let _ = this.update(cx, |this, cx| {
                        this.sidebar
                            .update(cx, |sidebar, cx| sidebar.note(error, true, cx))
                    });
                }
            }
        });
    }

    /// `New Agent on <machine>…` in its capsule menu (P5-124): that machine on show, as the
    /// switcher shows it, then New Agent there.
    fn new_agent_on(&mut self, machine: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(seat) = self.machines.seat_of(machine) else {
            return;
        };
        self.switch(seat, window, cx);
        self.open_new_agent(Place::Current, window, cx);
    }

    /// `New Workspace…`: the sidebar's own panel, nothing ticked (P5-89).
    fn new_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_popup(window, cx);
        if !self.only_here(Only::NewWorkspace, cx) {
            self.sidebar
                .update(cx, |s, cx| s.new_workspace(Default::default(), window, cx));
        }
    }

    /// What a pane shows, in full, for the saved layout.
    fn content(&self, seat: usize, pane: PaneId, cx: &gpui::App) -> Content {
        let (sidebar, workspace, panes) = self.parts(seat);
        match workspace.shown(pane) {
            // A swarm's table is kept beside the tabs (`layout_state`), an empty pane among them.
            Shown::Empty | Shown::Swarm(_) => Content::Empty,
            Shown::Shell => {
                let cwd = panes.get(&pane).and_then(|view| view.read(cx).cwd());
                let cwd = cwd
                    .filter(|cwd| std::path::Path::new(cwd).is_absolute())
                    .unwrap_or(&self.new_shell.cwd);
                Content::Shell {
                    cwd: cwd.to_owned(),
                }
            }
            Shown::Agent(name) => {
                let mut metadata = panes
                    .get(&pane)
                    .map(|view| view.read(cx).agent_metadata())
                    .unwrap_or_default();
                let listed = sidebar.read(cx).metadata(name);
                metadata.cwd = metadata.cwd.or(listed.cwd);
                metadata.instance = metadata.instance.or(listed.instance);
                Content::Agent {
                    name: name.clone(),
                    cwd: metadata
                        .cwd
                        .filter(|cwd| std::path::Path::new(cwd).is_absolute()),
                    instance: metadata.instance,
                }
            }
        }
    }

    /// What Diagnostics shows from this window: the commands it runs and how its reads and saves
    /// went, and how each other machine stands.
    pub fn report(&self, cx: &gpui::App) -> Report {
        Report {
            corral: self.template.corral.clone(),
            shell: self.new_shell.program.clone(),
            agents: self.local_sidebar().read(cx).last_read(),
            config_path: crate::config::default_path(),
            config_from_file: self.config_from_file,
            layout_path: self.store.path().map(std::path::Path::to_path_buf),
            restore: self.store.restored.clone(),
            save: self.store.saved.clone(),
            save_off: self.store.protected(),
            startup: cx.try_global::<Startup>().cloned().unwrap_or_default(),
            terminal_colors: cx
                .try_global::<crate::corral_colors::Status>()
                .cloned()
                .unwrap_or_default(),
            checked: std::time::SystemTime::now(),
            machines: self
                .machines
                .links()
                .iter()
                .map(|link| crate::diagnostics::Machine::of(link))
                .collect(),
        }
    }

    /// Saves the layout when it changed since the last save: this Mac's, and each other
    /// machine's board.
    pub fn save_layout(&mut self, cx: &gpui::App) {
        let (_, workspace, _) = self.parts(0);
        let folded = match self.seats.parked(0) {
            Some(parked) => parked.folded.clone(),
            None => self.sidebar_folded.clone(),
        };
        let mut machines = self.machines.boards().clone();
        for (index, link) in self.machines.links().iter().enumerate() {
            let seat = index + 1;
            let folded = match self.seats.parked(seat) {
                Some(parked) => parked.folded.clone(),
                None => self.sidebar_folded.clone(),
            };
            let (_, board, _) = self.parts(seat);
            let board = Board::of(board, |pane| self.content(seat, pane, cx), folded);
            machines.insert(link.name.clone(), board);
        }
        let layout = Layout {
            window_size: self.window_size,
            sidebar_collapsed: self.collapsed,
            activity_folded: self.activity_folded,
            sidebar_folded: folded,
            right_sidebar: self.right.saved(),
            machines,
            chats: self.chats.chosen.clone(),
            chat_width: self.chats.width,
            ..Layout::of(workspace, |pane| self.content(0, pane, cx))
        };
        self.store.save(&layout);
    }

    /// ⌘B, and the sidebar's own buttons: collapse it to the strip or expand it again.
    fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.collapsed = !self.collapsed;
        if self.popup == Some(Popup::Actions) {
            self.let_go(None);
            self.popup = None;
        }
        let collapsed = self.collapsed;
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.set_collapsed(collapsed, cx));
        self.save_layout(cx);
        cx.notify();
    }

    /// ⌥⌘B, the title bar's button and the right sidebar's ×: open or close it.
    fn toggle_right(&mut self, cx: &mut Context<Self>) {
        self.right.open = !self.right.open;
        self.save_layout(cx);
        cx.notify();
    }

    /// The room the right sidebar has in the window as it is now.
    fn right_room(&self, window: &Window, cx: &gpui::App) -> Room {
        let ui = UiFont::get(cx);
        Room {
            window: f32::from(window.viewport_size().width),
            // Besides the cards: the sidebar or the strip and the seam after it, and the seams before
            // and after this card.
            others: across(0.0, self.sidebar_shown(&ui), self.collapsed, None).panes
                + CARD_GAP
                + CARD_GAP,
            min: ui.scale(right_panel::MIN_WIDTH).max(right_panel::MIN_WIDTH),
        }
    }

    /// Where the right sidebar is taken by to resize it: the seam before its card, centred on `x`,
    /// as the left one's.
    fn right_grip(&self, x: f32, cx: &mut Context<Self>) -> Stateful<Div> {
        let bright = self.fg(|t| t.agents_border);
        let bar = div()
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(GRIP - 1.0))
            .w(px(DIVIDER + 2.0))
            .when(self.right.resizing(), |bar| bar.bg(bright))
            .group_hover("right-divider", move |style| style.bg(bright));
        div()
            .id("right-divider")
            .group("right-divider")
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(x - GRIP - DIVIDER / 2.0))
            .w(px(GRIP + DIVIDER + GRIP))
            .cursor_col_resize()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    let room = this.right_room(window, cx);
                    this.right.press(room, f32::from(event.position.x));
                    cx.notify();
                }),
            )
            .on_drag(RightDrag, |_, _, _, cx| cx.new(|_| gpui::EmptyView))
            .child(bar)
    }

    /// The right sidebar's divider was let go: its width is saved with the layout.
    fn finish_right_resize(&mut self, cx: &mut Context<Self>) {
        if self.right.release() {
            self.save_layout(cx);
            cx.notify();
        }
    }

    /// How wide the sidebar is drawn now: its width, or the strip's.
    fn sidebar_shown(&self, ui: &UiFont) -> f32 {
        if self.collapsed {
            ui.scale(sidebar::RAIL)
        } else {
            self.sidebar_width
        }
    }

    /// Where the sidebar is taken by to resize it: a few points either side of a line in the seam
    /// before the panes, centred on `x`, which lights up under the mouse and while dragged.
    fn grip(&self, x: f32, cx: &mut Context<Self>) -> Stateful<Div> {
        let bright = self.fg(|t| t.agents_border);
        let bar = div()
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(GRIP - 1.0))
            .w(px(DIVIDER + 2.0))
            .when(self.resizing.is_some(), |bar| bar.bg(bright))
            .group_hover("divider", move |style| style.bg(bright));
        div()
            .id("divider")
            .group("divider")
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(x - GRIP - DIVIDER / 2.0))
            .w(px(GRIP + DIVIDER + GRIP))
            .cursor_col_resize()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    this.resizing = Some((this.sidebar_width, f32::from(event.position.x)));
                    cx.notify();
                }),
            )
            .on_drag(SidebarDrag, |_, _, _, cx| cx.new(|_| gpui::EmptyView))
            .child(bar)
    }

    /// The divider moved: the sidebar follows at once.
    fn resize_sidebar(&mut self, x: f32, cx: &mut Context<Self>) {
        let Some((width, from)) = self.resizing else {
            return;
        };
        let width = sidebar::resize(width, from, x, sidebar::min_width(&UiFont::get(cx)));
        if width != self.sidebar_width {
            self.sidebar_width = width;
            let theme = self.theme.clone();
            self.sidebar
                .update(cx, |sidebar, cx| sidebar.restyle(theme, width, cx));
            cx.notify();
        }
    }

    /// The divider was let go: the width goes into the config file as `sidebar_width`, through
    /// the same draft Settings saves with, so the rest of the file stays as it was.
    fn finish_resize(&mut self, cx: &mut Context<Self>) {
        let Some((from, _)) = self.resizing.take() else {
            return;
        };
        cx.notify();
        if from == self.sidebar_width {
            return;
        }
        let path = crate::config::default_path();
        let width = finish_sidebar_width(&mut self.sidebar_width);
        let theme = self.theme.clone();
        self.sidebar.update(cx, |sidebar, cx| {
            sidebar.restyle(theme, self.sidebar_width, cx)
        });
        let result = (|| -> anyhow::Result<()> {
            let disk = match std::fs::read_to_string(&path) {
                Ok(text) => Some(text),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                Err(error) => return Err(error.into()),
            };
            let mut draft = Draft::new(disk.clone())?;
            draft.set("sidebar_width", &width);
            match draft.save(disk.as_deref())? {
                Ok(Saved::Written { text, .. }) => {
                    if let Some(dir) = path.parent() {
                        std::fs::create_dir_all(dir)?;
                    }
                    let temporary = path.with_extension("toml.saving");
                    std::fs::write(&temporary, text)?;
                    std::fs::rename(&temporary, &path)?;
                    Ok(())
                }
                Ok(Saved::Unchanged) => Ok(()),
                Err(Conflict) => anyhow::bail!("the config file changed while it was read"),
            }
        })();
        if let Err(error) = result {
            self.sidebar.update(cx, |sidebar, cx| {
                sidebar.note(format!("Sidebar width not saved: {error:#}"), true, cx)
            });
        }
    }

    /// The terminal for `pane` on the machine on show; a shell gets the pane's identity.
    fn view(
        &self,
        pane: PaneId,
        launch: Launch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TerminalView> {
        self.view_on(self.seats.here(), pane, launch, window, cx)
    }

    /// The terminal for `pane` on machine `seat`: another machine's attaches through its
    /// connection.
    fn view_on(
        &self,
        seat: usize,
        pane: PaneId,
        mut launch: Launch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TerminalView> {
        if let Launch::Shell { env, .. } = &mut launch {
            *env = self.identity(pane);
        }
        let options = Options {
            launch,
            remote: self.machines.link(seat).cloned(),
            ..self.template.clone()
        };
        let theme = self.theme.clone();
        // A terminal takes the keyboard as it is made; one made out of the user's sight (a machine
        // waiting, or this Mac's for a moment) gives it back (P5-90 cross review 3).
        let before = window.focused(cx);
        let view = cx.new(|cx| TerminalView::new(options, theme, window, cx));
        if !self.seats.in_sight(seat) {
            match before {
                Some(focus) => window.focus(&focus, cx),
                None => window.blur(cx),
            }
        }
        // Its machine's corral is asked at once whether the agent ended with it, to close its
        // panes.
        let sidebar = self.parts(seat).0.clone();
        cx.subscribe(&view, move |_, _, _: &AttachEnded, cx| {
            sidebar.read(cx).refresh()
        })
        .detach();
        cx.subscribe(&view, |_, _, _: &SignalsChanged, cx| cx.notify())
            .detach();
        cx.subscribe_in(&view, window, |this, pane, OpenLink(target), window, cx| {
            this.open_link(pane, target, window, cx)
        })
        .detach();
        cx.subscribe_in(
            &view,
            window,
            |this, pane, event: &SendSelection, window, cx| this.open_send(pane, event, window, cx),
        )
        .detach();
        view
    }

    /// A link ⌘-clicked in `pane`: a web address in the right sidebar's Browser, a file with what
    /// Settings says, on a thread of its own, which waits for the opener however long it takes;
    /// when it does not open, the pane says why.
    fn open_link(
        &mut self,
        pane: &Entity<TerminalView>,
        target: &links::Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (path, line, column) = match target {
            links::Target::Url(url) => return self.browse(url.clone(), false, window, cx),
            links::Target::File { path, line, column } => (path.clone(), *line, *column),
        };
        let setting = self.open_files_with.clone();
        let name = path.file_name().map_or_else(
            || path.display().to_string(),
            |name| name.to_string_lossy().into(),
        );
        let (sent, came) = async_channel::bounded(1);
        let started = std::thread::Builder::new()
            .name("paddock-open".into())
            .spawn(move || {
                let _ = sent.send_blocking(links::open_file(&setting, &path, line, column));
            });
        let pane = pane.downgrade();
        if let Err(error) = started {
            let _ = pane.update(cx, |pane, cx| {
                pane.say(format!("Couldn't open {name}: {error}"), cx)
            });
            return;
        }
        cx.spawn(async move |_, cx| {
            let why = match came.recv().await {
                Ok(Ok(())) => return,
                Ok(Err(error)) => format!("{error:#}"),
                Err(_) => "the opener stopped before saying".into(),
            };
            let _ = pane.update(cx, |pane, cx| {
                pane.say(format!("Couldn't open {name}: {why}"), cx)
            });
        })
        .detach();
    }

    /// Where a shell opened from a pane starts: the directory that pane's shell is in now, while it is
    /// still there; else where ⌘N starts one.
    fn start_dir(current: Option<PathBuf>, fallback: &str) -> String {
        match current {
            Some(dir) if dir.is_dir() => dir.display().to_string(),
            _ => fallback.to_owned(),
        }
    }

    /// Where a shell opened now from the active pane starts ([`Self::start_dir`]).
    fn shell_cwd(&self, cx: &gpui::App) -> String {
        let active = self.panes.get(&self.workspace.active_pane());
        let current = active.and_then(|view| view.read(cx).shell_dir());
        Self::start_dir(current, &self.new_shell.cwd)
    }

    /// A shell opened from the active pane, in its shell's directory as it is now.
    fn shell_from_active(&self, cx: &gpui::App) -> Launch {
        Launch::Shell {
            agent_shell: false,
            program: self.new_shell.program.clone(),
            cwd: self.shell_cwd(cx),
            env: Vec::new(),
        }
    }

    fn shell(&self) -> Launch {
        Launch::Shell {
            agent_shell: false,
            program: self.new_shell.program.clone(),
            cwd: self.new_shell.cwd.clone(),
            env: Vec::new(),
        }
    }

    /// Tells the sidebar what is shown: the active pane's agent and every agent open here.
    fn sync(&mut self, cx: &mut Context<Self>) {
        let selected = self.workspace.active_agent().map(str::to_owned);
        let here = self.workspace.agents();
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.set_view(selected, here, cx));
        self.save_layout(cx);
        cx.notify();
    }

    /// Views for panes the layout made on its own (the shell opened after closing the last tab),
    /// a shell starting where ⌘N starts one.
    fn fill(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Another machine has no shells: its panes the layout made are empty.
        if self.seats.here() != 0 {
            self.fill_seat(self.seats.here(), Vec::new(), window, cx);
            return;
        }
        let missing: Vec<PaneId> = self
            .workspace
            .tabs
            .iter()
            .flat_map(|tab| tab.panes())
            .filter(|pane| !self.panes.contains_key(pane))
            .collect();
        for pane in missing {
            let launch = match self.workspace.shown(pane) {
                Shown::Shell => self.shell(),
                Shown::Empty | Shown::Agent(_) | Shown::Swarm(_) => Launch::Empty,
            };
            let view = self.view(pane, launch, window, cx);
            self.panes.insert(pane, view);
        }
    }

    /// The agent panes whose agent has ended, by the listing corral has just given the sidebar.
    fn ended(&self, cx: &gpui::App) -> Vec<PaneId> {
        let panes = agent_panes(&self.workspace, &self.panes, cx);
        ended_panes(&panes, &self.sidebar.read(cx).agents())
    }

    /// Closes the panes of agents that have ended, as closing them by hand does, and says so in the
    /// footer.
    fn close_ended(&mut self, ended: Vec<PaneId>, window: &mut Window, cx: &mut Context<Self>) {
        let mut names: Vec<String> = ended
            .iter()
            .filter_map(|pane| match self.workspace.shown(*pane) {
                Shown::Agent(name) => Some(name.clone()),
                _ => None,
            })
            .collect();
        if names.is_empty() {
            return;
        }
        names.sort();
        names.dedup();
        let gone = ended
            .into_iter()
            .flat_map(|pane| self.workspace.close_pane(pane))
            .collect();
        self.close_quietly(gone, window, cx);
        self.sidebar.update(cx, |sidebar, cx| {
            sidebar.note(format!("{} ended", names.join(", ")), false, cx)
        });
    }

    /// The active pane takes the keyboard; while [`Self::on_local`] visits this Mac, the keyboard
    /// stays with the machine on show and this Mac's active pane takes it on switching back.
    fn focus_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.seats.visiting() {
            self.sync(cx);
            return;
        }
        self.tabs.scroll_to_item(self.workspace.active_tab);
        self.fill_chats(window, cx);
        self.follow_swarms(window, cx);
        // Over the panes, the Overview keeps the keyboard (P5-216).
        if let Some(focus) = self.overview_focus() {
            window.focus(&focus, cx);
            self.sync(cx);
            return;
        }
        let active = self.workspace.active_pane();
        if let Some(view) = self.panes.get(&active)
            && let Some(focus) = self.pane_focus(active, cx)
        {
            window.focus(&focus, cx);
            // The typing goes elsewhere than before: a lit name tag goes at once.
            if self.typing_to.moved(active, self.workspace.active_agent()) {
                view.update(cx, |view, _| view.tag_elsewhere());
            }
        }
        self.sync(cx);
    }

    fn focus_pane(&mut self, pane: PaneId, window: &mut Window, cx: &mut Context<Self>) {
        if self.workspace.active_pane() != pane {
            self.workspace.focus(pane);
            self.focus_active(window, cx);
        } else if !self.pane_focused(pane, window, cx)
            && let Some(focus) = self.pane_focus(pane, cx)
        {
            // The active pane clicked while the Browser has the keyboard (its header too): back
            // to the pane.
            window.focus(&focus, cx);
        }
    }

    fn on_sidebar(&mut self, event: &SidebarEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            SidebarEvent::Attach { name, metadata } => {
                self.show_agent(name, metadata.clone(), window, cx)
            }
            // A tab of its own, so a look at it leaves the panes as they were (P5-209).
            SidebarEvent::ShowHub { name, metadata } => {
                let placement = self.workspace.place_apart(name);
                self.show_at(name, metadata.clone(), placement, window, cx)
            }
            SidebarEvent::Swarm(id) => self.open_swarm(id, window, cx),
            SidebarEvent::PastSwarms => self.past_swarms(window, cx),
            SidebarEvent::CloseSwarm(id) => self.close_swarm(id, window, cx),
            SidebarEvent::NewAgent => self.open_new_agent(Place::Current, window, cx),
            SidebarEvent::NewAgentIn {
                workspace,
                start_in,
            } => self.open_new_agent_in(workspace.clone(), start_in.clone(), window, cx),
            SidebarEvent::Attention => self.toggle_inbox(window, cx),
            SidebarEvent::Actions => {
                let popup = match self.popup {
                    Some(Popup::Actions) => None,
                    _ => Some(Popup::Actions),
                };
                self.let_go(popup);
                self.popup = popup;
                cx.notify();
            }
            SidebarEvent::ToggleCollapse => self.toggle_sidebar(cx),
            SidebarEvent::Stop(name) => self.stop_agent(Some(name.clone()), window, cx),
            SidebarEvent::Pause(request) => self.pause_agents(request.clone(), window, cx),
            SidebarEvent::Alive(names) => {
                // Asked before the panes let go of agents this listing leaves out: a pane still
                // attaching then is not closed by it (its agent may have only just started).
                let ended = self.ended(cx);
                let names: Vec<&str> = names.iter().map(String::as_str).collect();
                for view in self.panes.values() {
                    view.update(cx, |v, _| v.disappeared(&names));
                }
                // Another machine's: a lost attach goes again, one that watched may type.
                if self.seats.here() != 0 {
                    let (agents, listed_at) = {
                        let sidebar = self.sidebar.read(cx);
                        (sidebar.agents(), sidebar.listed_at())
                    };
                    for view in self.panes.values() {
                        view.update(cx, |v, cx| v.listed(&agents, listed_at, cx));
                    }
                }
                self.sync_paused(cx);
                self.close_ended(ended, window, cx);
            }
            SidebarEvent::Machine(seat) => self.pick_machine(*seat, window, cx),
            SidebarEvent::ThisMac(only) => self.take_offer(*only, window, cx),
            SidebarEvent::MachineMenu {
                machine,
                ask: sidebar::MachineAsk::NewAgent,
            } => self.new_agent_on(machine, window, cx),
            SidebarEvent::MachineMenu { machine, ask } => self.machine_menu(machine, *ask, cx),
            SidebarEvent::ActivityFolded(folded) => {
                self.activity_folded = *folded;
                self.save_layout(cx);
            }
            SidebarEvent::Folds(folds) => {
                self.sidebar_folded = folds.clone();
                self.save_layout(cx);
            }
        }
    }

    /// The Kanban tab's asks: its folds saved with the layout; an agent's pane brought to the
    /// front as a click on its card in the sidebar does, and for its changes the right sidebar
    /// turned to Changes, which follows that pane.
    fn on_kanban(
        &mut self,
        _: &Entity<KanbanView>,
        event: &KanbanEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            KanbanEvent::Folded(folded) => {
                self.right.kanban_folded = folded.clone();
                self.save_layout(cx);
            }
            KanbanEvent::GoTo(name) => {
                let metadata = self.sidebar.read(cx).metadata(name);
                self.show_agent(name, metadata, window, cx);
            }
            KanbanEvent::Changes(name) => {
                let metadata = self.sidebar.read(cx).metadata(name);
                self.show_agent(name, metadata, window, cx);
                self.right.tab = RightTab::Changes;
                self.save_layout(cx);
                cx.notify();
            }
            // What the Kanban Loop says changed: the Inbox and the bell take it (P5-106).
            KanbanEvent::Look(folder) => self.open_look(folder, window, cx),
            KanbanEvent::Loop => {
                self.sync_inbox(window, cx);
                cx.notify();
            }
            KanbanEvent::Shown => self.board_shown(window, cx),
            KanbanEvent::Discuss(task) => self.discuss(task.clone(), window, cx),
            KanbanEvent::Swarm(id) => self.show_swarm(id, window, cx),
            KanbanEvent::NewTask { repo, private } => {
                self.open_new_task(repo.clone(), private.clone(), None, window, cx)
            }
            KanbanEvent::EditTask {
                repo,
                private,
                file,
                draft,
            } => {
                let edit = Some((file.clone(), *draft));
                self.open_new_task(repo.clone(), private.clone(), edit, window, cx);
            }
        }
    }

    /// The task dialog over the dimmed window: a new task, or the task file `edit` names (and
    /// whether it is a draft), offering the board's tasks to wait for; a private one's in its
    /// folder (P5-253). Once it has written, the board is read again.
    fn open_new_task(
        &mut self,
        repo: PathBuf,
        private: Option<PathBuf>,
        edit: Option<(String, bool)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (theme, mono) = (self.theme.clone(), mono_font(&self.template));
        let board = self.kanban.clone();
        let panel =
            cx.new(|cx| TaskDialog::new(repo, private, edit, board, theme, mono, window, cx));
        cx.subscribe_in(
            &panel,
            window,
            |this, _, event: &TaskDialogEvent, window, cx| {
                if *event == TaskDialogEvent::Written {
                    this.kanban.update(cx, |kanban, _| kanban.read_again());
                }
                this.close_popup(window, cx);
                if let TaskDialogEvent::Swarm(id) = event {
                    this.show_swarm(id, window, cx);
                }
            },
        )
        .detach();
        self.let_go(Some(Popup::NewTask));
        self.palette = None;
        self.chooser = Chooser::default();
        self.new_task = Some(panel);
        self.popup = Some(Popup::NewTask);
        cx.notify();
    }

    /// ⇧⌘N and the other ways to a new agent: the New Agent panel over the dimmed window, its
    /// field taking the keys. One closed earlier comes back with what was typed, and takes `place`
    /// unless that is the active pane; one open already only takes the keys back.
    pub fn open_new_agent(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        let seed = self.seed(cx);
        self.show_new_agent(seed, place, window, cx);
    }

    /// The New Agent panel from a workspace (P5-93): starting in `start_in` when it says, and the
    /// agent it starts joins the workspace.
    pub fn open_new_agent_in(
        &mut self,
        workspace: String,
        start_in: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let seed = Seed {
            workspace: Some(workspace),
            start_in,
            ..self.seed(cx)
        };
        self.show_new_agent(seed, Place::Current, window, cx);
    }

    fn show_new_agent(
        &mut self,
        seed: Seed,
        place: Place,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Another machine on show: the agent starts there, from its own slim dialog (P5-124).
        if let local_only::NewAgent::There(seat) = local_only::new_agent(self.seats.here()) {
            return self.open_remote_agent(seat, place, window, cx);
        }
        let view = match &self.new_agent {
            Some(view) => {
                view.update(cx, |view, cx| view.reopen(seed, place, cx));
                view.clone()
            }
            None => {
                let view = cx.new(|cx| NewAgentView::new(seed, place, cx));
                cx.subscribe_in(
                    &view,
                    window,
                    |this, _, event: &NewAgentEvent, window, cx| {
                        let open = this.popup == Some(Popup::NewAgent);
                        match event {
                            NewAgentEvent::Started {
                                started,
                                cwd,
                                place,
                                workspace,
                                first,
                            } => {
                                this.new_agent = None;
                                if open {
                                    this.popup = None;
                                }
                                // Started on this Mac, whichever machine is on show by now: it
                                // joins, opens and is noted in this Mac's, and the user keeps
                                // the machine and keyboard they have (P5-90 cross review 2).
                                this.on_local(|this| {
                                    if let Some(workspace) = workspace {
                                        this.sidebar
                                            .update(cx, |s, cx| s.join_started(workspace, cwd, cx));
                                    }
                                    this.open_started(started, cwd, *place, window, cx);
                                });
                                if let Some(first) = first {
                                    this.send_first(&started.name, first.clone(), cx);
                                }
                            }
                            NewAgentEvent::Close if open => this.close_popup(window, cx),
                            NewAgentEvent::Close => {}
                        }
                    },
                )
                .detach();
                self.new_agent = Some(view.clone());
                view
            }
        };
        self.let_go(Some(Popup::NewAgent));
        self.palette = None;
        self.chooser = Chooser::default();
        self.new_task = None;
        self.popup = Some(Popup::NewAgent);
        let focus = view.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        cx.notify();
    }

    /// New Agent with machine `seat` on show (P5-124): its slim dialog over the dimmed window,
    /// the directory taking the keys, once the machine answers; while it does not, the sidebar
    /// says why. One open already only takes the keys back, and one closed while it still starts
    /// an agent comes back as it is.
    fn open_remote_agent(
        &mut self,
        seat: usize,
        place: Place,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(link) = self.machines.link(seat).cloned() else {
            return;
        };
        let open = self.popup == Some(Popup::RemoteAgent);
        let view = match &self.remote_agent {
            Some(view)
                if view.read(cx).starting() || (open && view.read(cx).machine() == link.name) =>
            {
                view.clone()
            }
            _ => {
                if let (Some(words), _, _) = switcher_status(&link, Instant::now()) {
                    let note = format!("Can't start an agent on {} now: {words}", link.label());
                    self.sidebar
                        .update(cx, |sidebar, cx| sidebar.note(note, true, cx));
                    return;
                }
                let (theme, mono) = (self.theme.clone(), self.template.font_family.clone().into());
                let view = cx.new(|cx| RemoteAgentView::new(link, place, theme, mono, cx));
                cx.subscribe_in(&view, window, Self::on_remote_agent)
                    .detach();
                self.remote_agent = Some(view.clone());
                view
            }
        };
        self.let_go(Some(Popup::RemoteAgent));
        self.palette = None;
        self.chooser = Chooser::default();
        self.new_task = None;
        self.popup = Some(Popup::RemoteAgent);
        let focus = view.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        cx.notify();
    }

    /// What the dialog for another machine says: an agent started there opens among that
    /// machine's panes, as this Mac's New Agent would open it, whichever machine is on show by
    /// then, the keyboard staying where the user has it; closing lets the dialog go unless it is
    /// still starting one.
    fn on_remote_agent(
        &mut self,
        view: &Entity<RemoteAgentView>,
        event: &RemoteAgentEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ours = self.remote_agent.as_ref() == Some(view);
        let open = ours && self.popup == Some(Popup::RemoteAgent);
        match event {
            RemoteAgentEvent::Started {
                machine,
                started,
                cwd,
                place,
            } => {
                if open {
                    self.let_go(None);
                    self.popup = None;
                }
                if ours {
                    self.remote_agent = None;
                }
                // Hidden or removed meanwhile: it runs there, and shows once the machine does.
                if let Some(seat) = self.machines.seat_of(machine) {
                    self.on_seat(seat, |this| {
                        this.open_started(started, cwd, *place, window, cx)
                    });
                }
            }
            RemoteAgentEvent::Close => {
                if ours && !view.read(cx).starting() {
                    self.remote_agent = None;
                }
                if open {
                    self.close_popup(window, cx);
                }
            }
        }
    }

    /// The New Agent panel is starting an agent, open or closed.
    fn new_agent_busy(&self, cx: &gpui::App) -> bool {
        self.new_agent
            .as_ref()
            .is_some_and(|view| view.read(cx).busy())
    }

    /// What the New Agent panel starts from: the directories to offer and the active pane's.
    pub fn seed(&self, cx: &gpui::App) -> Seed {
        let sidebar = self.sidebar.read(cx);
        let active = self.workspace.active_pane();
        let project = match self.workspace.shown(active) {
            Shown::Agent(name) => sidebar.metadata(name).cwd,
            Shown::Shell => self.panes[&active].read(cx).cwd().map(str::to_owned),
            Shown::Swarm(id) => self.swarm(id).map(|swarm| swarm.cwd.clone()),
            Shown::Empty => None,
        }
        .unwrap_or_else(|| self.new_shell.cwd.clone());
        let mut projects = sidebar.projects();
        projects.push(self.new_shell.cwd.clone());
        projects.sort();
        projects.dedup();
        Seed {
            theme: self.theme.clone(),
            corral: self.template.corral.clone(),
            mono: self.template.font_family.clone().into(),
            projects,
            project,
            names: sidebar.agent_names(),
            workspace: None,
            start_in: None,
        }
    }

    /// An agent the New Agent panel started, opened where it said. A running shell in the
    /// active pane is kept, and a swarm's table: the agent gets a new tab instead.
    pub fn open_started(
        &mut self,
        started: &Started,
        cwd: &str,
        place: Place,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = started.name.clone();
        let shown = Shown::Agent(name.clone());
        let active = self.workspace.active_pane();
        let kept = self.panes[&active].read(cx).shell_live()
            || matches!(self.workspace.shown(active), Shown::Swarm(_));
        let pane = match place {
            Place::Current if !kept => {
                self.workspace.set_shown(active, shown);
                active
            }
            Place::Current | Place::Tab => self.workspace.new_tab(shown),
            Place::Split(direction) => self.workspace.split(direction, shown),
        };
        if !self.panes.contains_key(&pane) {
            let view = self.view(pane, Launch::Empty, window, cx);
            self.panes.insert(pane, view);
        }
        let metadata = AgentMetadata {
            cwd: Some(cwd.to_owned()),
            instance: started.instance.clone(),
        };
        self.attach(pane, &name, metadata, cx);
        self.sidebar.update(cx, |sidebar, cx| {
            sidebar.note(format!("Started {name}"), false, cx);
            sidebar.refresh();
        });
        self.focus_active(window, cx);
    }

    /// Sends a just-started agent its first message once it is idle, for a kind that takes none at
    /// start (amp, P5-98). When it can't go, the note says why and the message is on the clipboard.
    fn send_first(&mut self, name: &str, first: String, cx: &mut Context<Self>) {
        let corral = self.template.corral.clone();
        let name = name.to_owned();
        let task = cx.background_spawn({
            let (name, first) = (name.clone(), first.clone());
            async move { crate::new_agent::send_first(&corral, &name, &first) }
        });
        cx.spawn(async move |this, cx| {
            let Err(error) = task.await else { return };
            let _ = this.update(cx, |this, cx| {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(first));
                let text = format!(
                    "Couldn't send the first message to {name}: {error:#}. It is on the clipboard."
                );
                // The agent is this Mac's, whichever machine is on show.
                this.local_sidebar()
                    .clone()
                    .update(cx, |sidebar, cx| sidebar.note(text, true, cx));
            });
        })
        .detach();
    }

    /// Stops `name`, or else the active pane's agent, with `corral stop`, after asking.
    fn stop_agent(&mut self, name: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = name.or_else(|| self.workspace.active_agent().map(str::to_owned)) else {
            self.sidebar.update(cx, |sidebar, cx| {
                let text = "Stop acts on the agent in the active pane; open one first.";
                sidebar.note(text.into(), true, cx)
            });
            return;
        };
        if self.asking {
            return;
        }
        self.asking = true;
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("Stop {name}{}?", self.on_machine()),
            Some("corral stop ends the agent and its session. Panes showing it close."),
            &["Stop", "Cancel"],
            cx,
        );
        // What comes back is told and read again on that machine, whichever is on show by then.
        let sidebar = self.sidebar.clone();
        let client = self.client();
        cx.spawn_in(window, async move |this, cx| {
            let stop = matches!(answer.await, Ok(0));
            let _ = this.update(cx, |this, cx| {
                this.asking = false;
                if stop {
                    sidebar.update(cx, |sidebar, cx| {
                        sidebar.note(format!("Stopping {name}…"), false, cx)
                    });
                }
            });
            if !stop {
                return;
            }
            let target = name.clone();
            let result = cx
                .background_spawn(async move { new_agent::stop_with(&client, &target) })
                .await;
            let _ = this.update(cx, |_, cx| {
                sidebar.update(cx, |sidebar, cx| {
                    match result {
                        Ok(open) => sidebar.note(new_agent::stopped(&name, &open), false, cx),
                        Err(error) => sidebar.note(format!("{error:#}"), true, cx),
                    }
                    sidebar.refresh();
                })
            });
        })
        .detach();
    }

    /// Pauses or resumes the agents with corral in the background, first asking when the request
    /// says, and says in the footer how it went; the list is read again at once.
    fn pause_agents(
        &mut self,
        request: pause::Request,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let pause::Request { names, pause, ask } = request;
        if names.is_empty() || self.asking {
            return;
        }
        let answer = ask.map(|ask| {
            self.asking = true;
            // Only the machine on show: its agents are the ones listed (DESIGN §13 P5-90).
            let there = self
                .remote()
                .map(|link| format!("These agents run on {}; only they pause.", link.label()));
            let detail = there.as_deref();
            window.prompt(PromptLevel::Warning, &ask, detail, &["Pause", "Cancel"], cx)
        });
        // Each one's kind, for a refusal that its kind can't pause.
        let kinds: HashMap<String, String> = (self.sidebar.read(cx).agents().into_iter())
            .filter(|a| names.contains(&a.name))
            .filter_map(|a| Some((a.name, a.kind?)))
            .collect();
        // What comes back is told and read again on that machine, whichever is on show by then.
        let sidebar = self.sidebar.clone();
        let client = self.client();
        cx.spawn_in(window, async move |this, cx| {
            if let Some(answer) = answer {
                let go = matches!(answer.await, Ok(0));
                let _ = this.update(cx, |this, _| this.asking = false);
                if !go {
                    return;
                }
            }
            let _ = this.update(cx, |_, cx| {
                sidebar.update(cx, |sidebar, cx| {
                    sidebar.note(pause::doing(&names, pause), false, cx)
                })
            });
            let results = {
                let names = names.clone();
                cx.background_spawn(async move {
                    pause::run_with(&client, &names, pause, |name| kinds.get(name).cloned())
                })
                .await
            };
            let _ = this.update(cx, |_, cx| {
                sidebar.update(cx, |sidebar, cx| {
                    let (text, problem) = pause::summary(&results, pause);
                    sidebar.note(text, problem, cx);
                    sidebar.refresh();
                })
            });
        })
        .detach();
    }

    /// The menu's Pause or Resume for the active pane's agent; pausing one in a turn asks first.
    fn pause_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self.workspace.active_agent().map(str::to_owned) else {
            return;
        };
        let agents = self.sidebar.read(cx).agents();
        let agent = agents.iter().find(|a| a.name == name);
        let pause = !agent.is_some_and(|a| a.paused);
        let working = agent.is_some_and(|a| a.state.as_deref() == Some("working"));
        let names = vec![name];
        let ask = if pause && working {
            pause::question(&agents, &names)
        } else {
            None
        };
        self.pause_agents(pause::Request { names, pause, ask }, window, cx);
    }

    /// Over another machine's pane that only watches while another window there is attached
    /// (DESIGN §13 P5-90): a strip saying so, over the terminal.
    fn read_only_strip(&self, pane: PaneId, cx: &gpui::App) -> Option<Div> {
        let words = self.panes[&pane].read(cx).banner()?;
        let ui = UiFont::get(cx);
        let amber = self.fg(|t| t.agents_yellow);
        Some(
            div()
                .flex_shrink_0()
                .h(ui.px(22.0))
                .px(ui.px(10.0))
                .flex()
                .items_center()
                .bg(amber.opacity(0.1))
                .text_size(ui.px(11.5))
                .text_color(amber)
                .child(words),
        )
    }

    /// Over a paused agent's pane, a little below the middle: that it is paused, and Resume. The
    /// rest of the pane still takes the mouse, to select and scroll back.
    fn paused_overlay(&self, pane: PaneId, cx: &mut Context<Self>) -> Option<Div> {
        let view = self.panes[&pane].read(cx);
        if !view.paused() {
            return None;
        }
        let name = view.target()?.to_owned();
        let ui = UiFont::get(cx);
        let theme = &*self.theme;
        let on_resume = cx.listener(move |this, _: &ClickEvent, window, cx| {
            let request = pause::Request {
                names: vec![name.clone()],
                pause: false,
                ask: None,
            };
            this.pause_agents(request, window, cx)
        });
        let accent = self.fg(|t| t.agents_accent);
        let panel = popover::panel(theme, &ui)
            .id(("paused", pane as usize))
            .occlude()
            .flex_row()
            .items_center()
            .gap(ui.px(10.0))
            .pl(ui.px(12.0))
            .child(footer_icon::icon(
                Icon::Pause,
                self.fg(|t| t.agents_dim),
                ui.scale(1.0),
            ))
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Paused"))
            .child(
                div()
                    .id(("resume", pane as usize))
                    .h(ui.px(26.0))
                    .px(ui.px(12.0))
                    .flex()
                    .items_center()
                    .rounded(ui.px(6.0))
                    .bg(accent)
                    .text_color(hsla(theme.bg(|t| t.agents_bg), 1.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .hover(|style| style.opacity(0.9))
                    .child("Resume")
                    .on_click(on_resume),
            );
        Some(
            div()
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .items_center()
                .child(div().h(relative(PAUSED_AT)))
                .child(panel),
        )
    }

    /// The colours Settings chose, for the Settings and About windows: never faded.
    pub fn theme(&self) -> Rc<Theme> {
        self.chosen.clone()
    }

    /// While another application is in front (`away`), the window draws in its colours faded;
    /// with paddock in front again, as chosen (DESIGN §13 P5-162).
    fn fade(&mut self, away: bool, cx: &mut Context<Self>) {
        if away == self.theme.is_faded() {
            return;
        }
        let theme = if away {
            Rc::new(self.chosen.faded())
        } else {
            self.chosen.clone()
        };
        self.share_theme(theme, cx);
    }

    /// Draws in `theme` from now on, everything here that keeps colours told: every machine's
    /// sidebar and panes, the Browser and the panels open over the window. The Changes, Kanban
    /// and Cairn tabs take it with each frame.
    fn share_theme(&mut self, theme: Rc<Theme>, cx: &mut Context<Self>) {
        self.theme = theme.clone();
        let width = self.sidebar_width;
        for sidebar in self.sidebars() {
            let theme = theme.clone();
            sidebar.update(cx, |sidebar, cx| sidebar.restyle(theme, width, cx));
        }
        for view in self.all_panes() {
            let theme = theme.clone();
            view.update(cx, |view, cx| view.set_theme(theme, cx));
        }
        let browser = theme.clone();
        self.browser
            .update(cx, |view, cx| view.set_theme(browser, cx));
        if let Some(view) = &self.new_agent {
            let theme = theme.clone();
            view.update(cx, |view, cx| view.set_theme(theme, cx));
        }
        if let Some(view) = &self.remote_agent {
            let theme = theme.clone();
            view.update(cx, |view, cx| view.set_theme(theme, cx));
        }
        self.restyle_chats(cx);
        self.restyle_swarms(cx);
        if let Some(pet) = &self.pet {
            let light = theme.is_light();
            pet.update(cx, |pet, _| pet.set_light(light));
        }
        if let Some(view) = &self.look {
            let theme = theme.clone();
            view.update(cx, |view, cx| view.set_theme(theme, cx));
        }
        if let Some(view) = &self.new_task {
            view.update(cx, |view, cx| view.set_theme(theme, cx));
        }
        cx.notify();
    }

    /// Keep the menu up to date even when Settings covers the main window.
    fn update_menus(&mut self, cx: &gpui::App) {
        let (fold, by_name) = self.sidebar.read(cx).view_state();
        let state = (
            fold,
            by_name,
            self.collapsed,
            self.right.open,
            crate::voice_ui::muted(cx),
        );
        if self.menu_state != Some(state) {
            if self.menu_state.is_some_and(|old| old.4 != state.4)
                && let Some(palette) = &mut self.palette
            {
                palette.commands = search::commands(&menu::commands());
            }
            self.menu_state = Some(state);
            cx.set_menus(menu::menus(fold, by_name, self.collapsed, self.right.open));
        }
    }

    /// What Settings saved that takes effect at once: colours, sidebar width, the pet, voice, the
    /// interface font and the terminal font, which open terminals take up as if resized. The rest
    /// (refresh interval, corral command) waits for a restart.
    pub fn apply(&mut self, config: &Config, cx: &mut Context<Self>) {
        crate::voice_ui::apply(config, cx);
        crate::awake::apply(config, cx);
        crate::menubar_item::apply(config, cx);
        if windows::hidden(cx) && crate::menubar_item::state(cx).is_none() {
            cx.defer(windows::bring_back);
        }
        self.tell_menubar(cx);
        self.update_menus(cx);
        let ui = UiFont::from_config(config);
        if UiFont::get(cx) != ui {
            cx.set_global(ui);
            cx.refresh_windows();
        }
        let template = &self.template;
        if (
            &template.font_family,
            &template.fallbacks,
            template.font_size,
            template.line_height,
        ) != (
            &config.font,
            &config.font_fallbacks,
            config.font_size,
            config.line_height,
        ) {
            self.template.font_family = config.font.clone();
            self.template.fallbacks = config.font_fallbacks.clone();
            self.template.font_size = config.font_size;
            self.template.line_height = config.line_height;
            // Every machine's, on show or not.
            for view in self.all_panes() {
                view.update(cx, |view, cx| view.set_font(&self.template, cx));
            }
            let mono = mono_font(&self.template);
            for sidebar in self.sidebars() {
                let mono = mono.clone();
                sidebar.update(cx, |sidebar, cx| sidebar.set_mono(mono, cx));
            }
            self.restyle_chats(cx);
            self.restyle_swarms(cx);
        }
        if let Ok(theme) = Theme::from_config(config) {
            crate::corral_colors::sync(&theme, &self.template.corral, cx);
            let theme = Rc::new(theme);
            self.translucency = Translucency::of(config, &theme);
            self.sidebar_width = config.sidebar_width;
            self.chosen = theme;
            let shown = if self.theme.is_faded() {
                Rc::new(self.chosen.faded())
            } else {
                self.chosen.clone()
            };
            self.share_theme(shown, cx);
        }
        self.open_files_with = config.open_files_with.clone();
        self.swarms.limits = crate::swarm::Limits::of(config);
        let cursor = (config.blink_cursor, config.animate_cursor);
        if cursor != (self.template.blink_cursor, self.template.animate_cursor) {
            (self.template.blink_cursor, self.template.animate_cursor) = cursor;
            for view in self.all_panes() {
                view.update(cx, |view, cx| view.set_cursor(&self.template, cx));
            }
        }
        if config.smooth_scroll != self.template.smooth_scroll {
            self.template.smooth_scroll = config.smooth_scroll;
            for view in self.all_panes() {
                view.update(cx, |view, cx| view.set_smooth_scroll(&self.template, cx));
            }
        }
        if config.copy_on_select != self.template.copy_on_select {
            self.template.copy_on_select = config.copy_on_select;
            for view in self.all_panes() {
                view.update(cx, |view, _| view.set_copy_on_select(&self.template));
            }
        }
        if config.minimum_contrast != self.template.minimum_contrast {
            self.template.minimum_contrast = config.minimum_contrast;
            for view in self.all_panes() {
                view.update(cx, |view, cx| view.set_minimum_contrast(&self.template, cx));
            }
        }
        let pet = (config.mascot_enabled, config.mascot);
        if pet != self.pet_setting {
            self.pet_setting = pet;
            let light = self.theme.is_light();
            self.pet = pet.0.then(|| cx.new(|cx| PetView::new(pet.1, light, cx)));
        }
        // The New Agent panel follows too, open or closed.
        if let Some(view) = &self.new_agent {
            let theme = self.theme.clone();
            view.update(cx, |view, cx| view.restyle(theme, config, cx));
        }
        if let Some(view) = &self.remote_agent {
            let (theme, mono) = (self.theme.clone(), config.font.clone().into());
            view.update(cx, |view, cx| view.restyle(theme, mono, cx));
        }
        cx.notify();
    }

    /// A shell: in the active pane when it is empty, else in a new tab.
    fn new_shell(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.only_here(Only::NewShell, cx) {
            return;
        }
        let active = self.workspace.active_pane();
        if self.workspace.shown(active) == &Shown::Empty {
            // A fresh pane ID: a process left from a shell that once ran here keeps the old one.
            let pane = self.workspace.renew(active, Shown::Shell);
            let view = self
                .panes
                .remove(&active)
                .expect("the active pane has a view");
            self.panes.insert(pane, view.clone());
            let NewShell { program, cwd, .. } = &self.new_shell;
            let (program, cwd, env) = (program.clone(), cwd.clone(), self.identity(pane));
            view.update(cx, |v, cx| v.start_shell(program, cwd, env, cx));
        } else {
            let pane = self.workspace.new_tab(Shown::Shell);
            let view = self.view(pane, self.shell_from_active(cx), window, cx);
            self.panes.insert(pane, view);
        }
        self.focus_active(window, cx);
    }

    /// ⌘T and the `+`: the new tab panel, its field taking the keys; again, closed.
    fn toggle_new_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.popup == Some(Popup::NewTab) {
            self.close_popup(window, cx);
            return;
        }
        let colors = text_input::Colors {
            text: self.fg(|t| t.agents_text),
            placeholder: self.fg(|t| t.agents_dimmer),
            cursor: self.fg(|t| t.focus),
            selection: hsla(self.theme.fg(|t| t.focus), 0.3),
            faded: self.theme.is_faded(),
        };
        let input = cx.new(|cx| TextInput::new("", "Open in a new tab…", colors, cx));
        cx.subscribe(&input, |this, input, _: &Changed, cx| {
            let query = input.read(cx).text().to_owned();
            let rows = this.choices(&query, cx);
            this.chooser.index = first_choice(&query, &rows);
            cx.notify();
        })
        .detach();
        let focus = input.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        self.let_go(Some(Popup::NewTab));
        self.palette = None;
        self.chooser = Chooser {
            input: Some(input),
            ..Chooser::default()
        };
        self.popup = Some(Popup::NewTab);
        cx.notify();
    }

    /// The split buttons, ⌘D and the other sides' shortcuts: the split panel on the side asked
    /// for (see [`split_popup`]), hanging from the button asked from or the active pane's (see
    /// [`split_from`]).
    fn ask_split(&mut self, ask: SplitAsk, window: &mut Window, cx: &mut Context<Self>) {
        let popup = split_popup(self.popup, ask);
        if popup.is_none() {
            self.close_popup(window, cx);
            return;
        }
        let splitting = matches!(self.popup, Some(Popup::Split(_)));
        let header = header_shown(self.workspace.tab().panes().len());
        self.split_from = split_from(ask, splitting.then_some(self.split_from), header);
        if !splitting {
            // Another panel's field gives the keys back.
            if self.chooser.input.is_some() || self.palette.is_some() {
                self.focus_active(window, cx);
            }
            self.let_go(popup);
            self.palette = None;
            self.chooser = Chooser::default();
        }
        self.popup = popup;
        cx.notify();
    }

    /// What the open split panel hangs from: the title bar's icon once no pane has a header to
    /// hang it from.
    fn split_hanging(&self) -> Option<SplitFrom> {
        if !matches!(self.popup, Some(Popup::Split(_))) {
            return None;
        }
        Some(if header_shown(self.workspace.tab().panes().len()) {
            self.split_from
        } else {
            SplitFrom::Bar
        })
    }

    /// The text typed in the new tab panel's field; nothing for the split panel.
    fn chooser_query(&self, cx: &gpui::App) -> String {
        match &self.chooser.input {
            Some(input) => input.read(cx).text().to_owned(),
            None => String::new(),
        }
    }

    /// The open new tab or split panel's rows.
    fn chooser_rows(&self, cx: &gpui::App) -> Vec<Choice> {
        self.choices(&self.chooser_query(cx), cx)
    }

    /// The new tab and split panels' rows for `query`; another machine's offer no shells.
    fn choices(&self, query: &str, cx: &gpui::App) -> Vec<Choice> {
        let mut rows = choices(&self.sidebar.read(cx).agent_names(), query);
        if self.seats.here() != 0 {
            rows.retain(|row| !matches!(row, Choice::Shell | Choice::AgentShell));
        }
        rows
    }

    /// An empty layer over its parent that notes where the parent is drawn, for a panel to hang
    /// from; an open panel follows when it moves.
    fn spot(&self, spot: Spot) -> impl IntoElement {
        let spots = self.spots.clone();
        let open = matches!(
            self.popup,
            Some(Popup::NewTab | Popup::Split(_) | Popup::Attention | Popup::Overflow)
        );
        canvas(
            move |bounds, window, _| {
                let moved = spots.borrow_mut().insert(spot, bounds) != Some(bounds);
                if moved && open {
                    window.request_animation_frame();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    /// The tab after or before the active one, going round.
    fn cycle_tab(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.workspace.tabs.len();
        let index = if forward {
            (self.workspace.active_tab + 1) % count
        } else {
            (self.workspace.active_tab + count - 1) % count
        };
        self.select_tab(index, window, cx);
    }

    /// ⌘1…⌘8 go to that tab if there is one; ⌘9 to the last, as in other macOS apps.
    fn nth_tab(&mut self, n: usize, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.workspace.tabs.len();
        let index = if n == 9 { count - 1 } else { n - 1 };
        if index < count {
            self.select_tab(index, window, cx);
        }
    }

    /// An agent chosen in the sidebar: where it already is, else by the layout rules.
    fn show_agent(
        &mut self,
        name: &str,
        metadata: AgentMetadata,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let panes = &self.panes;
        let placement = self
            .workspace
            .place(name, |pane| panes[&pane].read(cx).shell_live());
        self.show_at(name, metadata, placement, window, cx);
    }

    /// Shows the agent where `placement` says, and puts the keyboard in its pane.
    fn show_at(
        &mut self,
        name: &str,
        metadata: AgentMetadata,
        placement: Placement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match placement {
            Placement::Existing { pane, .. } => {
                self.workspace.focus(pane);
                // Its attach may have ended since; open it again in the same place.
                if self.panes[&pane].read(cx).target() != Some(name) {
                    self.attach(pane, name, metadata, cx);
                }
            }
            Placement::Pane(pane) => {
                self.attach(pane, name, metadata, cx);
                self.workspace
                    .set_shown(pane, Shown::Agent(name.to_owned()));
            }
            Placement::NewTab => {
                let pane = self.workspace.new_tab(Shown::Agent(name.to_owned()));
                let view = self.view(pane, Launch::Empty, window, cx);
                self.panes.insert(pane, view);
                self.attach(pane, name, metadata, cx);
            }
        }
        self.focus_active(window, cx);
    }

    /// Attaches `pane` to `name`: a new attach is new content, so the pane's revision rises and
    /// `paddock ctl` requests and close confirmations about what it showed before end.
    fn attach(
        &mut self,
        pane: PaneId,
        name: &str,
        metadata: AgentMetadata,
        cx: &mut Context<Self>,
    ) {
        self.workspace.touch(pane);
        let paused = self.sidebar.read(cx).paused(name);
        let name = name.to_owned();
        self.panes[&pane].update(cx, |v, cx| {
            v.attach(name, metadata, cx);
            v.set_paused(paused, cx);
        });
    }

    /// Tells each pane whether its agent is paused, as corral last said: a paused one takes no
    /// input and offers Resume.
    fn sync_paused(&mut self, cx: &mut Context<Self>) {
        let sidebar = self.sidebar.read(cx);
        let changes: Vec<(Entity<TerminalView>, bool)> = self
            .panes
            .values()
            .filter_map(|view| {
                let pane = view.read(cx);
                let paused = pane.target().is_some_and(|name| sidebar.paused(name));
                (paused != pane.paused()).then(|| (view.clone(), paused))
            })
            .collect();
        if changes.is_empty() {
            return;
        }
        for (view, paused) in changes {
            view.update(cx, |v, cx| v.set_paused(paused, cx));
        }
        cx.notify();
    }

    /// A choice from the new tab or split panel. An agent already open elsewhere moves here.
    fn choose(&mut self, choice: Choice, window: &mut Window, cx: &mut Context<Self>) {
        if choice == Choice::AgentShell && !crate::agent_shell::supported(&self.new_shell.program) {
            return;
        }
        if matches!(choice, Choice::Shell | Choice::AgentShell)
            && self.only_here(Only::NewShell, cx)
        {
            return;
        }
        let direction = match self.popup {
            Some(Popup::NewTab) => None,
            Some(Popup::Split(direction)) => Some(direction),
            Some(
                Popup::Attention
                | Popup::Palette
                | Popup::Actions
                | Popup::NewTask
                | Popup::Overflow
                | Popup::NewAgent
                | Popup::RemoteAgent
                | Popup::NewSwarm
                | Popup::PastSwarms
                | Popup::SendSwarm
                | Popup::Send
                | Popup::Overview
                | Popup::Look,
            )
            | None => {
                return;
            }
        };
        self.let_go(None);
        self.popup = None;
        self.chooser = Chooser::default();
        let (shown, launch) = match &choice {
            Choice::Shell => (Shown::Shell, self.shell_from_active(cx)),
            Choice::AgentShell => (
                Shown::Shell,
                Launch::Shell {
                    program: self.new_shell.program.clone(),
                    cwd: self.shell_cwd(cx),
                    env: Vec::new(),
                    agent_shell: true,
                },
            ),
            Choice::Agent(name) => (Shown::Agent(name.clone()), Launch::Empty),
            Choice::NewAgent => {
                let place = direction.map_or(Place::Tab, Place::Split);
                self.open_new_agent(place, window, cx);
                return;
            }
        };
        if let Choice::Agent(name) = &choice
            && let Some(old) = self.workspace.find(name)
        {
            self.panes[&old].update(cx, |v, cx| v.close(cx));
            self.workspace.set_shown(old, Shown::Empty);
        }
        let pane = match direction {
            None => self.workspace.new_tab(shown),
            Some(direction) => self.workspace.split(direction, shown),
        };
        let view = self.view(pane, launch, window, cx);
        self.panes.insert(pane, view);
        if let Choice::Agent(name) = &choice {
            let metadata = self.sidebar.read(cx).metadata(name);
            self.attach(pane, name, metadata, cx);
        }
        self.focus_active(window, cx);
    }

    fn close(&mut self, gone: Vec<PaneId>, window: &mut Window, cx: &mut Context<Self>) {
        for pane in gone {
            if let Some(view) = self.panes.remove(&pane) {
                view.update(cx, |v, cx| v.close(cx));
            }
        }
        self.fill(window, cx);
        self.focus_active(window, cx);
    }

    fn close_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pane = self.workspace.active_pane();
        self.request_close(Closing::Pane(pane), window, cx);
    }

    fn close_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.workspace.tabs.get(index) {
            let pane = tab.active;
            self.request_close(Closing::Tab(pane), window, cx);
        }
    }

    /// The panes `closing` would close, as the layout is now.
    fn closing_panes(&self, closing: Closing) -> Vec<PaneId> {
        let (Closing::Pane(pane) | Closing::Tab(pane)) = closing;
        let Some(tab) = self
            .workspace
            .tabs
            .iter()
            .find(|t| t.panes().contains(&pane))
        else {
            return Vec::new();
        };
        match closing {
            Closing::Pane(_) => vec![pane],
            Closing::Tab(_) => tab.panes(),
        }
    }

    /// What to ask before closing `panes`: `None` when no shell among them runs anything; one at
    /// its prompt, or still starting, closes without asking.
    fn question(&self, panes: &[PaneId], quit: bool, cx: &Context<Self>) -> Option<Question> {
        let shells: Vec<String> = panes
            .iter()
            .filter_map(|pane| {
                let programs = self.panes[pane].read(cx).shell_programs();
                (!programs.is_empty()).then(|| shell_line(&self.title(*pane, cx), &programs))
            })
            .collect();
        let agents = panes
            .iter()
            .filter(|pane| matches!(self.workspace.shown(**pane), Shown::Agent(_)))
            .count();
        close_question(&shells, agents, quit)
    }

    /// Closes at once, or after End Shells when something runs in the shells that would end. A
    /// pane gone meanwhile is simply not closed.
    fn request_close(&mut self, closing: Closing, window: &mut Window, cx: &mut Context<Self>) {
        let panes = self.closing_panes(closing);
        let Some(question) = self.question(&panes, false, cx) else {
            self.finish_close(closing, window, cx);
            return;
        };
        if self.asking {
            return;
        }
        self.asking = true;
        let answer = question.ask(window, cx);
        cx.spawn_in(window, async move |this, cx| {
            let end = answer.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.asking = false;
                if end {
                    this.finish_close(closing, window, cx);
                }
            });
        })
        .detach();
    }

    fn finish_close(&mut self, closing: Closing, window: &mut Window, cx: &mut Context<Self>) {
        let gone = match closing {
            Closing::Pane(pane) => self.workspace.close_pane(pane),
            Closing::Tab(pane) => {
                match self
                    .workspace
                    .tabs
                    .iter()
                    .position(|t| t.panes().contains(&pane))
                {
                    Some(index) => self.workspace.close_tab(index),
                    None => Vec::new(),
                }
            }
        };
        self.close(gone, window, cx);
    }

    /// Every live PTY, including tabs and machines that are not on show.
    pub fn take_sessions_for_quit(&self, cx: &mut Context<Self>) -> Vec<crate::pty::Session> {
        self.panes
            .values()
            .chain(
                (0..self.seats.len())
                    .filter_map(|seat| self.seats.parked(seat))
                    .flat_map(|seat| seat.panes.values()),
            )
            .flat_map(|pane| pane.update(cx, |view, _| view.take_sessions_for_quit()))
            .collect()
    }

    /// Whether paddock may quit: yes when nothing runs in the shells, else as answered.
    pub fn confirm_quit(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Task<bool> {
        // This Mac's shells, whichever machine is on show: another machine has none.
        let question = self.on_local(|this| {
            let panes: Vec<PaneId> = this
                .workspace
                .tabs
                .iter()
                .flat_map(|tab| tab.panes())
                .collect();
            this.question(&panes, true, cx)
        });
        let Some(question) = question else {
            return Task::ready(true);
        };
        if self.asking {
            return Task::ready(false);
        }
        self.asking = true;
        let front = windows::bring_forward(window, cx);
        cx.spawn_in(window, async move |this, cx| {
            front.await;
            let quit = match cx.update(|window, cx| question.ask(window, cx)) {
                Ok(answer) => answer.await,
                Err(_) => false,
            };
            let _ = this.update(cx, |this, _| this.asking = false);
            quit
        })
    }

    /// ⌘+ and ⌘- (`by` 1 and -1), ⌘0 (0): every terminal pane's font a step larger or smaller, or
    /// back to Settings' size; the step and its limits are the terminal's (`view::zoom`).
    fn zoom_font(&mut self, by: i32, cx: &mut Context<Self>) {
        let steps = match by {
            0 => 0,
            by => zoom::step(self.template.font_size, self.template.zoom, by),
        };
        if steps == self.template.zoom {
            return;
        }
        self.template.zoom = steps;
        for view in self.all_panes() {
            view.update(cx, |view, cx| view.set_font(&self.template, cx));
        }
    }

    fn toggle_zoom(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.workspace.toggle_zoom();
        self.focus_active(window, cx);
    }

    /// The mouse came onto a tab or left it: its × fades in or out from where it is.
    fn hover_tab(&mut self, index: usize, hovered: bool, cx: &mut Context<Self>) {
        let now = Instant::now();
        // Started as long ago as the fade would have taken to get this far.
        let from = |this: &Self, tab: usize, rising: bool| {
            let part = this.close_shown(tab, now) / CLOSE_SHOWN;
            let part = if rising { part } else { 1.0 - part };
            now.checked_sub(FADE.mul_f32(part)).unwrap_or(now)
        };
        if hovered {
            if let Some((other, _)) = self.tab_hover
                && other != index
            {
                self.tab_left = Some((other, from(self, other, false)));
            }
            self.tab_hover = Some((index, from(self, index, true)));
        } else if self.tab_hover.is_some_and(|(tab, _)| tab == index) {
            self.tab_left = Some((index, from(self, index, false)));
            self.tab_hover = None;
        }
        cx.notify();
    }

    /// How far a tab's × has faded in at `now`.
    fn close_shown(&self, index: usize, now: Instant) -> f32 {
        let part = |since: Instant| {
            (now.saturating_duration_since(since).as_secs_f32() / FADE.as_secs_f32()).min(1.0)
        };
        match (self.tab_hover, self.tab_left) {
            (Some((tab, since)), _) if tab == index => CLOSE_SHOWN * part(since),
            (_, Some((tab, since))) if tab == index => CLOSE_SHOWN * (1.0 - part(since)),
            _ => 0.0,
        }
    }

    /// A tab's × is still fading: draw again next frame.
    fn fading(&self) -> bool {
        let now = Instant::now();
        [self.tab_hover, self.tab_left]
            .into_iter()
            .flatten()
            .any(|(_, since)| now.saturating_duration_since(since) < FADE)
    }

    fn select_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.workspace.select_tab(index);
        self.focus_active(window, cx);
    }

    /// `Role · name` for an agent (`Agent` without a role label), `shell · <cwd>` for a shell,
    /// `Viewer` for an empty pane, as Saddle titles its panes.
    fn title(&self, pane: PaneId, cx: &Context<Self>) -> String {
        match self.workspace.shown(pane) {
            Shown::Agent(name) => {
                let role = match self.sidebar.read(cx).role(name) {
                    Some(Role::Controller) => "Controller",
                    Some(Role::Regular) => "Regular",
                    Some(Role::Implementer) => "Implementer",
                    Some(Role::Reviewer) => "Reviewer",
                    None => "Agent",
                };
                format!("{role} · {name}")
            }
            Shown::Shell => self.panes[&pane].read(cx).subject().to_owned(),
            Shown::Swarm(id) => format!("Swarm · {id}"),
            Shown::Empty => "Viewer".into(),
        }
    }

    /// What a pane shows, for its tab and its header.
    fn subject(&self, pane: PaneId, cx: &Context<Self>) -> Subject {
        match self.workspace.shown(pane) {
            Shown::Agent(name) => Subject::Agent(name.clone()),
            Shown::Shell => {
                let view = self.panes[&pane].read(cx);
                match view.cwd() {
                    Some(cwd) => Subject::Shell {
                        program: self.new_shell.program.clone(),
                        cwd: cwd.to_owned(),
                    },
                    None => Subject::Command(view.subject().to_owned()),
                }
            }
            Shown::Swarm(id) => self.swarm_subject(id),
            Shown::Empty => Subject::Empty,
        }
    }

    /// Whose changes the Changes tab shows: the focused pane's name and dot, and its directory: an
    /// agent's as it was attached with (else as listed), a shell's as it opened in.
    fn follow(&self, agents: &[Agent], now: f64, cx: &Context<Self>) -> Option<Follow> {
        let pane = self.workspace.active_pane();
        if matches!(self.workspace.shown(pane), Shown::Empty) {
            return None;
        }
        let subject = self.subject(pane, cx);
        let cwd = match &subject {
            Subject::Agent(name) => self
                .panes
                .get(&pane)
                .and_then(|view| view.read(cx).agent_metadata().cwd)
                .or_else(|| self.sidebar.read(cx).metadata(name).cwd),
            Subject::Shell { cwd, .. } => Some(cwd.clone()),
            Subject::Swarm { cwd, .. } => cwd.clone(),
            Subject::Command(_) | Subject::Empty => None,
        };
        let ((group, name), _) = pane_name(&subject, None, None, &self.workspace.agents());
        Some(Follow {
            group,
            name,
            dot: self.dot(pane, agents, now),
            cwd,
        })
    }

    /// Changes, Kanban and Cairn while another machine is on show: they read this Mac only
    /// (DESIGN §13 P5-90). A card in the middle says so (P5-122): the tab's icon in the machine's
    /// colour, `<tab> reads This Mac`, why, and `Show This Mac`, which switches to it.
    fn reads_here(&self, tab: RightTab, ui: &UiFont, cx: &mut Context<Self>) -> Div {
        let machine = self.remote().map(|link| link.label()).unwrap_or_default();
        let who = match self.workspace.active_agent() {
            Some(name) => format!("{name} runs on {machine}."),
            None => format!("Agents here run on {machine}."),
        };
        let icon = match tab {
            RightTab::Changes => Icon::Changes,
            RightTab::Kanban => Icon::Kanban,
            RightTab::Cairn => Icon::Cairn,
            RightTab::Browser => Icon::Browser,
        };
        let (text, accent, ink) = (
            self.fg(|t| t.agents_text),
            self.fg(|t| t.agents_accent),
            self.machine_ink(),
        );
        let show = div()
            .id("show-this-mac")
            .flex()
            .items_center()
            .h(ui.px(26.0))
            .px(ui.px(12.0))
            .rounded(ui.px(7.0))
            .bg(accent.opacity(0.14))
            .border_1()
            .border_color(accent.opacity(0.4))
            .text_color(accent)
            .font_weight(FontWeight::SEMIBOLD)
            .cursor_pointer()
            .hover(move |style| style.bg(accent.opacity(0.22)))
            .child("Show This Mac")
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                this.switch(local_only::THIS_MAC, window, cx)
            }));
        div()
            .size_full()
            .flex()
            .items_center()
            .p(ui.px(16.0))
            // As wide as the sidebar is, however narrow, its words wrapping (10-17).
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(ui.px(8.0))
                    .px(ui.px(12.0))
                    .py(ui.px(20.0))
                    .rounded(ui.px(12.0))
                    .bg(text.opacity(0.035))
                    .border_1()
                    .border_dashed()
                    .border_color(text.opacity(0.12))
                    .text_center()
                    .text_size(ui.px(12.0))
                    .line_height(relative(1.5))
                    .child(
                        div()
                            .size(ui.px(34.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(ui.px(9.0))
                            .bg(ink.opacity(0.12))
                            .child(footer_icon::icon(
                                icon,
                                ink,
                                ui.scale(20.5 / footer_icon::SIZE),
                            )),
                    )
                    .child(
                        div()
                            .w_full()
                            .text_size(ui.px(13.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(text)
                            .child(format!("{} reads This Mac", tab.label())),
                    )
                    .child(div().w_full().text_color(self.fg(|t| t.agents_dim)).child(format!(
                        "{who} Changes, Kanban and Cairn read only this Mac's repositories for now."
                    )))
                    .child(show),
            )
    }

    /// The open shells' directories, sorted and without repeats: with the agents', the
    /// repositories open now in the Kanban tab's menu (P5-85).
    fn shell_dirs(&self, cx: &Context<Self>) -> Vec<String> {
        let mut dirs: Vec<String> = self
            .panes
            .iter()
            .filter(|(pane, _)| matches!(self.workspace.shown(**pane), Shown::Shell))
            .filter_map(|(_, view)| view.read(cx).cwd().map(str::to_owned))
            .collect();
        dirs.sort();
        dirs.dedup();
        dirs
    }

    /// A pane's status dot: an agent's status colour as the sidebar shows it, a neutral one for
    /// a shell, a faint one for an empty pane or an agent no longer listed.
    fn dot(&self, pane: PaneId, agents: &[Agent], now: f64) -> Hsla {
        self.fg(self.dot_pick(pane, agents, now))
    }

    /// The icon a pane shows in a mark: the icon of an agent's kind, or a terminal for a shell, as
    /// big as `size` has it; `None` where there is no icon, for an empty pane.
    fn pane_icon(
        &self,
        pane: PaneId,
        agents: &[Agent],
        size: Badge,
        ui: &UiFont,
    ) -> Option<AnyElement> {
        match self.workspace.shown(pane) {
            Shown::Agent(name) => agents
                .iter()
                .find(|a| &a.name == name)
                .and_then(|a| self.kind_icon(a.kind.as_deref()?, size, ui)),
            Shown::Shell => Some(
                footer_icon::icon(
                    Icon::NewShell,
                    self.fg(|t| t.muted),
                    ui.scale(size.icon / footer_icon::SIZE),
                )
                .into_any_element(),
            ),
            Shown::Swarm(_) => Some(
                footer_icon::icon(
                    Icon::Swarm,
                    self.fg(|t| t.muted),
                    ui.scale(size.icon / footer_icon::SIZE),
                )
                .into_any_element(),
            ),
            Shown::Empty => None,
        }
    }

    /// A pane's mark in its header: the icon of an agent's kind, or a terminal for a shell, with
    /// the status dot on its lower right corner, ringed in `ground` (`hovered` while the group is
    /// hovered) to stand off the icon, both as big as `size` has them; the dot alone where there is
    /// no icon.
    #[allow(clippy::too_many_arguments)]
    fn badge(
        &self,
        pane: PaneId,
        agents: &[Agent],
        now: f64,
        ground: Hsla,
        hovered: Option<(SharedString, Hsla)>,
        size: Badge,
        ui: &UiFont,
    ) -> AnyElement {
        let dot = self.dot(pane, agents, now);
        match self.pane_icon(pane, agents, size, ui) {
            Some(icon) => self.dotted(icon, (dot, false), ground, hovered, size, ui),
            None => plain_dot(dot, ui),
        }
    }

    /// A tab's mark (P5-172): the pane's icon whole, in the box the corner dot once needed either
    /// side of it, or the bare dot an empty pane has in its place. The status dot is no longer on
    /// the icon but after the title (see [`Self::tab_status_dot`]).
    fn tab_badge(&self, pane: PaneId, agents: &[Agent], now: f64, ui: &UiFont) -> AnyElement {
        match self.pane_icon(pane, agents, TAB_BADGE, ui) {
            Some(icon) => div()
                .relative()
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .size(ui.px(TAB_BADGE.icon + 2.0))
                .child(icon)
                .into_any_element(),
            None => plain_dot(self.dot(pane, agents, now), ui),
        }
    }

    /// An agent's mark in a list's row: the icon of its `kind` with the status dot on the corner,
    /// as [`Self::badge`] draws it; the dot alone for an agent of no known kind.
    fn agent_mark(
        &self,
        kind: Option<&str>,
        dot: Hsla,
        ground: Hsla,
        hovered: Option<(SharedString, Hsla)>,
        ui: &UiFont,
    ) -> AnyElement {
        match kind.and_then(|kind| self.kind_icon(kind, BADGE, ui)) {
            Some(icon) => self.dotted(icon, (dot, false), ground, hovered, BADGE, ui),
            None => plain_dot(dot, ui),
        }
    }

    /// The icon of an agent's `kind`, as big as `size` has it: a silhouette in the kind's colour,
    /// an original in its own; `None` for a kind without one.
    fn kind_icon(&self, kind: &str, size: Badge, ui: &UiFont) -> Option<AnyElement> {
        let icon = kind_icon::of(kind)?;
        let color = self.fg(card::brand(kind).color).opacity(0.85);
        Some(icon.render(ui.px(size.icon), color))
    }

    /// A split tab's mark: a card for each of `panes`, stacked, the front one's first (see
    /// `tab_stack`). P5-172 took the status dot off the front card: the tab shows it after its
    /// title, as every other does.
    fn stack(&self, panes: &[PaneId], agents: &[Agent], ui: &UiFont) -> Div {
        let faces: Vec<Face> = panes
            .iter()
            .map(|&pane| match self.workspace.shown(pane) {
                Shown::Agent(name) => {
                    let kind = agents
                        .iter()
                        .find(|a| &a.name == name)
                        .and_then(|a| a.kind.as_deref())
                        .unwrap_or_default();
                    Face::of_kind(&self.theme, kind)
                }
                Shown::Shell => Face::Shell,
                Shown::Swarm(_) => Face::Swarm,
                Shown::Empty => Face::Blank(self.fg(|t| t.agents_faint)),
            })
            .collect();
        tab_stack::stack(&faces, Inks::of(&self.theme), ui.scale(TAB_STACK))
    }

    /// `icon` with the status dot `(colour, breathing)` on its lower right corner, ringed in
    /// `ground` (`hovered` while the group is hovered) to stand off the icon, both as big
    /// as `size` has them.
    fn dotted(
        &self,
        icon: AnyElement,
        dot: (Hsla, bool),
        ground: Hsla,
        hovered: Option<(SharedString, Hsla)>,
        size: Badge,
        ui: &UiFont,
    ) -> AnyElement {
        div()
            .relative()
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .size(ui.px(size.icon + 2.0))
            .child(icon)
            .child(self.corner_dot(dot, (2.0, 1.0), ground, hovered, size.dot, ui))
            .into_any_element()
    }

    /// The status dot `(colour, breathing)` for the lower right corner of what holds it, this far
    /// past its `(right, bottom)` edges, ringed in `ground` (`hovered` while the group is
    /// hovered) to stand off it, `size` points across inside the ring.
    fn corner_dot(
        &self,
        (dot, breathing): (Hsla, bool),
        (right, bottom): (f32, f32),
        ground: Hsla,
        hovered: Option<(SharedString, Hsla)>,
        size: f32,
        ui: &UiFont,
    ) -> AnyElement {
        let ring = 2.0;
        let mark = div()
            .absolute()
            .right(px(-(ui.scale(right) + ring)))
            .bottom(px(-(ui.scale(bottom) + ring)))
            .size(px(ui.scale(size) + 2.0 * ring))
            .rounded_full()
            .border_2()
            .border_color(ground)
            .bg(dot);
        let mark = match hovered {
            Some((group, color)) => mark.group_hover(group, move |style| style.border_color(color)),
            None => mark,
        };
        if breathing {
            let reach = ui.scale(3.0);
            mark.with_animation(
                "breath",
                Animation::new(Duration::from_millis(1600))
                    .repeat_synced()
                    .with_max_fps(30.0),
                move |mark, delta| {
                    let out = ease_in_out(if delta < 0.5 {
                        delta * 2.0
                    } else {
                        (1.0 - delta) * 2.0
                    });
                    mark.shadow(vec![BoxShadow {
                        color: dot.opacity(0.55 * (1.0 - out)),
                        offset: point(px(0.0), px(0.0)),
                        blur_radius: px(0.0),
                        spread_radius: px(reach * out),
                        inset: false,
                    }])
                },
            )
            .into_any_element()
        } else {
            mark.into_any_element()
        }
    }

    fn fg(&self, pick: Pick) -> Hsla {
        hsla(self.theme.fg(pick), 1.0)
    }

    /// The colour another machine is marked in, from the theme (see [`machine_ink`]).
    fn machine_ink(&self) -> Hsla {
        machine_ink(
            self.fg(|t| t.agents_accent),
            self.fg(|t| t.agents_blue),
            self.fg(|t| t.agents_purple),
        )
    }

    /// The machine `pane`'s header and name tag mark (see [`machine_mark`]).
    fn pane_machine(&self, pane: PaneId) -> Option<String> {
        let label = self.remote().map(|link| link.label());
        machine_mark(label.as_deref(), self.workspace.shown(pane)).map(str::to_owned)
    }

    /// A card on the frame, the right sidebar's: the terminal's ground, rounded, with a faint rim.
    fn card(&self) -> Div {
        div()
            .rounded(px(CARD_RADIUS))
            .bg(hsla(self.theme.terminal().background, 1.0))
            .border_1()
            .border_color(self.fg(|t| t.agents_text).opacity(RIM))
    }

    /// A pane's panel on the frame: the terminal's ground, rounded, with room for its rim, which
    /// [`Self::panel_rim`] draws over it, left open where the active tab joins it (P5-165).
    fn panel(&self) -> Div {
        div()
            .rounded(px(PANEL_RADIUS))
            .bg(hsla(self.theme.terminal().background, 1.0))
            .border_1()
            .border_color(gpui::transparent_black())
    }

    fn highlight(&self) -> Hsla {
        hsla(self.theme.bg(|t| t.agent_selected), 1.0)
    }

    /// The title bar's buttons lit and hovered: over the system's material a tint of the text that
    /// lets it through, as the sidebar's own buttons there (P5-95); else [`Self::highlight`].
    fn bar_ground(&self) -> Hsla {
        if self.frosted() {
            self.fg(|t| t.agents_text).opacity(self.theme.frost().lit)
        } else {
            self.highlight()
        }
    }

    /// A colour of the title bar's: over the system's material the quiet text stepped up, as the
    /// sidebar's there (P5-19c, P5-95).
    fn bar_fg(&self, pick: Pick) -> Hsla {
        if self.frosted() {
            hsla(self.theme.frosted().fg(pick), 1.0)
        } else {
            self.fg(pick)
        }
    }

    /// The system's sidebar material shows under the window: it is there, and not in full screen.
    fn frosted(&self) -> bool {
        self.frost.is_some() && !self.full_screen
    }

    /// What lies under everything in a window `window` big, by the sidebar's `column` (see
    /// [`under`]). While it folds, the sidebar's layer fades over the whole frame (P5-192).
    fn ground(&self, column: Bounds<Pixels>, frosted: bool, window: Size<Pixels>) -> Div {
        let sidebar = hsla(self.theme.bg(|t| t.agents_bg), 1.0);
        let frame = hsla(self.theme.frame(), 1.0);
        let (wash, shade) = (
            sidebar.opacity(self.translucency.sidebar),
            frame.opacity(self.translucency.frame),
        );
        let fold = self.sidebar_fold().0;
        let layers = if fold > 0.0 && fold < 1.0 {
            let (sidebar, frame) = if frosted {
                (Under::Wash, Under::Shade)
            } else {
                (Under::Sidebar, Under::Frame)
            };
            vec![
                (frame, Bounds::new(point(px(0.0), px(0.0)), window)),
                (sidebar, column),
            ]
        } else {
            under(column, frosted, window)
        };
        div()
            .absolute()
            .inset_0()
            .children(layers.into_iter().map(|(layer, bounds)| {
                div()
                    .absolute()
                    .left(bounds.left())
                    .top(bounds.top())
                    .w(bounds.size.width)
                    .h(bounds.size.height)
                    .bg(match layer {
                        Under::Sidebar => sidebar,
                        Under::Wash => wash,
                        Under::Frame => frame,
                        Under::Shade => shade,
                    })
                    .opacity(if matches!(layer, Under::Sidebar | Under::Wash) {
                        1.0 - fold
                    } else {
                        1.0
                    })
            }))
    }

    /// How a Settings slider shows the ground while dragged; written, it comes back by [`apply`].
    ///
    /// [`apply`]: Self::apply
    pub fn preview_translucency(&mut self, translucency: Translucency, cx: &mut Context<Self>) {
        if self.translucency != translucency {
            self.translucency = translucency;
            cx.notify();
        }
    }

    /// Shows the material under the window GPUI is drawing now, or takes it away; taking it away
    /// waits for the next frame, once this one is drawn (see [`Frost::fit`]). Its look follows the
    /// theme: dark under a dark sidebar; its tint is as strong as [`Translucency::material`].
    fn fit_frost(&mut self, shown: bool, window: &mut Window, cx: &mut Context<Self>) {
        let dark = hsla(self.theme.bg(|t| t.agents_bg), 1.0).l < 0.5;
        let Some(frost) = &mut self.frost else { return };
        frost.set_dark(dark);
        frost.set_tint(self.translucency.material);
        if frost.fit(shown) {
            cx.on_next_frame(window, |this, _, _| {
                if let Some(frost) = &mut this.frost {
                    frost.settle();
                }
            });
        }
    }

    /// The popup open over the window, `hidden` the tabs the `+N` menu lists; one that dims the
    /// window drawn `rise` points below its place within the dimming (P5-148a).
    fn dialog(
        &mut self,
        hidden: &[usize],
        rise: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        match self.popup? {
            Popup::Actions => Some(self.actions_menu(cx).into_any_element()),
            Popup::Overflow => Some(self.overflow_menu(hidden, window, cx).into_any_element()),
            Popup::Attention => self
                .inbox_panel(window, cx)
                .map(IntoElement::into_any_element),
            Popup::Palette => self.palette.as_ref().map(|palette| {
                self.palette_panel(palette, rise, window, cx)
                    .into_any_element()
            }),
            Popup::NewTask => self.new_task.clone().map(|view| {
                view.update(cx, |view, _| view.set_rise(rise));
                view.into_any_element()
            }),
            Popup::Look => self.look.clone().map(|view| {
                view.update(cx, |view, _| view.set_rise(rise));
                view.into_any_element()
            }),
            Popup::NewAgent => self.new_agent.clone().map(|view| {
                view.update(cx, |view, _| view.set_rise(rise));
                view.into_any_element()
            }),
            Popup::RemoteAgent => self.remote_agent.clone().map(|view| {
                view.update(cx, |view, _| view.set_rise(rise));
                view.into_any_element()
            }),
            Popup::NewSwarm => self.swarm_dialog().cloned().map(|view| {
                view.update(cx, |view, _| view.set_rise(rise));
                view.into_any_element()
            }),
            Popup::PastSwarms => self.swarms.past.clone().map(|view| {
                // Where the command palette is.
                let ui = UiFont::get(cx);
                let top = title_bar_height(&ui, self.pet.is_some()) + ui.scale(44.0);
                view.update(cx, |view, _| view.set_top(top + rise));
                view.into_any_element()
            }),
            Popup::SendSwarm => self.swarms.send.clone().map(IntoElement::into_any_element),
            Popup::Send => self
                .send_panel(window, cx)
                .map(IntoElement::into_any_element),
            Popup::Overview => self
                .overview_panel(window, cx)
                .map(IntoElement::into_any_element),
            popup => Some(self.chooser_panel(popup, window, cx).into_any_element()),
        }
    }

    /// An empty layer that puts the Browser's page where this frame leaves room for it, `open`
    /// saying whether the right sidebar is, `dragging` whether a divider is being dragged. It does
    /// so as it is painted: by then everything drawn over the window, hover texts last, has noted
    /// itself with [`cover`].
    fn place_page(&self, open: bool, dragging: bool) -> impl IntoElement {
        let browser = self.browser.clone();
        let on_browser = self.right.tab == RightTab::Browser;
        let dialog = self.popup.is_some();
        canvas(
            |_, _, _| {},
            move |_, _, window, cx| {
                browser.update(cx, |browser, cx| {
                    browser.place(open, on_browser, dragging, dialog, window, cx)
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    /// How the tabs fit the title bar as the window is now (see `tab_fit`), with the `+N` button's
    /// width when some wait behind it.
    fn fit_tabs(&self, full_screen: bool, window: &Window, cx: &Context<Self>) -> TabsFit {
        let ui = UiFont::get(cx);
        let s = ui.scale(1.0);
        let open = self.workspace.agents();
        let subjects: Vec<Subject> = self
            .workspace
            .tabs
            .iter()
            .map(|tab| self.subject(tab.active, cx))
            .collect();
        let width = |text: &str, size: f32, weight: FontWeight| {
            ui_text_width(window, &ui, text, size, weight)
        };
        let titles: Vec<(Option<String>, String)> = subjects
            .iter()
            .map(|subject| tab_label(subject, &open))
            .collect();
        let short = tab_fit::distinct(&subjects, &open);
        let marks = self.tab_marks(cx);
        let active = self.workspace.active_tab;
        let sizes: Vec<TabSize> = self
            .workspace
            .tabs
            .iter()
            .enumerate()
            .map(|(index, tab)| {
                let (group, name) = &titles[index];
                let weight = if index == active {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                };
                let panes = tab.panes().len();
                let empty = matches!(self.workspace.shown(tab.active), Shown::Empty);
                let group = group.as_deref().unwrap_or_default();
                let signal = self.tab_signal(index, Instant::now(), crate::reduce_motion::on(), cx);
                TabSize {
                    chrome: tab_chrome(panes, empty, marks[index].paused, s)
                        + signals::tab_width(signal, s),
                    full: width(group, TAB_TEXT, FontWeight::NORMAL)
                        + width(name, TAB_TEXT, weight),
                    short: width(&short[index], TAB_TEXT, weight),
                }
            })
            .collect();
        let count = format!("+{}", sizes.len().saturating_sub(1));
        let more = width(&count, MORE_TEXT, FontWeight::NORMAL)
            + (MORE_START + MORE_GAP + footer_icon::SIZE * MORE_ICON + MORE_END) * s;
        // Room for the amber dot, kept while any tab that may go behind the `+N` waits.
        let dot = (MORE_GAP + MORE_DOT) * s;
        let waiting = |tab: &usize| marks[*tab].waiting;
        let may_wait = (0..sizes.len())
            .filter(|&tab| tab != active)
            .any(|tab| waiting(&tab));
        let room = tabs_room(
            f32::from(window.viewport_size().width),
            self.bar_left_now(full_screen, &ui),
            self.tabs_inset(full_screen, &ui),
            s,
        );
        let bar = Bar {
            room,
            gap: TAB_SPACING,
            widest: TAB_WIDTH * s,
            least: TAB_LEAST * s,
            more: if may_wait { more + dot } else { more },
        };
        let fit = tab_fit::fit(&sizes, active, &bar);
        let shown = fit
            .shown
            .iter()
            .map(|slot| {
                let index = slot.tab;
                let size = &sizes[index];
                let (title, cut) = match slot.title {
                    Title::Full => {
                        let cut = size.chrome + size.full > slot.width + 0.5;
                        (titles[index].clone(), cut)
                    }
                    Title::Short => ((None, short[index].clone()), true),
                    Title::Squeezed(room) => {
                        let weight = if index == active {
                            FontWeight::MEDIUM
                        } else {
                            FontWeight::NORMAL
                        };
                        let text = tab_fit::middle(&short[index], room, |text| {
                            width(text, TAB_TEXT, weight)
                        });
                        ((None, text), true)
                    }
                };
                ShownTab {
                    index,
                    width: slot.width,
                    title,
                    whole: cut.then(|| tab_title(&subjects[index], &open)),
                }
            })
            .collect();
        let waiting = fit.hidden.iter().any(waiting);
        TabsFit {
            shown,
            hidden: fit.hidden,
            more: if waiting { more + dot } else { more },
            waiting,
            marks,
        }
    }

    /// Each tab's marks, as corral last listed the agents and Attention has them.
    fn tab_marks(&self, cx: &Context<Self>) -> Vec<TabMarks> {
        let sidebar = self.sidebar.read(cx);
        let (needs, unread): (Vec<_>, Vec<_>) = sidebar
            .attention()
            .into_iter()
            .partition(|item| item.needs());
        let agents = |items: Vec<crate::attention::Item>| -> Vec<String> {
            items.into_iter().filter_map(|item| item.agent).collect()
        };
        tab_marks(
            &self.workspace,
            &sidebar.agents(),
            &agents(needs),
            &agents(unread),
            now(),
        )
    }

    /// A title bar capsule in the status colour `tint` (neutral without one): its grounds, and its
    /// name's colour while inactive and while active.
    fn capsule(&self, tint: Option<Pick>) -> (Grounds, Hsla, Hsla) {
        let tint = tint.map(|pick| self.fg(pick));
        let bar = hsla(self.theme.bg(|t| t.agents_bg), 1.0);
        let text = self.fg(|t| t.agents_text);
        let light = self.theme.is_light();
        let quiet = self.fg(|t| t.muted).blend(text.opacity(name_lift(light)));
        (
            capsule_grounds(bar, text, tint, light),
            capsule_text(quiet, tint),
            capsule_text(text, tint),
        )
    }

    /// A title bar capsule's grounds as drawn, `whole` those of [`Self::capsule`] in the status
    /// colour `tint`: over the system's material seen through (see [`capsule_faces`]), else whole.
    fn faces(&self, whole: Grounds, tint: Option<Pick>) -> Grounds {
        if self.frosted() {
            capsule_faces(
                self.fg(|t| t.agents_text),
                tint.map(|pick| self.fg(pick)),
                self.theme.is_light(),
            )
        } else {
            whole
        }
    }

    /// A flat tab's (and the `+N`'s) faint ground under the mouse (P5-165 rework 1): as drawn,
    /// over the system's material a tint of the text that lets it through, else that tint over the
    /// frame, whole.
    fn flat_grounds(&self) -> (Hsla, Hsla) {
        let frame = hsla(self.theme.frame(), 1.0);
        let tint = self.fg(|t| t.agents_text).opacity(FLAT_LIT);
        let lit = frame.blend(tint);
        (if self.frosted() { tint } else { lit }, lit)
    }

    /// The title bar capsule's grounds (P5-173): the selected tab's joined to its panel, the
    /// terminal's own ground, whole, so the capsule is cut from the same stuff over the material
    /// and in full screen alike; and the faint ground a part takes under the mouse or lit, as a
    /// tab of the bar's (see [`Self::flat_grounds`]), blended over it.
    fn capsule_grounds(&self) -> (Hsla, Hsla) {
        let ground = hsla(self.theme.terminal().background, 1.0);
        let lit = ground.blend(self.fg(|t| t.agents_text).opacity(FLAT_LIT));
        (ground, lit)
    }

    /// The title bar: over the sidebar the traffic lights (none in full screen) and the sidebar's
    /// header row, then the tabs from the terminal's left edge, the `+` after the last, and the
    /// pet in the room left. What is not a tab or a button drags the window, and a double click
    /// there zooms or minimises it as the system is set.
    fn title_bar(
        &self,
        agents: &[Agent],
        now: f64,
        full_screen: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Stateful<Div>, Option<join::TabLook>) {
        let ui = UiFont::get(cx);
        let scale = ui.scale(1.0);
        let highlight = self.bar_ground();
        let muted = self.theme.fg(|t| t.muted);
        let dim = self.fg(|t| t.agents_dim);
        let shown_at = Instant::now();
        let fit = self.fit_tabs(full_screen, window, cx);
        // Over the system's material the capsules are seen through, each with its × in line, which
        // would otherwise cover what shows of its title's end (P5-97).
        let frosted = self.frosted();
        // A press on a tab or a button is theirs, not the start of a drag.
        let keep = |_: &MouseDownEvent, _: &mut Window, cx: &mut gpui::App| cx.stop_propagation();
        // The tabs begin clear of the panel's rounded corner, with room either side for the
        // active tab's curves where it joins the panel, which the `+` takes back (P5-165).
        let flare = self.tab_flare(&ui);
        let tabs = div()
            .id("tabs")
            .flex()
            .items_center()
            .gap(px(TAB_SPACING))
            .min_w(px(0.0))
            .flex_shrink(1.0)
            .h_full()
            .pl(px(self.tabs_inset(full_screen, &ui)))
            .pr(px(flare))
            .overflow_x_scroll()
            .track_scroll(&self.tabs);
        let mut items = Vec::new();
        let mut look = None;
        // The tabs not active lie flat on the bar, a faint ground under the mouse (P5-165 rework
        // 1).
        let (flat_lit, flat_lit_whole) = self.flat_grounds();
        // What the bar holds sits on one line, centred in what shows of the active tab when it
        // joins the panel, from its top edge down to the panel, a point high: this far below the
        // bar's middle. The active tab keeps its top edge and takes it as room over what it holds,
        // twice over to centre it; as a capsule, as last drawn, it centres what it holds in itself
        // (P5-165 rework 2). The capsule at the right end drops with them (P5-173).
        let drop = bar_drop(&ui, self.pet.is_some());
        let joined = self.joined.get();
        for shown in fit.shown {
            let index = shown.index;
            let tab = &self.workspace.tabs[index];
            let active = index == self.workspace.active_tab;
            let marks = fit.marks[index];
            // The active tab's colours, from the status of the agent it is named after; the
            // others tell theirs by the dot on their icon alone.
            let tint = if active { marks.tone.color() } else { None };
            let (whole, quiet, _) = self.capsule(tint);
            let chosen = self.faces(whole, tint).chosen;
            // The active tab's × always shows; the others' fade in only while the mouse is on the
            // tab. Either way it sits at the tab's right end, and what the tab holds centres in
            // the whole tab clear of it (P5-167).
            // The active tab's ground lies under its whole row (see `join::tab_ground`), the
            // capsule's or the terminal's, which shows through; seen through, so does the faint
            // ground under the mouse.
            let (under, pressed) = if frosted || active {
                (gpui::transparent_black(), hsla(muted, 0.18))
            } else {
                (flat_lit_whole, flat_lit_whole.blend(hsla(muted, 0.18)))
            };
            // Centred top to bottom inside its ring at the tab's right end; joined to its panel,
            // the active tab's content sits a point lower and its × with it.
            let top = ui.scale((TAB_HEIGHT - TAB_CLOSE) / 2.0) - TAB_RING
                + if active && joined { drop } else { 0.0 };
            let close = div()
                .id(("close-tab", index))
                .absolute()
                .top(px(top))
                .right(ui.px(ACTIVE_TAB_END))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .size(ui.px(TAB_CLOSE))
                .rounded_full()
                .bg(under)
                .opacity(if active {
                    CLOSE_SHOWN
                } else {
                    self.close_shown(index, shown_at)
                })
                .hover(move |style| style.bg(pressed))
                // The cross is half as wide as its icon.
                .child(footer_icon::sized(
                    Icon::Close,
                    self.fg(|t| t.muted),
                    2.0 * TAB_CROSS * scale,
                ))
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    cx.stop_propagation();
                    this.close_tab(index, window, cx);
                }));
            // The active tab's edge is the running light while its agent works, and stays as it
            // is when the system asks for less motion.
            let light = (active && marks.tone == TabTone::Working && !crate::reduce_motion::on())
                .then(|| self.fg(tint.expect("a working tab has its status colour")));
            // The active tab's ground, ring and light are drawn under the tabs, joined to the
            // panel under it or as its capsule (P5-165): joined, its edge takes its status colour
            // or the working light, else the panel's rim. As a capsule, it is ringed in its own
            // status colour, or the accent when it has none.
            if active {
                let ring = if light.is_some() {
                    gpui::transparent_black()
                } else {
                    match tint {
                        Some(tint) => self.fg(tint).opacity(RING_TINTED),
                        None => self.fg(|t| t.agents_accent).opacity(RING_ACTIVE),
                    }
                };
                look = Some(join::TabLook {
                    light,
                    light_theme: self.theme.is_light(),
                    tint: tint.map(|pick| self.fg(pick)),
                    ground: chosen,
                    ring,
                });
            }
            // The active pane's icon, or in a split tab its panes' cards in a stack, which tells
            // how many they are on hover; the status dot follows the title (P5-172).
            let panes = tab.panes();
            let empty = matches!(self.workspace.shown(tab.active), Shown::Empty);
            let signal = self.tab_signal(index, shown_at, crate::reduce_motion::on(), cx);
            if signal.moving {
                window.request_animation_frame();
            }
            let mark = match panes_tip(panes.len()) {
                Some(text) => {
                    let tip = BarTip {
                        text: text.into(),
                        keys: String::new(),
                        size: ui.px(11.5),
                        color: self.fg(|t| t.agents_text),
                        dim,
                        background: hsla(self.theme.bg(|t| t.agents_bg), 1.0),
                        border: self.fg(|t| t.agents_rule),
                    };
                    let cards = tab_stack::cards(&panes, tab.active);
                    self.stack(&cards, agents, &ui)
                        .id(("tab-panes", index))
                        .tooltip(move |_, cx| cx.new(|_| tip.clone()).into())
                        .into_any_element()
                }
                None => self.tab_badge(tab.active, agents, now, &ui),
            };
            let mut item = div()
                .id(("tab", index))
                .group(SharedString::from(format!("tab-{index}")))
                .relative()
                .flex_shrink_0()
                .w(px(shown.width))
                .flex()
                .items_center()
                .justify_center()
                .gap(ui.px(TAB_GAP))
                .h(ui.px(TAB_HEIGHT))
                .pl(ui.px(TAB_SIDE))
                .pr(ui.px(TAB_SIDE))
                .rounded(ui.px(FLAT_RADIUS))
                .border(px(TAB_RING))
                .border_color(gpui::transparent_black())
                .text_size(ui.px(TAB_TEXT))
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, keep)
                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                    this.hover_tab(index, *hovered, cx)
                }))
                .child(mark)
                .children(signals::tab_mark(
                    signal,
                    self.signal_ink(signal),
                    self.fg(|t| t.agents_yellow),
                    scale,
                ))
                // The icon, title and marks are one block, centred in the tab; the title takes
                // its own width, shrinking only into the room the × leaves it (P5-167), while the
                // status dot after it stays whole (P5-172).
                .child(
                    div()
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(grouped(shown.title, self.fg(|t| t.agents_dimmer))),
                )
                // The status dot after the title (P5-172), the colour the corner dot took; a
                // working agent's breathes until the system asks for less motion. An empty pane
                // alone keeps its bare dot in the icon's place and has none here.
                .when(!(panes.len() == 1 && empty), |item| {
                    item.child(tab_status_dot(
                        self.dot(tab.active, agents, now),
                        marks.tone == TabTone::Working && !crate::reduce_motion::on(),
                        &ui,
                    ))
                })
                // A paused agent's tab, faint, with the pause mark after its title.
                .when(marks.paused, |item| {
                    item.opacity(PAUSED_TAB).child(footer_icon::icon(
                        Icon::Pause,
                        dim,
                        scale * PAUSE_MARK,
                    ))
                });
            item = if active {
                item.when(joined, |item| item.pt(px(2.0 * drop)))
                    .child(self.spot(Spot::ActiveTab))
                    // The short name bright, a little heavier; a faint group before it stays
                    // regular (P5-165 rework 2).
                    .text_color(self.fg(|t| t.agents_text))
                    .font_weight(FontWeight::MEDIUM)
            } else {
                item.top(px(drop))
                    .text_color(quiet)
                    .hover(move |style| style.bg(flat_lit))
            };
            // The whole title on hover when it is shortened.
            if let Some(whole) = shown.whole {
                let tip = BarTip {
                    text: whole.into(),
                    keys: String::new(),
                    size: ui.px(11.5),
                    color: self.fg(|t| t.agents_text),
                    dim,
                    background: hsla(self.theme.bg(|t| t.agents_bg), 1.0),
                    border: self.fg(|t| t.agents_rule),
                };
                item = item.tooltip(move |_, cx| cx.new(|_| tip.clone()).into());
            }
            items.push(item.child(close).on_click(cx.listener(
                move |this, _: &ClickEvent, window, cx| this.select_tab(index, window, cx),
            )));
        }
        // The active tab's ground first, under the tabs.
        let mut tabs = tabs
            .children(look.map(|look| self.tab_ground(look, &ui)))
            .children(items);
        if !fit.hidden.is_empty() {
            tabs = tabs.child(
                self.more_button(fit.hidden.len(), fit.more, fit.waiting, cx)
                    .relative()
                    .top(px(drop)),
            );
        }
        // A round button, lit while its panel is open, which hangs from it; the `+` turns as the
        // pointer comes in.
        let choosing = self.popup == Some(Popup::NewTab);
        let color = if choosing {
            self.fg(|t| t.agents_text)
        } else {
            self.fg(|t| t.muted)
        };
        let spot = self.spot(Spot::NewTab).into_any_element();
        let on_click =
            cx.listener(|this, _: &ClickEvent, window, cx| this.toggle_new_tab(window, cx));
        let button_size = ui.px(BAR_BUTTON);
        let new_tab = motion::hover_motion("new-tab-motion", motion::SPIN, move |hover| {
            div()
                .id("new-tab")
                .relative()
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .size(button_size)
                .rounded_full()
                .cursor_pointer()
                .when(choosing, |button| button.bg(highlight))
                .hover(move |style| style.bg(highlight))
                .on_mouse_down(MouseButton::Left, keep)
                .child(footer_icon::posed(
                    Icon::Plus,
                    motion::spin(hover.play),
                    color,
                    scale,
                ))
                .child(spot)
                .on_click(on_click)
        });
        // Over the sidebar: the traffic lights, then the sidebar's header row (the expand button
        // alone over the strip), with room to drag by.
        let spot = self.spot(Spot::Bell).into_any_element();
        let head = self.sidebar.update(cx, |sidebar, cx| {
            sidebar.head(full_screen, spot, window, cx)
        });
        // Sliding to the strip or back, the room after the header row goes with it (P5-148a).
        let (folded, folding) = self.sidebar_fold();
        let left = div()
            .flex_shrink_0()
            .w(px(self.bar_left_now(full_screen, &ui)))
            .h_full()
            .flex()
            .items_center()
            .overflow_hidden()
            .pl(px(sidebar::head_start(full_screen)))
            .when(!self.collapsed || folding, |left| {
                left.pr(px(HEAD_END * (1.0 - folded)))
            })
            .child(head);
        let bar = div()
            .id("title-bar")
            .flex_shrink_0()
            .flex()
            .items_center()
            .h(px(title_bar_height(&ui, self.pet.is_some())))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, _| {
                    this.dragging = event.click_count < 2;
                    if event.click_count == 2 {
                        window.titlebar_double_click();
                    }
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.dragging = false),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, _| {
                if this.dragging && event.pressed_button == Some(MouseButton::Left) {
                    this.dragging = false;
                    window.start_window_move();
                }
            }))
            .child(left)
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .h_full()
                    .flex()
                    .items_center()
                    .gap(px(BAR_GAP))
                    .pl(px(BAR_END))
                    .pr(px(BAR_END))
                    .child(tabs)
                    // Over the room the tabs keep for the last one's curve.
                    .child(
                        div()
                            .flex_shrink_0()
                            .ml(px(-flare))
                            .relative()
                            .top(px(drop))
                            .child(new_tab),
                    )
                    // Spare room, where the pet walks along the terminal's top edge.
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .h_full()
                            .ml(px(GAP))
                            .children(self.pet.clone()),
                    )
                    .child(self.bar_capsule(cx)),
            );
        (bar, look)
    }

    /// The `+N` capsule after the tabs for the `count` with no room in the title bar, `width`
    /// wide, amber with an amber dot when one of them has an agent `waiting` for a person; lit
    /// while their menu, hanging from it, is open.
    fn more_button(
        &self,
        count: usize,
        width: f32,
        waiting: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let ui = UiFont::get(cx);
        // Flat on the bar as the tabs not active, the faint ground under the mouse and while its
        // menu is open (P5-165 rework 1).
        let (_, quiet, loud) = self.capsule(None);
        let (lit_ground, ..) = self.flat_grounds();
        let lit = self.popup == Some(Popup::Overflow);
        let color = if lit { loud } else { quiet };
        div()
            .id("tabs-more")
            .relative()
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .gap(ui.px(MORE_GAP))
            .w(px(width))
            .h(ui.px(TAB_HEIGHT))
            .rounded(ui.px(FLAT_RADIUS))
            .when(lit, |button| button.bg(lit_ground))
            .border(px(TAB_RING))
            .border_color(gpui::transparent_black())
            .text_size(ui.px(MORE_TEXT))
            .text_color(color)
            .cursor_pointer()
            .hover(move |style| style.bg(lit_ground))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(format!("+{count}"))
            .when(waiting, |button| {
                button.child(
                    div()
                        .flex_shrink_0()
                        .size(ui.px(MORE_DOT))
                        .rounded_full()
                        .bg(self.fg(|t| t.agents_yellow)),
                )
            })
            .child(footer_icon::icon(Icon::Down, color, ui.scale(MORE_ICON)))
            .child(self.spot(Spot::Overflow))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.popup = match this.popup {
                    Some(Popup::Overflow) => None,
                    _ => Some(Popup::Overflow),
                };
                cx.notify();
            }))
    }

    /// The `+N` menu, under it: the tabs with no room in the title bar (`hidden`), each its badge
    /// and its whole title; a click goes to that tab, and a click outside closes it.
    fn overflow_menu(
        &self,
        hidden: &[usize],
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let ui = UiFont::get(cx);
        let theme = &*self.theme;
        let placed = self.placed(Popup::Overflow, 240.0, window, cx);
        let agents = self.sidebar.read(cx).agents();
        let now = now();
        let open = self.workspace.agents();
        // The badge's dot ringed in the row's ground, as the row lights under the mouse.
        let ground = popover::ground(theme);
        let hovered = ground.blend(popover::lit(theme).opacity(0.6));
        let mut panel = popover::panel(theme, &ui)
            .id("overflow-menu")
            .absolute()
            .left(px(placed.left))
            .w(px(placed.width))
            .max_h(px(placed.max_height))
            .map(|panel| match (placed.top, placed.bottom) {
                (Some(top), _) => panel.top(px(top)),
                (None, bottom) => panel.bottom(px(bottom.unwrap_or_default())),
            })
            .overflow_y_scroll()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        for &index in hidden {
            let tab = &self.workspace.tabs[index];
            let group = SharedString::from(popover::ROW_GROUP);
            let badge = self.badge(
                tab.active,
                &agents,
                now,
                ground,
                Some((group, hovered)),
                BADGE,
                &ui,
            );
            let title = tab_label(&self.subject(tab.active, cx), &open);
            panel = panel.child(
                popover::lead_row(theme, &ui, ("overflow-tab", index), badge, false)
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(grouped(title, self.fg(|t| t.agents_dimmer))),
                    )
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.close_popup(window, cx);
                        this.select_tab(index, window, cx);
                    })),
            );
        }
        // A click outside closes it; nothing is dimmed, as for a menu.
        div()
            .id("overflow-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.close_popup(window, cx)),
            )
            .child(panel.child(cover()))
    }

    /// The title bar's right end: the split button, Search, the Overview (P5-216) and the right
    /// sidebar's switch in one capsule, a faint line between its parts (P5-171 rework 2, design A). The part under the
    /// mouse, or lit, fills whole and the lines either side of it give way. Since P5-173 it is cut
    /// from the selected tab's joined ground, whole and unringed, so it reads as the same stuff as
    /// the tab, over the material and in full screen alike; it drops with the tabs and the `+` to
    /// sit on their line.
    fn bar_capsule(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let ui = UiFont::get(cx);
        let rule = hsla(self.theme.fg(|t| t.agents_rule), 1.0);
        let (ground, _) = self.capsule_grounds();
        // Half what the ringed capsule's lines were, so they never carry the eye.
        let line = rule.opacity(0.3);
        let (rule_in, rule_across, rule_high) = (
            ui.px(-CAPSULE_RULE),
            ui.px(CAPSULE_RULE),
            ui.px(CAPSULE_RULE_HEIGHT),
        );
        let hovered = self.capsule_hover;
        let split_lit = self.split_hanging() == Some(SplitFrom::Bar);
        let right_lit = self.right.open;
        // A part under the mouse or lit gives the line either side of it way. Each line is drawn
        // over the edge of the part before it and takes no room, so hiding one leaves no seam.
        let upwards = |part: CapsulePart| hovered == Some(part);
        let between_split =
            !(split_lit || upwards(CapsulePart::Split) || upwards(CapsulePart::Search));
        let between_overview = !(upwards(CapsulePart::Search) || upwards(CapsulePart::Overview));
        let between_right =
            !(right_lit || upwards(CapsulePart::Right) || upwards(CapsulePart::Overview));
        let line = move || {
            div()
                .flex_shrink_0()
                .ml(rule_in)
                .w(rule_across)
                .h(rule_high)
                .bg(line)
        };
        let split = self.split_button(cx);
        let search = self.search_button(cx);
        let overview = self.overview_button(cx);
        let right = self.right_button(cx);
        let drop = bar_drop(&ui, self.pet.is_some());
        div()
            .id("bar-capsule")
            .relative()
            .top(px(drop))
            .flex_shrink_0()
            .flex()
            .items_center()
            .w(ui.px(CAPSULE))
            .h(ui.px(CAPSULE_HEIGHT))
            .rounded(ui.px(CAPSULE_RADIUS))
            .bg(ground)
            .child(self.capsule_part(CapsulePart::Split, CAPSULE_SIDE, &ui, split, cx))
            .when(between_split, |capsule| capsule.child(line()))
            .child(self.capsule_part(CapsulePart::Search, CAPSULE_SEARCH, &ui, search, cx))
            .when(between_overview, |capsule| capsule.child(line()))
            .child(self.capsule_part(CapsulePart::Overview, CAPSULE_SIDE, &ui, overview, cx))
            .when(between_right, |capsule| capsule.child(line()))
            .child(self.capsule_part(CapsulePart::Right, CAPSULE_SIDE, &ui, right, cx))
    }

    /// One part of the capsule, `width` across and filling it, noting when the pointer comes onto
    /// it or leaves so the lines either side follow (P5-171 rework 2).
    fn capsule_part(
        &self,
        part: CapsulePart,
        width: f32,
        ui: &UiFont,
        child: impl IntoElement,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        div()
            .id(match part {
                CapsulePart::Split => "capsule-split",
                CapsulePart::Search => "capsule-search",
                CapsulePart::Overview => "capsule-overview",
                CapsulePart::Right => "capsule-right",
            })
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .w(ui.px(width))
            .h(ui.px(CAPSULE_HEIGHT))
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                this.hover_capsule(part, *hovered, cx)
            }))
            .child(child)
    }

    /// The mouse came onto one of the title bar capsule's parts or left it (P5-171 rework 2).
    fn hover_capsule(&mut self, part: CapsulePart, hovered: bool, cx: &mut Context<Self>) {
        let next = if hovered {
            Some(part)
        } else if self.capsule_hover == Some(part) {
            None
        } else {
            self.capsule_hover
        };
        if next != self.capsule_hover {
            self.capsule_hover = next;
            cx.notify();
        }
    }

    /// The way into the Overview, between Search and the right sidebar's switch (P5-216).
    fn overview_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let ui = UiFont::get(cx);
        let highlight = self.capsule_grounds().1;
        let tip = BarTip {
            text: "Overview".into(),
            keys: menu::keys(&menu::ShowOverview).concat(),
            size: ui.px(11.5),
            color: self.fg(|t| t.agents_text),
            dim: self.fg(|t| t.agents_dim),
            background: hsla(self.theme.bg(|t| t.agents_bg), 1.0),
            border: self.fg(|t| t.agents_rule),
        };
        div()
            .id("overview-button")
            .flex()
            .items_center()
            .justify_center()
            .size_full()
            .cursor_pointer()
            .hover(move |style| style.bg(highlight))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .tooltip(move |_, cx| cx.new(|_| tip.clone()).into())
            .child(footer_icon::icon(
                Icon::Overview,
                self.fg(|t| t.muted),
                ui.scale(1.0),
            ))
            .on_click(
                cx.listener(|this, _: &ClickEvent, window, cx| this.toggle_overview(window, cx)),
            )
    }

    /// The right sidebar's switch, the last part of the title bar's capsule; lit while the
    /// sidebar is open. As the pointer comes in its edge slides the way the click goes, out to
    /// close and in to open.
    fn right_button(&self, cx: &mut Context<Self>) -> HoverMotion {
        let ui = UiFont::get(cx);
        let highlight = self.capsule_grounds().1;
        let lit = self.right.open;
        let tip = BarTip {
            text: "Toggle right sidebar".into(),
            keys: menu::keys(&menu::ToggleRightSidebar).concat(),
            size: ui.px(11.5),
            color: self.fg(|t| t.agents_text),
            dim: self.fg(|t| t.agents_dim),
            background: hsla(self.theme.bg(|t| t.agents_bg), 1.0),
            border: self.fg(|t| t.agents_rule),
        };
        let color = if lit {
            self.fg(|t| t.agents_text)
        } else {
            self.fg(|t| t.muted)
        };
        let on_click = cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_right(cx));
        motion::hover_motion("right-sidebar-motion", motion::SHIFT, move |hover| {
            div()
                .id("right-sidebar")
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .w_full()
                .h_full()
                .rounded_r(ui.px(CAPSULE_RADIUS))
                .cursor_pointer()
                .when(lit, |button| button.bg(highlight))
                .hover(move |style| style.bg(highlight))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .tooltip(move |_, cx| cx.new(|_| tip.clone()).into())
                .child(footer_icon::posed(
                    Icon::RightSidebar,
                    // Open, the click closes it: out, to the right.
                    motion::shift(hover.play, lit),
                    color,
                    ui.scale(1.0),
                ))
                .on_click(on_click)
        })
    }

    /// The way into the split panel for the active pane, the first part of the title bar's
    /// capsule, as a lone pane has no header to carry its split button. Quiet until hovered; lit
    /// while the panel hangs from it. Its halves part as the pointer comes in.
    fn split_button(&self, cx: &mut Context<Self>) -> HoverMotion {
        let ui = UiFont::get(cx);
        let highlight = self.capsule_grounds().1;
        let lit = self.split_hanging() == Some(SplitFrom::Bar);
        let tip = BarTip {
            text: "Split pane".into(),
            keys: menu::keys(&menu::SplitRight).concat(),
            size: ui.px(11.5),
            color: self.fg(|t| t.agents_text),
            dim: self.fg(|t| t.agents_dim),
            background: hsla(self.theme.bg(|t| t.agents_bg), 1.0),
            border: self.fg(|t| t.agents_rule),
        };
        let color = if lit {
            self.fg(|t| t.agents_text)
        } else {
            self.fg(|t| t.muted)
        };
        let spot = self.spot(Spot::Split).into_any_element();
        let on_click = cx
            .listener(|this, _: &ClickEvent, window, cx| this.ask_split(SplitAsk::Bar, window, cx));
        motion::hover_motion("split-pane-motion", motion::PART, move |hover| {
            div()
                .id("split-pane")
                .relative()
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .w_full()
                .h_full()
                .rounded_l(ui.px(CAPSULE_RADIUS))
                .cursor_pointer()
                .when(lit, |button| button.bg(highlight))
                .hover(move |style| style.bg(highlight))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .tooltip(move |_, cx| cx.new(|_| tip.clone()).into())
                .child(footer_icon::posed(
                    Icon::Split,
                    motion::part(hover.play),
                    color,
                    ui.scale(1.0),
                ))
                .child(spot)
                .on_click(on_click)
        })
    }

    /// The way into the command palette, the middle of the title bar's capsule: the tabs narrow
    /// before it does. Its magnifier tilts as the pointer comes in.
    fn search_button(&self, cx: &mut Context<Self>) -> HoverMotion {
        let ui = UiFont::get(cx);
        let highlight = self.capsule_grounds().1;
        let dim = self.bar_fg(|t| t.agents_dim);
        // The shortcut as a line of faint text, no caps, a step dimmer than the word beside it
        // (P5-173).
        let keys = menu::keys(&menu::Search).concat();
        let faint = self.bar_fg(|t| t.agents_dimmer);
        let on_click =
            cx.listener(|this, _: &ClickEvent, window, cx| this.toggle_palette("", window, cx));
        motion::hover_motion("search-motion", motion::TILT, move |hover| {
            div()
                .id("search")
                .flex_shrink_0()
                .w_full()
                .h_full()
                .flex()
                .items_center()
                .gap(ui.px(8.0))
                .pl(ui.px(10.0))
                .pr(ui.px(9.0))
                .hover(move |style| style.bg(highlight))
                .text_size(ui.px(12.5))
                .text_color(dim)
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(footer_icon::posed(
                    Icon::Search,
                    motion::tilt(hover.play),
                    dim,
                    ui.scale(15.0 / footer_icon::SIZE),
                ))
                .child(div().flex_1().child("Search"))
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(ui.px(12.0))
                        .text_color(faint)
                        .child(keys),
                )
                .on_click(on_click)
        })
    }

    /// A shortcut's keys, each on a small cap `height` points tall, on `ground`.
    fn keycaps(&self, keys: &[String], ui: &UiFont, height: f32, ground: Hsla) -> Div {
        let (pad, radius) = if height < 20.0 {
            (4.0, 4.0)
        } else {
            (5.0, 5.0)
        };
        div()
            .flex_shrink_0()
            .flex()
            .gap(px(2.0))
            .children(keys.iter().map(|key| {
                div()
                    .min_w(ui.px(height - 2.0))
                    .h(ui.px(height))
                    .px(ui.px(pad))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(radius))
                    .bg(ground)
                    .text_size(ui.px(11.5))
                    .text_color(self.fg(|t| t.muted))
                    .child(key.clone())
            }))
    }

    /// `shown` is how many panes are on screen, for dimming all but the active one.
    fn node(
        &self,
        node: &Node,
        shown: usize,
        agents: &[Agent],
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match node {
            // A pane growing to fill the tab or going back is drawn over the split (see
            // `growing_pane`): its place there is kept and noted (P5-148a).
            Node::Pane(pane) if self.growing().is_some_and(|(growing, _)| growing == *pane) => {
                div()
                    .relative()
                    .flex_1()
                    .min_w(px(0.0))
                    .min_h(px(0.0))
                    .child(self.spot(Spot::Slot(*pane)))
                    .into_any_element()
            }
            Node::Pane(pane) => self.pane(*pane, shown, agents, window, cx),
            Node::Split {
                axis,
                ratio,
                first,
                second,
            } => {
                // Each pane its own panel, a seam of the frame between, which shares the split out
                // by its ratio.
                let axis = *axis;
                let after = second.first_pane();
                let part = |node: AnyElement, share: f32| {
                    let part = div()
                        .flex()
                        .flex_basis(px(0.0))
                        .flex_grow(share)
                        .min_w(px(0.0))
                        .min_h(px(0.0));
                    match axis {
                        Axis::Row => part.flex_row(),
                        Axis::Column => part.flex_col(),
                    }
                    .child(node)
                };
                let split = div()
                    .relative()
                    .flex()
                    .flex_1()
                    .min_w(px(0.0))
                    .min_h(px(0.0))
                    // Where the split is, for its seam to know how far the mouse moves it.
                    .child(self.spot(Spot::Seam(after)));
                match axis {
                    Axis::Row => split.flex_row(),
                    Axis::Column => split.flex_col(),
                }
                .child(part(self.node(first, shown, agents, window, cx), *ratio))
                .child(self.seam(after, axis, cx))
                .child(part(
                    self.node(second, shown, agents, window, cx),
                    1.0 - ratio,
                ))
                .into_any_element()
            }
        }
    }

    /// The seam before the pane `after` in a split along `axis`: taken by the mouse it shares the
    /// split out, and a line in it lights up under the mouse and while dragged; a double click
    /// splits it in half again.
    fn seam(&self, after: PaneId, axis: Axis, cx: &mut Context<Self>) -> Stateful<Div> {
        let accent = self.fg(|t| t.agents_accent);
        let group = SharedString::from(format!("seam-{after}"));
        let held = self.splitting.as_ref().is_some_and(|s| s.after == after);
        let across = (CARD_GAP - DIVIDER) / 2.0 - 1.0;
        let line = div().absolute();
        let line = match axis {
            Axis::Row => line
                .top_0()
                .bottom_0()
                .left(px(across))
                .w(px(DIVIDER + 2.0)),
            Axis::Column => line.left_0().right_0().top(px(across)).h(px(DIVIDER + 2.0)),
        }
        .when(held, |line| line.bg(accent))
        .group_hover(group.clone(), move |style| style.bg(accent));
        let seam = div()
            .id(("seam", after as usize))
            .group(group)
            .relative()
            .flex_shrink_0();
        match axis {
            Axis::Row => seam.w(px(CARD_GAP)).cursor_col_resize(),
            Axis::Column => seam.h(px(CARD_GAP)).cursor_row_resize(),
        }
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                if event.click_count >= 2 {
                    this.splitting = None;
                    if this.workspace.even(after) {
                        this.save_layout(cx);
                    }
                } else {
                    this.press_seam(after, axis, event.position, window, cx);
                }
                cx.notify();
            }),
        )
        .on_drag(SplitDrag, |_, _, _, cx| cx.new(|_| gpui::EmptyView))
        .child(line)
    }

    /// A seam was pressed: how far it may go is worked out now, from where its split was painted.
    fn press_seam(
        &mut self,
        after: PaneId,
        axis: Axis,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let pane = self.least_pane(window, cx);
        let Some(bounds) = self.spots.borrow().get(&Spot::Seam(after)).copied() else {
            return;
        };
        let Some(Node::Split {
            ratio,
            first,
            second,
            ..
        }) = self.workspace.tab().root.split_before(after)
        else {
            return;
        };
        let (grab, length) = match axis {
            Axis::Row => (at.x, bounds.size.width),
            Axis::Column => (at.y, bounds.size.height),
        };
        self.splitting = Some(Splitting {
            after,
            axis,
            from: *ratio,
            grab: f32::from(grab),
            length: f32::from(length),
            least: (
                first.least(axis, pane, CARD_GAP),
                second.least(axis, pane, CARD_GAP),
            ),
        });
    }

    /// The seam moved: its split follows at once, each part keeping its least size.
    fn drag_seam(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(s) = &self.splitting else {
            return;
        };
        let along = f32::from(match s.axis {
            Axis::Row => at.x,
            Axis::Column => at.y,
        });
        let wanted = s.from + (along - s.grab) / (s.length - CARD_GAP);
        let ratio = layout::clamp_ratio(wanted, s.length, CARD_GAP, s.least);
        if self.workspace.set_ratio(s.after, ratio) {
            cx.notify();
        }
    }

    /// The seam was let go: the split's share is saved with the layout.
    fn finish_seam(&mut self, cx: &mut Context<Self>) {
        if self.splitting.take().is_some() {
            self.save_layout(cx);
            cx.notify();
        }
    }

    /// The least width and height of a split pane's card: 20 columns by 5 rows of the terminal
    /// font, with the room `pane` leaves around the terminal under a header.
    fn least_pane(&self, window: &mut Window, cx: &mut Context<Self>) -> (f32, f32) {
        let ui = UiFont::get(cx);
        let font_size = self.template.font_size;
        let text = window.text_system();
        let cell = text
            .advance(
                text.resolve_font(&mono_font(&self.template)),
                px(font_size),
                'm',
            )
            .map_or(font_size * 0.6, |advance| f32::from(advance.width));
        let line = (font_size * self.template.line_height).round();
        // Beside the terminal, the card's 10 and the view's 6 on each side; above and below it,
        // the header, the card's 6 under it and the view's 6 on each side.
        (
            20.0 * cell + 2.0 * (10.0 + 6.0),
            5.0 * line + ui.scale(PANE_HEADER) + 6.0 + 2.0 * 6.0,
        )
    }

    fn pane(
        &self,
        pane: PaneId,
        shown: usize,
        agents: &[Agent],
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let active = pane == self.workspace.active_pane();
        let header = header_shown(self.workspace.tab().panes().len());
        let background = self.pane_ground(pane);
        // The veil cross-fades as the keys go from pane to pane (P5-148a; `dimmed` at rest).
        let veil = self.pane_veil(pane);
        let opacity = self.pane_shown(pane);
        let signal = self.panes[&pane]
            .read(cx)
            .signal_frame(Instant::now(), crate::reduce_motion::on());
        if signal.moving {
            window.request_animation_frame();
        }
        // Around the terminal, keeping it well off the panel's corners (the view adds 6 itself):
        // roomier alone, tighter under a header, whose own height leaves room above.
        let (top, bottom, side) = if header {
            (0.0, 6.0, 10.0)
        } else {
            (8.0, 8.0, 12.0)
        };
        // A step brighter for the active pane among several: [`PANEL_RIM_ACTIVE`] or
        // [`PANEL_RIM`], or between as it changes (P5-148a).
        let rim = self.pane_rim(pane, shown, active);
        // Its chat in place of the terminal, which goes on without being drawn (P5-230).
        let chat = self.chat_in(pane).map(AnyView::from);
        // Or its swarm's table, over a terminal with nothing in it (P5-265).
        let chat = chat.or_else(|| self.swarm_in(pane).map(AnyView::from));
        let chatting = chat.is_some();
        self.panel()
            .bg(background)
            .when(opacity < 1.0, |this| this.opacity(opacity))
            .id(("pane", pane as usize))
            .group(SharedString::from(format!("pane-{pane}")))
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.0))
            .min_h(px(0.0))
            .overflow_hidden()
            .capture_any_mouse_down(
                cx.listener(move |this, _, window, cx| this.focus_pane(pane, window, cx)),
            )
            .when(!chatting, |this| {
                this.on_drop::<ExternalPaths>(cx.listener(move |this, paths, window, cx| {
                    this.focus_pane(pane, window, cx);
                    this.panes[&pane].update(cx, |view, cx| view.drop_files(paths, window, cx));
                }))
            })
            .when(header, |this| {
                this.child(self.pane_header(pane, active, agents, window, cx))
            })
            .children(self.read_only_strip(pane, cx).filter(|_| !chatting))
            .child(match chat {
                Some(chat) => div()
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_hidden()
                    .child(chat.cached(StyleRefinement::default().size_full())),
                None => div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_hidden()
                    .pt(px(top))
                    .pb(px(bottom))
                    .px(px(side))
                    .child(self.panes[&pane].clone())
                    .when(active, |this| {
                        this.children(self.to_tag(pane, (top, bottom, side), agents, window, cx))
                    }),
            })
            .children(self.paused_overlay(pane, cx))
            .child(self.spot(Spot::Pane(pane)))
            // A veil rather than a frame, rounded as the panel: it takes no clicks, so they reach
            // the terminal.
            .when(veil > 0.0, |this| {
                this.child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(px(PANEL_RADIUS))
                        .bg(background.opacity(DIM * veil)),
                )
            })
            .when(signal.glow > 0.0, |this| {
                this.child(signals::rim(signal.glow, self.fg(|t| t.agents_yellow)))
            })
            .child(self.panel_rim(pane, rim))
            .into_any_element()
    }

    /// A pane's header, at the top of its panel; every pane has one (P5-59): kind icon with the
    /// status dot, the name in bold, an agent's session topic faint (see [`session_topic`]) and the
    /// short directory fainter, or for a shell what runs in it (see [`shell_shows`]); crowded, the
    /// topic is cut first (see [`fit_header`]). Then icons to split side by side and one above the
    /// other, zoom and close: the active pane's lit as ever, the others' faint until the pane is
    /// hovered.
    fn pane_header(
        &self,
        pane: PaneId,
        active: bool,
        agents: &[Agent],
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let ui = UiFont::get(cx);
        let scale = ui.scale(1.0);
        let highlight = self.highlight();
        let agent_cwd = match self.workspace.shown(pane) {
            Shown::Agent(name) => agents
                .iter()
                .find(|a| &a.name == name)
                .and_then(|a| a.cwd.clone()),
            _ => None,
        };
        let home = self.home();
        let subject = self.subject(pane, cx);
        let (name, dir) = pane_name(
            &subject,
            agent_cwd.as_deref(),
            home.as_deref(),
            &self.workspace.agents(),
        );
        let view = self.panes[&pane].read(cx);
        let signal = view.signal_frame(Instant::now(), crate::reduce_motion::on());
        let (name, topic) = match &subject {
            Subject::Agent(_) => (
                name,
                view.terminal_title().as_deref().and_then(session_topic),
            ),
            Subject::Shell { program, .. } => {
                ((None, shell_shows(program, &view.shell_programs())), None)
            }
            Subject::Command(_) | Subject::Swarm { .. } | Subject::Empty => (name, None),
        };
        let machine = self.pane_machine(pane);
        // The task a swarm is on (P5-266), and where it reads from.
        let task = match &subject {
            Subject::Swarm { id, .. } => self
                .swarm(id)
                .and_then(|swarm| Some((swarm.task.clone()?, swarm.cwd.clone()))),
            _ => None,
        };
        let mono = mono_font(&self.template);
        let ink = self.fg(|t| t.agents_accent);
        // The room the name and the icons leave in the panel as it was last drawn; until then,
        // the text as it is.
        let drawn = self.spots.borrow().get(&Spot::Pane(pane)).copied();
        let agent = matches!(subject, Subject::Agent(_));
        // The parts of a swarm split into groups (P5-279), in the widest words there is room for.
        let tabs = self.swarm_tabs(pane, cx);
        let mut tabs_as = swarm_part::Tabs::widest(&tabs);
        let mut small = false;
        let (topic, dir) = match drawn {
            Some(bounds) => {
                let width =
                    |text: &str, weight| ui_text_width(window, &ui, text, PANE_HEADER_TEXT, weight);
                let name_width = width(name.0.as_deref().unwrap_or_default(), FontWeight::NORMAL)
                    + width(&name.1, FontWeight::SEMIBOLD);
                let chip = machine.as_deref().map_or(0.0, |machine| {
                    ui_text_width(window, &ui, machine, MACHINE_TEXT, FontWeight::SEMIBOLD)
                        + (2.0 * MACHINE_CHIP_X + MACHINE_DOT + MACHINE_DOT_GAP + PANE_HEADER_GAP)
                            * scale
                });
                let task = task.as_ref().map_or(0.0, |(task, _)| {
                    let mono = UiFont {
                        family: Some(mono.family.clone()),
                        ..ui.clone()
                    };
                    ui_text_width(window, &mono, task, PANE_HEADER_TEXT, FontWeight::SEMIBOLD)
                        + (2.0 * TASK_CHIP_X + PANE_HEADER_GAP) * scale
                });
                let room = f32::from(bounds.size.width)
                    - name_width
                    - chip
                    - task
                    - if signal.bell > 0.0 {
                        (footer_icon::SIZE + PANE_HEADER_GAP) * scale
                    } else {
                        0.0
                    }
                    - (PANE_HEADER_START
                        + BADGE_ICON
                        + 2.0
                        + 3.0 * PANE_HEADER_GAP
                        + 4.0 * PANE_BUTTON
                        + PANE_HEADER_END)
                        * scale;
                // An agent's has the switch to its chat too, its icons alone where its words
                // would not leave the name its place.
                let switch = |small| match agent {
                    true => self.chat_switch_width(small, window, &ui) + PANE_HEADER_GAP * scale,
                    false => 0.0,
                };
                small = agent && room < switch(false);
                let room = room - switch(small);
                let room = match tabs.is_empty() {
                    true => room,
                    false => {
                        let gap = PANE_HEADER_GAP * scale;
                        let wide;
                        (tabs_as, wide) = tabs_as.fit(&tabs, room - gap, window, &ui);
                        room - gap - wide
                    }
                };
                fit_header(
                    topic.as_deref(),
                    dir.as_deref(),
                    room,
                    PANE_HEADER_GAP * scale,
                    |text| width(text, FontWeight::NORMAL),
                )
            }
            None => (topic, dir),
        };
        let now = now();
        let splitting = active && self.split_hanging() == Some(SplitFrom::Pane);
        let side_by_side = match self.popup {
            Some(Popup::Split(side)) => Some(matches!(side, Direction::Left | Direction::Right)),
            _ => None,
        };
        let tint = |lit: bool| {
            if lit {
                self.fg(|t| t.agents_text)
            } else {
                self.fg(|t| t.muted)
            }
        };
        let button = |id: &str, icon: AnyElement, lit: bool| {
            let group = SharedString::from(format!("{id}-{pane}"));
            div()
                .id(SharedString::from(format!("{id}-{pane}")))
                .group(group.clone())
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .size(ui.px(PANE_BUTTON))
                .cursor_pointer()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(ui.px(22.0))
                        .rounded(px(6.0))
                        .when(lit, |button| button.bg(highlight))
                        .group_hover(group, move |style| style.bg(highlight))
                        .child(icon),
                )
        };
        let zoomed = self.workspace.zoomed().is_some();
        // Lit while its panel is open, which hangs from it.
        let split = |id: &str, axis: Axis, side: Direction| {
            let lit = splitting && side_by_side == Some(axis == Axis::Row);
            button(
                id,
                footer_icon::icon(
                    match axis {
                        Axis::Row => Icon::Panes,
                        Axis::Column => Icon::Rows,
                    },
                    tint(lit),
                    scale,
                )
                .into_any_element(),
                lit,
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.ask_split(SplitAsk::Button(side), window, cx)
            }))
        };
        let buttons = div()
            .flex_shrink_0()
            .flex()
            .items_center()
            .when(!active, |buttons| {
                buttons
                    .opacity(PANE_BUTTONS_FAINT)
                    .group_hover(format!("pane-{pane}"), |style| style.opacity(1.0))
            })
            .child(split("split-right", Axis::Row, Direction::Right))
            .child(split("split-down", Axis::Column, Direction::Down))
            .child(
                button(
                    "zoom",
                    footer_icon::icon(
                        if zoomed { Icon::Restore } else { Icon::Zoom },
                        tint(false),
                        scale,
                    )
                    .into_any_element(),
                    false,
                )
                .on_click(
                    cx.listener(|this, _: &ClickEvent, window, cx| this.toggle_zoom(window, cx)),
                ),
            )
            .child(
                button(
                    "close-pane",
                    footer_icon::icon(Icon::Close, tint(false), scale).into_any_element(),
                    false,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.request_close(Closing::Pane(pane), window, cx)
                })),
            );
        // Before them, as faint in the panes the keyboard is not in.
        let switch = self.chat_switch(pane, small, &ui, cx).map(|switch| {
            switch.when(!active, |switch| {
                switch
                    .opacity(PANE_BUTTONS_FAINT)
                    .group_hover(format!("pane-{pane}"), |style| style.opacity(1.0))
            })
        });
        let faint = |text: String, color: Hsla| {
            div()
                .flex_shrink(1.0)
                .min_w(px(0.0))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_color(color)
                .child(text)
        };
        div()
            .relative()
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(ui.px(PANE_HEADER_GAP))
            .h(ui.px(PANE_HEADER))
            .pl(ui.px(PANE_HEADER_START))
            .pr(ui.px(PANE_HEADER_END))
            .text_size(ui.px(PANE_HEADER_TEXT))
            .child(self.badge(pane, agents, now, self.pane_ground(pane), None, BADGE, &ui))
            // Another machine's agent: the machine before its name (P5-122).
            .children(machine.map(|machine| {
                let ink = self.machine_ink();
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(ui.px(MACHINE_DOT_GAP))
                    .h(ui.px(MACHINE_CHIP))
                    .px(ui.px(MACHINE_CHIP_X))
                    .rounded_full()
                    .bg(ink.opacity(MACHINE_GROUND))
                    .whitespace_nowrap()
                    .text_size(ui.px(MACHINE_TEXT))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(ink)
                    .child(div().size(ui.px(MACHINE_DOT)).rounded_full().bg(ink))
                    .child(machine)
            }))
            .child(
                div()
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(self.fg(|t| t.agents_text))
                    .child(grouped(name, self.fg(|t| t.agents_dimmer))),
            )
            .children(task.map(|(task, cwd)| {
                let tip = right_panel::Tip::new("Show on board", &self.theme, &ui);
                div()
                    .id(SharedString::from(format!("swarm-task-{pane}")))
                    .debug_selector(|| "swarm-task".into())
                    .flex_shrink_0()
                    .px(ui.px(TASK_CHIP_X))
                    .rounded(ui.px(6.0))
                    .bg(ink.opacity(0.13))
                    .whitespace_nowrap()
                    .font(mono)
                    .font_weight(FontWeight::SEMIBOLD)
                    .line_height(ui.px(20.0))
                    .text_color(ink)
                    .cursor_pointer()
                    .hover(move |chip| chip.bg(ink.opacity(0.22)))
                    .tooltip(move |_, cx| cx.new(|_| tip.clone()).into())
                    .child(task.clone())
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.show_card(task.clone(), cwd.clone(), window, cx)
                    }))
            }))
            .children(topic.map(|topic| faint(topic, self.fg(|t| t.agents_branch))))
            .children(dir.map(|dir| faint(dir, self.fg(|t| t.agents_dimmer))))
            .children(self.swarm_switch(pane, tabs, tabs_as, &ui, cx))
            .child(div().flex_1())
            .when(signal.bell > 0.0, |header| {
                header.child(footer_icon::posed(
                    Icon::Bell,
                    motion::ring(
                        signal
                            .swing
                            .map(|elapsed| motion::RING.play.mul_f32(elapsed.as_secs_f32() / 0.45)),
                    ),
                    self.fg(|t| t.agents_yellow).opacity(signal.bell),
                    scale,
                ))
            })
            .children(switch)
            .child(buttons)
            .children(signals::bar(signal, self.signal_ink(signal)))
    }

    /// The name tags over the active pane's terminal (P5-77, P5-77c, P5-77d, see `to_tag`), for an
    /// agent corral still lists: who the typing goes to, by the input. `inset` is the room above,
    /// below and beside the terminal's view in what holds it. At rest a faint capsule at the right
    /// of the nearest free row above the cursor: the kind's icon and the agent's whole name. While
    /// the pane is typed in, and not while another window is the active one, a larger one in the
    /// accent in its place: `To`, the icon, the name in bold and the session's topic, cut to the
    /// room the terminal leaves; it slides up as it begins. Nothing in them listens, so the mouse
    /// reaches the terminal.
    fn to_tag(
        &self,
        pane: PaneId,
        (top, bottom, side): (f32, f32, f32),
        agents: &[Agent],
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<Div> {
        let Shown::Agent(name) = self.workspace.shown(pane) else {
            return None;
        };
        let agent = agents.iter().find(|a| &a.name == name)?;
        let ui = UiFont::get(cx);
        let scale = ui.scale(1.0);
        let view = self.panes[&pane].read(cx);
        let (glow, rise, moving) = view.tag_lit(Instant::now());
        let glow = if window.is_window_active() { glow } else { 0.0 };
        if glow > 0.0 && moving {
            window.request_animation_frame();
        }
        // The view keeps its terminal 6 from its own edges.
        let (top, bottom, side) = (top + 6.0, bottom + 6.0, side + 6.0);
        // Across the terminal as the panel was last drawn, less the room at the tag's sides.
        let room = self
            .spots
            .borrow()
            .get(&Spot::Pane(pane))
            .map(|panel| f32::from(panel.size.width) - 2.0 * (side + TO_TAG_END));
        // The kind's icon as a badge has it, smaller.
        let icon = agent.kind.as_deref().and_then(|kind| {
            let color = self.fg(card::brand(kind).color).opacity(0.85);
            Some((kind_icon::of(kind)?, color))
        });
        let text = self.fg(|t| t.agents_text);
        let accent = self.fg(|t| t.agents_accent);
        let ground = hsla(self.theme.terminal().background, 1.0);
        let width = |text: &str, lit: bool, weight| {
            ui_text_width(window, &ui, text, TO_TAG_TEXT[usize::from(lit)], weight)
        };
        // Another machine's agent: the machine after the name (P5-122).
        let machine = self.pane_machine(pane);
        let machine = machine.as_deref();
        let ink = self.machine_ink();
        // How wide a tag is but for its topic: the rim's two points, the room at its ends, `To`
        // and the icon with the gaps after them, the name, and the machine with the gap before it.
        let bare = |lit: bool| {
            let i = usize::from(lit);
            let (start, end) = TO_TAG_PAD[i];
            let gap = TO_TAG_GAP[i];
            let icon = icon.map_or(0.0, |_| TO_TAG_ICON[i] + gap);
            let (to, weight) = if lit {
                let to = width("To", lit, FontWeight::NORMAL) + gap * scale;
                (to, FontWeight::SEMIBOLD)
            } else {
                (0.0, FontWeight::NORMAL)
            };
            let machine = machine.map_or(0.0, |machine| {
                (gap + 2.0 * MACHINE_TAG_X) * scale + width(machine, lit, FontWeight::NORMAL)
            });
            2.0 + (start + end + icon) * scale + to + width(name, lit, weight) + machine
        };
        // On the accent, the lit tag's parts are drawn in the terminal's ground.
        let tag = |label: to_tag::Label| {
            let lit = label.to;
            let i = usize::from(lit);
            let (start, end) = TO_TAG_PAD[i];
            let part = || div().flex_shrink_0();
            div()
                .absolute()
                .h(ui.px(TO_TAG[i]))
                .flex()
                .items_center()
                .gap(ui.px(TO_TAG_GAP[i]))
                .pl(ui.px(start))
                .pr(ui.px(end))
                .rounded_full()
                .border_1()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_size(ui.px(TO_TAG_TEXT[i]))
                .when_some(room, |tag, room| tag.max_w(px(room.max(0.0))))
                .when(lit, |tag| tag.child(part().child("To")))
                .children(icon.map(|(icon, color)| {
                    let color = if lit { ground } else { color };
                    part()
                        .when(!lit, |icon| icon.opacity(TO_TAG_ICON_REST))
                        .child(icon.render(ui.px(TO_TAG_ICON[i]), color))
                }))
                .child(
                    part()
                        .when(lit, |name| {
                            name.font_weight(FontWeight::SEMIBOLD).text_color(ground)
                        })
                        .child(label.name),
                )
                .children(label.machine.map(|machine| {
                    let (words, under) = if lit { (ground, ground) } else { (ink, text) };
                    part()
                        .px(ui.px(MACHINE_TAG_X))
                        .rounded(ui.px(MACHINE_TAG_RADIUS))
                        .bg(under.opacity(MACHINE_TAG_GROUND[i]))
                        .text_color(words)
                        .child(machine)
                }))
                .children(label.topic.map(|topic| part().child(format!("· {topic}"))))
        };
        // A tag at the terminal's right, on the row the view has room for it, `down` points below
        // that; else in the terminal's lower right corner.
        let place = |tag: Div, top: Option<f32>, down: f32| {
            let tag = tag.right(px(TO_TAG_END));
            match top {
                Some(top) => tag.top(px(top + down)),
                None => tag.bottom(px(-down)),
            }
        };
        let on = view.tag_top(bare(false), ui.scale(TO_TAG[0]), TO_TAG_END);
        let rest = place(tag(to_tag::label(name, machine, None, false)), on, 0.0)
            .bg(ground)
            .border_color(text.opacity(TO_TAG_RIM))
            .text_color(self.fg(|t| t.agents_dimmer));
        let lit = (glow > 0.0).then(|| {
            let topic = view.terminal_title().as_deref().and_then(session_topic);
            let mut label = to_tag::label(name, machine, topic.as_deref(), true);
            let taken = bare(true);
            let gap = TO_TAG_GAP[1] * scale;
            let dotted = |topic: &str| width(&format!("· {topic}"), true, FontWeight::NORMAL);
            // The name whole, always; the topic in what it leaves.
            if let (Some(topic), Some(room)) = (&label.topic, room) {
                label.topic = fit_header(Some(topic), None, room - taken, gap, dotted).0;
            }
            let topic = label.topic.as_deref();
            let wide = taken + topic.map_or(0.0, |topic| gap + dotted(topic));
            let on = view.tag_top(wide, ui.scale(TO_TAG[1]), TO_TAG_END);
            place(tag(label), on, rise)
                .bg(accent)
                .border_color(accent)
                .shadow_md()
                .text_color(ground.opacity(TO_TAG_INK))
                .opacity(glow * (1.0 - rise / to_tag::RISE_FROM))
        });
        Some(
            div()
                .absolute()
                .top(px(top))
                .bottom(px(bottom))
                .left(px(side))
                .right(px(side))
                .child(rest)
                .children(lit),
        )
    }

    /// The sidebar's menu of actions, opening upward from its button: new agent and shell, the
    /// list's order and folding, pausing (or resuming) and stopping the active pane's agent, and
    /// Settings. Choosing closes it, as do Esc and a click outside.
    fn actions_menu(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let ui = UiFont::get(cx);
        let theme = &*self.theme;
        let (fold, by_name) = self.sidebar.read(cx).view_state();
        let (stop, can_stop) = sidebar::stop_item(self.workspace.active_agent());
        let paused = self
            .workspace
            .active_agent()
            .is_some_and(|name| self.sidebar.read(cx).paused(name));
        let able = (self.workspace.active_agent())
            .is_none_or(|name| self.sidebar.read(cx).can_pause(name));
        let (pause, can_pause) = sidebar::pause_item(self.workspace.active_agent(), paused, able);
        let keys = |action: &dyn gpui::Action| popover::keys(theme, &ui, &menu::keys(action));
        let sort = |this: &mut Self, by_name: bool, window: &mut Window, cx: &mut Context<Self>| {
            this.close_popup(window, cx);
            this.sidebar.update(cx, |s, cx| s.set_sort(by_name, cx));
        };
        let mut stop = popover::row(
            theme,
            &ui,
            "menu-stop",
            Icon::Stop,
            stop,
            if can_stop { Tone::Danger } else { Tone::Off },
        );
        if can_stop {
            stop = stop.on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                this.close_popup(window, cx);
                this.stop_agent(None, window, cx);
            }));
        }
        let mut pause = popover::row(
            theme,
            &ui,
            "menu-pause",
            if paused { Icon::Resume } else { Icon::Pause },
            pause,
            if can_pause { Tone::Plain } else { Tone::Off },
        );
        if can_pause {
            pause = pause.on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                this.close_popup(window, cx);
                this.pause_active(window, cx);
            }));
        }
        // What starts on This Mac alone: off while another machine is on show, `This Mac` at
        // their right (P5-122). New Agent starts on the machine on show (P5-124): off only while
        // it does not answer, its short status at the right.
        let (on, aside) = local_only::menu_row(self.seats.here());
        let waiting = self
            .remote()
            .and_then(|link| switcher_status(link, Instant::now()).0);
        let (agent_on, agent_aside) = local_only::new_agent_row(self.seats.here(), waiting);
        let only = |id: &'static str,
                    icon: Icon,
                    label: &'static str,
                    shortcut: Option<&dyn gpui::Action>,
                    (on, aside): (bool, Option<String>)| {
            let tone = if on { Tone::Plain } else { Tone::Off };
            let row = popover::row(theme, &ui, id, icon, label, tone);
            match aside {
                Some(aside) => row.child(popover::keys(theme, &ui, &[aside])),
                None => row.children(shortcut.map(&keys)),
            }
        };
        let aside = aside.map(str::to_owned);
        let (left, bottom) = sidebar::menu_anchor(self.collapsed, &ui);
        let panel = popover::panel(theme, &ui)
            .id("actions-menu")
            .absolute()
            .left(left)
            .bottom(bottom)
            .w(ui.px(252.0))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                only(
                    "menu-new-agent",
                    Icon::NewAgent,
                    "New Agent…",
                    Some(&menu::NewAgent),
                    (agent_on, agent_aside),
                )
                .when(agent_on, |row| {
                    row.on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.open_new_agent(Place::Current, window, cx);
                    }))
                }),
            )
            .child(
                only(
                    "menu-new-swarm",
                    Icon::Swarm,
                    "New Swarm…",
                    None,
                    (on, aside.clone()),
                )
                .debug_selector(|| "menu-new-swarm".into())
                .when(on, |row| {
                    row.on_click(
                        cx.listener(|this, _: &ClickEvent, window, cx| this.new_swarm(window, cx)),
                    )
                }),
            )
            .child(
                only(
                    "menu-past-swarms",
                    Icon::Past,
                    "Past Swarms…",
                    None,
                    (on, aside.clone()),
                )
                .debug_selector(|| "menu-past-swarms".into())
                .when(on, |row| {
                    row.on_click(
                        cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.past_swarms(window, cx)
                        }),
                    )
                }),
            )
            .child(
                only(
                    "menu-new-shell",
                    Icon::NewShell,
                    "New Shell",
                    Some(&menu::NewShell),
                    (on, aside.clone()),
                )
                .when(on, |row| {
                    row.on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.close_popup(window, cx);
                        this.new_shell(window, cx);
                    }))
                }),
            )
            .child(
                only(
                    "menu-new-workspace",
                    Icon::NewWorkspace,
                    "New Workspace…",
                    None,
                    (on, aside),
                )
                .when(on, |row| {
                    row.on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.new_workspace(window, cx)
                    }))
                }),
            )
            .child(popover::rule(theme, &ui))
            .child(
                popover::line(theme, &ui, Icon::Sort, "Sort", false).child(
                    popover::choices(theme, &ui)
                        .child(
                            popover::choice(theme, &ui, "sort-status", "Status", !by_name)
                                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                    sort(this, false, window, cx)
                                })),
                        )
                        .child(
                            popover::choice(theme, &ui, "sort-name", "Name", by_name).on_click(
                                cx.listener(move |this, _: &ClickEvent, window, cx| {
                                    sort(this, true, window, cx)
                                }),
                            ),
                        ),
                ),
            )
            .child(
                popover::row(
                    theme,
                    &ui,
                    "menu-fold",
                    Icon::Fold,
                    "Fold Agents",
                    Tone::Plain,
                )
                .child(popover::tick(theme, &ui, fold))
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.close_popup(window, cx);
                    this.sidebar.update(cx, |s, cx| s.toggle_fold(cx));
                })),
            )
            .child(popover::rule(theme, &ui))
            .child(pause)
            .child(stop)
            .child(popover::rule(theme, &ui))
            .child(
                popover::row(
                    theme,
                    &ui,
                    "menu-settings",
                    Icon::Gear,
                    "Settings…",
                    Tone::Plain,
                )
                .child(keys(&menu::OpenSettings))
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.close_popup(window, cx);
                    cx.defer(windows::open_settings);
                })),
            )
            .child(cover());
        // A click outside closes it; nothing is dimmed, as for a menu.
        div()
            .id("actions-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.close_popup(window, cx)),
            )
            .child(panel)
    }

    /// ⌘P (`query` empty) or ⌘⇧P (`>`): the command palette over the window, its field focused.
    /// The same shortcut again closes it; the other one switches to its mode.
    fn toggle_palette(&mut self, query: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.popup == Some(Popup::Palette)
            && let Some(palette) = &self.palette
        {
            let commands = search::mode(palette.input.read(cx).text()).0 == Mode::Commands;
            if commands == query.starts_with('>') {
                self.close_popup(window, cx);
            } else {
                self.set_palette_query(query, window, cx);
            }
            return;
        }
        let colors = text_input::Colors {
            text: self.fg(|t| t.agents_text),
            placeholder: self.fg(|t| t.agents_dimmer),
            cursor: self.fg(|t| t.focus),
            selection: hsla(self.theme.fg(|t| t.focus), 0.3),
            faded: self.theme.is_faded(),
        };
        let placeholder = "Search agents, tabs, settings and commands";
        let input = cx.new(|cx| TextInput::new(query.to_owned(), placeholder, colors, cx));
        cx.subscribe(&input, |this, _, _: &Changed, cx| this.palette_typed(cx))
            .detach();
        let focus = input.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        self.let_go(Some(Popup::Palette));
        self.palette = Some(Palette {
            input,
            index: 0,
            list: ScrollHandle::new(),
            commands: search::commands(&menu::commands()),
            text: None,
            searching: None,
        });
        self.chooser = Chooser::default();
        self.popup = Some(Popup::Palette);
        cx.notify();
    }

    /// `> Commands` and `/ Search text` under the list, or the other shortcut: the field starts
    /// again from `query`.
    fn set_palette_query(&mut self, query: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(palette) = &self.palette else {
            return;
        };
        let input = palette.input.clone();
        input.update(cx, |input, cx| input.set_text(query.to_owned(), cx));
        let focus = input.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        self.palette_typed(cx);
    }

    /// The query changed: the first row selected again, and after `/` a new search of the open
    /// panes once typing pauses, off the UI thread.
    fn palette_typed(&mut self, cx: &mut Context<Self>) {
        let screens: Vec<_> = self
            .text_panes()
            .into_iter()
            .filter_map(|pane| Some((pane, self.panes.get(&pane)?.read(cx).screen()?)))
            .collect();
        let Some(palette) = &mut self.palette else {
            return;
        };
        palette.index = 0;
        palette.list.set_offset(point(px(0.0), px(0.0)));
        let query = palette.input.read(cx).text().to_owned();
        let (mode, needle) = search::mode(&query);
        if mode != Mode::Text || needle.is_empty() {
            palette.text = None;
            palette.searching = None;
            cx.notify();
            return;
        }
        let needle = needle.to_owned();
        palette.searching = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PAUSE).await;
            let looked = needle.clone();
            let panes = cx
                .background_spawn(async move {
                    screens
                        .into_iter()
                        .map(|(pane, screen)| {
                            let screen = screen.lock().unwrap();
                            let (hits, more) = find::hits(&screen.term, &looked, search::PER_PANE);
                            (pane, hits, more)
                        })
                        .filter(|(_, hits, _)| !hits.is_empty())
                        .collect()
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(palette) = &mut this.palette {
                    palette.text = Some(TextResults { needle, panes });
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    /// The panes a text search looks through: every one in the window, the active one first.
    fn text_panes(&self) -> Vec<PaneId> {
        let active = self.workspace.active_pane();
        let mut panes = vec![active];
        panes.extend(
            self.workspace
                .tabs
                .iter()
                .flat_map(|tab| tab.panes())
                .filter(|pane| *pane != active),
        );
        panes
    }

    /// A pane as the text search's group names it: an agent in full, anything else as its tab.
    fn pane_label(&self, pane: PaneId, cx: &Context<Self>) -> String {
        match self.subject(pane, cx) {
            Subject::Agent(name) => name,
            subject => tab_title(&subject, &[]),
        }
    }

    /// The tabs, as the palette lists them: dot, title and count, number and agents, shortcut.
    fn tab_rows(&self, agents: &[Agent], now: f64, cx: &Context<Self>) -> Vec<search::Row> {
        let open = self.workspace.agents();
        let count = self.workspace.tabs.len();
        let tabs = self.workspace.tabs.iter().enumerate();
        tabs.map(|(index, tab)| {
            let panes = tab.panes();
            let mut title = tab_title(&self.subject(tab.active, cx), &open);
            if let Some(more) = more_panes(panes.len()) {
                title = format!("{title} {more}");
            }
            let names: Vec<String> = panes
                .iter()
                .filter_map(|pane| match self.workspace.shown(*pane) {
                    Shown::Agent(name) => Some(name.clone()),
                    _ => None,
                })
                .collect();
            let keys = search::tab_shortcut(index, count)
                .and_then(menu::tab)
                .map(|action| menu::keys(action.as_ref()))
                .unwrap_or_default();
            search::Row {
                target: Target::Tab(index),
                lead: Lead::Dot {
                    color: self.dot_pick(tab.active, agents, now),
                    breathing: false,
                    kind: None,
                },
                title,
                detail: search::tab_detail(index, &names),
                keys,
                hit: None,
                also: String::new(),
            }
        })
        .collect()
    }

    /// The palette's groups for what is typed, its mode, and what the list says when it is empty.
    fn palette_groups(
        &self,
        palette: &Palette,
        cx: &Context<Self>,
    ) -> (Mode, Vec<search::Group>, Option<String>) {
        let query = palette.input.read(cx).text().to_owned();
        let (mode, needle) = search::mode(&query);
        match mode {
            Mode::Everything => {
                let agents = self.sidebar.read(cx).agents();
                let now = now();
                let home = self.home();
                let panel = self.sidebar.read(cx).panel();
                let groups = search::everything(
                    &search::agents(panel, now, home.as_deref()),
                    &search::workspaces(panel),
                    &self.tab_rows(&agents, now, cx),
                    &search::settings(),
                    &palette.commands,
                    needle,
                );
                let empty = search::empty(&groups, needle);
                (mode, groups, empty)
            }
            Mode::Commands => {
                let groups = search::only_commands(&palette.commands, needle);
                let empty = search::empty(&groups, needle);
                (mode, groups, empty)
            }
            // The last search's results until the next one is done, saying what they are for.
            Mode::Text => {
                let Some(text) = &palette.text else {
                    return (mode, Vec::new(), None);
                };
                let groups: Vec<_> = text
                    .panes
                    .iter()
                    .filter(|(pane, ..)| self.panes.contains_key(pane))
                    .filter_map(|(pane, hits, more)| {
                        let rows = hits.iter().enumerate();
                        let rows = rows
                            .map(|(index, hit)| {
                                search::line(*pane, index, &hit.line, hit.range.clone())
                            })
                            .collect();
                        search::pane(&self.pane_label(*pane, cx), rows, *more)
                    })
                    .collect();
                let empty = search::empty(&groups, &text.needle);
                (mode, groups, empty)
            }
        }
    }

    /// Opens a palette row: the agent where it is or by the layout rules, the tab, Settings at the
    /// page, the command as its menu item runs it, or the match in its pane.
    fn run_palette_row(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(palette) = &self.palette else {
            return;
        };
        let (_, groups, _) = self.palette_groups(palette, cx);
        let Some((_, row)) = search::selected(&groups, index) else {
            return;
        };
        let target = row.target.clone();
        let found = match &target {
            Target::Match { pane, index } => palette.text.as_ref().and_then(|text| {
                let (_, hits, _) = text.panes.iter().find(|(p, ..)| p == pane)?;
                Some((text.needle.clone(), hits.get(*index)?.clone()))
            }),
            _ => None,
        };
        self.close_popup(window, cx);
        match target {
            Target::Agent(name) => {
                let metadata = self.sidebar.read(cx).metadata(&name);
                self.show_agent(&name, metadata, window, cx);
            }
            // Up from the Idle shelf, or opened where it is, and in view (P5-201).
            Target::Workspace(name) => self
                .sidebar
                .update(cx, |sidebar, cx| sidebar.reveal_workspace(&name, cx)),
            Target::Tab(index) => self.select_tab(index, window, cx),
            // After this update: opening Settings reads this window.
            Target::Settings(page) => cx.defer(move |cx| windows::open_settings_at(page, cx)),
            // From the focused pane, as a click on the menu item goes.
            Target::Command(name) => {
                let command = menu::commands()
                    .into_iter()
                    .find(|command| command.action.name() == name);
                if let Some(command) = command {
                    window.dispatch_action(command.action, cx);
                }
            }
            Target::Match { pane, .. } => {
                if let (Some((needle, hit)), Some(view)) = (found, self.panes.get(&pane).cloned()) {
                    // What was found is in its terminal.
                    self.show_chat(pane, false, window, cx);
                    self.focus_pane(pane, window, cx);
                    view.update(cx, |view, cx| view.show_match(&needle, &hit, window, cx));
                }
            }
        }
    }

    /// Closes the open chooser, list or palette and gives the keys back to the active pane, or to
    /// the Browser's page when it had them as the popup opened.
    fn close_popup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let back = self.overview_back();
        self.let_go(None);
        self.popup = None;
        self.palette = None;
        self.chooser = Chooser::default();
        self.send = None;
        self.look = None;
        self.new_task = None;
        self.forget_inbox();
        if self.browser.read(cx).owner() == Owner::Page {
            self.browser
                .update(cx, |browser, cx| browser.give_back(window, cx));
            cx.notify();
        } else if let Some(back) = back {
            window.focus(&back, cx);
            self.sync(cx);
        } else {
            self.focus_active(window, cx);
        }
    }

    /// ↑↓ in the new tab or split panel, the Inbox (⌃Tab and ⌃⇧Tab too) or the palette.
    fn move_selection(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        match self.popup {
            Some(popup @ (Popup::NewTab | Popup::Split(_))) => {
                let count = self.chooser_rows(cx).len();
                let index = search::step(self.chooser.index, count, step);
                self.chooser.index = index;
                let child = chooser_child(popup == Popup::NewTab, index);
                self.chooser.list.scroll_to_item(child);
            }
            Some(Popup::Attention) => return self.step_inbox(step, window, cx),
            Some(Popup::Send) => return self.step_send(step, cx),
            Some(Popup::Palette) => {
                let Some(palette) = &self.palette else {
                    return;
                };
                let (_, groups, _) = self.palette_groups(palette, cx);
                let index = search::step(palette.index, search::count(&groups), step);
                let child = search::child(&groups, index);
                if let Some(palette) = &mut self.palette {
                    palette.index = index;
                    palette.list.scroll_to_item(child);
                }
            }
            _ => return,
        }
        cx.notify();
    }

    /// ⏎ in the new tab or split panel, the Inbox (the reply sent, or the pane of an agent that
    /// cannot be answered there) or the palette.
    fn open_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.popup {
            Some(Popup::NewTab | Popup::Split(_)) => {
                let rows = self.chooser_rows(cx);
                let index = self.chooser.index.min(rows.len() - 1);
                self.choose(rows[index].clone(), window, cx)
            }
            Some(Popup::Attention) => self.act_inbox(window, cx),
            Some(Popup::Send) => self.send_selection(window, cx),
            Some(Popup::Palette) => {
                if let Some(index) = self.palette.as_ref().map(|palette| palette.index) {
                    self.run_palette_row(index, window, cx)
                }
            }
            _ => {}
        }
    }

    /// The command palette, under the title bar over the dimmed window: the field, the rows in
    /// their groups, and the hints.
    fn palette_panel(
        &self,
        palette: &Palette,
        rise: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let ui = UiFont::get(cx);
        let (mode, groups, empty) = self.palette_groups(palette, cx);
        let selected = search::selected(&groups, palette.index).map(|(index, _)| index);
        // Nothing to list yet (only `/` typed): the field sits on the hints.
        let listed = !groups.is_empty() || empty.is_some();
        let highlight = self.highlight();
        let rule = hsla(self.theme.fg(|t| t.agents_rule), 0.6);
        let top = title_bar_height(&ui, self.pet.is_some()) + ui.scale(44.0);
        // The list takes what the window has under the field and the hints, up to 470 points.
        let room = f32::from(window.viewport_size().height) - top - ui.scale(48.0 + 34.0 + 24.0);
        let mut list = div()
            .id("palette-list")
            .flex()
            .flex_col()
            .max_h(px(ui.scale(470.0).min(room).max(ui.scale(68.0))))
            .overflow_y_scroll()
            .track_scroll(&palette.list)
            .px(ui.px(6.0))
            .pt(ui.px(6.0))
            .pb(ui.px(8.0));
        if let Some(empty) = empty {
            list = list.child(
                div()
                    .flex()
                    .justify_center()
                    .px(ui.px(16.0))
                    .py(ui.px(28.0))
                    .text_size(ui.px(13.0))
                    .text_color(self.fg(|t| t.agents_dim))
                    .child(empty),
            );
        }
        let mut index = 0;
        for group in groups {
            list = list.child(
                div()
                    .flex()
                    .gap(ui.px(6.0))
                    .px(ui.px(10.0))
                    .pt(ui.px(10.0))
                    .pb(ui.px(4.0))
                    .text_size(ui.px(10.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(self.fg(|t| t.agents_dimmer))
                    .child(group.label)
                    .child(
                        div()
                            .text_color(self.fg(|t| t.agents_border))
                            .child(group.note),
                    ),
            );
            for row in group.rows {
                list = list.child(self.palette_row(row, index, selected == Some(index), &ui, cx));
                index += 1;
            }
        }
        let field = div()
            .flex_shrink_0()
            .h(ui.px(48.0))
            .flex()
            .items_center()
            .gap(ui.px(10.0))
            .pl(ui.px(16.0))
            .pr(ui.px(14.0))
            .border_b_1()
            .border_color(rule)
            .child(footer_icon::icon(
                Icon::Search,
                self.fg(|t| t.agents_dim),
                ui.scale(17.0 / footer_icon::SIZE),
            ))
            .children(mode.chip().map(|chip| {
                div()
                    .flex_shrink_0()
                    .h(ui.px(22.0))
                    .px(ui.px(8.0))
                    .flex()
                    .items_center()
                    .rounded(px(6.0))
                    .bg(highlight)
                    .text_size(ui.px(11.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(self.fg(|t| t.agents_branch))
                    .whitespace_nowrap()
                    .child(chip)
            }))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .text_size(ui.px(15.0))
                    .child(palette.input.clone()),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(ui.px(11.5))
                    .text_color(self.fg(|t| t.agents_border))
                    .child("esc"),
            );
        let key = |key: &'static str| div().text_color(self.fg(|t| t.muted)).child(key);
        let hint = |keys: &'static str, label: &'static str| {
            div().flex().gap(ui.px(4.0)).child(key(keys)).child(label)
        };
        let text = self.fg(|t| t.agents_text);
        let switch = |id: &'static str, keys: &'static str, label: &'static str| {
            hint(keys, label)
                .id(id)
                .cursor_pointer()
                .hover(move |style| style.text_color(text))
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.set_palette_query(keys, window, cx)
                }))
        };
        let footer = div()
            .flex_shrink_0()
            .h(ui.px(34.0))
            .flex()
            .items_center()
            .gap(ui.px(16.0))
            .px(ui.px(16.0))
            .when(listed, |footer| footer.border_t_1().border_color(rule))
            .text_size(ui.px(11.5))
            .text_color(self.fg(|t| t.agents_dimmer))
            .child(hint("↑↓", "Select"))
            .child(hint("↵", mode.enter()))
            .child(div().flex_1())
            .child(switch("palette-commands", ">", "Commands"))
            .child(switch("palette-text", "/", "Search text"));
        let card = div()
            .id("palette")
            .key_context(menu::PALETTE)
            .w_full()
            .max_w(ui.px(600.0))
            .flex()
            .flex_col()
            .rounded(px(12.0))
            .border_1()
            .border_color(self.fg(|t| t.agents_rule))
            .bg(hsla(self.theme.bg(|t| t.agents_bg), 1.0))
            .shadow(vec![BoxShadow {
                color: gpui::black().opacity(self.theme.shade(0.5)),
                offset: point(px(0.0), px(24.0)),
                blur_radius: px(60.0),
                spread_radius: px(0.0),
                inset: false,
            }])
            .text_color(text)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(field)
            .when(listed, |card| card.child(list))
            .child(footer);
        // Only the palette takes clicks while it is open; a click outside closes it.
        div()
            .id("palette-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .flex_col()
            .items_center()
            // Rising to its place as it comes in (P5-148a).
            .pt(px(top + rise))
            .px(ui.px(16.0))
            .bg(gpui::black().opacity(self.theme.shade(0.35)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.close_popup(window, cx)),
            )
            .child(card)
            // It dims the whole window, the Browser's page and all.
            .child(cover())
    }

    /// A palette row: dot or icon, title and detail (or a line of text, its match marked), and
    /// the shortcut; the selected one on the selection's ground, the others on it faintly when
    /// hovered.
    fn palette_row(
        &self,
        row: search::Row,
        index: usize,
        selected: bool,
        ui: &UiFont,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let highlight = self.highlight();
        let scale = ui.scale(1.0);
        // An agent's dot sits on its kind's icon, ringed in the row's ground.
        let ground = if selected {
            highlight
        } else {
            hsla(self.theme.bg(|t| t.agents_bg), 1.0)
        };
        let hovered = (!selected).then(|| {
            let hovered = ground.blend(highlight.opacity(0.5));
            (SharedString::from(PALETTE_ROW), hovered)
        });
        // A starred workspace's name is followed by a small star (P5-201).
        let starred = matches!(row.lead, Lead::Workspace { starred: true });
        let lead = match row.lead {
            Lead::Workspace { .. } => Some(
                footer_icon::icon(Icon::Layers, self.fg(|t| t.agents_accent), scale)
                    .into_any_element(),
            ),
            Lead::Dot {
                color,
                breathing,
                kind,
            } => Some(
                match kind.and_then(|kind| self.kind_icon(&kind, BADGE, ui)) {
                    Some(icon) => self.dotted(
                        icon,
                        (self.fg(color), breathing),
                        ground,
                        hovered,
                        BADGE,
                        ui,
                    ),
                    None => status_dot(self.fg(color), breathing, ui),
                },
            ),
            Lead::Settings(page) => Some(
                footer_icon::icon(page.icon(), self.fg(|t| t.agents_dim), scale).into_any_element(),
            ),
            Lead::Command => Some(
                footer_icon::icon(Icon::Command, self.fg(|t| t.agents_dim), scale)
                    .into_any_element(),
            ),
            Lead::Nothing => None,
        };
        let body = match row.hit {
            Some(hit) => div()
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .font(mono_font(&self.template))
                .text_size(ui.px(12.5))
                .text_color(self.fg(|t| t.agents_branch))
                .child(StyledText::new(row.title).with_highlights([(
                    hit,
                    HighlightStyle {
                        color: Some(self.fg(|t| t.agents_text)),
                        background_color: Some(hsla(self.theme.fg(|t| t.agents_accent), 0.28)),
                        ..Default::default()
                    },
                )])),
            None => div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .items_baseline()
                .gap(ui.px(8.0))
                .overflow_hidden()
                .whitespace_nowrap()
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(ui.px(13.0))
                        .text_color(self.fg(|t| t.agents_text))
                        .child(row.title),
                )
                .when(starred, |body| {
                    body.child(footer_icon::sized(
                        Icon::Star { on: true },
                        self.fg(|t| t.agents_dim),
                        ui.scale(11.5),
                    ))
                })
                .child(
                    div()
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .text_ellipsis()
                        .text_size(ui.px(12.0))
                        .text_color(self.fg(|t| t.agents_dimmer))
                        .child(row.detail),
                ),
        };
        div()
            .id(("palette-row", index))
            .group(PALETTE_ROW)
            .flex_shrink_0()
            .min_h(ui.px(34.0))
            .flex()
            .items_center()
            .gap(ui.px(10.0))
            .px(ui.px(10.0))
            .py(ui.px(5.0))
            .rounded(px(7.0))
            .cursor_pointer()
            .map(|row| {
                if selected {
                    row.bg(highlight)
                } else {
                    row.hover(move |style| style.bg(highlight.opacity(0.5)))
                }
            })
            .children(lead.map(|lead| {
                div()
                    .flex_shrink_0()
                    .w(ui.px(16.0))
                    .flex()
                    .justify_center()
                    .child(lead)
            }))
            .child(body)
            .child(self.keycaps(&row.keys, ui, 20.0, self.highlight()))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.run_palette_row(index, window, cx)
            }))
    }

    /// Where a panel hangs: from the `+`; from the active pane's split button or the title bar's
    /// split icon, as [`split_from`] says; from the Attention bell, under it in the title bar or
    /// beside the strip.
    fn placed(&self, popup: Popup, width: f32, window: &Window, cx: &Context<Self>) -> Placed {
        let ui = UiFont::get(cx);
        let s = ui.scale(1.0);
        let title = title_bar_height(&ui, self.pet.is_some());
        let side = self.sidebar_shown(&ui);
        let viewport = window.viewport_size();
        let rect = |x: f32, y: f32, w: f32, h: f32| Bounds {
            origin: point(px(x), px(y)),
            size: gpui::size(px(w), px(h)),
        };
        let spots = self.spots.borrow();
        let (anchor, how) = match popup {
            Popup::NewTab => (
                // Not drawn yet: where the first tab starts.
                spots
                    .get(&Spot::NewTab)
                    .copied()
                    .unwrap_or_else(|| rect(side + 10.0, 0.0, 0.0, title)),
                Hang::BelowLeft,
            ),
            Popup::Split(direction) if self.split_hanging() == Some(SplitFrom::Pane) => {
                let pane = spots
                    .get(&Spot::Pane(self.workspace.active_pane()))
                    .copied()
                    .unwrap_or_else(|| {
                        let width = f32::from(viewport.width) - side;
                        rect(side, title, width, f32::from(viewport.height) - title)
                    });
                let (right, top) = (f32::from(pane.right()), f32::from(pane.top()));
                // The header's split button for that side, first (side by side) or second (one
                // above the other) of its four at its right end, centred on the header's height.
                let button = PANE_BUTTON * s;
                let before = match direction {
                    Direction::Left | Direction::Right => 4.0,
                    Direction::Up | Direction::Down => 3.0,
                };
                (
                    rect(
                        right - PANE_HEADER_END * s - before * button,
                        top + (PANE_HEADER - PANE_BUTTON) * s / 2.0,
                        button,
                        button,
                    ),
                    Hang::BelowRight,
                )
            }
            Popup::Split(_) => (
                // Not drawn yet: the capsule's first part at the title bar's right end, on the
                // line the capsule drops to (P5-173).
                spots.get(&Spot::Split).copied().unwrap_or_else(|| {
                    let high = CAPSULE_HEIGHT * s;
                    let left = f32::from(viewport.width) - BAR_END - CAPSULE * s;
                    let drop = bar_drop(&ui, self.pet.is_some());
                    rect(left, (title - high) / 2.0 + drop, CAPSULE_SIDE * s, high)
                }),
                Hang::BelowRight,
            ),
            Popup::Overflow => (
                // Not drawn yet: where the first tab starts.
                spots
                    .get(&Spot::Overflow)
                    .copied()
                    .unwrap_or_else(|| rect(side + BAR_END, 0.0, 0.0, title)),
                Hang::BelowLeft,
            ),
            _ => {
                if self.collapsed {
                    (
                        rect(0.0, title + RAIL_BELL * s, side, 30.0 * s),
                        Hang::Beside,
                    )
                } else {
                    // Not drawn yet: at the right end of the header row in the title bar.
                    let anchor = spots.get(&Spot::Bell).copied().unwrap_or_else(|| {
                        let bell = 28.0 * s;
                        let right = self.sidebar_width - HEAD_END;
                        rect(right - bell, (title - bell) / 2.0, bell, bell)
                    });
                    (anchor, Hang::BelowLeft)
                }
            }
        };
        popover::hang(anchor, ui.scale(width), how, viewport, s)
    }

    /// The new tab panel (under the `+`: a field, then Shell and Agent…, then the agents that match)
    /// or the split panel (under the split button it hangs from: the side, then the same rows).
    /// The selected row is lit; Esc or a click outside closes it.
    fn chooser_panel(
        &self,
        popup: Popup,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let ui = UiFont::get(cx);
        let s = ui.scale(1.0);
        let theme = &*self.theme;
        let side = match popup {
            Popup::Split(direction) => Some(direction),
            _ => None,
        };
        let placed = self.placed(
            popup,
            if side.is_some() { 316.0 } else { 340.0 },
            window,
            cx,
        );
        let query = self.chooser_query(cx);
        let rows = self.chooser_rows(cx);
        let selected = self.chooser.index.min(rows.len() - 1);
        let agents = self.sidebar.read(cx).agents();
        let none = agents.is_empty();
        let now = now();
        let accent = self.fg(|t| t.agents_accent);
        let dimmer = self.fg(|t| t.agents_dimmer);
        let keys = |action: &dyn gpui::Action| popover::keys(theme, &ui, &menu::keys(action));
        let note = |text: String| {
            div()
                .flex_shrink_0()
                .px(ui.px(9.0))
                .py(ui.px(5.0))
                .text_size(ui.px(12.0))
                .text_color(self.fg(|t| t.agents_dim))
                .child(text)
        };
        let mut list = div()
            .id("chooser-list")
            .flex()
            .flex_col()
            .min_h(px(0.0))
            .overflow_y_scroll()
            .track_scroll(&self.chooser.list)
            .child(popover::heading(theme, &ui, side.map_or("New", open_where)));
        for (index, choice) in rows.iter().enumerate() {
            let lit = index == selected;
            let id = ("chooser-row", index);
            let row = match choice {
                Choice::Shell => popover::lead_row(
                    theme,
                    &ui,
                    id,
                    footer_icon::icon(Icon::NewShell, accent, s),
                    lit,
                )
                .child(div().flex_1().child("Shell"))
                .when(side.is_none(), |row| row.child(keys(&menu::NewShell))),
                Choice::NewAgent => popover::lead_row(
                    theme,
                    &ui,
                    id,
                    footer_icon::icon(Icon::NewAgent, accent, s),
                    lit,
                )
                .child(div().flex_1().child("Agent…"))
                .when(side.is_none(), |row| row.child(keys(&menu::NewAgent))),
                Choice::AgentShell => {
                    let supported = crate::agent_shell::supported(&self.new_shell.program);
                    let row = popover::lead_row(
                        theme,
                        &ui,
                        id,
                        footer_icon::icon(Icon::NewShell, accent, s),
                        lit,
                    )
                    .h(ui.px(48.0))
                    .child(
                        div().flex_1().flex().flex_col().child("Agent shell").child(
                            div()
                                .text_size(ui.px(11.0))
                                .text_color(dimmer)
                                .child("claude, codex, pi, omp → corral"),
                        ),
                    );
                    if supported {
                        row
                    } else {
                        let tip = BarTip {
                            text: "Agent shell supports only zsh and bash.".into(),
                            keys: String::new(),
                            size: ui.px(11.5),
                            color: self.fg(|t| t.agents_text),
                            dim: dimmer,
                            background: hsla(self.theme.bg(|t| t.agents_bg), 1.0),
                            border: self.fg(|t| t.agents_rule),
                        };
                        row.opacity(0.45)
                            .tooltip(move |_, cx| cx.new(|_| tip.clone()).into())
                    }
                }
                Choice::Agent(name) => {
                    let color = self.fg(dot(&Shown::Agent(name.clone()), &agents, now));
                    let agent = agents.iter().find(|a| &a.name == name);
                    let kind = agent.and_then(|a| a.kind.as_deref());
                    let (ground, hovered) = if lit {
                        (popover::lit(theme), None)
                    } else {
                        let ground = popover::ground(theme);
                        let hovered = ground.blend(popover::lit(theme).opacity(0.6));
                        (ground, Some((popover::ROW_GROUP.into(), hovered)))
                    };
                    let dot = self.agent_mark(kind, color, ground, hovered, &ui);
                    let short = name.rsplit('/').next().unwrap_or(name).to_owned();
                    let project = agent
                        .map(|agent| self.sidebar.read(cx).panel().group(agent))
                        .unwrap_or_default()
                        .to_owned();
                    popover::lead_row(theme, &ui, id, dot, lit)
                        .child(
                            div()
                                .flex_shrink(1.0)
                                .min_w(px(0.0))
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(short),
                        )
                        .when(!project.is_empty(), |row| {
                            row.child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(ui.px(12.0))
                                    .text_color(dimmer)
                                    .child(project),
                            )
                        })
                        .child(div().flex_1())
                        .when(self.workspace.find(name).is_some(), |row| {
                            row.child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(ui.px(12.0))
                                    .text_color(dimmer)
                                    .child("Move here"),
                            )
                        })
                }
            };
            let choice = choice.clone();
            list = list.child(row.on_click(cx.listener(
                move |this, _: &ClickEvent, window, cx| this.choose(choice.clone(), window, cx),
            )));
            // The new tab panel names the agents' group; the split panel lists them straight on.
            if index == 2 && side.is_none() {
                list = list.child(popover::heading(theme, &ui, "Agents").pt(ui.px(10.0)));
            }
        }
        if none {
            list = list.child(note("No agents to open here.".into()));
        } else if rows.len() == 3 {
            list = list.child(note(format!("No agents match “{}”", query.trim())));
        }
        let mut panel = popover::panel(theme, &ui)
            .id("chooser")
            .absolute()
            .left(px(placed.left))
            .w(px(placed.width))
            .max_h(px(placed.max_height))
            .map(|panel| match (placed.top, placed.bottom) {
                (Some(top), _) => panel.top(px(top)),
                (None, bottom) => panel.bottom(px(bottom.unwrap_or_default())),
            })
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        if let Some(input) = &self.chooser.input {
            panel = panel.child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(ui.px(8.0))
                    .h(ui.px(34.0))
                    .px(ui.px(10.0))
                    .mb(ui.px(4.0))
                    .border_b_1()
                    .border_color(popover::edge_rule(theme))
                    .child(footer_icon::icon(
                        Icon::Search,
                        dimmer,
                        ui.scale(15.0 / footer_icon::SIZE),
                    ))
                    .child(div().flex_1().min_w(px(0.0)).child(input.clone())),
            );
        }
        if let Some(direction) = side {
            panel = panel
                .child(popover::heading(theme, &ui, "Split").pb(ui.px(6.0)))
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .gap(ui.px(6.0))
                        .px(ui.px(4.0))
                        .pb(ui.px(8.0))
                        .children(
                            [
                                Direction::Left,
                                Direction::Right,
                                Direction::Up,
                                Direction::Down,
                            ]
                            .into_iter()
                            .map(|tile| self.split_tile(tile, tile == direction, &ui, cx)),
                        ),
                )
                .child(popover::rule(theme, &ui));
        }
        panel = panel
            .child(list)
            .when(side.is_none(), |panel| {
                panel.child(popover::hints(
                    theme,
                    &ui,
                    &[("↑↓", "move"), ("↩", "open"), ("esc", "close")],
                ))
            })
            .child(cover());
        // A click outside closes it; nothing is dimmed, as for a menu.
        div()
            .id("chooser-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.close_popup(window, cx)),
            )
            .child(panel)
    }

    /// One of the split panel's four sides: a small frame with that half lit, its name and its
    /// shortcut when it has one.
    fn split_tile(
        &self,
        direction: Direction,
        on: bool,
        ui: &UiFont,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (label, action): (&str, &dyn gpui::Action) = match direction {
            Direction::Left => ("Left", &menu::SplitLeft),
            Direction::Right => ("Right", &menu::SplitRight),
            Direction::Up => ("Up", &menu::SplitUp),
            Direction::Down => ("Down", &menu::SplitDown),
        };
        let lit = popover::lit(&self.theme);
        let border = self.fg(|t| t.agents_border);
        let dimmer = self.fg(|t| t.agents_dimmer);
        let (edge, stroke, fill, text) = if on {
            (
                border,
                self.fg(|t| t.agents_branch),
                self.fg(|t| t.agents_accent).opacity(0.55),
                self.fg(|t| t.agents_text),
            )
        } else {
            (
                popover::edge_rule(&self.theme),
                dimmer,
                dimmer.opacity(0.35),
                self.fg(|t| t.agents_dim),
            )
        };
        // The lit half, its outer corners rounded inside the frame's.
        let half = div().absolute().bg(fill);
        let radius = ui.px(3.0);
        let half = match direction {
            Direction::Left => half
                .left_0()
                .top_0()
                .h_full()
                .w(relative(0.5))
                .rounded_l(radius),
            Direction::Right => half
                .right_0()
                .top_0()
                .h_full()
                .w(relative(0.5))
                .rounded_r(radius),
            Direction::Up => half
                .left_0()
                .top_0()
                .w_full()
                .h(relative(0.5))
                .rounded_t(radius),
            Direction::Down => half
                .left_0()
                .bottom_0()
                .w_full()
                .h(relative(0.5))
                .rounded_b(radius),
        };
        div()
            .id(SharedString::from(format!("split-{label}")))
            .flex_1()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(ui.px(5.0))
            .pt(ui.px(8.0))
            .pb(ui.px(6.0))
            .rounded(ui.px(8.0))
            .border_1()
            .border_color(edge)
            .cursor_pointer()
            .when(on, |tile| tile.bg(lit))
            .hover(move |style| style.border_color(border))
            .child(
                div()
                    .relative()
                    .flex_shrink_0()
                    .w(ui.px(34.0))
                    .h(ui.px(24.0))
                    .rounded(ui.px(4.0))
                    .border_1()
                    .border_color(stroke)
                    .child(half),
            )
            .child(div().text_size(ui.px(11.5)).text_color(text).child(label))
            .child(
                div()
                    .h(ui.px(12.0))
                    .text_size(ui.px(10.5))
                    .text_color(dimmer.opacity(0.8))
                    .child(menu::keys(action).concat()),
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.popup = Some(Popup::Split(direction));
                cx.notify();
            }))
    }
}

/// A title bar hover text, with the shortcut after it when there is one.
#[derive(Clone)]
struct BarTip {
    text: SharedString,
    keys: String,
    size: Pixels,
    color: Hsla,
    dim: Hsla,
    background: Hsla,
    border: Hsla,
}

impl Render for BarTip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .relative()
            .flex()
            .gap(px(8.0))
            .px(px(7.0))
            .py(px(3.0))
            .rounded(px(6.0))
            .border_1()
            .border_color(self.border)
            .bg(self.background)
            .shadow_md()
            .text_size(self.size)
            .text_color(self.color)
            .child(self.text.clone())
            .when(!self.keys.is_empty(), |tip| {
                tip.child(div().text_color(self.dim).child(self.keys.clone()))
            })
            .child(cover())
    }
}

/// The status dot's colour for what a pane shows.
fn dot(shown: &Shown, agents: &[Agent], now: f64) -> Pick {
    match shown {
        Shown::Agent(name) => match agents.iter().find(|a| &a.name == name) {
            Some(agent) => card::look(Panel::default().shown(agent, now)).color,
            None => |t| t.agents_faint,
        },
        Shown::Shell => |t| t.muted,
        Shown::Empty | Shown::Swarm(_) => |t| t.agents_faint,
    }
}

/// A status dot on its own, where there is no icon to put it on.
fn plain_dot(color: Hsla, ui: &UiFont) -> AnyElement {
    div()
        .flex_shrink_0()
        .size(ui.px(7.0))
        .rounded_full()
        .bg(color)
        .into_any_element()
}

/// A tab's status dot after its title (P5-172): `TAB_BADGE.dot` across, a little below the line's
/// middle to sit on the lower-case letters' middle, breathing while `breathing` as the sidebar's
/// does (a ring widening as it fades, every 1.6 s).
fn tab_status_dot(color: Hsla, breathing: bool, ui: &UiFont) -> AnyElement {
    let dot = div()
        .relative()
        .top(ui.px(TAB_DOT_DROP))
        .flex_shrink_0()
        .size(ui.px(TAB_BADGE.dot))
        .rounded_full()
        .bg(color);
    if !breathing {
        return dot.into_any_element();
    }
    let reach = ui.scale(4.0);
    dot.with_animation(
        "breath",
        Animation::new(Duration::from_millis(1600))
            .repeat_synced()
            .with_max_fps(30.0),
        move |dot, delta| {
            let out = ease_in_out(if delta < 0.5 {
                delta * 2.0
            } else {
                (1.0 - delta) * 2.0
            });
            dot.shadow(vec![BoxShadow {
                color: color.opacity(0.55 * (1.0 - out)),
                offset: point(px(0.0), px(0.0)),
                blur_radius: px(0.0),
                spread_radius: px(reach * out),
                inset: false,
            }])
        },
    )
    .into_any_element()
}

/// Seconds since the epoch, as the agent statuses count them.
fn now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

/// The sidebar's technical lines use the terminal's font.
fn mono_font(options: &Options) -> gpui::Font {
    let mut mono = gpui::font(options.font_family.clone());
    if !options.fallbacks.is_empty() {
        mono.fallbacks = Some(gpui::FontFallbacks::from_fonts(options.fallbacks.clone()));
    }
    mono
}

impl Render for PaddockWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.fill(window, cx);
        self.fill_chats(window, cx);
        self.tell_chats(window, cx);
        self.follow_swarms(window, cx);
        self.leave_inbox(window, cx);
        if self.fading() {
            window.request_animation_frame();
        }
        self.move_on(window, cx);
        self.update_menus(cx);
        // The menu button stays lit while its menu is open.
        let menu_open = self.popup == Some(Popup::Actions);
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.set_menu_open(menu_open, cx));
        // The switcher, and the bell counting every machine's (DESIGN §13 P5-90); none once the
        // last machine is hidden or removed (P5-123).
        let (tabs, elsewhere) = (self.machine_tabs(cx), self.rung_elsewhere(cx));
        // Sliding between the list and the strip, it draws both (P5-148a).
        let (folded, folding) = self.sidebar_fold();
        self.sidebar.update(cx, |sidebar, cx| {
            sidebar.set_machines(tabs, cx);
            sidebar.set_elsewhere(elsewhere, cx);
            sidebar.set_fold(folding.then_some(folded));
        });
        let ui = UiFont::get(cx);
        // Larger interface sizes make the title bar taller; the traffic lights stay centred on it.
        let height = title_bar_height(&ui, self.pet.is_some());
        if self.lights != Some(height) {
            self.lights = Some(height);
            window.set_traffic_light_position(traffic_lights(height));
        }
        // The system's sidebar material shows under the whole window while it is there (P5-95).
        let frosted = self.frosted();
        self.fit_frost(frosted, window, cx);
        // The sidebar's own column, material or not, as far as it has slid.
        let sidebar_column = self.sidebar_column_now(height, window.viewport_size(), &ui);
        // A zoomed pane fills the tab; the split waits underneath. Growing to fill it or going
        // back, the pane is drawn over the split from its place there, the others fading.
        let growing = self.growing();
        let (root, shown) = match (self.workspace.zoomed(), growing) {
            (Some(pane), None) => (Node::Pane(pane), 1),
            _ => {
                let tab = self.workspace.tab();
                (tab.root.clone(), tab.panes().len())
            }
        };
        // The panels drawn, the topmost last, for the active tab to join the one under it (P5-165).
        let panes = match (self.workspace.zoomed(), growing) {
            (Some(pane), None) => vec![pane],
            _ => self.workspace.tab().panes(),
        };
        let drawn = self.drawn(&panes, growing.map(|(pane, _)| pane), shown);
        let agents = self.sidebar.read(cx).agents();
        let now = now();
        // Under the Overview the title bar, the sidebar and the panes only keep their room: drawn,
        // each thing that moves in them would have all of the window drawn again (P5-206). The
        // right sidebar stays, some of its lists would lose their place.
        let covered = self.covered(&panes);
        // A tab switched to fades in as it moves over from its side, its size kept (P5-154).
        let content = if covered {
            div().into_any_element()
        } else {
            self.node(&root, shown, &agents, window, cx)
        };
        let content = match self.tab_look() {
            (1.0, _) => content,
            (opacity, shift) => div()
                .relative()
                .left(px(shift))
                .flex()
                .flex_1()
                .min_w(px(0.0))
                .min_h(px(0.0))
                .opacity(opacity)
                .child(content)
                .into_any_element(),
        };
        let tab =
            div()
                .relative()
                .flex()
                .flex_1()
                .min_w(px(0.0))
                .min_h(px(0.0))
                .child(content)
                .child(self.spot(Spot::Tab))
                .children(growing.map(|(pane, grown)| {
                    self.growing_pane(pane, grown, shown, &agents, window, cx)
                }));
        // The cards stand on the frame, their tops on the title bar's bottom edge, where the pet
        // walks; seams between them, along the right and bottom edges, and after the sidebar or the
        // strip.
        let mut cards = div()
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .flex()
            .gap(px(CARD_GAP))
            .pr(px(CARD_GAP))
            .pb(px(CARD_GAP))
            .pl(px(CARD_GAP))
            .child(tab);
        // The right sidebar as wide as it is laid out, while it shows at all, and how far it has
        // slid out.
        let (opened, sliding) = self.right_slide();
        let right = (opened > 0.0).then(|| self.right.shown(self.right_room(window, cx)));
        let dragging = self.resizing.is_some() || self.right.resizing() || self.splitting.is_some();
        let seams = across(
            f32::from(window.viewport_size().width),
            self.sidebar_now(&ui),
            self.collapsed || folding,
            right.filter(|_| !sliding),
        );
        // The Changes tab follows the focused pane, and reads only while it shows; another
        // machine's panes it does not read (DESIGN §13 P5-90).
        let away = self.seats.here() != 0;
        let follow = if away {
            None
        } else {
            self.follow(&agents, now, cx)
        };
        let kanban = kanban_view::Frame {
            cwd: follow.as_ref().map(|f| f.cwd.clone()),
            shells: self.shell_dirs(cx),
            active: !away && right.is_some() && self.right.tab == RightTab::Kanban,
            width: right.unwrap_or(0.0),
            theme: self.theme.clone(),
            mono: mono_font(&self.template),
            agents: self.local_sidebar().read(cx).seen(),
            said: self.local_sidebar().read(cx).said(),
            corral: self.template.corral.clone(),
            looks: self.looks.ids(),
            queued_answers: self.looks.queued(),
            talks: self.talks(),
            set_up: self.set_up(),
        };
        let cairn = cairn_view::Frame {
            cwd: follow.as_ref().map(|f| f.cwd.clone()),
            active: !away && right.is_some() && self.right.tab == RightTab::Cairn,
            theme: self.theme.clone(),
            mono: mono_font(&self.template),
        };
        let frame = Frame {
            follow,
            active: !away && right.is_some() && self.right.tab == RightTab::Changes,
            width: right.unwrap_or(0.0),
            theme: self.theme.clone(),
            mono: mono_font(&self.template),
        };
        self.changes
            .update(cx, |changes, cx| changes.frame(frame, cx));
        // The Kanban tab follows the same pane's repository unless its menu turned it to another
        // (P5-85), and reads only while it shows.
        self.kanban.update(cx, |view, cx| view.frame(kanban, cx));
        // The Cairn tab follows the same pane's directory, and reads only while it shows.
        self.cairn.update(cx, |view, cx| view.frame(cairn, cx));
        // The right sidebar, a card pushed out from the right edge: the terminal narrows for it.
        if let Some(width) = right {
            let content = match self.right.tab {
                tab @ (RightTab::Changes | RightTab::Kanban | RightTab::Cairn) if away => {
                    self.reads_here(tab, &ui, cx).into_any_element()
                }
                RightTab::Changes => AnyView::from(self.changes.clone())
                    .cached(StyleRefinement::default().size_full())
                    .into_any_element(),
                RightTab::Browser => self.browser.clone().into_any_element(),
                RightTab::Kanban => AnyView::from(self.kanban.clone())
                    .cached(StyleRefinement::default().size_full())
                    .into_any_element(),
                RightTab::Cairn => AnyView::from(self.cairn.clone())
                    .cached(StyleRefinement::default().size_full())
                    .into_any_element(),
            };
            let panel = self.right.render(
                &self.theme,
                &ui,
                content,
                cx.listener(|this, tab: &RightTab, _, cx| {
                    this.right.tab = *tab;
                    this.save_layout(cx);
                    cx.notify();
                }),
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.right.wide = !this.right.wide;
                    cx.notify();
                }),
                cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_right(cx)),
            );
            // Sliding, it is cut where it has got to, its gap coming with it, what it holds laid
            // out as when it is out.
            let card = self.card().flex_shrink_0().h_full().overflow_hidden();
            cards = cards.child(if sliding {
                card.w(px(width * opened))
                    .ml(px(-CARD_GAP * (1.0 - opened)))
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .h_full()
                            .w(px(width - 2.0))
                            .child(panel),
                    )
            } else {
                card.w(px(width)).child(panel)
            });
        }
        let body = div()
            .relative()
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_row()
            .map(|body| match covered {
                true => body.child(div().flex_shrink_0().w(px(self.sidebar_now(&ui)))),
                false => body.child(self.sidebar.clone()),
            })
            .child(cards)
            .children(seams.left_grip.map(|x| self.grip(x, cx)))
            .children(seams.right_grip.map(|x| self.right_grip(x, cx)));
        // The `+N` menu goes once every tab has room again.
        let hidden = match self.popup {
            Some(Popup::Overflow) => self.fit_tabs(window.is_fullscreen(), window, cx).hidden,
            _ => Vec::new(),
        };
        if self.popup == Some(Popup::Overflow) && hidden.is_empty() {
            self.popup = None;
        }
        // One closing fades out under the one on show (P5-148a).
        let leaving = self.leaving_layer(window.is_fullscreen(), window, cx);
        let dialog = self.popup_layer(&hidden, window, cx);
        let (bar, look) = if covered {
            let room = div().flex_shrink_0().h(px(height));
            (room.into_any_element(), None)
        } else {
            let (bar, look) = self.title_bar(&agents, now, window.is_fullscreen(), window, cx);
            (bar.into_any_element(), look)
        };
        ui.apply(div())
            .relative()
            .size_full()
            .flex()
            .flex_col()
            // GPUI's default size, scaled, for text nothing else sizes.
            .text_size(ui.px(16.0))
            .when(!frosted, |root| {
                root.bg(hsla(self.theme.bg(|t| t.agents_bg), 1.0))
            })
            // First, so it lies under the rest.
            .child(self.ground(sidebar_column, frosted, window.viewport_size()))
            .when_some(self.popup, |root, popup| match popup {
                // ⌃Tab and ⌃⇧Tab too.
                Popup::Attention => {
                    root.key_context(format!("{} {}", menu::DIALOG, menu::INBOX).as_str())
                }
                _ => root.key_context(menu::DIALOG),
            })
            .on_action(
                cx.listener(|this, _: &menu::NewTab, window, cx| this.toggle_new_tab(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &menu::NewShell, window, cx| this.new_shell(window, cx)),
            )
            .on_action(cx.listener(|this, _: &menu::SplitRight, window, cx| {
                this.ask_split(SplitAsk::Side(Direction::Right), window, cx)
            }))
            .on_action(cx.listener(|this, _: &menu::SplitDown, window, cx| {
                this.ask_split(SplitAsk::Side(Direction::Down), window, cx)
            }))
            .on_action(cx.listener(|this, _: &menu::SplitLeft, window, cx| {
                this.ask_split(SplitAsk::Side(Direction::Left), window, cx)
            }))
            .on_action(cx.listener(|this, _: &menu::SplitUp, window, cx| {
                this.ask_split(SplitAsk::Side(Direction::Up), window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &menu::ClosePane, window, cx| this.close_pane(window, cx)),
            )
            .on_action(cx.listener(|this, _: &menu::StopAgent, window, cx| {
                this.stop_agent(None, window, cx)
            }))
            .on_action(cx.listener(|this, _: &menu::ShowAttention, window, cx| {
                this.toggle_inbox(window, cx)
            }))
            .on_action(cx.listener(|this, _: &menu::ShowOverview, window, cx| {
                this.toggle_overview(window, cx)
            }))
            // Only while this Mac has a voice hub: the menu's item is off otherwise (P5-209).
            .when(self.local_sidebar().read(cx).has_hub(), |root| {
                root.on_action(cx.listener(|this, _: &menu::ShowVoiceHub, _, cx| {
                    let sidebar = this.local_sidebar().clone();
                    sidebar.update(cx, |sidebar, cx| sidebar.show_hub(cx));
                }))
            })
            .on_action(
                cx.listener(|this, _: &menu::Search, window, cx| {
                    this.toggle_palette("", window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &menu::CommandPalette, window, cx| {
                this.toggle_palette(">", window, cx)
            }))
            .on_action(cx.listener(|this, _: &menu::SelectNext, window, cx| {
                this.move_selection(1, window, cx)
            }))
            .on_action(cx.listener(|this, _: &menu::SelectPrevious, window, cx| {
                this.move_selection(-1, window, cx)
            }))
            .on_action(cx.listener(|this, _: &menu::OpenSelected, window, cx| {
                this.open_selected(window, cx)
            }))
            .on_action(cx.listener(|this, _: &menu::CloseTab, window, cx| {
                let index = this.workspace.active_tab;
                this.close_tab(index, window, cx)
            }))
            .on_action(cx.listener(|this, _: &menu::ToggleFold, _, cx| {
                this.sidebar.update(cx, |s, cx| s.toggle_fold(cx));
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &menu::ToggleSortByName, _, cx| {
                this.sidebar.update(cx, |s, cx| s.toggle_sort(cx));
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &menu::NewWorkspace, window, cx| {
                this.new_workspace(window, cx)
            }))
            .on_action(cx.listener(|this, _: &menu::ToggleSidebar, _, cx| this.toggle_sidebar(cx)))
            .on_action(
                cx.listener(|this, _: &menu::ToggleRightSidebar, _, cx| this.toggle_right(cx)),
            )
            // Dragging the dividers: followed wherever the mouse goes, and let go anywhere.
            .on_drag_move(
                cx.listener(|this, event: &DragMoveEvent<SidebarDrag>, _, cx| {
                    this.resize_sidebar(f32::from(event.event.position.x), cx)
                }),
            )
            .on_drag_move(
                cx.listener(|this, event: &DragMoveEvent<RightDrag>, window, cx| {
                    let room = this.right_room(window, cx);
                    if this.right.drag(room, f32::from(event.event.position.x)) {
                        cx.notify();
                    }
                }),
            )
            .on_drag_move(
                cx.listener(|this, event: &DragMoveEvent<SplitDrag>, _, cx| {
                    this.drag_seam(event.event.position, cx)
                }),
            )
            .capture_any_mouse_up(cx.listener(|this, _, _, cx| {
                this.finish_resize(cx);
                this.finish_right_resize(cx);
                this.finish_seam(cx);
            }))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.finish_resize(cx);
                    this.finish_right_resize(cx);
                    this.finish_seam(cx);
                }),
            )
            .on_action(cx.listener(|_, _: &menu::Minimize, window, _| window.minimize_window()))
            .on_action(cx.listener(|_, _: &menu::Zoom, window, _| window.zoom_window()))
            .on_action(
                cx.listener(|this, _: &menu::ZoomPane, window, cx| this.toggle_zoom(window, cx)),
            )
            .on_action(cx.listener(|this, _: &menu::IncreaseFontSize, _, cx| this.zoom_font(1, cx)))
            .on_action(
                cx.listener(|this, _: &menu::DecreaseFontSize, _, cx| this.zoom_font(-1, cx)),
            )
            .on_action(cx.listener(|this, _: &menu::ResetFontSize, _, cx| this.zoom_font(0, cx)))
            .on_action(
                cx.listener(|this, _: &menu::NextTab, window, cx| this.cycle_tab(true, window, cx)),
            )
            .on_action(cx.listener(|this, _: &menu::PreviousTab, window, cx| {
                this.cycle_tab(false, window, cx)
            }))
            .on_action(cx.listener(|this, _: &menu::Tab1, w, cx| this.nth_tab(1, w, cx)))
            .on_action(cx.listener(|this, _: &menu::Tab2, w, cx| this.nth_tab(2, w, cx)))
            .on_action(cx.listener(|this, _: &menu::Tab3, w, cx| this.nth_tab(3, w, cx)))
            .on_action(cx.listener(|this, _: &menu::Tab4, w, cx| this.nth_tab(4, w, cx)))
            .on_action(cx.listener(|this, _: &menu::Tab5, w, cx| this.nth_tab(5, w, cx)))
            .on_action(cx.listener(|this, _: &menu::Tab6, w, cx| this.nth_tab(6, w, cx)))
            .on_action(cx.listener(|this, _: &menu::Tab7, w, cx| this.nth_tab(7, w, cx)))
            .on_action(cx.listener(|this, _: &menu::Tab8, w, cx| this.nth_tab(8, w, cx)))
            .on_action(cx.listener(|this, _: &menu::Tab9, w, cx| this.nth_tab(9, w, cx)))
            .on_action(
                cx.listener(|this, _: &menu::Cancel, window, cx| this.close_popup(window, cx)),
            )
            .child(bar)
            .child(body)
            // Over the panes, under what is drawn over the window: the rim sliding between them,
            // then the active tab's outline where it joins one (P5-165).
            .children(self.rim_layer())
            .children(look.map(|look| self.join_layer(drawn, look, height, &ui)))
            .children(leaving)
            .children(dialog)
            // While a divider is dragged the cursor keeps its shape, and nothing under it
            // reacts.
            .when(dragging, |root| {
                root.child(
                    div()
                        .id("resizing")
                        .absolute()
                        .inset_0()
                        .occlude()
                        .map(|cover| match self.splitting.as_ref().map(|s| s.axis) {
                            Some(Axis::Column) => cover.cursor_row_resize(),
                            _ => cover.cursor_col_resize(),
                        }),
                )
            })
            // The page keeps out of the way while the right sidebar slides.
            .child(self.place_page(right.is_some(), dragging || sliding))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The production window loads sidebar/kanban state: isolate that state and its commands
    /// in a child test process, without changing the environment of the parallel test suite.
    #[gpui::test]
    fn clicking_a_shell_bar_through_the_host_window(cx: &mut gpui::TestAppContext) {
        const CHILD: &str = "PADDOCK_BARCLICK_TEST";
        if std::env::var_os(CHILD).is_none() {
            use std::os::unix::fs::PermissionsExt;
            let dir = std::env::temp_dir().join(format!("paddock-barclick-{}", std::process::id()));
            std::fs::create_dir(&dir).unwrap();
            let corral = dir.join("corral");
            std::fs::write(
                &corral,
                "#!/bin/sh\ncase \"$1\" in\nls) echo '{\"ok\":true,\"agents\":[]}' ;;\n*) echo '{\"ok\":true}' ;;\nesac\n",
            )
            .unwrap();
            std::fs::set_permissions(&corral, std::fs::Permissions::from_mode(0o755)).unwrap();
            let result = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "window::tests::clicking_a_shell_bar_through_the_host_window",
                    "--nocapture",
                ])
                .env(CHILD, &corral)
                .env("HOME", &dir)
                .env("XDG_STATE_HOME", dir.join("state"))
                .env("PATH", &dir)
                .current_dir(&dir)
                .output()
                .unwrap();
            std::fs::remove_dir_all(&dir).unwrap();
            assert!(
                result.status.success(),
                "{}\n{}",
                String::from_utf8_lossy(&result.stdout),
                String::from_utf8_lossy(&result.stderr),
            );
            return;
        }
        cx.update(|cx| cx.bind_keys(menu::bindings()));
        let config = Config {
            mascot_enabled: false,
            ..Config::default()
        };
        for (collapsed, split) in [
            (false, None),
            (true, None),
            (false, Some(Direction::Right)),
            (false, Some(Direction::Down)),
        ] {
            let options = Options {
                corral: std::env::var(CHILD).unwrap(),
                ..crate::view::tests::shell_options()
            };
            let (root, window_cx) = cx.add_window_view(|window, cx| {
                let mut root = PaddockWindow::new(
                    &config,
                    Theme::from_config(&config).unwrap(),
                    options,
                    NewShell {
                        program: "/bin/cat".into(),
                        cwd: "/".into(),
                        instance: String::new(),
                        ctl_problem: None,
                    },
                    (Store::skip(None), None),
                    window,
                    cx,
                );
                root.collapsed = collapsed;
                root.motion = moving::Motion::new(collapsed, false);
                root.sidebar
                    .update(cx, |sidebar, cx| sidebar.set_collapsed(collapsed, cx));
                if let Some(direction) = split {
                    let pane = root.workspace.split(direction, Shown::Shell);
                    let view =
                        root.view(pane, crate::view::tests::shell_options().launch, window, cx);
                    root.panes.insert(pane, view);
                }
                root
            });
            let views = root.read_with(window_cx, |root, _| {
                root.workspace
                    .tab()
                    .panes()
                    .iter()
                    .map(|pane| root.panes[pane].clone())
                    .collect::<Vec<_>>()
            });
            for view in views {
                crate::view::tests::check_bar_click(view, window_cx);
            }
        }
    }

    /// Opened over a split with agents listed, the Overview takes the keyboard whatever goes on
    /// behind it; Esc, ⌘⇧O and ⌘W give it back to the pane that had it and leave the panes be; and
    /// an agent chosen in it by the keys opens in a pane (P5-216). In a child process, as the test
    /// above.
    #[gpui::test]
    fn the_overview_gives_the_keyboard_and_the_panes_back(cx: &mut gpui::TestAppContext) {
        const CHILD: &str = "PADDOCK_OVERVIEW_TEST";
        if std::env::var_os(CHILD).is_none() {
            use std::os::unix::fs::PermissionsExt;
            let dir = std::env::temp_dir().join(format!("paddock-overview-{}", std::process::id()));
            std::fs::create_dir(&dir).unwrap();
            let corral = dir.join("corral");
            std::fs::write(
                &corral,
                r#"#!/bin/sh
case "$1 $2" in
"ls "*) echo '{"ok":true,"agents":[{"name":"p/main"},{"name":"p/dev"},{"name":"q/main"}]}' ;;
"status p/main") echo '{"ok":true,"kind":"claude","state":"working","labels":{"role":"controller"},"title":"Merging"}' ;;
"status p/dev") echo '{"ok":true,"kind":"codex","state":"blocked","started_by":{"name":"p/main","instance":"i"},"command":{"text":"cargo test","truncated":true}}' ;;
"status q/main") echo '{"ok":true,"kind":"pi","state":"idle","labels":{"role":"controller"}}' ;;
"history --since") echo "{\"ok\":true,\"now\":$(date +%s),\"agents\":[
{\"name\":\"p/main\",\"started\":$(($(date +%s) - 9000)),\"segments\":[{\"state\":\"working\",\"start\":$(($(date +%s) - 9000)),\"end\":$(($(date +%s) - 60))},{\"state\":\"idle\",\"start\":$(($(date +%s) - 60)),\"end\":null}]},
{\"name\":\"p/old\",\"labels\":{\"task\":\"P1\"},\"started_by\":{\"name\":\"p/main\"},\"started\":$(($(date +%s) - 5000)),\"ended\":$(($(date +%s) - 3000)),\"segments\":[{\"state\":\"blocked\",\"start\":$(($(date +%s) - 5000)),\"end\":$(($(date +%s) - 3000))}]}]}" ;;
*) echo '{"ok":true}' ;;
esac
"#,
            )
            .unwrap();
            std::fs::set_permissions(&corral, std::fs::Permissions::from_mode(0o755)).unwrap();
            let result = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "window::tests::the_overview_gives_the_keyboard_and_the_panes_back",
                    "--nocapture",
                ])
                .env(CHILD, &corral)
                .env("HOME", &dir)
                .env("XDG_STATE_HOME", dir.join("state"))
                .env("PATH", format!("{}:/usr/bin:/bin", dir.display()))
                .current_dir(&dir)
                .output()
                .unwrap();
            std::fs::remove_dir_all(&dir).unwrap();
            assert!(
                result.status.success(),
                "{}\n{}",
                String::from_utf8_lossy(&result.stdout),
                String::from_utf8_lossy(&result.stderr),
            );
            return;
        }
        cx.update(|cx| cx.bind_keys(menu::bindings()));
        let config = Config {
            mascot_enabled: false,
            ..Config::default()
        };
        let options = Options {
            corral: std::env::var(CHILD).unwrap(),
            ..crate::view::tests::shell_options()
        };
        let (root, cx) = cx.add_window_view(|window, cx| {
            let mut root = PaddockWindow::new(
                &config,
                Theme::from_config(&config).unwrap(),
                options,
                NewShell {
                    program: "/bin/cat".into(),
                    cwd: "/".into(),
                    instance: String::new(),
                    ctl_problem: None,
                },
                (Store::skip(None), None),
                window,
                cx,
            );
            let pane = root.workspace.split(Direction::Right, Shown::Shell);
            let view = root.view(pane, crate::view::tests::shell_options().launch, window, cx);
            root.panes.insert(pane, view);
            root.focus_active(window, cx);
            root
        });
        // corral is read on a thread of its own.
        let listed = Instant::now();
        while root.read_with(cx, |root, cx| {
            let agents = &root.sidebar.read(cx).panel().agents;
            agents.iter().filter(|a| a.state.is_some()).count() < 3
        }) {
            assert!(
                listed.elapsed() < Duration::from_secs(20),
                "agents never read"
            );
            std::thread::sleep(Duration::from_millis(20));
            cx.executor().advance_clock(Duration::from_millis(100));
            cx.run_until_parked();
        }
        let panes = |cx: &mut gpui::VisualTestContext| {
            root.read_with(cx, |root, _| {
                let tab = root.workspace.tab();
                (tab.panes(), tab.active, root.workspace.tabs.len())
            })
        };
        let focused = |cx: &mut gpui::VisualTestContext| cx.update(|window, cx| window.focused(cx));
        let (before, had) = (panes(cx), focused(cx).expect("the active pane's"));
        for close in ["escape", "cmd-shift-o", "cmd-w"] {
            cx.simulate_keystrokes("cmd-shift-o");
            root.update_in(cx, |root, window, cx| {
                assert_eq!(root.popup, Some(Popup::Overview));
                // As when an agent behind it ends.
                root.focus_active(window, cx);
            });
            cx.run_until_parked();
            let open = root.read_with(cx, |root, _| root.overview_focus());
            assert_eq!(focused(cx), open);
            assert_ne!(focused(cx).as_ref(), Some(&had));
            cx.simulate_keystrokes(close);
            assert_eq!(root.read_with(cx, |root, _| root.popup), None, "{close}");
            assert_eq!(focused(cx).as_ref(), Some(&had), "{close}");
            assert_eq!(panes(cx), before, "{close}");
        }
        // ↵ with nobody chosen, and ⌘↵ on one without a task file, do nothing.
        cx.simulate_keystrokes("cmd-shift-o enter down down cmd-enter");
        assert_eq!(
            root.read_with(cx, |root, _| root.popup),
            Some(Popup::Overview)
        );
        cx.simulate_keystrokes("enter");
        root.read_with(cx, |root, _| {
            assert_eq!(root.popup, None);
            assert_eq!(root.workspace.active_agent(), Some("p/dev"));
        });
    }

    /// Over a waiting agent's last reply the Inbox shows what it asks: every question, or the
    /// command to its twelfth line, a long line's folds counted; and the way to its pane stays in
    /// the panel however much that is and however small the window (P5-222). An agent whose corral
    /// says neither has none of it, nor has one that no longer waits. In a child process, as the
    /// tests above.
    #[gpui::test]
    fn the_inbox_shows_what_is_asked_and_keeps_the_way_to_the_pane(cx: &mut gpui::TestAppContext) {
        const CHILD: &str = "PADDOCK_INBOX_ASKS_TEST";
        if std::env::var_os(CHILD).is_none() {
            use std::os::unix::fs::PermissionsExt;
            let dir =
                std::env::temp_dir().join(format!("paddock-inbox-asks-{}", std::process::id()));
            std::fs::create_dir(&dir).unwrap();
            let long: Vec<String> = (1..=40).map(|n| format!("echo {n}")).collect();
            let options = serde_json::json!([{"label": "One"}, {"label": "Another"}]);
            let words = "Where should it sit, and why there? ".repeat(40);
            let item = serde_json::json!({"header": "Orb", "question": words, "options": options});
            let command =
                |text: String| serde_json::json!({"command": {"text": text, "truncated": true}});
            for (name, more) in [
                ("lines", command(long.join("\n"))),
                ("wide", command("word ".repeat(600))),
                ("short", command("cargo test".into())),
                (
                    "many",
                    serde_json::json!({"questions": {"items": [&item, &item, &item]}}),
                ),
                ("none", serde_json::json!({})),
            ] {
                let mut status =
                    serde_json::json!({"ok": true, "kind": "claude", "state": "blocked"});
                for (key, value) in more.as_object().unwrap() {
                    status[key] = value.clone();
                }
                std::fs::write(dir.join(name), status.to_string()).unwrap();
            }
            let corral = dir.join("corral");
            std::fs::write(
                &corral,
                r#"#!/bin/sh
case "$1 $2" in
"ls "*) echo '{"ok":true,"agents":[{"name":"p/lines"},{"name":"p/wide"},{"name":"p/short"},{"name":"p/many"},{"name":"p/none"}]}' ;;
"status "*) cat "$HOME/${2#p/}" ;;
*) echo '{"ok":true}' ;;
esac
"#,
            )
            .unwrap();
            std::fs::set_permissions(&corral, std::fs::Permissions::from_mode(0o755)).unwrap();
            let result = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "window::tests::the_inbox_shows_what_is_asked_and_keeps_the_way_to_the_pane",
                    "--nocapture",
                ])
                .env(CHILD, &corral)
                .env("HOME", &dir)
                .env("XDG_STATE_HOME", dir.join("state"))
                .env("PATH", format!("{}:/usr/bin:/bin", dir.display()))
                .current_dir(&dir)
                .output()
                .unwrap();
            std::fs::remove_dir_all(&dir).unwrap();
            assert!(
                result.status.success(),
                "{}\n{}",
                String::from_utf8_lossy(&result.stdout),
                String::from_utf8_lossy(&result.stderr),
            );
            return;
        }
        cx.update(|cx| cx.bind_keys(menu::bindings()));
        let config = Config {
            mascot_enabled: false,
            ..Config::default()
        };
        let options = Options {
            corral: std::env::var(CHILD).unwrap(),
            ..crate::view::tests::shell_options()
        };
        let (root, cx) = cx.add_window_view(|window, cx| {
            PaddockWindow::new(
                &config,
                Theme::from_config(&config).unwrap(),
                options,
                NewShell {
                    program: "/bin/cat".into(),
                    cwd: "/".into(),
                    instance: String::new(),
                    ctl_problem: None,
                },
                (Store::skip(None), None),
                window,
                cx,
            )
        });
        // corral is read on a thread of its own.
        let until = |cx: &mut gpui::VisualTestContext, state: &str, count: usize| {
            let began = Instant::now();
            while root.read_with(cx, |root, cx| {
                let agents = &root.sidebar.read(cx).panel().agents;
                let of = agents.iter().filter(|a| a.state.as_deref() == Some(state));
                of.count() < count
            }) {
                assert!(began.elapsed() < Duration::from_secs(20), "never {state}");
                std::thread::sleep(Duration::from_millis(20));
                cx.executor().advance_clock(Duration::from_millis(100));
                cx.run_until_parked();
            }
        };
        until(cx, "blocked", 5);
        cx.simulate_keystrokes("cmd-shift-a");
        let select = |cx: &mut gpui::VisualTestContext, name: &str| {
            root.update_in(cx, |root, window, cx| {
                root.select_in_inbox(name, window, cx)
            });
            cx.run_until_parked();
        };
        let there =
            |cx: &mut gpui::VisualTestContext, what: &'static str| cx.debug_bounds(what).is_some();
        for (wide, high) in [(1440.0, 900.0), (700.0, 480.0), (480.0, 340.0)] {
            cx.simulate_resize(size(px(wide), px(high)));
            for name in ["p/lines", "p/wide", "p/short", "p/many"] {
                select(cx, name);
                let panel = cx.debug_bounds("inbox").expect("the panel");
                let button = cx.debug_bounds("inbox-open-prompt").expect("the button");
                let case = format!("{name} at {wide}x{high}: {button:?} in {panel:?}");
                assert!(panel.contains(&button.origin), "{case}");
                assert!(panel.contains(&button.bottom_right()), "{case}");
                assert!(button.size.height >= px(20.0), "{case}");
                assert!(there(cx, "inbox-asked"), "{case}");
            }
            select(cx, "p/lines");
            assert!(there(cx, "inbox-command-11") && !there(cx, "inbox-command-12"));
            assert!(there(cx, "inbox-command-more"));
            select(cx, "p/wide");
            assert!(there(cx, "inbox-command-11") && !there(cx, "inbox-command-12"));
            assert!(there(cx, "inbox-command-more"));
            select(cx, "p/short");
            assert!(there(cx, "inbox-command-0") && !there(cx, "inbox-command-1"));
            assert!(!there(cx, "inbox-command-more"));
            select(cx, "p/many");
            assert!(there(cx, "inbox-question-2") && !there(cx, "inbox-command-0"));
            select(cx, "p/none");
            assert!(!there(cx, "inbox-asked") && there(cx, "inbox-open-prompt"));
        }
        // Answered in its pane, it works on: nothing is asked any more.
        select(cx, "p/short");
        let file = std::path::Path::new(&std::env::var("HOME").unwrap()).join("short");
        let said = std::fs::read_to_string(&file).unwrap();
        std::fs::write(&file, said.replace("blocked", "working")).unwrap();
        until(cx, "working", 1);
        assert!(!there(cx, "inbox-asked") && !there(cx, "inbox-open-prompt"));
    }

    /// The Overview without the window under it, and what it notes as covered.
    struct OverviewAlone(Entity<PaddockWindow>, Rc<Cell<Vec<Bounds<Pixels>>>>);

    impl Render for OverviewAlone {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let panel = self
                .0
                .update(cx, |root, cx| root.overview_panel(window, cx));
            let covers = self.1.clone();
            let read = canvas(
                |_, _, _| {},
                move |_, _, window, _| covers.set(browser::covers(window)),
            );
            div().size_full().children(panel).child(read)
        }
    }

    /// Under the Overview nothing is drawn once it is all there, but a pane that never was
    /// (P5-206); closing, all is back at once. In a child process, as the test above.
    #[gpui::test]
    fn under_the_overview_nothing_is_drawn_once_it_is_all_there(cx: &mut gpui::TestAppContext) {
        const CHILD: &str = "PADDOCK_COVERED_TEST";
        if std::env::var_os(CHILD).is_none() {
            let dir = std::env::temp_dir().join(format!("paddock-covered-{}", std::process::id()));
            std::fs::create_dir(&dir).unwrap();
            let result = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "window::tests::under_the_overview_nothing_is_drawn_once_it_is_all_there",
                    "--nocapture",
                ])
                .env(CHILD, "1")
                .env("HOME", &dir)
                .env("XDG_STATE_HOME", dir.join("state"))
                .env("PATH", "/usr/bin:/bin")
                .current_dir(&dir)
                .output()
                .unwrap();
            std::fs::remove_dir_all(&dir).unwrap();
            assert!(
                result.status.success(),
                "{}\n{}",
                String::from_utf8_lossy(&result.stdout),
                String::from_utf8_lossy(&result.stderr),
            );
            return;
        }
        cx.update(|cx| cx.bind_keys(menu::bindings()));
        let config = Config {
            mascot_enabled: false,
            ..Config::default()
        };
        let options = Options {
            corral: "/usr/bin/false".into(),
            ..crate::view::tests::shell_options()
        };
        let (root, cx) = cx.add_window_view(|window, cx| {
            PaddockWindow::new(
                &config,
                Theme::from_config(&config).unwrap(),
                options,
                NewShell {
                    program: "/bin/cat".into(),
                    cwd: "/".into(),
                    instance: String::new(),
                    ctl_problem: None,
                },
                (Store::skip(None), None),
                window,
                cx,
            )
        });
        let draw = |cx: &mut gpui::VisualTestContext| {
            root.update(cx, |_, cx| cx.notify());
            cx.run_until_parked();
        };
        let covered = |cx: &mut gpui::VisualTestContext| {
            root.read_with(cx, |root, _| root.covered(&root.workspace.tab().panes()))
        };
        draw(cx);
        assert!(!covered(cx));
        cx.simulate_keystrokes("cmd-shift-o");
        let opened = Instant::now();
        while !covered(cx) {
            assert!(opened.elapsed() < Duration::from_secs(20), "never covered");
            std::thread::sleep(Duration::from_millis(20));
            draw(cx);
        }
        // The Browser's page, which nothing drawn can cover, knows all of the window is (P5-264).
        let view = cx.update(|window, _| window.viewport_size());
        let covers = Rc::default();
        cx.draw(Point::default(), view, |_, cx| {
            let alone = OverviewAlone(root.clone(), Rc::clone(&covers));
            cx.new(|_| alone).into_any_element()
        });
        assert_eq!(covers.take(), [Bounds::new(Point::default(), view)]);
        // Where a pane is drawn is noted as it is.
        let pane = root.update(cx, |root, _| {
            let pane = root.workspace.tab().active;
            root.spots
                .borrow_mut()
                .insert(Spot::Pane(pane), Bounds::default());
            pane
        });
        let noted = |cx: &mut gpui::VisualTestContext| {
            root.read_with(cx, |root, _| {
                root.spots.borrow().get(&Spot::Pane(pane)).copied()
            })
        };
        draw(cx);
        assert_eq!(noted(cx), Some(Bounds::default()));
        root.update(cx, |root, _| {
            root.spots.borrow_mut().remove(&Spot::Pane(pane))
        });
        assert!(!covered(cx));
        draw(cx);
        let drawn = noted(cx).unwrap();
        assert!(covered(cx) && drawn != Bounds::default());
        root.update(cx, |root, _| {
            root.spots
                .borrow_mut()
                .insert(Spot::Pane(pane), Bounds::default());
        });
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert_eq!(noted(cx), Some(drawn));
    }

    /// With nobody to list the Overview has a picture, once corral has said so; it goes as an agent
    /// comes, and comes anew after the last has gone (P5-242). In a child process, as the test
    /// above.
    #[gpui::test]
    fn an_overview_with_nobody_on_it_has_a_picture(cx: &mut gpui::TestAppContext) {
        const CHILD: &str = "PADDOCK_PICTURE_TEST";
        if std::env::var_os(CHILD).is_none() {
            let dir = std::env::temp_dir().join(format!("paddock-picture-{}", std::process::id()));
            std::fs::create_dir(&dir).unwrap();
            let result = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "window::tests::an_overview_with_nobody_on_it_has_a_picture",
                    "--nocapture",
                ])
                .env(CHILD, "1")
                .env("HOME", &dir)
                .env("XDG_STATE_HOME", dir.join("state"))
                .env("PATH", "/usr/bin:/bin")
                .current_dir(&dir)
                .output()
                .unwrap();
            std::fs::remove_dir_all(&dir).unwrap();
            assert!(
                result.status.success(),
                "{}\n{}",
                String::from_utf8_lossy(&result.stdout),
                String::from_utf8_lossy(&result.stderr),
            );
            return;
        }
        cx.update(|cx| cx.bind_keys(menu::bindings()));
        let config = Config {
            mascot_enabled: false,
            ..Config::default()
        };
        let options = Options {
            corral: "/usr/bin/false".into(),
            ..crate::view::tests::shell_options()
        };
        let (root, cx) = cx.add_window_view(|window, cx| {
            PaddockWindow::new(
                &config,
                Theme::from_config(&config).unwrap(),
                options,
                NewShell {
                    program: "/bin/cat".into(),
                    cwd: "/".into(),
                    instance: String::new(),
                    ctl_problem: None,
                },
                (Store::skip(None), None),
                window,
                cx,
            )
        });
        let list = |agents: &[&str], cx: &mut gpui::VisualTestContext| {
            let agent = |name: &&str| Agent {
                name: (*name).into(),
                state: Some("idle".into()),
                ..Agent::default()
            };
            let agents = agents.iter().map(agent).collect();
            let sidebar = root.read_with(cx, |root, _| root.local_sidebar().clone());
            sidebar.update(cx, |sidebar, cx| sidebar.poll_listing(agents, cx));
        };
        // Since when it has been there, if it is there to stay.
        let picture = |cx: &mut gpui::VisualTestContext| {
            root.update(cx, |_, cx| cx.notify());
            cx.run_until_parked();
            root.read_with(cx, |root, _| root.overview_pictured())
        };
        let gone = |cx: &mut gpui::VisualTestContext| {
            let began = Instant::now();
            while picture(cx) != (None, 0.0) {
                assert!(began.elapsed() < Duration::from_secs(20), "it stays");
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        cx.simulate_keystrokes("cmd-shift-o");
        assert_eq!(picture(cx), (None, 0.0));
        list(&[], cx);
        let (first, there) = picture(cx);
        assert!(first.is_some() && there == 1.0);
        assert_eq!(picture(cx).0, first);
        list(&["p/dev"], cx);
        assert_eq!(picture(cx).0, None);
        gone(cx);
        list(&[], cx);
        let (again, there) = picture(cx);
        assert!(again > first && there == 1.0);
        cx.simulate_keystrokes("escape");
        gone(cx);
    }

    /// A row of the menu bar's panel opens its agent's pane, on this Mac and on another machine,
    /// whatever popup is open; the way to the Overview opens it, and leaves it when it is open
    /// (P5-217). Without an icon nothing is worked out. In a child process, as the test above.
    #[gpui::test]
    fn the_menu_bars_panel_leads_to_panes_and_to_the_overview(cx: &mut gpui::TestAppContext) {
        const CHILD: &str = "PADDOCK_MENUBAR_TEST";
        if std::env::var_os(CHILD).is_none() {
            use std::os::unix::fs::PermissionsExt;
            let dir = std::env::temp_dir().join(format!("paddock-menubar-{}", std::process::id()));
            std::fs::create_dir(&dir).unwrap();
            // Nothing runs here, and the other machine does not answer.
            for (name, text) in [
                ("corral", "#!/bin/sh\necho '{\"ok\":true,\"agents\":[]}'\n"),
                ("ssh", "#!/bin/sh\nexit 255\n"),
            ] {
                let path = dir.join(name);
                std::fs::write(&path, text).unwrap();
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
            let result = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "window::tests::the_menu_bars_panel_leads_to_panes_and_to_the_overview",
                    "--nocapture",
                ])
                .env(CHILD, dir.join("corral"))
                .env("HOME", &dir)
                .env("XDG_STATE_HOME", dir.join("state"))
                .env("PATH", &dir)
                .current_dir(&dir)
                .output()
                .unwrap();
            std::fs::remove_dir_all(&dir).unwrap();
            assert!(
                result.status.success(),
                "{}\n{}",
                String::from_utf8_lossy(&result.stdout),
                String::from_utf8_lossy(&result.stderr),
            );
            return;
        }
        use crate::{awake, menubar::Go, overview::Who};
        cx.update(|cx| cx.bind_keys(menu::bindings()));
        let config = Config {
            mascot_enabled: false,
            ..Config::parse("[[machines]]\nname = \"box\"\nssh = \"box\"\n").unwrap()
        };
        let options = Options {
            corral: std::env::var(CHILD).unwrap(),
            ..crate::view::tests::shell_options()
        };
        let (root, cx) = cx.add_window_view(|window, cx| {
            PaddockWindow::new(
                &config,
                Theme::from_config(&config).unwrap(),
                options,
                NewShell {
                    program: "/bin/cat".into(),
                    cwd: "/".into(),
                    instance: String::new(),
                    ctl_problem: None,
                },
                (Store::skip(None), None),
                window,
                cx,
            )
        });
        let go = |go: Go, cx: &mut gpui::VisualTestContext| {
            root.update_in(cx, |root, window, cx| {
                root.open_from_menubar(&go, window, cx)
            });
            cx.run_until_parked();
        };
        let shown = |cx: &mut gpui::VisualTestContext| {
            root.read_with(cx, |root, _| {
                let agent = root.workspace.active_agent().map(str::to_owned);
                (root.popup, root.seats.here(), agent)
            })
        };
        let agent = |machine: Option<&str>, name: &str| {
            Go::Agent(Who {
                machine: machine.map(str::to_owned),
                name: name.into(),
            })
        };
        // P5-262: started plainly, paddock opens on the Overview, which says nothing of the agents
        // before corral has answered; Escape leads to the active pane.
        root.update_in(cx, |root, window, cx| {
            assert!(!root.local_sidebar().read(cx).loaded());
            root.show_overview_first(window, cx);
            assert_eq!(root.popup, Some(Popup::Overview));
            assert_eq!(root.overview_shown(cx).sentence, Default::default());
            // The menu bar's panel says what it did.
            assert!(!root.overview_page(cx).sentence.pieces.is_empty());
        });
        let local = root.read_with(cx, |root, _| root.local_sidebar().clone());
        local.update(cx, |sidebar, cx| sidebar.poll_listing(vec![], cx));
        root.read_with(cx, |root, cx| {
            let said = root.overview_shown(cx).sentence;
            assert_eq!(said.pieces[0].0, "All quiet.");
            assert_eq!(said.under, "No agents are running.");
        });
        cx.simulate_keystrokes("escape");
        assert_eq!(shown(cx).0, None);
        root.update_in(cx, |root, window, cx| {
            let pane = &root.panes[&root.workspace.active_pane()];
            assert!(pane.focus_handle(cx).is_focused(window));
        });
        go(agent(None, "p/dev"), cx);
        assert_eq!(shown(cx), (None, 0, Some("p/dev".into())));
        go(Go::Overview, cx);
        assert_eq!(shown(cx).0, Some(Popup::Overview));
        for way in [Go::Overview, Go::More] {
            go(way, cx);
            assert_eq!(shown(cx).0, Some(Popup::Overview));
        }
        go(agent(Some("box"), "w/dev"), cx);
        assert_eq!(shown(cx), (None, 1, Some("w/dev".into())));
        // Working here counts even while looking elsewhere, and the other machine never counts.
        cx.cx.update(|cx| awake::install(&config, cx));
        let (local, remote) = root.read_with(cx, |root, _| {
            (root.local_sidebar().clone(), root.sidebar.clone())
        });
        let work = |sidebar: &Entity<Sidebar>, name: &str, cx: &mut gpui::VisualTestContext| {
            let agent = Agent {
                name: name.into(),
                state: Some("working".into()),
                ..Agent::default()
            };
            sidebar.update(cx, |sidebar, cx| sidebar.poll_listing(vec![agent], cx));
        };
        work(&remote, "w/dev", cx);
        assert!(!cx.cx.read(awake::held));
        work(&local, "p/dev", cx);
        assert!(cx.cx.read(awake::held));
        remote.update(cx, |sidebar, cx| sidebar.poll_listing(vec![], cx));
        assert!(cx.cx.read(awake::held));
        let mut disabled = config.clone();
        disabled.keep_awake = false;
        root.update(cx, |root, cx| root.apply(&disabled, cx));
        assert!(!cx.cx.read(awake::held));
        work(&local, "p/dev", cx);
        assert!(!cx.cx.read(awake::held));
        root.update(cx, |root, cx| root.apply(&config, cx));
        assert!(cx.cx.read(awake::held));
        // Over the Inbox, and from the other machine back to this one.
        cx.simulate_keystrokes("cmd-shift-a");
        assert_eq!(shown(cx).0, Some(Popup::Attention));
        go(agent(None, "p/dev"), cx);
        assert_eq!(shown(cx), (None, 0, Some("p/dev".into())));
        root.update(cx, |root, cx| {
            // Its pane was there already.
            assert_eq!(root.workspace.agent_panes().len(), 1);
            root.tell_menubar(cx);
            assert!(root.menubar_titles.is_none());
        });
        // The machine was removed since the panel listed it.
        go(agent(Some("gone"), "w/dev"), cx);
        assert_eq!(shown(cx), (None, 0, Some("p/dev".into())));

        // P5-220: stand in for the installed icon, without putting one in the user's menu bar.
        let main = cx.update(|window, _| Window::window_handle(window).downcast().unwrap());
        cx.cx.update(|cx| windows::set_main(main, cx));
        let sidebar = root.read_with(cx, |root, _| root.sidebar.clone());
        let list = |state: &str, cx: &mut gpui::VisualTestContext| {
            let mut agent = Agent {
                name: "p/dev".into(),
                state: Some(state.into()),
                cwd: Some("/work/p".into()),
                ..Agent::default()
            };
            agent.labels.insert("role".into(), "controller".into());
            sidebar.update(cx, |sidebar, cx| sidebar.poll_listing(vec![agent], cx));
            cx.run_until_parked();
        };
        let unread = |cx: &mut gpui::VisualTestContext| {
            sidebar.read_with(cx, |sidebar, _| sidebar.panel().unread.contains("p/dev"))
        };
        let off = Config {
            menu_bar_icon: false,
            ..config
        };
        for open in [false, true] {
            list("working", cx);
            // Even an Inbox left open on this reply must not read it behind the scenes.
            if open {
                cx.simulate_keystrokes("cmd-shift-a");
                assert_eq!(shown(cx).0, Some(Popup::Attention));
            }
            let before = shown(cx);
            assert_eq!(before.2.as_deref(), Some("p/dev"));
            cx.update(|window, cx| {
                windows::close_main(window, Some(open), cx);
                assert!(!windows::quitting(cx));
                assert!(windows::hidden(cx));
            });
            list("idle", cx);
            assert!(!cx.cx.read(awake::held));
            assert!(unread(cx));
            list("working", cx);
            assert!(cx.cx.read(awake::held));
            list("idle", cx);
            assert!(!cx.cx.read(awake::held));
            assert!(unread(cx));
            list("idle", cx);
            assert!(unread(cx));
            root.read_with(cx, |root, cx| {
                let panel = root.menubar_look(cx).panel;
                assert_eq!(panel.replies[0].who.name, "p/dev");
                let rows = crate::inbox::rows(sidebar.read(cx).panel(), None, now());
                assert_eq!(rows[0].group, crate::inbox::Group::New);
            });
            root.update(cx, |root, cx| root.apply(&off, cx));
            cx.run_until_parked();
            assert!(!cx.cx.read(windows::hidden));
            assert_eq!(shown(cx), before);
            list("idle", cx);
            assert!(!unread(cx));
        }
        // P5-262: opened again, it shows the Overview, over a reply that stays new until its pane is
        // looked at; a popup left open is there as it was.
        let reopen = |cx: &mut gpui::VisualTestContext| {
            cx.update(|window, cx| windows::close_main(window, Some(false), cx));
            list("working", cx);
            list("idle", cx);
            assert!(unread(cx));
            cx.cx.update(|cx| {
                windows::reopen(cx);
                // Before anything is drawn again.
                let agent = Agent {
                    name: "p/dev".into(),
                    state: Some("idle".into()),
                    ..Agent::default()
                };
                sidebar.update(cx, |sidebar, cx| sidebar.poll_listing(vec![agent], cx));
            });
            cx.run_until_parked();
            assert!(!cx.cx.read(windows::hidden));
        };
        cx.simulate_keystrokes("escape");
        assert_eq!(shown(cx).0, None);
        for _ in 0..2 {
            reopen(cx);
            assert_eq!(shown(cx).0, Some(Popup::Overview));
            list("idle", cx);
            assert!(unread(cx));
            cx.simulate_keystrokes("escape");
            assert_eq!(shown(cx), (None, 0, Some("p/dev".into())));
            list("idle", cx);
            assert!(!unread(cx));
        }
        cx.simulate_keystrokes("cmd-shift-p");
        let left = shown(cx).0;
        assert!(left.is_some_and(|left| left != Popup::Overview));
        reopen(cx);
        assert_eq!(shown(cx).0, left);
        // No icon was made in this run, even though the default setting is on.
        assert!(!cx.simulate_close());
        assert!(cx.cx.read(windows::quitting));
    }

    #[test]
    fn a_shell_opened_from_a_shell_starts_where_that_one_is_while_it_is_there() {
        let fallback = "/where/paddock/started";
        let here = std::env::temp_dir();
        assert_eq!(
            PaddockWindow::start_dir(Some(here.clone()), fallback),
            here.display().to_string()
        );
        let gone = here.join(format!("paddock-gone-{}", std::process::id()));
        assert_eq!(PaddockWindow::start_dir(Some(gone), fallback), fallback);
        assert_eq!(PaddockWindow::start_dir(None, fallback), fallback);
    }

    fn listed(name: &str, state: &str, instance: &str) -> Agent {
        Agent {
            name: name.into(),
            state: Some(state.into()),
            instance: Some(instance.into()),
            ..Agent::default()
        }
    }

    /// Every agent pane of `w`, its attach ended, as attached to `instance` of its agent.
    fn detached(w: &Workspace, instance: Option<&str>) -> Vec<AgentPane> {
        w.agent_panes()
            .into_iter()
            .map(|(pane, name)| AgentPane {
                pane,
                name,
                instance: instance.map(str::to_owned),
                attached: false,
            })
            .collect()
    }

    #[test]
    fn a_shown_agent_that_stopped_closes_its_pane_and_a_shell_takes_its_place() {
        for agents in [vec![], vec![listed("p/a", "exited", "i1")]] {
            let (mut w, only) = Workspace::new(Shown::Agent("p/a".into()));
            let ended = ended_panes(&detached(&w, Some("i1")), &agents);
            assert_eq!(ended, [only]);
            for pane in ended {
                w.close_pane(pane);
            }
            assert_eq!(w.tabs.len(), 1);
            assert_eq!(w.shown(w.active_pane()), &Shown::Shell);
        }
    }

    #[test]
    fn an_ended_agents_panes_close_in_every_tab_and_empty_tabs_with_them() {
        let (mut w, shell) = Workspace::new(Shown::Shell);
        let a = w.split(Direction::Right, Shown::Agent("p/a".into()));
        let again = w.new_tab(Shown::Agent("p/a".into()));
        let b = w.new_tab(Shown::Agent("p/b".into()));
        // p/a has left the list; p/b, in the tab shown, still runs.
        let ended = ended_panes(&detached(&w, None), &[listed("p/b", "idle", "i2")]);
        assert_eq!(ended, [a, again]);
        for pane in ended {
            w.close_pane(pane);
        }
        assert_eq!(w.tabs.len(), 2);
        assert_eq!(w.tabs[0].panes(), [shell]);
        assert_eq!(w.active_pane(), b);
    }

    #[test]
    fn a_restarted_agent_ended_the_instance_its_pane_showed() {
        let (w, pane) = Workspace::new(Shown::Agent("p/a".into()));
        let restarted = [listed("p/a", "starting", "i2")];
        assert_eq!(ended_panes(&detached(&w, Some("i1")), &restarted), [pane]);
        // Without an instance to tell them apart, the name still runs.
        assert!(ended_panes(&detached(&w, None), &restarted).is_empty());
        assert!(ended_panes(&detached(&w, Some("i2")), &restarted).is_empty());
    }

    #[test]
    fn a_paused_agent_has_not_ended() {
        let (w, _) = Workspace::new(Shown::Agent("p/a".into()));
        let paused = Agent {
            paused: true,
            ..listed("p/a", "idle", "i1")
        };
        assert!(ended_panes(&detached(&w, Some("i1")), &[paused]).is_empty());
    }

    #[test]
    fn a_pane_still_attaching_or_attached_is_not_taken_for_ended() {
        // A listing read before its agent started (New Agent, `paddock ctl`) leaves it out.
        let (w, _) = Workspace::new(Shown::Agent("p/new".into()));
        let mut panes = detached(&w, Some("i1"));
        panes[0].attached = true;
        assert!(ended_panes(&panes, &[]).is_empty());
    }

    #[test]
    fn a_restored_pane_whose_agent_is_gone_is_not_kept() {
        // Restoring attaches each saved agent; for one gone the attach ends at once, and the
        // listing then closes the pane rather than leave it saying the agent is gone.
        let (mut w, shell) = Workspace::new(Shown::Shell);
        let gone = w.split(Direction::Right, Shown::Agent("p/gone".into()));
        let kept = w.new_tab(Shown::Agent("p/kept".into()));
        let mut panes = detached(&w, Some("i1"));
        panes[1].attached = true;
        let ended = ended_panes(&panes, &[listed("p/kept", "idle", "i1")]);
        assert_eq!(ended, [gone]);
        w.close_pane(gone);
        assert_eq!(w.tabs[0].panes(), [shell]);
        assert_eq!(w.agents(), ["p/kept"]);
        assert_eq!(w.active_pane(), kept);
    }

    #[test]
    fn a_tab_waits_with_any_of_its_agents_and_is_paused_with_the_one_it_shows() {
        let (mut w, _) = Workspace::new(Shown::Agent("p/a".into()));
        // A split tab: its other pane's agent needs a person; the one it is named after is paused.
        w.split(Direction::Right, Shown::Agent("p/b".into()));
        let shown = w.active_pane();
        w.set_shown(shown, Shown::Agent("p/b".into()));
        w.new_tab(Shown::Shell);
        w.new_tab(Shown::Agent("p/c".into()));
        let paused = |name: &str| Agent {
            paused: true,
            ..listed(name, "idle", "i1")
        };
        let agents = [listed("p/a", "blocked", "i1"), paused("p/b"), paused("p/c")];
        let marks = tab_marks(&w, &agents, &["p/a".into()], &[], 0.0);
        assert_eq!(
            marks,
            [
                TabMarks {
                    waiting: true,
                    paused: true,
                    tone: TabTone::Neutral,
                },
                TabMarks::default(),
                TabMarks {
                    waiting: false,
                    paused: true,
                    tone: TabTone::Neutral,
                },
            ]
        );
        // Another pane of the tab focused, the tab is named after it, and it is not paused.
        w.select_tab(0);
        let other = w.tabs[0].panes()[0];
        w.focus(other);
        let marks = tab_marks(&w, &agents, &[], &[], 0.0);
        assert!(!marks[0].paused);
        assert_eq!(marks[0].tone, TabTone::Waiting);
    }

    #[test]
    fn a_tabs_tone_follows_the_agent_it_is_named_after() {
        let (mut w, _) = Workspace::new(Shown::Agent("p/working".into()));
        for shown in [
            Shown::Agent("p/waiting".into()),
            Shown::Agent("p/replied".into()),
            Shown::Agent("p/failed".into()),
            Shown::Shell,
            Shown::Agent("p/idle".into()),
            Shown::Agent("p/paused".into()),
            Shown::Agent("p/gone".into()),
        ] {
            w.new_tab(shown);
        }
        let agents = [
            listed("p/working", "working", "i1"),
            listed("p/waiting", "blocked", "i1"),
            listed("p/replied", "idle", "i1"),
            Agent {
                error: Some("boom".into()),
                ..listed("p/failed", "idle", "i1")
            },
            listed("p/idle", "idle", "i1"),
            Agent {
                paused: true,
                ..listed("p/paused", "working", "i1")
            },
        ];
        // A reply nobody has read: green while idle, and also for a paused agent it stays neutral.
        let unread = ["p/replied".to_owned(), "p/paused".to_owned()];
        let tones: Vec<TabTone> = tab_marks(&w, &agents, &[], &unread, 0.0)
            .into_iter()
            .map(|marks| marks.tone)
            .collect();
        assert_eq!(
            tones,
            [
                TabTone::Working,
                TabTone::Waiting,
                TabTone::Reply,
                TabTone::Error,
                TabTone::Neutral,
                TabTone::Neutral,
                TabTone::Neutral,
                TabTone::Neutral,
            ]
        );
    }

    #[test]
    fn over_the_material_capsules_are_seen_through_in_the_same_steps() {
        let text = gpui::hsla(0.6, 0.2, 0.9, 1.0);
        let tint = gpui::hsla(0.1, 0.7, 0.6, 1.0);
        // Neutral: the text colour, as faint as a neutral capsule steps towards it.
        for (light, neutral, tinted) in [
            (false, CAPSULE_NEUTRAL, CAPSULE_TINTED),
            (true, CAPSULE_NEUTRAL_LIGHT, CAPSULE_TINTED_LIGHT),
        ] {
            let faces = capsule_faces(text, None, light);
            assert_eq!(faces.rest, text.opacity(neutral[0]));
            assert_eq!(faces.lit, text.opacity(neutral[1]));
            assert_eq!(faces.chosen, text.opacity(neutral[2]));
            assert!(faces.rest.a < faces.lit.a && faces.lit.a < faces.chosen.a);
            // Tinted: the status colour, as strongly as it washes a tinted one.
            let faces = capsule_faces(text, Some(tint), light);
            assert_eq!(faces.rest, tint.opacity(tinted[0]));
            assert_eq!(faces.lit, tint.opacity(tinted[1]));
            assert_eq!(faces.chosen, tint.opacity(tinted[2]));
            // Each a step stronger than the last: the active one stands out of the others.
            assert!(faces.rest.a < faces.lit.a && faces.lit.a < faces.chosen.a);
        }
    }

    /// A dark theme's capsules keep the steps and the name's lift they had; a light one's
    /// (P5-175) are their own.
    #[test]
    fn capsules_keep_their_steps_on_a_dark_theme_and_take_their_own_on_a_light_one() {
        assert_eq!(capsule_steps(false, false), CAPSULE_NEUTRAL);
        assert_eq!(capsule_steps(true, false), CAPSULE_TINTED);
        assert_eq!(name_lift(false), NAME_LIFT);
        assert_eq!(capsule_steps(false, true), CAPSULE_NEUTRAL_LIGHT);
        assert_eq!(capsule_steps(true, true), CAPSULE_TINTED_LIGHT);
        assert_eq!(name_lift(true), NAME_LIFT_LIGHT);
    }

    #[test]
    fn every_capsule_stands_off_the_title_bar_and_reads_in_every_theme() {
        fn luminance(c: Hsla) -> f32 {
            let c = gpui::Rgba::from(c);
            let linear = |v: f32| {
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
        }
        let contrast = |a: Hsla, b: Hsla| {
            let (a, b) = (luminance(a), luminance(b));
            (a.max(b) + 0.05) / (a.min(b) + 0.05)
        };
        for name in crate::preset::Preset::ALL.map(crate::preset::Preset::name) {
            let theme = Theme::from_config(&Config {
                theme: Some(name.into()),
                ..Config::default()
            })
            .unwrap();
            let fg = |pick: Pick| hsla(theme.fg(pick), 1.0);
            let bar = hsla(theme.bg(|t| t.agents_bg), 1.0);
            let text = fg(|t| t.agents_text);
            let muted = fg(|t| t.muted);
            // Each step up is brighter on a dark theme, darker on a light one (P5-175).
            let light = theme.is_light();
            let further = |a: Hsla, b: Hsla| {
                if light {
                    luminance(a) < luminance(b)
                } else {
                    luminance(a) > luminance(b)
                }
            };
            let quiet = muted.blend(text.opacity(name_lift(light)));
            for tone in [
                TabTone::Neutral,
                TabTone::Working,
                TabTone::Waiting,
                TabTone::Reply,
                TabTone::Error,
            ] {
                let tint = tone.color().map(fg);
                let grounds = capsule_grounds(bar, text, tint, light);
                // A capsule at rest is plainly one, and each step up is further from the bar.
                let rest = contrast(grounds.rest, bar);
                assert!(rest >= 1.2, "{name} {tone:?}: rest {rest}");
                assert!(further(grounds.lit, grounds.rest), "{name} {tone:?}");
                assert!(further(grounds.chosen, grounds.rest), "{name} {tone:?}");
                // Its name reads on every ground it takes.
                let quiet = capsule_text(quiet, tint);
                let loud = capsule_text(text, tint);
                for (text, ground) in [
                    (quiet, grounds.rest),
                    (quiet, grounds.lit),
                    (loud, grounds.chosen),
                ] {
                    let ratio = contrast(text, ground);
                    assert!(ratio >= 4.5, "{name} {tone:?}: text {ratio}");
                }
            }
            // The right sidebar's tabs are the neutral capsule over its card, the terminal's
            // ground (P5-82): plainly capsules there too, their labels and icons reading.
            let card = hsla(theme.terminal().background, 1.0);
            let grounds = capsule_grounds(card, text, None, light);
            let rest = contrast(grounds.rest, card);
            assert!(rest >= 1.2, "{name} right tabs: rest {rest}");
            for (what, color, ground, least) in [
                ("label", quiet, grounds.rest, 4.5),
                ("selected label", text, grounds.chosen, 4.5),
                ("icon", fg(|t| t.agents_dim), grounds.rest, 3.0),
                (
                    "selected icon",
                    fg(|t| t.agents_accent),
                    grounds.chosen,
                    3.0,
                ),
            ] {
                let ratio = contrast(color, ground);
                assert!(ratio >= least, "{name} right tabs: {what} {ratio}");
            }
        }
    }

    #[test]
    fn a_paused_agents_dot_is_the_cards_paused_colour() {
        let agent = Agent {
            name: "p/a".into(),
            state: Some("idle".into()),
            paused: true,
            ..Default::default()
        };
        let theme = crate::preset::Theme::default();
        let pick = dot(&Shown::Agent("p/a".into()), &[agent], 0.0);
        let paused = card::look(crate::agents::Status::Paused).color;
        assert_eq!(pick(&theme), paused(&theme));
    }

    #[test]
    fn continuous_window_size_changes_save_once_after_the_last_change() {
        let start = Instant::now();
        let mut pending = WindowSizeSave::default();
        let mut saves = Vec::new();
        for millis in [0, 100, 300, 600, 1099, 1100, 1600] {
            let now = start + Duration::from_millis(millis);
            if millis <= 600 {
                pending.changed(now);
            }
            if pending.take_due(now) {
                saves.push(millis);
            }
        }
        assert_eq!(saves, [1100]);
    }

    #[test]
    fn released_sidebar_width_is_the_same_integer_in_config_and_view() {
        let disk = "# sidebar\nsidebar_width = 380\ntheme = \"tide\"\n";
        for (dragged, expected) in [(312.734_38, 313.0), (312.25, 312.0), (312.5, 313.0)] {
            let mut width = dragged;
            let value = finish_sidebar_width(&mut width);
            let mut draft = Draft::new(Some(disk.into())).unwrap();
            draft.set("sidebar_width", &value);
            let Saved::Written { text, .. } = draft.save(Some(disk)).unwrap().unwrap() else {
                panic!("width was not written");
            };
            assert_eq!(
                text,
                format!("# sidebar\nsidebar_width = {expected}\ntheme = \"tide\"\n")
            );
            assert_eq!(width, expected);
            assert_eq!(Config::parse(&text).unwrap().sidebar_width, width);
        }
    }

    fn shell(program: &str, cwd: &str) -> Subject {
        Subject::Shell {
            program: program.into(),
            cwd: cwd.into(),
        }
    }

    #[test]
    fn agents_show_the_short_name_and_the_group_only_when_another_open_agent_shares_it() {
        let open = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        let short = |s: &str| (None, s.to_owned());
        let grouped = |g: &str, s: &str| (Some(g.to_owned()), s.to_owned());
        // Short whenever no other open agent reads the same, including not being open at all.
        let same_group = open(&["paddock/main", "paddock/dev-fonts"]);
        assert_eq!(agent_name("paddock/main", &same_group), short("main"));
        assert_eq!(agent_name("paddock/main", &[]), short("main"));
        // The same agent in two panes is no clash.
        let twice = open(&["paddock/main", "paddock/main"]);
        assert_eq!(agent_name("paddock/main", &twice), short("main"));
        // Both clashing names get their group, and only they do.
        let clash = open(&["paddock/main", "ranch/main", "ranch/dev-route"]);
        assert_eq!(
            agent_name("paddock/main", &clash),
            grouped("paddock/", "main")
        );
        assert_eq!(agent_name("ranch/main", &clash), grouped("ranch/", "main"));
        assert_eq!(agent_name("ranch/dev-route", &clash), short("dev-route"));
        // The group is everything before the last `/`.
        let deep = open(&["a/b/c", "x/c"]);
        assert_eq!(agent_name("a/b/c", &deep), grouped("a/b/", "c"));
        // Without a group, or with nothing after it, the name is shown whole.
        let solo = open(&["solo", "p/solo"]);
        assert_eq!(agent_name("solo", &solo), short("solo"));
        assert_eq!(agent_name("p/solo", &solo), grouped("p/", "solo"));
        assert_eq!(agent_name("p/", &open(&["p/", "q/"])), short("p/"));
        // The tab keeps the group apart, to draw it faint.
        let agent = Subject::Agent("paddock/main".into());
        assert_eq!(tab_label(&agent, &clash), grouped("paddock/", "main"));
        assert_eq!(tab_label(&agent, &same_group), short("main"));
        assert_eq!(
            tab_label(&shell("/bin/zsh", "/Users/me/paddock"), &clash),
            short("zsh · paddock")
        );
    }

    #[test]
    fn tabs_name_agents_short_unless_that_reads_the_same_as_another() {
        let agent = Subject::Agent("paddock/main".into());
        let open = vec!["paddock/main".to_owned(), "paddock/dev-fonts".to_owned()];
        assert_eq!(tab_title(&agent, &open), "main");
        let clash = vec!["paddock/main".to_owned(), "saddle/main".to_owned()];
        assert_eq!(tab_title(&agent, &clash), "paddock/main");
        // Not open anywhere else, or without a group.
        assert_eq!(tab_title(&agent, &[]), "main");
        assert_eq!(tab_title(&Subject::Agent("solo".into()), &[]), "solo");
    }

    #[test]
    fn tabs_name_shells_by_program_and_directory() {
        let open = [];
        assert_eq!(
            tab_title(&shell("/bin/zsh", "/Users/me/paddock"), &open),
            "zsh · paddock"
        );
        assert_eq!(tab_title(&shell("/bin/zsh", "/tmp/x/"), &open), "zsh · x");
        assert_eq!(tab_title(&shell("fish", "/"), &open), "fish · /");
        assert_eq!(
            tab_title(&Subject::Command("htop -d 5".into()), &open),
            "htop -d 5"
        );
        assert_eq!(tab_title(&Subject::Empty, &open), "empty");
    }

    #[test]
    fn a_split_tab_counts_its_other_panes() {
        assert_eq!(more_panes(1), None);
        assert_eq!(more_panes(2).as_deref(), Some("+1"));
        assert_eq!(more_panes(4).as_deref(), Some("+3"));
    }

    #[test]
    fn a_split_tab_s_stack_tells_how_many_panes_it_holds() {
        assert_eq!(panes_tip(1), None);
        assert_eq!(panes_tip(2).as_deref(), Some("2 panes"));
        assert_eq!(panes_tip(4).as_deref(), Some("4 panes"));
    }

    #[test]
    fn a_tab_centres_what_it_holds_and_counts_its_stack() {
        let near = |a: f32, b: f32| (a - b).abs() < 0.001;
        let around = |panes| tab_chrome(panes, false, false, 1.0);
        // P5-167: the icon 18 in its box a point wider either side, 7 to the 15 title, and the ×'s
        // box and a little clear again kept either side, the same on both. P5-172 adds the 6 pt
        // status dot after the title, 6 clear of it, to every tab but an empty pane's alone.
        let icon = TAB_BADGE.icon + 2.0;
        assert_eq!(TAB_BADGE.icon, 18.0);
        assert_eq!(TAB_BADGE.dot, 6.0);
        assert_eq!(icon, 20.0);
        assert_eq!(1.0 + TAB_GAP, 7.0);
        let dot = TAB_GAP + TAB_BADGE.dot;
        assert_eq!(dot, 12.0);
        assert_eq!(TAB_SIDE, ACTIVE_TAB_END + TAB_CLOSE + 6.0);
        // The room the ×'s box needs is inside the side a tab keeps, so what it holds stays clear
        // of it however wide the title is.
        assert_eq!(TAB_SIDE - (ACTIVE_TAB_END + TAB_CLOSE), 6.0);
        let one = 2.0 * TAB_SIDE + icon + TAB_GAP + dot + 2.0 * TAB_RING;
        assert_eq!(around(1), 92.0);
        assert_eq!(around(1), one);
        // Both sides take alike, so the block centres: at the base width the title gets 180 minus
        // two sides, the icon's box, the room after it and the dot.
        assert_eq!(TAB_WIDTH - around(1), 88.0);
        assert_eq!(
            TAB_WIDTH - 2.0 * TAB_SIDE - icon - TAB_GAP - dot - 2.0 * TAB_RING,
            88.0
        );
        // The × is not part of the title's room: its cross's right end stays about 9 in from the
        // tab's, whether the tab is active or not.
        let cross_end = TAB_RING + ACTIVE_TAB_END + (TAB_CLOSE - TAB_CROSS) / 2.0;
        assert!((cross_end - 9.0).abs() <= 0.25, "{cross_end}");
        // The stack in place of the one icon, as high as it, and no pill after the title.
        let stack = |panes| tab_stack::width(panes) * TAB_BADGE.icon / tab_stack::CARD;
        assert_eq!(TAB_STACK, 1.0);
        assert!(near(around(2) - one, stack(2) - icon));
        assert!(near(around(3) - one, stack(3) - icon));
        // No wider past three cards.
        assert_eq!(around(6), around(3));
        // An empty pane alone is a bare dot and no dot after its title; in a split tab it has a
        // card and a dot like any other.
        assert_eq!(tab_chrome(1, true, false, 1.0), one - icon + 7.0 - dot);
        assert_eq!(tab_chrome(2, true, false, 1.0), around(2));
        // A pause mark follows the dot, another 6 clear of it.
        assert_eq!(
            tab_chrome(1, false, true, 1.0),
            one + TAB_GAP + footer_icon::SIZE * PAUSE_MARK
        );
        // Everything but the ring grows with the interface.
        let ring = 2.0 * TAB_RING;
        assert!(near(
            tab_chrome(3, false, false, 2.0),
            2.0 * (around(3) - ring) + ring
        ));
    }

    #[test]
    fn directories_shorten_to_their_last_part() {
        let home = Some("/Users/me");
        assert_eq!(short_dir("/Users/me", home), "~");
        assert_eq!(short_dir("/Users/me/", home), "~");
        assert_eq!(short_dir("/Users/me/code", home), "~/code");
        assert_eq!(short_dir("/Users/me/code/paddock", home), "~/…/paddock");
        assert_eq!(short_dir("/Users/meow/x", home), "/…/x");
        assert_eq!(short_dir("/tmp", home), "/tmp");
        assert_eq!(short_dir("/", home), "/");
        assert_eq!(short_dir("/Users/me/code", None), "/…/code");
    }

    #[test]
    fn pane_headers_name_agents_as_tabs_do_with_the_short_directory() {
        let home = Some("/Users/me");
        let agent = Subject::Agent("paddock/main".into());
        let open = vec!["paddock/main".to_owned()];
        assert_eq!(
            pane_name(&agent, Some("/Users/me/code/paddock"), home, &open),
            ((None, "main".into()), Some("~/…/paddock".into()))
        );
        let clash = vec!["paddock/main".to_owned(), "ranch/main".to_owned()];
        assert_eq!(
            pane_name(&agent, None, home, &clash),
            ((Some("paddock/".into()), "main".into()), None)
        );
        assert_eq!(
            pane_name(&shell("/bin/zsh", "/Users/me/code"), None, home, &clash),
            ((None, "zsh".into()), Some("~/code".into()))
        );
        assert_eq!(
            pane_name(&Subject::Empty, None, home, &open),
            ((None, "empty".into()), None)
        );
    }

    #[test]
    fn every_pane_has_a_header_one_alone_too() {
        assert!(header_shown(1));
        assert!(header_shown(2));
        assert!(header_shown(3));
    }

    #[test]
    fn a_session_topic_is_the_title_without_its_status_marks() {
        assert_eq!(
            session_topic("✳ P5-59 pane panels"),
            Some("P5-59 pane panels".into())
        );
        assert_eq!(session_topic("⠋ Fixing tests"), Some("Fixing tests".into()));
        assert_eq!(session_topic("◐  Planning"), Some("Planning".into()));
        assert_eq!(session_topic("· 窗格面板"), Some("窗格面板".into()));
        assert_eq!(session_topic("Claude Code"), Some("Claude Code".into()));
        // The marks only lead: later ones are the topic's own.
        assert_eq!(
            session_topic("✶ Ship it · now"),
            Some("Ship it · now".into())
        );
        assert_eq!(session_topic("✳ "), None);
        assert_eq!(session_topic(""), None);
    }

    #[test]
    fn a_shell_header_names_what_runs_in_it_else_the_shell() {
        assert_eq!(shell_shows("/bin/zsh", &[]), "zsh");
        assert_eq!(shell_shows("/bin/zsh", &["cargo".into()]), "cargo");
        assert_eq!(
            shell_shows("/bin/zsh", &["vim".into(), "sleep".into()]),
            "vim"
        );
    }

    #[test]
    fn a_crowded_header_cuts_the_topic_first_then_the_directory() {
        // Eight points a letter.
        let letters = |text: &str| text.chars().count() as f32 * 8.0;
        let fit = |topic: Option<&str>, room: f32| {
            fit_header(topic, Some("~/…/paddock"), room * 8.0, 8.0, letters)
        };
        let dir = Some("~/…/paddock".to_owned());
        // Room for all: whole.
        assert_eq!(
            fit(Some("pane panels"), 40.0),
            (Some("pane panels".into()), dir.clone())
        );
        // The topic shortens in the middle; the directory stays whole.
        assert_eq!(
            fit(Some("pane panels"), 1.0 + 11.0 + 1.0 + 7.0),
            (Some("pan…els".into()), dir.clone())
        );
        // Fewer than three of the topic's letters: it goes, the directory still whole.
        assert_eq!(
            fit(Some("pane panels"), 1.0 + 11.0 + 1.0 + 3.0),
            (None, dir.clone())
        );
        // Then the directory shortens, keeping its end, and goes too.
        assert_eq!(
            fit(Some("pane panels"), 1.0 + 7.0),
            (None, Some("…addock".into()))
        );
        assert_eq!(fit(Some("pane panels"), 2.0), (None, None));
        // No topic: the directory has the room.
        assert_eq!(fit(None, 12.0), (None, dir));
    }

    #[test]
    fn panes_other_than_the_active_one_dim_when_several_show() {
        assert!(!dimmed(1, true));
        // A zoomed pane shows alone: nothing to tell it from.
        assert!(!dimmed(1, false));
        assert!(!dimmed(2, true));
        assert!(dimmed(2, false));
        assert!(dimmed(4, false));
    }

    #[test]
    fn traffic_lights_centre_on_the_title_bar() {
        assert_eq!(traffic_lights(40.0), point(px(14.0), px(13.0)));
        assert_eq!(traffic_lights(54.0), point(px(14.0), px(20.0)));
        assert_eq!(title_bar_height(&UiFont::default(), false), TITLE_BAR);
        // The pet walks at twice its pixel size on the terminal's top edge: the bar makes room.
        assert_eq!(title_bar_height(&UiFont::default(), true), PET_TITLE_BAR);
        let large = UiFont {
            family: None,
            size: 18.0,
        };
        assert!(title_bar_height(&large, false) > TITLE_BAR);
        assert!(title_bar_height(&large, true) > PET_TITLE_BAR);
        let small = UiFont {
            family: None,
            size: 11.0,
        };
        assert_eq!(title_bar_height(&small, false), TITLE_BAR);
        assert_eq!(title_bar_height(&small, true), PET_TITLE_BAR);
    }

    #[test]
    fn the_tabs_give_way_by_the_capsule_across() {
        // The capsule at the title bar's right end: the split button, Search and the right
        // sidebar's switch, with no ring since P5-173; the lines between the parts are drawn over
        // their edges and take no room.
        assert_eq!(CAPSULE, 31.0 + 208.0 + 31.0);
        // The tabs' room gives way by exactly that much as the interface scales.
        let base = tabs_room(1200.0, 300.0, 12.0, 1.0);
        let doubled = tabs_room(1200.0, 300.0, 12.0, 2.0);
        assert_eq!(base - doubled, CAPSULE);
    }

    #[test]
    fn the_title_bar_left_part_is_the_sidebar_or_the_lights_and_the_expand_button() {
        let base = UiFont::default();
        // Expanded: as wide as the sidebar, the divider following it, full screen or not.
        assert_eq!(bar_left(false, false, 300.0, &base), 300.0);
        assert_eq!(bar_left(false, true, 300.0, &base), 300.0);
        assert_eq!(bar_left(false, false, 220.0, &base), 220.0);
        // Collapsed: the traffic lights, the expand button and room after it, whatever the
        // sidebar's width.
        assert_eq!(bar_left(true, false, 300.0, &base), 118.0);
        assert_eq!(bar_left(true, false, 220.0, &base), 118.0);
        // In full screen there are no traffic lights: the button is 12 points in.
        assert_eq!(bar_left(true, true, 300.0, &base), 54.0);
        // The button grows with the interface size; the lights do not.
        let large = UiFont {
            family: None,
            size: 19.5,
        };
        assert_eq!(bar_left(true, false, 300.0, &large), 76.0 + 48.0 + 10.0);
        assert_eq!(bar_left(true, true, 300.0, &large), 12.0 + 48.0 + 10.0);
    }

    #[test]
    fn the_sidebar_column_is_the_sidebar_or_the_strip_under_the_title_bar() {
        let base = UiFont::default();
        let window = size(px(1200.0), px(800.0));
        let column = |top: f32, width: f32| {
            Bounds::new(point(px(0.0), px(top)), size(px(width), px(800.0 - top)))
        };
        // Expanded: the sidebar with the title bar over it, from the window's top edge to its
        // bottom; it follows the divider.
        assert_eq!(
            sidebar_column(false, 300.0, TITLE_BAR, window, &base),
            column(0.0, 300.0)
        );
        assert_eq!(
            sidebar_column(false, 412.0, PET_TITLE_BAR, window, &base),
            column(0.0, 412.0)
        );
        // Collapsed: the strip, whatever the sidebar's width, from the title bar's bottom edge to
        // the window's.
        assert_eq!(
            sidebar_column(true, 300.0, TITLE_BAR, window, &base),
            column(TITLE_BAR, 52.0)
        );
        assert_eq!(
            sidebar_column(true, 412.0, PET_TITLE_BAR, window, &base),
            column(PET_TITLE_BAR, 52.0)
        );
        // It grows with the interface size and starts under the taller title bar.
        let large = UiFont {
            family: None,
            size: 19.5,
        };
        let tall = title_bar_height(&large, false);
        assert_eq!(
            sidebar_column(true, 300.0, tall, window, &large),
            column(tall, 78.0)
        );
    }

    #[test]
    fn over_the_material_the_frame_is_shaded_beside_the_sidebar() {
        let base = UiFont::default();
        let window = size(px(1200.0), px(800.0));
        let right = Bounds::new(point(px(300.0), px(0.0)), size(px(900.0), px(800.0)));
        let whole = Bounds::new(point(px(0.0), px(0.0)), window);
        // Opaque (full screen): the sidebar's colour over its column, the frame beside it.
        let column = sidebar_column(false, 300.0, TITLE_BAR, window, &base);
        assert_eq!(
            under(column, false, window),
            vec![(Under::Sidebar, column), (Under::Frame, right)]
        );
        // Collapsed: title bar, strip and the seam are all the frame (P5-192).
        let strip = sidebar_column(true, 300.0, TITLE_BAR, window, &base);
        assert_eq!(under(strip, false, window), vec![(Under::Frame, whole)]);
        // Frosted: expanded keeps the washed column; collapsed is one shaded frame.
        assert_eq!(
            under(column, true, window),
            vec![(Under::Wash, column), (Under::Shade, right)]
        );
        assert_eq!(under(strip, true, window), vec![(Under::Shade, whole)]);
    }

    #[test]
    fn under_the_material_the_window_is_see_through_and_full_screen_is_opaque() {
        // GPUI's colourless material under the system's (P5-170; on macOS 27 it shows nothing).
        assert_eq!(background(false), WindowBackgroundAppearance::Blurred);
        assert_eq!(background(true), WindowBackgroundAppearance::Opaque);
    }

    #[test]
    fn the_cards_sit_after_a_seam_and_the_grips_take_the_seams() {
        // Expanded: a seam after the sidebar too, on the darker frame (P5-59b); the grips take the
        // middle of the seam before each card.
        assert_eq!(
            across(1200.0, 300.0, false, Some(400.0)),
            Across {
                panes: 308.0,
                left_grip: Some(304.0),
                right_grip: Some(788.0),
            }
        );
        assert_eq!(
            across(1200.0, 300.0, false, None),
            Across {
                panes: 308.0,
                left_grip: Some(304.0),
                right_grip: None,
            }
        );
        // Beside the strip: a seam before the card too, and no grip there.
        assert_eq!(
            across(1200.0, 52.0, true, Some(400.0)),
            Across {
                panes: 60.0,
                left_grip: None,
                right_grip: Some(788.0),
            }
        );
    }

    #[test]
    fn only_shells_running_something_make_closing_ask() {
        assert_eq!(close_question(&[], 2, false), None);
        assert_eq!(close_question(&[], 0, true), None);
        let cargo = shell_line("shell · /tmp", &["cargo".to_owned()]);
        assert_eq!(cargo, "shell · /tmp — cargo");
        let one = close_question(&[cargo], 0, false).unwrap();
        assert_eq!(one.message, "End what runs in the shell?");
        assert_eq!(one.confirm, "End Shell");
        assert!(one.detail.starts_with("shell · /tmp — cargo\n\n"));
        assert!(one.detail.contains("The shell closes too."));
        assert!(!one.detail.contains("Agent"));
    }

    #[test]
    fn the_question_lists_every_shell_and_says_agents_only_detach() {
        let shells = vec![
            shell_line("shell · /tmp", &["npm".to_owned(), "sleep".to_owned()]),
            shell_line("shell · /Users/me/code", &["vim".to_owned()]),
        ];
        let quit = close_question(&shells, 1, true).unwrap();
        assert_eq!(
            quit.message,
            "Quit paddock and end what runs in the shells?"
        );
        assert_eq!(quit.confirm, "Quit");
        assert!(quit.detail.contains("The shells close too."));
        assert_eq!(
            close_question(&shells, 0, false).unwrap().confirm,
            "End Shells"
        );
        assert!(
            quit.detail
                .starts_with("shell · /tmp — npm, sleep\nshell · /Users/me/code — vim\n\n")
        );
        assert!(
            quit.detail
                .contains("Agent views only detach; the agents keep running.")
        );
    }

    fn names() -> Vec<String> {
        ["paddock/dev-fonts", "paddock/main", "ranch/test-m2", "solo"]
            .map(String::from)
            .to_vec()
    }

    fn agents_listed(rows: &[Choice]) -> Vec<&str> {
        rows.iter()
            .filter_map(|row| match row {
                Choice::Agent(name) => Some(name.as_str()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn typing_in_the_new_tab_panel_narrows_the_agents_by_name_and_project() {
        let names = names();
        // Nothing typed: the three creation entries first, then every agent, Shell selected.
        let all = choices(&names, "");
        assert_eq!(
            all[..3],
            [Choice::Shell, Choice::NewAgent, Choice::AgentShell]
        );
        assert_eq!(
            agents_listed(&all),
            names.iter().map(String::as_str).collect::<Vec<_>>()
        );
        assert_eq!(first_choice("", &all), 0);
        // By the project, by the name, ignoring case, every word in any order.
        assert_eq!(
            agents_listed(&choices(&names, "PADDOCK")),
            ["paddock/dev-fonts", "paddock/main"]
        );
        assert_eq!(agents_listed(&choices(&names, "m2")), ["ranch/test-m2"]);
        assert_eq!(
            agents_listed(&choices(&names, " main  paddock ")),
            ["paddock/main"]
        );
        // Typing selects the first agent that matches; the creation entries stay.
        let typed = choices(&names, "fonts");
        assert_eq!(
            typed[..3],
            [Choice::Shell, Choice::NewAgent, Choice::AgentShell]
        );
        assert_eq!(first_choice("fonts", &typed), 3);
        // Nothing matches: only the creation entries, Shell selected.
        let none = choices(&names, "zzz");
        assert_eq!(none.len(), 3);
        assert_eq!(first_choice("zzz", &none), 0);
        // Blanks alone are nothing typed.
        assert_eq!(first_choice("  ", &choices(&names, "  ")), 0);
    }

    #[test]
    fn the_split_panel_opens_on_the_side_asked_for_and_says_where() {
        use Direction::*;
        // A pane's split buttons open it on their side, the title bar's icon on Right; each side's
        // shortcut on its own side.
        assert_eq!(
            split_popup(None, SplitAsk::Button(Right)),
            Some(Popup::Split(Right))
        );
        assert_eq!(
            split_popup(Some(Popup::Split(Right)), SplitAsk::Button(Down)),
            Some(Popup::Split(Down))
        );
        assert_eq!(split_popup(None, SplitAsk::Bar), Some(Popup::Split(Right)));
        for side in [Right, Down, Left, Up] {
            assert_eq!(
                split_popup(None, SplitAsk::Side(side)),
                Some(Popup::Split(side))
            );
        }
        // Open on another side, a shortcut switches it; on its own side, it closes it.
        assert_eq!(
            split_popup(Some(Popup::Split(Right)), SplitAsk::Side(Down)),
            Some(Popup::Split(Down))
        );
        assert_eq!(
            split_popup(Some(Popup::Split(Down)), SplitAsk::Side(Down)),
            None
        );
        // From another panel, it takes over.
        assert_eq!(
            split_popup(Some(Popup::NewTab), SplitAsk::Side(Right)),
            Some(Popup::Split(Right))
        );
        // The heading over what to open follows the side.
        assert_eq!(open_where(Right), "Open on the right");
        assert_eq!(open_where(Left), "Open on the left");
        assert_eq!(open_where(Up), "Open above");
        assert_eq!(open_where(Down), "Open below");
    }

    #[test]
    fn the_split_panel_hangs_from_where_it_was_asked_for() {
        use Direction::*;
        use SplitFrom::*;
        // Each button: its own, with headers or without.
        for header in [false, true] {
            assert_eq!(split_from(SplitAsk::Bar, None, header), Bar);
            assert_eq!(split_from(SplitAsk::Bar, Some(Pane), header), Bar);
        }
        assert_eq!(split_from(SplitAsk::Button(Right), None, true), Pane);
        assert_eq!(split_from(SplitAsk::Button(Right), Some(Bar), true), Pane);
        // A shortcut or the menu: the active pane's button when panes have headers, else the
        // title bar's icon.
        for side in [Right, Down, Left, Up] {
            assert_eq!(split_from(SplitAsk::Side(side), None, true), Pane);
            assert_eq!(split_from(SplitAsk::Side(side), None, false), Bar);
        }
        // Switching the side of an open panel leaves it where it hangs.
        assert_eq!(split_from(SplitAsk::Side(Down), Some(Bar), true), Bar);
        assert_eq!(split_from(SplitAsk::Side(Down), Some(Pane), true), Pane);
        // The title bar's icon opens it on Right, as the pane's button does.
        assert_eq!(
            split_popup(Some(Popup::Split(Down)), SplitAsk::Bar),
            Some(Popup::Split(Right))
        );
    }

    #[test]
    fn the_keys_scroll_to_the_selected_row_past_the_headings() {
        // New tab: NEW, Shell, Agent…, Agent shell, AGENTS, then the agents.
        assert_eq!(chooser_child(true, 0), 1);
        assert_eq!(chooser_child(true, 1), 2);
        assert_eq!(chooser_child(true, 2), 3);
        assert_eq!(chooser_child(true, 3), 5);
        // Split: OPEN …, then every row.
        assert_eq!(chooser_child(false, 2), 3);
    }

    /// The header's machine mark and the name tag's machine (P5-122): another machine's agent
    /// pane has them; this Mac's panes, and a pane without an agent, never.
    #[test]
    fn only_another_machines_agent_panes_are_marked_with_the_machine() {
        let agent = Shown::Agent("pi-main".into());
        assert_eq!(machine_mark(None, &agent), None);
        assert_eq!(machine_mark(None, &Shown::Shell), None);
        assert_eq!(machine_mark(Some("5090"), &agent), Some("5090"));
        assert_eq!(machine_mark(Some("5090"), &Shown::Empty), None);
        assert_eq!(machine_mark(Some("5090"), &Shown::Shell), None);
    }

    /// The machine's colour stays apart from the accent in every preset: the blue, or the purple
    /// where the blue is the accent's near neighbour (Tokyo Night's is the same blue).
    #[test]
    fn the_machines_colour_keeps_apart_from_the_accent_in_every_preset() {
        let apart = |a: Hsla, b: Hsla| {
            let turn = (a.h - b.h).abs();
            turn.min(1.0 - turn)
        };
        for name in crate::preset::Preset::ALL.map(crate::preset::Preset::name) {
            let theme = Theme::from_config(&crate::config::Config {
                theme: Some(name.into()),
                ..crate::config::Config::default()
            })
            .unwrap();
            let fg = |pick: Pick| hsla(theme.fg(pick), 1.0);
            let accent = fg(|t| t.agents_accent);
            let (blue, purple) = (fg(|t| t.agents_blue), fg(|t| t.agents_purple));
            let ink = machine_ink(accent, blue, purple);
            assert!(ink == blue || ink == purple, "{name}");
            assert!(
                apart(ink, accent) >= MACHINE_APART,
                "{name}: {:.0}° from the accent",
                apart(ink, accent) * 360.0
            );
        }
        // The blue whenever it is far enough.
        let accent = gpui::hsla(0.45, 0.5, 0.6, 1.0);
        let (blue, purple) = (
            gpui::hsla(0.61, 0.7, 0.7, 1.0),
            gpui::hsla(0.70, 0.6, 0.7, 1.0),
        );
        assert_eq!(machine_ink(accent, blue, purple), blue);
        assert_eq!(machine_ink(blue, blue, purple), purple);
    }
}
