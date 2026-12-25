//! Doubling and halving the sample rate.

/// To twice the rate. Runs at (and is set up for) the lower rate.
pub struct Up2 {}

impl Default for Up2 {
    fn default() -> Self {
        Self::new()
    }
}

impl Up2 {
    pub fn new() -> Self {
        Self {}
    }
    /// `out` is twice as long as `input`.
    pub fn process(&mut self, input: [&[f32]; 2], out: [&mut [f32]; 2]) {
        for (i, o) in input.into_iter().zip(out) {
            for (x, y) in i.iter().zip(o.chunks_exact_mut(2)) {
                y.fill(*x);
            }
        }
    }
    pub fn reset(&mut self) {}
}

/// To half the rate.
pub struct Down2 {}

impl Default for Down2 {
    fn default() -> Self {
        Self::new()
    }
}

impl Down2 {
    pub fn new() -> Self {
        Self {}
    }
    /// `input` is twice as long as `out`.
    pub fn process(&mut self, input: [&[f32]; 2], out: [&mut [f32]; 2]) {
        for (i, o) in input.into_iter().zip(out) {
            for (x, y) in i.chunks_exact(2).zip(o) {
                *y = 0.5 * (x[0] + x[1]);
            }
        }
    }
    pub fn reset(&mut self) {}
}
