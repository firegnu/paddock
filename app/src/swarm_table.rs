//! The table a swarm sits round (DESIGN §13 P5-265), after the mockup
//! `docs/设计稿/P5-265-swarm页面/swarm.html`: where each seat is, and the lines drawn on it. Round
//! the table's edge runs how much of the time is gone, round each seat how many times it may still
//! speak, and along the edge who called whom, so that no line crosses a word.
use crate::chat_view::Ink;
use gpui::{Bounds, Hsla, PathBuilder, Pixels, Point, Window, fill, point, px, size};

/// The mockup's stage: how wide it is, how far out the seats are, across and down, and how large
/// the table is.
const STAGE: f32 = 662.0;
const ACROSS: f32 = 232.0;
const DOWN: f32 = 246.0;
const TABLE: f32 = 148.0;
/// How far outside the table's edge a call runs.
const OUTSIDE: f32 = 17.0;
/// The room the leader's name takes over its seat, and the others' under theirs.
const OVER: f32 = 46.0;
const UNDER: f32 = 60.0;
/// The edge, and a call's line.
const RIM: f32 = 3.0;
const CALL: f32 = 2.0;

/// How much a seat says, by how many there are: everything; its name, and more when something is
/// up; its name alone, and only then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seats {
    Full,
    Named,
    Bare,
}

impl Seats {
    pub fn of(count: usize) -> Seats {
        match count {
            0..=6 => Seats::Full,
            7..=13 => Seats::Named,
            _ => Seats::Bare,
        }
    }

    /// How wide a seat is.
    fn size(self) -> f32 {
        match self {
            Seats::Full => 70.0,
            Seats::Named => 54.0,
            Seats::Bare => 36.0,
        }
    }

    /// The room its words have.
    pub fn words(self) -> f32 {
        match self {
            Seats::Full => 132.0,
            Seats::Named => 108.0,
            Seats::Bare => 72.0,
        }
    }
}

/// The table in the room there is, in points at the base interface size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Table {
    pub seats: Seats,
    count: usize,
    pub centre: (f32, f32),
    reach: (f32, f32),
    pub radius: f32,
    /// How wide a seat is.
    pub seat: f32,
    /// By how much it differs from the mockup's.
    pub scale: f32,
}

impl Table {
    /// For `count` seats in a stage `wide` and `tall`, what is over `top` left free.
    pub fn new(count: usize, wide: f32, tall: f32, top: f32) -> Table {
        let seats = Seats::of(count);
        let free = (tall - top - OVER - UNDER - seats.size()).max(0.0);
        let scale = (wide / STAGE).min(free / 2.0 / DOWN).clamp(0.42, 1.3);
        let reach = (ACROSS * scale, DOWN * scale);
        let seat = seats.size() * (scale / 0.85).clamp(0.62, 1.0);
        let spare = (tall - top - OVER - UNDER - seat - 2.0 * reach.1).max(0.0);
        Table {
            seats,
            count,
            centre: (wide / 2.0, top + spare / 2.0 + OVER + seat / 2.0 + reach.1),
            reach,
            radius: TABLE * scale,
            seat,
            scale,
        }
    }

    /// The middle of the seat `at`, the first at the top and the others round to the right of it.
    pub fn place(&self, at: usize) -> (f32, f32) {
        let (sin, cos) = self.angle(at).to_radians().sin_cos();
        (
            self.centre.0 + self.reach.0 * cos,
            self.centre.1 + self.reach.1 * sin,
        )
    }

    /// Where the seat `at` is as seen from the middle, in degrees from the right, clockwise.
    fn angle(&self, at: usize) -> f32 {
        -90.0 + 360.0 * at as f32 / self.count.max(1) as f32
    }

    /// A call from the seat `from` to the seat `to`: from where to where it runs along the table's
    /// edge, the short way, with a little left out at each end.
    pub fn call(&self, from: usize, to: usize) -> (f32, f32) {
        let start = self.angle(from);
        let turn = (self.angle(to) - start + 540.0).rem_euclid(360.0) - 180.0;
        let gap = (turn.abs() / 4.0).min(9.0) * turn.signum();
        (start + gap, start + turn - gap)
    }
}

/// `at` degrees round `centre`, `reach` out from it.
fn on(centre: Point<Pixels>, reach: f32, at: f32) -> Point<Pixels> {
    let (sin, cos) = at.to_radians().sin_cos();
    centre + point(px(reach * cos), px(reach * sin))
}

fn disc(centre: Point<Pixels>, reach: f32, color: Hsla, window: &mut Window) {
    let reach = px(reach);
    let bounds = Bounds::new(centre - point(reach, reach), size(reach * 2.0, reach * 2.0));
    window.paint_quad(fill(bounds, color).corner_radii(reach));
}

/// A part of a circle, from `from` to `to` degrees, `thick`, its ends round.
fn arc(
    centre: Point<Pixels>,
    reach: f32,
    (from, to): (f32, f32),
    thick: f32,
    color: Hsla,
    window: &mut Window,
) {
    let steps = ((to - from).abs() / 4.0).ceil().max(2.0) as usize;
    let mut path = PathBuilder::stroke(px(thick));
    for step in 0..=steps {
        let at = on(
            centre,
            reach,
            from + (to - from) * step as f32 / steps as f32,
        );
        match step {
            0 => path.move_to(at),
            _ => path.line_to(at),
        }
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
    // Seen through, they would show where they lie over the line.
    if color.a >= 1.0 {
        for end in [from, to] {
            disc(on(centre, reach, end), thick / 2.0, color, window);
        }
    }
}

/// What the table shows beside its seats.
#[derive(Clone, Debug)]
pub struct Drawing {
    pub table: Table,
    /// How much of the time is gone, and the colour that is drawn in.
    pub gone: f32,
    pub rim: Hsla,
    /// Who called whom, as [`Table::call`] has it.
    pub calls: Vec<(f32, f32)>,
}

/// Paints the table with its lines, `origin` the stage's top left corner and `unit` what a point at
/// the base interface size measures.
pub fn paint(
    drawing: &Drawing,
    ink: Ink,
    light: bool,
    origin: Point<Pixels>,
    unit: f32,
    window: &mut Window,
) {
    let table = &drawing.table;
    let centre = origin + point(px(table.centre.0 * unit), px(table.centre.1 * unit));
    // Where the seats stand.
    let round = std::f32::consts::PI * (table.reach.0 + table.reach.1);
    let dots = (round / 8.0) as usize;
    for dot in 0..dots {
        let (sin, cos) = (std::f32::consts::TAU * dot as f32 / dots as f32).sin_cos();
        let at = point(
            px(table.reach.0 * unit * cos),
            px(table.reach.1 * unit * sin),
        );
        disc(centre + at, 0.75 * unit, ink.text.opacity(0.14), window);
    }
    let radius = table.radius * unit;
    let under = point(px(0.0), px(7.0 * unit));
    disc(centre + under, radius, gpui::black().opacity(0.16), window);
    // Lighter towards a little over the middle, as under a lamp.
    let ground = ink.ground.blend(ink.text.opacity(0.06));
    disc(centre, radius, ground, window);
    let lamp = match light {
        true => gpui::white().opacity(0.09),
        false => ink.text.opacity(0.006),
    };
    for ring in 1..10 {
        let share = ring as f32 / 10.0;
        let up = point(px(0.0), px(-0.24 * radius * share));
        disc(centre + up, radius * (1.0 - share), lamp, window);
    }
    arc(
        centre,
        radius,
        (0.0, 360.0),
        RIM * unit,
        ink.ground.blend(ink.text.opacity(0.13)),
        window,
    );
    if drawing.gone > 0.0 {
        let to = -90.0 + 360.0 * drawing.gone.min(1.0);
        arc(centre, radius, (-90.0, to), RIM * unit, drawing.rim, window);
    }
    let reach = radius + OUTSIDE * unit;
    for &(from, to) in &drawing.calls {
        let line = ink.ground.blend(ink.blue.opacity(0.45));
        arc(centre, reach, (from, to), CALL * unit, line, window);
        // Its head, on the way it goes.
        let ahead = (to - from).signum();
        let tip = on(
            centre,
            reach,
            to + ahead * 1.5 / table.radius.max(1.0) * 57.3,
        );
        let mut head = PathBuilder::stroke(px(CALL * unit));
        let back = 4.5 * unit / reach * 57.3 * ahead;
        head.move_to(on(centre, reach - 4.5 * unit, to - back));
        head.line_to(tip);
        head.line_to(on(centre, reach + 4.5 * unit, to - back));
        if let Ok(head) = head.build() {
            window.paint_path(head, ink.blue);
        }
    }
}

/// The dot that runs along each call, `t` (0 to 1) of the way.
pub fn paint_dots(
    drawing: &Drawing,
    color: Hsla,
    t: f32,
    origin: Point<Pixels>,
    unit: f32,
    window: &mut Window,
) {
    let table = &drawing.table;
    let centre = origin + point(px(table.centre.0 * unit), px(table.centre.1 * unit));
    for &(from, to) in &drawing.calls {
        let at = from + (to - from) * t;
        let reach = (table.radius + OUTSIDE) * unit;
        disc(on(centre, reach, at), 3.2 * unit, color, window);
    }
}

/// How many times a seat may still speak, as the parts of a ring round it.
#[derive(Clone, Copy, Debug)]
pub struct Turns {
    pub all: usize,
    pub left: usize,
    pub color: Hsla,
    pub used: Hsla,
}

/// Paints a seat in `bounds`: its ground, and the ring round it when `turns` says one.
pub fn paint_seat(bounds: Bounds<Pixels>, ground: Hsla, turns: Option<Turns>, window: &mut Window) {
    let wide = f32::from(bounds.size.width);
    // As the mockup draws it in 72 points.
    let unit = wide / 72.0;
    let centre = bounds.center();
    let turns = turns.filter(|turns| turns.all > 0);
    let inside = if turns.is_some() { 27.0 } else { 31.0 };
    disc(centre, inside * unit, ground, window);
    let Some(turns) = turns else { return };
    let part = 360.0 / turns.all as f32;
    let thick = if wide < 50.0 { 5.0 } else { 3.2 };
    // What is left out between two parts, less when there are many.
    let gap = (part / 3.0).min(17.0);
    for turn in 0..turns.all {
        let from = -90.0 + part * turn as f32 + gap / 2.0;
        let color = if turn < turns.left {
            turns.color
        } else {
            turns.used
        };
        arc(
            centre,
            33.0 * unit,
            (from, from + part - gap),
            thick * unit,
            color,
            window,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The leader is at the top and nobody sits on another, however many there are; in a stage as
    /// large as the mockup's the seats are where it has them.
    #[test]
    fn everybody_has_a_seat_of_their_own() {
        for count in [3, 5, 13, 25] {
            let table = Table::new(count, 662.0, 812.0, 78.0);
            let places: Vec<_> = (0..count).map(|at| table.place(at)).collect();
            assert!((places[0].0 - 331.0).abs() < 0.1, "{count}");
            assert!(places[1..].iter().all(|place| place.1 > places[0].1));
            for (at, a) in places.iter().enumerate() {
                for b in &places[at + 1..] {
                    let apart = (a.0 - b.0).hypot(a.1 - b.1);
                    assert!(apart > table.seat, "{count}: {apart}");
                }
            }
        }
        let table = Table::new(5, 662.0, 812.0, 78.0);
        assert_eq!((table.seat, table.radius), (70.0, 148.0));
        assert_eq!(table.centre.0, 331.0);
    }

    /// A call goes the short way round, whichever side it is on.
    #[test]
    fn a_call_goes_the_short_way() {
        let table = Table::new(5, 662.0, 812.0, 78.0);
        let (from, to) = table.call(0, 1);
        assert_eq!((from, to), (-81.0, -27.0));
        let (from, to) = table.call(0, 4);
        assert_eq!((from, to), (-99.0, -153.0));
        let (from, to) = table.call(4, 1);
        assert!(to > from && to - from < 180.0);
    }
}
