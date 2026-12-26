use super::*;
use crate::factory_patches;
use crate::rig::{row, Board, Category, DeviceBox, End, Grip, Handle, Rig, BOXES, HANDS};

/// Every way between two takes of every sound.
fn ways() -> impl Iterator<Item = (Kind, usize, usize, usize)> {
    Kind::INSTRUMENTS.into_iter().flat_map(|kind| {
        let takes = kind.takes().len();
        (0..factory_patches(kind).len())
            .flat_map(move |i| (0..takes).flat_map(move |a| (0..takes).map(move |b| (kind, i, a, b))))
    })
}

fn wet(rig: &Rig) -> bool {
    (0..BOXES).any(|i| rig.device(i).is_some_and(|m| matches!(m.category, Category::Echoes | Category::Spaces)))
}

#[test]
fn takes_have_keys_and_names_of_their_own() {
    for kind in Kind::INSTRUMENTS {
        let takes = kind.takes();
        assert!((2..=4).contains(&takes.len()));
        for (i, take) in takes.iter().enumerate() {
            assert_eq!(kind.take_named(take.key), Some(i));
            assert!(!take.name.is_empty() && take.about.ends_with('.'));
            assert!(takes[..i].iter().all(|t| t.name != take.name));
        }
        assert_eq!(kind.take_named("no such take"), None);
    }
}

#[test]
fn a_factory_sound_becomes_exactly_the_one_of_the_other_take() {
    for (kind, i, a, b) in ways() {
        let (from, to) = (factory_take(kind, i, a), factory_take(kind, i, b));
        assert_eq!(from.in_take(b).as_ref(), Some(to), "{kind:?} {} from {a} to {b}", from.name);
    }
}

#[test]
fn takes_differ_where_they_should() {
    for (kind, i, a, b) in ways().filter(|(_, _, a, b)| a < b) {
        let (from, to) = (factory_take(kind, i, a), factory_take(kind, i, b));
        assert!(from.values != to.values, "{kind:?} {} is the same in {a} and {b}", from.name);
        for key in ["play_wheel", "play_press", "groove_on", "groove_feel", "master_tune", "master_width"] {
            assert_eq!(from.get(key), to.get(key), "{kind:?} {}: {key}", from.name);
        }
    }
}

#[test]
fn no_factory_sound_has_an_echo_or_a_room() {
    for (kind, i, take, _) in ways().filter(|(_, _, a, b)| a == b) {
        let patch = factory_take(kind, i, take);
        assert!(!wet(&patch.rig), "{kind:?} {} in take {take}", patch.name);
    }
}

#[test]
fn work_on_a_sound_survives_another_take() {
    for kind in Kind::INSTRUMENTS {
        let mut mine = factory_take(kind, 1, 0).clone();
        mine.name = "Mine".into();
        mine.grooves[5] = mine.grooves[0];
        mine.set("play_neck", 9.0);
        mine.set("groove_swing", 0.61);
        mine.set("play_bend", 7.0);
        let volume = mine.get("master_volume").unwrap();
        mine.set("master_volume", volume - 2.0);
        // What the takes are about goes with the take, also if it has been turned.
        mine.set("strings_bright", 0.97);
        for take in 1..kind.takes().len() {
            let other = mine.in_take(take).unwrap();
            let factory = factory_take(kind, 1, take);
            assert_eq!((other.name.as_str(), usize::from(other.take), other.origin), ("Mine", take, mine.origin));
            assert_eq!(other.grooves, mine.grooves);
            for (key, v) in [("play_neck", 9.0), ("groove_swing", 0.61), ("play_bend", 7.0)] {
                assert_eq!(other.get(key), Some(v), "{kind:?} {key}");
            }
            assert_eq!(other.get("strings_bright"), factory.get("strings_bright"), "{kind:?}");
            let [now, then] = [&other, factory].map(|p| p.get("master_volume").unwrap());
            assert!((now - then + 2.0).abs() < 1e-4);
            // And back again.
            let back = other.in_take(0).unwrap();
            assert_eq!(back.get("master_volume"), mine.get("master_volume"));
            assert_eq!(back.get("play_bend"), Some(7.0));
        }
    }
}

/// The place of a device, and the cables of a rig as pairs of keys.
fn at(board: &Board, key: &str) -> usize {
    board.rig.find(|m| m.key == key).unwrap_or_else(|| panic!("no {key}"))
}
fn wired(rig: &Rig) -> Vec<(String, String)> {
    let name = |end: End| match end {
        End::Box(b) => rig.device(b.into()).unwrap().key.to_string(),
        other => format!("{other:?}"),
    };
    let mut all: Vec<_> = rig.cables.iter().flatten().map(|c| (name(c.from), name(c.to))).collect();
    all.sort();
    all
}

#[test]
fn boxes_and_cables_of_ones_own_go_along() {
    // An echo of one's own behind everything, and the tape turned.
    for (kind, take) in [(Kind::Wacka, 1), (Kind::Roots, 1), (Kind::Upright, 2)] {
        let from = factory_take(kind, 0, 0).clone();
        let mut board = from.board();
        let last = board.rig.cables.iter().flatten().find(|c| c.to == End::Output).unwrap().from;
        let echo = board.put("tape_echo", (9.0, 2.0), &[("feedback", 0.62)]).unwrap();
        board.rig.connect(last, End::Box(echo), 0.7);
        board.rig.connect(End::Box(echo), End::Output, 1.0);
        let mut mine = from;
        mine.set_board(&board);
        let other = mine.in_take(take).unwrap();
        let (now, factory) = (other.board(), factory_take(kind, 0, take).board());
        let echo = at(&now, "tape_echo");
        assert!((now.get(echo, "feedback").unwrap() - 0.62).abs() < 1e-3);
        let ways = wired(&now.rig);
        for way in wired(&factory.rig) {
            assert!(ways.contains(&way), "{kind:?} lost {way:?}");
        }
        // It hears what the box it stood behind heard: an Upright has two ways to the output where a tape was.
        let (into, out) = ("tape_echo", "Output");
        let heard: Vec<&String> = ways.iter().filter(|w| w.1 == into).map(|w| &w.0).collect();
        let last: Vec<String> = wired(&factory.rig).into_iter().filter(|w| w.1 == out).map(|w| w.0).collect();
        assert!(!heard.is_empty() && heard.iter().all(|from| last.contains(from)), "{kind:?} {ways:?}");
        assert_eq!(ways.len(), wired(&factory.rig).len() + heard.len() + 1, "{kind:?} {ways:?}");
        assert!(ways.contains(&("tape_echo".into(), "Output".into())));
        // Everything after that goes back the same way.
        assert_eq!(wired(&other.in_take(0).unwrap().rig), wired(&mine.rig), "{kind:?}");
    }
}

#[test]
fn a_box_taken_out_stays_out_and_an_exchanged_one_stays_exchanged() {
    let from = factory_take(Kind::Wacka, 0, 0);
    let mut board = from.board();
    let comp = at(&board, "squeeze");
    board.rig.remove(comp as u8);
    let after = board.rig.find(|m| m.key == "wah").unwrap();
    board.rig.connect(End::Input(0), End::Box(after as u8), 1.0);
    let amp = board.rig.find(|m| m.category == Category::Amps).unwrap();
    board.exchange(amp, "amp_chime");
    let mut mine = from.clone();
    mine.set_board(&board);
    let other = mine.in_take(1).unwrap().board();
    assert!(other.rig.find(|m| m.key == "squeeze").is_none());
    assert!(other.rig.find(|m| m.key == "amp_chime").is_some());
    assert_eq!(wired(&other.rig), wired(&board.rig));
}

#[test]
fn another_rig_altogether_is_left_alone() {
    let mut mine = factory_take(Kind::Roots, 3, 1).clone();
    let whole = crate::rigs::rigs().iter().find(|r| r.name() == "Bare Wire").unwrap();
    mine.set_board(&whole.board);
    let other = mine.in_take(0).unwrap();
    assert_eq!(other.board(), whole.board);
    assert_eq!(other.get("hand_place"), factory_take(Kind::Roots, 3, 0).get("hand_place"));
    // And an empty one stays empty.
    mine.set_board(&Board::EMPTY);
    assert_eq!(mine.in_take(0).unwrap().board(), Board::EMPTY);
}

#[test]
fn a_hand_on_a_box_of_ones_own_keeps_it() {
    let from = factory_take(Kind::Offbeat, 2, 0);
    let mut board = from.board();
    let echo = board.put("tape_echo", (9.0, 2.0), &[("feedback", 0.62)]).unwrap();
    board.rig.connect(End::Input(0), End::Box(echo), 0.0);
    board.rig.connect(End::Box(echo), End::Output, 1.0);
    let send = board.rig.between(End::Input(0), End::Box(echo)).unwrap();
    board.rig.hands[0] = Some(Grip { on: Handle::Cable(send as u8), to: 1.0 });
    let mut mine = from.clone();
    mine.set_board(&board);
    let other = mine.in_take(1).unwrap().board();
    let Some(Grip { on: Handle::Cable(i), to }) = other.rig.hands[0] else { panic!("{:?}", other.rig.hands) };
    let cable = other.rig.cables[usize::from(i)].unwrap();
    assert_eq!((cable.from, cable.to, to), (End::Input(0), End::Box(at(&other, "tape_echo") as u8), 1.0));
}

/// Whatever somebody has done to a rig, there is one afterwards that is clean, and one that sounds if the
/// first did.
#[test]
fn nothing_one_can_build_breaks_it() {
    let mut seed = 0x9E37_79B9u32;
    let mut roll = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as usize % n
    };
    let keys: Vec<_> = crate::rig::models().map(|m| m.key).collect();
    for round in 0..400 {
        let kind = Kind::INSTRUMENTS[roll(Kind::INSTRUMENTS.len())];
        let takes = kind.takes().len();
        let mut mine = factory_take(kind, roll(factory_patches(kind).len()), roll(takes)).clone();
        let mut board = mine.board();
        for _ in 0..roll(8) {
            let end = |n: usize| if n < BOXES { End::Box(n as u8) } else { End::Input(0) };
            match roll(5) {
                0 => board.rig.remove(roll(BOXES) as u8),
                1 => {
                    board.put(keys[roll(keys.len())], (roll(12) as f32, roll(3) as f32), &[]);
                }
                2 => {
                    board.rig.connect(end(roll(BOXES + 1)), end(roll(BOXES)), 0.5);
                }
                3 => board.rig.cables[roll(12)] = None,
                _ => board.rig.hands[roll(HANDS)] = Some(Grip { on: Handle::Knob { place: roll(BOXES) as u8, knob: 0 }, to: 1.0 }),
            }
        }
        let board = board.sanitized();
        mine.set_board(&board);
        for take in 0..takes {
            let other = mine.in_take(take).unwrap().board();
            assert_eq!(other.sanitized(), other, "round {round}");
            let sounds = |b: &Board| b.rig.cables.iter().flatten().any(|c| c.to == End::Output);
            assert!(sounds(&other) || !sounds(&board), "round {round}");
            let count = |b: &Board| b.rig.boxes.iter().flatten().filter(|b: &&DeviceBox| usize::from(b.device) < keys.len()).count();
            assert!(count(&other) <= BOXES);
        }
    }
    assert!(row("tape_echo").is_some());
}

#[test]
fn takes_that_are_not_there_and_sounds_nobody_knows_are_left_alone() {
    let known = factory_take(Kind::Roots, 1, 0);
    assert!(known.in_take(9).is_none());
    let mut unknown = known.clone();
    unknown.origin = crate::rig::Name::new("Something Else");
    assert!(unknown.in_take(1).is_none() && origin(&unknown).is_none());
    unknown.origin = crate::rig::Name::EMPTY;
    assert!(unknown.in_take(1).is_none());
}
