//! What is in the sound: nothing that folds back, nothing under a riser, one middle under the crossover.

mod common;
use common::*;
use sweep_engine::render::engine;
use sweep_engine::shape::sub_hz;
use sweep_engine::{render, Patch};

/// One steady wave, for as long as wanted.
fn wave(wave: &str, voices: f32, detune: f32) -> Patch {
    Patch::init()
        .pick("tone_wave", wave)
        .pick("length", "128 beats")
        .with("noise_level", 0.0)
        .with("tone_level", 0.8)
        .with("tone_voices", voices)
        .with("tone_detune", detune)
        .with("start_level", 0.0)
        .with("tone_rise", 0.0)
        .with("tone_high_from", 20_000.0)
        .with("tone_high_to", 20_000.0)
        .with("low_cut", 20.0)
        .with("push", 0.0)
}

/// What lies on no multiple of `f0`, from 20 Hz to 18 kHz, against what does, dB.
fn not_of(x: &[f64], f0: f64, rate: f64) -> f64 {
    let n = 1 << x.len().ilog2();
    let step = rate / n as f64;
    let (mut of, mut not) = (0.0, 0.0);
    for (i, p) in spectrum(&x[..n], n).iter().enumerate() {
        let hz = i as f64 * step;
        if (20.0..18_000.0).contains(&hz) {
            let nearest = (hz / f0).round().max(1.0) * f0;
            *(if (hz - nearest).abs() < 8.0 * step { &mut of } else { &mut not }) += p;
        }
    }
    10.0 * (not / of).log10()
}

#[test]
fn a_tone_at_the_top_of_its_climb_does_not_fold_back() {
    let mut worst = -200.0f64;
    for rate in [44_100.0, 48_000.0, 96_000.0] {
        for name in ["Saw", "Square", "Sine"] {
            for (key, rise) in [(60u8, 0.0f32), (60, 24.0), (60, 48.0), (72, 43.0)] {
                for push in [0.0, 3.0] {
                    // It stands still where the climb would end.
                    let mut e = engine(&wave(name, 1.0, 0.0).with("push", push), rate);
                    e.note_on(note(key), 1.0);
                    e.express(sweep_engine::Who::default(), sweep_engine::Expression::Tuning(rise));
                    run(&mut e, 8000);
                    let sound = mid(&run(&mut e, 65_536));
                    let f0 = hz(f64::from(key) + f64::from(rise));
                    let db = not_of(&sound, f0, rate);
                    assert!(db < -80.0, "{name} at {f0:.0} Hz, {rate}, push {push}: {db:.1} dB");
                    worst = worst.max(db);
                }
            }
        }
    }
    println!("at worst {worst:.1} dB of it is not of the note");
}

/// The climb itself: under a saw that is always over 500 Hz nothing may appear.
#[test]
fn nothing_folds_down_under_a_climbing_tone() {
    let patch = wave("Saw", 1.0, 0.0).with("tone_rise", 36.0).pick("length", "4 beats");
    let sound = mid(&play(&patch, 72, 120.0, 2.1));
    let middle = &sound[ms(100.0)..ms(1950.0)];
    let (under, all) = (band(middle, 30.0, 380.0), band(middle, 20.0, 20_000.0));
    let db = 10.0 * (under / all).log10();
    println!("under the climb: {db:.1} dB");
    assert!(db < -75.0, "{db:.1} dB");
}

#[test]
fn risers_have_nothing_under_120_hz_and_one_middle_under_the_crossover() {
    for p in sweep_engine::presets::factory() {
        let sound = render(&p.patch, SR, &p.phrase.notes(), p.phrase.bpm, p.phrase.seconds());
        let (m, s) = (mid(&sound), side(&sound));
        let all = band(&m, 20.0, 20_000.0) + band(&s, 20.0, 20_000.0);
        let low = 10.0 * ((band(&m, 20.0, 120.0) + band(&s, 20.0, 120.0)) / all).log10();
        // What of the whole is a side that nobody wants.
        let stray = 10.0 * (band(&s, 20.0, 110.0) / all).max(1e-20).log10();
        println!("{:<14} under 120 Hz {low:>6.1} dB, side under 110 Hz {stray:>6.1} dB, side over 1 kHz {:>5.1} dB", p.patch.name, {
            10.0 * (band(&s, 1000.0, 20_000.0) / band(&m, 1000.0, 20_000.0)).max(1e-20).log10()
        });
        if p.patch.group != "Impacts" {
            assert!(low < -40.0, "{}: {low:.1} dB under 120 Hz", p.patch.name);
        }
        assert!(stray < -40.0, "{}: {stray:.1} dB", p.patch.name);
    }
}
#[test]
fn the_noise_is_wide_where_it_is_full() {
    let patch = sound("Noise Riser").pick("length", "8 beats");
    let [l, r] = play(&patch, 60, 150.0, 3.2);
    let part = ms(2800.0)..ms(3180.0);
    // Over 1 kHz: the noise riser has little else there.
    let high = |x: &[f32]| {
        let x: Vec<f64> = x.iter().map(|x| f64::from(*x)).collect();
        let mut low = 0.0;
        x.iter().map(|x| { low += 0.12 * (x - low); x - low }).collect::<Vec<f64>>()
    };
    let (l, r) = (high(&l[part.clone()]), high(&r[part]));
    let alike = l.iter().zip(&r).map(|(l, r)| l * r).sum::<f64>() / (rms(&l) * rms(&r) * l.len() as f64);
    println!("the sides are {alike:.2} alike");
    assert!(alike.abs() < 0.3);
}

#[test]
fn the_sub_of_a_hit_follows_its_curve_and_is_the_same_on_both_sides() {
    let patch = sound("Impact").with("body_level", 0.0).with("crack_level", 0.0);
    let both = play(&patch, 41, 150.0, 1.4);
    assert_eq!(both[0], both[1]);
    let x = &both[0][36..];
    // Between two rises through nothing lies one turn: the curve, added up, has to make one too.
    let rises: Vec<f64> = (1..x.len())
        .filter(|i| x[i - 1] < 0.0 && x[*i] >= 0.0 && x[*i - 1..].iter().take(200).any(|v| *v > 1e-3))
        .map(|i| i as f64 - f64::from(x[i] / (x[i] - x[i - 1])))
        .collect();
    let mut worst = 0.0f64;
    for pair in rises.windows(2) {
        let steps = 200;
        let turn: f64 = (0..steps)
            .map(|k| pair[0] + (pair[1] - pair[0]) * (f64::from(k) + 0.5) / f64::from(steps))
            .map(|frame| sub_hz(110.0, 32.0, 0.8, frame / SR) * (pair[1] - pair[0]) / SR / f64::from(steps))
            .sum();
        worst = worst.max(cents(1.0, turn).abs());
    }
    println!("{} turns, at most {worst:.2} cents off", rises.len());
    assert!(rises.len() > 30 && worst < 5.0);
    let sung = sound("Sub Drop");
    let tail = mid(&play(&sung, 53, 150.0, 2.4));
    let end: Vec<f64> = tail[ms(1700.0)..ms(2200.0)].to_vec();
    let rises: Vec<usize> = (1..end.len()).filter(|i| end[i - 1] < 0.0 && end[*i] >= 0.0).collect();
    let heard = SR * (rises.len() - 1) as f64 / (rises[rises.len() - 1] - rises[0]) as f64;
    assert!(cents(heard, 43.654).abs() < 25.0, "F: {heard:.2} Hz, on its last cents down");
}

#[test]
fn the_highs_of_noise_fall_away_smoothly() {
    for name in ["Noise Riser", "Long Fall", "Crash Wash"] {
        let p = sweep_engine::presets::factory().iter().find(|p| p.patch.name == name).unwrap();
        let patch = p.patch.clone().pick("length", "8 beats");
        let sound = mid(&play(&patch, 60, 150.0, 3.2));
        let full = if p.patch.group == "Risers" { ms(2700.0)..ms(3190.0) } else { ms(10.0)..ms(400.0) };
        let x = &sound[full];
        // Per hertz, so that white noise is level.
        let at = |from: f64, to: f64| 10.0 * (band(x, from, to) / (to - from)).log10();
        let (a, b, c) = (at(2000.0, 4000.0), at(4000.0, 8000.0), at(12_000.0, 18_000.0));
        println!("{name}: 4 to 8 k {:.1} dB, 12 to 18 k {:.1} dB against 2 to 4 k", b - a, c - a);
        assert!(b < a && c < b - 2.0, "{name}");
    }
}
