//! The chat with an agent in its pane (DESIGN §13 P5-230): what it keeps and when it reads. The
//! conversation comes from `corral transcript` in the background, one read at a time, and only
//! while the chat is on show; `chat.rs` puts it together, `chat_draw.rs` draws it and
//! `window_chat.rs` holds the chats of the window's agents. What was said stays in memory.
use crate::{
    agents::Status,
    chat::{self, Ask, Entry, Item, Jump, Kind, Line, Section, Talk, Text, What},
    chat_text::{self, Aside, Drawn, Selection, Spot},
    corral::Client,
    inbox::{self, Way},
    markdown, menu,
    overview::Asked,
    text_input::{self, Changed, TextInput},
    theme::Theme,
    view::hsla,
};
use gpui::{
    AsyncApp, ClipboardItem, Context, Entity, EventEmitter, FocusHandle, Focusable, Font,
    ListAlignment, ListOffset, ListState, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels,
    ScrollHandle, ScrollStrategy, Subscription, Task, UniformListScrollHandle, WeakEntity, Window,
    point, prelude::*, px,
};
use std::{
    cell::Cell,
    collections::{HashMap, HashSet, VecDeque},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

#[path = "chat_draw.rs"]
mod draw;

/// Seconds since the epoch, as corral counts them.
fn now() -> f64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    now.map_or(0.0, |now| now.as_secs_f64())
}

/// Of its fields.
fn colors(theme: &Theme) -> text_input::Colors {
    let ink = |pick| hsla(theme.fg(pick), 1.0);
    text_input::Colors {
        text: ink(|t| t.bright),
        placeholder: ink(|t| t.agents_dimmer),
        cursor: ink(|t| t.focus),
        selection: hsla(theme.fg(|t| t.focus), 0.3),
        faded: theme.is_faded(),
    }
}

gpui::actions!(
    paddock,
    [
        /// ⏎ in the chat's box: send what it holds.
        SendMessage,
        /// Esc in the chat: close the list of messages, take back a send that waits, or stop the
        /// agent.
        Escape
    ]
);

/// The key context of a pane that shows its chat.
pub const CONTEXT: &str = "PaddockChat";

/// How often a chat on show is told how things stand, and reads on while its agent works.
pub const BEAT: Duration = Duration::from_secs(1);
/// The items asked for at once: a section as it opens or is scrolled to, and one read to catch up
/// or to look through.
const SECTION: usize = 50;
const MANY: usize = 200;
/// The beats before it reads again after corral could not, and before the agent can be stopped
/// again: Esc twice is another thing to it.
const PAUSE: u8 = 5;

/// Where an agent's turn is: its instance, its state and since when, and since when the turn runs.
/// Another one, and there may be more to read.
pub type Turn = (Option<String>, Option<String>, Option<f64>, Option<f64>);

/// What the window knows of the agent.
#[derive(Clone, Default, PartialEq)]
pub struct Facts {
    pub kind: Option<String>,
    pub cwd: Option<String>,
    /// The home directory on its machine.
    pub home: Option<String>,
    /// As the sidebar shows it; none before corral has listed it.
    pub status: Option<Status>,
    /// Whether its conversation can be read; none until corral says.
    pub reads: Option<bool>,
    pub turn: Turn,
    /// Its machine's name while the connection is down.
    pub away: Option<String>,
    /// How a message would go now, as from the Inbox; or why none can.
    pub way: Option<Way>,
    pub shut: String,
    /// A message is on its way to it, from here or from the Inbox.
    pub busy: bool,
    /// One was written into its input box and not submitted, and its terminal not looked at since.
    pub held: bool,
    /// What it asks while it waits.
    pub asked: Option<Asked>,
    /// When someone last typed in its terminal, by its machine's clock.
    pub typed: Option<f64>,
    /// Its model and effort, as far as they are known, and the branch of its directory.
    pub model: String,
    pub branch: Option<String>,
    /// Before the user's eyes: its pane shows the chat and nothing covers it.
    pub shown: bool,
}

/// What the chat asks of the window.
pub enum ChatEvent {
    /// Show the agent's terminal instead.
    Terminal,
    /// Send the text, and tell of it by the number with [`ChatView::went`].
    Send(u64, String),
    /// Press Esc in the agent's terminal.
    Stop,
}

/// What became of something sent.
pub enum Went {
    /// corral took it; `merged` with what was left in the agent's input box.
    Taken { merged: bool },
    /// It was written into the agent's input box and not submitted.
    Unsent,
    /// Not taken as someone typed in the terminal just now.
    Typing,
    /// Not taken, and why.
    Refused(String),
}

/// What was opened of an item, by what corral gave of it.
enum Seen {
    Reading,
    Lines(Rc<Vec<Line>>, Aside, Rc<Cell<Pixels>>),
    /// All of a message that was cut short in the list.
    Text(Text),
    Failed(String),
}

/// Something to read: a part of the conversation, or an item in full.
enum Read {
    Part(Ask, usize),
    Whole(Item),
}

enum Answer {
    Part(anyhow::Result<Section>),
    Whole(anyhow::Result<Whole>),
}

/// An item in full: a message's text, or a step's lines.
enum Whole {
    Text(Text),
    Lines(Vec<Line>),
}

/// The list of what the user said, and the field to find in the conversation, while it is open.
struct Jumps {
    field: Entity<TextInput>,
    found: Vec<Jump>,
    /// The one gone to last.
    at: Option<String>,
    rows: UniformListScrollHandle,
    /// Opened by the keyboard or typed in: it stays when the pointer leaves it.
    stays: bool,
    _typing: Subscription,
}

pub struct ChatView {
    name: String,
    client: Client,
    theme: Rc<Theme>,
    mono: Font,
    facts: Facts,
    focus: FocusHandle,
    input: Entity<TextInput>,
    /// The box's lines, when there are more than it shows.
    typed: ScrollHandle,
    /// The number of the message on its way.
    sending: Option<u64>,
    /// When what the box holds goes by itself, and what sees to it.
    waits: Option<(Instant, Task<()>)>,
    /// Why what the box holds was not taken.
    refused: Option<String>,
    /// The beats until Esc can go to the agent again.
    stopping: u8,
    _typing: Subscription,
    talk: Talk,
    entries: Vec<Entry>,
    list: ListState,
    /// The rows of steps that are open, by a step in each.
    open: HashSet<String>,
    seen: HashMap<String, Seen>,
    /// The agent's messages as read from Markdown.
    blocks: HashMap<String, Rc<Vec<markdown::Block>>>,
    /// The user's messages: where each is in `entries`, and its id.
    said: Vec<(usize, String)>,
    jumps: Option<Jumps>,
    selection: Selection,
    drawn: Drawn,
    /// The read under way; whether it is of what was before the first item.
    reading: Option<(bool, Task<()>)>,
    /// Stops it.
    stop: Arc<AtomicBool>,
    /// There may be something new to read.
    newer: bool,
    /// The items to be read in full, in the order they were opened.
    wanted: VecDeque<String>,
    /// What was before the first item was asked for, and nothing came.
    spent: Option<Ask>,
    /// Why the last read failed, and the beats until the next one.
    problem: Option<String>,
    pause: u8,
    /// The entry at the top as last laid out.
    top: usize,
}

impl EventEmitter<ChatEvent> for ChatView {}

impl Focusable for ChatView {
    /// The box, or while it is shut the chat itself, which no key goes on from.
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        match self.typing() {
            true => self.input.read(cx).focus_handle(cx),
            false => self.focus.clone(),
        }
    }
}

impl Drop for ChatView {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl ChatView {
    pub fn new(
        name: String,
        client: Client,
        theme: Rc<Theme>,
        mono: Font,
        cx: &mut Context<Self>,
    ) -> Self {
        let list = ListState::new(0, ListAlignment::Top, px(400.0));
        list.set_follow_mode(gpui::FollowMode::Tail);
        let colors = colors(&theme);
        let input = cx.new(|cx| TextInput::new("", "", colors, cx).wrapping(true).sending());
        let typing = cx.subscribe(&input, |this, input, _: &Changed, cx| {
            if input.read(cx).at_end() {
                this.typed.scroll_to_bottom();
            }
            this.refused = None;
            cx.notify();
        });
        ChatView {
            input,
            typed: ScrollHandle::new(),
            sending: None,
            waits: None,
            refused: None,
            stopping: 0,
            _typing: typing,
            name,
            client,
            theme,
            mono,
            facts: Facts::default(),
            focus: cx.focus_handle(),
            talk: Talk::default(),
            entries: Vec::new(),
            list,
            open: HashSet::new(),
            seen: HashMap::new(),
            blocks: HashMap::new(),
            said: Vec::new(),
            jumps: None,
            selection: Selection::default(),
            drawn: Drawn::default(),
            reading: None,
            stop: Arc::default(),
            newer: false,
            wanted: VecDeque::new(),
            spent: None,
            problem: None,
            pause: 0,
            top: 0,
        }
    }

    /// Where a message is typed.
    pub fn input(&self) -> &Entity<TextInput> {
        &self.input
    }

    /// What was typed and not sent.
    pub fn draft(&self, cx: &gpui::App) -> String {
        self.input.read(cx).text().to_owned()
    }

    /// Whether the keyboard is in it, in its box too when that was shut just now.
    pub fn focused(&self, window: &Window, cx: &gpui::App) -> bool {
        let input = self.input.read(cx).focus_handle(cx);
        self.focus.contains_focused(window, cx) || input.is_focused(window)
    }

    /// Whether something can be typed: not while what is typed waits to go.
    fn typing(&self) -> bool {
        let facts = &self.facts;
        facts.reads == Some(true) && facts.way.is_some() && !facts.held && self.waits.is_none()
    }

    /// Sends what the box holds, as from the Inbox: the text as typed, and nothing blank. It shows
    /// in the conversation at once.
    fn send(&mut self, cx: &mut Context<Self>) {
        let text = self.draft(cx);
        let free = self.typing() && self.sending.is_none() && !self.facts.busy;
        if !free || text.trim().is_empty() || chat::command(&text) {
            return;
        }
        let number = self.talk.send(&text);
        (self.sending, self.refused) = (Some(number), None);
        self.input.update(cx, |input, cx| input.set_text("", cx));
        self.settle(false);
        self.go_to_end(cx);
        cx.emit(ChatEvent::Send(number, text));
        cx.notify();
    }

    /// What became of the message `number`: one that was not taken is back in the box, before
    /// what was typed since.
    pub fn went(&mut self, number: u64, went: Went, cx: &mut Context<Self>) {
        self.sending = None;
        if let Went::Taken { merged } = went {
            self.talk.went(number, merged);
            (self.newer, self.pause) = (true, 0);
        } else if let Some(text) = self.talk.back(number) {
            if !matches!(went, Went::Unsent) {
                let since = self.draft(cx);
                let text = if since.is_empty() {
                    text
                } else {
                    format!("{text}\n{since}")
                };
                self.input.update(cx, |input, cx| input.set_text(text, cx));
            }
            match went {
                Went::Refused(why) => self.refused = Some(why),
                Went::Typing => self.wait(cx),
                _ => {}
            }
        }
        self.settle(false);
        self.go_on(cx);
        cx.notify();
    }

    /// What the box holds goes by itself once nobody has typed in the terminal for long enough.
    fn wait(&mut self, cx: &mut Context<Self>) {
        let count = cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            loop {
                cx.background_executor().timer(BEAT).await;
                let goes_on = this.update(cx, |this, cx| {
                    let goes_on = this.left(cx).is_some_and(|left| left > 0);
                    if !goes_on {
                        this.waits = None;
                        this.send(cx);
                    }
                    cx.notify();
                    goes_on
                });
                if !goes_on.unwrap_or(false) {
                    break;
                }
            }
        });
        self.waits = Some((self.quiet(cx), count));
    }

    /// When nobody will have typed in the terminal for long enough.
    fn quiet(&self, cx: &gpui::App) -> Instant {
        let wait = chat::wait(self.facts.typed, now());
        cx.background_executor().now() + Duration::from_secs(wait.into())
    }

    /// The seconds until what the box holds goes by itself.
    fn left(&self, cx: &gpui::App) -> Option<u64> {
        let (until, _) = self.waits.as_ref()?;
        let left = until.saturating_duration_since(cx.background_executor().now());
        Some(left.as_secs_f64().ceil() as u64)
    }

    /// What waits to go does not go: it stays in the box.
    pub fn take_back(&mut self, cx: &mut Context<Self>) {
        if self.waits.take().is_some() {
            cx.notify();
        }
    }

    /// Why something asked of the agent was not done.
    pub fn refuse(&mut self, why: String, cx: &mut Context<Self>) {
        (self.refused, self.stopping) = (Some(why), 0);
        cx.notify();
    }

    fn can_stop(&self) -> bool {
        self.working() && self.facts.away.is_none()
    }

    /// `Stop`, or Esc in the box: one Esc for the agent.
    fn stop_agent(&mut self, cx: &mut Context<Self>) {
        if self.can_stop() && self.stopping == 0 {
            self.stopping = PAUSE;
            cx.emit(ChatEvent::Stop);
            cx.notify();
        }
    }

    fn enter(&mut self, _: &SendMessage, _: &mut Window, cx: &mut Context<Self>) {
        if !self.input.read(cx).composing() {
            self.send(cx);
        }
    }

    fn escape(&mut self, _: &Escape, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.input.read(cx);
        let typing = input.focus_handle(cx).is_focused(window);
        if input.composing() {
        } else if self.jumps.is_some() {
            self.close_jumps(window, cx);
        } else if self.waits.is_some() {
            self.take_back(cx);
        } else if typing {
            self.stop_agent(cx);
        }
    }

    /// Draws in `theme`, code in `mono`, from now on.
    pub fn restyle(&mut self, theme: Rc<Theme>, mono: Font, cx: &mut Context<Self>) {
        (self.theme, self.mono) = (theme, mono);
        let colors = colors(&self.theme);
        let find = self.jumps.as_ref().map(|jumps| jumps.field.clone());
        for field in find.into_iter().chain([self.input.clone()]) {
            field.update(cx, |field, cx| field.set_colors(colors, cx));
        }
        cx.notify();
    }

    /// How things stand with the agent and the pane, from the window. What is new is read at once
    /// when its turn went on, it came on show, or it can be read again.
    pub fn tell(&mut self, facts: Facts, cx: &mut Context<Self>) {
        if facts == self.facts {
            return;
        }
        let (working, old) = (self.working(), std::mem::replace(&mut self.facts, facts));
        let facts = &self.facts;
        if facts.turn != old.turn
            || facts.shown && !old.shown
            || facts.away.is_none() && old.away.is_some()
            || facts.reads != old.reads
        {
            (self.newer, self.pause) = (true, 0);
        }
        if self.working() != working {
            (self.stopping, self.refused) = (0, None);
            self.settle(false);
        }
        // Someone goes on typing there: it is as long again.
        if self.facts.typed != old.typed {
            let quiet = self.quiet(cx);
            if let Some((until, _)) = &mut self.waits {
                *until = quiet;
            }
        }
        if self.facts.way != old.way {
            let words = match self.facts.way {
                Some(Way::Steer) => "Add to what it’s doing…".to_owned(),
                _ => format!(
                    "Message {}…",
                    self.name.rsplit('/').next().unwrap_or_default()
                ),
            };
            self.input
                .update(cx, |input, cx| input.set_placeholder(words, cx));
        }
        self.go_on(cx);
        cx.notify();
    }

    /// Every [`BEAT`] while the window is there.
    pub fn beat(&mut self, cx: &mut Context<Self>) {
        if !self.facts.shown {
            return;
        }
        self.pause = self.pause.saturating_sub(1);
        self.stopping = self.stopping.saturating_sub(1);
        if self.working() {
            // What it does, and for how long it has.
            self.newer = true;
            cx.notify();
        }
        self.go_on(cx);
    }

    fn working(&self) -> bool {
        matches!(self.facts.status, Some(Status::Working | Status::Stalled))
    }

    /// Whether what was before the first item is wanted: the first is in view, or the list of
    /// messages is open, which is of all of them.
    fn looks_back(&self) -> bool {
        self.top == 0 || self.jumps.is_some()
    }

    /// What was before the first item, unless there is nothing.
    fn older(&self) -> Option<Ask> {
        self.talk
            .older()
            .filter(|ask| self.spent.as_ref() != Some(ask))
    }

    /// Reads what is wanted next, one read at a time.
    fn go_on(&mut self, cx: &mut Context<Self>) {
        let facts = &self.facts;
        if self.reading.is_some() || !facts.shown || facts.away.is_some() {
            return;
        }
        if facts.reads != Some(true) {
            return;
        }
        if self.pause > 0 {
            return;
        }
        while let Some(id) = self.wanted.pop_front() {
            if let Some(at) = self.talk.place(&id).filter(|_| self.seen.contains_key(&id)) {
                let item = self.talk.items()[at].clone();
                return self.read(Read::Whole(item), false, cx);
            }
        }
        if self.newer {
            let ask = self.talk.next();
            let limit = if ask == Ask::Last { SECTION } else { MANY };
            self.newer = false;
            self.read(Read::Part(ask, limit), false, cx);
        } else if let Some(ask) = self.older().filter(|_| self.looks_back()) {
            let limit = if self.jumps.is_some() { MANY } else { SECTION };
            self.read(Read::Part(ask, limit), true, cx);
        }
    }

    fn read(&mut self, next: Read, older: bool, cx: &mut Context<Self>) {
        let (client, name, stop) = (self.client.clone(), self.name.clone(), self.stop.clone());
        let task = cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let (next, answer) = cx
                .background_spawn(async move {
                    let answer = match &next {
                        Read::Part(ask, limit) => {
                            Answer::Part(client.transcript(&name, ask, *limit, &stop))
                        }
                        Read::Whole(item) => Answer::Whole(
                            client.item(&name, &item.id, &stop).map(|detail| {
                                match (&item.what, detail.text.clone()) {
                                    (What::User { .. } | What::Assistant { .. }, Some(text)) => {
                                        Whole::Text(text)
                                    }
                                    _ => Whole::Lines(chat::lines(item, &detail)),
                                }
                            }),
                        ),
                    };
                    (next, answer)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.reading = None;
                match (next, answer) {
                    (Read::Part(ask, _), Answer::Part(section)) => this.took(ask, section, cx),
                    (Read::Whole(item), Answer::Whole(whole)) => this.saw(item.id, whole),
                    _ => {}
                }
                cx.notify();
                this.go_on(cx);
            });
        });
        self.reading = Some((older, task));
    }

    fn took(&mut self, ask: Ask, section: anyhow::Result<Section>, cx: &mut Context<Self>) {
        let section = match section {
            Ok(section) => section,
            Err(error) => {
                self.problem = Some(error.to_string());
                self.pause = PAUSE;
                self.newer |= !matches!(ask, Ask::Before(_));
                return;
            }
        };
        self.problem = None;
        let more = section.more;
        let took = self.talk.take(&ask, section);
        match &ask {
            // The same again would be the same.
            Ask::Before(_) if self.talk.older().as_ref() == Some(&ask) => self.spent = Some(ask),
            Ask::Before(_) => {}
            _ => {
                self.newer |= more && self.talk.next() != ask;
                if !self.newer && !self.working() {
                    self.talk.over();
                }
            }
        }
        if took.reset {
            self.open.clear();
            self.seen.clear();
            self.blocks.clear();
            self.wanted.clear();
            self.selection.clear();
            self.spent = None;
        }
        for id in took.changed {
            self.blocks.remove(&id);
            if self.seen.contains_key(&id) {
                self.wanted.push_back(id);
            }
        }
        self.settle(took.reset);
        let first = self
            .jumps
            .as_ref()
            .and_then(|jumps| Some(jumps.found.first()?.id.clone()));
        self.look_through(cx);
        // The open list stays at the same messages when others come in before them.
        if let (Some(jumps), Some(first)) = (&self.jumps, first)
            && let Some(more) = jumps.found.iter().position(|jump| jump.id == first)
        {
            let mut rows = jumps.rows.0.borrow_mut();
            if let Some(to) = &mut rows.deferred_scroll_to_item {
                to.item_index += more;
            } else if let Some(size) = rows.last_item_size {
                let row = size.contents.height / (jumps.found.len() - more).max(1) as f32;
                let at = rows.base_handle.offset();
                rows.base_handle
                    .set_offset(point(at.x, at.y - row * more as f32));
            }
        }
    }

    /// An item came in full; if it was closed meanwhile, there is nothing to show it in.
    fn saw(&mut self, id: String, whole: anyhow::Result<Whole>) {
        let Some(seen) = self.seen.get_mut(&id) else {
            return;
        };
        if whole.is_err() && matches!(seen, Seen::Lines(..) | Seen::Text(_)) {
            // What was read stays until it can be read again.
            self.wanted.push_back(id);
            (self.newer, self.pause) = (true, PAUSE);
            return;
        }
        *seen = match (whole, &*seen) {
            (Ok(Whole::Text(text)), _) => {
                self.blocks.remove(&id);
                Seen::Text(text)
            }
            // Read again, it is scrolled as it was.
            (Ok(Whole::Lines(lines)), Seen::Lines(_, aside, down)) => {
                Seen::Lines(Rc::new(lines), aside.clone(), down.clone())
            }
            (Ok(Whole::Lines(lines)), _) => {
                Seen::Lines(Rc::new(lines), Aside::default(), Rc::default())
            }
            (Err(error), _) => Seen::Failed(error.to_string()),
        };
    }

    /// The lines of the list anew: those that are the same lines still stay where they are on
    /// screen, whatever came before, after or between them.
    fn settle(&mut self, reset: bool) {
        let top = self.list.logical_scroll_top();
        let follows = self.list.is_following_tail();
        let mut entries = self.talk.entries(self.working(), &self.open);
        // Reading back in the steps of a turn that has ended: they stay out.
        if let Some(was) = self.entries.get(top.item_ix)
            && was.step.is_some()
            && !(reset || follows || entries.iter().any(|entry| entry.same(was)))
        {
            self.open.insert(was.id().to_owned());
            entries = self.talk.entries(self.working(), &self.open);
        }
        if reset {
            self.list.reset(entries.len());
            self.list.set_follow_mode(gpui::FollowMode::Tail);
        } else {
            let (gone, count) = chat::change(&self.entries, &entries);
            if !gone.is_empty() || count > 0 {
                let moved = gone.contains(&top.item_ix) && !follows;
                self.list.splice(gone, count);
                // The line at the top is there still, now with others between it and its row's end.
                let was = self.entries.get(top.item_ix).filter(|_| moved);
                if let Some(at) = was.and_then(|was| entries.iter().position(|e| e.same(was))) {
                    self.list.scroll_to(ListOffset {
                        item_ix: at,
                        offset_in_item: top.offset_in_item,
                    });
                }
            }
        }
        let user = entries
            .iter()
            .enumerate()
            .filter(|(_, e)| e.row.kind == Kind::You);
        let id = |entry: &Entry| self.talk.items()[entry.row.items.start].id.clone();
        self.said = user.map(|(at, entry)| (at, id(entry))).collect();
        self.entries = entries;
        self.top = self.list.logical_scroll_top().item_ix;
    }

    /// The list was laid out and painted: what is at the top now, and whether it is at its end,
    /// where it follows what comes.
    fn laid_out(&mut self, cx: &mut Context<Self>) {
        let top = self.list.logical_scroll_top().item_ix;
        let marked = self.said_at();
        self.top = top;
        if self.said_at() != marked {
            cx.notify();
        }
        if !self.list.is_following_tail() && self.at_end() {
            self.list.set_follow_mode(gpui::FollowMode::Tail);
            cx.notify();
        }
        self.go_on(cx);
    }

    /// Whether the end of the conversation is in view.
    fn at_end(&self) -> bool {
        let last = self.entries.len().checked_sub(1);
        let bounds = last.and_then(|last| self.list.bounds_for_item(last));
        bounds.is_some_and(|last| last.bottom() <= self.list.viewport_bounds().bottom() + px(1.0))
    }

    /// Keeps the list where it is: what opens or closes under the pointer does it below its line.
    fn hold(&self) {
        self.list.scroll_to(self.list.logical_scroll_top());
    }

    /// Opens a row of steps, or closes it.
    fn toggle_steps(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(entry) = self.entries.get(at).cloned() else {
            return;
        };
        let steps = self.talk.steps(&entry.row).into_iter();
        let ids: Vec<String> = steps.map(|item| item.id.clone()).collect();
        if self.talk.is_open(&entry.row, &self.open) {
            for id in ids {
                self.open.remove(&id);
            }
        } else {
            self.open.extend(ids.into_iter().last());
        }
        self.hold();
        self.settle(false);
        cx.notify();
    }

    /// Opens an item, read in full for it, or closes it.
    fn toggle_item(&mut self, id: String, cx: &mut Context<Self>) {
        if self.seen.remove(&id).is_none() {
            self.seen.insert(id.clone(), Seen::Reading);
            self.wanted.push_front(id);
            self.pause = 0;
        }
        self.hold();
        self.go_on(cx);
        cx.notify();
    }

    /// What a message says, as far as it was read, and whether that is not all of it.
    fn text<'a>(&'a self, item: &'a Item) -> (&'a str, bool) {
        if let Some(Seen::Text(text)) = self.seen.get(&item.id) {
            return (chat::trimmed(&text.text), text.truncated);
        }
        match &item.what {
            What::User {
                text, truncated, ..
            }
            | What::Assistant { text, truncated } => (chat::trimmed(text), *truncated),
            What::Command { text, .. } => (text, false),
            _ => ("", false),
        }
    }

    /// What the agent said, in the lines it wrote it in, as its terminal has them.
    fn by_line(&self, item: &Item) -> Vec<markdown::Block> {
        markdown::blocks_by_line(self.text(item).0)
    }

    fn blocks(&mut self, at: usize) -> Rc<Vec<markdown::Block>> {
        let item = &self.talk.items()[at];
        if let Some(blocks) = self.blocks.get(&item.id) {
            return blocks.clone();
        }
        let (id, blocks) = (item.id.clone(), self.by_line(item));
        let blocks = Rc::new(blocks);
        self.blocks.insert(id, blocks.clone());
        blocks
    }

    /// The pieces of the item at `at` as the mouse finds them, each with what follows it.
    fn pieces(&self, at: usize) -> Vec<(String, char)> {
        let item = &self.talk.items()[at];
        match (&item.what, self.seen.get(&item.id)) {
            (What::User { .. }, _) => vec![(self.text(item).0.to_owned(), '\n')],
            (What::Assistant { .. }, _) => match self.blocks.get(&item.id) {
                Some(blocks) => chat_text::pieces(blocks),
                None => chat_text::pieces(&self.by_line(item)),
            },
            (_, Some(Seen::Lines(lines, ..))) => {
                let lines = lines.iter();
                lines.map(|line| (line.text.to_string(), '\n')).collect()
            }
            _ => Vec::new(),
        }
    }

    /// ⌘C: what is selected in the conversation, else the field's own. The box's when some of it
    /// was selected since.
    fn copy(&mut self, _: &menu::Copy, _: &mut Window, cx: &mut Context<Self>) {
        if self.selection.is_empty() || self.input.read(cx).selected() {
            return;
        }
        // Not the steps that are folded away.
        let shown = self.entries.iter();
        let shown: HashSet<usize> = shown
            .map(|entry| entry.step.unwrap_or(entry.row.items.start))
            .collect();
        let place = |id: &str| self.talk.place(id);
        let words = self
            .selection
            .copied(place, |at| match shown.contains(&at) {
                true => self.pieces(at),
                false => Vec::new(),
            });
        if !words.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(words));
            cx.stop_propagation();
        }
    }

    /// The mouse pressed in the conversation: selects from there, twice a word, three times the
    /// paragraph or line.
    fn press(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let had = self.selection.clear();
        self.input.update(cx, |input, cx| input.unselect(cx));
        if let Some(spot) = self.drawn.spot(event.position) {
            let at = self.talk.place(&spot.item);
            let piece = at.and_then(|at| self.pieces(at).into_iter().nth(spot.piece));
            match (event.click_count, piece) {
                (2, Some((text, _))) => {
                    self.selection.set(&spot, chat_text::word(&text, spot.at));
                }
                (3.., Some((text, _))) => self.selection.set(&spot, 0..text.len()),
                _ => self.selection.start(spot),
            }
        }
        if had || !self.selection.is_empty() {
            cx.notify();
        }
    }

    fn drag(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selection.dragging {
            return;
        }
        if event.pressed_button != Some(MouseButton::Left) {
            self.selection.dragging = false;
            return;
        }
        // Near an edge the conversation comes along.
        let seen = self.list.viewport_bounds();
        let edge = px(28.0);
        if event.position.y < seen.top() + edge {
            self.list.scroll_by(-edge);
        } else if event.position.y > seen.bottom() - edge {
            self.list.scroll_by(edge);
        }
        let spot: Option<Spot> = self.drawn.spot(event.position);
        if spot.is_some_and(|spot| self.selection.drag(spot)) {
            cx.notify();
        }
    }

    /// To the end of the conversation, following it from there.
    fn go_to_end(&mut self, cx: &mut Context<Self>) {
        self.list.set_follow_mode(gpui::FollowMode::Tail);
        cx.notify();
    }

    /// Which of what the user said the view is at: the last one at or over its top, or the last
    /// of all at the end.
    fn said_at(&self) -> Option<usize> {
        if self.list.is_following_tail() {
            return self.said.len().checked_sub(1);
        }
        let over = self.said.partition_point(|(at, _)| *at <= self.top);
        (!self.said.is_empty()).then(|| over.saturating_sub(1))
    }

    /// ⌘F: the list of messages with its field to type in.
    fn find(&mut self, _: &menu::Find, window: &mut Window, cx: &mut Context<Self>) {
        if self.facts.reads == Some(true) {
            self.open_jumps(true, cx);
            if let Some(jumps) = &self.jumps {
                window.focus(&jumps.field.read(cx).focus_handle(cx), cx);
            }
        }
    }

    fn open_jumps(&mut self, stays: bool, cx: &mut Context<Self>) {
        if let Some(jumps) = &mut self.jumps {
            jumps.stays |= stays;
            return;
        }
        let colors = colors(&self.theme);
        let words = "Find in this conversation";
        let field = cx.new(|cx| TextInput::new("", words, colors, cx));
        let typing = cx.subscribe(&field, |this, _, _: &Changed, cx| {
            if let Some(jumps) = &mut this.jumps {
                (jumps.stays, jumps.at) = (true, None);
            }
            this.look_through(cx);
            if let Some(jumps) = &this.jumps {
                jumps.rows.scroll_to_item(0, ScrollStrategy::Top);
            }
            cx.notify();
        });
        self.jumps = Some(Jumps {
            field,
            found: Vec::new(),
            at: None,
            rows: UniformListScrollHandle::new(),
            stays,
            _typing: typing,
        });
        self.look_through(cx);
        if let (Some(jumps), Some(at)) = (&self.jumps, self.said_at()) {
            jumps.rows.scroll_to_item(at, ScrollStrategy::Center);
        }
        // The rest is read for as long as it is open.
        self.go_on(cx);
        cx.notify();
    }

    fn close_jumps(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(jumps) = self.jumps.take() else {
            return;
        };
        if jumps.field.read(cx).focus_handle(cx).is_focused(window) {
            window.focus(&self.focus_handle(cx), cx);
        }
        cx.notify();
    }

    /// What the open list has, after the conversation or the words to find changed.
    fn look_through(&mut self, cx: &mut Context<Self>) {
        if let Some(jumps) = &mut self.jumps {
            jumps.found = self.talk.jumps(jumps.field.read(cx).text());
        }
    }

    /// ⏎ and ⇧⏎ in the field: the next match, or the one before, from the last one gone to.
    fn step_found(&mut self, by: isize, cx: &mut Context<Self>) {
        let Some(jumps) = &self.jumps else {
            return;
        };
        let count = jumps.found.len() as isize;
        if count == 0 {
            return;
        }
        let at = jumps.at.as_ref();
        let at = at.and_then(|at| jumps.found.iter().position(|jump| &jump.id == at));
        let next = match at {
            Some(at) => (at as isize + by).rem_euclid(count),
            None if by > 0 => 0,
            None => count - 1,
        } as usize;
        let id = jumps.found[next].id.clone();
        jumps.rows.scroll_to_item(next, ScrollStrategy::Center);
        self.jump(id, cx);
    }

    /// To the message `id`, its start at the top.
    fn jump(&mut self, id: String, cx: &mut Context<Self>) {
        let place = self.talk.place(&id);
        let entry = |entry: &Entry| Some(entry.row.items.start) == place && entry.step.is_none();
        if let Some(at) = self.entries.iter().position(entry) {
            self.list.scroll_to(ListOffset {
                item_ix: at,
                offset_in_item: px(0.0),
            });
        }
        if let Some(jumps) = &mut self.jumps {
            jumps.at = Some(id);
        }
        cx.notify();
    }
}
