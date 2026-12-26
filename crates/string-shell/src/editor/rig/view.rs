//! The rig as it stands on the canvas in this frame, and what lies under the pointer.

use super::edit::{self, Places};
use super::seats::{cells, Cells, Scale, Seats};
use super::wires::{Kept, Wires, ARROW};
use crate::editor::Ctx;
use std::rc::Rc;
use string_engine::rig::{End, Plan, BOXES};
use string_engine::Rig;
use ui_kit::{Pos, Rect};

/// How near a port the pointer takes hold of it, and how near a plug snaps in.
const REACH: f32 = 9.0;
const SNAP: f32 = 34.0;
/// The same for a cable.
const LINE: f32 = 6.0;

/// What the pointer is over.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Under {
    #[default]
    Nothing,
    /// Where a cable starts (`out`) or arrives.
    Port { end: End, out: bool },
    /// The arrow of a cable.
    Arrow(usize),
    /// A cable, 0..=1 of its way along.
    Cable(usize, f32),
    /// The lamp that switches a box.
    Lamp(u8),
    Box(u8),
}

pub struct View {
    pub canvas: Rect,
    pub scale: Scale,
    /// Where the boxes belong, by the rig.
    pub cells: Cells,
    /// Where they are drawn now.
    pub seats: Seats,
    pub wires: Rc<Wires>,
    pub plan: Plan,
    pub rig: Rig,
}

/// The switch of a box.
pub fn lamp_in(r: Rect) -> Rect {
    Rect::new(r.right() - 22.0, r.y + 2.0, 20.0, 20.0)
}

/// Boxes that are in the hand, and how far they have been moved.
pub struct Moved {
    pub places: Places,
    pub by: Pos,
}

impl View {
    /// `at`: where the boxes are on their way. `kept`: the ways of the cables as the rig is, and with
    /// what is in the hand.
    pub fn new(ctx: &Ctx, canvas: Rect, pan: Pos, at: &Cells, moved: Option<Moved>, kept: &mut [Kept; 2]) -> Self {
        let rig = ctx.doc.rig;
        let cells = cells(&rig);
        let scale = Scale::of(canvas, &cells, pan);
        let still = Seats::of(ctx.kind, canvas, &scale, &rig, at);
        let mut it = Self { canvas, scale, cells, seats: still, wires: kept[0].wires(&still, &rig, canvas), plan: rig.plan(), rig };
        if let Some(Moved { places, by }) = moved {
            for b in edit::each(places) {
                if let Some(r) = &mut it.seats.boxes[b] {
                    (r.x, r.y) = (r.x + by.x, r.y + by.y);
                }
            }
            // Only the cables of what is in the hand follow it: the others would dodge it, and nothing
            // could be dropped on them.
            let inside = |end: End| matches!(end, End::Box(b) if edit::has(places, b.into()));
            let follows = kept[1].wires(&it.seats, &rig, canvas);
            let held = |i: usize| rig.cables[i].is_some_and(|c| inside(c.from) || inside(c.to));
            it.wires = Rc::new(std::array::from_fn(|i| if held(i) { follows[i].clone() } else { it.wires[i].clone() }));
        }
        it
    }

    pub fn lamp(&self, place: usize) -> Option<Rect> {
        self.seats.boxes.get(place).copied().flatten().map(lamp_in)
    }

    pub fn under(&self, at: Pos) -> Under {
        // Arrows and ports are close to each other: the nearer one counts.
        let mut best: Option<(f32, Under)> = None;
        let mut near = |far: f32, reach: f32, what: Under| {
            let share = far / reach;
            if share <= 1.0 && best.is_none_or(|(least, _)| share < least) {
                best = Some((share, what));
            }
        };
        for (i, wire) in self.wires.iter().enumerate() {
            if let Some(wire) = wire {
                near(at.distance(wire.arrow), ARROW + 3.0, Under::Arrow(i));
            }
        }
        for end in self.seats.ends() {
            for out in [true, false] {
                if let Some(port) = self.seats.port(end, out) {
                    near(at.distance(port), REACH, Under::Port { end, out });
                }
            }
        }
        if let Some((_, what)) = best {
            return what;
        }
        // The last one is drawn on top.
        for i in (0..BOXES).rev() {
            if self.lamp(i).is_some_and(|r| r.contains(at)) {
                return Under::Lamp(i as u8);
            }
            if self.seats.boxes[i].is_some_and(|r| r.contains(at)) {
                return Under::Box(i as u8);
            }
        }
        if self.seats.ends().any(|end| self.seats.rect(end).is_some_and(|r| r.contains(at))) {
            return Under::Nothing;
        }
        self.cable_near(at, LINE, |_| true).map_or(Under::Nothing, |(i, share)| Under::Cable(i, share))
    }

    /// The cable next to a place, not further than `reach`, and how far along.
    pub fn cable_near(&self, at: Pos, reach: f32, fits: impl Fn(usize) -> bool) -> Option<(usize, f32)> {
        let all = self.wires.iter().enumerate().filter_map(|(i, wire)| wire.as_ref().map(|wire| (i, wire.near(at))));
        let near = all.filter(|(i, (far, _))| *far <= reach && fits(*i));
        near.min_by(|a, b| a.1 .0.total_cmp(&b.1 .0)).map(|(i, (_, share))| (i, share))
    }

    /// Where the plug in the hand goes in, if it is let go of here.
    pub fn socket(&self, cord: edit::Cord, at: Pos) -> Option<End> {
        let near = |end: &End| {
            let port = self.seats.port(*end, !cord.from)?;
            // Anywhere on the thing will do.
            let on = self.seats.rect(*end).is_some_and(|r| r.contains(at));
            Some(if on { 0.0 } else { port.distance(at) }).filter(|far| *far <= SNAP)
        };
        let fits = |end: &End| edit::would_loop(&self.rig, cord, *end).is_some();
        let all = self.seats.ends().filter(fits).filter_map(|end| near(&end).map(|far| (far, end)));
        all.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, end)| end)
    }

    /// The boxes that a rectangle touches.
    pub fn within(&self, band: Rect) -> Places {
        let touches = |r: &Rect| r.x < band.right() && band.x < r.right() && r.y < band.bottom() && band.y < r.bottom();
        (0..BOXES).filter(|i| self.seats.boxes[*i].as_ref().is_some_and(touches)).fold(0, |all, i| all | edit::one(i))
    }
}
