//! Ducks on the beat of the song.

mod common;
use common::*;
use duck_engine::params::*;
use duck_engine::{Duck, Settings, Song};

fn one() -> Settings {
    Settings::default().with(SPLIT_ON, 0.0).with(TRIGGER, 1.0).with(LOW.back, 60.0)
}

/// Plays a constant through a song given as (tempo, frames) pieces that begins at `beat`, in blocks of at most
/// `block` frames, and returns the gain, moved back by the latency. The host says where it is as whole numbers.
fn song(s: &Settings, beat: f64, pieces: &[(f64, usize)], block: usize) -> Vec<f64> {
    let mut duck = Duck::new(SR);
    duck.set(s);
    let (mut out, mut beat) = (Vec::new(), beat);
    for (tempo, frames) in pieces {
        let mut at = 0;
        while at < *frames {
            let n = block.min(frames - at);
            let (mut l, mut r) = (vec![1.0f32; n], vec![1.0f32; n]);
            let told = ((beat + at as f64 * tempo / 60.0 / SR) * (1u64 << 31) as f64).round() / (1u64 << 31) as f64;
            duck.process(&mut l, &mut r, None, &Song { beat: Some(told), tempo: *tempo });
            out.extend(l.iter().map(|v| f64::from(*v)));
            at += n;
        }
        beat += *frames as f64 * tempo / 60.0 / SR;
    }
    out.split_off(duck.latency())
}

/// The first frames at the bottom.
fn bottoms(g: &[f64]) -> Vec<usize> {
    let mut all: Vec<usize> = (1..g.len()).filter(|i| g[*i] == 0.0 && g[i - 1] > 0.0).collect();
    if g[0] == 0.0 {
        all.insert(0, 0);
    }
    all
}

#[test]
fn at_174_the_gain_is_down_on_the_very_frame_of_every_beat_for_64_bars() {
    let beats = 256;
    let frames = (f64::from(beats) * 60.0 * SR / 174.0) as usize;
    for block in [64, 333, 4096] {
        let g = song(&one(), 0.0, &[(174.0, frames)], block);
        let found = bottoms(&g);
        assert_eq!(found.len(), beats as usize);
        for (i, at) in found.iter().enumerate() {
            assert_eq!(*at, (i as f64 * 60.0 * SR / 174.0 - 1e-3).ceil().max(0.0) as usize, "beat {i}");
        }
    }
}

#[test]
fn after_a_jump_the_ducks_are_on_the_beat_at_once() {
    let mut duck = Duck::new(SR);
    duck.set(&one());
    let late = duck.latency();
    let mut out = Vec::new();
    // Two seconds from beat 0, then on from beat 9.75, at 120: the next beat comes 6000 frames later.
    for (beat, frames) in [(0.0, 96_000), (9.75, 48_000)] {
        let (mut l, mut r) = (vec![1.0f32; frames], vec![1.0f32; frames]);
        duck.process(&mut l, &mut r, None, &Song { beat: Some(beat), tempo: 120.0 });
        out.extend(l.iter().map(|v| f64::from(*v)));
    }
    let g = out.split_off(late);
    assert_eq!(bottoms(&g), [0, 24_000, 48_000, 72_000, 96_000 + 6000, 96_000 + 30_000]);
}

#[test]
fn through_a_tempo_ramp_the_ducks_stay_on_the_beat_and_lengths_in_beats_follow() {
    // From 145 to 200 as a sequencer draws it: another tempo every 64 frames.
    let pieces: Vec<(f64, usize)> = (0..6000).map(|i| (145.0 + 55.0 * f64::from(i) / 6000.0, 64)).collect();
    let mut beat = 0.0;
    let mut place = Vec::new();
    for (tempo, frames) in &pieces {
        for i in 0..*frames {
            place.push(beat + i as f64 * tempo / 60.0 / SR);
        }
        beat += *frames as f64 * tempo / 60.0 / SR;
    }
    let s = one().with(LENGTHS, 1.0).with(LOW.stay_beats, 0.25).with(LOW.back_beats, 0.5);
    let g = song(&s, 0.0, &pieces, 64);
    let found = bottoms(&g);
    let on: Vec<usize> = (1..place.len()).filter(|i| place[*i].floor() > place[i - 1].floor()).collect();
    println!("{} beats from 145 to 200", on.len());
    assert!(on.len() >= 20);
    for (at, want) in found[1..].iter().zip(&on) {
        assert!(at.abs_diff(*want) <= 1, "{at} for {want}");
    }
    // Open again three quarters of a beat after the bottom, wherever in the ramp it is.
    let late = Duck::new(SR).latency();
    for at in &found[1..found.len() - 1] {
        let open = (*at..).find(|i| g[*i] == 1.0).unwrap();
        // The lengths run with the tempo that is there while the sound comes out.
        let took = place[open + late] - place[at + late];
        assert!((took - 0.75).abs() < 0.001, "{took}");
    }
}

#[test]
fn every_and_shift_choose_the_beats() {
    let count = |every: f32| bottoms(&song(&one().with(EVERY, every).with(LOW.back, 20.0).with(LOW.stay, 5.0), 0.0, &[(120.0, 192_000 - 1000)], 512)).len();
    assert_eq!([0.0, 1.0, 2.0, 3.0, 4.0, 5.0].map(count), [32, 24, 16, 8, 4, 2]);
    let shifted = bottoms(&song(&one().with(EVERY, 4.0).with(SHIFT, 4.0), 0.0, &[(120.0, 100_000)], 512));
    assert_eq!(shifted, [24_000, 72_000]);
}

#[test]
fn a_song_that_stands_still_does_not_duck_and_both_hears_the_key_too() {
    let g = gain_curve(&one(), 48_000, None, None, SR);
    assert!(g.iter().all(|v| *v == 1.0));
    let mut key = vec![0.0; 96_000];
    put(&mut key, 0, &kick(0.0, 0.05, SR));
    put(&mut key, 36_000, &kick(0.0, 0.05, SR));
    let ducks = |trigger: f32| {
        let mut duck = Duck::new(SR);
        run_with(&mut duck, &one().with(TRIGGER, trigger), &same(vec![0.0; 96_000]), Some(&key), Some(120.0), SR, 512);
        duck.telemetry().ducks
    };
    // Four beats; two kicks, of which the first is on a beat and counts once.
    assert_eq!([0.0, 1.0, 2.0].map(ducks), [2, 4, 5]);
}
