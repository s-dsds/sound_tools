//! From the pickups to the output: what each instrument's own circuit does to it, the preamp, the
//! speaker, the tremolo and the volume.

use crate::params::{amp, master, strings, trem, Values, AMP, MASTER, STRINGS, TREM};
use crate::voice::{Kind, OVER, STEP};
use amp_kit::{Cab, CabKind, CabSettings};
use bass_fx::Down2;
use dsp_kit::filter::{one_pole_coef, OnePole, Svf, SvfCoefs};
use std::f32::consts::{PI, TAU};

/// Loudness of each instrument: a firm chord of any of them drives the preamp alike.
const LEVELS: [f32; Kind::COUNT] = [1.6, 8.0, 0.55];
/// Level of a firm note that Drive leaves as loud as it is.
const NOMINAL: f32 = 0.3;
/// Off centre: the even harmonics of one tube.
const BIAS: f32 = 0.22;

/// A first-order filter in two halves.
#[derive(Clone, Copy, Default)]
struct Twice([OnePole; 2]);

impl Twice {
    fn low(&mut self, c: f32, x: f32) -> f32 {
        let y = self.0[0].low(c, x);
        self.0[1].low(c, y)
    }
    fn high(&mut self, c: f32, x: f32) -> f32 {
        let y = self.0[0].high(c, x);
        self.0[1].high(c, y)
    }
}

/// The four switches of the string keyboard. Its circuit has four paths side by side, two high-passes
/// and two low-passes; what is switched on is added up. With none on the real one is silent: here
/// nothing is filtered then.
struct Tone {
    coil: SvfCoefs,
    coiled: Svf,
    coefs: [f32; 4],
    brilliant: Twice,
    treble: OnePole,
    medium: OnePole,
    soft: Twice,
    /// Gains of the four paths and of none, gliding.
    gains: [f32; 5],
}

impl Tone {
    fn new(rate: f64) -> Self {
        Self {
            // Coil and cable.
            coil: SvfCoefs::new(6800.0, 1.1, rate),
            coiled: Svf::default(),
            coefs: [1500.0, 650.0, 1700.0, 520.0].map(|hz| one_pole_coef(hz, rate)),
            brilliant: Twice::default(),
            treble: OnePole::default(),
            medium: OnePole::default(),
            soft: Twice::default(),
            gains: [0.0; 5],
        }
    }
    fn target(v: &Values) -> [f32; 5] {
        let on = [strings::BRILLIANT, strings::TREBLE, strings::MEDIUM, strings::SOFT].map(|i| v[STRINGS.at(i)] >= 0.5);
        let count = on.iter().filter(|o| **o).count();
        // Two paths carry the same highs: more of them are not twice as loud.
        let less = 1.0 / (count.max(1) as f32).sqrt();
        let gain = |i: usize, g: f32| if on[i] { g * less } else { 0.0 };
        [gain(0, 2.4), gain(1, 1.4), gain(2, 1.2), gain(3, 1.7), f32::from(count == 0)]
    }
    fn process(&mut self, v: &Values, glide: f32, x: &mut [f32]) {
        let to = Self::target(v);
        for x in x {
            for (g, to) in self.gains.iter_mut().zip(to) {
                *g += glide * (to - *g);
            }
            let y = self.coiled.tick(&self.coil, *x).low;
            *x = self.gains[0] * self.brilliant.high(self.coefs[0], y)
                + self.gains[1] * self.treble.high(self.coefs[1], y)
                + self.gains[2] * self.medium.low(self.coefs[2], y)
                + self.gains[3] * self.soft.low(self.coefs[3], y)
                + self.gains[4] * y;
        }
    }
}

pub struct Output {
    rate: f64,
    over: usize,
    tone: Tone,
    coil: SvfCoefs,
    coiled: Svf,
    /// The little amp behind the reeds.
    reeded: (f32, OnePole),
    /// Below the lowest note there is only thumping.
    rumble: (f32, [OnePole; 2]),
    glide: f32,
    /// How much of the preamp is in, how hard it is driven, and what makes up for that.
    amped: f32,
    drive: [f32; 2],
    bias_out: f32,
    down: Down2,
    shelves: ((f32, OnePole), (f32, OnePole)),
    gains: [f32; 2],
    slow: f32,
    cab: Cab,
    /// Frames until a speaker switched off may rest.
    cab_left: usize,
    /// Nothing has gone through yet.
    fresh: bool,
    phase: f32,
    depth: f32,
    volume: f32,
    /// What the tremolo does right now, left and right.
    pub sway: [f32; 2],
}

fn from_db(db: f32) -> f32 {
    10f32.powf(0.05 * db)
}

/// Gain for a drive of 0..=1, and what makes a firm note as loud after it as before.
fn driven(drive: f32) -> [f32; 2] {
    let gain = 70f32.powf(drive);
    [gain, (1.0 + (gain * NOMINAL).powi(2)).sqrt() / gain]
}

/// The curve of the preamp, 1 steep in the middle.
fn curve(x: f32) -> f32 {
    let t = BIAS.tanh();
    ((x + BIAS).tanh() - t) / (1.0 - t * t)
}

/// The preamp's curve at a drive, for drawing.
pub fn drive_curve(drive: f32, x: f32) -> f32 {
    let [gain, back] = driven(drive);
    curve(gain * x) * back
}

/// Straight up to 0.8, then ever flatter: never over 1.
fn ceiling(x: f32) -> f32 {
    let a = x.abs();
    if a <= 0.8 { x } else { (0.8 + 0.2 * ((a - 0.8) / 0.2).tanh()).copysign(x) }
}

impl Output {
    /// `rate` is the host's; the voices run at `over` times that.
    pub fn new(rate: f64, over: usize) -> Self {
        // The first `reset` sets what follows the knobs.
        let fast = rate * over as f64;
        Self {
            rate,
            over,
            tone: Tone::new(fast),
            coil: SvfCoefs::new(7500.0, 0.75, fast),
            coiled: Svf::default(),
            reeded: (one_pole_coef(6500.0, fast), OnePole::default()),
            rumble: (one_pole_coef(18.0, fast), [OnePole::default(); 2]),
            glide: one_pole_coef(40.0, fast),
            amped: 0.0,
            drive: [1.0; 2],
            bias_out: 0.0,
            down: Down2::new(),
            shelves: ((one_pole_coef(180.0, rate), OnePole::default()), (one_pole_coef(2200.0, rate), OnePole::default())),
            gains: [1.0; 2],
            slow: one_pole_coef(40.0, rate),
            cab: Cab::new(rate),
            cab_left: 0,
            fresh: true,
            phase: 0.0,
            depth: 0.0,
            volume: 0.0,
            sway: [1.0; 2],
        }
    }

    /// Forgets the sound; the knobs count as they are now.
    pub fn reset(&mut self, v: &Values) {
        let t = &mut self.tone;
        (t.coiled, t.brilliant, t.treble) = (Svf::default(), Twice::default(), OnePole::default());
        (t.medium, t.soft, t.gains) = (OnePole::default(), Twice::default(), Tone::target(v));
        self.coiled.reset();
        for x in [&mut self.reeded.1, &mut self.shelves.0.1, &mut self.shelves.1.1] {
            x.reset();
        }
        self.rumble.1 = [OnePole::default(); 2];
        self.amped = f32::from(v[AMP.at(amp::ON)] >= 0.5);
        self.drive = driven(v[AMP.at(amp::DRIVE)]);
        self.bias_out = 0.0;
        self.down.reset();
        self.gains = [from_db(v[AMP.at(amp::BASS)]), from_db(v[AMP.at(amp::TREBLE)])];
        self.cab.reset();
        (self.cab_left, self.fresh) = (0, true);
        self.phase = 0.0;
        self.depth = Self::depth(v);
        self.volume = Self::volume(v);
        self.sway = [1.0; 2];
    }

    fn depth(v: &Values) -> f32 {
        if v[TREM.at(trem::ON)] >= 0.5 { v[TREM.at(trem::DEPTH)] } else { 0.0 }
    }

    fn volume(v: &Values) -> f32 {
        let db = v[MASTER.at(master::VOLUME)];
        if db <= -60.0 { 0.0 } else { from_db(db) }
    }

    /// Makes [`STEP`] frames of what the voices put on the buses, which are used up.
    pub fn process(&mut self, v: &Values, buses: &mut [[f32; OVER]; Kind::COUNT], out: &mut [[f32; STEP]; 2]) {
        let n = STEP * self.over;
        let mut mono = [0.0f32; OVER];
        self.gather(v, buses, &mut mono[..n]);
        self.preamp(v, &mut mono[..n]);
        let mut x = [0.0f32; STEP];
        if self.over == 2 {
            let mut same = [0.0f32; STEP];
            self.down.process([&mono, &mono], [&mut x, &mut same]);
        } else {
            x.copy_from_slice(&mono[..STEP]);
        }
        self.shelve(v, &mut x);
        self.speaker(v, &x, out);
        self.finish(v, out);
    }

    /// Each instrument through its own circuit, added up.
    fn gather(&mut self, v: &Values, buses: &mut [[f32; OVER]; Kind::COUNT], out: &mut [f32]) {
        let [tine, reed, strung] = buses;
        self.tone.process(v, self.glide, &mut strung[..out.len()]);
        for (((o, t), r), s) in out.iter_mut().zip(tine).zip(reed).zip(strung) {
            let t = self.coiled.tick(&self.coil, *t).low;
            let r = self.reeded.1.low(self.reeded.0, *r);
            let x = LEVELS[0] * t + LEVELS[1] * r + LEVELS[2] * *s;
            let x = self.rumble.1[0].high(self.rumble.0, x);
            *o = self.rumble.1[1].high(self.rumble.0, x);
        }
        self.tone.coiled.flush();
        self.coiled.flush();
    }

    fn preamp(&mut self, v: &Values, x: &mut [f32]) {
        let on = f32::from(v[AMP.at(amp::ON)] >= 0.5);
        let to = driven(v[AMP.at(amp::DRIVE)]);
        for x in x {
            self.amped += self.glide * (on - self.amped);
            for (d, to) in self.drive.iter_mut().zip(to) {
                *d += self.glide * (to - *d);
            }
            let y = curve(self.drive[0] * *x) * self.drive[1];
            // A chord pushes the lopsided curve off its middle.
            self.bias_out += self.rumble.0 * (y - self.bias_out);
            *x += self.amped * (y - self.bias_out - *x);
        }
    }

    fn shelve(&mut self, v: &Values, x: &mut [f32]) {
        let on = v[AMP.at(amp::ON)] >= 0.5;
        let to = [amp::BASS, amp::TREBLE].map(|i| if on { from_db(v[AMP.at(i)]) } else { 1.0 });
        for x in x {
            for (g, to) in self.gains.iter_mut().zip(to) {
                *g += self.slow * (to - *g);
            }
            let low = self.shelves.0.1.low(self.shelves.0.0, *x);
            let high = self.shelves.1.1.high(self.shelves.1.0, *x);
            *x += (self.gains[0] - 1.0) * low + (self.gains[1] - 1.0) * high;
        }
    }

    fn speaker(&mut self, v: &Values, x: &[f32; STEP], out: &mut [[f32; STEP]; 2]) {
        let kind = match v[AMP.at(amp::SPEAKER)] as usize {
            1 => CabKind::Open1x12,
            2 => CabKind::Open2x12,
            3 => CabKind::Open4x10,
            _ => CabKind::Off,
        };
        // A speaker that has rested would start at once: it has to hear the straight sound first, to fade
        // from there.
        let kind = if self.cab_left == 0 && !self.fresh { (kind, CabKind::Off) } else { (kind, kind) };
        self.fresh = false;
        if kind.0 != CabKind::Off {
            self.cab_left = (0.05 * self.rate) as usize;
        }
        if self.cab_left == 0 {
            *out = [*x; 2];
            return;
        }
        self.cab_left = self.cab_left.saturating_sub(STEP);
        self.cab.set(&CabSettings { kind: kind.1, mic: 0.35, direct: 0.0 });
        let [l, r] = out;
        self.cab.process(x, x, l, r);
        if self.cab_left == 0 {
            self.cab.reset();
        }
    }

    /// Tremolo, volume, ceiling. The lamp and the light-sensitive resistor of the originals swing
    /// smoothly and stay a little longer on the bright side.
    fn finish(&mut self, v: &Values, out: &mut [[f32; STEP]; 2]) {
        let step = v[TREM.at(trem::RATE)] / self.rate as f32;
        let apart = PI * v[TREM.at(trem::WIDTH)];
        let (depth, volume) = (Self::depth(v), Self::volume(v));
        let [l, r] = out;
        for (l, r) in l.iter_mut().zip(r) {
            self.depth += self.slow * (depth - self.depth);
            self.volume += self.slow * (volume - self.volume);
            if self.depth > 1e-4 {
                self.phase += step;
                if self.phase >= 1.0 {
                    self.phase -= 1.0;
                }
                let dark = |turn: f32| (0.5 - 0.5 * (TAU * self.phase + turn).cos()).powf(1.4);
                let makeup = 1.0 + 0.4 * self.depth;
                self.sway = [makeup * (1.0 - self.depth * dark(0.0)), makeup * (1.0 - self.depth * dark(apart))];
            } else {
                (self.sway, self.phase) = ([1.0; 2], 0.0);
            }
            *l = ceiling(*l * self.sway[0] * self.volume);
            *r = ceiling(*r * self.sway[1] * self.volume);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drive_keeps_a_firm_note_as_loud_and_flattens_a_loud_one() {
        for drive in [0.0, 0.3, 0.7, 1.0] {
            let y = drive_curve(drive, NOMINAL);
            assert!((0.6..1.45).contains(&(y / NOMINAL)), "{drive}: {y}");
        }
        assert!(drive_curve(1.0, 0.9) < 1.3 * drive_curve(1.0, 0.3));
        assert!((drive_curve(0.0, 0.01) / 0.01 - 1.0).abs() < 0.12);
    }

    #[test]
    fn nothing_gets_over_the_ceiling_and_quiet_things_do_not_meet_it() {
        assert_eq!(ceiling(-0.5), -0.5);
        assert!(ceiling(9.0) <= 1.0 && ceiling(-9.0) >= -1.0 && ceiling(0.9) > 0.88);
    }
}
