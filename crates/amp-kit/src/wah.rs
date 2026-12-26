//! The wah: one resonance that a foot moves, with its sharpness and loudness tied to it.
//!
//! In the circuit an inductor and a capacitor ring, and the pedal changes how large the capacitor
//! seems. Holters and Zoelzer (DAFx-11, fig. 4) measured a CryBaby and Smith (CCRMA, "Adding a Wah
//! Pedal") fitted another. Both show the same thing, which is what makes it talk:
//!
//! * the slope under the peak never moves (-10 dB at 100 Hz, 6 dB per octave), so the peak climbs
//!   it on the way to the toe and leaves more and more highs behind it;
//! * the peak is narrow at the heel (Q about 9 at 450 Hz) and wide at the toe (about 1.8 at
//!   2.2 kHz): Q falls as one over the frequency;
//! * loud notes flatten the peak smoothly, by some 13 dB in the end.
//!
//! All but the first is what a throat and a mouth do, too.

use crate::mono::{flush, peak, rate, Over2};
use crate::{WahModel, WahSettings, MAX_BLOCK};
use bass_fx::parts::{clamp, guard, limit, out, soft, unit, warp, Lin, Tail};

/// Frames between new tunings, counted by the unit itself.
const GRID: usize = 16;
/// How much a loud peak widens itself, and where the transistors stop.
const FLATTEN: f64 = 1.6;
const CEILING: f64 = 1.5;
/// Gain that makes a strummed chord as loud at the default pedal as without it.
const LEVEL: [f64; 4] = [0.74, 0.7, 0.74, 0.95];
const LN_1000: f64 = 3.0 * std::f64::consts::LN_10;
/// How well the Envelope hears: a full chord, peaks at 0.4, opens it nearly as far as Depth allows,
/// a soft one by half.
const EAR: f64 = 10.0;
/// How long one model takes to fade out, and the next one to fade in, in seconds.
const MODEL_FADE: f64 = 0.004;

/// Where the pedal is, as the filter needs it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Tune {
    g: f64,
    k: f64,
    /// Loudness of the ringing part, of what is above it, and of what is under it.
    ring: f64,
    air: f64,
    body: f64,
}

fn tune(s: &WahSettings, model: WahModel, pedal: f64, sr: f64) -> Tune {
    let heel = clamp(s.heel, 150.0, 1200.0);
    let toe = clamp(s.toe, 800.0, 5000.0).max(heel);
    // Everything here goes by ratios, so it is worked out in logarithms.
    let high = heel.ln() + (toe / heel).ln() * pedal;
    let hz = high.exp();
    let at = hz * 1e-3;
    let to = |power: f64| (power * (high - LN_1000)).exp();
    let sharp = 3.0 * (unit(s.reso) - 0.55);
    let (q, ring, air, body) = match model {
        WahModel::Weeper => (4.0 / at, at, 0.0, 0.0),
        // Holds its note at the toe, and lets the hiss of a scratch past.
        WahModel::Prowler => (5.2 * to(-0.45), 0.95 * to(0.7), 0.05 + 0.13 * pedal, 0.0),
        // Rounder, and never quite without the body of the note.
        WahModel::Velvet => (2.9 * to(-0.6), 1.15 * to(0.8), 0.0, 0.16),
        WahModel::Envelope => (3.4, 1.0, 0.0, 0.3),
    };
    // Sharper is louder at the peak, but not by all of it.
    let ring = ring * (-0.4 * sharp).exp2();
    let q = (q * sharp.exp2()).clamp(0.7, 24.0);
    let level = LEVEL[model as usize];
    Tune { g: warp(hz, sr), k: 1.0 / q, ring: ring * level, air: air * level, body: body * level }
}

/// Wah pedal with four characters.
#[derive(Clone)]
pub struct Wah {
    sr: f64,
    target: WahSettings,
    playing: WahModel,
    /// 1, except around a change of model.
    present: f64,
    /// Pedal and mix at the end of the last block.
    now: Option<[f64; 2]>,
    pedal: Lin,
    at: f64,
    over: Over2,
    band: f64,
    low: f64,
    /// Loudness of the peak one step ago.
    ringing: f64,
    glide: [Lin; 5],
    last: Option<Tune>,
    left: usize,
    /// Loudness of the playing, for the Envelope.
    touch: f64,
    tail: Tail,
}

impl Wah {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sr: sample_rate.max(8000.0),
            target: WahSettings::default(),
            playing: WahModel::Weeper,
            present: 1.0,
            now: None,
            pedal: Lin::STILL,
            at: 0.0,
            over: Over2::new(),
            band: 0.0,
            low: 0.0,
            ringing: 0.0,
            glide: [Lin::STILL; 5],
            last: None,
            left: 0,
            touch: 0.0,
            tail: Tail::new(),
        }
    }

    pub fn set(&mut self, settings: &WahSettings) {
        self.target = *settings;
    }

    /// Where the peak is now, in Hz: for drawing.
    pub fn peak_hz(&self) -> f32 {
        self.last.map_or(0.0, |t| (t.g.atan() * 2.0 * self.sr / std::f64::consts::PI) as f32)
    }

    pub fn process(&mut self, x: &mut [f32]) {
        x.chunks_mut(MAX_BLOCK).for_each(|x| self.block(x));
    }

    /// Works out the next `GRID` frames.
    fn steer(&mut self) {
        let mut pedal = self.at;
        if self.playing == WahModel::Envelope {
            pedal += (1.0 - pedal) * unit(self.target.depth) * soft(EAR * self.touch);
        }
        let to = tune(&self.target, self.playing, limit(pedal, 1.0), 2.0 * self.sr);
        let was = self.last.replace(to).unwrap_or(to);
        let lin = |a: f64, b: f64| Lin::new(a, b, GRID);
        self.glide = [lin(was.g, to.g), lin(was.k, to.k), lin(was.ring, to.ring), lin(was.air, to.air), lin(was.body, to.body)];
    }

    fn block(&mut self, x: &mut [f32]) {
        let n = x.len();
        let s = self.target;
        let input = peak(x);
        if self.now.is_none() {
            self.playing = s.model;
            self.present = 1.0;
        }
        let step = n as f64 / (MODEL_FADE * self.sr);
        let goal = if self.playing == s.model { (self.present + step).min(1.0) } else { (self.present - step).max(0.0) };
        let mut present = Lin::new(self.present, goal, n);
        self.present = goal;
        let to = [unit(s.pedal), unit(s.mix)];
        let from = self.now.replace(to).unwrap_or(to);
        self.pedal = Lin::new(from[0], to[0], n);
        self.at = from[0];
        let mut mix = Lin::new(from[1], to[1], n);
        let foot = 1e-3 * clamp(s.foot, 5.0, 400.0);
        let (rise, fall) = (rate(0.1 * foot, self.sr), rate(2.5 * foot, self.sr));

        for x in x.iter_mut() {
            let v = f64::from(guard(*x));
            self.touch += (v.abs() - self.touch) * if v.abs() > self.touch { rise } else { fall };
            self.at = self.pedal.next();
            if self.left == 0 {
                self.left = GRID;
                self.steer();
            }
            self.left -= 1;
            let [g, k, ring, air, body] = self.glide.each_mut().map(Lin::next);
            // Loud ringing meets more resistance, and the inductor gives way: the peak gets wider
            // and moves up a little, as a voice does when it is raised.
            let push = limit(self.ringing * self.ringing, 4.0);
            let k = k * (1.0 + FLATTEN * push);
            let g = g * (1.0 + 0.04 * push);
            let a = 1.0 / (1.0 + g * (g + k));
            let mix = mix.next() * present.next();
            let (band, low, ringing) = (&mut self.band, &mut self.low, &mut self.ringing);
            let y = self.over.tick(v, |x| {
                x.map(|x| {
                    let b = (*band + (x - *low) * g) * a;
                    let l = *low + b * g;
                    *band = 2.0 * b - *band;
                    *low = 2.0 * l - *low;
                    *ringing = b * ring;
                    let wet = *ringing + (x - b * k - l) * air + l * body;
                    let wet = CEILING * soft(wet * (1.0 / CEILING));
                    x + (wet - x) * mix
                })
            });
            *x = out(y);
        }
        self.over.flush();
        self.at = to[0];
        flush(&mut self.band);
        flush(&mut self.low);
        flush(&mut self.ringing);
        flush(&mut self.touch);
        self.tail.feed(input.max(peak(x)), n);
        if self.playing != s.model && goal == 0.0 {
            self.playing = s.model;
            self.silence();
        }
    }

    fn silence(&mut self) {
        (self.band, self.low, self.ringing) = (0.0, 0.0, 0.0);
        self.last = None;
        self.left = 0;
    }

    pub fn reset(&mut self) {
        self.silence();
        self.over.reset();
        self.touch = 0.0;
        self.now = None;
        self.tail = Tail::new();
    }

    pub fn idle(&self) -> bool {
        self.tail.over((0.05 * self.sr) as usize)
    }
}
