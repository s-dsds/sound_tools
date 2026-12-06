//! Cymbal: crash, ride, splash, china, from a 14-inch splash to a 22-inch ride.
//!
//! * The wash: most of a cymbal's sound is a continuum, its modes being so many, so close and so
//!   damped that they merge into noise. It is band-filtered noise with its own envelope in each
//!   half-octave from 350 Hz to 16 kHz: the splash of the stick, a long ring whose highs die
//!   first, and the bloom (Wash sets how much of the sound it is).
//! * The bow: up to 160 inharmonic modes from a couple of hundred hertz to 18 kHz ride on the
//!   wash for colour, laid out by Character and Size, the higher ones dying faster, each
//!   wobbling slowly as the bow trades energy between them.
//! * The strike: an impulse excites mostly the lower and middle modes, their levels falling off
//!   faster on soft hits and with a soft stick, and splashes the wash. Stick sets how hard the
//!   tip is, and the click it makes.
//! * Bloom: a cymbal does not keep the spectrum it was struck with. Its bending waves pass energy
//!   upwards, so over the first tenth of a second or more the sound swells into a bright wash
//!   around 3 to 7 kHz, then darkens as it dies: a swelling part of the wash, and a noise feed
//!   that swells and fades driving the upper modes.
//! * Ping and Bell: a ride's few strong partials where the stick lands, and the handful of loud,
//!   long, bell-like partials of a hit on the cup.
//! * Trash: the rough, buzzy flutter of a china, from the bow rattling at low frequencies.

use crate::dsp::{lerp, lerp_log, noise_scale, Burst, Pulse, Resonator, Rng, BLOCK, MAX_MODES, TOP_HZ};
use crate::plate::{add, band_level, partials, sparse_boost, wash_centre, wash_level, Field, Wash, WashBand, WASH_BANDS};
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
/// Level of the modes and of the wash: the balance between the two sets how much the cymbal is
/// a noise continuum and how much a ringing chord.
const MODE_LEVEL: f32 = 1.0;
const WASH_LEVEL: f32 = 0.3;
const FLUTTER: usize = 4;
/// Partials of the cup, relative to its strongest, with their levels: a close pair that beats,
/// a cluster up to an octave and a half above, one far below (measured on a ride's bell).
const BELL_MODES: [(f64, f32); 7] =
    [(1.0, 1.0), (1.004, 0.6), (1.22, 0.35), (1.35, 0.3), (1.51, 0.32), (1.57, 0.32), (0.153, 0.25)];

/// The specs that are ring or decay times, for [`crate::Sound::with_decay_scaled`].
pub(crate) const DECAY_TIMES: &[usize] = &[DECAY];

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
        default: 0.9,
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
        default: 0.3,
        shape: Shape::Percent,
        hint: "Dark and heavy to bright and thin.",
    },
    Spec {
        key: "wash",
        name: "Wash",
        min: 0.0,
        max: 1.0,
        default: 0.5,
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
        default: 0.3,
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
    feed: Burst,
    feed_peak: f32,
    wash: Wash,
    click: Burst,
    click_filter: Svf,
    click_coefs: SvfCoefs,
    trash: f32,
    /// The low wobble of a china's bow, which modulates everything it rings with.
    flutter: [Resonator; FLUTTER],
    noise_gain: f32,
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
            t60_slope: 0.5,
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
            let strike = band_level(p.hz, strike_peak, 3.0, strike_fall) * boost * 0.012 * bow * MODE_LEVEL;
            let feed = band_level(p.hz, feed_peak, 8.0, 10.0) * 0.07 * MODE_LEVEL;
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
        core.modes.set_flutter(0.3, 0.0015, 0.3, 4.0, &mut rng, sr);

        // A few low, slowly dying sines, struck with the cymbal: the same china wobbles the same
        // way at any sample rate.
        let mut flutter = [Resonator::default(); FLUTTER];
        for f in &mut flutter {
            *f = Resonator::new(f64::from(lerp_log(70.0, 260.0, rng.unit())) * pitch, decay * 0.6, sr);
            f.re = 0.2 * (0.5 + rng.unit());
        }

        let swell = f64::from(lerp(0.06, 0.2, size));
        let mut wash = Wash::new(sr, s.rng.clone().next() ^ 0x3c6e_f372);
        let level = v[WASH] * vel.powf(1.3) * WASH_LEVEL * bow;
        let wash_peak = f64::from(lerp_log(2500.0, 6000.0, tone)) * pitch;
        let wash_fall = f64::from(lerp(14.0, 6.0, tone));
        for k in 0..WASH_BANDS {
            let hz = wash_centre(k);
            // The highs die first, as in the bow's modes.
            let ring_t60 = (decay * (hz / 2000.0).powf(-0.6)).min(decay);
            wash.set(
                k,
                &WashBand {
                    // The stick's splash has the strike's colour: the brightness comes later.
                    hit: level * wash_level(hz, strike_peak * 1.5, 3.0, strike_fall) * 0.3,
                    hit_t60: f64::from(lerp(0.15, 0.4, size)).min(ring_t60),
                    ring: level * wash_level(hz, wash_peak, 6.0, wash_fall) * 0.8,
                    ring_t60,
                    bloom: level * bloom * wash_level(hz, feed_peak, 8.0, 10.0) * 2.0,
                    bloom_t60: ring_t60 * 0.4,
                    swell: swell * 1.5,
                },
            );
        }

        let feed_level = bloom * vel.powf(1.3);
        let click_level = stick * vel * vel * 0.12 * (1.0 + ping);
        Self {
            pulse: Pulse::new(0.3e-3, vel * (0.3 + bell), sr),
            // The tip: an impulse, whose flat spectrum gives the modes the levels laid out above
            // at any sample rate; the splash of the wash roughens it.
            tip: Pulse::new(0.0, vel.powf(1.2) * 1.2, sr),
            // Squared below (so the swell starts slowly, as the wash's does): twice the time.
            feed: Burst::new(feed_level, swell * 1.5, decay * 0.24, sr),
            feed_peak: feed_level.max(1e-9),
            wash,
            click: Burst::new(click_level, 0.05e-3, 0.4e-3, sr),
            click_filter: Svf::default(),
            click_coefs: SvfCoefs::new(3500.0 * pitch, 0.7, sr),
            trash: v[TRASH] * 2.5,
            flutter,
            noise_gain: noise_scale(sr),
        }
    }

    pub fn control(&mut self, core: &mut Core) -> f32 {
        self.click_filter.flush();
        core.modes.flutter();
        let pending = if self.pulse.done() && self.tip.done() { 0.0 } else { 1.0 };
        let level = core.modes.level() + self.feed.level() + self.wash.control() + self.click.level() + pending;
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
            strike[i] = self.pulse.next() + self.tip.next();
            let f = self.feed.next();
            feed[i] = rng.noise() * f * f / self.feed_peak;
            direct[i] = self.click_filter.tick(&self.click_coefs, rng.noise() * g * self.click.next()).high;
            flutter[i] = if self.trash > 0.0 { self.flutter.iter_mut().map(|f| f.tick(0.0)).sum() } else { 0.0 };
        }
        self.wash.run(&mut direct[..n]);
        core.modes.run(&strike[..n], &feed[..n], out);
        for i in 0..n {
            out[i] = (out[i] + direct[i]) * (1.0 + self.trash * flutter[i]);
        }
    }
}
