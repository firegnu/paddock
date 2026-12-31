//! The Overview (DESIGN §13 P5-216): every agent at a glance over the whole window, by the
//! approved mock-up (`docs/设计稿/P5-216-总览页/day.html`): a sentence, who waits, and a line for
//! each agent with its last six hours. What it says is `overview.rs`'s; here it opens and closes
//! as the window's other popups do, gives the keyboard back, and is laid out and drawn. It only
//! shows and goes to panes. Nothing of it is drawn or read while it is closed.
use super::*;
use crate::{
    activity::local_offset,
    card,
    corral::{Client, NoHistory},
    diagnostics::Startup,
    gallop, integrations, kind_icon,
    launch::LoginPath,
    overview::{self, Ask, Away, Done, Files, Page, Past, Row, SPAN, Sentence, State, Wanted, Who},
    overview_glow::{Band, Glow},
    overview_motion::{self, CALM, Clock, Pace, QUICK, Seen, TAILS, Way},
    overview_picture::{self, Painting, Picture, Scene},
    quota, reduce_motion, voice_ui,
    voice_wave::{self, Shade, Signals, Strip, Wave},
};
use gpui::{
    BorderStyle, ContentMask, FontFeatures, KeyDownEvent, PaintQuad, WeakFocusHandle, fill, quad,
};
use std::collections::HashSet;

/// The window the mock-up is drawn for, and the most the page grows in a larger one.
const DRAWN: (f32, f32) = (1440.0, 880.0);
const GROWN: f32 = 1.15;
/// How often what the agents have done is read again while the page is open.
const EVERY: Duration = Duration::from_secs(60);
/// How often in a second the picture is drawn again with Reduce Motion on: it goes with the hour.
const SLOW: f64 = 1.0 / 30.0;

// Sizes of the mock-up, at the base interface size.
/// The room above the sentence, the sentence with the line under it, the room above what waits and
/// above the lines, and the keys at the foot.
const ABOVE: f32 = 62.0;
const SENTENCE: f32 = 72.0;
const OVER_ASKS: f32 = 24.0;
const OVER_DAY: f32 = 24.0;
const FOOT: f32 = 47.0;
/// How much more the foot takes with the limits in it (P5-224).
const FOOT_LIMITS: f32 = 8.5;
/// The page's sides, and a line's inside them.
const SIDE: f32 = 40.0;
const PAD: f32 = 16.0;
/// The avatars, a controller's and an agent's: how large, and where across the page.
const LEAD_FACE: (f32, f32) = (30.0, SIDE + PAD);
const AGENT_FACE: (f32, f32) = (22.0, SIDE + PAD + 42.0);
/// Where a controller's crown is on its avatar.
const CROWN_AT: (f32, f32) = (-7.0, -8.0);
/// Where a controller's words begin, and an agent's.
const LEAD_WORDS: f32 = SIDE + PAD + 42.0;
const AGENT_WORDS: f32 = SIDE + PAD + 74.0;
/// The line from a controller's avatar to those of its agents: where it goes down, how large its
/// corners are, and where it ends.
const SENT: f32 = SIDE + PAD + 15.0;
const SENT_BEND: f32 = 11.0;
const SENT_END: f32 = SIDE + PAD + 39.0;
/// The light's tails on it: how long, how much each shows, and how thick.
const SENT_TAILS: [(f32, f32, f32); 2] = [(30.0, 0.35, 2.0), (10.0, 1.0, 1.8)];
/// The ground of a group reaches this far above its first line and below its last; and how round
/// its corners are.
const BAND_OVER: f32 = 7.0;
const BAND_UNDER: f32 = 5.0;
const BAND_ROUND: f32 = 16.0;
/// How much of the page the words of a line take, the room between them and the timeline, and
/// the timeline's right end from the page's.
const WORDS: f32 = 0.34;
const WORDS_GAP: f32 = 30.0;
const STATUS: f32 = 168.0;
/// Where what an agent does is said, from the line of now.
const STATUS_GAP: f32 = 22.0;
/// The hours over the lines; the line a repository without a controller, or a machine, has.
const HOURS: f32 = 44.0;
const REPOSITORY: f32 = 34.0;
const MACHINE: f32 = 30.0;
/// The line from a controller's to an agent's: how far it reaches, and how near to now it
/// leaves at the latest.
const FORK: f32 = 34.0;
const FORK_LAST: f32 = 52.0;
/// A task that ended, off its controller's line and back: how far each way reaches, how far
/// under the line it goes, how far under one another they go when they overlap, how tall the
/// controller's line is at least with one, and how short it is drawn at the least.
const LOOP: f32 = 26.0;
const LOOP_DROP: f32 = 21.0;
const LOOP_EVERY: f32 = 30.0;
const LOOP_ROOM: f32 = 66.0;
const LOOP_LEAST: f32 = 12.0;
/// How thick what a controller did is, an agent, and an ended task; and the thin line.
const THICK: f32 = 7.0;
const THINNER: f32 = 5.5;
const ENDED: f32 = 5.0;
const THIN: f32 = 1.5;
/// The horse at now of one at work (P5-252): how high it is, how much of that is over its line,
/// the room behind it, and how far over and under its line that of now is left out. A piece of
/// that shorter than the last is left out too.
const HORSE: f32 = 22.0;
const HORSE_OVER: f32 = 0.53;
const HORSE_ROOM: f32 = 2.0;
const HORSE_GAP: (f32, f32) = (13.5, 12.0);
const CRUMB: f32 = 12.0;
/// The light down the line of now.
const FALLING: f32 = 90.0;
/// What fades out at the lower edge while more is below.
const FADE: f32 = 34.0;

/// How many wait as cards before they take a line each; and how much of the window what waits
/// may take before it scrolls, so that the lines keep some room.
const CARDS: usize = 2;
const ASKS_MOST: f32 = 0.42;
/// The most lines of a command, and of a question, on a card.
const COMMAND_LINES: usize = 3;

/// How much room the lines take: a controller's, and with one line of words under its name; an
/// agent's; the room between groups; and how many lines of its reply a controller has at most.
#[derive(Debug, PartialEq)]
struct Room {
    lead: f32,
    short: f32,
    row: f32,
    gap: f32,
    lines: usize,
}

/// From roomy to tight.
const ROOMS: [Room; 3] = [
    Room {
        lead: 86.0,
        short: 68.0,
        row: 47.0,
        gap: 30.0,
        lines: 2,
    },
    Room {
        lead: 68.0,
        short: 68.0,
        row: 45.0,
        gap: 26.0,
        lines: 1,
    },
    Room {
        lead: 40.0,
        short: 40.0,
        row: 31.0,
        gap: 21.0,
        lines: 0,
    },
];

/// The page while it is open.
pub(super) struct Open {
    focus: FocusHandle,
    /// What had the keyboard as it opened, and the active pane then: the keyboard goes back there
    /// if both still stand.
    back: Option<WeakFocusHandle>,
    pane: PaneId,
    /// The agent whose line is lit, by the mouse or by the keys.
    chosen: Option<Who>,
    /// The keys chose it: it is to be scrolled into view.
    reveal: bool,
    tip: Option<Tip>,
    day: ScrollHandle,
    /// The tasks whose files were last asked for, and the read.
    wanted: Wanted,
    reading: Option<Task<()>>,
    /// What each machine's agents have done, `None` for this Mac.
    pasts: HashMap<Option<String>, Reading>,
    /// When it was opened, the moment it is drawn at, what it showed last, and the timer that
    /// has it drawn again: in step with the screen, about how often in a second.
    opened: Instant,
    clock: Clock,
    seen: Seen,
    beat: Option<Task<()>>,
    pace: Pace,
    fps: f64,
    /// When the screen was last asked how often it refreshes in a second, and what it said.
    screen: Option<(f64, f64)>,
    /// Whether anything but the voice moves, and the voice's wave; none without a voice.
    moves: bool,
    wave: Option<Wave>,
    /// The picture there is without agents (P5-242), and the hour of the day and the seconds into
    /// it that it is held at, to be captured.
    picture: Option<Picture>,
    held: (Option<f64>, Option<f64>),
}

impl Open {
    fn lit(&self, who: &Who) -> bool {
        self.chosen.as_ref() == Some(who)
    }

    /// How long to wait before the page is asked for again, or looked at whether it is to be, with
    /// what the `voice` does now; `None` once it is.
    fn wait(&self, voice: Option<Signals>) -> Option<f64> {
        let now = self.opened.elapsed().as_secs_f64();
        let mut fps = self.fps;
        let mut rests = !self.moves && self.wave.is_none();
        if let (Some(wave), Some(voice)) = (&self.wave, voice) {
            // Another state is to be seen as soon as if it had been quick all along.
            if wave.turns(&voice, now) {
                fps = QUICK;
            }
            // Nothing moves but a wave that would look the same: it is only watched.
            rests = !self.moves && wave.rests(&voice, now);
        }
        if rests {
            let watched = if self.wave.is_some() { 1.0 / CALM } else { 1.0 };
            let due = self.picture.is_some() && self.pace.ask(SLOW) <= now;
            return (!due).then_some(watched);
        }
        let left = self.pace.ask(fps) - now;
        (left > 0.0).then(|| left.min(1.0 / QUICK))
    }

    /// Has the picture come once there is nobody, `empty`, and go when there is somebody; another
    /// one comes when the sun goes up or down.
    fn depict(&mut self, empty: bool, now: f64, still: bool) {
        let scene = Scene::at(self.hour());
        let stays = |picture: &Picture| !picture.leaving() && picture.scene() == scene;
        if !empty {
            match &mut self.picture {
                Some(picture) if !still => picture.leave(now),
                picture => *picture = None,
            }
        } else if self.clock.began.is_some() && !self.picture.as_ref().is_some_and(stays) {
            self.picture = Some(Picture::new(scene, now));
        }
        if self
            .picture
            .as_ref()
            .is_some_and(|picture| picture.there(now).is_none())
        {
            self.picture = None;
        }
    }

    /// The hour of the day the picture is of, by this Mac's clock.
    fn hour(&self) -> f64 {
        let time = now();
        let of_day = (time + local_offset(time as i64) as f64).rem_euclid(86_400.0);
        self.held.0.unwrap_or(of_day / 3600.0)
    }

    /// How much of the picture is there.
    fn pictured(&self) -> f32 {
        let now = self.opened.elapsed().as_secs_f64();
        let there = self.picture.as_ref().and_then(|picture| picture.there(now));
        there.unwrap_or(0.0)
    }

    /// How much of what `machine`'s agents did before shows: it comes in, read after the page.
    fn before(&self, machine: Option<&String>) -> f32 {
        let past = self.pasts.get(&machine.cloned());
        self.clock.late(past.and_then(|past| past.came))
    }
}

/// What a machine's agents have done, and when to read it again.
struct Reading {
    past: Option<Past>,
    /// When the first read was done, in the page's seconds, whatever came of it.
    came: Option<f64>,
    /// Its corral has no history: not asked again while the page is open.
    old: bool,
    due: bool,
    /// The runs listed as last looked: one gone since has just ended.
    running: HashSet<(String, Option<String>)>,
    read: Option<Task<()>>,
}

/// What a stretch under the mouse was, and where to say it: over the lines, unscaled.
#[derive(Clone, PartialEq)]
struct Tip {
    x: f32,
    y: f32,
    text: SharedString,
}

/// How much larger than drawn for the page is in a window `width` by `height`.
fn growth(width: f32, height: f32) -> f32 {
    (width / DRAWN.0).min(height / DRAWN.1).clamp(1.0, GROWN)
}

/// Digits all as wide as each other.
fn even() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

/// Where the timeline lies across a page `width` wide.
#[derive(Clone, Copy, Debug)]
struct Track {
    left: f32,
    now: f32,
}

impl Track {
    fn new(width: f32) -> Track {
        Track {
            left: words_end(width) + WORDS_GAP,
            now: width - STATUS,
        }
    }

    /// The place `ago` seconds before now; the left end for longer ago than it shows.
    fn at(&self, ago: f64) -> f32 {
        self.now - (self.now - self.left) * (ago.clamp(0.0, SPAN) / SPAN) as f32
    }

    /// Where a task that ended leaves its controller's line and comes back to it.
    fn ends(&self, done: &Done) -> (f32, f32) {
        let to = self.at(done.to).max(self.left + LOOP_LEAST);
        (self.at(done.from).min(to - LOOP_LEAST), to)
    }
}

/// Where the words of the lines end on a page `width` wide.
fn words_end(width: f32) -> f32 {
    SIDE + PAD + (width * WORDS).round()
}

/// How far down each of `done` goes, one lower for each it would run into with its name.
fn levels(done: &[Done], track: Track) -> Vec<usize> {
    // About as wide as a name's letters and digits are.
    const LETTER: f32 = 6.5;
    const APART: f32 = 8.0;
    // Where each level is free again.
    let mut free: Vec<f32> = Vec::new();
    let level = |done: &Done| {
        let (from, to) = track.ends(done);
        let half = done.id.chars().count() as f32 * LETTER / 2.0;
        let middle = (from + to) / 2.0;
        let (from, to) = (from.min(middle - half), to.max(middle + half) + APART);
        let level = free.iter().position(|free| *free <= from);
        let level = level.unwrap_or_else(|| {
            free.push(to);
            free.len() - 1
        });
        free[level] = to;
        level
    };
    done.iter().map(level).collect()
}

/// What is said under an agent's name: what it does or said last, after its kind if there is no
/// icon to tell it by.
fn said(row: &Row) -> String {
    let kind = row.kind.as_deref();
    match kind.filter(|kind| kind_icon::of(kind).is_none()) {
        Some(kind) => format!("{} · {}", integrations::name(kind), row.now),
        None => row.now.clone(),
    }
}

/// How many lines a controller's words under its name take in `room`, on a page `width` wide. A
/// tool, a question or an error is cut to one; a reply takes two unless it is sure to fit in one.
fn said_lines(row: &Row, room: &Room, width: f32) -> usize {
    // At the size they are, wider than most letters are, and than any sign of Chinese.
    let wide = |c: char| if c.is_ascii() { 8.0 } else { 13.0 };
    let reply = matches!(row.state, State::Reply | State::Idle);
    let long = || said(row).chars().map(wide).sum::<f32>() > words_end(width) - LEAD_WORDS;
    match room.lines {
        2 if !(reply && long()) => 1,
        lines => lines,
    }
}

/// The line from a controller's avatar to that of an agent it sent.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Sent {
    /// Where the controller's line in the timeline lies.
    line: f32,
    /// From the foot of its avatar, from where the line to the agent above turned off, and to
    /// the middle of the agent's avatar.
    foot: f32,
    from: f32,
    to: f32,
}

/// What a line of the page is.
enum What<'a> {
    /// A controller, named by its repository, with the tasks ended under it and how far down
    /// each goes.
    Lead(&'a str, &'a Row, Vec<(usize, &'a Done)>),
    /// A repository without a controller.
    Repository(&'a str),
    Machine(&'a str),
    /// An agent, and how it hangs from its controller.
    Agent(&'a Row, Option<Sent>),
}

struct Line<'a> {
    top: f32,
    height: f32,
    /// Where its line in the timeline lies, from its top.
    middle: f32,
    /// How many agents have a line above it.
    nth: usize,
    what: What<'a>,
}

impl Line<'_> {
    fn who(&self) -> Option<&Who> {
        match &self.what {
            What::Lead(_, row, _) | What::Agent(row, _) => Some(&row.who),
            What::Repository(_) | What::Machine(_) => None,
        }
    }

    /// The light behind its avatar, for where the user came from.
    fn glow(&self, room: &Room) -> Glow {
        let lead = matches!(self.what, What::Lead(..));
        let ((side, left), above) = face_place(lead, room);
        let half = side / 2.0;
        let middle = (left + half, self.top + self.middle - above + half);
        // What a controller did may make its line taller than its words.
        Glow::new(middle, lead, self.height.min(room.lead))
    }
}

/// The avatar on a line in `room`, a controller's or an agent's: how large and where across the
/// page, and how far its top is above the line in the timeline.
fn face_place(lead: bool, room: &Room) -> ((f32, f32), f32) {
    match (lead, room.lines) {
        (true, 0) => (LEAD_FACE, 15.0),
        (true, _) => (LEAD_FACE, 11.0),
        (false, 0) => (AGENT_FACE, 11.0),
        (false, _) => (AGENT_FACE, 10.0),
    }
}

/// The lines as they lie, unscaled.
struct Plan<'a> {
    room: &'static Room,
    width: f32,
    track: Track,
    lines: Vec<Line<'a>>,
    /// The groups, a controller with those it sent, a repository or a machine: from and to.
    bands: Vec<(f32, f32)>,
    height: f32,
}

impl<'a> Plan<'a> {
    /// The lines of `page` on a page `width` wide.
    fn new(page: &'a Page, room: &'static Room, width: f32) -> Plan<'a> {
        let mut plan = Plan {
            room,
            width,
            track: Track::new(width),
            lines: Vec::new(),
            bands: Vec::new(),
            height: HOURS,
        };
        let roomy = room.lines > 0;
        let agent = if roomy { 18.0 } else { room.row / 2.0 };
        for block in &page.blocks {
            let top = plan.height;
            let mut sent = match &block.lead {
                None => {
                    if !block.name.is_empty() {
                        plan.put(REPOSITORY, 0.0, What::Repository(&block.name));
                    }
                    None
                }
                Some(lead) => {
                    let levels = levels(&block.done, plan.track);
                    let words = match said_lines(lead, room, width) {
                        2 => room.lead,
                        _ => room.short,
                    };
                    let deepest = levels.iter().max();
                    let height = deepest.map_or(words, |&deepest| {
                        words.max(LOOP_ROOM + LOOP_EVERY * deepest as f32)
                    });
                    let done = levels.into_iter().zip(&block.done).collect();
                    let what = What::Lead(&block.name, lead, done);
                    let line = plan.put(height, if roomy { 25.0 } else { 21.0 }, what);
                    let foot = line + if roomy { 20.0 } else { 16.0 };
                    Some(Sent {
                        line,
                        foot,
                        from: foot,
                        to: foot,
                    })
                }
            };
            for row in &block.rows {
                let to = plan.height + agent + if roomy { 1.0 } else { 0.0 };
                if let Some(sent) = &mut sent {
                    sent.to = to;
                }
                plan.put(room.row, agent, What::Agent(row, sent));
                if let Some(sent) = &mut sent {
                    sent.from = to - SENT_BEND;
                }
            }
            plan.end_group(top);
        }
        for machine in &page.machines {
            let top = plan.height;
            plan.put(MACHINE, 0.0, What::Machine(&machine.label));
            for row in &machine.rows {
                plan.put(room.row, agent, What::Agent(row, None));
            }
            plan.end_group(top);
        }
        plan
    }

    /// The lines from `top` on are a group, and the next begins after a gap.
    fn end_group(&mut self, top: f32) {
        self.bands.push((top - BAND_OVER, self.height + BAND_UNDER));
        self.height += self.room.gap;
    }

    /// Adds a line at the foot; where its line in the timeline lies.
    fn put(&mut self, height: f32, middle: f32, what: What<'a>) -> f32 {
        let top = self.height;
        let above = self.lines.last();
        let nth = above.map_or(0, |line| line.nth + usize::from(line.who().is_some()));
        self.lines.push(Line {
            top,
            height,
            middle,
            nth,
            what,
        });
        self.height += height;
        top + middle
    }
}

/// The lines of a command a card shows, and how many more there are: all of it is in the pane.
fn command_lines(code: &str) -> (Vec<&str>, usize) {
    overview::command_lines(code, COMMAND_LINES)
}

/// How tall what waits is about, unscaled, the room above it with it.
fn asks_height(asks: &[Ask]) -> f32 {
    match asks.len() {
        0 => 0.0,
        1..=CARDS => {
            let most = asks.iter().map(|ask| ask.asks.len()).max().unwrap_or(1);
            let code = asks.iter().filter_map(|ask| ask.code.as_deref());
            let rows = code.map(|code| {
                let (lines, more) = command_lines(code);
                lines.len() + usize::from(more > 0)
            });
            let rows = rows.max().unwrap_or(1);
            146.0 + 70.0 * most.saturating_sub(1) as f32 + 18.0 * rows.saturating_sub(1) as f32
        }
        many => 38.0 + 36.0 * many as f32,
    }
}

/// How large `page` is in a window `width` by `height`, and which of [`ROOMS`] it takes: large
/// and roomy while it all fits; else tighter first, then smaller, and then it scrolls. `base` is
/// the interface font's share of the size.
fn fit(page: &Page, (width, height): (f32, f32), base: f32) -> (f32, usize) {
    let most = growth(width, height);
    let tries = [
        (most, 0),
        (most, 1),
        (most, 2),
        ((1.0 + most) / 2.0, 2),
        (1.0, 2),
    ];
    let fits = |&(grown, room): &(f32, usize)| {
        let s = grown * base;
        let (width, height) = (width / s, height / s);
        let asks = asks_height(&page.asks).min(OVER_ASKS + ASKS_MOST * height);
        let limits = if page.limits.is_empty() {
            0.0
        } else {
            FOOT_LIMITS
        };
        let around = ABOVE + SENTENCE + asks + OVER_DAY + FOOT + limits;
        around + Plan::new(page, &ROOMS[room], width).height <= height
    };
    tries.into_iter().find(fits).unwrap_or(tries[4])
}

/// Where the lines are to be scrolled to, from `offset` (nought or less) in a view `view` tall,
/// for what lies from `top` to `bottom` to be seen clear of the fading edge.
fn reveal(offset: f32, view: f32, top: f32, bottom: f32) -> f32 {
    let least = if top <= HOURS + REPOSITORY { 0.0 } else { -top };
    if top + offset < 0.0 || least == 0.0 && bottom <= view - FADE {
        least
    } else {
        offset.min(view - FADE - bottom)
    }
}

/// The local clock at `time`, Unix seconds: `9:05`.
fn clock(time: f64) -> String {
    let time = time as i64;
    let minute = (time + local_offset(time)).rem_euclid(86400) / 60;
    format!("{}:{:02}", minute / 60, minute % 60)
}

/// The full hours in the timeline, in seconds before `now`, but for one too near to now for both
/// to be read.
fn hours(now: f64) -> impl Iterator<Item = f64> {
    let offset = local_offset(now as i64) as f64;
    let first = (now + offset).rem_euclid(3600.0);
    (0..)
        .map(move |hour| first + 3600.0 * f64::from(hour))
        .take_while(|ago| *ago < SPAN)
        .filter(|ago| *ago > 20.0 * 60.0)
}

/// The colours of the timeline, from the page's.
#[derive(Clone, Copy)]
struct Shades {
    ground: Hsla,
    hour: Hsla,
    line: Hsla,
    fork: Hsla,
    light: Hsla,
}

/// What the timeline is drawn by.
#[derive(Clone, Copy)]
struct Drawn {
    track: Track,
    shades: Shades,
    now: f64,
    clock: Clock,
    /// How much of what was done before shows: it comes in when it is read after the page.
    before: f32,
    /// How far across the line is drawn: up to now, or to the horse on it.
    stop: f32,
}

/// The horse of one at work on its line: where its middle is, how much of it shows, how far
/// through its stride it is, or standing with none, and how far its line is drawn behind it.
#[derive(Clone, Copy)]
struct Horse {
    x: f32,
    y: f32,
    shown: f32,
    stride: Option<f32>,
    stop: f32,
}

impl Horse {
    /// That of `row`, whose line goes from `left` to now `y` down: running there as the page
    /// opens, then at now, and a moment longer once it no longer works.
    fn of(row: &Row, (left, y): (f32, f32), track: Track, open: &Open) -> Option<Horse> {
        let clock = open.clock;
        let behind = gallop::width(HORSE) / 2.0 + HORSE_ROOM;
        if row.state == State::Working {
            let page = track.now + STATUS + SIDE;
            let (way, shown) = clock.run(left / page).unwrap_or((1.0, 1.0));
            let x = left + (track.now - left) * way;
            return Some(Horse {
                x,
                y,
                shown,
                stride: clock.stride(),
                stop: x - behind,
            });
        }
        let shown = gallop::standing(clock.stood(open.seen.stopped(&row.who))?);
        Some(Horse {
            x: track.now,
            y,
            shown,
            stride: None,
            stop: track.now - behind * shown,
        })
    }

    /// What it hides of the line of now, which is at `now`: from, to, and how much.
    fn gap(&self, now: f32) -> (f32, f32, f32) {
        let near = 1.0 - (now - self.x) / (gallop::width(HORSE) / 2.0);
        let hides = self.shown * near.clamp(0.0, 1.0);
        (self.y - HORSE_GAP.0, self.y + HORSE_GAP.1, hides)
    }
}

/// A light's tail: along which points, how thick, and how much of it shows.
type Tail = (Vec<(f32, f32)>, f32, f32);

/// What is painted under the words, unscaled.
#[derive(Default)]
struct Ink {
    /// Thin upright lines at the hours: where, and how far down from the top.
    hours: Vec<(f32, f32)>,
    /// Thin level lines: from, to and how far down.
    lines: Vec<(f32, f32, f32, Hsla)>,
    /// From, the two points it bends to, and to.
    bends: Vec<([(f32, f32); 4], Hsla)>,
    bars: Vec<Bar>,
    lights: Vec<Tail>,
    /// The rings that go out from a dot: where, how large, and how thick.
    rings: Vec<(f32, f32, f32, f32, Hsla)>,
    halos: Vec<(f32, f32, f32, Hsla)>,
    /// A state now: where, how large, its colour, and how much of it shows if it is hollow.
    dots: Vec<(f32, f32, f32, Hsla, Option<f32>)>,
    horses: Vec<Horse>,
    /// The horses' colour.
    working: Hsla,
    /// From the controllers' avatars to their agents', and the lights on the way.
    sent: Vec<(Sent, Hsla)>,
    sent_lights: Vec<Tail>,
    /// How far across what goes on is drawn as the page opens; all of it with none.
    edge: Option<f32>,
    /// What to say under the mouse: from, to and how far down.
    said: Vec<(f32, f32, f32, SharedString)>,
}

/// A thick stretch, `to` its colour at the right end where that is another.
struct Bar {
    from: f32,
    to: f32,
    y: f32,
    thick: f32,
    color: Hsla,
    end: Option<Hsla>,
}

fn place(origin: Point<Pixels>, x: f32, y: f32, s: f32) -> Point<Pixels> {
    origin + point(px(x * s), px(y * s))
}

/// A box from `(x, y)`, `width` by `height`, all unscaled.
fn boxed(
    origin: Point<Pixels>,
    (x, y, width, height): (f32, f32, f32, f32),
    s: f32,
) -> Bounds<Pixels> {
    Bounds::new(place(origin, x, y, s), size(px(width * s), px(height * s)))
}

fn round(origin: Point<Pixels>, (x, y, radius): (f32, f32, f32), color: Hsla, s: f32) -> PaintQuad {
    let bounds = boxed(
        origin,
        (x - radius, y - radius, 2.0 * radius, 2.0 * radius),
        s,
    );
    fill(bounds, color).corner_radii(px(radius * s))
}

fn paint_light(
    (points, thick, shown): &Tail,
    color: Hsla,
    origin: Point<Pixels>,
    s: f32,
    window: &mut Window,
) {
    let color = color.opacity(*shown);
    let (from, to) = (points[0], points[points.len() - 1]);
    // Level: a box does. Else it goes round a bend.
    if from.1 == to.1 {
        let bounds = (from.0, from.1 - thick / 2.0, to.0 - from.0, *thick);
        let tail = fill(boxed(origin, bounds, s), color);
        window.paint_quad(tail.corner_radii(px(thick.min(to.0 - from.0) / 2.0 * s)));
        return;
    }
    let mut path = gpui::PathBuilder::stroke(px(thick * s));
    path.move_to(place(origin, from.0, from.1, s));
    for (x, y) in &points[1..] {
        path.line_to(place(origin, *x, *y, s));
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// The light on something of `color`: nearly white.
fn light(color: Hsla) -> Hsla {
    crate::motion::mix(color, gpui::white(), 0.7)
}

/// One of the voice's colours.
fn shade(Shade { color, shown }: Shade) -> Hsla {
    let [r, g, b] = color.map(|part| part / 255.0);
    Hsla::from(gpui::Rgba { r, g, b, a: 1.0 }).opacity(shown)
}

/// A piece of the voice's wave, `origin` the left end of its middle.
fn paint_strip(strip: &Strip, origin: Point<Pixels>, s: f32, window: &mut Window) {
    let mut path = gpui::Path::new(place(origin, strip.points[0].0, strip.points[0].1, s));
    // Not at the edge of a curve: filled evenly.
    let inside = point(0.0, 1.0);
    for two in strip.points.windows(2) {
        let ((x, top, end), (next, next_top, next_end)) = (two[0], two[1]);
        let at = |x, y| place(origin, x, y, s);
        let (a, b) = (at(x, top), at(x, end));
        let (c, d) = (at(next, next_top), at(next, next_end));
        path.push_triangle((a, b, c), (inside, inside, inside));
        path.push_triangle((b, c, d), (inside, inside, inside));
    }
    let fade = gpui::linear_gradient(
        90.0,
        gpui::linear_color_stop(shade(strip.from), 0.0),
        gpui::linear_color_stop(shade(strip.to), 1.0),
    );
    window.paint_path(path, fade);
}

impl Ink {
    fn paint(&self, shades: Shades, bounds: Bounds<Pixels>, s: f32, window: &mut Window) {
        let origin = bounds.origin;
        for &(x, down) in &self.hours {
            let hour = boxed(origin, (x - 0.5, 26.0, 1.0, down - 26.0), s);
            window.paint_quad(fill(hour, shades.hour));
        }
        for (sent, color) in &self.sent {
            let at = |x: f32, y: f32| place(origin, x, y, s);
            let mut path = gpui::PathBuilder::stroke(px(THIN * s));
            path.move_to(at(SENT, sent.from));
            path.line_to(at(SENT, sent.to - SENT_BEND));
            path.curve_to(at(SENT + SENT_BEND, sent.to), at(SENT, sent.to));
            path.line_to(at(SENT_END, sent.to));
            if let Ok(path) = path.build() {
                window.paint_path(path, *color);
            }
        }
        for light in &self.sent_lights {
            paint_light(light, shades.light, origin, s, window);
        }
        let mask = self.edge.map(|edge| ContentMask {
            bounds: Bounds::new(origin, size(px(edge * s), bounds.size.height)),
        });
        window.with_content_mask(mask, |window| self.paint_lanes(shades, origin, s, window));
        // They run ahead of what is drawn.
        for horse in self.horses.iter().filter(|horse| horse.shown > 0.0) {
            let left = horse.x - gallop::width(HORSE) / 2.0;
            let corner = place(origin, left, horse.y - HORSE_OVER * HORSE, s);
            let ink = self.working.opacity(horse.shown);
            let ground = shades.ground.opacity(horse.shown);
            gallop::paint(corner, horse.stride, ink, ground, HORSE * s, window);
        }
    }

    fn paint_lanes(&self, shades: Shades, origin: Point<Pixels>, s: f32, window: &mut Window) {
        for &(from, to, y, color) in &self.lines {
            let line = boxed(origin, (from, y - THIN / 2.0, to - from, THIN), s);
            window.paint_quad(fill(line, color));
        }
        for bends in self.bends.chunk_by(|(_, one), (_, next)| one == next) {
            let mut path = gpui::PathBuilder::stroke(px(THIN * s));
            for (bend, _) in bends {
                let [from, a, b, to] = bend.map(|(x, y)| place(origin, x, y, s));
                path.move_to(from);
                path.cubic_bezier_to(to, a, b);
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, bends[0].1);
            }
        }
        for bar in &self.bars {
            let width = bar.to - bar.from;
            let bounds = boxed(
                origin,
                (bar.from, bar.y - bar.thick / 2.0, width, bar.thick),
                s,
            );
            let radius = px(bar.thick.min(width) / 2.0 * s);
            let painted = match bar.end {
                None => fill(bounds, bar.color),
                Some(end) => fill(
                    bounds,
                    gpui::linear_gradient(
                        90.0,
                        gpui::linear_color_stop(bar.color, 0.0),
                        gpui::linear_color_stop(end, 1.0),
                    ),
                ),
            };
            window.paint_quad(painted.corner_radii(radius));
        }
        for light in &self.lights {
            paint_light(light, shades.light, origin, s, window);
        }
        let ringed = |(x, y, radius): (f32, f32, f32), ground, thick: f32, color| {
            let bounds = (x - radius, y - radius, 2.0 * radius, 2.0 * radius);
            quad(
                boxed(origin, bounds, s),
                px(radius * s),
                ground,
                px(thick * s),
                color,
                BorderStyle::Solid,
            )
        };
        for &(x, y, radius, thick, color) in &self.rings {
            let ring = (x, y, radius + thick / 2.0);
            window.paint_quad(ringed(ring, gpui::transparent_black(), thick, color));
        }
        for &(x, y, radius, color) in &self.halos {
            window.paint_quad(round(origin, (x, y, radius), color, s));
        }
        for &(x, y, radius, color, hollow) in &self.dots {
            window.paint_quad(match hollow {
                None => round(origin, (x, y, radius), color, s),
                Some(shown) => ringed((x, y, radius), shades.ground.opacity(shown), 2.0, color),
            });
        }
    }
}

impl PaddockWindow {
    /// ⌘⇧O, the title bar's button and the menu: opens the Overview, or closes it.
    pub(super) fn toggle_overview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.popup == Some(Popup::Overview) {
            self.close_popup(window, cx);
            return;
        }
        // Another popup's field goes with it: then the active pane has the keyboard after.
        let back = window.focused(cx).filter(|_| self.popup.is_none());
        self.let_go(Some(Popup::Overview));
        self.palette = None;
        self.chooser = Chooser::default();
        self.new_task = None;
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        self.overview = Some(Open {
            focus,
            back: back.map(|focus| focus.downgrade()),
            pane: self.workspace.active_pane(),
            chosen: None,
            reveal: false,
            tip: None,
            day: ScrollHandle::new(),
            wanted: Wanted::new(),
            reading: None,
            pasts: HashMap::new(),
            opened: Instant::now(),
            clock: Clock::default(),
            seen: Seen::default(),
            beat: None,
            pace: Pace::new(0.0),
            fps: QUICK,
            screen: None,
            moves: false,
            wave: None,
            picture: None,
            held: (None, None),
        });
        self.popup = Some(Popup::Overview);
        self.quotas.over = None;
        self.read_quotas(cx);
        cx.notify();
    }

    /// The Overview first, as paddock starts or its window is opened again (P5-262), unless a popup
    /// was left open. What is behind it is not looked at from now on, not from when it is drawn.
    pub fn show_overview_first(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.popup.is_none() {
            self.toggle_overview(window, cx);
            self.cover_sidebars(cx);
        }
    }

    /// Where the keyboard goes as the Overview closes: where it was, unless that has gone or
    /// another pane is the active one by now.
    pub(super) fn overview_back(&self) -> Option<FocusHandle> {
        let open = self.overview.as_ref()?;
        let back = open.back.as_ref()?.upgrade()?;
        (open.pane == self.workspace.active_pane()).then_some(back)
    }

    /// The Overview's own hold on the keyboard while it is open: a pane made or closed behind it
    /// does not take it.
    pub(super) fn overview_focus(&self) -> Option<FocusHandle> {
        let open = self.overview.as_ref()?;
        (self.popup == Some(Popup::Overview)).then(|| open.focus.clone())
    }

    /// A command about what the page covers: it closes first, then the command goes on.
    fn leave_overview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_popup(window, cx);
        cx.propagate();
    }

    /// Closes the page and shows `who` in a pane, as a click in its machine's sidebar would.
    pub(super) fn open_from_overview(
        &mut self,
        who: &Who,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(seat) = self.machine_seat(who.machine.as_deref()) else {
            return;
        };
        self.let_go(None);
        self.popup = None;
        self.switch(seat, window, cx);
        let metadata = self.sidebar.read(cx).metadata(&who.name);
        self.show_agent(&who.name, metadata, window, cx);
    }

    /// Whether `who` is the active pane's agent, behind the page.
    fn in_front(&self, who: &Who) -> bool {
        self.workspace.active_agent() == Some(who.name.as_str())
            && self.remote().map(|link| &link.name) == who.machine.as_ref()
    }

    /// The agents behind the page are not looked at: a reply that comes to the active pane's
    /// stays new.
    pub(super) fn cover_sidebars(&self, cx: &mut Context<Self>) {
        let covered = self.popup == Some(Popup::Overview);
        for seat in 0..self.seats.len() {
            let sidebar = self.parts(seat).0.clone();
            sidebar.update(cx, |sidebar, _| sidebar.set_covered(covered));
        }
    }

    /// Reads the task files of the agents on show when they are labelled with others than last
    /// time, off the UI thread.
    fn read_task_files(&mut self, cx: &mut Context<Self>) {
        let wanted = overview::wanted(self.local_sidebar().read(cx).panel());
        let Some(open) = self.overview.as_mut().filter(|open| open.wanted != wanted) else {
            return;
        };
        open.wanted = wanted.clone();
        open.reading = Some(Self::read_titles(wanted, cx));
    }

    /// The same for the menu bar's panel while it is open (P5-217).
    pub(super) fn read_menubar_titles(&mut self, cx: &mut Context<Self>) {
        let wanted = overview::wanted(self.local_sidebar().read(cx).panel());
        let last = self.menubar_titles.as_ref();
        if last.is_none_or(|(last, _)| *last != wanted) {
            let reading = Self::read_titles(wanted.clone(), cx);
            self.menubar_titles = Some((wanted, reading));
        }
    }

    fn read_titles(wanted: Wanted, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            let read = cx.background_spawn(async move { overview::read_files(&wanted) });
            let files: Files = read.await;
            this.update(cx, |this, cx| {
                this.task_files = files;
                this.tell_menubar(cx);
                cx.notify();
            })
            .ok();
        })
    }

    /// Reads what each machine's agents have done, off the UI thread: as the page opens, every
    /// minute after, and at once when one has ended.
    fn read_pasts(&mut self, cx: &mut Context<Self>) {
        let startup = cx.try_global::<Startup>();
        let loading = startup.is_some_and(|startup| startup.login_path == Some(LoginPath::Loading));
        for seat in 0..self.seats.len() {
            let link = self.machines.link(seat).cloned();
            // This Mac's corral may not be found before the login shell has said where commands are.
            if link.is_none() && loading {
                continue;
            }
            if link.as_ref().is_some_and(|link| !link.online()) {
                continue;
            }
            let agents = &self.parts(seat).0.read(cx).panel().agents;
            let running: HashSet<_> = agents
                .iter()
                .map(|agent| (agent.name.clone(), agent.instance.clone()))
                .collect();
            let machine = link.as_ref().map(|link| link.name.clone());
            let Some(open) = &mut self.overview else {
                return;
            };
            let reading = open.pasts.entry(machine.clone()).or_insert(Reading {
                past: None,
                came: None,
                old: false,
                due: true,
                running: HashSet::new(),
                read: None,
            });
            let ended = !reading.running.is_subset(&running);
            reading.running = running;
            if reading.old || !(reading.due || ended) {
                continue;
            }
            reading.due = false;
            let client = Client {
                program: self.template.corral.clone(),
                remote: link,
            };
            reading.read = Some(cx.spawn(async move |this, cx| {
                let read = cx.background_spawn(async move { Past::read(&client) });
                let read = read.await;
                this.update(cx, |this, cx| {
                    let now = this.overview.as_ref().map(|open| open.opened.elapsed());
                    if let Some(reading) = this.overview_reading(&machine) {
                        reading.came = reading.came.or(now.map(|now| now.as_secs_f64()));
                        match read {
                            Ok(past) => reading.past = Some(past),
                            Err(NoHistory::Old) => reading.old = true,
                            Err(NoHistory::Failed) => {}
                        }
                        cx.notify();
                    }
                })
                .ok();
                cx.background_executor().timer(EVERY).await;
                this.update(cx, |this, cx| {
                    if let Some(reading) = this.overview_reading(&machine) {
                        reading.due = true;
                        cx.notify();
                    }
                })
                .ok();
            }));
        }
    }

    fn overview_reading(&mut self, machine: &Option<String>) -> Option<&mut Reading> {
        self.overview.as_mut()?.pasts.get_mut(machine)
    }

    /// Moves the page on to this moment, `page` what it shows, and has it drawn again soon if
    /// anything on it moves: one timer for all of it, and none once it is closed.
    fn beat_overview(&mut self, page: &Page, window: &Window, cx: &mut Context<Self>) {
        let on_show = self.popup == Some(Popup::Overview);
        let voice = voice_ui::signals(cx);
        let empty = page.empty(self.local_sidebar().read(cx).loaded());
        let Some(open) = &mut self.overview else {
            return;
        };
        let now = open.opened.elapsed().as_secs_f64();
        let still = reduce_motion::on();
        let ready = open
            .pasts
            .get(&None)
            .is_some_and(|past| past.came.is_some());
        open.clock.tick(now, ready, still);
        open.seen.note(page, now);
        open.depict(empty, now, still);
        // Asked now and then only, for the window may go to another screen: it takes a while.
        if open.screen.is_none_or(|(asked, _)| now - asked > 1.0) {
            open.screen = Some((now, crate::windows::refreshes(window)));
        }
        let hertz = open.screen.map_or(60.0, |(_, hertz)| hertz);
        open.pace.drawn(now, hertz);
        let pictured = open.picture.is_some();
        let lively = pictured || !page.asks.is_empty() || page.rows().next().is_some();
        open.moves = open.clock.moves(lively);
        if on_show {
            match (&mut open.wave, voice) {
                (Some(wave), Some(voice)) => wave.step(&voice, now, still),
                (wave, voice) => *wave = voice.map(|voice| Wave::new(&voice, now, still)),
            }
        }
        let hurries = open.clock.hurries(page, &open.seen)
            || pictured && !still
            || open.wave.as_ref().is_some_and(Wave::hurries)
            || open
                .pasts
                .values()
                .any(|past| open.clock.late(past.came) < 1.0);
        open.fps = if hurries { QUICK } else { CALM };
        if !on_show || !(open.moves || open.wave.is_some() || pictured) {
            open.beat = None;
        } else if open.beat.is_none() {
            // Drawn late, it may be time already: it is asked for all the same.
            let mut wait = open.wait(voice).unwrap_or(0.0);
            open.beat = Some(cx.spawn(async move |this, cx| {
                loop {
                    let wait_for = Duration::from_secs_f64(wait);
                    cx.background_executor().timer(wait_for).await;
                    let next = this.update(cx, |this, cx| {
                        let voice = voice_ui::signals(cx);
                        let open = this.overview.as_mut()?;
                        let wait = open.wait(voice);
                        if wait.is_none() {
                            open.beat = None;
                            cx.notify();
                        }
                        wait
                    });
                    let Ok(Some(next)) = next else { break };
                    wait = next;
                }
            }));
        }
    }

    /// What the page says now.
    pub(super) fn overview_page(&self, cx: &gpui::App) -> Page {
        let past = |machine: Option<&str>| {
            let open = self.overview.as_ref()?;
            open.pasts.get(&machine.map(str::to_owned))?.past.as_ref()
        };
        let here = self.local_sidebar().read(cx);
        let away: Vec<Away> = (1..self.seats.len())
            .filter_map(|seat| {
                let link = self.machines.link(seat)?;
                let label = match switcher_status(link, Instant::now()).0 {
                    Some(trouble) => format!("{} · {trouble}", link.label()),
                    None => link.label(),
                };
                Some(Away {
                    name: &link.name,
                    label,
                    panel: self.parts(seat).0.read(cx).panel(),
                    past: past(Some(&link.name)),
                })
            })
            .collect();
        let page = overview::page_with(
            here.panel(),
            here.read_error(),
            past(None),
            &away,
            &self.task_files,
            &self.looks.pictures(),
            now(),
        );
        Page {
            limits: self.quotas.limits(),
            ..page
        }
    }

    /// The page as it is drawn: how it all goes is left out until this Mac's corral has answered
    /// once, for nobody knows yet (P5-262).
    pub(super) fn overview_shown(&self, cx: &gpui::App) -> Page {
        let mut page = self.overview_page(cx);
        if !self.local_sidebar().read(cx).loaded() {
            page.sentence = Sentence::default();
        }
        page
    }

    /// When the picture came that is there to stay, and how much of one there is.
    #[cfg(test)]
    pub(super) fn overview_pictured(&self) -> (Option<f64>, f32) {
        let open = self.overview.as_ref();
        let picture = open.and_then(|open| open.picture.as_ref());
        let stays = picture.filter(|picture| !picture.leaving());
        let there = open.map_or(0.0, Open::pictured);
        (stays.map(Picture::began), there)
    }

    /// Holds the picture at `hour` of the day, and at so many seconds after it began to come, for
    /// it to be captured; what is not given goes on.
    pub fn hold_overview(&mut self, hour: Option<f64>, at: Option<f64>) {
        if let Some(open) = &mut self.overview {
            open.held = (hour, at);
        }
    }

    /// The picture as it is now, on a page `view` large, unscaled; none with agents.
    fn overview_picture(&mut self, view: (f32, f32), cx: &gpui::App) -> Option<Painting> {
        let open = self.overview.as_ref()?;
        open.picture.as_ref()?;
        let seats = (0..self.seats.len()).filter_map(|seat| {
            let machine = self.machines.link(seat).map(|link| link.name.clone());
            let past = open.pasts.get(&machine)?.past.as_ref()?;
            Some((past, self.parts(seat).0.read(cx).panel().tucked))
        });
        let quiet = overview::quiet(seats, now());
        let shades = overview_picture::Shades {
            ground: hsla(self.theme.overview().bg(|t| t.agents_bg), 1.0),
            text: self.overview_fg(|t| t.agents_text),
            accent: self.overview_fg(|t| t.agents_accent),
        };
        let theme = self.theme.overview();
        let color =
            |kind: Option<&str>| hsla(theme.fg(card::brand(kind.unwrap_or_default()).color), 1.0);
        let open = self.overview.as_mut()?;
        let now = open.opened.elapsed().as_secs_f64();
        let (hour, at) = (open.hour(), open.held.1);
        let still = reduce_motion::on() || at.is_some();
        let picture = open.picture.as_mut()?;
        picture.tell(&quiet, view, color, now, still);
        picture.painting(picture.moment(now, hour, still, at), shades, now)
    }

    /// ↑ or ↓: the next line, or the one before, brought into view.
    fn choose_in_overview(&mut self, down: bool, cx: &mut Context<Self>) {
        let page = self.overview_page(cx);
        if let Some(open) = &mut self.overview {
            open.chosen = page.next(open.chosen.as_ref(), down).cloned();
            open.reveal = true;
            cx.notify();
        }
    }

    /// ⌘↵: the chosen agent's task file, if it has one.
    fn open_chosen_file(&mut self, cx: &mut Context<Self>) {
        let page = self.overview_page(cx);
        let chosen = self.overview.as_ref().and_then(|open| open.chosen.as_ref());
        let row = page.rows().find(|row| Some(&row.who) == chosen);
        if let Some(file) = row.and_then(|row| row.file.as_ref()) {
            cx.open_with_system(file);
        }
    }

    /// The Overview, over the whole window.
    pub(super) fn overview_panel(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        // On its way out it reads nothing more.
        if self.popup == Some(Popup::Overview) {
            self.read_task_files(cx);
            self.read_pasts(cx);
        }
        let page = self.overview_shown(cx);
        self.beat_overview(&page, window, cx);
        let window_size = window.viewport_size().map(f32::from);
        let view = (window_size.width, window_size.height);
        let base = UiFont::get(cx);
        let (grown, room) = fit(&page, view, base.scale(1.0));
        let ui = UiFont {
            size: base.size * grown,
            ..base.clone()
        };
        let plan = Plan::new(&page, &ROOMS[room], view.0 / ui.scale(1.0));
        let s = ui.scale(1.0);
        let picture = self.overview_picture((view.0 / s, view.1 / s), cx);
        let open = self.overview.as_mut()?;
        if std::mem::take(&mut open.reveal) {
            let line = plan
                .lines
                .iter()
                .find(|line| line.who() == open.chosen.as_ref());
            if let Some(line) = line.filter(|_| open.chosen.is_some()) {
                let s = ui.scale(1.0);
                let offset = open.day.offset();
                let height = f32::from(open.day.bounds().size.height) / s;
                let to = reveal(
                    f32::from(offset.y) / s,
                    height,
                    line.top,
                    line.top + line.height,
                );
                open.day.set_offset(point(offset.x, px(to * s)));
            }
        }
        let open = self.overview.as_ref()?;
        let ground = hsla(self.theme.overview().bg(|t| t.agents_bg), 1.0);
        let accent = self.overview_fg(|t| t.agents_accent);
        let bar = title_bar_height(&base, self.pet.is_some());
        let panel = div()
            .id("overview")
            .track_focus(&open.focus)
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .flex_col()
            .bg(ground)
            .text_size(ui.px(13.0))
            .line_height(relative(1.45))
            .text_color(self.overview_fg(|t| t.agents_text))
            .on_action(
                cx.listener(|this, _: &menu::SelectNext, _, cx| this.choose_in_overview(true, cx)),
            )
            .on_action(cx.listener(|this, _: &menu::SelectPrevious, _, cx| {
                this.choose_in_overview(false, cx)
            }))
            .on_action(cx.listener(|this, _: &menu::OpenSelected, window, cx| {
                let chosen = this.overview.as_ref().and_then(|open| open.chosen.clone());
                if let Some(who) = chosen {
                    this.open_from_overview(&who, window, cx);
                }
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "enter" && event.keystroke.modifiers.platform {
                    cx.stop_propagation();
                    this.open_chosen_file(cx);
                }
            }))
            .on_action(
                cx.listener(|this, _: &menu::ClosePane, window, cx| this.close_popup(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &menu::CloseTab, window, cx| this.close_popup(window, cx)),
            );
        macro_rules! closes_first {
            ($panel:expr, $($action:ident),*) => {
                $panel$(.on_action(cx.listener(|this, _: &menu::$action, window, cx| {
                    this.leave_overview(window, cx)
                })))*
            };
        }
        let panel = closes_first!(
            panel,
            NewShell,
            StopAgent,
            ShowVoiceHub,
            NewWorkspace,
            ToggleFold,
            ToggleSortByName,
            ToggleSidebar,
            ToggleRightSidebar,
            ZoomPane,
            NextTab,
            PreviousTab,
            Tab1,
            Tab2,
            Tab3,
            Tab4,
            Tab5,
            Tab6,
            Tab7,
            Tab8,
            Tab9
        );
        Some(
            panel
                // A little light from above.
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .w_full()
                        .h(relative(0.6))
                        .bg(gpui::linear_gradient(
                            180.0,
                            gpui::linear_color_stop(accent.opacity(0.045), 0.0),
                            gpui::linear_color_stop(accent.opacity(0.0), 1.0),
                        )),
                )
                .children(picture.map(|picture| {
                    let paint = move |bounds: Bounds<Pixels>, _, window: &mut Window, _: &mut _| {
                        picture.paint(bounds.origin, s, window)
                    };
                    let picture = canvas(|_, _, _| {}, paint).absolute().inset_0().size_full();
                    picture.opacity(open.pictured())
                }))
                .child(self.overview_bar(bar, &ui, cx))
                .child({
                    let above = ui.scale(ABOVE) - bar;
                    self.overview_sentence(&page, open, above, &ui)
                        .children(self.overview_voice(&page, open, plan.width, above, &ui, window))
                })
                .children(self.overview_asks(
                    &page.asks,
                    open.clock,
                    window_size.height * ASKS_MOST,
                    &ui,
                    cx,
                ))
                // The lines come as the picture goes.
                .child(
                    self.overview_day(&plan, open, ground, &ui, cx)
                        .opacity(1.0 - open.pictured()),
                )
                .child(self.overview_foot(&page, plan.width, &ui, window, cx))
                .child(cover()),
        )
    }

    /// Its title bar, `height` tall as the traffic lights have it: the window is moved by it, and
    /// the way back at its right.
    fn overview_bar(&self, height: f32, ui: &UiFont, cx: &mut Context<Self>) -> Stateful<Div> {
        let cap = self.overview_fg(|t| t.agents_text).opacity(0.1);
        let bright = self.overview_fg(|t| t.agents_text);
        div()
            .id("overview-bar")
            .relative()
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_end()
            .h(px(height))
            .pr(ui.px(SIDE + PAD))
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
            .child(
                div()
                    .id("overview-back")
                    .flex()
                    .items_center()
                    .gap(ui.px(6.0))
                    .cursor_pointer()
                    .text_size(ui.px(11.5))
                    .text_color(self.overview_fg(|t| t.agents_dimmer))
                    .hover(move |style| style.text_color(bright))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .px(ui.px(6.0))
                            .rounded(ui.px(5.0))
                            .bg(cap)
                            .child("esc"),
                    )
                    .child("Back to panes")
                    .on_click(
                        cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.close_popup(window, cx)
                        }),
                    ),
            )
    }

    /// The sentence, `above` under the bar, and the smaller line under it.
    fn overview_sentence(&self, page: &Page, open: &Open, above: f32, ui: &UiFont) -> Div {
        let (under, colored) = self.overview_under(page);
        // Each part by itself, for one that changed to come up alone.
        let parts = overview_motion::clauses(&page.sentence.pieces);
        let parts = parts.into_iter().enumerate().map(|(nth, pieces)| {
            let mut text = String::new();
            let mut colored = Vec::new();
            for (piece, state) in pieces {
                let from = text.len();
                text.push_str(&piece);
                if let Some(state) = state {
                    let color = HighlightStyle {
                        color: Some(self.overview_fg(state.color())),
                        ..HighlightStyle::default()
                    };
                    colored.push((from..text.len(), color));
                }
            }
            let up = open.clock.clause(open.seen.clause(nth));
            risen(div().max_w_full(), up, ui).child(StyledText::new(text).with_highlights(colored))
        });
        div()
            .relative()
            .flex_shrink_0()
            .pt(px(above.max(0.0)))
            .px(ui.px(SIDE + PAD))
            .child(
                risen(div().flex().flex_wrap(), open.clock.rise(0.0), ui)
                    // As tall before it says anything.
                    .min_h(ui.px(37.0 * 1.18))
                    .text_size(ui.px(37.0))
                    .line_height(relative(1.18))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(self.overview_fg(|t| t.bright))
                    .children(parts),
            )
            .child(
                risen(div(), open.clock.rise(0.07), ui)
                    .mt(ui.px(7.0))
                    .min_h(ui.px(21.0))
                    .text_size(ui.px(14.5))
                    .text_color(self.overview_fg(|t| t.agents_dim))
                    .child(StyledText::new(under).with_highlights(colored)),
            )
    }

    /// The smaller line: what it says, and which limits are used up, which stand out (P5-224).
    fn overview_under(
        &self,
        page: &Page,
    ) -> (String, Vec<(std::ops::Range<usize>, HighlightStyle)>) {
        let mut under = page.sentence.under.clone();
        let mut colored = Vec::new();
        let color = HighlightStyle {
            color: Some(self.overview_fg(State::Error.color())),
            ..HighlightStyle::default()
        };
        for (who, until) in quota::used_up(&page.limits) {
            if !under.is_empty() {
                under.push(' ');
            }
            colored.push((under.len()..under.len() + who.len(), color));
            under.push_str(&who);
            under.push_str(&until);
        }
        (under, colored)
    }

    /// The voice, right of the sentence on a page `width` wide: its wave, and a word for what it
    /// does over the states of the agents. Over the page, for nothing else on it to give way.
    fn overview_voice(
        &self,
        page: &Page,
        open: &Open,
        width: f32,
        above: f32,
        ui: &UiFont,
        window: &Window,
    ) -> Vec<AnyElement> {
        let Some(wave) = &open.wave else {
            return Vec::new();
        };
        let s = ui.scale(1.0);
        let wide = |text: &str, size, weight| ui_text_width(window, ui, text, size, weight) / s;
        let parts = overview_motion::clauses(&page.sentence.pieces).into_iter();
        let sentence: f32 = parts
            .map(|pieces| {
                let text: String = pieces.into_iter().map(|(piece, _)| piece).collect();
                wide(&text, 37.0, FontWeight::SEMIBOLD)
            })
            .sum();
        let under = wide(&self.overview_under(page).0, 14.5, FontWeight::NORMAL);
        let word = wide(wave.word(), 12.5, FontWeight::NORMAL);
        let states = Track::new(width).now + STATUS_GAP;
        let words = SIDE + PAD + sentence.max(under);
        let room = voice_wave::room(words, (states, STATUS_GAP), word, width);
        // The middle of the sentence's line, a little lower.
        let middle = above.max(0.0) + ui.scale(37.0 * 1.18 / 2.0 + 3.0);
        let drawn = room.wave.map(|(left, width)| {
            let strips = wave.strips(width);
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    let origin = bounds.left_center();
                    for strip in &strips {
                        paint_strip(strip, origin, s, window);
                    }
                },
            )
            .absolute()
            .left(ui.px(left))
            .top(px(middle - ui.scale(voice_wave::TALL / 2.0)))
            .w(ui.px(width))
            .h(ui.px(voice_wave::TALL))
            .into_any_element()
        });
        let said = room.word.then(|| {
            div()
                .absolute()
                .left(ui.px(states))
                .top(px(middle - ui.scale(9.0)))
                .text_size(ui.px(12.5))
                .line_height(ui.px(18.0))
                .whitespace_nowrap()
                .text_color(shade(wave.word_shade()))
                .child(wave.word())
                .into_any_element()
        });
        drawn.into_iter().chain(said).collect()
    }

    /// What the keys do, at the foot of a page `width` wide, and right of them the limits.
    fn overview_foot(
        &self,
        page: &Page,
        width: f32,
        ui: &UiFont,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let dim = self.overview_fg(|t| t.agents_dim);
        let picture = self
            .overview
            .as_ref()
            .and_then(|open| open.picture.as_ref());
        let keys = match picture.is_some_and(|picture| !picture.leaving()) {
            true => vec![("⇧⌘N", "New agent"), ("⌘N", "New shell")],
            false => vec![("↑ ↓", "Choose"), ("↵", "Open pane"), ("⌘↵", "Task file")],
        };
        let taken = keys.iter().map(|(keys, does)| {
            let wide = |text| ui_text_width(window, ui, text, 11.5, FontWeight::NORMAL);
            20.0 + 6.0 + (wide(keys) + wide(does)) / ui.scale(1.0)
        });
        let room = width - 2.0 * (SIDE + PAD) - taken.sum::<f32>() - 4.0;
        let limits = self.overview_limits(&page.limits, room, ui, window, cx);
        div()
            .relative()
            .flex_shrink_0()
            .flex()
            .items_end()
            .gap(ui.px(20.0))
            .pt(ui.px(12.0))
            .pb(ui.px(18.0))
            .px(ui.px(SIDE + PAD))
            .text_size(ui.px(11.5))
            .text_color(self.overview_fg(|t| t.agents_dimmer))
            .children(keys.into_iter().map(|(keys, does)| {
                div()
                    .flex()
                    .flex_shrink_0()
                    .gap(ui.px(6.0))
                    .child(div().text_color(dim).child(keys))
                    .child(does)
            }))
            .children(limits)
    }

    /// The mouse came onto `who`'s line, or left it.
    fn overview_hover(
        &self,
        who: Who,
        cx: &mut Context<Self>,
    ) -> impl Fn(&bool, &mut Window, &mut gpui::App) + 'static {
        cx.listener(move |this, on: &bool, _, cx| {
            let Some(open) = &mut this.overview else {
                return;
            };
            let next = match on {
                true => Some(who.clone()),
                false if open.lit(&who) => None,
                false => return,
            };
            if open.chosen != next {
                open.chosen = next;
                cx.notify();
            }
        })
    }

    /// What a click on something of `who`'s does: its pane.
    fn overview_go(
        &self,
        who: Who,
        cx: &mut Context<Self>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static {
        cx.listener(move |this, _: &ClickEvent, window, cx| {
            cx.stop_propagation();
            this.open_from_overview(&who, window, cx)
        })
    }

    /// Who waits for the user: one or two as cards, more as a line each; nothing with nobody.
    fn overview_asks(
        &self,
        asks: &[Ask],
        clock: Clock,
        most: f32,
        ui: &UiFont,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if asks.is_empty() {
            return None;
        }
        let glow = 0.13 * clock.glow();
        let area = risen(div(), clock.rise(0.12), ui)
            .id("overview-asks")
            .max_h(px(most))
            .overflow_y_scroll();
        let area = if asks.len() <= CARDS {
            let cards = asks.iter().enumerate();
            let cards: Vec<_> = cards
                .map(|(index, ask)| self.overview_card(index, ask, glow, ui, cx))
                .collect();
            area.flex()
                .items_start()
                .gap(ui.px(16.0))
                .children(cards)
                // One alone is as wide as each of two.
                .when(asks.len() == 1, |area| area.child(div().flex_1()))
        } else {
            let lines = asks.iter().enumerate();
            let lines: Vec<_> = lines
                .map(|(index, ask)| self.overview_line(index, ask, ui, cx))
                .collect();
            area.px(ui.px(8.0))
                .py(ui.px(7.0))
                .rounded(ui.px(16.0))
                .bg(wash(
                    self.overview_fg(State::Waiting.color()),
                    0.13 + glow,
                    0.045 + glow,
                ))
                .children(lines)
        };
        Some(
            div()
                .relative()
                .flex_shrink_0()
                .pt(ui.px(OVER_ASKS))
                .px(ui.px(SIDE))
                .child(area),
        )
    }

    /// The colour of someone waiting, or in error.
    fn ask_tone(&self, ask: &Ask) -> Hsla {
        let state = if ask.error {
            State::Error
        } else {
            State::Waiting
        };
        self.overview_fg(state.color())
    }

    /// Marks what corral cut short.
    fn incomplete(&self, tone: Hsla, ui: &UiFont) -> Div {
        div()
            .flex_shrink_0()
            .px(ui.px(6.0))
            .rounded(ui.px(5.0))
            .bg(tone.opacity(0.16))
            .text_size(ui.px(11.0))
            .text_color(tone)
            .child("Incomplete")
    }

    /// The way to the pane of someone waiting.
    fn ask_button(
        &self,
        index: usize,
        ask: &Ask,
        ui: &UiFont,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let button = div()
            .id(("overview-ask-open", index))
            .flex_shrink_0()
            .px(ui.px(14.0))
            .py(ui.px(4.0))
            .rounded(ui.px(14.0))
            .bg(self.ask_tone(ask))
            .cursor_pointer()
            .hover(|style| style.opacity(0.88))
            .text_size(ui.px(12.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(hsla(self.theme.overview().bg(|t| t.agents_bg), 1.0));
        if let Some((folder, _)) = ask.look.clone() {
            let look = cx.listener(move |this, _: &ClickEvent, window, cx| {
                cx.stop_propagation();
                this.open_look(&folder, window, cx)
            });
            return Some(button.child("Look").on_click(look));
        }
        let who = ask.who.clone()?;
        Some(
            button
                .child("Open pane")
                .on_click(self.overview_go(who, cx)),
        )
    }

    fn overview_card(
        &self,
        index: usize,
        ask: &Ask,
        glow: f32,
        ui: &UiFont,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let tone = self.ask_tone(ask);
        let last = ask.asks.len().saturating_sub(1);
        let mut button = self.ask_button(index, ask, ui, cx);
        let asked: Vec<_> = ask
            .asks
            .iter()
            .enumerate()
            .map(|(at, (question, options))| {
                let options = options.iter().map(|option| {
                    div()
                        .max_w_full()
                        .px(ui.px(11.0))
                        .py(ui.px(4.0))
                        .rounded(ui.px(14.0))
                        .bg(tone.opacity(0.13))
                        .text_size(ui.px(12.5))
                        .text_color(self.overview_fg(|t| t.agents_text))
                        .child(option.clone())
                });
                let small = ask.look.as_ref().map(|(_, small)| {
                    div()
                        .text_size(ui.px(12.5))
                        .text_color(self.overview_fg(|t| t.agents_dim))
                        .child(small.clone())
                });
                // With the last question, the command and the way to the pane.
                let code = ask.code.as_ref().filter(|_| at == last).map(|code| {
                    let (lines, more) = command_lines(code);
                    // One alone wraps; of several each is cut at the edge.
                    let alone = lines.len() == 1;
                    let end = lines.len().saturating_sub(1);
                    let lines = lines.into_iter().enumerate().map(|(nth, line)| {
                        let cut = ask.cut && more == 0 && nth == end;
                        div()
                            .map(|row| match alone {
                                true => row
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .line_clamp(COMMAND_LINES),
                                false => row.truncate(),
                            })
                            .child(format!("{line}{}", if cut { "…" } else { "" }))
                    });
                    div()
                        .w_full()
                        .min_w(px(0.0))
                        .font(mono_font(&self.template))
                        .text_size(ui.px(12.5))
                        .text_color(tone)
                        .children(lines)
                        .when(more > 0, |code| {
                            let s = if more == 1 { "" } else { "s" };
                            code.child(
                                div()
                                    .text_color(tone.opacity(0.7))
                                    .child(format!("+{more} line{s}")),
                            )
                        })
                });
                div()
                    .child(
                        div()
                            .mt(ui.px(5.0))
                            .mb(ui.px(12.0))
                            .text_size(ui.px(18.0))
                            .line_height(relative(1.35))
                            .text_color(self.overview_fg(|t| t.bright))
                            .overflow_hidden()
                            .text_ellipsis()
                            .line_clamp(COMMAND_LINES)
                            .child(question.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(ui.px(8.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .flex()
                                    .flex_wrap()
                                    .gap(ui.px(8.0))
                                    .children(options)
                                    .children(small)
                                    .children(code),
                            )
                            .children(button.take_if(|_| at == last)),
                    )
            })
            .collect();
        div()
            .id(("overview-ask", index))
            .flex_1()
            .min_w(px(0.0))
            .pt(ui.px(15.0))
            .px(ui.px(18.0))
            .pb(ui.px(16.0))
            .rounded(ui.px(16.0))
            .bg(wash(tone, 0.15 + glow, 0.05 + glow))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(ui.px(8.0))
                    .text_size(ui.px(12.5))
                    .text_color(tone)
                    .child(div().min_w(px(0.0)).truncate().child(ask.label.clone()))
                    .when(ask.cut, |who| who.child(self.incomplete(tone, ui)))
                    .child(div().flex_1())
                    .child(
                        div()
                            .flex_shrink_0()
                            .font_features(even())
                            .child(ask.time.clone()),
                    ),
            )
            .children(asked)
    }

    fn overview_line(
        &self,
        index: usize,
        ask: &Ask,
        ui: &UiFont,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let tone = self.ask_tone(ask);
        let hover = tone.opacity(0.09);
        let (first, more) = match ask.asks.split_first() {
            Some(((text, _), [])) => (text.clone(), String::new()),
            Some(((text, _), rest)) => (text.clone(), format!("+{} more", rest.len())),
            None => Default::default(),
        };
        let more = ask.look.as_ref().map_or(more, |(_, small)| small.clone());
        let code = ask.code.as_ref().map(|code| {
            // One line: the whole of it, its line breaks as spaces.
            let line = code.split_whitespace().collect::<Vec<_>>().join(" ");
            div()
                .min_w(px(0.0))
                .flex_shrink(1.0)
                .truncate()
                .font(mono_font(&self.template))
                .text_size(ui.px(12.5))
                .text_color(tone)
                .child(if ask.cut { format!("{line}…") } else { line })
        });
        div()
            .id(("overview-ask", index))
            .flex()
            .items_center()
            .gap(ui.px(14.0))
            .h(ui.px(36.0))
            .pl(ui.px(10.0))
            .pr(ui.px(8.0))
            .rounded(ui.px(10.0))
            .hover(move |style| style.bg(hover))
            .child(
                div()
                    .flex_shrink_0()
                    .w(ui.px(170.0))
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(tone)
                    .child(ask.label.clone()),
            )
            .child(
                div()
                    .min_w(px(0.0))
                    // The question gives way; the few words before a command do not.
                    .flex_shrink(if code.is_some() { 0.0 } else { 1.0 })
                    .truncate()
                    .text_size(ui.px(14.0))
                    .text_color(self.overview_fg(|t| t.bright))
                    .child(first),
            )
            .children(code)
            .when(!more.is_empty(), |line| {
                line.child(
                    div()
                        .flex_shrink_0()
                        .text_size(ui.px(12.0))
                        .text_color(self.overview_fg(|t| t.agents_dim))
                        .child(more),
                )
            })
            .when(ask.cut, |line| line.child(self.incomplete(tone, ui)))
            .child(div().flex_1())
            .child(
                div()
                    .flex_shrink_0()
                    .font_features(even())
                    .text_color(tone)
                    .child(ask.time.clone()),
            )
            .children(self.ask_button(index, ask, ui, cx))
    }

    /// A colour of the page's own (P5-257), not the theme's.
    pub(super) fn overview_fg(&self, pick: Pick) -> Hsla {
        hsla(self.theme.overview().fg(pick), 1.0)
    }

    fn shades(&self, ground: Hsla) -> Shades {
        let toward = |share: f32| ground.blend(self.overview_fg(|t| t.agents_dim).opacity(share));
        Shades {
            ground,
            hour: toward(0.13),
            line: toward(0.35),
            fork: toward(0.5),
            light: light(self.overview_fg(State::Working.color())),
        }
    }

    /// The ground of a group, over the page's: a little lighter than it.
    fn band(&self) -> Hsla {
        self.overview_fg(|t| t.agents_accent).opacity(0.055)
    }

    /// What someone did before in `state`, fainter than what goes on.
    fn before(&self, state: State, ground: Hsla) -> Hsla {
        let color = match state {
            State::Working => self.overview_fg(|t| t.agents_accent).opacity(0.45),
            _ => self.overview_fg(state.color()).opacity(0.5),
        };
        ground.blend(color)
    }

    /// A stretch's bar from `from` to `to`, and what is said of it.
    fn overview_stretches(
        &self,
        ink: &mut Ink,
        stretches: &[overview::Stretch],
        (from, to): (f32, f32),
        (y, thick): (f32, f32),
        drawn: Drawn,
    ) {
        let Drawn { track, now, .. } = drawn;
        for stretch in stretches {
            let mut left = track.at(stretch.from).clamp(from, to);
            let mut right = track.at(stretch.to).clamp(from, to);
            let shown = if stretch.now { 1.0 } else { drawn.before };
            let color = self.before(stretch.state, drawn.shades.ground);
            if stretch.now {
                left = left.min(right - 7.0);
            } else if track.at(stretch.to) <= from || track.at(stretch.from) >= to {
                continue;
            } else {
                // The shortest is still to be seen.
                right = right.max(left + 2.0);
            }
            if left < drawn.stop {
                ink.bars.push(Bar {
                    from: left,
                    to: right.min(drawn.stop),
                    y,
                    thick,
                    color: color.opacity(shown),
                    end: stretch.now.then(|| self.overview_fg(stretch.state.color())),
                });
            }
            let did = match stretch.state {
                State::Waiting => "Waited for you",
                State::Quiet => "No output",
                State::Error => "Error",
                _ => "Worked",
            };
            let began = clock(now - stretch.from);
            let ended = if stretch.now {
                "now".to_owned()
            } else {
                clock(now - stretch.to)
            };
            let said = format!("{did} {began} to {ended}");
            ink.said.push((left, right, y, said.into()));
        }
    }

    /// `row`'s line in the timeline, from `left` on, `nth` from the top; `way` is the one its
    /// light goes, and `horse` what runs there. It is a controller's with `lead`.
    fn overview_lane(
        &self,
        ink: &mut Ink,
        (row, nth, lead): (&Row, usize, bool),
        (left, y): (f32, f32),
        (way, horse): (Way, Option<Horse>),
        open: &Open,
        mut drawn: Drawn,
    ) {
        let Drawn { track, clock, .. } = drawn;
        if let Some(horse) = horse {
            drawn.stop = horse.stop;
            ink.horses.push(horse);
        }
        let (lane, state) = (&row.lane, row.state);
        for (index, (from, to)) in lane.runs.iter().enumerate() {
            let from = if index == 0 { left } else { track.at(*from) };
            let to = track.at(*to).min(drawn.stop);
            if to > from {
                ink.lines.push((from, to, y, drawn.shades.line));
            }
        }
        let thick = if lead { THICK } else { THINNER };
        let within = (left.min(track.now), track.now);
        self.overview_stretches(ink, &lane.stretches, within, (y, thick), drawn);
        let color = self.overview_fg(state.color());
        let radius = if lead { 6.5 } else { 5.0 };
        let (seen, changed) = open.seen.of(&row.who);
        let mut ring = |thick: f32, (large, shown): (f32, f32)| {
            let color = color.opacity(shown);
            let ring = (track.now, y, radius * large, thick * large, color);
            ink.rings.push(ring);
        };
        if state == State::Working {
            // None while the horse is still on its way.
            let there = horse.is_none_or(|horse| horse.x >= track.now);
            if let Some((share, shown)) = clock.light(seen).filter(|_| there) {
                for (long, strength, wide) in TAILS {
                    let tail = way.tail(share, long);
                    ink.lights
                        .extend(tail.map(|tail| (tail, thick * wide, strength * shown)));
                }
            }
        }
        let burst = clock.burst(changed);
        burst.into_iter().for_each(|out| ring(2.0, out));
        // The horse stands for its dot.
        let bare = 1.0 - horse.map_or(0.0, |horse| horse.shown);
        if state == State::Working {
            return;
        }
        let (large, landed) = clock.land(nth);
        let landed = landed * bare;
        let radius = radius * large;
        let (halo, shown) = match state {
            State::Waiting => clock.halo(),
            State::Error => (1.0, 0.2),
            _ => (0.0, 0.0),
        };
        if shown > 0.0 {
            let color = color.opacity(shown * landed);
            ink.halos.push((track.now, y, 2.1 * radius * halo, color));
        }
        let breath = clock.breath(seen) * landed;
        let hollow = (state == State::Idle).then_some(breath);
        let color = color.opacity(hollow.unwrap_or(landed));
        ink.dots.push((track.now, y, radius, color, hollow));
    }

    /// Everything of the timeline but its words.
    fn overview_ink(&self, plan: &Plan, open: &Open, shades: Shades, now: f64) -> Ink {
        let (track, clock) = (plan.track, open.clock);
        let sweep = clock.sweep();
        let mut ink = Ink {
            edge: sweep.map(|swept| swept * (plan.width + SIDE)),
            working: self.overview_fg(State::Working.color()),
            ..Ink::default()
        };
        // Where the line of the controller above begins.
        let mut lead = track.left;
        for ago in hours(now) {
            ink.hours.push((track.at(ago), plan.height));
        }
        let drawn = |row: &Row| Drawn {
            track,
            shades,
            now,
            clock,
            before: open.before(row.who.machine.as_ref()),
            stop: f32::INFINITY,
        };
        for line in &plan.lines {
            let y = line.top + line.middle;
            match &line.what {
                What::Lead(_, row, done) => {
                    let drawn = drawn(row);
                    let fork = shades.fork.opacity(drawn.before);
                    for (level, done) in done {
                        let (from, to) = track.ends(done);
                        let low = y + LOOP_DROP + LOOP_EVERY * *level as f32;
                        let reach = LOOP.min((to - from) / 2.0);
                        let bent = reach / LOOP;
                        // It was there before the timeline begins.
                        let whole = done.from < SPAN;
                        let flat = (if whole { from + reach } else { from }, to - reach);
                        if whole {
                            let (a, b) = (from + 16.0 * bent, from + 6.0 * bent);
                            ink.bends
                                .push(([(from, y), (a, y), (b, low), (flat.0, low)], fork));
                        }
                        let (a, b) = (to - 6.0 * bent, to - 16.0 * bent);
                        ink.bends
                            .push(([(flat.1, low), (a, low), (b, y), (to, y)], fork));
                        ink.lines.push((flat.0, flat.1, low, fork));
                        let stretches = &done.stretches;
                        self.overview_stretches(&mut ink, stretches, flat, (low, ENDED), drawn);
                    }
                    let left = row.lane.began().map_or(track.now, |ago| track.at(ago));
                    lead = left;
                    let horse = Horse::of(row, (left, y), track, open);
                    let end = horse.map_or(track.now, |horse| horse.stop);
                    let way = (Way::new(None, left, (left, end, y)), horse);
                    let lane = (*row, line.nth, true);
                    self.overview_lane(&mut ink, lane, (left, y), way, open, drawn);
                }
                What::Agent(row, sent) => {
                    if let Some(sent) = sent {
                        // It comes with the words beside it.
                        let (up, _) = clock.words(line.nth);
                        ink.sent.push((*sent, shades.fork.opacity(up)));
                        let light = clock.light(open.seen.of(&row.who).0);
                        if let Some((share, shown)) = light.filter(|_| row.state == State::Working)
                        {
                            let to = (SENT_END, sent.to);
                            let way = Way::down((SENT, sent.foot), to, SENT_BEND);
                            for (long, strength, thick) in SENT_TAILS {
                                let tail = way.tail(share, long);
                                ink.sent_lights
                                    .extend(tail.map(|tail| (tail, thick, strength * shown * up)));
                            }
                        }
                    }
                    let began = row.lane.began();
                    let mut left = began.map_or(track.now, |ago| track.at(ago));
                    let mut bend = None;
                    if let Some(Sent { line: from, .. }) = sent
                        && began.is_some_and(|ago| ago < SPAN)
                    {
                        let x = left.min(track.now - FORK_LAST);
                        left = x + FORK;
                        let down = [(x, *from), (x + 22.0, *from), (x + 8.0, y), (left, y)];
                        ink.bends.push((down, shades.fork));
                        bend = Some(down);
                    }
                    let horse = Horse::of(row, (left, y), track, open);
                    let end = horse.map_or(track.now, |horse| horse.stop);
                    let way = (Way::new(bend, lead, (left, end, y)), horse);
                    let lane = (*row, line.nth, false);
                    self.overview_lane(&mut ink, lane, (left, y), way, open, drawn(row));
                }
                What::Repository(_) | What::Machine(_) => {}
            }
        }
        ink
    }

    /// The lines, which scroll when there are too many.
    fn overview_day(
        &self,
        plan: &Plan,
        open: &Open,
        ground: Hsla,
        ui: &UiFont,
        cx: &mut Context<Self>,
    ) -> Div {
        let area = div().relative().flex_1().min_h(px(0.0)).mt(ui.px(OVER_DAY));
        if plan.lines.is_empty() {
            return area;
        }
        let s = ui.scale(1.0);
        let time = now();
        let band = self.band();
        let bands = plan.bands.iter().map(|&(top, end)| {
            div()
                .absolute()
                .left(ui.px(SIDE))
                .right(ui.px(SIDE))
                .top(ui.px(top))
                .h(ui.px(end - top))
                .rounded(ui.px(BAND_ROUND))
                .bg(band)
        });
        let bands: Vec<_> = bands.collect();
        let glow = self.overview_glow(plan, s);
        // What the lines stand on.
        let within = ground.blend(band);
        let shades = self.shades(within);
        let ink = Rc::new(self.overview_ink(plan, open, shades, time));
        let painted = ink.clone();
        let drawn = canvas(
            |_, _, _| {},
            move |bounds, _, window, _| painted.paint(shades, bounds, s, window),
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        let track = plan.track;
        let label = |x: f32, y: f32| {
            div()
                .absolute()
                .left(ui.px(x - 100.0))
                .top(ui.px(y))
                .w(ui.px(200.0))
                .text_center()
                .whitespace_nowrap()
                .text_size(ui.px(11.0))
                .line_height(ui.px(16.0))
                .font_features(even())
                .text_color(self.overview_fg(|t| t.agents_dimmer))
        };
        let marks = hours(time).map(|ago| label(track.at(ago), 2.0).child(clock(time - ago)));
        let accent = self.overview_fg(|t| t.agents_accent);
        let long = plan.height - 24.0;
        let falling = light(accent);
        let fall = open.clock.fall();
        let gaps = ink.horses.iter().map(|horse| {
            let (top, end, hides) = horse.gap(track.now);
            (top - 24.0, end - 24.0, hides)
        });
        let gaps: Vec<_> = gaps.filter(|(.., hides)| *hides > 0.0).collect();
        // Now: from its clock down behind every line, and the light on it, but where a horse is.
        let upright = |wide: f32, (top, end, shown): (f32, f32, f32)| {
            div()
                .absolute()
                .left(ui.px(track.now - wide / 2.0))
                .top(ui.px(24.0 + top))
                .w(ui.px(wide))
                .h(ui.px(end - top))
                .overflow_hidden()
                .opacity(shown)
        };
        let nows = broken(long, &gaps).into_iter().flat_map(|piece| {
            let whole = div().absolute().left_0().w_full();
            let line = whole.top(ui.px(-piece.0)).h(ui.px(long));
            let falling = fall.map(|(share, shown)| {
                let top = share * (long + FALLING) - FALLING;
                let light = div().absolute().left_0().w_full().h(ui.px(FALLING));
                let light = light.top(ui.px(top - piece.0)).opacity(shown);
                upright(2.0, piece).child(light.bg(wash_down(falling, 0.0, 1.0)))
            });
            let line = upright(1.0, piece).child(line.bg(wash_down(accent, 0.75, 0.08)));
            [Some(line), falling].into_iter().flatten()
        });
        let nows: Vec<_> = nows.collect();
        // As the page opens the names come with what they stand under.
        let edge = ink.edge.unwrap_or(f32::INFINITY);
        let before = open.before(None);
        let names = plan.lines.iter().flat_map(|line| {
            let done = match &line.what {
                What::Lead(_, _, done) => done.as_slice(),
                _ => &[],
            };
            let y = line.top + line.middle + LOOP_DROP + 5.0;
            done.iter().map(move |(level, done)| {
                let (from, to) = track.ends(done);
                ((from + to) / 2.0, y + LOOP_EVERY * *level as f32, &done.id)
            })
        });
        let names = names.map(|(x, y, id)| {
            let shown = ((edge - x) / LOOP).clamp(0.0, 1.0) * before;
            label(x, y).opacity(shown).child(id.clone())
        });
        let words: Vec<AnyElement> = plan
            .lines
            .iter()
            .map(|line| self.overview_words(line, plan, open, within, ui, cx))
            .collect();
        let tip = open.tip.as_ref().map(|tip| {
            div()
                .absolute()
                .left(ui.px(tip.x - 160.0))
                .top(ui.px(tip.y - 37.0))
                .w(ui.px(320.0))
                .flex()
                .justify_center()
                .child(
                    div()
                        .px(ui.px(10.0))
                        .py(ui.px(4.0))
                        .rounded(ui.px(9.0))
                        .bg(ground.blend(self.overview_fg(|t| t.agents_text).opacity(0.12)))
                        .whitespace_nowrap()
                        .text_size(ui.px(12.0))
                        .line_height(ui.px(17.0))
                        .font_features(even())
                        .text_color(self.overview_fg(|t| t.bright))
                        .child(tip.text.clone()),
                )
        });
        let more = open.day.max_offset().y + open.day.offset().y > px(1.0);
        let day = open.day.clone();
        let under = ink.clone();
        area.child(
            div()
                .id("overview-day")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&open.day)
                .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                    let at = event.position - day.bounds().origin - day.offset();
                    let (x, y) = (f32::from(at.x) / s, f32::from(at.y) / s);
                    let said = under
                        .said
                        .iter()
                        .rev()
                        .find(|(from, to, middle, _)| {
                            (*from..=*to).contains(&x) && (middle - y).abs() < 13.0
                        })
                        .map(|(_, _, y, text)| Tip {
                            x,
                            y: *y,
                            text: text.clone(),
                        });
                    this.show_overview_tip(said, cx);
                }))
                .on_hover(cx.listener(|this, on: &bool, _, cx| {
                    if !on {
                        this.show_overview_tip(None, cx);
                    }
                }))
                .child(
                    div()
                        .relative()
                        .w_full()
                        .h(ui.px(plan.height))
                        .children(bands)
                        .children(glow)
                        .children(words)
                        .children(nows)
                        .child(drawn)
                        .children(marks)
                        .child(
                            label(track.now, 2.0)
                                .text_size(ui.px(12.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(accent)
                                .child(clock(time)),
                        )
                        .children(names)
                        .children(tip),
                ),
        )
        // What goes on below fades out.
        .when(more, |area| {
            area.child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .w_full()
                    .h(ui.px(FADE))
                    .bg(gpui::linear_gradient(
                        180.0,
                        gpui::linear_color_stop(ground.opacity(0.0), 0.0),
                        gpui::linear_color_stop(ground, 1.0),
                    )),
            )
        })
    }

    /// Where the user came from: a light behind that agent's avatar (P5-247, P5-258), on the ground
    /// of its group.
    fn overview_glow(&self, plan: &Plan, s: f32) -> Option<impl IntoElement + use<>> {
        let came = |line: &&Line| line.who().is_some_and(|who| self.in_front(who));
        let line = plan.lines.iter().find(came)?;
        let glow = line.glow(plan.room);
        let mut bands = plan.bands.iter();
        let &(top, end) = bands.find(|(top, end)| (*top..*end).contains(&line.top))?;
        let band = Band {
            left: SIDE,
            top,
            end,
            round: BAND_ROUND,
        };
        let color = self.overview_fg(|t| t.agents_accent);
        let paint = move |bounds: Bounds<Pixels>, _, window: &mut Window, cx: &mut gpui::App| {
            glow.paint(band, color, (bounds.origin, s), window, cx)
        };
        Some(canvas(|_, _, _| {}, paint).absolute().inset_0())
    }

    fn show_overview_tip(&mut self, tip: Option<Tip>, cx: &mut Context<Self>) {
        if let Some(open) = &mut self.overview
            && open.tip != tip
        {
            open.tip = tip;
            cx.notify();
        }
    }

    /// A line's words, and what a click on it does.
    fn overview_words(
        &self,
        line: &Line,
        plan: &Plan,
        open: &Open,
        ground: Hsla,
        ui: &UiFont,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let clock = open.clock;
        let (shown, down) = clock.words(line.nth);
        let at = |x: f32, y: f32| div().absolute().left(ui.px(x)).top(ui.px(y));
        let words_at = |x: f32, y: f32| at(x, y + down).opacity(shown);
        let (name, row) = match &line.what {
            What::Lead(name, row, _) => (Some(*name), *row),
            What::Agent(row, _) => (None, *row),
            What::Repository(name) => {
                return words_at(SIDE + PAD, line.top)
                    .w(ui.px(words_end(plan.width) - SIDE - PAD))
                    .child(self.overview_name(name, true, plan.room, ui).truncate())
                    .into_any_element();
            }
            What::Machine(name) => {
                return words_at(SIDE + PAD, line.top + 4.0)
                    .text_size(ui.px(12.0))
                    .text_color(self.overview_fg(|t| t.agents_dimmer))
                    .child(format!("On {name}"))
                    .into_any_element();
            }
        };
        let who = match &row.who.machine {
            Some(machine) => format!("{machine}:{}", row.who.name),
            None => row.who.name.clone(),
        };
        let id = |part: &str| SharedString::from(format!("overview-{part}-{who}"));
        let idle = row.state == State::Idle;
        let accent = self.overview_fg(|t| t.agents_accent);
        let lit = open.lit(&row.who);
        // Lit a while too when its state has changed.
        let resting = if lit { 0.065 } else { 0.0 };
        let changed = clock.wash(open.seen.of(&row.who).1);
        let lit_ground = accent.opacity(resting + (0.17 - resting) * changed);
        let start = if name.is_some() {
            LEAD_WORDS
        } else {
            AGENT_WORDS
        };
        let width = words_end(plan.width) - start;
        let text = if idle {
            self.soft()
        } else {
            self.overview_fg(|t| t.agents_text)
        };
        let dimmer = self.overview_fg(|t| t.agents_dimmer);
        let first = div().flex().items_baseline().gap(ui.px(11.0));
        let first = match name {
            Some(name) => first.child(self.overview_name(name, !idle, plan.room, ui)),
            None => first
                .text_size(ui.px(if plan.room.lines > 0 { 14.0 } else { 13.5 }))
                .line_height(ui.px(22.0))
                .text_color(self.overview_fg(|t| t.agents_dim))
                .child(
                    div()
                        .flex_shrink_0()
                        .max_w(relative(0.6))
                        .truncate()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(text)
                        .child(row.name.clone()),
                )
                .children(row.id.as_ref().map(|task| {
                    div()
                        .flex_shrink_0()
                        .font_features(even())
                        .child(task.clone())
                }))
                .when(!row.title.is_empty(), |first| {
                    first.child(div().min_w(px(0.0)).truncate().child(row.title.clone()))
                }),
        };
        let first = first.when(plan.room.lines == 0, |first| {
            first.child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .truncate()
                    .text_size(ui.px(12.5))
                    .text_color(dimmer)
                    .child(said(row)),
            )
        });
        let second = (plan.room.lines > 0).then(|| {
            let second = div()
                .overflow_hidden()
                .text_ellipsis()
                .text_size(ui.px(12.5));
            match name {
                Some(_) => second
                    .mt(ui.px(1.0))
                    .line_height(ui.px(18.0))
                    .text_color(self.overview_fg(|t| t.agents_dim))
                    .line_clamp(said_lines(row, plan.room, plan.width)),
                None => second
                    .line_height(ui.px(17.0))
                    .text_color(dimmer)
                    .line_clamp(1),
            }
            .child(said(row))
        });
        let half = match (name, plan.room.lines) {
            (None, _) => 11.0,
            (Some(_), 0) => 12.0,
            _ => 13.0,
        };
        let status = match row.time.as_str() {
            "" => row.words.to_owned(),
            time => format!("{} {time}", row.words),
        };
        let button = |part: &str, words: &'static str| {
            div()
                .id(id(part))
                .flex_shrink_0()
                .px(ui.px(10.0))
                .rounded(ui.px(11.0))
                .cursor_pointer()
                .hover(|style| style.opacity(0.88))
                .text_size(ui.px(12.0))
                .line_height(ui.px(22.0))
                .child(words)
        };
        let lit_solid = ground.blend(lit_ground);
        let ((side, left), above) = face_place(name.is_some(), plan.room);
        let brand = row.kind.as_deref().map(card::brand);
        let face = (brand.as_ref(), row.who.name.as_str());
        let lively = !matches!(row.state, State::Idle | State::Reply);
        let face = crate::sidebar::face(self.theme.overview(), ui, face, side, lively);
        let crown = name.map(|_| {
            // On the light, where there is one.
            let under = if self.in_front(&row.who) {
                let glow = line.glow(plan.room);
                let (x, y) = (
                    left + CROWN_AT.0,
                    line.top + line.middle - above + CROWN_AT.1,
                );
                let half = crate::sidebar::CROWN_PAD / 2.0;
                let shown = glow.at((x + half, y + half));
                ground.blend(accent.opacity(shown)).blend(lit_ground)
            } else {
                lit_solid
            };
            crate::sidebar::crown_disc(self.theme.overview(), ui, under)
                .left(ui.px(CROWN_AT.0))
                .top(ui.px(CROWN_AT.1))
        });
        let avatar = words_at(left - SIDE, line.middle - above)
            .child(face)
            .children(crown);
        // Over the end of the words, which fade under them.
        let ways = lit.then(|| {
            div()
                .absolute()
                .right_0()
                .top(ui.px(half - 11.0))
                .flex()
                .gap(ui.px(6.0))
                .pl(ui.px(26.0))
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .w(ui.px(22.0))
                        .h_full()
                        .bg(gpui::linear_gradient(
                            90.0,
                            gpui::linear_color_stop(lit_solid.opacity(0.0), 0.0),
                            gpui::linear_color_stop(lit_solid, 1.0),
                        )),
                )
                .child(
                    div()
                        .absolute()
                        .left(ui.px(22.0))
                        .right_0()
                        .top_0()
                        .h_full()
                        .bg(lit_solid),
                )
                .child(
                    button("open", "Open pane")
                        .bg(accent)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(ground)
                        .on_click(self.overview_go(row.who.clone(), cx)),
                )
                .children(row.file.clone().map(|file| {
                    button("file", "Task file")
                        .bg(ground.blend(accent.opacity(0.18)))
                        .text_color(self.overview_fg(|t| t.agents_text))
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            cx.open_with_system(&file);
                        })
                }))
        });
        div()
            .id(id("row"))
            .absolute()
            .left(ui.px(SIDE))
            .right(ui.px(SIDE))
            .top(ui.px(line.top))
            .h(ui.px(line.height - 2.0))
            .rounded(ui.px(12.0))
            .cursor_pointer()
            .when(lit || changed > 0.0, |line| line.bg(lit_ground))
            .on_hover(self.overview_hover(row.who.clone(), cx))
            .on_click(self.overview_go(row.who.clone(), cx))
            .child(avatar)
            .child(
                words_at(start - SIDE, line.middle - half)
                    .w(ui.px(width))
                    .child(first)
                    .children(second)
                    .children(ways),
            )
            .child(
                at(plan.track.now + STATUS_GAP - SIDE, line.middle - 9.0)
                    .opacity(clock.status(line.nth))
                    .text_size(ui.px(12.5))
                    .line_height(ui.px(18.0))
                    .whitespace_nowrap()
                    .font_features(even())
                    .text_color(if idle {
                        self.overview_fg(|t| t.agents_dim)
                    } else {
                        self.overview_fg(row.state.color())
                    })
                    .child(status),
            )
            .into_any_element()
    }

    /// The names of those with nothing going on: softer than the others, not faint.
    fn soft(&self) -> Hsla {
        let text = self.overview_fg(|t| t.agents_text);
        self.overview_fg(|t| t.agents_dim).blend(text.opacity(0.45))
    }

    /// A repository's name at the head of its lines.
    fn overview_name(&self, name: &str, bright: bool, room: &Room, ui: &UiFont) -> Div {
        let (size, height) = if room.lines > 0 {
            (19.0, 26.0)
        } else {
            (16.0, 24.0)
        };
        div()
            .flex_shrink_0()
            .max_w_full()
            .text_size(ui.px(size))
            .line_height(ui.px(height))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(if bright {
                self.overview_fg(|t| t.bright)
            } else {
                self.soft()
            })
            .child(name.to_owned())
    }
}

/// `element` as much of it shows and as far under its place as `up` says.
fn risen(element: Div, (shown, down): (f32, f32), ui: &UiFont) -> Div {
    element.relative().top(ui.px(down)).opacity(shown)
}

/// `color` across what waits, fainter to the right.
fn wash(color: Hsla, from: f32, to: f32) -> gpui::Background {
    gpui::linear_gradient(
        100.0,
        gpui::linear_color_stop(color.opacity(from), 0.0),
        gpui::linear_color_stop(color.opacity(to), 1.0),
    )
}

/// The line of now, `long` from the top, where the horses on it leave it whole: from, to, and how
/// much of it shows there. Each `gap` is a horse's: from, to, and how much it hides.
fn broken(long: f32, gaps: &[(f32, f32, f32)]) -> Vec<(f32, f32, f32)> {
    let mut pieces = Vec::new();
    let mut from = 0.0;
    let mut hid = 0.0_f32;
    for &(top, end, hides) in gaps {
        // What little is left between two horses goes with them.
        let shown = if top - from < CRUMB {
            1.0 - hid.min(hides)
        } else {
            1.0
        };
        if shown > 0.0 {
            pieces.push((from, top, shown));
        }
        hid = hides;
        if hides < 1.0 {
            pieces.push((top, end, 1.0 - hides));
        }
        from = end;
    }
    pieces.push((from, long, 1.0));
    pieces
}

/// `color` from the top down.
fn wash_down(color: Hsla, from: f32, to: f32) -> gpui::Background {
    gpui::linear_gradient(
        180.0,
        gpui::linear_color_stop(color.opacity(from), 0.0),
        gpui::linear_color_stop(color.opacity(to), 1.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use overview::Lane;

    #[test]
    fn the_page_grows_with_the_window_to_a_point_and_never_shrinks() {
        for (width, height, grown) in [
            (1440.0, 880.0, 1.0),
            (1000.0, 1200.0, 1.0),
            (1728.0, 1100.0, 1.15),
            (2560.0, 968.0, 1.1),
            (2045.0, 1275.0, 1.15),
            (5120.0, 2880.0, 1.15),
        ] {
            assert!(
                (growth(width, height) - grown).abs() < 1e-3,
                "{width} × {height}"
            );
        }
    }

    /// P5-252: no crumbs of it between two horses, and it comes back as one goes.
    #[test]
    fn the_line_of_now_is_broken_at_the_horses() {
        assert_eq!(broken(200.0, &[]), [(0.0, 200.0, 1.0)]);
        assert_eq!(
            broken(200.0, &[(50.0, 75.0, 1.0)]),
            [(0.0, 50.0, 1.0), (75.0, 200.0, 1.0)]
        );
        assert_eq!(
            broken(200.0, &[(50.0, 75.0, 1.0), (81.0, 106.0, 1.0)]),
            [(0.0, 50.0, 1.0), (106.0, 200.0, 1.0)]
        );
        assert_eq!(
            broken(200.0, &[(50.0, 75.0, 0.25)]),
            [(0.0, 50.0, 1.0), (50.0, 75.0, 0.75), (75.0, 200.0, 1.0)]
        );
    }

    fn row(name: &str) -> Row {
        Row {
            who: Who {
                machine: None,
                name: name.into(),
            },
            state: State::Idle,
            words: "Idle",
            time: "4m".into(),
            kind: None,
            name: name.into(),
            id: None,
            title: String::new(),
            topic: None,
            now: "Done.".into(),
            file: None,
            lane: Lane::default(),
        }
    }

    /// `count` repositories, each a controller with `agents` under it.
    fn page(count: usize, agents: usize) -> Page {
        let block = |at: usize| overview::Block {
            name: format!("r{at}"),
            lead: Some(row(&format!("r{at}/main"))),
            done: Vec::new(),
            rows: (0..agents).map(|a| row(&format!("r{at}/{a}"))).collect(),
        };
        Page {
            blocks: (0..count).map(block).collect(),
            ..Page::default()
        }
    }

    fn done(id: &str, from: f64, to: f64) -> Done {
        Done {
            id: id.into(),
            from: from * 60.0,
            to: to * 60.0,
            stretches: Vec::new(),
        }
    }

    #[test]
    fn more_lines_are_first_closer_then_smaller_and_only_then_scroll() {
        let large = (2045.0, 1275.0);
        let fits = |count, agents, window| fit(&page(count, agents), window, 1.0);
        assert_eq!(fits(8, 0, large), (1.15, 0));
        assert_eq!(fits(9, 0, large), (1.15, 1));
        assert_eq!(fits(9, 1, large), (1.15, 2));
        let (grown, room) = fits(10, 1, large);
        assert!((grown - 1.075).abs() < 1e-3 && room == 2, "{grown} {room}");
        assert_eq!(fits(11, 1, large), (1.0, 2));
        assert_eq!(fits(60, 1, large), (1.0, 2));
        // In a window as drawn for, there is no smaller; a larger font takes room as growing does.
        assert_eq!(fits(3, 0, DRAWN), (1.0, 0));
        assert_eq!(fits(5, 1, DRAWN), (1.0, 2));
        assert_eq!(fit(&page(4, 0), DRAWN, 1.5), (1.0, 2));
        // What waits takes room too.
        let mut waits = page(5, 0);
        assert_eq!(fit(&waits, DRAWN, 1.0), (1.0, 0));
        waits.asks = vec![Ask {
            who: None,
            look: None,
            label: String::new(),
            error: false,
            time: String::new(),
            asks: Vec::new(),
            code: None,
            cut: false,
        }];
        assert_eq!(fit(&waits, DRAWN, 1.0), (1.0, 1));
    }

    #[test]
    fn a_card_shows_three_lines_of_a_command_and_says_how_many_more() {
        let long = (1..=41).map(|n| format!("line {n}\n")).collect::<String>();
        let long = format!("\n{long}");
        assert_eq!(
            command_lines(&long),
            (vec!["line 1", "line 2", "line 3"], 38)
        );
        assert_eq!(command_lines("a\nb\nc\n"), (vec!["a", "b", "c"], 0));
        assert_eq!(command_lines("cargo test"), (vec!["cargo test"], 0));
        let ask = |code: &str| Ask {
            who: None,
            look: None,
            label: String::new(),
            error: false,
            time: String::new(),
            asks: Vec::new(),
            code: Some(code.into()),
            cut: false,
        };
        assert_eq!(asks_height(&[ask("cargo test")]), 146.0);
        assert_eq!(asks_height(&[ask(&long)]), 146.0 + 3.0 * 18.0);
    }

    #[test]
    fn a_controllers_line_is_as_tall_as_its_words_and_groups_stand_apart() {
        let long = "The new version is installed. Quit paddock, open it again and press the keys.";
        let heights = |state: State, now: &str| {
            let mut page = page(2, 2);
            let lead = page.blocks[0].lead.as_mut().unwrap();
            (lead.state, lead.now) = (state, now.into());
            ROOMS.each_ref().map(|room| {
                let plan = Plan::new(&page, room, 1440.0);
                let tops = plan.lines.iter().map(|line| line.top);
                let tops: Vec<f32> = tops.collect();
                (tops[1] - tops[0], tops[2] - tops[1], tops[3] - tops[2])
            })
        };
        let rest = [(47.0, 77.0), (45.0, 71.0), (31.0, 52.0)];
        let with = |leads: [f32; 3]| {
            let all = leads.iter().zip(rest);
            let all: Vec<_> = all.map(|(lead, (row, last))| (*lead, row, last)).collect();
            [all[0], all[1], all[2]]
        };
        for state in [State::Idle, State::Reply] {
            assert_eq!(heights(state, long), with([86.0, 68.0, 40.0]));
            assert_eq!(heights(state, "Done."), with([68.0, 68.0, 40.0]));
        }
        // A tool, a question, an error: one line, however long.
        for state in [State::Working, State::Waiting, State::Error, State::Quiet] {
            for now in ["Bash", long] {
                assert_eq!(heights(state, now), with([68.0, 68.0, 40.0]));
            }
        }
    }

    /// An agent whose name has no repository in it stands without a title over it (P5-247).
    #[test]
    fn a_group_without_a_name_has_no_empty_line_over_it() {
        let mut page = page(1, 1);
        page.blocks[0].lead = None;
        for (name, lines) in [("gull", 2), ("", 1)] {
            page.blocks[0].name = name.into();
            let plan = Plan::new(&page, &ROOMS[0], 1440.0);
            assert_eq!(plan.lines.len(), lines, "{name:?}");
            assert!(matches!(plan.lines[lines - 1].what, What::Agent(..)));
        }
    }

    #[test]
    fn a_controller_is_linked_to_those_it_sent_and_nobody_else_is() {
        let mut page = page(2, 2);
        page.blocks[1].lead = None;
        page.machines.push(overview::Machine {
            label: "m".into(),
            rows: vec![row("a")],
        });
        for (room, foot, off) in [(0, 20.0, 1.0), (1, 20.0, 1.0), (2, 16.0, 0.0)] {
            let plan = Plan::new(&page, &ROOMS[room], 1440.0);
            let middle = |at: usize| plan.lines[at].top + plan.lines[at].middle;
            let sent = plan.lines.iter().map(|line| match line.what {
                What::Agent(_, sent) => sent,
                _ => None,
            });
            let foot = middle(0) + foot;
            let to = |at: usize, from: f32| {
                Some(Sent {
                    line: middle(0),
                    foot,
                    from,
                    to: middle(at) + off,
                })
            };
            // Each goes on from where the one above turned off.
            let second = to(2, middle(1) + off - SENT_BEND);
            let links = [None, to(1, foot), second, None, None, None, None, None];
            assert_eq!(sent.collect::<Vec<_>>(), links);
            // A ground for each group, clear of the next.
            let (first, last) = (
                |at: usize| plan.lines[at].top - BAND_OVER,
                |at: usize| plan.lines[at].top + plan.lines[at].height + BAND_UNDER,
            );
            assert_eq!(
                plan.bands,
                [
                    (first(0), last(2)),
                    (first(3), last(5)),
                    (first(6), last(7))
                ]
            );
            assert!(plan.bands.windows(2).all(|two| two[0].1 < two[1].0));
        }
    }

    /// The kind stands before the words only for one without an icon.
    #[test]
    fn a_kind_is_written_out_only_when_no_icon_tells_it() {
        let said = |kind: Option<&str>| {
            let mut row = row("a");
            row.kind = kind.map(str::to_owned);
            said(&row)
        };
        for kind in [None, Some("claude"), Some("codex"), Some("pi")] {
            assert_eq!(said(kind), "Done.");
        }
        assert_eq!(said(Some("newcomer")), "newcomer · Done.");
    }

    #[test]
    fn tasks_that_overlap_go_under_one_another_and_the_line_grows_with_them() {
        let track = Track::new(1440.0);
        let of = |done: &[Done]| levels(done, track);
        let apart = [done("a", 300.0, 200.0), done("b", 100.0, 20.0)];
        assert_eq!(of(&apart), [0, 0]);
        let overlapping = [
            done("a", 300.0, 200.0),
            done("b", 250.0, 100.0),
            done("c", 210.0, 90.0),
            done("d", 180.0, 150.0),
            done("e", 60.0, 10.0),
        ];
        assert_eq!(of(&overlapping), [0, 1, 2, 0, 0]);
        // Too short for their names to stand side by side.
        let short = [done("P5-214", 100.0, 99.0), done("P5-215", 98.0, 97.0)];
        assert_eq!(of(&short), [0, 1]);
        let height = |done: Vec<Done>, room| {
            let mut page = page(1, 0);
            page.blocks[0].done = done;
            Plan::new(&page, &ROOMS[room], 1440.0).lines[0].height
        };
        assert_eq!(height(vec![], 2), 40.0);
        assert_eq!(height(apart.to_vec(), 0), 68.0);
        assert_eq!(height(apart.to_vec(), 2), 66.0);
        assert_eq!(height(overlapping.to_vec(), 0), 126.0);
    }

    #[test]
    fn the_line_chosen_by_the_keys_comes_into_view_clear_of_the_fading_edge() {
        // In view already.
        assert_eq!(reveal(0.0, 400.0, 44.0, 100.0), 0.0);
        assert_eq!(reveal(-200.0, 400.0, 300.0, 360.0), -200.0);
        // Below, and above; the first with the hours over it.
        assert_eq!(reveal(0.0, 400.0, 500.0, 560.0), -194.0);
        assert_eq!(reveal(-200.0, 400.0, 150.0, 210.0), -150.0);
        assert_eq!(reveal(-200.0, 400.0, HOURS, 100.0), 0.0);
    }

    #[test]
    fn the_hours_stand_at_the_full_hour_clear_of_now() {
        let now = 1_798_265_510.0;
        let hours: Vec<f64> = hours(now).collect();
        assert!((5..=6).contains(&hours.len()), "{hours:?}");
        for ago in hours {
            assert!(ago > 1200.0 && ago < SPAN);
            assert!(clock(now - ago).ends_with(":00"), "{}", clock(now - ago));
        }
    }
}
