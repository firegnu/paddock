//! The swarms in the window (DESIGN §13 P5-265): what ranch says of each, read in the background
//! while there is one, the tables in the panes, the rows over the sidebar's list, the dialog
//! that starts one, the list of all there were (P5-270) and the panel that sends what one came to
//! to an agent (P5-268); and those on a task of the board's, each started from its card and shown
//! on it (P5-266). Ranch runs them; the window only shows them, so nothing here ends with it.
//! They are This Mac's, whichever machine is on show.
use super::*;
use crate::{
    activity,
    corral::Client,
    inbox::{Notice, Target},
    new_swarm_view::{self, NewSwarmEvent, NewSwarmView},
    past_swarms_view::{PastSwarmsEvent, PastSwarmsView},
    sidebar::SwarmRow,
    swarm::{self, Limits, Listed, Swarm, Talk, Tone},
    swarm_build::{self, Decision},
    swarm_send_view::{self, How, Paper, SendSwarmEvent, SendSwarmView, Sent},
    swarm_suggest::{self, State, Suggestions},
    swarm_view::{self, Facts, SwarmEvent, SwarmView, Tab, Trouble},
};
use std::{collections::BTreeSet, sync::atomic::AtomicBool};

#[path = "window_swarm_suggest.rs"]
mod suggest;

/// How often it is looked whether one is to be read, while one is on show and while none is.
const BEAT: Duration = Duration::from_millis(250);
const SLOW_BEAT: Duration = Duration::from_secs(1);
/// How long after one read of a swarm began the next one does: its table before the user's eyes,
/// only its row, and with the window out of sight.
const SHOWN: Duration = Duration::from_secs(1);
const ASIDE: Duration = Duration::from_secs(3);
const UNSEEN: Duration = Duration::from_secs(10);
/// How long after the last of its agents began ranch may take to write a swarm down (P5-281).
const WRITTEN: f64 = 60.0;
/// After a second read in a row that failed.
const FAILING: Duration = Duration::from_secs(30);
/// How often ranch is asked which swarms there are.
const LISTING: Duration = Duration::from_secs(10);

/// The switch between the parts of a split swarm in its pane's header (P5-279): the room around
/// them, how tall they are, the room beside the words of each, and the dot before them with the gap
/// after it. With more groups than this only their numbers show.
const TABS_PAD: f32 = 2.0;
const TAB: f32 = 21.0;
const TAB_X: f32 = 9.0;
const TAB_DOT: f32 = 7.0;
const TAB_GAP: f32 = 5.0;
const NAMED_TABS: usize = 4;

/// How much the switch says of each part, by the room there is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tabs {
    Names,
    Numbers,
    /// Without their dots.
    Bare,
}

impl Tabs {
    pub(super) fn widest(tabs: &[Tab]) -> Tabs {
        // All of it and the leads are none of the groups.
        match tabs.len() > NAMED_TABS + 2 {
            true => Tabs::Numbers,
            false => Tabs::Names,
        }
    }

    fn words(self, tab: &Tab) -> &str {
        match self {
            Tabs::Names => &tab.name,
            _ => &tab.short,
        }
    }

    fn dot(self, tab: &Tab) -> bool {
        self != Tabs::Bare && tab.part.is_some()
    }

    fn width(self, tabs: &[Tab], window: &Window, ui: &UiFont) -> f32 {
        let one = |tab: &Tab| {
            let (size, weight) = (PANE_HEADER_TEXT, FontWeight::SEMIBOLD);
            let dot = if self.dot(tab) {
                TAB_DOT + TAB_GAP
            } else {
                0.0
            };
            ui_text_width(window, ui, self.words(tab), size, weight) + ui.scale(2.0 * TAB_X + dot)
        };
        tabs.iter().map(one).sum::<f32>() + ui.scale(2.0 * TABS_PAD)
    }

    /// The most it can say in `room`, from what it says now on, and how wide that is.
    pub(super) fn fit(self, tabs: &[Tab], room: f32, window: &Window, ui: &UiFont) -> (Tabs, f32) {
        let least = (Tabs::Bare, Tabs::Bare.width(tabs, window, ui));
        let all = [Tabs::Names, Tabs::Numbers].into_iter();
        all.skip_while(|one| *one != self)
            .map(|one| (one, one.width(tabs, window, ui)))
            .find(|(_, wide)| *wide <= room)
            .unwrap_or(least)
    }
}

/// A group of a split swarm, or its leads' meeting, by its own board (P5-279). It is read only while
/// the swarm's table is before the user's eyes, and then when the whole tells of something new in
/// it; the one on show as often as any swarm.
#[derive(Default)]
struct Part {
    swarm: Option<Rc<Swarm>>,
    trouble: Option<Trouble>,
    failed: u32,
    reading: bool,
    /// Not before this.
    due: Option<Instant>,
    /// How the whole told of it when it was read last.
    told: Option<Told>,
}

/// What of a part the whole tells that is a reason to read the part itself: its phase, its last
/// message and whether it has a conclusion.
type Told = (String, usize, bool);

/// What is known of one swarm.
#[derive(Default)]
struct Room {
    swarm: Option<Rc<Swarm>>,
    trouble: Option<Trouble>,
    /// How many reads failed since the last that did not.
    failed: u32,
    reading: bool,
    /// When it is read next; not any more without.
    due: Option<Instant>,
    /// Its agents are being ended; and why the last time not all of them were.
    closing: bool,
    unclosed: Option<String>,
    /// What became of the last time it was sent to an agent.
    sent: Option<Sent>,
    /// Those of a split one that were read, by `g1` or `top`.
    parts: BTreeMap<String, Part>,
}

#[derive(Default)]
pub(super) struct Swarms {
    /// By number, which goes by the time they were started.
    rooms: BTreeMap<String, Room>,
    /// Those ranch listed last that are not closed.
    open: BTreeSet<String>,
    /// Those on a task, closed or not, by number: as ranch listed them last, or as last read when
    /// they were followed since. For the cards on the board.
    on_tasks: BTreeMap<String, Talk>,
    listing: bool,
    list_due: Option<Instant>,
    views: HashMap<String, Entity<SwarmView>>,
    /// Loaded only when there is a swarm. A failed save still counts for this run.
    read: Option<BTreeSet<String>>,
    pub(super) notices: Vec<Notice>,
    /// Reads them, while there are any.
    beat: Option<Task<()>>,
    /// The dialog that starts one, kept with what was typed in it: once it has started its swarm
    /// only to fade out.
    pub(super) dialog: Option<Entity<NewSwarmView>>,
    /// The one opened from a card on the board last, kept apart from the menu's.
    card_dialog: Option<Entity<NewSwarmView>>,
    /// Those filled in by a controller, by the suggestion each stands for (P5-277).
    suggested: HashMap<String, Entity<NewSwarmView>>,
    /// The one of them all that shows, or showed last.
    showing: Option<Entity<NewSwarmView>>,
    suggestions: Suggestions,
    /// What Settings has for a new one (P5-267).
    pub(super) limits: Limits,
    /// The list of every swarm there was, as last opened: once closed only to fade out.
    pub(super) past: Option<Entity<PastSwarmsView>>,
    /// The panel that sends one, as last opened: once closed to fade out, and to be opened again
    /// with what was typed in it.
    pub(super) send: Option<Entity<SendSwarmView>>,
}

impl Swarms {
    pub(super) fn new(config: &Config) -> Swarms {
        Swarms {
            limits: Limits::of(config),
            suggestions: Suggestions::load(swarm_suggest::kept_path()),
            ..Swarms::default()
        }
    }
}

impl PaddockWindow {
    /// The Inbox and the bell use the same snapshots as the tables (P5-269).
    fn sync_swarm_notices(&mut self, window: &Window, cx: &mut Context<Self>) {
        let shown = if window.is_window_active()
            && self.popup.is_none()
            && self.seats.in_sight(local_only::THIS_MAC)
        {
            self.swarms_on_show(window, cx)
        } else {
            Vec::new()
        };
        let sidebar = self.local_sidebar().read(cx);
        let agents: &[Agent] = if sidebar.read_error().is_some() {
            &[]
        } else {
            &sidebar.panel().agents
        };
        let now = now();
        let read = self.swarms.read.get_or_insert_with(swarm::load_read);
        let mut changed = false;
        let mut notices = Vec::new();
        for (id, room) in &self.swarms.rooms {
            let Some(swarm) = &room.swarm else { continue };
            let builds = swarm.builds();
            let stopped = swarm.reason() == Some("stopped") && !builds;
            if room.trouble.is_some() || swarm.closed() || stopped {
                continue;
            }
            let notice = |text, needs| Notice {
                repo: Target::Swarm(id.clone()),
                name: swarm.topic.trim().lines().next().unwrap_or(id).to_owned(),
                text,
                needs,
            };
            // What the head lead asks, until it was seen; answered, it is not there any more.
            if let Some(key) = swarm.question_key().filter(|key| !read.contains(key)) {
                let view = self.swarms.views.get(id).map(|view| view.read(cx));
                if shown.contains(id) && view.is_some_and(SwarmView::shows_questions) {
                    changed |= read.insert(key);
                } else {
                    notices.extend(swarm.question_notice().map(|text| notice(text, true)));
                }
            }
            // What the lead of one that writes waits for, the same (P5-274b).
            if let Some(key) = swarm.ask_key().filter(|key| !read.contains(key)) {
                let view = self.swarms.views.get(id).map(|view| view.read(cx));
                if shown.contains(id) && view.is_some_and(|view| view.shows_ask(cx)) {
                    changed |= read.insert(key);
                } else {
                    notices.extend(swarm.ask_notice().map(|text| notice(text, true)));
                }
            }
            if swarm.live() {
                let at_it = swarm.at_it().into_iter();
                for (name, _) in at_it.filter(|(_, m)| m.starting(agents, now)) {
                    let text = format!("{name} hasn’t started.\nCheck the trust prompt.");
                    notices.push(notice(text, true));
                }
                continue;
            }
            // Each round's end is one of its own (P5-271).
            let key = swarm.read_key();
            if read.contains(&key) {
                continue;
            }
            if shown.contains(id) {
                changed |= read.insert(key);
                continue;
            }
            notices.push(notice(swarm.result_notice(false), false));
        }
        if changed {
            let _ = swarm::save_read(read);
        }
        if self.swarms.notices != notices {
            self.swarms.notices = notices;
            cx.notify();
        }
    }

    pub(super) fn open_swarm_notice(
        &mut self,
        id: &str,
        needs: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let asks = |swarm: &Swarm| swarm.question_key().or_else(|| swarm.ask_key());
        let key = match needs {
            true => self.swarm(id).and_then(asks),
            false => self.swarm(id).map(Swarm::read_key),
        };
        let builds = self.swarm(id).is_some_and(Swarm::builds);
        if let (Some(read), Some(key)) = (&mut self.swarms.read, key)
            && read.insert(key)
        {
            let _ = swarm::save_read(read);
        }
        self.show_swarm(id, window, cx);
        if needs
            && !builds
            && let Some(view) = self.swarms.views.get(id)
        {
            view.update(cx, |view, cx| view.answer_first(window, cx));
        }
    }

    /// The table of `id`, at its conclusion if it has one.
    pub(super) fn show_swarm(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.open_swarm(id, window, cx);
        if let Some(view) = self.swarms.views.get(id) {
            view.update(cx, |view, cx| view.default_page(cx));
        }
    }

    /// The swarms on a task, for the cards on the board (P5-266): those followed as last read.
    pub(super) fn talks(&self) -> Vec<Talk> {
        let mut talks = self.swarms.on_tasks.clone();
        for (id, room) in &self.swarms.rooms {
            if let Some(swarm) = room.swarm.as_ref().filter(|_| room.trouble.is_none()) {
                match swarm.talk() {
                    Some(talk) => talks.insert(id.clone(), talk),
                    None => talks.remove(id),
                };
            }
        }
        talks.into_values().collect()
    }

    /// A repository's board came before the user's eyes: ranch is asked once which swarms there
    /// are, though none is followed.
    pub(super) fn board_shown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.swarms.listing {
            self.list_swarms(window, cx);
        }
    }

    /// The task `id`'s card on This Mac's board, from the table of its swarm, which reads from
    /// `cwd`.
    pub(super) fn show_card(
        &mut self,
        id: String,
        cwd: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dir = cwd.clone();
        let repo = cx.background_spawn(async move {
            activity::main_repository("git", &dir, &AtomicBool::new(false))
        });
        cx.spawn_in(window, async move |this, cx| {
            let repo = repo.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.show_board(window, cx);
                if let Some(repo) = repo {
                    this.kanban
                        .update(cx, |board, cx| board.show_card(repo, &cwd, id, cx));
                }
            });
        })
        .detach();
    }

    /// The swarm `id`, as last read.
    pub(super) fn swarm(&self, id: &str) -> Option<&Swarm> {
        self.swarms.rooms.get(id)?.swarm.as_deref()
    }

    /// The table `pane` shows.
    pub(super) fn swarm_in(&self, pane: PaneId) -> Option<Entity<SwarmView>> {
        match self.workspace.shown(pane) {
            Shown::Swarm(id) => self.swarms.views.get(id).cloned(),
            _ => None,
        }
    }

    /// The parts of the swarm `pane` shows; none for one at a single table.
    pub(super) fn swarm_tabs(&self, pane: PaneId, cx: &gpui::App) -> Vec<Tab> {
        let view = self.swarm_in(pane);
        view.map_or_else(Vec::new, |view| view.read(cx).tabs())
    }

    /// The switch between them (P5-279).
    pub(super) fn swarm_switch(
        &self,
        pane: PaneId,
        tabs: Vec<Tab>,
        says: Tabs,
        ui: &UiFont,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if tabs.is_empty() {
            return None;
        }
        let (text, accent) = (self.fg(|t| t.agents_text), self.fg(|t| t.agents_accent));
        let (bright, dim) = (self.fg(|t| t.bright), self.fg(|t| t.agents_dim));
        let parts = tabs.into_iter().map(|tab| {
            let id = format!("swarm-tab-{}", tab.part.as_deref().unwrap_or("all"));
            let of = id.clone();
            let color = self.fg(match tab.tone {
                Tone::Work => |t| t.agents_blue,
                Tone::Wait => |t| t.agents_yellow,
                Tone::Bad => |t| t.agents_red,
                Tone::Good => |t| t.agents_green,
                Tone::Plain => |t| t.agents_dimmer,
            });
            let words = says.words(&tab).to_owned();
            let tip = (words != tab.name)
                .then(|| right_panel::Tip::new(tab.name.clone(), &self.theme, ui));
            let dot = says
                .dot(&tab)
                .then(|| div().size(ui.px(TAB_DOT)).rounded_full().bg(color));
            let part = tab.part;
            div()
                .id((SharedString::from(id), pane as usize))
                .debug_selector(move || of)
                .flex_shrink_0()
                .h(ui.px(TAB))
                .px(ui.px(TAB_X))
                .flex()
                .items_center()
                .gap(ui.px(TAB_GAP))
                .rounded(ui.px(7.0))
                .whitespace_nowrap()
                .text_color(if tab.on { bright } else { dim })
                .children(dot)
                .child(words)
                .when_some(tip, |tab, tip| {
                    tab.tooltip(move |_, cx| cx.new(|_| tip.clone()).into())
                })
                .map(|one| match (tab.on, tab.off) {
                    (true, _) => one
                        .bg(accent.opacity(0.2))
                        .font_weight(FontWeight::SEMIBOLD),
                    (_, true) => one.opacity(0.45),
                    _ => one
                        .cursor_pointer()
                        .hover(|tab| tab.text_color(bright))
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.show_swarm_part(pane, part.as_deref(), window, cx)
                        })),
                })
        });
        let parts: Vec<_> = parts.collect();
        Some(
            div()
                .debug_selector(|| "swarm-tabs".into())
                .min_w(px(0.0))
                .overflow_hidden()
                .flex()
                .items_center()
                .p(ui.px(TABS_PAD))
                .rounded(ui.px(9.0))
                .bg(text.opacity(0.08))
                .children(parts),
        )
    }

    fn show_swarm_part(
        &mut self,
        pane: PaneId,
        part: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(view) = self.swarm_in(pane) else {
            return;
        };
        view.update(cx, |view, cx| view.show_part(part, cx));
        let focus = view.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        // What was not read while another showed is read at once.
        self.read_swarms(window, cx);
    }

    pub(super) fn swarm_subject(&self, id: &str) -> Subject {
        let swarm = self.swarm(id);
        let topic = swarm.and_then(|swarm| swarm.topic.trim().lines().next());
        Subject::Swarm {
            id: id.to_owned(),
            topic: topic.map_or_else(|| format!("Swarm {id}"), str::to_owned),
            cwd: swarm.map(|swarm| swarm.cwd.clone()),
        }
    }

    /// Its tab's dot: the one among its agents that matters most.
    fn swarm_dot(&self, id: &str) -> Pick {
        match self.swarm(id).map(Swarm::worst) {
            Some(Tone::Wait) => |t| t.agents_yellow,
            Some(Tone::Bad) => |t| t.agents_red,
            Some(Tone::Work) => |t| t.agents_blue,
            _ => |t| t.agents_faint,
        }
    }

    /// The dot of `pane`, whatever it shows.
    pub(super) fn dot_pick(&self, pane: PaneId, agents: &[Agent], now: f64) -> Pick {
        match self.workspace.shown(pane) {
            Shown::Swarm(id) => self.swarm_dot(id),
            shown => dot(shown, agents, now),
        }
    }

    /// Whether the keyboard is in a table no pane of the tab on show has any more.
    pub(super) fn swarm_left(&self, window: &Window, cx: &gpui::App) -> bool {
        let panes = self.workspace.tab().panes();
        let mut views = self.swarms.views.iter();
        views.any(|(id, view)| {
            let shows =
                |pane: &PaneId| matches!(self.workspace.shown(*pane), Shown::Swarm(of) if of == id);
            !panes.iter().any(shows) && view.read(cx).focused(window, cx)
        })
    }

    /// The swarms there are to follow: those an agent of This Mac or a pane is of, and with them
    /// those ranch listed. None at all, and ranch is not asked either.
    fn swarms_there(&self, cx: &gpui::App) -> BTreeSet<String> {
        let (sidebar, workspace, _) = self.parts(0);
        let agents = sidebar.read(cx).panel().agents.iter();
        let mut ids: BTreeSet<String> = agents.filter_map(swarm::of).map(str::to_owned).collect();
        ids.extend(workspace.swarms());
        if !ids.is_empty() {
            ids.extend(self.swarms.open.iter().cloned());
        }
        ids
    }

    /// Those some agent of which began so lately that ranch may not have written them down yet.
    fn swarms_opening(&self, cx: &gpui::App) -> HashSet<String> {
        let since = now() - WRITTEN;
        let agents = self.parts(0).0.read(cx).panel().agents.iter();
        let new = agents.filter(|agent| agent.started.is_none_or(|at| at > since));
        new.filter_map(swarm::of).map(str::to_owned).collect()
    }

    /// The swarms followed are those there are; a table for each pane of the tab on show that is
    /// to have one; and all of it told how things stand.
    pub(super) fn follow_swarms(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ids = self.swarms_there(cx);
        if ids.is_empty() && self.swarms.rooms.is_empty() {
            return;
        }
        let now = cx.background_executor().now();
        // One not followed any more is on its card as it was last.
        for (id, room) in &self.swarms.rooms {
            if !ids.contains(id)
                && room.trouble.is_none()
                && let Some(talk) = room.swarm.as_ref().and_then(|swarm| swarm.talk())
            {
                self.swarms.on_tasks.insert(id.clone(), talk);
            }
        }
        self.swarms.rooms.retain(|id, _| ids.contains(id));
        for id in &ids {
            if !self.swarms.rooms.contains_key(id) {
                let room = Room {
                    due: Some(now),
                    ..Room::default()
                };
                self.swarms.rooms.insert(id.clone(), room);
            }
        }
        // Asked for before its agents were here, one never read is asked for again with them.
        let here = self.swarms_opening(cx);
        for (id, room) in &mut self.swarms.rooms {
            let gone = room.trouble == Some(Trouble::NoSuch) && room.swarm.is_none();
            if gone && here.contains(id) {
                (room.trouble, room.failed, room.due) = (None, 0, Some(now));
            }
        }
        let shown = self.parts(0).1.swarms();
        self.swarms.views.retain(|id, _| shown.contains(id));
        if self.seats.here() == 0 {
            for pane in self.workspace.tab().panes() {
                if let Shown::Swarm(id) = self.workspace.shown(pane)
                    && !self.swarms.views.contains_key(id)
                {
                    self.swarm_view(id.clone(), window, cx);
                }
            }
        }
        self.tell_swarms(cx);
        self.sync_swarm_notices(window, cx);
        if ids.is_empty() {
            let ended = self.swarms.beat.take().is_some();
            (self.swarms.open, self.swarms.list_due) = (BTreeSet::new(), None);
            // How the last one ended may not have been read: once more for the cards.
            if ended && self.kanban.read(cx).on_show() {
                self.board_shown(window, cx);
            }
            return;
        }
        if self.swarms.beat.is_some() {
            return;
        }
        self.swarms.beat = Some(cx.spawn_in(window, async move |this, cx| {
            loop {
                let next = this.update_in(cx, |this, window, cx| {
                    this.follow_swarms(window, cx);
                    this.read_swarms(window, cx)
                });
                let Ok(next) = next else { break };
                cx.background_executor().timer(next).await;
            }
        }));
    }

    fn swarm_view(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let (theme, mono) = (self.theme.clone(), mono_font(&self.template));
        let view = cx.new(|cx| SwarmView::new(id.clone(), theme, mono, cx));
        let of = id.clone();
        cx.subscribe_in(
            &view,
            window,
            move |this, _, event: &SwarmEvent, window, cx| match event {
                SwarmEvent::Open(agent) => this.open_member(&of, agent, window, cx),
                SwarmEvent::Tell(text) => this.tell_swarm(&of, text.clone(), window, cx),
                SwarmEvent::Ask(text) => this.ask_swarm(&of, text.clone(), window, cx),
                SwarmEvent::Answer(n, text) => this.answer_swarm(&of, *n, text.clone(), window, cx),
                SwarmEvent::Decide(decision) => this.decide_swarm(&of, decision, window, cx),
                SwarmEvent::Kinds => this.ask_kinds(&of, window, cx),
                SwarmEvent::Stop => this.stop_swarm(&of, window, cx),
                SwarmEvent::Close => this.close_swarm(&of, window, cx),
                SwarmEvent::Send => this.send_swarm(&of, window, cx),
                SwarmEvent::Again => this.read_again(&of, window, cx),
                SwarmEvent::In(part, event) => {
                    let part = format!("{of}/{part}");
                    match &**event {
                        SwarmEvent::Open(agent) => this.open_member(&of, agent, window, cx),
                        SwarmEvent::Tell(text) => this.tell_swarm(&part, text.clone(), window, cx),
                        SwarmEvent::Stop => this.stop_swarm(&part, window, cx),
                        SwarmEvent::Again => this.read_again(&part, window, cx),
                        // These are for the whole alone.
                        SwarmEvent::Ask(_)
                        | SwarmEvent::Answer(..)
                        | SwarmEvent::Decide(_)
                        | SwarmEvent::Kinds
                        | SwarmEvent::Close
                        | SwarmEvent::Send
                        | SwarmEvent::In(..) => {}
                    }
                }
            },
        )
        .detach();
        self.swarms.views.insert(id, view);
    }

    /// The page of the swarm `id`, or of a part of it: `270102-1/g2`.
    fn swarm_page(&self, id: &str, cx: &gpui::App) -> Option<Entity<SwarmView>> {
        match id.split_once('/') {
            Some((whole, part)) => {
                let view = self.swarms.views.get(whole)?.read(cx);
                view.part_page(part).cloned()
            }
            None => self.swarms.views.get(id).cloned(),
        }
    }

    /// The swarms whose tables are before the user's eyes.
    fn swarms_on_show(&self, window: &Window, cx: &gpui::App) -> Vec<String> {
        let panes = self.panes_on_show(window, cx).into_iter();
        panes
            .filter_map(|pane| match self.workspace.shown(pane) {
                Shown::Swarm(id) => Some(id.clone()),
                _ => None,
            })
            .collect()
    }

    /// Reads what is to be read now, each swarm by one at a time; when to look again.
    fn read_swarms(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Duration {
        let shown = self.swarms_on_show(window, cx);
        let seen = native_window(window)
            .is_none_or(|native| native.isVisible() && !native.isMiniaturized())
            && !windows::hidden(cx);
        let now = cx.background_executor().now();
        if !self.swarms.listing && self.swarms.list_due.is_none_or(|due| due <= now) {
            self.list_swarms(window, cx);
        }
        let mut ready = Vec::new();
        for (id, room) in &mut self.swarms.rooms {
            let every = match (seen, shown.contains(id)) {
                _ if room.failed > 1 => FAILING,
                (_, true) => SHOWN,
                (true, _) => ASIDE,
                _ => UNSEEN,
            };
            // Come before the user's eyes, it is not waited for as long as before.
            room.due = room.due.map(|due| due.min(now + every));
            if !room.reading && room.due.is_some_and(|due| due <= now) {
                (room.reading, room.due) = (true, Some(now + every));
                let read = room.swarm.as_ref().map_or(0, |swarm| swarm.read());
                ready.push((id.clone(), read));
            }
        }
        for (id, read) in ready {
            self.read_swarm(id, read, window, cx);
        }
        for id in &shown {
            self.read_parts(id, window, cx);
        }
        if shown.is_empty() { SLOW_BEAT } else { BEAT }
    }

    /// Reads those parts of the split swarm `id` that there is something new in.
    fn read_parts(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let view = self.swarms.views.get(id).map(|view| view.read(cx));
        let front = view.and_then(|view| view.part()).map(str::to_owned);
        let Some(room) = self.swarms.rooms.get_mut(id) else {
            return;
        };
        let Some(whole) = room.swarm.clone() else {
            return;
        };
        let mut ready = Vec::new();
        for group in whole.parts() {
            let part = room.parts.entry(group.part().to_owned()).or_default();
            let told = (group.phase.clone(), group.last_n, group.has_conclusion);
            let own = part.swarm.as_deref();
            let old = own.map_or(group.last_n > 0 || !group.live(), |own| {
                group.last_n > own.read()
                    || group.phase != own.phase
                    || group.has_conclusion != own.concluded()
            });
            // What was not in it the last time is not waited for again and again.
            let new = old && (part.failed > 0 || part.told.as_ref() != Some(&told));
            let front = front.as_deref() == Some(group.part()) && group.live();
            if !(new || front) || part.reading || part.due.is_some_and(|due| due > now) {
                continue;
            }
            let settled = matches!(part.trouble, Some(Trouble::Old | Trouble::NoSuch));
            if settled && part.told.as_ref() == Some(&told) {
                continue;
            }
            let every = if part.failed > 1 { FAILING } else { SHOWN };
            (part.reading, part.due, part.told) = (true, Some(now + every), Some(told));
            let read = own.map_or(0, |own| own.read());
            ready.push((group.part().to_owned(), read));
        }
        for (part, read) in ready {
            self.read_part(id.to_owned(), part, read, window, cx);
        }
    }

    fn read_part(
        &mut self,
        id: String,
        part: String,
        after: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let of = format!("{id}/{part}");
        let read = cx.background_spawn(async move {
            swarm::show(swarm::PROGRAM, &of, after, &AtomicBool::new(false))
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = read.await;
            let _ = this.update_in(cx, |this, _, cx| {
                let room = this.swarms.rooms.get_mut(&id);
                let Some(part) = room.and_then(|room| room.parts.get_mut(&part)) else {
                    return;
                };
                part.reading = false;
                match result {
                    Ok(mut next) => {
                        next.shorten();
                        let mut swarm = part.swarm.as_deref().cloned().unwrap_or_default();
                        swarm.take(next);
                        (part.trouble, part.failed) = (None, 0);
                        part.swarm = Some(Rc::new(swarm));
                    }
                    Err(refusal) => {
                        part.failed += 1;
                        let trouble = Trouble::of(refusal);
                        // Once is nothing yet for one that shows already.
                        if part.swarm.is_none() || part.failed > 1 {
                            part.trouble = Some(trouble);
                        }
                    }
                }
                this.tell_swarms(cx);
            });
        })
        .detach();
    }

    fn list_swarms(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.swarms.listing = true;
        self.swarms.list_due = Some(cx.background_executor().now() + LISTING);
        let read = cx
            .background_spawn(async move { swarm::list(swarm::PROGRAM, &AtomicBool::new(false)) });
        cx.spawn_in(window, async move |this, cx| {
            let listed = read.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.swarms.listing = false;
                let talks = listed.iter().flatten().filter_map(Listed::talk);
                let talks = talks.map(|talk| (talk.id.clone(), talk)).collect();
                if this.swarms.on_tasks != talks {
                    this.swarms.on_tasks = talks;
                    cx.notify();
                }
                // Read only for the board: none is followed.
                if this.swarms.beat.is_none() {
                    this.swarms.list_due = None;
                    return;
                }
                // One that could not be read says so itself; the list is as it was.
                let Ok(listed) = listed else { return };
                let open = listed.into_iter().filter(|swarm| swarm.phase != "closed");
                this.swarms.open = open.map(|swarm| swarm.id).collect();
                // One that wrote is not read once it is over: closed elsewhere, it is once more.
                let now = cx.background_executor().now();
                let Swarms { rooms, open, .. } = &mut this.swarms;
                let gone = rooms.iter_mut().filter(|(id, _)| !open.contains(*id));
                for (_, room) in gone {
                    let ended = |swarm: &Rc<Swarm>| swarm.builds() && !swarm.closed();
                    let settled = room.due.is_none() && room.trouble.is_none();
                    if settled && room.swarm.as_ref().is_some_and(ended) {
                        room.due = Some(now);
                    }
                }
                this.follow_swarms(window, cx);
            });
        })
        .detach();
    }

    fn read_swarm(
        &mut self,
        id: String,
        after: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let of = id.clone();
        let read = cx.background_spawn(async move {
            swarm::show(swarm::PROGRAM, &of, after, &AtomicBool::new(false))
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = read.await;
            let _ = this.update_in(cx, |this, _, cx| {
                let here = this.swarms_opening(cx).contains(&id);
                let Some(room) = this.swarms.rooms.get_mut(&id) else {
                    return;
                };
                room.reading = false;
                match result {
                    Ok(next) => this.take_swarm(&id, next, cx),
                    Err(refusal) => {
                        room.failed += 1;
                        let trouble = Trouble::of(refusal);
                        // Ranch opens its agents before it writes it down: with them here and
                        // nothing read yet, it is still to come (P5-280).
                        let coming = trouble == Trouble::NoSuch && here && room.swarm.is_none();
                        if coming {
                            // As often as any other, not as one that fails.
                            room.failed = 0;
                        }
                        // Trying again by itself would change neither of these.
                        let settled = !coming && matches!(trouble, Trouble::Old | Trouble::NoSuch);
                        if settled {
                            room.due = None;
                        }
                        // Once is nothing yet for one that shows already.
                        if !coming && (settled || room.swarm.is_none() || room.failed > 1) {
                            room.trouble = Some(trouble);
                        }
                        cx.notify();
                    }
                }
                this.tell_swarms(cx);
            });
        })
        .detach();
    }

    /// What ranch told of the swarm `id`.
    fn take_swarm(&mut self, id: &str, next: Swarm, cx: &mut Context<Self>) {
        let Some(room) = self.swarms.rooms.get_mut(id) else {
            return;
        };
        let mut swarm = room.swarm.as_deref().cloned().unwrap_or_default();
        let before = swarm.follow_ups();
        if next.follow_ups() < before {
            // Read before the follow-up was asked.
            return;
        }
        swarm.take(next);
        (room.trouble, room.failed) = (None, 0);
        // One that wrote is done with once it is over and who opened it was told, or cannot be
        // (P5-286); unless it was to be read again while it was being read.
        let now = cx.background_executor().now();
        let over = match swarm.builds() {
            true => !swarm.live() && !swarm.telling() && room.due.is_none_or(|due| due > now),
            false => swarm.closed(),
        };
        if over {
            room.due = None;
        }
        if swarm.follow_ups() > before {
            // What was done with the last conclusion says nothing of this round's.
            (room.sent, room.unclosed) = (None, None);
        }
        if room.swarm.as_deref() == Some(&swarm) {
            return;
        }
        let paper = Paper::of(&swarm);
        room.swarm = Some(Rc::new(swarm));
        // What is sent is the last there is, though the panel was opened for the one before.
        if let (Some(panel), Some(paper)) = (&self.swarms.send, paper)
            && panel.read(cx).kept(id)
        {
            panel.update(cx, |panel, cx| panel.renew(paper, cx));
        }
        cx.notify();
    }

    /// `Try again`, and after something was done to it: it is read at once. To one part of it, the
    /// whole is too, which tells how that part stands.
    fn read_again(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (id, part) = match id.split_once('/') {
            Some((id, part)) => (id, Some(part)),
            None => (id, None),
        };
        if let Some(room) = self.swarms.rooms.get_mut(id) {
            room.due = Some(cx.background_executor().now());
            room.failed = 0;
            if let Some(part) = part.and_then(|part| room.parts.get_mut(part)) {
                (part.due, part.told, part.trouble, part.failed) = (None, None, None, 0);
            }
        }
        self.read_swarms(window, cx);
    }

    /// Every table told how things stand, and the sidebar which rows to show. The agents of a
    /// swarm are in its row from the first, read or not, and never have cards (P5-281).
    fn tell_swarms(&mut self, cx: &mut Context<Self>) {
        let sidebar = self.parts(0).0.clone();
        let agents = &sidebar.read(cx).panel().agents;
        for (id, room) in &mut self.swarms.rooms {
            if let Some(swarm) = room.swarm.as_mut().filter(|swarm| swarm.grouped()) {
                let listed = agents.iter().filter(|a| swarm::of(a) == Some(id)).count();
                if swarm.listed != listed {
                    Rc::make_mut(swarm).listed = listed;
                }
            }
        }
        let workspace = self.parts(0).1;
        let doings = swarm::doings(agents);
        // One of its agents has no card of its own to be marked.
        let active = match workspace.shown(workspace.active_pane()) {
            Shown::Swarm(id) => Some(id.as_str()),
            Shown::Agent(name) => agents.iter().find(|a| &a.name == name).and_then(swarm::of),
            Shown::Empty | Shown::Shell => None,
        };
        let mut rows = Vec::new();
        let mut gathered = HashSet::new();
        for (id, room) in &self.swarms.rooms {
            let of = || agents.iter().filter(|a| swarm::of(a) == Some(id));
            gathered.extend(of().map(|agent| agent.name.clone()));
            // Closed, it has no row though corral may list its agents a moment longer.
            let closed = room.swarm.as_ref().is_some_and(|swarm| swarm.closed());
            let unread = room.swarm.is_none() || room.trouble.is_some();
            if closed || unread && of().next().is_none() {
                continue;
            }
            let alone = || Rc::new(Swarm::of_agents(id, of()));
            rows.push(SwarmRow {
                swarm: room.swarm.clone().unwrap_or_else(alone),
                unread: unread.then(|| room.trouble.clone()),
                active: active == Some(id),
                closing: room.closing,
                unclosed: room.unclosed.clone(),
            });
        }
        let told: Vec<_> = self
            .swarms
            .views
            .iter()
            .filter_map(|(id, view)| {
                let room = self.swarms.rooms.get(id)?;
                let ours = |agent: &str| (room.swarm.iter()).any(|swarm| swarm.has(agent));
                let pane = workspace.find_swarm(id);
                let tab = workspace
                    .tabs
                    .iter()
                    .map(|tab| tab.panes())
                    .find(|panes| pane.is_some_and(|pane| panes.contains(&pane)));
                let beside =
                    tab.into_iter()
                        .flatten()
                        .filter_map(|pane| match workspace.shown(pane) {
                            Shown::Agent(name) if ours(name) => Some(name.clone()),
                            _ => None,
                        });
                let facts = Facts {
                    swarm: room.swarm.clone(),
                    trouble: room.trouble.clone(),
                    doings: doings
                        .iter()
                        .filter(|(name, _)| ours(name))
                        .map(|(name, doing)| (name.clone(), doing.clone()))
                        .collect(),
                    beside: beside.collect(),
                    sent: room.sent.clone(),
                    closing: room.closing,
                    unclosed: room.unclosed.clone(),
                    now: now().floor(),
                    parts: (room.parts.iter())
                        .map(|(name, part)| {
                            let part = swarm_view::Part {
                                swarm: part.swarm.clone(),
                                trouble: part.trouble.clone(),
                            };
                            (name.clone(), part)
                        })
                        .collect(),
                    lasts: (room.swarm.iter())
                        .flat_map(|swarm| swarm.groups().iter().map(|group| group.last_n))
                        .collect(),
                    whole: None,
                };
                Some((view.clone(), facts))
            })
            .collect();
        for (view, facts) in told {
            view.update(cx, |view, cx| view.tell(facts, cx));
        }
        sidebar.update(cx, |sidebar, cx| sidebar.set_swarms(rows, gathered, cx));
    }

    /// Its table: where it is open already, else in a tab of its own.
    pub(super) fn open_swarm(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        match self.workspace.find_swarm(id) {
            Some(pane) => self.workspace.focus(pane),
            None => {
                let pane = self.workspace.new_tab(Shown::Swarm(id.to_owned()));
                let view = self.view(pane, Launch::Empty, window, cx);
                self.panes.insert(pane, view);
            }
        }
        self.follow_swarms(window, cx);
        self.focus_active(window, cx);
    }

    /// A name at the table: that agent where it is open already, as a click on its card would
    /// show it; else beside the table, in the place of the one shown there before.
    fn open_member(&mut self, id: &str, agent: &str, window: &mut Window, cx: &mut Context<Self>) {
        let sidebar = self.sidebar.read(cx);
        if !sidebar.agents().iter().any(|a| a.name == agent) {
            let text = format!("{agent} is not running any more");
            self.sidebar
                .update(cx, |sidebar, cx| sidebar.note(text, true, cx));
            return;
        }
        let metadata = sidebar.metadata(agent);
        if self.workspace.find(agent).is_none()
            && let Some(table) = self.workspace.find_swarm(id)
        {
            let others: Vec<String> = {
                let agents = sidebar.panel().agents.iter();
                let others = agents.filter(|a| swarm::of(a) == Some(id));
                others.map(|a| a.name.clone()).collect()
            };
            self.workspace.focus(table);
            let mut panes = self.workspace.tab().panes().into_iter();
            let taken = panes.find(|pane| match self.workspace.shown(*pane) {
                Shown::Agent(name) => others.contains(name),
                _ => false,
            });
            match taken {
                Some(pane) => self.workspace.focus(pane),
                None => {
                    let pane = self.workspace.split(Direction::Right, Shown::Empty);
                    let view = self.view(pane, Launch::Empty, window, cx);
                    self.panes.insert(pane, view);
                }
            }
        }
        self.show_agent(agent, metadata, window, cx);
        self.tell_swarms(cx);
    }

    /// What the person says on the board.
    fn tell_swarm(&mut self, id: &str, text: String, window: &mut Window, cx: &mut Context<Self>) {
        let (id, of) = (id.to_owned(), id.to_owned());
        let told = cx.background_spawn(async move {
            swarm::tell(swarm::PROGRAM, &of, &text, &AtomicBool::new(false))
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = told.await.map_err(|refusal| refusal.message);
            let _ = this.update_in(cx, |this, window, cx| {
                if let Some(view) = this.swarm_page(&id, cx) {
                    view.update(cx, |view, cx| view.told(result, cx));
                }
                this.read_again(&id, window, cx);
            });
        })
        .detach();
    }

    /// A follow-up: the same agents discuss again.
    fn ask_swarm(&mut self, id: &str, text: String, window: &mut Window, cx: &mut Context<Self>) {
        let (id, of) = (id.to_owned(), id.to_owned());
        let asked = cx.background_spawn(async move {
            swarm::ask(swarm::PROGRAM, &of, &text, &AtomicBool::new(false))
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = asked.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let result = result
                    .map(|next| this.take_swarm(&id, next, cx))
                    .map_err(|refusal| refusal.message);
                if let Some(view) = this.swarms.views.get(&id) {
                    view.update(cx, |view, cx| view.told(result, cx));
                }
                this.tell_swarms(cx);
                this.read_again(&id, window, cx);
            });
        })
        .detach();
    }

    /// What the head lead asked as its question `n` is answered; ranch takes the first answer.
    fn answer_swarm(
        &mut self,
        id: &str,
        n: usize,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (id, of) = (id.to_owned(), id.to_owned());
        let answered = cx.background_spawn(async move {
            swarm::answer(swarm::PROGRAM, &of, n, &text, &AtomicBool::new(false))
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = answered.await.map_err(|refusal| refusal.message);
            let _ = this.update_in(cx, |this, window, cx| {
                if let Some(view) = this.swarms.views.get(&id) {
                    view.update(cx, |view, cx| view.answered(n, result, cx));
                }
                this.read_again(&id, window, cx);
            });
        })
        .detach();
    }

    /// What the user decided about one that writes: its plan, its limits or one of its agents.
    fn decide_swarm(
        &mut self,
        id: &str,
        decision: &Decision,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (id, of, decision) = (id.to_owned(), id.to_owned(), decision.clone());
        let decided = cx.background_spawn(async move {
            swarm_build::decide(swarm::PROGRAM, &of, &decision, &AtomicBool::new(false))
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = decided.await.map_err(|refusal| refusal.message);
            let _ = this.update_in(cx, |this, window, cx| {
                if let Some(view) = this.swarms.views.get(&id) {
                    view.update(cx, |view, cx| view.decided(result, cx));
                }
                this.parts(0).0.read(cx).refresh();
                this.read_again(&id, window, cx);
            });
        })
        .detach();
    }

    /// Which kinds there are, for the page of `id`, whose plan is to have others write.
    fn ask_kinds(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let id = id.to_owned();
        let asked = cx.background_spawn(async {
            crate::swarm_roster::kinds(swarm::PROGRAM, &AtomicBool::new(false))
        });
        cx.spawn_in(window, async move |this, cx| {
            let said = asked.await.map_err(|refusal| refusal.message);
            let _ = this.update(cx, |this, cx| {
                if let Some(view) = this.swarms.views.get(&id) {
                    view.update(cx, |view, cx| view.offered(said, cx));
                }
            });
        })
        .detach();
    }

    /// Stops the discussion, or the writing.
    fn stop_swarm(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        // One that writes rings however it ended, but for the user who ends it here.
        let ends = self.swarm(id).filter(|swarm| swarm.builds());
        let ends = ends.map(Swarm::read_key);
        let builds = ends.is_some();
        self.mark_read(ends.as_deref(), true);
        let (id, of) = (id.to_owned(), id.to_owned());
        let stopped = cx.background_spawn(async move {
            match builds {
                true => swarm_build::stop(swarm::PROGRAM, &of, &AtomicBool::new(false)),
                false => swarm::stop(swarm::PROGRAM, &of, &AtomicBool::new(false)),
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = stopped.await;
            let result = result.map_err(|refusal| format!("Couldn’t stop it: {refusal}"));
            let _ = this.update_in(cx, |this, window, cx| {
                if result.is_err() {
                    this.mark_read(ends.as_deref(), false);
                }
                if let Some(view) = this.swarm_page(&id, cx) {
                    view.update(cx, |view, cx| view.stopped(result, cx));
                }
                this.parts(0).0.read(cx).refresh();
                this.read_again(&id, window, cx);
            });
        })
        .detach();
    }

    /// The notice `key` as one that was read, or as one that was not.
    fn mark_read(&mut self, key: Option<&str>, read: bool) {
        let Some(key) = key else { return };
        let all = self.swarms.read.get_or_insert_with(swarm::load_read);
        let changed = match read {
            true => all.insert(key.to_owned()),
            false => all.remove(key),
        };
        if changed {
            let _ = swarm::save_read(all);
        }
    }

    /// Ends its agents once it is over, from its table or its row, which both say how it goes.
    pub(super) fn close_swarm(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(room) = self.swarms.rooms.get_mut(id).filter(|room| !room.closing) else {
            return;
        };
        (room.closing, room.unclosed) = (true, None);
        self.tell_swarms(cx);
        let (id, of) = (id.to_owned(), id.to_owned());
        let closed = cx.background_spawn(async move {
            swarm::close(swarm::PROGRAM, &of, &AtomicBool::new(false))
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = closed.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if let Some(room) = this.swarms.rooms.get_mut(&id) {
                    room.closing = false;
                    match (result, &mut room.swarm) {
                        // It is, before ranch is asked again.
                        (Ok(kept), Some(swarm)) => {
                            let swarm = Rc::make_mut(swarm);
                            (swarm.phase, swarm.kept) = ("closed".into(), Some(kept));
                            if !swarm.builds() {
                                room.sent = None;
                            }
                        }
                        (Ok(_), None) => {}
                        (Err(refusal), swarm) => {
                            let left = match swarm {
                                Some(swarm) => swarm.called(&refusal.failed),
                                None => swarm::called(&refusal.failed, &[]),
                            };
                            room.unclosed = Some(match left.is_empty() {
                                false => format!("Couldn’t close {left}. Try again. {refusal}"),
                                true => format!("Couldn’t close it: {refusal}"),
                            });
                        }
                    }
                }
                this.tell_swarms(cx);
                this.parts(0).0.read(cx).refresh();
                this.read_again(&id, window, cx);
            });
        })
        .detach();
    }

    /// `Send to…` under the table of `id`: the panel that sends what it came to, with what was
    /// typed there before if that did not go.
    fn send_swarm(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(swarm), Some(view)) = (self.swarm(id), self.swarms.views.get(id)) else {
            return;
        };
        let Some(paper) = Paper::of(swarm) else {
            return;
        };
        let at = view.read(cx).bar_at();
        let kept = self.swarms.send.clone();
        let panel = match kept.filter(|panel| panel.read(cx).kept(id)) {
            Some(panel) => {
                panel.update(cx, |panel, cx| panel.reopen(at, cx));
                panel
            }
            None => {
                let (theme, sidebar) = (self.theme.clone(), self.local_sidebar().clone());
                let by = self.swarms.suggestions.who_suggested(id);
                let by = by.map(|by| by.name.clone());
                let panel =
                    cx.new(|cx| SendSwarmView::new(paper, swarm, by, sidebar, at, theme, cx));
                let id = id.to_owned();
                cx.subscribe_in(&panel, window, move |this, panel, event, window, cx| {
                    let open = this.swarms.send.as_ref() == Some(panel)
                        && this.popup == Some(Popup::SendSwarm);
                    match event {
                        // Not from one fading out.
                        _ if !open => {}
                        SendSwarmEvent::Close => this.close_popup(window, cx),
                        SendSwarmEvent::Send { to, words } => {
                            this.deliver_swarm(&id, panel, to, words, window, cx)
                        }
                    }
                })
                .detach();
                self.swarms.send = Some(panel.clone());
                panel
            }
        };
        let focus = panel.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        self.let_go(Some(Popup::SendSwarm));
        self.palette = None;
        self.chooser = Chooser::default();
        self.new_task = None;
        self.popup = Some(Popup::SendSwarm);
        cx.notify();
    }

    /// Sends `words` to the agent `to`, in the background. Taken, the panel closes and the bar
    /// says so; refused, the panel says why, or closed meanwhile the bar.
    fn deliver_swarm(
        &mut self,
        id: &str,
        panel: &Entity<SendSwarmView>,
        to: &str,
        words: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = Client::local(self.template.corral.clone());
        let (name, words) = (to.to_owned(), words.to_owned());
        let sent =
            cx.background_spawn(
                async move { client.deliver(&name, &words, &AtomicBool::new(false)) },
            );
        let round = self.swarm(id).map(Swarm::follow_ups);
        let (id, panel, to) = (id.to_owned(), panel.clone(), to.to_owned());
        cx.spawn_in(window, async move |this, cx| {
            let result = sent.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.local_sidebar().read(cx).refresh();
                let how = match &result {
                    Ok(taken) if taken.unconfirmed => How::Unsure,
                    Ok(_) => How::Taken,
                    Err(refused) => How::Not(swarm_send_view::unsent(&to, refused)),
                };
                panel.update(cx, |panel, cx| panel.went(&how, cx));
                let open = this.swarms.send.as_ref() == Some(&panel)
                    && this.popup == Some(Popup::SendSwarm);
                if open && result.is_err() {
                    return;
                }
                // Nothing of it once a follow-up was asked meanwhile.
                let same = this.swarm(&id).map(Swarm::follow_ups) == round;
                if let Some(room) = this.swarms.rooms.get_mut(&id).filter(|_| same) {
                    // The bar says what was done last.
                    room.unclosed = None;
                    room.sent = Some(Sent { to, at: now(), how });
                }
                if open {
                    this.close_popup(window, cx);
                }
                this.tell_swarms(cx);
            });
        })
        .detach();
    }

    /// Every table in the window's colours and code font, and the dialog.
    pub(super) fn restyle_swarms(&self, cx: &mut Context<Self>) {
        for view in self.swarms.views.values() {
            let (theme, mono) = (self.theme.clone(), mono_font(&self.template));
            view.update(cx, |view, cx| view.restyle(theme, mono, cx));
        }
        let dialogs = [&self.swarms.dialog, &self.swarms.card_dialog];
        let dialogs = dialogs.into_iter().flatten();
        for dialog in dialogs.chain(self.swarms.suggested.values()) {
            let (theme, mono) = (self.theme.clone(), mono_font(&self.template));
            dialog.update(cx, |dialog, cx| dialog.restyle(theme, mono, cx));
        }
        if let Some(past) = &self.swarms.past {
            let theme = self.theme.clone();
            past.update(cx, |past, cx| past.set_theme(theme, cx));
        }
        if let Some(send) = &self.swarms.send {
            let theme = self.theme.clone();
            send.update(cx, |send, cx| send.set_theme(theme, cx));
        }
    }

    /// `New Swarm…`: the dialog, as it was left.
    pub fn new_swarm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.only_here(Only::NewSwarm, cx) {
            return;
        }
        let (cwd, limits) = (self.seed(cx).project, self.swarms.limits);
        let kept = self.swarms.dialog.clone();
        let dialog = match kept.filter(|dialog| !dialog.read(cx).started()) {
            Some(dialog) => {
                if self.popup != Some(Popup::NewSwarm)
                    || self.swarms.showing.as_ref() != Some(&dialog)
                {
                    dialog.update(cx, |dialog, cx| dialog.reopen(cwd, limits, cx));
                }
                dialog
            }
            None => {
                let theme = self.theme.clone();
                let mono = mono_font(&self.template);
                let dialog = cx.new(|cx| NewSwarmView::new(theme, mono, None, cwd, limits, cx));
                cx.subscribe_in(&dialog, window, Self::on_new_swarm)
                    .detach();
                self.swarms.dialog = Some(dialog.clone());
                dialog
            }
        };
        self.show_swarm_dialog(&dialog, window, cx);
    }

    /// `Discuss in swarm` on a card: the dialog filled in for its task (P5-266), or as it was left
    /// if it was on this card last. The menu's stays as it is. One a controller set up for the task
    /// takes the place of a dialog in which nothing was changed (P5-277).
    pub(super) fn discuss(
        &mut self,
        task: new_swarm_view::Task,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (cwd, limits) = (task.repo.display().to_string(), self.swarms.limits);
        let kept = self.swarms.card_dialog.clone().filter(|dialog| {
            let dialog = dialog.read(cx);
            !dialog.started() && dialog.of_card(&task)
        });
        let set_up = self.swarms.suggestions.for_task(&task.repo, &task.id);
        if let Some(id) = set_up.map(|one| one.id.clone())
            && !(kept.as_ref()).is_some_and(|dialog| dialog.read(cx).changed(cx))
        {
            return self.open_suggestion(&id, window, cx);
        }
        let dialog = match kept {
            Some(dialog) => {
                dialog.update(cx, |dialog, cx| {
                    dialog.retitle(task, cx);
                    dialog.reopen(cwd, limits, cx);
                });
                dialog
            }
            None => {
                let (theme, mono) = (self.theme.clone(), mono_font(&self.template));
                let dialog =
                    cx.new(|cx| NewSwarmView::new(theme, mono, Some(task), cwd, limits, cx));
                cx.subscribe_in(&dialog, window, Self::on_new_swarm)
                    .detach();
                self.swarms.card_dialog = Some(dialog.clone());
                dialog
            }
        };
        self.show_swarm_dialog(&dialog, window, cx);
    }

    fn show_swarm_dialog(
        &mut self,
        dialog: &Entity<NewSwarmView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.let_go(Some(Popup::NewSwarm));
        self.palette = None;
        self.chooser = Chooser::default();
        self.new_task = None;
        self.popup = Some(Popup::NewSwarm);
        self.swarms.showing = Some(dialog.clone());
        let focus = dialog.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        cx.notify();
    }

    /// The dialog that shows, or showed last: the menu's, a card's or a suggestion's.
    pub(super) fn swarm_dialog(&self) -> Option<&Entity<NewSwarmView>> {
        self.swarms.showing.as_ref()
    }

    /// `Past Swarms…`: every swarm there was, read now (P5-270).
    pub fn past_swarms(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.only_here(Only::PastSwarms, cx) {
            return;
        }
        let theme = self.theme.clone();
        let past = cx.new(|cx| PastSwarmsView::new(theme, cx));
        cx.subscribe_in(&past, window, Self::on_past_swarms)
            .detach();
        let focus = past.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        self.let_go(Some(Popup::PastSwarms));
        self.swarms.past = Some(past);
        self.palette = None;
        self.chooser = Chooser::default();
        self.new_task = None;
        self.popup = Some(Popup::PastSwarms);
        cx.notify();
    }

    fn on_past_swarms(
        &mut self,
        past: &Entity<PastSwarmsView>,
        event: &PastSwarmsEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Not from one fading out.
        if self.swarms.past.as_ref() != Some(past) || self.popup != Some(Popup::PastSwarms) {
            return;
        }
        match event {
            PastSwarmsEvent::Open(id) => {
                self.close_popup(window, cx);
                self.open_swarm(id, window, cx);
            }
            PastSwarmsEvent::New => self.new_swarm(window, cx),
            PastSwarmsEvent::Close => self.close_popup(window, cx),
        }
    }

    fn on_new_swarm(
        &mut self,
        dialog: &Entity<NewSwarmView>,
        event: &NewSwarmEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ours = self.swarm_dialog() == Some(dialog);
        let open = ours && self.popup == Some(Popup::NewSwarm);
        match event {
            NewSwarmEvent::Started(id) => {
                if open {
                    self.close_popup(window, cx);
                }
                self.on_local(|this| {
                    let before = this.workspace.active_pane();
                    if open {
                        this.open_swarm(id, window, cx);
                    } else {
                        // Closed meanwhile, the user is at something else: its tab waits.
                        this.workspace.new_tab(Shown::Swarm(id.clone()));
                        this.workspace.focus(before);
                        this.fill(window, cx);
                        this.sync(cx);
                    }
                    this.sidebar.update(cx, |sidebar, cx| {
                        if !open {
                            sidebar.note("The swarm has started".into(), false, cx);
                        }
                        sidebar.refresh();
                    });
                });
                self.follow_swarms(window, cx);
                self.read_again(id, window, cx);
                let started = State::Started { swarm: id.clone() };
                self.decide_suggestion(dialog, started, window, cx);
            }
            NewSwarmEvent::Failed(why) => {
                // Another may have come meanwhile.
                self.suggestions_changed(window, cx);
                if open {
                    return;
                }
                let text = format!("The swarm did not start: {why}");
                self.local_sidebar()
                    .clone()
                    .update(cx, |sidebar, cx| sidebar.note(text, true, cx));
            }
            NewSwarmEvent::Decline => {
                self.decide_suggestion(dialog, State::Declined, window, cx);
                if open {
                    self.close_popup(window, cx);
                }
            }
            NewSwarmEvent::UseNewer => self.use_newer(dialog, window, cx),
            NewSwarmEvent::Close if open => self.close_popup(window, cx),
            NewSwarmEvent::Close => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{card::Line, layout_state::Layout};
    use gpui::{Modifiers, VisualTestContext};
    use serde_json::{Value, json};
    use std::path::PathBuf;

    const CORRAL: &str = r#"#!/bin/sh
case "$1" in
ls) cat "$HOME/ls" ;;
status)
    own="$HOME/status-$(echo "$2" | tr / _)"
    if [ -f "$own" ]; then cat "$own"; exit; fi
    labels='{}'
    case "$2" in swarm/*) labels='{"swarm":"261231-1"}' ;; esac
    echo '{"ok":true,"name":"'"$2"'","instance":"i","kind":"claude","state":"idle","state_started":100.0,"cwd":"/demo","labels":'"$labels"'}' ;;
attach) echo "$2" >> "$HOME/attached"; exec /bin/cat ;;
send)
    if [ -f "$HOME/no-send" ]; then cat "$HOME/no-send"; exit 3; fi
    printf "%s|" "$2" "$3" >> "$HOME/sent"
    echo "{\"ok\":true}" ;;
*) echo '{"ok":true}' ;;
esac
"#;

    /// A ranch that writes down what it is asked, tells of the swarm in `swarm`, `--after` a
    /// message only those after it, and says no with what is in `no-<command>`.
    const RANCH: &str = r#"#!/bin/sh
shift
echo "$1 $2 $4" >> "$HOME/asked"
if [ -f "$HOME/no-$1" ]; then
    cat "$HOME/no-$1"
    [ "$1" = show ] && exit 3
    exit 4
fi
case "$1" in
ls) cat "$HOME/swarms" ;;
show) cat "$HOME/after-$4" ;;
start)
    cat "$3" > "$HOME/topic"
    shift 3
    echo "$*" > "$HOME/started"
    cp "$HOME/agents" "$HOME/ls"
    cat "$HOME/after-0" ;;
tell) printf '%s' "$3" > "$HOME/told"; echo '{"ok":true}' ;;
ask) printf "%s|" "$@" > "$HOME/question"; cat "$HOME/after-0" ;;
*) echo '{"ok":true}' ;;
esac
"#;

    const ID: &str = "261231-1";
    const MEMBERS: [(&str, &str); 3] =
        [("claude", "claude"), ("codex", "codex"), ("组长", "leader")];

    /// Runs the test `name` in a process of its own, whose home has [`CORRAL`] and [`RANCH`]; true
    /// there, false in the one that started it, which has nothing more to do.
    fn at_home(name: &str) -> bool {
        const CHILD: &str = "PADDOCK_SWARM_TEST";
        if std::env::var_os(CHILD).is_some() {
            return true;
        }
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("paddock-table-{}-{name}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        for (name, script) in [("corral", CORRAL), ("ranch", RANCH)] {
            let path = dir.join(name);
            std::fs::write(&path, script).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let agent = |name: String| json!({"name": name, "instance": "i"});
        let mut agents = vec![agent("demo/main".into())];
        let listed = json!({"ok": true, "agents": agents});
        std::fs::write(dir.join("ls"), listed.to_string()).unwrap();
        agents.extend(MEMBERS.map(|(_, name)| agent(format!("swarm/{ID}/{name}"))));
        let listed = json!({"ok": true, "agents": agents});
        std::fs::write(dir.join("agents"), listed.to_string()).unwrap();
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                &format!("window::swarm_part::tests::{name}"),
                "--nocapture",
            ])
            .env(CHILD, "1")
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
        false
    }

    fn home(name: &str) -> PathBuf {
        PathBuf::from(std::env::var("HOME").unwrap()).join(name)
    }

    fn written(name: &str) -> String {
        std::fs::read_to_string(home(name)).unwrap_or_default()
    }

    fn write(name: &str, value: &Value) {
        std::fs::write(home(name), value.to_string()).unwrap();
    }

    /// The swarm in `phase` with `said` on its board, changed by `with`.
    fn runs(phase: &str, said: usize, with: Value) {
        let members = MEMBERS.map(|(id, name)| {
            let role = if name == "leader" { "leader" } else { "member" };
            let (state, left) = if id == "codex" {
                ("thinking", 2)
            } else {
                ("waiting", 3)
            };
            json!({"id": id, "role": role, "agent": format!("swarm/{ID}/{name}"),
                "state": state, "turns_left": left, "problem": null})
        });
        let mut swarm = json!({"ok": true, "id": ID, "topic": "Which pane?\nAnd why?",
            "cwd": "/demo", "phase": phase, "end_reason": null, "postman": "running",
            "elapsed": 300, "minutes": 20, "turns": 4, "members": members, "draft": null,
            "conclusion": null});
        for (key, value) in with.as_object().into_iter().flatten() {
            swarm[key] = value.clone();
        }
        for after in 0..=said {
            let messages: Vec<Value> = (after + 1..=said)
                .map(|n| {
                    let from = MEMBERS[n % 3].0;
                    json!({"n": n, "from": from, "role": "member", "at": 1000.0 + n as f64,
                        "text": format!("Message {n}, after #{}", n - 1)})
                })
                .collect();
            swarm["messages"] = json!(messages);
            write(&format!("after-{after}"), &swarm);
        }
        let listed = json!({"id": ID, "topic": "Which pane?", "phase": phase});
        write("swarms", &json!({"ok": true, "swarms": [listed]}));
    }

    fn open(cx: &mut gpui::TestAppContext) -> (Entity<PaddockWindow>, &mut VisualTestContext) {
        cx.executor().allow_parking();
        cx.update(|cx| {
            cx.bind_keys(menu::bindings());
            cx.bind_keys(crate::text_input::bindings());
        });
        let config = Config {
            mascot_enabled: false,
            ..Config::default()
        };
        let options = Options {
            corral: home("corral").display().to_string(),
            ..crate::view::tests::shell_options()
        };
        let store: (Store, Option<Layout>) = Store::open(Some(home("layout.json")));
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
                store,
                window,
                cx,
            )
        });
        cx.simulate_resize(size(px(1500.0), px(900.0)));
        (root, cx)
    }

    /// Time goes on until `done`, which `what` says.
    fn until(
        cx: &mut VisualTestContext,
        what: &str,
        mut done: impl FnMut(&mut VisualTestContext) -> bool,
    ) {
        let began = Instant::now();
        while !done(cx) {
            assert!(began.elapsed() < Duration::from_secs(20), "never {what}");
            std::thread::sleep(Duration::from_millis(20));
            cx.executor().advance_clock(Duration::from_millis(100));
            cx.run_until_parked();
        }
    }

    fn settle(cx: &mut VisualTestContext, seconds: u32) {
        for _ in 0..seconds * 4 {
            cx.executor().advance_clock(Duration::from_millis(250));
            cx.run_until_parked();
        }
    }

    fn there(cx: &mut VisualTestContext, what: &'static str) -> bool {
        cx.debug_bounds(what).is_some()
    }

    fn click(cx: &mut VisualTestContext, what: &'static str) {
        let at = cx.debug_bounds(what).expect(what).center();
        cx.simulate_click(at, Modifiers::default());
        cx.run_until_parked();
    }

    /// The table of [`ID`]'s swarm, opened from its row.
    fn table(cx: &mut VisualTestContext) {
        until(cx, "a row", |cx| there(cx, "swarm-row-261231-1"));
        click(cx, "swarm-row-261231-1");
        until(cx, "a table", |cx| there(cx, "swarm-board"));
    }

    fn view(root: &Entity<PaddockWindow>, cx: &VisualTestContext) -> Entity<SwarmView> {
        root.read_with(cx, |root, _| root.swarms.views[ID].clone())
    }

    fn numbers(root: &Entity<PaddockWindow>, cx: &VisualTestContext) -> Vec<usize> {
        view(root, cx).read_with(cx, |view, _| view.numbers())
    }

    /// What is in the board's box.
    fn typed(root: &Entity<PaddockWindow>, cx: &VisualTestContext) -> String {
        view(root, cx).read_with(cx, |view, cx| view.input().read(cx).text().to_owned())
    }

    /// The agents with a card in the list.
    fn cards(root: &Entity<PaddockWindow>, cx: &VisualTestContext) -> Vec<String> {
        root.read_with(cx, |root, cx| {
            let panel = root.sidebar.read(cx).panel();
            let lines = crate::card::unfolded(panel, None, None, &[], None, now());
            let cards = lines.into_iter().filter_map(|line| match line {
                Line::Agent(card) => Some(card.name.clone()),
                _ => None,
            });
            cards.collect()
        })
    }

    #[gpui::test]
    fn a_swarm_goes_on_from_its_start_to_its_conclusion(cx: &mut gpui::TestAppContext) {
        if !at_home("a_swarm_goes_on_from_its_start_to_its_conclusion") {
            return;
        }
        runs("first_round", 0, json!({}));
        let (root, vcx) = open(cx);
        root.update_in(vcx, |root, window, cx| root.new_swarm(window, cx));
        vcx.run_until_parked();
        // Nothing to talk about yet.
        click(vcx, "new-swarm-start");
        let topic = "-n \"Which\" pane?\n  $(touch oops) `it's`";
        vcx.simulate_input(topic);
        // One alone is no discussion.
        for line in ["new-swarm-row-2-remove", "new-swarm-row-1-remove"] {
            click(vcx, line);
        }
        click(vcx, "new-swarm-start");
        assert_eq!(written("started"), "");
        until(vcx, "its kinds", |cx| there(cx, "new-swarm-limited"));
        click(vcx, "new-swarm-add");
        click(vcx, "new-swarm-add-codex");
        click(vcx, "new-swarm-start");
        until(vcx, "started", |cx| there(cx, "swarm-board"));
        assert_eq!(written("topic"), topic);
        assert_eq!(
            written("started"),
            "--with claude,codex --cwd / --turns 4 --minutes 20\n"
        );
        assert!(!home("oops").exists());
        // The dialog fades out by the real clock.
        until(vcx, "closed", |cx| {
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            !there(cx, "new-swarm")
        });
        root.read_with(vcx, |root, _| assert_eq!(root.workspace.tabs.len(), 2));
        assert!(numbers(&root, vcx).is_empty());

        runs("discussing", 2, json!({}));
        until(vcx, "two", |cx| numbers(&root, cx) == [1, 2]);
        runs("discussing", 5, json!({}));
        until(vcx, "five", |cx| numbers(&root, cx) == [1, 2, 3, 4, 5]);
        settle(vcx, 3);
        assert_eq!(numbers(&root, vcx), [1, 2, 3, 4, 5], "each once");
        // Only what is new is asked for.
        assert!(written("asked").ends_with(&format!("show {ID} 5\n")));

        // Its tab closed, it goes on; its row shows it again.
        vcx.simulate_keystrokes("cmd-w");
        vcx.run_until_parked();
        assert!(!there(vcx, "swarm-board"));
        runs("reviewing", 7, json!({"draft": "## Draft\nBy pane."}));
        table(vcx);
        until(vcx, "seven", |cx| numbers(&root, cx).len() == 7);
        assert!(there(vcx, "swarm-page-paper") && !there(vcx, "swarm-paper"));

        // Another paddock has it open where it was.
        let (root, cx) = open(cx);
        until(cx, "read again", |cx| {
            there(cx, "swarm-board") && numbers(&root, cx).len() == 7
        });
        let done = json!({"draft": "By pane.", "conclusion": "## By pane\nSee #3.",
            "end_reason": "concluded", "postman": "exited"});
        runs("ended", 7, done);
        until(cx, "the conclusion", |cx| there(cx, "swarm-paper"));
        assert!(!there(cx, "swarm-draft") && there(cx, "swarm-end"));
        assert!(there(cx, "swarm-close") && !there(cx, "swarm-stop"));
        click(cx, "swarm-page-table");
        assert!(there(cx, "swarm-table"));

        // Closed, it is read no more; what was said stays.
        runs(
            "closed",
            7,
            json!({"conclusion": "By pane.", "end_reason": "concluded"}),
        );
        click(cx, "swarm-close");
        click(cx, "swarm-yes");
        until(cx, "closed", |cx| {
            root.read_with(cx, |root, _| root.swarm(ID).is_some_and(Swarm::closed))
        });
        settle(cx, 2);
        let asked = written("asked").matches("show").count();
        settle(cx, 15);
        assert_eq!(written("asked").matches("show").count(), asked);
        assert_eq!(numbers(&root, cx).len(), 7);
    }

    #[gpui::test]
    fn what_this_paddock_does_not_know_is_shown_as_it_is(cx: &mut gpui::TestAppContext) {
        if !at_home("what_this_paddock_does_not_know_is_shown_as_it_is") {
            return;
        }
        std::fs::copy(home("agents"), home("ls")).unwrap();
        let members = json!([
            {"id": "claude", "role": "referee", "agent": format!("swarm/{ID}/claude"),
                "state": "napping", "turns_left": null, "problem": null, "mood": [1]},
            {"id": "robot", "role": "member", "agent": format!("swarm/{ID}/robot"),
                "state": "thinking", "turns_left": 9, "problem": null}]);
        runs(
            "voting",
            1,
            json!({"members": members, "weather": {"wind": 3}}),
        );
        let (root, cx) = open(cx);
        table(cx);
        assert!(there(cx, "swarm-seat-claude") && there(cx, "swarm-seat-robot"));
        let says = |root: &Entity<PaddockWindow>, cx: &VisualTestContext| {
            root.read_with(cx, |root, _| {
                let swarm = root.swarm(ID).unwrap();
                let word = swarm.word(&swarm.members[0]).to_owned();
                (
                    word,
                    swarm.phase_name().to_owned(),
                    swarm.why_none().to_owned(),
                )
            })
        };
        let (word, phase, _) = says(&root, cx);
        assert_eq!((word.as_str(), phase.as_str()), ("napping", "voting"));
        // Something can still be said in a phase that is new.
        assert!(there(cx, "swarm-send") && there(cx, "swarm-stop"));
        runs(
            "ended",
            1,
            json!({"members": members, "end_reason": "eclipse"}),
        );
        until(cx, "over", |cx| there(cx, "swarm-end"));
        assert_eq!(says(&root, cx).2, "eclipse");
    }

    #[gpui::test]
    fn a_swarms_agents_are_in_its_row_while_ranch_tells_of_it(cx: &mut gpui::TestAppContext) {
        if !at_home("a_swarms_agents_are_in_its_row_while_ranch_tells_of_it") {
            return;
        }
        runs("discussing", 2, json!({}));
        let (root, cx) = open(cx);
        until(cx, "listed", |cx| cards(&root, cx) == ["demo/main"]);
        settle(cx, 30);
        assert_eq!(written("asked"), "", "no swarm, no ranch");
        assert!(!there(cx, "swarm-row-261231-1"));

        std::fs::copy(home("agents"), home("ls")).unwrap();
        until(cx, "a row", |cx| there(cx, "swarm-row-261231-1"));
        assert_eq!(cards(&root, cx), ["demo/main"]);
        // Off the screen it is not read each second.
        let asked = written("asked").matches("show").count();
        settle(cx, 6);
        let more = written("asked").matches("show").count() - asked;
        assert!((1..=3).contains(&more), "{more} in 6 s");

        // One that ranch cannot tell of any more keeps them in its row, which says so.
        let no = json!({"ok": false, "error": "not_found", "message": "没有这一场"});
        write("no-show", &no);
        until(cx, "unread", |cx| there(cx, "swarm-row-unread"));
        assert!(there(cx, "swarm-row-261231-1"));
        assert_eq!(cards(&root, cx), ["demo/main"]);
        settle(cx, 2);
        let asked = written("asked").matches("show").count();
        settle(cx, 40);
        assert_eq!(written("asked").matches("show").count(), asked);
    }

    #[gpui::test]
    fn what_is_refused_says_why_and_loses_nothing(cx: &mut gpui::TestAppContext) {
        if !at_home("what_is_refused_says_why_and_loses_nothing") {
            return;
        }
        std::fs::copy(home("agents"), home("ls")).unwrap();
        runs("discussing", 2, json!({}));
        let (root, cx) = open(cx);
        table(cx);
        let words = "-n \"先不管\" `id`";
        cx.simulate_input(words);
        cx.simulate_keystrokes("shift-enter");
        cx.simulate_input("  $HOME");
        let words = format!("{words}\n  $HOME");
        let no = json!({"ok": false, "error": "denied", "message": "组长已开始改定"});
        write("no-tell", &no);
        cx.simulate_keystrokes("enter");
        until(cx, "refused", |cx| there(cx, "swarm-refused"));
        assert_eq!(
            (typed(&root, cx), written("told")),
            (words.clone(), String::new())
        );
        std::fs::remove_file(home("no-tell")).unwrap();
        cx.simulate_keystrokes("enter");
        until(cx, "sent", |cx| typed(&root, cx).is_empty());
        assert_eq!(written("told"), words);
        assert!(!there(cx, "swarm-refused"));
        // A name goes in as ranch knows it.
        cx.simulate_input("@co");
        assert!(there(cx, "swarm-name-codex") && !there(cx, "swarm-name-claude"));
        cx.simulate_keystrokes("tab");
        assert_eq!(typed(&root, cx), "@codex ");
        cx.simulate_input("看");

        write("no-stop", &no);
        click(cx, "swarm-stop");
        click(cx, "swarm-no");
        assert!(there(cx, "swarm-stop") && !written("asked").contains("stop"));
        click(cx, "swarm-stop");
        click(cx, "swarm-yes");
        until(cx, "not stopped", |cx| there(cx, "swarm-unended"));
        assert!(there(cx, "swarm-stop"));
        assert_eq!(typed(&root, cx), "@codex 看");
        std::fs::remove_file(home("no-stop")).unwrap();
        runs("ended", 2, json!({"end_reason": "stopped"}));
        click(cx, "swarm-stop");
        click(cx, "swarm-yes");
        until(cx, "stopped", |cx| there(cx, "swarm-close"));
        assert!(!there(cx, "swarm-unended"));
        write(
            "no-close",
            &json!({"ok": false, "error": "close_failed", "message": "还有没关掉的",
                "failed": [format!("swarm/{ID}/leader")]}),
        );
        click(cx, "swarm-close");
        click(cx, "swarm-yes");
        until(cx, "not closed", |cx| there(cx, "swarm-unended"));
        assert!(there(cx, "swarm-close"), "to be tried again");

        // Nor what was typed for one that did not start.
        write("no-start", &no);
        root.update_in(cx, |root, window, cx| root.new_swarm(window, cx));
        cx.run_until_parked();
        cx.simulate_input("Which pane?");
        click(cx, "new-swarm-start");
        until(cx, "not started", |cx| there(cx, "new-swarm-failure"));
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        root.update_in(cx, |root, window, cx| root.new_swarm(window, cx));
        cx.run_until_parked();
        assert!(there(cx, "new-swarm-failure"));
        std::fs::remove_file(home("no-start")).unwrap();
        click(cx, "new-swarm-start");
        until(cx, "started", |_| written("topic") == "Which pane?");
    }

    /// A ranch that says what can be chosen (R95), cannot list omp's models, and keeps the roster it
    /// is started with in `roster`.
    fn chooses() {
        let script = RANCH.replace(
            "start)\n",
            "start)\n    [ \"$4\" = --roster ] && cat \"$5\" > \"$HOME/roster\"\n",
        );
        let script = script.replace(
            "case \"$1\" in\nls)",
            r#"case "$1" in
kinds) cat "$HOME/kinds" ;;
models)
    if [ "$2" = omp ]; then
        echo '{"ok":false,"error":"failed","message":"omp is not signed in"}'
        exit 1
    fi
    echo '{"ok":true,"models":[{"id":"a/fast","efforts":["low"]},{"id":"a/slow","efforts":null}]}' ;;
ls)"#,
        );
        assert!(script.contains("--roster") && script.contains("a/fast"));
        std::fs::write(home("ranch"), script).unwrap();
        let efforts = json!(["low", "medium", "high", "xhigh", "max"]);
        let kind = |kind: &str, efforts: &Value, list: bool| json!({"kind": kind, "efforts": efforts, "model_list": list});
        let kinds = [
            kind("claude", &efforts, false),
            kind("codex", &efforts, false),
            kind("agy", &Value::Null, true),
            kind("canter", &Value::Null, false),
            kind("pi", &efforts, true),
            kind("omp", &efforts, true),
        ];
        write(
            "kinds",
            &json!({"ok": true, "min": 2, "max": 5, "kinds": kinds}),
        );
    }

    /// The dialog, once ranch said what can be chosen in it.
    fn choosing(root: &Entity<PaddockWindow>, cx: &mut VisualTestContext) {
        root.update_in(cx, |root, window, cx| root.new_swarm(window, cx));
        cx.run_until_parked();
        until(cx, "its kinds", |_| written("asked").contains("kinds"));
        until(cx, "something to choose", |cx| {
            click(cx, "new-swarm-row-0-model");
            there(cx, "new-swarm-menu")
        });
        cx.simulate_keystrokes("escape");
        assert!(there(cx, "new-swarm") && !there(cx, "new-swarm-menu"));
    }

    #[gpui::test]
    fn who_takes_part_goes_to_ranch_as_it_was_chosen(cx: &mut gpui::TestAppContext) {
        if !at_home("who_takes_part_goes_to_ranch_as_it_was_chosen") {
            return;
        }
        runs("first_round", 0, json!({}));
        chooses();
        // Settings that cannot be read stand in nobody's way.
        std::fs::create_dir(home(".claude")).unwrap();
        std::fs::write(home(".claude/settings.json"), "{").unwrap();
        let (root, cx) = open(cx);
        choosing(&root, cx);
        cx.simulate_input("Which pane?");
        // Two of one setup, agy out, and another line of the same kind.
        click(cx, "new-swarm-row-0-model");
        click(cx, "new-swarm-pick-opus[1m]");
        click(cx, "new-swarm-row-0-effort");
        assert!(!there(cx, "new-swarm-pick-max"), "not offered");
        click(cx, "new-swarm-pick-high");
        click(cx, "new-swarm-row-0-more");
        click(cx, "new-swarm-row-2-remove");
        click(cx, "new-swarm-add");
        click(cx, "new-swarm-add-claude");
        click(cx, "new-swarm-lead-effort");
        click(cx, "new-swarm-pick-low");
        // ranch cannot say which models omp has: a name typed goes all the same.
        click(cx, "new-swarm-add");
        click(cx, "new-swarm-add-omp");
        click(cx, "new-swarm-row-3-model");
        until(cx, "no list", |cx| there(cx, "new-swarm-unlisted"));
        cx.simulate_input("deepseek/new one");
        cx.simulate_keystrokes("enter");
        assert!(!there(cx, "new-swarm-menu"));
        // Five is the most there can be.
        assert_eq!(asked(&root, cx).0, "Which pane?");
        click(cx, "new-swarm-row-1-more");
        click(cx, "new-swarm-add");
        assert!(!there(cx, "new-swarm-menu"));
        click(cx, "new-swarm-start");
        until(cx, "started", |_| !written("started").is_empty());
        let roster: Value = serde_json::from_str(&written("roster")).unwrap();
        assert_eq!(
            roster,
            json!({"members": [
                {"kind": "claude", "model": "opus[1m]", "effort": "high", "count": 2},
                {"kind": "codex"},
                {"kind": "claude"},
                {"kind": "omp", "model": "deepseek/new one"}],
            "leader": {"effort": "low"}})
        );
        let args = written("started");
        assert!(args.starts_with("--roster "), "{args}");
        assert!(
            args.ends_with(" --cwd / --turns 4 --minutes 20\n"),
            "{args}"
        );
        let file = args.split(' ').nth(1).unwrap();
        until(cx, "the file gone", |_| {
            !std::path::Path::new(file).exists()
        });
    }

    #[gpui::test]
    fn another_model_drops_the_effort_it_does_not_take(cx: &mut gpui::TestAppContext) {
        if !at_home("another_model_drops_the_effort_it_does_not_take") {
            return;
        }
        runs("first_round", 0, json!({}));
        chooses();
        let (root, cx) = open(cx);
        choosing(&root, cx);
        cx.simulate_input("Which pane?");
        click(cx, "new-swarm-add");
        click(cx, "new-swarm-add-pi");
        click(cx, "new-swarm-row-3-effort");
        click(cx, "new-swarm-pick-high");
        click(cx, "new-swarm-row-3-model");
        until(cx, "a list", |cx| there(cx, "new-swarm-pick-a/fast"));
        click(cx, "new-swarm-pick-a/fast");
        click(cx, "new-swarm-start");
        until(cx, "started", |_| !written("started").is_empty());
        let roster: Value = serde_json::from_str(&written("roster")).unwrap();
        assert_eq!(
            roster["members"][3],
            json!({"kind": "pi", "model": "a/fast"})
        );
        assert_eq!(roster.get("leader"), None);
    }

    #[gpui::test]
    fn an_older_ranch_still_starts_its_four_kinds(cx: &mut gpui::TestAppContext) {
        if !at_home("an_older_ranch_still_starts_its_four_kinds") {
            return;
        }
        runs("first_round", 0, json!({}));
        let old =
            r#"kinds) echo '{"ok":false,"error":"usage","message":"unknown command"}'; exit 2 ;;"#;
        let script = RANCH.replace(
            "case \"$1\" in\nls)",
            &format!("case \"$1\" in\n{old}\nls)"),
        );
        assert_ne!(script, RANCH);
        std::fs::write(home("ranch"), script).unwrap();
        let (root, cx) = open(cx);
        root.update_in(cx, |root, window, cx| root.new_swarm(window, cx));
        cx.run_until_parked();
        cx.simulate_input("Which pane?");
        until(cx, "told so", |cx| there(cx, "new-swarm-limited"));
        assert!(!there(cx, "new-swarm-row-0-model") && !there(cx, "new-swarm-lead-model"));
        click(cx, "new-swarm-add");
        assert!(!there(cx, "new-swarm-add-claude") && !there(cx, "new-swarm-add-pi"));
        click(cx, "new-swarm-add-canter");
        // All four are in.
        click(cx, "new-swarm-add");
        assert!(!there(cx, "new-swarm-menu"));
        click(cx, "new-swarm-start");
        until(cx, "started", |_| !written("started").is_empty());
        assert_eq!(
            written("started"),
            "--with claude,codex,agy,canter --cwd / --turns 4 --minutes 20\n"
        );
    }

    /// The dialog starts from what Settings has; changed in it, that is for one swarm only.
    #[gpui::test]
    fn a_swarm_is_as_long_as_settings_or_its_dialog_says(cx: &mut gpui::TestAppContext) {
        if !at_home("a_swarm_is_as_long_as_settings_or_its_dialog_says") {
            return;
        }
        runs("first_round", 0, json!({}));
        let (root, cx) = open(cx);
        let saved = |root: &Entity<PaddockWindow>, cx: &mut VisualTestContext, text: &str| {
            let config = Config::parse(text).unwrap();
            root.update(cx, |root, cx| root.apply(&config, cx));
        };
        let ask = |root: &Entity<PaddockWindow>, cx: &mut VisualTestContext| {
            root.update_in(cx, |root, window, cx| root.new_swarm(window, cx));
            cx.run_until_parked();
        };
        let started = |cx: &mut VisualTestContext| {
            let _ = std::fs::remove_file(home("started"));
            click(cx, "new-swarm-start");
            until(cx, "started", |_| !written("started").is_empty());
            let args = written("started");
            until(cx, "closed", |cx| {
                cx.update(|window, _| window.refresh());
                cx.run_until_parked();
                !there(cx, "new-swarm")
            });
            args.trim().rsplit_once("--turns ").unwrap().1.to_owned()
        };
        saved(&root, cx, "swarm_turns = 11\nswarm_minutes = 15");
        ask(&root, cx);
        cx.simulate_input("Which pane?");
        // No further than twelve, nor under five minutes.
        for _ in 0..3 {
            click(cx, "new-swarm-turns-more");
            click(cx, "new-swarm-minutes-less");
        }
        // Left and opened again with a topic in it, it is as it was left.
        cx.simulate_keystrokes("escape");
        ask(&root, cx);
        assert_eq!(started(cx), "12 --minutes 5");

        // The next one is as Settings has it, and follows it until changed here.
        ask(&root, cx);
        cx.simulate_input("Which pane?");
        cx.simulate_keystrokes("escape");
        saved(&root, cx, "swarm_turns = 6\nswarm_minutes = 30");
        ask(&root, cx);
        assert_eq!(started(cx), "6 --minutes 30");
    }

    /// A name at the table shows that agent beside it, another one in the same place; neither an
    /// agent nor a shell takes the table's own pane.
    #[gpui::test]
    fn an_agent_opens_beside_its_table(cx: &mut gpui::TestAppContext) {
        if !at_home("an_agent_opens_beside_its_table") {
            return;
        }
        std::fs::copy(home("agents"), home("ls")).unwrap();
        runs("discussing", 2, json!({}));
        let (root, cx) = open(cx);
        table(cx);
        let shows = |root: &Entity<PaddockWindow>, cx: &VisualTestContext| {
            root.read_with(cx, |root, _| {
                let panes = root.workspace.tab().panes().into_iter();
                panes
                    .map(|pane| root.workspace.shown(pane).clone())
                    .collect::<Vec<_>>()
            })
        };
        let beside = |name: &str| {
            let agent = Shown::Agent(format!("swarm/{ID}/{name}"));
            vec![Shown::Swarm(ID.into()), agent]
        };
        click(cx, "swarm-seat-codex");
        assert_eq!(shows(&root, cx), beside("codex"));
        // Too narrow for both now, the table stays.
        settle(cx, 1);
        assert!(there(cx, "swarm-table") && !there(cx, "swarm-board"));
        click(cx, "swarm-seat-组长");
        assert_eq!(shows(&root, cx), beside("leader"));
        cx.simulate_keystrokes("cmd-w");
        settle(cx, 1);
        assert_eq!(shows(&root, cx), [Shown::Swarm(ID.into())]);
        assert!(there(cx, "swarm-board"));
        root.update_in(cx, |root, window, cx| {
            let metadata = root.sidebar.read(cx).metadata("demo/main");
            root.show_agent("demo/main", metadata, window, cx);
        });
        assert_eq!(shows(&root, cx), [Shown::Agent("demo/main".into())]);
        root.read_with(cx, |root, _| {
            assert_eq!(root.workspace.swarms(), [ID]);
        });
    }

    /// What the run's ranch lists: a number, a topic, how many hours ago it was started and how it
    /// stands, the newest first.
    fn lists(swarms: &[(&str, &str, f64, Value)]) {
        let swarms: Vec<Value> = swarms
            .iter()
            .map(|(id, topic, ago, with)| {
                let started = now() - ago * 3600.0;
                let mut swarm = json!({"id": id, "topic": topic, "cwd": "/demo", "task": null,
                    "phase": "closed", "end_reason": "done", "postman": "exited",
                    "started_at": started, "ended_at": started + 600.0,
                    "members": ["claude", "codex", "组长"], "has_conclusion": true});
                for (key, value) in with.as_object().into_iter().flatten() {
                    swarm[key] = value.clone();
                }
                swarm
            })
            .collect();
        write("swarms", &json!({"ok": true, "swarms": swarms}));
    }

    /// [`ID`]'s swarm closed, between a newer one and one that ended this paddock knows not how.
    fn past() {
        let gone = MEMBERS.map(|(id, name)| {
            let role = if name == "leader" { "leader" } else { "member" };
            json!({"id": id, "role": role, "agent": format!("swarm/{ID}/{name}"),
                "state": "gone", "turns_left": null, "problem": null})
        });
        runs(
            "closed",
            3,
            json!({"conclusion": "## By pane\nSee #3.", "end_reason": "done",
                "postman": "exited", "members": gone}),
        );
        lists(&[
            ("261231-2", "Newer", 1.0, json!({"cwd": "/other/place"})),
            (ID, "Which pane?\nAnd why?", 30.0, json!({})),
            (
                "261230-1",
                "Older",
                31.0,
                json!({"end_reason": "eclipse", "has_conclusion": false}),
            ),
        ]);
    }

    fn list(root: &Entity<PaddockWindow>, cx: &mut VisualTestContext) {
        root.update_in(cx, |root, window, cx| root.past_swarms(window, cx));
        until(cx, "a list", |cx| there(cx, "past-swarm-261231-1"));
    }

    fn popup(root: &Entity<PaddockWindow>, cx: &VisualTestContext) -> Option<Popup> {
        root.read_with(cx, |root, _| root.popup)
    }

    #[gpui::test]
    fn past_swarms_are_listed_once_and_found_by_typing(cx: &mut gpui::TestAppContext) {
        if !at_home("past_swarms_are_listed_once_and_found_by_typing") {
            return;
        }
        past();
        let (root, cx) = open(cx);
        until(cx, "listed", |cx| cards(&root, cx) == ["demo/main"]);
        settle(cx, 30);
        assert_eq!(written("asked"), "", "not opened, no ranch");

        // From the sidebar's menu.
        root.update(cx, |root, cx| {
            root.popup = Some(Popup::Actions);
            cx.notify();
        });
        cx.run_until_parked();
        click(cx, "menu-past-swarms");
        until(cx, "a list", |cx| there(cx, "past-swarm-261231-1"));
        settle(cx, 30);
        assert_eq!(written("asked").trim_end(), "ls", "read once");
        // The newest first, with those that are closed.
        let rows = [
            "past-swarm-261231-2",
            "past-swarm-261231-1",
            "past-swarm-261230-1",
        ];
        let tops = rows.map(|row| cx.debug_bounds(row).expect(row).top());
        assert!(tops[0] < tops[1] && tops[1] < tops[2]);
        assert!(!there(cx, "swarm-row-261231-1"), "not in the sidebar");

        cx.simulate_input("pane");
        assert_eq!(rows.map(|row| there(cx, row)), [false, true, false]);
        cx.simulate_keystrokes("cmd-a");
        cx.simulate_input("other/pl");
        assert_eq!(rows.map(|row| there(cx, row)), [true, false, false]);
        cx.simulate_input("zz");
        assert!(there(cx, "past-swarms-none"));
        cx.simulate_keystrokes("enter");
        assert_eq!(popup(&root, cx), Some(Popup::PastSwarms));
        cx.simulate_keystrokes("escape");
        assert_eq!(popup(&root, cx), None);

        // An input method's words are its own until they are picked.
        list(&root, cx);
        root.update_in(cx, |root, window, cx| {
            let input = root.swarms.past.as_ref().unwrap().read(cx).input().clone();
            input.update(cx, |input, cx| {
                gpui::EntityInputHandler::replace_and_mark_text_in_range(
                    input, None, "zz", None, window, cx,
                );
            });
            assert!(input.read(cx).composing());
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("down enter escape");
        assert_eq!(popup(&root, cx), Some(Popup::PastSwarms));
        root.read_with(cx, |root, cx| {
            let input = root.swarms.past.as_ref().unwrap().read(cx).input();
            assert!(input.read(cx).composing());
            assert_eq!(root.workspace.tabs.len(), 1);
        });
        assert_eq!(
            rows.map(|row| there(cx, row)),
            [true; 3],
            "not found by them"
        );
        root.update_in(cx, |root, window, cx| {
            let input = root.swarms.past.as_ref().unwrap().read(cx).input().clone();
            input.update(cx, |input, cx| {
                gpui::EntityInputHandler::replace_text_in_range(input, None, "pane", window, cx);
            });
        });
        cx.run_until_parked();
        assert_eq!(rows.map(|row| there(cx, row)), [false, true, false]);
        // A click beside it closes it.
        cx.simulate_click(point(px(20.0), px(700.0)), Modifiers::default());
        assert_eq!(popup(&root, cx), None);
        assert_eq!(written("asked").matches("ls").count(), 2);
        assert!(!written("asked").contains("show"));
    }

    #[gpui::test]
    fn a_closed_swarm_opens_to_be_read_and_nothing_more(cx: &mut gpui::TestAppContext) {
        if !at_home("a_closed_swarm_opens_to_be_read_and_nothing_more") {
            return;
        }
        past();
        let (root, vcx) = open(cx);
        list(&root, vcx);
        vcx.simulate_keystrokes("down enter");
        assert_eq!(popup(&root, vcx), None);
        until(vcx, "the list gone", |cx| !there(cx, "past-swarms"));
        until(vcx, "the conclusion", |cx| there(cx, "swarm-paper"));
        assert_eq!(numbers(&root, vcx), [1, 2, 3]);
        for gone in ["swarm-stop", "swarm-close", "swarm-send"] {
            assert!(!there(vcx, gone), "{gone}");
        }
        click(vcx, "swarm-page-table");
        for seat in ["swarm-seat-codex", "swarm-seat-组长"] {
            click(vcx, seat);
        }
        root.read_with(vcx, |root, _| {
            assert_eq!(root.workspace.tabs.len(), 2);
            assert_eq!(root.workspace.tab().panes().len(), 1);
        });
        // All of it read, it is read no more, and nothing else is run.
        settle(vcx, 2);
        let asked = written("asked").matches("show").count();
        settle(vcx, 15);
        assert_eq!(written("asked").matches("show").count(), asked);
        assert!(
            written("asked")
                .lines()
                .all(|line| line.starts_with("ls") || line.starts_with("show"))
        );
        assert_eq!(written("attached"), "");
        assert!(!there(vcx, "swarm-row-261231-1"));

        // Open already, it is gone to.
        root.update_in(vcx, |root, window, cx| root.select_tab(0, window, cx));
        list(&root, vcx);
        click(vcx, "past-swarm-261231-1");
        root.read_with(vcx, |root, _| {
            assert_eq!(
                (root.workspace.tabs.len(), root.workspace.active_tab),
                (2, 1)
            );
        });
        assert!(there(vcx, "swarm-board"));

        let (root, cx) = open(cx);
        until(cx, "read again", |cx| there(cx, "swarm-board"));
        until(cx, "three", |cx| numbers(&root, cx) == [1, 2, 3]);
    }

    #[gpui::test]
    fn a_swarm_not_closed_yet_opens_as_from_its_row(cx: &mut gpui::TestAppContext) {
        if !at_home("a_swarm_not_closed_yet_opens_as_from_its_row") {
            return;
        }
        std::fs::copy(home("agents"), home("ls")).unwrap();
        runs("discussing", 2, json!({}));
        let (root, cx) = open(cx);
        until(cx, "a row", |cx| there(cx, "swarm-row-261231-1"));
        // From the clock over the rows.
        click(cx, "swarm-past");
        until(cx, "a list", |cx| there(cx, "past-swarm-261231-1"));
        cx.simulate_keystrokes("enter");
        until(cx, "a table", |cx| there(cx, "swarm-board"));
        assert!(there(cx, "swarm-stop") && there(cx, "swarm-send"));
        assert_eq!(popup(&root, cx), None);
    }

    #[gpui::test]
    fn no_past_swarms_or_none_to_be_read_is_said(cx: &mut gpui::TestAppContext) {
        if !at_home("no_past_swarms_or_none_to_be_read_is_said") {
            return;
        }
        lists(&[]);
        let (root, cx) = open(cx);
        let ask = |root: &Entity<PaddockWindow>, cx: &mut VisualTestContext| {
            root.update_in(cx, |root, window, cx| root.past_swarms(window, cx));
        };
        ask(&root, cx);
        until(cx, "none", |cx| there(cx, "past-swarms-new"));
        click(cx, "past-swarms-new");
        assert_eq!(popup(&root, cx), Some(Popup::NewSwarm));
        cx.simulate_keystrokes("escape");

        let why = |root: &Entity<PaddockWindow>, cx: &VisualTestContext| {
            root.read_with(cx, |root, cx| {
                root.swarms.past.as_ref().unwrap().read(cx).trouble()
            })
        };
        let no = json!({"ok": false, "error": "io", "message": "读不到记录"});
        write("no-ls", &no);
        ask(&root, cx);
        until(cx, "why not", |cx| there(cx, "past-swarms-trouble"));
        assert_eq!(why(&root, cx).as_deref(), Some("读不到记录"));
        cx.simulate_keystrokes("escape");

        let old =
            "#!/bin/sh\necho '{\"ok\":false,\"error\":\"usage\",\"message\":\"?\"}'\nexit 2\n";
        std::fs::write(home("ranch"), old).unwrap();
        ask(&root, cx);
        until(cx, "too old", |cx| there(cx, "past-swarms-trouble"));
        assert!(why(&root, cx).unwrap().contains("no swarm command"));
    }

    #[gpui::test]
    fn the_selected_past_swarm_is_in_view(cx: &mut gpui::TestAppContext) {
        if !at_home("the_selected_past_swarm_is_in_view") {
            return;
        }
        // One a day, more than there is room for.
        let ids: Vec<String> = (1..=30).map(|n| format!("2611{n:02}-1")).collect();
        let mut swarms: Vec<_> = (1..=30)
            .zip(&ids)
            .map(|(ago, id)| (&**id, "Older", f64::from(ago) * 24.0, json!({})))
            .collect();
        swarms.insert(0, (ID, "Which pane?", 1.0, json!({})));
        lists(&swarms);
        let (root, cx) = open(cx);
        list(&root, cx);
        let panel = cx.debug_bounds("past-swarms").unwrap();
        cx.simulate_keystrokes(&["down"; 30].join(" "));
        cx.run_until_parked();
        let row = cx.debug_bounds("past-swarm-261130-1").unwrap();
        assert!(row.top() > panel.top() && row.bottom() < panel.bottom());
        cx.simulate_keystrokes(&["up"; 30].join(" "));
        cx.run_until_parked();
        let row = cx.debug_bounds("past-swarm-261231-1").unwrap();
        assert!(row.top() > panel.top() && row.bottom() < panel.bottom());
    }

    /// A repository in the run's home with a worktree of it, and the agents corral lists beside
    /// the swarm's own: each its name, its directory, its state and its role.
    fn agents(listed: &[(&str, PathBuf, &str, &str)]) {
        std::fs::create_dir_all(home("repo/.git/worktrees/side")).unwrap();
        std::fs::create_dir_all(home("side/deep")).unwrap();
        std::fs::create_dir_all(home("plain")).unwrap();
        std::fs::create_dir_all(home("other/.git")).unwrap();
        let own = home("repo/.git/worktrees/side");
        std::fs::write(home("side/.git"), format!("gitdir: {}\n", own.display())).unwrap();
        let mut names: Vec<Value> = MEMBERS
            .iter()
            .map(|(_, name)| json!({"name": format!("swarm/{ID}/{name}"), "instance": "i"}))
            .collect();
        for (name, cwd, state, role) in listed {
            names.push(json!({"name": name, "instance": "i", "cwd": cwd}));
            let status = json!({"ok": true, "name": name, "instance": "i", "kind": "claude",
                "state": state, "state_started": 100.0, "labels": {"role": role}});
            write(&format!("status-{}", name.replace('/', "_")), &status);
        }
        write("ls", &json!({"ok": true, "agents": names}));
    }

    /// The usual ones: the repository's controller, another's, and one at work.
    fn some_agents() {
        agents(&[
            ("other/main", home("other"), "idle", "controller"),
            ("demo/dev", home("side"), "working", ""),
            ("demo/main", home("repo"), "idle", "controller"),
        ]);
    }

    fn over(with: Value) {
        let mut swarm =
            json!({"end_reason": "done", "postman": "exited", "cwd": home("side/deep")});
        for (key, value) in with.as_object().into_iter().flatten() {
            swarm[key] = value.clone();
        }
        runs("ended", 3, swarm);
    }

    /// Nothing is in the popup's way any more: it fades out by the real clock.
    fn faded(cx: &mut VisualTestContext) {
        until(cx, "faded out", |cx| {
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            !there(cx, "send-swarm")
        });
    }

    fn stands(root: &Entity<PaddockWindow>, cx: &VisualTestContext) -> String {
        view(root, cx).read_with(cx, |view, _| view.stands())
    }

    const READ: &str = "Just read it for now. I’ll tell you what to do next.";
    const MORE: &str = "To read the whole discussion, run: ranch swarm show 261231-1";

    #[gpui::test]
    fn a_conclusion_goes_to_its_repositorys_controller_as_it_is(cx: &mut gpui::TestAppContext) {
        if !at_home("a_conclusion_goes_to_its_repositorys_controller_as_it_is") {
            return;
        }
        some_agents();
        let long = "长".repeat(20_000);
        let conclusion =
            format!("-- By \"pane\"\n\n`$(touch oops)` $HOME 'it'\\n\n{long}\n  last ");
        over(json!({"conclusion": conclusion, "topic": "-n Which `id` pane?\nAnd why?"}));
        let (root, cx) = open(cx);
        table(cx);
        until(cx, "over", |cx| there(cx, "swarm-end"));
        // Under the table and under the conclusion.
        assert!(there(cx, "swarm-paper") && there(cx, "swarm-send-to") && there(cx, "swarm-close"));
        click(cx, "swarm-page-table");
        assert!(there(cx, "swarm-send-to") && there(cx, "swarm-close"));
        assert_eq!(stands(&root, cx), "Finished. Its 3 agents are still open.");

        click(cx, "swarm-send-to");
        until(cx, "picked", |cx| there(cx, "swarm-to-on-demo/main"));
        assert!(!there(cx, "swarm-to-on-other/main"));
        assert!(there(cx, "swarm-to-other/main") && there(cx, "swarm-to-working-demo/dev"));
        assert!(!there(cx, "swarm-to-working-demo/main"));
        for own in [
            "swarm-to-swarm/261231-1/claude",
            "swarm-to-swarm/261231-1/leader",
        ] {
            assert!(!there(cx, own), "{own}");
        }
        assert_eq!(written("sent"), "");
        cx.simulate_keystrokes("enter");
        until(cx, "sent", |cx| stands(&root, cx).starts_with("Sent to"));
        let lead = format!("From swarm {ID} in ~/side/deep, “-n Which `id` pane?\nAnd why?”:");
        assert_eq!(
            written("sent"),
            format!("demo/main|{lead}\n\n{conclusion}\n\n{MORE}\n\n{READ}|")
        );
        assert!(!home("oops").exists());
        assert!(stands(&root, cx).starts_with("Sent to demo/main "));
        assert_eq!(popup(&root, cx), None);
        assert!(!written("asked").contains("close"), "nothing is closed");

        // To another one too, with words of one's own.
        faded(cx);
        click(cx, "swarm-send-to");
        until(cx, "picked", |cx| there(cx, "swarm-to-on-demo/main"));
        click(cx, "swarm-to-other/main");
        assert!(there(cx, "swarm-to-on-other/main") && !there(cx, "swarm-to-on-demo/main"));
        cx.simulate_input("-n 照这个写");
        cx.simulate_keystrokes("shift-enter");
        cx.simulate_input("  `id` \"$HOME\"");
        std::fs::remove_file(home("sent")).unwrap();
        click(cx, "swarm-send-go");
        until(cx, "sent", |cx| {
            stands(&root, cx).starts_with("Sent to other/main ")
        });
        assert_eq!(
            written("sent"),
            format!(
                "other/main|{lead}\n\n{conclusion}\n\n{MORE}\n\n-n 照这个写\n  `id` \"$HOME\"|"
            )
        );
    }

    #[gpui::test]
    fn nobody_is_picked_where_it_is_not_clear_who(cx: &mut gpui::TestAppContext) {
        if !at_home("nobody_is_picked_where_it_is_not_clear_who") {
            return;
        }
        agents(&[
            ("other/main", home("other"), "idle", "controller"),
            ("demo/dev", home("repo"), "idle", ""),
        ]);
        over(json!({"conclusion": "By pane."}));
        let (root, cx) = open(cx);
        table(cx);
        until(cx, "over", |cx| there(cx, "swarm-send-to"));
        let on = ["swarm-to-on-other/main", "swarm-to-on-demo/dev"];
        click(cx, "swarm-send-to");
        settle(cx, 2);
        assert_eq!(on.map(|row| there(cx, row)), [false, false]);
        // Nor is it sent to anybody then.
        cx.simulate_keystrokes("enter");
        click(cx, "swarm-send-go");
        settle(cx, 1);
        assert_eq!(written("sent"), "");
        assert_eq!(popup(&root, cx), Some(Popup::SendSwarm));
        cx.simulate_keystrokes("down");
        assert_eq!(on.iter().filter(|row| there(cx, row)).count(), 1);
        cx.simulate_keystrokes("escape");
        assert_eq!(popup(&root, cx), None);
        assert_eq!(written("sent"), "");
    }

    #[gpui::test]
    fn what_could_not_be_sent_says_why_and_keeps_the_words(cx: &mut gpui::TestAppContext) {
        if !at_home("what_could_not_be_sent_says_why_and_keeps_the_words") {
            return;
        }
        some_agents();
        over(json!({"conclusion": "By pane."}));
        let (root, cx) = open(cx);
        table(cx);
        until(cx, "over", |cx| there(cx, "swarm-send-to"));
        click(cx, "swarm-send-to");
        until(cx, "picked", |cx| there(cx, "swarm-to-on-demo/main"));
        cx.simulate_input("先别动代码");
        let panel = |root: &Entity<PaddockWindow>, cx: &VisualTestContext| {
            root.read_with(cx, |root, cx| {
                let panel = root.swarms.send.as_ref().unwrap().read(cx);
                (panel.note(cx).to_owned(), panel.trouble(cx))
            })
        };
        let no = json!({"ok": false, "error": "not_idle", "message": "agent is working"});
        write("no-send", &no);
        cx.simulate_keystrokes("enter");
        until(cx, "refused", |cx| there(cx, "swarm-unsent"));
        let busy = "demo/main is working and can’t take it now. Try again when it’s done.";
        assert_eq!(
            panel(&root, cx),
            ("先别动代码".to_owned(), Some(busy.into()))
        );
        assert!(there(cx, "swarm-to-on-demo/main"));
        // Closed and opened again, the words are still there.
        cx.simulate_keystrokes("escape");
        faded(cx);
        click(cx, "swarm-send-to");
        assert_eq!(panel(&root, cx), ("先别动代码".to_owned(), None));
        let no = json!({"ok": false, "error": "not_found", "message": "没有这个 agent"});
        write("no-send", &no);
        cx.simulate_keystrokes("enter");
        until(cx, "refused", |cx| there(cx, "swarm-unsent"));
        assert_eq!(
            panel(&root, cx).1.unwrap(),
            "demo/main is no longer running."
        );
        // Gone from the list, nobody takes its place.
        agents(&[("other/main", home("other"), "idle", "controller")]);
        until(cx, "gone", |cx| !there(cx, "swarm-to-demo/main"));
        std::fs::remove_file(home("no-send")).unwrap();
        cx.simulate_keystrokes("enter");
        settle(cx, 1);
        assert_eq!(written("sent"), "");
        assert_eq!(panel(&root, cx).0, "先别动代码");
        assert_eq!(
            panel(&root, cx).1.unwrap(),
            "demo/main is no longer running."
        );
        click(cx, "swarm-to-other/main");
        cx.simulate_keystrokes("enter");
        until(cx, "sent", |cx| stands(&root, cx).starts_with("Sent to"));
        assert!(written("sent").starts_with("other/main|"));
        assert!(written("sent").ends_with("\n\n先别动代码|"));
    }

    #[gpui::test]
    fn a_draft_goes_as_a_draft_and_nothing_does_not(cx: &mut gpui::TestAppContext) {
        if !at_home("a_draft_goes_as_a_draft_and_nothing_does_not") {
            return;
        }
        some_agents();
        over(json!({"end_reason": "stopped"}));
        let (root, cx) = open(cx);
        table(cx);
        until(cx, "over", |cx| there(cx, "swarm-close"));
        assert!(!there(cx, "swarm-send-to"));
        assert_eq!(
            stands(&root, cx),
            "No conclusion. You stopped it before it had one. Its 3 agents are still open."
        );
        over(json!({"end_reason": "failed", "draft": "By pane?"}));
        until(cx, "a draft", |cx| there(cx, "swarm-send-to"));
        assert_eq!(
            stands(&root, cx),
            "No conclusion. There is a draft. Its 3 agents are still open."
        );

        // Closed from here, it is still there to be read and to be sent.
        runs(
            "closed",
            3,
            json!({"end_reason": "failed", "draft": "By pane?", "cwd": home("side/deep")}),
        );
        click(cx, "swarm-close");
        assert!(!written("asked").contains("close"));
        click(cx, "swarm-yes");
        until(cx, "closed", |cx| {
            stands(&root, cx) == "Closed. You can find it again in Past Swarms."
        });
        assert!(!there(cx, "swarm-close"));
        click(cx, "swarm-send-to");
        until(cx, "picked", |cx| there(cx, "swarm-to-on-demo/main"));
        cx.simulate_keystrokes("enter");
        until(cx, "sent", |cx| stands(&root, cx).starts_with("Sent to"));
        assert_eq!(
            written("sent"),
            format!(
                "demo/main|From swarm {ID} in ~/side/deep, “Which pane?\nAnd why?”. This is a \
                 draft, it was never finished:\n\nBy pane?\n\n{MORE}\n\n{READ}|"
            )
        );
    }

    #[gpui::test]
    fn a_swarm_is_closed_from_its_row_once_it_is_over(cx: &mut gpui::TestAppContext) {
        if !at_home("a_swarm_is_closed_from_its_row_once_it_is_over") {
            return;
        }
        some_agents();
        runs("discussing", 2, json!({}));
        let (root, cx) = open(cx);
        until(cx, "a row", |cx| there(cx, "swarm-row-261231-1"));
        assert!(!there(cx, "swarm-x-261231-1"), "it goes on");
        over(json!({"conclusion": "By pane."}));
        until(cx, "over", |cx| there(cx, "swarm-x-261231-1"));
        click(cx, "swarm-x-261231-1");
        assert!(there(cx, "swarm-row-yes") && !there(cx, "swarm-x-261231-1"));
        settle(cx, 2);
        click(cx, "swarm-row-no");
        assert!(there(cx, "swarm-x-261231-1") && !there(cx, "swarm-row-yes"));
        assert!(!written("asked").contains("close"));

        // Not all of them could be ended: which, and once more.
        write(
            "no-close",
            &json!({"ok": false, "error": "close_failed", "message": "还有没关掉的",
                "failed": [format!("swarm/{ID}/leader"), format!("swarm/{ID}/codex")]}),
        );
        click(cx, "swarm-x-261231-1");
        click(cx, "swarm-row-yes");
        until(cx, "not closed", |cx| there(cx, "swarm-row-unclosed"));
        let why = root.read_with(cx, |root, _| root.swarms.rooms[ID].unclosed.clone());
        assert_eq!(
            why.unwrap(),
            "Couldn’t close Lead, codex. Try again. 还有没关掉的"
        );
        // Its table was never opened for it.
        root.read_with(cx, |root, _| assert_eq!(root.workspace.tabs.len(), 1));
        std::fs::remove_file(home("no-close")).unwrap();
        runs("closed", 3, json!({"conclusion": "By pane."}));
        click(cx, "swarm-x-261231-1");
        click(cx, "swarm-row-yes");
        until(cx, "closed", |cx| !there(cx, "swarm-row-261231-1"));
        assert_eq!(written("asked").matches("close").count(), 2);
    }

    /// Everything counted by the bell, on this Mac and beyond.
    fn ringing(
        root: &Entity<PaddockWindow>,
        cx: &VisualTestContext,
    ) -> Vec<crate::attention::Item> {
        root.read_with(cx, |root, cx| {
            let mut items = root.sidebar.read(cx).ringing();
            items.extend(root.rung_elsewhere(cx));
            items
        })
    }

    #[gpui::test]
    fn swarm_bell_says_how_it_ended_unless_stopped(cx: &mut gpui::TestAppContext) {
        if !at_home("swarm_bell_says_how_it_ended_unless_stopped") {
            return;
        }
        let (root, cx) = open(cx);
        until(cx, "listed", |cx| cards(&root, cx) == ["demo/main"]);
        assert!(ringing(&root, cx).is_empty());
        assert_eq!(written("asked"), "");
        std::fs::copy(home("agents"), home("ls")).unwrap();
        for (reason, conclusion, draft, words) in [
            ("done", Some("By pane."), None, "Conclusion ready"),
            ("timeout", None, None, "No conclusion · Ran out of time"),
            (
                "failed",
                None,
                Some("Draft"),
                "No conclusion · It couldn’t go on\nDraft available",
            ),
            ("other", None, None, "No conclusion · other"),
            ("stopped", Some("By pane."), None, ""),
            ("stopped", None, None, ""),
        ] {
            over(json!({"end_reason": reason, "conclusion": conclusion, "draft": draft}));
            until(cx, reason, |cx| {
                root.read_with(cx, |root, _| {
                    root.swarm(ID).is_some_and(|s| {
                        s.end_reason.as_deref() == Some(reason)
                            && s.conclusion.as_deref() == conclusion
                    })
                })
            });
            let items = ringing(&root, cx);
            if words.is_empty() {
                assert!(items.is_empty());
            } else {
                assert_eq!(items.len(), 1, "{reason}");
                assert!(!items[0].needs());
                assert_eq!(items[0].label, "Swarm · Which pane?");
                assert_eq!(items[0].note, words);
            }
        }
    }

    const READ_SWARMS: &str = "state/paddock/swarm-read.json";

    #[gpui::test]
    fn swarm_bell_keeps_only_unread_results_across_restarts(cx: &mut gpui::TestAppContext) {
        if !at_home("swarm_bell_keeps_only_unread_results_across_restarts") {
            return;
        }
        agents(&[]);
        over(json!({"conclusion": "By pane."}));
        let (first, vcx) = open(cx);
        until(vcx, "a row", |cx| there(cx, "swarm-row-261231-1"));
        assert_eq!(ringing(&first, vcx).len(), 1);
        assert!(!home(READ_SWARMS).exists());

        let (second, vcx) = open(cx);
        until(vcx, "a row", |cx| there(cx, "swarm-row-261231-1"));
        vcx.simulate_keystrokes("cmd-shift-a");
        assert!(there(vcx, "inbox-row-0"));
        assert_eq!(
            ringing(&second, vcx).len(),
            1,
            "opening the Inbox does not read it"
        );
        click(vcx, "inbox-row-0");
        assert_eq!(popup(&second, vcx), None);
        assert!(there(vcx, "swarm-paper"));
        assert!(ringing(&second, vcx).is_empty());
        assert_eq!(
            serde_json::from_str::<Value>(&written(READ_SWARMS)).unwrap(),
            json!([ID])
        );
        vcx.simulate_keystrokes("cmd-w");
        vcx.run_until_parked();

        let (third, vcx) = open(cx);
        until(vcx, "a row", |cx| there(cx, "swarm-row-261231-1"));
        assert!(ringing(&third, vcx).is_empty());
        std::fs::write(home(READ_SWARMS), "{").unwrap();
        let (fourth, vcx) = open(cx);
        until(vcx, "a row", |cx| there(cx, "swarm-row-261231-1"));
        assert_eq!(ringing(&fourth, vcx).len(), 1);
        std::fs::remove_file(home(READ_SWARMS)).unwrap();
        std::fs::create_dir(home(READ_SWARMS)).unwrap();
        vcx.simulate_keystrokes("cmd-shift-a enter");
        assert!(there(vcx, "swarm-paper"));
        assert!(ringing(&fourth, vcx).is_empty(), "even if saving fails");
    }

    #[gpui::test]
    fn swarm_bell_reads_only_a_table_in_front(cx: &mut gpui::TestAppContext) {
        if !at_home("swarm_bell_reads_only_a_table_in_front") {
            return;
        }
        agents(&[]);
        runs("discussing", 2, json!({}));
        let (root, cx) = open(cx);
        table(cx);
        cx.deactivate_window();
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        assert!(cx.update(|window, _| window.is_window_active()));
        over(json!({"end_reason": "failed"}));
        until(cx, "the end", |cx| there(cx, "swarm-end"));
        assert!(ringing(&root, cx).is_empty());
        cx.simulate_keystrokes("cmd-w cmd-shift-a");
        assert!(there(cx, "inbox") && !there(cx, "inbox-row-0"));
        assert_eq!(
            serde_json::from_str::<Value>(&written(READ_SWARMS)).unwrap(),
            json!([ID])
        );
    }

    #[gpui::test]
    fn swarm_bell_returns_from_the_board_to_the_draft(cx: &mut gpui::TestAppContext) {
        if !at_home("swarm_bell_returns_from_the_board_to_the_draft") {
            return;
        }
        agents(&[]);
        runs("discussing", 2, json!({}));
        let (root, cx) = open(cx);
        table(cx);
        cx.simulate_resize(size(px(760.0), px(700.0)));
        cx.deactivate_window();
        over(json!({"draft": "By pane.", "end_reason": "timeout"}));
        until(cx, "the draft", |cx| there(cx, "swarm-paper"));
        assert_eq!(ringing(&root, cx).len(), 1);
        click(cx, "swarm-page-board");
        assert!(there(cx, "swarm-board"));
        // From another machine, with an ssh that can never connect.
        std::os::unix::fs::symlink("/usr/bin/false", home("ssh")).unwrap();
        let config = Config::parse("[[machines]]\nname = \"box\"\nssh = \"box\"\n").unwrap();
        root.update_in(cx, |root, window, cx| {
            root.seat_machine(&config.machines[0], &config, window, cx);
            root.switch(1, window, cx);
            assert_eq!(root.seats.here(), 1);
        });
        cx.simulate_keystrokes("cmd-shift-a");
        // The failed read, if it has arrived, comes first.
        let row = if there(cx, "inbox-row-1") {
            "inbox-row-1"
        } else {
            "inbox-row-0"
        };
        click(cx, row);
        assert!(there(cx, "swarm-paper"));
        assert!(
            ringing(&root, cx)
                .iter()
                .all(|item| item.kind == crate::attention::Kind::ReadFailed)
        );
        root.read_with(cx, |root, _| {
            assert_eq!(root.seats.here(), 0);
            assert_eq!(root.workspace.tabs.len(), 2);
        });
    }

    #[gpui::test]
    fn swarm_bell_counts_loop_and_swarm_separately(cx: &mut gpui::TestAppContext) {
        if !at_home("swarm_bell_counts_loop_and_swarm_separately") {
            return;
        }
        let (root, cx) = open(cx);
        until(cx, "listed", |cx| cards(&root, cx) == ["demo/main"]);
        root.update_in(cx, |root, _, cx| {
            root.kanban.update(cx, |board, _| {
                board.loop_note(&home("repo"), "repo", "Loop finished · 2 done".into());
            });
        });
        cx.simulate_keystrokes("cmd-shift-a");
        assert!(there(cx, "inbox-row-0") && !there(cx, "inbox-row-1"));
        let items = ringing(&root, cx);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].label, "Loop · repo");
        assert_eq!(written("asked"), "");
        over(json!({"end_reason": "timeout"}));
        std::fs::copy(home("agents"), home("ls")).unwrap();
        until(cx, "both rows", |cx| there(cx, "inbox-row-1"));
        let items = ringing(&root, cx);
        assert_eq!(
            crate::attention::bell(&items),
            (2, crate::attention::Urgency::Replies)
        );
        click(cx, "inbox-row-1");
        assert!(there(cx, "swarm-table") && !there(cx, "swarm-paper"));
        assert_eq!(ringing(&root, cx), items[..1]);
    }

    #[gpui::test]
    fn swarm_bell_flags_only_a_member_still_starting(cx: &mut gpui::TestAppContext) {
        if !at_home("swarm_bell_flags_only_a_member_still_starting") {
            return;
        }
        agents(&[]);
        let name = format!("swarm/{ID}/codex");
        let member = json!({"id": "codex", "agent": name, "instance": "i",
            "state": "needs_you", "problem": "anything"});
        runs("first_round", 0, json!({"members": [member]}));
        let status = |state: &str, extra: Value| {
            let mut status = json!({"ok": true, "instance": "i", "state": state, "started": 100.,
                "labels": {"swarm": ID}});
            for (key, value) in extra.as_object().unwrap() {
                status[key] = value.clone();
            }
            write("status-swarm_261231-1_codex", &status);
        };
        status("starting", json!({}));
        let (root, cx) = open(cx);
        until(cx, "a row", |cx| there(cx, "swarm-row-261231-1"));
        let items = ringing(&root, cx);
        assert_eq!(
            crate::attention::bell(&items),
            (1, crate::attention::Urgency::Needs)
        );
        assert_eq!(items[0].label, "Swarm · Which pane?");
        assert_eq!(
            items[0].note,
            "codex hasn’t started.\nCheck the trust prompt."
        );
        cx.simulate_keystrokes("cmd-shift-a");
        click(cx, "inbox-row-0");
        assert!(there(cx, "swarm-table"));
        assert_eq!(ringing(&root, cx), items, "clicking cannot start it");
        cx.simulate_keystrokes("cmd-shift-a");
        status("idle", json!({}));
        until(cx, "ready", |cx| !there(cx, "inbox-row-0"));
        assert!(ringing(&root, cx).is_empty());
        status("blocked", json!({}));
        until(cx, "agent only", |cx| there(cx, "inbox-row-0"));
        let blocked = ringing(&root, cx);
        assert_eq!(blocked.len(), 1);
        assert_eq!(blocked[0].agent.as_deref(), Some(name.as_str()));
        status("starting", json!({"paused": true}));
        until(cx, "paused", |cx| ringing(&root, cx).is_empty());
        status("starting", json!({"last_human_input": now()}));
        until(cx, "typing", |cx| {
            root.read_with(cx, |root, cx| {
                root.sidebar
                    .read(cx)
                    .panel()
                    .agents
                    .iter()
                    .any(|a| a.name == name && a.last_human_input.is_some())
            })
        });
        assert!(ringing(&root, cx).is_empty());
        status("starting", json!({}));
        // The open Inbox keeps the agent's answered prompt in its old place (P5-87).
        until(cx, "starting again", |cx| there(cx, "inbox-row-1"));
        assert_eq!(ringing(&root, cx), items);
        runs("closed", 0, json!({"members": [member]}));
        until(cx, "closed", |cx| !there(cx, "swarm-row-261231-1"));
        assert!(ringing(&root, cx).is_empty());
        assert!(there(cx, "inbox-row-0") && !there(cx, "inbox-row-1"));
        assert!(!home(READ_SWARMS).exists());
    }

    /// The bar is there in a narrow pane too, under each of its pages.
    #[gpui::test]
    fn a_narrow_pane_has_the_bar_under_every_page(cx: &mut gpui::TestAppContext) {
        if !at_home("a_narrow_pane_has_the_bar_under_every_page") {
            return;
        }
        some_agents();
        over(json!({"conclusion": "By pane."}));
        let (_root, cx) = open(cx);
        table(cx);
        cx.simulate_resize(size(px(760.0), px(700.0)));
        settle(cx, 1);
        for page in ["swarm-page-board", "swarm-page-paper", "swarm-page-table"] {
            if there(cx, page) {
                click(cx, page);
            }
            let bar = cx.debug_bounds("swarm-end").expect(page);
            let whole = cx.debug_bounds("swarm").unwrap();
            for part in ["swarm-close", "swarm-send-to"] {
                let part = cx.debug_bounds(part).expect(part);
                assert!(part.left() >= bar.left() && part.right() <= bar.right());
                assert!(part.bottom() <= whole.bottom());
            }
        }
    }

    /// A repository of tasks in the run's home, by its true path: P9-1 to P9-3 queued, P9-4 under
    /// way in a worktree, P9-5 done.
    fn tasks(name: &str) -> PathBuf {
        let dir = home(name);
        std::fs::create_dir_all(dir.join("docs/任务")).unwrap();
        let git = |args: &[&str]| {
            let done = std::process::Command::new("/usr/bin/git")
                .args(["-c", "user.name=Sample", "-c", "user.email=s@example.com"])
                .args(args)
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(done.status.success(), "{args:?}: {done:?}");
        };
        git(&["init", "-q", "-b", "main"]);
        for n in 1..=5 {
            let text = format!("# 任务：Task {n}\n\n依据：样例\n\n## 要做的\n- 样例\n");
            std::fs::write(dir.join(format!("docs/任务/P9-{n}-a.md")), text).unwrap();
        }
        git(&["add", "."]);
        git(&["commit", "-q", "-m", "Tasks"]);
        git(&["commit", "-q", "--allow-empty", "-m", "收尾: P9-5 done"]);
        let side = home(&format!("{name}-side")).display().to_string();
        git(&["worktree", "add", "-q", "-b", "p9-4", &side]);
        dir.canonicalize().unwrap()
    }

    /// This Mac's board of `repo` before the user's eyes.
    fn board(root: &Entity<PaddockWindow>, repo: &std::path::Path, cx: &mut VisualTestContext) {
        root.update(cx, |root, cx| {
            root.right.open = true;
            root.right.tab = RightTab::Kanban;
            root.kanban
                .update(cx, |board, cx| board.show_repo(repo.to_owned(), cx));
            cx.notify();
        });
        until(cx, "a board", |cx| there(cx, "kanban-card-P9-1-a.md"));
    }

    fn over_card(card: &'static str, cx: &mut VisualTestContext) {
        let at = cx.debug_bounds(card).expect(card).center();
        cx.simulate_mouse_move(at, None, Modifiers::default());
        cx.run_until_parked();
    }

    /// The hive over `card` clicked.
    fn discuss(card: &'static str, cx: &mut VisualTestContext) {
        over_card(card, cx);
        click(cx, "kanban-discuss");
    }

    /// The topic and the folder in the dialog.
    fn asked(root: &Entity<PaddockWindow>, cx: &VisualTestContext) -> (String, String) {
        root.read_with(cx, |root, cx| {
            root.swarm_dialog().unwrap().read(cx).filled(cx)
        })
    }

    /// What the line under the card of `task` says: how its swarm stands, in which tone, and for
    /// how long.
    fn line(
        root: &Entity<PaddockWindow>,
        task: &str,
        cx: &VisualTestContext,
    ) -> Option<(String, Tone, String)> {
        root.read_with(cx, |root, cx| {
            let (talk, time) = root.kanban.read(cx).talk(task)?;
            Some((talk.words.clone(), talk.tone, time.to_owned()))
        })
    }

    /// The right sidebar opened or closed, which takes the real clock.
    fn sidebar(root: &Entity<PaddockWindow>, open: bool, cx: &mut VisualTestContext) {
        root.update(cx, |root, cx| {
            root.right.open = open;
            cx.notify();
        });
        until(cx, "opened or closed", |cx| {
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            there(cx, "kanban-list") == open
        });
        settle(cx, 1);
    }

    /// The dialog gone from in front of the board.
    fn put_away(cx: &mut VisualTestContext) {
        cx.simulate_keystrokes("escape");
        until(cx, "faded out", |cx| {
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            !there(cx, "new-swarm")
        });
    }

    /// `chosen` picked in the system's folder chooser of the dialog.
    fn folder(chosen: PathBuf, cx: &mut VisualTestContext) {
        click(cx, "new-swarm-folder");
        until(cx, "asked for a folder", |cx| cx.did_prompt_for_paths());
        cx.simulate_path_prompt_response(|_| Some(vec![chosen]));
    }

    const TOPIC: &str = "P9-1 Task 1\n先读 docs/任务/P9-1-a.md。这件活该怎么做？列出可行的做法和各自的代价，推荐一种。";

    #[gpui::test]
    fn a_card_starts_a_swarm_on_its_task(cx: &mut gpui::TestAppContext) {
        if !at_home("a_card_starts_a_swarm_on_its_task") {
            return;
        }
        let repo = tasks("repo");
        std::fs::create_dir(home("outside")).unwrap();
        lists(&[]);
        let (root, cx) = open(cx);
        // Half a thought in the menu's dialog.
        root.update_in(cx, |root, window, cx| root.new_swarm(window, cx));
        cx.run_until_parked();
        cx.simulate_input("Half a thought");
        put_away(cx);

        board(&root, &repo, cx);
        discuss("kanban-card-P9-1-a.md", cx);
        assert_eq!(popup(&root, cx), Some(Popup::NewSwarm));
        let place = repo.display().to_string();
        assert_eq!(asked(&root, cx), (TOPIC.to_owned(), place.clone()));
        assert!(there(cx, "new-swarm-task"));

        // As it was left on the same card; another's is its own.
        cx.simulate_keystrokes("cmd-down");
        cx.simulate_input(" More.");
        let more = format!("{TOPIC} More.");
        assert_eq!(asked(&root, cx).0, more);
        put_away(cx);
        discuss("kanban-card-P9-1-a.md", cx);
        assert_eq!(asked(&root, cx).0, more);
        put_away(cx);
        discuss("kanban-card-P9-2-a.md", cx);
        assert!(
            asked(&root, cx)
                .0
                .starts_with("P9-2 Task 2\n先读 docs/任务/P9-2-a.md。")
        );
        put_away(cx);
        discuss("kanban-card-P9-1-a.md", cx);
        assert_eq!(asked(&root, cx).0, TOPIC, "filled in anew");

        // In another folder it is on no task; in a worktree of the repository it is again.
        folder(home("outside"), cx);
        until(cx, "no task", |cx| !there(cx, "new-swarm-task"));
        folder(home("repo-side"), cx);
        until(cx, "its task", |cx| there(cx, "new-swarm-task"));

        runs(
            "discussing",
            1,
            json!({"cwd": repo, "task": "P9-1", "started_at": now()}),
        );
        click(cx, "new-swarm-start");
        until(cx, "started", |cx| there(cx, "swarm-table"));
        assert_eq!(written("topic"), TOPIC);
        let side = home("repo-side").display().to_string();
        assert_eq!(
            written("started"),
            format!("--with claude,codex,agy --cwd {side} --turns 4 --minutes 20 --task P9-1\n")
        );
        until(cx, "its task's id over the table", |cx| {
            there(cx, "swarm-task")
        });
        until(cx, "a line", |cx| line(&root, "P9-1", cx).is_some());

        // The menu's is as it was.
        faded(cx);
        root.update_in(cx, |root, window, cx| root.new_swarm(window, cx));
        cx.run_until_parked();
        assert_eq!(asked(&root, cx).0, "Half a thought");
        assert!(!there(cx, "new-swarm-task"));
    }

    #[gpui::test]
    fn a_swarm_in_another_folder_is_on_no_task(cx: &mut gpui::TestAppContext) {
        if !at_home("a_swarm_in_another_folder_is_on_no_task") {
            return;
        }
        let repo = tasks("repo");
        std::fs::create_dir(home("outside")).unwrap();
        lists(&[]);
        let (root, cx) = open(cx);
        board(&root, &repo, cx);
        discuss("kanban-card-P9-1-a.md", cx);
        folder(home("outside"), cx);
        until(cx, "no task", |cx| !there(cx, "new-swarm-task"));
        runs("discussing", 1, json!({"cwd": home("outside")}));
        click(cx, "new-swarm-start");
        until(cx, "started", |cx| there(cx, "swarm-table"));
        let place = home("outside").display().to_string();
        assert_eq!(
            written("started"),
            format!("--with claude,codex,agy --cwd {place} --turns 4 --minutes 20\n")
        );
        settle(cx, 3);
        assert!(!there(cx, "swarm-task"));
        assert_eq!(line(&root, "P9-1", cx), None);
    }

    #[gpui::test]
    fn a_card_says_how_its_swarm_stands(cx: &mut gpui::TestAppContext) {
        if !at_home("a_card_says_how_its_swarm_stands") {
            return;
        }
        let repo = tasks("repo");
        // One that goes on; two over one task, the later without a conclusion; and one on a task
        // that is done.
        lists(&[
            (
                "261231-9",
                "a",
                0.2,
                json!({"cwd": repo, "task": "P9-1", "phase": "discussing", "postman": "running",
                    "end_reason": null, "ended_at": null, "has_conclusion": false}),
            ),
            (
                "261231-8",
                "b",
                3.0,
                json!({"cwd": repo, "task": "P9-2", "end_reason": "stopped",
                    "has_conclusion": false}),
            ),
            ("261231-7", "c", 5.0, json!({"cwd": repo, "task": "P9-2"})),
            (
                "261231-6",
                "d",
                5.0,
                json!({"cwd": repo.join("docs"), "task": "P9-3"}),
            ),
            ("261231-5", "e", 5.0, json!({"cwd": repo, "task": "P9-5"})),
            ("261231-4", "f", 5.0, json!({"cwd": repo})),
        ]);
        let (root, cx) = open(cx);
        board(&root, &repo, cx);
        until(cx, "a line", |cx| there(cx, "kanban-swarm-P9-1-a.md"));
        let said = |words: &str, tone, time: &str| Some((words.to_owned(), tone, time.to_owned()));
        assert_eq!(
            line(&root, "P9-1", cx),
            said("Discussing", Tone::Work, "12m")
        );
        // Only the one started last, from when it ended.
        assert_eq!(
            line(&root, "P9-2", cx),
            said("Stopped", Tone::Plain, "2.8h")
        );
        assert_eq!(
            line(&root, "P9-3", cx),
            said("Conclusion ready", Tone::Good, "4.8h")
        );
        assert!(there(cx, "kanban-swarm-P9-2-a.md") && there(cx, "kanban-swarm-P9-3-a.md"));
        assert!(!there(cx, "kanban-swarm-P9-4-a.md"));
        // Done: neither the line nor the hive.
        let done = crate::kanban::Column::Done;
        root.update(cx, |root, cx| {
            root.kanban.update(cx, |board, cx| board.fold(done, cx))
        });
        cx.run_until_parked();
        assert!(!there(cx, "kanban-swarm-P9-5-a.md"));
        over_card("kanban-card-P9-5-a.md", cx);
        assert!(there(cx, "kanban-bar") && !there(cx, "kanban-discuss"));
        // On one under way it is there.
        over_card("kanban-card-P9-4-a.md", cx);
        assert!(there(cx, "kanban-discuss"));

        // Read once for all of this, however long the board is there.
        settle(cx, 30);
        assert_eq!(written("asked"), "ls  \n");
    }

    #[gpui::test]
    fn a_card_says_who_waits_for_the_user(cx: &mut gpui::TestAppContext) {
        if !at_home("a_card_says_who_waits_for_the_user") {
            return;
        }
        let repo = tasks("repo");
        std::fs::copy(home("agents"), home("ls")).unwrap();
        let on = json!({"cwd": repo, "task": "P9-4", "started_at": now() - 360.0});
        let with = |more: Value| {
            let mut all = on.clone();
            for (key, value) in more.as_object().unwrap() {
                all[key] = value.clone();
            }
            all
        };
        runs("discussing", 2, on.clone());
        let (root, cx) = open(cx);
        board(&root, &repo, cx);
        let says = |root: &Entity<PaddockWindow>, cx: &VisualTestContext| {
            line(root, "P9-4", cx).map(|(words, tone, _)| (words, tone))
        };
        until(cx, "going on", |cx| {
            says(&root, cx) == Some(("Discussing".into(), Tone::Work))
        });
        let stuck = json!({"id": "codex", "role": "member", "agent": format!("swarm/{ID}/codex"),
            "state": "needs_you", "turns_left": 2, "problem": "卡在确认框上"});
        runs("discussing", 2, with(json!({"members": [stuck]})));
        until(cx, "waiting", |cx| {
            says(&root, cx) == Some(("codex needs you".into(), Tone::Wait))
        });
        // Its hive goes to the table instead of starting another.
        over_card("kanban-card-P9-4-a.md", cx);
        click(cx, "kanban-discuss");
        assert_eq!(popup(&root, cx), None);
        assert!(there(cx, "swarm-table"));

        runs("discussing", 2, with(json!({"postman": "lost"})));
        until(cx, "lost", |cx| {
            says(&root, cx) == Some(("Not running".into(), Tone::Bad))
        });
        runs(
            "ended",
            2,
            with(json!({"end_reason": "failed", "postman": "exited"})),
        );
        until(cx, "nothing", |cx| {
            says(&root, cx) == Some(("No conclusion".into(), Tone::Plain))
        });
        let done = with(json!({"end_reason": "done", "postman": "exited",
            "conclusion": "By pane.", "ended_at": now() - 120.0}));
        runs("ended", 2, done.clone());
        until(cx, "the conclusion", |cx| {
            says(&root, cx) == Some(("Conclusion ready".into(), Tone::Good))
        });
        assert_eq!(line(&root, "P9-4", cx).unwrap().2, "2m");
        // Over, the hive starts another.
        over_card("kanban-card-P9-4-a.md", cx);
        click(cx, "kanban-discuss");
        assert_eq!(popup(&root, cx), Some(Popup::NewSwarm));
        cx.simulate_keystrokes("escape");

        // Its agents gone and its table closed, the line stays, and ranch is left alone.
        runs("closed", 2, done);
        lists(&[(ID, "Which pane?", 1.0, json!({"cwd": repo, "task": "P9-4"}))]);
        std::fs::write(home("ls"), r#"{"ok":true,"agents":[]}"#).unwrap();
        faded(cx);
        settle(cx, 5);
        cx.simulate_keystrokes("cmd-w");
        settle(cx, 5);
        until(cx, "nothing to follow", |cx| {
            root.read_with(cx, |root, cx| root.swarms_there(cx).is_empty())
        });
        settle(cx, 2);
        let asked = written("asked");
        settle(cx, 30);
        assert_eq!(written("asked"), asked, "no swarm, no ranch");
        assert_eq!(line(&root, "P9-4", cx).unwrap().0, "Conclusion ready");
    }

    #[gpui::test]
    fn a_swarm_is_on_the_card_of_its_own_repository(cx: &mut gpui::TestAppContext) {
        if !at_home("a_swarm_is_on_the_card_of_its_own_repository") {
            return;
        }
        let (repo, other) = (tasks("repo"), tasks("other"));
        lists(&[
            ("261231-3", "a", 1.0, json!({"cwd": other, "task": "P9-1"})),
            (
                "261231-2",
                "b",
                2.0,
                json!({"cwd": home("repo-side"), "task": "P9-2"}),
            ),
            ("261231-1", "c", 3.0, json!({"cwd": "/", "task": "P9-3"})),
        ]);
        let (root, cx) = open(cx);
        board(&root, &repo, cx);
        until(cx, "the worktree's", |cx| {
            there(cx, "kanban-swarm-P9-2-a.md")
        });
        assert!(!there(cx, "kanban-swarm-P9-1-a.md") && !there(cx, "kanban-swarm-P9-3-a.md"));
        assert_eq!(written("asked").matches("ls").count(), 1);
        // Turned to the other repository it is read once more.
        root.update(cx, |root, cx| {
            root.kanban
                .update(cx, |board, cx| board.show_repo(other.clone(), cx))
        });
        until(cx, "the other's", |cx| there(cx, "kanban-swarm-P9-1-a.md"));
        assert!(!there(cx, "kanban-swarm-P9-2-a.md"));
        settle(cx, 20);
        assert_eq!(written("asked").matches("ls").count(), 2);
    }

    #[gpui::test]
    fn the_line_and_the_id_go_there_and_back(cx: &mut gpui::TestAppContext) {
        if !at_home("the_line_and_the_id_go_there_and_back") {
            return;
        }
        let repo = tasks("repo");
        past();
        let on = json!({"cwd": repo, "task": "P9-3"});
        lists(&[(ID, "Which pane?", 30.0, on.clone())]);
        let gone = json!({"cwd": repo, "task": "P9-3", "conclusion": "## By pane",
            "end_reason": "done", "postman": "exited", "started_at": now() - 9e4,
            "ended_at": now() - 8e4});
        runs("closed", 3, gone);
        lists(&[(ID, "Which pane?", 30.0, on)]);
        let (root, cx) = open(cx);
        // Too low a window for all the cards.
        cx.simulate_resize(size(px(1500.0), px(330.0)));
        board(&root, &repo, cx);
        until(cx, "a line", |cx| line(&root, "P9-3", cx).is_some());
        let view_of = |cx: &mut VisualTestContext| cx.debug_bounds("kanban-list").unwrap();
        let hidden = |cx: &mut VisualTestContext| {
            let card = cx.debug_bounds("kanban-card-P9-3-a.md").unwrap();
            card.bottom() > view_of(cx).bottom()
        };
        assert!(hidden(cx));
        let at = view_of(cx).center();
        cx.simulate_event(gpui::ScrollWheelEvent {
            position: at,
            delta: gpui::ScrollDelta::Pixels(point(px(0.0), px(-900.0))),
            ..Default::default()
        });
        cx.run_until_parked();
        click(cx, "kanban-swarm-P9-3-a.md");
        until(cx, "the conclusion", |cx| there(cx, "swarm-paper"));
        for gone in ["swarm-stop", "swarm-close", "swarm-send"] {
            assert!(!there(cx, gone), "{gone}");
        }

        // Queued folded and the sidebar on another tab: the id brings its card back.
        root.update(cx, |root, cx| {
            root.right.tab = RightTab::Changes;
            root.kanban.update(cx, |board, cx| {
                board.fold(crate::kanban::Column::Queued, cx);
            });
            cx.notify();
        });
        cx.run_until_parked();
        assert!(!there(cx, "kanban-list"));
        until(cx, "the id", |cx| there(cx, "swarm-task"));
        click(cx, "swarm-task");
        until(cx, "the card", |cx| there(cx, "kanban-card-P9-3-a.md"));
        until(cx, "in view", |cx| {
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            let card = cx.debug_bounds("kanban-card-P9-3-a.md").unwrap();
            let view = view_of(cx);
            card.top() >= view.top() && card.bottom() <= view.bottom()
        });

        // From the table's other page the line goes to the conclusion again.
        click(cx, "swarm-page-table");
        assert!(!there(cx, "swarm-paper"));
        click(cx, "kanban-swarm-P9-3-a.md");
        assert!(there(cx, "swarm-paper"));
        root.read_with(cx, |root, _| assert_eq!(root.workspace.tabs.len(), 2));

        // Its task file gone, only the board is shown.
        root.update(cx, |root, cx| {
            root.right.open = false;
            cx.notify();
        });
        for args in [
            &["rm", "-q", "docs/任务/P9-3-a.md"][..],
            &["commit", "-q", "-m", "Gone"],
        ] {
            let who = ["-c", "user.name=S", "-c", "user.email=s@example.com"];
            let mut git = std::process::Command::new("/usr/bin/git");
            let done = git.args(who).args(args).current_dir(&repo).output();
            assert!(done.unwrap().status.success());
        }
        until(cx, "closed", |cx| !there(cx, "kanban-list"));
        click(cx, "swarm-task");
        until(cx, "the board", |cx| there(cx, "kanban-list"));
        until(cx, "without it", |cx| !there(cx, "kanban-card-P9-3-a.md"));
    }

    #[gpui::test]
    fn no_swarm_and_no_board_and_ranch_is_left_alone(cx: &mut gpui::TestAppContext) {
        if !at_home("no_swarm_and_no_board_and_ranch_is_left_alone") {
            return;
        }
        let repo = tasks("repo");
        lists(&[("261231-1", "a", 1.0, json!({"cwd": repo, "task": "P9-1"}))]);
        let no = json!({"ok": false, "error": "io", "message": "读不到记录"});
        write("no-ls", &no);
        let (root, cx) = open(cx);
        settle(cx, 30);
        assert_eq!(written("asked"), "");
        // Not to be read, the board is as it was without swarms.
        board(&root, &repo, cx);
        until(cx, "asked", |_| written("asked").contains("ls"));
        settle(cx, 30);
        assert_eq!(written("asked").matches("ls").count(), 1);
        assert_eq!(line(&root, "P9-1", cx), None);
        assert!(there(cx, "kanban-card-P9-1-a.md") && !there(cx, "kanban-swarm-P9-1-a.md"));
        // Shown again it is read again.
        std::fs::remove_file(home("no-ls")).unwrap();
        for open in [false, true] {
            sidebar(&root, open, cx);
        }
        until(cx, "a line", |cx| there(cx, "kanban-swarm-P9-1-a.md"));
        assert_eq!(written("asked").matches("ls").count(), 2);
        // No ranch at all.
        std::fs::remove_file(home("ranch")).unwrap();
        for open in [false, true] {
            sidebar(&root, open, cx);
        }
        until(cx, "no line", |cx| !there(cx, "kanban-swarm-P9-1-a.md"));
        assert!(there(cx, "kanban-card-P9-1-a.md"));
    }

    /// Private tasks have it too, their files by their whole path; and those in the Loop's box have
    /// the line (P5-266).
    #[gpui::test]
    fn private_tasks_and_the_loops_have_it_too(cx: &mut gpui::TestAppContext) {
        use crate::{kanban_loop, kanban_private};
        if !at_home("private_tasks_and_the_loops_have_it_too") {
            return;
        }
        let repo = tasks("repo");
        let mut private = kanban_private::Private::load(kanban_private::kept_path());
        private.choose(&repo, kanban_private::Choice::Private);
        let folder = private.folder(&repo).unwrap();
        std::fs::create_dir_all(&folder).unwrap();
        for id in ["P9-1", "P9-2", "P9-3"] {
            let text = format!("# 任务：Mine {id}\n\n## 要做的\n- 样例\n");
            std::fs::write(folder.join(format!("{id}-a.md")), text).unwrap();
        }
        let mut loops = kanban_loop::Loops::load(kanban_loop::kept_path());
        let queued = kanban_loop::Loop {
            tasks: vec!["P9-2".into()],
            sent: Some(kanban_loop::Sent {
                id: "P9-3".into(),
                at: now(),
                nudged: None,
            }),
            ..Default::default()
        };
        loops.put(&repo, queued);
        let on = json!({"cwd": repo, "task": "P9-2"});
        let sent = json!({"cwd": repo, "task": "P9-3"});
        lists(&[("261231-1", "a", 1.0, on), ("261231-2", "b", 1.0, sent)]);
        let (root, cx) = open(cx);
        board(&root, &repo, cx);
        // Waiting in the Loop's box, and handed over on top of it.
        until(cx, "a line", |cx| there(cx, "kanban-swarm-P9-2-a.md"));
        assert!(there(cx, "kanban-now-swarm-P9-3-a.md"));
        discuss("kanban-card-P9-1-a.md", cx);
        let file = folder.join("P9-1-a.md").display().to_string();
        let (topic, place) = asked(&root, cx);
        assert!(
            topic.starts_with(&format!("P9-1 Mine P9-1\n先读 {file}。")),
            "{topic}"
        );
        assert_eq!(place, repo.display().to_string());
    }

    /// One that is ended and closed before it was read so is not left as going on on its card.
    #[gpui::test]
    fn a_swarm_closed_elsewhere_is_so_on_its_card(cx: &mut gpui::TestAppContext) {
        if !at_home("a_swarm_closed_elsewhere_is_so_on_its_card") {
            return;
        }
        let repo = tasks("repo");
        std::fs::copy(home("agents"), home("ls")).unwrap();
        let on = json!({"cwd": repo, "task": "P9-1", "started_at": now() - 360.0});
        runs("discussing", 2, on.clone());
        let (root, cx) = open(cx);
        board(&root, &repo, cx);
        until(cx, "going on", |cx| line(&root, "P9-1", cx).is_some());
        // What is told of it alone is as before.
        lists(&[(
            ID,
            "Which pane?",
            0.5,
            json!({"cwd": repo, "task": "P9-1", "end_reason": "stopped",
                "has_conclusion": false}),
        )]);
        let one = json!({"name": "demo/main", "instance": "i"});
        write("ls", &json!({"ok": true, "agents": [one]}));
        until(cx, "stopped", |cx| {
            line(&root, "P9-1", cx).is_some_and(|(words, ..)| words == "Stopped")
        });
        settle(cx, 2);
        let asked = written("asked");
        settle(cx, 30);
        assert_eq!(written("asked"), asked);
    }

    /// What `show` has of the rounds (R91): for each how it ended and its conclusion, none of both
    /// for one that goes on. Two messages to a round.
    fn rounds(all: &[(Option<&str>, Option<&str>)]) -> Value {
        let last = all.iter().rev().find_map(|(_, conclusion)| *conclusion);
        let rounds: Vec<Value> = all
            .iter()
            .enumerate()
            .map(|(at, (reason, conclusion))| {
                let question = (at > 0).then(|| format!("Question {at}?"));
                json!({"round": at + 1, "question": question, "first_n": at * 2 + 1,
                    "started_at": 1000.0, "ended_at": null, "end_reason": reason,
                    "conclusion": conclusion})
            })
            .collect();
        json!({"round": all.len(), "round_started_at": now() - 60.0, "rounds": rounds,
            "conclusion": last})
    }

    fn and(mut swarm: Value, more: Value) -> Value {
        for (key, value) in more.as_object().unwrap() {
            swarm[key] = value.clone();
        }
        swarm
    }

    const DONE: (Option<&str>, Option<&str>) = (Some("done"), Some("By pane."));

    #[gpui::test]
    fn swarm_bell_rings_for_each_round(cx: &mut gpui::TestAppContext) {
        if !at_home("swarm_bell_rings_for_each_round") {
            return;
        }
        agents(&[]);
        // Read by a paddock that knew of no rounds.
        std::fs::create_dir_all(home("state/paddock")).unwrap();
        write(READ_SWARMS, &json!([ID]));
        over(rounds(&[DONE]));
        let (root, cx) = open(cx);
        until(cx, "a row", |cx| there(cx, "swarm-row-261231-1"));
        let round = |n: usize| {
            move |cx: &mut VisualTestContext, root: &Entity<PaddockWindow>| {
                root.read_with(cx, |root, _| root.swarm(ID).unwrap().follow_ups() + 1 == n)
            }
        };
        let notes = |root: &Entity<PaddockWindow>, cx: &VisualTestContext| -> Vec<String> {
            let items = ringing(root, cx).into_iter();
            items.map(|item| item.note.to_string()).collect()
        };
        assert!(notes(&root, cx).is_empty());
        let good = (Some("done"), Some("By name."));
        over(rounds(&[DONE, good]));
        until(cx, "a second", |cx| round(2)(cx, &root));
        assert_eq!(notes(&root, cx), ["New conclusion ready"]);
        cx.simulate_keystrokes("cmd-shift-a enter");
        assert!(there(cx, "swarm-paper") && notes(&root, cx).is_empty());
        let read = written(READ_SWARMS);
        assert!(read.contains(&format!("\"{ID}\"")), "{read}");
        cx.simulate_keystrokes("cmd-w");
        settle(cx, 2);
        assert!(notes(&root, cx).is_empty());

        over(rounds(&[DONE, good, (Some("timeout"), None)]));
        until(cx, "a third", |cx| round(3)(cx, &root));
        assert_eq!(
            notes(&root, cx),
            ["Follow-up has no result · Ran out of time"]
        );
        over(rounds(&[
            DONE,
            good,
            (Some("timeout"), None),
            (Some("stopped"), None),
        ]));
        until(cx, "a fourth", |cx| round(4)(cx, &root));
        assert!(notes(&root, cx).is_empty(), "the user stopped it");
    }

    #[gpui::test]
    fn a_conclusion_stands_until_a_follow_up_has_its_own(cx: &mut gpui::TestAppContext) {
        if !at_home("a_conclusion_stands_until_a_follow_up_has_its_own") {
            return;
        }
        agents(&[]);
        let asked = rounds(&[DONE, (None, None)]);
        runs("discussing", 3, asked.clone());
        let (root, cx) = open(cx);
        table(cx);
        assert!(there(cx, "swarm-table"));
        // Over the question, and over it alone.
        assert!(there(cx, "swarm-round-1"));
        let reads = |root: &Entity<PaddockWindow>, cx: &VisualTestContext| {
            view(root, cx).read_with(cx, |view, _| view.reads().to_owned())
        };
        click(cx, "swarm-page-paper");
        assert_eq!(reads(&root, cx), "By pane.");
        assert!(there(cx, "swarm-before") && !there(cx, "swarm-sheet-0"));

        runs("reviewing", 3, and(asked, json!({"draft": "By name?"})));
        until(cx, "a draft", |cx| there(cx, "swarm-draft"));
        assert_eq!(reads(&root, cx), "By name?");
        assert!(there(cx, "swarm-question") && !there(cx, "swarm-before"));
        click(cx, "swarm-sheet-0");
        assert_eq!(reads(&root, cx), "By pane.");
        assert!(there(cx, "swarm-before") && !there(cx, "swarm-draft"));
        assert!(!there(cx, "swarm-question"));

        // Over, it is the new one that shows.
        over(rounds(&[DONE, (Some("done"), Some("By name."))]));
        until(cx, "the new one", |cx| reads(&root, cx) == "By name.");
        assert!(there(cx, "swarm-question") && !there(cx, "swarm-before"));
        assert_eq!(stands(&root, cx), "Finished. Its 3 agents are still open.");

        // Without a result it is the last there was, and its draft does not pass for one.
        let failed = rounds(&[DONE, (Some("failed"), None)]);
        over(and(failed, json!({"draft": "By name?"})));
        until(cx, "the old one", |cx| reads(&root, cx) == "By pane.");
        assert!(there(cx, "swarm-before") && !there(cx, "swarm-draft"));
        assert_eq!(
            stands(&root, cx),
            "No result. The follow-up couldn’t go on. The conclusion from before still stands."
        );
    }

    #[gpui::test]
    fn a_follow_up_is_asked_once_there_is_a_conclusion(cx: &mut gpui::TestAppContext) {
        if !at_home("a_follow_up_is_asked_once_there_is_a_conclusion") {
            return;
        }
        agents(&[]);
        // An older ranch tells of no rounds, and takes no question.
        over(json!({"conclusion": "By pane."}));
        let (root, cx) = open(cx);
        table(cx);
        until(cx, "over", |cx| there(cx, "swarm-end"));
        assert!(!there(cx, "swarm-input") && there(cx, "swarm-send-to"));
        over(rounds(&[DONE]));
        until(cx, "a box", |cx| there(cx, "swarm-input"));

        cx.simulate_input("  ");
        cx.simulate_keystrokes("shift-enter enter");
        click(cx, "swarm-send");
        settle(cx, 1);
        assert!(!written("asked").contains("ask "));
        cx.simulate_keystrokes("cmd-a backspace");

        let words = "--after \"远端\" `id` $HOME";
        cx.simulate_input(words);
        let no = json!({"ok": false, "error": "denied", "message": "组长已退出"});
        write("no-ask", &no);
        cx.simulate_keystrokes("enter");
        until(cx, "refused", |cx| there(cx, "swarm-refused"));
        settle(cx, 2);
        assert!(there(cx, "swarm-refused"));
        assert_eq!(typed(&root, cx), words);
        assert_eq!(written("question"), "");

        std::fs::remove_file(home("no-ask")).unwrap();
        runs("discussing", 3, rounds(&[DONE, (None, None)]));
        cx.simulate_keystrokes("enter");
        until(cx, "asked", |cx| typed(&root, cx).is_empty());
        assert_eq!(written("question"), format!("ask|{ID}|{words}|"));
        until(cx, "the table", |cx| there(cx, "swarm-table"));
        assert!(!there(cx, "swarm-refused"));
        assert_eq!(written("told"), "");

        // While they discuss, it goes on the board as ever.
        cx.simulate_input("先不管");
        cx.simulate_keystrokes("enter");
        until(cx, "told", |cx| typed(&root, cx).is_empty());
        assert_eq!(written("told"), "先不管");
        assert_eq!(written("asked").matches("ask ").count(), 2);
    }

    /// What ranch says of one it has not written down: its agents are opened first.
    fn not_yet() {
        let no = json!({"ok": false, "error": "not_found", "message": "找不到这一场"});
        write("no-show", &no);
        std::fs::copy(home("agents"), home("ls")).unwrap();
    }

    #[gpui::test]
    fn a_swarm_is_asked_for_until_ranch_has_written_it_down(cx: &mut gpui::TestAppContext) {
        if !at_home("a_swarm_is_asked_for_until_ranch_has_written_it_down") {
            return;
        }
        runs("first_round", 0, json!({}));
        not_yet();
        let (root, cx) = open(cx);
        until(cx, "asked", |_| written("asked").contains("show"));
        settle(cx, 7);
        // In its row from the first (P5-281), each of them a click away.
        assert_eq!(cards(&root, cx), ["demo/main"]);
        assert!(there(cx, "swarm-row-261231-1") && there(cx, "swarm-row-starting"));
        root.read_with(cx, |root, cx| {
            let sidebar = root.sidebar.read(cx);
            let swarm = &sidebar.swarm_rows_told()[0].swarm;
            let ids: Vec<&str> = swarm.members.iter().map(|m| m.id.as_str()).collect();
            assert_eq!(ids, ["claude", "codex", swarm::LEADER]);
        });
        click(cx, "swarm-head-codex");
        root.read_with(cx, |root, _| {
            let shown = root.workspace.shown(root.workspace.active_pane());
            assert_eq!(*shown, Shown::Agent("swarm/261231-1/codex".into()));
        });
        std::fs::remove_file(home("no-show")).unwrap();
        settle(cx, 4);
        assert!(there(cx, "swarm-row-261231-1") && !there(cx, "swarm-row-starting"));
        assert!(!there(cx, "swarm-head-codex"), "they are at its table");
        assert_eq!(cards(&root, cx), ["demo/main"]);
    }

    #[gpui::test]
    fn a_swarm_never_written_down_is_not_asked_for_for_ever(cx: &mut gpui::TestAppContext) {
        if !at_home("a_swarm_never_written_down_is_not_asked_for_for_ever") {
            return;
        }
        runs("first_round", 0, json!({}));
        for (_, name) in MEMBERS {
            write(
                &format!("status-swarm_{ID}_{name}"),
                &json!({"ok": true, "name": format!("swarm/{ID}/{name}"), "instance": "i",
                    "kind": "claude", "state": "idle", "started": now() - 300.0,
                    "labels": {"swarm": ID}}),
            );
        }
        not_yet();
        let (root, cx) = open(cx);
        until(cx, "unread", |cx| there(cx, "swarm-row-unread"));
        assert_eq!(cards(&root, cx), ["demo/main"]);
        settle(cx, 40);
        assert_eq!(written("asked").matches("show").count(), 1);
        assert!(there(cx, "swarm-row-unread"));
    }

    #[gpui::test]
    fn a_table_open_before_its_agents_are_here_waits_for_ranch(cx: &mut gpui::TestAppContext) {
        if !at_home("a_table_open_before_its_agents_are_here_waits_for_ranch") {
            return;
        }
        runs("first_round", 0, json!({}));
        let (root, cx) = open(cx);
        let alone = std::fs::read(home("ls")).unwrap();
        not_yet();
        std::fs::write(home("ls"), alone).unwrap();
        root.update_in(cx, |root, window, cx| {
            root.open_swarm("261231-1", window, cx)
        });
        until(cx, "asked", |_| written("asked").contains("show"));
        settle(cx, 5);
        assert_eq!(written("asked").matches("show").count(), 1);
        std::fs::copy(home("agents"), home("ls")).unwrap();
        until(cx, "asked again", |_| {
            written("asked").matches("show").count() > 3
        });
        std::fs::remove_file(home("no-show")).unwrap();
        settle(cx, 4);
        assert!(there(cx, "swarm-board") && there(cx, "swarm-row-261231-1"));
    }

    #[gpui::test]
    fn a_swarm_just_started_shows_its_table_though_asked_for_too_early(
        cx: &mut gpui::TestAppContext,
    ) {
        if !at_home("a_swarm_just_started_shows_its_table_though_asked_for_too_early") {
            return;
        }
        runs("first_round", 0, json!({}));
        // Its answer to `start` comes once it is written down.
        let script = RANCH.replace("start)\n", "start)\n    rm \"$HOME/no-show\"\n");
        assert_ne!(script, RANCH);
        std::fs::write(home("ranch"), script).unwrap();
        let (root, cx) = open(cx);
        root.update_in(cx, |root, window, cx| root.new_swarm(window, cx));
        cx.run_until_parked();
        cx.simulate_input("Which pane?");
        not_yet();
        until(cx, "asked", |_| written("asked").contains("show"));
        click(cx, "new-swarm-start");
        until(cx, "started", |cx| popup(&root, cx).is_none());
        settle(cx, 1);
        assert!(there(cx, "swarm-board") && there(cx, "swarm-row-261231-1"));
        assert_eq!(cards(&root, cx), ["demo/main"]);
    }

    /// A real repository of tasks with its controller and another's, one that is none, and a ranch
    /// that says what can be chosen.
    fn suggesting(
        cx: &mut gpui::TestAppContext,
    ) -> (Entity<PaddockWindow>, &mut VisualTestContext) {
        if !home("repo").exists() {
            tasks("repo");
            agents(&[
                ("demo/dev", home("repo"), "idle", ""),
                ("demo/main", home("repo"), "idle", "controller"),
                ("demo/second", home("repo"), "idle", "controller"),
            ]);
            // Only a name to the other tests, and no worktree to git.
            std::fs::remove_dir_all(home("repo/.git/worktrees/side")).unwrap();
            runs("discussing", 1, json!({}));
            lists(&[]);
            chooses();
            std::fs::copy(home("ls"), home("agents")).unwrap();
        }
        let (root, cx) = open(cx);
        until(cx, "the controllers", |cx| {
            root.read_with(cx, |root, cx| {
                let seen = root.sidebar.read(cx).seen();
                seen.iter().filter(|agent| agent.controller).count() == 2
            })
        });
        (root, cx)
    }

    /// What `paddock ctl` answers `who` in the end.
    fn ctl(
        root: &Entity<PaddockWindow>,
        who: (&str, &str),
        operation: Value,
        cx: &mut VisualTestContext,
    ) -> Value {
        use crate::control::{Caller, Message, Records};
        static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let count = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let request = format!("request-{count}");
        let message = Message {
            instance: String::new(),
            request_id: Some(request.clone()),
            caller: Caller {
                name: Some(who.0.into()),
                corral_instance: Some(who.1.into()),
                ..Caller::default()
            },
            operation: serde_json::from_value(operation).unwrap(),
        };
        let mut value = root.update_in(cx, |root, window, cx| {
            root.control(&message, &Records::default(), window, cx)
        });
        until(cx, "an answer", |cx| {
            let updates = root.update_in(cx, |root, window, cx| root.control_tick(window, cx));
            let own = updates.into_iter().find(|(to, _)| *to == request);
            value = own.map_or_else(|| value.take(), |(_, own)| own);
            value["state"] != "checking"
        });
        value
    }

    const MAIN: (&str, &str) = ("demo/main", "i");

    /// What [`MAIN`] suggests on P9-1, changed by `with`.
    fn suggestion(with: Value) -> Value {
        let mut suggestion = json!({"topic": "P9-1 串页\n谁的网页？", "why": "要读两处代码。",
            "task": "P9-1", "turns": 3, "minutes": 15,
            "members": [{"kind": "claude", "model": "opus[1m]", "effort": "high"},
                {"kind": "codex", "count": 2}, {"kind": "agy", "model": "a/slow"}],
            "leader": {"effort": "medium"}});
        for (key, value) in with.as_object().into_iter().flatten() {
            suggestion[key] = value.clone();
        }
        suggestion
    }

    fn suggest(root: &Entity<PaddockWindow>, with: Value, cx: &mut VisualTestContext) -> String {
        let operation = json!({"command": "suggest", "suggestion": suggestion(with)});
        let value = ctl(root, MAIN, operation, cx);
        assert_eq!(value["state"], "waiting", "{value}");
        value["suggestion"].as_str().unwrap().to_owned()
    }

    /// What became of the suggestion `id`.
    fn became(root: &Entity<PaddockWindow>, id: &str, cx: &mut VisualTestContext) -> Value {
        let operation = json!({"command": "suggestion", "id": id});
        let mut value = ctl(root, MAIN, operation, cx);
        assert_eq!(value["suggestion"], id, "{value}");
        json!([value["state"].take(), value["swarm"].take()])
    }

    /// The dialog opened from the only row of the bell that is not an agent's.
    fn from_bell(root: &Entity<PaddockWindow>, cx: &mut VisualTestContext) {
        root.update_in(cx, |root, window, cx| root.toggle_inbox(window, cx));
        cx.run_until_parked();
        click(cx, "inbox-suggestion");
        assert_eq!(popup(root, cx), Some(Popup::NewSwarm));
        cx.run_until_parked();
    }

    #[gpui::test]
    fn a_suggestion_only_waits_in_the_bell(cx: &mut gpui::TestAppContext) {
        if !at_home("a_suggestion_only_waits_in_the_bell") {
            return;
        }
        let (root, cx) = suggesting(cx);
        let focus = cx.update(|window, cx| window.focused(cx));
        assert!(focus.is_some() && ringing(&root, cx).is_empty());
        let id = suggest(&root, json!({}), cx);
        assert_eq!(became(&root, &id, cx), json!(["waiting", null]));
        assert_eq!(popup(&root, cx), None);
        assert!(cx.update(|window, cx| window.focused(cx)) == focus);
        assert_eq!(root.read_with(cx, |root, _| root.workspace.tabs.len()), 1);
        let items = ringing(&root, cx);
        assert_eq!(items.len(), 1);
        assert!(items[0].needs());
        assert_eq!(items[0].label, "Swarm · P9-1 串页");
        assert_eq!(items[0].note, "main suggests 4 agents");

        // With the user at something: taken all the same, and nothing of it is touched.
        root.update_in(cx, |root, window, cx| root.new_swarm(window, cx));
        cx.run_until_parked();
        cx.simulate_input("Half a thought");
        suggest(&root, json!({"task": "P9-2"}), cx);
        cx.simulate_input(" more");
        assert_eq!(asked(&root, cx).0, "Half a thought more");
        assert_eq!(ringing(&root, cx).len(), 2);
        assert!(!written("asked").contains("start"));
        assert_eq!(written("started"), "");
    }

    #[gpui::test]
    fn a_suggestion_starts_as_it_is_filled_in(cx: &mut gpui::TestAppContext) {
        if !at_home("a_suggestion_starts_as_it_is_filled_in") {
            return;
        }
        let (root, cx) = suggesting(cx);
        let id = suggest(&root, json!({}), cx);
        // While ranch cannot say what there is to choose only the kinds show; that passes.
        std::fs::write(
            home("no-kinds"),
            r#"{"ok":false,"error":"x","message":"Later"}"#,
        )
        .unwrap();
        from_bell(&root, cx);
        until(cx, "only the kinds", |cx| there(cx, "new-swarm-limited"));
        put_away(cx);
        std::fs::remove_file(home("no-kinds")).unwrap();
        from_bell(&root, cx);
        until(cx, "all of it", |cx| !there(cx, "new-swarm-limited"));
        let repo = home("repo").display().to_string();
        assert_eq!(
            asked(&root, cx),
            ("P9-1 串页\n谁的网页？".into(), repo.clone())
        );
        assert!(there(cx, "new-swarm-suggested") && there(cx, "new-swarm-task"));
        // Looked at, it is still there and rings no more.
        assert!(ringing(&root, cx).is_empty());
        put_away(cx);
        assert_eq!(became(&root, &id, cx), json!(["waiting", null]));
        from_bell(&root, cx);

        // Not started the first time, it can be tried again.
        std::fs::write(
            home("no-start"),
            r#"{"ok":false,"error":"x","message":"No room"}"#,
        )
        .unwrap();
        click(cx, "new-swarm-start");
        until(cx, "why", |cx| there(cx, "new-swarm-failure"));
        assert_eq!(became(&root, &id, cx), json!(["waiting", null]));
        assert_eq!(written("started"), "");
        std::fs::remove_file(home("no-start")).unwrap();
        over(json!({"conclusion": "By pane.", "cwd": repo}));
        click(cx, "new-swarm-start");
        until(cx, "started", |_| !written("started").is_empty());
        assert_eq!(written("topic"), "P9-1 串页\n谁的网页？");
        let roster: Value = serde_json::from_str(&written("roster")).unwrap();
        let asked_for = suggestion(json!({}));
        assert_eq!(
            roster,
            json!({"members": asked_for["members"], "leader": asked_for["leader"]})
        );
        let args = written("started");
        let end = format!(" --cwd {repo} --turns 3 --minutes 15 --task P9-1\n");
        assert!(args.ends_with(&end), "{args}");
        until(cx, "known", |cx| {
            became(&root, &id, cx) == json!(["started", ID])
        });

        // What it came to goes to who suggested it, though the repository has two controllers.
        until(cx, "over", |cx| there(cx, "swarm-send-to"));
        faded(cx);
        click(cx, "swarm-send-to");
        until(cx, "picked", |cx| there(cx, "swarm-to-on-demo/main"));
        assert_eq!(written("sent"), "");
    }

    #[gpui::test]
    fn what_the_user_changed_stays_when_the_controller_suggests_again(
        cx: &mut gpui::TestAppContext,
    ) {
        if !at_home("what_the_user_changed_stays_when_the_controller_suggests_again") {
            return;
        }
        let (root, cx) = suggesting(cx);
        let first = suggest(&root, json!({}), cx);
        from_bell(&root, cx);
        cx.simulate_keystrokes("cmd-down");
        cx.simulate_input(" Mine.");
        let mine = "P9-1 串页\n谁的网页？ Mine.";
        assert!(!there(cx, "new-swarm-newer"));
        let second = suggest(&root, json!({"topic": "P9-1 again", "turns": 5}), cx);
        assert_eq!(became(&root, &first, cx), json!(["replaced", null]));
        assert_eq!(asked(&root, cx).0, mine);
        assert!(there(cx, "new-swarm-newer"));
        // Closed and opened again it is still so; only one is in the bell.
        put_away(cx);
        from_bell(&root, cx);
        assert_eq!(asked(&root, cx).0, mine);
        click(cx, "new-swarm-use-newer");
        assert_eq!(asked(&root, cx).0, "P9-1 again");
        assert!(!there(cx, "new-swarm-newer"));
        assert_eq!(became(&root, &second, cx), json!(["waiting", null]));

        // Nor is what was typed on the task's card.
        put_away(cx);
        click_not_needed(&root, cx);
        let repo = home("repo").canonicalize().unwrap();
        board(&root, &repo, cx);
        discuss("kanban-card-P9-1-a.md", cx);
        assert_eq!(asked(&root, cx).0, TOPIC);
        cx.simulate_keystrokes("cmd-down");
        cx.simulate_input(" More.");
        put_away(cx);
        let third = suggest(&root, json!({"topic": "P9-1 third"}), cx);
        discuss("kanban-card-P9-1-a.md", cx);
        assert_eq!(asked(&root, cx).0, format!("{TOPIC} More."));
        click(cx, "new-swarm-use-newer");
        assert_eq!(asked(&root, cx).0, "P9-1 third");
        put_away(cx);
        // The card has it from now on, as the bell does.
        discuss("kanban-card-P9-1-a.md", cx);
        assert_eq!(asked(&root, cx).0, "P9-1 third");
        assert_eq!(became(&root, &third, cx), json!(["waiting", null]));
    }

    /// `Not needed` in the only suggestion's dialog.
    fn click_not_needed(root: &Entity<PaddockWindow>, cx: &mut VisualTestContext) {
        from_bell(root, cx);
        click(cx, "new-swarm-decline");
        until(cx, "faded out", |cx| {
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            !there(cx, "new-swarm")
        });
    }

    #[gpui::test]
    fn what_cannot_be_suggested_is_refused_and_not_kept(cx: &mut gpui::TestAppContext) {
        if !at_home("what_cannot_be_suggested_is_refused_and_not_kept") {
            return;
        }
        let (root, cx) = suggesting(cx);
        let suggests = |with: Value| json!({"command": "suggest", "suggestion": suggestion(with)});
        for who in [
            ("demo/dev", "i"),
            ("demo/main", "another"),
            ("demo/gone", "i"),
        ] {
            let value = ctl(&root, who, suggests(json!({})), cx);
            assert_eq!(value["error"]["code"], "not_allowed", "{who:?}: {value}");
        }
        let kinds = |members: Value| json!({"members": members});
        for (with, why) in [
            (json!({"topic": " "}), "topic is empty"),
            (json!({"why": ""}), "why is empty"),
            (json!({"cwd": "/not/there"}), "/not/there"),
            (json!({"turns": 13}), "turns is 13, not from 1 to 12"),
            (json!({"minutes": 4}), "minutes is 4, not from 5 to 60"),
            (
                kinds(json!([{"kind": "claude"}])),
                "1 agents, not from 2 to 5",
            ),
            (
                kinds(json!([{"kind": "claude"}, {"kind": "codex", "count": 5}])),
                "6 agents",
            ),
            (
                kinds(json!([{"kind": "claude"}, {"kind": "nobody"}])),
                "no kind nobody",
            ),
            (
                kinds(json!([{"kind": "claude", "effort": "max"}, {"kind": "codex"}])),
                "effort max",
            ),
            (
                kinds(json!([{"kind": "claude"}, {"kind": "agy", "effort": "low"}])),
                "agy has no effort to choose",
            ),
        ] {
            let value = ctl(&root, MAIN, suggests(with.clone()), cx);
            assert_eq!(
                value["error"]["code"], "invalid_suggestion",
                "{with}: {value}"
            );
            let said = value["error"]["message"].as_str().unwrap();
            assert!(said.contains(why), "{with}: {said}");
        }
        // Nor what it does not know, or is left without what it has to have.
        for wrong in [
            json!({"topic": "a", "why": "b", "start": true}),
            json!({"topic": "a"}),
            json!({"topic": "a", "why": "b", "members": [{"kind": "claude", "role": "x"}]}),
        ] {
            assert!(serde_json::from_value::<crate::swarm_suggest::Asked>(wrong).is_err());
        }
        assert!(ringing(&root, cx).is_empty());
        assert!(!home(SUGGESTIONS).exists());

        // Ranch not answering stands in nobody's way.
        std::fs::write(
            home("no-kinds"),
            r#"{"ok":false,"error":"x","message":"Later"}"#,
        )
        .unwrap();
        suggest(&root, json!({}), cx);
    }

    const SUGGESTIONS: &str = "state/paddock/swarm-suggestions.json";

    #[gpui::test]
    fn suggestions_outlive_paddock_until_they_are_decided(cx: &mut gpui::TestAppContext) {
        if !at_home("suggestions_outlive_paddock_until_they_are_decided") {
            return;
        }
        let (first, vcx) = suggesting(cx);
        let id = suggest(&first, json!({}), vcx);
        let (second, vcx) = suggesting(cx);
        assert_eq!(ringing(&second, vcx).len(), 1);
        assert_eq!(became(&second, &id, vcx), json!(["waiting", null]));
        click_not_needed(&second, vcx);
        assert!(ringing(&second, vcx).is_empty());
        assert_eq!(became(&second, &id, vcx), json!(["declined", null]));
        let (third, vcx) = suggesting(cx);
        assert!(ringing(&third, vcx).is_empty());
        third.update_in(vcx, |root, window, cx| root.toggle_inbox(window, cx));
        vcx.run_until_parked();
        assert!(there(vcx, "inbox") && !there(vcx, "inbox-suggestion"));
        assert_eq!(became(&third, &id, vcx), json!(["declined", null]));
        assert_eq!(written("started"), "");
        // One that cannot be read holds nothing up.
        std::fs::write(home(SUGGESTIONS), "{").unwrap();
        let (fourth, vcx) = suggesting(cx);
        assert!(ringing(&fourth, vcx).is_empty());
        suggest(&fourth, json!({}), vcx);
        assert_eq!(ringing(&fourth, vcx).len(), 1);
    }

    /// A ranch that can split a swarm into groups (P5-279): it writes down all it is asked and
    /// answers with the files [`splits`] and [`part`] leave. Without `plan` it knows no such
    /// command, as one before R97.
    const SPLIT: &str = r#"#!/bin/sh
shift
echo "$*" >> "$HOME/asked"
case "$1" in
kinds) cat "$HOME/kinds" ;;
plan)
    cat "$3" > "$HOME/planned"
    if [ -f "$HOME/plan" ]; then cat "$HOME/plan"; exit; fi
    echo '{"ok":false,"error":"usage","message":"unknown command"}'
    exit 2 ;;
ls) cat "$HOME/swarms" ;;
show)
    file="$HOME/show-$(echo "$2" | tr / _)-$4"
    if [ -f "$file" ]; then cat "$file"; exit; fi
    echo '{"ok":false,"error":"not_found","message":"no such swarm"}'
    exit 3 ;;
start)
    cat "$5" > "$HOME/roster"
    shift 5
    echo "$*" > "$HOME/started"
    cp "$HOME/agents" "$HOME/ls"
    cat "$HOME/show-261231-1-0" ;;
tell | stop | close) echo "$*" >> "$HOME/done"; echo '{"ok":true}' ;;
*) echo '{"ok":true}' ;;
esac
"#;

    /// Such a ranch, which splits more than ten when `most` is said.
    fn splitting(most: Option<usize>) {
        std::fs::write(home("ranch"), SPLIT).unwrap();
        let kinds = ["claude", "codex", "agy", "canter", "pi"];
        let kinds = kinds.map(|kind| json!({"kind": kind, "efforts": null, "model_list": false}));
        let mut said = json!({"ok": true, "min": 2, "max": 10, "kinds": kinds});
        if let Some(most) = most {
            said["grouped_max"] = json!(most);
            let groups = json!([
                ["claude", "claude-2", "claude-3", "claude-4", "codex", "agy"],
                ["claude", "claude-2", "claude-3", "claude-4", "claude-5"]
            ]);
            write(
                "plan",
                &json!({"ok": true, "grouped": true, "members": 11, "agents": 14, "groups": groups}),
            );
        }
        write("kinds", &said);
    }

    /// The part `g1`, `g2` or `top` of [`ID`]'s swarm, with `said` on its board and its members
    /// each in a state, changed by `with`; as the whole tells of it.
    fn part(name: &str, phase: &str, said: usize, members: &[(&str, &str)], with: Value) -> Value {
        let id = format!("{ID}/{name}");
        let members: Vec<Value> = members
            .iter()
            .map(|(id, state)| {
                let leads = matches!(*id, "组长" | "总组长");
                // Who speaks for a group is the one that led it.
                let agent = match *id {
                    "组长" | "总组长" => format!("swarm/{ID}/{name}/leader"),
                    id if id.starts_with('g') => format!("swarm/{ID}/{id}/leader"),
                    id => format!("swarm/{ID}/{name}/{id}"),
                };
                let role = if leads { "leader" } else { "member" };
                json!({"id": id, "role": role, "kind": "claude", "agent": agent, "state": state,
                    "instance": if *state == "starting" { "" } else { "i" },
                    "turns_left": null, "problem": null})
            })
            .collect();
        let mut board = json!({"ok": true, "id": id, "topic": "Which pane?", "cwd": "/demo",
            "phase": phase, "end_reason": null, "postman": "running", "started_at": now(),
            "elapsed": 60, "minutes": 20, "turns": 4, "members": members, "draft": null,
            "conclusion": null, "round": 1});
        for (key, value) in with.as_object().into_iter().flatten() {
            board[key] = value.clone();
        }
        let from = members[0]["id"].clone();
        for after in 0..=said {
            let messages = (after + 1..=said).map(|n| {
                json!({"n": n, "from": from, "role": "member", "at": 1000.0,
                    "text": format!("{name} says {n}")})
            });
            board["messages"] = messages.collect();
            write(&format!("show-{}-{after}", id.replace('/', "_")), &board);
        }
        json!({"id": id, "phase": phase, "end_reason": board["end_reason"],
            "postman": "running", "started_at": board["started_at"], "ended_at": null,
            "last_n": said, "has_conclusion": board["conclusion"].is_string(),
            "members": members})
    }

    /// [`ID`]'s swarm split into `groups`, and its `meeting` once there is one.
    fn splits(phase: &str, groups: &[Value], meeting: Value, with: Value) {
        let mut whole = json!({"ok": true, "id": ID, "topic": "Which pane?", "cwd": "/demo",
            "phase": phase, "end_reason": null, "postman": "running", "started_at": now(),
            "elapsed": 60, "minutes": 20, "turns": 4, "round": 1, "conclusion": null,
            "groups": groups, "meeting": meeting});
        for (key, value) in with.as_object().into_iter().flatten() {
            whole[key] = value.clone();
        }
        write(&format!("show-{ID}-0"), &whole);
        let listed = json!({"id": ID, "topic": "Which pane?", "phase": phase, "groups": 2,
            "members": ["g1/claude", "g1/codex", "g1/组长", "g2/claude", "g2/codex", "g2/组长",
                "总组长"]});
        write("swarms", &json!({"ok": true, "swarms": [listed]}));
    }

    /// Its agents as corral lists them, each with its group.
    fn split_agents() {
        let mut names = vec!["demo/main".to_owned()];
        for group in ["g1", "g2"] {
            names
                .extend(["claude", "codex", "leader"].map(|id| format!("swarm/{ID}/{group}/{id}")));
        }
        names.push(format!("swarm/{ID}/top/leader"));
        for name in &names[1..] {
            let group = name.split('/').nth(2).unwrap();
            let status = json!({"ok": true, "name": name, "instance": "i", "kind": "claude",
                "state": "idle", "state_started": 100.0, "cwd": "/demo",
                "labels": {"swarm": ID, "group": group}});
            write(&format!("status-{}", name.replace('/', "_")), &status);
        }
        let all: Vec<Value> = names
            .iter()
            .map(|name| json!({"name": name, "instance": "i"}))
            .collect();
        write("agents", &json!({"ok": true, "agents": all}));
    }

    const TALKING: [(&str, &str); 3] = [
        ("claude", "waiting"),
        ("codex", "thinking"),
        ("组长", "waiting"),
    ];
    const OVER: [(&str, &str); 3] = [
        ("claude", "waiting"),
        ("codex", "waiting"),
        ("组长", "waiting"),
    ];

    /// So many Claude Codes with a Codex and an Agy, as ranch is handed them.
    fn with_claudes(count: usize) -> Value {
        json!({"members": [{"kind": "claude", "count": count}, {"kind": "codex"}, {"kind": "agy"}]})
    }

    fn handed(file: &str) -> Value {
        serde_json::from_str(&written(file)).unwrap()
    }

    fn times(asked: &str, what: &str) -> usize {
        asked.lines().filter(|line| line.starts_with(what)).count()
    }

    /// Ten are still one table: ranch is asked just what it was before, though it could split.
    #[gpui::test]
    fn ten_at_one_table_run_the_same_commands(cx: &mut gpui::TestAppContext) {
        if !at_home("ten_at_one_table_run_the_same_commands") {
            return;
        }
        runs("first_round", 0, json!({}));
        splitting(Some(30));
        std::fs::copy(home("after-0"), home(&format!("show-{ID}-0"))).unwrap();
        let (root, cx) = open(cx);
        root.update_in(cx, |root, window, cx| root.new_swarm(window, cx));
        cx.run_until_parked();
        cx.simulate_input("Which pane?");
        until(cx, "its kinds", |_| written("asked").contains("kinds"));
        until(cx, "more of them", |cx| there(cx, "new-swarm-row-0-more"));
        for _ in 0..7 {
            click(cx, "new-swarm-row-0-more");
        }
        settle(cx, 2);
        assert!(!there(cx, "new-swarm-groups"));
        click(cx, "new-swarm-start");
        until(cx, "a table", |cx| there(cx, "swarm-board"));
        assert_eq!(written("started"), "--cwd / --turns 4 --minutes 20\n");
        assert_eq!(handed("roster"), with_claudes(8));
        settle(cx, 4);
        assert!(there(cx, "swarm-table") && !there(cx, "swarm-tab-all"));
        let asked = written("asked");
        let mut kinds: Vec<&str> = asked
            .lines()
            .map(|line| match line.starts_with("start ") {
                true => "start",
                false => line,
            })
            .collect();
        kinds.sort();
        kinds.dedup();
        assert_eq!(
            kinds,
            ["kinds", "ls", &format!("show {ID} --after 0"), "start"]
        );
    }

    /// Eleven from their start to the one conclusion: what is asked of ranch on the way, what the
    /// overview, a group and the leads' meeting show, and one row and one notice for it all.
    #[gpui::test]
    fn eleven_go_on_in_groups_to_one_conclusion(cx: &mut gpui::TestAppContext) {
        if !at_home("eleven_go_on_in_groups_to_one_conclusion") {
            return;
        }
        splitting(Some(30));
        split_agents();
        let opening = [
            ("claude", "thinking"),
            ("codex", "starting"),
            ("组长", "starting"),
        ];
        let groups = ["g1", "g2"].map(|g| part(g, "first_round", 0, &opening, json!({})));
        splits("groups", &groups, Value::Null, json!({}));
        let (root, cx) = open(cx);
        root.update_in(cx, |root, window, cx| root.new_swarm(window, cx));
        cx.run_until_parked();
        cx.simulate_input("Which pane?");
        until(cx, "more of them", |cx| there(cx, "new-swarm-row-0-more"));
        until(cx, "its kinds", |_| written("asked").contains("kinds"));
        for _ in 0..8 {
            click(cx, "new-swarm-row-0-more");
        }
        until(cx, "how they split", |cx| there(cx, "new-swarm-group-2"));
        assert!(!there(cx, "new-swarm-group-3"));
        let plans = |asked: &str| times(asked, "plan ");
        settle(cx, 2);
        assert_eq!(plans(&written("asked")), 1);
        assert!(written("asked").contains("plan --roster "));
        assert_eq!(handed("planned"), with_claudes(9));
        click(cx, "new-swarm-start");
        until(cx, "an overview", |cx| there(cx, "swarm-group-g2"));
        assert_eq!(written("started"), "--cwd / --turns 4 --minutes 20\n");
        assert_eq!(handed("roster"), with_claudes(9));
        assert!(there(cx, "swarm-tab-all") && there(cx, "swarm-tab-g1"));
        assert!(there(cx, "swarm-group-g1") && there(cx, "swarm-group-top"));

        // They talk; only a board something was said on is read, and not over and over.
        let groups = [
            part("g1", "discussing", 3, &TALKING, json!({})),
            part("g2", "discussing", 2, &TALKING, json!({})),
        ];
        splits("groups", &groups, Value::Null, json!({}));
        until(cx, "the latest", |cx| {
            written("asked").contains(&format!("show {ID}/g1"))
                && written("asked").contains(&format!("show {ID}/g2"))
                && there(cx, "swarm-latest-g1")
        });
        settle(cx, 3);
        let before = written("asked");
        settle(cx, 5);
        let after = written("asked");
        assert_eq!(
            times(&after, &format!("show {ID}/")),
            times(&before, &format!("show {ID}/"))
        );
        assert!(times(&after, &format!("show {ID} ")) > times(&before, &format!("show {ID} ")));

        // One row, and of its agents none has a card.
        root.read_with(cx, |root, _| assert_eq!(root.swarms.rooms.len(), 1));
        assert_eq!(cards(&root, cx), ["demo/main"]);
        assert!(there(cx, "swarm-tile-g1") && there(cx, "swarm-tile-top"));

        // Into the first group, from its table.
        click(cx, "swarm-group-g1");
        until(cx, "its board", |cx| there(cx, "swarm-message-3"));
        assert!(there(cx, "swarm-seat-codex") && !there(cx, "swarm-group-g1"));
        click(cx, "swarm-seat-codex");
        root.read_with(cx, |root, _| {
            let panes = root.workspace.tab().panes().into_iter();
            let shown: Vec<_> = panes
                .map(|pane| root.workspace.shown(pane).clone())
                .collect();
            let agent = Shown::Agent(format!("swarm/{ID}/g1/codex"));
            assert_eq!(shown, [Shown::Swarm(ID.into()), agent]);
        });
        cx.simulate_keystrokes("cmd-w");
        settle(cx, 1);

        // Done, their leads meet.
        let said = json!({"conclusion": "## By pane\nAll of it.", "end_reason": "done"});
        let groups = [
            part("g1", "ended", 3, &OVER, said.clone()),
            part("g2", "ended", 2, &OVER, said),
        ];
        let leads = [("g1", "thinking"), ("g2", "waiting"), ("总组长", "waiting")];
        let meeting = part(
            "top",
            "discussing",
            4,
            &leads,
            json!({"minutes": 15, "turns": 3}),
        );
        splits("meeting", &groups, meeting, json!({}));
        click(cx, "swarm-tab-all");
        until(cx, "the leads' board", |cx| {
            there(cx, "swarm-group-top") && there(cx, "swarm-message-4")
        });
        click(cx, "swarm-tab-top");
        until(cx, "the leads", |cx| there(cx, "swarm-seat-g1"));
        assert!(there(cx, "swarm-seat-总组长") && !there(cx, "swarm-stop"));
        assert!(ringing(&root, cx).is_empty());

        // Away at something else, the one conclusion is told of once.
        cx.simulate_keystrokes("cmd-w");
        cx.run_until_parked();
        let meeting = part(
            "top",
            "ended",
            4,
            &leads,
            json!({"end_reason": "done",
            "conclusion": "By pane."}),
        );
        let done = json!({"end_reason": "done", "conclusion": "By pane.", "postman": "exited"});
        splits("ended", &groups, meeting, done);
        until(cx, "a notice", |cx| !ringing(&root, cx).is_empty());
        settle(cx, 4);
        let items = ringing(&root, cx);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].note, "Conclusion ready");
        root.read_with(cx, |root, _| assert_eq!(root.swarms.rooms.len(), 1));
        cx.simulate_keystrokes("cmd-shift-a");
        click(cx, "inbox-row-0");
        until(cx, "the conclusion", |cx| there(cx, "swarm-paper"));
        assert!(there(cx, "swarm-send-to") && there(cx, "swarm-close"));
        // Ranch takes no follow-up from one that was split.
        assert!(!there(cx, "swarm-input"));
        assert!(ringing(&root, cx).is_empty());
    }

    /// What is said and stopped in one group is that group's alone; in the overview it is for all.
    #[gpui::test]
    fn words_and_stop_are_for_the_group_on_show(cx: &mut gpui::TestAppContext) {
        if !at_home("words_and_stop_are_for_the_group_on_show") {
            return;
        }
        splitting(Some(30));
        split_agents();
        std::fs::copy(home("agents"), home("ls")).unwrap();
        let groups = ["g1", "g2"].map(|g| part(g, "discussing", 2, &TALKING, json!({})));
        splits("groups", &groups, Value::Null, json!({}));
        let (_, cx) = open(cx);
        table(cx);
        until(cx, "an overview", |cx| there(cx, "swarm-group-g2"));
        let done = |cx: &mut VisualTestContext, line: String| {
            until(cx, "done", |_| {
                written("done").lines().last() == Some(line.as_str())
            });
        };
        cx.simulate_input("For all");
        cx.simulate_keystrokes("enter");
        done(cx, format!("tell {ID} For all"));
        click(cx, "swarm-tab-g2");
        until(cx, "its board", |cx| there(cx, "swarm-message-2"));
        // Typed at once: turning to it takes the keyboard along.
        cx.simulate_input("For two");
        cx.simulate_keystrokes("enter");
        done(cx, format!("tell {ID}/g2 For two"));
        click(cx, "swarm-stop");
        click(cx, "swarm-yes");
        done(cx, format!("stop {ID}/g2"));
        assert!(!there(cx, "swarm-close"));
        click(cx, "swarm-tab-all");
        click(cx, "swarm-stop");
        click(cx, "swarm-yes");
        done(cx, format!("stop {ID}"));
        assert_eq!(written("done").lines().count(), 4);
    }

    /// Agents that could not be opened and a group that came to nothing are told of in the
    /// overview, and the other group goes on.
    #[gpui::test]
    fn a_group_that_fails_leaves_the_other_at_it(cx: &mut gpui::TestAppContext) {
        if !at_home("a_group_that_fails_leaves_the_other_at_it") {
            return;
        }
        splitting(Some(30));
        split_agents();
        std::fs::copy(home("agents"), home("ls")).unwrap();
        let broken = [
            ("claude", "failed"),
            ("codex", "failed"),
            ("组长", "waiting"),
        ];
        let short = [
            ("claude", "failed"),
            ("codex", "thinking"),
            ("组长", "waiting"),
        ];
        let groups = [
            part("g1", "discussing", 1, &short, json!({})),
            part("g2", "ended", 0, &broken, json!({"end_reason": "failed"})),
        ];
        splits("groups", &groups, Value::Null, json!({}));
        let (root, cx) = open(cx);
        table(cx);
        until(cx, "an overview", |cx| there(cx, "swarm-group-g2"));
        assert!(there(cx, "swarm-lacks-g1") && there(cx, "swarm-failed-g2"));
        let says = |root: &Entity<PaddockWindow>, cx: &VisualTestContext, at: usize| {
            root.read_with(cx, |root, _| {
                let group = &root.swarm(ID).unwrap().groups()[at];
                (group.says().0, group.lacks())
            })
        };
        assert_eq!(
            says(&root, cx, 0),
            ("codex is thinking".into(), Some("claude failed".into()))
        );
        assert_eq!(says(&root, cx, 1), ("Did not finish".into(), None));
        until(cx, "read once", |_| {
            written("asked").contains(&format!("show {ID}/g1 --after 0"))
        });
        settle(cx, 1);
        // The other goes on, and what it says still comes.
        let groups = [
            part("g1", "reviewing", 3, &short, json!({})),
            groups[1].clone(),
        ];
        splits("groups", &groups, Value::Null, json!({}));
        until(cx, "read on", |_| {
            written("asked").contains(&format!("show {ID}/g1 --after 1"))
        });
        click(cx, "swarm-group-g1");
        until(cx, "the rest", |cx| there(cx, "swarm-message-3"));
    }

    /// A ranch from before it could split has ten at the most, and is not asked how it would.
    #[gpui::test]
    fn an_older_ranch_has_ten_at_most(cx: &mut gpui::TestAppContext) {
        if !at_home("an_older_ranch_has_ten_at_most") {
            return;
        }
        runs("first_round", 0, json!({}));
        splitting(None);
        std::fs::copy(home("after-0"), home(&format!("show-{ID}-0"))).unwrap();
        let (root, cx) = open(cx);
        root.update_in(cx, |root, window, cx| root.new_swarm(window, cx));
        cx.run_until_parked();
        cx.simulate_input("Which pane?");
        until(cx, "its kinds", |_| written("asked").contains("kinds"));
        until(cx, "more of them", |cx| there(cx, "new-swarm-row-0-more"));
        for _ in 0..12 {
            click(cx, "new-swarm-row-0-more");
        }
        settle(cx, 2);
        assert!(!there(cx, "new-swarm-groups") && !written("asked").contains("plan"));
        click(cx, "new-swarm-start");
        until(cx, "started", |_| !written("started").is_empty());
        assert_eq!(handed("roster"), with_claudes(8));
    }

    /// Ranch able to split but not to say how: the reason shows, and it can be started.
    #[gpui::test]
    fn no_plan_stands_in_nobodys_way(cx: &mut gpui::TestAppContext) {
        if !at_home("no_plan_stands_in_nobodys_way") {
            return;
        }
        splitting(Some(30));
        split_agents();
        std::fs::remove_file(home("plan")).unwrap();
        let groups = ["g1", "g2"].map(|g| part(g, "first_round", 0, &TALKING, json!({})));
        splits("groups", &groups, Value::Null, json!({}));
        let (root, cx) = open(cx);
        root.update_in(cx, |root, window, cx| root.new_swarm(window, cx));
        cx.run_until_parked();
        cx.simulate_input("Which pane?");
        until(cx, "its kinds", |_| written("asked").contains("kinds"));
        until(cx, "more of them", |cx| there(cx, "new-swarm-row-0-more"));
        for _ in 0..8 {
            click(cx, "new-swarm-row-0-more");
        }
        until(cx, "why not", |cx| there(cx, "new-swarm-unplanned"));
        click(cx, "new-swarm-start");
        until(cx, "an overview", |cx| there(cx, "swarm-group-g2"));
    }

    /// [`SPLIT`]'s ranch once its head lead can ask (R97b): it writes down answers and follow-ups
    /// in `put`, or says no with what is in `no-answer` or `no-ask`.
    fn asking() {
        splitting(Some(30));
        split_agents();
        std::fs::copy(home("agents"), home("ls")).unwrap();
        let more = r#"answer | ask)
    printf '%s|' "$@" >> "$HOME/put"
    if [ -f "$HOME/no-$1" ]; then cat "$HOME/no-$1"; exit 4; fi
    cat "$HOME/show-261231-1-0" ;;
tell | stop | close)"#;
        let script = SPLIT.replace("tell | stop | close)", more);
        assert!(script.contains("no-$1"));
        std::fs::write(home("ranch"), script).unwrap();
    }

    const SAT: [(&str, &str); 3] = [("g1", "waiting"), ("g2", "waiting"), ("总组长", "waiting")];

    /// A question of the head lead's as ranch tells of it: to the user without `to`.
    fn question(n: usize, to: Option<&str>, state: &str) -> Value {
        json!({"n": n, "text": format!("Which of them, {n}?"), "to": to, "state": state,
            "asked_at": now(), "expires_at": now() + 250.0, "answer": null, "answered_by": null,
            "answered_at": null})
    }

    /// [`ID`]'s swarm with its groups done and its leads at it in `phase`, as `questions` stand and
    /// changed by `with`.
    fn meets(phase: &str, questions: &[Value], with: Value) {
        let said = json!({"conclusion": "By pane.", "end_reason": "done"});
        let groups = ["g1", "g2"].map(|g| part(g, "ended", 2, &OVER, said.clone()));
        meets_with(&groups, phase, questions, with);
    }

    fn meets_with(groups: &[Value], phase: &str, questions: &[Value], with: Value) {
        let over = phase == "ended";
        let mut own = json!({"minutes": 15, "turns": 3});
        for key in ["end_reason", "conclusion", "round", "rounds"] {
            if let Some(value) = with.get(key) {
                own[key] = value.clone();
            }
        }
        let meeting = part("top", phase, 4, &SAT, own);
        let mut whole = json!({"head": meeting["members"][2], "questions": questions,
            "waiting_for": null});
        if questions.iter().any(|one| one["state"] == "waiting") {
            whole["waiting_for"] = json!("question");
        }
        let whole = and(whole, with);
        splits(
            if over { "ended" } else { "meeting" },
            groups,
            meeting,
            whole,
        );
    }

    /// Whom the head lead's questions have waited for, and what the tab's dot says of it.
    fn how(root: &Entity<PaddockWindow>, cx: &VisualTestContext) -> (String, Tone, Tone) {
        root.read_with(cx, |root, _| {
            let swarm = root.swarm(ID).unwrap();
            let (words, tone) = swarm.summary();
            (words, tone, swarm.worst())
        })
    }

    /// The head lead's question to the user: it rings once, the bell leads to it, half an answer is
    /// still there after every read, and it is gone once it was answered.
    #[gpui::test]
    fn a_question_to_the_user_is_answered_where_it_is_asked(cx: &mut gpui::TestAppContext) {
        if !at_home("a_question_to_the_user_is_answered_where_it_is_asked") {
            return;
        }
        asking();
        let asks = question(1, None, "waiting");
        meets(
            "discussing",
            std::slice::from_ref(&asks),
            json!({"task": "P9-1"}),
        );
        let (root, cx) = open(cx);
        until(cx, "a notice", |cx| !ringing(&root, cx).is_empty());
        let items = ringing(&root, cx);
        assert_eq!(items.len(), 1);
        assert!(items[0].needs() && items[0].note.contains("Which of them, 1?"));
        let yellow = ("Has a question for you".into(), Tone::Wait, Tone::Wait);
        assert_eq!(how(&root, cx), yellow);
        // On its task's card too.
        let card = root.read_with(cx, |root, _| root.talks()[0].clone());
        assert_eq!((card.words, card.tone), (yellow.0, Tone::Wait));

        cx.simulate_keystrokes("cmd-shift-a enter");
        until(cx, "the question", |cx| there(cx, "swarm-answer-1"));
        settle(cx, 2);
        assert!(ringing(&root, cx).is_empty());
        let read: Vec<String> = serde_json::from_str(&written(READ_SWARMS)).unwrap();
        assert!(
            read.len() == 1 && !read.contains(&ID.to_owned()),
            "{read:?}"
        );

        // Typed at once it is the answer, not a word to the leads, whatever is read meanwhile.
        cx.simulate_input("ac");
        cx.simulate_keystrokes("left");
        let before = times(&written("asked"), "show ");
        settle(cx, 3);
        assert!(times(&written("asked"), "show ") > before);
        cx.simulate_input("b");
        assert_eq!(typed(&root, cx), "");
        // On the leads' own page it is the same one, and the keyboard stays in it.
        click(cx, "swarm-tab-top");
        until(cx, "the leads", |cx| there(cx, "swarm-seat-g1"));
        // The input method's own Enter sends nothing.
        let input = view(&root, cx).read_with(cx, |view, cx| view.answer(1, cx).unwrap());
        cx.update(|window, cx| {
            input.update(cx, |input, cx| {
                let end = input.text().len();
                input.put(end..end, "", cx);
                gpui::EntityInputHandler::replace_and_mark_text_in_range(
                    input, None, "ni", None, window, cx,
                )
            })
        });
        cx.simulate_keystrokes("enter");
        settle(cx, 1);
        assert_eq!(written("put"), "");
        cx.update(|window, cx| {
            input.update(cx, |input, cx| {
                gpui::EntityInputHandler::replace_text_in_range(input, None, "你", window, cx)
            })
        });
        cx.simulate_keystrokes("enter");
        until(cx, "answered", |_| !written("put").is_empty());
        assert_eq!(written("put"), format!("answer|{ID}|1|abc你|"));
        assert_eq!(written("done"), "", "nothing was said on the board");
        let answered = and(asks, json!({"state": "answered", "answered_by": "用户"}));
        meets("discussing", &[answered], json!({}));
        until(cx, "put away", |cx| !there(cx, "swarm-ask-1"));
        settle(cx, 2);
        assert!(ringing(&root, cx).is_empty() && !there(cx, "swarm-ask-1"));
        assert_eq!(how(&root, cx).1, Tone::Work);

        // What is typed after it is for nobody until a box is chosen; that is for the board.
        cx.simulate_input("lost");
        cx.simulate_keystrokes("enter");
        settle(cx, 1);
        assert_eq!(written("done"), "");
        // A second rings again, and not answered in time it stops by itself.
        cx.simulate_keystrokes("cmd-w");
        meets("discussing", &[question(2, None, "waiting")], json!({}));
        until(cx, "another", |cx| ringing(&root, cx).len() == 1);
        meets("discussing", &[question(2, None, "expired")], json!({}));
        until(cx, "too late", |cx| ringing(&root, cx).is_empty());
    }

    /// A question to the controller does not ring, and the user can answer it all the same, too late
    /// too: until the head lead writes the final version. What ranch does not take stays typed.
    #[gpui::test]
    fn a_question_to_the_controller_takes_the_users_answer_too(cx: &mut gpui::TestAppContext) {
        if !at_home("a_question_to_the_controller_takes_the_users_answer_too") {
            return;
        }
        asking();
        let to = Some("demo/main");
        let first = question(1, to, "expired");
        meets(
            "discussing",
            &[first.clone(), question(2, to, "waiting")],
            json!({}),
        );
        let (root, cx) = open(cx);
        table(cx);
        until(cx, "both", |cx| {
            there(cx, "swarm-ask-1") && there(cx, "swarm-ask-2")
        });
        let tops = ["swarm-ask-1", "swarm-ask-2"].map(|one| cx.debug_bounds(one).unwrap().top());
        assert!(tops[1] < tops[0], "the one that waits is first");
        assert_eq!(
            how(&root, cx),
            ("Waiting for demo/main".into(), Tone::Work, Tone::Plain)
        );
        assert!(ringing(&root, cx).is_empty());

        // The two boxes, and the board's, do not mix.
        click(cx, "swarm-answer-1");
        cx.simulate_input("Late");
        click(cx, "swarm-input");
        cx.simulate_input("For all");
        let no = json!({"ok": false, "error": "denied", "message": "已经答过了"});
        write("no-answer", &no);
        click(cx, "swarm-answer-send-1");
        until(cx, "refused", |cx| there(cx, "swarm-answer-refused-1"));
        assert_eq!(written("put"), format!("answer|{ID}|1|Late|"));
        settle(cx, 2);
        let answer = |n: usize, cx: &VisualTestContext| {
            let input = view(&root, cx).read_with(cx, |view, cx| view.answer(n, cx));
            input.map(|input| input.read_with(cx, |input, _| input.text().to_owned()))
        };
        assert!(there(cx, "swarm-answer-refused-1"));
        assert_eq!(
            (answer(1, cx), answer(2, cx)),
            (Some("Late".into()), Some(String::new()))
        );
        assert_eq!(typed(&root, cx), "For all");

        // Writing the final, it takes none; what is typed still is not lost.
        meets("revising", &[first, question(2, to, "expired")], json!({}));
        until(cx, "put away", |cx| !there(cx, "swarm-ask-2"));
        assert!(there(cx, "swarm-answer-clear-1") && !there(cx, "swarm-answer-send-1"));
        assert_eq!(answer(1, cx), Some("Late".into()));
        click(cx, "swarm-answer-clear-1");
        assert!(!there(cx, "swarm-ask-1"));
        assert!(ringing(&root, cx).is_empty());
    }

    /// A group the head lead sent back: the overview says whom the leads wait for, and what the group
    /// came to before stands when it comes to nothing now.
    #[gpui::test]
    fn a_group_sent_back_keeps_what_it_came_to(cx: &mut gpui::TestAppContext) {
        if !at_home("a_group_sent_back_keeps_what_it_came_to") {
            return;
        }
        asking();
        let said = json!({"conclusion": "By pane.", "end_reason": "done"});
        let one = part("g1", "ended", 2, &OVER, said);
        let again = and(rounds(&[DONE, (None, None)]), json!({"end_reason": "done"}));
        let two = part("g2", "discussing", 4, &TALKING, again);
        let waits = json!({"waiting_for": "g2"});
        meets_with(&[one.clone(), two], "discussing", &[], waits);
        let (root, cx) = open(cx);
        table(cx);
        until(cx, "an overview", |cx| there(cx, "swarm-group-g2"));
        assert_eq!(how(&root, cx).0, "Group 2 is talking again");
        root.read_with(cx, |root, _| {
            let swarm = root.swarm(ID).unwrap();
            let [_, two] = swarm.groups() else { panic!() };
            let top = swarm.meeting.as_ref().unwrap();
            assert_eq!(swarm.stage_of(top), "Waiting for\nGroup 2");
            assert_eq!(swarm.stage_of(two), "Discussion");
            assert_eq!(swarm.says_of(two), ("codex is thinking".into(), Tone::Work));
        });
        click(cx, "swarm-tab-g2");
        until(cx, "its board", |cx| there(cx, "swarm-round-1"));
        assert!(there(cx, "swarm-stop") && there(cx, "swarm-input"));

        let nothing = rounds(&[DONE, (Some("timeout"), None)]);
        let nothing = and(nothing, json!({"end_reason": "done"}));
        let two = part("g2", "ended", 4, &OVER, nothing);
        meets_with(&[one, two], "discussing", &[], json!({}));
        until(cx, "what it came to", |cx| there(cx, "swarm-before"));
        let reads = view(&root, cx).read_with(cx, |view, cx| {
            view.part_page("g2").unwrap().read(cx).reads().to_owned()
        });
        assert_eq!(reads, "By pane.");
        assert!(
            !there(cx, "swarm-input"),
            "no follow-up is asked of a group"
        );
        click(cx, "swarm-tab-all");
        until(cx, "the overview", |cx| there(cx, "swarm-says-g2"));
        assert!(!there(cx, "swarm-failed-g2"));
        assert_eq!(
            how(&root, cx),
            ("The leads are meeting".into(), Tone::Work, Tone::Plain)
        );
    }

    /// A follow-up of the whole goes from the overview to the leads, and what it comes to rings once
    /// more; neither a group's page nor the leads' asks one.
    #[gpui::test]
    fn a_follow_up_of_the_whole_rings_once_more(cx: &mut gpui::TestAppContext) {
        if !at_home("a_follow_up_of_the_whole_rings_once_more") {
            return;
        }
        asking();
        let old = question(1, None, "expired");
        let done = and(rounds(&[DONE]), json!({"end_reason": "done"}));
        // One whose leads never met takes none.
        let said = json!({"conclusion": "By pane.", "end_reason": "done"});
        let groups = [
            part("g1", "ended", 2, &OVER, said),
            part("g2", "ended", 0, &OVER, json!({"end_reason": "failed"})),
        ];
        let alone = and(done.clone(), json!({"questions": [], "head": null}));
        splits("ended", &groups, Value::Null, alone);
        let (root, cx) = open(cx);
        table(cx);
        until(cx, "over", |cx| there(cx, "swarm-end"));
        settle(cx, 1);
        assert!(!there(cx, "swarm-input"));

        meets("ended", std::slice::from_ref(&old), done);
        until(cx, "a box", |cx| there(cx, "swarm-input"));
        assert!(!there(cx, "swarm-ask-1"), "too late for an answer");
        for part in ["swarm-tab-g1", "swarm-tab-top"] {
            click(cx, part);
            until(cx, "its page", |cx| there(cx, "swarm-paper"));
            assert!(!there(cx, "swarm-input"), "{part}");
        }
        click(cx, "swarm-tab-all");
        click(cx, "swarm-input");
        cx.simulate_input("And by name?");
        meets("discussing", &[old], rounds(&[DONE, (None, None)]));
        cx.simulate_keystrokes("enter");
        until(cx, "asked", |_| !written("put").is_empty());
        assert_eq!(written("put"), format!("ask|{ID}|And by name?|"));
        until(cx, "the tables", |cx| there(cx, "swarm-group-top"));
        // What was not answered the last time can be now.
        assert!(there(cx, "swarm-ask-1") && there(cx, "swarm-page-paper"));
        assert!(ringing(&root, cx).is_empty());

        cx.simulate_keystrokes("cmd-w");
        cx.run_until_parked();
        let new = rounds(&[DONE, (Some("done"), Some("By name."))]);
        meets("ended", &[], and(new, json!({"end_reason": "done"})));
        until(cx, "a notice", |cx| !ringing(&root, cx).is_empty());
        assert_eq!(ringing(&root, cx)[0].note, "New conclusion ready");
        cx.simulate_keystrokes("cmd-shift-a enter");
        until(cx, "both", |cx| {
            there(cx, "swarm-sheet-0") && there(cx, "swarm-sheet-1")
        });
        assert!(ringing(&root, cx).is_empty());
    }

    /// The controller who suggested one goes with it where ranch takes its name and there is a head
    /// lead to ask; an older ranch and a swarm at one table are asked what they always were.
    #[gpui::test]
    fn who_suggested_it_is_named_only_to_a_ranch_that_asks(cx: &mut gpui::TestAppContext) {
        if !at_home("who_suggested_it_is_named_only_to_a_ranch_that_asks") {
            return;
        }
        suggesting(cx);
        let listed = written("ls");
        splitting(Some(30));
        runs("discussing", 1, json!({}));
        std::fs::copy(home("after-0"), home(&format!("show-{ID}-0"))).unwrap();
        let (kinds, repo) = (handed("kinds"), home("repo").display().to_string());
        for (advisor, count, named) in [
            (false, 11, ""),
            (true, 9, ""),
            (true, 11, " --advisor demo/main"),
        ] {
            let kinds = match advisor {
                true => and(kinds.clone(), json!({"advisor": true})),
                false => kinds.clone(),
            };
            write("kinds", &kinds);
            std::fs::write(home("ls"), &listed).unwrap();
            let _ = std::fs::remove_file(home("started"));
            let (root, vcx) = suggesting(cx);
            let members = json!([{"kind": "claude", "count": count}]);
            suggest(&root, json!({"members": members, "leader": null}), vcx);
            let before = times(&written("asked"), "kinds");
            from_bell(&root, vcx);
            until(vcx, "its kinds", |_| {
                times(&written("asked"), "kinds") > before
            });
            settle(vcx, 2);
            click(vcx, "new-swarm-start");
            until(vcx, "started", |_| !written("started").is_empty());
            let end = format!("--cwd {repo} --turns 3 --minutes 15 --task P9-1{named}\n");
            assert_eq!(written("started"), end, "{advisor} {count}");
        }

        // One the user starts names nobody.
        std::fs::remove_file(home("started")).unwrap();
        let (root, cx) = suggesting(cx);
        let before = times(&written("asked"), "kinds");
        root.update_in(cx, |root, window, cx| root.new_swarm(window, cx));
        cx.run_until_parked();
        cx.simulate_input("Which pane?");
        until(cx, "its kinds", |_| {
            times(&written("asked"), "kinds") > before
        });
        until(cx, "more of them", |cx| there(cx, "new-swarm-row-0-more"));
        for _ in 0..8 {
            click(cx, "new-swarm-row-0-more");
        }
        click(cx, "new-swarm-start");
        until(cx, "started", |_| !written("started").is_empty());
        assert!(!written("started").contains("--advisor"));
    }

    /// A ranch that says in `kinds` what it can do for those who write a task together; whatever
    /// else it is asked to do for one is written down.
    fn builds(said: &str) {
        let script = format!(
            r#"#!/bin/sh
case "$2" in
kinds) echo '{{"ok":true,{said}"min":2,"max":10,"kinds":[{{"kind":"claude","efforts":["low","high"]}}]}}' ;;
ls) echo '{{"ok":true,"swarms":[]}}' ;;
*) echo "$*" >> "$HOME/others" ;;
esac
"#
        );
        std::fs::write(home("ranch"), script).unwrap();
    }

    const BUILDS: &str = r#""build":{"agents_max":10,"agents":4,"minutes":60},"#;
    /// What ranch said while a task had to be split before (R92).
    const BUILT: &str = r#""build_max":10,"#;

    /// A task file, no line's end after its last; `doer` is its line for who does it.
    fn for_swarm(doer: &str, more: &str) -> String {
        format!("# 任务：Split\n\n依据：样例\n{doer}\n## 要做的\n- 样例\n{more}\n## 不做\n- 无")
    }

    /// How a task was split in its file before.
    const WAS_SPLIT: &str = "\n## 拆法\n因为。\n\n```json\n{\"minutes\": 60, \"parts\": [\n  \
        {\"title\": \"One\",   \"kind\": \"claude\", \"files\": [\"a.rs\"]}]}\n```\n";

    /// The draft P9-6 of `repo` saying `text`, its dialog opened from `card`.
    fn open_task(
        root: &Entity<PaddockWindow>,
        repo: &std::path::Path,
        text: &str,
        card: &'static str,
        cx: &mut VisualTestContext,
    ) -> PathBuf {
        let file = repo.join("docs/任务/P9-6-a.md");
        std::fs::write(&file, text).unwrap();
        root.update(cx, |root, cx| {
            root.kanban.update(cx, |board, _| board.read_again())
        });
        reopen(card, cx);
        file
    }

    fn reopen(card: &'static str, cx: &mut VisualTestContext) {
        until(cx, "a card", |cx| there(cx, card));
        if card.starts_with("kanban-card") {
            over_card(card, cx);
            click(cx, "kanban-edit");
        } else {
            click(cx, card);
        }
        until(cx, "a dialog", |cx| there(cx, "task-write"));
    }

    /// Saved, the dialog gone.
    fn save_task(root: &Entity<PaddockWindow>, cx: &mut VisualTestContext) {
        cx.simulate_keystrokes("cmd-enter");
        until(cx, "saved", |cx| {
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            popup(root, cx).is_none() && !there(cx, "task-write")
        });
    }

    /// Swarm chosen, once ranch has said that it can be.
    fn choose_swarm(cx: &mut VisualTestContext) {
        until(cx, "Swarm chosen", |cx| {
            click(cx, "task-doer-3");
            there(cx, "task-swarm-note")
        });
    }

    const TASK_CARD: &str = "kanban-card-P9-6-a.md";
    const SWARM_LINE: &str = "kanban-build-P9-6-a.md";

    #[gpui::test]
    fn a_task_for_a_swarm_is_one_line_more(cx: &mut gpui::TestAppContext) {
        if !at_home("a_task_for_a_swarm_is_one_line_more") {
            return;
        }
        let repo = tasks("repo");
        builds(BUILDS);
        let (root, cx) = open(cx);
        board(&root, &repo, cx);
        let text = for_swarm("", "");
        let file = open_task(&root, &repo, &text, TASK_CARD, cx);
        assert!(!there(cx, "task-swarm-note") && !there(cx, SWARM_LINE));
        choose_swarm(cx);
        save_task(&root, cx);
        let now = std::fs::read_to_string(&file).unwrap();
        assert_eq!(now, for_swarm("执行：swarm\n", ""));

        // Its card says so, and opens it as it is.
        reopen(SWARM_LINE, cx);
        assert!(there(cx, "task-swarm-note"));
        save_task(&root, cx);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), now);
        assert_eq!(written("others"), "");
    }

    #[gpui::test]
    fn how_a_task_was_split_before_stays_in_it(cx: &mut gpui::TestAppContext) {
        if !at_home("how_a_task_was_split_before_stays_in_it") {
            return;
        }
        let repo = tasks("repo");
        builds(BUILDS);
        let (root, cx) = open(cx);
        board(&root, &repo, cx);
        let text = for_swarm("执行：swarm\n", WAS_SPLIT);
        let file = open_task(&root, &repo, &text, SWARM_LINE, cx);
        click(cx, "task-doer-2");
        assert!(!there(cx, "task-swarm-note"));
        save_task(&root, cx);
        let read = || std::fs::read_to_string(&file).unwrap();
        assert_eq!(read(), for_swarm("执行：派出\n", WAS_SPLIT));
        until(cx, "another card", |cx| !there(cx, SWARM_LINE));
        reopen(TASK_CARD, cx);
        choose_swarm(cx);
        save_task(&root, cx);
        assert_eq!(read(), text);
        assert_eq!(written("others"), "");
    }

    #[gpui::test]
    fn a_ranch_that_cannot_build_leaves_swarm_as_it_is(cx: &mut gpui::TestAppContext) {
        if !at_home("a_ranch_that_cannot_build_leaves_swarm_as_it_is") {
            return;
        }
        let repo = tasks("repo");
        builds(BUILT);
        let (root, cx) = open(cx);
        board(&root, &repo, cx);
        // Nothing can be made one.
        reopen("kanban-card-P9-1-a.md", cx);
        settle(cx, 2);
        click(cx, "task-doer-3");
        assert!(!there(cx, "task-swarm-note"));
        cx.simulate_keystrokes("escape");
        until(cx, "closed", |cx| {
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            popup(&root, cx).is_none() && !there(cx, "task-write")
        });

        // What is one shows so, and stays one when something else changes, or is put back.
        let text = for_swarm("执行：swarm\n", WAS_SPLIT);
        let file = open_task(&root, &repo, &text, SWARM_LINE, cx);
        settle(cx, 2);
        assert!(there(cx, "task-swarm-note"));
        click(cx, "task-doer-1");
        assert!(!there(cx, "task-swarm-note"));
        click(cx, "task-doer-3");
        assert!(there(cx, "task-swarm-note"));
        root.update(cx, |root, cx| {
            let dialog = root.new_task.clone().unwrap();
            dialog.update(cx, |dialog, cx| dialog.retitle("Another", cx));
        });
        save_task(&root, cx);
        let now = std::fs::read_to_string(&file).unwrap();
        assert_eq!(now, text.replace("任务：Split", "任务：Another"));
    }

    /// A ranch with one that writes, which writes all it is told down in `did`, and takes an
    /// answer only to the ask whose number is in `n`.
    const WRITER: &str = r#"#!/bin/sh
shift
case "$1" in
ls) cat "$HOME/swarms" ;;
show) cat "$HOME/after-0" ;;
kinds)
    echo asked >> "$HOME/kinds-asked"
    if [ -f "$HOME/no-kinds" ]; then cat "$HOME/no-kinds"; exit 1; fi
    cat "$HOME/kinds"
    exit ;;
*) echo "$*" >> "$HOME/did" ;;
esac
case "$1" in
approve|reject)
    if [ "$3" != "$(cat "$HOME/n")" ]; then
        echo '{"ok":false,"error":"denied","message":"编号与当前请求不符，请重新查看"}'
        exit 4
    fi ;;
esac
case "$1" in ls|show) ;; *) echo '{"ok":true}' ;; esac
"#;

    /// [`ID`]'s swarm writes the task P9-4 with two writers and three parts, changed by `with`.
    fn writes(phase: &str, with: Value) {
        let part = |n: usize, member: &str, state: &str| {
            json!({"n": n, "title": format!("Part {n}"), "detail": "", "member": member,
                "after": [], "files_hint": [], "files": [], "added_at": null, "state": state,
                "problem": null, "waiting_for": [], "returns": 0,
                "branch": format!("p9-4.{n}"), "report": null})
        };
        let member = |id: &str, name: &str, state: &str, part: Option<usize>| {
            let role = if name == "leader" { "leader" } else { "member" };
            json!({"id": id, "role": role, "agent": format!("swarm/{ID}/{name}"), "instance": "i",
                "part": part, "state": state, "turns_left": null, "problem": null})
        };
        let mut swarm = json!({"mode": "build", "task": "P9-4", "branch": "p9-4",
            "cwd": home("repo-side"), "agents": 2, "agents_now": 2, "minutes": 60, "turns": null,
            "ask": null, "questions": [], "repo_changes": [],
            "parts": [part(1, "claude", "working"), part(2, "codex", "working"),
                part(3, "claude", "waiting")],
            "members": [member("组长", "leader", "waiting", None),
                member("claude", "claude", "thinking", Some(1)),
                member("codex", "codex", "thinking", Some(2))]});
        for (key, value) in with.as_object().into_iter().flatten() {
            swarm[key] = value.clone();
        }
        if let Some(n) = swarm["ask"]["n"].as_u64() {
            std::fs::write(home("n"), n.to_string()).unwrap();
        }
        runs(phase, 0, swarm);
    }

    fn plan(n: usize) -> Value {
        json!({"ask": {"n": n, "kind": "plan", "text": "先定怎么存。"}, "elapsed": 0,
            "agents_now": 0})
    }

    /// What the window had ranch do since this was asked last.
    fn did() -> Vec<String> {
        let did = written("did");
        let _ = std::fs::remove_file(home("did"));
        did.lines().map(str::to_owned).collect()
    }

    fn at_writer(name: &str) -> bool {
        let here = at_home(name);
        if here {
            std::fs::write(home("ranch"), WRITER).unwrap();
            std::fs::copy(home("agents"), home("ls")).unwrap();
        }
        here
    }

    #[gpui::test]
    fn a_plan_is_started_or_made_anew_never_another_than_was_seen(cx: &mut gpui::TestAppContext) {
        if !at_writer("a_plan_is_started_or_made_anew_never_another_than_was_seen") {
            return;
        }
        writes("planning", plan(1));
        let (_, cx) = open(cx);
        table(cx);
        assert!(there(cx, "swarm-plan-1") && there(cx, "swarm-part-3"));
        // The lead has made another by the time this one is started.
        std::fs::write(home("n"), "2").unwrap();
        click(cx, "swarm-start");
        until(cx, "refused", |cx| there(cx, "swarm-undecided"));
        assert_eq!(did(), [format!("approve {ID} 1")]);
        writes("planning", plan(2));
        until(cx, "the new plan", |cx| there(cx, "swarm-plan-2"));
        assert!(there(cx, "swarm-undecided"), "it says that it is another");
        settle(cx, 3);
        assert_eq!(did(), [""; 0], "nobody agreed to that one");

        // That one is not wanted, in a word.
        click(cx, "swarm-split");
        click(cx, "swarm-split-send");
        cx.simulate_input("Two are enough");
        click(cx, "swarm-split-send");
        until(cx, "sent back", |cx| !there(cx, "swarm-split-words"));
        assert_eq!(did(), [format!("reject {ID} 2 Two are enough")]);

        // The next is, with more time: that goes first.
        writes("planning", plan(3));
        until(cx, "the third plan", |cx| there(cx, "swarm-plan-3"));
        assert!(!there(cx, "swarm-undecided"));
        click(cx, "swarm-minutes-more");
        click(cx, "swarm-start");
        until(cx, "started", |_| written("did").contains("approve"));
        let limit = format!("limit {ID} --minutes 75");
        assert_eq!(did(), [limit, format!("approve {ID} 3")]);

        // For fewer agents than it needs it is made anew, and never started.
        writes("planning", plan(4));
        until(cx, "the fourth plan", |cx| there(cx, "swarm-plan-4"));
        click(cx, "swarm-agents-less");
        click(cx, "swarm-start");
        until(cx, "fewer", |_| !written("did").is_empty());
        settle(cx, 2);
        assert_eq!(did(), [format!("limit {ID} --agents 1")]);
    }

    /// A ranch that has these kinds to write.
    fn writers_offered() {
        let kind = |kind: &str| json!({"kind": kind, "efforts": null});
        let kinds = ["claude", "codex", "agy", "pi"].map(kind);
        write(
            "kinds",
            &json!({"ok": true, "min": 2, "max": 10, "build": {}, "kinds": kinds}),
        );
    }

    /// Another kind for what `of` names.
    fn change(cx: &mut VisualTestContext, of: &'static str, to: &'static str) {
        click(cx, of);
        until(cx, "the kinds", |cx| there(cx, to));
        click(cx, to);
        assert!(!there(cx, "swarm-pick-menu"));
    }

    #[gpui::test]
    fn who_writes_is_changed_by_the_names_in_one_answer(cx: &mut gpui::TestAppContext) {
        if !at_writer("who_writes_is_changed_by_the_names_in_one_answer") {
            return;
        }
        writes("planning", plan(1));
        let failed = json!({"ok": false, "error": "io", "message": "busy"});
        write("no-kinds", &failed);
        let (_, cx) = open(cx);
        table(cx);
        assert_eq!(written("kinds-asked"), "", "not before it is needed");

        // Ranch cannot say who there is: the plan can be started all the same.
        click(cx, "swarm-writer-claude");
        until(cx, "why not", |cx| there(cx, "swarm-pick-failed"));
        cx.simulate_keystrokes("escape");
        assert!(!there(cx, "swarm-pick-menu") && there(cx, "swarm-start"));

        // All claude writes, then one of them alone, which goes before that.
        std::fs::remove_file(home("no-kinds")).unwrap();
        writers_offered();
        change(cx, "swarm-writer-claude", "swarm-pick-pi");
        change(cx, "swarm-by-3", "swarm-pick-agy");
        assert!(!there(cx, "swarm-part-more"), "its row stays as it was");
        assert!(there(cx, "swarm-picked-claude") && there(cx, "swarm-picked-3"));
        assert!(!there(cx, "swarm-start") && !there(cx, "swarm-split"));
        // What it was is no change.
        change(cx, "swarm-by-2", "swarm-pick-agy");
        assert!(there(cx, "swarm-picked-2"));
        change(cx, "swarm-by-2", "swarm-pick-codex");
        assert!(!there(cx, "swarm-picked-2"));
        assert_eq!(
            written("kinds-asked").lines().count(),
            2,
            "once it answered"
        );
        assert_eq!(did(), [""; 0], "nothing goes by itself");

        // Not taken, they are all still there.
        std::fs::write(home("n"), "7").unwrap();
        click(cx, "swarm-split-words");
        cx.simulate_input("Tests too");
        click(cx, "swarm-picks-send");
        until(cx, "refused", |cx| there(cx, "swarm-undecided"));
        assert!(there(cx, "swarm-picked-claude") && there(cx, "swarm-picked-3"));
        std::fs::write(home("n"), "1").unwrap();
        let _ = did();
        click(cx, "swarm-picks-send");
        until(cx, "sent", |cx| !there(cx, "swarm-picks-send"));
        let words = "换写的人：claude 换成 pi 这一家，手上的第 1 件一起换；\
            第 3 件原来是 claude 写，换成 agy 这一家。\
            只换一件的，交给场上已有的同一家还是新开一个，由组长定。其余不变。Tests too";
        assert_eq!(did(), [format!("reject {ID} 1 {words}")]);
    }

    #[gpui::test]
    fn who_was_picked_for_one_plan_is_not_for_the_next(cx: &mut gpui::TestAppContext) {
        if !at_writer("who_was_picked_for_one_plan_is_not_for_the_next") {
            return;
        }
        writes("planning", plan(1));
        writers_offered();
        let (_, cx) = open(cx);
        table(cx);
        change(cx, "swarm-by-3", "swarm-pick-agy");
        click(cx, "swarm-split-words");
        cx.simulate_input("Tests too");
        assert!(there(cx, "swarm-picked-3") && !there(cx, "swarm-start"));
        click(cx, "swarm-by-2");
        writes("planning", plan(2));
        until(cx, "the new plan", |cx| there(cx, "swarm-plan-2"));
        assert!(!there(cx, "swarm-picked-3") && !there(cx, "swarm-pick-menu"));
        assert!(there(cx, "swarm-start") && there(cx, "swarm-split"));
        settle(cx, 2);
        assert_eq!(did(), [""; 0]);

        // Undone, and what was said with them.
        change(cx, "swarm-writer-codex", "swarm-pick-pi");
        click(cx, "swarm-picks-undo");
        assert!(there(cx, "swarm-start") && !there(cx, "swarm-picked-codex"));
        click(cx, "swarm-split");
        click(cx, "swarm-split-send");
        settle(cx, 1);
        assert_eq!(did(), [""; 0], "nothing is left to send");
        click(cx, "swarm-split-cancel");

        // Started by somebody else, there is nobody to pick any more.
        change(cx, "swarm-by-3", "swarm-pick-agy");
        writes("building", json!({}));
        until(cx, "started", |cx| !there(cx, "swarm-plan-2"));
        assert!(!there(cx, "swarm-writer-codex") && !there(cx, "swarm-by-3"));
        assert!(!there(cx, "swarm-picks-send"));
    }

    #[gpui::test]
    fn limits_change_when_asked_for_and_at_any_time(cx: &mut gpui::TestAppContext) {
        if !at_writer("limits_change_when_asked_for_and_at_any_time") {
            return;
        }
        let more = |n: usize| {
            json!({"ask": {"n": n, "kind": "limit", "text": "又多一件。", "agents": 3,
                "minutes": 60}})
        };
        writes("building", more(4));
        let (_, cx) = open(cx);
        table(cx);
        assert!(there(cx, "swarm-plan-4") && !there(cx, "swarm-start"));
        click(cx, "swarm-stay");
        until(cx, "refused", |_| !written("did").is_empty());
        assert_eq!(did(), [format!("reject {ID} 4 {}", swarm_build::STAY)]);
        writes("building", more(5));
        until(cx, "another", |cx| there(cx, "swarm-plan-5"));
        click(cx, "swarm-allow");
        until(cx, "allowed", |_| !written("did").is_empty());
        assert_eq!(did(), [format!("approve {ID} 5")]);

        // Nobody asks: as the user likes. Left without `Done`, nothing was set.
        writes("building", json!({}));
        until(cx, "no ask", |cx| !there(cx, "swarm-plan-5"));
        click(cx, "swarm-limits");
        click(cx, "swarm-agents-more");
        click(cx, "swarm-limits");
        assert!(!there(cx, "swarm-limits-panel"));
        click(cx, "swarm-limits");
        click(cx, "swarm-minutes-more");
        click(cx, "swarm-minutes-more");
        click(cx, "swarm-limits-done");
        until(cx, "set", |cx| !there(cx, "swarm-limits-panel"));
        assert_eq!(did(), [format!("limit {ID} --minutes 90")]);

        // One agent ended, asked about once more.
        click(cx, "swarm-part-2");
        click(cx, "swarm-one-stop");
        assert_eq!(did(), [""; 0]);
        click(cx, "swarm-one-yes");
        until(cx, "stopped", |_| !written("did").is_empty());
        assert_eq!(did(), [format!("stop {ID}/codex")]);
    }

    #[gpui::test]
    fn one_that_writes_rings_for_three_things_and_once_for_each(cx: &mut gpui::TestAppContext) {
        if !at_writer("one_that_writes_rings_for_three_things_and_once_for_each") {
            return;
        }
        let question = json!([{"n": 1, "to": "demo/main", "text": "合用吗？", "asked_at": 1.0,
            "expires_at": null, "state": "waiting", "answer": null, "answered_by": null}]);
        let says = |root: &Entity<PaddockWindow>, cx: &VisualTestContext| {
            let rings = ringing(root, cx).into_iter();
            rings.map(|item| item.note).collect::<Vec<_>>()
        };
        writes("planning", json!({"elapsed": 0}));
        let (root, cx) = open(cx);
        cx.deactivate_window();
        cx.update(|window, _| window.activate_window());
        until(cx, "a row", |cx| there(cx, "swarm-row-261231-1"));
        settle(cx, 3);
        assert_eq!(says(&root, cx), [""; 0]);

        // The plan, until it was seen; each ask is one of its own.
        writes("planning", plan(1));
        until(cx, "a ring", |cx| says(&root, cx).len() == 1);
        assert!(says(&root, cx)[0].contains("先定怎么存。"));
        table(cx);
        until(cx, "seen", |cx| says(&root, cx).is_empty());
        cx.simulate_keystrokes("cmd-w");
        settle(cx, 3);
        assert_eq!(says(&root, cx), [""; 0], "once");
        writes("planning", plan(2));
        until(cx, "a ring", |cx| says(&root, cx).len() == 1);

        // Nothing on its way rings, nor what its lead asks the controller, nor one stopped by an
        // error.
        let failed = json!({"ok": true, "name": format!("swarm/{ID}/codex"), "instance": "i",
            "kind": "codex", "state": "idle", "state_started": 100.0,
            "failure": {"category": "server"}, "labels": {"swarm": ID}});
        write(&format!("status-swarm_{ID}_codex"), &failed);
        for phase in ["building", "finishing", "building"] {
            writes(phase, json!({"questions": question}));
            settle(cx, 8);
            assert_eq!(says(&root, cx), [""; 0], "{phase}");
        }

        // An agent that waits for the user does, by itself.
        let mut waits = failed.clone();
        (waits["state"], waits["failure"]) = (json!("blocked"), Value::Null);
        write(&format!("status-swarm_{ID}_codex"), &waits);
        until(cx, "an agent", |cx| says(&root, cx).len() == 1);
        waits["state"] = json!("working");
        write(&format!("status-swarm_{ID}_codex"), &waits);
        until(cx, "at work", |cx| says(&root, cx).is_empty());

        // And its end, however it came.
        let over = json!({"end_reason": "timeout", "postman": "exited", "elapsed": 3600});
        writes("ended", over);
        until(cx, "the end", |cx| says(&root, cx).len() == 1);
        assert!(says(&root, cx)[0].starts_with("Ran out of time"));
        // Without a word of the lead: the report says what is in, the board is a click away.
        click(cx, "swarm-row-261231-1");
        until(cx, "a report", |cx| there(cx, "swarm-out"));
        until(cx, "seen", |cx| says(&root, cx).is_empty());
        assert!(there(cx, "swarm-unsaid") && !there(cx, "swarm-board"));
        assert!(
            there(cx, "swarm-part-1") && !there(cx, "swarm-send"),
            "no follow-up"
        );
        click(cx, "swarm-page-board");
        assert!(there(cx, "swarm-board"));
    }

    /// [`ID`]'s swarm wrote all it was to, or with `in_all` all but its last part, in the
    /// repository's worktree, begun by `by` and with `notice` of what became of telling it.
    fn wrote(by: &str, notice: Value, in_all: bool, with: Value) {
        writes("building", json!({}));
        let text = std::fs::read_to_string(home("after-0")).unwrap();
        let swarm: Value = serde_json::from_str(&text).unwrap();
        let mut parts = swarm["parts"].clone();
        for (i, part) in parts.as_array_mut().unwrap().iter_mut().enumerate() {
            part["state"] = json!(if i < 2 || in_all {
                "collected"
            } else {
                "stopped"
            });
        }
        let mut over = json!({"end_reason": "done", "postman": "exited", "opened_by": by,
            "notice": notice, "parts": parts, "cwd": home("side/deep")});
        for (key, value) in with.as_object().into_iter().flatten() {
            over[key] = value.clone();
        }
        let phase = over["phase"].as_str().unwrap_or("ended").to_owned();
        writes(&phase, over);
    }

    /// Its page, opened from its row: with the report, not the board.
    fn open_report(cx: &mut VisualTestContext) {
        until(cx, "a row", |cx| there(cx, "swarm-row-261231-1"));
        click(cx, "swarm-row-261231-1");
        until(cx, "a report", |cx| there(cx, "swarm-out"));
    }

    fn shows() -> usize {
        written("asked").matches("show").count()
    }

    #[gpui::test]
    fn one_that_wrote_says_who_goes_on_until_they_were_told(cx: &mut gpui::TestAppContext) {
        if !at_writer("one_that_wrote_says_who_goes_on_until_they_were_told") {
            return;
        }
        // How often it is read is written down too.
        let counts = WRITER.replacen("shift\n", "shift\necho \"$1\" >> \"$HOME/asked\"\n", 1);
        std::fs::write(home("ranch"), counts).unwrap();
        some_agents();
        let at = now();
        let notice = |state: &str| json!({"state": state, "at": null});
        let told = json!({"state": "sent", "at": at});
        wrote("demo/main", told.clone(), true, json!({}));
        let (root, cx) = open(cx);
        open_report(cx);
        until(cx, "a bar", |cx| there(cx, "swarm-end"));
        assert!(there(cx, "swarm-close") && there(cx, "swarm-send-to"));
        let goes_on = |rest: &str, cx: &VisualTestContext| {
            let words = stands(&root, cx);
            let began = words.starts_with("demo/main ") && words.contains(" Told at ");
            assert!(began && words.ends_with(rest), "{words}");
        };
        goes_on(".", cx);
        assert!(stands(&root, cx).starts_with("demo/main reviews it next. Told at "));

        // Each other way it can be, a word paddock does not know and none at all.
        let again = |cx: &mut VisualTestContext| {
            root.update_in(cx, |root, window, cx| root.read_again(ID, window, cx));
            settle(cx, 2);
        };
        let quit = "demo/main wasn’t told. It’s no longer running. Send this to another agent.";
        let opened = "demo/main opened this swarm.";
        for (notice, words) in [
            (
                notice("waiting"),
                "Waiting to tell demo/main. It’s busy. It reviews this next.",
            ),
            (
                notice("unconfirmed"),
                "demo/main may not have been told. ranch can’t tell if it arrived. Check its pane.",
            ),
            (notice("gone"), quit),
            (
                notice("lost"),
                "demo/main wasn’t told. Send this to it yourself.",
            ),
            (notice("carried"), opened),
            (Value::Null, opened),
        ] {
            wrote("demo/main", notice, true, json!({}));
            again(cx);
            until(cx, words, |cx| stands(&root, cx) == words);
        }
        wrote("用户", notice("none"), true, json!({}));
        again(cx);
        let nobody = "Nobody has been told. Send it to an agent to review.";
        until(cx, nobody, |cx| stands(&root, cx) == nobody);
        wrote("用户", Value::Null, true, json!({}));
        again(cx);
        until(cx, "the user", |cx| {
            stands(&root, cx) == "You opened this swarm."
        });

        // It waits, and is read on; told, the page says so and it is not read any more.
        wrote("demo/main", notice("waiting"), false, json!({}));
        again(cx);
        let waits = "Waiting to tell demo/main. It’s busy. It reviews this next. 1 part isn’t in.";
        until(cx, "waiting", |cx| stands(&root, cx) == waits);
        let before = shows();
        settle(cx, 5);
        assert!(shows() >= before + 3, "{} after {before}", shows());
        wrote("demo/main", told.clone(), false, json!({}));
        until(cx, "told", |cx| {
            stands(&root, cx).starts_with("demo/main takes it from here. Told at ")
        });
        goes_on(". 1 part isn’t in.", cx);
        settle(cx, 2);
        let before = shows();
        settle(cx, 9);
        assert_eq!(shows(), before);

        // Closed from somewhere else, it still comes to know; and closed it waits as before.
        let closed = json!({"phase": "closed"});
        wrote("demo/main", notice("waiting"), true, closed.clone());
        until(cx, "closed", |cx| !there(cx, "swarm-close"));
        assert!(stands(&root, cx).starts_with("Waiting to tell demo/main."));
        wrote("demo/main", told, true, closed);
        until(cx, "told", |cx| stands(&root, cx).contains(" Told at "));
        settle(cx, 2);
        let before = shows();
        settle(cx, 25);
        assert_eq!(shows(), before);
    }

    #[gpui::test]
    fn what_was_written_goes_to_who_opened_it_to_be_reviewed(cx: &mut gpui::TestAppContext) {
        if !at_writer("what_was_written_goes_to_who_opened_it_to_be_reviewed") {
            return;
        }
        some_agents();
        let sent = |state: &str| json!({"state": state, "at": 1000.0});
        let report = "## Done\n`$(touch oops)` \"it\"\n";
        let with = json!({"conclusion": report});
        // Not the controller of its repository, which is demo/main.
        wrote("other/main", sent("sent"), true, with.clone());
        let (root, cx) = open(cx);
        open_report(cx);
        until(cx, "over", |cx| there(cx, "swarm-send-to"));
        let message = |to: &str, report: &str, last: &str| {
            format!(
                "{to}|From swarm {ID}, task P9-4, on branch p9-4:\n\n{report}\n\nTo read all of \
                 it, run: ranch swarm show {ID}\n\n{last}|"
            )
        };
        let sends = |cx: &mut VisualTestContext, to: &str| {
            until(cx, "sent", |cx| {
                stands(&root, cx).starts_with(&format!("Sent to {to} "))
            });
            faded(cx);
            let words = written("sent");
            std::fs::remove_file(home("sent")).unwrap();
            words
        };
        click(cx, "swarm-send-to");
        until(cx, "picked", |cx| there(cx, "swarm-to-on-other/main"));
        settle(cx, 1);
        assert!(!there(cx, "swarm-to-on-demo/main"));
        click(cx, "swarm-send-go");
        let review = "Please review it as usual.";
        assert_eq!(
            sends(cx, "other/main"),
            message("other/main", report, review)
        );
        assert!(!home("oops").exists());

        // The controller of its repository reviews it too; to another it is only to be read,
        // unless there is a note.
        let shown = |cx: &VisualTestContext| {
            root.read_with(cx, |root, cx| {
                root.swarms.send.as_ref().unwrap().read(cx).shown(cx)
            })
        };
        for (to, row, last) in [
            ("demo/main", "swarm-to-demo/main", review),
            ("demo/dev", "swarm-to-demo/dev", READ),
        ] {
            click(cx, "swarm-send-to");
            until(cx, "found", |cx| shown(cx).1);
            click(cx, row);
            // Nothing but spaces is no note.
            cx.simulate_input("  ");
            assert_eq!(shown(cx).0, last, "{to}");
            click(cx, "swarm-send-go");
            assert_eq!(sends(cx, to), message(to, report, last));
        }
        click(cx, "swarm-send-to");
        until(cx, "picked", |cx| there(cx, "swarm-to-on-other/main"));
        cx.simulate_input("先看第 2 件");
        click(cx, "swarm-send-go");
        assert_eq!(
            sends(cx, "other/main"),
            message("other/main", report, "先看第 2 件")
        );

        // Who opened it is gone, and its lead wrote nothing: as the panel picks for any other.
        wrote("quit/main", sent("gone"), true, json!({}));
        root.update_in(cx, |root, window, cx| root.read_again(ID, window, cx));
        settle(cx, 2);
        click(cx, "swarm-send-to");
        until(cx, "picked", |cx| there(cx, "swarm-to-on-demo/main"));
        click(cx, "swarm-send-go");
        let none = "The lead wrote no report.";
        assert_eq!(sends(cx, "demo/main"), message("demo/main", none, review));
        click(cx, "swarm-send-to");
        until(cx, "found", |cx| shown(cx).1);
        click(cx, "swarm-to-other/main");
        assert_eq!(shown(cx).0, READ);
        click(cx, "swarm-send-go");
        assert_eq!(sends(cx, "other/main"), message("other/main", none, READ));

        // Sent before it is found whose controller that is, what is shown stays what went. Not
        // taken, it goes again by what is known then.
        let at_once = |cx: &mut VisualTestContext| {
            root.update_in(cx, |root, window, cx| {
                root.send_swarm(ID, window, cx);
                let panel = root.swarms.send.clone().unwrap();
                panel.update(cx, |panel, cx| {
                    assert!(!panel.shown(cx).1);
                    panel.send_now("demo/main", cx);
                    assert_eq!(panel.shown(cx), (READ.to_owned(), false));
                });
            });
        };
        at_once(cx);
        assert_eq!(sends(cx, "demo/main"), message("demo/main", none, READ));
        until(cx, "found", |cx| shown(cx).1);
        assert_eq!(shown(cx).0, READ);
        let no = json!({"ok": false, "error": "not_idle", "message": "agent is working"});
        write("no-send", &no);
        at_once(cx);
        until(cx, "refused", |cx| there(cx, "swarm-unsent"));
        until(cx, "found", |cx| shown(cx).1);
        assert_eq!(shown(cx).0, review);
        std::fs::remove_file(home("no-send")).unwrap();
        click(cx, "swarm-send-go");
        assert_eq!(sends(cx, "demo/main"), message("demo/main", none, review));
        assert!(!written("did").contains("close"), "nothing is closed");

        // An agent that is no controller opened it.
        wrote("demo/dev", sent("lost"), true, with);
        root.update_in(cx, |root, window, cx| root.read_again(ID, window, cx));
        settle(cx, 2);
        click(cx, "swarm-send-to");
        until(cx, "picked", |cx| there(cx, "swarm-to-on-demo/dev"));
    }

    #[gpui::test]
    fn a_card_whose_plan_waits_says_that_it_needs_the_user(cx: &mut gpui::TestAppContext) {
        if !at_writer("a_card_whose_plan_waits_says_that_it_needs_the_user") {
            return;
        }
        let repo = tasks("repo");
        writes("planning", plan(1));
        let (root, cx) = open(cx);
        board(&root, &repo, cx);
        let needs = |root: &Entity<PaddockWindow>, cx: &VisualTestContext| {
            root.read_with(cx, |root, cx| root.kanban.read(cx).needs_you("P9-4"))
        };
        until(cx, "a line", |cx| {
            line(&root, "P9-4", cx).is_some_and(|line| line.0 == "Look at the plan")
        });
        assert!(needs(&root, cx));
        writes("building", json!({}));
        until(cx, "at it", |cx| {
            line(&root, "P9-4", cx).is_some_and(|line| line.0 == "0 of 3 parts done")
        });
        assert!(!needs(&root, cx));
    }

    /// What [`writes`] wrote, begun at 1000 by claude and codex, with these messages: who said it,
    /// how long after that, and what; and with how often claude's part was sent back, and when.
    fn talks(said: &[(&str, f64, &str)], back: &[f64]) {
        writes("building", json!({}));
        let text = std::fs::read_to_string(home("after-0")).unwrap();
        let mut swarm: Value = serde_json::from_str(&text).unwrap();
        let run = |member: &str, from: f64, back: Option<f64>| {
            json!({"member": member, "started_at": from, "submitted_at": back.map(|at| at - 1.0),
                "ended_at": back, "result": back.map(|_| "returned")})
        };
        let mut runs = Vec::new();
        let mut from = 1000.0;
        for at in back {
            runs.push(run("claude", from, Some(1000.0 + at)));
            from = 1000.0 + at;
        }
        runs.push(run("claude", from, None));
        swarm["parts"][0]["runs"] = json!(runs);
        swarm["parts"][1]["runs"] = json!([run("codex", 1000.0, None)]);
        swarm["parts"][2]["runs"] = json!([]);
        swarm["parts"][2]["branch"] = Value::Null;
        let messages = said.iter().enumerate().map(|(i, (from, at, text))| {
            let role = if *from == swarm::LEADER {
                "leader"
            } else {
                "member"
            };
            json!({"n": i + 1, "from": from, "role": role, "at": 1000.0 + at, "text": text})
        });
        swarm["messages"] = messages.collect();
        write("after-0", &swarm);
    }

    fn at(cx: &mut VisualTestContext, what: &'static str) -> Bounds<Pixels> {
        cx.debug_bounds(what).expect(what)
    }

    /// Selects the words of a message from its left end to well into them.
    fn select(cx: &mut VisualTestContext, what: &'static str) -> String {
        let words = at(cx, what);
        let from = point(words.left() + px(50.0), words.top() + px(40.0));
        let to = point(from.x + px(120.0), from.y);
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        copied(cx)
    }

    fn copied(cx: &mut VisualTestContext) -> String {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(String::new()));
        cx.simulate_keystrokes("cmd-c");
        let item = cx.read_from_clipboard();
        item.and_then(|item| item.text()).unwrap_or_default()
    }

    const LONG: &str = "@codex It keeps one page for each agent, by the machine, the name and the \
        instance, and gives back an empty one where there is none. Ask it by page_of(agent). What \
        is opened in the background is only told of, and never turned to. Once an agent is gone \
        its page goes too, and one that is renamed keeps its own, for the instance stays the same.";

    #[gpui::test]
    fn an_arrow_and_its_message_light_each_other_up(cx: &mut gpui::TestAppContext) {
        if !at_writer("an_arrow_and_its_message_light_each_other_up") {
            return;
        }
        // Who wrote when is not known: as it was.
        writes("building", json!({}));
        let (root, cx) = open(cx);
        table(cx);
        assert!(there(cx, "swarm-who-codex") && !there(cx, "swarm-timeline"));
        let said: Vec<_> = (0..12)
            .map(|i| match i % 2 {
                0 => ("claude", i as f64 * 1.5e8, LONG),
                _ => (
                    swarm::LEADER,
                    i as f64 * 1.5e8,
                    "@claude Fine, go on like that then.",
                ),
            })
            .collect();
        talks(&said, &[]);
        until(cx, "a timeline", |cx| there(cx, "swarm-arrow-12"));
        assert!(there(cx, "swarm-who-codex") && there(cx, "swarm-bar-2-0"));
        let lit = |cx: &VisualTestContext| view(&root, cx).read_with(cx, |view, _| view.lit());
        assert!(!there(cx, "swarm-message-2"), "the board is at its end");

        // To its message.
        click(cx, "swarm-arrow-2");
        cx.run_until_parked();
        assert_eq!(lit(cx), Some(2));
        let board = at(cx, "swarm-board");
        assert!(board.contains(&at(cx, "swarm-message-2").center()));
        // To its arrow, and the board stays as it is.
        let was = at(cx, "swarm-message-3");
        click(cx, "swarm-message-3");
        assert_eq!(lit(cx), Some(3));
        assert_eq!(at(cx, "swarm-message-3"), was);
        // What is selected is no click, and what is copied is what was selected.
        let words = select(cx, "swarm-message-2");
        assert!(
            "@claude Fine, go on like that then.".contains(&words) && words.len() > 5,
            "{words:?}"
        );
        assert_eq!(lit(cx), Some(3));
        // Once more, and it is as any other.
        click(cx, "swarm-arrow-3");
        assert_eq!(lit(cx), None);

        // A part's row and its bar are chosen together.
        click(cx, "swarm-bar-2-0");
        assert!(there(cx, "swarm-part-more"));
        click(cx, "swarm-part-2");
        assert!(!there(cx, "swarm-part-more"));
    }

    #[gpui::test]
    fn the_board_stays_where_it_is_read_when_more_comes(cx: &mut gpui::TestAppContext) {
        if !at_writer("the_board_stays_where_it_is_read_when_more_comes") {
            return;
        }
        let mut said: Vec<_> = (0..12)
            .map(|i| ("claude", 1e8 * (i + 1) as f64, LONG))
            .collect();
        talks(&said, &[]);
        let (root, cx) = open(cx);
        table(cx);
        until(cx, "a timeline", |cx| there(cx, "swarm-arrow-12"));
        click(cx, "swarm-arrow-4");
        cx.run_until_parked();
        let short = at(cx, "swarm-message-4").size.height;
        click(cx, "swarm-more-4");
        assert!(at(cx, "swarm-message-4").size.height > short);
        click(cx, "swarm-part-2");
        let words = select(cx, "swarm-message-4");
        assert!(words.len() > 5);
        let was = at(cx, "swarm-message-4");

        // The lead sent a part back before all that was said and in the middle of it, which is only
        // heard of now; and there is more at the end.
        said.push((swarm::LEADER, 1.4e9, "@claude Once more."));
        talks(&said, &[0.5e8, 2.5e8, 4.5e8]);
        until(cx, "more", |cx| there(cx, "swarm-arrow-13"));
        settle(cx, 1);
        let lines = view(&root, cx).read_with(cx, |view, _| view.lines());
        assert_eq!(lines, 13 + 3);
        assert_eq!(at(cx, "swarm-message-4"), was);
        assert_eq!(copied(cx), words);
        assert!(there(cx, "swarm-part-more"), "the row is still open");
    }
}
