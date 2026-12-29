//! All-passes in a row with a way back from the end to the start, solved so that the way back takes no time. A sample
//! of delay in it would turn the phase of the highs and pull the notches off their places.

pub const MOST: usize = 12;

#[derive(Clone, Copy, Default)]
pub struct Chain([f64; MOST]);

impl Chain {
    pub fn clear(&mut self) {
        self.0 = [0.0; MOST];
    }

    /// Takes away what is too small to matter and slow to compute.
    pub fn settle(&mut self) {
        self.0.iter_mut().filter(|v| !(v.abs() > 1e-30)).for_each(|v| *v = 0.0);
    }

    /// `g`: the tangent of half the angle at which each stage has turned by a quarter.
    #[inline]
    pub fn step(&mut self, x: f64, g: f64, stages: usize, back: f64) -> f64 {
        let stages = &mut self.0[..stages.min(MOST)];
        let c = 1.0 / (1.0 + g);
        // Each stage gives own * x + b, with b out of its memory; so does the whole row.
        let own = 1.0 - 2.0 * c;
        let (mut a, mut b) = (1.0, 0.0);
        for s in &*stages {
            a *= own;
            b = b * own + *s * c * 2.0;
        }
        let mut v = (x + b * back) / (1.0 - a * back);
        for s in stages {
            let low = v + (*s - v) * c;
            *s = 2.0 * low - *s;
            v = 2.0 * low - v;
        }
        v
    }
}
