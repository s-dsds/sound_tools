//! Sounds rendered offline.

use crate::engine::Engine;
use crate::patch::Patch;

/// A note of an offline rendering. Times are in beats from the start. Style keys and right hand
/// keys are notes like all others, and so are [`WHEEL`] and [`PRESSURE`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderNote {
    pub beat: f64,
    pub beats: f64,
    pub key: u8,
    /// 0..=1.
    pub velocity: f32,
}

/// As the `key` of a note, moves the wheel or the pressure to its velocity, and back to 0 at its end.
pub const WHEEL: u8 = 128;
pub const PRESSURE: u8 = 129;
/// As the `key` of a note, bends the pitch: velocity 0 all the way down, 0.5 not at all.
pub const BEND: u8 = 130;

impl RenderNote {
    pub const fn new(beat: f64, beats: f64, key: u8, velocity: f32) -> Self {
        Self { beat, beats, key, velocity }
    }
}

/// Longest rendering, in seconds.
const LONGEST: f64 = 600.0;
const BLOCK: usize = 512;

/// An engine set up to play `patch`.
pub fn engine(patch: &Patch, sample_rate: f64) -> Engine {
    let mut engine = Engine::new(patch.kind, sample_rate, BLOCK);
    engine.set_grooves(&patch.grooves);
    engine.set_values(&patch.values);
    // Or its pickups would still glide there during the first note.
    engine.reset();
    engine
}

/// Plays `notes` with the song running from beat 0 at `bpm`, for `seconds`. Left and right.
pub fn render(patch: &Patch, sample_rate: f64, notes: &[RenderNote], bpm: f64, seconds: f64) -> [Vec<f32>; 2] {
    let mut engine = engine(patch, sample_rate);
    let sr = engine.sample_rate();
    let bpm = if bpm.is_finite() { bpm.clamp(10.0, 999.0) } else { 120.0 };
    let frames = if seconds.is_finite() { (seconds.clamp(0.0, LONGEST) * sr) as usize } else { 0 };
    let frame = |beat: f64| (beat.max(0.0) * 60.0 / bpm * sr).round() as usize;
    // Where one note ends and the next begins at the same time, the end comes first; a note
    // shorter than a frame still starts before it ends.
    let mut events: Vec<(usize, bool, u8, f32)> = Vec::with_capacity(2 * notes.len());
    for n in notes {
        let start = frame(n.beat);
        events.push((start, true, n.key, n.velocity));
        events.push((frame(n.beat + n.beats).max(start + 1), false, n.key, 0.0));
    }
    events.sort_by_key(|e| (e.0, e.1));
    let (mut left, mut right) = (vec![0.0; frames], vec![0.0; frames]);
    engine.transport(bpm, Some(0.0));
    let mut done = 0;
    for (at, on, key, value) in events {
        let at = at.min(frames);
        engine.process(&mut left[done..at], &mut right[done..at]);
        done = at;
        match key {
            WHEEL => engine.mod_wheel(value),
            PRESSURE => engine.pressure(value),
            BEND => engine.pitch_bend(if on { 2.0 * value - 1.0 } else { 0.0 }),
            _ if on => engine.note_on(key, value),
            _ => engine.note_off(key),
        }
    }
    engine.process(&mut left[done..], &mut right[done..]);
    [left, right]
}
