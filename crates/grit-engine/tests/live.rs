//! The engine as a host drives it: any block size, any control at any time.

mod common;

use common::*;
use grit_engine::{factory_presets, Engine, Filter, Model, Settings, PICTURE};

/// Plays with changes of the settings and keys at fixed frames, in blocks of these sizes.
fn eventful(blocks: &[usize]) -> [Vec<f32>; 2] {
    let of = |model| Settings { model, ..Settings::default() };
    let events: Vec<(usize, Settings, Option<bool>)> = vec![
        (0, of(Model::Rack12), None),
        (3_333, Settings { rate: Some(9_000.0), drive: 9.0, ..of(Model::Rack12) }, None),
        (7_001, Settings { pitch: 4.0, jitter: 0.2, ..of(Model::Drum12) }, None),
        (12_345, Settings { pitch: -3.5, noise: Some(-50.0), ..of(Model::Drum12) }, Some(true)),
        (20_002, Settings { pitch: 2.0, stretch: 2.5, dull: true, ..of(Model::Micro8) }, None),
        (28_888, Settings { filter: Filter::Off, mix: 0.4, ..of(Model::Keys8) }, Some(false)),
        (33_000, Settings { level: Some(-12.0), width: 0.2, ..of(Model::Keys8) }, None),
    ];
    let mut engine = Engine::new(SR);
    let [mut l, mut r] = music(40_000);
    let (mut at, mut sizes) = (0, blocks.iter().cycle());
    while at < l.len() {
        for (_, settings, key) in events.iter().filter(|e| e.0 == at) {
            engine.settings = *settings;
            match key {
                Some(true) => engine.note_on(40),
                Some(false) => engine.note_off(40),
                None => {}
            }
        }
        let next = events.iter().map(|e| e.0).filter(|e| *e > at).min().unwrap_or(l.len());
        let end = (at + sizes.next().unwrap()).min(next);
        engine.process(&mut l[at..end], &mut r[at..end], 137.0);
        at = end;
    }
    [l, r]
}

#[test]
fn the_block_size_makes_no_difference() {
    let whole = eventful(&[1 << 20]);
    assert!(rms(&whole[0]) > 0.05);
    for blocks in [&[1][..], &[64], &[17, 480, 3, 1000]] {
        assert_eq!(eventful(blocks), whole, "{blocks:?}");
    }
}

#[test]
fn switching_the_machine_or_moving_a_control_does_not_click() {
    let tone = sine(80.0, 0.7, 48_000);
    let base = Settings { bits: Some(16), filter: Filter::Off, rate: Some(40_000.0), ..Settings::default() };
    let steepest = |change: &dyn Fn(&mut Settings, bool)| {
        let mut engine = Engine::new(SR);
        engine.settings = base;
        let (mut l, mut r) = (tone.clone(), tone.clone());
        for (i, start) in (0..48_000).step_by(480).enumerate() {
            change(&mut engine.settings, i % 10 >= 5);
            engine.process(&mut l[start..start + 480], &mut r[start..start + 480], 120.0);
        }
        l[1_000..].windows(2).map(|p| (p[1] - p[0]).abs()).fold(0.0, f32::max)
    };
    let plain = steepest(&|_, _| {});
    assert!(plain < 0.02, "{plain}");
    type Change = (&'static str, fn(&mut Settings, bool));
    let changes: [Change; 7] = [
        ("machine", |s, on| s.model = if on { Model::Drum12 } else { Model::Rack12 }),
        ("filter", |s, on| s.filter = if on { Filter::Model } else { Filter::Off }),
        ("level", |s, on| s.level = Some(if on { -20.0 } else { 0.0 })),
        ("mix", |s, on| s.mix = if on { 0.0 } else { 1.0 }),
        ("rate", |s, on| s.rate = Some(if on { 20_000.0 } else { 40_000.0 })),
        ("pitch", |s, on| s.pitch = if on { 5.0 } else { 0.0 }),
        ("mono", |s, on| s.mono = on),
    ];
    for (name, change) in changes {
        let got = steepest(&change);
        assert!(got < 0.045, "{name}: {got}");
    }
}

#[test]
fn every_preset_makes_a_sound_as_loud_as_it_got_within_reason() {
    let input = music(48_000);
    let before = rms(&input[0]);
    for preset in factory_presets() {
        let [l, r] = through(preset.settings, &input, &[512]);
        let change = 20.0 * (rms(&l[4_000..]) / before).log10();
        assert!((-7.0..7.5).contains(&change), "{}: {change:.1} dB", preset.name);
        assert!(l.iter().chain(&r).all(|x| x.is_finite() && x.abs() < 1.6), "{}", preset.name);
    }
}

#[test]
fn settings_and_sound_that_make_no_sense_do_no_harm() {
    let nan = f64::NAN;
    let mad = Settings {
        drive: nan, bits: Some(99), rate: Some(-5.0), speed_up: 1e9, jitter: nan, noise: Some(nan), pitch: f64::INFINITY,
        cycle: 0.0, crossfade: 9.0, hold: true, hold_beats: nan, stretch: 0.0, mix: 7.0, level: Some(nan), width: -3.0,
        ..Settings::default()
    };
    for sample_rate in [8_000.0, 44_100.0, 192_000.0, nan] {
        let mut engine = Engine::new(sample_rate);
        engine.settings = mad;
        let [mut l, mut r] = music(20_000);
        l[500] = f32::NAN;
        r[600] = f32::INFINITY;
        engine.process(&mut l, &mut r, nan);
        assert!(l.iter().chain(&r).all(|x| x.is_finite() && x.abs() < 40.0), "{sample_rate}");
        engine.settings = Settings::default();
        let [mut l, mut r] = music(20_000);
        engine.process(&mut l, &mut r, 120.0);
        assert!(rms(&l[10_000..]) > 0.1, "and it recovers");
    }
}

#[test]
fn it_sounds_the_same_at_other_sample_rates() {
    for model in Model::ALL {
        let height = |sample_rate: f64| {
            let mut engine = Engine::new(sample_rate);
            engine.settings.model = model;
            let mut l: Vec<f32> =
                (0..sample_rate as usize).map(|n| (0.6 * (std::f64::consts::TAU * 2_000.0 * n as f64 / sample_rate).sin()) as f32).collect();
            let mut r = l.clone();
            engine.process(&mut l, &mut r, 120.0);
            20.0 * rms(&l[l.len() / 2..]).log10()
        };
        for sample_rate in [44_100.0, 96_000.0] {
            let off = height(sample_rate) - height(48_000.0);
            assert!(off.abs() < 0.3, "{model:?} at {sample_rate}: {off:.2} dB");
        }
    }
}

#[test]
fn a_reset_engine_plays_like_a_new_one() {
    let input = music(9_000);
    let settings = Settings { model: Model::Drum12, pitch: 3.0, jitter: 0.3, noise: Some(-60.0), ..Settings::default() };
    let want = through(settings, &input, &[256]);
    let mut engine = Engine::new(SR);
    engine.settings = Settings { model: Model::Micro8, hold: true, ..settings };
    let [mut l, mut r] = music(30_000);
    engine.process(&mut l, &mut r, 120.0);
    engine.note_on(60);
    engine.settings = settings;
    engine.reset();
    let [mut l, mut r] = input;
    for (l, r) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
        engine.process(l, r, 120.0);
    }
    assert_eq!([l, r], want);
}

#[test]
fn the_picture_shows_input_steps_and_output_in_time_with_each_other() {
    let mut engine = Engine::new(SR);
    engine.settings = Settings { rate: Some(6_000.0), filter: Filter::Off, guard: false, ..Settings::default() };
    let mut l = sine(200.0, 0.8, 9_000);
    let mut r = l.clone();
    engine.process(&mut l, &mut r, 120.0);
    let picture = *engine.picture();
    assert!(picture.number >= 7);
    let changes = picture.steps.windows(2).filter(|p| p[0] != p[1]).count();
    assert!((PICTURE / 8 - 3..=PICTURE / 8 + 1).contains(&changes), "a step every 8 frames: {changes}");
    for n in 100..900 {
        // A step holds a value of up to 8 frames ago, in which the sine moves by 0.17 at most.
        assert!((picture.steps[n] - picture.dry[n]).abs() < 0.2, "frame {n}");
        let edge = (n - 1..=n + 2).any(|k| picture.steps[k] != picture.steps[k - 1]);
        assert!(edge || (picture.steps[n] - picture.wet[n]).abs() < 0.05, "frame {n}");
    }
    let told = engine.telemetry();
    assert!((told.rate - 6_000.0).abs() < 1.0 && told.corner == 0.0 && told.held < 0.0 && !told.clipped);
    assert!((told.peak_in - 0.8).abs() < 0.01);
    assert_eq!(engine.telemetry().peak_in, 0.0, "peaks begin anew after a look");
}
