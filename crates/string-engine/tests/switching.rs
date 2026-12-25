//! Knobs, switches and patches that change while strings ring.

mod common;
use common::*;
use string_engine::params::{exposed, table};
use string_engine::render::engine;
use string_engine::{factory_patches, Engine, Kind, Patch};

/// What an edge has and a note that rings on has not: the largest third difference in each
/// millisecond. Steps and corners stand out of it by tens of dB.
fn edges(x: &[f32]) -> Vec<f64> {
    let third: Vec<f32> = x.windows(4).map(|w| w[3] - 3.0 * w[2] + 3.0 * w[1] - w[0]).collect();
    third.chunks(48).map(peak).collect()
}

/// Does something to a note that rings, five times, and says how far the worst edge within 12 ms of
/// it stands out: in dB over the worst of the rest (a fuzz that
/// comes on has edges, and goes on having them). Nothing counts that is under 36 dB below the note
/// as it is by then: a loudness that is on its way bends a smooth wave as much. Five times, as a
/// step is only as high as the wave is at that moment.
fn click(from: &Patch, change: &dyn Fn(&mut Engine, usize)) -> f64 {
    const AT: usize = 12_019;
    const EVERY: usize = 1_499;
    const NEAR: usize = 576;
    let mut e = engine(from, SR);
    keys(from.kind).iter().for_each(|k| e.note_on(*k, 0.8));
    let n = AT + 5 * EVERY;
    let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
    e.process(&mut l[..AT], &mut r[..AT]);
    for i in 0..5 {
        change(&mut e, i);
        let span = AT + i * EVERY..AT + (i + 1) * EVERY;
        e.process(&mut l[span.clone()], &mut r[span]);
    }
    let mut worst = -99.0f64;
    for x in [&l, &r] {
        let top = |part: &[f32]| edges(part).into_iter().fold(0.0, f64::max);
        let changes = || (0..5).map(|i| AT + i * EVERY);
        let rest = changes().map(|c| top(&x[c + NEAR..c + EVERY - 3])).fold(top(&x[AT - 4800..AT]), f64::max);
        let hit = changes().map(|c| top(&x[c - 3..c + NEAR])).fold(0.0, f64::max);
        worst = worst.max(db(hit / rest.max(0.016 * peak(&x[AT - 2400..])).max(1e-5)));
    }
    worst
}

/// From one patch to the other and back, and so on.
fn between(from: &Patch, to: &Patch) -> f64 {
    click(from, &|e, i| {
        let patch = if i % 2 == 0 { to } else { from };
        e.set_grooves(&patch.grooves);
        e.set_values(&patch.values);
    })
}

/// Rings on, with the rack that is under test and without hum.
fn ringing(kind: Kind) -> Patch {
    let p = Patch::init(kind).with("play_human", 0.0).with("play_style", if kind.is_guitar() { 1.0 } else { 0.0 });
    if kind == Kind::Upright { p } else { p.with("pickup_hum", 0.0) }
}

#[test]
fn no_knob_and_no_switch_clicks() {
    let loud = std::thread::scope(|scope| {
        let of = |kind: Kind, full: bool| {
            move || {
                let mut loud = Vec::new();
                let mut patch = ringing(kind);
                if full {
                    let on = |i: &&usize| table(kind)[**i].key.ends_with("_on") && table(kind)[**i].block.key != "groove";
                    exposed(kind).iter().filter(on).for_each(|i| patch.values[*i] = 1.0);
                }
                for &i in exposed(kind) {
                    let p = &table(kind)[i];
                    // These do something to the strings themselves, which is to be heard.
                    if matches!(p.block.key, "groove" | "chord" | "bass") || matches!(&*p.key, "play_neck" | "play_right_keys") {
                        continue;
                    }
                    for to in [p.spec.min, p.spec.max].into_iter().filter(|to| *to != patch.values[i]) {
                        let mut other = patch.clone();
                        other.values[i] = to;
                        let c = between(&patch, &other);
                        // Ramps of 6 ms come to 12, the box of the bass without its glide to 22.
                        if c > 13.0 {
                            loud.push(format!("{kind:?} {} to {to}, all on: {full}: {c:.0} dB", p.key));
                        }
                    }
                }
                loud
            }
        };
        // Once as it comes, once with every box on the floor and on the desk switched on.
        let threads = Kind::ALL.map(|kind| [false, true].map(|full| scope.spawn(of(kind, full))));
        threads.into_iter().flatten().flat_map(|t| t.join().unwrap()).collect::<Vec<_>>()
    });
    assert!(loud.is_empty(), "{} clicks:\n{}", loud.len(), loud.join("\n"));
}

#[test]
fn another_patch_comes_in_without_a_click() {
    for kind in Kind::ALL {
        let patches = factory_patches(kind);
        let mut far = ringing(kind);
        for &i in exposed(kind) {
            let p = &table(kind)[i];
            if !matches!(p.block.key, "groove" | "chord" | "bass" | "play") {
                far.values[i] = if p.spec.default < 0.5 * (p.spec.min + p.spec.max) { p.spec.max } else { p.spec.min };
            }
        }
        far.set("master_volume", -6.0);
        for (from, to) in [(&ringing(kind), &patches[1]), (&ringing(kind), &far), (&far, &ringing(kind))] {
            let c = between(from, to);
            // The fuzz of the old patch may be bright for a moment before the new one has it off.
            assert!(c < 18.0, "{kind:?} {} to {}: {c:.0} dB", from.name, to.name);
        }
    }
}

#[test]
fn new_strings_are_for_new_notes() {
    for kind in Kind::ALL.into_iter().filter(|k| k.string_names().len() > 1) {
        let p = ringing(kind);
        let mut e = engine(&p, SR);
        let key = keys(kind)[0];
        e.note_on(key, 0.8);
        run(&mut e, 0.4);
        let before = rms(&run(&mut e, 0.1)[0]);
        e.set_values(&p.clone().with("strings_kind", (kind.string_names().len() - 1) as f32).values);
        let after = rms(&run(&mut e, 0.1)[0]);
        assert!((db(after / before)).abs() < 4.0, "{kind:?}: what rings goes on, {:.1} dB", db(after / before));
        e.note_off(key);
        run(&mut e, 0.1);
        e.note_on(key, 0.8);
        assert!(peak(&run(&mut e, 0.3)[0]) > 0.03, "{kind:?} plays on the new ones");
        e.note_off(key);
        assert!(until_idle(&mut e, 12.0).is_some());
    }
}

#[test]
fn all_off_fades_and_does_not_crack() {
    for kind in Kind::ALL {
        let c = click(&ringing(kind), &|e, _| e.all_off());
        assert!(c < 6.0, "{kind:?}: {c:.0} dB");
    }
}
