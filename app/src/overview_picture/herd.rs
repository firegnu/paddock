//! The horses in the picture (DESIGN §13 P5-256), one for each run that worked in the last day: which
//! there are, where each is at a moment, the shape it has there, and how that is painted.
//!
//! A horse is where it is by the time alone and by its own number and place, never by how many
//! there are: the others stay where they are when one comes or goes.
use super::{LATE, Land, Model, Painting, Pen, Shape, hash, lerp, smooth};
use crate::motion::mix;
use gpui::{
    FillOptions, Hsla, Path, PathBuilder, PathStyle, Pixels, Window, linear_color_stop,
    linear_gradient,
};
use std::f32::consts::PI;

/// How long the herd's round takes at the least, and when it sets out for the first time, in
/// seconds; and how long it stands still before it does.
const ROUND: f64 = 66.0;
const FIRST: f64 = 6.5;
const AWAKE: f32 = 1.6;
/// How far off the ridge is that it runs along: in front of the hills farther than that.
const RIDGE: f32 = 7.2;
/// A horse less high than this on the page has no lines on it.
const PLAIN: f32 = 30.0;
/// How far a leap goes to either side of the fence.
const LEAP: f32 = 0.52;
/// How long it takes to come to a stand, in seconds, back in the paddock.
const STOP: f32 = 1.1;

/// A horse of the herd.
struct Horse {
    /// The run it is; none for the one there is when nobody worked.
    id: Option<String>,
    color: Option<Hsla>,
    /// What all it does goes by: its number, no other's, and its place from the far side of the
    /// paddock, nought, to the near one.
    nth: usize,
    place: f32,
    /// How much of it shows: from, to and since when.
    shown: (f32, f32, f64),
}

impl Horse {
    fn come(&self, now: f64) -> f32 {
        let (from, to, since) = self.shown;
        lerp(from, to, smooth(0.0, LATE as f32, (now - since) as f32))
    }
}

/// The horses there are.
#[derive(Default)]
pub(super) struct Herd(Vec<Horse>);

impl Herd {
    /// Takes in which there are to be `now`, each with its colour. Those that come and go fade,
    /// unless it is to be `at_once`.
    pub fn tell(&mut self, runs: Vec<(Option<String>, Option<Hsla>)>, now: f64, at_once: bool) {
        for horse in &mut self.0 {
            let run = runs.iter().find(|(id, _)| *id == horse.id);
            let to = if run.is_some() { 1.0 } else { 0.0 };
            if horse.shown.1 != to {
                horse.shown = (horse.come(now), to, now);
            }
            if let Some((_, color)) = run {
                horse.color = *color;
            }
            if at_once {
                horse.shown.0 = to;
            }
        }
        self.0
            .retain(|horse| horse.shown.1 > 0.0 || horse.come(now) > 0.0);
        let fresh = self.0.iter().all(|horse| horse.shown.1 == 0.0);
        let count = runs.len();
        for (i, (id, color)) in runs.into_iter().enumerate() {
            if self.0.iter().any(|horse| horse.id == id) {
                continue;
            }
            // All of them new, they stand as they do in the mock-up; else where there is room.
            let (nth, place) = match (fresh, count) {
                (true, 1) => (0, 0.5),
                (true, _) => (i, i as f32 / (count - 1) as f32),
                (false, _) => self.room(),
            };
            let from = if at_once { 1.0 } else { 0.0 };
            self.0.push(Horse {
                id,
                color,
                nth,
                place,
                shown: (from, 1.0, now),
            });
        }
    }

    /// A number nobody has, and the place farthest from all others.
    fn room(&self) -> (usize, f32) {
        let mut nths = 0..;
        let nth = nths.find(|nth| self.0.iter().all(|horse| horse.nth != *nth));
        let far = |place: f32| {
            let far = self.0.iter().map(|horse| (horse.place - place).abs());
            far.fold(f32::MAX, f32::min)
        };
        let places = (0..=24).map(|i| i as f32 / 24.0);
        let place = places.max_by(|a, b| far(*a).total_cmp(&far(*b)));
        (nth.unwrap_or(0), place.unwrap_or(0.5))
    }

    /// Those that are on the page, `t` seconds into the picture, the farthest first. By day they go
    /// round, unless `still`; by night they sleep.
    pub fn at(&self, model: &Model, t: f64, still: bool, now: f64) -> Vec<Mare> {
        let range = &model.land.range;
        let mares = self.0.iter().filter_map(|horse| {
            let (nth, place) = (horse.nth, horse.place);
            let stance = match range.low {
                true => range.asleep(nth, place, t),
                false => range.stance(nth, place, t, still)?,
            };
            Some(Mare {
                nth,
                come: horse.come(now),
                color: horse.color,
                ..stance.on(&model.land)
            })
        });
        let mut mares: Vec<Mare> = mares.collect();
        mares.sort_by(|a, b| b.z.total_cmp(&a.z));
        mares
    }
}

/// Where a horse is, in the land's own measure, or how far across the page on the ridge; and how it
/// holds itself.
#[derive(Clone, Copy)]
struct Stance {
    nth: usize,
    x: f32,
    z: f32,
    ridge: bool,
    size: f32,
    /// Which way it looks: one to the right, less than nought to the left, between as it turns.
    way: f32,
    /// From standing, nought, to a gallop, and how many strides it has made.
    gait: f32,
    step: f32,
    neck: f32,
    head: f32,
    /// From the ground, nought, to the top of a leap.
    leap: f32,
    /// What its mane and tail go by.
    t: f64,
}

/// A horse as it is on the page at a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Mare {
    /// Which of the herd it is, for as long as it is there.
    pub nth: usize,
    /// Where its feet are, were it on the ground.
    pub x: f32,
    pub y: f32,
    /// Where that is in the land's own measure.
    pub wide: f32,
    pub z: f32,
    /// How high its shoulder is, and how far off the ground it is in a leap.
    pub k: f32,
    pub rise: f32,
    /// On the ridge of the hills far off.
    pub ridge: bool,
    pub way: f32,
    pub gait: f32,
    step: f32,
    pub neck: f32,
    pub head: f32,
    leap: f32,
    t: f64,
    color: Option<Hsla>,
    /// How much of it is there.
    pub come: f32,
}

impl Stance {
    fn on(&self, land: &Land) -> Mare {
        let (x, y, k, rise) = match self.ridge {
            true => {
                let y = (-3..=3).map(|i| land.crest(self.x + i as f32 * 7.0));
                let k = self.size * land.large / 10.5;
                (self.x, y.sum::<f32>() / 7.0 + 1.0, k, 0.0)
            }
            false => {
                let (x, y) = land.at(self.x, self.z, 0.0);
                let unit = land.large / self.z;
                (x, y, self.size * unit, self.leap * 0.16 * unit)
            }
        };
        Mare {
            nth: self.nth,
            x,
            y,
            wide: self.x,
            z: self.z,
            k,
            rise,
            ridge: self.ridge,
            way: self.way,
            gait: self.gait,
            step: self.step,
            neck: self.neck,
            head: self.head,
            leap: self.leap,
            t: self.t,
            color: None,
            come: 1.0,
        }
    }
}

/// Where the herd goes on a page of one size.
pub(super) struct Range {
    pub low: bool,
    pub w: f32,
    /// Where the middle of the land is across the page, and how large it is there.
    pub middle: f32,
    pub large: f32,
    /// The paddock's middle, how far it goes across and away, and its posts, one after another.
    pub paddock: [f32; 4],
    pub posts: Vec<(f32, f32)>,
}

/// A number from nought to one that is the horse's own, one of several.
fn own(nth: usize, which: i64) -> f32 {
    hash(nth as i64 * 7 + 3, which)
}

fn swing(t: f64, speed: f64, from: f32) -> f32 {
    (t * speed + f64::from(from)).sin() as f32
}

impl Range {
    /// Where it is at home in the paddock: across and away.
    fn home(&self, nth: usize, z: f32, (left, right): (f32, f32)) -> f32 {
        let [x, mid, wide, deep] = self.paddock;
        let room = (1.0 - ((z - mid) / deep).powi(2)).max(0.1).sqrt() * wide;
        x + lerp(left, right, (nth as f32 * 0.382 + 0.12).fract()) * room
    }

    /// How far the page goes to the right of the land's middle, and in all, so far away.
    fn right(&self, z: f32) -> f32 {
        (self.w - self.middle) * z / self.large
    }

    fn across(&self, z: f32) -> f32 {
        self.w * z / self.large
    }

    /// Where the fence is, on its right, so far away.
    fn edge(&self, z: f32) -> f32 {
        let next = self.posts.iter().cycle().skip(1);
        let crossed = self.posts.iter().zip(next).filter_map(|(a, b)| {
            let crosses = (a.1 - z) * (b.1 - z) <= 0.0 && a.1 != b.1;
            crosses.then(|| lerp(a.0, b.0, (z - a.1) / (b.1 - a.1)))
        });
        crossed.fold(-9.0, f32::max)
    }

    /// When a horse that sets out `lag` later than the first, at `speed` and with `out` to go to
    /// the page's edge, is close by, `near` away, on the ridge, and on its way back: as in the
    /// mock-up, and on a page so wide that it is not off it by then, once it is.
    fn stages(&self, lag: f32, speed: f32, out: f32, near: f32) -> [f32; 3] {
        let near_from = (10.5 + lag * 0.8).max(lag + out / speed + 0.7);
        let near_for = (self.across(near) + 1.4) / CLOSE;
        let ridge_from = (19.0 + lag * 0.75).max(near_from + near_for);
        let ridge_for = (self.w + 120.0) / (self.w * ALONG);
        [
            near_from,
            ridge_from,
            (34.0 + lag).max(ridge_from + ridge_for),
        ]
    }

    /// How long the round is: the same for all, whichever there are.
    fn round(&self) -> f64 {
        let [x, mid, wide, deep] = self.paddock;
        let out = self.right(mid + deep) + 0.6 - (x - wide);
        let [.., back] = self.stages(2.4, 1.35, out, 2.75);
        // Home again, it rests a while.
        ROUND.max(f64::from(back + out / 1.35 + STOP + 10.0))
    }

    /// Where a horse is by day; none while it is off the page.
    fn stance(&self, nth: usize, place: f32, t: f64, still: bool) -> Option<Stance> {
        let i = nth as f32;
        let [_, mid, _, deep] = self.paddock;
        let z = mid + lerp(0.82, -0.80, place) * deep * 0.9;
        let size = 0.30 * lerp(0.94, 1.06, own(nth, 4));
        let home = |t: f64| self.home(nth, z, (-0.80, 0.72)) + 0.10 * swing(t, 0.07, i * 2.0);
        let face = if own(nth, 6) < 0.55 { -1.0 } else { 1.0 };
        let steps = |far: f32| far / (size * 2.15) + own(nth, 5);
        // Grazing, with a look up now and then; and only that before it sets out, `awake`.
        let rest = |way: f32, awake: f32| {
            let up = swing(t, 0.21, i * 2.3) + 0.25 * swing(t, 0.53, i);
            let up = lerp(smooth(0.05, 0.35, up), 1.0, awake);
            Stance {
                nth,
                x: home(t),
                z,
                ridge: false,
                size,
                way,
                gait: 0.0,
                step: 0.0,
                neck: lerp(-0.74, 0.92, up) + 0.03 * swing(t, 2.3, i),
                head: lerp(-1.22, -0.58, up) + 0.05 * swing(t, 2.9, i * 2.0),
                leap: 0.0,
                t: t + f64::from(i) * 3.1,
            }
        };
        if still {
            return Some(rest(face, 0.0));
        }
        let round = self.round();
        let into = (t - FIRST).rem_euclid(round);
        let left = if t < FIRST { FIRST - t } else { round - into };
        let awake = smooth(AWAKE, AWAKE - 1.0, left as f32);
        if t < FIRST {
            return Some(rest(face, awake));
        }
        let into = into as f32;
        let lag = (i * 0.618).fract() * 2.1 + 0.25 * own(nth, 2);
        let speed = lerp(1.35, 1.55, own(nth, 3));
        let since = into - lag;
        if since < 0.0 {
            return Some(rest(face, 1.0));
        }
        let edge = self.edge(z);
        let leap = |x: f32| {
            let off = (x - edge) / LEAP;
            if off.abs() < 1.0 {
                (off * PI / 2.0).cos().powf(1.2)
            } else {
                0.0
            }
        };
        // Off to the right, out over the fence.
        let off = self.right(z) + 0.6;
        let from = home(t - f64::from(since));
        let went = if since < 1.4 {
            speed * since * since / 2.8
        } else {
            speed * (since - 0.7)
        };
        if from + went < off {
            let quick = smooth(0.0, 1.0, since);
            return Some(Stance {
                x: from + went,
                way: lerp(face, 1.0, smooth(0.0, 0.5, since)),
                gait: smooth(0.1, 1.0, since),
                step: steps(went),
                neck: lerp(0.92, 0.62, quick),
                head: lerp(-0.58, -0.40, quick),
                leap: leap(from + went),
                ..rest(face, 1.0)
            });
        }
        let near = lerp(2.75, 2.15, (i * 0.382 + 0.3).fract());
        let [close, ridge, back] = self.stages(lag, speed, off - from, near);
        let runs = Stance {
            gait: 1.0,
            head: -0.38,
            ..rest(1.0, 1.0)
        };
        // Close by, from the right to the left.
        let went = (into - close) * CLOSE;
        if went >= 0.0 && went < self.across(near) + 1.4 {
            return Some(Stance {
                x: self.right(near) + 0.7 - went,
                z: near,
                way: -1.0,
                step: steps(went),
                neck: 0.60,
                ..runs
            });
        }
        // Along the ridge far off, from the left to the right.
        let since = into - ridge;
        let x = since * self.w * ALONG - 60.0;
        if since >= 0.0 && x < self.w + 60.0 {
            return Some(Stance {
                x,
                z: RIDGE,
                ridge: true,
                size: 0.36,
                step: since * 1.55 + own(nth, 5),
                neck: 0.62,
                ..runs
            });
        }
        // And in again from the right, to where it was.
        let since = into - back;
        if since < 0.0 {
            return None;
        }
        let home = self.home(nth, z, (-0.80, 0.72));
        let run = off - home;
        let slows = run / speed - STOP / 2.0;
        let stood = since - slows - STOP;
        if stood >= 0.0 {
            let awake = awake.max(smooth(3.0, 1.0, stood));
            return Some(rest(lerp(-1.0, face, smooth(4.0, 4.8, stood)), awake));
        }
        let went = if since < slows {
            speed * since
        } else {
            run - speed * stood * stood / (2.0 * STOP)
        };
        let slow = smooth(slows - 0.2, slows + STOP, since);
        let x = off - went + 0.10 * swing(t, 0.07, i * 2.0) * slow;
        Some(Stance {
            x,
            way: -1.0,
            gait: 1.0 - slow,
            step: steps(went),
            neck: lerp(0.62, 0.92, slow),
            head: lerp(-0.40, -0.58, slow),
            leap: leap(x),
            ..runs
        })
    }

    /// Where it sleeps on its feet by night.
    fn asleep(&self, nth: usize, place: f32, t: f64) -> Stance {
        let i = nth as f32;
        let [_, mid, _, deep] = self.paddock;
        let z = mid + lerp(0.80, -0.75, place) * deep * 0.85;
        let up = 0.5 + 0.5 * swing(t, 0.25, i * 2.3);
        Stance {
            nth,
            x: self.home(nth, z, (-0.80, 0.75)),
            z,
            ridge: false,
            size: 0.30,
            way: if own(nth, 6) < 0.55 { -1.0 } else { 1.0 },
            gait: 0.0,
            step: 0.0,
            neck: lerp(-0.05, 0.30, up),
            head: lerp(-1.08, -0.92, up) + 0.03 * swing(t, 1.1, i),
            leap: 0.0,
            t: t * 0.6 + f64::from(i) * 3.0,
        }
    }
}

/// How fast it runs close by, in the land's measure, and on the ridge, in pages, each second.
const CLOSE: f32 = 1.18;
const ALONG: f32 = 0.079;

/// How thick a leg is at its end.
const HOOF: f32 = 0.080;

type Spot = (f32, f32);
type Outline = Vec<Spot>;

/// What a horse is made of, one high at the shoulder, looking to the right, with its feet at
/// nought: the legs on its far side; those on the near one and the ears; its body and head; and its
/// mane and tail. All but its body and head go there and back along a line.
struct Body {
    far: Vec<Outline>,
    near: Vec<Outline>,
    trunk: Vec<Outline>,
    hair: Vec<Outline>,
}

/// A smooth line round through `corners`, in `n` pieces from each to the next.
fn round(corners: &[Spot], n: usize) -> Outline {
    let len = corners.len();
    let mut outline = Outline::with_capacity(len * n);
    for i in 0..len {
        let [a, b, c, d] = [len - 1, 0, 1, 2].map(|k| corners[(i + k) % len]);
        for j in 0..n {
            let t = j as f32 / n as f32;
            let along = |a: f32, b: f32, c: f32, d: f32| {
                let square = (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t;
                let cube = (3.0 * b - a - 3.0 * c + d) * t * t * t;
                0.5 * (2.0 * b + (c - a) * t + square + cube)
            };
            outline.push((along(a.0, b.0, c.0, d.0), along(a.1, b.1, c.1, d.1)));
        }
    }
    outline
}

/// Round a line that has a width at each of its points.
fn limb(line: &[(Spot, f32)]) -> Outline {
    let side = |i: usize, way: f32| {
        let ((x, y), wide) = line[i];
        let (a, b) = (
            line[i.saturating_sub(1)].0,
            line[(i + 1).min(line.len() - 1)].0,
        );
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let far = way * wide / 2.0 / dx.hypot(dy).max(1e-6);
        (x - dy * far, y + dx * far)
    };
    let there = (0..line.len()).map(|i| side(i, 1.0));
    there
        .chain((0..line.len()).rev().map(|i| side(i, -1.0)))
        .collect()
}

impl Mare {
    fn body(&self) -> Body {
        let turn = 2.0 * PI;
        let (gait, step) = (self.gait, self.step.fract());
        let tuck = smooth(0.15, 0.8, self.leap);
        let pitch = gait * 0.075 * (turn * (step + 0.08)).sin() + tuck * 0.10;
        let bob = gait * 0.045 * (turn * (step + 0.62)).sin();
        let (sin, cos) = pitch.sin_cos();
        let put = |(x, y): Spot| {
            let y = y - 0.75;
            (x * cos - y * sin, 0.75 + x * sin + y * cos + bob)
        };
        // Finer than it shows would only take longer.
        let fine = match self.k {
            k if k < PLAIN => 2,
            k if k < 60.0 => 3,
            _ => 5,
        };
        let neck = self.neck + gait * 0.10 * (turn * (step + 0.3)).sin();
        let along = |(x, y): Spot, angle: f32, a: f32, b: f32| {
            let (sin, cos) = angle.sin_cos();
            (x + cos * a - sin * b, y + sin * a + cos * b)
        };
        let on = |a: f32, b: f32| along((0.32, 0.83), neck, a, b);
        let body = [
            (0.17, 0.995),
            on(0.13, 0.185),
            on(0.34, 0.125),
            on(0.56, 0.075),
            on(0.60, 0.0),
            on(0.50, -0.075),
            on(0.30, -0.115),
            (0.525, 0.81),
            (0.515, 0.69),
            (0.42, 0.575),
            (0.22, 0.505),
            (0.0, 0.50),
            (-0.20, 0.545),
            (-0.36, 0.60),
            (-0.50, 0.70),
            (-0.535, 0.84),
            (-0.47, 0.95),
            (-0.32, 1.0),
            (-0.12, 0.955),
            (0.03, 0.94),
        ];
        let poll = on(0.555, 0.005);
        let skull = |(a, b): Spot| put(along(poll, self.head, a, b));
        let head = [
            (-0.05, 0.03),
            (0.04, 0.078),
            (0.15, 0.07),
            (0.30, 0.045),
            (0.395, 0.03),
            (0.425, -0.012),
            (0.40, -0.05),
            (0.32, -0.055),
            (0.21, -0.085),
            (0.10, -0.115),
            (0.0, -0.095),
        ];
        let back = 0.35 * gait;
        let ear = |k: f32| {
            let tip = (-0.045 + k - back * 0.12, 0.155 - back * 0.05);
            [(-0.005 + k, 0.06), tip, (0.045 + k, 0.075)]
                .map(skull)
                .to_vec()
        };
        // A leg from its joint down, each part by its angle from straight down, forward more than
        // nought, how long it is, and how thick at both ends.
        let leg = |(mut x, mut y): Spot, parts: &[[f32; 4]]| {
            let mut line = Vec::with_capacity(11);
            for &[angle, long, from, to] in parts {
                let (dx, dy) = (angle.sin() * long, -angle.cos() * long);
                line.push((put((x, y)), from));
                line.push((put((x + dx / 2.0, y + dy / 2.0)), lerp(from, to, 0.62)));
                (x, y) = (x + dx, y + dy);
            }
            line.push((put((x, y)), HOOF));
            limb(&line)
        };
        let lift = |p: f32| (turn * (p - 0.47)).sin().max(0.0).powf(1.2);
        let fore = |p: f32, x: f32, still: f32| {
            let (up, sweep) = (lift(p), (turn * p).cos());
            let a = lerp(still, 0.12 + 0.82 * sweep + 0.22 * up, gait);
            let knee = lerp(0.0, -1.55 * up - 0.05, gait);
            let foot = lerp(0.22, lerp(0.3 * sweep, -0.9, up), gait);
            let (a, knee) = (lerp(a, 1.05, tuck), lerp(knee, -1.9, tuck));
            let foot = a + knee + lerp(foot, -0.6, tuck);
            let parts = [
                [a, 0.30, 0.17, 0.082],
                [a + knee, 0.235, 0.075, 0.052],
                [foot, 0.085, 0.056, 0.062],
                [foot - 0.1, 0.045, 0.066, HOOF],
            ];
            leg((x, 0.66), &parts)
        };
        let hind = |p: f32, x: f32, still: f32| {
            let (up, sweep) = (lift(p), (turn * p).cos());
            let a = lerp(0.30 + still, 0.26 + 0.62 * sweep + 0.30 * up, gait);
            let knee = lerp(-0.38 + still, -0.36 + 0.55 * sweep - 0.55 * up, gait);
            let push = 0.28 * (1.0 - up) * (-sweep).max(0.0);
            let hock = lerp(0.05 + still, 0.02 + 0.72 * sweep + 0.10 * up - push, gait);
            let (a, knee) = (lerp(a, 0.1, tuck), lerp(knee, -1.0, tuck));
            let hock = lerp(hock, -1.25, tuck);
            let fetlock = hock + lerp(0.25, -0.35 * up + 0.2, gait);
            let parts = [
                [a, 0.27, 0.30, 0.17],
                [knee, 0.265, 0.155, 0.072],
                [hock, 0.225, 0.074, 0.054],
                [fetlock, 0.075, 0.056, 0.062],
                [hock + 0.1, 0.045, 0.066, HOOF],
            ];
            leg((x, 0.80), &parts)
        };
        let far = vec![
            hind(step + 0.10, -0.33, 0.10),
            fore(step + 0.55, 0.34, 0.07),
        ];
        let near = vec![
            hind(step, -0.37, -0.04),
            fore(step + 0.42, 0.31, -0.03),
            ear(0.0),
            ear(-0.03),
        ];
        let trunk = vec![
            round(&body.map(put), fine),
            round(&head.map(skull), fine.min(4)),
        ];
        Body {
            far,
            near,
            trunk,
            hair: self.hair(neck, on, put),
        }
    }

    fn hair(
        &self,
        neck: f32,
        on: impl Fn(f32, f32) -> Spot,
        put: impl Fn(Spot) -> Spot,
    ) -> Vec<Outline> {
        let gait = self.gait;
        let blown = |k: f32, speed: f64| swing(self.t, speed, k * 1.7 + self.nth as f32);
        let mane = (0..7).map(|i| {
            let i = i as f32;
            let (x, y) = on(0.14 + i * 0.068, 0.115 - 0.03 * (i / 6.0));
            let long = lerp(0.13, 0.25, gait) * (1.0 - 0.25 * (i / 6.0 - 0.4).abs());
            let falls = lerp(neck + PI * 1.12, PI - 0.18 + 0.35 * blown(i, 9.0), gait);
            let (sin, cos) = (falls + 0.12 * blown(i, 1.6)).sin_cos();
            let (dx, dy) = (cos * long, sin * long);
            let up = 0.02 + 0.02 * blown(i, 7.0) * gait;
            limb(&[
                (put((x, y)), 0.075),
                (put((x + dx / 2.0, y + dy / 2.0 + up)), 0.05),
                (put((x + dx, y + dy)), 0.006),
            ])
        });
        let tail = (0..4).map(|i| {
            let i = i as f32;
            let hangs = PI * 1.5 + 0.02 + 0.13 * blown(0.0, 1.3) - i * 0.05;
            let flies = PI + 0.12 - i * 0.10 + 0.10 * blown(i * 0.3, 8.0);
            let falls = lerp(hangs, flies, gait);
            let bend = (0.30 * blown(i * 0.35 + 1.2, 8.0) + 0.22) * gait;
            let mut angle = lerp(PI + 0.35, PI - 0.25, gait);
            let long = lerp(0.52, 0.62, gait) * (1.0 - 0.09 * i) / 6.0;
            let (mut x, mut y) = (-0.50, 0.915);
            let line = (0..=6).map(|j| {
                let along = j as f32 / 6.0;
                let wide = 0.045 + 0.07 * (PI * (along * 0.9 + 0.1).min(1.0)).sin();
                let here = (put((x, y)), if j == 6 { wide * 0.08 } else { wide });
                angle = lerp(angle, falls + bend * along, 0.55);
                (x, y) = (x + angle.cos() * long, y + angle.sin() * long);
                here
            });
            limb(&line.collect::<Vec<_>>())
        });
        mane.chain(tail).collect()
    }
}

/// Where the line `v` high goes in and out of `outlines`, all of them the same way round.
fn inside(outlines: &[Outline], v: f32) -> Vec<(f32, f32)> {
    let mut crossed: Vec<(f32, i32)> = Vec::new();
    for outline in outlines {
        let mut a = outline[outline.len() - 1];
        for &b in outline {
            if (a.1 > v) != (b.1 > v) {
                let x = lerp(a.0, b.0, (v - a.1) / (b.1 - a.1));
                crossed.push((x, if b.1 > a.1 { 1 } else { -1 }));
            }
            a = b;
        }
    }
    crossed.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut parts, mut deep, mut from) = (Vec::new(), 0, 0.0);
    for (x, way) in crossed {
        if deep == 0 {
            from = x;
        }
        deep += way;
        if deep == 0 {
            parts.push((from, x));
        }
    }
    parts
}

/// How far a line on a horse bends down, so far from its middle.
fn sag(x: f32) -> f32 {
    0.05 * (x * 2.6).cos()
}

/// Fills `outlines`, all of them the same way round, as one.
fn filled(pen: Pen, outlines: &[Outline], at: impl Fn(Spot) -> Spot) -> Option<Path<Pixels>> {
    let mut path = PathBuilder::fill().with_style(PathStyle::Fill(FillOptions::non_zero()));
    for outline in outlines {
        for (i, &corner) in outline.iter().enumerate() {
            let corner = pen.at(at(corner));
            match i {
                0 => path.move_to(corner),
                _ => path.line_to(corner),
            }
        }
        path.close();
    }
    path.build().ok()
}

impl Painting {
    /// Paints a horse, engraved as the land is: its ground covers what is behind it, and the lines
    /// over that are thicker above and show more on the side of the `sun`. `ink` is the land's, and
    /// `shown` how much of it is to be seen.
    pub(super) fn horse(
        &self,
        pen: Pen,
        mare: &Mare,
        ink: Hsla,
        (sun, shown): ((f32, f32), f32),
        window: &mut Window,
    ) {
        let (light, base, k) = (self.shades.light, self.shades.land(), mare.k);
        let shown = shown * mare.come;
        if shown <= 0.0 || mare.x < -1.5 * k || mare.x > self.model.w + 1.5 * k {
            return;
        }
        let color = mare.color.unwrap_or(self.shades.ink());
        let color = if mare.ridge {
            // Against the sun it is dark.
            let far = (mare.x - sun.0).hypot(mare.y - k * 0.7 - sun.1);
            let lit = smooth(0.75, 1.25, far / (self.model.h * super::SUN));
            mix(base, mix(ink, color, 0.15), lit)
        } else if light {
            mix(self.shades.ink(), color, 0.34)
        } else {
            mix(ink, color, if mare.color.is_some() { 0.40 } else { 0.0 })
        };
        // It never gets quite as narrow as it would, turning.
        let way = if mare.way < 0.0 { -1.0 } else { 1.0 } * mare.way.abs().max(0.25);
        let (x, y) = (mare.x, mare.y - mare.rise);
        let at = |(a, b): Spot| (x + a * k, y - b * k);
        let turned = |outlines: Vec<Outline>| -> Vec<Outline> {
            let turned = outlines.into_iter().map(|mut outline| {
                outline.iter_mut().for_each(|corner| corner.0 *= way);
                let next = outline.iter().cycle().skip(1);
                let twice = outline.iter().zip(next).map(|(a, b)| a.0 * b.1 - b.0 * a.1);
                if twice.sum::<f32>() < 0.0 {
                    outline.reverse();
                }
                outline
            });
            turned.collect()
        };
        let body = mare.body();
        let (far, hair) = (turned(body.far), turned(body.hair));
        // The last two are the trunk.
        let near = turned(body.near.into_iter().chain(body.trunk).collect());
        let limbs = near.len() - 2;
        let within = (x - 1.4 * k, y - 2.0 * k, 2.8 * k, 2.6 * k);
        let shades = match (k < PLAIN, light) {
            (true, _) => [0.62, 0.9, 0.9],
            (false, false) => [0.30, 0.40, 0.86],
            (false, true) => [0.38, 0.34, 0.86],
        };
        let [under, over, mane] = shades.map(|share| mix(base, color, share).opacity(shown));
        // Nothing shows through what is all there, so that its parts may lie over one another;
        // else they are joined first.
        let fill = |outlines: &[Outline], limbs: usize, color: Hsla, window: &mut Window| {
            let limbs = if shown < 1.0 { 0 } else { limbs };
            let (limbs, rest) = outlines.split_at(limbs);
            if !rest.is_empty()
                && let Some(path) = filled(pen, rest, at)
            {
                window.paint_path(path, color);
            }
            let mut shape = Shape::new();
            for limb in limbs {
                let last = limb.len() - 1;
                for i in 0..limb.len() / 2 - 1 {
                    let corners = [i, last - i, i + 1, last - i - 1];
                    pen.side(&mut shape, corners.map(|i| at(limb[i])));
                }
                if limb.len() % 2 == 1 {
                    let i = last / 2;
                    pen.triangle(&mut shape, [i - 1, i, i + 1].map(|i| at(limb[i])));
                }
            }
            pen.paint(shape, within, color, window);
        };
        fill(&far, far.len(), under, window);
        fill(&near, limbs, over, window);
        if k >= PLAIN {
            let side = if sun.0 < x { -1.0 } else { 1.0 };
            let stop = |far: f32, share: f32| {
                let color = color.opacity(share * shown);
                linear_color_stop(color, 0.5 + side * far / 2.8)
            };
            let (dark, lit) = (stop(-0.6, 0.42), stop(0.75, 1.0));
            let color = match side < 0.0 {
                true => linear_gradient(90.0, lit, dark),
                false => linear_gradient(90.0, dark, lit),
            };
            pen.paint(lines(pen, &near, k, at), within, color, window);
        }
        fill(&hair, hair.len(), mane, window);
        if mare.gait > 0.7 && !mare.ridge && mare.leap < 0.1 {
            self.dust(pen, mare, ink.opacity(0.55 * shown), window);
        }
    }

    /// The bits of grass its hooves throw up.
    fn dust(&self, pen: Pen, mare: &Mare, color: Hsla, window: &mut Window) {
        let k = mare.k;
        for j in 0..7 {
            let went = mare.t * 1.7 + f64::from(j) / 7.0;
            let age = went.fract() as f32;
            let id = went.floor() as i64 * 7 + i64::from(j);
            let nth = mare.nth as i64;
            let back = 0.35 + age * 1.5 + 0.3 * hash(id, nth);
            let x = mare.x - mare.way.signum() * k * back;
            let up = (0.10 + 0.32 * hash(id, nth + 9)) * (PI * age).sin() * 1.2;
            let y = mare.y - k * up;
            let (wide, high) = (lerp(3.5, 1.2, age) * (k / 60.0).clamp(0.5, 1.5), 1.2);
            let mut shape = Shape::new();
            let corners = [(x, y), (x, y + high), (x + wide, y), (x + wide, y + high)];
            pen.side(&mut shape, corners);
            let within = (x, y, wide, high);
            pen.paint(shape, within, color.opacity(1.0 - age), window);
        }
    }
}

/// The lines on a horse `k` high whose outlines on the near side are `near`; `at` is where a point
/// of it is on the page.
fn lines(pen: Pen, near: &[Outline], k: f32, at: impl Fn(Spot) -> Spot) -> Shape {
    // Taken with their bend out of it, they go straight across.
    let flat: Vec<Outline> = (near.iter())
        .map(|outline| outline.iter().map(|&(x, y)| (x, y - sag(x))).collect())
        .collect();
    let gap = (k * 0.052).clamp(2.6, 5.2) / k;
    let mut shape = Shape::new();
    for i in 0..(1.8 / gap) as usize {
        let v = i as f32 * gap - 0.05;
        let half = gap * lerp(0.36, 0.80, smooth(0.45, 1.15, v)) / 2.0;
        let (mut below, mut above) = (inside(&flat, v - half), inside(&flat, v + half));
        let meet = |(a, b): (&(f32, f32), &(f32, f32))| a.0 < b.1 && b.0 < a.1;
        if below.len() != above.len() || !below.iter().zip(&above).all(meet) {
            // Where the outline parts within a line, that ends as its middle does.
            below = inside(&flat, v);
            above = below.clone();
        }
        for (a, b) in below.iter().zip(&above) {
            let pieces = ((a.1 - a.0).max(b.1 - b.0) / 0.15).ceil().max(1.0);
            let edge = |j: usize| {
                let t = j as f32 / pieces;
                let (low, high) = (lerp(a.0, a.1, t), lerp(b.0, b.1, t));
                [
                    at((high, v + half + sag(high))),
                    at((low, v - half + sag(low))),
                ]
            };
            for j in 0..pieces as usize {
                let ([a, b], [c, d]) = (edge(j), edge(j + 1));
                pen.side(&mut shape, [a, b, c, d]);
            }
        }
    }
    shape
}
