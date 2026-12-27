//! Machines that are heard alone, in renders and live, held against the same song with mutes.

mod common;

use common::*;
use hum_engine::Engine;
use hum_link::{Link, Play, Point, Render};
use hum_song::{Builder, CableId, MachineId, Song, TrackSpec};
use std::sync::Arc;

/// Growl goes into an echo; Roots and Pads go into a repeater, which stands for a bus.
struct Band {
    b: Builder,
    growl: MachineId,
    echo: MachineId,
    roots: MachineId,
    pads: MachineId,
    bus: MachineId,
}

fn band(engine: &mut Engine) -> Band {
    let mut b = Builder::new("Band", 140.0);
    let mut make = |id: &str| add(engine, &mut b, &format!("com.dsds.{id}"), id);
    let [growl, roots, pads, echo, bus] = ["growl", "roots", "pads", "dubwise", "repeater"].map(&mut make);
    b.through(growl, echo);
    b.through(roots, bus);
    b.through(pads, bus);
    let tracks: Vec<_> = [growl, roots, pads].iter().map(|player| TrackSpec::notes("Notes", b.instrument(*player), 1)).collect();
    let pattern = b.pattern("A", 16, &tracks, "00: C-3 .. 7F | C-2 .. 60 | G-3 .. 70\n08: G-3 | A-2 | E-4\n0C: === | === | ===");
    b.play(pattern, 0.0);
    Band { b, growl, echo, roots, pads, bus }
}

fn with_solo(song: &Song, solo: &[MachineId]) -> Arc<Song> {
    let mut song = song.clone();
    solo.iter().for_each(|id| song.machine_mut(*id).unwrap().solo = true);
    Arc::new(song)
}

fn with_mutes(song: &Song, machines: &[MachineId], cables: &[CableId]) -> Arc<Song> {
    let mut song = song.clone();
    machines.iter().for_each(|id| song.machine_mut(*id).unwrap().muted = true);
    cables.iter().for_each(|id| song.mute_cable(*id, true).unwrap());
    Arc::new(song)
}

#[test]
fn a_render_with_a_solo_is_to_the_last_sample_one_with_all_the_others_muted() {
    let mut engine = engine();
    let Band { mut b, growl, echo, roots, pads, bus } = band(&mut engine);
    // Past the end as well: the echo of what is not heard must not be there either.
    let mut hear = |song: Arc<Song>| hear(&mut engine, &Render { tail: 0.5, ..everything(&song) });
    let cases: [(&[MachineId], &[MachineId]); 4] =
        [(&[growl], &[roots, pads, bus]), (&[bus], &[growl, echo]), (&[roots], &[growl, echo, pads]), (&[growl, roots], &[pads])];
    for (solo, muted) in cases {
        let alone = hear(with_solo(&b.song, solo));
        assert!(peak(&alone[0]) > 0.001, "{solo:?} is heard");
        assert_same(&alone, &hear(with_mutes(&b.song, muted, &[])));
    }
    // The dry sound beside an echo that is solo does not pass through it.
    let dry = b.song.connect_audio(growl, b.song.master_id()).unwrap();
    assert_same(&hear(with_solo(&b.song, &[echo])), &hear(with_mutes(&b.song, &[roots, pads, bus], &[dry])));
    // A mute counts for more.
    let mut both = Song::clone(&with_solo(&b.song, &[bus]));
    both.machine_mut(bus).unwrap().muted = true;
    assert_eq!(peak(&hear(Arc::new(both))[0]), 0.0);
}

/// Two steady tones, so that whatever is not smooth comes from the switching.
#[test]
fn a_solo_that_is_switched_live_fades_as_a_mute_does() {
    let mut first = engine();
    let mut b = Builder::new("Steady", 120.0);
    let gates = [add_gate(&mut first, &mut b, "One"), add_gate(&mut first, &mut b, "Two")];
    let numbers = gates.map(|gate| b.instrument(gate));
    let tracks = [TrackSpec::notes("One", numbers[0], 1), TrackSpec::notes("Two", numbers[1], 1)];
    let pattern = b.pattern("A", 8, &tracks, "00: C-4 .. 7F | E-4 .. 7F");
    b.play(pattern, 0.0);
    let open = Arc::new(b.song.clone());
    let listen = |there: Arc<Song>| {
        let mut live = engine();
        live.set_song(&open);
        live.play(Play::Song { from: 0.0 });
        let mut heard = pull(&mut live, 8000, &[256]);
        for song in [&there, &open] {
            live.set_song(song);
            heard.iter_mut().zip(pull(&mut live, 8000, &[256])).for_each(|(all, part)| all.extend(part));
        }
        heard
    };
    let (alone, muted) = (listen(with_solo(&b.song, &[gates[0]])), listen(with_mutes(&b.song, &[gates[1]], &[])));
    assert_same(&alone, &muted);
    let left = &alone[0];
    let near = |found: f32, expected: f32| assert!((found - expected).abs() < 1e-5, "{found} instead of {expected}");
    near(left[7999], 0.2);
    near(left[15_999], 0.1);
    near(left[23_999], 0.2);
    // Where one pull ends and the next begins a few frames are left out.
    for part in left.chunks(8000).skip(1) {
        let step = part.windows(2).map(|two| (two[1] - two[0]).abs()).fold(0.0, f32::max);
        assert!((0.0001..0.001).contains(&step), "a step of {step}");
    }
}

#[test]
fn a_cable_carries_in_a_render_what_it_carries_in_the_song() {
    let mut engine = engine();
    let Band { b, roots, pads, bus, growl, .. } = band(&mut engine);
    let out = |machine| Point::Cable(b.song.cables_out_of(machine).next().unwrap().id);
    let mut hear = |song: Arc<Song>, point| hear(&mut engine, &Render { point, ..everything(&song) });
    let alone = with_solo(&b.song, &[roots]);
    assert_same(&hear(alone.clone(), out(bus)), &hear(with_mutes(&b.song, &[pads], &[]), out(bus)));
    assert_eq!(peak(&hear(alone, out(growl))[0]), 0.0);
    // The echo that is solo stands behind the cable, and is not there while this is rendered.
    let behind = with_solo(&b.song, &[bus]);
    assert!(peak(&hear(behind, out(roots))[0]) > 0.001);
}
