//! Two germanium transistors and hardly anything else.
//!
//! The first one is biased near one end of its range: it rounds one half of the wave early and
//! gently. The second throws the result against the rails, one side squarer than the other. The
//! capacitor between the notes and the first base charges up under loud playing and moves the
//! working point, so the wave gets lopsided as it gets loud and evens out as it fades: that is what
//! keeps a fuzz from sounding like a square wave generator. Quiet playing stays in the middle and
//! cleans up.
//!
//! A dying battery lowers the working point of the second transistor until quiet parts do not
//! open it at all.

use crate::mono::{between, each, flush, peak, rate, Over4};
use crate::{FuzzSettings, MAX_BLOCK};
use bass_fx::parts::{clamp, db, limit, unit, Lin, Tail};

const OVER: usize = 4;
/// Where the tone control tips over.
const TONE_HZ: f64 = 750.0;
/// What keeps chords and single notes as loud as they came, in dB per tenth of the gain knob:
/// measured with `amp-probe fuzz`.
const MAKEUP: [f64; 11] = [-9.4, -12.1, -14.2, -15.8, -16.8, -17.5, -17.9, -18.2, -18.4, -18.5, -18.6];

#[derive(Clone, Copy)]
struct Sound {
    gain: f64,
    makeup: f64,
    low: f64,
    high: f64,
    /// How far the second transistor is shut, and how high its rail is.
    shut: f64,
    rail: f64,
}

/// Fuzz pedal.
#[derive(Clone)]
pub struct Fuzz {
    sr: f64,
    target: FuzzSettings,
    now: Option<(Sound, f64)>,
    over: Over4,
    /// Lows taken out on the way in, charge of the input capacitor, lows taken out on the way out.
    thin: f64,
    charge: f64,
    dc: f64,
    tone: f64,
    round: f64,
    tail: Tail,
}

/// The first transistor: gentle, one side sooner than the other.
#[inline(always)]
fn first(x: f64) -> f64 {
    // 1 / height squared of either side.
    let steep = if x > 0.0 { 1.0 / (0.7 * 0.7) } else { 1.0 / (1.6 * 1.6) };
    x / (1.0 + steep * x * x).sqrt()
}

/// The second: nearly straight up to the rail, then flat. The other side has a softer shoulder.
#[inline(always)]
fn second(x: f64, rail: f64) -> f64 {
    let x = limit(x / rail, 6.0);
    let q = x * x;
    // Fourth root of 1 + x^4 above, square root of 1 + (x / 0.9)^2 below.
    let bend = (1.0 + q * if x > 0.0 { q } else { 1.0 / 0.81 }).sqrt();
    rail * x / if x > 0.0 { bend.sqrt() } else { bend }
}

fn sound(s: &FuzzSettings) -> Sound {
    let gain = unit(s.gain);
    let tone = 2.0 * unit(s.tone) - 1.0;
    let starve = unit(s.starve);
    let makeup = db(between(&MAKEUP, gain) + 5.0 * starve);
    let (low, high) = if tone < 0.0 { (db(-1.5 * tone), db(20.0 * tone)) } else { (db(-13.0 * tone), db(5.0 * tone)) };
    let shut = starve * starve * (0.2 + 0.7 * gain);
    Sound { gain: db(3.0 + 41.0 * gain), makeup, low, high, shut, rail: 1.0 - 0.45 * starve }
}

impl Fuzz {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sr: sample_rate.max(8000.0),
            target: FuzzSettings::default(),
            now: None,
            over: Over4::new(),
            thin: 0.0,
            charge: 0.0,
            dc: 0.0,
            tone: 0.0,
            round: 0.0,
            tail: Tail::new(),
        }
    }

    pub fn set(&mut self, settings: &FuzzSettings) {
        self.target = *settings;
    }

    pub fn process(&mut self, x: &mut [f32]) {
        x.chunks_mut(MAX_BLOCK).for_each(|x| self.block(x));
    }

    fn block(&mut self, x: &mut [f32]) {
        let n = x.len();
        let input = peak(x);
        let to = sound(&self.target);
        let level = db(clamp(self.target.level, -24.0, 12.0));
        let (from, level_from) = self.now.replace((to, level)).unwrap_or((to, level));
        let mut four = [0.0; MAX_BLOCK * OVER];
        let four = &mut four[..n * OVER];
        self.over.up(x, four);
        let lin = |f: fn(&Sound) -> f64| Lin::new(f(&from), f(&to), n);
        let (mut gain, mut makeup, mut low, mut high) = (lin(|s| s.gain), lin(|s| s.makeup), lin(|s| s.low), lin(|s| s.high));
        let (mut shut, mut rail) = (lin(|s| s.shut), lin(|s| s.rail));
        let sr = self.sr * OVER as f64;
        let pole = |hz: f64| rate(1.0 / (std::f64::consts::TAU * hz), sr);
        let (thin_c, dc_c, tone_c, round_c) = (pole(35.0), pole(18.0), pole(TONE_HZ), pole(6500.0));
        let (fill, drain) = (rate(0.004, self.sr), rate(0.045, self.sr));
        for v in four.as_chunks_mut::<OVER>().0 {
            let gain = gain.next();
            let x = v.map(|v| {
                self.thin += (v - self.thin) * thin_c;
                (v - self.thin) * gain
            });
            // The base conducts on loud peaks and leaves the capacitor charged.
            let over = 0.25 * x.iter().map(|x| if *x > 0.8 { limit(*x - 0.8, 6.0) } else { 0.0 }).sum::<f64>();
            let charge = self.charge;
            self.charge += if over > 0.0 { (0.27 * over - charge) * fill } else { -charge * drain };
            let (shut, rail) = (shut.next(), rail.next());
            // Shut: nothing passes until the wave is over the edge, on both sides, but one opens late.
            let (up, down) = (1.1 * shut, -1.8 * shut);
            let y = each(x, |x| {
                let y = first(x - charge) * 2.6;
                second(y - if y > up { up } else if y < down { down } else { y }, rail)
            });
            let (low, high) = (low.next(), high.next());
            let makeup = makeup.next();
            *v = y.map(|y| {
                self.round += (y - self.round) * round_c;
                let y = self.round;
                self.dc += (y - self.dc) * dc_c;
                let y = y - self.dc;
                self.tone += (y - self.tone) * tone_c;
                (self.tone * low + (y - self.tone) * high) * makeup
            });
        }
        self.over.down(four, x, Lin::new(level_from, level, n));
        for v in [&mut self.thin, &mut self.charge, &mut self.dc, &mut self.tone, &mut self.round] {
            flush(v);
        }
        self.tail.feed(input.max(peak(x)), n);
    }

    pub fn reset(&mut self) {
        self.now = None;
        self.over.reset();
        (self.thin, self.charge, self.dc, self.tone, self.round) = (0.0, 0.0, 0.0, 0.0, 0.0);
        self.tail = Tail::new();
    }

    pub fn idle(&self) -> bool {
        self.tail.over((0.05 * self.sr) as usize)
    }
}
