//! What must hold for any setting: the size of the blocks does not matter, nothing jumps when a parameter
//! moves, silence stays silence, no preset clips, and nothing runs away.

mod common;
use common::*;
use finish_engine::params::*;
use finish_engine::{presets, Finish, Settings};
use strip_engine::filter::{Curve, Kind, Svf};

/// Everything at work.
fn busy() -> Settings {
    with(&[
        (IN_GAIN, 2.0), (BANDS_ON, 1.0), (AMOUNT, 0.8), (LIFT[2], 8.0), (WIDTH[2], 1.4), (BAND_GAIN[1], -1.0), (MONO_ON, 1.0),
        (CLIP_ON, 1.0), (CLIP_ABOVE, 2.0), (DRIVE, 7.0), (OUT_GAIN, -1.0),
    ])
}

#[test]
fn the_size_of_the_blocks_does_not_matter() {
    for rate in [44_100.0, 48_000.0, 96_000.0] {
        let x = [pink(24_000, -14.0, 1), pink(24_000, -14.0, 2)];
        let rows: Vec<Settings> = (0..8)
            .map(|i| {
                let s = busy().with(LOW_SPLIT, 90.0 + 30.0 * i as f32).with(CLIP_ON, f32::from(i % 3 != 1)).with(ON, f32::from(i != 5));
                s.with(BANDS_ON, f32::from(i % 4 != 2)).with(LIMIT_ON, f32::from(i != 3)).with(CEILING, -1.0 - i as f32)
            })
            .collect();
        // Settings change at fixed frames; between these the blocks are cut as told.
        let play = |sizes: &[usize]| {
            let mut finish = Finish::new(rate);
            let mut out = x.clone();
            let (mut at, mut k) = (0, 0);
            for (i, s) in rows.iter().enumerate() {
                finish.set(s);
                let end = if i == 7 { 24_000 } else { 3001 * (i + 1) };
                while at < end {
                    let n = sizes[k % sizes.len()].min(end - at);
                    k += 1;
                    let [l, r] = &mut out;
                    finish.process(&mut l[at..at + n], &mut r[at..at + n]);
                    at += n;
                }
            }
            out
        };
        let whole = play(&[1000]);
        assert!(rms(&whole[0]) > 0.05);
        for sizes in [&[1usize][..], &[16], &[333], &[7, 130, 1, 48, 512]] {
            assert!(play(sizes) == whole, "blocks of {sizes:?} at {rate}");
        }
    }
}

/// The highest `y` gets over 6 kHz, dB: clicks stand out there.
fn above(y: &[f32]) -> f64 {
    let mut f = [Svf::new(&Curve { kind: Kind::HighPass, freq: 6000.0, q: 0.7, gain: 0.0 }, SR); 4];
    let filtered: Vec<f32> = y.iter().map(|x| f.iter_mut().fold([f64::from(*x), 0.0], |x, f| f.step(&f.at(0), x))[0] as f32).collect();
    db(peak(&filtered[4800..]))
}

#[test]
fn no_parameter_clicks_when_it_jumps() {
    // A little to the side, so that width has something to do; a low bass on top would hide nothing.
    let x = [sine(200.0, -12.0, 40_000), sine(200.0, -13.0, 40_000)];
    for (index, p) in PARAMS.iter().enumerate() {
        // Nothing is clipped: that makes overtones of its own.
        let base = busy().with(IN_GAIN, 0.0).with(DRIVE, 0.0).with(CLIP_ABOVE, 9.0).with(CEILING, 0.0).with(OUT_GAIN, 0.0);
        let (lo, hi) = if p.spec.is_stepped() { (p.spec.min, p.spec.max) } else { (p.spec.from_normalized(0.15), p.spec.from_normalized(0.85)) };
        let mut finish = Finish::new(SR);
        let mut out = x.clone();
        let [l, r] = &mut out;
        for (i, (l, r)) in l.chunks_mut(5000).zip(r.chunks_mut(5000)).enumerate() {
            finish.set(&base.with(index, if i % 2 == 0 { lo } else { hi }));
            finish.process(l, r);
        }
        let still = [lo, hi].map(|v| above(&run(&base.with(index, v), &x)[0])).into_iter().fold(-200.0, f64::max);
        let moved = above(&out[0]);
        println!("{:14} {moved:6.1} dB, standing still {still:6.1}", p.spec.name);
        assert!(moved < (still + 6.0).max(-60.0), "{}: {moved:.1} dB above 6 kHz, standing still {still:.1}", p.spec.name);
    }
}

#[test]
fn silence_gives_silence_and_every_tail_ends() {
    for p in presets() {
        for rate in [44_100.0, 48_000.0, 96_000.0] {
            let mut finish = Finish::new(rate);
            let quiet = run_with(&mut finish, &p.settings(), &silence(5000), 512);
            assert!(quiet.iter().flatten().all(|v| *v == 0.0), "{}", p.name);
            run_with(&mut finish, &p.settings(), &[pink(9000, -6.0, 1), pink(9000, -6.0, 2)], 512);
            let after = run_with(&mut finish, &p.settings(), &silence(3 * rate as usize), 512);
            assert!(after.iter().all(|c| c[2 * rate as usize..].iter().all(|v| *v == 0.0)), "{} at {rate}", p.name);
        }
    }
}

#[test]
fn no_preset_gets_over_its_ceiling_and_none_is_silent() {
    let x = [pink(240_000, -18.0, 11), pink(240_000, -18.0, 12)];
    let before = loudness(&x);
    for p in presets() {
        let y = run(&p.settings(), &x);
        let (top, loud) = (db(true_peak(&y[0]).max(true_peak(&y[1]))), loudness(&y));
        println!("{:20} true peak {top:5.1}  {loud:6.1} LUFS ({:+.1})", p.name, loud - before);
        assert!(top < if p.settings().on(LIMIT_ON) { -1.0 } else { 0.0 }, "{}: {top:.2}", p.name);
        assert!((loud - before).abs() < 9.0, "{}: {loud:.1}", p.name);
    }
}

#[test]
fn garbage_and_extremes_do_no_lasting_harm() {
    let mut rng = Rng(8);
    let mut finish = Finish::new(44_100.0);
    for round in 0..300 {
        let places: Vec<f32> = PARAMS.iter().map(|_| (0.5 + 0.5 * rng.next()) as f32).collect();
        finish.set(&Settings::from_fn(|i| PARAMS[i].spec.from_normalized(places[i])));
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
        finish.process(l, r);
        assert!(x.iter().flatten().all(|v| v.is_finite()), "round {round}");
    }
    // Afterwards it is itself again.
    let quiet = with(&[]);
    run_with(&mut finish, &quiet, &silence(88_200), 512);
    let tone = same(sine(300.0, -10.0, 20_000));
    let y = run_with(&mut finish, &quiet, &tone, 512);
    assert_eq!(difference(&y[0][finish.latency()..], &tone[0]), 0.0);
}

#[test]
fn a_reset_effect_is_as_good_as_new() {
    let x = [pink(9000, -10.0, 1), pink(9000, -10.0, 2)];
    let mut finish = Finish::new(SR);
    let first = run_with(&mut finish, &busy(), &x, 100);
    finish.reset();
    assert!(run_with(&mut finish, &busy(), &x, 100) == first);
}

#[test]
fn the_meters_tell_what_goes_on() {
    let x = same(sine(1000.0, -10.0, 480_000));
    let s = with(&[(DRIVE, 14.0), (CLIP_ON, 1.0), (CLIP_ABOVE, 2.0), (BANDS_ON, 1.0), (AMOUNT, 1.0)]);
    let mut finish = Finish::new(SR);
    let y = run_with(&mut finish, &s, &x, 512);
    let t = finish.telemetry();
    let end = y.clone().map(|c| c[240_000..].to_vec());
    assert!((db(f64::from(t.in_peak[0])) + 10.0).abs() < 0.2 && (f64::from(t.in_loudness) + 10.0).abs() < 0.1, "{t:?}");
    assert!((f64::from(t.loudness) - loudness(&end)).abs() < 0.1 && (f64::from(t.all) - loudness(&y)).abs() < 0.1, "{t:?}");
    assert!(t.loudest >= t.loudness && t.top >= t.true_peak && (db(f64::from(t.true_peak)) + 1.2).abs() < 0.1, "{t:?}");
    // A sine at -10 dB has a power of -13: 5 dB over, three fifths of it.
    assert!((f64::from(t.moved[1]) + 3.0).abs() < 0.2 && (f64::from(t.levels[1]) + 13.0).abs() < 0.3, "{t:?}");
    // It comes to +1 dB, just at the height where it cuts, and leaves a little lower.
    assert!(t.pushed > 1.0 && t.reduction > 0.5, "{t:?}");
    let mut last = [0.0f32; 8];
    finish.watch().samples(1, &mut last);
    assert_eq!(last[7], y[0][479_999]);
    finish.forget();
    assert_eq!((finish.telemetry().all, finish.telemetry().top), (-120.0, 0.0));
}
