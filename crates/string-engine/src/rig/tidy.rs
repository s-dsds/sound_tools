//! A place for every box: the way of the dry sound along the top, from left to right, and what stands
//! beside it in rows below, between where it leaves that way and where it comes back.

use super::graph::{End, Plan, Rig, BOXES, CABLES};
use super::Category;

/// The field that is always in sight, in boxes: a small rig stands in the middle of it.
pub const COLUMNS: usize = 6;
pub const ROWS: usize = 3;
/// A longer way goes on in the next row.
const LONGEST: usize = 8;
/// What it costs a way to go through an echo or a room instead of past it, as the logarithm of a gain.
const WET: f32 = 0.45;

fn place(end: End) -> Option<usize> {
    if let End::Box(b) = end { Some(usize::from(b)).filter(|b| *b < BOXES) } else { None }
}

/// Cables that lead on, with their ends.
fn onward<'a>(rig: &'a Rig, plan: &'a Plan) -> impl Iterator<Item = (End, End, f32)> + 'a {
    (0..CABLES).filter(|i| !plan.late[*i]).filter_map(|i| rig.cables[i]).map(|c| (c.from, c.to, c.gain))
}

/// The boxes on the loudest way from an input to the output. Echoes and rooms are only on it if nothing
/// leads past them, and of two ways alike it is the longer one.
fn main_way(rig: &Rig, plan: &Plan) -> Vec<usize> {
    let wet = |b: usize| rig.device(b).is_some_and(|m| matches!(m.category, Category::Echoes | Category::Spaces));
    // For each box, and last for the output: how good the best way there is, and the box before it.
    let mut best: [Option<(f32, Option<usize>)>; BOXES + 1] = [None; BOXES + 1];
    for at in plan.order.iter().map(|b| usize::from(*b)).chain([BOXES]) {
        let here = if at == BOXES { End::Output } else { End::Box(at as u8) };
        for (from, _, gain) in onward(rig, plan).filter(|(_, to, _)| *to == here) {
            let before = place(from);
            let Some(so_far) = before.map_or(Some(0.0), |b| best[b].map(|(score, _)| score)) else { continue };
            let score = so_far + gain.clamp(1e-3, 1.0).ln() + 0.01 - if at < BOXES && wet(at) { WET } else { 0.0 };
            if best[at].is_none_or(|(old, _)| score > old) {
                best[at] = Some((score, before));
            }
        }
    }
    let mut way = Vec::new();
    let mut at = best[BOXES].and_then(|(_, before)| before);
    while let Some(b) = at.filter(|_| way.len() < BOXES) {
        way.push(b);
        at = best[b].and_then(|(_, before)| before);
    }
    way.reverse();
    way
}

/// Boxes that hang together without the main way, each with how many of them come before it.
fn side_ways(rig: &Rig, plan: &Plan, on_way: &[bool; BOXES]) -> Vec<Vec<(usize, usize)>> {
    let free = |end: End| place(end).filter(|b| !on_way[*b]);
    let mut group: [usize; BOXES] = std::array::from_fn(|i| i);
    for c in rig.cables.iter().flatten() {
        if let Some((a, b)) = free(c.from).zip(free(c.to)) {
            let (a, b) = (group[a], group[b]);
            group.iter_mut().filter(|g| **g == b).for_each(|g| *g = a);
        }
    }
    let mut ways: Vec<Vec<(usize, usize)>> = Vec::new();
    let mut nth = [0; BOXES];
    for b in plan.order.iter().map(|b| usize::from(*b)).filter(|b| rig.device(*b).is_some() && !on_way[*b]) {
        let here = End::Box(b as u8);
        nth[b] = onward(rig, plan).filter(|c| c.1 == here).filter_map(|c| free(c.0)).map(|f| nth[f] + 1).max().unwrap_or(0);
        match ways.iter_mut().find(|way| way.iter().any(|(other, _)| group[*other] == group[b])) {
            Some(way) => way.push((b, nth[b])),
            None => ways.push(vec![(b, nth[b])]),
        }
    }
    ways
}

/// Half a box is as fine as it gets.
fn half(v: f32) -> f32 {
    (2.0 * v).round() / 2.0
}

/// Draws every box in a good place.
pub fn tidy(rig: &mut Rig) {
    let plan = rig.plan();
    let way = main_way(rig, &plan);
    let rows = way.len().div_ceil(LONGEST).max(1);
    let columns = way.len().div_ceil(rows).max(1);
    // Columns from 1, rows from 0.
    let mut at: [Option<(f32, f32)>; BOXES] = [None; BOXES];
    for (i, b) in way.iter().enumerate() {
        at[*b] = Some(((i % columns + 1) as f32, (i / columns) as f32));
    }
    let on_way = at.map(|at| at.is_some());
    for side in side_ways(rig, &plan, &on_way) {
        // Between where it leaves the main way and where it comes back.
        let inside = |end: End| place(end).is_some_and(|b| side.iter().any(|(other, _)| *other == b));
        let column = |end: End, at: &[Option<(f32, f32)>; BOXES]| place(end).and_then(|b| at[b]).map(|at| at.0);
        let leaves = onward(rig, &plan).filter(|c| inside(c.1) && !inside(c.0)).filter_map(|c| column(c.0, &at)).reduce(f32::max);
        let returns = onward(rig, &plan).filter(|c| inside(c.0) && !inside(c.1)).filter_map(|c| column(c.1, &at)).reduce(f32::min);
        let (first, last) = (leaves.unwrap_or(0.0), returns.unwrap_or(columns as f32 + 1.0));
        let long = side.iter().map(|(_, nth)| *nth).max().unwrap_or(0) as f32;
        let most = (columns as f32 - long).max(1.0);
        let start = half(0.5 * (first + last - long)).clamp(1.0, most);
        let seat = |(b, nth): (usize, usize), i: usize, row: usize| {
            let beside = side[..i].iter().filter(|(_, other)| *other == nth).count();
            (b, start + nth as f32, (row + beside) as f32)
        };
        let taken = |x: f32, y: f32| at.iter().flatten().any(|at| at.1 == y && (at.0 - x).abs() < 1.0);
        let fits = |row: usize| side.iter().enumerate().all(|(i, b)| { let (_, x, y) = seat(*b, i, row); !taken(x, y) });
        let row = (rows..rows + 2 * BOXES).find(|row| fits(*row)).unwrap_or(rows);
        let seats: Vec<_> = side.iter().enumerate().map(|(i, b)| seat(*b, i, row)).collect();
        seats.into_iter().for_each(|(b, x, y)| at[b] = Some((x, y)));
    }
    let most = |of: fn((f32, f32)) -> f32| at.iter().flatten().map(|at| of(*at)).fold(0.0, f32::max);
    let (right, below) = (most(|at| at.0), most(|at| at.1) + 1.0);
    let (dx, dy) = (half(0.5 * (COLUMNS as f32 - right)).max(0.0), half(0.5 * (ROWS as f32 - below)).max(0.0));
    for (b, at) in rig.boxes.iter_mut().zip(at) {
        if let Some((b, (x, y))) = b.as_mut().zip(at) {
            (b.x, b.y) = (x + dx, y + dy);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use End::{Box as At, Input, Output};

    fn wired(devices: &[&str], cables: &[(End, End, f32)]) -> Rig {
        let mut rig = Rig::EMPTY;
        devices.iter().for_each(|d| assert!(rig.add(d, 0.0, 0.0).is_some(), "{d}"));
        cables.iter().for_each(|(from, to, gain)| assert!(rig.connect(*from, *to, *gain).is_some()));
        tidy(&mut rig);
        rig
    }

    fn seats(rig: &Rig) -> Vec<(f32, f32)> {
        rig.boxes.iter().flatten().map(|b| (b.x, b.y)).collect()
    }

    #[test]
    fn a_chain_stands_in_the_middle_from_left_to_right() {
        let rig = wired(&["cab_open12", "amp_tweed"], &[(Input(0), At(1), 1.0), (At(1), At(0), 1.0), (At(0), Output, 1.0)]);
        assert_eq!(seats(&rig), [(4.0, 1.0), (3.0, 1.0)]);
    }

    #[test]
    fn an_echo_beside_the_way_stands_below_it() {
        let devices = ["squeeze", "amp_black", "cab_open212", "tape_echo", "spring", "room", "tape"];
        let mut cables = vec![(Input(0), At(0), 1.0), (At(0), At(1), 1.0), (At(1), At(2), 1.0), (At(2), At(5), 1.0), (At(5), At(6), 1.0)];
        cables.extend([(At(6), Output, 1.0), (At(2), At(3), 0.6), (At(3), At(4), 0.8), (At(4), At(6), 1.0), (At(4), At(3), 0.3)]);
        let rig = wired(&devices, &cables);
        let at = seats(&rig);
        let top = [at[0], at[1], at[2], at[5], at[6]];
        assert_eq!(top.map(|at| at.0), [1.5, 2.5, 3.5, 4.5, 5.5]);
        assert!(top.iter().all(|at| at.1 == 0.5), "{at:?}");
        assert_eq!((at[3], at[4]), ((4.0, 1.5), (5.0, 1.5)));
    }

    #[test]
    fn a_box_beside_the_amp_stands_below_it() {
        let devices = ["squeeze", "amp_fliptop", "cab_bass15", "direct", "mixer"];
        let mut cables = vec![(Input(0), At(0), 1.0), (At(0), At(1), 1.0), (At(1), At(2), 1.0), (At(2), At(4), 1.0)];
        cables.extend([(At(0), At(3), 1.0), (At(3), At(4), 0.8), (At(4), Output, 1.0)]);
        let at = seats(&wired(&devices, &cables));
        assert_eq!((at[3].1, at[3].0), (at[1].1 + 1.0, 0.5 * (at[1].0 + at[2].0)));
    }

    #[test]
    fn a_very_long_way_goes_on_in_the_next_row() {
        let mut cables: Vec<_> = (0..11).map(|i| (At(i), At(i + 1), 1.0)).collect();
        cables.extend([(Input(0), At(0), 1.0), (At(11), Output, 1.0)]);
        let at = seats(&wired(&["squeeze"; 12], &cables));
        assert_eq!((at[0], at[5], at[6], at[11]), ((1.0, 0.5), (6.0, 0.5), (1.0, 1.5), (6.0, 1.5)));
    }

    /// Whatever is wired to what: nothing on top of anything else, and nothing far away.
    #[test]
    fn no_two_boxes_share_a_place() {
        let mut seed = 7u32;
        let mut dice = |n: u32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) % n
        };
        for _ in 0..2000 {
            let mut rig = Rig::EMPTY;
            for _ in 0..dice(13) {
                rig.add(["squeeze", "tape_echo", "room", "amp_black"][dice(4) as usize], 0.0, 0.0);
            }
            for _ in 0..dice(25) {
                let end = |i: u32| if i < 12 { At(i as u8) } else { Output };
                let from = dice(14);
                rig.connect(if from < 12 { At(from as u8) } else { Input(from as u8 - 12) }, end(dice(13)), dice(200) as f32 / 100.0);
            }
            tidy(&mut rig);
            let at = seats(&rig);
            for (i, a) in at.iter().enumerate() {
                assert!(a.0 >= 1.0 && a.0 <= 12.5 && a.1 >= 0.0 && a.1 <= 13.0, "{at:?}");
                assert!(at[..i].iter().all(|b| a.1 != b.1 || (a.0 - b.0).abs() >= 1.0), "{at:?}");
            }
            let again = { let mut again = rig; tidy(&mut again); again };
            assert_eq!(again, rig, "tidy is tidy");
        }
    }
}
