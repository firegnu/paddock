//! The voice in the Overview (DESIGN §13 P5-206), by the approved mock-up
//! (`docs/设计稿/P5-206-语音全屏波形/overview-voice.html`): a wave to the right of the sentence, and
//! a word for what it means. Which state the voice's signals make, where the wave has room, how it
//! moves and the strips it is made of; `window_overview.rs` paints them. Its numbers are the
//! mock-up's.
use std::{collections::VecDeque, f32::consts::PI};

/// What the voice is doing, as `voice_ui::signals` reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Signals {
    /// Something is to be heard from the loudspeaker.
    pub speaking: bool,
    /// Recognition has taken what it hears for the beginning of a phrase.
    pub hearing: bool,
    /// What was said has gone to the hub, and its reply is not to be heard yet.
    pub thinking: bool,
    pub muted: bool,
    /// The local voice is not ready yet.
    pub starting: bool,
    /// How loud what is spoken or heard is, from 0 to 1; `None` when nobody can tell.
    pub level: Option<f32>,
}

/// `share` of the loudest there is, as the wave shows it: speech is mostly far below that.
pub fn loud(share: f32) -> f32 {
    share.clamp(0.0, 1.0).powf(0.7)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Mood {
    Speaking,
    Hearing,
    Thinking,
    Muted,
    Starting,
    /// It has just finished speaking, and may be answered.
    Finished,
    #[default]
    Listening,
}

/// How long it stays open after it spoke.
const OPEN_AFTER: f64 = 3.0;

impl Mood {
    /// The first of what goes on; `since` seconds after it last spoke.
    fn of(signals: &Signals, since: Option<f64>) -> Mood {
        if signals.speaking {
            Mood::Speaking
        } else if signals.hearing {
            Mood::Hearing
        } else if signals.thinking {
            Mood::Thinking
        } else if signals.muted {
            Mood::Muted
        } else if signals.starting {
            Mood::Starting
        } else if since.is_some_and(|since| since < OPEN_AFTER) {
            Mood::Finished
        } else {
            Mood::Listening
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Mood::Speaking => "Speaking",
            Mood::Hearing => "Hearing you",
            Mood::Thinking => "Thinking",
            Mood::Muted => "Muted",
            Mood::Starting => "Starting",
            Mood::Finished | Mood::Listening => "Listening",
        }
    }

    /// How much of its word shows.
    fn said(self) -> f32 {
        match self {
            Mood::Listening | Mood::Muted | Mood::Starting => 0.75,
            _ => 1.0,
        }
    }

    /// Whether the wave follows a voice.
    fn sounds(self) -> bool {
        matches!(self, Mood::Speaking | Mood::Hearing)
    }

    fn look(self) -> Look {
        let look = |colors, [amp, base, on, run, body]: [f32; 5]| Look {
            colors,
            amp,
            base,
            on,
            run,
            body,
        };
        let quiet = [[104., 196., 214.], [96., 140., 220.], [215., 248., 255.]];
        match self {
            Mood::Listening => look(quiet, [0.0, 2.6, 0.5, 0.35, 0.0]),
            Mood::Starting => look(quiet, [0.0, 2.6, 0.3, 0.35, 0.0]),
            Mood::Hearing => look(
                [[64., 222., 246.], [84., 132., 250.], [224., 255., 255.]],
                [52.0, 2.5, 1.0, 1.5, 0.16],
            ),
            Mood::Thinking => look(
                [[176., 120., 255.], [236., 104., 214.], [246., 232., 255.]],
                [0.0, 15.0, 0.95, 0.8, 0.05],
            ),
            Mood::Speaking => look(
                [[255., 158., 104.], [255., 104., 170.], [255., 240., 224.]],
                [52.0, 3.0, 1.0, 0.8, 0.17],
            ),
            Mood::Finished => look(
                [[104., 196., 224.], [104., 130., 232.], [220., 248., 255.]],
                [0.0, 9.0, 0.85, 0.6, 0.12],
            ),
            Mood::Muted => look(
                [[112., 126., 122.], [92., 106., 102.], [150., 160., 157.]],
                [0.0, 0.0, 0.42, 0.0, 0.0],
            ),
        }
    }
}

/// Red, green and blue, from 0 to 255.
pub type Rgb = [f32; 3];

/// What a state looks like.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Look {
    /// The main colour, the one it goes over into, and that of its lights.
    colors: [Rgb; 3],
    /// How far it swings with a voice, and by itself.
    amp: f32,
    base: f32,
    /// How bright it is, how fast it runs, and how much of the ground between its strands shows.
    on: f32,
    run: f32,
    body: f32,
}

fn toward(from: &mut f32, to: f32, share: f32) {
    *from += (to - *from) * share;
}

fn mix(from: Rgb, to: Rgb, share: f32) -> Rgb {
    std::array::from_fn(|i| from[i] + (to[i] - from[i]) * share)
}

/// From 0 at `from` to 1 at `to`, level at both ends.
fn soft(from: f32, to: f32, at: f32) -> f32 {
    let t = ((at - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Look {
    fn toward(&mut self, to: &Look, dt: f32) {
        let share = |rate: f32| 1.0 - (-dt * rate).exp();
        for (from, to) in self.colors.iter_mut().zip(to.colors) {
            *from = mix(*from, to, share(4.5));
        }
        toward(&mut self.on, to.on, share(5.0));
        for (from, to) in [
            (&mut self.amp, to.amp),
            (&mut self.base, to.base),
            (&mut self.run, to.run),
            (&mut self.body, to.body),
        ] {
            toward(from, to, share(4.2));
        }
    }

    /// Whether nobody could tell it from `other`.
    fn near(&self, other: &Look) -> bool {
        let near = |a: f32, b: f32, by: f32| (a - b).abs() < by;
        let mut colors = self.colors.iter().flatten();
        let mut others = other.colors.iter().flatten();
        near(self.amp, other.amp, 0.1)
            && near(self.base, other.base, 0.05)
            && near(self.on, other.on, 0.004)
            && near(self.body, other.body, 0.002)
            && colors.all(|a| others.next().is_some_and(|b| near(*a, *b, 1.0)))
    }
}

/// Stands in for the loudness of a voice that does not tell it: syllables, and a pause after
/// every seventh.
#[derive(Debug, Default)]
struct Babble {
    from: f64,
    end: f64,
    count: u32,
    amp: f32,
}

impl Babble {
    fn at(&mut self, now: f64) -> f32 {
        if now >= self.end {
            self.count += 1;
            // Never the same two after each other, and no two alike for long.
            let chance = |by: u32| f64::from(self.count.wrapping_mul(by) % 101) / 101.0;
            self.from = now;
            self.end = now
                + if self.pause() {
                    0.38
                } else {
                    0.17 + 0.07 * chance(37)
                };
            self.amp = 0.55 + 0.4 * chance(59) as f32;
        }
        if self.pause() {
            return 0.02;
        }
        let share = ((now - self.from) / (self.end - self.from)) as f32;
        self.amp * (PI * share).sin().max(0.0).powf(1.3)
    }

    fn pause(&self) -> bool {
        self.count.is_multiple_of(8)
    }
}

/// How often the loudness is kept in a second, and how long the wave takes to run its length.
const KEPT: f32 = 120.0;
const RUNS: f32 = 1.05;
/// How many before and after a moment smooth it, and how many are kept in all.
const SMOOTH: i32 = 7;
const PAST: usize = 136;
/// How many strands it has, and the one in the middle.
const STRANDS: usize = 7;
const MIDDLE: usize = STRANDS / 2;
/// The room between the points it is drawn through.
const STEP: f32 = 3.0;
/// From here on it swings less and less far, and never further than `KNEE + OVER`.
const KNEE: f32 = 42.0;
const OVER: f32 = 12.0;
/// How tall it is at the most.
pub const TALL: f32 = 2.0 * (KNEE + OVER) + 4.0;

/// The wave as it is now.
#[derive(Debug)]
pub struct Wave {
    mood: Mood,
    /// When it was last moved on, when it last spoke, and when a light last ran out of it.
    at: f64,
    spoke: Option<f64>,
    woke: f64,
    still: bool,
    look: Look,
    /// How far its strands are braided, how fine it is, and how much a light may pass on it.
    think: f32,
    fine: f32,
    rest: f32,
    /// How much of its word shows.
    said: f32,
    phase: f32,
    /// How loud what it follows was last, and how loud it is with that.
    told: f32,
    level: f32,
    /// How loud it was, the latest first, and the seconds since that one.
    past: VecDeque<f32>,
    since: f32,
    babble: Babble,
}

/// A colour and how much of it shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shade {
    pub color: Rgb,
    pub shown: f32,
}

/// A piece of it: points from left to right, each with how far down it begins and ends, coloured
/// from `from` to `to`. Pieces that go on from one another share the edge between them.
#[derive(Clone, Debug, PartialEq)]
pub struct Strip {
    pub points: Vec<(f32, f32, f32)>,
    pub from: Shade,
    pub to: Shade,
}

impl Wave {
    /// At `now`, in the page's seconds: it comes up from nothing, or with `still` is there.
    pub fn new(signals: &Signals, now: f64, still: bool) -> Wave {
        let mood = Mood::of(signals, None);
        let mut look = mood.look();
        if !still {
            look.on = 0.0;
        }
        let mut wave = Wave {
            mood,
            at: now,
            spoke: None,
            woke: f64::NEG_INFINITY,
            still,
            look,
            think: 0.0,
            fine: 0.0,
            rest: 0.0,
            said: 0.0,
            phase: 0.0,
            told: 0.0,
            level: 0.0,
            past: VecDeque::from(vec![0.0; PAST]),
            since: 0.0,
            babble: Babble::default(),
        };
        wave.ease(f32::INFINITY);
        if !still {
            wave.said = 0.0;
        }
        wave
    }

    fn ease(&mut self, dt: f32) {
        let share = |rate: f32| 1.0 - (-dt * rate).exp();
        let is = |mood: bool| f32::from(u8::from(mood));
        let rests = matches!(self.mood, Mood::Listening | Mood::Finished);
        toward(&mut self.think, is(self.mood == Mood::Thinking), share(4.0));
        toward(&mut self.fine, is(self.mood == Mood::Hearing), share(5.0));
        toward(&mut self.rest, is(rests), share(4.0));
        toward(&mut self.said, self.mood.said(), share(5.0));
    }

    fn next(&self, signals: &Signals, now: f64) -> Mood {
        Mood::of(signals, self.spoke.map(|spoke| now - spoke))
    }

    /// Moves it on to `now`; with `still` its line stays as it is and only its brightness changes.
    pub fn step(&mut self, signals: &Signals, now: f64, still: bool) {
        let gone = (now - self.at).max(0.0) as f32;
        // After a while without a picture it goes on from where it was.
        let dt = gone.min(0.05);
        self.at = now;
        self.still = still;
        // Until now it went as before.
        let run = self.look.run;
        self.look.toward(&self.mood.look(), dt);
        self.ease(dt);
        self.phase += if still {
            0.0
        } else {
            dt * (run + self.look.run) / 2.0
        };
        let mood = self.next(signals, now);
        if mood == Mood::Speaking {
            self.spoke = Some(now);
        }
        let turned = mood != self.mood;
        if turned {
            let loud = |mood: Mood| mood.sounds() || mood == Mood::Thinking;
            if mood == Mood::Speaking || loud(mood) && !loud(self.mood) {
                self.woke = now;
            }
            self.mood = mood;
        }
        if still {
            self.look = mood.look();
            self.ease(f32::INFINITY);
        }
        let told = match signals.level.filter(|_| mood.sounds()) {
            _ if turned => Some(self.told),
            None if mood == Mood::Speaking => None,
            level => Some(level.unwrap_or(0.0)),
        };
        self.keep(told, (now, gone, dt));
    }

    /// Keeps how loud it was in the last `dt` seconds before `now`, `told` or else as a voice goes:
    /// at the same moments however often it is drawn. Without a picture for longer, `gone`, how
    /// loud it is has gone on meanwhile, and nothing is kept of that.
    fn keep(&mut self, told: Option<f32>, (now, gone, dt): (f64, f32, f32)) {
        let began = now - f64::from(dt);
        if gone > dt {
            self.told = told.unwrap_or_else(|| self.babble.at(began));
            self.follow(self.told, gone - dt);
        }
        let before = self.told;
        let mut next = 1.0 / KEPT - self.since;
        // One due just now is not left for the next picture for a rounding.
        while next <= dt + 1e-5 {
            self.told = match told {
                Some(told) => before + (told - before) * next / dt,
                None => self.babble.at(began + f64::from(next)),
            };
            self.follow(self.told, 1.0 / KEPT);
            self.past.push_front(self.level);
            self.past.truncate(PAST);
            next += 1.0 / KEPT;
        }
        self.since = dt - (next - 1.0 / KEPT);
        self.told = told.unwrap_or(self.told);
    }

    /// `dt` seconds of `heard`: it comes up faster than it goes.
    fn follow(&mut self, heard: f32, dt: f32) {
        let rate = if heard > self.level { 20.0 } else { 9.0 };
        toward(&mut self.level, heard, 1.0 - (-dt * rate).exp());
    }

    /// Whether it would look the same drawn again at `now`: there is no need to.
    pub fn rests(&self, signals: &Signals, now: f64) -> bool {
        if self.turns(signals, now) {
            return false;
        }
        if self.still {
            return match signals.level {
                _ if !self.mood.sounds() => self.level < 0.01,
                Some(level) => (level - self.level).abs() < 0.01,
                None => false,
            };
        }
        self.mood == Mood::Muted && self.settled(now)
    }

    /// Whether it moves fast: with a voice, while it thinks or has just spoken, and on its way from
    /// one state to another. Its quiet lines only breathe.
    pub fn hurries(&self) -> bool {
        let quiet = matches!(self.mood, Mood::Listening | Mood::Muted | Mood::Starting);
        !(self.still || quiet && self.settled(self.at))
    }

    /// Whether what goes on is another state than it shows.
    pub fn turns(&self, signals: &Signals, now: f64) -> bool {
        self.next(signals, now) != self.mood
    }

    /// Whether it has come to look like its state, and the light that ran out of it has gone.
    fn settled(&self, now: f64) -> bool {
        now - self.woke > WAKE && self.think < 0.01 && self.look.near(&self.mood.look())
    }

    pub fn word(&self) -> &'static str {
        self.mood.word()
    }

    /// The colour of its word; it comes up with the wave.
    pub fn word_shade(&self) -> Shade {
        Shade {
            color: self.look.colors[0],
            shown: self.said,
        }
    }

    /// How loud it was as what is now `share` of the way along came out.
    fn heard(&self, share: f32) -> f32 {
        let at = (share * RUNS - self.since) * KEPT;
        let last = (PAST - 1) as f32;
        let (mut sum, mut all) = (0.0, 0.0);
        for off in -SMOOTH..=SMOOTH {
            let at = (at + off as f32).clamp(0.0, last);
            let (nth, part) = (at as usize, at.fract());
            let next = self.past[(nth + 1).min(PAST - 1)];
            let weight = (SMOOTH + 1 - off.abs()) as f32;
            sum += weight * (self.past[nth] + (next - self.past[nth]) * part);
            all += weight;
        }
        sum / all
    }

    /// Where the strand `nth` is `x` along the wave, against its middle; `heard` is the loudness
    /// there.
    fn strand(&self, nth: usize, x: f32, width: f32, heard: f32) -> f32 {
        let (u, z) = (x / width, x / 100.0);
        let off = nth as f32 - MIDDLE as f32;
        let (run, fine) = (self.phase * 4.0, self.fine);
        let wave = 0.62 * (z * (2.0 + fine * 1.5) - run * 1.5 + off * 0.42).sin()
            + 0.38 * (z * (3.3 + fine * 2.6) - run * 2.3 - off * 0.75 + 1.3).sin();
        let slow = (z * 1.15 - run * 0.55 + off * 0.5).sin();
        let braid = (z * 2.1 + off * (2.0 * PI / STRANDS as f32) - run * 0.9).sin();
        let side = if off < 0.0 { -1.0 } else { 1.0 };
        let far = if nth % 2 == 1 { 1.0 } else { 0.8 };
        let spread = 0.42 + 0.58 * off.abs() / 3.0 * side * far;
        let breath = if self.still {
            1.0
        } else {
            1.0 + 0.35 * (self.at as f32 * 1.15).sin()
        };
        let within = soft(0.0, 0.15, u) * (1.0 - u).max(0.0).powf(1.15) * 1.25;
        let voice = self.look.amp * heard * (wave * 0.75 + wave * spread * 0.55);
        let own = self.look.base * breath * (slow * (1.0 - self.think) + braid * self.think);
        let down = within * (voice + own);
        let over = down.abs() - KNEE;
        if over <= 0.0 {
            return down;
        }
        down.signum() * (KNEE + OVER * (1.0 - (-over / OVER).exp()))
    }

    /// What it is made of over a room `width` wide, against its middle, the undermost first.
    pub fn strips(&self, width: f32) -> Vec<Strip> {
        let mut strips = Vec::new();
        let look = &self.look;
        if look.on < 0.01 {
            return strips;
        }
        let steps = (width / STEP).ceil().max(12.0) as usize;
        let xs: Vec<f32> = (0..=steps)
            .map(|step| width * step as f32 / steps as f32)
            .collect();
        let calm = self.still;
        let heard: Vec<f32> = xs
            .iter()
            .map(|x| if calm { 0.0 } else { self.heard(x / width) })
            .collect();
        let strands: [Vec<f32>; STRANDS] = std::array::from_fn(|nth| {
            let points = xs.iter().zip(&heard);
            points
                .map(|(x, heard)| self.strand(nth, *x, width, *heard))
                .collect()
        });
        let [main, second, light] = look.colors;
        let level = self.level;
        let bright = look.on * if calm { 0.8 + 0.45 * level } else { 1.0 };
        let mut fade = |points: Vec<(f32, f32, f32)>, shown: f32, from: Rgb, to: Rgb| {
            faded(&mut strips, &points, shown, from, to)
        };
        if look.body > 0.004 {
            let points = xs.iter().enumerate().map(|(at, x)| {
                let ys = strands.iter().map(|strand| strand[at]);
                let top = ys.clone().fold(f32::INFINITY, f32::min);
                (*x, top, ys.fold(f32::NEG_INFINITY, f32::max))
            });
            let shown = look.body * (0.55 + level * 0.8);
            fade(points.collect(), shown, main, second);
        }
        let open = (look.amp / 30.0 + self.think + look.body * 4.0).min(1.0);
        for (nth, strand) in strands.iter().enumerate().filter(|(nth, _)| *nth != MIDDLE) {
            let shown = bright * open * (0.8 - 0.15 * nth.abs_diff(MIDDLE) as f32);
            let from = mix(main, second, nth as f32 / (STRANDS - 1) as f32);
            fade(stroke(&xs, strand, |_| 1.15), shown, from, second);
        }
        let middle = |thick: f32| stroke(&xs, &strands[MIDDLE], |_| thick);
        fade(middle(9.0), bright * 0.07 * (1.0 + level), main, second);
        fade(middle(4.5), bright * 0.16 * (1.0 + level), main, second);
        let core = mix(main, light, 0.25 + 0.5 * level);
        fade(middle(1.9), bright * (0.78 + 0.22 * open), core, second);
        if !calm {
            self.lights(&mut strips, width);
        }
        strips
    }

    /// The lights on their way along it.
    fn lights(&self, strips: &mut Vec<Strip>, width: f32) {
        let mut light = |nth, head, back, long, shown, thick| {
            self.light(strips, width, (nth, head, back), (long, shown, thick));
        };
        if self.think > 0.03 {
            for (at, nth) in [1, 3, 5, 2].into_iter().enumerate() {
                let round = self.at * (0.36 + at as f64 * 0.045) + at as f64 * 0.29;
                let (share, back) = (round.fract() as f32, round as i64 % 2 == 1);
                let along = 0.5 * soft(0.0, 1.0, share) + 0.5 * share;
                let along = if back { 1.0 - along } else { along };
                let shown = self.think * 0.95 * (PI * share).sin().max(0.0).sqrt();
                light(nth, width * 0.86 * along, back, 95.0, shown, 2.3);
            }
        }
        let share = (self.at / 6.0).fract() as f32;
        if self.rest > 0.03 && share < 0.5 {
            let shown = self.rest * 0.75 * (2.0 * PI * share).sin();
            let head = width * 0.9 * soft(0.0, 0.5, share);
            light(MIDDLE, head, false, 120.0, shown, 1.9);
        }
        let share = ((self.at - self.woke) / WAKE) as f32;
        if share > 0.0 && share < 1.0 {
            let head = width * 0.95 * (1.0 - (1.0 - share).powi(2));
            light(MIDDLE, head, false, 190.0, 1.0 - share * share, 3.2);
        }
    }

    /// A light on the strand `nth`, its head at `head`, going `back` or on, with a tail `long`.
    fn light(
        &self,
        strips: &mut Vec<Strip>,
        width: f32,
        (nth, head, back): (usize, f32, bool),
        (long, shown, thick): (f32, f32, f32),
    ) {
        const PIECES: usize = 6;
        const POINTS: usize = 10;
        let u = head / width;
        let shown = shown * look_through(u);
        let round = thick / 2.0;
        // Along it from the end of its tail, at 0, to its head, at 1, which is round.
        let half = |along: f32| {
            let half = round * (0.35 + 0.65 * along);
            let left = (1.0 - along) * long;
            if left >= round {
                return half;
            }
            half.min((round * round - (round - left).powi(2)).max(0.0).sqrt())
        };
        let at = |along: f32| {
            let off = (1.0 - along) * long;
            head + if back { off } else { -off }
        };
        for piece in 0..PIECES {
            // Shorter ones to its head, for that to be round.
            let part = |at: f32| 1.0 - (1.0 - at / (PIECES * POINTS) as f32).powi(2);
            let from = piece * POINTS;
            let mut points: Vec<_> = (from..=from + POINTS)
                .map(|point| part(point as f32))
                .filter(|along| (0.0..=width).contains(&at(*along)))
                .map(|along| {
                    let x = at(along);
                    let y = self.strand(nth, x, width, self.heard(x / width));
                    (x, y - half(along), y + half(along))
                })
                .collect();
            if points.len() < 2 {
                continue;
            }
            let shade = |along: f32| Shade {
                color: self.look.colors[2],
                shown: shown * along * along,
            };
            let (mut from, mut to) = (
                shade(part(from as f32)),
                shade(part((from + POINTS) as f32)),
            );
            if back {
                points.reverse();
                std::mem::swap(&mut from, &mut to);
            }
            strips.push(Strip { points, from, to });
        }
    }
}

/// How long the light that runs out as it begins takes.
const WAKE: f64 = 0.75;

/// How much of a light shows `share` of the way along: none at the ends.
fn look_through(share: f32) -> f32 {
    soft(0.0, 0.08, share) * (1.0 - soft(0.72, 1.0, share))
}

/// A line through `ys` at `xs`, as thick as `thick` says for the share of the way along.
fn stroke(xs: &[f32], ys: &[f32], thick: impl Fn(f32) -> f32) -> Vec<(f32, f32, f32)> {
    let last = xs.len() - 1;
    let point = |at: usize| {
        let (a, b) = (at.saturating_sub(1), (at + 1).min(last));
        let slope = (ys[b] - ys[a]) / (xs[b] - xs[a]);
        // Cut upright, it is as thick across as it is to be.
        let half = thick(at as f32 / last as f32) / 2.0 * slope.hypot(1.0);
        (xs[at], ys[at] - half, ys[at] + half)
    };
    (0..=last).map(point).collect()
}

/// `points` coloured from `from` to `to`: up from nothing, and out to nothing.
fn faded(strips: &mut Vec<Strip>, points: &[(f32, f32, f32)], shown: f32, from: Rgb, to: Rgb) {
    if shown < 0.003 {
        return;
    }
    let last = points.len() - 1;
    let shade = |color, shown: f32| Shade {
        color,
        shown: shown.clamp(0.0, 1.0),
    };
    let stops = [
        (0, shade(from, 0.0)),
        ((last as f32 * 0.09).ceil() as usize, shade(from, shown)),
        (last / 2, shade(mix(from, to, 0.6), shown * 0.72)),
        (last, shade(to, 0.0)),
    ];
    for two in stops.windows(2) {
        let ((begin, from), (end, to)) = (two[0], two[1]);
        strips.push(Strip {
            points: points[begin..=end].to_vec(),
            from,
            to,
        });
    }
}

/// The room between the words and the wave, and the least it is drawn in.
const CLEAR: f32 = 34.0;
const LEAST: f32 = 180.0;

/// Where the wave lies, from and how wide, with words that end at `words` and the column of the
/// states from `column` on, of which the wave stays clear by `gap`; and whether its word, `word`
/// wide, has room there.
pub fn room(words: f32, (column, gap): (f32, f32), word: f32, page: f32) -> Room {
    let from = words + CLEAR;
    let width = column - gap - from;
    Room {
        wave: (width >= LEAST).then_some((from, width)),
        word: from <= column && column + word <= page,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub wave: Option<(f32, f32)>,
    pub word: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signals(on: &str) -> Signals {
        Signals {
            speaking: on.contains('s'),
            hearing: on.contains('h'),
            thinking: on.contains('t'),
            muted: on.contains('m'),
            starting: on.contains('l'),
            level: None,
        }
    }

    #[test]
    fn the_first_of_what_goes_on_is_shown() {
        for (on, mood) in [
            ("shtml", Mood::Speaking),
            ("html", Mood::Hearing),
            ("tml", Mood::Thinking),
            ("ml", Mood::Muted),
            ("l", Mood::Starting),
            ("", Mood::Listening),
            // Muted, it still reads replies aloud and waits for them.
            ("sm", Mood::Speaking),
            ("tm", Mood::Thinking),
        ] {
            assert_eq!(Mood::of(&signals(on), None), mood, "{on}");
        }
    }

    #[test]
    fn after_it_spoke_it_stays_open_a_while_unless_something_else_goes_on() {
        let mut wave = Wave::new(&signals("s"), 0.0, false);
        wave.step(&signals("s"), 0.1, false);
        for (on, now, mood) in [
            ("", 0.2, Mood::Finished),
            ("m", 0.3, Mood::Muted),
            ("h", 0.4, Mood::Hearing),
            ("", 3.0, Mood::Finished),
            ("", 3.2, Mood::Listening),
        ] {
            wave.step(&signals(on), now, false);
            assert_eq!(wave.mood, mood, "{on} at {now}");
        }
        assert_eq!(Mood::Finished.word(), "Listening");
    }

    fn run(wave: &mut Wave, signals: &Signals, from: f64, seconds: f64) -> f64 {
        let frames = (seconds * 30.0) as u32;
        for frame in 1..=frames {
            wave.step(signals, from + f64::from(frame) / 30.0, false);
        }
        from + f64::from(frames) / 30.0
    }

    /// The highest and the lowest it goes.
    fn swing(wave: &Wave) -> f32 {
        let strips = wave.strips(600.0);
        let points = strips.iter().flat_map(|strip| &strip.points);
        points
            .map(|(_, top, end)| end - top.min(0.0))
            .fold(0.0, f32::max)
    }

    #[test]
    fn it_follows_the_voice_and_stays_within_its_room() {
        let speaks = |level| Signals {
            level: Some(level),
            ..signals("s")
        };
        let mut wave = Wave::new(&speaks(0.0), 0.0, false);
        let now = run(&mut wave, &speaks(0.0), 0.0, 2.0);
        let quiet = swing(&wave);
        run(&mut wave, &speaks(1.0), now, 2.0);
        let loud = swing(&wave);
        assert!(quiet < 20.0 && loud > 2.0 * quiet, "{quiet} {loud}");
        for strip in wave.strips(600.0) {
            for (x, top, end) in strip.points {
                assert!((0.0..=600.0).contains(&x) && top <= end);
                assert!(top.abs().max(end.abs()) < TALL, "{top} {end}");
            }
        }
        // A voice nobody can tell the loudness of moves it too.
        let mut wave = Wave::new(&signals("s"), 0.0, false);
        run(&mut wave, &signals("s"), 0.0, 2.0);
        assert!(swing(&wave) > quiet);
    }

    #[test]
    fn its_pieces_go_on_from_one_another() {
        let mut wave = Wave::new(&signals("t"), 0.0, false);
        run(&mut wave, &signals("t"), 0.0, 2.0);
        let points = [
            (0.0, 0.0, 0.0),
            (1.0, 1.0, 2.0),
            (2.0, 0.0, 1.0),
            (3.0, 0.0, 0.0),
        ];
        let mut strips = Vec::new();
        faded(&mut strips, &points, 0.5, [0.0; 3], [255.0; 3]);
        assert_eq!(strips.len(), 3);
        for two in strips.windows(2) {
            assert_eq!(two[0].points.last(), two[1].points.first());
            assert_eq!(two[0].to, two[1].from);
        }
        assert_eq!((strips[0].from.shown, strips[2].to.shown), (0.0, 0.0));
        for strip in wave.strips(500.0) {
            assert!(strip.points.windows(2).all(|two| two[0].0 < two[1].0));
            let shown = 0.0..=1.0;
            assert!(shown.contains(&strip.from.shown) && shown.contains(&strip.to.shown));
        }
    }

    #[test]
    fn muted_it_comes_to_rest_as_a_flat_line() {
        let mut wave = Wave::new(&signals("t"), 0.0, false);
        let now = run(&mut wave, &signals("t"), 0.0, 1.0);
        assert!(!wave.rests(&signals("m"), now));
        let now = run(&mut wave, &signals("m"), now, 0.2);
        assert!(!wave.rests(&signals("m"), now));
        let now = run(&mut wave, &signals("m"), now, 4.0);
        assert!(wave.rests(&signals("m"), now + 60.0));
        // Only as tall as the line is thick.
        assert!(swing(&wave) < 9.1);
        assert!(!wave.rests(&signals("tm"), now));
        // Anything else goes on moving.
        run(&mut wave, &signals(""), now, 9.0);
        assert!(!wave.rests(&signals(""), now + 9.0));
    }

    #[test]
    fn it_hurries_but_for_the_quiet_lines() {
        for (on, hurries) in [
            ("s", true),
            ("h", true),
            ("t", true),
            ("m", false),
            ("l", false),
            ("", false),
        ] {
            let mut wave = Wave::new(&signals(""), 0.0, false);
            let now = run(&mut wave, &signals(""), 0.0, 3.0);
            assert!(!wave.hurries());
            assert_eq!(wave.turns(&signals(on), now), !on.is_empty());
            let now = run(&mut wave, &signals(on), now, 0.1);
            assert_eq!(wave.hurries(), !on.is_empty(), "it goes over to {on}");
            let now = run(&mut wave, &signals(on), now, 4.0);
            assert_eq!(wave.hurries(), hurries, "{on}");
            run(&mut wave, &signals(on), now, 0.1);
        }
        // Just after it spoke, and with reduced motion.
        let mut wave = Wave::new(&signals("s"), 0.0, false);
        let now = run(&mut wave, &signals("s"), 0.0, 1.0);
        let now = run(&mut wave, &signals(""), now, 2.8);
        assert!(wave.mood == Mood::Finished && wave.hurries());
        wave.step(&signals("s"), now, true);
        assert!(!wave.hurries());
    }

    /// It is the same wave however often it is drawn.
    #[test]
    fn its_speed_and_shape_do_not_depend_on_how_often_it_is_drawn() {
        let drawn = |rate: u32, told: bool| {
            let mut wave = Wave::new(&signals(""), 0.0, false);
            for frame in 1..=rate * 3 {
                let now = f64::from(frame) / f64::from(rate);
                let on = match now {
                    ..0.5 => "",
                    ..2.4 => "s",
                    _ => "t",
                };
                let level = 0.5 + 0.4 * (now * 9.0).sin() as f32;
                let signals = Signals {
                    level: told.then_some(level),
                    ..signals(on)
                };
                wave.step(&signals, now, false);
                if frame == rate * 2 {
                    break;
                }
            }
            (wave.past.clone(), wave.phase, wave.strips(600.0))
        };
        for told in [false, true] {
            let (past, phase, strips) = drawn(120, told);
            for rate in [30, 60] {
                let (others, other, drawn) = drawn(rate, told);
                for (a, b) in past.iter().zip(&others) {
                    assert!((a - b).abs() < 0.02, "{a} {b} at {rate}, told {told}");
                }
                assert!((phase - other).abs() < 0.002, "{phase} {other} at {rate}");
                for (a, b) in strips.iter().zip(&drawn) {
                    for (a, b) in a.points.iter().zip(&b.points) {
                        assert!((a.1 - b.1).abs() < 0.5, "{a:?} {b:?} at {rate}");
                    }
                }
            }
        }
    }

    #[test]
    fn with_reduced_motion_only_the_brightness_follows_the_voice() {
        let hears = |level| Signals {
            level: Some(level),
            ..signals("h")
        };
        let mut wave = Wave::new(&signals(""), 0.0, true);
        assert!(wave.rests(&signals(""), 9.0), "nothing to hear");
        assert!(!wave.rests(&hears(0.0), 9.0), "a new state");
        wave.step(&hears(0.0), 9.0, true);
        assert!(wave.rests(&hears(0.0), 9.1));
        assert!(!wave.rests(&hears(0.8), 9.1));
        let lines = |wave: &Wave| -> Vec<_> {
            let strips = wave.strips(500.0).into_iter();
            strips.map(|strip| strip.points).collect()
        };
        let shown = |wave: &Wave| wave.strips(500.0).last().unwrap().from.shown;
        let (line, dark) = (lines(&wave), shown(&wave));
        wave.step(&hears(0.8), 9.4, true);
        assert_eq!(lines(&wave), line);
        assert!(shown(&wave) > dark);
        // Its brightness goes back, and then there is nothing more to draw.
        wave.step(&signals(""), 9.5, true);
        assert!(!wave.rests(&signals(""), 9.6));
        wave.step(&signals(""), 12.0, true);
        assert!(wave.rests(&signals(""), 12.1));
        // One nobody can tell the loudness of keeps it going, and its end is seen.
        wave.step(&signals("s"), 13.0, true);
        assert!(!wave.rests(&signals("s"), 13.1));
        wave.step(&signals(""), 13.2, true);
        wave.step(&signals(""), 14.2, true);
        assert!(wave.rests(&signals(""), 14.3));
        assert!(!wave.rests(&signals(""), 16.1));
    }

    #[test]
    fn without_room_for_the_wave_there_is_its_word_and_then_nothing() {
        // On a page 1440 wide the states are in a column from 1294 on.
        let at = |words: f32| room(words, (1294.0, 22.0), 70.0, 1440.0);
        let wave = |wave, word| Room { wave, word };
        assert_eq!(at(600.0), wave(Some((634.0, 638.0)), true));
        assert_eq!(at(1058.0), wave(Some((1092.0, 180.0)), true));
        assert_eq!(at(1059.0), wave(None, true));
        assert_eq!(at(1260.0), wave(None, true));
        assert_eq!(at(1261.0), wave(None, false));
    }
}
