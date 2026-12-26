//! The tracks. Each is what a player of these plugins gets: factory presets, mostly with their own
//! patterns, and notes played by hand where a line wants to go somewhere.

mod dub;
mod funk;
mod jazz;
mod jungle;
mod ska;
mod version;

use crate::band::Part;
use crate::desk::{Effect, Strip};
use crate::drums::Drummer;
use crate::sound::{add, fade, frames, master, silence, Held, Sound};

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
    pub kit: Drummer,
    pub parts: Vec<Part>,
    pub shared: Shared,
}

/// Dubwise for more than one player.
pub enum Shared {
    Nothing,
    /// On a send, with its Drop held down: only what it adds comes back.
    Send(Effect),
    /// Behind the whole mix.
    Mix(Effect),
}

pub struct Mixed {
    pub mix: Sound,
    /// The parts and, last, the drums, as loud as they are in the mix before the limiter.
    pub strips: Vec<Strip>,
    /// What comes back from the send.
    pub back: Option<Sound>,
    pub limited: Held,
}

impl Track {
    pub fn all() -> Result<Vec<Track>, String> {
        let tracks = vec![jungle::track(), jazz::track(), dub::track(), ska::track(), funk::track(), version::track()];
        for t in &tracks {
            t.kit.check().map_err(|e| format!("{}: {e}", t.name))?;
            t.parts.iter().try_for_each(|p| p.check()).map_err(|e| format!("{}: {e}", t.name))?;
            t.shared().map_or(Ok(()), |e| e.check()).map_err(|e| format!("{}: {e}", t.name))?;
            let sent = t.kit.channel.is_sent() || t.parts.iter().any(|p| p.channel.is_sent());
            if sent != matches!(t.shared, Shared::Send(_)) {
                return Err(format!("{}: a send and an effect on it belong together", t.name));
            }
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

    pub fn shared(&self) -> Option<&Effect> {
        match &self.shared {
            Shared::Nothing => None,
            Shared::Send(e) | Shared::Mix(e) => Some(e),
        }
    }

    /// One of its players alone: a part, or after them the drums.
    pub fn strip(&self, i: usize) -> Strip {
        match self.parts.get(i) {
            Some(p) => p.strip(self.from, self.frames()),
            None => self.kit.strip(self.bpm, self.from, self.frames()),
        }
    }

    /// What all of them send, before the effect.
    pub fn sent(&self, strips: &[Strip]) -> Sound {
        let mut sent = silence(self.frames());
        let channels = self.parts.iter().map(|p| &p.channel).chain([&self.kit.channel]);
        for (channel, strip) in channels.zip(strips).filter(|(c, _)| c.is_sent()) {
            channel.send(strip, &mut sent, self.from, self.bpm);
        }
        sent
    }

    pub fn mixed(&self, strips: Vec<Strip>) -> Mixed {
        let mut mix = silence(self.frames());
        strips.iter().for_each(|s| add(&mut mix, &s.sound, 0.0, 0.0));
        let back = match &self.shared {
            Shared::Send(e) => Some(e.added(self.sent(&strips), self.from)),
            _ => None,
        };
        if let Some(back) = &back {
            add(&mut mix, back, 0.0, 0.0);
        }
        if let Shared::Mix(e) = &self.shared {
            mix = e.render(mix, self.from);
        }
        let limited = master(&mut mix, self.loud);
        fade(&mut mix, 0.0, (0.6 * self.tail).min(1.5));
        Mixed { mix, strips, back, limited }
    }
}
