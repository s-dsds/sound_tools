//! Phrases rendered offline.

use crate::clock::Song;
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

/// The tempo of a song: one, or a line from one beat to another, straight over the beats.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tempo {
    pub from: (f64, f64),
    pub to: (f64, f64),
}

impl Tempo {
    pub fn steady(bpm: f64) -> Self {
        Self { from: (0.0, bpm), to: (1.0, bpm) }
    }

    pub fn at(&self, beat: f64) -> f64 {
        let part = (beat - self.from.0) / (self.to.0 - self.from.0).max(1e-9);
        self.from.1 + (self.to.1 - self.from.1) * part.clamp(0.0, 1.0)
    }
}

/// Longest rendering, in seconds.
const LONGEST: f64 = 600.0;
/// Frames for which a host keeps one tempo on the way to another.
const HOP: usize = 64;

/// An engine set up to play `patch`.
pub fn engine(patch: &Patch, sample_rate: f64) -> Engine {
    let mut engine = Engine::new(sample_rate);
    engine.set_values(&patch.values);
    engine.reset();
    engine
}

/// Plays `notes` with the song running from beat 0 at `bpm`, for `seconds`. Left and right.
pub fn render(patch: &Patch, sample_rate: f64, notes: &[RenderNote], bpm: f64, seconds: f64) -> [Vec<f32>; 2] {
    let bpm = if bpm.is_finite() { bpm.clamp(10.0, 999.0) } else { 120.0 };
    render_through(patch, sample_rate, notes, Tempo::steady(bpm), seconds).0
}

/// The same while the tempo changes, and the beat at which each frame lies, from hop to hop.
pub fn render_through(patch: &Patch, sample_rate: f64, notes: &[RenderNote], tempo: Tempo, seconds: f64) -> ([Vec<f32>; 2], Vec<f64>) {
    let mut engine = engine(patch, sample_rate);
    let rate = engine.sample_rate();
    let frames = if seconds.is_finite() { (seconds.clamp(0.0, LONGEST) * rate) as usize } else { 0 };
    // What comes at a beat; of what comes at once, ends first.
    let mut events: Vec<(f64, Option<f32>, Note)> = Vec::new();
    for (i, n) in notes.iter().enumerate() {
        let note = Note { key: n.key, channel: 0, id: Some(i as u32) };
        events.push((n.beat, Some(n.velocity), note));
        events.push((n.beat + n.beats, None, note));
    }
    events.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.is_some().cmp(&b.1.is_some())));
    let mut events = events.into_iter().peekable();
    let (mut left, mut right) = (vec![0.0; frames], vec![0.0; frames]);
    let (mut at, mut beat, mut beats) = (0, 0.0f64, Vec::with_capacity(frames));
    while at < frames {
        let bpm = tempo.at(beat);
        let step = bpm / 60.0 / rate;
        engine.song(Song { beat: Some(beat), bpm });
        while let Some((_, on, note)) = events.next_if(|e| e.0 <= beat + 1e-4 * step) {
            match on {
                Some(velocity) => engine.note_on(note, velocity),
                None => engine.note_off(Who { key: Some(note.key), channel: None, id: note.id }),
            }
        }
        let next = events.peek().map_or(usize::MAX, |e| ((e.0 - beat) / step - 1e-4).ceil().max(1.0) as usize);
        let n = next.min(HOP).min(frames - at);
        engine.process(&mut left[at..at + n], &mut right[at..at + n]);
        beats.extend((0..n).map(|i| beat + i as f64 * step));
        beat += n as f64 * step;
        at += n;
    }
    ([left, right], beats)
}
