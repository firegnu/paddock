//! How the Overview moves (DESIGN §13 P5-216), by the approved mock-up's second motion
//! (`docs/设计稿/P5-216-总览页/day.html`): what each thing shows at a moment, the way a light goes,
//! and what has just changed. Every number is worked out from the one [`Clock`] the page is drawn
//! by, so that it is drawn again by one timer alone, which [`Pace`] sets; with the system's Reduce
//! Motion on the clock stands still, and all is as it is in the end.
use crate::{
    gallop,
    motion::{Bezier, keyframes},
    overview::{Page, State, Who},
};

/// How often the page is drawn in a second for its motion: while anything goes fast on it, and
/// while all that moves is slow.
pub const QUICK: f64 = 60.0;
pub const CALM: f64 = 30.0;
/// The opening waits for what the agents have done this long at the most.
pub const HOLD: f64 = 0.25;

/// CSS's `ease-out` and `ease-in-out`, and the mock-up's own curves.
const OUT: Bezier = Bezier(0.0, 0.0, 0.58, 1.0);
const IN_OUT: Bezier = Bezier(0.42, 0.0, 0.58, 1.0);
const RISE: Bezier = Bezier(0.2, 0.7, 0.2, 1.0);
const SWEEP: Bezier = Bezier(0.3, 0.1, 0.15, 1.0);
const LAND: Bezier = Bezier(0.3, 1.5, 0.5, 1.0);
const FLOW: Bezier = Bezier(0.45, 0.05, 0.55, 0.95);
const FALL: Bezier = Bezier(0.5, 0.0, 0.6, 1.0);

/// How far under its place what rises begins.
const UNDER: f32 = 9.0;
/// When the timeline begins to be drawn, and how long that takes.
const SWEEPS: (f64, f64) = (0.1, 0.95);
/// Each line's words and dot come this much after those of the line above; from the line `LAST` on
/// all at once, for a long page to be there in time too.
const AFTER: f64 = 0.032;
const LAST: usize = 20;
/// When all of the opening is done.
const OPENED: f64 = 2.0;
/// How long a line whose state changed stays lit: the longest a change is to be seen.
const WASH: f64 = 1.5;

/// How long a horse runs from where its line begins to now as the page opens, and how soon it
/// shows.
const RUNS: f64 = 1.0;
const SHOWS: f64 = 0.12;

/// The light's tails, one over another: how long, how much each shows, and how thick against the
/// line it goes along.
pub const TAILS: [(f32, f32, f32); 3] = [(74.0, 0.22, 0.62), (34.0, 0.5, 0.5), (9.0, 1.0, 0.46)];
/// How far before it leaves its controller's line a light begins; how much of a line that does
/// not leave another it goes along, and the least of one just begun.
const LEAD_IN: f32 = 70.0;
const RUN: f32 = 380.0;
const LEAST: f32 = 24.0;

/// The page's moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Clock {
    /// Seconds since the page was opened; `None`: nothing moves.
    pub now: Option<f64>,
    /// When its opening began, by the same clock; not yet while it waits.
    pub began: Option<f64>,
}

impl Clock {
    /// The moment `now` seconds after the page was opened. The opening begins once, when it is
    /// `ready` or has waited long enough.
    pub fn tick(&mut self, now: f64, ready: bool, still: bool) {
        self.now = (!still).then_some(now);
        if self.began.is_none() && (ready || still || now >= HOLD) {
            self.began = Some(now);
        }
    }

    /// Seconds into the opening.
    fn into(&self) -> Option<f64> {
        let now = self.now?;
        Some(self.began.map_or(0.0, |began| (now - began).max(0.0)))
    }

    /// Whether the page is to be drawn again, `lively` when anything on it moves for good.
    pub fn moves(&self, lively: bool) -> bool {
        self.into().is_some_and(|into| lively || into < OPENED)
    }
}

/// Draws the page in step with the screen: at one of its refreshes in so many, always as many, for
/// it to move evenly on any screen. In the page's seconds.
#[derive(Debug)]
pub struct Pace {
    /// How long the screen shows a picture, and the refresh the page was last drawn at.
    refresh: f64,
    drawn: f64,
}

impl Pace {
    pub fn new(now: f64) -> Pace {
        Pace {
            refresh: 1.0 / 60.0,
            drawn: now,
        }
    }

    /// It is drawn, at `now`, on a screen that refreshes `hertz` times a second: that was a little
    /// after one of its refreshes.
    pub fn drawn(&mut self, now: f64, hertz: f64) {
        self.refresh = 1.0 / hertz;
        let refreshes = ((now - self.drawn) / self.refresh).round();
        let due = self.drawn + refreshes * self.refresh;
        // Later than thought it may just have been held up; earlier, that is where it was.
        let off = now - due;
        self.drawn = due + if off < 0.0 { off } else { off * 0.05 };
    }

    /// How many refreshes there are to a picture for about `fps` of them in a second: rather one
    /// fewer than too many when it lies between.
    fn every(&self, fps: f64) -> f64 {
        (1.0 / (fps * self.refresh) - 0.1).round().max(1.0)
    }

    /// When to ask for the next picture, for the page to be drawn about `fps` times a second: soon
    /// after the refresh before the one it is to be drawn at, so that a timer that is late still
    /// hits that.
    pub fn ask(&self, fps: f64) -> f64 {
        self.drawn + (self.every(fps) - 0.75) * self.refresh
    }
}

impl Clock {
    /// Whether anything on `page` goes fast: as it opens, the light to one at work, and what has
    /// just changed. The rest only breathes, or falls slowly.
    pub fn hurries(&self, page: &Page, seen: &Seen) -> bool {
        let Some(into) = self.into() else {
            return false;
        };
        let new = |since: &Option<f64>| self.since(*since, WASH).is_some();
        into < OPENED
            || page.rows().any(|row| row.state == State::Working)
            || seen.agents.iter().any(|(.., changed)| new(changed))
            || seen.clauses.iter().any(|(_, came)| new(came))
    }
}

/// How much of what rises from `since` shows, and how far under its place it is, `now`.
fn rise(now: f64, since: f64, over: f64) -> (f32, f32) {
    let up = RISE.at(((now - since) / over) as f32);
    (up, UNDER * (1.0 - up))
}

/// The way a light goes to an agent's dot: along a line, or from its controller's line down.
#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    /// Its points, and how far along it each is.
    points: Vec<((f32, f32), f32)>,
}

/// What the page showed as last drawn, to tell what has changed since.
#[derive(Debug, Default)]
pub struct Seen {
    agents: Vec<(Who, State, Option<f64>)>,
    /// Who has stopped working and not worked again since, and when.
    stopped: Vec<(Who, f64)>,
    /// The sentence's parts, and when each came up.
    clauses: Vec<(String, Option<f64>)>,
}

impl Clock {
    /// The sentence, the smaller line under it, what waits, or the words of a line.
    pub fn rise(&self, delay: f64) -> (f32, f32) {
        self.into()
            .map_or((1.0, 0.0), |into| rise(into, delay, 0.5))
    }

    /// The words of the line `nth` from the top.
    pub fn words(&self, nth: usize) -> (f32, f32) {
        self.rise(0.1 + nth.min(LAST) as f64 * AFTER)
    }

    /// What the line `nth` from the top says at its right end.
    pub fn status(&self, nth: usize) -> f32 {
        let delay = 0.72 + nth.min(LAST) as f64 * AFTER;
        let into = self.into();
        into.map_or(1.0, |into| OUT.at(((into - delay) / 0.35) as f32))
    }

    /// How much of the timeline is drawn, from the past on; `None` once all is.
    pub fn sweep(&self) -> Option<f32> {
        let share = ((self.into()? - SWEEPS.0) / SWEEPS.1) as f32;
        (share < 1.0).then(|| SWEEP.at(share))
    }

    /// How large the dot of the line `nth` from the top is, a little too large before it rests,
    /// and how much of it shows.
    pub fn land(&self, nth: usize) -> (f32, f32) {
        let delay = 0.8 + nth.min(LAST) as f64 * AFTER;
        let into = self.into();
        let size = into.map_or(1.0, |into| LAND.at(((into - delay) / 0.45) as f32));
        (size, size.min(1.0))
    }

    /// How far through its stride the horse of one at work is; it stands with none (P5-252).
    pub fn stride(&self) -> Option<f32> {
        self.round(gallop::STRIDE.as_secs_f64(), 0.0)
    }

    /// How far a horse whose line begins at `share` of the page has come from there to now as the
    /// page opens, and how much of it shows; `None` once it is there.
    pub fn run(&self, share: f32) -> Option<(f32, f32)> {
        // It leaves as the timeline is drawn as far as that.
        let (mut before, mut leaves) = (0.0, 1.0);
        for _ in 0..12 {
            let middle = (before + leaves) / 2.0;
            if SWEEP.at(middle) < share {
                before = middle;
            } else {
                leaves = middle;
            }
        }
        let gone = self.into()? - SWEEPS.0 - SWEEPS.1 * f64::from(leaves);
        (gone < RUNS).then(|| {
            let shown = (gone / SHOWS).clamp(0.0, 1.0) as f32;
            (OUT.at((gone / RUNS) as f32), shown)
        })
    }

    /// How far the horse of one that stopped working at `since` has stood, until it is gone.
    pub fn stood(&self, since: Option<f64>) -> Option<f32> {
        self.since(since, gallop::PULL_UP.as_secs_f64())
    }

    /// How far into its round, `every` seconds long and `ahead` of the page's own, something is.
    fn round(&self, every: f64, ahead: f64) -> Option<f32> {
        Some(((self.now? + ahead).rem_euclid(every) / every) as f32)
    }

    /// There and back once in `every` seconds, from 0 to 1.
    fn breathe(&self, every: f64, ahead: f64) -> f32 {
        let round = self.round(every, ahead).unwrap_or(0.0);
        keyframes(round, &[(0.0, 0.0), (0.5, 1.0), (1.0, 0.0)], IN_OUT)
    }

    /// How much brighter what waits is.
    pub fn glow(&self) -> f32 {
        self.breathe(3.6, 0.0)
    }

    /// How large the halo of one who waits is, and how much of it shows.
    pub fn halo(&self) -> (f32, f32) {
        let out = self.breathe(2.2, 0.0);
        match self.now {
            Some(_) => (1.0 + 0.55 * out, 0.32 - 0.22 * out),
            None => (1.0, 0.2),
        }
    }

    /// How much of the dot of an idle one shows, the `nth` seen.
    pub fn breath(&self, nth: usize) -> f32 {
        1.0 - 0.58 * self.breathe(5.5, nth as f64 * 0.9)
    }

    /// The light down the line of now: how far, and how much of it shows.
    pub fn fall(&self) -> Option<(f32, f32)> {
        let round = self.round(7.0, 0.0).filter(|round| *round < 0.72)?;
        let shown = [(0.0, 0.0), (0.1, 0.95), (0.6, 0.7), (0.72, 0.0)];
        Some((FALL.at(round / 0.72), keyframes(round, &shown, FALL)))
    }

    /// How far into its light's round the `nth` seen is. The rounds differ in length and in where
    /// they begin, so that no two go together for long.
    fn flow(&self, nth: usize) -> Option<f32> {
        let every = 3.1 + (nth * 37 % 9) as f64 / 10.0;
        self.round(every, nth as f64 * 1.37)
    }

    /// The light to the dot of the `nth` seen: how far along its way, and how much of it shows.
    pub fn light(&self, nth: usize) -> Option<(f32, f32)> {
        let round = self.flow(nth).filter(|round| *round < 0.7)?;
        let shown = [(0.0, 0.0), (0.08, 1.0), (0.62, 1.0), (0.7, 0.0)];
        Some((FLOW.at(round / 0.7), keyframes(round, &shown, FLOW)))
    }

    /// How far something that takes `over` seconds from `since` is; `None` before and after.
    fn since(&self, since: Option<f64>, over: f64) -> Option<f32> {
        let share = (self.now? - since?) / over;
        (0.0..1.0).contains(&share).then_some(share as f32)
    }

    /// The ring of a dot whose state changed at `since`: how large, and how much of it shows.
    pub fn burst(&self, since: Option<f64>) -> Option<(f32, f32)> {
        let out = OUT.at(self.since(since, 0.95)?);
        Some((1.0 + 3.6 * out, 0.9 * (1.0 - out)))
    }

    /// How lit a line whose state changed at `since` still is.
    pub fn wash(&self, since: Option<f64>) -> f32 {
        self.since(since, WASH).map_or(0.0, |t| 1.0 - OUT.at(t))
    }

    /// A part of the sentence that came up at `since`.
    pub fn clause(&self, since: Option<f64>) -> (f32, f32) {
        match (self.now, since) {
            (Some(now), Some(since)) => rise(now, since, 0.42),
            _ => (1.0, 0.0),
        }
    }

    /// How much of what was read at `since`, after the page, shows.
    pub fn late(&self, since: Option<f64>) -> f32 {
        self.since(since, 0.4).map_or(1.0, |t| OUT.at(t))
    }
}

impl Way {
    /// To `now` at `y`: with `bend`, along the controller's line from `lead` at the furthest, down
    /// the bend, and on; else along the end of the agent's own line, which begins at `left`.
    pub fn new(bend: Option<[(f32, f32); 4]>, lead: f32, (left, now, y): (f32, f32, f32)) -> Way {
        const STEPS: usize = 16;
        let mut points = Vec::new();
        match bend {
            Some([from, a, b, to]) => {
                points.push((lead.max(from.0 - LEAD_IN).min(from.0), from.1));
                for step in 0..=STEPS {
                    let t = step as f32 / STEPS as f32;
                    let u = 1.0 - t;
                    let at = |p: [f32; 4]| {
                        u * u * u * p[0]
                            + 3.0 * u * u * t * p[1]
                            + 3.0 * u * t * t * p[2]
                            + t * t * t * p[3]
                    };
                    points.push((at([from.0, a.0, b.0, to.0]), at([from.1, a.1, b.1, to.1])));
                }
            }
            None => points.push((left.max(now - RUN).min(now - LEAST), y)),
        }
        points.push((now, y));
        Way::through(points)
    }

    /// From a controller's picture down to an agent's: from `from` straight down, round a corner
    /// `bend` large, and across to `to`.
    pub fn down(from: (f32, f32), to: (f32, f32), bend: f32) -> Way {
        const STEPS: usize = 6;
        let mut points = vec![from];
        for step in 0..=STEPS {
            let t = step as f32 / STEPS as f32;
            let u = 1.0 - t;
            points.push((from.0 + bend * t * t, to.1 - bend * u * u));
        }
        points.push(to);
        Way::through(points)
    }

    fn through(points: Vec<(f32, f32)>) -> Way {
        let mut along = 0.0;
        let mut last = points[0];
        let points = points.into_iter().map(|point| {
            along += (point.0 - last.0).hypot(point.1 - last.1);
            last = point;
            (point, along)
        });
        Way {
            points: points.collect(),
        }
    }

    pub fn length(&self) -> f32 {
        self.points.last().map_or(0.0, |(_, along)| *along)
    }

    /// The tail `long` of a light `share` of its way, which it leaves whole behind the dot; none
    /// when it is not on the way.
    pub fn tail(&self, share: f32, long: f32) -> Option<Vec<(f32, f32)>> {
        let head = share * (self.length() + TAILS[0].0);
        self.piece(head - long, head)
    }

    /// What of it lies from `from` to `to` along it.
    fn piece(&self, from: f32, to: f32) -> Option<Vec<(f32, f32)>> {
        let (from, to) = (from.max(0.0), to.min(self.length()));
        if to <= from {
            return None;
        }
        let mut piece = Vec::new();
        for step in self.points.windows(2) {
            let ((a, begins), (b, ends)) = (step[0], step[1]);
            if ends <= from || begins >= to || ends <= begins {
                continue;
            }
            let at = |along: f32| {
                let t = ((along - begins) / (ends - begins)).clamp(0.0, 1.0);
                (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
            };
            if piece.is_empty() {
                piece.push(at(from));
            }
            piece.push(at(to));
        }
        Some(piece)
    }
}

/// The sentence in parts, each with the room after it.
pub fn clauses(pieces: &[(String, Option<State>)]) -> Vec<Vec<(String, Option<State>)>> {
    let mut clauses: Vec<Vec<_>> = Vec::new();
    let mut ended = true;
    for piece in pieces {
        let room = piece.0.trim().is_empty();
        match clauses.last_mut() {
            Some(clause) if room || !ended => clause.push(piece.clone()),
            _ => clauses.push(vec![piece.clone()]),
        }
        ended = room || piece.0.ends_with('.');
    }
    clauses
}

impl Seen {
    /// Takes in what `page` shows, `now` seconds after it was opened. What was not there before
    /// is no change: an agent's first state, nor the sentence as a machine's agents are first
    /// read; nor is a state nobody knows, or time going by.
    pub fn note(&mut self, page: &Page, now: f64) {
        let known = |agents: &[(Who, State, Option<f64>)], who: &Who| {
            agents.iter().any(|(seen, ..)| seen.machine == who.machine)
        };
        let first = page.rows().any(|row| !known(&self.agents, &row.who));
        for row in page.rows().filter(|row| row.words != "Unknown") {
            match self.agents.iter_mut().find(|(who, ..)| *who == row.who) {
                Some((_, state, changed)) if *state != row.state => {
                    if *state == State::Working {
                        self.stopped.push((row.who.clone(), now));
                    } else if row.state == State::Working {
                        self.stopped.retain(|(who, _)| *who != row.who);
                    }
                    *state = row.state;
                    *changed = Some(now);
                }
                Some(_) => {}
                None => self.agents.push((row.who.clone(), row.state, None)),
            }
        }
        let opened = self.clauses.is_empty();
        let said = clauses(&page.sentence.pieces).into_iter().map(|clause| {
            let words: String = clause.into_iter().map(|(piece, _)| piece).collect();
            let words = words.trim().to_owned();
            match self.clauses.iter().find(|(before, _)| *before == words) {
                Some(same) => same.clone(),
                None => (words, (!first && !opened).then_some(now)),
            }
        });
        self.clauses = said.collect();
    }

    /// Which `who` was to be seen, for its light and its breath not to go with the others', and
    /// when its state changed.
    pub fn of(&self, who: &Who) -> (usize, Option<f64>) {
        let nth = self.agents.iter().position(|(seen, ..)| seen == who);
        nth.map_or((0, None), |nth| (nth, self.agents[nth].2))
    }

    /// When `who` stopped working, if it has not worked again since.
    pub fn stopped(&self, who: &Who) -> Option<f64> {
        let mut stopped = self.stopped.iter();
        stopped.find(|(seen, _)| seen == who).map(|(_, at)| *at)
    }

    /// When the `nth` part of the sentence came up.
    pub fn clause(&self, nth: usize) -> Option<f64> {
        self.clauses.get(nth)?.1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overview::{Lane, Machine, Row, Sentence};

    fn who(machine: Option<&str>, name: &str) -> Who {
        Who {
            machine: machine.map(str::to_owned),
            name: name.into(),
        }
    }

    fn row(who: Who, state: State, time: &str) -> Row {
        Row {
            title: who.name.clone(),
            who,
            state,
            words: "Working",
            time: time.into(),
            kind: None,
            name: String::new(),
            id: None,
            topic: None,
            now: String::new(),
            file: None,
            lane: Lane::default(),
        }
    }

    /// A page of `rows`, which says `sentence`: words with their state after a `|`.
    fn page(sentence: &[&str], rows: Vec<Row>) -> Page {
        let pieces = sentence.iter().map(|piece| match piece.split_once('|') {
            Some((words, _)) => (words.to_owned(), Some(State::Working)),
            None => (piece.to_string(), None),
        });
        Page {
            sentence: Sentence {
                pieces: pieces.collect(),
                under: String::new(),
                brief: String::new(),
            },
            machines: vec![Machine {
                label: String::new(),
                rows,
            }],
            ..Page::default()
        }
    }

    const BEND: [(f32, f32); 4] = [
        (800.0, 100.0),
        (822.0, 100.0),
        (808.0, 160.0),
        (834.0, 160.0),
    ];

    #[test]
    fn a_light_goes_from_the_controllers_line_down_to_the_dot() {
        let way = Way::new(Some(BEND), 500.0, (834.0, 1200.0, 160.0));
        let all = way.piece(0.0, way.length()).unwrap();
        assert_eq!(all[0], (730.0, 100.0));
        assert!(all.contains(&(800.0, 100.0)) && all.contains(&(834.0, 160.0)));
        assert_eq!(*all.last().unwrap(), (1200.0, 160.0));
        // Longer than straight across, and it never turns back.
        assert!(way.length() > 470.0 + 20.0 && way.length() < 470.0 + 60.0);
        assert!(
            all.windows(2)
                .all(|two| two[1].0 >= two[0].0 && two[1].1 >= two[0].1)
        );
        // A controller that began later has no line before that.
        let way = Way::new(Some(BEND), 780.0, (834.0, 1200.0, 160.0));
        assert_eq!(way.piece(0.0, 1.0).unwrap()[0], (780.0, 100.0));
    }

    #[test]
    fn a_light_goes_from_the_controllers_picture_to_the_agents() {
        let way = Way::down((71.0, 100.0), (95.0, 180.0), 11.0);
        let all = way.piece(0.0, way.length()).unwrap();
        assert_eq!((all[0], all[1]), ((71.0, 100.0), (71.0, 169.0)));
        assert!(all.contains(&(82.0, 180.0)));
        assert_eq!(*all.last().unwrap(), (95.0, 180.0));
    }

    #[test]
    fn a_light_on_a_line_of_its_own_goes_along_its_end() {
        let from = |left| {
            Way::new(None, 0.0, (left, 1200.0, 100.0))
                .piece(0.0, 1.0)
                .unwrap()[0]
                .0
        };
        assert_eq!(from(500.0), 820.0);
        assert_eq!(from(1000.0), 1000.0);
    }

    /// The light has nothing to do with how long it has been at work.
    #[test]
    fn one_at_work_for_seconds_has_a_light() {
        for left in [1199.9, 1200.0] {
            let way = Way::new(None, 0.0, (left, 1200.0, 100.0));
            assert!(way.length() >= LEAST);
            let lit = (0..100).filter(|at| {
                let clock = Clock {
                    now: Some(f64::from(*at) / 30.0),
                    began: Some(0.0),
                };
                let light = clock.light(3).filter(|(_, shown)| *shown > 0.0);
                light.is_some_and(|(share, _)| way.tail(share, TAILS[0].0).is_some())
            });
            assert!(lit.count() > 20);
        }
    }

    #[test]
    fn the_tail_follows_the_light_and_goes_into_the_dot() {
        let way = Way::new(None, 0.0, (0.0, 1200.0, 100.0));
        assert_eq!(way.tail(0.0, 74.0), None);
        let whole = way.length() + 74.0;
        assert_eq!(
            way.tail(200.0 / whole, 74.0).unwrap(),
            [(946.0, 100.0), (1020.0, 100.0)]
        );
        assert_eq!(way.tail(1.0, 74.0), None);
    }

    #[test]
    fn only_a_state_that_was_another_before_is_a_change() {
        use State::{Idle, Waiting, Working};
        let (a, b, c) = (who(None, "a"), who(None, "b"), who(Some("m"), "c"));
        let mut seen = Seen::default();
        let since = |seen: &Seen, who: &Who| seen.of(who).1;
        seen.note(&page(&[], vec![]), 0.0);
        // The first there is of them, and of another machine's.
        seen.note(&page(&[], vec![row(a.clone(), Working, "1s")]), 0.1);
        let two = |state, time: &str| vec![row(a.clone(), state, time), row(c.clone(), Idle, "4m")];
        seen.note(&page(&[], two(Working, "1s")), 1.0);
        assert_eq!((since(&seen, &a), since(&seen, &c)), (None, None));
        // Time goes by, and what they have done is read.
        let mut later = two(Working, "9s");
        later[0].lane.runs = vec![(3000.0, 0.0)];
        seen.note(&page(&[], later), 9.0);
        assert_eq!(since(&seen, &a), None);
        seen.note(&page(&[], two(Waiting, "0s")), 10.0);
        seen.note(&page(&[], two(Waiting, "1s")), 11.0);
        assert_eq!((since(&seen, &a), since(&seen, &c)), (Some(10.0), None));
        // One more agent leaves the others' turns as they are.
        seen.note(
            &page(
                &[],
                vec![row(b.clone(), Working, ""), row(a.clone(), Waiting, "")],
            ),
            12.0,
        );
        assert_eq!(
            (seen.of(&a).0, seen.of(&c).0, seen.of(&b)),
            (0, 1, (2, None))
        );
        // A state nobody knows for a while is none.
        let mut unknown = row(a.clone(), Idle, "");
        unknown.words = "Unknown";
        seen.note(&page(&[], vec![unknown]), 13.0);
        seen.note(&page(&[], two(Waiting, "")), 14.0);
        assert_eq!(since(&seen, &a), Some(10.0));
    }

    /// P5-252: it leaves as its line comes to be drawn, which is always drawn as far as it is, and
    /// is there, for good, before the opening is done.
    #[test]
    fn a_horse_leaves_as_its_line_is_drawn_and_runs_to_now() {
        const NOW: f32 = 0.86;
        let at = |now| Clock {
            now: Some(now),
            began: Some(0.0),
        };
        for share in [0.42, 0.6, 0.8] {
            assert_eq!(at(0.1).run(share), Some((0.0, 0.0)));
            let runs = (0..200).map_while(|nth| {
                let clock = at(f64::from(nth) / 100.0);
                clock.run(share).map(|(way, shown)| (clock, way, shown))
            });
            let runs: Vec<_> = runs.collect();
            assert!((130..190).contains(&runs.len()), "{share}: {}", runs.len());
            assert!(runs.windows(2).all(|two| two[1].1 >= two[0].1));
            for (clock, way, shown) in runs {
                let drawn = clock.sweep().unwrap_or(1.0);
                assert!(shown == 0.0 || share + (NOW - share) * way <= drawn);
            }
            assert_eq!(at(OPENED).run(share), None);
        }
        // Not yet while the opening waits.
        let mut clock = Clock::default();
        clock.tick(0.2, false, false);
        assert_eq!(clock.run(0.5), Some((0.0, 0.0)));
    }

    #[test]
    fn all_horses_go_in_the_sidebars_stride() {
        let at = |now| Clock {
            now: Some(now),
            began: Some(0.0),
        };
        let stride = crate::gallop::STRIDE.as_secs_f64();
        for (now, share) in [(0.0, 0.0), (stride * 0.25, 0.25), (stride * 7.5, 0.5)] {
            let through = at(now).stride().unwrap();
            assert!((through - share).abs() < 1e-3, "{now}: {through}");
        }
    }

    /// P5-252: whatever it stopped for, until it works again.
    #[test]
    fn a_horse_stands_only_for_one_that_worked() {
        use State::{Idle, Waiting, Working};
        let (a, b) = (who(None, "a"), who(None, "b"));
        let mut seen = Seen::default();
        let mut note = |one, other, now| {
            let rows = vec![row(a.clone(), one, ""), row(b.clone(), other, "")];
            seen.note(&page(&[], rows), now);
            (seen.stopped(&a), seen.stopped(&b))
        };
        assert_eq!(note(Working, Idle, 0.0), (None, None));
        assert_eq!(note(Waiting, Waiting, 5.0), (Some(5.0), None));
        assert_eq!(note(Idle, Working, 5.5), (Some(5.0), None));
        assert_eq!(note(Working, Idle, 6.0), (None, Some(6.0)));
        let clock = Clock {
            now: Some(6.6),
            began: Some(0.0),
        };
        assert!((clock.stood(Some(6.0)).unwrap() - 0.5).abs() < 1e-3);
        assert_eq!((clock.stood(None), clock.stood(Some(5.0))), (None, None));
    }

    #[test]
    fn only_the_part_of_the_sentence_that_changed_comes_up() {
        let rows = || vec![row(who(None, "a"), State::Working, "")];
        let says = |needs: &'static str, work: &'static str| {
            page(&[needs, " need you.", " ", work, " are working."], rows())
        };
        let mut seen = Seen::default();
        seen.note(&page(&["All quiet."], vec![]), 0.0);
        seen.note(&says("Two|", "Seven|"), 0.1);
        assert_eq!((seen.clause(0), seen.clause(1)), (None, None));
        seen.note(&says("Two|", "Six|"), 5.0);
        assert_eq!((seen.clause(0), seen.clause(1)), (None, Some(5.0)));
        seen.note(&says("Two|", "Six|"), 6.0);
        assert_eq!((seen.clause(0), seen.clause(1)), (None, Some(5.0)));
        // One part gone, the other first and as it was.
        seen.note(&page(&["Six|", " are working."], rows()), 7.0);
        assert_eq!((seen.clause(0), seen.clause(1)), (Some(5.0), None));
        // Another machine's agents read for the first time.
        let both = vec![
            row(who(None, "a"), State::Working, ""),
            row(who(Some("m"), "b"), State::Working, ""),
        ];
        seen.note(&page(&["Eight|", " are working."], both), 8.0);
        assert_eq!(seen.clause(0), None);
        let parts = clauses(&says("Two|", "Six|").sentence.pieces);
        let parts: Vec<String> = parts
            .iter()
            .map(|part| part.iter().map(|(words, _)| words.as_str()).collect())
            .collect();
        assert_eq!(parts, ["Two need you. ", "Six are working."]);
    }

    #[test]
    fn with_reduced_motion_all_is_as_in_the_end_and_nothing_asks_to_be_drawn() {
        let mut clock = Clock::default();
        clock.tick(0.0, false, true);
        assert!(!clock.moves(true));
        assert_eq!((clock.rise(0.12), clock.words(3)), ((1.0, 0.0), (1.0, 0.0)));
        assert_eq!((clock.status(3), clock.sweep()), (1.0, None));
        assert_eq!((clock.land(3), clock.breath(3)), ((1.0, 1.0), 1.0));
        assert_eq!((clock.light(3), clock.fall()), (None, None));
        assert_eq!((clock.stride(), clock.run(0.5)), (None, None));
        assert_eq!(clock.stood(Some(0.0)), None);
        assert_eq!((clock.glow(), clock.halo()), (0.0, (1.0, 0.2)));
        let now = Some(0.0);
        assert_eq!((clock.burst(now), clock.wash(now)), (None, 0.0));
        assert_eq!((clock.clause(now), clock.late(now)), ((1.0, 0.0), 1.0));
    }

    #[test]
    fn the_opening_plays_once_when_there_is_something_to_show() {
        let mut clock = Clock::default();
        clock.tick(0.0, false, false);
        assert_eq!((clock.rise(0.0).0, clock.sweep()), (0.0, Some(0.0)));
        clock.tick(0.05, true, false);
        assert_eq!(clock.began, Some(0.05));
        clock.tick(1.0, true, false);
        assert!(clock.sweep().is_some_and(|swept| swept > 0.9) && clock.words(0).0 == 1.0);
        clock.tick(3.0, false, false);
        assert_eq!((clock.began, clock.sweep()), (Some(0.05), None));
        assert_eq!((clock.land(99), clock.status(99)), ((1.0, 1.0), 1.0));
        // Then only what is on it for good.
        assert!(clock.moves(true) && !clock.moves(false));
        // What the agents have done does not come: it begins without.
        let mut clock = Clock::default();
        clock.tick(0.3, false, false);
        assert_eq!(clock.began, Some(0.3));
    }

    /// The refreshes of a screen from `first` on at which the page is drawn, with a draw each
    /// `late` seconds after its refresh, as the timer asks for them.
    fn frames(hertz: f64, fps: f64, late: impl Fn(usize) -> f64) -> Vec<usize> {
        let mut pace = Pace::new(0.0);
        let mut at = 0;
        let mut frames = vec![0];
        for nth in 0..200 {
            pace.drawn(at as f64 / hertz + late(nth), hertz);
            // Asked for just before a refresh, it is drawn at that one.
            at = (pace.ask(fps) * hertz).ceil().max(at as f64 + 1.0) as usize;
            frames.push(at);
        }
        frames
    }

    #[test]
    fn it_is_drawn_at_one_refresh_in_so_many_on_any_screen() {
        for (hertz, fps, every) in [
            (120.0, QUICK, 2),
            (120.0, CALM, 4),
            (60.0, QUICK, 1),
            (60.0, CALM, 2),
            (59.94, QUICK, 1),
            (59.94, CALM, 2),
            (75.0, QUICK, 1),
            (75.0, CALM, 2),
            (100.0, QUICK, 2),
            (144.0, QUICK, 2),
            (144.0, CALM, 5),
        ] {
            // A little late, and now and then nearly half a refresh.
            let late = |nth: usize| if nth % 7 == 3 { 0.4 / hertz } else { 0.0003 };
            let frames = frames(hertz, fps, late);
            for two in frames.windows(2) {
                assert_eq!(two[1] - two[0], every, "{fps} at {hertz}");
            }
        }
    }

    #[test]
    fn it_keeps_step_with_a_screen_a_little_off_its_rate() {
        // Told 120, it refreshes 119.88 times.
        let mut pace = Pace::new(0.0);
        let mut at = 0;
        for _ in 0..5000 {
            pace.drawn(f64::from(at) / 119.88 + 0.0002, 120.0);
            let next = (pace.ask(QUICK) * 119.88).ceil() as i32;
            assert_eq!(next - at, 2);
            at = next;
        }
    }

    #[test]
    fn it_goes_over_to_quick_at_once_and_waits_from_the_last_picture() {
        let mut pace = Pace::new(0.0);
        pace.drawn(1.0, 120.0);
        let after = |pace: &Pace, fps| (pace.ask(fps) - 1.0) * 120.0;
        assert!((after(&pace, CALM) - 3.25).abs() < 0.01);
        assert!((after(&pace, QUICK) - 1.25).abs() < 0.01);
        // Drawn in between for something else, it waits from there.
        pace.drawn(1.0 + 1.0 / 120.0, 120.0);
        assert!((after(&pace, QUICK) - 2.25).abs() < 0.01);
    }

    #[test]
    fn it_hurries_while_anything_goes_fast() {
        use State::{Idle, Waiting, Working};
        let a = who(None, "a");
        let of = |state| page(&[], vec![row(a.clone(), state, "1s")]);
        let at = |now| Clock {
            now: Some(now),
            began: Some(0.0),
        };
        let mut seen = Seen::default();
        seen.note(&of(Idle), 0.0);
        assert!(at(1.0).hurries(&of(Idle), &seen), "it opens");
        assert!(!at(9.0).hurries(&of(Idle), &seen));
        assert!(!at(9.0).hurries(&of(Waiting), &seen));
        assert!(at(9.0).hurries(&of(Working), &seen), "its light goes");
        seen.note(&of(Waiting), 9.0);
        assert!(at(9.5).hurries(&of(Waiting), &seen), "it changed");
        assert!(!at(12.0).hurries(&of(Waiting), &seen));
        let still = Clock {
            now: None,
            began: Some(0.0),
        };
        assert!(!still.hurries(&of(Working), &seen));
    }
}
