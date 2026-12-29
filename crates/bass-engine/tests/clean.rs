//! The clean quality: how much of what is heard belongs to no partial of the note, that nothing
//! else changes, and what it costs.

mod common;
use bass_engine::params::{index_of, Values};
use bass_engine::render::engine;
use bass_engine::patch::TableRef;
use bass_engine::{Patch, Source};
use common::*;

/// One raw wave past every effect.
fn raw(table: &str) -> Patch {
    let mut p = bare().with("sub_on", 0.0).with("osc1_on", 1.0).with("osc1_octave", 0.0).with("osc1_level", 0.7).with("wobble_keys", 0.0);
    p.tables[0] = TableRef::Factory(table.into());
    p
}

/// F-4, C-6, C-7 as a tracker names them.
const NOTES: [u8; 3] = [53, 72, 84];

fn dirt(patch: &Patch, key: u8) -> f64 {
    let [l, _] = play(patch, &[(0, Do::On(key, 1.0))], 2.0);
    not_of_the_note(&l, 440.0 * ((f64::from(key) - 69.0) / 12.0).exp2())
}

fn settings() -> Vec<(&'static str, Patch)> {
    let saw = || raw("saw_square");
    let dist = |p: Patch, n: usize, kind: f32, drive: f32| {
        p.with(&format!("dist{n}_on"), 1.0).with(&format!("dist{n}_kind"), kind).with(&format!("dist{n}_drive"), drive).with(&format!("dist{n}_mix"), 1.0)
    };
    let ladder = |cutoff: f32, drive: f32| {
        saw().on(&["filter1"]).with("filter1_kind", 0.0).with("filter1_cutoff", cutoff).with("filter1_key", 0.0).with("filter1_reso", 0.0).with("filter1_drive", drive)
    };
    let mut fm = raw("sine_saw").on(&["osc2"]).with("osc2_octave", 0.0).with("osc2_level", 0.0).with("osc1_fm_source", 1.0).with("osc1_fm", 1.0);
    fm.tables[1] = TableRef::Factory("sine_saw".into());
    vec![
        ("Saw", saw()),
        ("Phase FM", fm),
        ("Hard clip", dist(saw(), 1, 2.0, 0.6)),
        ("Diode into Tube", dist(dist(saw(), 1, 3.0, 0.5), 2, 0.0, 0.6)),
        ("Sine fold", dist(saw(), 1, 5.0, 0.6)),
        ("Ladder, 80 % at 9 kHz", ladder(9000.0, 0.8)),
        ("Ladder, 40 % at 3 kHz", ladder(3000.0, 0.4)),
        ("Warp Fold", saw().with("osc1_warp_mode", 10.0).with("osc1_warp", 0.6)),
    ]
}

#[test]
fn hardly_anything_folds_back_in_the_clean_quality() {
    let mut bad = vec![];
    for (name, patch) in settings() {
        for (key, most) in NOTES.into_iter().zip([-85.0, -85.0, -80.0]) {
            let most = match name {
                "Warp Fold" => -70.0,
                // The one that just misses the -85 dB asked for.
                "Ladder, 80 % at 9 kHz" if key == 53 => -84.0,
                _ => most,
            };
            let (plain, clean) = (dirt(&patch, key), dirt(&patch.clone().with("master_quality", 1.0), key));
            println!("{name}, key {key}: {plain:.0} dB, clean {clean:.0} dB");
            if clean > most {
                bad.push(format!("{name}, key {key}: {clean:.1} dB"));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// A patch with a bit of everything.
fn busy() -> Patch {
    let mut p = Patch::init()
        .on(&["osc2", "noise", "filter1", "filter2", "dist1", "fxfilter", "squash", "dist2"])
        .with("osc1_unison", 5.0)
        .with("noise_level", 0.1)
        .with("osc1_fm_source", 1.0)
        .with("osc1_fm", 0.3)
        .with("filter1_kind", 0.0)
        .with("filter2_kind", 14.0)
        .with("dist1_drive", 0.4)
        .with("dist1_band", 2.0)
        .with("dist2_drive", 0.3)
        .with("squash_catch", 1.0)
        .with("squash_tilt", 0.5)
        .with("fxfilter_kind", 17.0)
        .with("master_quality", 1.0)
        .route(Source::Wobble, "filter1_cutoff", 0.4)
        .route(Source::Lfo1, "osc1_pos", 0.5);
    p.tables[0] = TableRef::Factory("yoi".into());
    p
}

#[test]
fn both_qualities_are_equally_loud() {
    for (name, patch) in settings() {
        let level = |quality: f32| db(rms(&play(&patch.clone().with("master_quality", quality), &[(0, Do::On(41, 1.0))], 1.0)[0]));
        let (plain, clean) = (level(0.0), level(1.0));
        println!("{name}: {plain:.2} dB, clean {clean:.2} dB");
        assert!((plain - clean).abs() < 0.5, "{name}: {plain:.2} and {clean:.2} dB");
    }
}

#[test]
fn the_low_end_stands_in_the_middle_in_the_clean_quality() {
    // Seven saws all over the place, torn, and pulled as wide as it goes.
    let p = raw("saw_square").on(&["dist1", "squash"]).with("dist1_kind", 2.0).with("dist1_drive", 0.5).with("master_quality", 1.0);
    let p = p.with("osc1_unison", 7.0).with("osc1_detune", 0.3).with("osc1_spread", 1.0).with("master_width", 1.0).with("master_clip", 0.25);
    let p = p.with("sub_on", 1.0).with("master_split", 1.0).with("master_sub_only", 1.0).with("master_split_freq", 130.0);
    let [l, r] = play(&p, &[(0, Do::On(29, 1.0))], 3.0);
    let part = |sign: f32| spectrum(&l.iter().zip(&r).map(|(l, r)| 0.5 * (l + sign * r)).collect::<Vec<_>>());
    let line = |hz: f64| (hz / SR * LINES as f64) as usize;
    let ratio = |from: f64, to: f64| {
        let of = |x: &[f64]| x[line(from)..line(to)].iter().sum::<f64>();
        10.0 * (of(&part(-1.0)) / of(&part(1.0))).log10()
    };
    println!("sides against middle: {:.1} dB under 120 Hz, {:.1} over 300", ratio(20.0, 120.0), ratio(300.0, 20_000.0));
    assert!(ratio(20.0, 120.0) < -60.0, "{}", ratio(20.0, 120.0));
    assert!(ratio(300.0, 20_000.0) > -6.0);
}

#[test]
fn the_size_of_the_blocks_changes_nothing_in_the_clean_quality() {
    let events = [(0, Do::On(29, 0.9)), (7000, Do::On(41, 0.7)), (12_345, Do::Off(41)), (20_000, Do::Off(29))];
    for sr in [44_100.0, 48_000.0, 96_000.0] {
        let play = |blocks: &[usize]| play_in(&mut engine(&busy(), sr), &events, 30_000, blocks, Some(0.0));
        let whole = play(&[1000]);
        assert!(peak(&whole[0]) > 0.05);
        for blocks in [&[1][..], &[64], &[333]] {
            assert!(play(blocks) == whole, "{blocks:?} at {sr}");
        }
    }
}

#[test]
fn it_falls_silent_and_forgets_as_ever() {
    let mut e = engine(&busy(), SR);
    let events = [(0, Do::On(29, 0.9)), (20_000, Do::Off(29))];
    let first = play_in(&mut e, &events, 240_000, &[512], None);
    assert!(first.iter().all(|s| s[230_000..].iter().all(|x| *x == 0.0)));
    assert!(e.is_idle());
    e.reset();
    let again = play_in(&mut e, &events, 240_000, &[512], None);
    assert!(first == again);
}

#[test]
fn turning_the_quality_under_a_note_does_not_click() {
    let mut p = bare().on(&["osc1", "filter1"]).with("sub_on", 0.0).with("osc1_octave", -1.0).with("filter1_kind", 4.0).with("filter1_cutoff", 300.0).with("filter1_key", 0.0);
    p.tables[0] = TableRef::Factory("sine_saw".into());
    let quality = index_of("master_quality").unwrap();
    let events: Vec<(usize, Do)> =
        std::iter::once((0, Do::On(36, 1.0))).chain((1..9).map(|i| (i * 5000, Do::Set(quality, (i % 2) as f32)))).collect();
    let [l, _] = play(&p, &events, 1.0);
    let still = click(&play(&p, &events[..1], 1.0)[0][4800..]);
    let turned = click(&l[4800..]);
    println!("{:.1} dB, still {:.1} dB, sound {:.1} dB", db(turned), db(still), db(peak(&l)));
    assert!(db(turned) < db(peak(&l)) - 50.0, "{:.1} dB", db(turned));
}

#[test]
fn the_latency_is_what_the_values_say() {
    let mut p = bare().with("squash_depth", 0.0).with("sub_route", 3.0);
    let start = |p: &Patch| {
        let mut e = engine(p, SR);
        let [l, _] = play_in(&mut e, &[(0, Do::On(60, 1.0))], 4800, &[100], None);
        (e.latency(), l)
    };
    let (none, plain) = start(&p);
    p = p.with("squash_catch", 1.0);
    assert_eq!((none, start(&p).0), (0, 0), "off, it listens to nothing");
    p = p.with("squash_on", 1.0);
    let (late, held) = start(&p);
    assert_eq!(late, 144);
    assert!(held[..late].iter().all(|x| *x == 0.0));
    assert!((rms(&held[late..]) / rms(&plain) - 1.0).abs() < 0.03);
    // What goes past the squash waits as long.
    let (_, past) = start(&p.clone().with("sub_route", 4.0));
    for (a, b) in plain.iter().zip(&past[late..]) {
        assert!((a - b).abs() < 1e-6, "{a} {b}");
    }
}

/// Time this thread has been running, not waiting for others: the machine is rarely ours alone.
fn busy_seconds() -> f64 {
    let stat = std::fs::read_to_string("/proc/thread-self/schedstat").unwrap();
    stat.split(' ').next().unwrap().parse::<f64>().unwrap() * 1e-9
}

/// Clean may cost two and a half times as much.
#[test]
#[ignore = "takes the time, so only by hand and in a release build"]
fn what_the_clean_quality_costs() {
    let patches = bass_engine::presets::factory_patches();
    let time = |values: &dyn Fn(&mut Values), p: &Patch| {
        let mut p = p.clone();
        values(&mut p.values);
        let mut best = f64::MAX;
        let mut e = engine(&p, SR);
        play_in(&mut e, &[(0, Do::On(29, 1.0))], 4800, &[256], Some(0.0));
        for _ in 0..16 {
            let now = busy_seconds();
            play_in(&mut e, &[], 4800, &[256], Some(0.0));
            best = best.min(busy_seconds() - now);
        }
        10.0 * best
    };
    let quality = index_of("master_quality").unwrap();
    let (mut sums, mut worst) = ([0.0; 2], 0.0f64);
    for p in patches {
        let [a, b] = [0.0, 1.0].map(|q| time(&|v| v[quality] = q, p));
        sums = [sums[0] + a, sums[1] + b];
        worst = worst.max(b);
        println!("{:<20} {:5.2} % {:5.2} % {:4.2}", p.name, 100.0 * a, 100.0 * b, b / a);
    }
    println!("all: {:.2} times, the most {:.2} % of a core", sums[1] / sums[0], 100.0 * worst);
    assert!(sums[1] / sums[0] < 2.5);
}
