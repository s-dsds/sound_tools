//! Ducks set off by notes: certain where no ear is, under the tails of distorted kicks.

mod common;
use common::*;
use duck_engine::params::*;
use duck_engine::presets::find;
use duck_engine::{presets, Duck, Settings, Song};

const NOTES: f32 = 3.0;

fn one() -> Settings {
    Settings::default().with(SPLIT_ON, 0.0).with(TRIGGER, NOTES).with(LOW.back, 60.0)
}

/// What becomes of a constant while notes come in at frames, in blocks of at most `block`: the gain, moved back by
/// the latency, and how many ducks there were.
fn play(s: &Settings, notes: &[(usize, f64)], frames: usize, sr: f64, block: usize) -> (Vec<f64>, u32) {
    let mut duck = Duck::new(sr);
    duck.set(s);
    let (mut out, mut at) = (Vec::new(), 0);
    while at < frames {
        notes.iter().filter(|(frame, _)| *frame == at).for_each(|(_, velocity)| duck.note(*velocity));
        let next = notes.iter().map(|(frame, _)| *frame).filter(|frame| *frame > at).min().unwrap_or(frames);
        let n = block.min(next - at).min(frames - at);
        let (mut l, mut r) = (vec![1.0f32; n], vec![1.0f32; n]);
        duck.process(&mut l, &mut r, None, &Song::default());
        out.extend(l.iter().map(|v| f64::from(*v)));
        at += n;
    }
    (out.split_off(duck.latency()), duck.telemetry().ducks)
}

/// The first frames at the bottom.
fn bottoms(g: &[f64]) -> Vec<usize> {
    (1..g.len()).filter(|i| g[*i] == 0.0 && g[i - 1] > 0.0).collect()
}

#[test]
fn the_gain_is_down_on_the_very_frame_of_the_note_whatever_the_blocks_and_the_rate() {
    let at = [1001, 9973, 20_000, 31_234];
    let notes = at.map(|frame| (frame, 0.8));
    for sr in [44_100.0, 48_000.0, 96_000.0] {
        let (whole, ducks) = play(&one(), &notes, 48_000, sr, 48_000);
        assert_eq!((bottoms(&whole), ducks), (at.to_vec(), 4), "{sr}");
        // Three milliseconds before, nothing has moved yet.
        let fall = (0.003 * sr) as usize;
        at.iter().for_each(|at| assert!(whole[at - fall - 1] == 1.0 && whole[at - fall + 2] < 1.0));
        for block in [1, 16, 333, 1000] {
            assert!(play(&one(), &notes, 48_000, sr, block).0 == whole, "{sr}, blocks of {block}");
        }
    }
}

#[test]
fn every_note_of_a_roll_ducks_however_long_wait_is() {
    let s = one().with(LOW.back, 10.0).with(LOW.stay, 2.0).with(WAIT, 500.0);
    // 1/32 at 200 beats a minute, and faster still.
    for apart in [1800, 960] {
        let notes: Vec<(usize, f64)> = (1..=12).map(|i| (i * apart, 1.0)).collect();
        let (g, ducks) = play(&s, &notes, 14 * apart, SR, 512);
        assert_eq!((bottoms(&g), ducks), (notes.iter().map(|n| n.0).collect(), 12));
    }
}

#[test]
fn only_with_trigger_on_notes_do_they_count_and_then_nothing_else_does() {
    let mut key = vec![0.0; 48_000];
    put(&mut key, 12_000, &kick(0.0, 0.1, SR));
    let ducks = |trigger: f32| {
        let mut duck = Duck::new(SR);
        duck.set(&one().with(TRIGGER, trigger));
        for at in 0..3 {
            duck.note(1.0);
            let part = &key[at * 16_000..][..16_000];
            let (mut l, mut r) = (vec![0.0; 16_000], vec![0.0; 16_000]);
            duck.process(&mut l, &mut r, Some([part, part]), &Song { beat: Some(at as f64 * 2.0 / 3.0), tempo: 120.0 });
        }
        duck.telemetry().ducks
    };
    // One kick, two beats of which the second is not that kick, three notes.
    assert_eq!([0.0, 1.0, 2.0, NOTES].map(ducks), [1, 2, 3, 3]);
}

#[test]
fn velocity_changes_nothing_until_by_level_is_up() {
    let lowest = |by_level: f32, velocity: f64| {
        let s = one().with(LOW.depth, 20.0).with(BY_LEVEL, by_level);
        let (g, _) = play(&s, &[(5000, velocity)], 12_000, SR, 256);
        db(g.iter().fold(1.0, |m, v| m.min(*v)))
    };
    for (by_level, velocity, depth) in [(0.0, 0.1, 20.0), (0.0, 1.0, 20.0), (1.0, 1.0, 20.0), (1.0, 0.5, 10.0), (0.5, 0.5, 15.0), (1.0, 0.0, 0.0)] {
        let found = -lowest(by_level, velocity);
        assert!((found - depth).abs() < 0.001, "{by_level} at {velocity}: {found} dB");
    }
}

#[test]
fn notes_struck_together_are_one_duck_there_for_the_first_and_as_deep_as_the_hardest() {
    let s = one().with(LOW.depth, 20.0).with(BY_LEVEL, 1.0);
    let (alone, _) = play(&s, &[(5000, 0.9)], 12_000, SR, 256);
    // A chord, and three hits of a flam within two milliseconds.
    for others in [[(5000, 0.3), (5000, 0.9), (5000, 0.5)], [(5000, 0.3), (5040, 0.9), (5090, 0.1)]] {
        let (g, ducks) = play(&s, &others, 12_000, SR, 256);
        assert!(ducks == 1 && g == alone, "{others:?}: {ducks}");
    }
}

#[test]
fn a_start_over_forgets_a_note_that_was_waiting() {
    let mut duck = Duck::new(SR);
    duck.set(&one());
    duck.note(1.0);
    duck.reset();
    let (mut l, mut r) = (vec![1.0; 4000], vec![1.0; 4000]);
    duck.process(&mut l, &mut r, None, &Song::default());
    assert!(l[duck.latency()..].iter().all(|v| *v == 1.0));
}

#[test]
fn the_sounds_for_notes_need_no_cable_to_the_key() {
    let all: Vec<_> = presets().iter().filter(|p| p.settings().choice(TRIGGER) == NOTES as usize).collect();
    assert_eq!(all.iter().map(|p| p.name).collect::<Vec<_>>(), ["Hard Kick by Notes", "Fast Hard Kick by Notes", "Soft Notes Duck Less"]);
    assert!(all.iter().all(|p| p.group == "By Notes" && find(p.name).is_some()));
    // The second is back in time for eighths at 200: 150 ms.
    let notes: Vec<(usize, f64)> = (1..=12).map(|i| (i * 7200, 1.0)).collect();
    let (g, _) = play(&all[1].settings().with(SPLIT_ON, 0.0), &notes, 100_000, SR, 512);
    for (at, _) in &notes[1..] {
        assert!(g[*at] == 0.0 && g[at - 150] == 1.0, "{at}: {} {}", g[*at], g[at - 150]);
    }
}
