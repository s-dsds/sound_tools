//! The way a cable takes over the canvas: straight on where nothing stands in between, else around it.

use std::rc::Rc;
use super::seats::Seats;
use string_engine::rig::{End, CABLES};
use string_engine::Rig;
use ui_kit::{Pos, Rect};

/// The arrow in the middle of a cable, and a port.
pub const ARROW: f32 = 8.5;
pub const PORT: f32 = 4.5;
/// Room for "100 %".
const WORD: (f32, f32) = (30.0, 12.0);
/// How far beside the boxes a cable goes around them.
const AROUND: f32 = 15.0;
/// Between two cables that go the same way around.
const LANE: f32 = 9.0;

#[derive(Clone)]
pub struct Wire {
    pub path: Vec<Pos>,
    /// How far along the path each of its points is.
    along: Vec<f32>,
    /// Where the arrow is, and which way it points (length 1).
    pub arrow: Pos,
    pub way: Pos,
    /// The middle of what is written at it.
    pub word: Pos,
    /// It closes a loop.
    pub late: bool,
    /// Around all of it.
    room: Rect,
}

pub type Wires = [Option<Wire>; CABLES];

/// Points of a curve with two pulls, without the first.
fn bend(path: &mut Vec<Pos>, [a, b, c, d]: [Pos; 4], pieces: usize) {
    for i in 1..=pieces {
        let t = i as f32 / pieces as f32;
        let u = 1.0 - t;
        let weigh = |a: f32, b: f32, c: f32, d: f32| u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d;
        path.push(Pos::new(weigh(a.x, b.x, c.x, d.x), weigh(a.y, b.y, c.y, d.y)));
    }
}

/// From port to port, leaving to the right and arriving from the left.
pub fn direct(a: Pos, b: Pos) -> Vec<Pos> {
    leaning(a, b, 0.0)
}

/// The same, but with most of its way up or down at its beginning (-1) or at its end (1).
fn leaning(a: Pos, b: Pos, lean: f32) -> Vec<Pos> {
    let (dx, dy) = (b.x - a.x, (b.y - a.y).abs());
    if dx > 0.0 && dy < 0.5 {
        return vec![a, b];
    }
    let pull = if dx > 0.0 { (0.6 * dx).clamp(14.0, 90.0) } else { (36.0 - 0.2 * dx).min(70.0) };
    let (near, far) = (12.0, (0.95 * dx).max(14.0));
    let (from, to) = if lean < 0.0 { (near, far) } else if lean > 0.0 { (far, near) } else { (pull, pull) };
    let mut path = vec![a];
    bend(&mut path, [a, Pos::new(a.x + from, a.y), Pos::new(b.x - to, b.y), b], 26);
    path
}

/// Over or under whatever is in between, at the height `y`.
fn detour(a: Pos, b: Pos, y: f32) -> Vec<Pos> {
    let mut path = vec![a];
    let at = Pos::new;
    if b.x - a.x > 110.0 {
        let (from, to) = (at(a.x + 46.0, y), at(b.x - 46.0, y));
        bend(&mut path, [a, at(a.x + 24.0, a.y), at(a.x + 12.0, y), from], 14);
        bend(&mut path, [to, at(b.x - 12.0, y), at(b.x - 24.0, b.y), b], 14);
    } else {
        let (from, to) = (at(a.x - 8.0, y), at(b.x + 8.0, y));
        bend(&mut path, [a, at(a.x + 32.0, a.y), at(a.x + 32.0, y), from], 14);
        path.push(to);
        bend(&mut path, [to, at(b.x - 32.0, y), at(b.x - 32.0, b.y), b], 14);
    }
    path
}

/// How much of a path lies behind boxes, in pixels; behind the two it belongs to counts little: a curve
/// that comes out from under its own box is easy to follow.
fn hidden(path: &[Pos], seats: &Seats, own: [End; 2]) -> f32 {
    let boxes: Vec<(Rect, f32)> = seats
        .ends()
        .filter_map(|end| Some((seats.rect(end)?.inset(1.0), if own.contains(&end) { 0.1 } else { 1.0 })))
        .collect();
    let mut sum = 0.0;
    for w in path.windows(2) {
        let long = w[0].distance(w[1]);
        let pieces = (long / 8.0).ceil().max(1.0);
        for i in 0..pieces as usize {
            let t = (i as f32 + 0.5) / pieces;
            let at = Pos::new(w[0].x + t * (w[1].x - w[0].x), w[0].y + t * (w[1].y - w[0].y));
            sum += boxes.iter().filter(|(r, _)| r.contains(at)).map(|(_, weight)| weight * long / pieces).fold(0.0, f32::max);
        }
    }
    sum
}

/// What it costs that a path runs over other cables than `own`.
fn crossed(path: &[Pos], wires: &Wires, own: usize) -> f32 {
    let mut met = 0;
    for w in path.windows(2) {
        let pieces = (w[0].distance(w[1]) / 10.0).ceil().max(1.0) as usize;
        for i in 0..pieces {
            let t = i as f32 / pieces as f32;
            let at = Pos::new(w[0].x + t * (w[1].x - w[0].x), w[0].y + t * (w[1].y - w[0].y));
            met += wires.iter().enumerate().filter(|(k, w)| *k != own && w.as_ref().is_some_and(|w| w.touches(at, 6.0))).count();
        }
    }
    8.0 * met as f32
}

impl Wire {
    fn new(path: Vec<Pos>, late: bool) -> Self {
        let mut along = vec![0.0];
        for w in path.windows(2) {
            along.push(along[along.len() - 1] + w[0].distance(w[1]));
        }
        let room = path.first().map_or_else(Rect::default, |a| {
            let grow = |[l, t, r, b]: [f32; 4], p: &Pos| [l.min(p.x), t.min(p.y), r.max(p.x), b.max(p.y)];
            let [l, t, r, b] = path.iter().fold([a.x, a.y, a.x, a.y], grow);
            Rect::new(l, t, r - l, b - t)
        });
        let mut wire = Self { path, along, arrow: Pos::default(), way: Pos::new(1.0, 0.0), word: Pos::default(), late, room };
        wire.put_arrow(0.5);
        wire
    }

    pub fn length(&self) -> f32 {
        self.along.last().copied().unwrap_or(0.0)
    }

    /// The point `far` along the path.
    pub fn point(&self, far: f32) -> Pos {
        let i = self.along.partition_point(|l| *l <= far).clamp(1, self.path.len().max(2) - 1);
        let (Some(a), Some(b)) = (self.path.get(i - 1), self.path.get(i)) else { return self.path.first().copied().unwrap_or_default() };
        let long = (self.along[i] - self.along[i - 1]).max(1e-6);
        let t = ((far - self.along[i - 1]) / long).clamp(0.0, 1.0);
        Pos::new(a.x + t * (b.x - a.x), a.y + t * (b.y - a.y))
    }

    /// The piece of the path between two lengths, into `out`.
    pub fn piece(&self, from: f32, to: f32, out: &mut Vec<Pos>) {
        out.clear();
        let (from, to) = (from.max(0.0), to.min(self.length()));
        if from >= to {
            return;
        }
        out.push(self.point(from));
        let inner = self.along.partition_point(|l| *l <= from)..self.along.partition_point(|l| *l < to);
        out.extend_from_slice(self.path.get(inner).unwrap_or(&[]));
        out.push(self.point(to));
    }

    fn put_arrow(&mut self, share: f32) {
        let far = share * self.length();
        self.arrow = self.point(far);
        let (a, b) = (self.point(far - 3.0), self.point(far + 3.0));
        let long = a.distance(b);
        if long > 0.01 {
            self.way = Pos::new((b.x - a.x) / long, (b.y - a.y) / long);
        }
    }

    /// Whether it comes that near to a place.
    fn touches(&self, at: Pos, reach: f32) -> bool {
        self.room.inset(-reach).contains(at) && self.near(at).0 < reach
    }

    /// How far a place is from the cable, and how far along that is, 0..=1.
    pub fn near(&self, at: Pos) -> (f32, f32) {
        let mut best = (f32::MAX, 0.0);
        for (i, w) in self.path.windows(2).enumerate() {
            let (d, to) = (w[1] - w[0], at - w[0]);
            let long = (d.x * d.x + d.y * d.y).max(1e-6);
            let t = ((to.x * d.x + to.y * d.y) / long).clamp(0.0, 1.0);
            let off = at.distance(Pos::new(w[0].x + t * d.x, w[0].y + t * d.y));
            if off < best.0 {
                best = (off, (self.along[i] + t * long.sqrt()) / self.length().max(1e-6));
            }
        }
        best
    }
}

/// The ways found last, for as long as nothing they depend on changes.
#[derive(Default)]
pub struct Kept(Option<(Seats, [Option<(End, End)>; CABLES], Rect, Rc<Wires>)>);

impl Kept {
    pub fn wires(&mut self, seats: &Seats, rig: &Rig, canvas: Rect) -> Rc<Wires> {
        let ends = rig.cables.map(|cable| cable.map(|c| (c.from, c.to)));
        if let Some((s, e, c, wires)) = &self.0 {
            if s == seats && *e == ends && *c == canvas {
                return wires.clone();
            }
        }
        let wires = Rc::new(wires(seats, rig, canvas));
        self.0 = Some((*seats, ends, canvas, wires.clone()));
        wires
    }
}

/// The ways of all cables of a rig, and a place for the arrow of each where nothing is in front of it.
pub fn wires(seats: &Seats, rig: &Rig, canvas: Rect) -> Wires {
    let late = rig.plan().late;
    let mut wires: Wires = std::array::from_fn(|_| None);
    // Those that have to go around something, and the heights at which some do already.
    let mut around: Vec<(usize, f32, Pos, Pos)> = Vec::new();
    let mut lanes: Vec<f32> = Vec::new();
    for (i, cable) in rig.cables.iter().enumerate() {
        let Some(c) = cable else { continue };
        let Some((a, b)) = seats.port(c.from, true).zip(seats.port(c.to, false)) else { continue };
        let own = [c.from, c.to];
        // Straight on is only good if there is a place for the arrow where one looks for it.
        let judged = |path: Vec<Pos>| {
            let middle = Wire::new(path.clone(), false).arrow;
            let covered = seats.ends().filter_map(|end| seats.rect(end)).any(|r| r.inset(-ARROW).contains(middle));
            (hidden(&path, seats, own) + if covered { 100.0 } else { 0.0 }, path)
        };
        let (mut hides, mut path) = judged(direct(a, b));
        if hides > 12.0 && b.x > a.x {
            // Past the corner of what stands beside it.
            for lean in [-1.0, 1.0] {
                let other = judged(leaning(a, b, lean));
                if other.0 < hides {
                    (hides, path) = other;
                }
            }
        }
        if hides > 12.0 || late[i] {
            around.push((i, hides, a, b));
        }
        wires[i] = Some(Wire::new(path, late[i]));
    }
    // Once all others lie where they lie.
    for (i, hides, a, b) in around {
        let late = late[i];
        let own = rig.cables[i].map_or([End::Output; 2], |c| [c.from, c.to]);
        let mut best: Option<(f32, f32, Vec<Pos>)> = None;
        for (y, cost) in heights(seats, a, b, late) {
            let mut y = y;
            while lanes.iter().any(|lane| (lane - y).abs() < LANE - 1.0) {
                y += if y >= 0.5 * (a.y + b.y) { LANE } else { -LANE };
            }
            if y < canvas.y + 4.0 || y > canvas.bottom() - 4.0 || (late && (y - a.y).abs() < 30.0) {
                continue;
            }
            let way = detour(a, b, y);
            let long: f32 = way.windows(2).map(|w| w[0].distance(w[1])).sum();
            let cost = cost + hidden(&way, seats, own) + 0.03 * long + crossed(&way, &wires, i);
            if best.as_ref().is_none_or(|(least, ..)| cost < *least) {
                best = Some((cost, y, way));
            }
        }
        // What closes a loop always shows as one.
        if let Some((_, y, way)) = best.filter(|(cost, ..)| late || *cost < hides) {
            lanes.push(y);
            wires[i] = Some(Wire::new(way, late));
        }
    }
    put_arrows(&mut wires, seats);
    wires
}

/// Heights at which a cable gets around the boxes that stand between its two ends, and what is against each.
fn heights(seats: &Seats, a: Pos, b: Pos, late: bool) -> Vec<(f32, f32)> {
    let (left, right) = (a.x.min(b.x) - 20.0, a.x.max(b.x) + 20.0);
    let (top, bottom) = (a.y.min(b.y), a.y.max(b.y));
    let meets = |r: &Rect| r.right() > left && r.x < right && r.bottom() > top - 4.0 && r.y < bottom + 4.0;
    let between: Vec<Rect> = seats.ends().filter_map(|end| seats.rect(end)).filter(meets).collect();
    let under = between.iter().map(Rect::bottom).fold(bottom, f32::max) + AROUND;
    let over = between.iter().map(|r| r.y).fold(top, f32::min) - AROUND;
    if late {
        return vec![(under, 0.0), (over, 60.0), (0.5 * (top + bottom), 20.0)];
    }
    let mut all = vec![(under, 14.0), (over, 14.0), (0.5 * (top + bottom), 20.0)];
    // And close by each box that stands at a height between.
    let edges = between.iter().flat_map(|r| [r.y - AROUND, r.bottom() + AROUND]);
    all.extend(edges.filter(|y| *y > top && *y < bottom).map(|y| (y, 8.0)));
    all
}

fn put_arrows(wires: &mut Wires, seats: &Seats) {
    let boxes: Vec<Rect> = seats.ends().filter_map(|end| seats.rect(end)).collect();
    let mut taken: Vec<Pos> = Vec::new();
    // The short ones have the least choice.
    let mut order: Vec<usize> = (0..wires.len()).filter(|i| wires[*i].is_some()).collect();
    order.sort_by(|a, b| { let long = |i: &usize| wires[*i].as_ref().map_or(0.0, Wire::length); long(a).total_cmp(&long(b)) });
    for i in order {
        let Some(wire) = &mut wires[i] else { continue };
        let free = |at: Pos| {
            let behind = |r: &Rect| Rect::new(r.x - ARROW, r.y - ARROW, r.w + 2.0 * ARROW, r.h + 2.0 * ARROW).contains(at);
            !boxes.iter().any(behind) && taken.iter().all(|other| other.distance(at) > 2.0 * ARROW + 4.0)
        };
        let shares = [0.5, 0.44, 0.56, 0.38, 0.62, 0.32, 0.68, 0.26, 0.74, 0.2, 0.8, 0.14, 0.86];
        let share = shares.into_iter().find(|share| free(wire.point(share * wire.length()))).unwrap_or(0.5);
        wire.put_arrow(share);
        taken.push(wire.arrow);
    }
    // What is written at an arrow keeps clear of boxes, arrows, other words and its own cable.
    let mut words: Vec<Rect> = Vec::new();
    for i in 0..wires.len() {
        let Some(at) = wires[i].as_ref().map(|wire| wire.arrow) else { continue };
        let room = |(dx, dy): (f32, f32)| Rect::new(at.x + dx - 0.5 * WORD.0, at.y + dy - 0.5 * WORD.1, WORD.0, WORD.1);
        let crowd = |place: &(f32, f32)| {
            let r = room(*place);
            let hits = |other: &Rect| { let both = r.intersect(other); if both.w > 0.0 && both.h > 0.0 { both.w * both.h } else { 0.0 } };
            let arrow = |at: &Pos| hits(&Rect::new(at.x - ARROW, at.y - ARROW, 2.0 * ARROW, 2.0 * ARROW));
            // A steep cable may go through the end of a word and still be far from its middle.
            let spots = [-0.4, 0.0, 0.4].map(|u| Pos::new(r.center().x + u * WORD.0, r.center().y));
            let crossed = |w: &&Wire| spots.iter().any(|at| w.touches(*at, 0.5 * WORD.1));
            let lines = wires.iter().flatten().filter(crossed).count();
            let (arrows, others) = (taken.iter().map(arrow).sum::<f32>(), words.iter().map(hits).sum::<f32>());
            boxes.iter().map(hits).sum::<f32>() + 2.0 * (arrows + others) + 60.0 * lines as f32
        };
        let side = ARROW + 0.5 * WORD.0 + 1.0;
        let (up, aside) = (ARROW + 8.5, side - 2.0);
        let places = [(0.0, -up), (side, 0.0), (-side, 0.0), (0.0, up), (aside, -9.0), (-aside, -9.0), (aside, 9.0), (-aside, 9.0)];
        let best = places.into_iter().min_by(|a, b| crowd(a).total_cmp(&crowd(b))).unwrap_or_default();
        words.push(room(best));
        if let Some(wire) = &mut wires[i] {
            wire.word = room(best).center();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::seats::{cells, Scale};
    use string_engine::rig::tidy::tidy;
    use super::*;
    use string_engine::Kind;

    const CANVAS: Rect = Rect::new(200.0, 52.0, 1040.0, 372.0);

    fn laid(kind: Kind, rig: &Rig) -> (Seats, Wires) {
        let cells = cells(rig);
        let seats = Seats::of(kind, CANVAS, &Scale::of(CANVAS, &cells, Pos::default()), rig, &cells);
        let wires = wires(&seats, rig, CANVAS);
        (seats, wires)
    }

    #[test]
    fn every_arrow_of_every_rig_can_be_seen_and_taken_hold_of() {
        for kind in Kind::INSTRUMENTS {
            let shop = string_engine::rigs::rigs().iter().map(|r| r.board);
            for board in string_engine::factory_patches(kind).iter().map(|p| p.board()).chain(shop) {
                let mut rig = board.rig;
                tidy(&mut rig);
                let (seats, wires) = laid(kind, &rig);
                let arrows: Vec<Pos> = wires.iter().flatten().map(|w| w.arrow).collect();
                assert_eq!(arrows.len(), rig.cables.iter().flatten().count());
                for (i, at) in arrows.iter().enumerate() {
                    let on = seats.ends().filter_map(|end| seats.rect(end)).any(|r| r.contains(*at));
                    assert!(!on && CANVAS.contains(*at), "{kind:?} {:?}: arrow {i} at {at:?}", rig.name);
                    assert!(arrows[..i].iter().all(|b| b.distance(*at) > 2.0 * ARROW), "{kind:?} {:?}: {arrows:?}", rig.name);
                }
            }
        }
    }

    #[test]
    fn a_cable_goes_around_a_box_in_its_way() {
        let mut rig = Rig::EMPTY;
        for x in [2.0, 3.0, 4.0] {
            rig.add("fuzz", x, 1.0);
        }
        for (from, to) in [(End::Box(0), End::Box(1)), (End::Box(0), End::Box(2)), (End::Box(2), End::Box(0))] {
            rig.connect(from, to, 1.0);
        }
        let (seats, wires) = laid(Kind::Roots, &rig);
        for i in 0..3 {
            let wire = wires[i].as_ref().unwrap();
            let c = rig.cables[i].unwrap();
            assert!(hidden(&wire.path, &seats, [c.from, c.to]) < 1.0, "cable {i}");
            assert_eq!(wire.late, i == 2);
        }
        assert_eq!(wires[0].as_ref().unwrap().path.len(), 2, "straight on");
        assert!(wires[2].as_ref().unwrap().way.x < 0.0, "a loop goes back");
    }

    #[test]
    fn ways_are_looked_for_again_only_when_something_moves() {
        let mut rig = Rig::EMPTY;
        rig.add("fuzz", 2.0, 1.0);
        rig.add("fuzz", 3.0, 1.0);
        rig.connect(End::Box(0), End::Box(1), 1.0);
        let (mut seats, _) = laid(Kind::Roots, &rig);
        let mut kept = Kept::default();
        let first = kept.wires(&seats, &rig, CANVAS);
        rig.cables[0].as_mut().unwrap().gain = 0.3;
        assert!(Rc::ptr_eq(&first, &kept.wires(&seats, &rig, CANVAS)), "a level moves no cable");
        seats.boxes[1].as_mut().unwrap().y += 40.0;
        let moved = kept.wires(&seats, &rig, CANVAS);
        assert!(moved[0].as_ref().unwrap().path.last() == seats.port(End::Box(1), false).as_ref());
        rig.connect(End::Box(1), End::Output, 1.0);
        assert_eq!(kept.wires(&seats, &rig, CANVAS).iter().flatten().count(), 2);
    }

    #[test]
    fn a_piece_of_a_cable_begins_and_ends_where_it_should() {
        let wire = Wire::new(vec![Pos::new(0.0, 0.0), Pos::new(10.0, 0.0), Pos::new(10.0, 10.0)], false);
        let mut out = Vec::new();
        wire.piece(5.0, 15.0, &mut out);
        assert_eq!(out, [Pos::new(5.0, 0.0), Pos::new(10.0, 0.0), Pos::new(10.0, 5.0)]);
        wire.piece(30.0, 40.0, &mut out);
        assert!(out.is_empty());
        assert_eq!(wire.near(Pos::new(12.0, 5.0)), (2.0, 0.75));
        // A cable without length does no harm.
        let dot = Wire::new(vec![Pos::default(); 2], true);
        assert!(dot.arrow == Pos::default() && dot.near(Pos::new(3.0, 4.0)).0 == 5.0);
        dot.piece(0.0, 1.0, &mut out);
    }
}
