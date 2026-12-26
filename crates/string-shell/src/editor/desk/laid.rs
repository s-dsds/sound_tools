//! Where things of a rig are on the page, for tests that drive it with a pointer.

use super::cast::{Cast, Seat};
use super::ways::{ways, Way};
use super::{ends, hands, pads, parts, touch, Parts};
use string_engine::rig::CABLES;
use string_engine::Rig;
use ui_kit::{Pos, Rect};

pub struct Laid {
    rig: Rig,
    at: Parts,
    cast: Cast,
    ways: Vec<Way>,
}

impl Laid {
    pub(in crate::editor) fn new(rig: &Rig, area: Rect) -> Self {
        let at = parts(area);
        let cast = Cast::of(rig, at.stage);
        let open = std::array::from_fn(|i| rig.cables[i].map_or(0.0, |c| c.gain));
        Self { ways: ways(rig, &cast, &open, &[false; CABLES]), rig: *rig, at, cast }
    }

    /// The picture of a box, if it has one.
    pub fn picture(&self, place: usize) -> Option<Rect> {
        Some(touch::parts(self.cast.picture(place)?, &self.rig.device(place)?, false).view)
    }

    /// The lamp beside its name.
    pub fn lamp(&self, place: usize) -> Option<Rect> {
        Some(touch::parts(self.cast.picture(place)?, &self.rig.device(place)?, false).lamp)
    }

    /// A box without a picture, or several of them.
    pub fn disc(&self, place: usize) -> Option<Pos> {
        self.cast.seats[place].and_then(|seat| if let Seat::Disc(c) = seat { Some(c) } else { None })
    }

    /// The end of a cable that leads into an echo, springs or a room.
    pub fn way(&self, cable: usize) -> Option<Pos> {
        self.ways.iter().find(|way| way.cable == cable)?.end()
    }

    /// The beams of what comes in and what goes out, and where the handle of one is at 0..=1.
    pub fn ends(&self) -> [Rect; 2] {
        [self.cast.into, self.cast.out]
    }

    pub fn handle(&self, end: usize, position: f32) -> Pos {
        let rect = self.ends()[end];
        Pos::new(rect.center().x, ends::handle_at(rect, position))
    }

    /// Throw, Drop, Hold and Kick.
    pub fn pads(&self) -> [Rect; 4] {
        self.at.pads
    }

    pub fn locks(&self) -> [Rect; 4] {
        self.at.pads.map(pads::lock)
    }

    /// The button on an empty stage that leads to the Rig page.
    pub fn build(&self) -> Rect {
        super::offers(self.at.stage)[1]
    }

    pub fn ribbons(&self) -> [Rect; 2] {
        self.at.hands.map(hands::ribbon)
    }
}
