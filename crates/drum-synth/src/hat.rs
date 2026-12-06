//! Hi-hat: two 14-inch cymbals on a stand, closed, open or anything between, played with a stick
//! or with the foot alone.
//!
//! * The wash: most of what a hat sounds like is a continuum, the plates' modes being so many,
//!   so close and so damped that they merge into noise. It is band-filtered noise with its own
//!   envelope in each half-octave from 350 Hz to 16 kHz, most of it between 5 and 12 kHz.
//! * The plates: 128 inharmonic modes from about 300 Hz to 18 kHz ride on the wash for colour,
//!   laid out by Character (the same character is the same pair of cymbals, so closed, open and
//!   pedal sounds made from it belong together), each wobbling slowly as the plates trade
//!   energy; and the few lowest modes, one pair a few percent apart (one per plate) around
//!   600 Hz, that stand out as the hat's clank.
//! * The stick: an impulse strikes the modes and a short burst of the wash splashes off the
//!   plates, both falling off faster above their peak on soft hits, plus the click of the tip
//!   (Stick). Edge moves from the tip on the bow to the shoulder on the edge: louder, lower,
//!   washier.
//! * Open: how far apart the plates are. Closed, they damp each other into a short "chick" (Decay);
//!   a little open, they rattle against each other and the wash crackles (Sizzle); wide open,
//!   they ring on their own, 20 times longer, the highs as long as the rest.
//! * Chick: the plates clapping together: they strike each other, and the air between them
//!   makes a low "chup"; on its own (Stick at zero), the pedal hat, whose sound builds up over
//!   the few milliseconds the plates take to close.

use crate::dsp::{lerp, lerp_log, noise_scale, Burst, Pulse, Rng, BLOCK, TOP_HZ};
use crate::plate::{add, band_level, partials, sparse_boost, wash_centre, wash_level, Field, Wash, WashBand, WASH_BANDS};
use crate::voice::{Core, Strike, Var};
use crate::{Shape, Spec, SOUND_PARAMS};
use dsp_kit::filter::{Svf, SvfCoefs};

const DECAY: usize = 1;
const OPEN: usize = 2;
const STICK: usize = 3;
const CHICK: usize = 4;
const TONE: usize = 5;
const SIZZLE: usize = 6;
const EDGE: usize = 7;
const CHARACTER: usize = 8;

const MODES: usize = 128;
/// Strike level of the modes and level of the wash: the balance between the two sets how much
/// the hat is a noise continuum and how much a ringing chord.
const MODE_LEVEL: f32 = 0.035;
const WASH_LEVEL: f32 = 0.25;

/// The specs that are ring or decay times, for [`crate::Sound::with_decay_scaled`].
pub(crate) const DECAY_TIMES: &[usize] = &[DECAY];

pub(crate) const SPECS: [Spec; 9] = [
    Spec {
        key: "tune",
        name: "Tune",
        min: -12.0,
        max: 12.0,
        default: 0.0,
        shape: Shape::Linear { decimals: 1, unit: "st" },
        hint: "Pitch of the plates: lower is a bigger, darker pair, higher a smaller, brighter one.",
    },
    Spec {
        key: "decay",
        name: "Decay",
        min: 0.02,
        max: 0.4,
        default: 0.07,
        shape: Shape::Log { decimals: 2, unit: "s" },
        hint: "How long the plates ring when closed; opening them lets them ring up to 20 times longer.",
    },
    Spec {
        key: "open",
        name: "Open",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        shape: Shape::Percent,
        hint: "How far apart the plates are: closed, rattling half-open, or ringing wide open.",
    },
    Spec {
        key: "stick",
        name: "Stick",
        min: 0.0,
        max: 1.0,
        default: 0.6,
        shape: Shape::Percent,
        hint: "Level of the stick's tip on the plate; at zero the hat is played with the pedal.",
    },
    Spec {
        key: "chick",
        name: "Chick",
        min: 0.0,
        max: 1.0,
        default: 0.5,
        shape: Shape::Percent,
        hint: "The plates clapping shut: a low-mid \"chup\", the whole sound of a pedal hat.",
    },
    Spec {
        key: "tone",
        name: "Tone",
        min: 0.0,
        max: 1.0,
        default: 0.65,
        shape: Shape::Percent,
        hint: "Dark, heavy plates to bright, thin ones.",
    },
    Spec {
        key: "sizzle",
        name: "Sizzle",
        min: 0.0,
        max: 1.0,
        default: 0.5,
        shape: Shape::Percent,
        hint: "The noisy rattle of the plates against each other while they ring.",
    },
    Spec {
        key: "edge",
        name: "Edge",
        min: 0.0,
        max: 1.0,
        default: 0.25,
        shape: Shape::Percent,
        hint: "Where the stick lands: the tip on the bow is crisp, the shoulder on the edge washy.",
    },
    Spec {
        key: "character",
        name: "Character",
        min: 1.0,
        max: 16.0,
        default: 1.0,
        shape: Shape::Steps,
        hint: "Which pair of cymbals: each number is a different set of overtones.",
    },
];

pub(crate) struct Hat {
    tip: Pulse,
    /// Frames before the tip strikes: played with the foot, the plates take a moment to meet.
    tip_wait: u32,
    wash: Wash,
    feed: Burst,
    feed_noise: Rng,
    stick: Burst,
    stick_filter: Svf,
    stick_coefs: SvfCoefs,
    chick: Burst,
    chick_filter: Svf,
    chick_coefs: SvfCoefs,
    noise_gain: f32,
}

impl Hat {
    pub fn start(core: &mut Core, v: &[f32; SOUND_PARAMS], s: &Strike) -> Self {
        let sr = core.sample_rate;
        let vel = s.velocity;
        let open = v[OPEN];
        let tone = v[TONE];
        let edge = (v[EDGE] + 0.1 * s.var(Var::Position)).clamp(0.0, 1.0);
        // Apart, the plates stop damping each other: the same hat rings far longer open.
        let decay = f64::from(v[DECAY]) * 20f64.powf(f64::from(open));
        let pitch = s.pitch;

        let field = Field {
            count: MODES,
            low: 300.0 * pitch,
            high: (18_000.0 * pitch).min(TOP_HZ - 500.0),
            density: 0.85,
            t60: decay,
            t60_hz: 3000.0,
            t60_slope: 0.2,
            t60_max: decay * 2.0,
        };
        let peak = f64::from(lerp_log(5000.0, 10_000.0, tone) * (1.0 - 0.3 * edge)) * pitch;
        let rise = f64::from(lerp(5.0, 3.0, edge));
        // Softer hits are duller: the levels fall faster above the peak.
        let fall = f64::from(lerp(6.0, 1.0, tone) + 6.0 * (1.0 - vel) - 1.5 * s.var(Var::Brightness));
        let mut rng = Rng::new(0x4a7 + 7919 * v[CHARACTER] as u32);
        for p in partials(&field, &mut rng) {
            let boost = sparse_boost(p.hz, peak, field.density);
            let strike = band_level(p.hz, peak, rise, fall) * boost * MODE_LEVEL;
            let feed = band_level(p.hz, peak * 1.2, 6.0, fall) * boost * MODE_LEVEL * 0.5;
            add(&mut core.modes, &p, strike, feed, sr);
        }

        // The plates' lowest modes stand out from the field: one per plate, a little apart, plus
        // one lower down. They give a hat its clank, more on the shoulder than on the tip.
        let body = f64::from(lerp_log(540.0, 760.0, rng.unit())) * pitch;
        let body_level = 0.05 * (0.5 + edge) * (1.0 + 0.3 * s.var(Var::Brightness));
        for (ratio, level, t60) in [(1.0, 1.0, 1.0), (1.035, 0.7, 0.9), (0.5, 0.6, 0.7), (1.62, 0.5, 0.7)] {
            core.modes.add(body * ratio, decay * t60 * 0.35, body_level * level, body_level * level * 0.3, sr);
        }
        core.modes.set_flutter(0.35, 0.002, 0.7, 7.0, &mut rng, sr);

        // The stick strikes the plates, and so does the other plate as they close (Chick): both
        // are one impulse for the modes, as the closing plates clap within a millisecond.
        let stick_part = (1.0 + 0.6 * edge) * (0.25 + 0.75 * v[STICK]) / 0.7;
        let hit_level = vel.powf(1.2) * stick_part;
        let clap_level = vel.powf(1.2) * 0.4 * v[CHICK];
        // Played with the foot alone, the plates' sound builds up as they close.
        let closing = v[CHICK] * (1.0 - v[STICK]);
        let rattle = 4.0 * open * (1.0 - open);

        let mut wash = Wash::new(sr, s.rng.clone().next() ^ 0x6a09_e667);
        let level = vel.powf(1.3) * WASH_LEVEL;
        let splash = lerp(0.6, 1.0, edge) * stick_part.min(1.5);
        let hold = 1.0 + 0.8 * v[SIZZLE] * rattle;
        for k in 0..WASH_BANDS {
            let hz = wash_centre(k);
            let shape = wash_level(hz, peak, rise, fall);
            // Open, the highs ring as long as the rest; closed, the plates damp everything alike.
            let ring_t60 = decay * (hz / 4000.0).powf(0.3 * f64::from(open));
            let ring = level * shape * hold;
            wash.set(
                k,
                &WashBand {
                    hit: level * shape * splash * 1.5 * (1.0 - closing),
                    hit_t60: f64::from(lerp(0.025, 0.05, edge)).min(ring_t60),
                    ring: ring * (1.0 - closing),
                    ring_t60,
                    bloom: ring * closing * 2.5,
                    bloom_t60: ring_t60,
                    swell: 0.018 * f64::from(closing),
                },
            );
        }
        wash.set_crackle(v[SIZZLE] * (0.15 + 0.7 * rattle));
        wash.delay(0.012 * f64::from(closing));

        let sizzle = v[SIZZLE] * vel.powf(1.2) * (0.15 + 0.85 * open.sqrt());
        let stick_level = v[STICK] * vel * vel * 0.25 * (1.0 - 0.5 * edge);
        let chick_level = v[CHICK] * vel.powf(1.2) * lerp(0.6, 1.5, closing);
        Self {
            // The tip: an impulse, whose flat spectrum gives the modes the levels laid out above
            // at any sample rate.
            tip: Pulse::new(0.0, (hit_level + clap_level) * 1.2, sr),
            tip_wait: (0.02 * f64::from(closing) * sr) as u32,
            wash,
            feed: Burst::new(sizzle, 4e-3, decay.max(0.02) * 0.1, sr),
            feed_noise: Rng::new(s.rng.clone().next() ^ 0xbb67_ae85),
            stick: Burst::new(stick_level, 0.05e-3, 0.35e-3, sr),
            stick_filter: Svf::default(),
            stick_coefs: SvfCoefs::new(4000.0 * pitch, 0.7, sr),
            // The air pushed out from between the plates, and on the pedal the thump of the
            // stand as they meet.
            chick: Burst::new(chick_level, lerp(0.8e-3, 18e-3, closing).into(), lerp(9e-3, 30e-3, closing).into(), sr),
            chick_filter: Svf::default(),
            chick_coefs: SvfCoefs::new(f64::from(lerp_log(420.0, 200.0, closing)) * pitch.sqrt(), 0.5, sr),
            noise_gain: noise_scale(sr),
        }
    }

    pub fn control(&mut self, core: &mut Core) -> f32 {
        for f in [&mut self.stick_filter, &mut self.chick_filter] {
            f.flush();
        }
        core.modes.flutter();
        let modes = core.modes.level();
        let pending = if self.tip.done() { 0.0 } else { 1.0 };
        modes + pending + self.wash.control() + self.feed.level() + self.stick.level() + self.chick.level()
    }

    pub fn run(&mut self, core: &mut Core, out: &mut [f32]) {
        let n = out.len();
        let mut strike = [0.0f32; BLOCK];
        let mut feed = [0.0f32; BLOCK];
        let mut direct = [0.0f32; BLOCK];
        let rng = &mut core.noise;
        let g = self.noise_gain;
        for i in 0..n {
            strike[i] = if self.tip_wait > 0 {
                self.tip_wait -= 1;
                0.0
            } else {
                self.tip.next()
            };
            feed[i] = self.feed_noise.noise() * self.feed.next();
            let chick = self.chick_filter.tick(&self.chick_coefs, rng.noise() * self.chick.next()).band_unity();
            let stick = self.stick_filter.tick(&self.stick_coefs, rng.noise() * g * self.stick.next()).high;
            direct[i] = stick + chick * g;
        }
        core.modes.run(&strike[..n], &feed[..n], out);
        self.wash.run(&mut direct[..n]);
        for (o, d) in out.iter_mut().zip(&direct[..n]) {
            *o += d;
        }
    }
}
