//! Editing an LFO's curve, apart from drawing it.

use bass_engine::patch::{Curve, Point, POINTS};
use ui_kit::{Pos, Rect};

/// How close to a point the pointer has to be, in pixels.
const NEAR: f32 = 9.0;
/// Points nearer than this cannot be told apart.
const LEAST: f32 = 1e-4;

/// Grids to snap to: lines across one cycle. 0: free.
pub const GRIDS: [(&str, usize); 6] = [("Free", 0), ("Grid 4", 4), ("Grid 6", 6), ("Grid 8", 8), ("Grid 12", 12), ("Grid 16", 16)];

pub fn snap(v: f32, grid: usize) -> f32 {
    if grid == 0 { v } else { (v * grid as f32).round() / grid as f32 }
}

pub fn place(rect: Rect, p: &Point) -> Pos {
    Pos::new(rect.x + rect.w * p.x, rect.bottom() - rect.h * p.y)
}

/// Where the pointer is on the curve's own scale.
pub fn read(rect: Rect, at: Pos) -> (f32, f32) {
    (((at.x - rect.x) / rect.w.max(1.0)).clamp(0.0, 1.0), ((rect.bottom() - at.y) / rect.h.max(1.0)).clamp(0.0, 1.0))
}

/// The point under the pointer: the nearest one, if any is near.
pub fn point_at(curve: &Curve, rect: Rect, at: Pos) -> Option<usize> {
    let near = |p: &Point| place(rect, p).distance(at);
    let (i, d) = curve.0.iter().enumerate().map(|(i, p)| (i, near(p))).min_by(|a, b| a.1.total_cmp(&b.1))?;
    (d <= NEAR).then_some(i)
}

/// The line at `x`, by the point it starts from.
pub fn line_at(curve: &Curve, x: f32) -> Option<usize> {
    let p = &curve.0;
    (0..p.len().checked_sub(1)?).rev().find(|&i| p[i].x <= x && p[i + 1].x > p[i].x)
}

/// Adds a point; returns which it is, or None when there is no room.
pub fn add(curve: &mut Curve, x: f32, y: f32) -> Option<usize> {
    if curve.0.len() >= POINTS || !(LEAST..=1.0 - LEAST).contains(&x) {
        return None;
    }
    let at = curve.0.iter().position(|p| p.x > x).unwrap_or(curve.0.len());
    if at == 0 {
        return None;
    }
    curve.0.insert(at, Point { x, y: y.clamp(0.0, 1.0), bend: 0.0 });
    // A line cut in two loses its bend, or the shape would jump.
    curve.0[at - 1].bend = 0.0;
    Some(at)
}

/// Removes a point, unless it is an end.
pub fn remove(curve: &mut Curve, i: usize) -> bool {
    let inside = i > 0 && i + 1 < curve.0.len();
    if inside {
        curve.0.remove(i);
    }
    inside
}

/// Moves a point; it stays between its neighbours, and the ends stay at the ends.
pub fn move_to(curve: &mut Curve, i: usize, x: f32, y: f32) {
    let last = curve.0.len().saturating_sub(1);
    let Some(p) = curve.0.get(i) else { return };
    let x = if i == 0 || i == last { p.x } else { x.clamp(curve.0[i - 1].x, curve.0[i + 1].x) };
    let p = &mut curve.0[i];
    (p.x, p.y) = (x, y.clamp(0.0, 1.0));
}

/// Bends the line that starts at point `i`: `up` moves its middle up, whichever way it goes.
pub fn bend_by(curve: &mut Curve, i: usize, up: f32) {
    let rises = match (curve.0.get(i), curve.0.get(i + 1)) {
        (Some(a), Some(b)) => b.y >= a.y,
        _ => return,
    };
    let p = &mut curve.0[i];
    p.bend = (p.bend + if rises { up } else { -up }).clamp(-1.0, 1.0);
}

/// Upside down.
pub fn invert(curve: &mut Curve) {
    curve.0.iter_mut().for_each(|p| p.y = 1.0 - p.y);
}

/// Back to front.
pub fn reverse(curve: &mut Curve) {
    let old = std::mem::take(&mut curve.0);
    let n = old.len();
    // A line keeps its shape when its bend changes sides with it.
    curve.0 = (0..n).map(|k| Point { x: 1.0 - old[n - 1 - k].x, y: old[n - 1 - k].y, bend: if k + 1 < n { -old[n - 2 - k].bend } else { 0.0 } }).collect();
}

/// The ready-made shapes, in the order of their buttons.
pub const SHAPES: [&str; 9] = ["Sine", "Triangle", "Ramp down", "Ramp up", "Square", "Yoi", "Stairs", "Pluck", "Random"];

/// Shape `i` of [`SHAPES`]; `seed` makes the random one.
pub fn shape(i: usize, seed: u64) -> Curve {
    match i {
        0 => Curve::sine(),
        1 => Curve::triangle(),
        2 => Curve::saw_down(),
        3 => Curve::saw_up(),
        4 => Curve::square(),
        5 => Curve::mouth(),
        6 => stairs(&[0.0, 0.25, 0.5, 0.75, 1.0, 0.66, 0.33, 0.0]),
        7 => Curve(vec![Point { x: 0.0, y: 1.0, bend: 0.6 }, Point { x: 1.0, y: 0.0, bend: 0.0 }]),
        _ => {
            let mut x = seed | 1;
            let levels: [f32; 8] = std::array::from_fn(|_| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                ((x >> 40) as f32 / (1u64 << 24) as f32 * 100.0).round() / 100.0
            });
            stairs(&levels)
        }
    }
}

fn stairs(levels: &[f32]) -> Curve {
    let n = levels.len() as f32;
    Curve(levels.iter().enumerate().flat_map(|(i, &y)| [i as f32 / n, (i + 1) as f32 / n].map(|x| Point { x, y, bend: 0.0 })).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECT: Rect = Rect::new(100.0, 100.0, 400.0, 200.0);

    fn sane(curve: &Curve) -> bool {
        let mut c = curve.clone();
        c.sanitize();
        c == *curve
    }

    #[test]
    fn a_point_added_can_be_found_moved_and_removed() {
        let mut c = Curve::saw_up();
        let i = add(&mut c, 0.5, 0.9).unwrap();
        assert_eq!(i, 1);
        assert_eq!(point_at(&c, RECT, Pos::new(303.0, 118.0)), Some(1));
        assert_eq!(point_at(&c, RECT, Pos::new(303.0, 200.0)), None);
        move_to(&mut c, 1, 7.0, -3.0);
        assert_eq!((c.0[1].x, c.0[1].y), (1.0, 0.0), "held between its neighbours");
        move_to(&mut c, 0, 0.5, 0.5);
        assert_eq!((c.0[0].x, c.0[0].y), (0.0, 0.5), "an end only goes up and down");
        assert!(remove(&mut c, 1) && !remove(&mut c, 0) && !remove(&mut c, 1) && !remove(&mut c, 9));
        assert!(sane(&c));
    }

    #[test]
    fn there_is_a_limit_and_the_ends_cannot_be_doubled() {
        let mut c = Curve::triangle();
        assert_eq!((add(&mut c, 0.0, 0.5), add(&mut c, 1.0, 0.5)), (None, None));
        while add(&mut c, 0.3, 0.5).is_some() {}
        assert_eq!(c.0.len(), POINTS);
        assert!(sane(&c));
    }

    #[test]
    fn pulling_a_line_up_raises_its_middle_whichever_way_it_goes() {
        for c in [Curve::saw_up(), Curve::saw_down()] {
            let mut bent = c.clone();
            bend_by(&mut bent, line_at(&c, 0.5).unwrap(), 0.4);
            assert!(bent.eval(0.5) > c.eval(0.5) + 0.05);
            bend_by(&mut bent, 0, 99.0);
            assert!(sane(&bent));
        }
        bend_by(&mut Curve(Vec::new()), 0, 1.0);
    }

    #[test]
    fn turning_a_curve_over_or_round_gives_its_mirror_image() {
        let c = Curve::mouth();
        let (mut upside, mut back) = (c.clone(), c.clone());
        invert(&mut upside);
        reverse(&mut back);
        for i in 1..100 {
            let x = i as f32 / 100.0;
            assert!((upside.eval(x) - (1.0 - c.eval(x))).abs() < 1e-4, "{x}");
            assert!((back.eval(x) - c.eval(1.0 - x)).abs() < 1e-4, "{x}");
        }
        reverse(&mut back);
        assert!(back.0.iter().zip(&c.0).all(|(a, b)| (a.x - b.x).abs() < 1e-5 && (a.y, a.bend) == (b.y, b.bend)));
    }

    #[test]
    fn every_shape_is_in_order_and_random_ones_differ() {
        for i in 0..SHAPES.len() {
            assert!(sane(&shape(i, 5)), "{}", SHAPES[i]);
        }
        assert_ne!(shape(8, 1), shape(8, 2));
    }

    #[test]
    fn odd_curves_are_no_trouble() {
        for mut c in [Curve(Vec::new()), Curve(vec![Point { x: 0.5, y: 0.5, bend: 0.0 }])] {
            assert_eq!(line_at(&c, 0.7), None);
            point_at(&c, RECT, Pos::new(0.0, 0.0));
            move_to(&mut c, 0, 0.1, 0.1);
            invert(&mut c);
            reverse(&mut c);
            remove(&mut c, 0);
        }
        assert_eq!((snap(0.49, 4), snap(0.49, 0)), (0.5, 0.49));
        assert_eq!(read(Rect::default(), Pos::new(5.0, 5.0)).0, 1.0);
    }

    #[test]
    fn a_line_is_found_also_beside_a_jump() {
        let c = Curve::square();
        assert_eq!((line_at(&c, 0.25), line_at(&c, 0.5), line_at(&c, 1.0)), (Some(0), Some(2), Some(2)));
    }
}
