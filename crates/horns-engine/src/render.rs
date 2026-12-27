//! Phrases rendered offline.

use crate::engine::Engine;
use crate::params::Articulation;
use crate::patch::Patch;

/// A note of an offline rendering. Times are in beats from the start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderNote {
    pub beat: f64,
    pub beats: f64,
    pub key: u8,
    /// 0..=1.
    pub velocity: f32,
    /// None: as the patch says.
    pub how: Option<Articulation>,
}

impl RenderNote {
    pub fn new(beat: f64, beats: f64, key: u8, velocity: f32) -> Self {
        Self { beat, beats, key, velocity, how: None }
    }

    pub fn played(self, how: Articulation) -> Self {
        Self { how: Some(how), ..self }
    }
}

/// Longest rendering, in seconds.
const LONGEST: f64 = 600.0;

/// An engine set up to play `patch`.
pub fn engine(patch: &Patch, sample_rate: f64) -> Engine {
    let mut engine = Engine::new(sample_rate);
    engine.values = patch.values;
    engine
}

/// Plays `notes` at `bpm` for `seconds`. Left and right.
pub fn render(patch: &Patch, sample_rate: f64, notes: &[RenderNote], bpm: f64, seconds: f64) -> [Vec<f32>; 2] {
    let mut engine = engine(patch, sample_rate);
    let sr = engine.sample_rate();
    let bpm = if bpm.is_finite() { bpm.clamp(10.0, 999.0) } else { 120.0 };
    let frames = if seconds.is_finite() { (seconds.clamp(0.0, LONGEST) * sr) as usize } else { 0 };
    let frame = |beat: f64| (beat.max(0.0) * 60.0 / bpm * sr).round() as usize;
    // Where one note ends and the next begins at the same time, the end comes first; a slur is
    // written as notes that overlap.
    let mut events: Vec<(usize, Option<&RenderNote>, u8)> = Vec::new();
    for n in notes {
        let start = frame(n.beat);
        events.push((start, Some(n), n.key));
        events.push((frame(n.beat + n.beats).max(start + 1), None, n.key));
    }
    events.sort_by_key(|e| (e.0, e.1.is_some()));
    let (mut left, mut right) = (vec![0.0; frames], vec![0.0; frames]);
    let mut done = 0;
    for (at, on, key) in events {
        let at = at.min(frames);
        engine.process(&mut left[done..at], &mut right[done..at]);
        done = at;
        match on {
            Some(RenderNote { velocity, how: Some(how), .. }) => engine.note_on_with(key, *velocity, *how),
            Some(n) => engine.note_on(key, n.velocity),
            None => engine.note_off(key),
        }
    }
    engine.process(&mut left[done..], &mut right[done..]);
    [left, right]
}
