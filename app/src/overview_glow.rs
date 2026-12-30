//! The light on the Overview behind the avatar of the agent the user came from (DESIGN §13
//! P5-258): brightest there and out on every side, so that it has no edge of its own. A picture
//! worked out here point by point, as GPUI's gradients go one way only and are grainy; the group
//! it lies on cuts it, round corners and all.
use gpui::{App, Bounds, Corners, Hsla, Pixels, RenderImage, Rgba, Window, point, px};
use std::{cell::RefCell, sync::Arc};

/// How much of its colour it has in its middle.
const MOST: f32 = 0.24;
/// How far it reaches to the sides, behind a controller and behind an agent, and up and down for
/// each point its line is tall.
const LEAD: f32 = 360.0;
const AGENT: f32 = 280.0;
const TALL: f32 = 1.4;
/// How many pictures are kept: a few sizes, in front and faded.
const KEPT: usize = 6;

/// Where it lies on the page, unscaled: its middle, and how far it reaches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glow {
    pub middle: (f32, f32),
    pub reach: (f32, f32),
}

/// A group's ground: its left side, its top and its end, and how round its corners are.
#[derive(Clone, Copy, Debug)]
pub struct Band {
    pub left: f32,
    pub top: f32,
    pub end: f32,
    pub round: f32,
}

impl Glow {
    /// Behind the avatar with its middle at `middle`, on a line `tall` high.
    pub fn new(middle: (f32, f32), lead: bool, tall: f32) -> Glow {
        let wide = if lead { LEAD } else { AGENT };
        Glow {
            middle,
            reach: (wide, tall * TALL),
        }
    }

    /// How much of its colour it has at `(x, y)`.
    pub fn at(&self, (x, y): (f32, f32)) -> f32 {
        let across = (x - self.middle.0) / self.reach.0;
        let down = (y - self.middle.1) / self.reach.1;
        let far = across.hypot(down);
        if far >= 1.0 {
            return 0.0;
        }
        MOST * (-(far / 0.42).powf(1.3)).exp() * (1.0 - far.powi(4))
    }

    /// What of its picture is on `band`, from the left and the top to the right and the end, and
    /// how round that is at the upper left and the lower left. The picture has room round the
    /// light as wide as the corners are: where it ends short of one, so does the light.
    fn cut(&self, band: Band) -> ([f32; 4], [f32; 2]) {
        let (x, y) = self.middle;
        let (wide, tall) = (self.reach.0 + band.round, self.reach.1 + band.round);
        let (top, end) = (band.top.max(y - tall), band.end.min(y + tall));
        let round = |meets: bool| if meets { band.round } else { 0.0 };
        let part = [band.left.max(x - wide), top, x + wide, end];
        (part, [round(top == band.top), round(end == band.end)])
    }

    /// Paints what of it is on `band` in `color`, `origin` the page's and `s` its scale.
    pub fn paint(
        &self,
        band: Band,
        color: Hsla,
        (origin, s): (gpui::Point<Pixels>, f32),
        window: &mut Window,
        cx: &mut App,
    ) {
        let at = |x: f32, y: f32| origin + point(px(x * s), px(y * s));
        let (x, y) = self.middle;
        let (wide, tall) = (self.reach.0 + band.round, self.reach.1 + band.round);
        let whole = Bounds::from_corners(at(x - wide, y - tall), at(x + wide, y + tall));
        let ([left, top, right, end], [upper, lower]) = self.cut(band);
        let part = Bounds::from_corners(at(left, top), at(right, end));
        let corners = Corners {
            top_left: px(upper * s),
            bottom_left: px(lower * s),
            ..Default::default()
        };
        let pixels = |length: f32| (length * 2.0 * s * window.scale_factor()).round().max(1.0);
        let pixels = |(x, y): (f32, f32)| (pixels(x) as u32, pixels(y) as u32);
        let key = Key {
            size: pixels((wide, tall)),
            light: pixels(self.reach),
            color: Rgba::from(color).into(),
        };
        let picture = picture(key, window, cx);
        let _ = window.paint_image(part, whole, corners, picture, 0, false);
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Key {
    /// In device pixels, of the picture and of the light in its middle.
    size: (u32, u32),
    light: (u32, u32),
    /// As `0xrrggbbaa`.
    color: u32,
}

/// The light `key` asks for, drawn once and kept.
fn picture(key: Key, window: &mut Window, cx: &mut App) -> Arc<RenderImage> {
    thread_local! {
        static PICTURES: RefCell<Vec<(Key, Arc<RenderImage>)>> = RefCell::default();
    }
    PICTURES.with_borrow_mut(|pictures| {
        if let Some((_, picture)) = pictures.iter().find(|(kept, _)| *kept == key) {
            return picture.clone();
        }
        if pictures.len() == KEPT {
            cx.drop_image(pictures.remove(0).1, Some(window));
        }
        let picture = Arc::new(RenderImage::new(vec![image::Frame::new(drawn(key))]));
        pictures.push((key, picture.clone()));
        picture
    })
}

fn drawn(Key { size, light, color }: Key) -> image::RgbaImage {
    let [r, g, b, _] = color.to_be_bytes();
    let half = |(wide, tall): (u32, u32)| (wide as f32 / 2.0, tall as f32 / 2.0);
    let glow = Glow {
        middle: half(size),
        reach: half(light),
    };
    image::RgbaImage::from_fn(size.0, size.1, |x, y| {
        let shown = glow.at((x as f32 + 0.5, y as f32 + 0.5)) * 255.0;
        // Rounded up here and down there, or so slow a fall shows its steps. Even over any few
        // points, so that it does not show either (Jimenez's interleaved gradient noise).
        let even = (0.06711056 * x as f32 + 0.00583715 * y as f32).fract();
        let shown = (shown + (52.982_918 * even).fract()).floor();
        // GPUI takes blue first.
        image::Rgba([b, g, r, shown as u8])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lines there are: whether a controller's, how tall, and where its avatar's middle is.
    const LINES: [(bool, f32, (f32, f32)); 6] = [
        (true, 86.0, (71.0, 29.0)),
        (true, 68.0, (71.0, 29.0)),
        (true, 40.0, (71.0, 21.0)),
        (false, 47.0, (109.0, 19.0)),
        (false, 45.0, (109.0, 19.0)),
        (false, 31.0, (109.0, 15.5)),
    ];
    /// Less than a screen shows.
    const NONE: f32 = 0.5 / 255.0;

    #[test]
    fn it_goes_out_on_every_side() {
        for (lead, tall, (x, y)) in LINES {
            let glow = Glow::new((x, y), lead, tall);
            let (wide, high) = glow.reach;
            for (dx, dy) in [(1.0, 0.0), (0.0, 1.0), (0.0, -1.0), (0.7, 0.7), (-0.7, 0.7)] {
                let along = |share: f32| glow.at((x + dx * wide * share, y + dy * high * share));
                for step in 0..100 {
                    let (near, far) = (step as f32 / 100.0, (step + 1) as f32 / 100.0);
                    assert!(along(far) <= along(near));
                    // Nowhere a step to be seen as an edge.
                    assert!(along(near) - along(far) < 0.01, "{near}: {}", along(near));
                }
                assert!(along(1.02) < NONE);
            }
        }
    }

    /// Alone in its group, first in it and last in it.
    #[test]
    fn none_of_it_is_outside_the_groups_round_corners() {
        for (lead, tall, (x, y)) in LINES {
            for (over, under) in [(7.0, 5.0), (7.0, 105.0), (93.0, 5.0), (40.0, 52.0)] {
                let glow = Glow::new((x, y), lead, tall);
                let (left, top, end) = (40.0, -over, tall + under);
                let round = 16.0;
                let (part, [upper, lower]) = glow.cut(Band {
                    left,
                    top,
                    end,
                    round,
                });
                assert!(part[0] >= left && part[1] >= top && part[3] <= end);
                let shows = |x: f32, y: f32| {
                    let within = |radius: f32, from: f32, down: f32| {
                        let (dx, dy) = (part[0] + radius - x, radius - (y - from) * down);
                        dx <= 0.0 || dy <= 0.0 || dx.hypot(dy) <= radius
                    };
                    let inside = x >= part[0] && y >= part[1] && y <= part[3];
                    inside && within(upper, part[1], 1.0) && within(lower, part[3], -1.0)
                };
                for i in 0..64 {
                    for j in 0..64 {
                        let (dx, dy) = (i as f32 / 4.0, j as f32 / 4.0);
                        if (round - dx).hypot(round - dy) <= round + 0.01 {
                            continue;
                        }
                        for y in [top + dy, end - dy] {
                            let at = (left + dx, y);
                            assert!(!shows(at.0, at.1) || glow.at(at) < NONE, "{at:?}");
                        }
                    }
                }
            }
        }
    }

    /// The words of a reply are as easy to read on it as they were on the light before it (P5-248),
    /// that fell evenly from the line's top to its end.
    #[test]
    fn the_words_on_it_read_no_worse_than_before() {
        for (lead, tall, middle) in LINES {
            let glow = Glow::new(middle, lead, tall);
            // Its reply's lines, by the middle of each; where there is none, it is after the name.
            let (from, lines): (f32, &[f32]) = match (lead, tall as i32) {
                (true, 86) => (98.0, &[48.0, 66.0]),
                (true, 68) => (98.0, &[48.0]),
                (true, _) => (150.0, &[21.0]),
                (false, 31) => (130.0, &[15.5]),
                (false, _) => (130.0, &[37.5]),
            };
            for &y in lines {
                let light = |y: f32| 0.1 * (1.0 - y / 48.0).max(0.0) + 0.1 * (1.0 - y / 96.0);
                let light = |y: f32| 0.09 + 0.91 * light(y);
                let end = tall - 2.0;
                let before = light(0.0) + (light(end) - light(0.0)) * y / end;
                let now = glow.at((from, y));
                assert!(now <= before, "{lead} {tall}: {now} over {before} at {y}");
                assert!(now > 0.05, "{lead} {tall}: {now} at {y}");
            }
        }
    }
}
