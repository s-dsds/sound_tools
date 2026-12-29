//! What the engine reports to an editor: small enough to copy, whole or not at all.

/// Points of the scope.
pub const SCOPE: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Telemetry {
    /// The key that sounds.
    pub key: Option<u8>,
    /// How far it is on its way, 0..=1.
    pub progress: f32,
    /// Beats to its end; 0 for a hit.
    pub beats_left: f32,
    /// Highest output since the last report.
    pub peak: [f32; 2],
    /// The latest output, both sides together, beginning where it rises through nothing.
    pub scope: [f32; SCOPE],
}

impl Default for Telemetry {
    fn default() -> Self {
        Self { key: None, progress: 0.0, beats_left: 0.0, peak: [0.0; 2], scope: [0.0; SCOPE] }
    }
}

/// The last moments of the output.
pub(crate) struct Tape {
    past: [f32; Self::LEN],
    at: usize,
}

impl Tape {
    const LEN: usize = 8192;
    /// Frames per point of the scope: two turns of a low sine fit.
    const EVERY: usize = 8;

    pub fn new() -> Self {
        Self { past: [0.0; Self::LEN], at: 0 }
    }

    pub fn write(&mut self, left: &[f32], right: &[f32]) {
        for (l, r) in left.iter().zip(right) {
            self.past[self.at] = 0.5 * (l + r);
            self.at = (self.at + 1) % Self::LEN;
        }
    }

    pub fn clear(&mut self) {
        self.past = [0.0; Self::LEN];
    }

    pub fn scope(&self) -> [f32; SCOPE] {
        let get = |i: usize| self.past[(self.at + i) % Self::LEN];
        let room = Self::LEN - SCOPE * Self::EVERY;
        // The steepest way up, so that a rich wave stands still too.
        let mut best = (0.0, room);
        for i in room / 2..room {
            let (a, b) = (get(i - 1), get(i));
            if a < 0.0 && b >= 0.0 && b - a > best.0 {
                best = (b - a, i);
            }
        }
        std::array::from_fn(|i| get(best.1 + i * Self::EVERY))
    }
}
