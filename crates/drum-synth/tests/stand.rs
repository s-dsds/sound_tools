//! Drums that stay: struck again while they ring, moved by a foot, shaken by others, stopped by a hand.

mod common;
use common::*;
use drum_synth::stand::*;
use drum_synth::Sound;

fn drum(s: &Sound) -> StandDrum {
    let mut d = StandDrum::new(SR, 1);
    d.lay(s);
    d
}

/// One piece of each kind with something going on in it.
fn everything(rate: f64, cut: usize) -> Vec<[Vec<f32>; 3]> {
    let (snare, hat, crash) = (sound("Seventies snare"), sound("Dry hat"), sound("Crash"));
    let shake: Vec<f32> = (0..(0.3 * rate) as usize).map(|i| 1e-4 * (i as f32 * 0.02).sin()).collect();
    let mut d = StandDrum::new(rate, 1);
    let mut h = StandHat::new(rate);
    let mut c = StandCymbal::new(rate);
    d.lay(&snare);
    h.foot(0.8, Pedal::EASY);
    vec![
        play_cut(&mut d, rate, 0.4, cut, Some(&shake), &[(0.05, &|d| d.strike(&snare, &hit(0.8, 1))), (0.133, &|d| d.strike(&snare, &hit(0.5, 2)))]),
        play_cut(&mut h, rate, 0.4, cut, None, &[(0.05, &|h| h.strike(&hat, &hit(0.8, 1))), (0.2011, &|h| h.clap(&hat, &hit(0.7, 2), false, Pedal::EASY))]),
        play_cut(&mut c, rate, 0.4, cut, None, &[(0.05, &|c| c.strike(&crash, &hit(0.8, 1))), (0.2, &|c| c.strike(&crash, &hit(0.8, 2))), (0.3, &|c| c.hold(0.09))]),
    ]
}

#[test]
fn how_the_time_is_cut_up_changes_nothing() {
    let whole = everything(SR, 1 << 20);
    for cut in [1, 7, 32, 100] {
        assert!(everything(SR, cut) == whole, "in pieces of {cut}");
    }
}

#[test]
fn every_sample_rate_plays_about_the_same() {
    let loud = |rate: f64| -> Vec<f32> {
        let all = everything(rate, 1 << 20);
        assert!(all.iter().flatten().flatten().all(|x| x.is_finite() && x.abs() < 8.0));
        all.iter().map(|x| db(x[0].iter().map(|v| v * v).sum::<f32>() / rate as f32)).collect()
    };
    let at = loud(48_000.0);
    for rate in [44_100.0, 96_000.0] {
        let other = loud(rate);
        println!("{rate}: {other:.1?} against {at:.1?}");
        assert!(at.iter().zip(&other).all(|(a, b)| (a - b).abs() < 3.0));
    }
}

#[test]
fn a_drum_that_nobody_touches_says_nothing_and_goes_back_to_sleep() {
    let s = sound("Seventies snare");
    let mut d = drum(&s);
    let quiet = play(&mut d, 0.1, &[]);
    assert!(d.idle() && quiet.iter().flatten().all(|x| *x == 0.0));
    let shake: Vec<f32> = (0..4800).map(|i| 1e-4 * (i as f32 * 0.03).sin()).collect();
    let [near, ..] = play_cut(&mut d, SR, 0.2, 512, Some(&shake), &[]);
    assert!(energy(&near, 2000.0, 8000.0) > 0.0, "its wires answer");
    play(&mut d, 4.0, &[(0.0, &|d| d.strike(&s, &hit(1.0, 1)))]);
    assert!(d.idle(), "after four seconds it still rings");
}

#[test]
fn a_stroke_on_a_ringing_drum_does_not_click() {
    for name in ["Seventies kick", "Seventies snare", "Dead tom"] {
        let s = sound(name);
        // The largest step the second stroke makes, alone and into what still rings.
        let step = |first: bool, gap: f64| {
            let mut d = drum(&s);
            let one = |d: &mut StandDrum| d.strike(&s, &hit(0.8, 1));
            let two = |d: &mut StandDrum| d.strike(&s, &hit(0.8, 2));
            let both: [Event<StandDrum>; 2] = [(0.0, &one), (gap, &two)];
            let [near, ..] = play(&mut d, 0.5, &both[usize::from(!first)..]);
            jump(span(&near, gap - 0.0005, gap + 0.008))
        };
        for gap in [0.03, 0.06, 0.1, 0.3] {
            let (alone, again) = (step(false, gap), step(true, gap));
            println!("{name} after {gap}: {again:.3}, alone {alone:.3}");
            assert!(again < 1.7 * alone, "{name} after {gap}");
        }
    }
}

#[test]
fn a_ride_that_is_struck_again_and_again_fills_up_and_does_not_pile_up() {
    let s = sound("Ride");
    let mut c = StandCymbal::new(SR);
    let strokes: Vec<_> = (0..8).map(|i| (0.3 * f64::from(i), move |c: &mut StandCymbal| c.strike(&s, &hit(0.8, i + 1)))).collect();
    let events: Vec<Event<StandCymbal>> = strokes.iter().map(|(at, f)| (*at, f as &dyn Fn(&mut StandCymbal))).collect();
    let [near, ..] = play(&mut c, 2.4, &events);
    let level: Vec<f32> = events.iter().map(|(t, _)| db(energy(span(&near, t + 0.05, t + 0.3), 100.0, 20_000.0))).collect();
    let (first, second) = (jump(span(&near, 0.0, 0.02)), jump(span(&near, 0.299, 0.32)));
    println!("levels {level:.1?}, steps {first:.3} and {second:.3}");
    assert!(second < 1.5 * first);
    // Eight copies in phase would be 18 dB more, eight that know nothing of each other up to 9.
    assert!((0.0..6.0).contains(&(level[7] - level[0])), "{level:?}");
}

#[test]
fn the_foot_stops_the_hats_with_a_chick_and_lets_go_of_them() {
    let s = sound("Dry hat");
    let run = |foot: bool| {
        let mut h = StandHat::new(SR);
        h.foot(0.9, Pedal::EASY);
        let strike = |h: &mut StandHat| h.strike(&s, &hit(0.8, 1));
        let close = |h: &mut StandHat| h.foot(0.0, Pedal::EASY);
        let events: [Event<StandHat>; 2] = [(0.0, &strike), (0.25, &close)];
        play(&mut h, 1.0, &events[..1 + usize::from(foot)])[0].clone()
    };
    let (open, shut) = (run(false), run(true));
    let late = |x: &[f32]| db(energy(span(x, 0.4, 0.5), 200.0, 20_000.0));
    println!("150 ms after the foot: {:.1} dB, without it {:.1}", late(&shut), late(&open));
    assert!(late(&shut) < late(&open) - 30.0);
}

#[test]
fn a_hand_stops_a_crash_within_a_tenth_of_a_second() {
    let s = sound("Crash");
    let mut c = StandCymbal::new(SR);
    let [near, ..] = play(&mut c, 1.0, &[(0.0, &|c| c.strike(&s, &hit(1.0, 1))), (0.4, &|c| c.hold(0.09))]);
    let level = |t: f64| db(energy(span(&near, t, t + 0.02), 100.0, 20_000.0));
    println!("before {:.1}, 100 ms after {:.1}", level(0.38), level(0.5));
    assert!(level(0.5) < level(0.38) - 50.0);
}
