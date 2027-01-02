//! A swarm's page (DESIGN §13 P5-265), as the mockup `docs/设计稿/P5-265-swarm页面/swarm.html` has
//! it: the table with everybody round it, the board with what was said and where the person says
//! something too, and the conclusion. It only shows what the window tells it ([`Facts`]) and asks
//! the window for the rest ([`SwarmEvent`]); `swarm_draw.rs` draws it.
//!
//! One split into groups (P5-279) has a small table for each of them on its page, after the mockup
//! `docs/设计稿/P5-279-swarm分组/swarm.html` (its 甲), and for each part a page like any other
//! swarm's, which is a [`SwarmView`] too: [`SwarmView::show_part`] turns to it. What its head lead
//! asks is answered in `swarm_asked.rs` (P5-279b).
//!
//! One that writes its task (P5-274b) has its parts where the others have the table, after the
//! mockup `docs/设计稿/P5-274b-圆桌上看分工/swarm.html` (its 甲), and its lead's report in the place
//! of the board once it is over: `swarm_desk.rs` and `swarm_build_draw.rs`.
use crate::{
    activity,
    chat_text::{self, Drawn, Selection, Spot},
    chat_view, markdown, menu, past_swarms_view,
    swarm::{self, Doing, Mark, Message, Refusal, Scope, Sheet, Swarm, Tone},
    swarm_build::{self, Decision},
    swarm_groups::{self, TOP, Waits},
    swarm_pick::{Picks, Whose},
    swarm_roster::Kinds,
    swarm_send_view::{How, Sent},
    swarm_time::Line,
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
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashMap, HashSet},
    rc::Rc,
    time::Duration,
};

#[path = "swarm_asked.rs"]
mod asked;
#[path = "swarm_desk.rs"]
mod desk;
#[path = "swarm_draw.rs"]
mod draw;

use asked::{Answer, AskedView};
use desk::Desk;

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
/// The same for a split one: in its overview, and once the leads meet.
const SAY_ALL: &str = "Say something to every group";
const SAY_LEADS: &str = "Say something to the leads";
/// And for one that writes, where it is the lead's unless somebody is named.
const SAY_LEAD: &str = "Say something to the lead, or @ one of them";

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

impl Trouble {
    pub fn of(refusal: Refusal) -> Trouble {
        if refusal.no_swarm() {
            Trouble::Old
        } else if refusal.no_such() {
            Trouble::NoSuch
        } else {
            Trouble::Unread(refusal.message)
        }
    }
}

/// What the window knows of a part of a split swarm by that part's own board.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub swarm: Option<Rc<Swarm>>,
    pub trouble: Option<Trouble>,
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
    /// The parts of a split one by `g1` or `top`, those that were read, and the number of each
    /// group's last message, for those who mean one by it (P5-279).
    pub parts: BTreeMap<String, Part>,
    pub lasts: Vec<usize>,
    /// For the leads' page, all of the swarm: what their meeting waits for is told of there.
    pub whole: Option<Rc<Swarm>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SwarmEvent {
    /// Show this agent, by its name in corral.
    Open(String),
    Tell(String),
    /// A follow-up, now that there is a conclusion (P5-271).
    Ask(String),
    /// The answer to the head lead's question of this number (P5-279b).
    Answer(usize, String),
    /// What the user decided about one that writes (P5-274b).
    Decide(Decision),
    /// Find out which kinds there are to write (P5-285).
    Kinds,
    Stop,
    Close,
    /// Choose an agent to send what it came to.
    Send,
    /// Look again, after there was nothing to read.
    Again,
    /// Any of these of a part of it, `g1` or `top`, alone.
    In(String, Box<SwarmEvent>),
}

/// To a group's page, from another part's: at the message of this number, if one is meant.
struct Cited {
    group: usize,
    n: Option<usize>,
}

/// One of the pages of a split swarm, for the switch in its pane's header.
#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    /// None for the overview.
    pub part: Option<String>,
    pub name: String,
    /// The same where there is little room.
    pub short: String,
    /// How it stands.
    pub tone: Tone,
    pub on: bool,
    /// There is nothing to turn to yet.
    pub off: bool,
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
    /// What the head lead asks; the leads' page has that of the whole.
    asked: Entity<AskedView>,
    /// What the page of one that writes keeps besides.
    desk: Desk,
    /// The keyboard was in one of its boxes that is done with: it stays out of the board's box
    /// for a while, for the rest of an answer would be said to all there.
    resting: Option<Subscription>,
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
    /// The lines the list has, and how many lines of who is thinking came with them.
    listed: Vec<Line>,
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
    pressed: Option<Mark>,
    over: bool,
    /// The message jumped to, and which jump it was.
    flash: Option<(usize, usize)>,
    jumps: usize,
    /// How large the page was last drawn.
    room: Rc<Cell<Size<Pixels>>>,
    /// What its box says while it is empty.
    prompt: String,
    /// The message to go to once it is there.
    wanted: Option<usize>,
    /// The pages of a split one's parts turned to so far, by `g1` or `top`, and the one on show:
    /// without, the overview is.
    parts: HashMap<String, Entity<SwarmView>>,
    part: Option<String>,
    /// How far the overview is scrolled, and the latest of each group.
    tables: ScrollHandle,
    latest: ScrollHandle,
    _typing: Subscription,
}

impl EventEmitter<SwarmEvent> for SwarmView {}
impl EventEmitter<Cited> for SwarmView {}

impl Focusable for SwarmView {
    /// The box, or an answer begun before; while nothing can be said the page itself.
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        if let Some(part) = self.part_shown() {
            return part.read(cx).focus_handle(cx);
        }
        if let Some(held) = self.asked.read(cx).held(cx) {
            return held;
        }
        match self.typing(cx) && self.resting.is_none() {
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
        let asked = cx.new(|_| AskedView::new(theme.clone()));
        cx.observe(&asked, |_, _, cx| cx.notify()).detach();
        cx.subscribe(&asked, |_, _, Answer(n, text), cx| {
            cx.emit(SwarmEvent::Answer(*n, text.clone()));
        })
        .detach();
        let desk = Desk::new(self::colors(&theme), cx);
        SwarmView {
            id,
            theme,
            mono,
            desk,
            facts: Facts::default(),
            focus: cx.focus_handle(),
            input,
            typed: ScrollHandle::new(),
            sending: None,
            refused: None,
            question: false,
            asked,
            resting: None,
            names: None,
            asking: None,
            stopping: false,
            unstopped: None,
            closed_here: false,
            bar: Rc::default(),
            page: None,
            sheet: None,
            list,
            listed: Vec::new(),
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
            prompt: SAY.into(),
            wanted: None,
            parts: HashMap::new(),
            part: None,
            tables: ScrollHandle::new(),
            latest: ScrollHandle::new(),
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

    /// Where the head lead's question `n` is answered.
    #[cfg(test)]
    pub fn answer(&self, n: usize, cx: &gpui::App) -> Option<Entity<TextInput>> {
        self.asked.read(cx).input(n).cloned()
    }

    /// The message that stands out with its arrow, and how many lines the board has.
    #[cfg(test)]
    pub fn lit(&self) -> Option<usize> {
        self.desk.lit
    }

    #[cfg(test)]
    pub fn lines(&self) -> usize {
        self.listed.len()
    }

    /// Whether the head lead's questions are on the page it is turned to.
    pub fn shows_questions(&self) -> bool {
        self.part().is_none_or(|part| part == TOP)
    }

    /// Puts the keyboard where the question that waits for the user is answered, if there is one.
    pub fn answer_first(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(first) = self.asked.read(cx).first(cx) {
            window.focus(&first, cx);
        }
    }

    /// What became of the answer to the question `n`.
    pub fn answered(&mut self, n: usize, result: Result<(), String>, cx: &mut Context<Self>) {
        (self.asked).update(cx, |asked, cx| asked.answered(n, result, cx));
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
        self.focus.contains_focused(window, cx)
            || input.is_focused(window)
            // The leads' page has it only for the whole.
            || self.facts.whole.is_none() && self.asked.read(cx).focused(window, cx)
            || (self.parts.values()).any(|part| part.read(cx).focused(window, cx))
    }

    /// The part on show of a split one, `g1` or `top`; none for the overview.
    pub fn part(&self) -> Option<&str> {
        self.part.as_deref()
    }

    /// The page of the part `part`, if it was turned to.
    pub fn part_page(&self, part: &str) -> Option<&Entity<SwarmView>> {
        self.parts.get(part)
    }

    fn part_shown(&self) -> Option<&Entity<SwarmView>> {
        self.parts.get(self.part.as_deref()?)
    }

    /// Turns to a part of a split one, or to all of it.
    pub fn show_part(&mut self, part: Option<&str>, cx: &mut Context<Self>) {
        if let Some(part) = part
            && !self.parts.contains_key(part)
        {
            self.make_part(part.to_owned(), cx);
        }
        self.part = part.map(str::to_owned);
        cx.notify();
    }

    fn make_part(&mut self, part: String, cx: &mut Context<Self>) {
        let (id, theme, mono) = (self.id.clone(), self.theme.clone(), self.mono.clone());
        let view = cx.new(|cx| SwarmView::new(format!("{id}/{part}"), theme, mono, cx));
        let (facts, room) = (self.part_facts(&part), self.room.get());
        let asked = (part == TOP).then(|| self.asked.clone());
        view.update(cx, |view, cx| {
            view.room.set(room);
            if let Some(asked) = asked {
                view.asked = asked;
            }
            view.tell(facts, cx);
        });
        let of = part.clone();
        cx.subscribe(&view, move |_, _, event: &SwarmEvent, cx| {
            cx.emit(SwarmEvent::In(of.clone(), Box::new(event.clone())));
        })
        .detach();
        cx.subscribe(&view, |this, _, cited: &Cited, cx| this.cite(cited, cx))
            .detach();
        self.parts.insert(part, view);
    }

    /// What a part's page is told: its own board, or until that was read what the whole says of it.
    fn part_facts(&self, part: &str) -> Facts {
        let own = self.facts.parts.get(part).cloned().unwrap_or_default();
        let alone = || {
            let whole = self.swarm()?;
            let group = whole.parts().find(|group| group.part() == part)?;
            group.alone(whole).map(Rc::new)
        };
        Facts {
            swarm: own.swarm.or_else(alone),
            // With the whole out of reach, what is known of its parts is as old.
            trouble: own.trouble.or_else(|| self.facts.trouble.clone()),
            doings: self.facts.doings.clone(),
            beside: self.facts.beside.clone(),
            closing: self.facts.closing,
            now: self.facts.now,
            lasts: match part {
                TOP => self.facts.lasts.clone(),
                _ => Vec::new(),
            },
            whole: self.facts.swarm.clone().filter(|_| part == TOP),
            ..Facts::default()
        }
    }

    /// The pages there are to turn to; none for a swarm at one table.
    pub fn tabs(&self) -> Vec<Tab> {
        let Some(swarm) = self.swarm().filter(|swarm| swarm.grouped()) else {
            return Vec::new();
        };
        let on = self.part();
        let all = Tab {
            part: None,
            name: "All".into(),
            short: "All".into(),
            tone: Tone::Plain,
            on: on.is_none(),
            off: false,
        };
        let groups = swarm.groups().iter().map(|group| {
            let (part, name) = (group.part(), group.name().to_owned());
            Tab {
                part: Some(part.into()),
                short: swarm_groups::number(part).map_or(name.clone(), |n| n.to_string()),
                name,
                tone: swarm.says_of(group).1,
                on: on == Some(part),
                off: false,
            }
        });
        let meeting = swarm.meeting.as_ref();
        let leads = Tab {
            part: Some(TOP.into()),
            name: "Leads".into(),
            short: "Leads".into(),
            tone: meeting.map_or(Tone::Plain, |meeting| swarm.says_of(meeting).1),
            on: on == Some(TOP),
            off: meeting.is_none(),
        };
        [all].into_iter().chain(groups).chain([leads]).collect()
    }

    /// To what one part of it means of another.
    fn cite(&mut self, cited: &Cited, cx: &mut Context<Self>) {
        let part = format!("g{}", cited.group);
        self.show_part(Some(&part), cx);
        if let (Some(view), Some(n)) = (self.parts.get(&part), cited.n) {
            view.update(cx, |view, cx| {
                view.wanted = Some(n);
                view.reach(cx);
            });
        }
    }

    /// To the page of a group, here or through the page this is a part of.
    fn turn_to(&mut self, cited: Cited, cx: &mut Context<Self>) {
        match self.id.contains('/') {
            true => cx.emit(cited),
            false => self.cite(&cited, cx),
        }
    }

    /// To the message wanted, if it is there by now.
    fn reach(&mut self, cx: &mut Context<Self>) {
        let there = |n: &mut usize| self.messages().iter().any(|message| message.n == *n);
        let mut wanted = self.wanted;
        if let Some(n) = wanted.take_if(there) {
            self.jump(n, cx);
        }
        self.wanted = wanted;
    }

    /// The swarm whose board shows beside the table: of a split one the leads', once they meet.
    fn on_board(&self) -> Option<&Rc<Swarm>> {
        let own = self.facts.swarm.as_ref()?;
        match (own.grouped(), &own.meeting) {
            (false, _) => Some(own),
            (true, Some(_)) => self.facts.parts.get(TOP)?.swarm.as_ref(),
            (true, None) => None,
        }
    }

    /// What the leads wait for, on the page of the whole and on theirs.
    fn waits(&self) -> Option<Waits<'_>> {
        self.facts.whole.as_deref().or(self.swarm())?.waits()
    }

    /// What the names and the numbers mean in `message` of the board, or in the conclusion.
    fn scope(&self, message: Option<&Message>) -> Scope<'_> {
        let board = self.on_board();
        let own = Scope {
            members: board.map_or(&[], |board| &board.members),
            user: self.desk.timed,
            last: board.map_or(0, |board| board.read()),
            of: None,
            groups: &self.facts.lasts,
        };
        // A group's own conclusion goes by the numbers of its own board.
        let group = match message {
            Some(message) if message.role == "conclusion" => swarm_groups::number(&message.from),
            Some(_) => None,
            // With no meeting the whole's is that of the one group that had one.
            None => self.swarm().and_then(|swarm| {
                let mut groups = swarm.groups().iter().filter(|_| swarm.meeting.is_none());
                let one = groups.find(|group| group.has_conclusion)?;
                swarm_groups::number(one.part())
            }),
        };
        match group {
            Some(group) => Scope {
                members: &[],
                last: (self.facts.lasts.get(group - 1))
                    .copied()
                    .unwrap_or_default(),
                of: Some(group),
                ..own
            },
            None => own,
        }
    }

    /// What its box says while it is empty: for whom it is.
    fn prompt(&self) -> String {
        let Some(swarm) = self.swarm() else {
            return self.prompt.clone();
        };
        match swarm.part() {
            _ if swarm.takes_question() => ASK.into(),
            Some(TOP) => SAY_LEADS.into(),
            Some(group) => {
                let name = swarm::name(group);
                format!("Say something to {name}, or @ one of them")
            }
            None if swarm.meeting.is_some() => SAY_LEADS.into(),
            None if swarm.grouped() => SAY_ALL.into(),
            None if swarm.builds() => SAY_LEAD.into(),
            None => SAY.into(),
        }
    }

    pub fn restyle(&mut self, theme: Rc<Theme>, mono: Font, cx: &mut Context<Self>) {
        (self.theme, self.mono) = (theme, mono);
        let colors = colors(&self.theme);
        self.input
            .update(cx, |field, cx| field.set_colors(colors, cx));
        let colors = self::colors(&self.theme);
        (self.desk.words).update(cx, |field, cx| field.set_colors(colors, cx));
        let theme = self.theme.clone();
        (self.asked).update(cx, |asked, cx| asked.restyle(theme, cx));
        for part in self.parts.values() {
            let (theme, mono) = (self.theme.clone(), self.mono.clone());
            part.update(cx, |part, cx| part.restyle(theme, mono, cx));
        }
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
        self.ask_changed(&facts, cx);
        self.facts = facts;
        let prompt = self.prompt();
        if prompt != self.prompt {
            let words = prompt.clone();
            self.input
                .update(cx, |input, cx| input.set_placeholder(words, cx));
            self.prompt = prompt;
        }
        self.list_lines();
        let count = self.listed.len();
        let waits = self.waiting_lines();
        if waits != self.waits {
            self.list.splice(count..count + 1, 1);
            self.waits = waits;
        }
        self.lay_out();
        let asks = |swarm: &Rc<Swarm>| swarm.grouped() || swarm.builds();
        if let Some(swarm) = self.facts.swarm.clone().filter(asks) {
            let now = self.facts.now;
            (self.asked).update(cx, |asked, cx| asked.tell(&swarm, now, cx));
        }
        for (part, view) in &self.parts {
            let facts = self.part_facts(part);
            view.update(cx, |view, cx| view.tell(facts, cx));
        }
        self.reach(cx);
        cx.notify();
    }

    /// Gives the list the lines there are now. Each that is new goes in where it belongs, which may
    /// be before others, and those on show stay where they are.
    fn list_lines(&mut self) {
        let (now, timed) = match self.on_board() {
            Some(board) => (board.lines(), board.timed()),
            None => (Vec::new(), false),
        };
        if now != self.listed {
            for at in (0..self.listed.len()).rev() {
                if !now.contains(&self.listed[at]) {
                    self.list.splice(at..at + 1, 0);
                    self.listed.remove(at);
                }
            }
            for (at, line) in now.into_iter().enumerate() {
                if self.listed.get(at) != Some(&line) {
                    self.list.splice(at..at, 1);
                    self.listed.insert(at, line);
                }
            }
        }
        if timed != self.desk.timed {
            self.desk.timed = timed;
            self.list.remeasure();
        }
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
        let clock = |at: f64| {
            let at = at as i64;
            let local = at + activity::local_offset(at);
            past_swarms_view::clock(local.rem_euclid(86_400))
        };
        if let Some(Sent { to, at, how }) = &self.facts.sent {
            let (strong, rest, tone) = match how {
                How::Taken => {
                    let time = clock(*at);
                    (format!("Sent to {to}"), format!(" {time}"), Tone::Good)
                }
                How::Unsure => {
                    let rest = " corral can’t tell if it arrived. Check its pane.";
                    (format!("Sent to {to}."), rest.into(), Tone::Wait)
                }
                How::Not(why) => (format!("Not sent to {to}."), format!(" {why}"), Tone::Bad),
            };
            // To whom one that wrote went is still of use once it is closed.
            let rest = match swarm.builds() && swarm.closed() {
                true => format!("{}. The swarm is closed.", rest.trim_end_matches('.')),
                false => rest,
            };
            return (strong, rest, tone);
        }
        if swarm.builds() {
            let (strong, mut rest, tone) = swarm.goes_on(clock);
            if swarm.closed() {
                rest += " The swarm is closed.";
            }
            return (strong, rest, tone);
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

    /// What is on the board.
    fn messages(&self) -> &[Message] {
        self.on_board()
            .map(|swarm| swarm.messages.as_slice())
            .unwrap_or_default()
    }

    /// The lines at the board's end: one for each who is thinking, one for all when there are many.
    fn waiting_lines(&self) -> usize {
        // Of one that writes its parts say who is at what.
        let board = self.on_board().filter(|swarm| !swarm.builds());
        let thinking = board.map_or(0, |swarm| swarm.thinking().len());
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
        // The report of one that wrote says more than its conclusion: it is there without one.
        if let Some(swarm) = self.swarm().filter(|swarm| swarm.builds()) {
            return match self.page {
                Some(Page::Paper) if swarm.live() => Page::Table,
                Some(page) => page,
                None if swarm.live() => Page::Table,
                None => Page::Paper,
            };
        }
        match self.page {
            Some(Page::Paper) if paper.is_none() => Page::Table,
            Some(page) => page,
            None if paper.is_some_and(|swarm| !swarm.live()) => Page::Paper,
            // Where it is answered, when there is not room for both.
            None if matches!(self.waits(), Some(Waits::User(_))) => Page::Board,
            None => Page::Table,
        }
    }

    /// Opening from the Inbox leaves the board for the result, or the table without one.
    pub fn default_page(&mut self, cx: &mut Context<Self>) {
        (self.page, self.sheet, self.part) = (None, None, None);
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
        } else if self.desk.picking.is_some() {
            self.hang_kinds(None, cx);
        } else if self.asking.is_some() {
            self.ask(None, cx);
        } else if self.desk.stopping.is_some() {
            self.ask_one(None, cx);
        } else if self.desk.limits {
            self.hang_limits(false, cx);
        } else if self.desk.lit.is_some() {
            self.light(None, cx);
        }
    }

    /// The `@` the cursor is after with part of a name or nothing, and those it can be.
    fn named(&self, cx: &gpui::App) -> Option<(usize, Vec<&swarm::Member>)> {
        let input = self.input.read(cx);
        let answering = self.asked.read(cx).held(cx).is_some();
        if answering || !self.typing(cx) || input.selected() || input.composing() {
            return None;
        }
        let before = input.text().get(..input.cursor())?;
        let at = before.rfind('@')?;
        let part = before[at + 1..].to_lowercase();
        let fits = |name: &str| name.to_lowercase().starts_with(&part);
        let board = self.on_board()?;
        let gone = |member: &&swarm::Member| board.builds() && !member.here();
        let found: Vec<_> = (board.seats().into_iter())
            .filter(|member| !gone(member))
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
        let said = self.messages().iter().position(|message| message.n == n);
        let line = |said| {
            self.listed
                .iter()
                .position(|line| *line == Line::Said(said))
        };
        let Some(at) = said.and_then(line) else {
            return;
        };
        // Beside the conclusion the board is on show already, where there is room for both; but the
        // report of one that wrote is in its place.
        let report = self.page() == Page::Paper && self.swarm().is_some_and(Swarm::builds);
        if self.narrow(cx) || report {
            self.page = Some(Page::Board);
        }
        self.desk.lit = self.desk.timed.then_some(n);
        let board = self.list.viewport_bounds();
        let shown = self.list.bounds_for_item(at).is_some_and(|line| {
            self.desk.timed && line.top() >= board.top() && line.bottom() <= board.bottom()
        });
        if !shown {
            self.list.scroll_to(ListOffset {
                item_ix: at,
                offset_in_item: px(0.0),
            });
        }
        // With some of what came before it; how tall that is need not be known yet, and then it would
        // go past it.
        if !self.desk.timed {
            self.list.scroll_by(-board.size.height * 0.3);
        }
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

    /// The number of a message right under `position`.
    fn number_at(&self, position: gpui::Point<Pixels>) -> Option<Mark> {
        let spot = self.drawn.under(position);
        let spot = spot.or_else(|| self.written.under(position))?;
        let at = self.place(&spot.item)?;
        let (text, _) = self.pieces(at).into_iter().nth(spot.piece)?;
        let marks = swarm::marks_in(&text, self.scope(self.messages().get(at)));
        let mut marks = marks
            .into_iter()
            .filter(|(range, _)| range.contains(&spot.at));
        let (_, mark) = marks.next()?;
        matches!(mark, Mark::Message(_) | Mark::Elsewhere(..)).then_some(mark)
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
        if pressed.is_none()
            || !self.selection.is_empty()
            || self.number_at(event.position) != pressed
        {
            return;
        }
        match pressed {
            Some(Mark::Message(n)) => self.jump(n, cx),
            Some(Mark::Elsewhere(group, n)) => self.turn_to(Cited { group, n: Some(n) }, cx),
            _ => {}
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
