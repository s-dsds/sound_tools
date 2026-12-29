//! The clean versions of the played kits: the old kits with their dirt turned off, to the bit.

use drum_synth::analysis::{peak, rms, to_db};
use pads_engine::{kit_named, BusSettings, Controls, Engine};
use std::sync::Arc;

const PAIRS: [(&str, &str); 4] =
    [("Dry Seventies Clean", "Dry Seventies"), ("Break Room Clean", "Break Room"), ("Two-Tone Clean", "Two-Tone"), ("One Drop Clean", "One Drop")];

/// Two bars of kick, snare and hats; left, then right.
fn beat(name: &str, change: impl Fn(&mut BusSettings)) -> [Vec<f32>; 2] {
    let ready = kit_named(name).unwrap();
    let mut bus = ready.bus;
    change(&mut bus);
    let mut e = Engine::new(48_000.0, 240);
    e.controls = bus.on(Controls::default());
    drop(e.set_kit(Arc::new(ready.kit)));
    let mut out = [Vec::new(), Vec::new()];
    for block in 0..900 {
        if block % 25 == 0 {
            let step = block / 25;
            e.note_on(6, [0.8, 0.5][step % 2]);
            if matches!(step % 16, 0 | 7 | 10) {
                e.note_on(0, 1.0);
            }
            if step % 8 == 4 {
                e.note_on(2, 0.95);
            }
        }
        e.process(240);
        let (l, r) = e.bus(0);
        out[0].extend_from_slice(l);
        out[1].extend_from_slice(r);
    }
    out
}

#[test]
fn a_clean_kit_is_bit_by_bit_the_old_one_with_its_dirt_turned_off() {
    for (clean, old) in PAIRS {
        let room = kit_named(clean).unwrap().bus.room;
        let washed = beat(old, |b| (b.grit, b.clip, b.glue, b.room) = (0.0, 0.0, 0.1, room));
        assert!(beat(clean, |_| ()) == washed, "{clean}");
        assert!(beat(old, |_| ()) != washed, "{old} had something to turn off");
    }
}

#[test]
fn a_clean_kit_keeps_the_fronts_that_the_tape_took() {
    for (clean, old) in PAIRS {
        let [now, before] = [clean, old].map(|name| {
            let [l, r] = beat(name, |_| ());
            let top = to_db(peak(&l).max(peak(&r)));
            (top, top - to_db(rms(&l).max(rms(&r))))
        });
        println!("{clean:<20} peak {:5.1} dB, crest {:4.1}; {old} peak {:5.1}, crest {:4.1}", now.0, now.1, before.0, before.1);
        assert!(now.1 > before.1 + 1.0, "{clean}: {:.1} dB of crest, {:.1} before", now.1, before.1);
        assert!(now.0 < 6.0, "{clean} peaks at {:.1} dB", now.0);
    }
}
