//! From one blow to the next on the same drum. Every blow builds the modes anew, because where the stick lands
//! says how it drives them; what they do at that moment goes over from the old bank to the new one.
//!
//! The new blow may be heard a little differently (a harder one has more of the struck spot in it), and to
//! what still rings that would be a jump. So for two milliseconds the old bank goes on beside the new one, heard
//! with the difference of the two, and fades: at the first frame everything old is heard just as before.

use super::bank::{Bank, Heard, GROUPS};
use super::lanes::LANES;
use super::{Rig, Stay};
use crate::dsp::BLOCK;

/// Seconds the difference takes to go.
const OVER: f64 = 0.002;

impl Bank {
    /// Takes the movement of `old`, mode by mode in the order they were added: for the same drum they are the
    /// same modes. One that the other bank does not have starts still.
    pub fn carry_from(&mut self, old: &Bank) {
        let used = self.used();
        for (j, group) in old.groups.iter().enumerate() {
            let to = usize::from(old.order[j]);
            if to < used {
                (self.groups[to].re, self.groups[to].im) = (group.re, group.im);
                let from = j * LANES..(j + 1) * LANES;
                self.astray[to * LANES..(to + 1) * LANES].copy_from_slice(&old.astray[from]);
            }
        }
        (self.dice, self.quarter) = (old.dice, old.quarter);
        // What there is no mode for must not ring on in a lane that was never added.
        for k in 0..used * LANES {
            if self.w[k] == 0.0 {
                let g = &mut self.groups[k / LANES];
                (g.re.0[k % LANES], g.im.0[k % LANES]) = (0.0, 0.0);
            }
        }
    }

    /// From now on the microphones get of this bank only what they would get more of it than of `new`.
    pub fn hear_beside(&mut self, new: &Bank) {
        let used = new.used();
        for (j, group) in self.groups.iter_mut().enumerate() {
            let to = usize::from(self.order[j]);
            if to < used {
                let other = &new.groups[to];
                group.near = group.near - other.near;
                group.left = group.left - other.left;
                group.right = group.right - other.right;
            }
        }
    }

    /// Whether anything in it moves.
    fn stirs(&self) -> bool {
        self.groups.iter().any(|g| (g.re * g.re + g.im * g.im).sum() > 1e-20)
    }

    #[cfg(test)]
    pub fn all_still(&self) -> bool {
        !self.stirs()
    }
}

/// Two rigs that take turns: one rings, in the other the next blow is made.
pub struct Twin {
    rigs: Box<[Rig; 2]>,
    at: usize,
    /// Frames the old one is still heard for, of how many.
    leaving: u32,
    over: u32,
}

impl Twin {
    pub fn new(sample_rate: f64) -> Self {
        let over = (OVER * sample_rate).max(8.0) as u32;
        Self { rigs: Box::new([Rig::new(sample_rate), Rig::new(sample_rate)]), at: 0, leaving: 0, over }
    }

    /// The one that rings.
    pub fn now(&mut self) -> &mut Rig {
        &mut self.rigs[self.at]
    }

    /// The other one, cleared for the next blow.
    pub fn next(&mut self, stay: Stay) -> &mut Rig {
        let rig = &mut self.rigs[1 - self.at];
        rig.bank.clear();
        rig.stay = Some(stay);
        self.leaving = 0;
        rig
    }

    /// Hands over what still rings to the one that was just made ready; `take` moves what is not in the bank.
    pub fn turn(&mut self, take: impl FnOnce(&mut Rig, &mut Rig)) {
        let [a, b] = &mut *self.rigs;
        let (old, new) = if self.at == 0 { (a, b) } else { (b, a) };
        self.at = 1 - self.at;
        if old.bank.stirs() {
            new.bank.carry_from(&old.bank);
            old.bank.hear_beside(&new.bank);
            self.leaving = self.over;
        }
        take(new, old);
    }

    /// Adds what is still heard of the old one.
    pub fn leave(&mut self, n: usize, heard: &mut Heard) {
        if self.leaving == 0 {
            return;
        }
        let old = &mut self.rigs[1 - self.at];
        let mut more = Heard::SILENT;
        old.bank.run(0..GROUPS, None, 0, n, &mut more);
        for i in 0..n.min(BLOCK) {
            let g = self.leaving as f32 / self.over as f32;
            heard.add(i, [more.near[i] * g, more.left[i] * g, more.right[i] * g]);
            self.leaving = self.leaving.saturating_sub(1);
        }
    }

    /// Nothing rings any more.
    pub fn rest(&mut self) {
        self.now().bank.clear();
        self.leaving = 0;
    }
}
