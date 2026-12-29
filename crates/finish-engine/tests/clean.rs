//! What it does to the sound, and above all what it does not.

mod common;
use common::*;
use finish_engine::params::*;
use finish_engine::{presets, Finish, Settings};
use std::f64::consts::TAU;

/// Two seconds in, when everything stands still.
fn settled(settings: &Settings, x: &Stereo) -> Vec<f32> {
    run(settings, x)[0][96_000..].to_vec()
}

fn bands_only() -> Settings {
    with(&[(BANDS_ON, 1.0), (LIMIT_ON, 0.0)])
}

#[test]
fn what_stays_under_the_ceiling_passes_bit_by_bit_and_as_late_as_it_says() {
    let mut rng = Rng(3);
    // Every kind of number, the ones that round badly included.
    let odd: Vec<f32> = (0..9000).map(|i| (0.7 * rng.next() * 10f64.powi(i % 40 - 39)) as f32).collect();
    let x = [odd.clone(), odd.iter().rev().copied().collect()];
    let off = Settings::from_fn(|i| if i == ON { 0.0 } else { PARAMS[i].spec.max });
    for rate in [44_100.0, 48_000.0, 96_000.0] {
        // The clipper is switched on in one: it lets alone what lies under its bend.
        for (name, s) in [("as it is", Settings::default()), ("clip", with(&[(CLIP_ON, 1.0), (CLIP_ABOVE, 6.0)])), ("off", off)] {
            let mut finish = Finish::new(rate);
            let late = finish.latency();
            assert!((late as f64) < 0.006 * rate, "{late}");
            let y = run_with(&mut finish, &s, &x, 97);
            for ch in 0..2 {
                let same = y[ch][late..].iter().zip(&x[ch]).all(|(y, x)| y.to_bits() == x.to_bits());
                assert!(same && y[ch][..late].iter().all(|v| *v == 0.0), "{name} at {rate}, channel {ch}");
            }
        }
    }
}

#[test]
fn the_three_bands_add_up_to_what_came() {
    for (low, high) in [(150.0, 3500.0), (60.0, 1000.0), (400.0, 1000.0), (400.0, 10_000.0)] {
        let s = bands_only().with(AMOUNT, 0.0).with(LOW_SPLIT, low).with(HIGH_SPLIT, high);
        // An impulse has every frequency.
        let mut x = silence(48_000 + 2000);
        x[0][1000] = 0.5;
        let y = &run(&s, &x)[0];
        for freq in [20.0, 45.0, 60.0, 100.0, 150.0, 260.0, 400.0, 1000.0, 2000.0, 3500.0, 7000.0, 10_000.0, 16_000.0, 20_000.0] {
            let (re, im) = y[1000..].iter().take(48_000).enumerate().fold((0.0, 0.0), |(re, im), (i, y)| {
                let turn = TAU * freq * i as f64 / SR;
                (re + f64::from(*y) * turn.cos(), im + f64::from(*y) * turn.sin())
            });
            let level = db(2.0 * f64::hypot(re, im));
            assert!(level.abs() < 0.05, "{freq} Hz, split at {low} and {high}: {level:.3} dB");
        }
    }
}

#[test]
fn the_limiter_bends_no_wave_that_lasts() {
    let s = Settings::default();
    let under = settled(&s, &same(sine(1000.0, -2.0, 160_000)));
    assert!(overtones(&under, 1000.0) < -120.0);
    let over = settled(&s, &same(sine(1000.0, 5.0, 160_000)));
    println!("1 kHz, 6 dB over: {:.1}", overtones(&over, 1000.0));
    assert!(overtones(&over, 1000.0) < -90.0);
    for freq in [30.0, 35.0, 44.0, 50.0, 80.0] {
        for (level, release) in [(5.0, 40.0), (11.0, 25.0)] {
            let y = settled(&s.with(RELEASE, release), &same(sine(freq, level, 160_000)));
            let made = overtones(&y, freq);
            println!("{freq} Hz, {:2} dB over, release {release}: {made:.1}", level + 1.0);
            assert!(made < -80.0, "{freq} Hz, {level} dB: {made:.1}");
        }
    }
}

#[test]
fn a_bass_under_the_clipper_leaves_what_lies_over_it_alone() {
    let mut x = sine(60.0, -6.0 - 1.94, 160_000);
    x.iter_mut().zip(sine(7000.0, -6.0 - 13.98, 160_000)).for_each(|(x, y)| *x += y);
    let y = settled(&with(&[(CLIP_ON, 1.0), (CLIP_ABOVE, 4.0)]), &same(x));
    let main = level_at(&y, 7000.0);
    for side in [-180.0, -120.0, -60.0, 60.0, 120.0, 180.0] {
        assert!(level_at(&y, 7000.0 + side) - main < -100.0, "{side}: {:.1}", level_at(&y, 7000.0 + side) - main);
    }
}

#[test]
fn a_high_note_clipped_deep_folds_nothing_back() {
    for (freq, limit) in [(1046.0, -85.0), (2093.0, -80.0), (5000.0, -70.0)] {
        // 6 dB over where it cuts, and the ceiling out of the way.
        let y = settled(&with(&[(LIMIT_ON, 0.0), (CLIP_ON, 1.0), (CEILING, -6.0), (CLIP_ABOVE, 0.0)]), &same(sine(freq, 0.0, 160_000)));
        let first = level_at(&y, freq);
        assert!(level_at(&y, 3.0 * freq) - first > -30.0, "it does clip");
        // Without its overtones, and without what lands between 20 and 24 kHz: the filter there is still closing.
        let place = |k: usize| (freq * k as f64 + 24_000.0).rem_euclid(48_000.0) - 24_000.0;
        let known: Vec<f64> = (1..400).filter(|k| *k as f64 * freq < 20_000.0 || place(*k).abs() > 20_000.0).map(|k| place(k).abs()).collect();
        let folded = rest(&y, &known);
        println!("{freq} Hz: {folded:.1}");
        assert!(folded < limit, "{freq} Hz: {folded:.1}");
    }
}

/// A wave with no middle of its own off zero, but tall on one side: every overtone at its top at once.
fn lopsided(freq: f64, level: f64, frames: usize) -> Vec<f32> {
    let wave = |i: usize| (1..=8).map(|k| (TAU * freq * f64::from(k) * i as f64 / SR).cos() / f64::from(k)).sum::<f64>();
    (0..frames).map(|i| (amp(level) * wave(i) / 2.72) as f32).collect()
}

fn middle(x: &[f32]) -> f64 {
    100.0 * x.iter().map(|v| f64::from(*v)).sum::<f64>() / x.len() as f64
}

#[test]
fn a_wave_that_is_cut_on_one_side_only_does_not_move_off_the_middle() {
    let x = same(lopsided(50.0, 0.0, 240_000));
    assert!(middle(&x[0][..192_000]).abs() < 0.001);
    let hard = |drive: f32| presets::find("Hard Dance").unwrap().settings().with(DRIVE, drive);
    for (name, s) in [("the clip alone", with(&[(LIMIT_ON, 0.0), (CLIP_ON, 1.0), (CLIP_ABOVE, 0.0), (CEILING, -6.0)])), ("Hard Dance", hard(8.0))] {
        let y = settled(&s, &x);
        let off = middle(&y[..96_000]);
        println!("{name}: {off:.3} % off the middle");
        assert!(off.abs() < 0.02, "{name}: {off:.3} %");
    }
}

#[test]
fn what_comes_in_off_the_middle_is_not_driven_further_off() {
    let x = drums(16).map(|c| c.iter().map(|v| 0.5 * v + 0.003).collect::<Vec<f32>>());
    let s = presets::find("Hard Dance").unwrap().settings();
    let y = settled(&s, &x);
    println!("0.3 % comes in, {:.3} % goes out", middle(&y[..192_000]));
    assert!(middle(&y[..192_000]).abs() < 0.03);
    // As it is set at first it is not to change a thing: that stays, whatever comes.
    let y = settled(&Settings::default(), &x);
    assert!(y.iter().zip(&x[0][96_000..]).all(|(y, x)| y.to_bits() == x.to_bits()));
}

/// Signals made to get past a limiter.
fn nasty() -> Vec<(&'static str, Stereo)> {
    let n = 24_000;
    let mut rng = Rng(5);
    let noise: Vec<f32> = (0..n).map(|_| rng.next() as f32).collect();
    let mut click = vec![0.0f32; n];
    (0..n).step_by(4001).for_each(|i| click[i] = 1.0);
    let mut sudden = vec![0.0f32; n / 2];
    sudden.extend(sine(80.0, 6.0, n / 2));
    let between: Vec<f32> = (0..n).map(|i| if i / 2 % 2 == 0 { 1.0 } else { -1.0 }).collect();
    let square: Vec<f32> = (0..n).map(|i| if i / 480 % 2 == 0 { 1.0 } else { -1.0 }).collect();
    let list = vec![
        ("noise", same(noise)),
        ("clicks", same(click)),
        ("a high sine", [sine(11_900.0, 0.0, n), sine(18_700.0, 0.0, n)]),
        ("a burst out of silence", same(sudden)),
        ("peaks between the samples", same(between)),
        ("a slow square", same(square)),
        ("drums", drums(4)),
        ("pink noise", [pink(n, -10.0, 1), pink(n, -10.0, 2)]),
    ];
    list.into_iter().map(|(name, x)| (name, x.map(|mut c| { c.extend(vec![0.0; 1000]); c }))).collect()
}

#[test]
fn no_true_peak_gets_over_the_ceiling() {
    for (name, x) in nasty() {
        for (clip, drive, release, ceiling) in [(0.0, 0.0, 40.0, -1.0), (0.0, 18.0, 10.0, -1.0), (1.0, 18.0, 40.0, -1.0), (1.0, 8.0, 25.0, -6.0)] {
            let s = with(&[(CLIP_ON, clip), (CLIP_ABOVE, 4.0), (DRIVE, drive), (RELEASE, release), (CEILING, ceiling)]);
            let y = run(&s, &x);
            let top = db(true_peak(&y[0]).max(true_peak(&y[1])));
            let four = db(four_times(&y[0]).max(four_times(&y[1])));
            let (top, four) = (top - f64::from(ceiling), four - f64::from(ceiling));
            println!("{name:28} clip {clip} drive {drive:4} release {release:3}: {top:+.3}, by the meter of the norm {four:+.3}");
            // What is full up to half the rate, as white noise is and the edges of cut tips are: how high it
            // gets between its samples is a matter of the filter that asks. The norm's finds nothing.
            let spare = if name == "noise" { 0.4 } else if clip == 1.0 { 0.1 } else { 0.0 };
            assert!(top <= spare && four <= 0.0, "{name}: {top:.3} {four:.3}, drive {drive}, clip {clip}");
        }
    }
}

#[test]
fn drive_makes_drums_louder_and_the_clipper_makes_them_louder_still() {
    let x = drums(16);
    let gap = db(true_peak(&x[0]).max(true_peak(&x[1]))) - loudness(&x);
    println!("peak to loudness {gap:.1}");
    // A mix whose peaks reach the ceiling at drive 0.
    let lift = (0.891 / peak(&x[0]).max(peak(&x[1]))) as f32;
    let x = x.map(|c| c.iter().map(|x| lift * x).collect::<Vec<f32>>());
    let (mut gained, mut most) = (Vec::new(), -200.0);
    for clip in [0.0, 1.0] {
        let made = [2.0, 4.0, 6.0, 8.0].map(|drive| {
            let y = run(&with(&[(CLIP_ON, clip), (DRIVE, drive)]), &x);
            println!("clip {clip} drive {drive}: {:.1} LUFS", loudness(&y));
            if drive == 8.0 {
                let new = new_material(&y[0], &x[0]);
                println!("new in the bands {BANDS:?}: {new:.0?} dB");
                most = new.into_iter().fold(most, f64::max);
            }
            loudness(&y)
        });
        gained.push(made[3] - made[0]);
    }
    println!("gained from drive 2 to 8: {gained:.1?}");
    assert!(gained[0] > 1.5 && gained[1] > 3.0 && gained[1] > gained[0], "{gained:.2?}");
    assert!(most < -12.0, "what it costs: {most:.1} dB");
}

/// Noise between 500 Hz and 2 kHz, `rms` dB loud: all of it in the middle band.
fn middle_noise(rms_db: f64, frames: usize) -> Vec<f32> {
    use strip_engine::filter::{Curve, Kind, Svf};
    let edge = |kind, freq| Svf::new(&Curve { kind, freq, q: 0.7, gain: 0.0 }, SR);
    let mut filters = [edge(Kind::HighPass, 500.0), edge(Kind::LowPass, 2000.0), edge(Kind::HighPass, 500.0), edge(Kind::LowPass, 2000.0)];
    let x: Vec<f32> = pink(frames, 0.0, 9)
        .iter()
        .map(|x| filters.iter_mut().fold([f64::from(*x), 0.0], |x, f| f.step(&f.at(0), x))[0] as f32)
        .collect();
    let g = (amp(rms_db) / rms(&x)) as f32;
    x.iter().map(|x| g * x).collect()
}

#[test]
fn lifting_brings_up_what_is_quiet_and_leaves_the_floor() {
    let s = bands_only().with(AMOUNT, 1.0).with(LIFT[0], 12.0).with(LIFT[1], 12.0).with(LIFT[2], 12.0);
    let gained = |level: f64| {
        let x = same(middle_noise(level, 96_000));
        db(rms(&run(&s, &x)[0][24_000..])) - db(rms(&x[0][24_000..]))
    };
    let (quiet, floor) = (gained(-48.0), gained(-65.0));
    println!("-48: {quiet:.2}, -65: {floor:.2}");
    assert!((6.0..=8.2).contains(&quiet) && floor.abs() < 0.1, "{quiet:.2} {floor:.2}");
}

#[test]
fn a_step_is_caught_soon_enough() {
    let mut x = sine(1000.0, -26.0, 48_000);
    x[24_000..].copy_from_slice(&sine(1000.0, -6.0, 24_000));
    let x = same(x);
    let over = |amount: f32, attack: f32| {
        let y = &run(&bands_only().with(AMOUNT, amount).with(ATTACK, attack), &x)[0];
        db(peak(&y[23_900..28_000])) - db(peak(&y[44_000..]))
    };
    // The splits turn the wave, which makes a blow a little higher by itself.
    let splits = over(0.0, 8.0);
    for (amount, attack, most) in [(0.5, 8.0, 3.0), (0.5, 0.5, 2.0), (1.0, 8.0, 5.5), (1.0, 0.5, 4.0)] {
        let over = over(amount, attack) - splits;
        println!("amount {amount}, attack {attack}: {over:.2} dB over, and {splits:.2} of the splits");
        assert!(over < most, "{over:.2}");
    }
}

#[test]
fn a_band_that_is_held_does_not_move_the_others() {
    let mut x = sine(60.0, -20.0, 160_000);
    x.iter_mut().zip(sine(9000.0, -6.0, 160_000)).for_each(|(x, y)| *x += y);
    let base = bands_only().with(AMOUNT, 1.0).with(HOLD_AT[2], -30.0).with(LIFT[0], 0.0);
    let (held, free) = (settled(&base, &same(x.clone())), settled(&base.with(HOLD_AT[2], 0.0), &same(x)));
    assert!(level_at(&free, 9000.0) - level_at(&held, 9000.0) > 8.0);
    assert!((level_at(&free, 60.0) - level_at(&held, 60.0)).abs() < 0.1);
}

#[test]
fn holding_and_lifting_bend_a_steady_bass_only_a_little() {
    for freq in [40.0, 60.0, 110.0] {
        let y = settled(&bands_only().with(AMOUNT, 1.0), &same(sine(freq, -6.0, 160_000)));
        println!("{freq} Hz: {:.1}", overtones(&y, freq));
        assert!(overtones(&y, freq) < -50.0, "{freq}: {:.1}", overtones(&y, freq));
    }
}

#[test]
fn width_is_of_its_band_and_the_bass_is_in_the_middle() {
    let tones = |ch: usize| {
        let mut x = sine(50.0, -20.0, 160_000);
        for (f, sign) in [(50.0, 0.5), (1000.0, 0.5), (9000.0, 0.5)] {
            let s = if ch == 0 { sign } else { -sign };
            x.iter_mut().zip(sine(f, -20.0, 160_000)).for_each(|(x, y)| *x += s as f32 * y);
        }
        x
    };
    let x = [tones(0), tones(1)];
    let sides = |s: &Settings| {
        let y = run(s, &x);
        let side: Vec<f32> = y[0].iter().zip(&y[1]).map(|(l, r)| 0.5 * (l - r)).collect();
        [50.0, 1000.0, 9000.0].map(|f| level_at(&side[96_000..], f))
    };
    let was = sides(&with(&[]));
    let wide = sides(&bands_only().with(AMOUNT, 0.0).with(WIDTH[2], 1.4).with(WIDTH[1], 0.5));
    assert!((wide[2] - was[2] - 2.92).abs() < 0.2 && (wide[1] - was[1] + 6.02).abs() < 0.2 && (wide[0] - was[0]).abs() < 0.2, "{was:.2?} {wide:.2?}");
    let mono = sides(&with(&[(MONO_ON, 1.0), (MONO_BELOW, 200.0)]));
    assert!(mono[0] - was[0] < -23.0 && (mono[1] - was[1]).abs() < 0.1, "{mono:?}");
    // What both sides share is not touched at all.
    let both = same(drums(1).into_iter().next().unwrap());
    assert_eq!(difference(&run(&with(&[(MONO_ON, 1.0)]), &both)[0], &both[0]), 0.0);
}
