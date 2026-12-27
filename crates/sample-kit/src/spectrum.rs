//! The spectrum of short frames of a sound.

/// The power spectrum of windowed frames of one length `n`, by a complex FFT of `n / 2` points
/// (the even samples as real parts, the odd as imaginary) unpacked into the real one.
pub(crate) struct Spectrum {
    n: usize,
    /// Hann window.
    window: Vec<f32>,
    /// Where each complex input point goes, in bit-reversed order.
    order: Vec<usize>,
    /// Per stage of the complex FFT after the first two: cos and sin of its twiddles.
    stages: Vec<(Vec<f32>, Vec<f32>)>,
    /// cos and -sin of 2πk/n, for the unpacking.
    unpack_cos: Vec<f32>,
    unpack_sin: Vec<f32>,
    re: Vec<f32>,
    im: Vec<f32>,
}

impl Spectrum {
    pub(crate) fn new(n: usize) -> Self {
        let m = n / 2;
        let bits = m.trailing_zeros();
        let tau = std::f64::consts::TAU;
        let mut stages = Vec::new();
        let mut half = 4;
        while half < m {
            let angle = |k: usize| -tau * k as f64 / (2 * half) as f64;
            stages.push(((0..half).map(|k| angle(k).cos() as f32).collect(), (0..half).map(|k| angle(k).sin() as f32).collect()));
            half *= 2;
        }
        Self {
            n,
            window: (0..n).map(|i| (0.5 - 0.5 * (tau * i as f64 / n as f64).cos()) as f32).collect(),
            order: (0..m).map(|j| j.reverse_bits() >> (usize::BITS - bits)).collect(),
            stages,
            unpack_cos: (0..m).map(|k| (-tau * k as f64 / n as f64).cos() as f32).collect(),
            unpack_sin: (0..m).map(|k| (-tau * k as f64 / n as f64).sin() as f32).collect(),
            re: vec![0.0; m],
            im: vec![0.0; m],
        }
    }

    /// `out[b]` is the power of bin `b + 1` (1..=n/2) of the frame centred on `centre`, padded
    /// with silence outside `x`.
    pub(crate) fn power(&mut self, x: &[f32], centre: usize, out: &mut [f64]) {
        let (n, m) = (self.n, self.n / 2);
        let Self { window, order, re, im, .. } = self;
        let start = centre as isize - m as isize;
        if start >= 0 && start as usize + n <= x.len() {
            let frame = &x[start as usize..start as usize + n];
            for ((v, w), &at) in frame.chunks_exact(2).zip(window.chunks_exact(2)).zip(order.iter()) {
                re[at] = v[0] * w[0];
                im[at] = v[1] * w[1];
            }
        } else {
            let sample = |i: isize| usize::try_from(i).ok().and_then(|i| x.get(i)).copied().unwrap_or(0.0);
            for (j, &at) in order.iter().enumerate() {
                let i = start + 2 * j as isize;
                re[at] = sample(i) * window[2 * j];
                im[at] = sample(i + 1) * window[2 * j + 1];
            }
        }
        self.transform();
        let (re, im) = (&self.re, &self.im);
        let ups = self.unpack_cos[1..].iter().zip(&self.unpack_sin[1..]);
        let fore = re[1..].iter().zip(&im[1..]);
        let back = re[1..].iter().rev().zip(im[1..].iter().rev());
        for ((((&ar, &ai), (&br, &bi)), (&c, &s)), out) in fore.zip(back).zip(ups).zip(out.iter_mut()) {
            // The spectra of the even and of the odd samples, and the twiddle that joins them.
            let (er, ei) = (0.5 * (ar + br), 0.5 * (ai - bi));
            let (or, oi) = (0.5 * (ai + bi), -0.5 * (ar - br));
            // Squared in f64: a loud bin's square can be out of f32's range.
            let xr = f64::from(er + (c * or - s * oi));
            let xi = f64::from(ei + (c * oi + s * or));
            *out = xr * xr + xi * xi;
        }
        let nyquist = f64::from(re[0] - im[0]);
        out[m - 1] = nyquist * nyquist;
    }

    /// The complex FFT of `re` and `im`, already in bit-reversed order.
    fn transform(&mut self) {
        let Self { re, im, stages, .. } = self;
        // The first two stages at once: their twiddles are 1 and -i.
        for (r, i) in re.chunks_exact_mut(4).zip(im.chunks_exact_mut(4)) {
            let (r0, r1, r2, r3) = (r[0] + r[1], r[0] - r[1], r[2] + r[3], r[2] - r[3]);
            let (i0, i1, i2, i3) = (i[0] + i[1], i[0] - i[1], i[2] + i[3], i[2] - i[3]);
            r[0] = r0 + r2;
            i[0] = i0 + i2;
            r[2] = r0 - r2;
            i[2] = i0 - i2;
            // Times -i: (r3, i3) becomes (i3, -r3).
            r[1] = r1 + i3;
            i[1] = i1 - r3;
            r[3] = r1 - i3;
            i[3] = i1 + r3;
        }
        for (cos, sin) in stages.iter() {
            let half = cos.len();
            for (r, i) in re.chunks_exact_mut(2 * half).zip(im.chunks_exact_mut(2 * half)) {
                let (ra, rb) = r.split_at_mut(half);
                let (ia, ib) = i.split_at_mut(half);
                for (((((ra, rb), ia), ib), c), s) in ra.iter_mut().zip(rb.iter_mut()).zip(ia.iter_mut()).zip(ib.iter_mut()).zip(cos).zip(sin) {
                    let tr = *rb * c - *ib * s;
                    let ti = *rb * s + *ib * c;
                    *rb = *ra - tr;
                    *ib = *ia - ti;
                    *ra += tr;
                    *ia += ti;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A deterministic noise source in -1..1.
    struct Noise(u64);

    impl Noise {
        fn next(&mut self) -> f32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 40) as f32 / (1u64 << 23) as f32 - 1.0
        }
    }

    #[test]
    fn the_spectrum_is_the_windowed_dft() {
        let mut noise = Noise(5);
        let x: Vec<f32> = (0..3000).map(|_| noise.next()).collect();
        for n in [256, 1024] {
            let mut spectrum = Spectrum::new(n);
            let mut got = vec![0.0f64; n / 2];
            // Inside the signal, and running over its start (padded with silence).
            for centre in [1500, 100] {
                spectrum.power(&x, centre, &mut got);
                let start = centre as isize - (n / 2) as isize;
                let want: Vec<f64> = (1..=n / 2)
                    .map(|b| {
                        let (mut re, mut im) = (0.0f64, 0.0f64);
                        for i in 0..n {
                            let v = usize::try_from(start + i as isize).map_or(0.0, |at| f64::from(x[at]));
                            let w = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos();
                            let a = -std::f64::consts::TAU * (b * i) as f64 / n as f64;
                            re += v * w * a.cos();
                            im += v * w * a.sin();
                        }
                        re * re + im * im
                    })
                    .collect();
                let peak = want.iter().fold(0.0f64, |m, &v| m.max(v));
                for (b, (g, w)) in got.iter().zip(&want).enumerate() {
                    assert!((g - w).abs() < 1e-5 * peak, "n {n}, centre {centre}, bin {}: {g} for {w}", b + 1);
                }
            }
        }
    }
}
