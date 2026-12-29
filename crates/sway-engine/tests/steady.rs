//! What must hold for any setting: the size of the blocks does not matter, nothing runs away, and silence comes out in
//! the end.

mod common;
use common::*;
use sway_engine::params::*;
use sway_engine::{presets, Settings, Sway};

#[test]
fn the_size_of_the_blocks_does_not_matter() {
    let mut x = [pink(60_000, -14.0, 1), pink(60_000, -14.0, 2)];
    // Sounds with silence between, long enough to rest; the first not at the start of a grid.
    for x in &mut x {
        let plays = |i: usize| (5005..19_000).contains(&i) || (44_003..47_000).contains(&i);
        x.iter_mut().enumerate().filter(|(i, _)| !plays(*i)).for_each(|(_, x)| *x = 0.0);
    }
    let rows: Vec<Settings> = (0..12u32)
        .map(|i| {
            let s = Settings::default().with(KIND, (i % 5) as f32).with(RATE, 0.3 + i as f32 * 0.4);
            let s = s.with(FEEDBACK, 0.2 * (i % 4) as f32);
            let s = s.with(THROUGH_ZERO, f32::from(i > 6)).with(MIX, 0.25 * (i % 4) as f32).with(TONE, 3000.0 + 1500.0 * i as f32);
            s.with(ROTOR_SPEED, (i / 5 % 2) as f32).with(OUTPUT, -(i as f32)).with(STAGES, (i % 4) as f32)
        })
        .collect();
    let play = |sizes: &[usize]| {
        let mut sway = Sway::new(SR);
        let mut out = x.clone();
        let (mut at, mut k, mut rests) = (0, 0, 0);
        for (i, s) in rows.iter().enumerate() {
            sway.set(s);
            let end = if i == 11 { 60_000 } else { 4999 * (i + 1) };
            while at < end {
                let n = sizes[k % sizes.len()].min(end - at);
                k += 1;
                let [l, r] = &mut out;
                sway.process(&mut l[at..at + n], &mut r[at..at + n]);
                at += n;
            }
            rests += usize::from(sway.is_idle());
        }
        (out, rests)
    };
    let whole = play(&[100_000]);
    assert!(rms(&whole.0[0]) > 0.01 && whole.1 > 2, "it rested {} times", whole.1);
    for sizes in [&[1usize][..], &[16], &[64], &[333], &[1000], &[7, 130, 1, 48, 333]] {
        assert!(play(sizes) == whole, "blocks of {sizes:?}");
    }
}

#[test]
fn a_mix_of_nothing_is_the_input_bit_by_bit() {
    let x = [pink(20_000, -3.0, 1), pink(20_000, -30.0, 2)];
    for kind in 0..KINDS.len() {
        let s = Settings::default().with(KIND, kind as f32).with(THROUGH_ZERO, 1.0).with(FEEDBACK, 0.9).with(TONE, 2000.0);
        assert!(run_at(SR, &s.with(MIX, 0.0), x.clone()) == x, "{}", KINDS[kind]);
        // And soon after it was turned down.
        let mut sway = Sway::new(SR);
        let mut y = x.clone();
        sway.set(&s);
        let [l, r] = &mut y;
        sway.process(&mut l[..10_000], &mut r[..10_000]);
        assert!(l[..10_000] != x[0][..10_000]);
        sway.set(&s.with(MIX, 0.0));
        sway.process(&mut l[10_000..], &mut r[10_000..]);
        assert!(l[10_400..] == x[0][10_400..] && r[10_400..] == x[1][10_400..], "{}", KINDS[kind]);
    }
}

#[test]
fn silence_gives_silence_and_every_tail_ends_in_it() {
    let quiet = [vec![0.0; 48_000], vec![0.0; 48_000]];
    let ringing = [-0.9, 0.9].map(|f| Settings::default().with(KIND, FLANGER as f32).with(FEEDBACK, f).with(MIDDLE, 100.0));
    let all = presets().iter().map(|p| (p.name, p.settings())).chain(ringing.map(|s| ("most feedback", s)));
    for (name, s) in all {
        assert_eq!(run_at(SR, &s, quiet.clone()), quiet, "{name}");
        let mut x = pink(4 * 48_000, -12.0, 3);
        x[48_000..].fill(0.0);
        let mut sway = Sway::new(SR);
        sway.set(&s);
        let (mut l, mut r) = (x.clone(), x);
        sway.process(&mut l, &mut r);
        let end = l.iter().zip(&r).rposition(|(l, r)| *l != 0.0 || *r != 0.0).unwrap() + 1;
        assert!(sway.is_idle() && end < l.len(), "{name}: still ringing");
        assert!(peak(&l[end - 480..end]) < 1.1e-6, "{name}: cut off at {:.1} dB", db(peak(&l[end - 480..end])));
    }
}

#[test]
fn no_sound_changes_the_level_by_much() {
    let x = [pink(10 * 48_000, -16.0, 4), pink(10 * 48_000, -16.0, 4)];
    for p in presets() {
        let y = run_at(SR, &p.settings(), x.clone());
        let more = db(((rms(&y[0]).powi(2) + rms(&y[1]).powi(2)) / 2.0).sqrt() / rms(&x[0]));
        let [mid, side] = mid_side(&y).map(|y| rms(&y).powi(2));
        let (sides, one) = (side / (mid + side), 10.0 * (mid / rms(&x[0]).powi(2)).log10());
        println!("{}: {more:+.1} dB, sides {sides:.2}, as one {one:+.1} dB", p.name);
        assert!(more.abs() < 2.0, "{}: {more:.1} dB", p.name);
    }
}

#[test]
fn a_minute_of_noise_at_the_most_feedback_stays_in_bounds() {
    let x = [pink(60 * 48_000, -14.0, 1), pink(60 * 48_000, -14.0, 2)];
    for kind in [PHASER, FLANGER] {
        for feedback in [-0.9, 0.9] {
            let s = open(kind).with(FEEDBACK, feedback).with(DEPTH, 1.0).with(RATE, 3.0).with(STAGES, 3.0).with(MIX, 1.0);
            let y = run_at(SR, &s, x.clone());
            let level = |from: usize| db(rms(&y[0][from * 48_000..(from + 20) * 48_000]));
            let (first, last) = (level(0), level(40));
            println!("{} {feedback}: {first:.1} then {last:.1}, peak {:.1}", KINDS[kind], db(peak(&y[0])));
            assert!((first - last).abs() < 1.0 && peak(&y[0]) < 8.0, "{} {feedback}: {first:.1} {last:.1}", KINDS[kind]);
        }
    }
}

#[test]
fn nothing_runs_away_at_any_setting_or_rate() {
    let mut rng = Rng(11);
    for sr in [44_100.0, 48_000.0, 96_000.0, 8000.0] {
        let mut sway = Sway::new(sr);
        let mut most = 0.0f64;
        for round in 0..80 {
            let places = PARAMS.each_ref().map(|_| (0.5 + 0.5 * rng.next()) as f32);
            sway.set(&Settings::from_fn(|i| PARAMS[i].spec.from_normalized(places[i])));
            let (mut l, mut r) = (pink(3000, -12.0, round as u64), pink(3000, -12.0, 99 + round as u64));
            if round == 30 {
                (l[7], r[9], l[11]) = (f32::NAN, f32::INFINITY, 0.5);
            }
            sway.process(&mut l, &mut r);
            assert!(l.iter().chain(&r).all(|v| v.is_finite()));
            most = most.max(peak(&l)).max(peak(&r));
        }
        assert!((0.3..16.0).contains(&most), "{sr} Hz: {most}");
        // And comes to rest.
        let (mut l, mut r) = (vec![0.0; 6 * sr as usize], vec![0.0; 6 * sr as usize]);
        sway.process(&mut l, &mut r);
        assert!(sway.is_idle() && l[l.len() - 1] == 0.0, "{sr} Hz");
    }
}

#[test]
fn after_a_reset_everything_is_as_at_the_start() {
    let x = [pink(30_000, -14.0, 1), pink(30_000, -14.0, 2)];
    for kind in 0..KINDS.len() {
        let mut sway = Sway::new(SR);
        let mut once = || {
            sway.set(&open(kind));
            let mut y = x.clone();
            let [l, r] = &mut y;
            sway.process(l, r);
            sway.reset();
            y
        };
        assert!(once() == once(), "{}", KINDS[kind]);
    }
}
