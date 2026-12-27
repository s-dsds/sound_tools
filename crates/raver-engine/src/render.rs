//! Phrases rendered offline.

use crate::engine::{Engine, Note, Who};
use crate::patch::Patch;

/// A note of an offline rendering. Times are in beats from the start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderNote {
    pub beat: f64,
    pub beats: f64,
    pub key: u8,
    /// 0..=1.
    pub velocity: f32,
}

/// Longest rendering, in seconds.
const LONGEST: f64 = 600.0;

/// An engine set up to play `patch`.
pub fn engine(patch: &Patch, sample_rate: f64) -> Engine {
    let mut engine = Engine::new(sample_rate);
    engine.set_values(&patch.values);
    engine.reset();
    engine
}

/// Plays `notes` with the song running from beat 0 at `bpm`, for `seconds`. Left and right.
pub fn render(patch: &Patch, sample_rate: f64, notes: &[RenderNote], bpm: f64, seconds: f64) -> [Vec<f32>; 2] {
    let mut engine = engine(patch, sample_rate);
    let bpm = if bpm.is_finite() { bpm.clamp(10.0, 999.0) } else { 120.0 };
    let frames = if seconds.is_finite() { (seconds.clamp(0.0, LONGEST) * engine.sample_rate()) as usize } else { 0 };
    let frame = |beat: f64| (beat.max(0.0) * 60.0 / bpm * engine.sample_rate()).round() as usize;
    // Where one note ends and the next begins at the same time, the end comes first, unless the
    // notes overlap on purpose.
    let mut events: Vec<(usize, Option<f32>, Note)> = Vec::new();
    for (i, n) in notes.iter().enumerate() {
        let note = Note { key: n.key, channel: 0, id: Some(i as u32) };
        let start = frame(n.beat);
        events.push((start, Some(n.velocity), note));
        events.push((frame(n.beat + n.beats).max(start + 1), None, note));
    }
    events.sort_by_key(|e| (e.0, e.1.is_some()));
    let (mut left, mut right) = (vec![0.0; frames], vec![0.0; frames]);
    engine.transport(bpm, Some(0.0));
    let mut done = 0;
    for (at, on, note) in events {
        let at = at.min(frames);
        engine.process(&mut left[done..at], &mut right[done..at]);
        done = at;
        match on {
            Some(velocity) => engine.note_on(note, velocity),
            None => engine.note_off(Who { key: Some(note.key), channel: None, id: note.id }),
        }
    }
    engine.process(&mut left[done..], &mut right[done..]);
    [left, right]
}
