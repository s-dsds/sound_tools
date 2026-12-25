//! Networks of resistors and capacitors, straight from the schematic: the tone controls of the
//! amps. Written down node by node and solved with the trapezoidal rule, so knobs load each other
//! as they do on the bench, and no formula has to be derived for each circuit.

/// Unknown nodes and capacitors a network can have.
const NODES: usize = 7;
pub(crate) const CAPS: usize = 4;
/// Where the signal comes in, and ground.
pub(crate) const IN: usize = NODES;
pub(crate) const GND: usize = NODES + 1;

/// A network being written down.
pub(crate) struct Net {
    /// Conductances between nodes, and from each to the input.
    g: [[f64; NODES]; NODES],
    from_in: [f64; NODES],
    caps: [(usize, usize, f64); CAPS],
    n: usize,
    /// Twice the sample rate.
    rate: f64,
}

/// A solved network: `state' = a state + b x`, `y = c state + d x`. Columns first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Linear {
    a: [[f64; CAPS]; CAPS],
    b: [f64; CAPS],
    c: [f64; CAPS],
    d: f64,
}

impl Net {
    pub fn new(sr: f64) -> Self {
        Self { g: [[0.0; NODES]; NODES], from_in: [0.0; NODES], caps: [(GND, GND, 0.0); CAPS], n: 0, rate: 2.0 * sr }
    }

    fn conductance(&mut self, a: usize, b: usize, g: f64) {
        for (a, b) in [(a, b), (b, a)] {
            if a < NODES {
                self.g[a][a] += g;
                match b {
                    IN => self.from_in[a] += g,
                    GND => {}
                    _ => self.g[a][b] -= g,
                }
            }
        }
    }

    /// Ends of pots reach 0 ohms; an ohm keeps the maths whole and changes nothing.
    pub fn r(&mut self, a: usize, b: usize, ohms: f64) -> &mut Self {
        self.conductance(a, b, 1.0 / ohms.max(1.0));
        self
    }

    pub fn c(&mut self, a: usize, b: usize, farads: f64) -> &mut Self {
        let g = farads * self.rate;
        self.conductance(a, b, g);
        self.caps[self.n] = (a, b, g);
        self.n += 1;
        self
    }

    /// What is heard at node `out`.
    pub fn solve(&self, out: usize) -> Linear {
        // Right hand sides: the input, and the memory of each capacitor as a current.
        let mut m = self.g;
        let mut rhs = [[0.0; CAPS + 1]; NODES];
        for (i, row) in rhs.iter_mut().enumerate() {
            row[CAPS] = self.from_in[i];
            for (j, (a, b, _)) in self.caps.iter().enumerate() {
                row[j] = f64::from(u8::from(*a == i)) - f64::from(u8::from(*b == i));
            }
            if m[i][i] == 0.0 {
                m[i][i] = 1.0; // Not used by this network.
            }
        }
        // Elimination without pivoting: the diagonal of such a network always dominates.
        for i in 0..NODES {
            let inv = 1.0 / m[i][i];
            for j in 0..NODES {
                if j != i && m[j][i] != 0.0 {
                    let f = m[j][i] * inv;
                    for k in i..NODES {
                        m[j][k] -= f * m[i][k];
                    }
                    for k in 0..=CAPS {
                        rhs[j][k] -= f * rhs[i][k];
                    }
                }
            }
        }
        let volt = |node: usize, k: usize| match node {
            IN => f64::from(u8::from(k == CAPS)),
            GND => 0.0,
            _ => rhs[node][k] / m[node][node],
        };
        let (c, d) = (std::array::from_fn(|k| volt(out, k)), volt(out, CAPS));
        let mut s = Linear { a: [[0.0; CAPS]; CAPS], b: [0.0; CAPS], c, d };
        for (i, (a, b, g)) in self.caps.iter().enumerate().take(self.n) {
            for k in 0..self.n {
                s.a[k][i] = 2.0 * g * (volt(*a, k) - volt(*b, k)) - f64::from(u8::from(i == k));
            }
            s.b[i] = 2.0 * g * (volt(*a, CAPS) - volt(*b, CAPS));
        }
        s
    }
}

impl Linear {
    #[inline(always)]
    pub fn tick(&self, state: &mut [f64; CAPS], x: f64) -> f64 {
        const _: () = assert!(CAPS == 4);
        // Added up in pairs, so that the next sample need not wait for a long chain of sums.
        let [s0, s1, s2, s3] = *state;
        let [a0, a1, a2, a3] = &self.a;
        let y = (self.c[0] * s0 + self.c[1] * s1) + (self.c[2] * s2 + self.c[3] * s3) + self.d * x;
        *state = std::array::from_fn(|i| (a0[i] * s0 + a1[i] * s1) + (a2[i] * s2 + a3[i] * s3) + self.b[i] * x);
        y
    }

    /// Gain at `hz`: solves (z - a) s = b on the unit circle.
    pub fn gain(&self, hz: f64, sr: f64) -> f64 {
        let (zi, zr) = (std::f64::consts::TAU * hz / sr).sin_cos();
        let mut m: [[(f64, f64); CAPS + 1]; CAPS] = std::array::from_fn(|i| {
            std::array::from_fn(|k| match k {
                CAPS => (self.b[i], 0.0),
                _ if k == i => (zr - self.a[k][i], zi),
                _ => (-self.a[k][i], 0.0),
            })
        });
        let mul = |a: (f64, f64), b: (f64, f64)| (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0);
        let inv = |a: (f64, f64)| {
            let n = a.0 * a.0 + a.1 * a.1;
            (a.0 / n, -a.1 / n)
        };
        for i in 0..CAPS {
            let pivot = inv(m[i][i]);
            for j in 0..CAPS {
                if j != i {
                    let f = mul(m[j][i], pivot);
                    for k in i..=CAPS {
                        let d = mul(f, m[i][k]);
                        m[j][k] = (m[j][k].0 - d.0, m[j][k].1 - d.1);
                    }
                }
            }
        }
        let mut y = (self.d, 0.0);
        for i in 0..CAPS {
            let s = mul(m[i][CAPS], inv(m[i][i]));
            y = (y.0 + self.c[i] * s.0, y.1 + self.c[i] * s.1);
        }
        y.0.hypot(y.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    #[test]
    fn a_resistor_and_a_capacitor_make_a_low_pass() {
        let sr = 192_000.0;
        let mut net = Net::new(sr);
        net.r(IN, 0, 10_000.0).c(0, GND, 15.915e-9);
        let l = net.solve(0);
        for (hz, db) in [(10.0, 0.0), (1000.0, -3.01), (10_000.0, -20.04)] {
            assert!((20.0 * l.gain(hz, sr).log10() - db).abs() < 0.15, "{hz}");
        }
    }

    #[test]
    fn the_solver_agrees_with_the_published_tone_stack() {
        // Yeh and Smith, "Discretization of the '59 Fender Bassman Tone Stack", DAFx-06: the
        // transfer function in s, for l, m, t of bass, mid, treble. Against it, the same circuit
        // written down node by node.
        let sr = 384_000.0;
        let (r1, r2, r3, r4) = (250e3, 1e6, 25e3, 56e3);
        let (c1, c2, c3) = (250e-12, 20e-9, 20e-9);
        for (l, m, t) in [(0.5, 0.5, 0.5), (0.05, 0.9, 0.2), (1.0, 0.1, 0.9)] {
            let mut net = Net::new(sr);
            // 0: top of treble, 1: wiper, 2: treble foot and bass top, 3: slope, 4: mid top, 5: mid wiper.
            net.c(IN, 0, c1).r(0, 1, (1.0 - t) * r1).r(1, 2, t * r1).r(IN, 3, r4).c(3, 2, c2);
            net.r(2, 4, l * r2).r(4, 5, (1.0 - m) * r3).r(5, GND, m * r3).c(3, 5, c3);
            let solved = net.solve(1);
            let b1 = t * c1 * r1 + m * c3 * r3 + l * (c1 * r2 + c2 * r2) + (c1 * r3 + c2 * r3);
            let b2 = t * (c1 * c2 * r1 * r4 + c1 * c3 * r1 * r4) - m * m * (c1 * c3 * r3 * r3 + c2 * c3 * r3 * r3)
                + m * (c1 * c3 * r1 * r3 + c1 * c3 * r3 * r3 + c2 * c3 * r3 * r3)
                + l * (c1 * c2 * r1 * r2 + c1 * c2 * r2 * r4 + c1 * c3 * r2 * r4)
                + l * m * (c1 * c3 * r2 * r3 + c2 * c3 * r2 * r3)
                + (c1 * c2 * r1 * r3 + c1 * c2 * r3 * r4 + c1 * c3 * r3 * r4);
            let c = c1 * c2 * c3;
            let b3 = l * m * c * (r1 * r2 * r3 + r2 * r3 * r4) - m * m * c * (r1 * r3 * r3 + r3 * r3 * r4)
                + m * c * (r1 * r3 * r3 + r3 * r3 * r4) + t * c * r1 * r3 * r4 - t * m * c * r1 * r3 * r4 + t * l * c * r1 * r2 * r4;
            let a1 = (c1 * r1 + c1 * r3 + c2 * r3 + c2 * r4 + c3 * r4) + m * c3 * r3 + l * (c1 * r2 + c2 * r2);
            let a2 = m * (c1 * c3 * r1 * r3 - c2 * c3 * r3 * r4 + c1 * c3 * r3 * r3 + c2 * c3 * r3 * r3)
                + l * m * (c1 * c3 * r2 * r3 + c2 * c3 * r2 * r3) - m * m * (c1 * c3 * r3 * r3 + c2 * c3 * r3 * r3)
                + l * (c1 * c2 * r2 * r4 + c1 * c2 * r1 * r2 + c1 * c3 * r2 * r4 + c2 * c3 * r2 * r4)
                + (c1 * c2 * r1 * r4 + c1 * c3 * r1 * r4 + c1 * c2 * r3 * r4 + c1 * c2 * r1 * r3 + c1 * c3 * r3 * r4 + c2 * c3 * r3 * r4);
            let a3 = l * m * c * (r1 * r2 * r3 + r2 * r3 * r4) - m * m * c * (r1 * r3 * r3 + r3 * r3 * r4)
                + m * c * (r3 * r3 * r4 + r1 * r3 * r3 - r1 * r3 * r4) + l * c * r1 * r2 * r4 + c * r1 * r3 * r4;
            for hz in [40.0, 100.0, 300.0, 700.0, 2000.0, 6000.0] {
                let w = TAU * hz;
                let num = (-b2 * w * w).hypot(b1 * w - b3 * w * w * w);
                let den = (1.0 - a2 * w * w).hypot(a1 * w - a3 * w * w * w);
                let off = 20.0 * (solved.gain(hz, sr) / (num / den)).log10();
                assert!(off.abs() < 0.1, "l {l} m {m} t {t} at {hz} Hz: {off} dB");
            }
        }
    }
}
