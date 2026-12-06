//! Cymbal: crash, ride, splash, china, from a 14-inch splash to a 22-inch ride.
//!
//! * The bow: up to 160 inharmonic modes from a couple of hundred hertz to 18 kHz, laid out by
//!   Character and Size, the higher ones dying faster.
//! * The strike: an impulse excites mostly the lower and middle modes, their levels falling off
//!   faster on soft hits and with a soft stick, roughened by a little noise. Stick sets how hard
//!   the tip is, and the click it makes.
//! * Bloom: a cymbal does not keep the spectrum it was struck with. Its bending waves pass energy
//!   upwards, so over the first tenth of a second the sound opens up into a bright wash, then
//!   darkens as it dies. A noise feed that swells and fades drives the upper modes, and a
//!   noise wash whose brightness follows it fills the spaces between them (Wash).
//! * Ping and Bell: a ride's few strong partials where the stick lands, and the handful of loud,
//!   long, bell-like partials of a hit on the cup.
//! * Trash: the rough, buzzy flutter of a china, from the bow rattling at low frequencies.

use crate::dsp::{burst_scale, lerp, lerp_log, noise_scale, Burst, Pulse, Resonator, Rng, BLOCK, MAX_MODES, TOP_HZ};
use crate::plate::{add, band_level, partials, sparse_boost, Field};
use crate::voice::{Core, Strike, Var};
use crate::{Shape, Spec, SOUND_PARAMS};
use dsp_kit::filter::{Svf, SvfCoefs};

const DECAY: usize = 1;
const SIZE: usize = 2;
const BLOOM: usize = 3;
const PING: usize = 4;
const BELL: usize = 5;
const TONE: usize = 6;
const WASH: usize = 7;
const TRASH: usize = 8;
const STICK: usize = 9;
const CHARACTER: usize = 10;

const PING_MODES: usize = 6;
const FLUTTER: usize = 4;
/// Partials of the cup, relative to its strongest, with their levels: a close pair that beats,
/// a cluster up to an octave and a half above, one far below (measured on a ride's bell).
const BELL_MODES: [(f64, f32); 7] =
    [(1.0, 1.0), (1.004, 0.6), (1.22, 0.35), (1.35, 0.3), (1.51, 0.32), (1.57, 0.32), (0.153, 0.25)];

pub(crate) const SPECS: [Spec; 11] = [
    Spec {
        key: "tune",
        name: "Tune",
        min: -12.0,
        max: 12.0,
        default: 0.0,
        shape: Shape::Linear { decimals: 1, unit: "st" },
        hint: "Pitch of the whole cymbal.",
    },
    Spec {
        key: "decay",
        name: "Decay",
        min: 0.3,
        max: 8.0,
        default: 3.0,
        shape: Shape::Log { decimals: 1, unit: "s" },
        hint: "How long the cymbal rings.",
    },
    Spec {
        key: "size",
        name: "Size",
        min: 0.0,
        max: 1.0,
        default: 0.5,
        shape: Shape::Percent,
        hint: "A 14-inch splash to a 22-inch ride: bigger is lower, slower to bloom and longer.",
    },
    Spec {
        key: "bloom",
        name: "Bloom",
        min: 0.0,
        max: 1.0,
        default: 0.7,
        shape: Shape::Percent,
        hint: "How much the sound swells into a bright wash just after the hit, as a crash does.",
    },
    Spec {
        key: "ping",
        name: "Ping",
        min: 0.0,
        max: 1.0,
        default: 0.15,
        shape: Shape::Percent,
        hint: "The clear, defined note of the stick on the bow, as on a ride.",
    },
    Spec {
        key: "bell",
        name: "Bell",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        shape: Shape::Percent,
        hint: "From the bow to the cup: a few loud, long, bell-like partials.",
    },
    Spec {
        key: "tone",
        name: "Tone",
        min: 0.0,
        max: 1.0,
        default: 0.5,
        shape: Shape::Percent,
        hint: "Dark and heavy to bright and thin.",
    },
    Spec {
        key: "wash",
        name: "Wash",
        min: 0.0,
        max: 1.0,
        default: 0.6,
        shape: Shape::Percent,
        hint: "Level of the noisy wash between the overtones.",
    },
    Spec {
        key: "trash",
        name: "Trash",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        shape: Shape::Percent,
        hint: "The rough, buzzy flutter of a china cymbal.",
    },
    Spec {
        key: "stick",
        name: "Stick",
        min: 0.0,
        max: 1.0,
        default: 0.5,
        shape: Shape::Percent,
        hint: "Soft mallet to hard stick tip: how bright the strike is and how much it clicks.",
    },
    Spec {
        key: "character",
        name: "Character",
        min: 1.0,
        max: 16.0,
        default: 1.0,
        shape: Shape::Steps,
        hint: "Which cymbal: each number is a different set of overtones.",
    },
];

pub(crate) struct Cymbal {
    pulse: Pulse,
    tip: Pulse,
    hit: Burst,
    hit_filter: Svf,
    hit_coefs: SvfCoefs,
    burst_gain: f32,
    feed: Burst,
    feed_peak: f32,
    wash: Burst,
    wash_low: Svf,
    wash_high: Svf,
    wash_high_coefs: SvfCoefs,
    wash_dark: f64,
    wash_bright: f64,
    wash_coefs: SvfCoefs,
    click: Burst,
    click_filter: Svf,
    click_coefs: SvfCoefs,
    trash: f32,
    /// The low wobble of a china's bow, which modulates everything it rings with.
    flutter: [Resonator; FLUTTER],
    noise_gain: f32,
    sample_rate: f64,
}

impl Cymbal {
    pub fn start(core: &mut Core, v: &[f32; SOUND_PARAMS], s: &Strike) -> Self {
        let sr = core.sample_rate;
        let vel = s.velocity;
        let size = v[SIZE];
        let tone = v[TONE];
        let bell = v[BELL];
        let ping = v[PING];
        let stick = v[STICK];
        let bloom = v[BLOOM];
        let pitch = s.pitch;
        let decay = f64::from(v[DECAY]);

        let extras = if ping > 0.0 { PING_MODES } else { 0 } + if bell > 0.0 { BELL_MODES.len() } else { 0 };
        let field = Field {
            count: MAX_MODES - extras,
            low: f64::from(lerp_log(420.0, 140.0, size)) * pitch,
            high: (18_000.0 * pitch).min(TOP_HZ - 500.0),
            density: 0.6,
            t60: decay,
            t60_hz: 1000.0,
            t60_slope: 0.3,
            t60_max: decay * 1.5,
        };
        let strike_peak = f64::from(lerp_log(500.0, 2000.0, stick)) * pitch;
        // Softer hits and softer sticks are duller: the levels fall faster above the peak.
        let strike_fall =
            f64::from(lerp(7.0, 3.0, tone) + 5.0 * (1.0 - vel) + 3.0 * (1.0 - stick) - 1.5 * s.var(Var::Brightness));
        let feed_peak = f64::from(lerp_log(3000.0, 7000.0, tone)) * pitch;
        let bow = 1.0 - 0.75 * bell;
        let mut rng = Rng::new(0xc1a + 7919 * v[CHARACTER] as u32);
        for p in partials(&field, &mut rng) {
            let boost = sparse_boost(p.hz, strike_peak, field.density);
            let strike = band_level(p.hz, strike_peak, 3.0, strike_fall) * boost * 0.012 * bow;
            let feed = band_level(p.hz, feed_peak, 8.0, 10.0) * 0.07;
            add(&mut core.modes, &p, strike, feed, sr);
        }
        if ping > 0.0 {
            for _ in 0..PING_MODES {
                let hz = f64::from(lerp_log(2800.0, 6500.0, rng.unit())) * pitch;
                core.modes.add(hz, (decay * 0.45).min(2.5), 0.06 * ping * (0.5 + rng.unit()), 0.0, sr);
            }
        }
        if bell > 0.0 {
            let base = f64::from(lerp_log(2800.0, 2200.0, size)) * pitch;
            for (k, (ratio, level)) in BELL_MODES.into_iter().enumerate() {
                let jitter = 1.0 + 0.02 * f64::from(rng.noise());
                let t60 = decay * (1.0 - 0.1 * k as f64);
                core.modes.add(base * ratio * jitter, t60, 0.14 * bell * level, 0.0, sr);
            }
        }

        // A few low, slowly dying sines, struck with the cymbal: the same china wobbles the same
        // way at any sample rate.
        let mut flutter = [Resonator::default(); FLUTTER];
        for f in &mut flutter {
            *f = Resonator::new(f64::from(lerp_log(70.0, 260.0, rng.unit())) * pitch, decay * 0.6, sr);
            f.re = 0.2 * (0.5 + rng.unit());
        }

        let hit_cut = f64::from(lerp_log(2500.0, 14_000.0, vel * (0.5 + 0.5 * stick)));
        let swell = f64::from(lerp(0.06, 0.2, size));
        let feed_level = bloom * vel.powf(1.3);
        let wash_level = v[WASH] * vel.powf(1.3) * 0.08 * (1.0 - 0.6 * bell);
        let click_level = stick * vel * vel * 0.12 * (1.0 + ping);
        Self {
            pulse: Pulse::new(0.3e-3, vel * (0.3 + bell), sr),
            // The tip: an impulse, whose flat spectrum gives the modes the levels laid out above
            // at any sample rate; the noise burst on top roughens it.
            tip: Pulse::new(0.0, vel.powf(1.2) * 1.2, sr),
            hit: Burst::new(vel.powf(1.2) * 0.12 * (1.0 - 0.8 * bell), 0.05e-3, f64::from(lerp(0.6e-3, 0.2e-3, stick)), sr),
            hit_filter: Svf::default(),
            hit_coefs: SvfCoefs::new((hit_cut * pitch).min(16_000.0), 0.7, sr),
            burst_gain: burst_scale(sr),
            feed: Burst::new(feed_level, swell, decay * 0.12, sr),
            feed_peak: feed_level.max(1e-9),
            wash: Burst::new(wash_level, swell * 0.5, decay * 0.1, sr),
            wash_low: Svf::default(),
            wash_high: Svf::default(),
            wash_high_coefs: SvfCoefs::new(900.0 * pitch, 0.6, sr),
            wash_dark: (f64::from(lerp_log(2500.0, 5000.0, tone)) * pitch).min(8000.0),
            // Kept clear of Nyquist at 44.1 kHz, where the filter would not be the same one.
            wash_bright: (f64::from(lerp_log(9000.0, 16_000.0, tone)) * pitch).min(16_000.0),
            wash_coefs: SvfCoefs::new(3000.0, 0.6, sr),
            click: Burst::new(click_level, 0.05e-3, 0.4e-3, sr),
            click_filter: Svf::default(),
            click_coefs: SvfCoefs::new(3500.0 * pitch, 0.7, sr),
            trash: v[TRASH] * 2.5,
            flutter,
            noise_gain: noise_scale(sr),
            sample_rate: sr,
        }
    }

    pub fn control(&mut self, core: &mut Core) -> f32 {
        // The wash opens up with the swell of the feed and darkens as it dies.
        let swell = (self.feed.level() / self.feed_peak).clamp(0.0, 1.0);
        let cutoff = self.wash_dark * (self.wash_bright / self.wash_dark).powf(f64::from(swell));
        self.wash_coefs = SvfCoefs::new(cutoff, 0.6, self.sample_rate);
        for f in [&mut self.hit_filter, &mut self.wash_low, &mut self.wash_high, &mut self.click_filter] {
            f.flush();
        }
        let pending = if self.pulse.done() && self.tip.done() { 0.0 } else { 1.0 };
        let level = core.modes.level() + self.feed.level() + self.wash.level() + self.click.level() + pending;
        level * (1.0 + self.trash)
    }

    pub fn run(&mut self, core: &mut Core, out: &mut [f32]) {
        let n = out.len();
        let mut strike = [0.0f32; BLOCK];
        let mut feed = [0.0f32; BLOCK];
        let mut direct = [0.0f32; BLOCK];
        let mut flutter = [0.0f32; BLOCK];
        let rng = &mut core.noise;
        let g = self.noise_gain;
        for i in 0..n {
            let hit = self.hit_filter.tick(&self.hit_coefs, rng.noise() * self.hit.next()).low;
            strike[i] = hit * self.burst_gain + self.pulse.next() + self.tip.next();
            feed[i] = rng.noise() * self.feed.next();
            let w = rng.noise() * g * self.wash.next();
            let wash = self.wash_low.tick(&self.wash_coefs, w).low;
            let wash = self.wash_high.tick(&self.wash_high_coefs, wash).high;
            let click = self.click_filter.tick(&self.click_coefs, rng.noise() * g * self.click.next()).high;
            direct[i] = wash + click;
            flutter[i] = if self.trash > 0.0 { self.flutter.iter_mut().map(|f| f.tick(0.0)).sum() } else { 0.0 };
        }
        core.modes.run(&strike[..n], &feed[..n], out);
        for i in 0..n {
            out[i] = (out[i] + direct[i]) * (1.0 + self.trash * flutter[i]);
        }
    }
}
