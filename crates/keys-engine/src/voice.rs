//! One key that sounds: its tine, reed or string, its hammer and its damper.

use crate::keybed::{along, chance, hz, Noise, DISTANCE, HAMMER, HEIGHT, LEVEL, RING, TUNING};
use crate::params::{keys, reed as rp, strings as sp, tine as tp, Values, KEYS, REED, STRINGS, TINE};
use crate::strings::Strung;
use crate::struck::{Ear, Place, Struck};
use crate::{reed, tine};

/// Frames of a control step at the host's rate, and the most at the rate the voices run at.
pub const STEP: usize = 16;
pub const OVER: usize = 2 * STEP;
/// Fade of a voice that has to go, in seconds.
const CUT: f64 = 0.003;
/// A voice below this for as long is over.
const SILENT: f32 = 2e-6;
const SILENCE: f64 = 0.06;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Tine,
    Reed,
    Strings,
}

impl Kind {
    pub const COUNT: usize = 3;
    pub fn of(values: &Values) -> Self {
        match values[KEYS.at(keys::MODEL)] {
            m if m >= 1.5 => Self::Strings,
            m if m >= 0.5 => Self::Reed,
            _ => Self::Tine,
        }
    }
}

/// What the voices share in a step.
pub struct Context<'a> {
    pub values: &'a Values,
    /// Semitones: wheel and tuning.
    pub bend: f32,
    /// How far the pedal lifts the dampers, 0..=1.
    pub pedal: f32,
    pub rate: f64,
}

pub struct Voice {
    pub active: bool,
    pub key: u8,
    pub kind: Kind,
    pub held: bool,
    /// On its way out, whatever it does.
    pub cut: bool,
    /// When it was struck last: higher is later.
    pub stamp: u64,
    struck: Struck,
    strung: Strung,
    fade: f32,
    /// Note expressions: where they are, where they go.
    gain: [f32; 2],
    tuning: [f32; 2],
    /// Loudness and ringing this key has by itself.
    own: f32,
    ring: f64,
    /// Wood and felt: loudness, its fall, and two low-passes.
    thud: f32,
    thud_fall: f32,
    thud_dull: f32,
    thudded: [f32; 2],
    noise: Noise,
    /// How hard it was struck, 0..=1.
    force: f64,
    quiet: usize,
    pub peak: f32,
}

fn at(values: &Values, index: usize) -> f64 {
    f64::from(values[index])
}

/// Which pickups are heard, and how loud. The upper one is set closer: so near the bridge the strings
/// hardly move.
fn mix(values: &Values) -> [f32; 2] {
    match values[STRINGS.at(sp::PICKUP)] as usize {
        0 => [1.0, 0.0],
        1 => [0.0, 1.9],
        2 => [0.65, 1.2],
        _ => [0.9, -1.9],
    }
}

impl Voice {
    pub fn new(rate: f64) -> Self {
        Self {
            active: false,
            key: 0,
            kind: Kind::Tine,
            held: false,
            cut: false,
            stamp: 0,
            struck: Struck::new(rate),
            strung: Strung::new(rate),
            fade: 1.0,
            gain: [1.0; 2],
            tuning: [0.0; 2],
            own: 1.0,
            ring: 1.0,
            thud: 0.0,
            thud_fall: (-1.0 / (0.009 * rate)).exp() as f32,
            thud_dull: 0.05,
            thudded: [0.0; 2],
            noise: Noise::new(1),
            force: 0.0,
            quiet: 0,
            peak: 0.0,
        }
    }

    /// Where the pickup is for this key.
    fn place(&self, v: &Values) -> Place {
        let (f, key) = (hz(f64::from(self.key)), u32::from(self.key));
        let age = at(v, KEYS.at(keys::AGE));
        let far = 1.0 + 0.35 * age * chance(key, DISTANCE);
        let off = 0.35 * age * chance(key, HEIGHT);
        match self.kind {
            Kind::Reed => Place {
                gap: reed::gap(f, at(v, REED.at(rp::GAP))) * far,
                rest: reed::rest(f, at(v, REED.at(rp::HEIGHT)) + off),
            },
            _ => Place {
                gap: tine::gap(f, at(v, TINE.at(tp::GAP))) * far,
                rest: tine::rest(f, at(v, TINE.at(tp::HEIGHT)) + off),
            },
        }
    }

    /// Strikes the key. A voice that still sounds the same key is struck again as it is.
    pub fn start(&mut self, key: u8, velocity: f32, kind: Kind, v: &Values, stamp: u64) {
        let fresh = !(self.active && self.key == key && self.kind == kind);
        if fresh {
            (self.gain, self.tuning) = ([1.0; 2], [0.0; 2]);
            self.fade = 1.0;
            self.thudded = [0.0; 2];
        }
        (self.active, self.held, self.cut) = (true, true, false);
        (self.key, self.kind, self.stamp, self.quiet) = (key, kind, stamp, 0);
        self.gain[1] = 1.0;
        self.tuning[1] = 0.0;
        let k = u32::from(key);
        // No two blows are the same, but the same song always sounds the same.
        let seed = (stamp as u32).wrapping_mul(131).wrapping_add(k);
        let age = at(v, KEYS.at(keys::AGE));
        let hard = (at(v, KEYS.at(keys::HARDNESS)) + 0.18 * age * chance(k, HAMMER)).clamp(0.0, 1.0);
        let dynamics = at(v, KEYS.at(keys::DYNAMICS));
        let force = 0.7 + (f64::from(velocity) - 0.7) * dynamics;
        let force = (force * (1.0 + (0.02 + 0.05 * age) * chance(seed, HAMMER))).clamp(0.02, 1.0);
        self.force = force;
        let noise = at(v, KEYS.at(keys::NOISE));
        let f = hz(f64::from(key) + 0.03 * age * chance(k, TUNING));
        self.own = 10f64.powf(0.12 * age * chance(k, LEVEL)) as f32;
        self.ring = 2f64.powf(0.8 * age * chance(k, RING));
        self.noise = Noise::new(seed.wrapping_mul(0x85eb_ca6b));
        self.thud = (noise * noise * force * [0.10, 0.10, 0.05][kind as usize]) as f32;
        self.thud_dull = ([420.0, 600.0, 1500.0][kind as usize] * along(f, 0.25) * std::f64::consts::TAU) as f32;
        if kind == Kind::Strings {
            return self.strung.strike(f, force, hard, noise, mix(v), fresh, seed);
        }
        let place = self.place(v);
        // A finger moves the hammer at 0.08 to 1.3 m/s.
        let speed = 80.0 + 1200.0 * force.powf(1.7);
        let (ear, body, size) = match kind {
            Kind::Reed => (Ear::Plate, reed::body(f, hard), reed::size(f)),
            _ => (Ear::Magnet, tine::body(f, hard, at(v, TINE.at(tp::BELL)), at(v, TINE.at(tp::BAR))), 1.0),
        };
        self.struck.strike(ear, body, place, size, speed, fresh, seed);
    }

    pub fn let_go(&mut self, v: &Values) {
        self.held = false;
        let noise = v[KEYS.at(keys::NOISE)];
        self.thud = self.thud.max(noise * noise * [0.030, 0.035, 0.03][self.kind as usize]);
        // The host may have it sound again from where it is.
        self.quiet = 0;
    }

    /// Fades it out within 3 ms.
    pub fn cut_off(&mut self) {
        self.cut = true;
    }

    pub fn clear(&mut self) {
        (self.active, self.held, self.cut) = (false, false, false);
        self.peak = 0.0;
    }

    pub fn express_gain(&mut self, gain: f32) {
        self.gain[1] = gain;
    }
    pub fn express_tuning(&mut self, semitones: f32) {
        self.tuning[1] = semitones;
    }

    /// How far the tip swings, mm.
    pub fn swing(&self) -> f32 {
        if self.kind == Kind::Strings { self.peak } else { self.struck.seen() as f32 }
    }

    /// Adds the next `n` frames to the bus of its instrument.
    pub fn render(&mut self, cx: &Context, buses: &mut [[f32; OVER]; Kind::COUNT], n: usize) {
        let v = cx.values;
        let seconds = n as f64 / cx.rate;
        let glide = (1.0 - (-seconds / 0.006).exp()) as f32;
        let from = self.gain[0] * self.fade;
        for x in [&mut self.gain, &mut self.tuning] {
            let d = x[1] - x[0];
            x[0] = if d.abs() < 1e-4 { x[1] } else { x[0] + d * glide };
        }
        if self.cut {
            self.fade = (self.fade - (seconds / CUT) as f32).max(0.0);
        }
        let to = self.gain[0] * self.fade;
        let pitch = f64::from((cx.bend + self.tuning[0]) / 12.0).exp2();
        let ring = at(v, KEYS.at(keys::DECAY)) * self.ring;
        let release = at(v, KEYS.at(keys::RELEASE));
        let noise = at(v, KEYS.at(keys::NOISE));
        let mut own = [0.0f32; OVER];
        let out = &mut own[..n];
        if self.kind == Kind::Strings {
            let held = self.held || cx.pedal >= 0.5;
            self.strung.render(out, held, pitch, ring, release, at(v, STRINGS.at(sp::MUTE)), mix(v), noise);
        } else {
            let lift = if self.held { 1.0 } else { f64::from(cx.pedal) };
            // Half way up the felt only brushes.
            let lift = 1.0 - (1.0 - lift).powi(3);
            let place = self.place(v);
            let bark = if self.kind == Kind::Reed { reed::bark(at(v, REED.at(rp::DRIVE)), self.force) } else { 1.0 };
            self.struck.render(out, place, pitch, ring, release, lift, noise, bark);
        }
        let mut thud = self.thud;
        let dull = (self.thud_dull / cx.rate as f32).min(0.5);
        let step = (to - from) / n as f32;
        let mut gain = from;
        let mut peak = 0.0f32;
        for (x, bus) in out.iter_mut().zip(&mut buses[self.kind as usize]) {
            if thud > 1e-6 || self.thudded[1].abs() > 1e-7 {
                thud *= self.thud_fall;
                self.thudded[0] += dull * (thud * self.noise.next() - self.thudded[0]);
                self.thudded[1] += dull * (self.thudded[0] - self.thudded[1]);
                *x += 4.0 * (self.thudded[0] - self.thudded[1]);
            }
            gain += step;
            let y = *x * gain * self.own;
            peak = peak.max(y.abs());
            *bus += y;
        }
        self.thud = thud;
        self.peak = peak.max(self.peak * (1.0 - glide));
        self.quiet = if peak < SILENT { self.quiet + n } else { 0 };
        if self.fade <= 0.0 || self.quiet as f64 > SILENCE * cx.rate || !peak.is_finite() {
            self.clear();
        }
    }
}
