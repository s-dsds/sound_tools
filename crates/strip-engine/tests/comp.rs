//! The compressor from outside: its curve, its times, the Key input.

mod common;
use common::*;
use strip_engine::comp::Curve;
use strip_engine::params::*;
use strip_engine::Settings;

fn with(values: &[(usize, f32)]) -> Settings {
    values.iter().fold(Settings::default().with(COMP_ON, 1.0), |s, &(i, v)| s.with(i, v))
}

/// The gain in dB, moment by moment: the peaks of `y` against those of `x` over a period of 1 kHz.
fn gains(y: &[f32], x: &[f32]) -> Vec<f64> {
    y.chunks(48).zip(x.chunks(48)).map(|(y, x)| db(peak(y) / peak(x).max(1e-9))).collect()
}

/// A 1 kHz tone at -40 dB that is at -10 dB between `from` and `to`.
fn burst(frames: usize, from: usize, to: usize) -> Vec<f32> {
    let loud = amp(30.0) as f32;
    sine(1000.0, -40.0, frames).iter().enumerate().map(|(i, x)| if (from..to).contains(&i) { x * loud } else { *x }).collect()
}

#[test]
fn a_steady_tone_loses_what_the_curve_says() {
    for (threshold, ratio, knee) in [(-24.0, 2.0, 0.0), (-24.0, 4.0, 12.0), (-30.0, 20.0, 6.0)] {
        let s = with(&[(THRESHOLD, threshold), (RATIO, ratio), (KNEE, knee), (ATTACK, 2.0), (RELEASE, 200.0)]);
        for detect in [0.0, 1.0] {
            for level in [-40.0, -27.0, -20.0, -6.0] {
                let y = run(&s.with(DETECT, detect), &same(sine(1000.0, level, 72_000)), None);
                let got = level - db(tone(&y[0][48_000..], 1000.0));
                let want = Curve::of(&s).reduction(level);
                assert!((got - want).abs() < 0.12, "{threshold} {ratio}:1 at {level}: {got:.2}, not {want:.2}");
            }
        }
    }
}

#[test]
fn attack_and_release_take_the_time_they_are_set_to() {
    for (attack, release) in [(5.0, 100.0), (30.0, 400.0), (80.0, 60.0)] {
        let s = with(&[(THRESHOLD, -30.0), (RATIO, 20.0), (KNEE, 0.0), (ATTACK, attack), (RELEASE, release)]);
        let x = burst(144_000, 48_000, 96_000);
        let y = run(&s, &same(x.clone()), None);
        let g = gains(&y[0], &x);
        // 20 dB over a limiting threshold; most of the way is 63 %.
        let down = g[1000..].iter().position(|g| *g < -12.64).unwrap() as f64;
        let up = g[2000..].iter().position(|g| *g > -7.36).unwrap() as f64;
        assert!((down - f64::from(attack)).abs() < 1.5 + 0.1 * f64::from(attack), "attack {attack}: {down}");
        assert!((up - f64::from(release)).abs() < 2.0 + 0.15 * f64::from(release), "release {release}: {up}");
        assert!(g[..1000].iter().all(|g| g.abs() < 0.01), "nothing before");
    }
}

#[test]
fn the_automatic_release_is_quick_after_a_blow_and_slow_after_something_long() {
    let s = with(&[(THRESHOLD, -30.0), (RATIO, 20.0), (KNEE, 0.0), (ATTACK, 1.0), (RELEASE, 100.0), (AUTO_RELEASE, 1.0)]);
    let back = |long: usize| {
        let x = burst(192_000, 48_000 - long, 48_000);
        let y = run(&s, &same(x.clone()), None);
        gains(&y[0], &x)[1000..].iter().position(|g| *g > -6.0).unwrap()
    };
    let (short, long) = (back(1440), back(43_200));
    assert!(short < 300 && long > 2 * short, "{short} ms after a blow, {long} ms after a long tone");
}

#[test]
fn a_kick_on_the_key_ducks_the_tone_by_the_right_amount_and_silence_does_nothing() {
    let s = with(&[(SOURCE, 1.0), (THRESHOLD, -30.0), (RATIO, 4.0), (KNEE, 0.0), (ATTACK, 0.5), (RELEASE, 120.0)]);
    let bass = same(sine(1000.0, -8.0, 96_000));
    let kit = drum_synth::factory_kit();
    let hit = drum_synth::Hit { velocity: 1.0, tune: 0.0, vary: 0.0, seed: 1 };
    let (mut hit, _) = drum_synth::render(&kit[0].1, hit, SR, 0.6);
    let top = hit.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    hit.iter_mut().for_each(|x| *x *= amp(-6.0) as f32 / top);
    let mut key = vec![0.0; 96_000];
    key[48_000..].iter_mut().zip(&hit).for_each(|(k, h)| *k = *h);

    let y = run(&s, &bass, Some(&same(key)));
    let g = gains(&y[0], &bass[0]);
    let deepest = g[1000..1200].iter().copied().fold(0.0, f64::min);
    // 24 dB over, three quarters of it.
    assert!((deepest + 18.0).abs() < 1.0, "{deepest}");
    assert!(g[..999].iter().all(|g| g.abs() < 0.001) && g[1900] > -1.5, "{}", g[1900]);

    for key in [None, Some(&silence(96_000))] {
        let y = run(&s, &bass, key);
        assert_eq!(difference(&y[0], &bass[0]), 0.0, "silence on the key leaves every bit");
    }
    // And the key is not listened to unless it is chosen.
    let y = run(&s.with(SOURCE, 0.0).with(THRESHOLD, 0.0), &bass, Some(&same(sine(100.0, 0.0, 96_000))));
    assert_eq!(difference(&y[0], &bass[0]), 0.0);
}

#[test]
fn the_mix_lays_the_untouched_sound_next_to_the_compressed_one() {
    let s = with(&[(THRESHOLD, -30.0), (RATIO, 20.0), (KNEE, 0.0), (ATTACK, 0.1), (RELEASE, 500.0), (MAKEUP, 6.0)]);
    let x = same(sine(1000.0, -10.0, 48_000));
    let level = |mix: f32| tone(&run(&s.with(COMP_MIX, mix), &x, None)[0][24_000..], 1000.0);
    let (dry, half, wet) = (level(0.0), level(0.5), level(1.0));
    assert!((db(dry) + 10.0).abs() < 0.01 && (db(wet) + 24.0).abs() < 0.2, "{} {}", db(dry), db(wet));
    assert!((half - 0.5 * (dry + wet)).abs() < 1e-4, "in step with each other, so they add up");
}

#[test]
fn the_detectors_high_pass_keeps_the_bass_from_pumping_the_rest() {
    let s = with(&[(THRESHOLD, -30.0), (RATIO, 4.0), (KNEE, 0.0)]);
    let bass = same(sine(50.0, -10.0, 48_000));
    let loss = |s: Settings| -10.0 - db(tone(&run(&s, &bass, None)[0][24_000..], 50.0));
    assert!(loss(s) > 14.0, "{}", loss(s));
    // Two octaves under it: 24 dB less heard.
    assert!(loss(s.with(KEY_HP, 200.0)) < 0.1, "{}", loss(s.with(KEY_HP, 200.0)));
}

#[test]
fn the_automatic_makeup_gives_back_what_a_loud_passage_loses() {
    let s = with(&[(THRESHOLD, -24.0), (RATIO, 3.0), (AUTO_MAKEUP, 1.0), (RELEASE, 400.0)]);
    let level = |s: Settings, l: f64| db(tone(&run(&s, &same(sine(1000.0, l, 48_000)), None)[0][24_000..], 1000.0));
    assert!((level(s, -9.0) + 9.0).abs() < 0.3, "{}", level(s, -9.0));
    assert!(level(s, -40.0) > -31.0, "and what is quiet comes up");
    assert!((level(s.with(SOURCE, 1.0), -9.0) + 9.0).abs() < 0.01, "a ducked sound is not pushed up");
}

#[test]
fn both_channels_get_the_same_gain() {
    let s = with(&[(THRESHOLD, -30.0), (RATIO, 4.0), (KNEE, 0.0), (ATTACK, 1.0)]);
    let x = [sine(1000.0, -10.0, 48_000), sine(1000.0, -40.0, 48_000)];
    let y = run(&s, &x, None);
    let lost = |ch: usize| db(tone(&x[ch][24_000..47_000], 1000.0)) - db(tone(&y[ch][24_000..47_000], 1000.0));
    assert!((lost(0) - 15.0).abs() < 0.2 && (lost(0) - lost(1)).abs() < 0.001, "{} {}", lost(0), lost(1));
}

#[test]
fn the_ducking_presets_step_back_from_a_kick_as_far_as_their_names_say_and_come_back() {
    // A kick as it arrives from a channel: peak at -6 dB, gone after a third of a second, four to the bar at 140.
    let beat = (SR * 60.0 / 140.0) as usize;
    let blow = |i: usize| {
        let t = i as f64 / SR;
        (amp(-6.0) * (std::f64::consts::TAU * (50.0 * t + 4.0 * (1.0 - (-t * 30.0).exp()))).sin() * (-t * 14.0).exp()) as f32
    };
    let key = same((0..beat * 6).map(|i| blow(i % beat)).collect());
    let bass = same(sine(1000.0, -10.0, beat * 6));
    for (name, least, most) in [
        ("Bass Lightly Ducked by Key", 5.0, 9.0),
        ("Bass Ducked by Key", 14.0, 20.0),
        ("Pad Ducked by Key", 14.0, 22.0),
        ("Pump by Key", 30.0, 42.0),
    ] {
        let s = strip_engine::presets::find(name).unwrap().settings();
        let y = run(&s, &bass, Some(&key));
        let g = gains(&y[0], &run(&s, &bass, None)[0]);
        let last = &g[beat * 4 / 48..beat * 5 / 48];
        let deepest = -last.iter().copied().fold(0.0, f64::min);
        let left = -last.iter().copied().fold(-200.0, f64::max);
        println!("{name:28} down {deepest:.1} dB, {left:.1} dB left before the next");
        assert!((least..most).contains(&deepest), "{name}: {deepest:.1}");
        assert!(left < 0.3 * deepest, "{name}: still {left:.1} dB down when the next one comes");
    }
}
