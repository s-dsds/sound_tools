//! What must hold for any setting: the size of the blocks does not matter, nothing jumps when a parameter
//! moves, no preset clips, and nothing runs away.

mod common;
use common::*;
use strip_engine::params::*;
use strip_engine::{presets, Settings, Strip};

/// Everything at work.
fn busy() -> Settings {
    [
        (IN_GAIN, 3.0), (HP_SLOPE, 2.0), (LP_SLOPE, 1.0), (LP_FREQ, 9000.0), (LOW_GAIN, 4.0), (MID1_GAIN, -5.0), (HIGH_GAIN, 3.0),
        (COMP_ON, 1.0), (THRESHOLD, -30.0), (KEY_HP, 100.0), (AUTO_RELEASE, 1.0), (COLOUR_ON, 1.0), (DRIVE, 12.0), (WIDTH, 1.4),
        (MONO_ON, 1.0), (BALANCE, 0.1), (LIMIT_ON, 1.0), (LIMIT_DRIVE, 6.0), (OUT_GAIN, -1.0),
        (SHAPE_ON, 1.0), (SHAPE_ATTACK, 4.0), (SHAPE_SUSTAIN, -4.0), (SHAPE_FROM, 150.0), (TAMER_ON, 1.0), (TAMER_THRESHOLD, -40.0),
    ]
    .into_iter()
    .fold(Settings::default(), |s, (i, v)| s.with(i, v))
}

#[test]
fn the_size_of_the_blocks_does_not_matter() {
    let x = [pink(24_000, -14.0, 1), pink(24_000, -14.0, 2)];
    let key = same(pink(24_000, -14.0, 3));
    // Settings change at fixed frames; between these the blocks are cut as told.
    let rows: Vec<Settings> = (0..8u32)
        .map(|i| {
            let s = busy().with(MID1_FREQ, 200.0 * (i + 1) as f32).with(SHAPE, (i % 3) as f32).with(SOURCE, (i / 2 % 2) as f32);
            s.with(ORDER, (i / 3 % 2) as f32).with(COLOUR_ON, f32::from(i != 5)).with(HP_SLOPE, (i % 3) as f32)
                .with(SHAPE_ON, f32::from(i != 2)).with(SHAPE_FROM, 20.0 * (1 + i % 4) as f32).with(TAMER_ON, f32::from(i != 6))
        })
        .collect();
    let play = |sizes: &[usize]| {
        let mut strip = Strip::new(SR);
        let mut out = x.clone();
        let (mut at, mut k) = (0, 0);
        for (i, s) in rows.iter().enumerate() {
            strip.set(s);
            let end = 3001 * (i + 1).min(7) + if i == 7 { 24_000 - 3001 * 7 } else { 0 };
            while at < end {
                let n = sizes[k % sizes.len()].min(end - at);
                k += 1;
                let [l, r] = &mut out;
                strip.process(&mut l[at..at + n], &mut r[at..at + n], Some([&key[0][at..at + n], &key[1][at..at + n]]));
                at += n;
            }
        }
        out
    };
    let whole = play(&[100_000]);
    assert!(rms(&whole[0]) > 0.05);
    for sizes in [&[1usize][..], &[16], &[64], &[7, 130, 1, 48, 333]] {
        assert_eq!(play(sizes), whole, "blocks of {sizes:?}");
    }
}

/// How much `y` has above `freq`, moment by moment, dB: clicks stand out there.
fn above(y: &[f32], freq: f64) -> f64 {
    let cut = strip_engine::filter::Curve { kind: strip_engine::filter::Kind::HighPass, freq, q: 0.7, gain: 0.0 };
    let mut f = [strip_engine::filter::Svf::new(&cut, SR); 4];
    let filtered: Vec<f32> = y.iter().map(|x| f.iter_mut().fold(f64::from(*x), |x, f| f.step(&f.at(0), [x, 0.0])[0]) as f32).collect();
    db(peak(&filtered[4800..]))
}

#[test]
fn no_parameter_clicks_when_a_pattern_moves_it_on_every_row() {
    // A low tone: whatever appears above 6 kHz is made by the moving. A row every 5000 frames, 144 BPM.
    let x = same(sine(110.0, -12.0, 35_000));
    for (index, p) in PARAMS.iter().enumerate() {
        // Clipping makes overtones of its own.
        let base = busy().with(IN_GAIN, 0.0).with(LIMIT_DRIVE, 0.0).with(DRIVE, 0.0).with(ATTACK, 20.0).with(RELEASE, 300.0);
        let (lo, hi) = (p.spec.from_normalized(0.15), p.spec.from_normalized(0.85));
        let (lo, hi) = if p.spec.is_stepped() { (p.spec.min, p.spec.max) } else { (lo, hi) };
        let mut strip = Strip::new(SR);
        let mut out = x.clone();
        let [l, r] = &mut out;
        for (i, (l, r)) in l.chunks_mut(5000).zip(r.chunks_mut(5000)).enumerate() {
            strip.set(&base.with(index, if i % 2 == 0 { lo } else { hi }));
            strip.process(l, r, None);
        }
        let still = [lo, hi].map(|v| above(&run(&base.with(index, v), &x, None)[0], 6000.0)).into_iter().fold(-200.0, f64::max);
        let moved = above(&out[0], 6000.0);
        // 45 dB under the tone, or what the settings themselves make.
        assert!(moved < (still + 6.0).max(-57.0), "{}: {moved:.1} dB above 6 kHz, standing still {still:.1}", p.spec.name);
    }
}

#[test]
fn every_preset_passes_pink_noise_without_clipping_and_none_is_silent() {
    let x = [pink(60_000, -18.0, 11), pink(60_000, -18.0, 12)];
    let key = silence(60_000);
    let before = strip_engine::loudness::integrated(&x[0], &x[1], SR);
    for p in presets() {
        let y = run(&p.settings(), &x, Some(&key));
        let top = db(true_peak(&y[0]).max(true_peak(&y[1])));
        let loud = strip_engine::loudness::integrated(&y[0], &y[1], SR);
        println!("{:28} peak {top:6.1} dB  loudness {loud:6.1} ({:+.1})", p.name, loud - before);
        assert!(top < 0.0, "{} clips: {top:.2}", p.name);
        assert!(loud > before - if p.name == "Sub Only" { 30.0 } else { 14.0 }, "{} is silent: {loud:.1}", p.name);
    }
}

#[test]
fn a_master_preset_keeps_the_true_peak_of_a_far_too_hot_mix_below_minus_one() {
    // Drums that were clipped before they came here, and white noise over them: full up to the end of the band.
    let mut rng = Rng(21);
    let hot: Vec<f32> = pink(60_000, 2.0, 22).iter().map(|x| (1.2 * x).clamp(-1.0, 1.0) + 0.3 * rng.next() as f32).collect();
    let x = [hot.clone(), hot.iter().map(|x| 0.8 * x).collect()];
    let limited: Vec<_> = presets().iter().filter(|p| p.group == "Master" && p.settings().on(LIMIT_ON)).collect();
    assert_eq!(limited.len(), 5);
    for p in limited {
        let y = run(&p.settings(), &x, None);
        let top = db(true_peak(&y[0]).max(true_peak(&y[1])));
        println!("{:28} {top:.2}", p.name);
        assert!(top < -1.0 && top > -2.0, "{}: {top:.2}", p.name);
    }
}

#[test]
fn colour_adds_overtones_but_nothing_that_is_folded_back() {
    // 5 kHz: everything between the harmonics is alias. What lands above 20 kHz is let be.
    let x = same(sine(5000.0, 0.0, 48_000));
    for (shape, drive, limit) in [(0.0, 12.0, -100.0), (1.0, 12.0, -100.0), (2.0, 12.0, -90.0), (0.0, 36.0, -60.0), (2.0, 36.0, -60.0)] {
        let s = Settings::default().with(COLOUR_ON, 1.0).with(SHAPE, shape).with(DRIVE, drive);
        let y = run(&s, &x, None);
        let y = &y[0][24_000..];
        let first = db(tone(y, 5000.0));
        assert!(db(tone(y, 15_000.0)) - first > -30.0, "it does colour: {}", db(tone(y, 15_000.0)) - first);
        // Overtones k * 5000 fold to multiples of 1000 that no overtone has.
        let worst = (1..=20).filter(|k| k % 5 != 0).map(|k| db(tone(y, 1000.0 * f64::from(k))) - first).fold(-200.0, f64::max);
        println!("{} at {drive} dB: {worst:.1} dB", SHAPES[shape as usize]);
        assert!(worst < limit, "{} at {drive} dB: {worst:.1}", SHAPES[shape as usize]);
    }
}

#[test]
fn colour_keeps_a_normal_level_and_tube_leaves_no_offset() {
    for shape in [0.0, 1.0, 2.0] {
        for drive in [0.0, 12.0, 30.0] {
            let s = Settings::default().with(COLOUR_ON, 1.0).with(SHAPE, shape).with(DRIVE, drive);
            let y = run(&s, &same(sine(200.0, -12.0, 96_000)), None);
            let y = &y[0][72_000..];
            let change = db(rms(y)) - (-15.01);
            assert!(change.abs() < 3.5, "shape {shape} at {drive}: {change:+.1} dB");
            let mean = y.iter().map(|x| f64::from(*x)).sum::<f64>() / y.len() as f64;
            assert!(mean.abs() < 0.002, "{mean}");
        }
    }
}

#[test]
fn garbage_and_extremes_do_no_lasting_harm() {
    let mut rng = Rng(8);
    let mut strip = Strip::new(44_100.0);
    for round in 0..300 {
        let places: Vec<f32> = PARAMS.iter().map(|_| (0.5 + 0.5 * rng.next()) as f32).collect();
        strip.set(&Settings::from_fn(|i| PARAMS[i].spec.from_normalized(places[i])));
        let mut x = silence(700);
        for v in x.iter_mut().flatten() {
            *v = match round % 10 {
                3 if rng.next() > 0.9 => f32::NAN,
                4 => 1e30,
                5 => f32::MAX,
                6 => f32::NEG_INFINITY,
                7 => 1e-42,
                _ => rng.next() as f32,
            };
        }
        let [l, r] = &mut x;
        let key = l.clone();
        strip.process(l, r, Some([&key, &key[..100]]));
        assert!(x.iter().flatten().all(|v| v.is_finite()), "round {round}");
    }
    // Afterwards it is itself again.
    strip.set(&Settings::off());
    let mut x = silence(44_100);
    let [l, r] = &mut x;
    strip.process(l, r, None);
    let mut tone = same(sine(300.0, -10.0, 20_000));
    let dry = tone.clone();
    let [l, r] = &mut tone;
    strip.process(l, r, None);
    let late = strip.latency();
    assert_eq!(difference(&tone[0][late..], &dry[0]), 0.0);
}

#[test]
fn a_reset_strip_is_as_good_as_new() {
    let x = [pink(9000, -10.0, 1), pink(9000, -10.0, 2)];
    let mut strip = Strip::new(SR);
    let first = run_with(&mut strip, &busy(), &x, None, 100);
    strip.reset();
    assert_eq!(run_with(&mut strip, &busy(), &x, None, 100), first);
}

#[test]
fn the_meters_tell_what_goes_on() {
    let s = busy().with(LIMIT_DRIVE, 24.0);
    let mut strip = Strip::new(SR);
    let y = run_with(&mut strip, &s, &same(sine(1000.0, -10.0, 200_000)), None, 512);
    let t = strip.telemetry();
    assert!((db(f64::from(t.in_peak[0])) + 10.0).abs() < 0.2 && (f64::from(t.in_loudness) + 10.0).abs() < 0.1, "{t:?}");
    assert!((db(f64::from(t.out_peak[1])) - db(peak(&y[1][190_000..]))).abs() < 0.2, "{t:?}");
    assert!(t.comp_reduction > 5.0 && t.limit_reduction > 1.0 && t.comp_level > -14.0, "{t:?}");
    let watch = strip.watch();
    let last = watch.moment(watch.past() - 1).unwrap();
    assert!((f64::from(last.limit) - f64::from(t.limit_reduction)).abs() < 0.5 && last.peak > 0.5, "{last:?}");
    assert!((watch.past() as f64 - 200_000.0 / SR * strip_engine::watch::PER_SECOND).abs() < 2.0);
    let mut end = [0.0f32; 64];
    watch.samples(&mut end);
    assert_eq!(end[63], 0.5 * (y[0][199_999] + y[1][199_999]));
}
