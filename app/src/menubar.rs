//! What paddock shows in the menu bar (DESIGN §13 P5-217), worked out apart from AppKit and drawing
//! so it can be tested: what stands by the icon, what the panel under it lists and in what order,
//! where on which screen it opens, and when a click on the icon only closed it. Everything it says
//! of the agents comes from `overview.rs`, so it never disagrees with the Overview. The icon is
//! `menubar_item.rs`'s, the drawing `menubar_view.rs`'s.
use crate::{
    overview::{self, Page, State, Who},
    quota::Limit,
};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

/// How the icon stands in the menu bar.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Icon {
    #[default]
    Plain,
    /// With how many need the user beside it.
    Count(String),
    /// This Mac's corral cannot be read: what is known may be old.
    Faded,
}

/// The icon while `needs` agents wait for the user or are in error; `unread` when this Mac's corral
/// cannot be read.
pub fn icon(needs: usize, unread: bool) -> Icon {
    match needs {
        _ if unread => Icon::Faded,
        0 => Icon::Plain,
        1..=9 => Icon::Count(needs.to_string()),
        _ => Icon::Count("9+".into()),
    }
}

/// Whether there is an icon at all: Settings has it on, and this is no test run
/// (`PADDOCK_NO_ACTIVATE`), which would put a second one in the user's menu bar.
pub fn wanted(on: bool, test_run: bool) -> bool {
    on && !test_run
}

/// Where a row of the panel goes.
#[derive(Clone, Debug, PartialEq)]
pub enum Go {
    /// The agent's pane.
    Agent(Who),
    /// The pictures to look at in this folder (P5-221).
    Look(PathBuf),
    /// The Overview, from the line for those working that are not listed.
    More,
    /// The Overview, from the foot.
    Overview,
}

/// Someone waiting.
#[derive(Clone, Debug, PartialEq)]
pub struct Asking {
    /// `None` when it is corral that cannot be read: there is no pane to go to; and for pictures.
    pub who: Option<Who>,
    /// The folder of the pictures to look at (P5-221).
    pub look: Option<PathBuf>,
    pub label: String,
    pub error: bool,
    pub time: String,
    pub question: String,
    /// `+2 more` when it asks more than that, or how many pictures there are.
    pub more: String,
    /// The command to approve, or what went wrong, in one line.
    pub code: Option<String>,
    /// corral cut what it asks short.
    pub cut: bool,
}

impl Asking {
    /// Where it leads, if anywhere.
    pub fn go(&self) -> Option<Go> {
        let agent = self.who.clone().map(Go::Agent);
        agent.or_else(|| self.look.clone().map(Go::Look))
    }
}

/// An agent with a new reply, or at work.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub who: Who,
    pub state: State,
    /// Its task's id, or its name when it has none.
    pub name: String,
    /// `name` is the id of a task, whose title follows.
    pub task: bool,
    /// The task's title, or what it is busy with; empty when nothing says.
    pub title: String,
    /// For how long, and that nothing has come out of it.
    pub time: String,
    /// How its last reply opens, for a new one.
    pub reply: String,
}

/// What the panel shows, from the top down.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Panel {
    pub sentence: Vec<(String, Option<State>)>,
    /// The smaller line under it; empty for none.
    pub under: String,
    pub asks: Vec<Asking>,
    pub replies: Vec<Line>,
    pub working: Vec<Line>,
    /// How many more are at work than are listed.
    pub more: usize,
    pub idle: usize,
    /// What is left of the agents' limits (P5-224); only to be seen, so none of the [`Self::ways`].
    pub limits: Vec<Limit>,
}

/// The most lines those at work take, and with [`MANY`] or more waiting.
const ROOM: usize = 6;
const LESS_ROOM: usize = 3;
const MANY: usize = 3;

impl Panel {
    /// The panel for what the Overview says.
    pub fn of(page: &Page) -> Panel {
        let mut lines = Vec::new();
        for block in &page.blocks {
            let lead = |row| line(row, &block.name, "", "");
            lines.extend(block.lead.iter().map(lead));
            let under = |row| line(row, "", block.called(row), &format!(" in {}", block.name));
            lines.extend(block.rows.iter().map(under));
        }
        for machine in &page.machines {
            let on = format!(" on {}", machine.label);
            lines.extend(machine.rows.iter().map(|row| line(row, "", "", &on)));
        }
        let idle = lines.iter().filter(|line| line.state == State::Idle);
        let idle = idle.count();
        let (replies, mut working): (Vec<Line>, Vec<Line>) = lines
            .into_iter()
            .filter(|line| matches!(line.state, State::Reply | State::Working | State::Quiet))
            .partition(|line| line.state == State::Reply);
        // With many waiting fewer of the others fit; the rest are a click away in the Overview.
        let room = if page.asks.len() >= MANY {
            LESS_ROOM
        } else {
            ROOM
        };
        let mut more = 0;
        if working.len() > room {
            more = working.len() - (room - 1);
            working.truncate(room - 1);
        }
        Panel {
            sentence: page.sentence.pieces.clone(),
            under: page.sentence.brief.clone(),
            asks: page.asks.iter().map(asking).collect(),
            replies,
            working,
            more,
            idle,
            limits: page.limits.clone(),
        }
    }

    /// Everywhere the panel leads, from the top down.
    pub fn ways(&self) -> Vec<Go> {
        let asks = self.asks.iter().filter_map(Asking::go);
        let lines = self.replies.iter().chain(&self.working);
        asks.chain(lines.map(|line| Go::Agent(line.who.clone())))
            .chain((self.more > 0).then_some(Go::More))
            .chain([Go::Overview])
            .collect()
    }

    /// The way after `from`, or before it: round from the last to the first, and from the edge when
    /// `from` is not there, or no longer.
    pub fn next(&self, from: Option<&Go>, down: bool) -> Go {
        let mut ways = self.ways();
        let last = ways.len() - 1;
        let at = from.and_then(|from| ways.iter().position(|way| way == from));
        let next = match (at, down) {
            (None, true) => 0,
            (None, false) => last,
            (Some(at), true) => (at + 1) % ways.len(),
            (Some(at), false) => at.checked_sub(1).unwrap_or(last),
        };
        ways.swap_remove(next)
    }
}

fn asking(ask: &overview::Ask) -> Asking {
    let (question, more) = match ask.asks.split_first() {
        Some(((text, _), [])) => (text.clone(), String::new()),
        Some(((text, _), rest)) => (text.clone(), format!("+{} more", rest.len())),
        None => Default::default(),
    };
    let look = ask.look.as_ref();
    let more = look.map_or(more, |(_, small)| small.clone());
    Asking {
        who: ask.who.clone(),
        look: look.map(|(folder, _)| folder.clone()),
        label: ask.label.clone(),
        error: ask.error,
        time: ask.time.clone(),
        question,
        more,
        code: ask.code.as_ref().map(|code| {
            let line = code.split_whitespace().collect::<Vec<_>>().join(" ");
            if ask.cut { format!("{line}…") } else { line }
        }),
        cut: ask.cut,
    }
}

/// `row`'s line: a controller goes by its repository's name, `lead`, and says what it does, for its
/// session keeps the title it began with; another goes by its task, by its own
/// name where that is what it is `called`, or without a task by its name and `place`, where it is.
fn line(row: &overview::Row, lead: &str, called: &str, place: &str) -> Line {
    let named = |name: String| (name, false, row.topic.clone().unwrap_or_default());
    let (name, task, title) = match &row.id {
        // What it replied stands under its name.
        _ if !lead.is_empty() && row.state == State::Reply => {
            (lead.to_owned(), false, String::new())
        }
        _ if !lead.is_empty() => (lead.to_owned(), false, row.now.clone()),
        // Another machine's task files are not read: its name, and the machine.
        Some(id) if row.who.machine.is_some() => (id.clone(), true, format!("{}{place}", row.name)),
        Some(id) if called != id => (called.to_owned(), false, row.title.clone()),
        Some(id) if row.title.is_empty() => (id.clone(), true, row.name.clone()),
        Some(id) => (id.clone(), true, row.title.clone()),
        None => named(format!("{}{place}", row.name)),
    };
    Line {
        who: row.who.clone(),
        state: row.state,
        name,
        task,
        title,
        time: match row.state {
            State::Quiet => format!("{} {}", row.words, row.time).trim_end().to_owned(),
            _ => row.time.clone(),
        },
        reply: match row.state {
            State::Reply => row.now.clone(),
            _ => String::new(),
        },
    }
}

/// A rectangle as AppKit has them: from the lower left of the first screen, `y` upwards.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    fn right(&self) -> f64 {
        self.x + self.width
    }

    fn top(&self) -> f64 {
        self.y + self.height
    }

    pub fn holds(&self, (x, y): (f64, f64)) -> bool {
        // The topmost pixel row's `y` is the top itself.
        (self.x..self.right()).contains(&x) && y >= self.y && y <= self.top()
    }
}

/// A screen: all of it, and what its menu bar and Dock leave.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    pub id: u32,
    pub frame: Rect,
    pub visible: Rect,
}

/// Where the panel opens: on which screen, how far from its left and its top, and how tall it may
/// be there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub screen: u32,
    pub left: f64,
    pub top: f64,
    pub most: f64,
}

/// The room between the menu bar and the panel, and the least to a screen's edges.
const UNDER: f64 = 6.0;
const EDGE: f64 = 10.0;

/// Where a panel `width` wide opens for the icon at `icon`, its middle under the icon's, kept
/// inside the screen. AppKit gives one place for an icon every screen's menu bar shows, so a
/// `press` in another's bar, `bar` tall, counts there and stands for the icon. None without a
/// screen.
pub fn place(
    icon: Rect,
    press: (f64, f64),
    screens: &[Screen],
    bar: f64,
    width: f64,
) -> Option<Place> {
    let middle = (icon.x + icon.width / 2.0, icon.y + icon.height / 2.0);
    // Beside a notch the menu bar is taller, and over a full screen nothing is kept free for it.
    let height = |screen: &Screen| {
        let top = screen.frame.top();
        let its = screen.frame.holds(middle).then_some(top - icon.y);
        bar.max(top - screen.visible.top()).max(its.unwrap_or(0.0))
    };
    let pressed = screens
        .iter()
        .find(|screen| screen.frame.holds(press) && press.1 >= screen.frame.top() - height(screen));
    let its = screens.iter().find(|screen| screen.frame.holds(middle));
    let screen = pressed.or(its).or(screens.first())?;
    let over = if screen.frame.holds(middle) {
        middle.0
    } else {
        press.0
    };
    let left = (over - width / 2.0)
        .min(screen.frame.right() - EDGE - width)
        .max(screen.frame.x + EDGE);
    let top = height(screen) + UNDER;
    Some(Place {
        screen: screen.id,
        left: left - screen.frame.x,
        top,
        most: screen.frame.top() - top - screen.visible.y - EDGE,
    })
}

/// How long after the panel closed by itself a click on the icon is still the press that closed it.
const SAME_PRESS: Duration = Duration::from_millis(400);

/// Whether a click on the icon `now` only closed the panel: the press took the keyboard from it,
/// which closed it at `closed`, before the click was told.
pub fn only_closed(closed: Option<Instant>, now: Instant) -> bool {
    closed.is_some_and(|closed| now.duration_since(closed) < SAME_PRESS)
}
