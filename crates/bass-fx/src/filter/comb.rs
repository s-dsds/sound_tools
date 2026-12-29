//! Combs: a short delay that feeds itself. `+` rings at the cutoff and all its harmonics, `-` at
//! the odd ones only, hollow like a pipe.

use super::{drive_gains, Tuned};
use crate::average::Push;
use crate::line::Line;
use crate::tools::{out, soft2, Geo, Lin, Pair};
use crate::FilterKind;

#[derive(Clone, Copy)]
struct Sound {
    /// Length of the line in samples: one period less what the damping delays by itself.
    length: f64,
    feedback: f64,
    /// One-pole coefficient of the damping, 1 lets everything through.
    damp: f64,
    pre: f64,
    post: f64,
}

fn sound(s: &Tuned, sr: f64) -> Sound {
    let (pre, post) = drive_gains(s.drive);
    let amount = 0.25 + 0.745 * (1.0 - (1.0 - s.reso).powf(1.8));
    let sign = if s.kind == FilterKind::CombMinus { -1.0 } else { 1.0 };
    // A turned-over echo comes back upright after two rounds, so half the length gives the pitch.
    let period = sr / s.cutoff * if sign < 0.0 { 0.5 } else { 1.0 };
    let damp = 1.0 - (-std::f64::consts::TAU * (18_000.0 * 0.03f64.powf(s.morph)) / sr).exp();
    // How much later the damping lets the fundamental through.
    let w = std::f64::consts::TAU * s.cutoff / sr;
    let lag = ((1.0 - damp) * w.sin()).atan2(1.0 - (1.0 - damp) * w.cos()) / w;
    Sound { length: (period - lag).max(2.0), feedback: sign * amount, damp, pre, post: post * (1.0 - 0.55 * amount) }
}

pub(super) struct Comb {
    sr: f64,
    line: Line,
    damped: Pair,
    last: Option<(Tuned, Sound)>,
    push: Push,
}

impl Comb {
    pub fn new(sr: f64) -> Self {
        // Down to 20 Hz.
        Self { sr, line: Line::new((sr / 20.0) as usize + 4), damped: Pair::ZERO, last: None, push: Default::default() }
    }

    pub fn reset(&mut self) {
        self.line.clear();
        self.damped = Pair::ZERO;
        self.last = None;
        self.push = self.push.cleared();
    }

    pub fn average(&mut self, on: bool) {
        self.push = Push::new(on);
    }

    pub fn run(&mut self, settings: &Tuned, l: &mut [f32], r: &mut [f32]) {
        let to = match &self.last {
            Some((was, sound)) if was == settings => *sound,
            _ => sound(settings, self.sr),
        };
        let from = self.last.replace((*settings, to)).map_or(to, |(_, s)| s);
        let n = l.len();
        let mut length = Geo::new(from.length, to.length, n);
        let (mut feedback, mut damp) = (Lin::new(from.feedback, to.feedback, n), Lin::new(from.damp, to.damp, n));
        let (mut pre, mut post) = (Lin::new(from.pre, to.pre, n), Lin::new(from.post, to.post, n));
        const CEILING: f64 = 1.3;
        for (l, r) in l.iter_mut().zip(r.iter_mut()) {
            let x = self.push.take(Pair::new(*l, *r) * pre.next(), 1.0, 1.0);
            let c = damp.next();
            let back = self.line.read(length.next());
            self.damped += (back - self.damped) * c;
            let y = x + soft2(self.damped, CEILING, 1.0 / CEILING) * feedback.next();
            self.line.push(y);
            let y = y * post.next();
            *l = out(y.0[0]);
            *r = out(y.0[1]);
        }
        self.damped.flush();
    }
}
