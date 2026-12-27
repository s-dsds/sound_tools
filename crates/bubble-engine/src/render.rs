//! Whole phrases rendered offline.

use crate::{Engine, Patch};

/// A note, in beats.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderNote {
    pub key: u8,
    pub beat: f64,
    pub beats: f64,
    pub velocity: f32,
}

/// Plays `notes` at `bpm` and gives `seconds` of it, left and right. `changes` sets parameters
/// (place, value) at a beat.
pub fn render(patch: &Patch, sr: f64, notes: &[RenderNote], changes: &[(f64, usize, f32)], bpm: f64, seconds: f64) -> [Vec<f32>; 2] {
    enum Do {
        Off(u8),
        Set(usize, f32),
        On(u8, f32),
    }
    let frame = |beat: f64| (beat * 60.0 / bpm * sr).round().max(0.0) as usize;
    let frames = (seconds * sr).round().max(0.0) as usize;
    let mut events: Vec<(usize, Do)> = Vec::new();
    // Ends before changes before beginnings, where they fall on one frame.
    events.extend(notes.iter().map(|n| (frame(n.beat + n.beats), Do::Off(n.key))));
    events.extend(changes.iter().map(|c| (frame(c.0), Do::Set(c.1, c.2))));
    events.extend(notes.iter().map(|n| (frame(n.beat), Do::On(n.key, n.velocity))));
    events.sort_by_key(|e| e.0);

    let mut engine = Engine::new(sr);
    engine.values = patch.values;
    let mut out = [vec![0.0; frames], vec![0.0; frames]];
    let mut done = 0;
    for (at, event) in events {
        let until = at.clamp(done, frames);
        let [l, r] = &mut out;
        engine.process(&mut l[done..until], &mut r[done..until]);
        done = until;
        match event {
            Do::Off(key) => engine.note_off(key),
            Do::Set(index, value) => engine.values[index] = value,
            Do::On(key, velocity) => engine.note_on(key, velocity),
        }
    }
    let [l, r] = &mut out;
    engine.process(&mut l[done..], &mut r[done..]);
    out
}
