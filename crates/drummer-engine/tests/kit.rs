//! What makes the kit pass for a played one, measured.

mod common;
use common::*;
use drum_synth::analysis::{loudness, peak};
use drummer_engine::keys::Act;
use drummer_engine::params as p;

const ALL: [&str; 5] = ["Dry Funk", "Tight Ska", "Big Evening", "Open Room", "Soft Sticks"];

fn near(name: &str, out: usize, act: Act, velocity: f32, seconds: f64) -> Vec<f32> {
    play(&kit(name).with("bleed", 0.0).with("buzz", 0.0), seconds, &[(0.0, Do::Hit(act, velocity))]).mono(out)
}

/// The strongest partial between two frequencies, by a fine search.
fn note_of(x: &[f32], low: f64, high: f64) -> f64 {
    let power = |hz: f64| {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (i, v) in x.iter().enumerate() {
            let window = (std::f64::consts::PI * i as f64 / x.len() as f64).sin().powi(2);
            let turn = std::f64::consts::TAU * hz * i as f64 / SR;
            re += window * f64::from(*v) * turn.cos();
            im += window * f64::from(*v) * turn.sin();
        }
        re * re + im * im
    };
    let steps = |low: f64, step: f64, n: usize| (0..n).map(move |i| low + step * i as f64);
    let best = |hz: &mut dyn Iterator<Item = f64>| hz.map(|f| (f, power(f))).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap().0;
    let about = best(&mut steps(low, 1.0, (high - low) as usize));
    best(&mut steps(about - 1.0, 0.05, 41))
}

#[test]
fn two_equal_strokes_on_the_snare_differ_but_by_little_and_the_same_seed_plays_the_same() {
    let hits = [(0.0, Do::Hit(Act::Snare, 0.8)), (1.0, Do::Hit(Act::Snare, 0.8))];
    for name in ALL {
        let mut all = Vec::new();
        for seed in [1.0, 2.0, 3.0, 4.0] {
            let x = play(&kit(name).with("bleed", 0.0).with("seed", seed), 2.0, &hits).mono(2);
            let (a, b) = (span(&x, 0.0, 0.5), span(&x, 1.0, 1.5));
            let apart = octaves(a)[1..].iter().zip(&octaves(b)[1..]).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
            all.push(apart);
            // The lowest note, with the wires off, which are no note.
            let x = play(&kit(name).with("bleed", 0.0).with("wires", 0.0).with("seed", seed), 1.4, &hits).mono(2);
            let [f, g] = [0.05, 1.05].map(|t| note_of(span(&x, t, t + 0.25), 130.0, 320.0));
            assert!((f / g - 1.0).abs() < 0.005, "{name} seed {seed}: {f:.2} then {g:.2} Hz");
        }
        println!("{name}: the band that differs most differs by {all:.1?} dB");
        assert!(all.iter().sum::<f32>() > 4.0 && all.iter().all(|a| (0.5..6.0).contains(a)), "{name}: {all:.1?}");
    }
    let play = |seed: f32| play(&kit("Dry Funk").with("seed", seed), 2.0, &hits).0;
    assert!(play(5.0) == play(5.0));
    assert!(play(5.0) != play(6.0));
}

#[test]
fn a_ride_struck_again_does_not_click_and_does_not_pile_up() {
    let hits: Vec<_> = (0..8).map(|i| (0.3 * f64::from(i), Do::Hit(Act::Ride, 0.8))).collect();
    let x = play(&kit("Open Room"), 2.5, &hits).mono(5);
    let step = |t: f64| span(&x, t, t + 0.02).windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
    let level: Vec<f32> = hits.iter().map(|(t, _)| db(energy(span(&x, t + 0.05, t + 0.3), 300.0, 20_000.0))).collect();
    println!("steps {:.3} then {:.3}, levels {level:.1?}", step(0.0), step(0.3));
    assert!(step(0.3) < 1.5 * step(0.0));
    assert!(level[7] - level[0] < 6.0 && level[7] - level[0] > -1.0);
}

#[test]
fn the_hats_ring_the_longer_the_further_the_foot_is_off() {
    for name in ALL {
        let ring: Vec<f64> = [0.0, 0.2, 0.4, 0.6, 0.8, 1.0]
            .map(|open| {
                let patch = kit(name).with("bleed", 0.0).with("hat_foot", open);
                let one = |seed: f32| t60(&play(&patch.clone().with("seed", seed), 3.0, &[(0.0, Do::Hit(Act::Hat, 0.8))]).mono(3), 5600.0, 11_300.0);
                (one(1.0) + one(2.0)) / 2.0
            })
            .to_vec();
        println!("{name}: {ring:.3?} s");
        assert!((0.035..0.08).contains(&ring[0]), "{name} closed");
        assert!(ring[5] >= 1.0, "{name} open");
        assert!(ring.windows(2).all(|w| w[1] > w[0]), "{name}: {ring:.3?}");
    }
}

#[test]
fn the_foot_closes_open_hats_with_a_chick() {
    for name in ALL {
        let hits = [(0.0, Do::Hit(Act::HatOpen, 0.8)), (0.25, Do::Hit(Act::HatFoot, 0.6))];
        let run = |n: usize| play(&kit(name).with("bleed", 0.0), 1.0, &hits[..n]).mono(3);
        let (open, shut) = (run(1), run(2));
        let level = |x: &[f32], t: f64| db(energy(span(x, t, t + 0.01), 300.0, 20_000.0));
        let fall = level(&shut, 0.24) - level(&shut, 0.37);
        // The chick against the stroke that opened them, and against what of it still rang.
        let clap = near(name, 3, Act::HatFoot, 0.6, 0.2);
        let of = |x: &[f32], t: f64| energy(span(x, t, t + 0.03), 4000.0, 9000.0);
        let (chick, over) = (db(of(&clap, 0.0) / of(&open, 0.0)), db(of(&shut, 0.25) / of(&open, 0.25)));
        println!("{name}: down {fall:.1} dB, the chick {chick:.1} dB under the stroke, {over:.1} dB over what rang");
        assert!(fall > 40.0, "{name}");
        assert!(over > -3.0, "{name}");
    }
}

/// Peak of the main mix, both sides, from `from` seconds on.
fn top(h: &Heard, from: f64) -> f64 {
    h.0[0].iter().flat_map(|x| &x[(from * SR) as usize..]).fold(1e-9f64, |m, v| m.max(f64::from(v.abs()))).log10() * 20.0
}

#[test]
fn a_chick_at_a_usual_speed_lies_a_little_under_an_open_stroke() {
    let mut wrong = vec![];
    for name in ALL {
        let of = |act: Act, velocity: f32| {
            let one = |seed: i32| play(&kit(name).with("bleed", 0.0).with("seed", seed as f32), 0.1, &[(0.0, Do::Hit(act, velocity))]).mono(3);
            db((1..=6).map(|seed| energy(span(&one(seed), 0.0, 0.03), 300.0, 20_000.0)).sum::<f32>() / 6.0)
        };
        let under = of(Act::HatOpen, 0.8) - of(Act::HatFoot, 0.6);
        println!("{name}: {under:.1} dB under");
        if !(6.0..=10.0).contains(&under) {
            wrong.push(format!("{name}: {under:.1}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn a_chick_follows_its_velocity_whatever_the_foot_did_before() {
    let mut wrong = vec![];
    for name in ALL {
        let snare = top(&play(&kit(name), 0.3, &[(0.0, Do::Hit(Act::Snare, 0.9))]), 0.0);
        for before in [None, Some(Act::HatFoot), Some(Act::Hat), Some(Act::HatOpen)] {
            let at = |velocity: f32| {
                // The second one of two, on a pair that is still pressed together from the first.
                let one = |seed: i32| {
                    let first = before.map(|b| (0.0, Do::Hit(b, 0.6)));
                    let hits: Vec<_> = first.into_iter().chain([(0.6, Do::Hit(Act::HatFoot, velocity))]).collect();
                    top(&play(&kit(name).with("seed", seed as f32), 0.7, &hits), 0.6)
                };
                (1..=4).map(one).sum::<f64>() / 4.0
            };
            let all = [0.1, 0.2, 0.35, 0.5, 0.7, 0.9].map(at);
            println!("{name} after {before:?}: {all:.1?}, a backbeat {snare:.1}");
            let falls = all.windows(2).any(|w| w[1] < w[0] - 1.0 || w[1] > w[0] + 12.0);
            if falls || all[5] - all[0] < 12.0 || all[5] > snare - 1.0 {
                wrong.push(format!("{name} after {before:?}: {all:.1?}, a backbeat {snare:.1}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn no_kit_passes_the_ceiling_by_itself() {
    let mut wrong = vec![];
    for name in ALL {
        let acts = [
            Act::Kick, Act::CrossStick, Act::Snare, Act::Flam, Act::RimShot, Act::Buzz, Act::Tom(0), Act::Tom(1), Act::Tom(2), Act::Tom(3), Act::Hat,
            Act::HatHalf, Act::HatOpen, Act::HatFoot, Act::HatSplash, Act::Crash(0), Act::Crash(1), Act::Ride, Act::RideBell, Act::RideEdge, Act::Splash,
        ];
        let one = |act: Act, seed: i32| top(&play(&kit(name).with("seed", seed as f32), 0.15, &[(0.0, Do::Hit(act, 1.0))]), 0.0);
        let (most, what) = acts.map(|a| ((1..=6).map(|s| one(a, s)).fold(f64::MIN, f64::max), a)).into_iter().fold((f64::MIN, Act::Kick), |m, x| if x.0 > m.0 { x } else { m });
        // Everything at full force, and what falls together falls together.
        let beat = 60.0 / 120.0;
        let mut hits = vec![];
        for i in 0..16 {
            let t = f64::from(i) * 0.5 * beat;
            if i % 8 == 0 {
                hits.push((t, Do::Hit(Act::Crash((i / 8) as u8), 1.0)));
            }
            if i % 4 == 2 {
                hits.push((t, Do::Hit(Act::Snare, 1.0)));
            } else if i != 7 && i != 15 {
                hits.push((t, Do::Hit(Act::Kick, 1.0)));
            }
            hits.push((t, Do::Hit(if i > 11 { Act::Tom((i % 4) as u8) } else { Act::Hat }, 1.0)));
        }
        let groove = top(&play(&kit(name), 8.0 * beat, &hits), 0.0);
        let usual = play(&kit(name), 4.6, &common::groove());
        // Both sides count, as on a meter.
        let loud = 10.0 * usual.0[0].iter().map(|side| 10f64.powf(f64::from(loudness(side, SR)) / 10.0)).sum::<f64>().log10();
        println!("{name}: {most:.1} dBFS at most ({what:?}), a hard groove {groove:.1}; a usual one {loud:.1} LUFS, {:.1} at its peak", top(&usual, 0.0));
        if most > -1.0 || groove > -0.3 || most.max(groove) < -4.0 {
            wrong.push(format!("{name}: {what:?} {most:.1}, groove {groove:.1}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn the_snare_gets_brighter_with_every_step_of_force() {
    for name in ALL {
        let bright: Vec<f64> = (1..=10)
            .map(|i| (1..=8).map(|seed| mean_hz(&play(&kit(name).with("bleed", 0.0).with("seed", seed as f32), 0.4, &[(0.0, Do::Hit(Act::Snare, 0.1 * i as f32))]).mono(2))).sum::<f64>() / 8.0)
            .collect();
        let quarter = 0.5 * (bright[1] + bright[2]);
        println!("{name}: {bright:.0?} Hz, {:.2} times from a quarter to full", bright[9] / quarter);
        assert!(bright[9] > 1.25 * quarter, "{name}");
        // What eight strokes of chance leave uncertain is about a hundredth.
        assert!(bright.windows(2).all(|w| w[1] > 0.985 * w[0]), "{name}: {bright:.0?}");
    }
    let one = |seed: f32| play(&kit("Dry Funk").with("bleed", 0.0).with("seed", seed), 1.0, &[(0.0, Do::Hit(Act::Snare, 1.0))]).mono(2);
    let dry = [1.0, 2.0, 3.0, 4.0].map(|seed| t60(&one(seed), 2000.0, 8000.0)).iter().sum::<f64>() / 4.0;
    println!("Dry Funk's snare is gone after {dry:.3} s");
    assert!(dry < 0.25);
}

#[test]
fn the_kick_shakes_the_wires() {
    for name in ALL {
        // Under the kick's own microphone, both without what one hears of the other.
        let one = |buzz: f32, seed: f32| {
            let h = play(&kit(name).with("buzz", buzz).with("bleed", 0.0).with("seed", seed), 0.5, &[(0.0, Do::Hit(Act::Kick, 1.0))]);
            let kick = energy(&h.mono(1), 20.0, 20_000.0);
            let late = |x: &[f32]| energy(span(x, 0.06, 0.4), 2000.0, 8000.0);
            [late(&h.mono(2)) / kick, (late(&h.mono(2)) + late(&h.mono(1))) / kick]
        };
        let run = |buzz: f32| {
            let all = [1.0, 2.0, 3.0].map(|seed| one(buzz, seed));
            let mean = |i: usize| db(all.iter().map(|x| x[i]).sum::<f32>() / 3.0);
            (mean(0), mean(1))
        };
        let (none, some, full) = (run(0.0), run(0.3), run(1.0));
        println!("{name}: wires {:.1} dB under the kick, {:.1} at full, which is {:.1} more than without", some.0, full.0, full.1 - none.1);
        assert!(full.1 > none.1 + 10.0, "{name}");
        assert!((-53.0..-37.0).contains(&some.0), "{name}: {:.1}", some.0);
        assert!((-36.0..-26.0).contains(&full.0), "{name}: {:.1}", full.0);
    }
}

#[test]
fn a_crash_shines_and_opens_up() {
    // Four strokes together, since one alone flickers.
    let (mut bands, mut loud) = ([0.0f32; 2], [0.0f32; 60]);
    for seed in 1..=4 {
        let x = play(&kit("Big Evening").with("bleed", 0.0).with("seed", seed as f32), 1.0, &[(0.0, Do::Hit(Act::Crash(0), 1.0))]).mono(5);
        // The pair hears it a few milliseconds later.
        let first = x.iter().position(|v| v.abs() > 1e-3).unwrap();
        bands[0] += energy(&x[first..first + 24_000], 2830.0, 5657.0);
        bands[1] += energy(&x[first..first + 24_000], 11_314.0, 20_000.0);
        let high = drum_synth::analysis::band(&x[first..], SR, 5600.0, 20_000.0);
        for (i, sum) in loud.iter_mut().enumerate() {
            *sum += high[i * 240..i * 240 + 960].iter().map(|v| v * v).sum::<f32>();
        }
    }
    let shine = db(bands[1] / bands[0]);
    let top = loud.iter().copied().fold(0.0f32, f32::max);
    let up = loud.iter().position(|l| db(l / top) > -1.0).unwrap() * 5 + 10;
    let most = loud.iter().position(|l| *l == top).unwrap() * 5 + 10;
    println!("16k is {shine:.1} dB over 4k; above 5.6 kHz it starts {:.1} dB down, is up after {up} ms and loudest after {most}", db(loud[0] / top));
    assert!(shine > -12.0);
    assert!((15..=80).contains(&up) && most <= 120 && db(loud[0] / top) < -1.5);
}

#[test]
fn a_flam_is_two_strokes_and_a_buzz_many() {
    let strokes = |act: Act| {
        let x = near("Tight Ska", 2, act, 0.9, 0.3);
        let steps: Vec<f32> = x.windows(2).map(|w| (w[1] - w[0]).abs()).collect();
        let loud: Vec<f32> = steps.chunks(48).map(|c| c.iter().fold(0.0, |m: f32, v| m.max(*v))).collect();
        let top = loud.iter().copied().fold(0.0f32, f32::max);
        // Milliseconds that are louder than the two before by far.
        (2..loud.len()).filter(|i| loud[*i] > 0.15 * top && loud[*i] > 1.6 * loud[i - 1].max(loud[i - 2])).count()
    };
    let (flam, buzz) = (strokes(Act::Flam), strokes(Act::Buzz));
    println!("flam {flam} (after the first), buzz {buzz}");
    assert!(flam >= 1 && buzz >= 3);
    let x = near("Tight Ska", 2, Act::Flam, 0.9, 0.3);
    assert!(peak(span(&x, 0.024, 0.05)) > 1.8 * peak(span(&x, 0.0, 0.024)), "soft, then loud");
}

#[test]
fn hands_on_the_cymbals_stop_them_and_the_half_open_hats_close_with_their_key() {
    let kit = kit("Open Room").with("bleed", 0.0).with("mic_room", p::SHUT);
    let x = play(&kit, 1.0, &[(0.0, Do::Hit(Act::Crash(0), 0.9)), (0.0, Do::Hit(Act::Ride, 0.9)), (0.4, Do::Hit(Act::Hush, 1.0))]).mono(0);
    let level = |x: &[f32], t: f64| db(energy(span(x, t, t + 0.02), 300.0, 20_000.0));
    println!("cymbals {:.1} then {:.1}", level(&x, 0.38), level(&x, 0.52));
    assert!(level(&x, 0.52) < level(&x, 0.38) - 40.0);
    let half = |off: bool| {
        let hits = [(0.0, Do::Hit(Act::HatHalf, 0.8)), (0.2, Do::Off(Act::HatHalf))];
        level(&play(&kit, 1.0, &hits[..1 + usize::from(off)]).mono(3), 0.35)
    };
    println!("hats held {:.1}, let go {:.1}", half(false), half(true));
    assert!(half(true) < half(false) - 20.0);
}

#[test]
fn quiet_and_loud_are_far_apart_and_every_step_is_louder() {
    for (act, out) in [(Act::Kick, 1), (Act::Snare, 2), (Act::Hat, 3), (Act::Tom(0), 4), (Act::Ride, 5), (Act::Crash(0), 5)] {
        let one = |v: f32, seed: f32| energy(&play(&kit("Open Room").with("bleed", 0.0).with("buzz", 0.0).with("seed", seed), 0.4, &[(0.0, Do::Hit(act, v))]).mono(out), 30.0, 20_000.0);
        let level: Vec<f32> = (1..=5).map(|i| db((1..=3).map(|seed| one(0.2 * i as f32, seed as f32)).sum())).collect();
        println!("{act:?}: {level:.1?}");
        assert!(level[4] - level[0] > 14.0, "{act:?}: {level:.1?}");
        assert!(level.windows(2).all(|w| w[1] > w[0]), "{act:?}: {level:.1?}");
    }
}
