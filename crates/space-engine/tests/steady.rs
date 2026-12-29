//! What must hold for any setting: the size of the blocks does not matter, nothing clicks, nothing is made that
//! was not there, and silence comes out in the end.

mod common;
use common::*;
use space_engine::params::*;
use space_engine::{presets, Settings, Space};

#[test]
fn the_size_of_the_blocks_does_not_matter() {
    let mut x = [pink(60_000, -14.0, 1), pink(60_000, -14.0, 2)];
    // Blows with silence between, long enough to end the short ones; the first not at the start of a grid.
    for x in &mut x {
        for (i, x) in x.iter_mut().enumerate() {
            *x *= if (5005..9000).contains(&i) || (44_003..47_000).contains(&i) { 1.0 } else { 0.0 };
        }
    }
    let rows: Vec<Settings> = (0..12u32)
        .map(|i| {
            let s = open(i as usize % 4, 0.15 + 0.05 * (i % 3) as f32).with(SIZE, (i % 5) as f32 * 0.25).with(PRE, (i % 3) as f32 * 7.0);
            s.with(GATE_ON, f32::from(i % 4 == 3)).with(DUCK, (i % 2) as f32 * 9.0).with(MOVEMENT, (i % 3) as f32 * 0.5).with(MIX, 0.6)
        })
        .collect();
    let play = |sizes: &[usize]| {
        let mut space = Space::new(SR);
        let mut out = x.clone();
        let (mut at, mut k, mut rests) = (0, 0, 0);
        for (i, s) in rows.iter().enumerate() {
            space.set(s);
            let end = if i == 11 { 60_000 } else { 4999 * (i + 1) };
            while at < end {
                let n = sizes[k % sizes.len()].min(end - at);
                k += 1;
                let [l, r] = &mut out;
                space.process(&mut l[at..at + n], &mut r[at..at + n]);
                at += n;
            }
            rests += usize::from(space.is_idle());
        }
        (out, rests)
    };
    let whole = play(&[100_000]);
    assert!(rms(&whole.0[0]) > 0.01 && whole.1 > 1, "it rested {} times", whole.1);
    for sizes in [&[1usize][..], &[16], &[64], &[1000], &[7, 130, 1, 48, 333]] {
        assert!(play(sizes) == whole, "blocks of {sizes:?}");
    }
}

#[test]
fn a_mix_of_nothing_is_the_input_bit_by_bit_and_a_mix_of_all_has_no_dry_sound() {
    let x = [pink(20_000, -3.0, 1), pink(20_000, -30.0, 2)];
    assert_eq!(run_at(SR, &open(3, 5.0).with(MIX, 0.0), x.clone()), x);
    let y = run_at(SR, &open(3, 5.0), x);
    assert!(y[0][..96].iter().all(|v| *v == 0.0));
}

#[test]
fn silence_gives_silence_and_every_tail_ends_in_it() {
    let quiet = [vec![0.0; 9600], vec![0.0; 9600]];
    for p in presets() {
        assert_eq!(run_at(SR, &p.settings(), quiet.clone()), quiet, "{}", p.name);
        let s = p.settings();
        let seconds = if s.on(GATE_ON) { 1.0 } else { 2.2 * s.get(DECAY) } + 1.0;
        let mut x = pink((seconds * SR) as usize, -12.0, 3);
        x[4800..].fill(0.0);
        let mut space = Space::new(SR);
        space.set(&s);
        let (mut l, mut r) = (x.clone(), x);
        space.process(&mut l, &mut r);
        let end = l.iter().zip(&r).rposition(|(l, r)| *l != 0.0 || *r != 0.0).unwrap() + 1;
        assert!(space.is_idle() && end < l.len(), "{}: still ringing", p.name);
        if !s.on(GATE_ON) {
            assert!(peak(&l[end - 2400..end]) < 1.2e-5, "{}: cut off at {:.1} dB", p.name, db(peak(&l[end - 2400..end])));
        }
    }
}

#[test]
fn the_same_blow_after_a_rest_gives_the_same_tail() {
    let blow = pink(2000, -10.0, 5);
    let s = open(0, 0.3);
    let mut space = Space::new(SR);
    space.set(&s);
    let mut once = || {
        let mut x = [vec![0.0; 72_000], vec![0.0; 72_000]];
        x[0][100..2100].copy_from_slice(&blow);
        let [l, r] = &mut x;
        space.process(l, r);
        assert!(space.is_idle());
        x
    };
    assert_eq!(once(), once());
}

#[test]
fn a_held_tone_gets_no_overtones_and_no_neighbours_far_away() {
    let n = 1 << 17;
    for (kind, decay) in [(0, 0.6), (2, 1.8), (3, 2.4)] {
        for movement in [0.0, 0.3] {
            let len = n + (3.0 * f64::from(decay) * SR) as usize;
            // On a bin of the spectrum, 1000 Hz or nearly so.
            let hz = 2731.0 * SR / n as f64;
            let x = sine(hz, -6.0, len, SR);
            let y = run_at(SR, &open(kind, decay).with(MOVEMENT, movement), [x.clone(), x]);
            // A window whose own skirts fall quickly.
            let part: Vec<f32> = y[0][len - n..]
                .iter()
                .enumerate()
                .map(|(i, y)| (f64::from(*y) * (0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos())) as f32)
                .collect();
            let p = spectrum(&part, n);
            let top = p.iter().copied().fold(0.0, f64::max);
            let over = |from: f64, to: f64| {
                let bins = (from * n as f64 / SR) as usize..(to * n as f64 / SR) as usize;
                10.0 * (p[bins].iter().copied().fold(0.0, f64::max) / top).log10()
            };
            for k in 2..8 {
                let h = over(f64::from(k) * hz - 20.0, f64::from(k) * hz + 20.0);
                assert!(h < -110.0, "{} movement {movement}: overtone {k} at {h:.0} dB", KINDS[kind]);
            }
            // The wandering of many rounds adds up: most of it lies within 3 Hz, the rest within 8.
            let near = if movement == 0.0 { 2.0 } else { 8.0 };
            let far = over(100.0, hz - near).max(over(hz + near, 1900.0));
            assert!(far < if movement == 0.0 { -100.0 } else { -40.0 }, "{} movement {movement}: {far:.0} dB", KINDS[kind]);
        }
    }
}

#[test]
fn the_gate_gives_a_wall_and_then_nothing() {
    for (name, time, fall) in [("Gated Snare (Send)", 0.22, 0.04), ("Gated Short (Send)", 0.13, 0.025)] {
        let s = presets::find(name).unwrap().settings();
        for level in [1.0, 0.05] {
            // A short noise, as wires on a snare are.
            let mut x: Vec<f32> = pink(24_000, -10.0, 9);
            x.iter_mut().enumerate().for_each(|(i, x)| *x *= (level * (-(i as f64) / 300.0).exp()) as f32);
            let y = run_at(SR, &s, [x.clone(), x]);
            let part = |at: f64| {
                let of = |y: &[f32]| rms(&y[(at * SR) as usize..((at + 0.02) * SR) as usize]).powi(2);
                db((of(&y[0]) + of(&y[1])).sqrt())
            };
            let wall: Vec<f64> = (1..((time - 0.02) / 0.02) as usize).map(|i| part(0.02 * i as f64)).collect();
            let (low, high) = wall.iter().fold((0.0f64, -200.0f64), |(l, h), w| (l.min(*w), h.max(*w)));
            assert!(high - low < 5.0, "{name}: {wall:.1?}");
            let after = ((time + fall + 0.005) * SR) as usize;
            assert!(y[0][after..].iter().all(|v| *v == 0.0), "{name}: not shut");
        }
    }
}

#[test]
fn it_steps_back_while_the_input_plays_and_returns_after_it() {
    for level in [-10.0, -34.0] {
        let mut x = pink(96_000, level, 4);
        x[48_000..].fill(0.0);
        let x = [x.clone(), x];
        let s = open(3, 5.0);
        let (plain, ducked) = (run_at(SR, &s, x.clone()), run_at(SR, &s.with(DUCK, 9.0), x));
        let under = |from: usize, to: usize| db(rms(&plain[0][from..to]) / rms(&ducked[0][from..to]));
        assert!((under(24_000, 47_000) - 9.0).abs() < 0.7, "{level}: {}", under(24_000, 47_000));
        assert!(under(80_000, 96_000) < 0.2, "{level}: {}", under(80_000, 96_000));
    }
}

#[test]
fn no_parameter_clicks_when_a_pattern_moves_it_on_every_row() {
    // A low tone: whatever appears above 6 kHz is made by the moving.
    let x = sine(200.0, -12.0, 48_000, SR);
    let high = |y: &[f32]| {
        // Six one-pole high-passes in a row.
        let mut z = y.iter().map(|y| f64::from(*y)).collect::<Vec<_>>();
        let k = (-std::f64::consts::TAU * 6000.0 / SR).exp();
        for _ in 0..6 {
            let (mut last, mut out) = (0.0, 0.0);
            for z in &mut z {
                out = k * (out + *z - last);
                last = *z;
                *z = out;
            }
        }
        db(z[14_000..].iter().fold(0.0, |m: f64, z| m.max(z.abs())))
    };
    for (index, p) in PARAMS.iter().enumerate() {
        let base = open(0, 0.8).with(MIX, 0.7).with(GATE_TIME, 800.0);
        let (lo, hi) = (p.spec.from_normalized(0.1), p.spec.from_normalized(0.9));
        let (lo, hi) = if p.spec.is_stepped() { (p.spec.min, p.spec.max) } else { (lo, hi) };
        let (mut l, mut r) = (x.clone(), x.clone());
        let mut space = Space::new(SR);
        for (i, (l, r)) in l.chunks_mut(5000).zip(r.chunks_mut(5000)).enumerate() {
            space.set(&base.with(index, if i % 2 == 0 { lo } else { hi }));
            space.process(l, r);
        }
        let click = high(&l).max(high(&r));
        assert!(click < -66.0, "{}: {click:.1} dB over 6 kHz", p.spec.name);
    }
}

#[test]
fn nothing_runs_away_at_any_setting_or_rate() {
    let mut rng = Rng(11);
    for sr in [44_100.0, 48_000.0, 96_000.0, 8000.0] {
        let mut space = Space::new(sr);
        let mut most = 0.0f64;
        for round in 0..60 {
            let places = PARAMS.each_ref().map(|_| (0.5 + 0.5 * rng.next()) as f32);
            space.set(&Settings::from_fn(|i| PARAMS[i].spec.from_normalized(places[i])).with(DECAY, [12.0, 0.15, 3.0][round % 3]));
            let (mut l, mut r) = (pink(3000, -12.0, round as u64), pink(3000, -12.0, 99 + round as u64));
            if round == 30 {
                (l[7], r[9], l[11]) = (f32::NAN, f32::INFINITY, 0.5);
            }
            space.process(&mut l, &mut r);
            assert!(l.iter().chain(&r).all(|v| v.is_finite()));
            most = most.max(peak(&l)).max(peak(&r));
        }
        assert!((0.3..12.0).contains(&most), "{sr} Hz: {most}");
        // And comes to rest.
        space.set(&open(3, 0.5));
        let (mut l, mut r) = (vec![0.0; 6 * sr as usize], vec![0.0; 6 * sr as usize]);
        space.process(&mut l, &mut r);
        assert!(space.is_idle() && l[l.len() - 1] == 0.0, "{sr} Hz");
    }
}

#[test]
fn a_pre_delay_in_notes_moves_the_whole_answer() {
    let first = |bpm: f64, s: &Settings| {
        let mut space = Space::new(SR);
        space.set(s);
        space.set_tempo(bpm);
        let (mut l, mut r) = (vec![0.0; 48_000], vec![0.0; 48_000]);
        l[0] = 1.0;
        space.process(&mut l, &mut r);
        l.iter().position(|v| *v != 0.0).unwrap()
    };
    let s = open(2, 1.6);
    let free = first(120.0, &s);
    assert_eq!(first(120.0, &s.with(PRE_SYNC, 5.0)) - free, 6000, "a sixteenth at 120");
    assert_eq!(first(160.0, &s.with(PRE_SYNC, 5.0)) - free, 4500);
    assert_eq!(first(160.0, &s.with(PRE, 30.0)) - free, 1440);
}
