//! What there is over the land in the picture (DESIGN §13 P5-256): the colours of the sky, the rays
//! of the sun and the birds by day, and the northern lights by night; and the fireflies in the
//! grass.
use super::{Painting, Pen, SUN, Shape, hash, lerp, noise, out, rgb, smooth, wave};
use crate::motion::mix;
use gpui::{Hsla, Window, fill, linear_color_stop, linear_gradient};
use std::f32::consts::PI;

/// How far apart the lines of the northern lights are, and how wide each is.
const CURTAIN: f32 = 3.4;
const THREAD: f32 = 1.6;

impl Painting {
    /// The colours of the sky: from violet and rose to orange early and late in the day, a pale
    /// green blue at noon.
    pub(super) fn dome(&self, pen: Pen, low: f32, window: &mut Window) {
        let (w, h) = (self.model.w, self.model.h);
        let share = self.moment.open * if self.shades.light { 0.85 } else { 1.0 };
        let (above, below, glow) = if self.moment.hour < 12.0 {
            (rgb(118, 92, 150), rgb(214, 120, 128), rgb(246, 186, 120))
        } else {
            (rgb(92, 84, 158), rgb(206, 98, 104), rgb(248, 160, 92))
        };
        let (noon, pale) = (rgb(96, 170, 182), rgb(170, 214, 196));
        let low = smooth(0.0, 0.8, low);
        let stops = [
            (0.0, above, 0.0, noon, 0.05),
            (0.20, above, 0.13, noon, 0.09),
            (0.36, below, 0.20, noon, 0.14),
            (0.53, glow, 0.40, pale, 0.20),
        ]
        .map(|(y, early, shown, late, shows)| {
            let color = mix(late, early, low);
            (h * y, color.opacity(lerp(shows, shown, low) * share))
        });
        for pair in stops.windows(2) {
            let ((top, from), (end, to)) = (pair[0], pair[1]);
            let band = pen.bounds((0.0, top, w, end - top));
            window.paint_quad(fill(band, super::fade(180.0, from, to)));
        }
        // Down behind the lowest of the hills.
        let (top, color) = stops[3];
        window.paint_quad(fill(pen.bounds((0.0, top, w, h * 0.12)), color));
    }

    /// The rays engraved round the sun, that grow longer and shorter.
    pub(super) fn rays(&self, pen: Pen, ink: Hsla, (x, y): (f32, f32), window: &mut Window) {
        const RAYS: i32 = 120;
        let (t, open) = (self.moment.t, self.moment.open);
        let radius = self.model.h * SUN;
        let shown = open * if self.shades.light { 0.5 } else { 0.46 };
        for i in 0..RAYS {
            let odd = i % 2 == 1;
            let turn = i as f32 / RAYS as f32 * 2.0 * PI + wave(t, 0.006);
            let k = 0.5 + 0.5 * noise(f64::from(i) * 0.55 + t * 0.10, t * 0.16 + 3.0);
            let long = if odd { 1.0 } else { 0.55 } * lerp(0.6, 2.6, k * k);
            let long = radius * long * out(open * 1.4 - 0.4);
            if long <= 0.0 {
                continue;
            }
            let (sin, cos) = turn.sin_cos();
            let half = if odd { 1.3 } else { 0.9 } / 2.0;
            let at = |far: f32| (x + cos * far, y + sin * far);
            let (from, to) = (at(radius * 1.42), at(radius * 1.42 + long));
            let sides = |(x, y): (f32, f32)| {
                [
                    (x - sin * half, y + cos * half),
                    (x + sin * half, y - cos * half),
                ]
            };
            let mut shape = Shape::new();
            let ([a, b], [c, d]) = (sides(from), sides(to));
            pen.side(&mut shape, [a, b, c, d]);
            // In a square a colour goes just the way it is told to.
            let wide = long + 4.0;
            let middle = ((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0);
            let within = (middle.0 - wide / 2.0, middle.1 - wide / 2.0, wide, wide);
            let color = linear_gradient(
                turn.to_degrees() + 90.0,
                linear_color_stop(ink.opacity(shown), 2.0 / wide),
                linear_color_stop(ink.opacity(0.0), 1.0 - 2.0 / wide),
            );
            pen.paint(shape, within, color, window);
        }
    }

    /// A flock that passes now and then.
    pub(super) fn birds(&self, pen: Pen, ink: Hsla, window: &mut Window) {
        const EVERY: f64 = 34.0;
        let (w, h, t) = (self.model.w, self.model.h, self.moment.t);
        let since = t + EVERY - 9.0;
        let nth = (since / EVERY).floor();
        let u = ((since - nth * EVERY) / 19.0) as f32;
        if self.moment.still || nth < 1.0 || u > 1.0 {
            return;
        }
        let nth = nth as i64;
        let way = if hash(nth, 81) < 0.5 { 1.0 } else { -1.0 };
        let high = h * lerp(0.15, 0.27, hash(nth, 82));
        let first = if way > 0.0 { -0.1 } else { 1.1 } * w + way * u * 1.25 * w;
        for i in 0..13_i64 {
            let side = if i % 2 == 1 { 1.0 } else { -1.0 };
            let (j, phase) = (((i + 1) / 2) as f32, i as f32 * 1.1);
            let x = first - way * (j * 24.0 + 9.0 * hash(i, 83));
            let drift = 7.0 * noise(i as f64 * 3.1, t * 0.35);
            let y = high - u * h * 0.06 + j * side * 9.0 + drift;
            let y = y + if side < 0.0 { j * 2.0 } else { 0.0 };
            let beat = (wave(t, 6.6 + f64::from(hash(i, 84))) + phase).sin();
            let s = lerp(6.5, 9.0, hash(i, 85)) * (h / 1280.0).clamp(0.65, 1.1);
            // A wing from its tip to the body, bent.
            let wing = |way: f32, u: f32| {
                let (tip, bend) = ((1.0 - u) * (1.0 - u), 2.0 * u * (1.0 - u));
                let up = tip * beat * 0.55 + bend * (beat * 0.12 + 0.18);
                (x + way * s * (tip + bend * 0.4), y - up * s)
            };
            let mut shape = Shape::new();
            for way in [-1.0, 1.0] {
                let edge = |k: usize| {
                    let (x, y) = wing(way, k as f32 / 5.0);
                    [(x, y - 0.8), (x, y + 0.8)]
                };
                for k in 0..5 {
                    let ([a, b], [c, d]) = (edge(k), edge(k + 1));
                    pen.side(&mut shape, [a, b, c, d]);
                }
            }
            let shown = self.moment.open * 0.8 * self.model.clear((x, y));
            let within = (x - s - 1.0, y - s, 2.0 * s + 2.0, 2.0 * s);
            pen.paint(shape, within, ink.opacity(shown), window);
        }
    }

    /// The northern lights: two curtains in folds, all of upright threads, bright where the folds
    /// lie close.
    pub(super) fn aurora(&self, pen: Pen, window: &mut Window) {
        let (w, h, open) = (self.model.w, self.model.h, self.moment.open);
        let (t, light) = (self.moment.t, self.shades.light);
        let high = rgb(168, 112, 226);
        let curtains = [
            (0.0, 0.02, 0.74, 0.50, 0.36, 1.0),
            (1.0, 0.40, 1.10, 0.40, 0.26, 0.55),
        ];
        for (k, left, right, foot, tall, strong) in curtains {
            let count = ((right - left) * w / CURTAIN).round();
            let at = |s: f32| {
                let wide = f64::from(s);
                let fold = noise(wide * 2.2 + k * 7.0, t * 0.030 + k * 3.0);
                let fine = noise(wide * 6.5 + k * 5.0, t * 0.055);
                let turn = s * 15.0 + wave(t, 0.10) + k as f32 * 2.0 + 1.6 * fold;
                let sway = 0.034 * turn.sin() + 0.007 * (s * 37.0 - wave(t, 0.17)).sin();
                let x = w * (lerp(left, right, s) + sway);
                let y = h * (foot + 0.15 * fold + 0.035 * fine + 0.030 * turn.cos());
                (x, y)
            };
            let mut last = at(-1.0 / count).0;
            for i in 0..=count as usize {
                let s = i as f32 / count;
                let (x, y) = at(s);
                let apart = (x - std::mem::replace(&mut last, x)).abs();
                let wide = f64::from(s);
                let ends = smooth(0.0, 0.16, s) * smooth(1.0, 0.80, s);
                let glow = noise(wide * 3.1 - t * 0.05, t * 0.09 + k * 5.0);
                let glow = smooth(-0.55, 0.5, glow);
                let ray = 0.55 + 0.45 * noise(wide * 70.0, t * 0.55 + k * 9.0);
                let close = lerp(1.1, 0.42, smooth(1.2, 4.6, apart));
                let bright = ends * glow * (0.35 + 0.65 * ray) * close;
                let bright = bright * (apart / 1.7).clamp(0.10, 1.0) * open * strong;
                if bright < 0.02 || x < -THREAD || x > w + THREAD {
                    continue;
                }
                let up = h * tall * (0.40 + 0.60 * glow) * (0.72 + 0.28 * ray);
                let words = smooth(w * 0.36, w * 0.14, x);
                let words = words * smooth(h * 0.38, h * 0.16, y - up * 0.5);
                let shown = bright * (1.0 - 0.85 * words) * if light { 0.42 } else { 0.50 };
                let hue = 0.5 + 0.9 * noise(wide * 2.0 + 4.0, t * 0.05);
                let low = mix(rgb(124, 240, 178), rgb(108, 206, 220), hue.clamp(0.0, 1.0));
                let low = if light {
                    mix(low, rgb(20, 120, 110), 0.55)
                } else {
                    low
                };
                let between = mix(low, high, 0.6);
                // From above: it comes up out of the sky, is brightest near its foot, and ends.
                let stops = [
                    (y - up, high.opacity(0.0)),
                    (y - up * 0.52, between.opacity(shown * 0.42)),
                    (y - up * 0.16, low.opacity(shown)),
                    (y + up * 0.05, low.opacity(0.0)),
                ];
                let (from, to) = (x - THREAD / 2.0, x + THREAD / 2.0);
                for pair in stops.windows(2) {
                    let ((top, above), (end, below)) = (pair[0], pair[1]);
                    let mut shape = Shape::with_capacity(6);
                    pen.side(&mut shape, [(from, top), (from, end), (to, top), (to, end)]);
                    let within = (from, top, THREAD, end - top);
                    pen.paint(shape, within, super::fade(180.0, above, below), window);
                }
            }
        }
    }

    /// The fireflies in the grass; they go out before they come to the words at the foot.
    pub(super) fn fireflies(&self, pen: Pen, window: &mut Window) {
        let (h, t) = (self.model.h, self.moment.t);
        let color = if self.shades.light {
            rgb(170, 130, 30)
        } else {
            rgb(236, 222, 140)
        };
        for i in 0..26_i64 {
            let phase = i as f32;
            let sway = |speed: f64, from: f32| (wave(t, speed) + from).sin();
            let z = lerp(1.5, 5.5, hash(i, 111).powf(1.4));
            let x = lerp(-1.0, 1.0, hash(i, 112)) * z * 0.95;
            let x = x + 0.5 * sway(0.13, phase) + 0.2 * sway(0.41, phase * 2.0);
            let up = 0.10 + 0.13 * hash(i, 113) + 0.06 * sway(0.6, phase * 1.7);
            let at = self.model.land.at(x, z, up);
            let beat = sway(f64::from(lerp(0.6, 1.2, hash(i, 114))), phase * 2.4);
            let bright = (0.5 + 0.62 * beat).clamp(0.0, 1.0).powi(2);
            let bright = bright * self.moment.open * smooth(h * 0.925, h * 0.88, at.1);
            if bright < 0.02 {
                continue;
            }
            let radius = (3.6 / z).clamp(0.8, 2.0);
            let mut disc = |far: f32, shown: f32| {
                let mut shape = Shape::new();
                pen.disc(&mut shape, at, far);
                let within = (at.0 - far, at.1 - far, 2.0 * far, 2.0 * far);
                pen.paint(shape, within, color.opacity(shown), window);
            };
            for j in (1..=3).rev() {
                disc(radius * (1.0 + j as f32 * 1.3), bright * 0.10);
            }
            disc(radius, bright * 0.95);
        }
    }
}
