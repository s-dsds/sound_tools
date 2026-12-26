//! The tracks. Each is what a player of these plugins gets: factory presets, mostly with their own
//! patterns, and notes played by hand where a line wants to go somewhere.

mod dub;
mod funk;
mod jazz;
mod jungle;
mod ska;

use crate::band::Part;
use crate::drums::Kit;
use crate::sound::{add, fade, frames, gain, loudness, master, silence, Sound, RATE};

pub struct Track {
    pub name: &'static str,
    /// What to listen for.
    pub about: &'static str,
    pub bpm: f64,
    /// Of the finished track, in LUFS.
    pub loud: f32,
    /// The beat it begins on, which need not be the first of a bar.
    pub from: f64,
    /// The beat its last note is on, and the seconds that ring after it.
    pub to: f64,
    pub tail: f64,
    /// First beat and name of each section.
    pub sections: Vec<(f64, &'static str)>,
    /// First beat and name of each chord, for those who read along.
    pub chords: Vec<(f64, &'static str)>,
    pub kit: Kit,
    pub parts: Vec<Part>,
}

/// The ride of the kit rings on four clear tones, which under eight bars of eighths become one long
/// whistle in the way of the instruments: less of them here, and more of the wash.
const RIDE: &[(&str, f32)] = &[("ping", 0.3), ("wash", 0.75), ("decay", 1.8), ("stick", 0.65)];

pub struct Mixed {
    pub mix: Sound,
    /// The parts and, last, the drums, as loud as they are in the mix before the limiter.
    pub stems: Vec<(&'static str, Sound)>,
    /// What the preset had to be turned up or down by, in dB.
    pub gains: Vec<f32>,
    /// The most the limiter took off, in dB.
    pub limited: f32,
}

impl Track {
    pub fn all() -> Result<Vec<Track>, String> {
        let tracks = vec![jungle::track(), jazz::track(), dub::track(), ska::track(), funk::track()];
        for t in &tracks {
            t.kit.check().map_err(|e| format!("{}: {e}", t.name))?;
            t.parts.iter().try_for_each(|p| p.check()).map_err(|e| format!("{}: {e}", t.name))?;
        }
        Ok(tracks)
    }

    pub fn seconds(&self) -> f64 {
        (self.to - self.from) * 60.0 / self.bpm + self.tail
    }
    pub fn frames(&self) -> usize {
        frames(self.seconds())
    }
    pub fn seconds_at(&self, beat: f64) -> f64 {
        (beat - self.from) * 60.0 / self.bpm
    }
    /// The chord at a beat.
    pub fn chord(&self, beat: f64) -> &'static str {
        self.chords.iter().rev().find(|c| c.0 <= beat + 0.01).map_or("", |c| c.1)
    }

    /// One of its players alone: a part, or after them the drums.
    pub fn stem(&self, i: usize) -> (&'static str, Sound, f32) {
        let (label, raw, level, pan, fader) = match self.parts.get(i) {
            Some(p) => (p.label, p.render(self.from, self.frames()), p.level, p.pan, p.fader.as_slice()),
            None => ("drums", self.kit.render(self.bpm, self.from, self.frames()), self.kit.level, 0.0, [].as_slice()),
        };
        let turned = level - loudness(&raw);
        let mut stem = silence(raw[0].len());
        add(&mut stem, &raw, turned, pan);
        if !fader.is_empty() {
            for side in &mut stem {
                for (i, x) in side.iter_mut().enumerate() {
                    *x *= gain(along(fader, self.from + i as f64 / RATE * self.bpm / 60.0));
                }
            }
        }
        (label, stem, turned)
    }

    pub fn mixed(&self, stems: Vec<(&'static str, Sound, f32)>) -> Mixed {
        let mut mix = silence(self.frames());
        stems.iter().for_each(|s| add(&mut mix, &s.1, 0.0, 0.0));
        let limited = master(&mut mix, self.loud);
        fade(&mut mix, 0.0, (0.6 * self.tail).min(1.5));
        let gains = stems.iter().map(|s| s.2).collect();
        Mixed { mix, stems: stems.into_iter().map(|s| (s.0, s.1)).collect(), gains, limited }
    }
}

/// On straight lines between points; before the first and after the last it stays.
fn along(points: &[(f64, f32)], x: f64) -> f32 {
    let next = points.iter().position(|p| p.0 > x).unwrap_or(points.len());
    match (next.checked_sub(1).map(|i| points[i]), points.get(next)) {
        (Some(a), Some(b)) => a.1 + (b.1 - a.1) * ((x - a.0) / (b.0 - a.0)) as f32,
        (Some(a), None) => a.1,
        (None, Some(b)) => b.1,
        (None, None) => 0.0,
    }
}
