//! What makes the played drums sound like something that was hit, measured.

use drum_synth::analysis::*;
use drum_synth::*;

const SR: f64 = 48_000.0;

fn sound(name: &str) -> Sound {
    factory_sounds().into_iter().find(|(n, _)| *n == name).unwrap_or_else(|| panic!("no factory sound {name}")).1
}

fn played() -> impl Iterator<Item = (&'static str, Sound)> {
    factory_sounds().into_iter().filter(|(_, s)| s.model.family() == Family::Played)
}

fn play(sound: &Sound, velocity: f32, seconds: f64) -> Vec<f32> {
    render(sound, Hit { velocity, ..Hit::default() }, SR, seconds).0
}

fn energy(x: &[f32], low: f64, high: f64) -> f32 {
    band(x, SR, low, high).iter().map(|v| v * v).sum()
}

/// Energy between two frequencies against the whole, dB, in the first half second.
fn part(x: &[f32], low: f64, high: f64) -> f32 {
    let x = &x[..x.len().min((0.5 * SR) as usize)];
    10.0 * (energy(x, low, high) / energy(x, 30.0, 16_000.0)).log10()
}

#[test]
fn a_kick_is_weight_with_a_body_and_a_beater_and_no_sine() {
    for (name, s) in played().filter(|(_, s)| s.model == Model::PlayedKick) {
        let x = play(&s, 1.0, 1.0);
        let [weight, body, attack] = [(30.0, 120.0), (250.0, 1000.0), (1000.0, 8000.0)].map(|(a, b)| part(&x, a, b));
        assert!(weight > -4.0, "{name}: {weight:.1} dB under 120 Hz");
        assert!((-20.0..-10.0).contains(&body), "{name}: body {body:.1} dB");
        assert!((-20.0..-8.0).contains(&attack), "{name}: beater {attack:.1} dB");
    }
}

#[test]
fn a_tom_has_more_to_it_than_its_note() {
    for name in ["Dead tom", "Dead floor tom", "Dead high tom", "Open tom", "Open floor tom"] {
        let x = play(&sound(name), 1.0, 1.0);
        let (body, middle, stick) = (part(&x, 250.0, 500.0), part(&x, 500.0, 2000.0), part(&x, 2000.0, 5000.0));
        assert!((-17.0..-7.0).contains(&body), "{name}: {body:.1} dB at 250 to 500 Hz");
        assert!((-20.0..-11.0).contains(&middle), "{name}: {middle:.1} dB at 500 to 2000 Hz");
        assert!((-28.0..-12.0).contains(&stick), "{name}: {stick:.1} dB at 2 to 5 kHz");
        // And that does not all go with the stick.
        let later = &x[(0.05 * SR) as usize..(0.2 * SR) as usize];
        let note = energy(later, 50.0, 200.0);
        let rest = 10.0 * (energy(later, 200.0, 1000.0) / note).log10();
        assert!(rest > -18.0, "{name}: only the note is left after 50 ms ({rest:.1} dB)");
    }
}

#[test]
fn the_harder_the_hit_the_sharper_the_head_and_it_falls_back() {
    for name in ["Dead tom", "Open floor tom"] {
        let s = sound(name).with("bend", 0.8).with("mic", 0.0);
        let note = fundamental(&play(&s, 0.05, 1.0), SR, 50.0, 200.0).unwrap();
        let at = |velocity: f32, seconds: f64| pitch_at(&play(&s, velocity, 1.0), SR, note, seconds).unwrap();
        // The two heads beat with one another, so later it takes several looks.
        let settled = |velocity: f32| (0..6).map(|i| at(velocity, 0.2 + 0.03 * f64::from(i))).sum::<f64>() / 6.0;
        let (soft, hard, late) = (at(0.1, 0.03), at(1.0, 0.03), settled(1.0));
        assert!(hard > 1.02 * soft, "{name}: {soft:.1} Hz softly, {hard:.1} Hz hard");
        assert!((late / settled(0.1) - 1.0).abs() < 0.03, "{name}: {soft:.1} Hz softly, {hard:.1} Hz hard, later {late:.1} Hz");
    }
}

#[test]
fn without_wires_a_snare_does_not_hiss_and_ghosts_speak_through_them() {
    for name in ["Seventies snare", "Break snare"] {
        let s = sound(name);
        let hiss = |s: &Sound, velocity: f32| {
            let x = play(s, velocity, 0.5);
            let after = &x[(0.03 * SR) as usize..(0.1 * SR) as usize];
            10.0 * (energy(after, 2500.0, 16_000.0) / energy(after, 100.0, 16_000.0)).log10()
        };
        let (with, without) = (hiss(&s, 1.0), hiss(&s.with("wires", 0.0), 1.0));
        assert!(with > -14.0 && with > without + 5.0, "{name}: {with:.1} dB with wires, {without:.1} without");
        let ghost = hiss(&s, 0.25);
        assert!(ghost > -14.0, "{name}: a ghost note has {ghost:.1} dB of wires");
    }
}

#[test]
fn a_crash_opens_up_after_the_blow_when_it_is_hit_hard_enough() {
    let s = sound("Crash");
    let high = |velocity: f32| {
        let x = play(&s, velocity, 1.0);
        let at = |from: f64, to: f64| energy(&x[(from * SR) as usize..(to * SR) as usize], 9000.0, 16_000.0) / (to - from) as f32;
        10.0 * (at(0.05, 0.12) / at(0.0, 0.01)).log10()
    };
    let (hard, soft) = (high(1.0), high(0.3));
    assert!(hard > 3.0 && hard > soft + 3.0, "above 9 kHz it grows by {hard:.1} dB hard, {soft:.1} dB softly");
}

#[test]
fn a_ride_pings_over_a_low_wash_and_the_bell_rings_out() {
    let peak_over_mean = |name: &str| {
        let x = play(&sound(name), 0.8, 1.0);
        let level = |a: f64, b: f64| energy(&x[(a * SR) as usize..(b * SR) as usize], 300.0, 16_000.0) / (b - a) as f32;
        10.0 * (level(0.0, 0.01) / level(0.2, 0.5)).log10()
    };
    for name in ["Ride", "Dark ride", "Ride bell"] {
        let ping = peak_over_mean(name);
        assert!((6.0..25.0).contains(&ping), "{name}: the stick stands {ping:.1} dB over the wash");
    }
}

#[test]
fn the_foot_closes_the_hats_with_a_chick_and_opens_them_with_a_splash() {
    let length = |name: &str| time_to_drop(&play(&sound(name), 0.8, 4.0), SR, 40.0).unwrap();
    let (tight, half, open, chick, splash) = (length("Tight hat"), length("Half-open hat"), length("Open hat"), length("Foot hat"), length("Foot splash"));
    assert!(tight < 0.12 && chick < 0.15, "tight {tight:.2} s, foot {chick:.2} s");
    assert!(half > 0.3 && open > 0.6 && splash > 0.4, "half {half:.2} s, open {open:.2} s, splash {splash:.2} s");
}

#[test]
fn a_side_stick_is_wood_with_a_click() {
    let x = play(&sound("Side stick"), 1.0, 0.5);
    let (wood, click) = (part(&x, 400.0, 2500.0), part(&x, 2500.0, 8000.0));
    assert!(wood > -4.0 && (-14.0..-3.0).contains(&click), "wood {wood:.1} dB, click {click:.1} dB");
    assert!(time_to_drop(&x, SR, 40.0).unwrap() < 0.12);
}

#[test]
fn two_hits_are_never_the_same_but_always_the_same_drum() {
    for (name, s) in played() {
        let hit = |seed| render(&s, Hit { velocity: 0.7, vary: 0.4, seed, tune: 0.0 }, SR, 1.0).0;
        let (a, b) = (hit(1), hit(2));
        let n = a.len().min(b.len());
        let apart: f32 = a[..n].iter().zip(&b[..n]).map(|(a, b)| (a - b).powi(2)).sum::<f32>() / a.iter().map(|v| v * v).sum::<f32>();
        assert!(apart > 1e-4, "{name}: the same twice ({apart:e})");
        let gap = (loudness(&a, SR) - loudness(&b, SR)).abs();
        assert!(gap < 3.0, "{name}: {gap:.1} dB apart");
    }
}

#[test]
fn soft_hits_do_not_vanish() {
    for (name, s) in played() {
        let (soft, hard) = (loudness(&play(&s, 0.15, 1.0), SR), loudness(&play(&s, 1.0, 1.0), SR));
        assert!((6.0..28.0).contains(&(hard - soft)), "{name}: {soft:.1} against {hard:.1} LUFS");
    }
}

/// Also at rates no host runs at, where the shortest touches last less than a frame.
#[test]
fn every_played_sound_comes_to_rest_at_any_rate() {
    for rate in [22_050.0, 32_000.0, 44_100.0, 192_000.0] {
        for (name, s) in played() {
            let x = render(&s, Hit::default(), rate, 12.0).0;
            assert!(x.len() < (11.0 * rate) as usize, "{name} does not end at {rate} Hz");
            assert!(x.iter().all(|v| v.is_finite()));
            // The stretch of a cymbal must not feed itself.
            let half = &x[x.len() / 2..];
            assert!(to_db(peak(half)) < to_db(peak(&x)) - 6.0, "{name} does not fade at {rate} Hz");
        }
    }
}

#[test]
fn a_played_voice_is_stereo_only_as_far_as_the_pair_above_is_turned_up() {
    let s = sound("Break snare");
    let (l, r) = render(&s.with("mic", 0.0), Hit::default(), SR, 0.3);
    assert!(l == r, "the close microphone is one");
    let (l, r) = render(&s.with("mic", 1.0), Hit::default(), SR, 0.3);
    assert!(l != r, "the pair is two");
}

/// A pool hands a voice whatever is played next: what it rang with before must not be heard in it.
#[test]
fn a_voice_that_played_something_else_sounds_like_a_new_one() {
    let on = |voice: &mut Voice, name: &str, seconds: f64| {
        voice.start(&sound(name), Hit { velocity: 1.0, ..Hit::default() });
        let (mut l, mut r) = ([0.0f32; 256], [0.0f32; 256]);
        let mut out = Vec::new();
        while voice.active() && out.len() < 2 * (seconds * SR) as usize {
            voice.render(&mut l, &mut r);
            out.extend(l.iter().zip(&r).flat_map(|(l, r)| [*l, *r]));
        }
        out
    };
    let pairs = [("Open hat", "Dry hat"), ("Crash", "Seventies snare"), ("Crash", "Open tom"), ("Ride", "Dead floor tom"), ("Seventies kick", "Seventies snare")];
    for (before, then) in pairs {
        let new = on(&mut Voice::new(SR), then, 1.0);
        // Once after the first has rung out, once while it still rings: a voice that is taken away.
        for rung in [true, false] {
            let mut voice = Voice::new(SR);
            on(&mut voice, before, if rung { 30.0 } else { 0.05 });
            assert_eq!(voice.active(), !rung, "{before}");
            let again = on(&mut voice, then, 1.0);
            let same = again.len() == new.len() && again.iter().zip(&new).all(|(a, b)| a == b);
            assert!(same, "{then} after {before} ({}) is not the {then} of a new voice", if rung { "rung out" } else { "cut off" });
        }
    }
}
