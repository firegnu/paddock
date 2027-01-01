//! A swarm's page (DESIGN §13 P5-265), as the mockup `docs/设计稿/P5-265-swarm页面/swarm.html` has
//! it: the table with everybody round it, the board with what was said and where the person says
//! something too, and the conclusion. It only shows what the window tells it ([`Facts`]) and asks
//! the window for the rest ([`SwarmEvent`]); `swarm_draw.rs` draws it.
use crate::{
    activity,
    chat_text::{self, Drawn, Selection, Spot},
    chat_view, markdown, menu, past_swarms_view,
    swarm::{self, Doing, Mark, Message, Sheet, Swarm, Tone},
    swarm_send_view::{How, Sent},
    text_input::{self, Changed, TextInput},
    theme::Theme,
    view::hsla,
};
use gpui::{
    Bounds, ClipboardItem, Context, Entity, EventEmitter, FocusHandle, Focusable, Font,
    ListAlignment, ListOffset, ListState, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, ScrollHandle, Size, Subscription, Window, prelude::*, px,
};
use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    rc::Rc,
    time::Duration,
};

#[path = "swarm_draw.rs"]
mod draw;

gpui::actions!(
    paddock,
    [
        /// Tab in the board's box while its list of names is open: takes the one chosen.
        TakeName
    ]
);

/// The key context of a pane that shows a swarm, and what is added to it while the list of names
/// is open.
pub const CONTEXT: &str = "PaddockSwarm";
pub const NAMES: &str = "PaddockSwarmNames";

/// What the board's box says while it is empty: as it goes on, and once a follow-up can be asked.
const SAY: &str = "Say something to everyone, or @ one of them";
const ASK: &str = "Ask a follow-up…";

/// How long a message jumped to stands out.
const FLASH: Duration = Duration::from_millis(1600);
/// The conclusion among what can be selected.
const PAPER: &str = "paper";

/// Why the page has nothing newer to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// The ranch installed knows no `swarm`.
    Old,
    /// It has no swarm of this number.
    NoSuch,
    /// It could not be read; it is tried again by itself.
    Unread(String),
}

/// What the window knows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    /// As last read; none before that.
    pub swarm: Option<Rc<Swarm>>,
    pub trouble: Option<Trouble>,
    /// What those at work are doing, by their names in corral.
    pub doings: HashMap<String, Doing>,
    /// The agents a pane of the tab beside this one shows.
    pub beside: Vec<String>,
    /// What became of the last time it was sent to an agent (P5-268).
    pub sent: Option<Sent>,
    /// Its agents are being ended, and why the last time not all of them were.
    pub closing: bool,
    pub unclosed: Option<String>,
    /// Unix seconds.
    pub now: f64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SwarmEvent {
    /// Show this agent, by its name in corral.
    Open(String),
    Tell(String),
    /// A follow-up, now that there is a conclusion (P5-271).
    Ask(String),
    Stop,
    Close,
    /// Choose an agent to send what it came to.
    Send,
    /// Look again, after there was nothing to read.
    Again,
}

/// What ends something, asked about once more before it is done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    Stop,
    Close,
}

/// What fills the page; beside the table is the board, where there is room for both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Table,
    Board,
    Paper,
}

/// The names to choose from after an `@`: where it is, and which one is chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Names {
    at: usize,
    chosen: usize,
    /// Esc closed the list until the cursor is at another `@`.
    shut: bool,
}

pub struct SwarmView {
    id: String,
    theme: Rc<Theme>,
    mono: Font,
    facts: Facts,
    focus: FocusHandle,
    input: Entity<TextInput>,
    typed: ScrollHandle,
    /// What is on its way to the board; it stays in the box until it is there.
    sending: Option<String>,
    /// Why it was not taken.
    refused: Option<String>,
    /// Whether that was a follow-up's question.
    question: bool,
    names: Option<Names>,
    asking: Option<Ending>,
    /// Whether it is being stopped, and why the last time it was not.
    stopping: bool,
    unstopped: Option<String>,
    /// Whether it was closed while this showed it.
    closed_here: bool,
    /// Where the bar under it was last drawn.
    bar: Rc<Cell<Bounds<Pixels>>>,
    /// What the person turned the page to; by itself it shows the conclusion once it is over.
    page: Option<Page>,
    /// The round whose conclusion the person turned to; by itself it is the newest.
    sheet: Option<usize>,
    list: ListState,
    /// The messages the list has, and how many lines of who is thinking came with them.
    listed: usize,
    waits: usize,
    paper: ScrollHandle,
    /// The conclusion's or the draft's blocks, with the words they were made of, and its round.
    blocks: Rc<(String, Vec<markdown::Block>)>,
    shown: usize,
    selection: Selection,
    /// Where the board's words were last drawn, and the conclusion's.
    drawn: Drawn,
    written: Drawn,
    /// The number the mouse went down on, and whether it is over one.
    pressed: Option<usize>,
    over: bool,
    /// The message jumped to, and which jump it was.
    flash: Option<(usize, usize)>,
    jumps: usize,
    /// How large the page was last drawn.
    room: Rc<Cell<Size<Pixels>>>,
    _typing: Subscription,
}

impl EventEmitter<SwarmEvent> for SwarmView {}

impl Focusable for SwarmView {
    /// The box, or while nothing can be said the page itself.
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        match self.typing(cx) {
            true => self.input.read(cx).focus_handle(cx),
            false => self.focus.clone(),
        }
    }
}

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

impl SwarmView {
    pub fn new(id: String, theme: Rc<Theme>, mono: Font, cx: &mut Context<Self>) -> Self {
        // One line after the messages: who is thinking.
        let list = ListState::new(1, ListAlignment::Top, px(400.0));
        list.set_follow_mode(gpui::FollowMode::Tail);
        let colors = colors(&theme);
        let input = cx.new(|cx| TextInput::new("", SAY, colors, cx).wrapping(true).sending());
        let typing = cx.subscribe(&input, |this, input, _: &Changed, cx| {
            if input.read(cx).at_end() {
                this.typed.scroll_to_bottom();
            }
            this.refused = None;
            cx.notify();
        });
        SwarmView {
            id,
            theme,
            mono,
            facts: Facts::default(),
            focus: cx.focus_handle(),
            input,
            typed: ScrollHandle::new(),
            sending: None,
            refused: None,
            question: false,
            names: None,
            asking: None,
            stopping: false,
            unstopped: None,
            closed_here: false,
            bar: Rc::default(),
            page: None,
            sheet: None,
            list,
            listed: 0,
            waits: 0,
            paper: ScrollHandle::new(),
            blocks: Rc::default(),
            shown: 0,
            selection: Selection::default(),
            drawn: Drawn::default(),
            written: Drawn::default(),
            pressed: None,
            over: false,
            flash: None,
            jumps: 0,
            room: Rc::default(),
            _typing: typing,
        }
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    /// Where something is said.
    pub fn input(&self) -> &Entity<TextInput> {
        &self.input
    }

    /// The numbers of the messages on the board.
    pub fn numbers(&self) -> Vec<usize> {
        self.messages().iter().map(|message| message.n).collect()
    }

    /// The conclusion or draft on its page, as it was written.
    pub fn reads(&self) -> &str {
        &self.blocks.0
    }

    /// Whether the keyboard is in it, in its box too when that was shut just now.
    pub fn focused(&self, window: &Window, cx: &gpui::App) -> bool {
        let input = self.input.read(cx).focus_handle(cx);
        self.focus.contains_focused(window, cx) || input.is_focused(window)
    }

    pub fn restyle(&mut self, theme: Rc<Theme>, mono: Font, cx: &mut Context<Self>) {
        (self.theme, self.mono) = (theme, mono);
        let colors = colors(&self.theme);
        self.input
            .update(cx, |field, cx| field.set_colors(colors, cx));
        cx.notify();
    }

    /// How things stand, from the window. What the board shows already stays where it is.
    pub fn tell(&mut self, facts: Facts, cx: &mut Context<Self>) {
        if facts == self.facts {
            return;
        }
        let ended = |swarm: &Option<Rc<Swarm>>| swarm.as_ref().map(|swarm| swarm.live());
        if ended(&self.facts.swarm) != ended(&facts.swarm) {
            // What was asked is of another time; so is the page it was turned to, once it is over.
            self.asking = None;
            self.sheet = None;
            match ended(&facts.swarm) {
                Some(false) => self.page = None,
                // Asked on, it is at the table again, and no longer refuses.
                Some(true) => {
                    self.page = self.page.filter(|page| *page != Page::Paper);
                    self.refused = None;
                }
                None => {}
            }
        }
        let closed = |swarm: &Option<Rc<Swarm>>| swarm.as_ref().map(|swarm| swarm.closed());
        if closed(&self.facts.swarm) == Some(false) && closed(&facts.swarm) == Some(true) {
            self.closed_here = true;
        }
        if facts.closing {
            self.asking = None;
        }
        let asks = self.swarm().is_some_and(Swarm::takes_question);
        self.facts = facts;
        if self.swarm().is_some_and(Swarm::takes_question) != asks {
            let words = if asks { SAY } else { ASK };
            self.input
                .update(cx, |input, cx| input.set_placeholder(words, cx));
        }
        let count = self.messages().len();
        if count != self.listed {
            // They only ever come after the others.
            let from = self.listed.min(count);
            self.list.splice(from..self.listed, count - from);
            self.listed = count;
        }
        let waits = self.waiting_lines();
        if waits != self.waits {
            self.list.splice(count..count + 1, 1);
            self.waits = waits;
        }
        self.lay_out();
        cx.notify();
    }

    /// The sheet on the conclusion's page: the one turned to, else the newest.
    fn sheet(&self) -> Option<Sheet<'_>> {
        let sheets = self.swarm()?.sheets();
        let turned = sheets.iter().find(|sheet| Some(sheet.round) == self.sheet);
        turned.or(sheets.last()).copied()
    }

    /// Makes the blocks of [`Self::sheet`]; another round's is read from its top.
    fn lay_out(&mut self) {
        let (round, paper) = self
            .sheet()
            .map_or((0, ""), |sheet| (sheet.round, sheet.text));
        if self.blocks.0 != paper {
            self.blocks = Rc::new((paper.to_owned(), markdown::blocks(paper)));
        }
        if self.shown != round {
            self.shown = round;
            self.paper.set_offset(Default::default());
            if self.selection.ids().next() == Some(PAPER) {
                self.selection.clear();
            }
        }
    }

    fn turn_sheet(&mut self, round: usize, cx: &mut Context<Self>) {
        self.sheet = Some(round);
        self.lay_out();
        cx.notify();
    }

    /// What became of what was said: taken, it leaves the box, what was typed since staying there;
    /// else it is still there, with the reason.
    pub fn told(&mut self, result: Result<(), String>, cx: &mut Context<Self>) {
        let Some(sent) = self.sending.take() else {
            return;
        };
        match result {
            Ok(()) => {
                let now = self.input.read(cx).text().to_owned();
                if let Some(since) = now.strip_prefix(&sent) {
                    let since = since.trim_start().to_owned();
                    self.input.update(cx, |input, cx| input.set_text(since, cx));
                }
                self.list.set_follow_mode(gpui::FollowMode::Tail);
            }
            Err(why) => self.refused = Some(why),
        }
        cx.notify();
    }

    /// What became of a stop.
    pub fn stopped(&mut self, result: Result<(), String>, cx: &mut Context<Self>) {
        self.stopping = false;
        self.unstopped = result.err();
        cx.notify();
    }

    /// Where the bar under the table is, for what hangs from it.
    pub fn bar_at(&self) -> Rc<Cell<Bounds<Pixels>>> {
        self.bar.clone()
    }

    /// What the bar says once it is over, in the first words' tone: what was done last, else how
    /// it stands.
    pub fn says(&self) -> (String, String, Tone) {
        let Some(swarm) = self.swarm() else {
            return (String::new(), String::new(), Tone::Plain);
        };
        if let Some(why) = self.facts.unclosed.as_ref().filter(|_| !swarm.closed()) {
            return (why.clone(), String::new(), Tone::Bad);
        }
        if let Some(Sent { to, at, how }) = &self.facts.sent {
            return match how {
                How::Taken => {
                    let at = *at as i64;
                    let local = at + activity::local_offset(at);
                    let time = past_swarms_view::clock(local.rem_euclid(86_400));
                    (format!("Sent to {to}"), format!(" {time}"), Tone::Good)
                }
                How::Unsure => {
                    let rest = " corral can’t tell if it arrived. Check its pane.";
                    (format!("Sent to {to}."), rest.into(), Tone::Wait)
                }
                How::Not(why) => (format!("Not sent to {to}."), format!(" {why}"), Tone::Bad),
            };
        }
        if swarm.closed() {
            let rest = match self.closed_here {
                true => " You can find it again in Past Swarms.",
                false => " You can still read everything here.",
            };
            return ("Closed.".into(), rest.into(), Tone::Plain);
        }
        let (strong, rest) = swarm.over();
        let tone = if swarm.concluded() && !swarm.fruitless() {
            Tone::Good
        } else {
            Tone::Bad
        };
        (strong.into(), rest, tone)
    }

    /// [`Self::says`], in one line.
    pub fn stands(&self) -> String {
        let (strong, rest, _) = self.says();
        strong + &rest
    }

    fn swarm(&self) -> Option<&Swarm> {
        self.facts.swarm.as_deref()
    }

    fn messages(&self) -> &[Message] {
        self.swarm()
            .map(|swarm| swarm.messages.as_slice())
            .unwrap_or_default()
    }

    /// The lines at the board's end: one for each who is thinking, one for all when there are many.
    fn waiting_lines(&self) -> usize {
        let thinking = self.swarm().map_or(0, |swarm| swarm.thinking().len());
        if thinking > draw::MOST_THINKING {
            1
        } else {
            thinking
        }
    }

    /// Whether something can be typed: to those who discuss, or a follow-up once they are done. The
    /// last sets them to work again, so it is never typed into a box that is not on show.
    fn typing(&self, cx: &gpui::App) -> bool {
        self.swarm().is_some_and(Swarm::takes_words)
            || self.asks() && (self.page() == Page::Board || !self.narrow(cx))
    }

    /// Whether what is typed is a follow-up.
    fn asks(&self) -> bool {
        !self.facts.closing && self.swarm().is_some_and(Swarm::takes_question)
    }

    /// What the page shows.
    fn page(&self) -> Page {
        let paper = self.swarm().filter(|swarm| swarm.paper().is_some());
        match self.page {
            Some(Page::Paper) if paper.is_none() => Page::Table,
            Some(page) => page,
            None if paper.is_some_and(|swarm| !swarm.live()) => Page::Paper,
            None => Page::Table,
        }
    }

    /// Opening from the Inbox leaves the board for the result, or the table without one.
    pub fn default_page(&mut self, cx: &mut Context<Self>) {
        (self.page, self.sheet) = (None, None);
        self.lay_out();
        cx.notify();
    }

    fn turn(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = Some(page);
        cx.notify();
    }

    fn open(&mut self, agent: &str, cx: &mut Context<Self>) {
        cx.emit(SwarmEvent::Open(agent.to_owned()));
    }

    fn ask(&mut self, ending: Option<Ending>, cx: &mut Context<Self>) {
        (self.asking, self.unstopped) = (ending, None);
        cx.notify();
    }

    /// Asked once more, and yes.
    fn end(&mut self, ending: Ending, cx: &mut Context<Self>) {
        self.asking = None;
        cx.emit(match ending {
            Ending::Stop => {
                (self.stopping, self.unstopped) = (true, None);
                SwarmEvent::Stop
            }
            Ending::Close => SwarmEvent::Close,
        });
        cx.notify();
    }

    fn send(&mut self, cx: &mut Context<Self>) {
        let text = self.input.read(cx).text().to_owned();
        if !self.typing(cx) || self.sending.is_some() || text.trim().is_empty() {
            return;
        }
        (self.sending, self.refused) = (Some(text.clone()), None);
        self.question = self.asks();
        cx.emit(match self.question {
            true => SwarmEvent::Ask(text),
            false => SwarmEvent::Tell(text),
        });
        cx.notify();
    }

    fn enter(&mut self, _: &chat_view::SendMessage, _: &mut Window, cx: &mut Context<Self>) {
        if self.input.read(cx).composing() {
            return;
        }
        if !self.take_name(cx) {
            self.send(cx);
        }
    }

    fn tab(&mut self, _: &TakeName, _: &mut Window, cx: &mut Context<Self>) {
        self.take_name(cx);
    }

    fn escape(&mut self, _: &chat_view::Escape, _: &mut Window, cx: &mut Context<Self>) {
        if self.input.read(cx).composing() {
        } else if let Some(names) = self.names.as_mut().filter(|names| !names.shut) {
            names.shut = true;
            cx.notify();
        } else if self.asking.is_some() {
            self.ask(None, cx);
        }
    }

    /// The `@` the cursor is after with part of a name or nothing, and those it can be.
    fn named(&self, cx: &gpui::App) -> Option<(usize, Vec<&swarm::Member>)> {
        let input = self.input.read(cx);
        if !self.typing(cx) || input.selected() || input.composing() {
            return None;
        }
        let before = input.text().get(..input.cursor())?;
        let at = before.rfind('@')?;
        let part = before[at + 1..].to_lowercase();
        let fits = |name: &str| name.to_lowercase().starts_with(&part);
        let seats = self.swarm()?.seats();
        let found: Vec<_> = seats
            .into_iter()
            .filter(|member| fits(member.name()) || fits(&member.id))
            .collect();
        (!found.is_empty()).then_some((at, found))
    }

    /// The list of names as it is now: which one is chosen, and them.
    fn names(&self, cx: &gpui::App) -> Option<(usize, usize, Vec<&swarm::Member>)> {
        let (at, found) = self.named(cx)?;
        let chosen = match self.names {
            Some(names) if names.at == at && names.shut => return None,
            Some(names) if names.at == at => names.chosen.min(found.len() - 1),
            _ => 0,
        };
        Some((at, chosen, found))
    }

    fn step_name(&mut self, by: isize, cx: &mut Context<Self>) -> bool {
        let Some((at, chosen, found)) = self.names(cx) else {
            return false;
        };
        let count = found.len() as isize;
        let chosen = (chosen as isize + by).rem_euclid(count) as usize;
        self.names = Some(Names {
            at,
            chosen,
            shut: false,
        });
        cx.notify();
        true
    }

    /// Puts the name chosen after the `@`, as ranch knows it. Whether the list was open.
    fn take_name(&mut self, cx: &mut Context<Self>) -> bool {
        let Some((at, chosen, found)) = self.names(cx) else {
            return false;
        };
        let id = found[chosen].id.clone();
        self.put_name(at, &id, cx);
        true
    }

    fn put_name(&mut self, at: usize, id: &str, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| {
            input.put(at..input.cursor(), &format!("@{id} "), cx)
        });
        self.names = None;
        cx.notify();
    }

    /// To the message `n`, which stands out for a moment.
    pub fn jump(&mut self, n: usize, cx: &mut Context<Self>) {
        let Some(at) = self.messages().iter().position(|message| message.n == n) else {
            return;
        };
        // Beside the conclusion the board is on show already, where there is room for both.
        if self.narrow(cx) {
            self.page = Some(Page::Board);
        }
        self.list.scroll_to(ListOffset {
            item_ix: at,
            offset_in_item: px(0.0),
        });
        // With some of what came before it.
        self.list
            .scroll_by(-self.list.viewport_bounds().size.height * 0.3);
        self.jumps += 1;
        let jump = self.jumps;
        self.flash = Some((n, jump));
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FLASH).await;
            let _ = this.update(cx, |this, cx| {
                if this.flash == Some((n, jump)) {
                    this.flash = None;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// What can be selected at `place`: a message, or the conclusion after them all.
    fn place(&self, id: &str) -> Option<usize> {
        let messages = self.messages();
        match id {
            PAPER => Some(messages.len()),
            _ => messages.iter().position(|m| m.n.to_string() == id),
        }
    }

    fn pieces(&self, at: usize) -> Vec<(String, char)> {
        let messages = self.messages();
        match messages.get(at) {
            Some(message) => vec![(message.text.clone(), '\n')],
            None if at == messages.len() => chat_text::pieces(&self.blocks.1),
            None => Vec::new(),
        }
    }

    /// The number of the message named right under `position`.
    fn number_at(&self, position: gpui::Point<Pixels>) -> Option<usize> {
        let spot = self.drawn.under(position);
        let spot = spot.or_else(|| self.written.under(position))?;
        let swarm = self.swarm()?;
        let (text, _) = self
            .pieces(self.place(&spot.item)?)
            .into_iter()
            .nth(spot.piece)?;
        let marks = swarm::marks(&text, &swarm.members, swarm.read());
        marks.into_iter().find_map(|(range, mark)| match mark {
            Mark::Message(n) if range.contains(&spot.at) => Some(n),
            _ => None,
        })
    }

    /// The mouse pressed on something said: selects from there, twice a word, three times all of
    /// the paragraph. `paper`: in the conclusion.
    fn press(&mut self, event: &MouseDownEvent, paper: bool, cx: &mut Context<Self>) {
        let had = self.selection.clear();
        self.pressed = self.number_at(event.position);
        self.input.update(cx, |input, cx| input.unselect(cx));
        let drawn = if paper { &self.written } else { &self.drawn };
        if let Some(spot) = drawn.spot(event.position) {
            let at = self.place(&spot.item);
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
        let over = self.number_at(event.position).is_some();
        if over != self.over {
            self.over = over;
            cx.notify();
        }
        if !self.selection.dragging {
            return;
        }
        if event.pressed_button != Some(MouseButton::Left) {
            self.selection.dragging = false;
            return;
        }
        let paper = self.selection.ids().next() == Some(PAPER);
        if !paper {
            // Near an edge the board comes along.
            let seen: Bounds<Pixels> = self.list.viewport_bounds();
            let edge = px(28.0);
            if event.position.y < seen.top() + edge {
                self.list.scroll_by(-edge);
            } else if event.position.y > seen.bottom() - edge {
                self.list.scroll_by(edge);
            }
        }
        // Not from the board into the conclusion beside it, nor back.
        let drawn = if paper { &self.written } else { &self.drawn };
        let spot: Option<Spot> = drawn.spot(event.position);
        if spot.is_some_and(|spot| self.selection.drag(spot)) {
            cx.notify();
        }
    }

    fn release(&mut self, event: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.selection.dragging = false;
        let pressed = self.pressed.take();
        if let Some(n) = pressed
            && self.selection.is_empty()
            && self.number_at(event.position) == Some(n)
        {
            self.jump(n, cx);
        }
    }

    /// ⌘C: what is selected of what was said, else the box's own.
    fn copy(&mut self, _: &menu::Copy, _: &mut Window, cx: &mut Context<Self>) {
        if self.selection.is_empty() || self.input.read(cx).selected() {
            return;
        }
        let words = self
            .selection
            .copied(|id| self.place(id), |at| self.pieces(at));
        if !words.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(words));
            cx.stop_propagation();
        }
    }

    /// The agents of this swarm the tab shows beside the page.
    fn beside(&self) -> HashSet<&str> {
        self.facts.beside.iter().map(String::as_str).collect()
    }
}
