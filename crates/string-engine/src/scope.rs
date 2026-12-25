//! Pictures of the output for the editor.

use crate::rack::Mono;
use crate::telemetry::SCOPE;

/// Cycles of the note in a picture.
const CYCLES: f32 = 2.0;

/// Takes pictures of the output one after the other. Each begins where the newest note begins a
/// cycle, so a note that is held stands still.
pub struct Scope {
    sample_rate: f32,
    shown: [f32; SCOPE],
    next: [f32; SCOPE],
    /// Points of `next` that are there, and where in it the last sample was.
    taken: usize,
    at: f32,
    last: f32,
    phase: f32,
}

impl Scope {
    pub fn new(sample_rate: f64) -> Self {
        Self { sample_rate: sample_rate as f32, shown: [0.0; SCOPE], next: [0.0; SCOPE], taken: SCOPE, at: 0.0, last: 0.0, phase: 0.0 }
    }

    pub fn clear(&mut self) {
        *self = Self::new(self.sample_rate.into());
    }

    pub fn picture(&self) -> &[f32; SCOPE] {
        &self.shown
    }

    /// The next step of the output, with a note of `hz` in it.
    pub fn write(&mut self, hz: f32, out: &[Mono; 2]) {
        let cycle = hz.clamp(16.0, 2000.0) / self.sample_rate;
        let points = SCOPE as f32 * cycle / CYCLES;
        for (l, r) in out[0].iter().zip(&out[1]) {
            let x = 0.5 * (l + r);
            self.phase += cycle;
            if self.phase >= 1.0 {
                self.phase = self.phase.fract();
                if self.taken == SCOPE {
                    (self.taken, self.at, self.last) = (0, 0.0, x);
                }
            }
            if self.taken == SCOPE {
                continue;
            }
            let to = self.at + points;
            while self.taken < SCOPE && self.taken as f32 <= to {
                let u = (self.taken as f32 - self.at) / points;
                self.next[self.taken] = self.last + (x - self.last) * u;
                self.taken += 1;
            }
            (self.at, self.last) = (to, x);
            if self.taken == SCOPE {
                self.shown = self.next;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rack::STEP;

    #[test]
    fn a_held_note_stands_still() {
        let mut scope = Scope::new(48_000.0);
        let mut pictures = Vec::new();
        for step in 0..3000 {
            let tone: Mono = std::array::from_fn(|i| ((step * STEP + i) as f32 * 100.0 / 48_000.0 * std::f32::consts::TAU).sin());
            scope.write(100.0, &[tone, tone]);
            if step > 1000 && step % 500 == 0 {
                pictures.push(*scope.picture());
            }
        }
        for p in &pictures[1..] {
            assert!(p.iter().zip(&pictures[0]).all(|(a, b)| (a - b).abs() < 0.1));
        }
        let crossings = pictures[0].windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        assert!((1..=2).contains(&crossings), "two cycles: {crossings}");
    }
}
