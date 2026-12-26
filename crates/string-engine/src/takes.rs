//! Takes: the same playing and the same patterns, recorded another way.
//!
//! Every factory sound of an instrument is there in each of its takes, under the same name and at the same
//! place. A take is mostly another starting point (`starts` in `params.rs` and in `rig/words.rs`), and a few
//! words where one sound needs them (`only` in `presets/`). A patch knows its take and the factory sound it
//! came from, so it can be moved to another one after it has been worked on: [`Patch::in_take`].

mod boards;

use crate::kind::Kind;
use crate::params::{self, master, MASTER};
use crate::patch::Patch;
use crate::presets::factory_takes;

/// One way of recording an instrument.
#[derive(Debug, PartialEq, Eq)]
pub struct Take {
    /// Stable, for files.
    pub key: &'static str,
    pub name: &'static str,
    /// One sentence for a tooltip.
    pub about: &'static str,
}

const fn take(key: &'static str, name: &'static str, about: &'static str) -> Take {
    Take { key, name, about }
}

/// The first of each is what is loaded. Lists only grow at their end.
const GUITARS: [Take; 2] = [
    take("bright", "Bright", "Fresh speakers and a quick, clean machine: the pick, the wood and the wire."),
    take("worn", "Worn", "Old strings, soft speakers and a slow, full tape: round and close."),
];
const UPRIGHT: [Take; 3] = [
    take("deep", "Deep", "A good microphone right in front of a big box: weight, air and the flesh of the finger."),
    take("pickup", "Pickup", "Mostly the pickup under the bridge: long, even notes and a singing middle."),
    take("open", "Open Mic", "A microphone a little further off and a quiet amp under it: wood, growl and fingers."),
];
const ROOTS: [Take; 2] = [
    take("round", "Round", "The thumb over the neck, old flat strings on foam, straight into the desk and onto slow tape."),
    take("wood", "Wood", "Fingers half way to the bridge and a valve amp that is driven: every note has its edge."),
];

impl Kind {
    /// Its takes; the first is what is loaded.
    pub const fn takes(self) -> &'static [Take] {
        match self {
            Kind::Upright => &UPRIGHT,
            Kind::Offbeat | Kind::Wacka => &GUITARS,
            Kind::Roots => &ROOTS,
            Kind::Dubwise => &[],
        }
    }
    /// The take that is what every sound was before there were any.
    pub const fn take_before(self) -> usize {
        match self {
            Kind::Upright => 2,
            Kind::Offbeat | Kind::Wacka | Kind::Roots => 1,
            Kind::Dubwise => 0,
        }
    }
    /// Place of a take by its key.
    pub fn take_named(self, key: &str) -> Option<usize> {
        self.takes().iter().position(|t| t.key == key)
    }
}

/// A factory sound in one of its takes: `index` as in [`crate::factory_patches`]. Takes that do not exist are
/// the last. Built on first use, not for the audio thread.
///
/// # Panics
/// If there is no such sound.
pub fn factory_take(kind: Kind, index: usize, take: usize) -> &'static Patch {
    let takes = factory_takes(kind);
    &takes[take.min(takes.len() - 1)][index]
}

/// Place of the factory sound a patch came from, if it is known.
pub fn origin(patch: &Patch) -> Option<usize> {
    let name = patch.origin.as_str();
    crate::factory_patches(patch.kind).iter().position(|p| !name.is_empty() && p.name == name)
}

impl Patch {
    /// The same sound in another take; None if there is no such take, or nobody knows which factory sound this
    /// once was.
    ///
    /// Only what differs between the two takes changes. Patterns, playing, the name, and all that has been
    /// turned, plugged in or taken out by hand and is the same in both stays. The volume keeps its distance
    /// from that of the factory sound, as each take has its own.
    pub fn in_take(&self, take: usize) -> Option<Patch> {
        if take >= self.kind.takes().len() {
            return None;
        }
        let index = origin(self)?;
        let [from, to] = [usize::from(self.take), take].map(|t| factory_take(self.kind, index, t));
        let mut new = self.clone();
        new.take = take as u8;
        if take == usize::from(self.take) {
            return Some(new);
        }
        let board = boards::merged(&self.board(), &from.board(), &to.board());
        for &i in params::exposed(self.kind).iter().filter(|i| params::boxed(**i).is_none()) {
            if from.values[i] != to.values[i] {
                let spec = &params::table(self.kind)[i].spec;
                let volume = i == MASTER.at(master::VOLUME);
                new.values[i] = spec.sanitize(if volume { to.values[i] + (self.values[i] - from.values[i]) } else { to.values[i] });
            }
        }
        new.set_board(&board);
        Some(new)
    }
}

#[cfg(test)]
mod tests;
