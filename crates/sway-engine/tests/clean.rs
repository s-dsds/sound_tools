//! Nothing is made that was not there: no overtones, no noise, no tones from the reading of a moving delay.

mod common;
use common::*;
use std::f64::consts::{PI, TAU};
use sway_engine::params::*;
use sway_engine::{moves, Settings, Sway};

/// Every kind, with feedback and through zero where it has them.
fn all() -> Vec<(&'static str, Settings)> {
    vec![
        ("chorus", open(CHORUS)),
        ("ensemble", open(ENSEMBLE).with(DEPTH, 1.0)),
        ("phaser", open(PHASER).with(STAGES, 1.0).with(FEEDBACK, 0.5)),
        ("flanger", open(FLANGER)),
        ("flanger with feedback", open(FLANGER).with(FEEDBACK, 0.6).with(DEPTH, 0.2)),
        ("flanger through zero", open(FLANGER).with(THROUGH_ZERO, 1.0)),
        ("slow rotor", open(ROTOR).with(DEPTH, 1.0).with(MIX, 1.0)),
        ("fast rotor", open(ROTOR).with(DEPTH, 1.0).with(MIX, 1.0).with(ROTOR_SPEED, 1.0)),
    ]
}

#[test]
fn a_quarter_as_loud_goes_in_and_exactly_a_quarter_comes_out() {
    // The strongest test of linearity there is: a curve anywhere, or noise, would show in the last bit.
    let x = [pink(48_000, -8.0, 1), pink(48_000, -8.0, 2)];
    let less = |x: &Stereo| x.each_ref().map(|x| x.iter().map(|v| v * 0.25).collect::<Vec<_>>());
    for (name, s) in all() {
        assert!(run_at(SR, &s, less(&x)) == less(&run_at(SR, &s, x.clone())), "{name}");
    }
}

#[test]
fn two_sounds_together_give_what_each_gives_alone() {
    let (a, b) = (sine(220.0, -9.0, 48_000, SR), sine(3700.0, -9.0, 48_000, SR));
    let both: Vec<f32> = a.iter().zip(&b).map(|(a, b)| a + b).collect();
    for (name, s) in all() {
        let [a, b, both] = [&a, &b, &both].map(|x| run_at(SR, &s, [x.clone(), x.clone()]));
        for side in 0..2 {
            let rest: Vec<f32> = (0..both[side].len()).map(|i| both[side][i] - a[side][i] - b[side][i]).collect();
            assert!(db(peak(&rest)) < -128.0, "{name}: {:.1}", db(peak(&rest)));
        }
    }
}

/// Power per bin around a tone, dB under the highest; a window with skirts that fall fast.
fn around(x: &[f32], n: usize) -> Vec<f64> {
    let part: Vec<f32> = x[x.len() - n..]
        .iter()
        .enumerate()
        .map(|(i, y)| (f64::from(*y) * (0.5 - 0.5 * (TAU * i as f64 / n as f64).cos())) as f32)
        .collect();
    let p = spectrum(&part, n);
    let top = p.iter().copied().fold(0.0, f64::max);
    p.iter().map(|p| 10.0 * (p / top).max(1e-30).log10()).collect()
}

#[test]
fn a_held_tone_has_nothing_beside_it_but_what_the_movement_must_give() {
    let n = 1 << 18;
    for sr in [44_100.0, 48_000.0] {
        for (name, s) in all() {
            for hz in [1000.0, 9000.0] {
                let x = sine(hz, -6.0, n + 24_000, sr);
                let y = run_at(sr, &s, [x.clone(), x]);
                // How far the Doppler effect of the quickest swing goes, and some of its turns more.
                let (swing, rate) = match name {
                    "chorus" => (1.2e-3, 0.6),
                    "ensemble" => (2.4e-3, 2.9),
                    "slow rotor" => (0.35e-3, 0.8),
                    "fast rotor" => (0.35e-3, 6.7),
                    _ => (1.0e-3, 0.6),
                };
                let near = 26.0 + 2.0 * hz * TAU * rate * swing + 12.0 * rate;
                for y in &y {
                    let p = around(y, n);
                    let far = p.iter().enumerate().skip(30).filter(|(i, _)| (*i as f64 * sr / n as f64 - hz).abs() > near);
                    let (i, most) = far.fold((0, -300.0), |m, (i, p)| if *p > m.1 { (i, *p) } else { m });
                    println!("{sr} {name} {hz}: {most:.0} dB at {:.0} Hz, outside +-{near:.0}", i as f64 * sr / n as f64);
                    assert!(most < -100.0, "{name}, {hz} Hz: {most:.1} dB at {:.0} Hz", i as f64 * sr / n as f64);
                }
            }
        }
    }
}

#[test]
fn the_voices_are_the_tone_itself_at_the_moving_delay() {
    // What must come out, from the formula: a tone late by the delay of each voice, no more and no less.
    let (n, sr) = (96_000, SR);
    for (name, s) in [
        ("chorus", open(CHORUS).with(DEPTH, 1.0)), ("ensemble", open(ENSEMBLE).with(DEPTH, 1.0)),
        ("through zero", open(FLANGER).with(THROUGH_ZERO, 1.0).with(DEPTH, 1.0)),
    ] {
        for (hz, most) in [(1000.0, -100.0), (6000.0, -96.0), (12_000.0, -85.0)] {
            let y = run_at(sr, &s.with(WIDTH, 1.0), [sine(hz, 0.0, n, sr), sine(hz, 0.0, n, sr)]);
            // The cut at Low Keep leaves this much over and under it, and turns both by the same angle.
            let r = (PI * hz / sr).tan() / (PI * 20.0 / sr).tan();
            let (turned, over, under) = (2.0 * r.atan(), r * r / (1.0 + r * r), 1.0 / (1.0 + r * r));
            let zero = (moves::ZERO * 1e-3 * sr).round() / sr;
            let (mut rest, mut whole) = ([0.0; 2], 0.0);
            for i in 24_000..n {
                let t = i as f64 / sr;
                let tone = |late: f64| (TAU * hz * (t - late) - turned).sin();
                // The movement is one frame ahead: a grid ends where the next one starts.
                let turn = |rate: f64| (rate * (t + 1.0 / sr)).fract();
                let want: [f64; 2] = match name {
                    "chorus" | "ensemble" => {
                        let (delays, table, mid, apart) = if name == "chorus" {
                            (moves::chorus(turn(0.6), 1.0).to_vec(), &moves::CHORUS[..], 0.125, 0.4)
                        } else {
                            (moves::ensemble(turn(0.6), turn(5.8), 1.0).to_vec(), &moves::ENSEMBLE[..], 0.5 / 6.0, 0.32)
                        };
                        let dry = tone(0.0) * (over + under);
                        let sums = delays.iter().zip(table).fold([0.0; 2], |mut sums, (d, v)| {
                            sums[v.2] += tone(*d) * over;
                            sums
                        });
                        let (both, apart) = ((sums[0] + sums[1]) * mid, (sums[0] - sums[1]) * apart);
                        [dry + both + apart, dry + both - apart]
                    }
                    _ => moves::flanger(turn(0.6), 1.0, 0.0, 1.0, true).map(|d| {
                        let half = 0.5 / 0.84;
                        tone(zero) * (half * over + under) + tone(zero + d) * half * over
                    }),
                };
                for side in 0..2 {
                    rest[side] += (f64::from(y[side][i]) - want[side]).powi(2);
                }
                whole += want[0] * want[0];
            }
            let rest = 10.0 * (rest[0].max(rest[1]) / whole).log10();
            println!("{name} {hz}: {rest:.1} dB");
            assert!(rest < most, "{name}, {hz} Hz: off by {rest:.1} dB");
        }
    }
}

#[test]
fn no_parameter_clicks_when_a_pattern_moves_it_on_every_row() {
    // A low tone: whatever appears above 6 kHz is made by the moving.
    let x = sine(200.0, -12.0, 60_000, SR);
    let high = |y: &[f32]| {
        // Six one-pole high-passes in a row.
        let mut z = y.iter().map(|y| f64::from(*y)).collect::<Vec<_>>();
        let k = (-TAU * 6000.0 / SR).exp();
        for _ in 0..6 {
            let (mut last, mut out) = (0.0, 0.0);
            for z in &mut z {
                out = k * (out + *z - last);
                last = *z;
                *z = out;
            }
        }
        db(z[4000..].iter().fold(0.0, |m: f64, z| m.max(z.abs())))
    };
    for kind in 0..KINDS.len() {
        for (index, p) in PARAMS.iter().enumerate() {
            let base = open(kind).with(MIX, 0.7).with(FEEDBACK, 0.3);
            let (lo, hi) = if p.spec.is_stepped() || index == MIX {
                (p.spec.min, p.spec.max)
            } else {
                (p.spec.from_normalized(0.1), p.spec.from_normalized(0.9))
            };
            let (mut l, mut r) = (x.clone(), x.clone());
            let mut sway = Sway::new(SR);
            for (i, (l, r)) in l.chunks_mut(5000).zip(r.chunks_mut(5000)).enumerate() {
                sway.set(&base.with(index, if i % 2 == 0 { lo } else { hi }));
                sway.process(l, r);
            }
            let click = high(&l).max(high(&r));
            println!("{} {}: {click:.1}", KINDS[kind], p.spec.name);
            assert!(click < -84.0, "{}, {}: {click:.1} dB over 6 kHz", KINDS[kind], p.spec.name);
        }
    }
}
