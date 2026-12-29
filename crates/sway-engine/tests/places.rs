//! Left, right and the middle; where the notches are; what stays when both sides become one.

mod common;
use common::*;
use std::f64::consts::PI;
use sway_engine::params::*;
use sway_engine::picture::{notches, response};
use sway_engine::{presets, Settings, Sway};

/// Moments all over a turn of the movement.
fn moments(s: &Settings) -> Vec<f64> {
    (0..24).map(|i| 0.1 + f64::from(i) / 24.0 / s.hz(120.0)).collect()
}

const N: usize = 16_384;

fn hz(bin: usize) -> f64 {
    bin as f64 * SR / N as f64
}

#[test]
fn both_sides_as_one_lose_no_more_than_six_decibels_at_any_note_and_moment() {
    let both = |s: &Settings, at: f64| -> Vec<f64> {
        let [l, r] = moment(s, at, N);
        l.iter().zip(&r).map(|(l, r)| 0.5 * size([l[0] + r[0], l[1] + r[1]])).collect()
    };
    let deep = |kind: usize| open(kind).with(DEPTH, 1.0);
    for (name, s) in [("chorus", open(CHORUS)), ("deep chorus", deep(CHORUS)), ("ensemble", deep(ENSEMBLE))] {
        let (mut least, mut quietest) = (0.0f64, 0.0f64);
        for at in moments(&s) {
            let m = both(&s, at);
            least = m[20..N * 2 / 5].iter().fold(least, |a, v| a.min(db(*v)));
            // All of it, as much of every octave.
            let (sum, count) = (20..N * 2 / 5).fold((0.0, 0.0), |(s, c), i| (s + m[i] * m[i] / i as f64, c + 1.0 / i as f64));
            quietest = quietest.min(10.0 * f64::log10(sum / count));
        }
        println!("{name}: deepest {least:.2} dB, whole {quietest:.2} dB");
        assert!(least > -6.1 && quietest > -0.3, "{name}: {least:.2} dB at a note, {quietest:.2} dB in all");
        // The width does not touch it.
        let (a, b) = (both(&s.with(WIDTH, 0.0), 0.7), both(&s.with(WIDTH, 1.0), 0.7));
        assert!(a.iter().zip(&b).all(|(a, b)| (a - b).abs() < 1e-5), "{name}");
    }
}

#[test]
fn noise_stays_as_loud_in_every_third_of_an_octave_when_both_sides_become_one() {
    let n = 1 << 19;
    let x = pink(n, -14.0, 5);
    let before = spectrum(&x, n);
    let just_wider = presets::find("Just Wider").unwrap().settings();
    let ensemble = Settings::default().with(KIND, ENSEMBLE as f32);
    for (name, s) in [("Chorus", Settings::default()), ("Just Wider", just_wider), ("Ensemble", ensemble)] {
        let y = mid_side(&run_at(SR, &s, [x.clone(), x.clone()]));
        let whole = db(rms(&y[0]) / rms(&x));
        let after = spectrum(&y[0], n);
        let thirds: Vec<f64> = (0..27)
            .map(|i| 40.0 * 2f64.powf(f64::from(i) / 3.0))
            .map(|f| 10.0 * (band(&after, f, f * 1.26, SR) / band(&before, f, f * 1.26, SR)).log10())
            .collect();
        println!("{name}: whole {whole:.2}, thirds {thirds:.1?}");
        assert!(whole.abs() < 1.5 && thirds.iter().all(|t| t.abs() < 3.0), "{name}: {whole:.2} dB, {thirds:.1?}");
    }
}

#[test]
fn a_sound_in_the_middle_becomes_wide_and_stays_so_through_the_whole_turn() {
    let x = pink(6 * 48_000, -14.0, 8);
    let share = |y: &Stereo| {
        let [mid, side] = mid_side(y).map(|y| rms(&y).powi(2));
        side / (mid + side)
    };
    for (kind, name) in KINDS.iter().enumerate() {
        let s = Settings::default().with(KIND, kind as f32);
        let mix = if kind == ROTOR { 1.0 } else { 0.5 };
        let of = |width: f32| run_at(SR, &s.with(MIX, mix).with(WIDTH, width), [x.clone(), x.clone()]);
        assert_eq!(share(&of(0.0)), 0.0, "{name}");
        let y = of(0.8);
        let parts: Vec<f64> =
            (2..60).map(|i| share(&[y[0][4800 * i..4800 * (i + 1)].to_vec(), y[1][4800 * i..4800 * (i + 1)].to_vec()])).collect();
        let (low, high) = parts.iter().fold((1.0f64, 0.0f64), |(l, h), p| (l.min(*p), h.max(*p)));
        let louder = db(rms(&y[0]) / rms(&x));
        println!("{name}: sides {:.3}, from {low:.3} to {high:.3}; louder by {louder:.2} dB", share(&y));
        if kind <= ENSEMBLE {
            assert!((0.10..0.35).contains(&share(&y)) && low > 0.07 && high < 0.4, "{name}: {low} to {high}");
        } else {
            assert!(share(&y) > 0.01, "{name}");
        }
    }
}

#[test]
fn the_notches_lie_where_the_formula_says_and_are_deep() {
    for (stages, count) in STAGE_COUNTS.iter().enumerate() {
        let s = open(PHASER).with(STAGES, stages as f32).with(DEPTH, 0.0).with(WIDTH, 0.0);
        let m = moment(&s, 0.1, 1 << 17);
        let hz = |bin: usize| bin as f64 * SR / f64::from(1 << 17);
        let found: Vec<(f64, f64)> = (60..m[0].len() - 1)
            .filter(|i| size(m[0][*i]) < size(m[0][i - 1]) && size(m[0][*i]) <= size(m[0][i + 1]) && size(m[0][*i]) < 0.2)
            .map(|i| (hz(i), db(size(m[0][i]))))
            .collect();
        let want = notches(&s, 0.0, 0);
        println!("{count}: {found:.1?} for {want:.1?}");
        // The axis of a digital filter bends towards the top.
        let bent = |f: f64| {
            let middle = (PI * 700.0 / SR).tan();
            SR / PI * (middle * f / 700.0).atan()
        };
        for w in want {
            let near = found.iter().find(|f| (f.0 / bent(w) - 1.0).abs() < 0.005);
            let near = near.unwrap_or_else(|| panic!("{count}: none at {w}: {found:.1?}"));
            assert!(near.1 < -25.0 && (w > 4000.0 || (near.0 / w - 1.0).abs() < 0.03), "{count}: {near:?} for {w}");
        }
    }
}

#[test]
fn the_picture_shows_what_is_heard() {
    for s in [
        open(PHASER).with(FEEDBACK, 0.5).with(STAGES, 1.0), open(PHASER).with(FEEDBACK, -0.6), open(FLANGER).with(DEPTH, 0.2),
        open(FLANGER).with(FEEDBACK, 0.6).with(DEPTH, 0.1),
        open(FLANGER).with(FEEDBACK, -0.5).with(THROUGH_ZERO, 1.0).with(DEPTH, 0.15),
    ] {
        let s = s.with(RATE, 0.05);
        let at = 2.0;
        let m = moment(&s, at, N);
        for side in 0..2 {
            for i in (40..1700).step_by(7) {
                let (got, want) = (size(m[side][i]), response(&s, at * 0.05, side, hz(i)));
                assert!((got - want).abs() < 0.12 * want.max(0.5), "{} Hz: {got} for {want}, {s:?}", hz(i));
            }
        }
    }
}

#[test]
fn what_is_under_low_keep_is_the_same_on_both_sides() {
    for kind in 0..KINDS.len() {
        let s = open(kind).with(LOW_KEEP, 400.0).with(WIDTH, 1.0).with(DEPTH, 1.0);
        let x = [sine(45.0, -6.0, 96_000, SR), sine(45.0, -9.0, 96_000, SR)];
        let y = run_at(SR, &s, x.clone());
        let [mid, _] = mid_side(&x);
        let same = correlation(&y[0][9600..], &y[1][9600..]);
        assert!(same > 0.999, "{}: {same}", KINDS[kind]);
        for y in y {
            let more = db(rms(&y[9600..]) / rms(&mid[9600..]));
            assert!(more.abs() < 0.4, "{}: {more:.2} dB", KINDS[kind]);
        }
    }
}

#[test]
fn the_voices_keep_their_highs() {
    let n = 1 << 18;
    let x = pink(n, -14.0, 3);
    let before = |sr: f64, from: f64, to: f64| band(&spectrum(&x, n), from, to, sr);
    for sr in [44_100.0, 48_000.0, 96_000.0] {
        for kind in [CHORUS, ENSEMBLE, FLANGER] {
            let y = run_at(sr, &open(kind).with(MIX, 1.0), [x.clone(), x.clone()]);
            let after = spectrum(&y[0], n);
            let of = |from: f64, to: f64| 10.0 * (band(&after, from, to, sr) / before(sr, from, to)).log10();
            let (mid, high, top) = (of(500.0, 5000.0), of(9000.0, 10_000.0), of(14_000.0, 16_000.0));
            println!("{} at {sr}: {:.2} dB at 10 kHz, {:.2} at 15", KINDS[kind], high - mid, top - mid);
            assert!((high - mid).abs() < 1.0 && (top - mid).abs() < 1.0, "{} at {sr}", KINDS[kind]);
        }
    }
}

#[test]
fn it_moves_as_fast_at_every_sample_rate() {
    for kind in 0..KINDS.len() {
        let s = open(kind).with(RATE, 1.3).with(ROTOR_SPEED, 1.0).with(DEPTH, 0.7);
        let levels = |sr: f64| -> Vec<f64> {
            let frames = 6 * sr as usize;
            let y = run_at(sr, &s, [sine(700.0, -6.0, frames, sr), sine(700.0, -6.0, frames, sr)]);
            let part = (0.02 * sr) as usize;
            y.iter().flat_map(|y| y.chunks_exact(part).skip(5).take(290).map(|y| rms(y)).collect::<Vec<_>>()).collect()
        };
        let at_48 = levels(48_000.0);
        let spread = at_48.iter().fold(0.0f64, |m, v| m.max(*v)) - at_48.iter().fold(9.0f64, |m, v| m.min(*v));
        for sr in [44_100.0, 96_000.0] {
            let most = levels(sr).iter().zip(&at_48).fold(0.0f64, |m, (a, b)| m.max((a - b).abs()));
            assert!(spread > 0.02 && most < 0.04 * spread.max(0.1), "{} at {sr}: {most} of {spread}", KINDS[kind]);
        }
    }
}

#[test]
fn a_rate_in_notes_follows_the_tempo_of_the_song() {
    let x = [pink(96_000, -14.0, 1), pink(96_000, -14.0, 2)];
    let play = |s: Settings, tempos: [f64; 2]| {
        let mut sway = Sway::new(SR);
        sway.set(&s);
        let mut y = x.clone();
        for (part, bpm) in tempos.into_iter().enumerate() {
            sway.set_tempo(bpm);
            let [l, r] = &mut y;
            sway.process(&mut l[48_000 * part..48_000 * (part + 1)], &mut r[48_000 * part..48_000 * (part + 1)]);
        }
        (y, sway.telemetry().turns[0])
    };
    let s = open(PHASER).with(SYNC, 6.0);
    assert!(play(s, [120.0; 2]) == play(open(PHASER).with(RATE, 2.0), [90.0; 2]), "a quarter at 120 is 2 Hz");
    // A second at 120 and one at 150: 2 turns and 2.5.
    let turn = play(s, [120.0, 150.0]).1;
    assert!((turn - 0.5).abs() < 1e-3, "{turn}");
}
