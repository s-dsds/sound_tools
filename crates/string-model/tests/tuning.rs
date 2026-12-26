//! Pitch, partials and decays, measured from what comes out.

use string_model::analysis::*;
use string_model::*;

/// Every kind of string of every instrument: name, string, support, highest stop.
fn all() -> Vec<(String, StringSpec, Support, f64)> {
    let mut v = vec![];
    for kind in 0..3 {
        for s in 0..4 {
            v.push((format!("upright {kind}/{s}"), StringSpec::for_upright(kind, s), Support::UPRIGHT, 26.0));
        }
        for s in 0..6 {
            v.push((format!("guitar {kind}/{s}"), StringSpec::for_guitar(kind, s), Support::SOLID_GUITAR, 21.0));
        }
    }
    for kind in 0..4 {
        for s in 0..4 {
            v.push((format!("bass {kind}/{s}"), StringSpec::for_bass(kind, s), Support::SOLID_BASS, 20.0));
        }
    }
    v
}

fn play(spec: &StringSpec, support: &Support, rate: f64, stop: f64, pluck: &Pluck, seconds: f64) -> (Vec<f32>, Vec<f32>) {
    let mut rig = Rig::new(&[*spec], support, rate);
    rig.string(0).set(&StringSettings { growl: 0.0, noise: 0.0, ..Default::default() });
    rig.string(0).stop(stop);
    rig.string(0).pluck(pluck);
    let n = (seconds * rate) as usize;
    let (mut a, mut b) = (vec![0.0; n], vec![0.0; n]);
    rig.process(&mut a, &mut b);
    (a, b)
}

const SOFT: Pluck = Pluck { place: 0.12, strength: 0.05, angle: 0.3, tip: Tip::FINGERTIP, ring_on: 0.0 };

#[test]
fn every_note_of_every_string_is_in_tune_at_every_rate() {
    let mut worst = (0.0f64, String::new());
    for (i, (name, spec, support, top)) in all().iter().enumerate() {
        for rate in [44_100.0, 48_000.0, 96_000.0] {
            // All stops of one instrument between them, not each one at each rate.
            for k in 0..4 {
                let stop = ((k * 7 + i * 3 + rate as usize / 7000) % (*top as usize + 1)) as f64;
                let hz = spec.open_hz * 2f64.powf(stop / 12.0);
                // The pickup hears the string alone, without the wood ringing with it.
                let (x, _) = play(spec, support, rate, stop, &SOFT, 1.12);
                let start = (0.12 * rate) as usize;
                let len = ((0.5 * hz).round() / hz * rate) as usize;
                let off = cents(frequency(&x, rate, hz, start, len), hz);
                if off.abs() > worst.0.abs() {
                    worst = (off, format!("{name} stop {stop} at {rate}"));
                }
                assert!(off.abs() < 1.5, "{name} stop {stop} at {rate}: {off:+.2} cents");
            }
        }
    }
    println!("worst: {:+.2} cents, {}", worst.0, worst.1);
}

#[test]
fn a_string_rings_as_long_as_it_is_told_and_its_highs_shorter() {
    // On a bridge that takes nothing: one mode, and that far below the string.
    for (rate, seconds, open) in [(44_100.0, 2.0, 41.2), (48_000.0, 6.0, 98.0), (96_000.0, 3.0, 246.9)] {
        let mut spec = StringSpec::for_bass(1, 0);
        spec.open_hz = open;
        spec.sustain = seconds;
        spec.highs = 1200.0;
        for angle in [0.0, 1.57] {
            // Very light, so that the bridge hardly feels it, and pulled as much more gently.
            spec.mass = 1e-4;
            spec.pull = 0.15 * spec.mass * (open * spec.length).powi(2);
            let (x, _) = play(&spec, &Support::SOLID_BASS, rate, 0.0, &Pluck { angle, tip: Tip { roll: 0.0, ..SOFT.tip }, ..SOFT }, 2.0);
            // As heard from 0.1 s on.
            let own = seconds * spec.sides[usize::from(angle < 1.0)];
            for n in [1.0, 4.0, 10.0] {
                let hz = open * n * ((1.0 + spec.stiffness * n * n) / (1.0 + spec.stiffness)).sqrt();
                // What friction takes is part of `sustain` for the lowest partials, and grows evenly from the fourth.
                let share: f64 = hz / (12.0 * open).max(700.0);
                let rubs = hz * spec.friction / 2.2 * 2.0 * share / (1.0 + share * share);
                let want = 1.0 / (1.0 / own + (hz / spec.highs).powi(2) + rubs);
                let got = t60(&x, rate, hz, 0.1, 0.1 + want.min(1.4), 6.0 / open);
                println!("asked {open} Hz, angle {angle}, partial {n}: {got:.2} s, asked for {want:.2}");
                assert!((got / want - 1.0).abs() < 0.15, "{open} Hz, angle {angle}, partial {n}: {got:.2} s, not {want:.2}");
            }
        }
    }
}

#[test]
fn partials_are_stretched_as_stiffness_says() {
    for spec in [StringSpec::for_bass(1, 0), StringSpec::for_guitar(0, 0), StringSpec::for_upright(0, 0)] {
        // The thick strings of a double bass are off by more, higher up.
        let (support, most) = if spec.length > 1.0 { (Support::UPRIGHT, 12.0) } else { (Support::SOLID_BASS, 4.0) };
        let hz = spec.open_hz;
        let (x, _) = play(&spec, &support, 48_000.0, 0.0, &Pluck { place: 0.07, ..SOFT }, 1.2);
        for n in 2..=12 {
            let n = f64::from(n);
            let want = hz * n * ((1.0 + spec.stiffness * n * n) / (1.0 + spec.stiffness)).sqrt();
            let off = cents(frequency(&x, 48_000.0, want, 2400, (0.25 * hz).round() as usize * (48_000.0 / hz) as usize), want);
            println!("{hz} Hz partial {n}: {off:+.1} cents");
            assert!(off.abs() < most, "{hz} Hz, partial {n}: {off:+.1} cents");
        }
    }
}

#[test]
fn a_partial_with_a_node_under_the_finger_is_missing() {
    let spec = StringSpec::for_bass(1, 1);
    for (part, n) in [(4.0, 4.0), (5.0, 5.0)] {
        let pluck = Pluck { place: spec.length / part, tip: Tip::PICK, ..SOFT };
        let (_, x) = play(&spec, &Support::SOLID_BASS, 48_000.0, 0.0, &pluck, 0.5);
        let level = |k: f64| {
            let hz = spec.open_hz * k * (1.0 + spec.stiffness * k * k).sqrt();
            to_db(tone(&x, 48_000.0, hz, 1200, 12_000).0)
        };
        let (here, beside) = (level(n), 0.5 * (level(n - 1.0) + level(n + 1.0)));
        println!("plucked at 1/{part}: partial {n} {:.1} dB under its neighbours", beside - here);
        assert!(beside - here > 20.0, "partial {n}: {here:.1} dB, neighbours {beside:.1}");
    }
}

#[test]
fn a_hard_pluck_starts_sharp_and_settles() {
    let spec = StringSpec::for_upright(0, 0);
    let (x, _) = play(&spec, &Support::UPRIGHT, 48_000.0, 0.0, &Pluck { strength: 1.0, place: 0.21, ..SOFT }, 4.0);
    let hz = spec.open_hz;
    let len = (8.0 / hz * 48_000.0) as usize;
    let at = |t: f64| cents(frequency(&x, 48_000.0, hz, (t * 48_000.0) as usize, len), hz);
    let (early, late) = (at(0.05), at(3.0));
    println!("{early:+.1} cents at 50 ms, {late:+.1} at 3 s");
    assert!((8.0..30.0).contains(&early) && late.abs() < 2.5, "{early} {late}");
}
