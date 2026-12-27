//! The tonewheel organ: drawbars, foldback, clicks, percussion, vibrato, leakage.

mod common;

use bubble_engine::params::*;
use bubble_engine::wheels::{frequency, wheel_of, FOOTAGES};
use common::*;

#[test]
fn each_drawbar_plays_its_footage() {
    for bar in 0..BARS {
        let bars: String = (0..BARS).map(|b| if b == bar { '8' } else { '0' }).collect();
        let x = held(&plain(&bars), 60, 0.5);
        let written = 261.6256 * (f64::from(FOOTAGES[bar]) / 12.0).exp2();
        let found = pitch(&x, written);
        assert!((1200.0 * (found / written).log2()).abs() < 3.0, "drawbar {bar}: {found} Hz for {written}");
        // (Half a cent beside it, the measurement loses a little.)
        assert!(tone(&x, found) > 0.95 * std::f64::consts::SQRT_2 * rms(&x), "drawbar {bar}: and nothing but that");
    }
}

#[test]
fn a_drawbar_goes_in_steps_of_three_decibels_and_is_silent_when_pushed_in() {
    let level = |step: f32| rms(&held(&plain("000000000").with(BAR_8, step), 60, 0.3));
    let full = level(8.0);
    for step in 1..=7 {
        let down = db(level(step as f32) / full);
        // The busbars are robbed a little less by a softer tone.
        assert!((down + 3.0 * f64::from(8 - step)).abs() < 0.15, "step {step}: {down} dB");
    }
    assert_eq!(level(0.0), 0.0);
}

#[test]
fn a_drawbar_moved_while_a_note_is_held_moves_without_a_step() {
    let mut e = engine(&plain("008000000"));
    e.note_on(60, 1.0);
    let before = peak(&run(&mut e, 0.3));
    e.values[BAR_4] = 8.0;
    let x = run(&mut e, 0.3);
    let steepest = |x: &[f32]| x.windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
    let settled = steepest(&x[9600..]);
    assert!(peak(&x[9600..]) > 1.3 * before, "the second drawbar is there");
    assert!(steepest(&x[..2400]) < 1.05 * settled, "and came in smoothly");
}

#[test]
fn the_ends_of_the_keyboard_play_the_octave_next_to_them() {
    // The lowest octave: 16' sounds as 8'. The octave above: it does not.
    let sixteen = plain("800000000");
    assert!((pitch(&held(&sixteen, 36, 0.8), 65.4) - 65.4).abs() < 0.3);
    assert!((pitch(&held(&sixteen, 48, 0.8), 65.4) - 65.4).abs() < 0.3);
    // The highest key: 1' would be 16.7 kHz and comes two octaves down.
    let one = plain("000000008");
    let x = held(&one, 96, 0.4);
    let expected = frequency(wheel_of(96, 8));
    assert!((expected - 4189.0).abs() < 1.0);
    assert!(tone(&x, expected) > 0.98 * std::f64::consts::SQRT_2 * rms(&x));
}

#[test]
fn chords_are_the_sum_of_their_keys_for_the_wheels_never_restart() {
    // The same wheels, struck now or later, in the same place: C4 at 4' is the wheel of C5 at 8'.
    let mut e = engine(&plain("008800000"));
    e.note_on(60, 1.0);
    run(&mut e, 0.5);
    e.note_on(72, 1.0);
    run(&mut e, 0.2);
    let x = run(&mut e, 0.5);
    let alone = tone(&held(&plain("008800000"), 60, 0.5), 523.25);
    let together = tone(&x, 523.25);
    // Twice the wheel, less what the load on the busbars takes.
    assert!((1.85..2.01).contains(&(together / alone)), "{}", together / alone);
}

#[test]
fn a_harder_click_is_heard_at_the_start_and_the_end_of_a_note() {
    // What there is over 3 kHz of a pure low tone is the click.
    let click = |amount: f32| {
        let mut e = engine(&plain("008000000").with(CLICK, amount));
        let mut quiet = [0.0f64; 2];
        for i in 0..12 {
            e.note_on(48 + i, 0.8);
            let on = run(&mut e, 0.1);
            e.note_off(48 + i);
            let off = run(&mut e, 0.1);
            for (sum, x) in quiet.iter_mut().zip([on, off]) {
                // Three differences, one after the other, leave the highs.
                let mut x: Vec<f32> = x;
                for _ in 0..3 {
                    x = x.windows(2).map(|w| 0.5 * (w[1] - w[0])).collect();
                }
                *sum += rms(&x).powi(2);
            }
        }
        quiet.map(|q| 10.0 * q.log10())
    };
    let (soft, usual, hard) = (click(0.0), click(0.35), click(1.0));
    for end in 0..2 {
        assert!(usual[end] > soft[end] + 6.0 && hard[end] > usual[end] + 6.0, "{soft:?} {usual:?} {hard:?}");
    }
}

/// The percussion alone: its level over time in pieces of 10 ms.
fn percussion(e: &mut bubble_engine::Engine, hz: f64, seconds: f64) -> Vec<f64> {
    run(e, seconds).chunks_exact(480).map(|c| tone(c, hz)).collect()
}

#[test]
fn the_percussion_strikes_only_when_no_other_key_is_down() {
    let mut e = engine(&plain("000000000").with(PERC_ON, 1.0));
    e.note_on(60, 1.0);
    let first = percussion(&mut e, 523.25, 0.6);
    assert!(first[2] > 0.05, "struck: {}", first[2]);
    assert!(first[55] < 0.03 * first[2], "and gone");
    e.note_on(67, 1.0);
    assert!(peak(&run(&mut e, 0.3)) < 0.03 * first[2] as f32, "a second key finds it gone");
    e.note_off(60);
    e.note_on(64, 1.0);
    assert!(peak(&run(&mut e, 0.3)) < 0.03 * first[2] as f32, "also when the first has left");
    e.note_off(64);
    e.note_off(67);
    e.note_on(60, 1.0);
    let again = percussion(&mut e, 523.25, 0.1);
    assert!((again[2] / first[2] - 1.0).abs() < 0.1, "with all keys up it is charged again");
}

#[test]
fn every_key_strikes_when_the_percussion_is_told_so() {
    let mut e = engine(&plain("000000000").with(PERC_ON, 1.0).with(PERC_EVERY, 1.0));
    e.note_on(60, 1.0);
    let first = percussion(&mut e, 523.25, 0.6);
    e.note_on(67, 1.0);
    let second = percussion(&mut e, 784.0, 0.1);
    assert!((second[2] / first[2] - 1.0).abs() < 0.12, "{} {}", second[2], first[2]);
}

#[test]
fn the_percussion_falls_to_a_tenth_in_its_time_at_the_harmonic_chosen() {
    for (decay, seconds) in [(1.0, 0.28), (0.0, 1.0)] {
        for (harmonic, hz) in [(0.0, 523.25), (1.0, 783.99)] {
            let patch = plain("000000000").with(PERC_ON, 1.0).with(PERC_DECAY, decay).with(PERC_HARMONIC, harmonic);
            let mut e = engine(&patch);
            e.note_on(60, 1.0);
            let levels = percussion(&mut e, hz, 1.6);
            let (start, end) = (3, 3 + (seconds * 100.0) as usize);
            let fell = db(levels[end] / levels[start]);
            assert!((fell + 20.0).abs() < 1.0, "decay {decay}, harmonic {harmonic}: {fell} dB");
        }
    }
}

#[test]
fn normal_percussion_pushes_the_drawbars_back_and_takes_the_highest_one_away() {
    let at = |patch: bubble_engine::Patch, hz: f64| {
        let mut e = engine(&patch);
        e.note_on(60, 1.0);
        run(&mut e, 2.5);
        tone(&run(&mut e, 0.5), hz)
    };
    let base = plain("008000008");
    let (eight, one) = (261.63, frequency(wheel_of(60, 8)));
    let without = at(base.clone(), eight);
    let normal = db(at(base.clone().with(PERC_ON, 1.0), eight) / without);
    let soft = db(at(base.clone().with(PERC_ON, 1.0).with(PERC_VOLUME, 1.0), eight) / without);
    assert!((normal + 3.0).abs() < 0.3, "{normal}");
    assert!(soft.abs() < 0.3, "{soft}");
    assert!(at(base.clone(), one) > 0.03);
    assert!(at(base.with(PERC_ON, 1.0), one) < 1e-4, "the 1' shares its contact with the percussion");
}

#[test]
fn the_vibrato_sways_about_seven_times_a_second_and_wider_at_each_depth() {
    let measure = |setting: f32| {
        let x = held(&plain("008000000").with(VIBRATO, setting), 72, 2.0);
        let s = sway(&x, frequency(wheel_of(72, 2)));
        let mut sorted = s.clone();
        sorted.sort_by(f64::total_cmp);
        // Half of what lies between the sharp and the flat stretches.
        let width = 0.5 * (sorted[sorted.len() * 9 / 10] - sorted[sorted.len() / 10]);
        let ups = s.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        (width, ups as f64 / (s.len() as f64 / 200.0))
    };
    assert!(measure(0.0).0 < 0.05);
    let (v1, v2, v3) = (measure(1.0), measure(2.0), measure(3.0));
    // Six, eleven and eighteen sections of 50 microseconds, there and back 6.87 times a second.
    for (depth, sections) in [(v1, 6.0), (v2, 11.0), (v3, 18.0)] {
        let expected = 1200.0 * (1.0 + sections * 50e-6 * 2.0 * 6.867f64).log2();
        assert!((depth.0 / expected - 1.0).abs() < 0.4, "{} cents for {expected}", depth.0);
    }
    assert!(v1.0 < 0.8 * v2.0 && v2.0 < 0.8 * v3.0, "{v1:?} {v2:?} {v3:?}");
    assert!((v3.1 - 6.87).abs() < 0.6, "{} times a second", v3.1);
}

#[test]
fn a_chorus_goes_up_and_down_in_level_where_a_vibrato_does_not() {
    let swing = |setting: f32| {
        // High up, where the delay is half a period and more.
        let x = held(&plain("000000008").with(VIBRATO, setting), 60, 1.0);
        let levels: Vec<f64> = x.chunks_exact(240).map(rms).collect();
        db(levels.iter().fold(0.0f64, |m, v| m.max(*v)) / levels.iter().fold(9.0f64, |m, v| m.min(*v)))
    };
    let (vibrato, chorus) = (swing(1.0), swing(6.0));
    assert!(chorus > 8.0 && vibrato < 3.0, "C3 {chorus} dB, V1 {vibrato} dB");
}

#[test]
fn leakage_is_the_wheels_next_door_and_only_as_much_as_asked_for() {
    let at = |leak: f32| {
        let x = held(&plain("008000000").with(LEAK, leak), 60, 1.0);
        let wheel = wheel_of(60, 2);
        [frequency(wheel + 1), frequency(wheel - 1), frequency(wheel + 48)].map(|hz| db(tone(&x, hz) / tone(&x, frequency(wheel))))
    };
    let (none, usual, all) = (at(0.0), at(0.25), at(1.0));
    for i in 0..3 {
        assert!(none[i] < -75.0, "{none:?}");
        assert!((-52.0..-34.0).contains(&usual[i]), "subtle: {usual:?}");
        assert!(all[i] > usual[i] + 10.0 && all[i] < -20.0, "{all:?}");
    }
    let mut e = engine(&plain("008000000").with(LEAK, 1.0));
    e.note_on(60, 1.0);
    run(&mut e, 0.2);
    e.note_off(60);
    run(&mut e, 0.2);
    assert!(peak(&run(&mut e, 0.1)) < 1e-6, "with no key down no contact is closed");
}
