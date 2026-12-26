//! What changes while something sounds, or stops: no step, no thump, nothing left behind.

use string_model::analysis::*;
use string_model::*;

const RATE: f64 = 48_000.0;

fn upright(kind: usize) -> Rig {
    let specs: Vec<_> = (0..4).map(|s| StringSpec::for_upright(kind, s)).collect();
    Rig::new(&specs, &Support::UPRIGHT, RATE)
}
fn bass(kind: usize) -> Rig {
    let specs: Vec<_> = (0..4).map(|s| StringSpec::for_bass(kind, s)).collect();
    Rig::new(&specs, &Support::SOLID_BASS, RATE)
}
fn guitar() -> Rig {
    let specs: Vec<_> = (0..6).map(|s| StringSpec::for_guitar(0, s)).collect();
    Rig::new(&specs, &Support::SOLID_GUITAR, RATE)
}
/// (pickup, bridge) of the next seconds.
fn run(rig: &mut Rig, seconds: f64) -> (Vec<f32>, Vec<f32>) {
    let n = (seconds * RATE) as usize;
    let (mut a, mut b) = (vec![0.0; n], vec![0.0; n]);
    rig.process(&mut a, &mut b);
    (a, b)
}

#[test]
fn a_string_falls_asleep_without_a_thump() {
    let hands = [Touch::NONE, Touch::palm(0.5), Touch::fingers(0.5, 0.5), Touch::foam(0.5)];
    for (name, make) in [("upright", (|| upright(1)) as fn() -> Rig), ("bass", || bass(0)), ("guitar", guitar)] {
        for hand in hands {
            let mut rig = make();
            (0..rig.strings()).for_each(|i| rig.string(i).damp(Some(0.05)));
            rig.string(0).damp(None);
            rig.string(0).touch(0, hand);
            run(&mut rig, 0.02);
            rig.string(0).pluck(&Pluck { strength: 0.8, ..Default::default() });
            run(&mut rig, 0.05);
            rig.string(0).damp(Some(0.05));
            let mut pull = vec![];
            while !rig.string(0).is_idle() {
                pull.extend(run(&mut rig, 0.001).1);
            }
            let slept = pull.len();
            pull.extend(run(&mut rig, 1.0).1);
            // The strings run faster than the sound: a step of theirs comes smeared over some frames.
            let around = &pull[slept - 96..slept + 48];
            let step = around.windows(2).map(|w| f64::from((w[1] - w[0]).abs())).fold(0.0, f64::max);
            let mut body = Body::upright(RATE);
            let mut o = [pull.clone(), pull.clone(), pull.clone()];
            let [l, r, p] = &mut o;
            body.process(&pull, l, r, p);
            let thump = to_db(peak(&l[slept..]));
            let after = slept as f64 / RATE;
            println!("{name}, {hand:?}: asleep after {after:.2} s, a step of {step:.4} N, the box says {thump:.0} dB");
            assert!(step < 0.01, "{name}, {hand:?}: a step of {step} N");
            assert!(rig.is_idle(), "{name}, {hand:?}: never quite over");
        }
    }
}

#[test]
fn a_reset_rig_plays_exactly_like_a_new_one() {
    let play = |rig: &mut Rig| {
        let mut all = vec![];
        for part in 0..5 {
            let last = rig.strings() - 1;
            match part {
                0 => rig.string(0).pluck(&Pluck { angle: 1.1, strength: 0.9, ..Default::default() }),
                1 => rig.string(0).slide(4.0, 0.08, 1.0),
                2 => rig.string(1).bow(Some(Bow { place: 0.1, speed: 0.3, press: 0.5, hiss: 0.5 })),
                3 => rig.string(last).pluck(&Pluck { tip: Tip::PICK, ..Default::default() }),
                _ => rig.string(0).hammer(7.0, 0.7),
            }
            let (p, f) = run(rig, 0.12);
            all.extend(p.into_iter().chain(f));
        }
        all
    };
    for make in [|| upright(0), || bass(1), guitar] as [fn() -> Rig; 3] {
        // A tuner slipped a little, in the new one before it was ever played.
        let slip = |rig: &mut Rig| {
            for i in 0..rig.strings() {
                let hz = [41.203, 55.0, 73.416, 97.999][i % 4] * if rig.strings() > 4 { 2.0 } else { 1.0 };
                rig.string(i).tune(hz * 1.004);
            }
        };
        let mut new = make();
        slip(&mut new);
        let new = play(&mut new);
        let mut used = make();
        play(&mut used);
        slip(&mut used);
        for i in 0..used.strings() {
            let s = used.string(i);
            s.touch(1, Touch::palm(0.4));
            s.pluck(&Pluck::default());
        }
        run(&mut used, 0.1);
        used.reset();
        assert!(used.is_idle());
        (0..used.strings()).for_each(|i| used.string(i).stop(0.0));
        let again = play(&mut used);
        let first = new.iter().zip(&again).position(|(a, b)| a != b);
        let off = new.iter().zip(&again).map(|(a, b)| f64::from((a - b).abs())).fold(0.0, f64::max);
        assert_eq!(first, None, "off by up to {off} of {}", peak(&new));
    }
}

#[test]
fn one_reset_is_enough_for_a_string_that_was_damped_until_it_slept() {
    let kinds: [(&str, usize, &Support, fn(usize, usize) -> StringSpec, usize); 3] = [
        ("upright", 3, &Support::UPRIGHT, StringSpec::for_upright, 4),
        ("bass", 4, &Support::SOLID_BASS, StringSpec::for_bass, 4),
        ("guitar", 3, &Support::SOLID_GUITAR, StringSpec::for_guitar, 6),
    ];
    let hands = [Touch::NONE, Touch::fingers(0.35, 0.9), Touch::palm(0.5)];
    let play = |rig: &mut Rig| {
        let mut all = vec![];
        for i in 0..rig.strings() {
            rig.string(i).pluck(&Pluck { strength: 0.6, ..Default::default() });
            let (p, f) = run(rig, 0.03);
            all.extend(p.into_iter().chain(f));
        }
        all
    };
    let mut bad = vec![];
    for (name, count, support, spec, strings) in kinds {
        for kind in 0..count {
            for whole in [false, true] {
                let make = || {
                    let mut rig = Rig::new(&(0..strings).map(|s| spec(kind, s)).collect::<Vec<_>>(), support, RATE);
                    // When a string starts to ring along hangs on the rig's own clock, which only its reset turns back.
                    rig.set_sympathy(if whole { 0.3 } else { 0.0 });
                    rig
                };
                let new = play(&mut make());
                for hand in hands {
                    let mut used = make();
                    for i in 0..strings {
                        used.string(i).touch(0, hand);
                        used.string(i).pluck(&Pluck::default());
                    }
                    run(&mut used, 0.05);
                    (0..strings).for_each(|i| used.string(i).damp(Some(0.05)));
                    while !used.is_idle() {
                        run(&mut used, 0.02);
                    }
                    if whole {
                        used.reset();
                    } else {
                        (0..strings).for_each(|i| used.string(i).reset());
                    }
                    let again = play(&mut used);
                    let off = new.iter().zip(&again).map(|(a, b)| f64::from((a - b).abs())).fold(0.0, f64::max);
                    // The bridge and the filters after it are the rig's: a string's own reset leaves their last breath.
                    if off > if whole { 0.0 } else { 1e-5 * peak(&new) } {
                        bad.push(format!("{name} {kind}, {hand:?}, the whole rig {whole}: off by {:.1e}", off / peak(&new)));
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} not as new:\n{}", bad.len(), bad.join("\n"));
}

/// How much of it lies over 400 Hz, against what lies below, in dB: the 85 ms from `at` on.
fn highs(x: &[f32], at: f64) -> f64 {
    let start = (at * RATE) as usize;
    band_db(x, RATE, start, 4096, 400.0, 12_000.0) - band_db(x, RATE, start, 4096, 20.0, 400.0)
}
fn mean(x: impl Iterator<Item = f64> + Clone) -> f64 {
    x.clone().sum::<f64>() / x.count() as f64
}
const FINGER: Pluck = Pluck { place: 0.2, strength: 0.5, angle: 0.3, tip: Tip::SIDE, ring_on: 0.25 };

#[test]
fn the_left_hand_on_a_bass_is_as_soft_as_the_right() {
    for (name, make) in [("flatwound", (|| bass(0)) as fn() -> Rig), ("nickel", || bass(1)), ("upright", || upright(0))] {
        for string in 0..3 {
            let plucked = {
                let mut rig = make();
                rig.string(string).stop(7.0);
                rig.string(string).pluck(&FINGER);
                run(&mut rig, 0.2).0
            };
            for (what, from) in [("hammer", 5.0), ("pull", 9.0)] {
                // It depends on where in its swing the string is just then.
                let all = (0..6).map(|i| {
                    let mut rig = make();
                    let s = rig.string(string);
                    s.set(&StringSettings { noise: 0.0, ..Default::default() });
                    s.stop(from);
                    s.pluck(&FINGER);
                    run(&mut rig, 0.3 + 0.0027 * f64::from(i));
                    rig.string(string).hammer(7.0, 0.5);
                    let x = run(&mut rig, 0.2).0;
                    (highs(&x, 0.0), to_db(rms(&x) / rms(&plucked)))
                });
                let all: Vec<_> = all.collect();
                let (bright, loud) = (mean(all.iter().map(|a| a.0)) - highs(&plucked, 0.0), mean(all.iter().map(|a| a.1)));
                println!("{name}, string {string}, {what}: {bright:+.1} dB brighter than plucked, {loud:+.1} dB louder");
                assert!(bright < 7.0, "{name}, string {string}, {what}: {bright:+.1} dB brighter");
                assert!(loud > -14.0, "{name}, string {string}, {what}: {loud:+.1} dB is hardly a note");
            }
        }
    }
}

#[test]
fn a_finger_that_pulls_off_lets_go_in_its_own_time() {
    let loudest = |landing: f64| {
        let specs = [StringSpec { landing, ..StringSpec::for_upright(0, 1) }];
        let mut rig = Rig::new(&specs, &Support::UPRIGHT, RATE);
        let s = rig.string(0);
        s.set(&StringSettings { noise: 0.0, growl: 0.0, ..Default::default() });
        s.stop(9.0);
        // It has to be awake for that, no more.
        s.pluck(&Pluck { strength: 1e-4, ..FINGER });
        run(&mut rig, 0.2);
        rig.string(0).pull(7.0, 0.5);
        let x = run(&mut rig, 0.03).1;
        x.windows(24).map(|w| f64::from((w[23] - w[0]).abs())).fold(0.0, f64::max)
    };
    let (quick, slow) = (loudest(0.002), loudest(0.02));
    println!("most in half a millisecond: {quick:.2} N, {slow:.2} N by a finger ten times slower");
    assert!(slow < 0.6 * quick, "thrown off the string: {quick} N and {slow} N");
}

#[test]
fn slides_over_frets_are_as_smooth_as_the_string() {
    let slide = |spec: StringSpec, from: f64, to: f64, seconds: f64| {
        let mut rig = Rig::new(&[spec], &Support::SOLID_BASS, RATE);
        let s = rig.string(0);
        s.set(&StringSettings { noise: 0.0, growl: 0.3, ..Default::default() });
        s.stop(from);
        s.pluck(&FINGER);
        let (a, _) = run(&mut rig, 0.3);
        rig.string(0).slide(to, seconds, 0.0);
        let (mut x, mut between) = (vec![], 0);
        while rig.string(0).sliding() {
            x.extend(run(&mut rig, 0.001).0);
            between += usize::from(rig.string(0).stopped_at().fract() != 0.0);
        }
        let share = between as f64 / (x.len() as f64 / RATE * 1e3);
        assert_eq!(rig.string(0).stopped_at(), to);
        x.extend(run(&mut rig, 0.5).0);
        let hz = spec.open_hz * 2f64.powf(to / 12.0);
        let off = cents(frequency(&x, RATE, hz, (0.3 * RATE) as usize, (0.2 * RATE) as usize), hz);
        assert!(off.abs() < 5.0, "{off:+.1} cents beside the fret after {spec:?}");
        // Around the middle, where the hand is fastest.
        (highs(&x, (0.5 * seconds - 0.03).max(0.0)) - highs(&a, 0.0), share)
    };
    for (from, to) in [(3.0, 8.0), (8.0, 3.0)] {
        for seconds in [0.06, 0.12, 0.3] {
            let with = |smooth: f64| slide(StringSpec { smooth, ..StringSpec::for_bass(1, 1) }, from, to, seconds);
            let all = [0.0, 0.25, 0.5, 0.75, 1.0].map(with);
            let own = [0, 1, 2, 3].map(|kind| slide(StringSpec::for_bass(kind, 1), from, to, seconds).0);
            println!("{from} to {to} in {seconds} s: brighter than the pluck by {:+.0?} dB", all.map(|a| a.0));
            println!("    between two frets {:.2?} of the time; flat, nickel, tape, steel {own:+.0?} dB", all.map(|a| a.1));
            assert!(all[0].1 == 0.0 && all.windows(2).all(|w| w[1].1 > w[0].1) && all[4].1 > 0.9, "{all:?}");
            assert!(all.windows(2).all(|w| w[1].0 < w[0].0 + 2.0) && all[4].0 < all[0].0 - 8.0, "{all:?}");
            assert!(own[0] < 7.0, "a zip on flatwounds: {:+.1} dB", own[0]);
        }
    }
}

#[test]
fn a_box_that_changes_while_it_rings_glides() {
    let mut worst = 0.0f64;
    let usual = BodySettings::default();
    let ends = [
        ("size", BodySettings { size: 0.0, ..usual }, BodySettings { size: 1.0, ..usual }),
        ("wood", BodySettings { wood: 0.0, ..usual }, BodySettings { wood: 1.0, ..usual }),
        ("air", BodySettings { air: 0.0, ..usual }, BodySettings { air: 1.0, ..usual }),
        ("distance", BodySettings { distance: 0.0, ..usual }, BodySettings { distance: 1.0, ..usual }),
        ("near", BodySettings { near: 0.0, ..usual }, BodySettings { near: 1.0, ..usual }),
    ];
    for (name, one, other) in ends {
        for i in 0..8 {
            // A low hum without an edge: whatever is rough comes from the change.
            let hum: Vec<f32> = (0..48_000).map(|i| (i as f32 * std::f32::consts::TAU * 55.0 / 48_000.0).sin() * 8.0).collect();
            let mut body = Body::upright(RATE);
            body.set(&one);
            let mut o = [hum.clone(), hum.clone(), hum.clone()];
            let [l, r, p] = &mut o;
            let at = 24_000 + 109 * i;
            body.process(&hum[..at], &mut l[..at], &mut r[..at], &mut p[..at]);
            body.set(&other);
            body.process(&hum[at..], &mut l[at..], &mut r[at..], &mut p[at..]);
            for x in [&o[0], &o[1]] {
                let rough = roughest(x, at - 64, at + 12_000) / roughest(x, at - 2000, at - 64).max(roughest(x, 40_000, 48_000));
                assert!(rough < 12.0, "{name}: {rough:.0} times as rough as the hum itself");
                worst = worst.max(rough);
            }
            // And it gets there.
            let mut there = Body::upright(RATE);
            there.set(&other);
            let mut q = [hum.clone(), hum.clone(), hum.clone()];
            let [l, r, p] = &mut q;
            there.process(&hum, l, r, p);
            let off = o[0][46_000..].iter().zip(&q[0][46_000..]).map(|(a, b)| f64::from((a - b).abs())).fold(0.0, f64::max);
            assert!(off < 1e-3 * peak(&q[0]), "{name}: still {off} off");
        }
    }
    println!("at worst {worst:.1} times as rough as the hum");
}
