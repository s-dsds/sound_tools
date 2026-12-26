//! Tape machine, console, isolator, phaser, swirl, and the echoes besides the first.

mod common;
use common::*;
use std::f64::consts::TAU;

const SR: f64 = 48_000.0;

/// Gain in dB at `hz` for a sine of `level`, once it has settled.
fn gain(key: &str, knobs: &[(&str, f32)], hz: f64, level: f32) -> f64 {
    let [l, _] = through(&mut device(key, knobs, SR), &sine(hz, level, SR, 48_000));
    db(tone(&l[24_000..], hz, SR).0 / f64::from(level))
}

/// Harmonics two to six, and the loudest thing that is no harmonic, dB against the tone.
fn dirt(key: &str, knobs: &[(&str, f32)], level: f32) -> ([f64; 5], f64) {
    let hz = 1000.0 * 1.000_488_281_25; // so that what folds back falls between the harmonics
    let [l, _] = through(&mut device(key, knobs, SR), &sine(hz, level, SR, 96_000));
    let l = &l[48_000..];
    let at = |hz: f64| db(tone(l, hz, SR).0);
    let first = at(hz);
    // Images of harmonics 25 to 90 around the rates at which the insides run.
    let folded = (25..90).map(|h| (f64::from(h) * hz) % SR).map(|f| if f > 0.5 * SR { SR - f } else { f }).filter(|f| *f > 100.0);
    let worst = folded.map(|f| at(f) - first).fold(-200.0, f64::max);
    (std::array::from_fn(|i| at(hz * (i + 2) as f64) - first), worst)
}

#[test]
fn a_tape_has_a_hump_by_its_speed_and_ends_softly() {
    for (speed, hump, soft) in [(0.0, 52.0, 9000.0), (1.0, 66.0, 13_000.0), (2.0, 88.0, 16_000.0)] {
        let at = |hz| gain("tape", &[("speed", speed), ("wow", 0.0), ("drive", 0.1), ("age", 0.0)], hz, 0.05);
        let middle = at(1000.0);
        assert!((1.5..4.0).contains(&(at(hump) - middle)), "speed {speed}: {:.1} dB at {hump} Hz", at(hump) - middle);
        assert!(at(20.0) < at(hump) - 3.0, "and lets go below it");
        assert!((-3.5..0.5).contains(&(at(soft) - middle)), "speed {speed}: {:.1} dB at {soft} Hz", at(soft) - middle);
        assert!((at(4000.0) - middle).abs() < 0.8, "never duller than wanted");
    }
    let old = gain("tape", &[("age", 1.0), ("wow", 0.0)], 10_000.0, 0.05);
    assert!((-14.0..-6.0).contains(&old), "tired heads: {old:.1} dB");
}

#[test]
fn a_full_tape_takes_the_highs_first_and_stays_as_loud() {
    let knobs = [("drive", 0.7), ("wow", 0.0)];
    let lost = |hz| gain("tape", &knobs, hz, 0.02) - gain("tape", &knobs, hz, 0.5);
    let (middle, high) = (lost(500.0), lost(8000.0));
    assert!(high > middle + 3.0, "{middle:.1} dB in the middle, {high:.1} above");
    for drive in [0.0, 0.25, 0.5, 0.75, 1.0] {
        let x = pluck(110.0, 0.5, SR, 24_000);
        let [l, _] = through(&mut device("tape", &[("drive", drive)], SR), &x);
        let louder = db(rms(&l) / rms(&x));
        assert!(louder.abs() < 2.6, "drive {drive}: {louder:.1} dB");
    }
    // Tape is even-handed: threes, not twos.
    let ([two, three, ..], folded) = dirt("tape", &[("wow", 0.0), ("drive", 0.6)], 0.28);
    assert!(two < -70.0 && (-45.0..-15.0).contains(&three), "{two:.0} {three:.0}");
    assert!(folded < -90.0, "{folded:.0} dB of what is no harmonic");
}

#[test]
fn hiss_comes_with_the_music_and_goes_with_it() {
    let mut x = sine(300.0, 0.3, SR, 48_000);
    x.resize(48_000 * 4, 0.0);
    let mut d = device("tape", &[("hiss", 1.0), ("wow", 0.0)], SR);
    let [l, _] = through(&mut d, &x);
    let noise = db(rms(&only(&l[24_000..48_000], 5000.0, SR)));
    assert!((-70.0..-40.0).contains(&noise), "{noise:.0} dB");
    assert!(rms(&l[48_000 * 3..]) < 1e-4, "still there: {:.0} dB", db(rms(&l[48_000 * 3..])));
    through(&mut d, &vec![0.0; 96_000]);
    assert!(d.idle());
    let [l, _] = through(&mut d, &vec![0.0; 4800]);
    assert!(peak(&l) == 0.0, "nothing plays, nothing hisses");
}

#[test]
fn wow_is_slow_small_and_can_be_turned_off() {
    let hz = 1000.0;
    // Pitch from the phase of the tone, every 50 ms.
    let pitch = |wow: f32| {
        let [l, _] = through(&mut device("tape", &[("wow", wow), ("speed", 0.0)], SR), &sine(hz, 0.2, SR, 48_000 * 6));
        let phases: Vec<f64> = l[24_000..].chunks_exact(2400).map(|x| tone(x, hz, SR).1).collect();
        let cents = phases.windows(2).map(|w| {
            let turn = (w[1] - w[0] + TAU * 0.5).rem_euclid(TAU) - TAU * 0.5;
            (1200.0 * (1.0 + turn / (TAU * hz * 0.05)).log2()).abs()
        });
        cents.fold(0.0, f64::max)
    };
    assert!(pitch(0.0) < 0.05);
    let (usual, most) = (pitch(0.2), pitch(1.0));
    assert!((0.3..3.0).contains(&usual), "{usual:.2} cents");
    assert!((5.0..25.0).contains(&most), "{most:.1} cents");
}

#[test]
fn the_two_desks_are_not_one() {
    let one = |voice: f32, hz: f64| gain("console", &[("voice", voice)], hz, 0.05);
    let at = |voice: f32, hz: f64| one(voice, hz) - one(voice, 700.0);
    assert!(at(1.0, 60.0) > at(0.0, 60.0) + 3.0, "heavier: {:.1} and {:.1}", at(1.0, 60.0), at(0.0, 60.0));
    assert!(at(1.0, 12_000.0) < at(0.0, 12_000.0) - 8.0, "narrower");
    assert!(gain("console", &[], 1500.0, 0.05) > gain("console", &[], 60.0, 0.05) + 1.0, "forward");
    let ([two, three, ..], folded) = dirt("console", &[], 0.28);
    let ([rough, ..], folded_too) = dirt("console", &[("voice", 1.0)], 0.28);
    assert!(two > three && rough > two + 4.0, "{two:.0}, {three:.0} and {rough:.0}");
    assert!(folded < -80.0 && folded_too < -80.0, "{folded:.0} and {folded_too:.0} dB");
}

#[test]
fn the_knobs_of_a_console_do_what_they_say() {
    let turned = |knobs: &[(&str, f32)], hz: f64| gain("console", knobs, hz, 0.02) - gain("console", &[], hz, 0.02);
    assert!((turned(&[("low", 10.0)], 45.0) - 9.0).abs() < 2.0);
    assert!((turned(&[("high", -10.0)], 14_000.0) + 9.5).abs() < 2.0);
    let mid = [("mid", 12.0), ("mid_hz", 800.0)];
    assert!((turned(&mid, 800.0) - 12.0).abs() < 0.7 && turned(&mid, 4000.0).abs() < 1.5);
    assert!(turned(&[("lowcut", 200.0)], 50.0) < -20.0);
    for (voice, drive) in [(0.0, 0.0), (0.0, 1.0), (1.0, 0.0), (1.0, 1.0)] {
        let x = pluck(110.0, 0.5, SR, 24_000);
        let [l, _] = through(&mut device("console", &[("voice", voice), ("drive", drive)], SR), &x);
        let louder = db(rms(&l) / rms(&x));
        assert!(louder.abs() < 3.5, "desk {voice} at {drive}: {louder:.1} dB");
    }
}

#[test]
fn an_isolator_is_flat_when_level_and_takes_whole_bands_away() {
    for hz in [30.0, 80.0, 150.0, 300.0, 1000.0, 2500.0, 5000.0, 12_000.0] {
        let g = gain("isolator", &[], hz, 0.2);
        assert!(g.abs() < 0.05, "{g:.2} dB at {hz} Hz");
    }
    let without = |knob, hz| gain("isolator", &[(knob, 1.0)], hz, 0.2);
    assert!(without("kill_low", 40.0) < -40.0 && without("kill_low", 1000.0).abs() < 0.5);
    assert!((without("kill_low", 75.0) + 25.0).abs() < 3.0, "24 dB an octave: {:.1}", without("kill_low", 75.0));
    assert!(without("kill_mid", 600.0) < -30.0 && without("kill_mid", 40.0).abs() < 0.5);
    assert!(without("kill_high", 10_000.0) < -40.0 && without("kill_high", 600.0).abs() < 0.5);
    assert!((gain("isolator", &[("low", 1.0)], 40.0, 0.1) - 9.0).abs() < 0.3);
    assert!(gain("isolator", &[("mid", 0.0)], 600.0, 0.1) < -30.0);
    assert!(gain("isolator", &[("highpass", 5.0)], 60.0, 0.1) < -20.0, "the big knob in front");
}

#[test]
fn throwing_the_bass_back_in_is_quick_and_does_not_click() {
    let mut d = device("isolator", &[], SR);
    let kill = d.spec().knob("kill_low").unwrap();
    let mut l = sine(55.0, 0.4, SR, 96_000);
    let mut r = l.clone();
    for (b, (l, r)) in l.chunks_mut(32).zip(r.chunks_mut(32)).enumerate() {
        d.turn(kill, f32::from(u8::from(b / 500 % 2 == 1)));
        d.process(l, r);
    }
    assert!(click(&l[4800..]) < 0.001, "{}", click(&l[4800..]));
    // Back within 30 ms of the third stretch.
    assert!(rms(&l[32_000 + 1440..32_000 + 6240]) > 0.9 * rms(&l[4800..9600]));
    assert!(rms(&l[24_000..30_000]) < 0.05 * rms(&l[4800..9600]));
}

/// Dips deeper than 12 dB between 60 Hz and 9 kHz, heard through noise.
fn notches(key: &str, knobs: &[(&str, f32)]) -> usize {
    let mut rng = Rng(5);
    let x: Vec<f32> = (0..96_000).map(|_| 0.1 * rng.noise()).collect();
    let [l, _] = through(&mut device(key, knobs, SR), &x);
    const N: usize = 4096;
    let sum = |x: &[f32]| {
        let mut s = vec![0.0; N / 2];
        x[24_000..].chunks_exact(N).for_each(|x| s.iter_mut().zip(power(x)).for_each(|(s, p)| *s += p));
        s
    };
    let ratio: Vec<f64> = sum(&l).iter().zip(sum(&x)).map(|(a, b)| 0.5 * db(a / b)).collect();
    let (mut inside, mut found) = (false, 0);
    for v in &ratio[5..768] {
        found += usize::from(*v < -12.0 && !inside);
        inside = *v < if inside { -6.0 } else { -12.0 };
    }
    found
}

#[test]
fn four_stages_make_two_notches_and_the_deep_twin_makes_more() {
    let still = [("rate", 0.02), ("depth", 0.0), ("feedback", 0.0), ("mix", 0.5)];
    assert_eq!(notches("phaser", &still), 2);
    let twin = [("voice", 1.0), ("rate", 0.02), ("depth", 0.15), ("feedback", 0.0), ("mix", 0.5)];
    let n = notches("phaser", &twin);
    assert!((3..=6).contains(&n), "{n}");
}

#[test]
fn one_tape_overtakes_the_other_and_a_chorus_leaves_the_bass_alone() {
    // Where they meet both copies are one: all that comes out is the sound, 2.6 ms late. Apart, a comb.
    let mut rng = Rng(9);
    let noise: Vec<f32> = (0..48_000 * 6).map(|_| 0.1 * rng.noise()).collect();
    let x = only(&noise, 600.0, SR);
    let [l, _] = through(&mut device("swirl", &[("rate", 0.25), ("depth", 1.0), ("feedback", 0.0), ("width", 0.0)], SR), &x);
    let strange = |i: usize| {
        let (y, x) = (&l[i * 2400..(i + 1) * 2400], &x[i * 2400 - 125..]);
        let alike = |y: &[f32]| y.iter().zip(x).map(|(y, x)| f64::from(y * x)).sum::<f64>();
        let same = alike(y) / alike(&x[..2400]);
        let rest: Vec<f32> = y.iter().zip(x).map(|(y, x)| y - x * same as f32).collect();
        db(rms(&rest) / rms(&x[..2400]))
    };
    let apart: Vec<f64> = (10..115).map(strange).collect();
    let (least, most) = apart.iter().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
    assert!(least < -20.0 && most > -6.0, "{least:.1} to {most:.1} dB");
    let chorus = [("voice", 1.0), ("rate", 0.6), ("mix", 0.5)];
    let [l, r] = through(&mut device("swirl", &chorus, SR), &sine(41.2, 0.3, SR, 96_000));
    let wobble: Vec<f64> = l[24_000..].chunks_exact(4800).map(|x| db(rms(x))).collect();
    let (least, most) = wobble.iter().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
    assert!(most - least < 2.0, "a low note swims by {:.1} dB", most - least);
    assert!(l != r);
}

/// Seconds at which echoes of a click start.
fn echoes(key: &str, knobs: &[(&str, f32)], seconds: f64) -> Vec<f64> {
    let mut x = vec![0.0; (seconds * SR) as usize];
    x[..24].fill(0.5);
    let [l, _] = through(&mut device(key, knobs, SR), &x);
    let loud = peak(&l);
    let (mut found, mut quiet) = (Vec::new(), 0);
    for (i, v) in l.iter().enumerate() {
        if v.abs() > 0.12 * loud {
            if quiet > 1200 || found.is_empty() {
                found.push(i as f64 / SR);
            }
            quiet = 0;
        } else {
            quiet += 1;
        }
    }
    found
}

#[test]
fn three_heads_stand_evenly_and_can_be_picked() {
    let free = (dsp_kit::rates::RATE_LABELS.len()) as f32;
    let knobs = |heads: f32| {
        [("heads", heads), ("time", free), ("free", 150.0), ("feedback", 0.0), ("wear", 0.0), ("spring", 0.0), ("mix", 1.0)]
    };
    for (heads, times) in [
        (0.0, &[0.15][..]),
        (1.0, &[0.30]),
        (2.0, &[0.45]),
        (3.0, &[0.15, 0.30]),
        (4.0, &[0.30, 0.45]),
        (5.0, &[0.15, 0.45]),
        (6.0, &[0.15, 0.30, 0.45]),
    ] {
        let found = echoes("three_heads", &knobs(heads), 1.0);
        assert_eq!(found.len(), times.len(), "heads {heads}: {found:.3?}");
        assert!(found.iter().zip(times).all(|(a, b)| (a - b).abs() < 0.002), "heads {heads}: {found:.3?}");
    }
    // The springs behind it hear the echoes too.
    let mut with = knobs(0.0);
    with[5].1 = 1.0;
    let x = chop(SR, 96_000);
    let after = |k: &[(&str, f32)]| rms(&through(&mut device("three_heads", k, SR), &x)[0][24_000..48_000]);
    assert!(after(&with) > 4.0 * after(&knobs(0.0)));
}

#[test]
fn heads_and_buckets_hold_at_ninety_percent_and_never_run_away() {
    for (key, knobs) in [("three_heads", &[("spring", 0.0)][..]), ("buckets", &[("duck", 0.0)][..])] {
        let run = |feedback: f32| {
            let mut all = vec![("feedback", feedback), ("mix", 1.0)];
            all.extend_from_slice(knobs);
            let mut x = chop(SR, 48_000);
            x.resize(48_000 * 30, 0.0);
            let [l, _] = through(&mut device(key, &all, SR), &x);
            (db(rms(&l[48_000 * 4..48_000 * 6])), db(rms(&l[48_000 * 26..])), peak(&l))
        };
        let (low, high) = (run(0.5), run(1.0));
        assert!(low.1 < -90.0, "{key}: {low:.0?}");
        assert!(high.1 > -40.0 && high.2 < 3.0, "{key}: {high:.1?}");
    }
}

#[test]
fn buckets_are_darker_than_tape_and_turn_at_once() {
    let free = (dsp_kit::rates::RATE_LABELS.len()) as f32;
    let x = scratch();
    let top = |key: &str| {
        let knobs = [("time", free), ("free", 200.0), ("feedback", 0.0), ("wear", 0.0), ("mix", 1.0)];
        let [l, _] = through(&mut device(key, &knobs, SR), &x);
        band(&l, 3500.0, 6000.0, SR) - band(&l, 300.0, 1000.0, SR)
    };
    assert!(top("buckets") < top("tape_echo") - 8.0, "{:.0} and {:.0} dB", top("buckets"), top("tape_echo"));
}

fn scratch() -> Vec<f32> {
    let mut rng = Rng(21);
    let mut x: Vec<f32> = (0..2400).map(|_| 0.3 * rng.noise()).collect();
    x.resize(48_000, 0.0);
    x
}
