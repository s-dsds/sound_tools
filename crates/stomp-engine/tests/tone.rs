//! What the sounds are made of: their pitch, their bands, and nothing that is not of the note.

mod common;
use common::*;
use stomp_engine::params::{self, SCREAM_GAIN};
use stomp_engine::presets::factory;
use stomp_engine::Engine;

#[test]
fn the_tail_is_in_tune_as_soon_as_the_falls_are_over() {
    // The scream turns the phase of what it passes while it moves, so with it the pitch breathes a little.
    for (scream, limit) in [(0.0, 3.0), (1.0, 5.0)] {
        let mut worst = 0.0f64;
        for name in ["Hardstyle Anthem", "Raw Bite", "Frenchcore Bounce"] {
            let patch = held(&sound(name));
            let gain = scream * patch.values[SCREAM_GAIN];
            for key in [F2, G2, AS2, G3] {
                let x = mid(&hit(&patch.clone().with("scream_gain", gain), key, 700.0, 700.0));
                for from in [90.0, 200.0, 400.0] {
                    let f0 = hz(f64::from(key));
                    let out = cents(pitch(&x, f0, from, from + 100.0 + 3000.0 / f0), f0);
                    worst = worst.max(out.abs());
                    assert!(out.abs() < limit, "{name}, key {key}, from {from} ms, scream {gain} dB: {out:.2} cents");
                }
            }
        }
        println!("at most {worst:.2} cents out of tune, scream times {scream}");
    }
}

/// With the scream the pitch seems up to 5 cents off. The wave is in tune: a bell turns the phase of what lies
/// under it by some angle, another one for each place it stands at, and going from one to the next looks like a pitch.
#[test]
fn what_pulls_the_pitch_is_the_bell_on_its_way_and_nothing_else() {
    for name in ["Hardstyle Anthem", "Raw Bite", "Frenchcore Bounce"] {
        let patch = held(&sound(name));
        let [from, to, time] = [params::SCREAM_FROM, params::SCREAM_TO, params::SCREAM_TIME].map(|i| f64::from(patch.values[i]));
        for key in [F2, G2, AS2] {
            let f0 = hz(f64::from(key));
            let half = 0.5 * turns(f0) as f64;
            let (one, two) = (ms(130.0), ms(230.0));
            let turned = |x: &[f64]| phase(x, f0, two) - phase(x, f0, one);
            // The bell stands where the moving one is in the middle of the window.
            let still = |at: usize| {
                let seconds = (at as f64 + half - Engine::LATENCY as f64) / SR;
                let hz = stomp_engine::shape::scream(seconds, from, to, time / 1000.0) as f32;
                let x = mid(&hit(&patch.clone().with("scream_from", hz).with("scream_to", hz), key, 400.0, 400.0));
                phase(&x, f0, at)
            };
            let as_cents = |angle: f64| {
                let angle = angle - std::f64::consts::TAU * (angle / std::f64::consts::TAU).round();
                cents(f0 + angle / std::f64::consts::TAU / 0.1, f0)
            };
            let moving = as_cents(turned(&mid(&hit(&patch, key, 400.0, 400.0))));
            let told = as_cents(still(two) - still(one));
            let alone = as_cents(turned(&mid(&hit(&patch.clone().with("tail_level", 0.0), key, 400.0, 400.0))));
            println!("{name}, key {key}: {moving:.2} cents, {told:.2} from where the bell stands, sub alone {alone:.2}");
            assert!((moving - told).abs() < 0.6, "{name}, key {key}: {moving:.2} cents, not {told:.2}");
            assert!(alone.abs() < 0.5, "{name}, key {key}: the note itself is {alone:.2} cents off");
        }
    }
}

#[test]
fn nothing_sounds_that_is_not_of_the_note() {
    let mut wrong = Vec::new();
    for p in factory() {
        let mut said = format!("{:<20}", p.patch.name);
        for (key, limit) in [(G3, -85.0), (G5, -85.0), (C7, -80.0)] {
            let x = mid(&hit(&still(&p.patch), key, 1900.0, 1900.0));
            let foreign = not_of(&x[ms(500.0)..], hz(f64::from(key)));
            said += &format!(" {foreign:>7.1}");
            if foreign > limit {
                wrong.push(format!("{} at key {key}: {foreign:.1} dB", p.patch.name));
            }
        }
        println!("{said}");
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn under_the_tail_there_is_nothing_but_the_note_itself() {
    for p in factory() {
        let x = mid(&hit(&still(&p.patch), G2, 1500.0, 1500.0));
        let own = hz(f64::from(G2));
        let (mut of, mut not) = (0.0, 0.0);
        for (i, power) in spectrum(&x[ms(100.0)..], 1 << 16).iter().enumerate() {
            let at = i as f64 * SR / 65_536.0;
            if (10.0..90.0).contains(&at) {
                *(if (at - own).abs() < 6.0 { &mut of } else { &mut not }) += power;
            }
        }
        let foreign = 10.0 * f64::log10(not / of);
        println!("{:<20} {foreign:.1}", p.patch.name);
        assert!(foreign < -45.0, "{}: {foreign:.1} dB", p.patch.name);
    }
}

#[test]
fn width_leaves_the_bottom_and_the_mono_sum_alone() {
    for p in factory() {
        let narrow = hit(&p.patch.clone().with("width", 0.0), G2, 350.0, 500.0);
        let wide = hit(&p.patch.clone().with("width", 1.0), G2, 350.0, 500.0);
        assert_eq!(narrow[0], narrow[1], "{}", p.patch.name);
        let (a, b, s) = (mid(&narrow), mid(&wide), side(&wide));
        // Wider is softer altogether, by one factor.
        let changed = a.iter().zip(&b).map(|(a, b)| (a - 1.8 * b).abs()).fold(0.0, f64::max);
        assert!(changed < 1e-6, "{}: the sum changes by {changed}", p.patch.name);
        let low = |x: &[f64]| spectrum(x, 16_384)[7..31].iter().sum::<f64>();
        let under = 10.0 * (low(&s) / low(&b)).max(1e-12).log10();
        println!("{:<20} side under 90 Hz {under:.1} dB, all of it {:.1} dB", p.patch.name, db(rms(&s) / rms(&b)));
        assert!(under < -55.0, "{}: {under:.1} dB", p.patch.name);
    }
}

/// As the prototype measured, but for what it lacked: 60 to 120 Hz in all three, and air in the first.
/// 40-60, 60-120, 120-300, 300-800, 800-2 k, 2-5 k, 5-8 k, 8-12 k, 12-16 k.
const BANDS: [(&str, [f64; 9]); 3] = [
    ("Hardstyle Anthem", [-2.7, -15.0, -7.0, -8.0, -9.0, -19.0, -25.0, -31.0, -36.0]),
    ("Raw Bite", [-3.8, -15.0, -9.0, -14.0, -5.0, -12.0, -19.0, -23.0, -28.0]),
    ("Frenchcore Bounce", [-3.2, -15.0, -10.0, -14.0, -11.0, -6.0, -18.0, -19.0, -25.0]),
];

#[test]
fn the_three_main_kicks_have_the_balance_they_were_designed_with() {
    let mut wrong = Vec::new();
    for (name, wanted) in BANDS {
        let is = bands(&mid(&hit(&held(&sound(name)), G2, 360.0, 700.0)));
        println!("{name:<20} {}", is.map(|b| format!("{b:>6.1}")).join(" "));
        for (i, (is, wanted)) in is.iter().zip(wanted).enumerate() {
            if (is - wanted).abs() > 3.0 {
                wrong.push(format!("{name}, {} Hz and up: {is:.1} dB, not {wanted}", EDGES[i]));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The mean of `x` through a window that lets none of its partials leak in, in hundredths of full scale.
fn offset(x: &[f64]) -> f64 {
    let (mut sum, mut weight) = (0.0, 0.0);
    for (i, x) in x.iter().enumerate().map(|(i, v)| (std::f64::consts::TAU * i as f64 / x.len() as f64, v)) {
        let w = 0.35875 - 0.48829 * i.cos() + 0.14128 * (2.0 * i).cos() - 0.01168 * (3.0 * i).cos();
        (sum, weight) = (sum + w * x, weight + w);
    }
    100.0 * sum / weight
}

#[test]
fn every_tail_swings_around_its_middle() {
    let mut wrong = Vec::new();
    for p in factory() {
        let mut said = format!("{:<20}", p.patch.name);
        // Half a turn that a chop cuts off has a mean of its own, and so has a wave that gets longer.
        let patch = held(&p.patch).with("chop_depth", 0.0).with("bend", 0.0);
        for key in [F2, G2, AS2, G3, G5] {
            let x = mid(&hit(&patch, key, 900.0, 900.0));
            // As soon as the punch is over, with the scream still on its way, and after it. In the long one it
            // passes a partial of the note and moves the offset faster than two turns of a low note can tell.
            let off = [(160.0, 500.0), (240.0, 580.0), (500.0, 900.0)].map(|(from, to)| offset(&x[ms(from)..ms(to)]));
            said += &format!("  {:>6.3} {:>6.3} {:>6.3}", off[0], off[1], off[2]);
            let moving = if p.patch.name == "Hardstyle Long" { 0.1 } else { 0.02 };
            if off[0].abs() > 0.1 || off[1].abs() > moving || off[2].abs() > 0.02 {
                wrong.push(format!("{} at key {key}: {off:.3?} %", p.patch.name));
            }
        }
        println!("{said}");
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
