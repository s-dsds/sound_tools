//! The talking filter: four resonances where a mouth has them, moving from vowel to vowel.

use super::{drive_gains, Tuned};
use crate::average::Push;
use crate::tools::{db, out, warp, Geo, Lin, Pair};
use std::array::from_fn;

const FORMANTS: usize = 4;

/// Frequencies (Hz) and levels (dB) of the formants of A E I O U, from a low male voice. The
/// upper ones are louder than in speech: a synth's spectrum falls faster than a throat's.
const VOWELS: [[(f64, f64); FORMANTS]; 5] = [
    [(690.0, 0.0), (1130.0, 3.0), (2500.0, 2.0), (3500.0, -3.0)],
    [(430.0, 0.0), (1850.0, 7.0), (2550.0, 5.0), (3600.0, 0.0)],
    [(270.0, 0.0), (2250.0, 9.0), (3050.0, 8.0), (3700.0, 3.0)],
    [(430.0, 1.0), (780.0, 2.0), (2450.0, -8.0), (3300.0, -12.0)],
    [(300.0, 2.0), (610.0, -4.0), (2300.0, -14.0), (3200.0, -18.0)],
];
/// Bandwidths in Hz at medium resonance.
const WIDTHS: [f64; FORMANTS] = [75.0, 95.0, 140.0, 190.0];
/// The cutoff at which the mouth has its natural size.
const NEUTRAL: f64 = 800.0;

#[derive(Clone, Copy)]
struct Sound {
    g: [f64; FORMANTS],
    k: [f64; FORMANTS],
    gain: [f64; FORMANTS],
    /// Level of what lies under the first formant.
    body: f64,
    pre: f64,
    post: f64,
}

fn sound(s: &Tuned, sr: f64) -> Sound {
    let at = 4.0 * s.morph;
    let i = (at as usize).min(3);
    // Rests on each vowel a little and moves quickly between them, as a mouth does.
    let f = at - i as f64;
    let f = 0.4 * f + 0.6 * f * f * (3.0 - 2.0 * f);
    let size = s.cutoff / NEUTRAL;
    // From vague to nasal.
    let sharp = 2.4 * 0.16f64.powf(s.reso);
    let hz: [f64; FORMANTS] = from_fn(|n| VOWELS[i][n].0 * (VOWELS[i + 1][n].0 / VOWELS[i][n].0).powf(f));
    let level: [f64; FORMANTS] = from_fn(|n| VOWELS[i][n].1 + (VOWELS[i + 1][n].1 - VOWELS[i][n].1) * f);
    let (pre, post) = drive_gains(s.drive);
    Sound {
        g: from_fn(|n| warp((hz[n] * size).clamp(20.0, 0.45 * sr), sr)),
        k: from_fn(|n| (WIDTHS[n] * sharp / hz[n]).clamp(0.02, 1.8)),
        // The signs alternate, or neighbours would cancel in between.
        gain: from_fn(|n| db(level[n]) * if n % 2 == 0 { 1.0 } else { -1.0 }),
        body: 0.3 - 0.15 * s.reso,
        pre,
        post: post * (1.5 + 0.9 * s.reso),
    }
}

pub(super) struct Vowel {
    sr: f64,
    s: [[Pair; 2]; FORMANTS],
    last: Option<(Tuned, Sound)>,
    push: [Push; 2],
}

impl Vowel {
    pub fn new(sr: f64) -> Self {
        Self { sr, s: [[Pair::ZERO; 2]; FORMANTS], last: None, push: Default::default() }
    }

    pub fn reset(&mut self) {
        self.s = [[Pair::ZERO; 2]; FORMANTS];
        self.last = None;
        self.push = self.push.map(|p| p.cleared());
    }

    pub fn average(&mut self, on: bool) {
        self.push = [Push::new(on); 2];
    }

    pub fn run(&mut self, settings: &Tuned, l: &mut [f32], r: &mut [f32]) {
        let to = match &self.last {
            Some((was, sound)) if was == settings => *sound,
            _ => sound(settings, self.sr),
        };
        let from = self.last.replace((*settings, to)).map_or(to, |(_, s)| s);
        let n = l.len();
        let mut g: [Geo; FORMANTS] = from_fn(|i| Geo::new(from.g[i], to.g[i], n));
        let mut k: [Lin; FORMANTS] = from_fn(|i| Lin::new(from.k[i], to.k[i], n));
        let mut gain: [Lin; FORMANTS] = from_fn(|i| Lin::new(from.gain[i], to.gain[i], n));
        let mut body = Lin::new(from.body, to.body, n);
        let (mut pre, mut post) = (Lin::new(from.pre, to.pre, n), Lin::new(from.post, to.post, n));
        for (l, r) in l.iter_mut().zip(r.iter_mut()) {
            let x = self.push[0].take(Pair::new(*l, *r) * pre.next(), 1.0, 1.0);
            let mut y = Pair::ZERO;
            let mut under = Pair::ZERO;
            for i in 0..FORMANTS {
                let (g, k) = (g[i].next(), k[i].next());
                let s = &mut self.s[i];
                let a1 = 1.0 / (1.0 + g * (g + k));
                let band = (s[0] + (x - s[1]) * g) * a1;
                let low = s[1] + band * g;
                s[0] = band * 2.0 - s[0];
                s[1] = low * 2.0 - s[1];
                y += band * (k * gain[i].next());
                if i == 0 {
                    under = low;
                }
            }
            // Rounded off at the end: loud formants growl a little.
            let y = self.push[1].take(y + under * body.next(), 1.0, 1.0) * post.next();
            *l = out(y.0[0]);
            *r = out(y.0[1]);
        }
        self.s.iter_mut().flatten().for_each(Pair::flush);
    }
}
