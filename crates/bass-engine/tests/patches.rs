//! Patch files, parameters, and whatever nonsense comes from outside.

mod common;
use bass_engine::params::{self, table, PARAMS};
use bass_engine::patch::*;
use bass_engine::render::engine;
use bass_engine::{factory_patches, resample, Patch, PatchError, Program, Source};
use common::*;
use dsp_kit::spec::Shape;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

fn full() -> Patch {
    let samples = (0..2 * 2048).map(|i| ((i * i) as f32 * 0.37).sin()).collect();
    let mut p = Patch::named("Völl \"quoted\"\n", "Test")
        .lfo(1, Curve::mouth())
        .slot(Slot { source: Source::Env3, target: "delay_time".into(), amount: -0.123_456_79, centered: true, bend: 0.1, via: Some(Source::ModWheel), off: true });
    for (v, s) in p.values.iter_mut().zip(table()) {
        *v = s.spec.from_normalized(0.312_345_68);
    }
    p.tables[1] = TableRef::User(Arc::new(UserTable { name: "Mine".into(), samples }));
    p.fx_order.reverse();
    p.steps = Steps(vec![0.1, 0.2, 0.7]);
    p.sanitize();
    p
}

#[test]
fn a_patch_comes_back_from_its_file_exactly() {
    for p in factory_patches().iter().cloned().chain([full()]) {
        let json = p.to_json();
        assert_eq!(Patch::from_json(json.as_bytes()).unwrap(), p, "{}", p.name);
        assert_eq!(Patch::from_json(json.as_bytes()).unwrap().to_json(), json);
    }
}

#[test]
fn what_is_missing_or_broken_takes_its_default() {
    let p = Patch::from_json(br#"{"format": "dsds.growl"}"#).unwrap();
    assert_eq!(p.values, params::defaults());
    assert_eq!(p.fx_order, Fx::ALL);
    let p = Patch::from_json(
        br#"{"format": "dsds.growl", "version": 99, "name": 7, "new thing": {}, "category": "Kept",
        "values": {"osc1_pos": 0.25, "osc1_level": "loud", "nothing": 1, "filter1_cutoff": 1e30, "osc2_on": 0.7},
        "tables": [{"factory": "gone"}, {"user": "x", "samples": "%%%"}, 3, 4, 5],
        "lfos": [[{"x": 0, "y": 1}, "?", {"x": 1, "y": 0}], "?"],
        "wobble": [{"length": 200, "rate": 9, "shape": "mouth", "low": -4, "high": 9}, {"length": 9}],
        "steps": [0.5, null, 7],
        "slots": [{"source": "lfo9", "target": "osc1_pos", "amount": 1}, {"source": "lfo1", "target": "osc1_on", "amount": 1},
                  {"source": "lfo1", "target": "gone", "amount": 1}, {"source": "lfo1", "target": "osc1_pos", "amount": 5}],
        "macro_names": [null, "Growl"], "fx_order": ["reverb", "reverb", "nope", "eq"]}"#,
    )
    .unwrap();
    let d = Patch::init();
    assert_eq!((p.name.as_str(), p.category.as_str()), ("Init", "Kept"));
    assert_eq!((p.get("osc1_pos"), p.get("osc1_level"), p.get("filter1_cutoff"), p.get("osc2_on")), (Some(0.25), Some(0.7), Some(20_000.0), Some(1.0)));
    assert_eq!(p.tables[1], d.tables[1]);
    assert_eq!(p.lfos[0], Curve::saw_down());
    assert_eq!(p.lfos[1], d.lfos[1]);
    assert_eq!(p.wobble.0, [WobbleStep { length: 20, rate: 9, shape: WobbleShape::Mouth, low: 0.0, high: 1.0 }]);
    assert_eq!(p.steps.0, [0.5, 0.0, 1.0]);
    assert_eq!(p.slots.len(), 1);
    assert_eq!(p.slots[0].amount, 1.0);
    assert_eq!((p.macro_names[0].as_str(), p.macro_names[1].as_str()), ("Macro 1", "Growl"));
    assert_eq!(p.fx_order[..3], [Fx::Reverb, Fx::Eq, Fx::Dist1]);
    // And it plays.
    play(&p, &[(0, Do::On(36, 1.0))], 0.05);
}

#[test]
fn only_something_else_is_an_error() {
    assert!(matches!(Patch::from_json(b"RIFF"), Err(PatchError::Json(_))));
    for other in [&b"[]"[..], b"{}", br#"{"format": "dsds.pads"}"#] {
        assert_eq!(Patch::from_json(other), Err(PatchError::Format));
    }
}

#[test]
fn factory_patches_are_in_order_and_play() {
    let mut names = std::collections::HashSet::new();
    for p in factory_patches() {
        let mut q = p.clone();
        q.sanitize();
        assert_eq!(&q, p, "{} is not in range", p.name);
        assert!(names.insert(&p.name), "{} twice", p.name);
        for t in &p.tables {
            assert!(matches!(t, TableRef::Factory(key) if wavetable::factory(key).is_some()), "{}: {t:?}", p.name);
        }
        let [l, r] = play(p, &[(0, Do::On(29, 0.9))], 1.7);
        let (loud, top) = (db(rms(&l).max(rms(&r))), db(peak(&l).max(peak(&r))));
        assert!((-28.0..-5.0).contains(&loud) && top <= 0.0, "{}: {loud:.1} dB, peak {top:.1} dB", p.name);
    }
}

#[test]
fn junk_values_and_patches_are_harmless() {
    let junk = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e38, -1e38, -0.0, 1e-40];
    let mut p = full();
    for (i, v) in p.values.iter_mut().enumerate() {
        *v = junk[i % junk.len()];
    }
    p.lfos[0] = Curve(vec![Point { x: f32::NAN, y: f32::INFINITY, bend: f32::NAN }; 99]);
    p.lfos[2] = Curve(vec![]);
    p.wobble = Wobble(vec![]);
    p.steps = Steps(vec![f32::NAN; 77]);
    p.tables[0] = TableRef::User(Arc::new(UserTable { name: String::new(), samples: vec![f32::NAN; 5] }));
    p.tables[2] = TableRef::User(Arc::new(UserTable { name: String::new(), samples: vec![] }));
    p.fx_order = [Fx::Eq; Fx::COUNT];
    p.slots = (0..100).map(|i| Slot { source: Source::ALL[i % 25], target: table()[i].key.clone(), amount: f32::NAN, centered: true, bend: 1e9, via: None, off: false }).collect();
    let mut e = engine(&p, SR);
    e.values = p.values;
    e.transport(f64::NAN, Some(f64::INFINITY));
    e.pitch_bend(f32::NAN);
    e.mod_wheel(f32::INFINITY);
    e.pressure(-9.0);
    e.note_on(255, f32::NAN);
    let (mut l, mut r) = (vec![0.0; 20_000], vec![0.0; 20_000]);
    e.process(&mut l, &mut r);
    assert!(l.iter().chain(&r).all(|x| x.is_finite() && x.abs() <= 1.0));
    // Nothing of it is left behind.
    e.values = Patch::init().values;
    drop(e.set_program(Arc::new(Program::new(&Patch::init()))));
    e.all_off();
    e.transport(BPM, None);
    e.pitch_bend(0.0);
    e.process(&mut l, &mut r);
    e.note_on(36, 1.0);
    e.process(&mut l, &mut r);
    assert!(peak(&l[10_000..]) > 0.05 && peak(&l) <= 1.0);
}

#[test]
fn every_parameter_at_its_ends_stays_finite_and_below_full_scale() {
    let mut rng = 1u64;
    for round in 0..60 {
        let mut p = Patch::init();
        for (v, s) in p.values.iter_mut().zip(table()) {
            rng = rng.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            *v = match rng >> 61 {
                0..=2 => s.spec.min,
                3..=5 => s.spec.max,
                _ => s.spec.default,
            };
        }
        for (i, target) in ["osc1_pos", "filter1_cutoff", "voice_tune", "lfo1_rate", "delay_time", "master_split_freq"].iter().enumerate() {
            p = p.route(Source::ALL[(round + i * 3) % 25], target, if i % 2 == 0 { 1.0 } else { -1.0 });
        }
        let [l, r] = play(&p, &[(0, Do::On(29, 1.0)), (4000, Do::On(60, 1.0)), (12_000, Do::Off(60))], 0.4);
        assert!(l.iter().chain(&r).all(|x| x.is_finite() && x.abs() <= 1.0), "round {round}: {}", p.to_json());
    }
}

/// A patch in which every parameter has something to do.
fn everything() -> Patch {
    let mut p = Patch::named("Everything", "")
        .on(&["osc2", "osc3", "noise", "filter1", "filter2", "dist1", "dist2", "squash", "hyper", "phaser", "fxfilter", "shifter", "eq", "delay", "reverb"])
        .with("voice_routing", 0.5)
        .with("voice_glide", 80.0)
        .with("voice_mode", 1.0)
        .with("master_pump", 0.4)
        .with("master_clip", 0.2)
        .with("sub_route", 0.0)
        .with("shifter_shift", 70.0)
        .with("eq_low", 6.0)
        .with("eq_mid", 6.0)
        .with("eq_high", 6.0)
        .with("chaos_smooth", 0.3)
        .with("env1_sustain", 0.6)
        .with("env1_decay", 60.0)
        .with("delay_time", 15.0)
        .with("delay_mix", 0.6)
        .with("reverb_mix", 0.6)
        .route(Source::Env2, "osc1_level", 0.5)
        .route(Source::Env3, "osc2_level", 0.5)
        .route(Source::Lfo1, "filter1_cutoff", 0.3)
        .route(Source::Lfo2, "filter2_cutoff", 0.3)
        .route(Source::Lfo3, "osc3_level", 0.5)
        .route(Source::Lfo4, "noise_level", 0.6)
        .route(Source::Wobble, "osc1_level", -0.4)
        .route(Source::Steps, "osc2_level", -0.4)
        .route(Source::Chaos, "osc3_pan", 0.4);
    for i in 1..=3 {
        p.set(&format!("osc{i}_unison"), 3.0);
        p.set(&format!("osc{i}_warp_mode"), 3.0);
        p.set(&format!("osc{i}_warp"), 0.3);
        p.set(&format!("osc{i}_fm"), 0.2);
        p.set(&format!("osc{i}_fm_source"), 3.0);
        p.set(&format!("osc{i}_phase_rand"), 0.3);
        p.set(&format!("osc{i}_level"), 0.5);
        p.set(&format!("env{i}_sustain"), 0.6);
    }
    for i in 1..=8 {
        p = p.route(Source::ALL[Source::Macro1.index() + i - 1], "voice_tune", 0.01 * i as f32);
    }
    p
}

#[test]
fn every_parameter_is_heard() {
    let base = everything();
    let mut dead = Vec::new();
    for (i, param) in table().iter().enumerate() {
        // What it takes for this one to matter.
        let mut p = base.clone();
        if param.block.key == "lfo" && param.spec.key == "hz" {
            p.set(&param.key.replace("_hz", "_sync"), 0.0);
        }
        if param.key == "voice_glide_mode" {
            p.set("voice_mode", 0.0);
        }
        let from = p.values[i];
        let to = match param.spec.shape {
            Shape::Toggle => 1.0 - from,
            Shape::Choice(labels) => (from as usize + 1) as f32 % labels.len() as f32,
            _ => {
                let n = param.spec.to_normalized(from);
                param.spec.from_normalized(if n > 0.5 { n - 0.6 } else { n + 0.6 })
            }
        };
        let mut q = p.clone();
        q.values[i] = to;
        let events = [
            (0, Do::On(29, 0.5)), (6000, Do::On(34, 0.6)), (6000, Do::Bend(0.5)), (9000, Do::On(88, 1.0)), (12_000, Do::Off(88)),
            (12_000, Do::Off(34)), (12_000, Do::Off(29)), (15_000, Do::On(41, 0.7)),
        ];
        let (a, b) = (play(&p, &events, 0.5), play(&q, &events, 0.5));
        let difference: Vec<f32> = a.iter().flatten().zip(b.iter().flatten()).map(|(a, b)| a - b).collect();
        let off = db(rms(&difference) / rms(&a[0]));
        if off < -55.0 {
            dead.push(format!("{} from {from} to {to}: {off:.0} dB", param.key));
        }
    }
    assert!(dead.is_empty(), "{} of {PARAMS} not heard:\n{}", dead.len(), dead.join("\n"));
}

#[test]
fn the_order_of_the_effects_is_heard() {
    let p = Patch::init().on(&["dist1", "fxfilter"]).with("dist1_drive", 0.8).pick("fxfilter_kind", "Clean low 24").with("fxfilter_cutoff", 300.0);
    let mut q = p.clone();
    q.fx_order.swap(0, 1);
    let [a, b] = [&p, &q].map(|p| play(p, &[(0, Do::On(36, 1.0))], 0.5)[0].clone());
    let bright = |x: &[f32]| click(&x[4800..]) / rms(x);
    assert!(bright(&b) > 3.0 * bright(&a), "the filter tames the distortion only behind it");
}

#[test]
fn swapping_order_and_effects_while_playing_does_not_click() {
    let p = bare().with("sub_route", 3.0).with("eq_low", 6.0).on(&["eq", "fxfilter"]).pick("fxfilter_kind", "Clean low 12");
    let mut q = p.clone();
    q.fx_order.reverse();
    q.set("dist1_on", 1.0);
    q.set("master_split", 1.0);
    let mut e = engine(&p, SR);
    let mut sound = play_in(&mut e, &[(0, Do::On(36, 1.0))], 20_000, &[256], None)[0].clone();
    e.values = q.values;
    drop(e.set_program(Arc::new(Program::new(&q))));
    sound.extend(&play_in(&mut e, &[], 20_000, &[256], None)[0]);
    let steady = click(&sound[30_000..]);
    let c = db((click(&sound[10_000..]) - steady) / peak(&sound));
    assert!(c < -34.0, "{c}");
}

#[test]
fn the_low_split_keeps_the_low_end_mono_and_clean() {
    let p = Patch::init().with("sub_on", 0.0).with("osc1_pan", 0.7).on(&["hyper"]).with("master_split_freq", 200.0);
    let side = |split: f32| {
        let [l, r] = play(&p.clone().with("master_split", split), &[(0, Do::On(31, 1.0))], 1.0);
        let side: Vec<f32> = l.iter().zip(&r).map(|(l, r)| l - r).collect();
        db(tone(&side[9600..], 48.999, SR) / tone(&l[9600..], 48.999, SR))
    };
    assert!(side(0.0) > -20.0 && side(1.0) < -30.0, "{} {}", side(0.0), side(1.0));
}

#[test]
fn a_resampled_patch_sounds_like_the_one_it_came_from() {
    let patches = &factory_patches()[1..];
    // On all cores: it is a lot of rendering.
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()) {
            s.spawn(|| {
                while let Some(p) = patches.get(next.fetch_add(1, Ordering::Relaxed)) {
                    compare_resampled(p);
                }
            });
        }
    });
}

fn compare_resampled(p: &Patch) {
    let new = resample(p);
    let name = &p.name;
    let mut check = new.clone();
    check.sanitize();
    assert_eq!(check, new, "{name}");
    let clean_sub = if p.get("sub_route") == Some(4.0) { p.get("sub_on") } else { Some(0.0) };
    assert_eq!(new.get("sub_on"), clean_sub, "{name}");
    assert_eq!(new.get("osc2_on"), Some(0.0), "{name}");
    assert_eq!(new.slots.len(), 1, "{name}");
    if name == "Clean Sub" {
        return;
    }
    let TableRef::User(t) = &new.tables[0] else { panic!("{name} has no table of its own") };
    assert!(t.samples.len() >= 40 * 2048, "{name}: {} frames", t.samples.len() / 2048);
    let loud = |p: &Patch| {
        // A clean sub is not in the table and drowns everything else in a comparison. The note
        // is held open: distortion hides how it fades before, but not after.
        let sub = if p.get("sub_route") == Some(4.0) { 0.0 } else { p.get("sub_on").unwrap() };
        let steady = p.clone().with("sub_on", sub).with("env1_sustain", 1.0).with("env1_attack", 1.0);
        let steady = steady.with("delay_on", 0.0).with("reverb_on", 0.0).with("master_pump", 0.0);
        let [l, r] = play(&steady, &[(0, Do::On(29, 1.0))], 2.0);
        db((rms(&l) + rms(&r)) * 0.5)
    };
    let (a, b) = (loud(p), loud(&new));
    assert!((a - b).abs() < 3.0, "{name}: {a:.1} dB before, {b:.1} after");
}

#[test]
fn a_resampled_pluck_is_as_loud_as_before() {
    let base = Patch::init().with("env1_sustain", 0.0).with("osc1_level", 0.5);
    for p in [
        base.clone().with("sub_on", 0.0).with("env1_decay", 200.0),
        base.clone().with("sub_on", 0.0).with("env1_decay", 60.0),
        base.clone().with("env1_decay", 150.0),
        base.with("sub_on", 0.0).with("env1_sustain", 1.0).with("env1_attack", 3000.0),
    ] {
        let new = resample(&p);
        for key in ["env1_attack", "env1_decay", "env1_sustain", "master_volume"] {
            assert_eq!(new.get(key), p.get(key), "{key}");
        }
        let loud = |p: &Patch| db(rms(&play(p, &[(0, Do::On(29, 1.0))], 2.0)[0]));
        let (a, b) = (loud(&p), loud(&new));
        assert!((a - b).abs() < 2.5, "{a:.1} dB before, {b:.1} after");
    }
}

#[test]
fn the_sub_can_own_the_lows() {
    let p = Patch::init().with("osc1_level", 0.8).with("sub_octave", 0.0).with("master_split_freq", 200.0).with("master_clip", 0.0);
    let hear = |p: &Patch| play(p, &[(0, Do::On(29, 1.0))], 1.0)[0][9600..].to_vec();
    let low = |x: &[f32]| (db(tone(x, 43.654, SR)), db(tone(x, 43.654 * 10.0, SR)));
    let (plain, owned) = (hear(&p), hear(&p.clone().with("master_sub_only", 1.0)));
    // Without the sub nothing is left under the split, and the highs stay.
    let quiet = p.clone().with("sub_on", 0.0);
    let (all, cut) = (hear(&quiet), hear(&quiet.clone().with("master_sub_only", 1.0)));
    assert!(low(&all).0 - low(&cut).0 > 18.0, "{:?} {:?}", low(&all), low(&cut));
    assert!((low(&all).1 - low(&cut).1).abs() < 1.0);
    // With it, the sub is what it was.
    let alone = hear(&p.clone().with("osc1_on", 0.0));
    assert!((low(&owned).0 - low(&alone).0).abs() < 0.5 && plain != owned, "{:?} {:?}", low(&owned), low(&alone));
    // Without the split it does nothing.
    let open = p.with("master_split", 0.0);
    assert_eq!(hear(&open), hear(&open.clone().with("master_sub_only", 1.0)));
}
