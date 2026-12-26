//! The preamp of a sound system: three bands that can be taken away and thrown back in.
//!
//! The bands meet at 150 Hz and 2.5 kHz, four poles each side (Linkwitz and Riley), and add up to
//! something flat: with everything level only the phases turn. In front of them the big stepped knob of
//! [`crate::Desk`], if wanted.

use crate::desk::Desk;
use crate::grid::{Glide, Steps};
use crate::section::{Coefs, Section};
use crate::{DeskSettings, IsolatorSettings};
use bass_fx::parts::{db, guard, out, peak_of, unit, Pair, Tail};
use std::f64::consts::FRAC_1_SQRT_2;

const LOW: f64 = 150.0;
const HIGH: f64 = 2500.0;
/// Loudest a band can be made, dB.
const BOOST: f64 = 9.0;

/// Three-band isolator, stereo, in place.
pub struct Isolator {
    sr: f64,
    target: IsolatorSettings,
    clock: usize,
    gains: Glide<3>,
    s: [Section; 9],
    /// Low and high of the first crossover, all of the second turned, low and high of the second.
    c: [Coefs; 5],
    knob: Desk,
    tail: Tail,
}

/// Gone at 0, level in the middle, louder above.
fn band(knob: f32, kill: bool) -> f64 {
    let knob = 2.0 * unit(knob);
    match knob {
        _ if kill => 0.0,
        k if k < 1.0 => k * k,
        k => db(BOOST * (k - 1.0)),
    }
}

impl Isolator {
    pub fn new(sample_rate: f64) -> Self {
        let sr = sample_rate.max(8000.0);
        let q = FRAC_1_SQRT_2;
        let c = [
            Coefs::low([LOW; 2], q, sr),
            Coefs::high(LOW, q, sr),
            Coefs::turn(HIGH, q, sr),
            Coefs::low([HIGH; 2], q, sr),
            Coefs::high(HIGH, q, sr),
        ];
        let (target, gains) = (IsolatorSettings::default(), Glide::new(0.0035, sr));
        Self { sr, target, clock: 0, gains, s: [Section::default(); 9], c, knob: Desk::new(sr), tail: Tail::new() }
    }

    pub fn set(&mut self, settings: &IsolatorSettings) {
        self.target = *settings;
        self.knob.set(&DeskSettings { highpass: settings.highpass, lowpass: 20_000.0 });
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        self.steps(l, r);
    }

    pub fn reset(&mut self) {
        self.gains.reset();
        self.s = [Section::default(); 9];
        self.knob.reset();
        self.clock = 0;
        self.tail = Tail::new();
    }

    pub fn idle(&self) -> bool {
        self.tail.over((0.08 * self.sr) as usize) && self.knob.idle()
    }
}

impl Steps for Isolator {
    fn clock(&mut self) -> &mut usize {
        &mut self.clock
    }

    fn steer(&mut self) {
        let s = &self.target;
        self.gains.step(&[band(s.low, s.kill_low), band(s.mid, s.kill_mid), band(s.high, s.kill_high)]);
        self.s.iter_mut().for_each(Section::flush);
    }

    fn piece(&mut self, at: usize, l: &mut [f32], r: &mut [f32]) {
        let input = peak_of(l, r);
        self.knob.process(l, r);
        let [low, mid, high] = std::array::from_fn(|i| self.gains.line(i, at));
        let [low1, high1, turn, low2, high2] = &self.c;
        for (i, (l, r)) in l.iter_mut().zip(r.iter_mut()).enumerate() {
            let x = Pair::new(guard(*l), guard(*r));
            let s = &mut self.s;
            let under = s[0].tick(low1, x);
            let under = s[1].tick(low1, under);
            let under = s[2].tick(turn, under);
            let over = s[3].tick(high1, x);
            let over = s[4].tick(high1, over);
            let middle = s[5].tick(low2, over);
            let middle = s[6].tick(low2, middle);
            let top = s[7].tick(high2, over);
            let top = s[8].tick(high2, top);
            let y = under * low.at(i) + middle * mid.at(i) + top * high.at(i);
            (*l, *r) = (out(y.0[0]), out(y.0[1]));
        }
        self.tail.feed(input.max(peak_of(l, r)), l.len());
    }
}
