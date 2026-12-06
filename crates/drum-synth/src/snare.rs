//! Snare: a 14-inch drum with a stick on the batter head and wires across the snare head.
//!
//! * The head: membrane modes struck off-centre (Tone moves the stick out towards the rim, which
//!   brings in the (1, 1) mode a fifth or so above the note and the ring above it), plus the
//!   mode where both heads move against each other. Higher modes die faster unless Ring is up.
//! * The wires: noise from 1 to 12 kHz whose level follows the swing of the head, so they buzz
//!   as long as the drum moves and a little longer (Snare decay). The wires slap the head once
//!   per cycle of its note, so the noise is chopped at the drum's pitch: that bounce is what
//!   makes wires sound like wires and not like hiss. Soft hits move the wires almost as much as
//!   hard ones, so ghost notes are mostly wires.
//! * The stick: a crack of a millisecond or two, much louder on hard hits. Rim adds the metal
//!   ring and harder attack of a rimshot; Brush spreads the hit into a spray of bristles.

use crate::dsp::{lerp, lerp_log, noise_scale, soft, tau_factor, Burst, OnePoleLow, Pulse, Resonator, Rng, BLOCK};
use crate::skin::{add_head, Head};
use crate::voice::{Core, Strike, Var};
use crate::{Shape, Spec, SOUND_PARAMS};
use dsp_kit::filter::{Svf, SvfCoefs};

const DECAY: usize = 1;
const TONE: usize = 2;
const SNARES: usize = 3;
const SNARE_DECAY: usize = 4;
const SNARE_TONE: usize = 5;
const CRACK: usize = 6;
const RING: usize = 7;
const BEND: usize = 8;
const RIM: usize = 9;
const BRUSH: usize = 10;
const DRIVE: usize = 11;

/// Fundamental at Tune 0.
const BASE_HZ: f64 = 240.0;
/// Metal hoop modes struck in a rimshot (Hz at Tune 0, T60 s, level).
const RIM_MODES: [(f64, f64, f32); 6] =
    [(870.0, 0.22, 1.0), (1430.0, 0.18, 0.8), (2120.0, 0.15, 0.7), (2890.0, 0.12, 0.55), (3950.0, 0.1, 0.4), (5100.0, 0.08, 0.3)];

/// The specs that are ring or decay times, for [`crate::Sound::with_decay_scaled`].
pub(crate) const DECAY_TIMES: &[usize] = &[DECAY, SNARE_DECAY];

pub(crate) const SPECS: [Spec; 12] = [
    Spec {
        key: "tune",
        name: "Tune",
        min: -12.0,
        max: 12.0,
        default: 0.0,
        shape: Shape::Linear { decimals: 1, unit: "st" },
        hint: "Pitch of the head; 0 is 240 Hz, a 14-inch snare tuned medium-high for a crisp backbeat.",
    },
    Spec {
        key: "decay",
        name: "Decay",
        min: 0.05,
        max: 1.5,
        default: 0.35,
        shape: Shape::Log { decimals: 2, unit: "s" },
        hint: "How long the head's note rings: taped and dead to open and singing.",
    },
    Spec {
        key: "tone",
        name: "Tone",
        min: 0.0,
        max: 1.0,
        default: 0.5,
        shape: Shape::Percent,
        hint: "Where the stick lands: the centre is fat and round, towards the rim rings more.",
    },
    Spec {
        key: "snares",
        name: "Snares",
        min: 0.0,
        max: 1.0,
        default: 0.55,
        shape: Shape::Percent,
        hint: "Level of the snare wires' buzz; at zero the snares are off.",
    },
    Spec {
        key: "snare_decay",
        name: "Snare decay",
        min: 0.05,
        max: 1.0,
        default: 0.5,
        shape: Shape::Log { decimals: 2, unit: "s" },
        hint: "How long the wires keep buzzing: tight snares are short, loose ones rattle on.",
    },
    Spec {
        key: "snare_tone",
        name: "Snare tone",
        min: 0.0,
        max: 1.0,
        default: 0.4,
        shape: Shape::Percent,
        hint: "Colour of the wires, from a dark rattle to a bright, crisp sizzle.",
    },
    Spec {
        key: "crack",
        name: "Crack",
        min: 0.0,
        max: 1.0,
        default: 0.35,
        shape: Shape::Percent,
        hint: "Level of the stick's crack on the head, mostly heard on hard hits.",
    },
    Spec {
        key: "ring",
        name: "Ring",
        min: 0.0,
        max: 1.0,
        default: 0.45,
        shape: Shape::Percent,
        hint: "How long the overtones ring compared with the note: damped to lively.",
    },
    Spec {
        key: "bend",
        name: "Bend",
        min: 0.0,
        max: 0.3,
        default: 0.05,
        shape: Shape::Percent,
        hint: "How far the pitch starts above the note on a hard hit.",
    },
    Spec {
        key: "rim",
        name: "Rim",
        min: 0.0,
        max: 1.0,
        default: 0.7,
        shape: Shape::Percent,
        hint: "Rimshot: the stick catches the metal hoop too, for a ringing, cutting crack.",
    },
    Spec {
        key: "brush",
        name: "Brush",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        shape: Shape::Percent,
        hint: "Stick to brush: the hit spreads into a soft spray of wire bristles.",
    },
    Spec {
        key: "drive",
        name: "Drive",
        min: 0.0,
        max: 1.0,
        default: 0.5,
        shape: Shape::Percent,
        hint: "Saturation, like a hot preamp: fatter and more compressed.",
    },
];

/// Bristles of a brush landing one after the other over a few milliseconds: random impulses
/// whose sum has the area asked for. The impulses land at random times drawn in seconds, so the
/// same spray comes out at any sample rate.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Spray {
    frame: u32,
    left: u32,
    /// Frame of the next impulse, and the mean gap between impulses in frames.
    next_at: f32,
    gap: f32,
    amp: f32,
    fall: f32,
}

impl Spray {
    pub fn new(area: f32, seconds: f64, per_second: f64, sample_rate: f64) -> Self {
        let frames = (seconds * sample_rate).max(1.0);
        // The impulses fade by 3 nepers over the spray; their expected sum is the area.
        let expected = per_second * seconds * (1.0 - (-3.0f64).exp()) / 3.0;
        Self {
            frame: 0,
            left: frames as u32,
            next_at: 0.0,
            gap: (sample_rate / per_second.max(1.0)) as f32,
            amp: (f64::from(area) / expected.max(1e-6)) as f32,
            fall: (-3.0 / frames).exp() as f32,
        }
    }

    #[inline]
    pub fn next(&mut self, rng: &mut Rng) -> f32 {
        if self.left == 0 {
            return 0.0;
        }
        self.left -= 1;
        let mut v = 0.0;
        while self.next_at <= self.frame as f32 {
            v += self.amp * 2.0 * rng.unit();
            self.next_at += -(rng.unit().max(1e-6)).ln() * self.gap;
        }
        self.frame += 1;
        self.amp *= self.fall;
        v
    }

    pub fn done(&self) -> bool {
        self.left == 0
    }
}

pub(crate) struct Snare {
    pulse: Pulse,
    rim_pulse: Pulse,
    spray: Spray,
    /// The spray's own noise, so the draws do not depend on how frames are split into blocks.
    spray_rng: Rng,
    /// The bristles land harder and sharper on harder hits.
    spray_low: OnePoleLow,
    stick: f32,
    brush: f32,
    bend: f32,
    bend_fall: f32,
    /// Follows the fundamental, to drive the wires.
    driver: Resonator,
    driver_peak: f32,
    wires: f32,
    wire_env: f32,
    wire_fall: f32,
    rough: f32,
    wire_high: Svf,
    wire_high_coefs: SvfCoefs,
    wire_band: Svf,
    wire_band_coefs: SvfCoefs,
    wire_low: Svf,
    wire_low_coefs: SvfCoefs,
    /// The wires take a few milliseconds to get going: thrown off the head, they come back.
    wire_rise: f32,
    wire_rise_fall: f32,
    crack: Burst,
    crack_filter: Svf,
    crack_coefs: SvfCoefs,
    swish: Burst,
    swish_filter: Svf,
    swish_coefs: SvfCoefs,
    noise_gain: f32,
    drive: f32,
    makeup: f32,
}

impl Snare {
    pub fn start(core: &mut Core, v: &[f32; SOUND_PARAMS], s: &Strike) -> Self {
        let sr = core.sample_rate;
        let vel = s.velocity;
        let tone = v[TONE];
        let brush = v[BRUSH];
        let rim = v[RIM];
        let f0 = BASE_HZ * s.pitch;
        let t60 = f64::from(v[DECAY]);

        let contact = lerp_log(1.6e-3, 0.55e-3, vel) * (1.0 + 0.15 * s.var(Var::Contact));
        let amp = vel.powf(1.5);
        let head = Head {
            f0,
            strike: f64::from((lerp(0.05, 0.7, tone) + 0.06 * s.var(Var::Position)).clamp(0.0, 0.9)),
            loading: 0.4,
            t60,
            damping: f64::from(lerp(1.6, 0.5, v[RING])),
            tilt: f64::from(lerp(-3.0, 1.5, v[RING]) + 2.0 * s.var(Var::Brightness)),
            upper: 1.0,
            level: 0.2,
            count: 20,
            twin_detune: 0.0,
            twin_level: 0.0,
            dense: 12,
            dense_top: 14.0,
            dense_level: lerp(0.3, 0.8, v[RING]),
            dense_t60: t60 * f64::from(lerp(0.3, 0.7, v[RING])),
            seed: 0x5a7e,
        };
        add_head(&mut core.modes, &head, sr);
        // Both heads moving against each other, through the air in the shell.
        core.modes.add(f0 * 1.74, t60 * 0.5, -0.12, 0.0, sr);
        let rim_level = 0.055 * rim;
        let rim_pitch = s.pitch.powf(0.3);
        for (hz, t, level) in RIM_MODES {
            core.modes.add(hz * rim_pitch, t, rim_level * level, 0.0, sr);
        }

        let wire_hz = f64::from(lerp_log(2400.0, 6500.0, v[SNARE_TONE]));
        let wire_low_hz = f64::from(lerp_log(6000.0, 13000.0, v[SNARE_TONE]));
        let crack_level = v[CRACK] * vel.powf(2.2) * 0.35 * (1.0 + rim) * (1.0 - brush);
        Self {
            pulse: Pulse::with_edge(f64::from(contact), amp, 0.05 + 0.2 * vel, sr),
            rim_pulse: Pulse::new(0.15e-3, amp * rim * 0.5, sr),
            spray: Spray::new(amp, 0.012, 3000.0, sr),
            spray_rng: s.rng,
            spray_low: OnePoleLow::new(f64::from(lerp_log(1200.0, 8000.0, vel)), sr),
            stick: 1.0 - brush,
            brush,
            bend: v[BEND] * vel * vel * (1.0 + 0.15 * s.var(Var::Bend)),
            bend_fall: tau_factor(0.012, sr).powi(BLOCK as i32),
            driver: Resonator::new(f0, t60, sr),
            driver_peak: 1e-9,
            wires: v[SNARES] * vel.powf(1.3) * 0.85,
            wire_env: 1.0,
            wire_fall: crate::dsp::decay_factor(f64::from(v[SNARE_DECAY]), sr),
            rough: 0.45,
            wire_high: Svf::default(),
            wire_high_coefs: SvfCoefs::new(900.0, 0.6, sr),
            wire_band: Svf::default(),
            wire_band_coefs: SvfCoefs::new(wire_hz, 0.9, sr),
            wire_low: Svf::default(),
            wire_low_coefs: SvfCoefs::new(wire_low_hz, 0.6, sr),
            wire_rise: 1.0,
            wire_rise_fall: crate::dsp::tau_factor(0.006, sr),
            crack: Burst::new(crack_level, 0.1e-3, 1.0e-3, sr),
            crack_filter: Svf::default(),
            crack_coefs: SvfCoefs::new(700.0, 0.6, sr),
            swish: Burst::new(brush * vel.powf(1.3) * 0.12, 3e-3, 0.02, sr),
            swish_filter: Svf::default(),
            swish_coefs: SvfCoefs::new(f64::from(lerp_log(2500.0, 6000.0, vel)), 0.5, sr),
            noise_gain: noise_scale(sr),
            drive: 1.0 + 3.0 * v[DRIVE],
            makeup: 1.0 / (1.0 + 3.0 * v[DRIVE]).powf(0.6),
        }
    }

    pub fn control(&mut self, core: &mut Core) -> f32 {
        let half = self.bend_fall.sqrt();
        let ratio = 1.0 + self.bend * half;
        core.modes.bend(ratio);
        self.driver.bend(ratio);
        self.bend *= self.bend_fall;
        for f in [&mut self.wire_high, &mut self.wire_band, &mut self.wire_low, &mut self.crack_filter, &mut self.swish_filter] {
            f.flush();
        }
        self.spray_low.flush();
        let pending = if self.pulse.done() && (self.brush == 0.0 || self.spray.done()) { 0.0 } else { 1.0 };
        let wires = self.wires * self.wire_env * 4.0;
        (core.modes.level() + wires + self.crack.level() + self.swish.level() + pending) * self.drive * self.makeup
    }

    pub fn run(&mut self, core: &mut Core, out: &mut [f32]) {
        let n = out.len();
        let mut strike = [0.0f32; BLOCK];
        for x in &mut strike[..n] {
            let stick = self.pulse.next() * self.stick + self.rim_pulse.next();
            let brush = if self.brush > 0.0 { self.spray_low.tick(self.spray.next(&mut self.spray_rng)) * self.brush } else { 0.0 };
            *x = stick + brush;
        }
        core.modes.run(&strike[..n], &[0.0; BLOCK][..n], out);
        for (o, &x) in out.iter_mut().zip(&strike[..n]) {
            // How far the head swings now compared with its hardest swing, and where in its
            // cycle it is.
            let swing = self.driver.tick(x);
            let m = self.driver.magnitude();
            self.driver_peak = self.driver_peak.max(m);
            let rel = m / self.driver_peak;
            let follow = rel * 1.02 / (rel + 0.02);
            let phase = (swing / m.max(1e-9)).max(0.0);
            let bounce = 1.0 - self.rough + self.rough * 4.0 * phase * phase;
            self.wire_env *= self.wire_fall;
            self.wire_rise *= self.wire_rise_fall;
            let level = self.wires * self.wire_env * (1.0 - 0.8 * self.wire_rise) * follow * bounce;

            let w = core.noise.noise() * self.noise_gain;
            let high = self.wire_high.tick(&self.wire_high_coefs, w * level).high;
            let band = self.wire_band.tick(&self.wire_band_coefs, high).band_unity();
            let wires = self.wire_low.tick(&self.wire_low_coefs, 0.6 * high + band).low;

            let w = core.noise.noise() * self.noise_gain;
            let crack = self.crack_filter.tick(&self.crack_coefs, w * self.crack.next()).high;
            let w = core.noise.noise() * self.noise_gain;
            let swish = self.swish_filter.tick(&self.swish_coefs, w * self.swish.next()).band_unity();
            *o = soft((*o + wires + crack + swish) * self.drive) * self.makeup;
        }
    }
}
