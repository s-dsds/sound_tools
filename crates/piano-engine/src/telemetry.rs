//! What the engine reports to an editor: small enough to copy, whole or not at all.

/// Points of the scope.
pub const SCOPE: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Telemetry {
    /// Keys sounding.
    pub voices: u8,
    /// Partials sounding, of all of them.
    pub partials: u16,
    /// Keys that sound: bit `key % 64` of word `key / 64`; and those whose finger is down.
    pub keys: [u64; 2],
    pub held: [u64; 2],
    /// Blows since the start: another number is another blow; the last one's key and touch.
    pub strikes: u32,
    pub key: u8,
    pub touch: f32,
    /// How far the pedal is down.
    pub pedal: f32,
    /// Highest output since the last report.
    pub peak: [f32; 2],
    /// The latest output, both sides together, beginning where it rises through nothing.
    pub scope: [f32; SCOPE],
}

impl Default for Telemetry {
    fn default() -> Self {
        Self {
            voices: 0,
            partials: 0,
            keys: [0; 2],
            held: [0; 2],
            strikes: 0,
            key: 60,
            touch: 0.0,
            pedal: 0.0,
            peak: [0.0; 2],
            scope: [0.0; SCOPE],
        }
    }
}

impl Telemetry {
    pub fn key_sounds(&self, key: u8) -> bool {
        self.keys.get(usize::from(key / 64)).is_some_and(|word| word >> (key % 64) & 1 == 1)
    }
    pub fn key_held(&self, key: u8) -> bool {
        self.held.get(usize::from(key / 64)).is_some_and(|word| word >> (key % 64) & 1 == 1)
    }
}
/// The last moments of the output.
pub(crate) struct Tape {
    past: [f32; Self::LEN],
    at: usize,
}

impl Tape {
    const LEN: usize = 4096;
    /// Frames per point of the scope.
    const EVERY: usize = 4;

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
        for i in 1..room {
            let (a, b) = (get(i - 1), get(i));
            if a < 0.0 && b >= 0.0 && b - a > best.0 {
                best = (b - a, i);
            }
        }
        std::array::from_fn(|i| get(best.1 + i * Self::EVERY))
    }
}
