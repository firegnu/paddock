//! The picture on an Overview without agents (DESIGN §13 P5-242 and P5-256), by the approved
//! mock-ups (`docs/设计稿/P5-242-总览空页面/empty.html`, `docs/设计稿/P5-256-总览空页面更丰富/empty.html`):
//! a paddock among hills by day, with the sun where it is at that hour and a horse for each run of
//! the last day, and by night the trails of the stars over it, as long as nobody has worked, with a
//! bright one for each of those runs. What never moves is worked out once for a size of the page
//! ([`Model`]), and all else from the moment it is painted at ([`Moment`]).
//!
//! The land is lines, each in front of those farther off. GPUI paints all paths that follow one
//! another in one go, but every layer of it again, so nothing is painted that something nearer
//! hides: each line knows how high the nearer ones reach. A horse is painted once all that is
//! farther off is, and what is nearer is painted over it.
use crate::{motion::mix, overview::Quiet};
use gpui::{
    Background, BorderStyle, Bounds, Hsla, Path, PathVertex, Pixels, Point, Rgba, Window, fill,
    linear_color_stop, linear_gradient, point, px, quad, size,
};
use std::{collections::BTreeMap, f32::consts::PI, rc::Rc};

mod herd;
mod sky;
use herd::{Herd, Mare, Range};

/// How large the sun is, from its middle, of the page's height.
const SUN: f32 = 0.047;
/// The hours of the day the sun comes up and goes down at: 5:36 and 18:36.
const SUNRISE: f64 = 5.6;
const SUNSET: f64 = 18.6;
/// The longest the stars' trails are, in degrees, and the shortest, in radians.
const LONGEST: f64 = 150.0;
const DOT: f32 = 0.012;
/// How long what is read after the picture has come takes to grow, in seconds; and how long the
/// picture takes to go once there is an agent.
const LATE: f64 = 1.6;
const LEAVING: f64 = 0.5;
/// How fast the sky turns, in radians a second: faster than the real one, to be seen to.
const TURN: f64 = 0.011;
/// The moment it stands at with Reduce Motion on.
const STILL: f64 = 8.0;
/// How far apart the points of the land's lines are.
const STEP: f32 = 8.0;
/// How far apart those of the pond's are.
const RIPPLE: f32 = 7.0;
/// How far off a line may be, in the land's measure, for a horse that runs to move it.
const WAKE: f32 = 0.5;
/// How much of its coming is done when the first of the horses is to be seen, and when all of them
/// are.
const HERD: (f32, f32) = (0.45, 0.9);
/// How far the straight pieces of a trail are off the circle it is on at the most: one of a run,
/// another, and one that shows less than so much.
const OFF: f32 = 0.03;
const OFF_OTHERS: f32 = 0.1;
const OFF_FAINT: f32 = 0.2;
const FAINT: f32 = 0.2;
/// How long a run is to have worked, in seconds, for its star to be as bright as any.
const BRIGHTEST: f64 = 4.0 * 3600.0;

/// What the picture is of: a paddock by day, and the stars over it by night.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    Field,
    Stars,
}

impl Scene {
    /// The one at `hour` of the day, by this Mac's clock.
    pub fn at(hour: f64) -> Scene {
        if (SUNRISE..SUNSET).contains(&hour) {
            Scene::Field
        } else {
            Scene::Stars
        }
    }

    /// How long it takes to come, in seconds.
    fn long(self) -> f64 {
        match self {
            Scene::Field => 2.6,
            Scene::Stars => 2.8,
        }
    }
}

/// How long the stars' trails are, in radians, `quiet` seconds after the last agent stopped working.
pub fn trail(quiet: Option<f64>) -> f32 {
    let hours = quiet.unwrap_or(0.0) / 3600.0;
    ((hours * 15.0).min(LONGEST) as f32).to_radians().max(DOT)
}

fn lerp(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t
}

/// From nought at `from` to one at `to`, slow at both ends.
fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let x = ((x - from) / (to - from)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Quick first, then slower.
fn out(x: f32) -> f32 {
    1.0 - (1.0 - x.clamp(0.0, 1.0)).powi(3)
}

/// The mock-up's numbers that only look like chance: always the same row for a `seed`.
struct Chance(u32);

impl Chance {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x6D2B_79F5);
        let seed = self.0;
        let t = (seed ^ (seed >> 15)).wrapping_mul(1 | seed);
        let t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        ((t ^ (t >> 14)) as f64 / 4_294_967_296.0) as f32
    }
}

/// The same for a place on a grid.
fn hash(x: i64, y: i64) -> f32 {
    let (x, y) = (x as u32, y as u32);
    let h = (x.wrapping_mul(374_761_393)).wrapping_add(y.wrapping_mul(668_265_263));
    let h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) as f64 / 4_294_967_296.0) as f32
}

/// Hills of about one high and deep, a grid's step across.
fn noise(x: f64, y: f64) -> f32 {
    let (i, j) = (x.floor(), y.floor());
    let ease = |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let (u, v) = (ease((x - i) as f32), ease((y - j) as f32));
    let (i, j) = (i as i64, j as i64);
    let above = lerp(hash(i, j), hash(i + 1, j), u);
    let below = lerp(hash(i, j + 1), hash(i + 1, j + 1), u);
    lerp(above, below, v) * 2.0 - 1.0
}

/// `noise` with `n` ever finer ones on it.
fn rough(mut x: f64, mut y: f64, n: usize) -> f32 {
    let (mut sum, mut share) = (0.0, 0.5);
    for _ in 0..n {
        sum += share * noise(x, y);
        x = x * 2.03 + 7.1;
        y = y * 2.03 + 3.7;
        share *= 0.5;
    }
    sum
}

/// Where the pond is, across and away, and how far it goes to either side of there.
fn pond(low: bool) -> [f32; 4] {
    if low {
        [-2.35, 3.1, 1.25, 1.0]
    } else {
        [-1.55, 3.05, 1.02, 0.98]
    }
}

/// From where to where there is water so far away.
fn shore(low: bool, z: f32) -> Option<(f32, f32)> {
    let [x, mid, wide, deep] = pond(low);
    let v = (z - mid) / deep;
    (v.abs() < 1.0).then(|| {
        let half = (1.0 - v * v).sqrt() * wide;
        let x = x + 0.16 * (v * 2.6 + 0.6).sin();
        let left = x - half * (1.0 + 0.10 * (v * 5.0).sin());
        (left, x + half * (1.0 + 0.08 * (v * 4.0 + 1.0).cos()))
    })
}

/// The land as it lies, in its own measure; `low` for the one under the stars.
#[derive(Clone, Copy)]
struct Ground {
    low: bool,
    /// How high the pond lies.
    pond: f32,
}

impl Ground {
    fn new(low: bool) -> Ground {
        let [x, z, ..] = pond(low);
        let pond = height(low, x, z);
        Ground { low, pond }
    }

    /// How high it is `x` across and `z` off: level round the pond.
    fn height(&self, x: f32, z: f32) -> f32 {
        let [mid, off, wide, deep] = pond(self.low);
        let far = ((x - mid) / wide).hypot((z - off) / deep);
        if far > 1.9 {
            return height(self.low, x, z);
        }
        lerp(height(self.low, x, z), self.pond, smooth(1.9, 1.12, far))
    }
}

/// The land before there was a pond.
fn height(low: bool, x: f32, z: f32) -> f32 {
    let (wide, deep) = (f64::from(x), f64::from(z));
    let far = smooth(5.6, 13.0, z);
    let hills = if far > 0.0 {
        let fold = noise(wide * 0.135 + 11.3, deep * 0.17 + 2.2).hypot(0.13);
        let ridge = (1.0 - fold + 0.13).powf(1.7);
        let lie = smooth(-1.0, 1.0, noise(wide * 0.09 + 5.0, deep * 0.3));
        let hills = 0.9 + 3.9 * ridge * (0.45 + 0.55 * lie);
        far * (hills + 0.7 * rough(wide * 0.5, deep * 0.6, 3)) * if low { 0.62 } else { 1.0 }
    } else {
        0.0
    };
    let near = 0.34 * rough(wide * 0.34 + 3.0, deep * 0.42, 2) * smooth(1.0, 2.6, z);
    hills + near * if low { 0.8 } else { 1.0 } + 0.05 * rough(wide * 1.1, deep * 1.2, 2)
}

/// One of the land's lines at one of its points: how far down it is and how far down the nearer
/// ones leave it to be seen, how steep the land is there across and away, and where that is in
/// its own measure.
#[derive(Clone, Copy)]
struct Spot {
    y: f32,
    under: f32,
    across: f32,
    away: f32,
    x: f32,
    /// Whether anything of the line is to be seen here or next to here.
    seen: bool,
    /// Whether there is water here.
    wet: bool,
}

/// The pond where one of the land's lines goes through it: how far down it is, and the points of
/// its own line there, across the page and in the land's measure, each with how far down the nearer
/// lines leave it to be seen.
struct Water {
    y: f32,
    spots: Vec<(f32, f32, f32)>,
}

struct Row {
    z: f32,
    /// From the farthest, nought, to the nearest, one.
    nth: f32,
    /// How much of a hill it is, how much of it shows at the most, and its highest point.
    hill: f32,
    most: f32,
    top: f32,
    spots: Vec<Spot>,
    water: Option<Water>,
}

/// A post of the fence, or a rail: its corners, how much of it shows, and how far off it is.
struct Rail {
    corners: [(f32, f32); 4],
    shown: f32,
    z: f32,
}

struct Land {
    xs: Vec<f32>,
    /// From the farthest to the nearest.
    rows: Vec<Row>,
    /// The rows from this one on are the meadow.
    meadow: usize,
    /// How far down the sky goes, at each of `xs`.
    sky: Vec<f32>,
    /// How far down the sky goes where it is hills alone that end it.
    crest: Vec<f32>,
    /// The posts and rails of the fence, the farthest first.
    fence: Vec<Rail>,
    size: f32,
    ground: Ground,
    /// Where level ground one off would be, and how large the land is there.
    level: f32,
    large: f32,
    /// Where the herd goes.
    range: Range,
}

impl Land {
    fn new(low: bool, w: f32, h: f32) -> Land {
        // How large it is goes by the window's height, and by its width in a narrow one, where
        // the land has to come nearer to reach the lower edge.
        let share = if low { 0.34 } else { 0.66 };
        let large = (h * share).min(w * if low { 0.27 } else { 0.52 });
        let nearest = 1.02 * large / (h * share);
        let level = h * if low { 0.785 } else { 0.5 };
        let middle = w * if low { 0.6 } else { 0.56 };
        let down = |z: f32, up: f32| level + (1.0 - up) * large / z;
        let ground = Ground::new(low);
        let (flat, hill) = if low { (26, 26) } else { (58, 46) };
        let hills = (0..hill).map(|i| {
            let t = (i as f32 / hill as f32).powf(0.92);
            lerp(15.0, 5.9, t)
        });
        let meadow = (0..=flat).map(|i| {
            let t = (i as f32 / flat as f32).powf(1.25);
            1.0 / lerp(1.0 / 5.9, 1.0 / nearest, t)
        });
        let zs: Vec<f32> = hills.chain(meadow).collect();
        // An odd number, so that every other one goes from the first to the last.
        let columns = ((w + 24.0) / STEP / 2.0).ceil() as usize * 2 + 1;
        let xs: Vec<f32> = (0..columns).map(|i| i as f32 * STEP - 8.0).collect();
        let last = (zs.len() - 1) as f32;
        let mut sky = vec![h + 9.0; columns];
        let mut crest = vec![h; columns];
        let mut rows: Vec<Row> = Vec::new();
        // How high the nearer lines reach is known from the nearest on.
        for (i, &z) in zs.iter().enumerate().rev() {
            let up: Vec<f32> = xs.iter().map(|x| (x - middle) * z / large).collect();
            let highs: Vec<f32> = up.iter().map(|&x| ground.height(x, z)).collect();
            let ys: Vec<f32> = highs.iter().map(|&high| down(z, high)).collect();
            let shows = |j: usize| ys[j] < sky[j];
            let wet = shore(low, z);
            let spots: Vec<Spot> = (0..columns)
                .map(|j| {
                    let seen = shows(j) || j > 0 && shows(j - 1) || j + 1 < columns && shows(j + 1);
                    let (before, after) = (j.saturating_sub(1), (j + 1).min(columns - 1));
                    let steep = |d: f32| ground.height(up[j], z + d);
                    Spot {
                        y: ys[j],
                        under: sky[j],
                        across: (highs[after] - highs[before]) / (up[after] - up[before]),
                        away: if seen {
                            (steep(0.12) - steep(-0.12)) / 0.24
                        } else {
                            0.0
                        },
                        x: up[j],
                        seen,
                        wet: wet.is_some_and(|(from, to)| up[j] > from && up[j] < to),
                    }
                })
                .collect();
            let water = wet.map(|(from, to)| {
                let at = |x: f32| middle + x * large / z;
                let (from, to) = (at(from), at(to));
                let count = ((to - from) / RIPPLE).ceil().max(1.0);
                let spots = (0..=count as usize).map(|i| lerp(from, to, i as f32 / count));
                let spots = spots.filter(|x| (-RIPPLE..w + RIPPLE).contains(x));
                Water {
                    y: down(z, ground.pond),
                    spots: spots
                        .map(|x| (x, (x - middle) * z / large, along(&sky, x)))
                        .collect(),
                }
            });
            for (sky, y) in sky.iter_mut().zip(&ys) {
                *sky = sky.min(*y);
            }
            if z > 5.6 {
                for (crest, y) in crest.iter_mut().zip(&ys) {
                    *crest = crest.min(*y);
                }
            }
            let hill = smooth(5.9, 9.0, z);
            // The nearest fade out, for the words at the foot to be read.
            let foot = smooth(h * 0.8, h, ys[columns / 2]);
            rows.push(Row {
                z,
                nth: i as f32 / last,
                hill,
                most: lerp(1.0, 0.1, foot) * lerp(1.0, 0.78, hill),
                top: ys.iter().copied().fold(f32::MAX, f32::min),
                spots,
                water,
            });
        }
        rows.reverse();
        let mut land = Land {
            xs,
            rows,
            meadow: hill,
            sky,
            crest,
            fence: Vec::new(),
            size: (large / 845.0).clamp(0.55, 1.1),
            ground,
            level,
            large,
            range: Range {
                low,
                w,
                middle,
                large,
                paddock: match low {
                    true => [0.15, 4.0, 3.0, 1.5],
                    false => [1.05, 5.0, 2.35, 1.5],
                },
                posts: Vec::new(),
            },
        };
        land.enclose();
        land
    }

    /// Where a point of the land is on the page, or one `up` over it.
    fn at(&self, x: f32, z: f32, up: f32) -> (f32, f32) {
        let unit = self.large / z;
        let y = self.level + (1.0 - self.ground.height(x, z) - up) * unit;
        (self.range.middle + x * unit, y)
    }

    /// How far down the hills begin at `x`.
    fn crest(&self, x: f32) -> f32 {
        along(&self.crest, x)
    }

    /// How far down one sees at the point `j` of the lines, past those from `nth` on.
    fn reach(&self, nth: usize, j: usize) -> f32 {
        match nth.checked_sub(1) {
            Some(farther) => self.rows[farther].spots[j].under,
            None => self.sky[j],
        }
    }

    /// How far down one sees at `x` past the lines nearer than `z`.
    fn under(&self, x: f32, z: f32) -> f32 {
        let at = ((x - self.xs[0]) / STEP).clamp(0.0, (self.xs.len() - 2) as f32);
        let (j, t) = (at as usize, at.fract());
        let nearer = self.rows.iter().take_while(|row| row.z >= z).count();
        lerp(self.reach(nearer, j), self.reach(nearer, j + 1), t)
    }

    /// Puts up the fence round the paddock, with its gate open.
    fn enclose(&mut self) {
        let [x, z, wide, deep] = self.range.paddock;
        let count: usize = if self.range.low { 64 } else { 58 };
        let gate = (count as f32 * 0.545).round() as usize;
        let mut posts: Vec<(f32, f32)> = (0..count)
            .map(|i| {
                let a = i as f32 / count as f32 * 2.0 * PI + 0.92;
                let bent = 1.0 + 0.1 * (2.0 * a + 1.0).sin() + 0.06 * (3.0 * a).sin();
                (x + a.cos() * wide * bent, z + a.sin() * deep * bent)
            })
            .collect();
        self.range.posts = posts.clone();
        let at = |x: f32, z: f32, up: f32| self.at(x, z, up);
        let rails = (0..count).map(|i| match i == gate {
            false => (i, (i + 1) % count),
            // The gate stands open, to its own post.
            true => (i, count),
        });
        posts.push((posts[gate].0 + 0.05, posts[gate].1 - 0.27));
        let near = |z: f32| smooth(6.6, 3.2, z);
        let mut fence = Vec::new();
        for (from, to) in rails {
            let (a, b) = (posts[from], posts[to]);
            let near = near((a.1 + b.1) / 2.0);
            let (half, z) = (lerp(0.8, 1.7, near) * self.size / 2.0, a.1.min(b.1));
            for up in [0.075, 0.145] {
                let (a, b) = (at(a.0, a.1, up), at(b.0, b.1, up));
                let corners = [
                    (a.0, a.1 - half),
                    (a.0, a.1 + half),
                    (b.0, b.1 - half),
                    (b.0, b.1 + half),
                ];
                let shown = lerp(0.42, 0.8, near);
                fence.push(Rail { corners, shown, z });
            }
        }
        for &(x, z) in &posts {
            let (foot, head) = (at(x, z, 0.0), at(x, z, 0.185));
            let end = (foot.1 + 1.0).min(self.under(foot.0, z));
            if end > head.1 {
                let near = near(z);
                let half = lerp(1.2, 2.9, near) * self.size / 2.0;
                let (left, right) = (foot.0 - half, foot.0 + half);
                let corners = [(left, head.1), (left, end), (right, head.1), (right, end)];
                let shown = lerp(0.6, 0.95, near);
                fence.push(Rail { corners, shown, z });
            }
        }
        fence.sort_by(|a, b| b.z.total_cmp(&a.z));
        self.fence = fence;
    }
}

/// What `line` is at `x`, by what it is at each of the points of the land's lines.
fn along(line: &[f32], x: f32) -> f32 {
    let at = ((x + 8.0) / STEP).clamp(0.0, (line.len() - 2) as f32);
    let (j, t) = (at as usize, at.fract());
    lerp(line[j], line[j + 1], t)
}

/// A star that leaves a trail: how far it is from the middle of the sky and where round it, how
/// bright and thick, and which of its colours it has.
#[derive(Clone, Copy)]
struct Trail {
    far: f32,
    angle: f32,
    bright: f32,
    thick: f32,
    tint: usize,
    phase: f32,
}

/// What never moves, for one size of the page.
struct Model {
    scene: Scene,
    w: f32,
    h: f32,
    land: Land,
    /// The middle the stars go round, and how far off the farthest corner is.
    pole: (f32, f32),
    far: f32,
    trails: Vec<Trail>,
    /// The stars there still are early and late in the day: where, how large, when they twinkle
    /// and how bright.
    dots: Vec<[f32; 5]>,
}

impl Model {
    fn new(scene: Scene, w: f32, h: f32) -> Model {
        let pole = (w * 0.625, h * 0.47);
        let far = (pole.0.max(w - pole.0)).hypot(pole.1.max(h - pole.1)) + 20.0;
        let (mut trails, mut dots) = (Vec::new(), Vec::new());
        match scene {
            Scene::Field => {
                let mut chance = Chance(9);
                let mut r = || chance.next();
                dots.extend((0..190).map(|_| {
                    [
                        r() * w,
                        r().powf(1.3) * h * 0.5,
                        0.35 + r() * 0.75,
                        r() * 6.3,
                        r(),
                    ]
                }));
            }
            Scene::Stars => {
                let mut chance = Chance(27);
                let mut r = || chance.next();
                let mut at = h * 0.016;
                while at < far {
                    let more = [0.07, 0.22, 0.42, 0.7]
                        .iter()
                        .filter(|k| at > h * **k)
                        .count();
                    for _ in 0..=more {
                        trails.push(Trail {
                            far: at + r() * 2.5,
                            angle: r() * 2.0 * PI,
                            bright: r().powf(2.3),
                            thick: 0.55 + r().powi(3) * 1.3,
                            tint: ((r() * 3.0) as usize).min(2),
                            phase: r() * 6.3,
                        });
                    }
                    at += lerp(4.6, 8.4, smooth(0.0, h * 0.7, at)) * (0.7 + 0.6 * r());
                }
            }
        }
        Model {
            scene,
            w,
            h,
            land: Land::new(scene == Scene::Stars, w, h),
            pole,
            far,
            trails,
            dots,
        }
    }

    /// Where on the page a star is.
    fn at(&self, far: f32, angle: f32) -> (f32, f32) {
        let (sin, cos) = angle.sin_cos();
        (self.pole.0 + cos * far, self.pole.1 + sin * far)
    }

    /// How far down the sky goes at `x`.
    fn sky(&self, x: f32) -> f32 {
        along(&self.land.sky, x)
    }

    /// How much of a line at `(x, y)` shows, for the words above on the left to be read.
    fn clear(&self, (x, y): (f32, f32)) -> f32 {
        let (w, h) = (self.w, self.h);
        1.0 - 0.6 * smooth(w * 0.33, w * 0.12, x) * smooth(h * 0.26, h * 0.1, y)
    }

    /// Where the star of the run `id` is as the picture comes: always the same for it, over the
    /// hills, off the words, and off the stars that are there already.
    fn place(&self, id: &str, taken: &[Star]) -> (f32, f32) {
        let seed = id.bytes().fold(0x811C_9DC5, |hash: u32, byte| {
            (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
        });
        let mut chance = Chance(seed);
        let (w, h) = (self.w, self.h);
        let across = h.min(w * 0.8);
        let mut last = (across * 0.3, -PI / 2.0);
        for tried in 0..400 {
            let far = across * lerp(0.09, 0.62, chance.next());
            let angle = chance.next() * 2.0 * PI;
            let (x, y) = self.at(far, angle);
            let words = x < w * 0.32 && y < h * 0.22 || x > w * 0.84 && y < h * 0.07;
            let inside = x > 24.0 && x < w - 24.0 && y > 24.0 && y < self.sky(x) - 18.0;
            if words || !inside {
                continue;
            }
            last = (far, angle);
            // With many there may be no room for them to stand so well apart.
            let apart = across * if tried < 200 { 0.026 } else { 0.012 };
            let clear = |star: &Star| {
                let (a, b) = self.at(star.far, star.angle);
                (star.far - far).abs() > apart && (a - x).hypot(b - y) > across * 0.07
            };
            if taken.iter().all(clear) {
                break;
            }
        }
        last
    }
}

/// The bright star of a run.
#[derive(Clone)]
struct Star {
    id: String,
    far: f32,
    angle: f32,
    /// When it was read, if that was after the picture had come: it grows from then on.
    since: Option<f64>,
    /// How long the run worked, from nought to one, and the colour of its kind.
    long: f32,
    color: Hsla,
}

/// The picture while the page shows it. Its times are the page's seconds.
pub struct Picture {
    scene: Scene,
    began: f64,
    left: Option<f64>,
    model: Option<Rc<Model>>,
    stars: Vec<Star>,
    herd: Herd,
    /// How long the trails are: from, to and since when.
    trail: Option<(f32, f32, f64)>,
}

/// The colours it is made of, the theme's.
#[derive(Clone, Copy)]
pub struct Shades {
    pub light: bool,
    pub ground: Hsla,
    pub text: Hsla,
    pub bright: Hsla,
    pub accent: Hsla,
}

/// What it is painted by.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    /// Seconds since it came, how much of its coming is done, and the hour of the day.
    pub t: f64,
    pub open: f32,
    pub hour: f32,
    /// Whether nothing in it moves: held at a moment, it still shows it as it goes on.
    pub still: bool,
}

/// The picture at a moment, ready to paint.
pub struct Painting {
    model: Rc<Model>,
    /// The stars, and how much of each has come.
    stars: Vec<(Star, f32)>,
    /// The horses, the farthest first.
    herd: Vec<Mare>,
    trail: f32,
    moment: Moment,
    shades: Shades,
}

impl Picture {
    pub fn new(scene: Scene, now: f64) -> Picture {
        Picture {
            scene,
            began: now,
            left: None,
            model: None,
            stars: Vec::new(),
            herd: Herd::default(),
            trail: None,
        }
    }

    pub fn scene(&self) -> Scene {
        self.scene
    }

    #[cfg(test)]
    pub fn began(&self) -> f64 {
        self.began
    }

    /// There is an agent: it goes.
    pub fn leave(&mut self, now: f64) {
        self.left = self.left.or(Some(now));
    }

    /// How much of it is there still; none once it has gone.
    pub fn there(&self, now: f64) -> Option<f32> {
        let gone = self.left.map_or(0.0, |left| (now - left) / LEAVING);
        (gone < 1.0).then(|| 1.0 - smooth(0.0, 1.0, gone as f32))
    }

    pub fn leaving(&self) -> bool {
        self.left.is_some()
    }

    /// The moment it is at `now`, at `hour` of the day; `at` seconds into it whatever the time is.
    pub fn moment(&self, now: f64, hour: f64, still: bool, at: Option<f64>) -> Moment {
        let t = at.unwrap_or(if still {
            STILL
        } else {
            (now - self.began).max(0.0)
        });
        let open = if still && at.is_none() {
            1.0
        } else {
            (t / self.scene.long()).min(1.0)
        };
        Moment {
            t,
            open: open as f32,
            hour: hour as f32,
            still: still && at.is_none(),
        }
    }

    /// Takes in what is known `now` of the last day, for a page `w` by `h`. What was read later
    /// than the picture came grows, unless `still`; `color` is that of a kind of agent.
    pub fn tell(
        &mut self,
        quiet: &Quiet,
        (w, h): (f32, f32),
        color: impl Fn(Option<&str>) -> Hsla,
        now: f64,
        still: bool,
    ) {
        let fits = |model: &Rc<Model>| (model.w, model.h) == (w, h);
        let fresh = !self.model.as_ref().is_some_and(fits);
        if fresh {
            self.model = Some(Rc::new(Model::new(self.scene, w, h)));
        }
        // Before any of them is to be seen, it is as if all had been known from the first.
        let hidden = now - self.began < self.scene.long() * f64::from(HERD.0);
        let herd = quiet.herd().into_iter();
        let herd = herd.map(|run| match run {
            Some(run) => (Some(run.id.clone()), Some(color(run.kind.as_deref()))),
            None => (None, None),
        });
        self.herd.tell(herd.collect(), now, still || hidden);
        let (Some(model), Scene::Stars) = (&self.model, self.scene) else {
            return;
        };
        let late = !still && now - self.began > 0.1;
        let to = trail(quiet.ago);
        self.trail = Some(match self.trail {
            // The time that goes by is no more than a hair's breadth; what else is new is read.
            Some((from, last, since)) if (to - last).abs() < 0.02 => (from, to, since),
            Some(_) if late => (self.trail(now), to, now),
            _ => (to, to, now),
        });
        // Those that are there keep their places, unless the page has another size.
        let had = std::mem::take(&mut self.stars);
        let mut stars: Vec<Star> = Vec::new();
        let old = |id: &str| had.iter().find(|star| star.id == id);
        let kept = quiet.stars.iter().filter_map(|run| old(&run.id));
        let kept: Vec<Star> = kept.filter(|_| !fresh).cloned().collect();
        for run in &quiet.stars {
            let last = old(&run.id);
            let (far, angle) = match last {
                Some(star) if !fresh => (star.far, star.angle),
                _ => {
                    let taken: Vec<Star> = kept.iter().chain(&stars).cloned().collect();
                    model.place(&run.id, &taken)
                }
            };
            stars.push(Star {
                id: run.id.clone(),
                far,
                angle,
                since: last.map_or(late.then_some(now), |star| star.since),
                long: ((run.long / BRIGHTEST).min(1.0) as f32).sqrt(),
                color: color(run.kind.as_deref()),
            });
        }
        self.stars = stars;
    }

    /// How long the trails are `now`.
    fn trail(&self, now: f64) -> f32 {
        self.trail.map_or(DOT, |(from, to, since)| {
            lerp(from, to, out(((now - since) / LATE) as f32))
        })
    }

    pub fn painting(&self, moment: Moment, shades: Shades, now: f64) -> Option<Painting> {
        let grown = |star: &Star| {
            let since = star.since.map_or(1.0, |since| (now - since) / LATE);
            out((since as f32).min(moment.open))
        };
        let stars = self.stars.iter().map(|star| (star.clone(), grown(star)));
        let model = self.model.clone()?;
        Some(Painting {
            herd: self.herd.at(&model, moment.t, moment.still, now),
            model,
            stars: stars.collect(),
            trail: self.trail(now),
            moment,
            shades,
        })
    }
}

fn rgb(r: u8, g: u8, b: u8) -> Hsla {
    let part = |part: u8| f32::from(part) / 255.0;
    Rgba {
        r: part(r),
        g: part(g),
        b: part(b),
        a: 1.0,
    }
    .into()
}

impl Shades {
    /// The colour of the lines.
    fn ink(&self) -> Hsla {
        mix(self.text, self.accent, 0.1)
    }

    /// The same by day, in the light of the sun at `hour`, and how low that is.
    fn daylight(&self, hour: f32) -> (Hsla, f32) {
        let low = (1.0 - (hour - 6.7).abs() / 1.6).max(1.0 - (hour - 17.8).abs() / 1.6);
        let low = low.max(0.0);
        let glow = smooth(0.0, 0.9, low);
        let ink = if self.light {
            mix(self.ink(), rgb(150, 84, 40), glow * 0.6)
        } else {
            let night = mix(self.text, rgb(178, 202, 223), 0.5);
            let noon = mix(self.text, rgb(238, 250, 227), 0.5);
            mix(mix(night, noon, day(hour)), rgb(240, 176, 122), glow)
        };
        (ink, low)
    }

    /// The land where no line is.
    fn land(&self) -> Hsla {
        if self.light {
            mix(self.ground, self.ink(), 0.025)
        } else {
            mix(self.ground, gpui::black(), 0.2)
        }
    }

    /// A star's colour, `color` as the sidebar has it.
    fn star(&self, color: Hsla) -> Hsla {
        if self.light {
            mix(color, self.bright, 0.35)
        } else {
            color
        }
    }

    /// The light on a star of `color`.
    fn lit(&self, color: Hsla) -> Hsla {
        let to = if self.light {
            self.bright
        } else {
            gpui::white()
        };
        mix(color, to, 0.7)
    }
}

/// How much of the day's light there is at `hour`.
fn day(hour: f32) -> f32 {
    smooth(5.6, 8.0, hour) * (1.0 - smooth(17.0, 19.4, hour))
}

/// What is painted of one colour, as triangles, where they lie in the window.
type Shape = Vec<PathVertex<Pixels>>;

/// Puts the page's unscaled places in the window.
#[derive(Clone, Copy)]
struct Pen {
    origin: Point<Pixels>,
    s: f32,
}

impl Pen {
    fn at(&self, (x, y): (f32, f32)) -> Point<Pixels> {
        self.origin + point(px(x * self.s), px(y * self.s))
    }

    fn bounds(&self, (x, y, w, h): (f32, f32, f32, f32)) -> Bounds<Pixels> {
        Bounds::new(self.at((x, y)), size(px(w * self.s), px(h * self.s)))
    }

    fn triangle(&self, to: &mut Shape, corners: [(f32, f32); 3]) {
        to.extend(corners.map(|corner| PathVertex {
            xy_position: self.at(corner),
            // Not at the edge of a curve: filled evenly.
            st_position: point(0.0, 1.0),
            content_mask: Default::default(),
        }));
    }

    /// From one side, two corners, to the other.
    fn side(&self, to: &mut Shape, [a, b, c, d]: [(f32, f32); 4]) {
        self.triangle(to, [a, b, c]);
        self.triangle(to, [b, c, d]);
    }

    fn disc(&self, to: &mut Shape, (x, y): (f32, f32), radius: f32) {
        let sides = (8.0 + radius * self.s * 1.5).min(40.0) as usize;
        let edge = |i: usize| {
            let (sin, cos) = (i as f32 / sides as f32 * 2.0 * PI).sin_cos();
            (x + cos * radius, y + sin * radius)
        };
        for i in 0..sides {
            self.triangle(to, [(x, y), edge(i), edge(i + 1)]);
        }
    }

    /// Paints `shape`, which lies in `within`: what a colour that changes goes across.
    fn paint(
        &self,
        shape: Shape,
        within: (f32, f32, f32, f32),
        color: impl Into<Background>,
        window: &mut Window,
    ) {
        if shape.is_empty() {
            return;
        }
        let mut path = Path::new(self.origin);
        path.vertices = shape;
        path.bounds = self.bounds(within);
        window.paint_path(path, color);
    }

    fn round(&self, (x, y): (f32, f32), radius: f32, color: Hsla, window: &mut Window) {
        let bounds = self.bounds((x - radius, y - radius, 2.0 * radius, 2.0 * radius));
        window.paint_quad(fill(bounds, color).corner_radii(px(radius * self.s)));
    }
}

/// From one colour at the left, or above, to another.
fn fade(angle: f32, from: Hsla, to: Hsla) -> Background {
    linear_gradient(
        angle,
        linear_color_stop(from, 0.0),
        linear_color_stop(to, 1.0),
    )
}

/// The arcs that are painted together: those of one colour that show about as much.
type Arcs = BTreeMap<(usize, u8), Shape>;

/// Ground of one colour: which of the land's lines it lies between, and where its highest is.
struct Patch {
    rows: (usize, usize),
    top: f32,
    color: Background,
}

/// How many steps there are from nothing to all of a colour.
const LEVELS: f32 = 40.0;

/// An arc from the angle `from`, `long`: how far from the middle, how thick, its colour, how much
/// of it shows at its end, where the star is, and how far off it may be drawn.
struct Arc {
    far: f32,
    from: f32,
    long: f32,
    thick: f32,
    tint: usize,
    shown: f32,
    off: f32,
}

impl Painting {
    /// Paints it on the page at `origin`, `s` times as large as it is drawn.
    pub fn paint(&self, origin: Point<Pixels>, s: f32, window: &mut Window) {
        let pen = Pen { origin, s };
        let open = self.moment.open;
        // The round ones first, then all paths, as one layer: this one lies under all of them.
        match self.model.scene {
            Scene::Field => {
                let (ink, low) = self.shades.daylight(self.moment.hour);
                self.dome(pen, low, window);
                let sun = self.sun(pen, ink, low, window);
                self.layer(pen, window);
                self.halo(pen, ink, sun, window);
                self.rays(pen, ink, sun, window);
                self.clouds(pen, ink, window);
                self.birds(pen, ink, window);
                self.meteor(pen, ink, self.moment.t, window);
                self.land(pen, ink, sun, (open, 1.0), window);
            }
            Scene::Stars => {
                let ink = self.shades.ink();
                self.layer(pen, window);
                let page = pen.bounds(self.whole());
                window.paint_layer(page, |window| self.aurora(pen, window));
                self.stars(pen, ink, window);
                self.meteor(pen, ink, self.moment.t + 3.0, window);
                let open = smooth(0.0, 0.75, open);
                self.land(pen, ink, self.model.pole, (open, 0.85), window);
                self.fireflies(pen, window);
            }
        }
    }

    fn whole(&self) -> (f32, f32, f32, f32) {
        (0.0, 0.0, self.model.w, self.model.h)
    }

    /// Nothing to be seen, as large as the page.
    fn layer(&self, pen: Pen, window: &mut Window) {
        let mut shape = Shape::new();
        pen.triangle(&mut shape, [(0.0, 0.0); 3]);
        pen.paint(shape, self.whole(), gpui::transparent_black(), window);
    }

    /// The sun, and two thin rings far round it; where it is.
    fn sun(&self, pen: Pen, ink: Hsla, low: f32, window: &mut Window) -> (f32, f32) {
        let Model { w, h, .. } = *self.model;
        let Moment { t, open, hour, .. } = self.moment;
        let light = self.shades.light;
        let day = day(hour);
        let went = ((hour - SUNRISE as f32) / (SUNSET - SUNRISE) as f32).clamp(0.0, 1.0);
        let x = lerp(w * 0.3, w * 0.93, went);
        let y = h * (0.56 - 0.355 * (PI * went).sin().max(0.0).powf(0.8));
        let radius = h * SUN;
        // A little light over the horizon.
        let glow = if light {
            0.05 + 0.07 * low
        } else {
            0.05 + 0.085 * low + 0.03 * day
        };
        let band = pen.bounds((0.0, h * 0.12, w, h * 0.4));
        let glow = ink.opacity(glow * out(open * 1.9));
        window.paint_quad(fill(band, fade(180.0, ink.opacity(0.0), glow)));
        let dark = (1.0 - day) * (1.0 - 0.6 * low);
        for &[x0, y0, radius0, phase, bright] in &self.model.dots {
            if dark <= 0.02 || (x0 - x).hypot(y0 - y) < radius * 2.4 {
                continue;
            }
            let twinkle = 0.55 + 0.45 * (wave(t, 1.5) + phase).sin();
            let shown = dark * open * (0.16 + 0.42 * bright * bright) * twinkle;
            let shown = shown * if light { 0.7 } else { 1.0 };
            pen.round((x0, y0), radius0, self.shades.ink().opacity(shown), window);
        }
        for (far, shown) in [(3.1, 0.17), (3.18, 0.07)] {
            let far = radius * far + 0.4;
            let shown = shown * open * if light { 1.6 } else { 1.0 };
            window.paint_quad(quad(
                pen.bounds((x - far, y - far, 2.0 * far, 2.0 * far)),
                px(far * pen.s),
                gpui::transparent_black(),
                px(0.8 * pen.s),
                ink.opacity(shown),
                BorderStyle::Solid,
            ));
        }
        let color = if light {
            mix(rgb(226, 176, 104), rgb(214, 122, 66), low)
        } else {
            ink
        };
        let color = mix(self.shades.ground, color, if light { 0.9 } else { 0.93 });
        pen.round((x, y), radius, color.opacity(open), window);
        (x, y)
    }

    /// The light close round the sun: rings that show less and less, each up to the next, for so
    /// faint a colour painted over itself would become another.
    fn halo(&self, pen: Pen, ink: Hsla, (x, y): (f32, f32), window: &mut Window) {
        const SIDES: usize = 72;
        let radius = self.model.h * SUN;
        let each = if self.shades.light { 0.008_f32 } else { 0.012 };
        let mut from = radius;
        for i in 0..10 {
            let to = radius * (1.05 + i as f32 * 0.085);
            let mut shape = Shape::new();
            let edge = |i: usize| {
                let (sin, cos) = (i as f32 / SIDES as f32 * 2.0 * PI).sin_cos();
                [from, to].map(|far| (x + cos * far, y + sin * far))
            };
            for i in 0..SIDES {
                let ([a, b], [c, d]) = (edge(i), edge(i + 1));
                pen.side(&mut shape, [a, b, c, d]);
            }
            let shown = self.moment.open * (1.0 - (1.0 - each).powi(10 - i));
            pen.paint(shape, self.whole(), ink.opacity(shown), window);
            from = to;
        }
    }

    /// Clouds of thin lines, that go from the left to the right, past the sun.
    fn clouds(&self, pen: Pen, ink: Hsla, window: &mut Window) {
        let Model { w, h, .. } = *self.model;
        let Moment { t, open, .. } = self.moment;
        for (nth, high) in [0.235, 0.335, 0.165, 0.4].into_iter().enumerate() {
            let i = nth as i64;
            let long = w * lerp(0.2, 0.34, hash(i, 31));
            let span = f64::from(w + long * 2.0);
            let went = f64::from(lerp(9.0, 17.0, hash(i, 33))) * t;
            let went = (f64::from(hash(i, 32)) * span + went).rem_euclid(span) as f32 - long;
            let lines = 6 + nth % 3;
            for j in 0..lines {
                let v = (j as f32 + 0.5) / lines as f32 * 2.0 - 1.0;
                let cut = 0.5 - 0.46 * (1.0 - v * v).sqrt() + 0.1 * hash(i, j as i64 + 50);
                let (from, to) = (went + long * cut, went + long * (1.0 - cut * 0.8));
                if to - from < 20.0 || to < 0.0 || from > w {
                    continue;
                }
                // It shows most a little before its middle, and less under the words.
                let most = lerp(from, to, 0.45);
                let shown = if self.shades.light { 0.4 } else { 0.34 };
                let y = h * (high + v * 0.021);
                let shown = shown * open * (1.0 - 0.45 * v.abs()) * self.model.clear((most, y));
                let at = |u: f32| {
                    let x = lerp(from, to, u);
                    let sway = 1.6 * (x * 0.013 + j as f32 * 1.3 + wave(t, 0.25)).sin();
                    let half = (1.5 * (PI * u).sin() + 0.2) / 2.0;
                    [(x, y + sway - half), (x, y + sway + half)]
                };
                for (a, b, steps) in [(0.0, 0.45, 12), (0.45, 1.0, 16)] {
                    let mut shape = Shape::new();
                    let edge = |k: usize| at(lerp(a, b, k as f32 / steps as f32));
                    for k in 0..steps {
                        let ([a, b], [c, d]) = (edge(k), edge(k + 1));
                        pen.side(&mut shape, [a, b, c, d]);
                    }
                    let ends = (ink.opacity(0.0), ink.opacity(shown));
                    let ends = if a == 0.0 { ends } else { (ends.1, ends.0) };
                    let (left, right) = (lerp(from, to, a), lerp(from, to, b));
                    let within = (left, y - 4.0, right - left, 8.0);
                    pen.paint(shape, within, fade(90.0, ends.0, ends.1), window);
                }
            }
        }
    }

    /// Now and then a star falls.
    fn meteor(&self, pen: Pen, ink: Hsla, t: f64, window: &mut Window) {
        const EVERY: f64 = 7.5;
        let Model { scene, w, h, .. } = *self.model;
        let Moment {
            open, hour, still, ..
        } = self.moment;
        let (_, low) = self.shades.daylight(hour);
        let dark = scene == Scene::Stars || (1.0 - day(hour)) * (1.0 - 0.6 * low) > 0.6;
        let k = (t / EVERY).floor();
        let nth = k as i64;
        let u = ((t - k * EVERY - f64::from(hash(nth, 5)) * 4.0) / 1.05) as f32;
        if !dark || still || open < 1.0 || !(0.0..=1.0).contains(&u) {
            return;
        }
        let from = (
            w * lerp(0.38, 0.86, hash(nth, 1)),
            h * lerp(0.05, 0.24, hash(nth, 2)),
        );
        let (sin, cos) = lerp(0.32, 0.62, hash(nth, 3)).sin_cos();
        let way = if hash(nth, 4) < 0.5 { -1.0 } else { 1.0 };
        let head = out(u) * w * 0.24;
        let tail = (head - w * 0.1 * (PI * u).sin() - 8.0).max(0.0);
        let at = |along: f32| (from.0 + cos * way * along, from.1 + sin * along);
        let (a, b) = (at(tail), at(head));
        let (dx, dy) = (-sin * 0.85, cos * way * 0.85);
        let shown = (PI * (u * 1.05).min(1.0)).sin();
        let mut shape = Shape::new();
        let sides = |(x, y): (f32, f32)| [(x + dx, y + dy), (x - dx, y - dy)];
        let ([a0, a1], [b0, b1]) = (sides(a), sides(b));
        pen.side(&mut shape, [a0, a1, b0, b1]);
        let (left, right) = (a.0.min(b.0) - 1.0, a.0.max(b.0) + 1.0);
        let within = (left, a.1 - 2.0, right - left, b.1 - a.1 + 4.0);
        let (none, all) = (ink.opacity(0.0), ink.opacity(shown));
        let along = if way > 0.0 {
            fade(90.0, none, all)
        } else {
            fade(90.0, all, none)
        };
        pen.paint(shape, within, along, window);
        let mut shape = Shape::new();
        pen.disc(&mut shape, b, 1.5);
        pen.paint(shape, (b.0 - 2.0, b.1 - 2.0, 4.0, 4.0), all, window);
    }

    /// The land from the farthest line to the nearest, lit from the `sun`: how much of it has come,
    /// and how strong its lines are. What stands on it is painted when all behind it is.
    fn land(
        &self,
        pen: Pen,
        ink: Hsla,
        sun: (f32, f32),
        (open, strong): (f32, f32),
        window: &mut Window,
    ) {
        let land = &self.model.land;
        let shows: Vec<f32> = (land.rows.iter())
            .map(|row| out(open * 1.9 - (1.0 - row.nth) * 0.9))
            .collect();
        let grounds = self.grounds(ink, &shows);
        // By night they are fainter, as the land is.
        let herd = smooth(HERD.0, HERD.1, open) * if strong < 1.0 { 0.8 } else { 1.0 };
        let (mut row, mut rail) = (0, 0);
        for mare in self.herd.iter().map(Some).chain([None]) {
            // All that is farther off than it; past the last of them, all there is.
            let to = mare.map_or(land.rows.len(), |mare| {
                land.rows.partition_point(|row| row.z > mare.z)
            });
            let rails = mare.map_or(land.fence.len(), |mare| {
                land.fence.partition_point(|rail| rail.z >= mare.z)
            });
            for ground in &grounds {
                self.ground(pen, ground, (row, to), window);
            }
            for (row, &shown) in land.rows.iter().zip(&shows).take(to).skip(row) {
                self.engrave(pen, ink, sun.0, (row, shown * strong), window);
                self.water(pen, ink, sun.0, (row, shown), window);
            }
            self.fence(pen, ink, (rail, rails), open * strong, window);
            if let Some(mare) = mare {
                self.horse(pen, mare, ink, (sun, herd), window);
            }
            (row, rail) = (to, rails);
        }
    }

    /// The ground, a few lines at a time down to the next nearer ones, with a little mist at the
    /// foot of the hills; the meadow goes in one piece once all of it is there. `shows` is how
    /// much of each line has come.
    fn grounds(&self, ink: Hsla, shows: &[f32]) -> Vec<Patch> {
        const TOGETHER: usize = 4;
        let Model { h, ref land, .. } = *self.model;
        let ground = self.shades.land();
        let least = if self.shades.light { 0.015 } else { 0.02 };
        // While they come, what is behind a line shows through all that are farther off as well.
        let covers = shows.iter().scan(1.0, |through, shown| {
            *through *= 1.0 - shown;
            Some(1.0 - *through)
        });
        let covers: Vec<f32> = covers.collect();
        let (mut patches, mut next) = (Vec::new(), 0);
        while next < land.rows.len() {
            let (first, shown) = (next, covers[next]);
            next = match first < land.meadow {
                true => (first + TOGETHER).min(land.meadow),
                false if shown > 0.995 => land.rows.len(),
                false => (first + TOGETHER).min(land.rows.len()),
            };
            if shown <= 0.0 {
                continue;
            }
            let rows = &land.rows[first..next];
            let top = rows.iter().map(|row| row.top).fold(h, f32::min);
            let tall = h + 9.0 - top;
            let color = mix(ground, ink, least + 0.05 * rows[0].hill).opacity(shown);
            let color = match first < land.meadow {
                true => linear_gradient(
                    180.0,
                    linear_color_stop(color, 0.0),
                    linear_color_stop(ground.opacity(shown), h * 0.14 / tall),
                ),
                false => color.into(),
            };
            patches.push(Patch {
                rows: (first, next),
                top,
                color,
            });
        }
        patches
    }

    /// The part of `patch` that lies between two of the lines.
    fn ground(&self, pen: Pen, patch: &Patch, (from, to): (usize, usize), window: &mut Window) {
        let Model { w, h, ref land, .. } = *self.model;
        let (from, to) = (from.max(patch.rows.0), to.min(patch.rows.1));
        if from >= to {
            return;
        }
        let mut shape = Shape::new();
        for (j, x) in land.xs.windows(2).enumerate() {
            let (a, b) = (land.reach(from, j), land.reach(to, j));
            let (c, d) = (land.reach(from, j + 1), land.reach(to, j + 1));
            if a < b || c < d {
                pen.side(&mut shape, [(x[0], a), (x[0], b), (x[1], c), (x[1], d)]);
            }
        }
        let within = (-8.0, patch.top, w + 24.0, h + 9.0 - patch.top);
        pen.paint(shape, within, patch.color, window);
    }

    /// The line `row`, `shown` so much: it shows most under the `sun`, and is colder away from it.
    fn engrave(
        &self,
        pen: Pen,
        ink: Hsla,
        sun: f32,
        (row, shown): (&Row, f32),
        window: &mut Window,
    ) {
        if shown <= 0.0 {
            return;
        }
        let Model { h, ref land, .. } = *self.model;
        let columns = land.xs.len();
        let light = self.shades.light;
        let under = ((sun + 8.0) / STEP / 2.0).round() as usize * 2;
        let under = under.clamp(2, columns - 3);
        let cold = match light {
            true => rgb(70, 110, 140),
            false => rgb(104, 150, 178),
        };
        let shown = shown * row.most * if light { 0.56 } else { 0.6 };
        let edge = shown * (0.24 + 0.14 * row.hill) * 1.25;
        let [before, after] = self.line(pen, row, sun, under);
        let (first, middle, last) = (land.xs[0], land.xs[under], land.xs[columns - 1]);
        let (edge, shown) = (mix(ink, cold, 0.62).opacity(edge), ink.opacity(shown));
        let within = |from: f32, to: f32| (from, 0.0, to - from, h + 9.0);
        let color = fade(90.0, edge, shown);
        pen.paint(before, within(first, middle), color, window);
        let color = fade(90.0, shown, edge);
        pen.paint(after, within(middle, last), color, window);
    }

    /// The pond's line where the land's line `row` goes through it: level, broken by ripples, and
    /// brightest under the `sun`.
    fn water(&self, pen: Pen, ink: Hsla, sun: f32, (row, shown): (&Row, f32), window: &mut Window) {
        let Model { w, h, ref land, .. } = *self.model;
        let Some(water) = row.water.as_ref().filter(|_| shown > 0.0) else {
            return;
        };
        let (Some(first), Some(last)) = (water.spots.first(), water.spots.last()) else {
            return;
        };
        let (light, t, z) = (self.shades.light, self.moment.t, f64::from(row.z));
        let foot = (water.y - land.level) / (h - land.level);
        let shown = shown * lerp(1.0, 0.25, smooth(0.66, 1.0, foot));
        let spot = |&(x, wide, under): &(f32, f32, f32)| {
            let ends = smooth(first.0, first.0 + 26.0, x) * smooth(last.0, last.0 - 26.0, x);
            let glare = (-((x - sun) / (w * 0.075)).powi(2)).exp();
            let broken = noise(f64::from(wide) * 4.2 + z * 9.0, t * 0.75 - z * 2.6);
            let swell = (wide * 7.0 + wave(t, 1.4) + row.z * 5.0).sin();
            let thin = 0.45 + 0.5 * ends * smooth(-0.2, 0.6, broken);
            let bright = ends * glare * 3.4 * smooth(-0.25, 0.45, broken);
            let y = water.y + 1.1 * swell;
            [thin, bright].map(|thick| {
                let half = thick / 2.0;
                [(x, (y - half).min(under)), (x, (y + half).min(under))]
            })
        };
        let mut shapes = [Shape::new(), Shape::new()];
        let mut before = spot(first);
        for next in &water.spots[1..] {
            let next = spot(next);
            for (nth, shape) in shapes.iter_mut().enumerate() {
                let ([a, b], [c, d]) = (before[nth], next[nth]);
                if b.1 - a.1 > 0.05 || d.1 - c.1 > 0.05 {
                    pen.side(shape, [a, b, c, d]);
                }
            }
            before = next;
        }
        let (tint, most) = match light {
            true => (rgb(60, 130, 156), 0.6),
            false => (rgb(140, 204, 226), 0.62),
        };
        let glint = mix(ink, gpui::white(), if light { 0.0 } else { 0.25 });
        let within = (first.0, water.y - 6.0, (last.0 - first.0).max(1.0), 12.0);
        let [thin, bright] = shapes;
        let color = mix(ink, tint, 0.6).opacity(shown * most);
        pen.paint(thin, within, color, window);
        pen.paint(bright, within, glint.opacity(shown * 0.9), window);
    }

    /// The posts and rails between two of them, the farthest first.
    fn fence(
        &self,
        pen: Pen,
        ink: Hsla,
        (from, to): (usize, usize),
        shown: f32,
        window: &mut Window,
    ) {
        let mut fence: BTreeMap<u8, Shape> = BTreeMap::new();
        for rail in &self.model.land.fence[from..to] {
            let level = (rail.shown * shown * LEVELS).round() as u8;
            pen.side(fence.entry(level).or_default(), rail.corners);
        }
        for (level, shape) in fence {
            let color = ink.opacity(f32::from(level) / LEVELS);
            pen.paint(shape, self.whole(), color, window);
        }
    }

    /// The line `row` left of the sun, at the point `under`, and right of it: thicker where the
    /// land leans to the sun, and moved by gusts of wind that go over it and by horses that run
    /// through it.
    fn line(&self, pen: Pen, row: &Row, sun: f32, under: usize) -> [Shape; 2] {
        let Model { w, ref land, .. } = *self.model;
        let t = self.moment.t;
        let lean = lerp(1.5, 0.62, row.hill);
        let (sways, blows) = (wave(t, 1.05), 1.0 - row.hill * 0.75);
        let deep = f64::from(row.z);
        let runs = |mare: &&Mare| mare.gait > 0.3 && !mare.ridge && (mare.z - row.z).abs() < WAKE;
        let runs: Vec<&Mare> = self.herd.iter().filter(runs).collect();
        // How far down its middle is, and half of how thick it is.
        let at = |j: usize| {
            let (spot, x) = (&row.spots[j], land.xs[j]);
            // The line ends at the water.
            if spot.wet {
                return (spot.y, 0.0);
            }
            let wide = f64::from(spot.x);
            let to_sun = ((sun - x) / (w * 0.12)).clamp(-1.0, 1.0);
            let face = (0.4 + spot.across * to_sun * lean + spot.away * 0.3).clamp(0.0, 1.0);
            let bend = 2.2 * noise(wide * 0.35 - t * 0.1, deep * 0.5);
            let gust = 0.5 + 0.5 * (spot.x * 1.25 - sways + row.z * 1.1 + bend).sin();
            let gust = gust.powi(4) * blows;
            let shake = match gust > 0.02 {
                true => noise(wide * 5.0 - t * 2.6, deep * 2.3) * gust,
                false => 0.0,
            };
            let thick = lerp(0.38, 1.4, face) * lerp(1.0, 0.8, row.hill) + gust * 1.55;
            let wake = runs.iter().map(|mare| {
                let behind = (mare.wide - spot.x) * mare.way.signum();
                if !(-0.1..1.7).contains(&behind) {
                    return 0.0;
                }
                let near = 1.0 - (mare.z - row.z).abs() / WAKE;
                let swing = (behind * 11.0 - wave(t, 13.0)).sin() * (-behind * 1.7).exp();
                near * swing * mare.gait * mare.come
            });
            let wake: f32 = wake.sum();
            let moved = (gust * 3.2 + shake * 2.6 + wake * 4.0) * land.size;
            (spot.y + moved, thick / 2.0)
        };
        let mut shapes = [Shape::new(), Shape::new()];
        // The nearest are so gentle that every other point does.
        let every = if row.z < 2.5 { 2 } else { 1 };
        let mut last = None;
        for (j, spot) in row.spots.iter().enumerate().step_by(every) {
            let here = spot.seen.then(|| at(j));
            let before = std::mem::replace(&mut last, here);
            let (Some(from), Some(to)) = (before, here) else {
                continue;
            };
            let (a, b) = (&row.spots[j - every], spot);
            // How far it is over the nearer lines: it ends where it goes behind them.
            let (over, over_next) = (a.under - a.y, b.under - b.y);
            if over <= 0.0 && over_next <= 0.0 || a.wet && b.wet {
                continue;
            }
            let side = |t: f32| {
                let x = lerp(land.xs[j - every], land.xs[j], t);
                let (y, half) = (lerp(from.0, to.0, t), lerp(from.1, to.1, t));
                let under = lerp(a.under, b.under, t);
                [(x, (y - half).min(under)), (x, (y + half).min(under))]
            };
            let crossing = over / (over - over_next);
            let [c, d] = side(if over <= 0.0 { crossing } else { 0.0 });
            let [e, f] = side(if over_next <= 0.0 { crossing } else { 1.0 });
            pen.side(&mut shapes[usize::from(j > under)], [c, d, e, f]);
        }
        shapes
    }

    /// The trails of the stars, those of the runs over the rest, with a light that goes along each
    /// to its star now and then.
    fn stars(&self, pen: Pen, ink: Hsla, window: &mut Window) {
        let model = &self.model;
        let Moment { t, open, .. } = self.moment;
        let light = self.shades.light;
        let turn = (t * TURN).rem_euclid(2.0 * std::f64::consts::PI) as f32;
        let grown = out(open);
        // Finer than the screen shows, a line is as thin as it can be and shows less.
        let finest = 1.0 / (window.scale_factor() * pen.s);
        let mut arcs = Arcs::new();
        for star in &model.trails {
            let away = 1.0 - 0.55 * smooth(model.h * 0.35, model.far, star.far);
            let twinkle = 0.68 + 0.32 * (wave(t, 1.7) + star.phase * 3.0).sin();
            let shown = open * away * (0.09 + 0.52 * star.bright) * twinkle;
            let shown = shown * model.clear(model.at(star.far, star.angle));
            let arc = Arc {
                far: star.far,
                from: star.angle + turn - self.trail,
                long: self.trail * grown,
                thick: star.thick,
                tint: star.tint,
                shown: shown * if light { 0.75 } else { 1.0 },
                off: OFF_OTHERS,
            };
            self.arc(pen, &mut arcs, arc, finest);
        }
        let tints = match light {
            true => [ink; 3],
            false => [
                ink,
                mix(ink, rgb(186, 210, 236), 0.8),
                mix(ink, rgb(236, 222, 198), 0.8),
            ],
        };
        self.flush(pen, &mut arcs, &tints, window);
        let colors: Vec<Hsla> = (self.stars.iter())
            .map(|(star, _)| self.shades.star(star.color))
            .collect();
        for (nth, (star, come)) in self.stars.iter().enumerate() {
            let arc = Arc {
                far: star.far,
                from: star.angle + turn - self.trail,
                long: self.trail * come,
                thick: star.thick(),
                tint: nth,
                shown: come * lerp(0.62, 0.95, star.long),
                off: OFF,
            };
            self.arc(pen, &mut arcs, arc, finest);
        }
        self.flush(pen, &mut arcs, &colors, window);
        for ((star, come), &color) in self.stars.iter().zip(&colors) {
            let nth = hash(i64::from((star.angle * 1000.0) as i32), 7);
            let lit = self.shades.lit(color);
            let end = star.angle + turn + self.trail * (come - 1.0);
            let place = model.at(star.far, end);
            let thick = star.thick();
            let u = ((t / 5.2 + f64::from(nth)).fract() / 0.62) as f32;
            let reached = 1.5 * (-((u - 1.04) / 0.1).powi(2)).exp();
            let beat = 0.25 + 0.2 * (wave(t, 1.3) + nth * 6.3).sin() + reached;
            if u < 1.02 && *come == 1.0 && open == 1.0 {
                const PIECES: usize = 24;
                for i in 0..PIECES {
                    let from = u - 0.3 * (1.0 - i as f32 / PIECES as f32);
                    let to = (from + 0.3 / PIECES as f32).min(1.0);
                    if !(0.0..1.0).contains(&from) {
                        continue;
                    }
                    let shown = ((i + 1) as f32 / PIECES as f32).powf(1.6) * 0.95;
                    let level = (shown * LEVELS).round() as u8;
                    let from = end - self.trail * (1.0 - from);
                    let to = end - self.trail * (1.0 - to);
                    let shape = arcs.entry((0, level)).or_default();
                    self.bent(pen, shape, star.far, (from, to), (thick * 1.25, OFF));
                }
                self.flush(pen, &mut arcs, &[lit], window);
            }
            let around = |radius: f32| {
                let mut shape = Shape::new();
                pen.disc(&mut shape, place, radius);
                let within = (
                    place.0 - radius,
                    place.1 - radius,
                    2.0 * radius,
                    2.0 * radius,
                );
                (shape, within)
            };
            for i in (1..=4).rev() {
                let (shape, within) = around(thick * (1.0 + i as f32 * 1.05));
                let shown = come * lerp(0.7, 1.0, star.long) * (0.05 + 0.035 * beat);
                pen.paint(shape, within, color.opacity(shown), window);
            }
            let (shape, within) = around(thick * 0.92);
            let core = if light {
                color
            } else {
                mix(color, gpui::white(), 0.65)
            };
            pen.paint(shape, within, core.opacity(*come), window);
        }
        let mut shape = Shape::new();
        pen.disc(&mut shape, model.pole, 1.5);
        pen.paint(shape, self.whole(), ink.opacity(open * 0.9), window);
    }

    /// Adds `arc` to `arcs`: faint and thin at its tail, bright at its head.
    fn arc(&self, pen: Pen, arcs: &mut Arcs, arc: Arc, finest: f32) {
        // No more pieces than there are steps for it to come up in.
        let most = (arc.shown * LEVELS).ceil() + 2.0;
        let pieces = ((arc.long / 0.13).ceil().min(most) as usize).max(3);
        for i in 0..pieces {
            let u = (i + 1) as f32 / pieces as f32;
            let thick = arc.thick * lerp(0.55, 1.0, u);
            let shown = arc.shown * u.powf(0.85) * (thick / finest).min(1.0);
            let level = (shown * LEVELS).round() as u8;
            if level == 0 {
                continue;
            }
            let at = |i: usize| arc.from + arc.long * i as f32 / pieces as f32;
            let shape = arcs.entry((arc.tint, level)).or_default();
            let off = match arc.off {
                OFF_OTHERS if shown < FAINT => OFF_FAINT,
                off => off,
            };
            self.bent(
                pen,
                shape,
                arc.far,
                (at(i), at(i + 1)),
                (thick.max(finest), off),
            );
        }
    }

    /// Adds the part of a circle round the middle of the sky between two angles that is to be
    /// seen: on the page and, once that is there, over the land.
    fn bent(
        &self,
        pen: Pen,
        to: &mut Shape,
        far: f32,
        (from, end): (f32, f32),
        (thick, off): (f32, f32),
    ) {
        let model = &self.model;
        // As many straight ones as it takes to look round.
        let most = 2.0 * (4.0 * off / far.max(1.0)).sqrt();
        let steps = ((end - from) / most).ceil().max(1.0);
        // Their ends as much outside it as their middles are inside.
        let far = far + far * ((end - from) / steps).powi(2) / 16.0;
        let steps = steps as usize;
        let landed = self.moment.open >= 1.0;
        let point = |i: usize| {
            let (sin, cos) = lerp(from, end, i as f32 / steps as f32).sin_cos();
            let (inner, outer) = (far - thick / 2.0, far + thick / 2.0);
            let at = |far: f32| (model.pole.0 + cos * far, model.pole.1 + sin * far);
            (at(inner), at(outer))
        };
        let mut last = point(0);
        for i in 1..=steps {
            let next = point(i);
            let (a, b) = (last.0, next.0);
            let off = a.0.max(b.0) < -2.0
                || a.0.min(b.0) > model.w + 2.0
                || a.1.max(b.1) < -2.0
                || a.1.min(b.1) > model.h + 2.0
                || landed && a.1 > model.sky(a.0) + 3.0 && b.1 > model.sky(b.0) + 3.0;
            if !off {
                pen.side(to, [last.0, last.1, next.0, next.1]);
            }
            last = next;
        }
    }

    fn flush(&self, pen: Pen, arcs: &mut Arcs, tints: &[Hsla], window: &mut Window) {
        for ((tint, level), shape) in std::mem::take(arcs) {
            let color = tints[tint].opacity(f32::from(level) / LEVELS);
            pen.paint(shape, self.whole(), color, window);
        }
    }
}

impl Star {
    fn thick(&self) -> f32 {
        lerp(1.6, 2.7, self.long)
    }
}

/// Where a wave is after `t` seconds at `speed` radians a second.
fn wave(t: f64, speed: f64) -> f32 {
    (t * speed).rem_euclid(2.0 * std::f64::consts::PI) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_the_paddock_by_day_and_the_stars_by_night() {
        let at = |hour: f64, minute: f64| Scene::at(hour + minute / 60.0);
        for (hour, minute) in [(5.0, 36.0), (7.0, 0.0), (12.0, 0.0), (18.0, 35.0)] {
            assert_eq!(at(hour, minute), Scene::Field, "{hour}:{minute}");
        }
        for (hour, minute) in [(18.0, 36.0), (23.0, 59.0), (0.0, 0.0), (5.0, 35.0)] {
            assert_eq!(at(hour, minute), Scene::Stars, "{hour}:{minute}");
        }
    }

    #[test]
    fn the_trails_grow_fifteen_degrees_an_hour_to_ten_hours() {
        let degrees = |quiet| trail(quiet).to_degrees();
        for (hours, long) in [
            (1.0 / 3.0, 5.0),
            (1.0, 15.0),
            (8.0, 120.0),
            (10.0, 150.0),
            (24.0, 150.0),
        ] {
            let trail = degrees(Some(hours * 3600.0));
            assert!((trail - long).abs() < 0.01, "{hours} hours: {trail}");
        }
        // Just stopped, or nobody knows: a dot, but one that is there.
        let dot = degrees(Some(0.0));
        assert!(dot > 0.0 && dot < 1.0, "{dot}");
        assert_eq!(degrees(None), dot);
    }

    fn told(picture: &mut Picture, quiet: &Quiet, now: f64) -> Painting {
        let shades = Shades {
            light: false,
            ground: gpui::black(),
            text: gpui::white(),
            bright: gpui::white(),
            accent: gpui::white(),
        };
        picture.tell(quiet, (1440.0, 880.0), |_| gpui::white(), now, false);
        let moment = picture.moment(now, 23.0, false, None);
        picture.painting(moment, shades, now).unwrap()
    }

    fn runs(count: usize) -> Quiet {
        let run = |nth| {
            let mut run = crate::overview::Worked::default();
            (run.id, run.long) = (format!("run-{nth}"), 3600.0);
            run
        };
        Quiet {
            ago: Some(8.0 * 3600.0),
            stars: (0..count).map(run).collect(),
        }
    }

    #[test]
    fn a_runs_star_is_where_it_was_the_last_time_over_the_hills_and_by_itself() {
        let quiet = runs(12);
        let places = || {
            let painting = told(&mut Picture::new(Scene::Stars, 0.0), &quiet, 0.0);
            let places = painting
                .stars
                .iter()
                .map(|(star, _)| (star.far, star.angle));
            (places.collect::<Vec<_>>(), painting.model)
        };
        let (first, model) = places();
        assert_eq!(first, places().0);
        for (nth, &(far, angle)) in first.iter().enumerate() {
            let (x, y) = model.at(far, angle);
            assert!(x > 0.0 && x < model.w && y > 0.0 && y < model.sky(x));
            for other in &first[..nth] {
                let (a, b) = model.at(other.0, other.1);
                assert!((a - x).hypot(b - y) > 40.0, "{nth}");
            }
        }
    }

    #[test]
    fn what_is_read_late_grows_while_the_picture_goes_on() {
        let mut picture = Picture::new(Scene::Stars, 0.0);
        let unread = Quiet::default();
        assert_eq!(told(&mut picture, &unread, 0.0).trail, DOT);
        let quiet = runs(3);
        let grown = |painting: &Painting| (painting.trail, painting.stars[0].1);
        let at = |now: f64, picture: &mut Picture| grown(&told(picture, &quiet, now));
        assert_eq!(at(5.0, &mut picture), (DOT, 0.0));
        let (trail, star) = at(5.5, &mut picture);
        assert!(trail > DOT && trail < 2.0 && star > 0.0 && star < 1.0);
        let (trail, star) = at(7.0, &mut picture);
        assert!((trail.to_degrees() - 120.0).abs() < 0.1 && star == 1.0);
        assert_eq!(picture.moment(7.0, 23.0, false, None).t, 7.0);
    }

    /// The picture by day `now` on a page of `size`, with what `quiet` tells.
    fn by_day(
        picture: &mut Picture,
        quiet: &Quiet,
        size: (f32, f32),
        now: f64,
        still: bool,
    ) -> Painting {
        let shades = Shades {
            light: false,
            ground: gpui::black(),
            text: gpui::white(),
            bright: gpui::white(),
            accent: gpui::white(),
        };
        picture.tell(quiet, size, |_| gpui::white(), now, still);
        let moment = picture.moment(now, 9.0, still, None);
        picture.painting(moment, shades, now).unwrap()
    }

    fn find(herd: &[Mare], nth: usize) -> Option<&Mare> {
        herd.iter().find(|mare| mare.nth == nth)
    }

    #[test]
    fn the_herd_goes_round_without_a_leap_in_sight() {
        for (w, h) in [
            (1440.0, 880.0),
            (2050.0, 1280.0),
            (700.0, 900.0),
            (3000.0, 700.0),
        ] {
            let quiet = runs(7);
            let mut picture = Picture::new(Scene::Field, 0.0);
            let mut last = by_day(&mut picture, &quiet, (w, h), 0.0, false).herd;
            assert_eq!(last.len(), 7, "{w} by {h}");
            let home = last.clone();
            // Which of them were seen leaping, close by, and on the ridge.
            let mut did = [[false; 3]; 7];
            let mut rested = 0;
            for frame in 1..60 * 150 {
                let t = f64::from(frame) / 60.0;
                let herd = by_day(&mut picture, &quiet, (w, h), t, false).herd;
                for (nth, did) in did.iter_mut().enumerate() {
                    let seen = |mare: &&Mare| {
                        let far = 1.3 * mare.k;
                        mare.come > 0.0 && mare.x > -far && mare.x < w + far
                    };
                    let (was, is) = (find(&last, nth), find(&herd, nth));
                    let shown = was.filter(seen).or(is.filter(seen));
                    let (was, is) = match (was, is) {
                        (Some(was), Some(is)) => (was, is),
                        _ => {
                            assert_eq!(shown, None, "{nth} at {t} on {w} by {h}");
                            continue;
                        }
                    };
                    if shown.is_none() {
                        continue;
                    }
                    let most = (0.1 * is.k).max(w * 0.0014);
                    let moved = (is.x - was.x).abs() < most
                        && (is.y - was.y).abs() < 2.0 * most
                        && (is.rise - was.rise).abs() < most
                        && (is.k - was.k).abs() < 0.01
                        && (is.neck - was.neck).abs() < 0.12
                        && (is.head - was.head).abs() < 0.12
                        && (is.gait - was.gait).abs() < 0.12;
                    assert!(moved, "{w} by {h} at {t}: {was:?} {is:?}");
                    did[0] |= is.rise > 0.3 * is.k;
                    did[1] |= !is.ridge && is.k > 1.2 * find(&home, nth).unwrap().k;
                    did[2] |= is.ridge;
                }
                let back = |mare: &Mare| {
                    let home = find(&home, mare.nth).unwrap();
                    mare.gait == 0.0 && (mare.x - home.x).abs() < home.k
                };
                rested += usize::from(t > 20.0 && herd.len() == 7 && herd.iter().all(back));
                last = herd;
            }
            assert_eq!(did, [[true; 3]; 7], "{w} by {h}");
            // It has been home twice by then, for a good while.
            assert!(rested > 60 * 10, "{w} by {h}: {rested}");
        }
    }

    #[test]
    fn a_horse_that_is_read_late_fades_in_and_leaves_the_others_where_they_are() {
        const PAGE: (f32, f32) = (1440.0, 880.0);
        for now in [4.0, 9.0, 21.0, 31.0] {
            let mut picture = Picture::new(Scene::Field, 0.0);
            let mut at =
                |quiet: &Quiet, now: f64| by_day(&mut picture, quiet, PAGE, now, false).herd;
            at(&runs(3), 0.0);
            let before = at(&runs(3), now);
            let after = at(&runs(4), now);
            assert_eq!(before.len(), 3);
            for mare in &before {
                assert_eq!(find(&after, mare.nth), Some(mare), "at {now}");
            }
            // The new one, where it is to be seen at all, comes little by little.
            let new = |herd: &[Mare]| {
                let new = herd.iter().find(|m| find(&before, m.nth).is_none());
                new.map(|mare| mare.come)
            };
            assert!(new(&after).is_none_or(|come| come == 0.0));
            let some = new(&at(&runs(4), now + 0.8));
            assert!(some.is_none_or(|come| come > 0.0 && come < 1.0));
            // One that is no longer told of goes the same way.
            let left = at(&runs(3), 40.0);
            assert_eq!(
                left.iter().filter(|mare| mare.come == 1.0).count(),
                left.len()
            );
            let left = at(&runs(3), 60.0);
            assert_eq!(left.len(), 3);
        }
        // With nobody known there is one, and once the history is read the others take its place.
        let mut picture = Picture::new(Scene::Field, 0.0);
        let mut at = |quiet: &Quiet, now: f64| by_day(&mut picture, quiet, PAGE, now, false).herd;
        at(&Quiet::default(), 0.0);
        assert_eq!(at(&Quiet::default(), 5.0).len(), 1);
        let (first, some) = (at(&runs(2), 5.0), at(&runs(2), 5.8));
        assert_eq!(
            (first.len(), some.len(), at(&runs(2), 9.0).len()),
            (3, 3, 2)
        );
        assert!(some.iter().all(|mare| mare.come > 0.0 && mare.come < 1.0));
    }

    #[test]
    fn with_reduce_motion_the_herd_stays_in_the_paddock() {
        let quiet = runs(7);
        let mut picture = Picture::new(Scene::Field, 0.0);
        let mut first = None;
        for now in 0..200 {
            let painting = by_day(&mut picture, &quiet, (1440.0, 880.0), f64::from(now), true);
            let herd = painting.herd;
            assert_eq!(herd.len(), 7);
            let corners = || {
                painting
                    .model
                    .land
                    .fence
                    .iter()
                    .flat_map(|rail| rail.corners)
            };
            let left = corners().map(|at| at.0).fold(f32::MAX, f32::min);
            let right = corners().map(|at| at.0).fold(f32::MIN, f32::max);
            for mare in &herd {
                assert!(mare.x > left && mare.x < right, "{mare:?}");
                assert_eq!((mare.gait, mare.rise, mare.come), (0.0, 0.0, 1.0));
            }
            assert_eq!(first.get_or_insert(herd.clone()), &herd);
        }
    }
}
