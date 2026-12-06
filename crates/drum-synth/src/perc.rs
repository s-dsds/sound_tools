//! Perc: small tuned percussion, each a handful of modes struck by a stick or a hand.
//!
//! Material picks the instrument: where its modes sit, how loud and how long each rings, what
//! strikes it and how hard. Side stick is the stick laid across the snare, its butt knocking the
//! rim: a woody click over a little of the drum. Cowbell has two strong, clashing partials over
//! a few weak ones. Woodblock and Clave are hard wood: one strong, short mode (longer and purer
//! for the clave). Conga is a single-headed hand drum: skin modes struck near the edge.

use crate::dsp::{lerp, lerp_log, noise_scale, soft, tau_factor, Burst, Pulse, BLOCK};
use crate::skin::{add_head, Head};
use crate::voice::{Core, Strike, Var};
use crate::{Shape, Spec, SOUND_PARAMS};
use dsp_kit::filter::{Svf, SvfCoefs};

const MATERIAL: usize = 1;
const DECAY: usize = 2;
const TONE: usize = 3;
const CLICK: usize = 4;
const BEND: usize = 5;
const DAMP: usize = 6;
const DRIVE: usize = 7;

const MATERIALS: [&str; 5] = ["Side stick", "Cowbell", "Woodblock", "Clave", "Conga"];

/// A material: its lowest mode, its modes (ratio, level, T60 in seconds), how long the striker
/// touches it, and the click of the impact (centre Hz, level, length in seconds).
struct Material {
    hz: f64,
    modes: &'static [(f64, f32, f64)],
    contact: f64,
    click: (f64, f32, f64),
    level: f32,
}

const SIDE_STICK: Material = Material {
    hz: 455.0,
    modes: &[
        (1.0, 1.0, 0.05),
        (1.77, 0.8, 0.04),
        (3.78, 0.55, 0.03),
        (5.16, 0.3, 0.025),
        (6.8, 0.2, 0.02),
        // The snare under the stick.
        (0.42, 0.45, 0.14),
        (0.66, 0.3, 0.09),
    ],
    contact: 0.25e-3,
    click: (2500.0, 0.25, 0.5e-3),
    level: 0.32,
};

const COWBELL: Material = Material {
    hz: 562.0,
    modes: &[
        (1.0, 1.0, 0.7),
        (1.44, 0.95, 0.6),
        (2.33, 0.3, 0.4),
        (2.91, 0.3, 0.3),
        (3.67, 0.18, 0.25),
        (4.61, 0.12, 0.2),
        (5.6, 0.1, 0.15),
    ],
    contact: 0.2e-3,
    click: (3200.0, 0.15, 0.4e-3),
    level: 0.22,
};

const WOODBLOCK: Material = Material {
    hz: 980.0,
    modes: &[(1.0, 1.0, 0.09), (2.72, 0.35, 0.05), (4.4, 0.15, 0.03), (0.71, 0.12, 0.04)],
    contact: 0.25e-3,
    click: (3000.0, 0.2, 0.3e-3),
    level: 0.4,
};

const CLAVE: Material = Material {
    hz: 2500.0,
    modes: &[(1.0, 1.0, 0.2), (2.76, 0.08, 0.08), (5.4, 0.03, 0.05)],
    contact: 0.15e-3,
    click: (5000.0, 0.08, 0.2e-3),
    level: 0.4,
};

const CONGA_HZ: f64 = 320.0;

/// The specs that are ring or decay times, for [`crate::Sound::with_decay_scaled`].
pub(crate) const DECAY_TIMES: &[usize] = &[DECAY];

pub(crate) const SPECS: [Spec; 8] = [
    Spec {
        key: "tune",
        name: "Tune",
        min: -24.0,
        max: 24.0,
        default: 0.0,
        shape: Shape::Linear { decimals: 1, unit: "st" },
        hint: "Pitch of the instrument, from its usual tuning.",
    },
    Spec {
        key: "material",
        name: "Material",
        min: 0.0,
        max: (MATERIALS.len() - 1) as f32,
        default: 0.0,
        shape: Shape::Choice(&MATERIALS),
        hint: "Which instrument: side stick, cowbell, woodblock, clave or conga.",
    },
    Spec {
        key: "decay",
        name: "Decay",
        min: 0.25,
        max: 4.0,
        default: 1.0,
        shape: Shape::LogPercent,
        hint: "How long it rings, compared with the real instrument.",
    },
    Spec {
        key: "tone",
        name: "Tone",
        min: 0.0,
        max: 1.0,
        default: 0.5,
        shape: Shape::Percent,
        hint: "Dull to bright: how loud the upper modes are.",
    },
    Spec {
        key: "click",
        name: "Click",
        min: 0.0,
        max: 1.0,
        default: 0.5,
        shape: Shape::Percent,
        hint: "Level of the impact on top of the ring.",
    },
    Spec {
        key: "bend",
        name: "Bend",
        min: 0.0,
        max: 1.0,
        default: 0.3,
        shape: Shape::Percent,
        hint: "How far the pitch drops after the hit; mostly heard on the conga.",
    },
    Spec {
        key: "damp",
        name: "Damp",
        min: 0.0,
        max: 1.0,
        default: 0.3,
        shape: Shape::Percent,
        hint: "A hand on the instrument: the upper modes die sooner.",
    },
    Spec {
        key: "drive",
        name: "Drive",
        min: 0.0,
        max: 1.0,
        default: 0.1,
        shape: Shape::Percent,
        hint: "Saturation: a harder, louder knock with more harmonics.",
    },
];

pub(crate) struct Perc {
    pulse: Pulse,
    bend: f32,
    bend_fall: f32,
    click: Burst,
    click_filter: Svf,
    click_coefs: SvfCoefs,
    noise_gain: f32,
    drive: f32,
    makeup: f32,
}

impl Perc {
    pub fn start(core: &mut Core, v: &[f32; SOUND_PARAMS], s: &Strike) -> Self {
        let sr = core.sample_rate;
        let vel = s.velocity;
        let tone = v[TONE];
        let damp = v[DAMP];
        let decay = f64::from(v[DECAY]);
        let amp = vel.powf(1.3);
        let bright = f64::from(lerp(-4.0, 3.0, tone) + 2.0 * s.var(Var::Brightness));
        let material = v[MATERIAL] as usize;
        let (contact, click, bend_scale) = if material == 4 {
            let head = Head {
                f0: CONGA_HZ * s.pitch,
                strike: f64::from((0.75 + 0.05 * s.var(Var::Position)).clamp(0.0, 0.9)),
                loading: 0.2,
                t60: 0.45 * decay,
                damping: f64::from(lerp(0.6, 1.8, damp)),
                tilt: bright,
                upper: 0.8,
                level: 0.4,
                count: 12,
                twin_detune: 0.0,
                twin_level: 0.0,
                dense: 0,
                dense_top: 0.0,
                dense_level: 0.0,
                dense_t60: 0.0,
                seed: 0,
            };
            add_head(&mut core.modes, &head, sr);
            let hand = lerp_log(3.0e-3, 1.2e-3, vel);
            (hand, (1200.0, 0.12, 2.5e-3), 0.12)
        } else {
            let m = match material {
                1 => &COWBELL,
                2 => &WOODBLOCK,
                3 => &CLAVE,
                _ => &SIDE_STICK,
            };
            let f0 = m.hz * s.pitch;
            for &(ratio, level, t60) in m.modes {
                let tilt = 10f64.powf(bright * ratio.log2().max(0.0) / 20.0) as f32;
                let t60 = t60 * decay / ratio.max(1.0).powf(f64::from(lerp(0.0, 1.2, damp)));
                core.modes.add(f0 * ratio, t60, m.level * level * tilt, 0.0, sr);
            }
            let contact = m.contact * f64::from(lerp(1.8, 1.0, vel));
            (contact as f32, (m.click.0 * s.pitch.sqrt(), m.click.1, m.click.2), 0.02)
        };
        let contact = f64::from(contact) * f64::from(1.0 + 0.15 * s.var(Var::Contact));
        let (click_hz, click_level, click_len) = click;
        Self {
            pulse: Pulse::new(contact, amp, sr),
            bend: v[BEND] * bend_scale * vel * vel * (1.0 + 0.15 * s.var(Var::Bend)),
            bend_fall: tau_factor(0.02, sr).powi(BLOCK as i32),
            click: Burst::new(v[CLICK] * click_level * vel * vel * (0.5 + tone), 0.05e-3, click_len, sr),
            click_filter: Svf::default(),
            click_coefs: SvfCoefs::new(click_hz, 0.8, sr),
            noise_gain: noise_scale(sr),
            drive: 1.0 + 4.0 * v[DRIVE],
            makeup: 1.0 / (1.0 + 4.0 * v[DRIVE]).powf(0.6),
        }
    }

    pub fn control(&mut self, core: &mut Core) -> f32 {
        let half = self.bend_fall.sqrt();
        core.modes.bend(1.0 + self.bend * half);
        self.bend *= self.bend_fall;
        self.click_filter.flush();
        let pending = if self.pulse.done() { 0.0 } else { 1.0 };
        (core.modes.level() + self.click.level() + pending) * self.drive * self.makeup
    }

    pub fn run(&mut self, core: &mut Core, out: &mut [f32]) {
        let n = out.len();
        let mut strike = [0.0f32; BLOCK];
        for x in &mut strike[..n] {
            *x = self.pulse.next();
        }
        core.modes.run(&strike[..n], &[0.0; BLOCK][..n], out);
        for o in out.iter_mut() {
            let w = core.noise.noise() * self.noise_gain;
            let click = self.click_filter.tick(&self.click_coefs, w * self.click.next()).band_unity();
            *o = soft((*o + click) * self.drive) * self.makeup;
        }
    }
}
