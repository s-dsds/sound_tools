//! A small complex FFT, only used while tables are built. Clear rather than fast: building a
//! 64-frame table takes tens of milliseconds.

use std::f64::consts::TAU;

/// A plan for one power-of-two size.
pub struct Fft {
    size: usize,
    /// `exp(-2 pi i k / size)` for the first half turn.
    twiddles: Vec<[f64; 2]>,
}

impl Fft {
    pub fn new(size: usize) -> Self {
        assert!(size.is_power_of_two(), "FFT sizes are powers of two");
        let twiddles = (0..size / 2).map(|k| (-TAU * k as f64 / size as f64).sin_cos()).map(|(s, c)| [c, s]).collect();
        Self { size, twiddles }
    }

    pub fn size(&self) -> usize {
        self.size
    }

    /// In place, not scaled. `inverse` turns the other way round.
    pub fn run(&self, data: &mut [[f64; 2]], inverse: bool) {
        let n = self.size;
        assert_eq!(data.len(), n);
        let mut j = 0;
        for i in 1..n {
            let mut bit = n >> 1;
            while j & bit != 0 {
                j ^= bit;
                bit >>= 1;
            }
            j |= bit;
            if i < j {
                data.swap(i, j);
            }
        }
        let mut half = 1;
        while half < n {
            let step = n / (2 * half);
            for block in data.chunks_exact_mut(2 * half) {
                let (low, high) = block.split_at_mut(half);
                for (k, (a, b)) in low.iter_mut().zip(high).enumerate() {
                    let [c, s] = self.twiddles[k * step];
                    let s = if inverse { -s } else { s };
                    let t = [b[0] * c - b[1] * s, b[0] * s + b[1] * c];
                    *b = [a[0] - t[0], a[1] - t[1]];
                    *a = [a[0] + t[0], a[1] + t[1]];
                }
            }
            half *= 2;
        }
    }
}

/// The harmonics of one cycle: bin `h` holds the complex amplitude of `cos(2 pi h x)`, so that a
/// cycle is `sum of re[h] * cos(2 pi h x) - im[h] * sin(2 pi h x)`. Bin 0 (the DC) is always 0.
pub fn analyse(plan: &Fft, cycle: &[f64], harmonics: usize) -> Vec<[f64; 2]> {
    let mut data: Vec<[f64; 2]> = cycle.iter().map(|v| [*v, 0.0]).collect();
    plan.run(&mut data, false);
    let scale = 2.0 / cycle.len() as f64;
    let mut out = vec![[0.0; 2]; harmonics];
    // The bin at half the size has no phase of its own, so it is left out.
    for (h, o) in out.iter_mut().enumerate().take(cycle.len() / 2).skip(1) {
        *o = [data[h][0] * scale, data[h][1] * scale];
    }
    out
}

/// The opposite of [`analyse`]: `harmonics` beyond what the size can hold are dropped.
pub fn synthesise(plan: &Fft, harmonics: &[[f64; 2]]) -> Vec<f64> {
    let n = plan.size;
    let mut data = vec![[0.0; 2]; n];
    for (h, v) in harmonics.iter().enumerate().take(n / 2).skip(1) {
        data[h] = [v[0] * 0.5, v[1] * 0.5];
        data[n - h] = [v[0] * 0.5, -v[1] * 0.5];
    }
    plan.run(&mut data, true);
    data.iter().map(|v| v[0]).collect()
}
