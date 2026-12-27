//! The plane the boxes stand on: where each box and cable is in pixels, and what is under the pointer.

use hum_screen::{Cells, Font, Rect};
use hum_song::{Cable, CableId, CableKind, Machine, MachineId, Song};

/// How far from its line a cable still takes a click, in pixels.
const REACH: f32 = 6.0;
/// How wide the edge of a box is from which one pulls a cable.
const EDGE: i32 = 7;
/// Between the lines of cables that join the same two boxes.
const APART: f32 = 16.0;

/// A part of the plane as it lies on the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Plane {
    /// The pixels it is seen through. Its corner lies on a text cell.
    pub area: Rect,
    /// The place of the plane at the upper left corner.
    pub scroll: (i32, i32),
    pub small: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    /// `edge`: on the strip from which a cable is pulled.
    Box { machine: MachineId, edge: bool },
    /// `arrow`: on the arrow in its middle.
    Cable { cable: CableId, arrow: bool },
    Ground,
}

/// A cable as a line from the edge of one box to the edge of another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wire {
    pub id: CableId,
    pub from: (f32, f32),
    pub to: (f32, f32),
    /// Where its arrow is: in the middle, or where no box and no other arrow covers it.
    pub arrow: (f32, f32),
}

impl Wire {
    fn new(id: CableId, from: (f32, f32), to: (f32, f32)) -> Self {
        let wire = Self { id, from, to, arrow: from };
        Self { arrow: wire.at(0.5), ..wire }
    }

    /// A share of the way.
    pub fn at(&self, t: f32) -> (f32, f32) {
        (self.from.0 + (self.to.0 - self.from.0) * t, self.from.1 + (self.to.1 - self.from.1) * t)
    }

    pub fn length(&self) -> f32 {
        (self.to.0 - self.from.0).hypot(self.to.1 - self.from.1)
    }

    pub fn distance(&self, x: f32, y: f32) -> f32 {
        let (dx, dy) = (self.to.0 - self.from.0, self.to.1 - self.from.1);
        let square = dx * dx + dy * dy;
        let t = if square > 0.0 { (((x - self.from.0) * dx + (y - self.from.1) * dy) / square).clamp(0.0, 1.0) } else { 0.0 };
        (x - self.from.0 - t * dx).hypot(y - self.from.1 - t * dy)
    }
}

impl Plane {
    /// Boxes are measured in units of the plane: cells of the tall font when it is shown large.
    pub const BOX: (i32, i32) = (18, 4);

    pub fn font(&self) -> Font {
        if self.small { Font::Dense } else { Font::Tall }
    }

    /// Columns and rows of a box in the font it is drawn in.
    fn size(&self) -> (i32, i32) {
        if self.small { (11, 4) } else { Self::BOX }
    }

    /// Columns on the screen for columns of the plane. The font is as wide in both steps, so small boxes have to
    /// come closer together.
    fn col(&self, col: i32) -> i32 {
        if self.small { (col * 5).div_euclid(8) } else { col }
    }

    /// The cells of a machine's box, in [`Plane::font`].
    pub fn cells(&self, place: (i32, i32)) -> Cells {
        let (cols, rows) = self.size();
        let (left, top) = (self.area.x / 8, self.area.y / self.font().height());
        Cells::new(left + self.col(place.0) - self.col(self.scroll.0), top + place.1 - self.scroll.1, cols, rows)
    }

    /// The pixels inside the line around a box.
    pub fn outline(&self, place: (i32, i32)) -> Rect {
        let (cells, height) = (self.cells(place), self.font().height());
        let whole = cells.pixels(self.font());
        // Where the lines of a frame run in their cells.
        Rect::new(whole.x + 3, whole.y + height / 2 - 1, (cells.cols - 1) * 8 + 1, (cells.rows - 1) * height + 1)
    }

    /// The place of the plane under a pixel.
    pub fn place_at(&self, x: i32, y: i32) -> (i32, i32) {
        let (dx, dy) = ((x - self.area.x).div_euclid(8), (y - self.area.y).div_euclid(self.font().height()));
        let col = if self.small { ((self.col(self.scroll.0) + dx) * 8).div_euclid(5) } else { self.scroll.0 + dx };
        (col, self.scroll.1 + dy)
    }

    /// What of the plane is seen, in its units.
    pub fn seen(&self) -> (i32, i32) {
        let cols = self.area.w / 8;
        (if self.small { cols * 8 / 5 } else { cols }, self.area.h / self.font().height())
    }

    /// Scrolls just as far as it takes to see the whole box.
    pub fn reveal(&mut self, place: (i32, i32)) {
        let (cols, rows) = self.seen();
        let (width, height) = (Self::BOX.0 + 1, Self::BOX.1 + 1);
        self.scroll.0 = self.scroll.0.max(place.0 + width - cols).min(place.0 - 1);
        self.scroll.1 = self.scroll.1.max(place.1 + height - rows).min(place.1 - 1);
    }

    /// Scrolls so that the middle of all boxes is in the middle of what is seen.
    pub fn center(&mut self, song: &Song) {
        let places = || song.machines.iter().map(|m| m.place);
        let (Some(left), Some(right)) = (places().map(|p| p.0).min(), places().map(|p| p.0).max()) else { return };
        let (Some(top), Some(bottom)) = (places().map(|p| p.1).min(), places().map(|p| p.1).max()) else { return };
        let (cols, rows) = self.seen();
        self.scroll = ((left + right + Self::BOX.0 - cols).div_euclid(2), (top + bottom + Self::BOX.1 - rows).div_euclid(2));
    }

    /// True if every box can be seen at once.
    pub fn holds(&self, song: &Song) -> bool {
        song.machines.iter().all(|m| self.area.covers(self.outline(m.place)))
    }

    /// Every cable as a line. Those between the same two boxes lie side by side.
    pub fn wires(&self, song: &Song) -> Vec<Wire> {
        let pair = |cable: &Cable| (cable.from.min(cable.to), cable.from.max(cable.to));
        let mut wires = Vec::with_capacity(song.cables.len());
        for (at, cable) in song.cables.iter().enumerate() {
            let (Some(from), Some(to)) = (song.machine(cable.from), song.machine(cable.to)) else { continue };
            let same = |other: &&Cable| pair(other) == pair(cable);
            let (all, before) = (song.cables.iter().filter(same).count(), song.cables[..at].iter().filter(same).count());
            let aside = (before as f32 - (all - 1) as f32 / 2.0) * APART * if self.small { 0.6 } else { 1.0 };
            wires.push(self.wire(cable, from, to, aside));
        }
        self.place_arrows(song, &mut wires);
        wires
    }

    fn place_arrows(&self, song: &Song, wires: &mut [Wire]) {
        let mut taken: Vec<Rect> = song.machines.iter().map(|m| self.outline(m.place).inset(-3)).collect();
        for wire in wires {
            // From the middle to both ends, as long as there is room beside the end.
            let steps = (0..29).map(|i| 0.5 + if i % 2 == 0 { -0.03 } else { 0.03 } * ((i + 1) / 2) as f32);
            let free = steps.map(|t| wire.at(t)).find(|at| taken.iter().all(|t| t.intersect(self.mark(*at)).is_empty()));
            wire.arrow = free.unwrap_or(wire.arrow);
            taken.push(self.mark(wire.arrow));
        }
    }

    /// What the arrow and the words beside it cover.
    fn mark(&self, at: (f32, f32)) -> Rect {
        let (x, y) = (at.0 as i32, at.1 as i32);
        if self.small { Rect::new(x - 5, y - 5, 11, 11) } else { Rect::new(x - 9, y - 9, 56, 19) }
    }

    fn wire(&self, cable: &Cable, from: &Machine, to: &Machine, aside: f32) -> Wire {
        let (a, b) = (self.outline(from.place), self.outline(to.place));
        let middle = |r: Rect| (r.x as f32 + r.w as f32 / 2.0, r.y as f32 + r.h as f32 / 2.0);
        let (mut p, mut q) = (middle(a), middle(b));
        if cable.from == cable.to {
            // From itself to itself: a short line over its upper right corner.
            let right = a.right() as f32;
            return Wire::new(cable.id, (right - 40.0 + aside, a.y as f32 - 20.0), (right - 8.0 + aside, a.y as f32));
        }
        // Aside is counted the same way for both directions, or two cables that go there and back would cover each other.
        let turn = if cable.from < cable.to { 1.0 } else { -1.0 };
        let (dx, dy) = (q.0 - p.0, q.1 - p.1);
        let length = dx.hypot(dy).max(1.0);
        let shift = (-dy / length * aside * turn, dx / length * aside * turn);
        p = (p.0 + shift.0, p.1 + shift.1);
        q = (q.0 + shift.0, q.1 + shift.1);
        Wire::new(cable.id, leave(a, p, q), leave(b, q, p))
    }

    /// What is under a pixel. Boxes lie on the cables, and later boxes on earlier ones.
    pub fn hit(&self, song: &Song, x: i32, y: i32) -> Hit {
        for machine in song.machines.iter().rev() {
            let outline = self.outline(machine.place);
            if outline.inset(-2).contains(x, y) {
                let edge = if self.small { EDGE - 3 } else { EDGE };
                return Hit::Box { machine: machine.id, edge: !outline.inset(edge).contains(x, y) };
            }
        }
        let (x, y) = (x as f32, y as f32);
        let wires = self.wires(song);
        let nearest = wires.iter().map(|wire| (wire.distance(x, y), wire)).min_by(|a, b| a.0.total_cmp(&b.0));
        match nearest.filter(|(distance, _)| *distance <= REACH) {
            Some((_, wire)) => {
                let (mx, my) = wire.arrow;
                Hit::Cable { cable: wire.id, arrow: (x - mx).hypot(y - my) <= 12.0 }
            }
            None => Hit::Ground,
        }
    }
}

/// Where the line from `p` inside a rectangle to `q` leaves it.
pub fn leave(rect: Rect, p: (f32, f32), q: (f32, f32)) -> (f32, f32) {
    let (dx, dy) = (q.0 - p.0, q.1 - p.1);
    let side = |at: f32, d: f32, low: i32, high: i32| match d {
        d if d > 0.0 => (high as f32 - at) / d,
        d if d < 0.0 => (low as f32 - at) / d,
        _ => f32::INFINITY,
    };
    let t = side(p.0, dx, rect.x, rect.right()).min(side(p.1, dy, rect.y, rect.bottom())).clamp(0.0, 1.0);
    (p.0 + dx * t, p.1 + dy * t)
}

/// The nearest box from a place in a direction of -1, 0 or 1 each way, as the eye would go: straight ahead counts more
/// than aside.
pub fn neighbour(song: &Song, from: (i32, i32), skip: Option<MachineId>, direction: (i32, i32)) -> Option<MachineId> {
    let score = |machine: &Machine| {
        // A cell is twice as high as it is wide.
        let (dx, dy) = ((machine.place.0 - from.0) as f32, (machine.place.1 - from.1) as f32 * 2.0);
        let ahead = dx * direction.0 as f32 + dy * direction.1 as f32;
        let aside = (dx * direction.1 as f32).abs() + (dy * direction.0 as f32).abs();
        (ahead > 0.0).then_some(ahead + aside * if aside > 3.0 * ahead { 4.0 } else { 2.0 })
    };
    let others = song.machines.iter().filter(|m| Some(m.id) != skip);
    others.filter_map(|m| Some((score(m)?, m.id))).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, id)| id)
}

/// The free place nearest to the wanted one.
pub fn free_place(song: &Song, wanted: (i32, i32)) -> (i32, i32) {
    let (width, height) = (Plane::BOX.0 + 2, Plane::BOX.1 + 1);
    let free = |place: (i32, i32)| {
        song.machines.iter().all(|m| (m.place.0 - place.0).abs() >= width || (m.place.1 - place.1).abs() >= height)
    };
    let ring = |r: i32| (-r..=r).flat_map(move |dy| (-r..=r).map(move |dx| (dx, dy))).filter(move |(x, y)| x.abs().max(y.abs()) == r);
    let step = |(dx, dy): (i32, i32)| (wanted.0 + dx * width, wanted.1 + dy * height);
    (0..64).flat_map(ring).map(step).find(|place| free(*place)).unwrap_or(wanted)
}

/// Puts every box in a row by how many cables lie between it and the master, sources on top; within a row the boxes
/// stand over what they lead to.
pub fn tidy(song: &Song) -> Vec<(MachineId, (i32, i32))> {
    let master = song.master().id;
    let mut depth: Vec<(MachineId, i32)> = song.machines.iter().map(|m| (m.id, 0)).collect();
    let at = |depth: &[(MachineId, i32)], id: MachineId| depth.iter().find(|(m, _)| *m == id).map_or(0, |(_, d)| *d);
    // Control cables may run in circles: as many rounds as there are machines are enough for all others.
    for _ in 0..song.machines.len() {
        let mut moved = false;
        for cable in song.cables.iter().filter(|c| c.from != c.to && c.from != master) {
            let wanted = at(&depth, cable.to) + 1;
            let control = matches!(cable.kind, CableKind::Control { .. });
            if let Some(entry) = depth.iter_mut().find(|(m, d)| *m == cable.from && *d < wanted && (!control || wanted < 12)) {
                entry.1 = wanted;
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    // What leads nowhere stands beside the master's row, not on it.
    for (id, depth) in depth.iter_mut().filter(|(id, depth)| *depth == 0 && *id != master) {
        *depth = if song.cables.iter().any(|c| c.to == *id) { 1 } else { 2 };
    }
    let deepest = depth.iter().map(|(_, d)| *d).max().unwrap_or(0);
    let step = (Plane::BOX.0 + 4, Plane::BOX.1 + 5);
    let mut placed: Vec<(MachineId, (i32, i32))> = Vec::new();
    for level in 0..=deepest {
        let mut row: Vec<(f32, MachineId)> = Vec::new();
        for (id, _) in depth.iter().filter(|(_, d)| *d == level) {
            let below: Vec<f32> = song.cables.iter().filter(|c| c.from == *id).filter_map(|c| {
                placed.iter().find(|(m, _)| *m == c.to).map(|(_, place)| place.0 as f32)
            }).collect();
            let over = if below.is_empty() { f32::MAX } else { below.iter().sum::<f32>() / below.len() as f32 };
            row.push((over, *id));
        }
        row.sort_by(|a, b| a.0.total_cmp(&b.0));
        let left = -((row.len() as i32 - 1) * step.0) / 2;
        placed.extend(row.iter().enumerate().map(|(i, (_, id))| (*id, (left + i as i32 * step.0, -level * step.1))));
    }
    placed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph;
    use hum_song::MachineKind;

    fn plane() -> Plane {
        Plane { area: Rect::new(0, 32, 1200, 900), scroll: (0, 0), small: false }
    }

    /// The master below, a tape, a hub and a macro around it.
    fn song() -> (Song, [MachineId; 4]) {
        let mut song = Song::new();
        let master = song.master().id;
        song.machine_mut(master).unwrap().place = (40, 20);
        let tape = song.add_machine("", MachineKind::Tape, (40, 4)).unwrap();
        let hub = song.add_machine("", MachineKind::NoteHub, (4, 20)).unwrap();
        let knobs = song.add_machine("", MachineKind::Macro, (80, 21)).unwrap();
        (song, [master, tape, hub, knobs])
    }

    #[test]
    fn a_click_near_the_line_finds_the_cable_and_one_beside_it_does_not() {
        let (mut song, [master, tape, ..]) = song();
        let id = song.connect(tape, master, graph::plain_audio()).unwrap();
        let plane = plane();
        let (x, y) = plane.wires(&song)[0].at(0.5);
        let (x, y) = (x as i32, y as i32);
        assert_eq!(plane.hit(&song, x + 1, y), Hit::Cable { cable: id, arrow: true });
        assert_eq!(plane.hit(&song, x + 5, y + 40), Hit::Cable { cable: id, arrow: false });
        assert_eq!(plane.hit(&song, x + 9, y + 40), Hit::Ground);
    }

    #[test]
    fn cables_between_the_same_boxes_lie_side_by_side_and_each_can_be_hit() {
        let (mut song, [master, tape, ..]) = song();
        song.machine_mut(master).unwrap().ports.audio_out = vec!["Out".into()];
        let sound = song.connect(tape, master, graph::plain_audio()).unwrap();
        song.machine_mut(tape).unwrap().params = song.master().params.clone();
        let there = song.connect(tape, master, graph::plain_control(0, 0)).unwrap();
        let back = song.connect(master, tape, graph::plain_control(1, 1)).unwrap();
        let plane = plane();
        for (wire, id) in plane.wires(&song).iter().zip([sound, there, back]) {
            let (x, y) = wire.at(0.5);
            assert!(matches!(plane.hit(&song, x as i32, y as i32 + 20), Hit::Cable { cable, .. } if cable == id));
        }
    }

    #[test]
    fn an_arrow_stands_where_neither_a_box_nor_another_arrow_covers_it() {
        let (mut song, [master, tape, hub, _]) = song();
        // The hub right on the way from the tape to the master.
        song.move_machine(hub, (40, 11)).unwrap();
        song.connect(tape, master, graph::plain_audio()).unwrap();
        song.machine_mut(tape).unwrap().params = song.master().params.clone();
        song.connect(tape, master, graph::plain_control(0, 0)).unwrap();
        for small in [false, true] {
            let plane = Plane { small, ..plane() };
            let wires = plane.wires(&song);
            let marks: Vec<Rect> = wires.iter().map(|wire| plane.mark(wire.arrow)).collect();
            assert!(marks[0].intersect(marks[1]).is_empty(), "small: {small}");
            for (wire, mark) in wires.iter().zip(marks) {
                assert!(song.machines.iter().all(|m| plane.outline(m.place).intersect(mark).is_empty()), "small: {small}");
                let (x, y) = wire.arrow;
                assert!(matches!(plane.hit(&song, x as i32, y as i32), Hit::Cable { arrow: true, .. }));
            }
        }
    }

    #[test]
    fn a_box_is_hit_in_its_middle_and_on_its_edge() {
        let (song, [master, ..]) = song();
        let plane = plane();
        let (x, y) = plane.outline((40, 20)).center();
        assert_eq!(plane.hit(&song, x, y), Hit::Box { machine: master, edge: false });
        assert_eq!(plane.hit(&song, plane.outline((40, 20)).x + 2, y), Hit::Box { machine: master, edge: true });
    }

    #[test]
    fn arrows_find_the_box_that_lies_that_way() {
        let (song, [master, tape, hub, knobs]) = song();
        let from = |id: MachineId, direction| neighbour(&song, song.machine(id).unwrap().place, Some(id), direction);
        assert_eq!(from(master, (0, -1)), Some(tape));
        assert_eq!(from(master, (-1, 0)), Some(hub));
        assert_eq!(from(master, (1, 0)), Some(knobs));
        assert_eq!(from(tape, (0, -1)), None);
        assert_eq!(from(hub, (1, 0)), Some(master), "the nearer one first");
    }

    #[test]
    fn a_place_under_a_pixel_is_the_same_in_both_sizes() {
        for small in [false, true] {
            let plane = Plane { small, scroll: (-13, 7), ..plane() };
            let outline = plane.outline((24, 16));
            let (col, row) = plane.place_at(outline.x + 1, outline.y + 1);
            assert!((col - 24).abs() <= 1 && row == 16, "{small}: {col} {row}");
        }
    }

    #[test]
    fn tidying_puts_sources_over_what_they_lead_to_and_no_box_on_another() {
        let (mut song, [master, tape, ..]) = song();
        song.connect(tape, master, graph::plain_audio()).unwrap();
        for (id, place) in tidy(&song) {
            song.machine_mut(id).unwrap().place = place;
        }
        let place = |id| song.machine(id).unwrap().place;
        assert!(place(tape).1 < place(master).1);
        for (i, a) in song.machines.iter().enumerate() {
            for b in &song.machines[..i] {
                assert!((a.place.0 - b.place.0).abs() >= 18 || (a.place.1 - b.place.1).abs() >= 4, "{} on {}", a.name, b.name);
            }
        }
    }
}
