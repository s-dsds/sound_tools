//! Hi-hat: two 14-inch cymbals on a stand, closed, open or anything between, played with a stick
//! or with the foot alone.
//!
//! * The plates: 128 inharmonic modes from about 300 Hz to 18 kHz, laid out by Character (the
//!   same character is the same pair of cymbals, so closed, open and pedal sounds made from it
//!   belong together), most of their energy between 4 and 12 kHz, the higher ones dying faster;
//!   and the few lowest modes, one pair a few percent apart (one per plate) around 600 Hz, that
//!   stand out as the hat's clank.
//! * The stick: an impulse strikes the modes with the levels above, which fall off faster on
//!   soft hits, roughened by a little noise, plus the click of the tip (Stick). Edge moves from
//!   the tip on the bow to the shoulder on the edge: louder, lower, washier.
//! * Open: how far apart the plates are. Closed, they damp each other into a short "chick" (Decay);
//!   a little open, they rattle against each other, which keeps feeding the modes with crackling
//!   noise for as long as they ring (Sizzle); wide open, they ring on their own, 20 times longer.
//! * Chick: the plates clapping together: they strike each other, and the air between them
//!   makes a low-mid "chup"; on its own (Stick at zero), the pedal hat.

use crate::dsp::{burst_scale, lerp, lerp_log, noise_scale, Burst, Pulse, Rng, BLOCK, TOP_HZ};
use crate::plate::{add, band_level, partials, sparse_boost, Field};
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
        default: 0.3,
        shape: Shape::Percent,
        hint: "The plates clapping shut: a low-mid \"chup\", the whole sound of a pedal hat.",
    },
    Spec {
        key: "tone",
        name: "Tone",
        min: 0.0,
        max: 1.0,
        default: 0.5,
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
    hit: Burst,
    hit_filter: Svf,
    hit_coefs: SvfCoefs,
    burst_gain: f32,
    feed: Burst,
    /// Share of crackle (plates colliding) in the feed noise, chance of a collision per frame
    /// and its size.
    crackle: f32,
    crackle_chance: f32,
    crackle_amp: f32,
    wash: Burst,
    wash_filter: Svf,
    wash_coefs: SvfCoefs,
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
            let strike = band_level(p.hz, peak, rise, fall) * boost * 0.04;
            let feed = band_level(p.hz, peak * 1.2, 6.0, fall) * boost * 0.02;
            add(&mut core.modes, &p, strike, feed, sr);
        }

        // The plates' lowest modes stand out from the field: one per plate, a little apart, plus
        // one lower down. They give a hat its clank, more on the shoulder than on the tip.
        let body = f64::from(lerp_log(540.0, 760.0, rng.unit())) * pitch;
        let body_level = 0.07 * (0.5 + edge) * (1.0 + 0.3 * s.var(Var::Brightness));
        for (ratio, level, t60) in [(1.0, 1.0, 1.0), (1.035, 0.7, 0.9), (0.5, 0.6, 0.7), (1.62, 0.5, 0.7)] {
            core.modes.add(body * ratio, decay * t60 * 0.35, body_level * level, body_level * level * 0.3, sr);
        }

        // The stick strikes the plates, and so does the other plate as they close (Chick): both
        // are one impulse, as the closing plates clap within a fraction of a millisecond.
        let hit_level = vel.powf(1.2) * (1.0 + 0.6 * edge) * (0.25 + 0.75 * v[STICK]) / 0.7;
        let clap_level = vel.powf(1.2) * 0.4 * v[CHICK];
        let hit_cut = f64::from(lerp_log(4000.0, 20_000.0, vel)) * (1.0 + 0.2 * f64::from(s.var(Var::Contact)));
        let rattle = 4.0 * open * (1.0 - open);
        let sizzle = v[SIZZLE] * vel.powf(1.2) * (0.15 + 0.85 * open.sqrt());
        let crackle_chance = (700.0 / sr) as f32;
        let wash_level = v[SIZZLE] * vel.powf(1.3) * lerp(0.25, 0.15, open) * (1.0 + 0.5 * edge);
        let stick_level = v[STICK] * vel * vel * 0.25 * (1.0 - 0.5 * edge);
        let chick_level = v[CHICK] * vel.powf(1.2) * 0.6;
        let ring = decay.max(0.02);
        Self {
            // The tip: an impulse, whose flat spectrum gives the modes the levels laid out above
            // at any sample rate; the noise burst on top roughens it.
            tip: Pulse::new(0.0, (hit_level + clap_level) * 1.2, sr),
            hit: Burst::new(hit_level * 0.12, 0.05e-3, f64::from(lerp(0.25e-3, 0.6e-3, edge)), sr),
            hit_filter: Svf::default(),
            hit_coefs: SvfCoefs::new((hit_cut * pitch).min(16_000.0), 0.7, sr),
            burst_gain: burst_scale(sr),
            feed: Burst::new(sizzle, 4e-3, ring * 0.1, sr),
            crackle: (0.25 + 0.6 * rattle).min(1.0),
            crackle_chance,
            crackle_amp: 1.0 / (3.0 * crackle_chance).sqrt(),
            wash: Burst::new(wash_level, 0.3e-3, ring * 0.09, sr),
            wash_filter: Svf::default(),
            wash_coefs: SvfCoefs::new(f64::from(lerp_log(3000.0, 6000.0, tone)) * pitch, 0.6, sr),
            stick: Burst::new(stick_level, 0.05e-3, 0.35e-3, sr),
            stick_filter: Svf::default(),
            stick_coefs: SvfCoefs::new(4000.0 * pitch, 0.7, sr),
            chick: Burst::new(chick_level, 0.8e-3, 9e-3, sr),
            chick_filter: Svf::default(),
            chick_coefs: SvfCoefs::new(420.0 * pitch.sqrt(), 0.6, sr),
            noise_gain: noise_scale(sr),
        }
    }

    pub fn control(&mut self, core: &mut Core) -> f32 {
        for f in [&mut self.hit_filter, &mut self.wash_filter, &mut self.stick_filter, &mut self.chick_filter] {
            f.flush();
        }
        let modes = core.modes.level();
        let pending = if self.tip.done() { 0.0 } else { 1.0 };
        modes + pending + self.hit.level() + self.feed.level() + self.wash.level() + self.stick.level() + self.chick.level()
    }

    pub fn run(&mut self, core: &mut Core, out: &mut [f32]) {
        let n = out.len();
        let mut strike = [0.0f32; BLOCK];
        let mut feed = [0.0f32; BLOCK];
        let mut direct = [0.0f32; BLOCK];
        let rng = &mut core.noise;
        for i in 0..n {
            let chick = self.chick_filter.tick(&self.chick_coefs, rng.noise() * self.chick.next()).band_unity();
            let hit = self.hit_filter.tick(&self.hit_coefs, rng.noise() * self.hit.next()).low;
            strike[i] = hit * self.burst_gain + self.tip.next();
            let crackle = if rng.unit() < self.crackle_chance { self.crackle_amp * rng.noise().signum() } else { 0.0 };
            let white = rng.noise();
            feed[i] = (white + self.crackle * (crackle - white)) * self.feed.next();
            let g = self.noise_gain;
            let wash = self.wash_filter.tick(&self.wash_coefs, rng.noise() * g * self.wash.next()).high;
            let stick = self.stick_filter.tick(&self.stick_coefs, rng.noise() * g * self.stick.next()).high;
            direct[i] = wash + stick + chick * g;
        }
        core.modes.run(&strike[..n], &feed[..n], out);
        for (o, d) in out.iter_mut().zip(&direct[..n]) {
            *o += d;
        }
    }
}
