//! Tom: a two-headed tom-tom, from a 16-inch floor tom to an 8-inch rack tom.
//!
//! * The heads: membrane modes struck a third of the way out, pulled towards 1, 1.5, 2 by the
//!   air in the shell and the second head, so a tom has a clear pitch. The lowest two modes have
//!   a twin a few hertz away (the resonant head), and the pair beat slowly as they ring (Heads).
//! * Tension: the pitch starts above its note and glides down (Bend, Bend time).
//! * The stick: a short knock on top (Stick), stronger and brighter on hard hits.
//! * The shell: a low thump of air and a little wood (Shell).

use crate::dsp::{lerp, lerp_log, noise_scale, soft, tau_factor, Burst, Pulse, BLOCK};
use crate::skin::{add_head, Head};
use crate::voice::{Core, Strike, Var};
use crate::{Shape, Spec, SOUND_PARAMS};
use dsp_kit::filter::{Svf, SvfCoefs};

const DECAY: usize = 1;
const BEND: usize = 2;
const BEND_TIME: usize = 3;
const TONE: usize = 4;
const STICK: usize = 5;
const HEADS: usize = 6;
const DAMP: usize = 7;
const SHELL: usize = 8;
const DRIVE: usize = 9;

/// Fundamental at Tune 0.
const BASE_HZ: f64 = 125.0;

/// The specs that are ring or decay times, for [`crate::Sound::with_decay_scaled`].
pub(crate) const DECAY_TIMES: &[usize] = &[DECAY];

pub(crate) const SPECS: [Spec; 10] = [
    Spec {
        key: "tune",
        name: "Tune",
        min: -12.0,
        max: 12.0,
        default: 0.0,
        shape: Shape::Linear { decimals: 1, unit: "st" },
        hint: "Pitch of the tom; 0 is about 125 Hz, a 12-inch rack tom. Floor toms sit near -7.",
    },
    Spec {
        key: "decay",
        name: "Decay",
        min: 0.15,
        max: 4.0,
        default: 1.1,
        shape: Shape::Log { decimals: 2, unit: "s" },
        hint: "How long the note rings.",
    },
    Spec {
        key: "bend",
        name: "Bend",
        min: 0.0,
        max: 0.4,
        default: 0.1,
        shape: Shape::Percent,
        hint: "How far the pitch starts above the note on a hard hit before gliding down.",
    },
    Spec {
        key: "bend_time",
        name: "Bend time",
        min: 10.0,
        max: 300.0,
        default: 60.0,
        shape: Shape::Log { decimals: 0, unit: "ms" },
        hint: "How long the glide down to the note takes.",
    },
    Spec {
        key: "tone",
        name: "Tone",
        min: 0.0,
        max: 1.0,
        default: 0.5,
        shape: Shape::Percent,
        hint: "Where the stick lands and how bright the head is: round and deep to open and ringy.",
    },
    Spec {
        key: "stick",
        name: "Stick",
        min: 0.0,
        max: 1.0,
        default: 0.5,
        shape: Shape::Percent,
        hint: "Level of the stick's attack on top of the note.",
    },
    Spec {
        key: "heads",
        name: "Heads",
        min: 0.0,
        max: 1.0,
        default: 0.4,
        shape: Shape::Percent,
        hint: "How much the bottom head sings along, a little out of tune: the slow beating of a tom.",
    },
    Spec {
        key: "damp",
        name: "Damp",
        min: 0.0,
        max: 1.0,
        default: 0.15,
        shape: Shape::Percent,
        hint: "Muffling on the head: shortens the overtones first, then the note.",
    },
    Spec {
        key: "shell",
        name: "Shell",
        min: 0.0,
        max: 1.0,
        default: 0.5,
        shape: Shape::Percent,
        hint: "The thump of the shell and the air inside it.",
    },
    Spec {
        key: "drive",
        name: "Drive",
        min: 0.0,
        max: 1.0,
        default: 0.15,
        shape: Shape::Percent,
        hint: "Saturation: fatter and more compressed.",
    },
];

const ROOM_LEVEL: f32 = 0.15;

pub(crate) struct Tom {
    pulse: Pulse,
    bend: f32,
    bend_fall: f32,
    stick: Burst,
    stick_filter: Svf,
    stick_coefs: SvfCoefs,
    shell: Burst,
    shell_filter: Svf,
    shell_coefs: SvfCoefs,
    room: Burst,
    room_filter: [Svf; 2],
    room_coefs: SvfCoefs,
    noise_gain: f32,
    drive: f32,
    makeup: f32,
}

impl Tom {
    pub fn start(core: &mut Core, v: &[f32; SOUND_PARAMS], s: &Strike) -> Self {
        let sr = core.sample_rate;
        let vel = s.velocity;
        let tone = v[TONE];
        let damp = v[DAMP];
        let f0 = BASE_HZ * s.pitch;
        let contact = lerp_log(2.0e-3, 0.7e-3, vel) * (1.0 + 0.15 * s.var(Var::Contact));
        let amp = vel.powf(1.3);
        let head = Head {
            f0,
            strike: f64::from((lerp(0.1, 0.55, tone) + 0.05 * s.var(Var::Position)).clamp(0.0, 0.9)),
            loading: 0.85,
            t60: f64::from(v[DECAY] * (1.0 - 0.6 * damp * damp)),
            damping: f64::from(lerp(0.7, 2.2, damp)),
            tilt: f64::from(lerp(-4.0, 1.0, tone) + 2.0 * s.var(Var::Brightness)),
            upper: 0.8,
            level: 0.42,
            count: 14,
            twin_detune: f64::from(lerp(0.004, 0.02, v[HEADS])),
            twin_level: v[HEADS] * 0.8,
            dense: 20,
            dense_top: 30.0,
            dense_level: 0.1 + 0.3 * v[STICK],
            dense_t60: f64::from(lerp(0.3, 0.06, damp)),
            seed: 0x7033,
        };
        add_head(&mut core.modes, &head, sr);

        let stick_level = v[STICK] * vel.powf(2.0) * 0.5;
        let shell_level = v[SHELL] * vel.powf(1.5) * 0.25;
        // The shell, the hardware and the room answer the hit with a faint broadband rustle
        // between 1 and 5 kHz that outlasts the attack by a tenth of a second or two.
        let room_level = vel.powf(1.5) * (0.3 + 0.7 * v[SHELL]) * ROOM_LEVEL;
        let drive = 1.0 + 3.0 * v[DRIVE];
        Self {
            pulse: Pulse::with_edge(f64::from(contact), amp, 0.1 + 0.25 * vel, sr),
            bend: v[BEND] * (0.25 + 0.75 * vel * vel) * (1.0 + 0.15 * s.var(Var::Bend)),
            bend_fall: tau_factor(f64::from(v[BEND_TIME]) * 1e-3 / 3.0, sr).powi(BLOCK as i32),
            stick: Burst::new(stick_level, 0.1e-3, 2.5e-3, sr),
            stick_filter: Svf::default(),
            stick_coefs: SvfCoefs::new(lerp_log(1500.0, 3500.0, vel) as f64, 0.7, sr),
            shell: Burst::new(shell_level, 1.5e-3, 0.02, sr),
            shell_filter: Svf::default(),
            shell_coefs: SvfCoefs::new(f0 * 3.2, 0.8, sr),
            room: Burst::new(room_level, 4e-3, 0.06, sr),
            room_filter: [Svf::default(); 2],
            room_coefs: SvfCoefs::new(1400.0, 0.45, sr),
            noise_gain: noise_scale(sr),
            drive,
            makeup: 1.0 / drive.powf(0.6),
        }
    }

    pub fn control(&mut self, core: &mut Core) -> f32 {
        let half = self.bend_fall.sqrt();
        core.modes.bend(1.0 + self.bend * half);
        self.bend *= self.bend_fall;
        self.stick_filter.flush();
        self.shell_filter.flush();
        for f in &mut self.room_filter {
            f.flush();
        }
        let pending = if self.pulse.done() { 0.0 } else { 1.0 };
        (core.modes.level() + self.stick.level() + self.shell.level() + self.room.level() + pending) * self.drive * self.makeup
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
            let stick = self.stick_filter.tick(&self.stick_coefs, w * self.stick.next()).band_unity();
            let w = core.noise.noise() * self.noise_gain;
            let shell = self.shell_filter.tick(&self.shell_coefs, w * self.shell.next()).band;
            let w = core.noise.noise() * self.noise_gain;
            let [a, b] = &mut self.room_filter;
            let room = b.tick(&self.room_coefs, a.tick(&self.room_coefs, w * self.room.next()).band_unity()).band_unity();
            *o = soft((*o + stick + shell + room) * self.drive) * self.makeup;
        }
    }
}
