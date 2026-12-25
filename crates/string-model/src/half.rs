//! Down from twice the host's rate: two chains of allpasses, half a sample apart. Hardly any
//! delay, which matters more here than a straight phase near 20 kHz.

/// Coefficients of an elliptic half-band: flat to 0.208 of the rate it runs at (20 kHz of 96), 99 dB
/// down from 0.27. From the closed form with theta functions (Valenzuela & Constantinides 1983).
const A: [f64; 4] = [0.040_633_460_924_193_26, 0.300_757_055_991_874_1, 0.609_524_314_896_188_3, 0.849_223_810_392_066_1];
const B: [f64; 4] = [0.150_505_129_022_674_6, 0.460_774_504_961_450_6, 0.738_503_841_118_857_3, 0.949_742_783_705_000_2];

#[derive(Clone, Debug)]
pub(crate) struct Down {
    a: [f64; 5],
    b: [f64; 5],
}

impl Down {
    pub fn new() -> Self {
        Self { a: [0.0; 5], b: [0.0; 5] }
    }
    #[inline(always)]
    pub fn tick(&mut self, first: f64, second: f64) -> f64 {
        #[inline(always)]
        fn chain(s: &mut [f64; 5], k: &[f64; 4], x: f64) -> f64 {
            // Section i has s[i] as its last input and s[i + 1] as its last output.
            let mut x = x;
            for i in 0..4 {
                let y = s[i] + k[i] * (x - s[i + 1]);
                s[i] = x;
                x = y;
            }
            s[4] = x;
            x
        }
        0.5 * (chain(&mut self.a, &A, second) + chain(&mut self.b, &B, first))
    }
    pub fn clear(&mut self) {
        *self = Self::new();
    }
}
