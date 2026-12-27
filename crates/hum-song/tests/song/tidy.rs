//! Where the layout puts the boxes.

use crate::common::{rich, small};
use hum_song::*;
use std::collections::BTreeMap;

/// A song of machines and cables: `Bass > Filter > Master` is two cables of sound, `Hub ~ Bass` one of notes, `Heat : Bass`
/// moves a knob. Names that end with an exclamation mark have no cables.
fn wired(text: &str) -> Song {
    let mut song = Song::new();
    let mut known = BTreeMap::from([("Master", song.master_id())]);
    for part in text.split([';', '\n']).map(str::trim).filter(|part| !part.is_empty()) {
        let words: Vec<&str> = part.split_inclusive(['>', '~', ':']).collect();
        let mut before: Option<(MachineId, char)> = None;
        for word in words {
            let name = word.trim_end_matches(['>', '~', ':']).trim();
            let sign = word.chars().last().unwrap();
            let id = *known.entry(name).or_insert_with(|| {
                if sign == ':' {
                    return song.add_machine(name, MachineKind::Macro, (0, 0)).unwrap();
                }
                let one = || vec!["One".to_owned()];
                let ports = Ports { audio_in: one(), audio_out: one(), note_in: one(), note_out: one() };
                let plugin = PluginRef { format: "clap".into(), id: "test.all".into(), name: String::new(), path: String::new() };
                song.add_plugin(name, plugin, ports, vec![Param::unit(0, "Mix")], (0, 0)).unwrap()
            });
            match before {
                Some((from, '>')) => _ = song.connect_audio(from, id).unwrap(),
                Some((from, '~')) => _ = song.connect_notes(from, id, NoteRule::default()).unwrap(),
                Some((from, _)) => {
                    let end = |machine| ParamTarget { machine, param: 0 };
                    song.connect_control(end(from), end(id), Transfer::identity()).unwrap();
                }
                None => {}
            }
            before = Some((id, sign));
        }
    }
    song.tidy_up();
    song
}

/// Twenty-seven machines, as a whole tune has them: sources, sends to two rooms, buses, a hub and a macro.
const TUNE: &str = "One > Master; Two > Master; Three > Master; Four > Master; Desk > Master
    Echo > Desk; Hall > Desk; Filter > Desk; Duck > Desk; Pump > Desk; Dirt > Desk
    Rack > Filter; Kick > Desk; Kick > Duck; Kick > Pump; Perc > Desk; Perc > Hall; Bass > Duck; Bleep > Desk; Bleep > Echo
    Piano > Dirt; Piano > Desk; Piano > Hall; Piano > Echo; Hammers > Dirt; Hammers > Desk; Hammers > Hall
    Cut > Desk; Cut > Echo; Hoover > Cut; Riser > Cut; Riser > Hall; Strings > Pump; Chops > Rack; Chops > Echo
    Stabs > Dirt; Stabs > Hall; Stabs > Echo; Hub ~ Piano; Hub ~ Hammers
    Lift : Stabs; Lift : Dirt; Lift : Filter; Lift : Echo";

const SMALL: &str = "Kit > Bus > Master; Loop > Bus; Bass > Filter > Master; Keys > Echo > Master; Keys > Master";

fn place(song: &Song, name: &str) -> (i32, i32) {
    song.machines.iter().find(|machine| machine.name == name).unwrap_or_else(|| panic!("no {name}")).place
}

fn all(song: &Song) -> Vec<(MachineId, (i32, i32))> {
    song.machines.iter().map(|machine| (machine.id, machine.place)).collect()
}

fn add(song: &mut Song, name: &str) -> MachineId {
    song.add_machine(name, MachineKind::Tape, (0, 0)).unwrap()
}

/// Songs of many shapes from a simple generator of numbers.
fn many() -> impl Iterator<Item = Song> {
    (1..60u64).map(|seed| {
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut next = move |below: u64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state % below
        };
        let mut lines = vec!["Knob : A0".to_owned()];
        for at in 1..4 + seed % 30 {
            for _ in 0..next(4) {
                let line = format!("A{at} > A{}", next(at));
                if !lines.contains(&line) {
                    lines.push(line);
                }
            }
        }
        lines.push("A0 > Master".into());
        wired(&lines.join(";"))
    })
}

#[test]
fn the_master_is_at_the_right_edge_and_nothing_is_right_of_it() {
    for song in many().chain([wired(TUNE), wired(SMALL)]) {
        assert_eq!(song.master().place, (0, 0));
        let others = song.machines.iter().filter(|machine| machine.kind != MachineKind::Master && machine.kind != MachineKind::Macro);
        for machine in others {
            assert!(machine.place.0 < 0, "{} is at {:?}", machine.name, machine.place);
        }
    }
}

#[test]
fn every_cable_of_sound_and_notes_leads_to_a_later_column() {
    for song in many().chain([wired(TUNE), wired(SMALL)]) {
        for cable in song.cables.iter().filter(|cable| !matches!(cable.kind, CableKind::Control { .. })) {
            let (from, to) = (song.machine(cable.from).unwrap(), song.machine(cable.to).unwrap());
            assert!(from.place.0 + BOX.0 < to.place.0, "{} {:?} to {} {:?}", from.name, from.place, to.name, to.place);
        }
    }
}

#[test]
fn no_box_lies_on_another() {
    let mut lone = wired(TUNE);
    for _ in 0..12 {
        add(&mut lone, "");
    }
    lone.tidy_up();
    for song in many().chain([lone]) {
        for (nth, a) in song.machines.iter().enumerate() {
            for b in &song.machines[..nth] {
                let apart = (a.place.0 - b.place.0).abs() > BOX.0 || (a.place.1 - b.place.1).abs() > BOX.1;
                assert!(apart, "{} {:?} is on {} {:?}", a.name, a.place, b.name, b.place);
            }
        }
    }
}

#[test]
fn the_same_song_is_always_laid_out_the_same_whatever_the_order_of_its_parts() {
    let song = wired(TUNE);
    let mut other = song.clone();
    other.machines.reverse();
    other.cables.reverse();
    other.machines.iter().map(|machine| machine.id).collect::<Vec<_>>().into_iter().for_each(|id| other.move_machine(id, (7, 7)).unwrap());
    other.tidy_up();
    let mut places = all(&other);
    places.reverse();
    assert_eq!(places, all(&song));
}

#[test]
fn a_source_stands_beside_the_effect_that_only_it_feeds() {
    let song = wired(SMALL);
    let (bass, filter) = (place(&song, "Bass"), place(&song, "Filter"));
    assert!((bass.1 - filter.1).abs() <= 2, "{bass:?} {filter:?}");
    assert!(place(&song, "Kit").1.abs_diff(place(&song, "Loop").1) <= 5, "both go to the same bus");
}

/// How many pairs of boxes in one column stand the other way round, of all that are in one column in both songs.
fn turned(before: &Song, after: &Song) -> (usize, usize) {
    let places: BTreeMap<_, _> = after.machines.iter().map(|machine| (machine.id, machine.place)).collect();
    let (mut turned, mut pairs) = (0, 0);
    for (nth, a) in before.machines.iter().enumerate() {
        for b in &before.machines[..nth] {
            let (Some(c), Some(d)) = (places.get(&a.id), places.get(&b.id)) else { continue };
            if a.place.0 == b.place.0 && c.0 == d.0 {
                pairs += 1;
                turned += usize::from((a.place.1 < b.place.1) != (c.1 < d.1));
            }
        }
    }
    (turned, pairs)
}

#[test]
fn one_more_machine_leaves_the_others_nearly_as_they_were() {
    let before = wired(TUNE);
    for (from, to) in [("New", "Desk"), ("New", "Master"), ("New", "Echo"), ("New", "Filter")] {
        let mut after = before.clone();
        let new = add(&mut after, from);
        let to = after.machines.iter().find(|machine| machine.name == to).unwrap().id;
        after.connect_audio(new, to).unwrap();
        after.tidy_up();
        let columns = before.machines.iter().filter(|m| m.kind != MachineKind::Macro && after.machine(m.id).unwrap().place.0 != m.place.0).count();
        assert_eq!(columns, 0, "nobody changes the column");
        let (turned, pairs) = turned(&before, &after);
        assert!(turned * 8 <= pairs, "{turned} of {pairs} pairs turned round");
    }
}

#[test]
fn a_machine_without_cables_joins_the_row_at_the_bottom_and_moves_nobody() {
    let before = wired(TUNE);
    let mut after = before.clone();
    let names: Vec<MachineId> = (0..7).map(|_| add(&mut after, "")).collect();
    after.tidy_up();
    assert_eq!(all(&before), all(&after)[..before.machines.len()]);
    let bottom = all(&before).iter().map(|(_, place)| place.1).max().unwrap();
    assert!(names.iter().all(|&id| after.machine(id).unwrap().place.1 > bottom + BOX.1));
}

#[test]
fn knobs_stand_above_what_they_move_and_a_hub_left_of_what_it_plays() {
    let song = wired(TUNE);
    let top = song.machines.iter().filter(|machine| machine.kind != MachineKind::Macro).map(|machine| machine.place.1).min().unwrap();
    assert!(place(&song, "Lift").1 < top - BOX.1);
    assert!(place(&song, "Hub").0 < place(&song, "Piano").0.min(place(&song, "Hammers").0));
}

#[test]
fn a_song_of_twenty_seven_machines_fits_the_view_at_its_normal_size() {
    let song = wired(TUNE);
    assert_eq!(song.machines.len(), 27);
    // What the machine view shows in a window of 1600 by 1000 pixels, without its panel and lines.
    let (cols, rows) = (140, 58);
    let places: Vec<_> = all(&song).into_iter().map(|(_, place)| place).collect();
    let left = places.iter().map(|place| place.0).min().unwrap();
    let (top, bottom) = (places.iter().map(|place| place.1).min().unwrap(), places.iter().map(|place| place.1).max().unwrap());
    let size = (BOX.0 - left, bottom + BOX.1 - top);
    assert!(size.0 <= cols && size.1 <= rows, "it takes {size:?} cells");
}

#[test]
fn a_circle_of_knobs_or_of_sound_does_not_hang_the_layout() {
    let mut song = wired("A > B > C > Master; X ~ A");
    let id = |song: &Song, name: &str| song.machines.iter().find(|machine| machine.name == name).unwrap().id;
    let (a, b, c) = (id(&song, "A"), id(&song, "B"), id(&song, "C"));
    let end = |machine| ParamTarget { machine, param: 0 };
    song.connect_control(end(a), end(b), Transfer::identity()).unwrap();
    song.connect_control(end(b), end(a), Transfer::identity()).unwrap();
    // The song refuses such a cable, but a file may hold one.
    let back = Cable { id: CableId(900), from: c, to: a, muted: false, kind: song.cables[0].kind.clone() };
    song.cables.push(back.clone());
    song.cables.push(Cable { id: CableId(901), from: b, to: b, ..back });
    song.tidy_up();
    assert!(song.machines.iter().all(|machine| machine.place.0 <= 0));
}

#[test]
fn a_large_song_is_laid_out_in_a_moment() {
    let mut text = String::from("Desk > Master; Room > Desk");
    for nth in 0..150 {
        text += &format!("; S{nth} > F{nth} > B{} > Desk; F{nth} > Room", nth % 12);
    }
    let text: Vec<&str> = text.split("; ").collect();
    let mut seen = std::collections::HashSet::new();
    // Each cable once.
    let text: Vec<String> = text.iter().flat_map(|line| {
        let ends: Vec<&str> = line.split(" > ").collect();
        ends.windows(2).map(|pair| pair.join(" > ")).collect::<Vec<_>>()
    }).filter(|cable| seen.insert(cable.clone())).collect();
    let mut song = wired(&text.join(";"));
    let start = std::time::Instant::now();
    song.tidy_up();
    assert!(start.elapsed().as_secs_f64() < 10.0, "{:?} even in a slow build", start.elapsed());
}

#[test]
fn a_song_stays_tidy_until_a_box_is_moved_by_hand() {
    let mut song = wired(SMALL);
    assert!(Song::new().tidy && song.tidy);
    let before = song.clone();
    add(&mut song, "New");
    song.stay_tidy(&before);
    assert!(place(&song, "New").1 > 0, "it was laid out with the others: {:?}", place(&song, "New"));
    let moved = song.master_id();
    song.move_machine(moved, (3, 3)).unwrap();
    assert!(!song.tidy);
    let before = song.clone();
    add(&mut song, "Another");
    song.stay_tidy(&before);
    assert_eq!((place(&song, "Another"), song.master().place), ((0, 0), (3, 3)), "everything stays where it was put");
    song.tidy_up();
    assert!(song.tidy);
    assert_eq!(song.master().place, (0, 0));
}

#[test]
fn a_change_that_is_no_new_cable_moves_nothing_and_shares_all_boxes() {
    let mut song = wired(SMALL);
    let before = song.clone();
    let cable = song.cables[0].id;
    song.set_cable_gain(cable, 0.3).unwrap();
    song.stay_tidy(&before);
    song.tidy_up();
    assert!(song.machines.iter().zip(&before.machines).all(|(a, b)| std::sync::Arc::ptr_eq(a, b)));
}

#[test]
fn a_file_keeps_whose_the_places_are_and_an_old_one_counts_as_laid_out_by_hand() {
    let song = wired(SMALL);
    let text = to_text(&song, None);
    assert!(text.contains("\"tidy\""));
    assert!(from_text(&text, None).unwrap().song.tidy);
    let old: String = text.lines().filter(|line| !line.contains("\"tidy\"")).map(|line| format!("{line}\n")).collect();
    assert!(!from_text(&old, None).unwrap().song.tidy);
    let mut by_hand = small().song;
    by_hand.move_machine(by_hand.master_id(), (1, 1)).unwrap();
    assert!(!to_text(&by_hand, None).contains("\"tidy\""), "the file is as it was before there was a layout");
    assert!(!from_text(&to_text(&by_hand, None), None).unwrap().song.tidy);
    let mut all_kinds = rich();
    all_kinds.tidy_up();
    assert!(all_kinds.validate().is_empty());
}
