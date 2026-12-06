//! Kick: a 22-inch bass drum with a damped batter head, played with a pedal beater.
//!
//! * The head: membrane modes struck near the centre, pulled towards a harmonic series by the
//!   resonant head and the air in the shell. The fundamental rings for Decay; the higher modes
//!   (the "knock" an octave or so up) die much faster, the more so the darker the Tone.
//! * Tension: the head is stretched by its own swing, so it starts sharp and falls to its note
//!   as the swing dies down (Punch, Punch time). Harder hits stretch it more.
//! * The beater: its contact time shapes how high the head is excited (felt is long and dull,
//!   plastic short and bright), and its impact makes a short knock of its own (Click).
//! * Air: the burst of air pushed out of the shell, a low thump under the note.
//! * Drive: a soft saturation that rounds the peak and adds harmonics small speakers can play.

use crate::dsp::{lerp, lerp_log, noise_scale, soft, tau_factor, Burst, Pulse, BLOCK};
use crate::skin::{add_head, Head};
use crate::voice::{Core, Strike, Var};
use crate::{Shape, Spec, SOUND_PARAMS};
use dsp_kit::filter::{Svf, SvfCoefs};

const DECAY: usize = 1;
const PUNCH: usize = 2;
const PUNCH_TIME: usize = 3;
const BEATER: usize = 4;
const CLICK: usize = 5;
const BODY: usize = 6;
const AIR: usize = 7;
const TONE: usize = 8;
const DRIVE: usize = 9;

/// Fundamental at Tune 0.
const BASE_HZ: f64 = 55.0;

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
        hint: "Pitch of the settled note; 0 is 55 Hz, a deep 22-inch kick.",
    },
    Spec {
        key: "decay",
        name: "Decay",
        min: 0.08,
        max: 2.0,
        default: 0.45,
        shape: Shape::Log { decimals: 2, unit: "s" },
        hint: "How long the low note rings: short is a muffled kick, long an open, boomy one.",
    },
    Spec {
        key: "punch",
        name: "Punch",
        min: 0.0,
        max: 1.0,
        default: 0.35,
        shape: Shape::Percent,
        hint: "How far above its note the head starts on a hard hit before it settles.",
    },
    Spec {
        key: "punch_time",
        name: "Punch time",
        min: 2.0,
        max: 80.0,
        default: 10.0,
        shape: Shape::Log { decimals: 0, unit: "ms" },
        hint: "How quickly the pitch falls back to the note.",
    },
    Spec {
        key: "beater",
        name: "Beater",
        min: 0.0,
        max: 1.0,
        default: 0.3,
        shape: Shape::Percent,
        hint: "Felt (a dull thud) to wood or plastic (a hard click on top).",
    },
    Spec {
        key: "click",
        name: "Click",
        min: 0.0,
        max: 1.0,
        default: 0.35,
        shape: Shape::Percent,
        hint: "Level of the beater's impact, what cuts through on small speakers.",
    },
    Spec {
        key: "body",
        name: "Body",
        min: 0.0,
        max: 1.0,
        default: 0.6,
        shape: Shape::Percent,
        hint: "Level of the head's higher modes: the knock above the low note.",
    },
    Spec {
        key: "air",
        name: "Air",
        min: 0.0,
        max: 1.0,
        default: 0.35,
        shape: Shape::Percent,
        hint: "The thump of air pushed out of the shell, felt in the chest.",
    },
    Spec {
        key: "tone",
        name: "Tone",
        min: 0.0,
        max: 1.0,
        default: 0.6,
        shape: Shape::Percent,
        hint: "Dark and damped, like a pillow inside, to bright and ringing.",
    },
    Spec {
        key: "drive",
        name: "Drive",
        min: 0.0,
        max: 1.0,
        default: 0.3,
        shape: Shape::Percent,
        hint: "Saturation: rounder and louder, with harmonics small speakers can play.",
    },
];

const ROOM_LEVEL: f32 = 0.12;

pub(crate) struct Kick {
    pulse: Pulse,
    /// How far above 1 the pitch ratio is now, and its fall per control block.
    bend: f32,
    bend_fall: f32,
    click: Burst,
    click_filter: Svf,
    click_coefs: SvfCoefs,
    air: Burst,
    air_filter: Svf,
    air_coefs: SvfCoefs,
    room: Burst,
    room_filter: [Svf; 2],
    room_coefs: SvfCoefs,
    noise_gain: f32,
    drive: f32,
    makeup: f32,
}

impl Kick {
    pub fn start(core: &mut Core, v: &[f32; SOUND_PARAMS], s: &Strike) -> Self {
        let sr = core.sample_rate;
        let vel = s.velocity;
        let beater = v[BEATER];
        let tone = v[TONE];
        let f0 = BASE_HZ * s.pitch;

        // Felt stays on the head for several milliseconds, plastic for about one; hard hits
        // compress the beater and shorten the contact.
        let soft_contact = lerp_log(5.0e-3, 1.5e-3, beater);
        let hard_contact = lerp_log(2.0e-3, 0.5e-3, beater);
        let contact = lerp_log(soft_contact, hard_contact, vel) * (1.0 + 0.15 * s.var(Var::Contact));
        let amp = vel.powf(1.3);
        let pulse = Pulse::with_edge(f64::from(contact), amp, (0.02 + 0.2 * beater) * vel, sr);

        let head = Head {
            f0,
            strike: f64::from(0.28 + 0.05 * s.var(Var::Position)),
            loading: 0.6,
            t60: f64::from(v[DECAY]),
            damping: f64::from(lerp(1.4, 0.2, tone)),
            tilt: f64::from(lerp(-6.0, 0.0, tone) + 2.0 * s.var(Var::Brightness)),
            upper: 3.0 * v[BODY],
            level: 0.45,
            count: 12,
            twin_detune: 0.0,
            twin_level: 0.0,
            dense: 16,
            dense_top: 26.0,
            dense_level: 0.6 * v[BODY],
            dense_t60: f64::from(lerp(0.07, 0.2, tone)),
            seed: 0x6b1c,
        };
        add_head(&mut core.modes, &head, sr);

        let punch = v[PUNCH] * (0.2 + 0.8 * vel * vel) * (1.0 + 0.15 * s.var(Var::Bend));
        let tau = f64::from(v[PUNCH_TIME]) * 1e-3;

        let click_hz = f64::from(lerp_log(1300.0, 4200.0, beater) * (0.8 + 0.3 * vel));
        let click_q = f64::from(lerp(0.8, 1.4, beater));
        let click_tau = f64::from(lerp_log(2.2e-3, 0.8e-3, beater));
        let click_level = v[CLICK] * vel * vel * lerp(0.5, 0.8, beater);

        let air_hz = 420.0 * (f0 / BASE_HZ).sqrt();
        let air_level = v[AIR] * vel.powf(1.5) * 3.0;

        // The shell, the hardware and the room answer the hit with a faint broadband rustle
        // between 1 and 5 kHz that outlasts the knock by a tenth of a second or two.
        let room_level = vel.powf(1.5) * (0.3 + 0.7 * v[BODY]) * ROOM_LEVEL;

        let drive = 1.0 + 4.0 * v[DRIVE];
        Self {
            pulse,
            bend: punch,
            bend_fall: tau_factor(tau, sr).powi(BLOCK as i32),
            click: Burst::new(click_level, 0.2e-3, click_tau, sr),
            click_filter: Svf::default(),
            click_coefs: SvfCoefs::new(click_hz, click_q, sr),
            air: Burst::new(air_level, 1.5e-3, 0.012, sr),
            air_filter: Svf::default(),
            air_coefs: SvfCoefs::new(air_hz, 0.5, sr),
            room: Burst::new(room_level, 4e-3, 0.045, sr),
            room_filter: [Svf::default(); 2],
            room_coefs: SvfCoefs::new(1400.0, 0.45, sr),
            noise_gain: noise_scale(sr),
            drive,
            makeup: 1.0 / drive.powf(0.6),
        }
    }

    pub fn control(&mut self, core: &mut Core) -> f32 {
        // The ratio for this block is the bend halfway through it.
        let half = self.bend_fall.sqrt();
        core.modes.bend(1.0 + self.bend * half);
        self.bend *= self.bend_fall;
        self.click_filter.flush();
        self.air_filter.flush();
        for f in &mut self.room_filter {
            f.flush();
        }
        let pending = if self.pulse.done() { 0.0 } else { 1.0 };
        let level = core.modes.level() + self.click.level() + self.air.level() + self.room.level() + pending;
        level * self.drive * self.makeup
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
            let w = core.noise.noise() * self.noise_gain;
            let air = self.air_filter.tick(&self.air_coefs, w * self.air.next()).band;
            let w = core.noise.noise() * self.noise_gain;
            let [a, b] = &mut self.room_filter;
            let room = b.tick(&self.room_coefs, a.tick(&self.room_coefs, w * self.room.next()).band_unity()).band_unity();
            *o = soft((*o + click + air + room) * self.drive) * self.makeup;
        }
    }
}
