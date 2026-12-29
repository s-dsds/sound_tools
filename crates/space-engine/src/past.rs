//! The past of a signal, and the all-pass made of it.

/// The last frames of a signal, written twice so that any stretch of them lies in one piece.
pub struct Past<T = f64> {
    buf: Vec<T>,
    len: usize,
    at: usize,
}

impl<T: Copy + Default> Past<T> {
    /// Keeps `len` frames.
    pub fn new(len: usize) -> Self {
        let len = len.max(1);
        Self { buf: vec![T::default(); 2 * len], len, at: 0 }
    }

    pub fn clear(&mut self) {
        self.buf.fill(T::default());
    }

    #[inline]
    pub fn push(&mut self, row: &[T]) {
        for x in row {
            self.buf[self.at] = *x;
            self.buf[self.at + self.len] = *x;
            self.at = if self.at + 1 == self.len { 0 } else { self.at + 1 };
        }
    }

    /// `n` frames in the order they came, the first of them written `ago` pushes back (1 is the last one).
    #[inline]
    pub fn row(&self, ago: usize, n: usize) -> &[T] {
        debug_assert!(n <= ago && ago <= self.len, "{n} frames from {ago} of {}", self.len);
        let ago = ago.min(self.len);
        let start = if self.at >= ago { self.at - ago } else { self.at + self.len - ago };
        &self.buf[start..start + n]
    }
}

/// Smears a sound over time and leaves its spectrum as it is.
pub struct Allpass {
    buf: Vec<f64>,
    len: usize,
    at: usize,
    g: f64,
}

impl Allpass {
    /// Room for `longest` frames.
    pub fn new(longest: usize, g: f64) -> Self {
        Self { buf: vec![0.0; longest.max(1)], len: 1, at: 0, g }
    }

    /// From silence with another length.
    pub fn tune(&mut self, len: usize) {
        self.len = len.clamp(1, self.buf.len());
        self.clear();
    }

    pub fn clear(&mut self) {
        self.buf.fill(0.0);
        self.at = 0;
    }

    #[inline]
    pub fn run(&mut self, row: &mut [f64]) {
        for x in row {
            let old = self.buf[self.at];
            let new = *x + self.g * old;
            self.buf[self.at] = new;
            self.at = if self.at + 1 == self.len { 0 } else { self.at + 1 };
            *x = old - self.g * new;
        }
    }
}

/// `n` or the next prime number after it.
pub fn prime(n: usize) -> usize {
    let mut n = n.max(2);
    while (2..).take_while(|k| k * k <= n).any(|k| n % k == 0) {
        n += 1;
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_past_comes_back_in_one_piece() {
        let mut p: Past = Past::new(10);
        let x: Vec<f64> = (0..37).map(f64::from).collect();
        x.chunks(3).for_each(|x| p.push(x));
        for ago in 1..=10 {
            assert_eq!(p.row(ago, ago), &x[37 - ago..]);
        }
    }

    #[test]
    fn an_allpass_keeps_the_energy() {
        let mut a = Allpass::new(50, 0.6);
        a.tune(41);
        let mut x = vec![0.0; 4000];
        x[0] = 1.0;
        x.chunks_mut(16).for_each(|x| a.run(x));
        let energy: f64 = x.iter().map(|x| x * x).sum();
        assert!((energy - 1.0).abs() < 1e-9 && (x[0] + 0.6).abs() < 1e-12, "{energy}");
    }

    #[test]
    fn primes() {
        assert_eq!([1, 8, 11, 90, 1776].map(prime), [2, 11, 11, 97, 1777]);
    }
}
