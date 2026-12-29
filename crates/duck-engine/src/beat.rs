//! When the grid of the song comes round.

/// Part of a frame by which a line may be missed and still counts as on it: larger than the rounding of beats
/// that come from a host as whole numbers.
const SLACK: f64 = 1e-3;
/// Where the song is may differ by this many beats from where it was expected before it counts as a jump.
const JUMP: f64 = 1e-3;

/// Follows the song and says at which frames a line of the grid falls.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Grid {
    /// Where the next frame should be, and the line that comes next.
    next: Option<(f64, f64)>,
    /// What the line was counted with.
    every: f64,
    shift: f64,
}

impl Grid {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// A frame of a playing song at `beat`, moving by `step` beats a frame. True on the first frame that is not
    /// before a line.
    #[inline]
    pub fn frame(&mut self, beat: f64, step: f64, every: f64, shift: f64) -> bool {
        let slack = SLACK * step;
        let line = match self.next {
            Some((expected, line)) if (beat - expected).abs() < JUMP.max(2.0 * step) && self.every == every && self.shift == shift => line,
            _ => {
                (self.every, self.shift) = (every, shift);
                // The first line from here on. One that lies within the frame that has just begun counts.
                ((beat - step + slack - shift) / every).floor() * every + every + shift
            }
        };
        let hit = beat >= line - slack;
        // Counted anew from the whole numbers, so that nothing adds up over a long song.
        let after = if hit { (((line - shift) / every).round() + 1.0) * every + shift } else { line };
        self.next = Some((beat + step, after));
        hit
    }

    /// The song stands still.
    pub fn stop(&mut self) {
        self.next = None;
    }
}
