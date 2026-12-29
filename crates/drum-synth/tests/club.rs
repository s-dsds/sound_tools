//! The club drums against what they were designed to measure.

#[path = "club/measure.rs"]
mod measure;

use drum_synth::analysis::*;
use drum_synth::*;
use measure::*;

fn club() -> impl Iterator<Item = (&'static str, Sound)> {
    factory_sounds().into_iter().filter(|(_, s)| s.model.family() == Family::Club)
}

fn varied(seed: u32) -> Hit {
    Hit { vary: 0.15, seed, ..Hit::default() }
}

/// Bands of the first `seconds` of the left side, each within 3 dB of what was asked for.
fn check(name: &str, seconds: f64, wanted: &[(f64, f64, f64)]) {
    let p = powers(&hear(&sound(name), Hit::default(), 6.0).left, seconds);
    for &(low, high, want) in wanted {
        let is = share(&p, low, high);
        println!("{name}: {low} to {high} Hz {is:.1} dB, wanted {want}");
        assert!((is - want).abs() <= 3.0, "{name}: {low} to {high} Hz at {is:.1} dB, not {want}");
    }
}

/// The same for what must stay out of a sound.
fn check_absent(name: &str, low: f64, high: f64, most: f64) {
    let is = share(&powers(&hear(&sound(name), Hit::default(), 6.0).left, 6.0), low, high);
    println!("{name}: {low} to {high} Hz {is:.1} dB, at most {most}");
    assert!(is <= most, "{name}: {low} to {high} Hz at {is:.1} dB");
}

/// Side against middle over 2 kHz.
fn width(name: &str) -> f64 {
    let h = hear(&sound(name), Hit::default(), 6.0);
    ratio(within(&powers(&h.side, 6.0), 2000.0, 24e3), within(&powers(&h.middle, 6.0), 2000.0, 24e3))
}

#[test]
fn the_kick_has_its_weight_its_chest_and_its_click_where_they_belong() {
    check("Club kick", 0.6, &[(40.0, 90.0, -3.0), (90.0, 200.0, -5.0), (300.0, 800.0, -18.0), (2000.0, 5000.0, -20.0)]);
    for (name, seconds) in [("Club kick", 0.170), ("Half-time kick", 0.260)] {
        let falls = time_to_drop(&hear(&sound(name), Hit::default(), 3.0).left, RATE, 20.0).unwrap();
        println!("{name}: 20 dB down after {:.0} ms", falls * 1e3);
        assert!((falls - seconds).abs() < 0.025, "{name} is 20 dB down after {falls:.3} s");
    }
}

#[test]
fn the_kick_lands_on_its_note_within_60_ms_and_stays() {
    for tune in [0.0f32, -2.0, 7.0] {
        let s = sound("Club kick").with("tune", tune);
        let x = hear(&s, Hit::default(), 1.0).left;
        let note = 48.99943 * 2f64.powf(f64::from(tune) / 12.0);
        // From one rise through nothing to the next: a filter would still hear the fall.
        let from = (0.060 * RATE) as usize;
        let rises: Vec<f64> = (from..(0.16 * RATE) as usize)
            .filter(|&i| x[i] <= 0.0 && x[i + 1] > 0.0)
            .map(|i| i as f64 - f64::from(x[i] / (x[i + 1] - x[i])))
            .collect();
        assert!(rises.len() > 3);
        for pair in rises.windows(2) {
            let cents = 1200.0 * (RATE / (pair[1] - pair[0]) / note).log2();
            println!("{note:.2} Hz from {:.0} ms on: {cents:+.1} cents", pair[0] / RATE * 1e3);
            assert!(cents.abs() < 5.0, "{note:.1} Hz is off by {cents:.1} cents");
        }
    }
}

#[test]
fn the_snares_have_body_brightness_and_width_but_no_mud() {
    let wanted = [
        (120.0, 250.0, -4.0),
        (300.0, 1000.0, -18.0),
        (2000.0, 5000.0, -9.0),
        (5000.0, 8000.0, -7.0),
        (8000.0, 12_000.0, -9.0),
        (12_000.0, 16_000.0, -14.0),
    ];
    check("Neuro snare", 0.25, &wanted);
    check("Half-time snare", 0.25, &wanted);
    for name in ["Neuro snare", "Tight neuro snare", "Half-time snare", "Hard snare"] {
        let wide = width(name);
        assert!((-12.0..=-7.0).contains(&wide), "{name}: side at {wide:.1} dB");
    }
    let x = hear(&sound("Neuro snare"), Hit::default(), 1.0).left;
    let crest = to_db(peak(&x[..4800]) / rms(&x[..4800]));
    println!("Neuro snare: peak over the mean of 100 ms {crest:.1} dB, side {:.1} dB", width("Neuro snare"));
    assert!((6.5..9.5).contains(&crest), "{crest:.1} dB");
    // The noise stays for its hold: the same at 10 ms as at 40.
    let high = band(&x, RATE, 5000.0, f64::INFINITY);
    let at = |ms: usize| to_db(rms(&high[ms * 48..(ms + 8) * 48]));
    assert!((at(12) - at(36)).abs() < 1.5 && at(36) - at(110) > 8.0, "{} {} {}", at(12), at(36), at(110));
}

#[test]
fn hats_and_rides_have_nothing_under_them_and_no_line_sticks_out() {
    for name in ["Club closed hat", "Club tight hat", "Club open hat", "Club shaker"] {
        check_absent(name, 0.0, 2000.0, -35.0);
        // What the old closed hat had as loud as the rest of it.
        check_absent(name, 300.0, 500.0, -45.0);
        let wide = width(name);
        assert!((-10.0..=-6.0).contains(&wide), "{name}: side at {wide:.1} dB");
    }
    for name in ["Club ride", "Club long ride", "Club crash"] {
        check_absent(name, 0.0, 1500.0, -35.0);
        check_absent(name, 3000.0, 5000.0, -8.0);
    }
    // A ride may ring a little; a hat is a hiss.
    for (name, line) in [("Club closed hat", -14.0), ("Club open hat", -14.0), ("Club ride", -11.0), ("Club crash", -11.0)] {
        // The mean of some hits: in one, noise so short has peaks of its own.
        let mut p = powers(&vec![0.0; 48_000], 1.0);
        for seed in 1..=12 {
            let mut x = hear(&sound(name), Hit { vary: 0.001, seed, ..Hit::default() }, 1.0).left;
            x.resize(48_000, 0.0);
            p.iter_mut().zip(powers(&x, 1.0)).for_each(|(p, q)| p.1 += q.1);
        }
        let bin = p[1].0;
        let wide = (40.0 / bin) as usize;
        let all: f64 = p.iter().map(|p| p.1).sum();
        let most = p.windows(wide).step_by(8).map(|w| w.iter().map(|p| p.1).sum::<f64>()).fold(0.0, f64::max);
        println!("{name}: the strongest 40 Hz at {:.1} dB", ratio(most, all));
        assert!(ratio(most, all) < line, "{name}: {:.1} dB", ratio(most, all));
    }
}

#[test]
fn drums_begin_at_once() {
    // From a tenth to six tenths of the peak of the first 12 ms, and where the hit begins.
    let rise = |name: &str| {
        let x = hear(&sound(name), Hit::default(), 0.012).left;
        let top = peak(&x);
        let at = |part: f32| x.iter().position(|v| v.abs() >= part * top).unwrap() as f64 / RATE * 1e3;
        (at(0.1), at(0.6) - at(0.1))
    };
    for (name, most) in [("Club kick", 1.0), ("Neuro snare", 1.0), ("Hard snare", 1.0), ("Club closed hat", 1.0), ("Club ride", 1.0), ("Club clap", 1.0)] {
        let (begin, time) = rise(name);
        println!("{name}: begins at {begin:.2} ms, up in {time:.2} ms");
        assert!(begin < 0.3 && time < most, "{name}: begins at {begin:.2} ms, up in {time:.2} ms");
    }
    let (_, shake) = rise("Club shaker");
    assert!(shake > 0.7, "a shaker comes softly: {shake:.2} ms");
}

#[test]
fn a_kick_is_always_the_same_and_the_others_differ_a_little_once_they_may() {
    for (name, s) in club() {
        let hits: Vec<Heard> = (1..9).map(|seed| hear(&s, varied(seed), 3.0)).collect();
        if s.model.is_exact() {
            let plain = hear(&s, Hit::default(), 3.0);
            assert!(hits.iter().all(|h| h.left == plain.left && h.right == plain.right), "{name}");
            continue;
        }
        assert!(hits.windows(2).all(|h| h[0].left != h[1].left), "{name} repeats itself");
        let loud: Vec<f64> = hits.iter().map(|h| ratio(within(&powers(&h.middle, 3.0), 0.0, 24e3), 1.0)).collect();
        let (least, most) = loud.iter().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
        println!("{name}: hits within {:.1} dB", most - least);
        assert!((0.2..3.0).contains(&(most - least)), "{name}: hits {loud:.1?}");
    }
}

#[test]
fn the_low_end_is_the_same_on_both_sides() {
    for (name, s) in club() {
        let h = hear(&s, varied(3), 6.0);
        let low = ratio(within(&powers(&h.side, 6.0), 0.0, 150.0), within(&powers(&h.middle, 6.0), 0.0, 24e3));
        let bass = ratio(within(&powers(&h.side, 6.0), 0.0, 300.0), within(&powers(&h.middle, 6.0), 0.0, 24e3));
        println!("{name}: side under 150 Hz {low:.0} dB, under 300 Hz {bass:.0} dB");
        assert!(low < -50.0 && bass < -40.0, "{name}: {low:.1} and {bass:.1} dB");
        assert!(s.model != Model::ClubKick || h.left == h.right, "{name}");
    }
}

#[test]
fn a_driven_body_has_only_its_own_overtones() {
    for rate in [44_100.0, 48_000.0, 96_000.0] {
        for tune in [24.0f32, 36.0, 48.0] {
            let s = Sound::new(Model::ClubKick)
                .with("tune", tune).with("hold", 150.0).with("punch", 0.0).with("knock", 0.0).with("click", 0.0).with("finish", 18.0);
            let x = render(&s, Hit::default(), rate, 0.150).0;
            let x = &x[(0.004 * rate) as usize..(0.148 * rate) as usize];
            let (n, note) = (x.len() as f64, 48.99943 * 2f64.powf(f64::from(tune) / 12.0));
            // A window with nothing beside its middle, some 28 Hz wide on each side of a line.
            let mut data: Vec<(f64, f64)> = x.iter().enumerate().map(|(i, v)| {
                let turn = |k: f64| (std::f64::consts::TAU * k * i as f64 / n).cos();
                (f64::from(*v) * (0.35875 - 0.48829 * turn(1.0) + 0.14128 * turn(2.0) - 0.01168 * turn(3.0)), 0.0)
            }).collect();
            data.resize(1 << 16, (0.0, 0.0));
            fft(&mut data);
            let (mut of, mut not) = (0.0, 0.0);
            for (k, (re, im)) in data[..1 << 15].iter().enumerate() {
                let hz = k as f64 * rate / 65_536.0;
                if (60.0..20_000.0).contains(&hz) {
                    let near = (hz - note * (hz / note).round()).abs() < 32.0;
                    *(if near && hz > 0.5 * note { &mut of } else { &mut not }) += re * re + im * im;
                }
            }
            let db = ratio(not, of);
            println!("{rate} Hz, {note:.0} Hz driven by 18 dB: {db:.1} dB beside the note");
            assert!(db < -80.0, "{rate}, {note:.0} Hz: {db:.1} dB");
        }
    }
}

#[test]
fn no_hit_ends_with_a_step() {
    for (name, s) in club() {
        for (velocity, s) in [(1.0, s), (0.3, s), (1.0, s.with("finish", 18.0))] {
            let h = hear(&s, Hit { velocity, ..Hit::default() }, 20.0);
            for x in [&h.left, &h.right] {
                let end = to_db(peak(&x[x.len() - 32..]));
                assert!(end < -80.0, "{name} at {velocity} ends at {end:.1} dBFS");
            }
        }
    }
}

#[test]
fn nothing_reaches_the_ceiling_of_the_voice() {
    // It bends from -3.1 dBFS on, at the plain rate.
    for (name, s) in club() {
        for seed in 0..6 {
            let h = hear(&s, varied(seed), 1.0);
            let top = to_db(peak(&h.left).max(peak(&h.right)));
            assert!(top < -3.1, "{name} peaks at {top:.1} dBFS");
        }
    }
}

#[test]
fn a_shorter_length_cuts_the_kick_off_softly() {
    let s = sound("Long club kick").with("length", 200.0);
    let x = hear(&s, Hit::default(), 3.0).left;
    assert!(x.len() < (0.215 * RATE) as usize, "{} frames", x.len());
    let click = band(&x[(0.150 * RATE) as usize..], RATE, 1000.0, f64::INFINITY);
    assert!(to_db(peak(&click[200..])) < -60.0, "{:.1}", to_db(peak(&click[200..])));
}

/// Hats, crash and ride, claps and snares where every kit has them, and the kick first.
#[test]
fn the_club_kits_have_their_drums_on_the_usual_pads() {
    use Model::*;
    let kits: Vec<_> = kits().iter().filter(|k| k.sounds[0].1.model.family() == Family::Club).collect();
    assert_eq!(kits.len(), 3);
    for kit in kits {
        for (pad, model) in [(0, ClubKick), (2, ClubSnare), (3, ClubClap), (4, ClubSnare), (6, ClubHat), (8, ClubHat), (10, ClubHat), (13, ClubRide), (15, ClubRide)] {
            assert_eq!(kit.sounds[pad].1.model, model, "{} pad {pad}", kit.name);
        }
        for (i, (name, s)) in kit.sounds.iter().enumerate() {
            assert_eq!(*s, s.sanitized(), "{} {name}", kit.name);
            assert!(kit.sounds[..i].iter().all(|(n, _)| n != name), "{} {name} twice", kit.name);
        }
        assert!(!kit.about.is_empty() && kit.about.chars().count() <= 130, "{}", kit.name);
    }
}
