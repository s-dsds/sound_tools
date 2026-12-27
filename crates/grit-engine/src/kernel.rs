//! What stands between the host's sample rate and the machine's clocks: reading the input between
//! its frames, and drawing steps between the output's frames without aliasing.
//!
//! Both use one windowed sinc (Kaiser window, see J. F. Kaiser, "Nonrecursive digital filter design
//! using the I0-sinh window function", 1974). The steps are its running sum, the band-limited step of
//! E. Brandt, "Hard sync without aliasing", ICMC 2001, here with a linear phase: a machine's staircase
//! keeps its mirror images up to the top of the host's band, and what lies above does not fold back.

/// Frames the kernel reaches to each side.
pub const HALF: usize = 16;
const TAPS: usize = 2 * HALF;
/// Rows of the tables: positions between two frames.
const RES: usize = 256;
/// Middle of the slope between what passes and what does not, as a part of the sample rate.
const CUTOFF: f64 = 0.45;
const BETA: f64 = 8.0;

/// Frames between a sound going in and coming out: reading ahead, and the steps' own lead.
pub const LATENCY: usize = TAPS;

type Row = [f32; TAPS];

pub struct Kernel {
    /// `points[g][k]`: weight of the frame `HALF - 1 - k` before the place `g / RES`.
    points: Box<[Row]>,
    /// `steps[a][k]`: what a step of height 1 still lacks `k` frames after the frame that follows it by
    /// `a / RES`.
    steps: Box<[Row]>,
}

impl Default for Kernel {
    fn default() -> Self {
        Self::new()
    }
}

impl Kernel {
    pub fn new() -> Self {
        let sinc = |x: f64| {
            let t = 2.0 * std::f64::consts::PI * CUTOFF * x;
            let s = if t.abs() < 1e-9 { 1.0 } else { t.sin() / t };
            let r = x / HALF as f64;
            2.0 * CUTOFF * s * bessel_i0(BETA * (1.0 - r * r).max(0.0).sqrt()) / bessel_i0(BETA)
        };
        let n = TAPS * RES;
        let at = |i: usize| i as f64 / RES as f64 - HALF as f64;
        let h: Vec<f64> = (0..=n).map(|i| sinc(at(i))).collect();
        // Simpson's rule on each interval: the sum ends at 1 exactly after scaling.
        let mut sum = vec![0.0; n + 1];
        for i in 0..n {
            let middle = sinc(at(i) + 0.5 / RES as f64);
            sum[i + 1] = sum[i] + (h[i] + 4.0 * middle + h[i + 1]) / (6.0 * RES as f64);
        }
        let total = sum[n];
        let points = (0..=RES)
            .map(|g| {
                let mut row: Row = std::array::from_fn(|k| h[(TAPS - 1 - k) * RES + g] as f32);
                // A constant comes out as itself at every place.
                let gain = 1.0 / row.iter().sum::<f32>();
                row.iter_mut().for_each(|w| *w *= gain);
                row
            })
            .collect();
        let steps = (0..=RES).map(|a| std::array::from_fn(|k| (sum[k * RES + a] / total - 1.0) as f32)).collect();
        Self { points, steps }
    }

    /// `frac` in 0..=1 as two rows and the blend between them.
    #[inline]
    fn rows(table: &[Row], frac: f64) -> (&Row, &Row, f32) {
        let x = frac.clamp(0.0, 1.0) * RES as f64;
        let i = (x as usize).min(RES - 1);
        (&table[i], &table[i + 1], (x - i as f64) as f32)
    }
}

fn bessel_i0(x: f64) -> f64 {
    let (mut sum, mut term, q) = (1.0, 1.0, x * x / 4.0);
    for k in 1..60 {
        term *= q / f64::from(k * k);
        sum += term;
    }
    sum
}

/// Frames of [`History`]: a jittered clock of 1 kHz looks back a whole period.
const FRAMES: usize = 1024;

/// The latest input frames of both channels, to be read at any place between them.
pub struct History {
    /// Every frame twice, [`FRAMES`] apart, so that any stretch of them lies in one piece.
    frames: Box<[[f32; 2]]>,
    at: usize,
}

impl Default for History {
    fn default() -> Self {
        Self { frames: vec![[0.0; 2]; 2 * FRAMES].into(), at: 0 }
    }
}

impl History {
    #[inline]
    pub fn push(&mut self, frame: [f32; 2]) {
        self.at = (self.at + 1) % FRAMES;
        self.frames[self.at] = frame;
        self.frames[self.at + FRAMES] = frame;
    }

    /// The input `ago` frames before the latest one, plus the [`HALF`] frames the kernel looks ahead.
    #[inline]
    pub fn read(&self, kernel: &Kernel, ago: f64) -> [f32; 2] {
        let ago = ago.clamp(0.0, (FRAMES - 2 * TAPS) as f64);
        // Counted from the place HALF + whole + 1 frames back, forward by `g`.
        let whole = ago.ceil();
        let g = whole - ago;
        let (a, b, blend) = Kernel::rows(&kernel.points, g);
        let end = self.at + FRAMES - whole as usize;
        let frames = &self.frames[end + 1 - TAPS..=end];
        // Four sums side by side, which the compiler can keep in one register each.
        let mut sums = [[0.0f32; 2]; 4];
        for ((frames, a), b) in frames.chunks_exact(4).zip(a.chunks_exact(4)).zip(b.chunks_exact(4)) {
            for k in 0..4 {
                let w = a[k] + (b[k] - a[k]) * blend;
                sums[k][0] += frames[k][0] * w;
                sums[k][1] += frames[k][1] * w;
            }
        }
        std::array::from_fn(|c| (sums[0][c] + sums[1][c]) + (sums[2][c] + sums[3][c]))
    }

    pub fn reset(&mut self) {
        self.frames.fill([0.0; 2]);
    }
}

/// Two channels that hold a value until the next step, with steps at any place between frames.
pub struct Steps {
    /// What the steps under way still lack, for this frame and the ones after it.
    ring: [[f32; 2]; TAPS],
    at: usize,
    held: [f32; 2],
}

impl Default for Steps {
    fn default() -> Self {
        Self { ring: [[0.0; 2]; TAPS], at: 0, held: [0.0; 2] }
    }
}

impl Steps {
    /// The value becomes `to`, `ago` (0..1) frames before the frame about to be taken.
    #[inline]
    pub fn step(&mut self, kernel: &Kernel, ago: f64, to: [f32; 2]) {
        if to == self.held {
            return;
        }
        let height = [to[0] - self.held[0], to[1] - self.held[1]];
        self.held = to;
        let (a, b, blend) = Kernel::rows(&kernel.steps, ago);
        let (after, before) = self.ring.split_at_mut(self.at);
        for ((slot, a), b) in before.iter_mut().chain(after).zip(a).zip(b) {
            let w = a + (b - a) * blend;
            slot[0] += height[0] * w;
            slot[1] += height[1] * w;
        }
    }

    /// The next frame.
    #[inline]
    pub fn take(&mut self) -> [f32; 2] {
        let lack = std::mem::take(&mut self.ring[self.at]);
        self.at = (self.at + 1) % TAPS;
        [self.held[0] + lack[0], self.held[1] + lack[1]]
    }

    pub fn held(&self) -> [f32; 2] {
        self.held
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    #[test]
    fn the_input_is_read_between_its_frames() {
        let kernel = Kernel::new();
        let mut history = History::default();
        let wave = |t: f64| (TAU * 0.31 * t).sin();
        for n in 0..3000 {
            history.push([wave(f64::from(n)) as f32, 1.0]);
        }
        for ago in [0.0, 0.25, 0.5, 0.999, 1.0, 7.3, 400.6] {
            let got = history.read(&kernel, ago);
            let want = wave(2999.0 - HALF as f64 - ago);
            assert!((f64::from(got[0]) - want).abs() < 1e-3, "{ago} frames ago: {} for {want}", got[0]);
            assert!((got[1] - 1.0).abs() < 1e-5, "a constant stays one");
        }
    }

    #[test]
    fn a_step_arrives_where_it_was_put_and_settles_exactly() {
        let kernel = Kernel::new();
        for ago in [0.0, 0.3, 0.9] {
            let mut steps = Steps::default();
            steps.step(&kernel, ago, [1.0, -0.5]);
            let out: Vec<[f32; 2]> = (0..80).map(|_| steps.take()).collect();
            assert!(out[0][0].abs() < 1e-3);
            assert!(out[TAPS..].iter().all(|v| *v == [1.0, -0.5]), "settled to the last bit");
            // The area missing before the step tells its time.
            let missing: f32 = out.iter().map(|v| 1.0 - v[0]).sum();
            let want = HALF as f64 - ago + 0.5;
            assert!((f64::from(missing) - want).abs() < 0.01, "{missing} for {want}");
        }
    }
}
