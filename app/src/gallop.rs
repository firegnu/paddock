//! The little horse of an agent at work: it gallops before its time in the sidebar (P5-251) and at
//! now on its line in the Overview (P5-252). It is round, in one colour, its mane, its tail and its
//! far legs fainter; made of strokes with round ends, in a field of its own [`FIELD`] wide and
//! high, facing right.
use gpui::{
    Bounds, FillOptions, FillRule, Hsla, PathBuilder, PathStyle, Pixels, Point, Window, canvas,
    point, prelude::*, px, size,
};
use std::{f32::consts::TAU, time::Duration};

/// One stride, all four legs once through.
pub const STRIDE: Duration = Duration::from_millis(560);
/// It pulls up as its agent stops working: it stands for the first share of this, then fades.
pub const PULL_UP: Duration = Duration::from_millis(1200);
const STANDS: f32 = 0.6;
/// The field it is drawn in.
const FIELD: (f32, f32) = (25.0, 20.0);
/// How faint its far side is.
const FAR: f32 = 0.55;
/// How far a leg swings either way, in radians, how far its lower half folds back as it is
/// brought forward, how long each half is, how high it hangs from and how wide it is.
const SWING: f32 = 0.7;
const FOLD: f32 = 1.1;
const HALF: f32 = 2.5;
const HIP: f32 = 13.2;
const LEG: f32 = 2.3;
/// Where each leg hangs from, how far through the stride it is ahead, and whether it is a far one.
const LEGS: [(f32, f32, bool); 4] = [
    (7.6, 0.14, true),
    (14.6, 0.62, true),
    (6.0, 0.0, false),
    (13.0, 0.48, false),
];
/// Its body, neck, head and ear, each from, to and how wide.
const TRUNK: [(Spot, Spot, f32); 6] = [
    ((7.0, 11.4), (13.8, 11.4), 6.2),
    ((14.0, 10.4), (17.2, 6.4), 4.6),
    ((17.6, 6.2), (21.2, 8.2), 4.7),
    ((16.3, 4.4), (16.5, 2.1), 1.3),
    ((16.5, 2.1), (18.4, 4.0), 1.3),
    ((18.4, 4.0), (16.3, 4.4), 1.3),
];
/// Its mane, a curve, and its tail, whose end swishes; how wide they are, and the straight pieces
/// a curve is drawn in.
const MANE: [Spot; 4] = [(15.2, 3.6), (13.4, 4.6), (12.4, 6.0), (11.8, 8.0)];
const TAIL: [Spot; 4] = [(4.8, 10.2), (3.0, 9.6), (2.1, 11.0), (1.8, 13.2)];
const HAIR: f32 = 2.2;
const PIECES: usize = 6;
/// Its eye's middle and how far that reaches.
const EYE: Spot = (18.6, 6.1);
const EYE_REACH: f32 = 0.85;
/// How high it leaps in a stride, how far it pitches either way, in radians and about where, and
/// how far its tail swishes.
const LEAP: f32 = 0.9;
const PITCH: f32 = 0.07;
const MIDDLE: Spot = (11.0, 12.0);
const SWISH: f32 = 1.6;

type Spot = (f32, f32);

/// A stroke with round ends, `wide` across.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stroke {
    from: Spot,
    to: Spot,
    wide: f32,
    far: bool,
}

/// The horse at one moment.
struct Pose {
    strokes: Vec<Stroke>,
    eye: Spot,
}

/// How it is `stride` (0 to 1) of the way through one, or standing still.
fn pose(stride: Option<f32>) -> Pose {
    // A wave `ahead` of the stride; none while it stands.
    let wave = |ahead: f32| stride.map_or(0.0, |at| ((at + ahead) * TAU).sin());
    let (sin, cos) = (PITCH * wave(0.2)).sin_cos();
    let leap = LEAP * wave(0.05).max(0.0);
    let place = |(x, y): Spot| {
        let (x, y) = (x - MIDDLE.0, y - MIDDLE.1);
        (
            MIDDLE.0 + x * cos - y * sin,
            MIDDLE.1 + x * sin + y * cos - leap,
        )
    };
    let mut strokes = Vec::new();
    let mut stroke = |from, to, wide, far| {
        let (from, to) = (place(from), place(to));
        strokes.push(Stroke {
            from,
            to,
            wide,
            far,
        });
    };
    for &(from, to, wide) in &TRUNK {
        stroke(from, to, wide, false);
    }
    let mut tail = TAIL;
    tail[2].1 += SWISH * wave(0.1) / 2.0;
    tail[3].1 += SWISH * wave(0.1);
    for curve in [MANE, tail] {
        for piece in 0..PIECES {
            let at = |piece: usize| along(curve, piece as f32 / PIECES as f32);
            stroke(at(piece), at(piece + 1), HAIR, true);
        }
    }
    for (x, ahead, far) in LEGS {
        let thigh = SWING * wave(ahead);
        // Folded while it is brought forward, straight while it pushes off.
        let shin = thigh - FOLD * stride.map_or(0.0, |_| wave(ahead + 0.25).max(0.0));
        let knee = (x + HALF * thigh.sin(), HIP + HALF * thigh.cos());
        let hoof = (knee.0 + HALF * shin.sin(), knee.1 + HALF * shin.cos());
        stroke((x, HIP), knee, LEG, far);
        stroke(knee, hoof, LEG, far);
    }
    Pose {
        strokes,
        eye: place(EYE),
    }
}

/// `t` (0 to 1) of the way along a cubic curve.
fn along([a, b, c, d]: [Spot; 4], t: f32) -> Spot {
    let s = 1.0 - t;
    let at = |a: f32, b: f32, c: f32, d: f32| {
        s * s * s * a + 3.0 * s * s * t * b + 3.0 * s * t * t * c + t * t * t * d
    };
    (at(a.0, b.0, c.0, d.0), at(a.1, b.1, c.1, d.1))
}

/// How much a horse shows that has `stood` so far, 0 to 1.
pub fn standing(stood: f32) -> f32 {
    1.0 - ((stood - STANDS) / (1.0 - STANDS)).clamp(0.0, 1.0)
}

/// How wide the horse is, `high` points high.
pub fn width(high: f32) -> f32 {
    high * FIELD.0 / FIELD.1
}

/// The horse `high` points high in `ink`, `stride` (0 to 1) of the way through one or standing
/// still, its eye the `ground` behind it.
pub fn horse(stride: Option<f32>, ink: Hsla, ground: Hsla, high: f32) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| paint(bounds.origin, stride, ink, ground, high, window),
    )
    .flex_shrink_0()
    .w(px(width(high)))
    .h(px(high))
}

/// Paints that horse, `origin` its top left corner.
pub fn paint(
    origin: Point<Pixels>,
    stride: Option<f32>,
    ink: Hsla,
    ground: Hsla,
    high: f32,
    window: &mut Window,
) {
    let unit = high / FIELD.1;
    let at = |(x, y): Spot| origin + point(px(x * unit), px(y * unit));
    let pose = pose(stride);
    // Each side is one shape, so where its strokes overlap it is no darker.
    for (far, ink) in [(true, ink.opacity(FAR)), (false, ink)] {
        let whole = FillOptions::default().with_fill_rule(FillRule::NonZero);
        let mut side = PathBuilder::fill().with_style(PathStyle::Fill(whole));
        for stroke in pose.strokes.iter().filter(|stroke| stroke.far == far) {
            outline(&mut side, stroke, unit, &at);
        }
        if let Ok(side) = side.build() {
            window.paint_path(side, ink);
        }
    }
    let reach = px(EYE_REACH * unit);
    let eye = Bounds::new(
        at(pose.eye) - point(reach, reach),
        size(reach * 2.0, reach * 2.0),
    );
    window.paint_quad(gpui::fill(eye, ground).corner_radii(reach));
}

/// Adds a stroke's outline to `side`: along it, round its end, back, and round where it began.
fn outline(
    side: &mut PathBuilder,
    stroke: &Stroke,
    unit: f32,
    at: &impl Fn(Spot) -> Point<Pixels>,
) {
    let (from, to) = (stroke.from, stroke.to);
    let (x, y) = (to.0 - from.0, to.1 - from.1);
    let long = x.hypot(y).max(f32::EPSILON);
    let reach = stroke.wide / 2.0;
    let (out_x, out_y) = (-y / long * reach, x / long * reach);
    let round = point(px(reach * unit), px(reach * unit));
    side.move_to(at((from.0 + out_x, from.1 + out_y)));
    side.line_to(at((to.0 + out_x, to.1 + out_y)));
    side.arc_to(
        round,
        px(0.0),
        false,
        false,
        at((to.0 - out_x, to.1 - out_y)),
    );
    side.line_to(at((from.0 - out_x, from.1 - out_y)));
    side.arc_to(
        round,
        px(0.0),
        false,
        false,
        at((from.0 + out_x, from.1 + out_y)),
    );
    side.close();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where its hoofs are: the legs are its last strokes, two each, the lower one second.
    fn hoofs(pose: &Pose) -> Vec<Spot> {
        let legs = &pose.strokes[pose.strokes.len() - 2 * LEGS.len()..];
        legs.chunks(2).map(|leg| leg[1].to).collect()
    }

    fn spread(pose: &Pose) -> f32 {
        let hoofs = hoofs(pose);
        let across = hoofs.iter().map(|hoof| hoof.0);
        across.clone().fold(f32::MIN, f32::max) - across.fold(f32::MAX, f32::min)
    }

    #[test]
    fn standing_its_four_hoofs_are_on_the_ground() {
        let ground = HIP + 2.0 * HALF;
        for (x, y) in hoofs(&pose(None)) {
            assert!((y - ground).abs() < 0.01, "{x} {y}");
        }
    }

    /// It gathers its legs under it and stretches them out once a stride, and starts over where it
    /// ended.
    #[test]
    fn it_gathers_and_stretches_its_legs_once_a_stride() {
        let spreads: Vec<f32> = (0..20)
            .map(|at| spread(&pose(Some(at as f32 / 20.0))))
            .collect();
        let widest = spreads.iter().copied().fold(f32::MIN, f32::max);
        let closest = spreads.iter().copied().fold(f32::MAX, f32::min);
        assert!(closest < 5.0 && widest > 13.0, "{closest} {widest}");
        let (start, end) = (pose(Some(0.0)), pose(Some(1.0)));
        assert!(!start.strokes.is_empty());
        for (a, b) in start.strokes.iter().zip(&end.strokes) {
            assert!((a.to.0 - b.to.0).abs() < 0.01 && (a.to.1 - b.to.1).abs() < 0.01);
        }
    }

    #[test]
    fn it_stays_in_its_field() {
        let strides = (0..40).map(|at| Some(at as f32 / 40.0)).chain([None]);
        for stride in strides {
            let pose = pose(stride);
            assert!(!pose.strokes.is_empty());
            for stroke in pose.strokes {
                for (x, y) in [stroke.from, stroke.to] {
                    let out = stroke.wide / 2.0;
                    assert!(
                        x - out >= 0.0 && x + out <= FIELD.0,
                        "{stride:?} {stroke:?}"
                    );
                    assert!(
                        y - out >= 0.0 && y + out <= FIELD.1,
                        "{stride:?} {stroke:?}"
                    );
                }
            }
        }
    }
}
