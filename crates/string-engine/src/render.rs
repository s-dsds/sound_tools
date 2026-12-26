//! Sounds rendered offline.

use crate::engine::Engine;
use crate::params::{index_of, table};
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
    engine.load(patch);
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

/// Somebody turns something while an effect is at work: from `at` seconds on the parameter with this key has
/// this value, in the units of its table.
#[derive(Clone, Debug, PartialEq)]
pub struct Move {
    pub at: f64,
    pub key: String,
    pub value: f32,
}

impl Move {
    pub fn new(at: f64, key: &str, value: f32) -> Self {
        Self { at, key: key.to_owned(), value }
    }
}

/// Sends `input` through the effect `patch`, with the song running from beat 0 at `bpm`, for `seconds`; the
/// input may end before. What comes out is moved back by the effect's latency, as a host would do.
///
/// # Panics
/// If there is no parameter for a move.
pub fn effect(patch: &Patch, sample_rate: f64, input: [&[f32]; 2], bpm: f64, moves: &[Move], seconds: f64) -> [Vec<f32>; 2] {
    let mut engine = engine(patch, sample_rate);
    let (sr, late) = (engine.sample_rate(), engine.latency());
    let frames = if seconds.is_finite() { (seconds.clamp(0.0, LONGEST) * sr) as usize } else { 0 };
    let mut out = input.map(|x| {
        let mut x = x[..x.len().min(frames)].to_vec();
        x.resize(frames + late, 0.0);
        x
    });
    let mut moves: Vec<&Move> = moves.iter().collect();
    moves.sort_by(|a, b| a.at.total_cmp(&b.at));
    engine.transport(if bpm.is_finite() { bpm.clamp(10.0, 999.0) } else { 120.0 }, Some(0.0));
    let (mut values, mut done) = (patch.values, 0);
    let mut run = |engine: &mut Engine, to: usize| {
        let [l, r] = &mut out;
        engine.process(&mut l[done..to], &mut r[done..to]);
        done = to;
    };
    for m in moves {
        let i = index_of(&m.key).unwrap_or_else(|| panic!("no parameter {:?}", m.key));
        run(&mut engine, ((m.at.max(0.0) * sr) as usize).min(frames));
        values[i] = table(patch.kind)[i].spec.sanitize(m.value);
        engine.set_values(&values);
    }
    run(&mut engine, frames + late);
    for x in &mut out {
        x.drain(..late);
    }
    out
}
