//! Pitch and hold by cycles, live.

mod common;

use common::*;
use grit_engine::{Engine, Filter, Model, Settings, LATENCY};

fn fine(model: Model) -> Settings {
    Settings { model, bits: Some(16), rate: Some(28_000.0), filter: Filter::Off, ..Settings::default() }
}

#[test]
fn the_pitch_moves_by_as_many_semitones_as_asked_on_every_machine() {
    for model in Model::ALL {
        for semitones in [-12.0, -7.0, -0.5, 0.3, 5.0, 12.0] {
            let settings = Settings { pitch: semitones, cycle: 60.0, ..fine(model) };
            let got = pitch(&sine_through(settings, 440.0, 0.8, 48_000));
            let off = cents(got, 440.0 * (semitones / 12.0f64).exp2());
            // The home computer has only whole periods to choose from: 127 of them at this rate.
            let allowed = if model == Model::Micro8 { 14.0 } else { 4.0 };
            assert!(off.abs() < allowed, "{model:?} by {semitones}: {off:.1} cents off");
        }
    }
}

#[test]
fn pitching_does_not_change_how_long_things_take() {
    // A click every half second stays one every half second.
    let mut input = [vec![0.0f32; 96_000], vec![0.0f32; 96_000]];
    for channel in &mut input {
        for (n, x) in channel.iter_mut().enumerate() {
            let t = (n % 24_000) as f32 / 48_000.0;
            *x = 0.8 * (-t * 60.0).exp() * (t * 6283.0).sin();
        }
    }
    for semitones in [-5.0, 7.0] {
        let [out, _] = through(Settings { pitch: semitones, cycle: 25.0, ..fine(Model::Rack12) }, &input, &[256]);
        for hit in 1..4 {
            let part = &out[hit * 24_000 - 2_000..hit * 24_000 + 6_000];
            let loudest = (0..part.len()).max_by(|a, b| part[*a].abs().total_cmp(&part[*b].abs())).unwrap() as i64 - 2_000;
            assert!((-200..2_600).contains(&loudest), "hit {hit} at {loudest} frames from its place");
        }
    }
}

#[test]
fn a_short_cycle_rings_at_the_rate_of_its_jumps() {
    // 5 ms jumps put sidebands 200 Hz around the tone.
    let settings = Settings { pitch: 7.0, cycle: 5.0, crossfade: 0.05, ..fine(Model::Rack12) };
    let heights = Heights::of(&sine_through(settings, 1_000.0, 0.8, 1 << 15));
    let sides: Vec<f64> = (0..20).map(|k| heights.at(200.0 * f64::from(k))).collect();
    let between: Vec<f64> = (0..20).map(|k| heights.at(200.0 * f64::from(k) + 100.0)).collect();
    assert!(sides.iter().filter(|h| **h > -35.0).count() >= 12, "{sides:.0?}");
    // A jump falls on a whole step, up to half of one off, which leaves a little at the new pitch itself.
    assert!(between.iter().all(|h| *h < -30.0), "{between:.0?}");
}

/// Plays `input` with the hold on from `from` to `to`.
fn held(settings: Settings, input: &[Vec<f32>; 2], from: usize, to: usize, by_key: bool) -> Vec<f32> {
    let mut engine = Engine::new(SR);
    engine.settings = settings;
    let [mut l, mut r] = input.clone();
    let end = l.len();
    for (a, b, on) in [(0, from, false), (from, to, true), (to, end, false)] {
        match (by_key, on) {
            (true, true) => engine.note_on(60),
            (true, false) => engine.note_off(60),
            _ => engine.settings.hold = on,
        }
        for start in (a..b).step_by(256) {
            let stop = (start + 256).min(b);
            engine.process(&mut l[start..stop], &mut r[start..stop], 120.0);
        }
    }
    l
}

fn furthest(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
}

#[test]
fn holding_repeats_the_last_beat_in_time() {
    // At 48 kHz the machine's samples are the host's frames, so repeats can be laid over each other.
    let settings = Settings { rate: Some(48_000.0), crossfade: 0.0, hold_beats: 0.5, ..fine(Model::Rack12) };
    let input = music(96_000);
    let plain = through(settings, &input, &[256]);
    let eighth = 12_000;
    for by_key in [false, true] {
        let out = held(settings, &input, 40_000, 85_000, by_key);
        assert_eq!(out[..40_000], plain[0][..40_000], "nothing happens before");
        let caught = &plain[0][40_000 - eighth + LATENCY..40_000 - 100];
        for repeat in 0..3 {
            let at = 40_000 + repeat * eighth + LATENCY;
            let part = &out[at + 100..at + eighth - 100];
            assert!(furthest(&part[..eighth - 400], &caught[100..eighth - 300]) < 2e-3, "repeat {repeat}: {}", furthest(&part[..eighth - 400], &caught[100..eighth - 300]));
        }
        assert!(furthest(&out[85_000 + 400..], &plain[0][85_000 + 400..]) < 1e-3, "and afterwards the input is back");
    }
}

#[test]
fn another_length_while_holding_repeats_the_beginning_of_what_was_caught() {
    let settings = Settings { rate: Some(48_000.0), crossfade: 0.0, hold_beats: 0.5, ..fine(Model::Rack12) };
    let [mut l, mut r] = music(96_000);
    let plain = through(settings, &[l.clone(), r.clone()], &[256]);
    let mut engine = Engine::new(SR);
    // An eighth, a sixteenth of it from the second repeat on, then more than there is: it plays on to the end.
    for (a, b, hold, hold_beats) in [(0, 40_000, false, 0.5), (40_000, 52_000, true, 0.5), (52_000, 64_000, true, 0.25), (64_000, 96_000, true, 4.0)] {
        engine.settings = Settings { hold, hold_beats, ..settings };
        engine.process(&mut l[a..b], &mut r[a..b], 120.0);
    }
    let caught = &plain[0][28_000 + LATENCY..];
    let same = |at: usize, frames: usize| furthest(&l[at + LATENCY + 100..][..frames - 200], &caught[100..]);
    for (at, frames) in [(40_000, 12_000), (52_000, 6_000), (58_000, 6_000), (70_000, 12_000)] {
        assert!(same(at, frames - 200) < 2e-3, "from {at}: {}", same(at, frames - 200));
    }
}

#[test]
fn a_held_piece_stretches_without_changing_its_pitch() {
    let tone = sine(330.0, 0.8, 120_000);
    // A louder first half shows how far the piece has been played.
    let shaped: Vec<f32> = tone.iter().enumerate().map(|(n, x)| if (24_000..36_000).contains(&n) { *x } else { 0.25 * x }).collect();
    for stretch in [0.5, 2.0, 4.0] {
        let settings = Settings { stretch, cycle: 30.0, ..fine(Model::Rack12) };
        let out = held(settings, &[shaped.clone(), shaped.clone()], 48_000, 119_000, false);
        let loud = 48_000 + (12_000.0 * stretch) as usize;
        assert!(rms(&out[49_000..loud - 1_500]) > 0.45, "times {stretch}: the loud half");
        assert!(rms(&out[loud + 1_500..(loud + 4_000).min(loud + (12_000.0 * stretch) as usize)]) < 0.2, "times {stretch}: the quiet half");
        let off = cents(pitch(&out[49_000..loud - 1_500]), 330.0);
        assert!(off.abs() < 5.0, "times {stretch}: {off:.1} cents off");
    }
}

#[test]
fn letting_go_and_catching_again_at_once_does_not_click() {
    let settings = Settings { cycle: 100.0, crossfade: 0.5, hold_beats: 0.25, ..fine(Model::Rack12) };
    let tone = sine(100.0, 0.8, 60_000);
    let mut engine = Engine::new(SR);
    engine.settings = settings;
    let (mut l, mut r) = (tone.clone(), tone);
    for start in (0..60_000).step_by(300) {
        // On and off every 900 frames, long before the crossfade of 50 ms is over.
        engine.settings.hold = start > 20_000 && (start / 900) % 2 == 0;
        engine.process(&mut l[start..start + 300], &mut r[start..start + 300], 120.0);
    }
    let steepest = l.windows(2).map(|p| (p[1] - p[0]).abs()).fold(0.0, f32::max);
    // The tone itself moves by 0.0105 a frame, in steps at 28 kHz.
    assert!(steepest < 0.06, "{steepest}");
}
