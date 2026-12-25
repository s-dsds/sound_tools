//! Whether echo, springs, tremolo, desk and the weight below do what their names say.

mod common;
use amp_kit::*;
use common::*;

const SR: f64 = 48_000.0;

/// What a send gives for `x` on both sides; `set` is called before every block with its time.
fn through_echo(x: &[f32], mut set: impl FnMut(f64) -> EchoSettings) -> [Vec<f32>; 2] {
    let mut u = Echo::new(SR);
    let (mut l, mut r) = (vec![0.0; x.len()], vec![0.0; x.len()]);
    for (i, (x, (l, r))) in x.chunks(32).zip(l.chunks_mut(32).zip(r.chunks_mut(32))).enumerate() {
        u.set(&set(i as f64 * 32.0 / SR));
        u.process([x, x], [l, r]);
    }
    [l, r]
}

fn through_spring(x: &[f32], s: SpringSettings) -> [Vec<f32>; 2] {
    let mut u = Spring::new(SR);
    let (mut l, mut r) = (vec![0.0; x.len()], vec![0.0; x.len()]);
    u.set(&s);
    for (x, (l, r)) in x.chunks(32).zip(l.chunks_mut(32).zip(r.chunks_mut(32))) {
        u.process([x, x], [l, r]);
    }
    [l, r]
}

/// Everything in, one echo, new tape.
const PLAIN: EchoSettings =
    EchoSettings { time: 0.4, feedback: 0.0, tone: 0.4, wear: 0.0, send: 1.0, throw: false, duck: 0.0, width: 0.0 };

fn part(x: &[f32], from: f64, to: f64) -> &[f32] {
    &x[(from * SR) as usize..(to * SR) as usize]
}

/// Pitch of a tone from its zero crossings.
fn pitch(x: &[f32]) -> f64 {
    let up: Vec<f64> = (1..x.len())
        .filter(|i| x[i - 1] < 0.0 && x[*i] >= 0.0)
        .map(|i| i as f64 - f64::from(x[i]) / f64::from(x[i] - x[i - 1]))
        .collect();
    (up.len() - 1) as f64 * SR / (up[up.len() - 1] - up[0])
}

#[test]
fn an_echo_comes_on_time_alone_and_as_loud_as_it_went_in() {
    let mut x = chop(SR, 48_000);
    x.rotate_right(480);
    let [l, _] = through_echo(&x, |_| PLAIN);
    assert!(peak(part(&l, 0.0, 0.405)) < 1e-6, "the dry sound stays out");
    // Where it fits best.
    let fit = |late: usize| -> f64 { x[..14_400].iter().zip(&l[late..]).map(|(a, b)| f64::from(a * b)).sum() };
    let best = (18_000..20_400).max_by(|a, b| fit(*a).total_cmp(&fit(*b))).unwrap();
    assert!((best as f64 / SR - 0.4).abs() < 0.001, "{best}");
    let loud = db(rms(part(&l, 0.4, 0.6)) / rms(part(&x, 0.0, 0.2)));
    assert!(loud.abs() < 3.0, "{loud:.1} dB");
}

#[test]
fn turning_the_time_bends_the_pitch_of_what_is_on_the_tape() {
    let x = sine(440.0, 0.2, SR, 144_000);
    // Half the time: an octave up at most, once the motor runs, and back when the tape is through.
    let [l, _] = through_echo(&x, |t| EchoSettings { time: if t < 1.0 { 0.8 } else { 0.4 }, ..PLAIN });
    let (before, during, after) = (pitch(part(&l, 0.9, 1.0)), pitch(part(&l, 1.3, 1.4)), pitch(part(&l, 2.8, 2.95)));
    assert!((before - 440.0).abs() < 0.5 && (after - 440.0).abs() < 4.0, "{before:.1}, {after:.1}");
    assert!(during > 700.0 && during < 881.0, "{during:.1}");
    let [l, _] = through_echo(&x, |t| EchoSettings { time: if t < 1.0 { 0.4 } else { 0.8 }, ..PLAIN });
    let during = pitch(part(&l, 1.35, 1.5));
    assert!(during < 300.0 && during > 219.0, "{during:.1}");
    // However far it jumps, no more than two octaves, and no click.
    let [l, _] = through_echo(&x, |t| EchoSettings { time: if t < 1.0 { 2.0 } else { 0.02 }, ..PLAIN });
    assert!(peak(&l) < 0.35, "{}", peak(&l));
}

#[test]
fn every_round_is_darker_and_the_loop_holds_at_ninety_percent() {
    let mut x = chop(SR, 48_000 * 6);
    x.iter_mut().for_each(|v| *v *= 0.5);
    let at = |l: &[f32], n: usize| {
        let round = part(l, 0.4 * n as f64, 0.4 * n as f64 + 0.2);
        (db(rms(round)), band(round, 2500.0, 4500.0, SR) - band(round, 400.0, 1000.0, SR))
    };
    let [l, _] = through_echo(&x, |_| EchoSettings { feedback: 0.6, ..PLAIN });
    let (first, second, fourth) = (at(&l, 1), at(&l, 2), at(&l, 4));
    assert!(second.0 < first.0 - 2.0 && fourth.0 < second.0 - 4.0, "{first:.1?} {second:.1?} {fourth:.1?}");
    assert!(second.1 < first.1 - 2.0 && fourth.1 < second.1 - 4.0, "{first:.1?} {second:.1?} {fourth:.1?}");
    let [l, _] = through_echo(&x, |_| EchoSettings { feedback: 0.9, ..PLAIN });
    let (first, tenth) = (at(&l, 1), at(&l, 10));
    assert!(tenth.0 > first.0 - 9.0 && tenth.0 < first.0, "{first:.1?} {tenth:.1?}");
}

#[test]
fn an_echo_that_feeds_itself_for_a_minute_grows_and_then_holds() {
    for (tone, wear) in [(0.0, 0.0), (0.4, 0.4), (1.0, 1.0)] {
        let mut x = vec![0.0; 60 * 48_000];
        x[..4800].copy_from_slice(&chop(SR, 4800));
        let [l, r] = through_echo(&x, |_| EchoSettings { feedback: 1.0, tone, wear, width: 0.5, ..PLAIN });
        let first = db(rms(part(&l, 0.4, 0.8)));
        let (late, end) = (db(rms(part(&l, 30.0, 40.0))), db(rms(part(&l, 50.0, 60.0))));
        assert!(late > first + 5.0, "it builds up: {first:.1}, {late:.1}");
        assert!((late - end).abs() < 2.0, "it holds: {late:.1}, {end:.1}");
        let most = peak(&l).max(peak(&r));
        assert!(most < 1.4, "and never explodes: {most}");
        // Turned back, it dies away.
        let hand = |t: f64| EchoSettings { feedback: if t < 10.0 { 1.0 } else { 0.4 }, tone, wear, ..PLAIN };
        let [l, _] = through_echo(&x[..30 * 48_000], hand);
        assert!(peak(part(&l, 25.0, 30.0)) < 1e-3);
    }
}

#[test]
fn a_throw_catches_only_the_chop_it_is_held_on() {
    let one = chop(SR, 24_000);
    let x: Vec<f32> = (0..4).flat_map(|_| one.clone()).collect();
    let closed = EchoSettings { send: 0.0, time: 0.3, ..PLAIN };
    let [l, _] = through_echo(&x, |_| closed);
    assert!(peak(&l) == 0.0, "nothing goes in by itself");
    let [l, _] = through_echo(&x, |t| EchoSettings { throw: (0.49..0.65).contains(&t), ..closed });
    let levels: Vec<f64> = (0..4).map(|i| rms(part(&l, 0.5 * f64::from(i) + 0.3, 0.5 * f64::from(i) + 0.45))).collect();
    assert!(levels[1] > 0.01 && levels[0] + levels[2] < 1e-3 * levels[1], "{levels:?}");
}

#[test]
fn wide_echoes_change_sides() {
    let x = chop(SR, 96_000);
    let [l, r] = through_echo(&x, |_| EchoSettings { feedback: 0.7, width: 1.0, ..PLAIN });
    let side = |n: f64| db(rms(part(&l, 0.4 * n, 0.4 * n + 0.2)) / rms(part(&r, 0.4 * n, 0.4 * n + 0.2)).max(1e-9));
    assert!(side(1.0) > 20.0 && side(2.0) < -20.0 && side(3.0) > 20.0, "{:.0} {:.0} {:.0}", side(1.0), side(2.0), side(3.0));
}

/// When most of the sound around `hz` arrives between two moments, in seconds.
fn arrival(x: &[f32], hz: f64, from: f64, to: f64) -> f64 {
    let window = (0.006 * SR) as usize;
    let first = (from * SR) as usize;
    (0..((to - from) * SR) as usize / 24)
        .map(|i| (first + 24 * i, tone(&x[first + 24 * i..][..window], hz, SR).0))
        .fold((0, 0.0), |m, v| if v.1 > m.1 { v } else { m })
        .0 as f64 / SR + 0.003
}

#[test]
fn a_click_comes_back_as_a_chirp_that_is_longer_every_time() {
    let mut x = vec![0.0; 48_000];
    x[0] = 0.5;
    let s = |drip: f32| SpringSettings { drip, mix: 1.0, decay: 3.0, tone: 0.7 };
    let [l, _] = through_spring(&x, s(0.7));
    assert!(peak(part(&l, 0.0, 0.02)) < 0.05 * peak(&l), "nothing is faster than the wire");
    // The way there takes 33 and 41 ms for the lows, and the highs come after them.
    let (low, high) = (arrival(&l, 600.0, 0.02, 0.075), arrival(&l, 3900.0, 0.02, 0.1));
    assert!(low > 0.031 && low < 0.047, "{low}");
    assert!(high > low + 0.008, "{low} and {high}");
    // Again after a round trip, three times as far apart.
    let (low2, high2) = (arrival(&l, 600.0, 0.085, 0.14), arrival(&l, 3900.0, 0.11, 0.25));
    assert!(low2 > 0.095 && low2 < 0.135, "{low2}");
    assert!(high2 - low2 > 1.7 * (high - low), "{low} {high} {low2} {high2}");
    // Without drip the chirp is short.
    let [l, _] = through_spring(&x, s(0.0));
    let tight = arrival(&l, 3900.0, 0.02, 0.1) - arrival(&l, 600.0, 0.02, 0.075);
    assert!(tight < 0.6 * (high - low), "{tight} and {}", high - low);
}

#[test]
fn springs_die_away_in_the_time_they_are_given() {
    for (decay, sr) in [(0.6, SR), (2.0, SR), (5.0, SR), (2.0, 96_000.0)] {
        let mut u = Spring::new(sr);
        let mut x = chop(sr, (3.0 * sr) as usize);
        let mut other = x.clone();
        u.set(&SpringSettings { decay, mix: 1.0, ..Default::default() });
        let input = x.clone();
        for (x, (l, r)) in input.chunks(64).zip(x.chunks_mut(64).zip(other.chunks_mut(64))) {
            u.process([x, x], [l, r]);
        }
        // Over 30 dB, or what there is of them.
        let time = f64::from(decay);
        let span = (0.5 * time).min(2.2);
        let at = |t: f64| db(rms(&x[(t * sr) as usize..((t + 0.25 * time.min(2.0)) * sr) as usize]));
        let measured = 60.0 * span / (at(0.2) - at(0.2 + span));
        assert!((measured / time - 1.0).abs() < 0.35, "{decay} s: {measured:.2}");
    }
}

#[test]
fn a_tank_ends_where_springs_do_and_is_not_the_same_on_both_sides() {
    let mut rng = Rng(3);
    let x: Vec<f32> = (0..48_000).map(|i| if i < 9600 { 0.2 * rng.noise() } else { 0.0 }).collect();
    let [l, r] = through_spring(&x, SpringSettings { mix: 1.0, tone: 1.0, ..Default::default() });
    let (inside, above, below) = (band(&l, 400.0, 3500.0, SR), band(&l, 6000.0, 12_000.0, SR), band(&l, 25.0, 60.0, SR));
    assert!(above < inside - 40.0, "{inside:.0} and {above:.0} dB");
    assert!(below < inside - 15.0, "{inside:.0} and {below:.0} dB: no rumble");
    let mono: f64 = l.iter().zip(&r).map(|(a, b)| f64::from(a * b)).sum::<f64>() / (rms(&l) * rms(&r) * l.len() as f64);
    assert!(mono > 0.1 && mono < 0.8, "alike by {mono:.2}");
    let [l, _] = through_spring(&x, SpringSettings { mix: 0.0, ..Default::default() });
    assert!(peak(&l) == 0.0);
}

#[test]
fn a_kicked_tank_crashes_and_a_harder_kick_crashes_louder() {
    let crash = |strength: f32| {
        let mut u = Spring::new(SR);
        u.set(&SpringSettings { mix: 1.0, ..Default::default() });
        let (mut l, mut r) = (vec![0.0; 96_000], vec![0.0; 96_000]);
        u.kick(strength);
        for (l, r) in l.chunks_mut(64).zip(r.chunks_mut(64)) {
            u.process([&[0.0; 64], &[0.0; 64]], [l, r]);
        }
        (db(rms(part(&l, 0.0, 0.5))), db(rms(part(&l, 1.5, 2.0))), peak(&l))
    };
    assert!(crash(0.0).2 == 0.0);
    let (soft, hard) = (crash(0.4), crash(1.0));
    assert!(hard.0 > -26.0 && hard.2 < 1.5, "{hard:.1?}");
    assert!(soft.0 < hard.0 - 5.0, "{soft:.1?} and {hard:.1?}");
    assert!(hard.1 < hard.0 - 15.0, "and it is over some time: {hard:.1?}");
}

/// Gain in dB of a desk at `hz`.
fn desk(s: DeskSettings, hz: f64) -> f64 {
    let mut u = Desk::new(SR);
    u.set(&s);
    let input = sine(hz, 0.2, SR, 48_000);
    let (mut l, mut r) = (input.clone(), input.clone());
    each(&mut l, |i, l| u.process(l, &mut r[i * 32..][..l.len()]));
    db(tone(&l[24_000..], hz, SR).0 / 0.2)
}

#[test]
fn the_big_knob_cuts_eighteen_decibels_an_octave_with_a_small_bump() {
    let s = DeskSettings { highpass: 500.0, lowpass: 20_000.0 };
    let (far, near) = (desk(s, 62.5), desk(s, 125.0));
    assert!((near - far - 18.0).abs() < 1.5, "{near:.1} and {far:.1}");
    let bump = [500.0, 600.0, 700.0, 850.0].map(|hz| desk(s, hz)).into_iter().fold(-99.0, f64::max);
    assert!(bump > 0.5 && bump < 5.0, "{bump:.1}");
    assert!(desk(s, 4000.0).abs() < 0.5);
    let s = DeskSettings { highpass: 0.0, lowpass: 800.0 };
    assert!(desk(s, 6400.0) < -30.0 && desk(s, 100.0).abs() < 0.5);
}

#[test]
fn a_desk_with_nothing_turned_is_a_wire_and_its_steps_do_not_click() {
    let sr = 96_000.0;
    let mut u = Desk::new(sr);
    let input = sine(80.0, 0.05, sr, 96_000);
    let (mut l, mut r) = (input.clone(), input.clone());
    u.set(&DeskSettings::default());
    each(&mut l, |i, l| u.process(l, &mut r[i * 32..][..l.len()]));
    assert!(l == input && r == input);
    let knob = [0.0, 70.0, 150.0, 250.0, 500.0, 1000.0, 2000.0, 3000.0, 5000.0, 7500.0];
    each(&mut l, |i, l| {
        u.set(&DeskSettings { highpass: knob[i / 60 % 10], lowpass: 20_000.0 });
        u.process(l, &mut r[i * 32..][..l.len()]);
    });
    // A step is heard, as the switch of the real one is, but as a thump, not as a digital edge.
    assert!(click(&l) < 0.004, "{}", click(&l));
}

#[test]
fn a_tremolo_pulses_in_time_and_starts_where_it_is_told() {
    for shape in [0.0, 1.0] {
        let mut u = Trem::new(SR);
        u.set(&TremSettings { hz: 5.0, depth: 1.0, shape });
        u.align(0.0);
        let (mut l, mut r) = (vec![0.5; 48_000], vec![0.5; 48_000]);
        each(&mut l, |i, l| u.process(l, &mut r[i * 32..][..l.len()]));
        let turn = |n: usize| &l[9600 * n..][..9600];
        assert!(turn(1).iter().zip(turn(3)).all(|(a, b)| (a - b).abs() < 1e-3), "every fifth of a second");
        let (low, high) = turn(1).iter().fold((9.0f32, 0.0f32), |m, v| (m.0.min(*v), m.1.max(*v)));
        assert!(low < 0.12 && high > 0.4 && high < 0.8, "{low} to {high}");
        // Loudest at the start of a turn, quietest in the middle.
        let around = |at: usize| rms(&l[9600 + at - 1200..9600 + at + 1200]);
        assert!(around(0) > 2.0 * around(4800), "shape {shape}: {:.2} and {:.2}", around(0), around(4800));
    }
}

#[test]
fn weight_fills_a_thin_low_note_and_never_plays_a_second_one() {
    let run = |x: &[f32], pitch: f32, amount: f32| {
        let mut u = Weight::new(SR);
        let (mut l, mut r) = (x.to_vec(), x.to_vec());
        each(&mut l, |i, l| {
            u.set(&WeightSettings { amount, pitch });
            u.process(l, &mut r[i * 32..][..l.len()]);
        });
        l
    };
    // A note whose fundamental went missing, as small speakers and thin strings leave it.
    let e: Vec<f32> = (0..96_000)
        .map(|i| {
            let p = std::f64::consts::TAU * 41.2 * i as f64 / SR;
            (0.05 * p.sin() + 0.2 * (2.0 * p).sin() + 0.12 * (3.0 * p).sin()) as f32
        })
        .collect();
    let full = run(&e, 41.2, 1.0);
    let ((before, was), (after, is)) = (tone(&e[48_000..], 41.2, SR), tone(&full[48_000..], 41.2, SR));
    let lift = db(after / before);
    assert!(lift > 5.0 && lift < 14.0, "{lift:.1} dB");
    let turned = (is - was + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
    assert!(turned.abs() < 0.5, "in step with the string: {turned:.2}");
    // The octave below: there for high notes, not where only the speaker would notice.
    assert!(db(tone(&full[48_000..], 20.6, SR).0 / after) < -30.0);
    let a = sine(110.0, 0.2, SR, 96_000);
    let deep = run(&a, 110.0, 1.0);
    let below = db(tone(&deep[48_000..], 55.0, SR).0 / 0.2);
    assert!(below > -14.0 && below < 0.0, "{below:.1} dB");
    assert!(run(&a, 0.0, 1.0) == a, "no pitch, no weight");
    let same = run(&a, 110.0, 0.0);
    assert!(same.iter().zip(&a).all(|(a, b)| (a - b).abs() < 1e-6));
}
