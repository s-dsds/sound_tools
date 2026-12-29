//! Spectra of what comes out: shared by the tests and the examples.
#![allow(dead_code)]

/// Amplitude of a sine at each step of `rate / len` Hz, up to half the rate. The window leaks less than
/// 110 dB under a tone five steps away from it.
pub struct Spectrum {
    pub step: f64,
    pub levels: Vec<f64>,
}

/// The transform in place; the length is a power of two.
fn transform(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut size = 2;
    while size <= n {
        let half = size / 2;
        for k in 0..half {
            let (s, c) = (-std::f64::consts::TAU * k as f64 / size as f64).sin_cos();
            for a in (k..n).step_by(size) {
                let b = a + half;
                let (x, y) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                (re[b], im[b]) = (re[a] - x, im[a] - y);
                (re[a], im[a]) = (re[a] + x, im[a] + y);
            }
        }
        size *= 2;
    }
}

impl Spectrum {
    /// Of the first `2^n` samples of `x`, as many as there are.
    pub fn of(x: &[f32], rate: f64) -> Self {
        let len = 1 << x.len().ilog2();
        // Blackman and Harris, seven terms: side lobes under -160 dB, main lobe seven steps to each side.
        const W: [f64; 7] = [
            0.271_051_400_693_424, -0.433_297_939_234_485, 0.218_122_999_543_110, -0.065_925_446_388_031, 0.010_811_742_098_371,
            -0.000_776_584_825_226, 0.000_013_887_217_352,
        ];
        let window = |i: usize| W.iter().enumerate().map(|(k, w)| w * (std::f64::consts::TAU * (k * i) as f64 / len as f64).cos()).sum::<f64>();
        let mut re: Vec<f64> = x[..len].iter().enumerate().map(|(i, x)| f64::from(*x) * window(i)).collect();
        let mut im = vec![0.0; len];
        transform(&mut re, &mut im);
        let scale = 2.0 / (len as f64 * W[0]);
        Self { step: rate / len as f64, levels: (0..len / 2).map(|i| scale * re[i].hypot(im[i])).collect() }
    }

    /// The highest level within 7 steps of `hz`, in dB.
    pub fn at(&self, hz: f64) -> f64 {
        self.most(hz - 7.0 * self.step, hz + 7.0 * self.step)
    }

    /// The highest level between two frequencies, in dB.
    pub fn most(&self, from: f64, to: f64) -> f64 {
        let last = self.levels.len() - 1;
        let bin = |hz: f64| ((hz / self.step).round().max(0.0) as usize).min(last);
        db(self.levels[bin(from)..=bin(to)].iter().fold(0.0, |m, v| m.max(*v)))
    }

    /// The highest level under `top` Hz that is no multiple of `hz`: its frequency, and dB.
    pub fn stray(&self, hz: f64, top: f64) -> (f64, f64) {
        let mut worst = (0.0, 0.0);
        for (i, level) in self.levels.iter().enumerate() {
            let f = i as f64 * self.step;
            let off = (f - (f / hz).round() * hz).abs();
            if off > 8.0 * self.step && f < top && *level > worst.1 {
                worst = (f, *level);
            }
        }
        (worst.0, db(worst.1))
    }

    /// The mean frequency, weighted by power.
    pub fn middle(&self) -> f64 {
        let (mut sum, mut by) = (0.0, 0.0);
        for (i, level) in self.levels.iter().enumerate().filter(|(i, _)| *i as f64 * self.step > 30.0) {
            sum += level * level * i as f64 * self.step;
            by += level * level;
        }
        sum / by.max(1e-30)
    }
}

pub fn db(level: f64) -> f64 {
    20.0 * level.max(1e-12).log10()
}
