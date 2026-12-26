//! A rig somebody has worked on, moved to another take.
//!
//! Three rigs meet: the one of the factory sound in the old take, what has become of it, and the one of the
//! factory sound in the new take. The last is taken, and what has been done to the first is done to it again:
//! boxes that came, boxes that went, cables, knobs.

use crate::rig::{tidy::tidy, Board, Cable, End, Grip, Handle, Name, BOXES};
use amp_kit::Category;

/// `old` and `new` are the factory's, `own` came from `old`.
pub fn merged(own: &Board, old: &Board, new: &Board) -> Board {
    if own == old {
        return *new;
    }
    // Another rig altogether: that is no matter of the take.
    if is_another(own, old) {
        return *own;
    }
    let mut m = Merge { own, old, new, out: *new, place: [None; BOXES] };
    if !m.boxes() {
        return *own;
    }
    m.cables();
    m.hands();
    // What has come stands where it stood, which may be on top of something in the new take.
    let same = (0..BOXES).all(|i| kind(old, i) == kind(new, i));
    if !same {
        tidy(&mut m.out.rig);
    }
    m.out.rig.name = own.rig.name;
    let out = m.out.sanitized();
    // Whatever has been done to it, it is not to be silent if it was not.
    let sounds = |b: &Board| b.rig.cables.iter().flatten().any(|c| c.to == End::Output);
    if sounds(own) && !sounds(&out) { *new } else { out }
}

/// The key of the device at a place.
fn kind(board: &Board, place: usize) -> Option<&'static str> {
    board.rig.device(place).map(|m| m.key)
}

fn is_another(own: &Board, old: &Board) -> bool {
    let there = |i: &usize| kind(old, *i).is_some();
    let stays = |i: &usize| kind(own, *i) == kind(old, *i);
    let foreign = own.rig.name != Name::EMPTY && own.rig.name != old.rig.name;
    let all = (0..BOXES).filter(there).count();
    foreign || all > 0 && 2 * (0..BOXES).filter(there).filter(stays).count() < all
}

struct Merge<'a> {
    own: &'a Board,
    old: &'a Board,
    new: &'a Board,
    out: Board,
    /// Where a box of `own` stands now.
    place: [Option<usize>; BOXES],
}

impl Merge<'_> {
    /// The box of the new take that does what a box of the old one did.
    fn twin(&self, place: usize) -> Option<usize> {
        let was = self.old.rig.device(place)?;
        let family = matches!(was.category, Category::Amps | Category::Speakers);
        self.new.rig.find(|m| m.key == was.key).or_else(|| self.new.rig.find(|m| family && m.category == was.category))
    }

    /// It says whether there was room for all of them.
    fn boxes(&mut self) -> bool {
        for i in 0..BOXES {
            let (was, is) = (kind(self.old, i), kind(self.own, i));
            let Some(j) = self.twin(i) else { continue };
            if is.is_none() {
                self.out.rig.boxes[j] = None;
                continue;
            }
            self.place[i] = Some(j);
            let moved = |b: Option<crate::rig::DeviceBox>| b.map(|b| (b.x, b.y));
            if moved(self.own.rig.boxes[i]) != moved(self.old.rig.boxes[i]) {
                if let (Some(to), Some(from)) = (&mut self.out.rig.boxes[j], self.own.rig.boxes[i]) {
                    (to.x, to.y) = (from.x, from.y);
                }
            }
            // A device both takes have in common stays the one it was exchanged for.
            if was != kind(self.new, j) {
                continue;
            }
            if is != was {
                self.out.rig.boxes[j] = self.own.rig.boxes[i];
                self.out.knobs[j] = self.own.knobs[i];
                continue;
            }
            for (k, v) in self.out.knobs[j].iter_mut().enumerate() {
                if self.old.knobs[i][k] == self.new.knobs[j][k] {
                    *v = self.own.knobs[i][k];
                }
            }
        }
        for i in (0..BOXES).filter(|i| kind(self.old, *i).is_none() && kind(self.own, *i).is_some()) {
            let free = |j: &usize| self.out.rig.boxes[*j].is_none() && !self.place.contains(&Some(*j));
            let Some(j) = std::iter::once(i).chain(0..BOXES).find(free) else { return false };
            self.out.rig.boxes[j] = self.own.rig.boxes[i];
            self.out.knobs[j] = self.own.knobs[i];
            self.place[i] = Some(j);
        }
        true
    }

    /// The ends that are now what `end` was, for a cable that starts there or one that leads there. A box the
    /// new take does without is passed over: what came out of it comes out of whatever feeds the next one.
    fn ends(&self, end: End, starts: bool) -> Vec<End> {
        let End::Box(place) = end else { return vec![end] };
        if let Some(j) = self.place[usize::from(place)] {
            return vec![End::Box(j as u8)];
        }
        let mut at = End::Box(place);
        for _ in 0..BOXES {
            let next = self.old.rig.cables.iter().flatten().find(|c| if starts { c.from == at } else { c.to == at });
            let Some(next) = next else { break };
            at = if starts { next.to } else { next.from };
            let twin = match at {
                End::Box(p) => self.twin(p.into()).map(|j| End::Box(j as u8)),
                other => Some(other),
            };
            if let Some(twin) = twin {
                let ways = self.new.rig.cables.iter().flatten();
                return if starts {
                    ways.filter(|c| c.to == twin).map(|c| c.from).collect()
                } else {
                    ways.filter(|c| c.from == twin).map(|c| c.to).collect()
                };
            }
        }
        Vec::new()
    }

    /// All ways that are now what this cable was.
    fn ways(&self, c: &Cable) -> Vec<(End, End)> {
        let (from, to) = (self.ends(c.from, true), self.ends(c.to, false));
        from.iter().flat_map(|a| to.iter().map(move |b| (*a, *b))).filter(|(a, b)| a != b || c.from == c.to).collect()
    }

    fn cables(&mut self) {
        for c in self.old.rig.cables.iter().flatten() {
            let ways = self.ways(c);
            match self.own.rig.between(c.from, c.to).and_then(|i| self.own.rig.cables[i]) {
                None => {
                    for (a, b) in ways {
                        if let Some(i) = self.out.rig.between(a, b) {
                            self.out.rig.cables[i] = None;
                        }
                    }
                }
                Some(now) => {
                    for (a, b) in ways {
                        let there = self.out.rig.between(a, b).and_then(|i| self.out.rig.cables[i].as_mut());
                        if let Some(there) = there.filter(|t| t.gain == c.gain) {
                            there.gain = now.gain;
                        }
                    }
                }
            }
        }
        for c in self.own.rig.cables.iter().flatten().filter(|c| self.old.rig.between(c.from, c.to).is_none()) {
            for (a, b) in self.ways(c) {
                self.out.rig.connect(a, b, c.gain);
            }
        }
    }

    /// What the wheel and the pressure hold, if somebody gave them something else.
    fn hands(&mut self) {
        for hand in 0..self.own.rig.hands.len() {
            let now = self.own.rig.hands[hand];
            if now == self.old.rig.hands[hand] {
                continue;
            }
            self.out.rig.hands[hand] = now.and_then(|g| {
                let on = match g.on {
                    Handle::Knob { place, knob } => {
                        Handle::Knob { place: self.place[usize::from(place)]? as u8, knob }
                    }
                    Handle::Cable(i) => {
                        let (a, b) = *self.ways(&self.own.rig.cables[usize::from(i)]?).first()?;
                        Handle::Cable(self.out.rig.between(a, b)? as u8)
                    }
                };
                Some(Grip { on, to: g.to })
            });
        }
    }
}
