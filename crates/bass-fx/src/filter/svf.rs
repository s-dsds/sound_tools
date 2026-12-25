//! The clean kinds: low, band, high, notch and peak from one or two state-variable filters. Their
//! resonance gives way when it gets loud, as in analog ones, so they ring without exploding.

use super::{drive_gains, Tuned};
use crate::tools::{db, out, soft2, warp, Geo, Lin, Pair};
use crate::FilterKind;

/// Output is `low`, `band`, `high` and `through` (the driven input) by these gains, plus `body`
/// times the input's lowest octaves.
#[derive(Clone, Copy, Default)]
struct Mixdown {
    low: f64,
    band: f64,
    high: f64,
    through: f64,
    body: f64,
}

#[derive(Clone, Copy)]
struct Sound {
    g: f64,
    /// Damping (1/Q) of both filters.
    k: [f64; 2],
    pre: f64,
    post: f64,
    mix: Mixdown,
    /// 1 when the second filter runs after the first.
    steep: bool,
}

/// How fast the damping grows with the loudness of the ringing.
const GIVE: f64 = 0.03;
/// What survives below band- and high-passes at full morph sits under this.
const BODY_HZ: f64 = 110.0;

fn sound(s: &Tuned, sr: f64) -> Sound {
    use FilterKind::*;
    let (pre, mut post) = drive_gains(s.drive);
    let q = 0.62 * 36f64.powf(s.reso);
    let k = 1.0 / q;
    let fat = s.morph;
    // Low-passes step back a little for the resonance, unless they are to stay fat.
    let low = 1.0 - 0.45 * s.reso * (1.0 - fat);
    let mut mix = Mixdown::default();
    let mut ks = [k; 2];
    match s.kind {
        Low24 => {
            // Applied after each of the two.
            mix.low = low.sqrt();
            ks = [1.0 / 0.541, 1.0 / (1.3 * 17f64.powf(s.reso))];
        }
        Band12 => (mix.band, mix.body) = (2.0 * k.max(0.25), fat),
        // Two in a row are half as wide again: each gets a wider one.
        Band24 => {
            ks = [1.0 / (0.55 * 20f64.powf(s.reso)); 2];
            (mix.band, mix.body) = (1.5 * ks[0].max(0.2), fat);
        }
        High12 => (mix.high, mix.body) = (1.0, fat),
        High24 => {
            (mix.high, mix.body) = (1.0, fat);
            ks = [1.0 / 0.541, 1.0 / (1.3 * 17f64.powf(s.reso))];
        }
        Notch => {
            // More resonance makes it narrower, but never too thin to hear.
            ks = [1.0 / (0.3 * 12f64.powf(s.reso)); 2];
            (mix.low, mix.high) = (1.0, 1.0);
        }
        Peak => {
            // A bell of up to 24 dB that narrows as it grows.
            let gain = db(24.0 * s.reso);
            ks = [1.0 / (0.8 * 5f64.powf(s.reso)); 2];
            (mix.through, mix.band) = (1.0, (gain - 1.0) * ks[0]);
            mix.through += 0.5 * fat * s.reso;
            // It would be far louder than its neighbours.
            post *= db(-8.0 * s.reso);
        }
        _ => mix.low = low,
    }
    Sound { g: warp(s.cutoff, sr), k: ks, pre, post, mix, steep: matches!(s.kind, Low24 | Band24 | High24) }
}

pub(super) struct Clean {
    sr: f64,
    s: [Pair; 4],
    body: [Pair; 2],
    body_g: f64,
    last: Option<(Tuned, Sound)>,
}

/// One step of a state-variable filter whose damping grows with its own ringing.
#[inline(always)]
fn step(x: Pair, s: &mut [Pair], g: f64, k: f64) -> [Pair; 3] {
    let k = (s[0] * s[0]).limit(400.0) * GIVE + k;
    let a1 = Pair::of(1.0) / ((k + g) * g + 1.0);
    let v3 = x - s[1];
    let band = a1 * (s[0] + v3 * g);
    let low = s[1] + band * g;
    s[0] = band * 2.0 - s[0];
    s[1] = low * 2.0 - s[1];
    [low, band, x - k * band - low]
}

impl Clean {
    pub fn new(sr: f64) -> Self {
        Self { sr, s: [Pair::ZERO; 4], body: [Pair::ZERO; 2], body_g: warp(BODY_HZ, sr), last: None }
    }

    pub fn reset(&mut self) {
        self.s = [Pair::ZERO; 4];
        self.body = [Pair::ZERO; 2];
        self.last = None;
    }

    pub fn run(&mut self, settings: &Tuned, l: &mut [f32], r: &mut [f32]) {
        let to = match &self.last {
            Some((was, sound)) if was == settings => *sound,
            _ => sound(settings, self.sr),
        };
        let from = self.last.replace((*settings, to)).map_or(to, |(_, s)| s);
        if from.steep != to.steep {
            // The number of poles changes: fade the outputs of both, from the same state.
            let (mut wl, mut wr) = ([0.0f32; crate::MAX_BLOCK], [0.0f32; crate::MAX_BLOCK]);
            let n = l.len();
            wl[..n].copy_from_slice(l);
            wr[..n].copy_from_slice(r);
            let kept = (self.s, self.body);
            self.render(&from, &from, &mut wl[..n], &mut wr[..n]);
            (self.s, self.body) = kept;
            if to.steep {
                (self.s[2], self.s[3]) = (Pair::ZERO, Pair::ZERO);
            }
            self.render(&to, &to, l, r);
            let mut fade = Lin::new(0.0, 1.0, n);
            for i in 0..n {
                let f = fade.next() as f32;
                l[i] = wl[i] + (l[i] - wl[i]) * f;
                r[i] = wr[i] + (r[i] - wr[i]) * f;
            }
        } else {
            self.render(&from, &to, l, r);
        }
        self.s.iter_mut().chain(&mut self.body).for_each(Pair::flush);
    }

    fn render(&mut self, from: &Sound, to: &Sound, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let lin = |f: fn(&Sound) -> f64| Lin::new(f(from), f(to), n);
        let mut g = Geo::new(from.g, to.g, n);
        let (mut k1, mut k2) = (lin(|s| s.k[0]), lin(|s| s.k[1]));
        let (mut pre, mut post) = (lin(|s| s.pre), lin(|s| s.post));
        let (mut low, mut band, mut high) = (lin(|s| s.mix.low), lin(|s| s.mix.band), lin(|s| s.mix.high));
        let (mut through, mut body) = (lin(|s| s.mix.through), lin(|s| s.mix.body));
        let with_body = from.mix.body != 0.0 || to.mix.body != 0.0;
        let (s1, s2) = self.s.split_at_mut(2);
        for (l, r) in l.iter_mut().zip(r.iter_mut()) {
            let g = g.next();
            let (ml, mb, mh) = (low.next(), band.next(), high.next());
            // Twice the headroom of the coloured filters: these are the clean ones.
            let x = soft2(Pair::new(*l, *r) * pre.next(), 2.0, 0.5);
            let v = step(x, s1, g, k1.next());
            let mut y = v[0] * ml + v[1] * mb + v[2] * mh + x * through.next();
            let k2 = k2.next();
            if to.steep {
                let v = step(y, s2, g, k2);
                y = v[0] * ml + v[1] * mb + v[2] * mh;
            }
            let b = body.next();
            if with_body {
                y += step(x, &mut self.body, self.body_g, 1.4)[0] * b;
            }
            let y = y * post.next();
            *l = out(y.0[0]);
            *r = out(y.0[1]);
        }
    }
}
