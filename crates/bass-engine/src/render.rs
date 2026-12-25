//! Sounds rendered offline.

use crate::engine::Engine;
use crate::patch::Patch;
use crate::program::Program;
use std::sync::Arc;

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
/// Frames between two looks at whether to stop. Whole blocks, so that looking changes nothing.
const PIECE: usize = 8 * BLOCK;
const BLOCK: usize = 512;

/// An engine set up to play `patch`.
pub fn engine(patch: &Patch, sample_rate: f64) -> Engine {
    let mut engine = Engine::new(sample_rate, BLOCK);
    engine.values = patch.values;
    drop(engine.set_program(Arc::new(Program::new(patch))));
    engine
}

/// Plays `notes` with the song running from beat 0 at `bpm`, for `seconds`. Left and right.
/// The rate keys work as they do live.
pub fn render(patch: &Patch, sample_rate: f64, notes: &[RenderNote], bpm: f64, seconds: f64) -> [Vec<f32>; 2] {
    render_unless(patch, sample_rate, notes, bpm, seconds, &|| false).unwrap_or_default()
}

/// The same, given up (None) soon after `stop` says so.
pub fn render_unless(
    patch: &Patch,
    sample_rate: f64,
    notes: &[RenderNote],
    bpm: f64,
    seconds: f64,
    stop: &dyn Fn() -> bool,
) -> Option<[Vec<f32>; 2]> {
    let mut engine = engine(patch, sample_rate);
    let sr = engine.sample_rate();
    let bpm = if bpm.is_finite() { bpm.clamp(10.0, 999.0) } else { 120.0 };
    let frames = if seconds.is_finite() { (seconds.clamp(0.0, LONGEST) * sr) as usize } else { 0 };
    let frame = |beat: f64| (beat.max(0.0) * 60.0 / bpm * sr).round() as usize;
    // Where one note ends and the next begins at the same time, the end comes first; a note
    // shorter than a frame still starts before it ends.
    let mut events: Vec<(usize, Option<f32>, u8)> = Vec::new();
    for n in notes {
        let start = frame(n.beat);
        events.push((start, Some(n.velocity), n.key));
        events.push((frame(n.beat + n.beats).max(start + 1), None, n.key));
    }
    events.sort_by_key(|e| (e.0, e.1.is_some()));
    let (mut left, mut right) = (vec![0.0; frames], vec![0.0; frames]);
    let mut done = 0;
    let mut play = |engine: &mut Engine, from: usize, to: usize| {
        left[from..to].chunks_mut(PIECE).zip(right[from..to].chunks_mut(PIECE)).all(|(l, r)| {
            engine.process(l, r);
            !stop()
        })
    };
    engine.transport(bpm, Some(0.0));
    for (at, on, key) in events {
        let at = at.min(frames);
        if !play(&mut engine, done, at) {
            return None;
        }
        done = at;
        match on {
            Some(velocity) => engine.note_on(key, velocity),
            None => engine.note_off(key),
        }
    }
    play(&mut engine, done, frames).then_some([left, right])
}
