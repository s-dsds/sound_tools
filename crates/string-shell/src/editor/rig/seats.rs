//! Where everything stands on the canvas. A rig counts in boxes: columns from 1, rows from 0. The canvas
//! shows six by three of them at their full size, moves closer together for more, and what is still too
//! wide is reached by pulling at the canvas.

use string_engine::rig::tidy::{tidy, COLUMNS, ROWS};
use string_engine::rig::{End, BOXES, INPUTS};
use string_engine::{Kind, Rig};
use ui_kit::{Pos, Rect};

/// From one box to the next, at most and at least.
const WIDE: Pos = Pos::new(150.0, 116.0);
const NARROW: Pos = Pos::new(114.0, 90.0);
/// The strings at the left and the way out at the right.
const END_W: f32 = 52.0;
const END_H: f32 = 64.0;
/// Free at the walls, and below for the way back of loops.
const WALL: f32 = 12.0;
const BELOW: f32 = 26.0;
/// Free places are found on a grid of half a box.
const HALF: f32 = 0.5;

/// Column and row of every box.
pub type Cells = [Option<(f32, f32)>; BOXES];

/// Where the boxes are to stand. Files may have them all on one heap: then they stand in order until
/// somebody moves them.
pub fn cells(rig: &Rig) -> Cells {
    let of = |rig: &Rig| rig.boxes.map(|b| b.map(|b| (b.x, b.y)));
    let at = of(rig);
    let there: Vec<_> = at.iter().flatten().collect();
    let heap = there.iter().enumerate().any(|(i, a)| there[..i].iter().any(|b| (a.0 - b.0).abs() < 0.3 && (a.1 - b.1).abs() < 0.3));
    if !heap {
        return at;
    }
    let mut tidied = *rig;
    tidy(&mut tidied);
    of(&tidied)
}

/// From boxes to pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scale {
    /// Where column 0, row 0 is.
    origin: Pos,
    pitch: Pos,
}

impl Scale {
    /// So that all boxes are to be seen, if they are not too far apart. `pan`: how far the user has pulled
    /// the canvas.
    pub fn of(canvas: Rect, cells: &Cells, pan: Pos) -> Self {
        let span = |of: fn(&(f32, f32)) -> f32, from: f32, to: f32| {
            let at = cells.iter().flatten().map(of);
            at.fold((from, to), |(from, to), v| (from.min(v), to.max(v)))
        };
        let (left, right) = span(|c| c.0, 1.0, COLUMNS as f32);
        let (top, bottom) = span(|c| c.1, 0.0, ROWS as f32 - 1.0);
        let room = Pos::new(canvas.w - 2.0 * (END_W + 2.0 * WALL), canvas.h - WALL - BELOW);
        let pitch = Pos::new(
            (room.x / (right - left + 1.0)).clamp(NARROW.x, WIDE.x),
            (room.y / (bottom - top + 1.0)).clamp(NARROW.y, WIDE.y),
        );
        let middle = Pos::new(canvas.center().x, canvas.y + WALL + 0.5 * room.y);
        let origin = Pos::new(middle.x - 0.5 * (left + right) * pitch.x, middle.y - 0.5 * (top + bottom) * pitch.y);
        Self { origin: Pos::new((origin.x + pan.x).round(), (origin.y + pan.y).round()), pitch }
    }

    /// The size of a box.
    pub fn size(&self) -> (f32, f32) {
        let gap = (0.21 * self.pitch.x).clamp(25.0, 32.0);
        ((self.pitch.x - gap).round(), (self.pitch.y - 24.0).clamp(66.0, 80.0).round())
    }

    pub fn at(&self, (x, y): (f32, f32)) -> Pos {
        Pos::new(self.origin.x + x * self.pitch.x, self.origin.y + y * self.pitch.y)
    }

    pub fn rect(&self, cell: (f32, f32)) -> Rect {
        let (at, (w, h)) = (self.at(cell), self.size());
        Rect::new((at.x - 0.5 * w).round(), (at.y - 0.5 * h).round(), w, h)
    }

    /// The other way round.
    pub fn cell(&self, at: Pos) -> (f32, f32) {
        ((at.x - self.origin.x) / self.pitch.x, (at.y - self.origin.y) / self.pitch.y)
    }

    /// On the grid.
    pub fn snapped(&self, at: Pos) -> (f32, f32) {
        let (x, y) = self.cell(at);
        ((x / HALF).round() * HALF, (y / HALF).round() * HALF)
    }
}

/// Everything a cable can end at, in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seats {
    pub boxes: [Option<Rect>; BOXES],
    /// The strings, and the microphone in front of them.
    pub inputs: [Option<Rect>; INPUTS],
    pub output: Rect,
}

/// The row an end stands in: that of the box it is plugged to first.
fn row_of(rig: &Rig, at: &[Option<Pos>; BOXES], end: End, or: f32) -> f32 {
    let other = |a: End, b: End| if a == end { Some(b) } else if b == end { Some(a) } else { None };
    let boxes = rig.cables.iter().flatten().filter_map(|c| match other(c.from, c.to) {
        Some(End::Box(b)) => at[usize::from(b)].map(|at| (c.gain, at.y)),
        _ => None,
    });
    boxes.reduce(|a, b| if b.0 > a.0 { b } else { a }).map_or(or, |(_, y)| y)
}

impl Seats {
    pub fn of(kind: Kind, canvas: Rect, scale: &Scale, rig: &Rig, cells: &Cells) -> Self {
        let boxes = cells.map(|cell| cell.map(|cell| scale.rect(cell)));
        let at = boxes.map(|b| b.map(|r| r.center()));
        let middle = scale.at((0.0, 1.0)).y;
        let seat = |x: f32, y: f32| {
            let y = y.clamp(canvas.y + 0.5 * END_H + 4.0, canvas.bottom() - 0.5 * END_H - 4.0);
            Rect::new(x, (y - 0.5 * END_H).round(), END_W, END_H)
        };
        let mut strings = row_of(rig, &at, End::Input(0), middle);
        let mut microphone = None;
        // Elsewhere it is the plain cable of the strings once more: only of interest where a rig uses it.
        if kind == Kind::Upright || rig.cables.iter().flatten().any(|c| c.from == End::Input(1)) {
            let mut y = row_of(rig, &at, End::Input(1), strings + WIDE.y);
            if (y - strings).abs() < END_H + 8.0 {
                strings = 0.5 * (y + strings) - 0.5 * END_H - 6.0;
                y = strings + END_H + 12.0;
            }
            microphone = Some(seat(canvas.x + WALL, y));
        }
        let output = seat(canvas.right() - WALL - END_W, row_of(rig, &at, End::Output, middle));
        Self { boxes, inputs: [Some(seat(canvas.x + WALL, strings)), microphone], output }
    }

    pub fn rect(&self, end: End) -> Option<Rect> {
        match end {
            End::Input(i) => self.inputs.get(usize::from(i)).copied().flatten(),
            End::Box(b) => self.boxes.get(usize::from(b)).copied().flatten(),
            End::Output => Some(self.output),
        }
    }

    /// Where a cable leaves something (`out`) or arrives at it.
    pub fn port(&self, end: End, out: bool) -> Option<Pos> {
        let there = if out { end != End::Output } else { !matches!(end, End::Input(_)) };
        let r = self.rect(end).filter(|_| there)?;
        Some(Pos::new(if out { r.right() } else { r.x }, r.center().y))
    }

    /// All ends there are.
    pub fn ends(&self) -> impl Iterator<Item = End> + '_ {
        let inputs = (0..INPUTS).filter(|i| self.inputs[*i].is_some()).map(|i| End::Input(i as u8));
        let boxes = (0..BOXES).filter(|i| self.boxes[*i].is_some()).map(|i| End::Box(i as u8));
        inputs.chain(boxes).chain([End::Output])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use string_engine::Board;

    const CANVAS: Rect = Rect::new(200.0, 52.0, 1040.0, 372.0);

    fn seats(kind: Kind, rig: &Rig) -> Seats {
        let cells = cells(rig);
        Seats::of(kind, CANVAS, &Scale::of(CANVAS, &cells, Pos::default()), rig, &cells)
    }

    #[test]
    fn whatever_is_in_order_fits_without_pulling() {
        for kind in Kind::INSTRUMENTS {
            let shop = string_engine::rigs::rigs().iter().map(|r| r.board);
            for board in string_engine::factory_patches(kind).iter().map(|p| p.board()).chain(shop) {
                let mut rig = board.rig;
                tidy(&mut rig);
                let s = seats(kind, &rig);
                let all: Vec<Rect> = s.ends().filter_map(|end| s.rect(end)).collect();
                for (i, r) in all.iter().enumerate() {
                    assert!(r.x >= CANVAS.x && r.y >= CANVAS.y && r.right() <= CANVAS.right() && r.bottom() <= CANVAS.bottom(), "{r:?}");
                    let apart = |o: &Rect| r.right() < o.x - 8.0 || o.right() < r.x - 8.0 || r.bottom() < o.y - 5.0 || o.bottom() < r.y - 5.0;
                    assert!(all[..i].iter().all(apart), "{kind:?} {:?} {all:?}", rig.name);
                }
            }
        }
    }

    #[test]
    fn moving_a_box_within_the_field_moves_no_other() {
        let mut rig = Board::EMPTY.rig;
        rig.add("fuzz", 3.5, 1.0);
        rig.add("room", 4.5, 1.0);
        let before = seats(Kind::Roots, &rig);
        rig.boxes[0].as_mut().unwrap().x = 1.0;
        let after = seats(Kind::Roots, &rig);
        assert_eq!(before.boxes[1], after.boxes[1]);
    }

    #[test]
    fn a_heap_from_a_file_is_put_in_order() {
        let mut rig = Rig::straight();
        for _ in 0..12 {
            rig.add("tape_echo", 0.0, 0.0);
        }
        let s = seats(Kind::Upright, &rig);
        let mut at: Vec<(i32, i32)> = s.boxes.iter().flatten().map(|r| (r.x as i32, r.y as i32)).collect();
        at.dedup();
        assert_eq!(at.len(), 12);
        rig.boxes[0].as_mut().unwrap().x = f32::MAX;
        assert!(seats(Kind::Upright, &rig.sanitized()).boxes[1].is_some());
    }

    #[test]
    fn pixels_and_boxes_are_the_same_place() {
        let scale = Scale::of(CANVAS, &[None; BOXES], Pos::new(12.0, -7.0));
        for cell in [(1.0, 0.0), (3.5, 1.5), (6.0, 2.0)] {
            assert_eq!(scale.snapped(scale.at(cell)), cell);
            assert_eq!(scale.snapped(scale.at(cell) + Pos::new(20.0, 15.0)), cell);
        }
    }
}
