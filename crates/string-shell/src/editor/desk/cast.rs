//! Who is on the stage: the boxes that make the sound of a rig, in the order it goes through them, the echo
//! first and largest. At most five are pictures; what else is wired in between two of them is one small disc, so
//! that no beam of light leads anywhere it does not.

use string_engine::rig::{Category, End, Model, BOXES};
use string_engine::Rig;
use ui_kit::{Pos, Rect};

/// Most pictures at once.
pub const MOST: usize = 5;
/// Free above and below the pictures, and for each lane of light beside them.
const AIR: f32 = 26.0;
const LANE: f32 = 17.0;
/// Radius of a disc, and the room between two pictures that have any.
pub const DISC: f32 = 13.0;
const DISCS: f32 = 74.0;
/// From a picture to the line on which the ends of its beams are pulled, and from one end to the next.
pub const BESIDE: f32 = 21.0;
pub const ASIDE: f32 = 15.0;
/// In which a beam gets from its lane to its end.
pub const TURN: f32 = 46.0;
/// Width of the beams at both ends of the stage.
const COLUMN: f32 = 44.0;

/// What kind of picture a box gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Echo,
    Springs,
    /// Bands and corners: the isolator, the big knob.
    Cut,
    /// Rooms and the plate.
    Space,
    Sweep,
    /// Amps, speakers, tape, everything else.
    Other,
}

pub fn sort(model: &Model) -> Sort {
    match (model.key, model.category) {
        ("spring", _) => Sort::Springs,
        ("isolator" | "big_knob", _) => Sort::Cut,
        (_, Category::Echoes) => Sort::Echo,
        (_, Category::Spaces) => Sort::Space,
        ("phaser" | "phaser12" | "swirl" | "tremolo" | "wah", _) => Sort::Sweep,
        _ => Sort::Other,
    }
}

impl Sort {
    /// What comes on stage first if there is no room for all.
    const fn matters(self) -> u8 {
        [6, 5, 5, 4, 3, 1][self as usize]
    }
    /// Shares of the width, and of the height if it is not alone.
    const fn size(self) -> (f32, f32) {
        [(2.8, 1.0), (1.45, 0.80), (1.35, 0.80), (1.45, 0.84), (1.35, 0.76), (0.85, 0.42)][self as usize]
    }
    /// Whether sound is sent into it beside the dry one: such a way in is pulled up and down.
    pub const fn is_sent(self) -> bool {
        matches!(self, Self::Echo | Self::Springs | Self::Space)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seat {
    Picture(Rect),
    /// Shared by all between the same two pictures.
    Disc(Pos),
}

/// Everybody's place.
pub struct Cast {
    pub stage: Rect,
    /// The beams at both ends.
    pub into: Rect,
    pub out: Rect,
    /// Height at which sound goes from one to the next.
    pub axis: f32,
    /// In the order of the sound.
    pub order: Vec<usize>,
    /// For each of them the how manieth it is on the stage: those that share a disc are one.
    steps: Vec<isize>,
    pub seats: [Option<Seat>; BOXES],
    /// How many lanes of light there are over the pictures and under them.
    pub lanes: [usize; 2],
}

/// Which way light takes from one end to the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    /// To the next one.
    Direct,
    Over,
    Under,
    /// Back, under the pictures.
    Back,
}

/// Whether a cable is plugged in at a place.
fn touches(rig: &Rig, place: usize) -> bool {
    let here = End::Box(place as u8);
    rig.cables.iter().flatten().any(|c| c.from == here || c.to == here)
}

impl Cast {
    pub fn of(rig: &Rig, stage: Rect) -> Self {
        let plan = rig.plan();
        let there = |place: &usize| rig.device(*place).is_some() && touches(rig, *place);
        let order: Vec<usize> = plan.order.iter().map(|place| usize::from(*place)).filter(there).collect();
        let sorts: Vec<Sort> = order.iter().map(|place| rig.device(*place).map_or(Sort::Other, |m| sort(&m))).collect();

        // The five that matter most; of two alike the one that comes first.
        let mut best: Vec<usize> = (0..order.len()).collect();
        best.sort_by_key(|i| (std::cmp::Reverse(sorts[*i].matters()), *i));
        best.truncate(MOST);
        let shown = |i: usize| best.contains(&i);

        let column = |x: f32| Rect::new(x, stage.y + 30.0, COLUMN, stage.h - 58.0);
        let (into, out) = (column(stage.x + 24.0), column(stage.right() - 24.0 - COLUMN));
        let mut it = Self { stage, into, out, axis: 0.0, order, seats: [None; BOXES], steps: Vec::new(), lanes: [0; 2] };
        it.steps = it.steps(shown);
        it.lanes = it.count(rig);

        let top = stage.y + AIR + if it.lanes[0] > 0 { 26.0 + LANE * it.lanes[0] as f32 } else { 0.0 };
        let bottom = stage.bottom() - AIR - if it.lanes[1] > 0 { 14.0 + LANE * it.lanes[1] as f32 } else { 0.0 };
        it.axis = 0.5 * (top + bottom);
        let high = bottom - top;

        let count = best.len();
        // Before each picture, and after the last: who stands there as a disc.
        let mut between = vec![false; count + 1];
        let mut passed = 0;
        for i in 0..it.order.len() {
            if shown(i) { passed += 1 } else { between[passed] = true }
        }
        let gap: f32 = [0.0, 112.0, 100.0, 84.0, 68.0, 58.0][count];
        let mut gaps: Vec<f32> = between.iter().map(|disc| if *disc { gap.max(40.0) + DISCS } else { gap }).collect();
        for (k, i) in (0..it.order.len()).filter(|i| shown(*i)).enumerate().filter(|(_, i)| sorts[*i].is_sent()) {
            gaps[k] = gaps[k].max(it.approach(rig, End::Box(it.order[i] as u8)));
        }
        let mut first = true;
        let sizes: Vec<(f32, f32)> = (0..it.order.len())
            .filter(|i| shown(*i))
            .map(|i| {
                let (w, h) = sorts[i].size();
                let lead = sorts[i] == Sort::Echo && std::mem::take(&mut first);
                let w = if sorts[i] == Sort::Echo && !lead { 1.7 } else { w };
                (w, if count == 1 { 1.0 } else { h })
            })
            .collect();
        let room = out.x - into.right() - gaps.iter().sum::<f32>();
        let unit = room.max(60.0) / sizes.iter().map(|s| s.0).sum::<f32>().max(1.0);
        let (mut x, mut k) = (into.right(), 0);
        for i in 0..it.order.len() {
            it.seats[it.order[i]] = Some(if shown(i) {
                x += gaps[k];
                let (w, h) = (sizes[k].0 * unit, sizes[k].1 * high);
                let rect = Rect::new(x, it.axis - 0.5 * h, w, h);
                x += w;
                k += 1;
                Seat::Picture(rect)
            } else {
                Seat::Disc(Pos::new(x + 0.5 * gaps[k], it.axis))
            });
        }
        it
    }

    /// Room for all that arrives before an echo or a room, ends to pull side by side and beams that come up to them.
    fn approach(&self, rig: &Rig, to: End) -> f32 {
        let routes: Vec<Route> = rig.cables.iter().flatten().filter(|c| c.to == to).filter_map(|c| self.route(c.from, c.to)).collect();
        let ends = BESIDE + ASIDE * routes.len().clamp(1, 3) as f32 - ASIDE;
        ends + if routes.iter().any(|r| *r != Route::Direct) { TURN + 6.0 } else { 24.0 }
    }

    fn steps(&self, shown: impl Fn(usize) -> bool) -> Vec<isize> {
        let mut step = -1;
        (0..self.order.len())
            .map(|i| {
                step += isize::from(i == 0 || shown(i) || shown(i - 1));
                step
            })
            .collect()
    }

    /// Where something stands in the order of the sound: the way in before all, the way out after them.
    fn rank(&self, end: End) -> Option<isize> {
        match end {
            End::Input(_) => Some(-1),
            End::Box(b) => self.order.iter().position(|place| *place == usize::from(b)).map(|i| self.steps[i]),
            End::Output => Some(self.steps.last().map_or(0, |last| last + 1)),
        }
    }

    /// Who shares the disc at a place, in the order of the sound; it is drawn by the first of them.
    pub fn sharers(&self, at: Pos) -> impl Iterator<Item = usize> + '_ {
        self.order.iter().copied().filter(move |place| self.seats[*place] == Some(Seat::Disc(at)))
    }

    /// Whether a cable stays inside one disc.
    pub fn is_inside(&self, from: End, to: End) -> bool {
        let disc = |end: End| match end {
            End::Box(b) => self.seats[usize::from(b)].filter(|seat| matches!(seat, Seat::Disc(_))),
            _ => None,
        };
        disc(from).is_some() && disc(from) == disc(to)
    }

    pub fn route(&self, from: End, to: End) -> Option<Route> {
        let (a, b) = (self.rank(from)?, self.rank(to)?);
        if self.is_inside(from, to) {
            return None;
        }
        Some(match b - a {
            // Straight through is the dry way: it goes over the stage, for all to see.
            _ if self.order.is_empty() => Route::Direct,
            1 => Route::Direct,
            ..=0 => Route::Back,
            _ if to == End::Output => Route::Over,
            _ => Route::Under,
        })
    }

    /// Lanes over and under the pictures.
    fn count(&self, rig: &Rig) -> [usize; 2] {
        let routes = rig.cables.iter().flatten().filter(|c| c.from != End::Input(1)).filter_map(|c| self.route(c.from, c.to));
        let mut lanes = [0; 2];
        for route in routes {
            match route {
                Route::Over => lanes[0] += 1,
                Route::Under | Route::Back => lanes[1] += 1,
                Route::Direct => {}
            }
        }
        lanes.map(|n: usize| n.min(3))
    }

    /// Height of a lane; those that have none of their own share the last.
    pub fn lane(&self, over: bool, i: usize) -> f32 {
        if over {
            self.stage.y + AIR + 20.0 + LANE * i.min(2) as f32
        } else {
            self.stage.bottom() - AIR - 14.0 - LANE * i.min(2) as f32
        }
    }

    pub fn picture(&self, place: usize) -> Option<Rect> {
        match self.seats.get(place).copied().flatten() {
            Some(Seat::Picture(rect)) => Some(rect),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use string_engine::rig::{Board, CABLES};
    use string_engine::rigs::{desks, rigs};

    const STAGE: Rect = Rect::new(0.0, 52.0, 1240.0, 480.0);

    fn all() -> Vec<Board> {
        let factory = desks::desks().iter().map(|d| d.board).chain(rigs().iter().map(|r| r.board));
        factory.chain([desks::start(), Board::EMPTY]).collect()
    }

    #[test]
    fn nobody_stands_on_anybody_and_all_are_on_the_stage() {
        for board in all() {
            let cast = Cast::of(&board.rig, STAGE);
            let mut taken = vec![cast.into, cast.out];
            for seat in cast.seats.iter().flatten() {
                let rect = match seat {
                    Seat::Picture(r) => *r,
                    Seat::Disc(c) => Rect::new(c.x - DISC, c.y - DISC, 2.0 * DISC, 2.0 * DISC),
                };
                assert!(rect.y >= STAGE.y && rect.bottom() <= STAGE.bottom(), "{:?}: {rect:?}", board.rig.name);
                assert!(rect.w >= 26.0 && rect.h >= 26.0, "{:?}: {rect:?}", board.rig.name);
                for other in taken.iter().filter(|other| !(matches!(seat, Seat::Disc(_)) && **other == rect)) {
                    let over = rect.intersect(other);
                    assert!(over.w <= 0.0 || over.h <= 0.0, "{:?}: {rect:?} on {other:?}", board.rig.name);
                }
                taken.push(rect);
            }
        }
    }

    #[test]
    fn every_box_that_is_wired_in_has_a_seat_and_five_have_pictures() {
        let mut rig = Rig::straight();
        for (i, device) in ["squeeze", "tape_echo", "spring", "tape", "big_knob", "plate", "phaser", "room"].into_iter().enumerate() {
            let place = rig.add(device, 0.0, 0.0).unwrap();
            rig.connect(if i == 0 { End::Input(0) } else { End::Box(place - 1) }, End::Box(place), 1.0);
        }
        let alone = rig.add("fuzz", 0.0, 0.0).unwrap();
        let cast = Cast::of(&rig, STAGE);
        let pictures: Vec<&str> = cast.order.iter().filter(|i| cast.picture(**i).is_some()).map(|i| rig.device(*i).unwrap().key).collect();
        assert_eq!(pictures, ["tape_echo", "spring", "big_knob", "plate", "room"]);
        assert_eq!(cast.seats.iter().flatten().count(), 8);
        // Two of the three others stand between the same two pictures.
        assert_eq!(cast.sharers(Pos::new(-1.0, -1.0)).count(), 0);
        assert!(cast.seats[usize::from(alone)].is_none(), "nothing goes into it, and nothing comes out");
    }

    #[test]
    fn the_echo_is_the_largest_and_one_box_has_the_stage_for_itself() {
        let cast = Cast::of(&desks::named("Dub Station").unwrap().board.rig, STAGE);
        let rects: Vec<Rect> = cast.order.iter().filter_map(|i| cast.picture(*i)).collect();
        assert_eq!(rects.len(), 3);
        assert!(rects[1].w > 1.4 * rects[0].w && rects[1].w > 1.4 * rects[2].w && rects[1].h > rects[2].h, "{rects:?}");
        assert!(rects.windows(2).all(|w| w[0].right() < w[1].x), "from left to right");

        let mut rig = Rig::EMPTY;
        let place = rig.add("phaser", 0.0, 0.0).unwrap();
        rig.connect(End::Input(0), End::Box(place), 1.0);
        rig.connect(End::Box(place), End::Output, 1.0);
        let rect = Cast::of(&rig, STAGE).picture(0).unwrap();
        assert!(rect.w > 850.0 && rect.h > 400.0, "{rect:?}");
    }

    #[test]
    fn what_arrives_at_an_echo_stays_off_the_picture_before_it() {
        for board in all() {
            let cast = Cast::of(&board.rig, STAGE);
            let open = std::array::from_fn(|i| board.rig.cables[i].map_or(0.0, |c| c.gain));
            let ways = super::super::ways::ways(&board.rig, &cast, &open, &[false; CABLES]);
            for way in ways.iter().filter(|way| way.track.is_some()) {
                let end = way.end().unwrap();
                for other in cast.order.iter().filter_map(|i| cast.picture(*i)).filter(|r| r.x < end.x) {
                    assert!(end.x - 9.0 > other.right(), "{:?}: {end:?} on {other:?}", board.rig.name);
                }
            }
        }
    }

    #[test]
    fn a_way_past_a_picture_does_not_go_through_it() {
        let rig = desks::named("Dub Station").unwrap().board.rig;
        let cast = Cast::of(&rig, STAGE);
        let place = |key: &str| End::Box(rig.find(|m| m.key == key).unwrap() as u8);
        assert_eq!(cast.route(End::Input(0), End::Output), Some(Route::Over));
        assert_eq!(cast.route(place("big_knob"), place("tape_echo")), Some(Route::Direct));
        assert_eq!(cast.route(place("big_knob"), place("spring")), Some(Route::Under));
        assert_eq!(cast.route(place("spring"), place("tape_echo")), Some(Route::Back));
        assert_eq!(cast.route(End::Box(11), End::Output), None);
        assert!(cast.lanes[0] >= 1 && cast.lanes[1] >= 1 && CABLES > 3);
        for rect in cast.order.iter().filter_map(|i| cast.picture(*i)) {
            assert!(cast.lane(true, 2) < rect.y && cast.lane(false, 2) > rect.bottom() || cast.lanes.iter().all(|n| *n < 3));
        }
    }
}
