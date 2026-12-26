//! What can be done to a rig, as changes of a [`Board`]: what the cables do when a box comes, goes or
//! changes its place.

use string_engine::rig::tidy::tidy;
use string_engine::rig::{Board, Cable, End, Handle, BOXES, CABLES, HANDS, INPUTS};
use string_engine::Rig;

/// A choice of boxes, by the bits of their places.
pub type Places = u16;

pub fn has(places: Places, place: usize) -> bool {
    places >> place.min(15) & 1 == 1
}

pub fn one(place: usize) -> Places {
    1 << place.min(15)
}

pub fn each(places: Places) -> impl Iterator<Item = usize> {
    (0..BOXES).filter(move |place| has(places, *place))
}

/// All boxes there are.
pub fn all(rig: &Rig) -> Places {
    (0..BOXES).filter(|i| rig.boxes[*i].is_some()).fold(0, |all, i| all | one(i))
}

fn cables(rig: &Rig, is: impl Fn(&Cable) -> bool) -> Vec<usize> {
    (0..CABLES).filter(|i| rig.cables[*i].as_ref().is_some_and(&is)).collect()
}

/// Whether every box stands where [`tidy`] would put it.
fn is_tidy(rig: &Rig) -> bool {
    let mut tidied = *rig;
    tidy(&mut tidied);
    tidied.boxes == rig.boxes
}

/// Makes a change after which a rig that stood in order does so again: boxes make room for a new one, and
/// close up after one that is gone. Where the user has moved a box, everything stays where it is.
pub fn in_order<R>(board: &mut Board, change: impl FnOnce(&mut Board) -> R) -> R {
    let was = is_tidy(&board.rig);
    let result = change(board);
    if was {
        tidy(&mut board.rig);
    }
    result
}

/// Whether a box stands in the way of one at this place.
fn taken(rig: &Rig, (x, y): (f32, f32), but: Places) -> bool {
    let mut boxes = rig.boxes.iter().enumerate().filter(|(i, _)| !has(but, *i)).filter_map(|(_, b)| b.as_ref());
    boxes.any(|b| (b.x - x).abs() < 1.0 && (b.y - y).abs() < 1.0)
}

/// Steps in half cells, further and further around; to the side first.
fn around() -> impl Iterator<Item = (f32, f32)> {
    let mut steps: Vec<(f32, f32)> = (-8i8..=8).flat_map(|i| (-8i8..=8).map(move |j| (f32::from(i) / 2.0, f32::from(j) / 2.0))).collect();
    let far = |at: &(f32, f32)| at.0.abs() + 1.1 * at.1.abs() + if at.0 < 0.0 { 0.05 } else { 0.0 };
    steps.sort_by(|a, b| far(a).total_cmp(&far(b)));
    steps.into_iter()
}

fn half(v: f32) -> f32 {
    (2.0 * v).round() / 2.0
}

/// The free place next to where one would like to put a box.
pub fn free_place(rig: &Rig, (x, y): (f32, f32), but: Places) -> (f32, f32) {
    let (x, y) = (half(x), half(y));
    around().map(|(dx, dy)| (x + dx, y + dy)).find(|at| !taken(rig, *at, but)).unwrap_or((x, y))
}

/// Moves boxes together, by so many cells or to where there is room for all of them next to that.
pub fn shift(rig: &mut Rig, places: Places, (x, y): (f32, f32)) {
    let boxes: Vec<(f32, f32)> = each(places).filter_map(|i| rig.boxes[i]).map(|b| (b.x, b.y)).collect();
    let fits = |by: &(f32, f32)| boxes.iter().all(|b| !taken(rig, (b.0 + by.0, b.1 + by.1), places));
    let (dx, dy) = around().map(|(dx, dy)| (half(x) + dx, half(y) + dy)).find(fits).unwrap_or((0.0, 0.0));
    for i in each(places) {
        if let Some(b) = &mut rig.boxes[i] {
            (b.x, b.y) = (b.x + dx, b.y + dy);
        }
    }
}

/// Pulls the cables out of a box. Was it in the middle of the only way, that way closes behind it.
fn unplug(rig: &mut Rig, place: u8) {
    let here = End::Box(place);
    let ways_in = cables(rig, |c| c.to == here && c.from != here);
    let ways_out = cables(rig, |c| c.from == here && c.to != here);
    let beside = rig.around(place.into());
    let closed = match (&ways_in[..], &ways_out[..]) {
        (&[a], &[b]) if !beside => rig.cables[a].zip(rig.cables[b]).map(|(from, to)| (a, from, to)),
        _ => None,
    };
    for i in cables(rig, |c| c.to == here || c.from == here) {
        rig.cables[i] = None;
    }
    if let Some((slot, before, after)) = closed.filter(|(_, before, after)| rig.between(before.from, after.to).is_none()) {
        // In its old slot, so that a hand that holds the cable keeps it.
        rig.cables[slot] = Some(Cable { from: before.from, to: after.to, gain: before.gain * after.gain });
    }
}

/// Whether there is a way from the strings to the output.
fn sounds(rig: &Rig) -> bool {
    let mut reached: Vec<End> = (0..INPUTS as u8).map(End::Input).collect();
    let mut i = 0;
    while let Some(here) = reached.get(i).copied() {
        for c in rig.cables.iter().flatten().filter(|c| c.from == here) {
            if !reached.contains(&c.to) {
                reached.push(c.to);
            }
        }
        i += 1;
    }
    reached.contains(&End::Output)
}

/// Takes boxes away. It never makes a rig silent: at the least the strings go straight to the output.
pub fn remove(board: &mut Board, places: Places) {
    let before = sounds(&board.rig);
    for place in each(places) {
        unplug(&mut board.rig, place as u8);
        board.rig.remove(place as u8);
    }
    if before && !sounds(&board.rig) {
        board.rig.connect(End::Input(0), End::Output, 1.0);
    }
}

/// Puts a box into the middle of a cable, wherever it was before. It says whether it could.
pub fn insert(board: &mut Board, place: u8, cable: usize) -> bool {
    let Some(c) = board.rig.cables.get(cable).copied().flatten() else { return false };
    let here = End::Box(place);
    if c.from == here || c.to == here {
        return false;
    }
    let before = board.rig;
    if !cables(&before, |c| c.from == here || c.to == here).is_empty() {
        unplug(&mut board.rig, place);
    }
    let there = board.rig.between(c.from, c.to);
    let done = there.is_some_and(|cable| board.rig.insert(cable, place));
    if !done {
        board.rig = before;
    }
    done
}

/// Whether a box that is dragged may be dropped into a cable: it has at most one way in and one out.
pub fn can_insert(rig: &Rig, place: u8, cable: usize) -> bool {
    let here = End::Box(place);
    let few = |is: &dyn Fn(&Cable) -> bool| cables(rig, is).len() <= 1;
    rig.cables[cable].is_some_and(|c| c.from != here && c.to != here) && few(&|c| c.to == here) && few(&|c| c.from == here)
}

/// Sets up a new device, in the middle of a cable if there is one. None: there is no room for it.
pub fn add(board: &mut Board, device: &str, at: (f32, f32), cable: Option<usize>) -> Option<u8> {
    in_order(board, |board| {
        let at = free_place(&board.rig, at, 0);
        let place = board.put(device, at, &[])?;
        if let Some(cable) = cable {
            board.rig.insert(cable, place);
        }
        Some(place)
    })
}

/// Where a new device goes if nobody says: behind the box that is chosen, or in front of the output.
pub fn next_cable(rig: &Rig, chosen: Option<usize>) -> Option<usize> {
    let late = rig.plan().late;
    let on = |is: &dyn Fn(&Cable) -> bool| {
        let ways = cables(rig, is).into_iter().filter(|i| !late[*i]);
        ways.reduce(|a, b| if rig.cables[b].map(|c| c.gain) > rig.cables[a].map(|c| c.gain) { b } else { a })
    };
    chosen.and_then(|place| on(&|c| c.from == End::Box(place as u8))).or_else(|| on(&|c| c.to == End::Output))
}

/// Between the two ends of a cable.
pub fn middle(rig: &Rig, cable: usize) -> Option<(f32, f32)> {
    let c = rig.cables.get(cable).copied().flatten()?;
    let at = |end: End| if let End::Box(b) = end { rig.boxes[usize::from(b)].map(|b| (b.x, b.y)) } else { None };
    Some(match (at(c.from), at(c.to)) {
        (Some(a), Some(b)) => (0.5 * (a.0 + b.0), 0.5 * (a.1 + b.1)),
        (Some(a), None) => (a.0 + 1.0, a.1),
        (None, Some(b)) => (b.0 - 1.0, b.1),
        (None, None) => (3.5, 1.0),
    })
}

/// One end of a cable in the hand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cord {
    /// The end that stays where it is.
    pub fixed: End,
    /// Whether the sound comes from there.
    pub from: bool,
    /// The cable it was; None for a new one.
    pub old: Option<usize>,
}

impl Cord {
    fn ends(&self, end: End) -> (End, End) {
        if self.from { (self.fixed, end) } else { (end, self.fixed) }
    }
}

/// Plugs the cable in the hand in at `end`. It says where it is in the list, if it can be.
pub fn plug(rig: &mut Rig, cord: Cord, end: End) -> Option<usize> {
    let (from, to) = cord.ends(end);
    let Some(old) = cord.old.and_then(|i| rig.cables[i].map(|c| (i, c))) else { return rig.connect(from, to, 1.0) };
    let (slot, cable) = old;
    if (cable.from, cable.to) == (from, to) {
        return Some(slot);
    }
    let before = *rig;
    rig.cables[slot] = None;
    let twin = rig.between(from, to);
    let Some(at) = rig.connect(from, to, cable.gain) else {
        *rig = before;
        return None;
    };
    if twin.is_none() {
        rig.cables[slot] = rig.cables[at].take();
        return Some(slot);
    }
    Some(at)
}

/// Whether that cable would close a loop; None: it cannot be.
pub fn would_loop(rig: &Rig, cord: Cord, end: End) -> Option<bool> {
    let mut rig = *rig;
    let at = plug(&mut rig, cord, end)?;
    Some(rig.plan().late[at])
}

/// The chosen boxes with what is plugged between them.
pub fn cut_out(board: &Board, places: Places) -> Board {
    let mut part = *board;
    (0..BOXES).filter(|i| !has(places, *i)).for_each(|i| part.rig.boxes[i] = None);
    part.rig.hands = [None; HANDS];
    let inside = |end: End| if let End::Box(b) = end { has(places, b.into()) } else { false };
    for c in &mut part.rig.cables {
        *c = c.filter(|c| inside(c.from) && inside(c.to));
    }
    part.sanitized()
}

/// Sets up what was cut out once more, half a box below. The new boxes; there may be fewer if the rig is
/// full.
pub fn paste(board: &mut Board, part: &Board, by: (f32, f32)) -> Places {
    let mut new = [None; BOXES];
    for (i, b) in part.rig.boxes.iter().enumerate() {
        let Some((b, model)) = b.zip(part.rig.device(i)) else { continue };
        let at = free_place(&board.rig, (b.x + by.0, b.y + by.1), 0);
        let Some(place) = board.put(model.key, at, &[]) else { break };
        board.knobs[usize::from(place)] = part.knobs[i];
        new[i] = Some(place);
    }
    let end = |end: End| if let End::Box(b) = end { new[usize::from(b)].map(End::Box) } else { None };
    for c in part.rig.cables.iter().flatten() {
        if let Some((from, to)) = end(c.from).zip(end(c.to)) {
            board.rig.connect(from, to, c.gain);
        }
    }
    new.iter().flatten().fold(0, |all, place| all | one(usize::from(*place)))
}

/// Closes every cable that does not lead to this box or away from it: what is left is the way through it.
pub fn solo(rig: &mut Rig, place: u8) {
    let here = End::Box(place);
    // Whatever gets there, and whatever it gets to; loops take a few rounds.
    let reach = |forward: bool| {
        let mut on = vec![here];
        for _ in 0..=BOXES {
            for c in rig.cables.iter().flatten() {
                let (a, b) = if forward { (c.from, c.to) } else { (c.to, c.from) };
                if on.contains(&a) && !on.contains(&b) {
                    on.push(b);
                }
            }
        }
        on
    };
    let (before, after) = (reach(false), reach(true));
    for c in rig.cables.iter_mut().flatten() {
        if !(before.contains(&c.to) || after.contains(&c.from)) {
            c.gain = 0.0;
        }
    }
}

/// Which hands hold on to a parameter of a box.
pub fn held_by(rig: &Rig, on: Handle) -> impl Iterator<Item = usize> + '_ {
    (0..HANDS).filter(move |hand| rig.hands[*hand].is_some_and(|grip| grip.on == on))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes_that_move_together_stay_as_they_stand_and_cover_none() {
        let mut rig = Rig::EMPTY;
        for at in [(1.0, 0.0), (2.0, 0.0), (3.0, 1.0)] {
            rig.add("fuzz", at.0, at.1);
        }
        let moved = |by: (f32, f32)| {
            let mut rig = rig;
            shift(&mut rig, one(0) | one(1), by);
            rig.boxes.map(|b| b.map(|b| (b.x, b.y)))
        };
        assert_eq!(moved((0.0, 1.0))[..3], [Some((1.0, 1.0)), Some((2.0, 1.0)), Some((3.0, 1.0))]);
        assert_eq!(moved((1.1, 1.0))[..3], [Some((1.0, 1.0)), Some((2.0, 1.0)), Some((3.0, 1.0))], "the third is in the way");
        assert_eq!(moved((0.1, 0.2))[..2], [Some((1.0, 0.0)), Some((2.0, 0.0))]);
    }

    #[test]
    fn a_rig_without_its_boxes_still_sounds() {
        for shop in string_engine::rigs::rigs() {
            let mut b = shop.board;
            assert!(sounds(&b.rig), "{}", shop.name());
            let everything = all(&b.rig);
            remove(&mut b, everything);
            assert!(sounds(&b.rig) && b.rig.boxes.iter().all(Option::is_none), "{}", shop.name());
        }
    }
    use string_engine::rig::Grip;
    use End::{Box as At, Input, Output};

    /// In, squeeze, amp, speaker, out; an echo from the speaker to the output.
    fn board() -> Board {
        let mut board = Board::EMPTY;
        for device in ["squeeze", "amp_black", "cab_open212", "tape_echo"] {
            board.put(device, (0.0, 0.0), &[]).unwrap();
        }
        let cables = [
            (Input(0), At(0), 1.0), (At(0), At(1), 0.5), (At(1), At(2), 1.5), (At(2), Output, 1.0), (At(2), At(3), 0.4),
            (At(3), Output, 1.0),
        ];
        for (from, to, gain) in cables {
            board.rig.connect(from, to, gain).unwrap();
        }
        tidy(&mut board.rig);
        board
    }

    fn gain(rig: &Rig, from: End, to: End) -> Option<f32> {
        rig.between(from, to).and_then(|i| rig.cables[i]).map(|c| c.gain)
    }

    #[test]
    fn a_box_that_goes_closes_the_gap() {
        let mut b = board();
        b.rig.hands[0] = Some(Grip { on: Handle::Cable(1), to: 2.0 });
        remove(&mut b, one(1));
        assert_eq!((gain(&b.rig, At(0), At(2)), b.rig.boxes[1]), (Some(0.75), None));
        assert_eq!(b.rig.hands[0].map(|g| g.on), Some(Handle::Cable(1)), "the wheel still holds that cable");
        // Two at once, one after the other in the chain.
        let mut b = board();
        remove(&mut b, one(0) | one(1));
        assert_eq!(gain(&b.rig, Input(0), At(2)), Some(0.75));
    }

    #[test]
    fn an_echo_beside_the_way_leaves_no_cable_behind() {
        let mut b = board();
        remove(&mut b, one(3));
        assert_eq!(b.rig.cables.iter().flatten().count(), 4);
        assert_eq!(gain(&b.rig, At(2), Output), Some(1.0), "no louder than before");
    }

    #[test]
    fn a_box_with_several_ways_leaves_them_open() {
        let mut b = board();
        remove(&mut b, one(2));
        assert_eq!((gain(&b.rig, At(1), Output), gain(&b.rig, At(1), At(3))), (None, None));
    }

    #[test]
    fn a_box_can_change_its_place_in_the_chain() {
        let mut b = board();
        let end = b.rig.between(At(1), At(2)).unwrap();
        assert!(can_insert(&b.rig, 0, end) && !can_insert(&b.rig, 2, 0) && !can_insert(&b.rig, 1, end));
        assert!(insert(&mut b, 0, end));
        assert_eq!(gain(&b.rig, Input(0), At(1)), Some(0.5));
        assert_eq!((gain(&b.rig, At(1), At(0)), gain(&b.rig, At(0), At(2))), (Some(1.5), Some(1.0)));
        assert!(!insert(&mut b, 0, 23) && !insert(&mut b, 0, 99));
    }

    #[test]
    fn a_new_box_goes_into_the_cable_and_the_others_make_room() {
        let mut b = board();
        let cable = next_cable(&b.rig, None).unwrap();
        assert_eq!(b.rig.cables[cable].map(|c| (c.from, c.to)), Some((At(2), Output)));
        let place = add(&mut b, "room", (0.0, 0.0), Some(cable)).unwrap();
        assert!(gain(&b.rig, At(2), At(place)) == Some(1.0) && gain(&b.rig, At(place), Output) == Some(1.0));
        assert!(is_tidy(&b.rig));
        // A rig one has arranged stays as it is.
        b.rig.boxes[0].as_mut().unwrap().y = 2.0;
        let before = b.rig.boxes;
        let cable = next_cable(&b.rig, Some(0));
        let place = add(&mut b, "fuzz", (3.0, 1.0), cable).unwrap();
        assert_eq!(b.rig.boxes[..5], before[..5]);
        assert_eq!(gain(&b.rig, At(0), At(place)), Some(0.5));
        while add(&mut b, "fuzz", (3.0, 1.0), None).is_some() {}
        assert_eq!(b.rig.boxes.iter().flatten().count(), BOXES);
        assert_eq!(b, b.sanitized());
    }

    #[test]
    fn no_new_box_stands_on_another() {
        let mut b = Board::EMPTY;
        for _ in 0..BOXES {
            let at = free_place(&b.rig, (3.2, 0.9), 0);
            b.put("fuzz", at, &[]).unwrap();
        }
        let at: Vec<_> = b.rig.boxes.iter().flatten().map(|b| (b.x, b.y)).collect();
        for (i, a) in at.iter().enumerate() {
            assert!(at[..i].iter().all(|b| (a.0 - b.0).abs() >= 1.0 || (a.1 - b.1).abs() >= 1.0), "{at:?}");
        }
        assert_eq!(at[0], (3.0, 1.0));
    }

    #[test]
    fn a_cable_keeps_its_level_and_its_slot_when_its_end_moves() {
        let mut rig = board().rig;
        let cord = Cord { fixed: At(3), from: true, old: Some(5) };
        assert_eq!(would_loop(&rig, cord, At(3)), Some(true));
        assert_eq!(would_loop(&rig, cord, Output), Some(false));
        rig.cables[5].as_mut().unwrap().gain = 0.3;
        assert_eq!(plug(&mut rig, cord, At(2)), Some(5));
        assert_eq!((gain(&rig, At(3), At(2)), rig.plan().late[5]), (Some(0.3), true));
        // A new one; and what cannot be.
        let new = Cord { fixed: At(0), from: false, old: None };
        assert!(plug(&mut rig, new, At(3)).is_some());
        assert!(plug(&mut rig, new, Output).is_none() && plug(&mut rig, new, At(9)).is_none());
        assert_eq!(rig, rig.sanitized());
    }

    #[test]
    fn a_copy_has_the_knobs_and_the_cables_between_its_boxes() {
        let mut b = board();
        b.set(3, "feedback", 0.7);
        let part = cut_out(&b, one(2) | one(3));
        assert_eq!(part.rig.cables.iter().flatten().count(), 1);
        let new = paste(&mut b, &part, (0.5, 0.5));
        let places: Vec<usize> = each(new).collect();
        assert_eq!(places, [4, 5]);
        assert_eq!((gain(&b.rig, At(4), At(5)), b.get(5, "feedback")), (Some(0.4), Some(0.7)));
        while paste(&mut b, &part, (0.0, 0.0)) != 0 {}
        assert_eq!(all(&b.rig), 0xfff);
    }

    #[test]
    fn solo_leaves_only_the_way_through_a_box() {
        let mut rig = board().rig;
        solo(&mut rig, 3);
        assert_eq!((gain(&rig, At(2), Output), gain(&rig, At(2), At(3)), gain(&rig, Input(0), At(0))), (Some(0.0), Some(0.4), Some(1.0)));
    }
}
