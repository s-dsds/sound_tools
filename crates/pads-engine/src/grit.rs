//! Grit: the whole kit printed to tape, from one amount.
//!
//! The tape ([`amp_kit::Tape`]) is written hotter as the amount goes up. The peaks are rounded and what
//! is between them comes up, and a kick, which is little more than one low tone, grows harmonics that a
//! small speaker plays too. The playing head adds a hump under 100 Hz, and an older machine keeps less of
//! the top. No hiss and no wow: this is a sound, not a costume.
//!
//! There is no desk in front of it, though [`amp_kit::Console`] would be one: the harmonics of its iron
//! are against those of the tape, and the two together are cleaner than either.
//!
//! At 0 the kit is not touched, bit for bit. Turning it on fades from the one to the other.

use crate::nap::Nap;
use amp_kit::{Tape, TapeSettings, TapeSpeed};

/// Seconds from the clean kit to the tape and back.
const FADE: f64 = 0.012;
/// Seconds of silence after which nothing more can come off the tape.
const HOLD: f64 = 0.08;
/// Frames the tape is given at once while it fades.
const PIECE: usize = 32;
/// Seconds in which the gains around the tape follow the amount.
const GLIDE: f64 = 0.01;
/// The tape itself takes back some of what it is driven by.
const BACK: f32 = 0.6;

/// How the machine stands at an amount above 0.
fn machine(amount: f32) -> TapeSettings {
    TapeSettings {
        speed: TapeSpeed::Middle,
        drive: 0.1 + 0.85 * amount,
        bump: 0.45 * amount,
        age: 0.05 + 0.2 * amount,
        wow: 0.0,
        hiss: 0.0,
        level: 0.0,
    }
}

/// How much louder the kit goes onto the tape than its own drive has it, and what is taken off after it.
fn gains(amount: f32) -> [f32; 2] {
    let more = 1.0 + 1.2 * amount;
    [more, more.powf(-BACK)]
}

/// The tape and the two gains around it.
struct Printer {
    tape: Tape,
    now: [f32; 2],
    to: [f32; 2],
    glide: f32,
}

impl Printer {
    fn set(&mut self, amount: f32) {
        self.tape.set(&machine(amount));
        self.to = gains(amount);
    }
    /// The machine from its first state on, at its last setting.
    fn reset(&mut self) {
        self.tape.reset();
        self.now = self.to;
    }
    fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        let Self { tape, now, to, glide } = self;
        let mut turn = |g: usize, l: &mut [f32], r: &mut [f32]| {
            for (l, r) in l.iter_mut().zip(r) {
                (*l, *r) = (*l * now[g], *r * now[g]);
                now[g] += (to[g] - now[g]) * *glide;
            }
        };
        turn(0, l, r);
        tape.process(l, r);
        turn(1, l, r);
    }
}

pub(crate) struct Grit {
    printer: Printer,
    nap: Nap,
    /// How much of the tape is heard, and what that moves by per frame.
    share: f32,
    step: f32,
    /// The kit was sounding when the last block ended, and not through the tape.
    open: bool,
}

impl Grit {
    pub fn new(sample_rate: f64) -> Self {
        let per_frame = |seconds: f64| (1.0 / (seconds * sample_rate)) as f32;
        let printer = Printer { tape: Tape::new(sample_rate), now: [1.0; 2], to: [1.0; 2], glide: per_frame(GLIDE) };
        Self { printer, nap: Nap::new(HOLD, sample_rate), share: 0.0, step: per_frame(FADE), open: false }
    }

    pub fn reset(&mut self) {
        self.printer.reset();
        self.nap.lie_down();
        self.share = 0.0;
        self.open = false;
    }

    /// Lets a block of silence go by when there is nothing to pass through.
    pub fn rest(&mut self) {
        self.open = false;
    }

    /// Whether the tape still has something to say after the kit has gone quiet.
    pub fn rings(&self) -> bool {
        !self.nap.asleep() && self.share > 0.0
    }

    /// Passes a block through, in place, at `amount` (0..=1).
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32], amount: f32) {
        let on = amount > 0.0;
        if !on && self.share == 0.0 {
            self.open = left.last().is_some_and(|v| *v != 0.0) || right.last().is_some_and(|v| *v != 0.0);
            return;
        }
        if on {
            self.printer.set(amount.min(1.0));
            if self.nap.asleep() {
                self.printer.reset();
                let first = left.iter().zip(&*right).position(|(l, r)| *l != 0.0 || *r != 0.0);
                // Only what sounds already has to be faded over to the tape.
                if first != Some(0) || !self.open {
                    self.share = 1.0;
                }
                self.open = false;
            }
        }
        let Self { printer, nap, share, step, .. } = self;
        nap.through(left, right, |piece| {
            let Some((l, r)) = piece else {
                printer.reset();
                // It wakes with the tape running, or stays off.
                *share = if on { 1.0 } else { 0.0 };
                return;
            };
            if on && *share == 1.0 {
                printer.process(l, r);
                return;
            }
            for (l, r) in l.chunks_mut(PIECE).zip(r.chunks_mut(PIECE)) {
                let n = l.len();
                let (mut a, mut b) = ([0.0f32; PIECE], [0.0f32; PIECE]);
                a[..n].copy_from_slice(l);
                b[..n].copy_from_slice(r);
                printer.process(&mut a[..n], &mut b[..n]);
                for i in 0..n {
                    *share = (*share + if on { *step } else { -*step }).clamp(0.0, 1.0);
                    l[i] += (a[i] - l[i]) * *share;
                    r[i] += (b[i] - r[i]) * *share;
                }
            }
        });
        if !on && self.share == 0.0 {
            self.reset();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f64 = 48_000.0;

    /// A thump with a crack on it, every quarter of a second.
    fn hits(n: usize, level: f32) -> Vec<f32> {
        (0..n)
            .map(|i| {
                let t = (i % 12_000) as f32 / SR as f32;
                level * ((-t * 14.0).exp() * (t * 70.0 * 6.283).sin() + 0.4 * (-t * 60.0).exp() * (t * 5200.0 * 6.283).sin())
            })
            .collect()
    }

    fn through(amount: f32, x: &[f32], cut: usize) -> Vec<f32> {
        let mut grit = Grit::new(SR);
        let (mut l, mut r) = (x.to_vec(), x.to_vec());
        for (l, r) in l.chunks_mut(cut).zip(r.chunks_mut(cut)) {
            grit.process(l, r, amount);
        }
        l
    }

    fn crest(x: &[f32]) -> f32 {
        let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        20.0 * (peak / (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()).log10()
    }

    #[test]
    fn at_zero_the_kit_is_not_touched() {
        let x = hits(24_000, 0.8);
        assert_eq!(through(0.0, &x, 256), x);
    }

    #[test]
    fn more_of_it_rounds_the_peaks_more_and_does_not_depend_on_the_blocks() {
        let x = hits(48_000, 0.8);
        let of = |a: f32| crest(&through(a, &x, 256));
        let (none, some, much) = (crest(&x), of(0.35), of(1.0));
        assert!(some < none - 0.8 && much < some - 1.0, "{none} {some} {much}");
        assert_eq!(through(0.5, &x, 256), through(0.5, &x, 31));
    }

    #[test]
    fn a_kick_grows_harmonics_and_the_kit_stays_about_as_loud() {
        let x: Vec<f32> = (0..24_000).map(|i| 0.55 * (-(i as f32) / 9000.0).exp() * (i as f32 / SR as f32 * 60.0 * 6.283).sin()).collect();
        let part = |x: &[f32], hz: f32| {
            let (s, c) = x.iter().enumerate().fold((0.0, 0.0), |(s, c), (i, v)| {
                let p = i as f32 / SR as f32 * hz * 6.283;
                (s + v * p.sin(), c + v * p.cos())
            });
            (s * s + c * c).sqrt()
        };
        let third = |a: f32| {
            let y = through(a, &x, 256);
            20.0 * (part(&y, 180.0) / part(&y, 60.0)).log10()
        };
        assert!(third(0.3) > third(0.0) + 6.0 && third(1.0) > third(0.3) + 4.0, "{} {} {}", third(0.0), third(0.3), third(1.0));
        let x = hits(48_000, 0.6);
        let level = |x: &[f32]| 10.0 * (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).log10();
        for a in [0.1, 0.5, 1.0] {
            let d = level(&through(a, &x, 256)) - level(&x);
            assert!(d.abs() < 2.5, "{a}: {d} dB");
        }
    }

    #[test]
    fn it_comes_and_goes_without_a_click_and_leaves_nothing_behind() {
        let x: Vec<f32> = (0..48_000).map(|i| 0.4 * (i as f32 * 0.013).sin()).collect();
        let mut grit = Grit::new(SR);
        let (mut l, mut r) = (x.clone(), x.clone());
        for (k, (l, r)) in l.chunks_mut(256).zip(r.chunks_mut(256)).enumerate() {
            grit.process(l, r, if (40..100).contains(&k) { 0.6 } else { 0.0 });
        }
        let step = |x: &[f32]| x.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
        assert!(step(&l) < 2.2 * step(&x), "{} {}", step(&l), step(&x));
        assert_eq!(l[..40 * 256], x[..40 * 256]);
        assert_eq!(l[110 * 256..], x[110 * 256..]);
        assert!(!grit.rings());
    }
}
