//! One key: its hammer, its strings and its damper.

use crate::board::{bump, Pull};
use crate::engine::Note;
use crate::hammer::{Felt, Hammer};
use crate::keybed::{self, chance, FIRM, UNDAMPED};
use crate::params::{self, Values};
use crate::strings::{Setup, Strings, STEP};

/// Fade of a key that has to go at once, seconds.
const CUT: f64 = 0.004;
/// How soon the felt of a damper has sunk in.
const SINK: f64 = 0.012;
/// Length of the thump of a key or a damper that comes to rest.
const THUMP: f64 = 0.004;
/// Bridge force to the scale of the output.
const LOUD: f64 = 0.055;

pub struct Voice {
    pub note: Note,
    /// The finger is on it.
    pub held: bool,
    pub cut: bool,
    /// Struck later: higher.
    pub stamp: u64,
    strings: Strings,
    /// How far the damper is down, 0..=1.
    damper: f64,
    fade: f32,
    /// Note expressions: where they are, and where they go.
    gain: [f32; 2],
    tuning: [f32; 2],
    pan: [f32; 2],
    /// Frames of a thump still to come, and how strong it is.
    thump: (usize, f32),
    /// How much of its hammer the wood gets.
    wood: f32,
    pub peak: f32,
}

/// What all keys share in a step.
pub struct Common<'a> {
    pub values: &'a Values,
    /// Semitones: wheel and tuning.
    pub bend: f32,
    /// How far the pedal lifts the dampers.
    pub pedal: f32,
    pub rate: f64,
}

/// How fast the hammer goes at a touch of 0..=1, m/s.
pub fn speed(touch: f64) -> f64 {
    FIRM * (touch.clamp(0.02, 1.0) / 0.5).powf(1.5)
}

impl Voice {
    pub fn new(rate: f64) -> Self {
        Self {
            note: Note::default(),
            held: false,
            cut: false,
            stamp: 0,
            strings: Strings::new(rate),
            damper: 0.0,
            fade: 1.0,
            gain: [1.0; 2],
            tuning: [0.0; 2],
            pan: [0.0; 2],
            thump: (0, 0.0),
            wood: 0.0,
            peak: 0.0,
        }
    }

    pub fn is_sounding(&self) -> bool {
        !self.strings.is_silent() || self.thump.0 > 0
    }

    /// Partials that sound; each is two modes.
    pub fn awake(&self) -> usize {
        self.strings.awake()
    }

    /// Strikes the key. Strings that still ring are struck as they move.
    pub fn start(&mut self, note: Note, velocity: f32, v: &Values, stamp: u64) {
        if self.note.key != note.key || !self.is_sounding() {
            self.strings.clear();
            (self.gain, self.tuning, self.pan) = ([1.0; 2], [0.0; 2], [0.0; 2]);
            (self.fade, self.peak) = (1.0, 0.0);
        }
        (self.gain[1], self.tuning[1], self.pan[1]) = (1.0, 0.0, 0.0);
        (self.note, self.held, self.cut, self.stamp) = (note, true, false, stamp);
        // The damper is off before the hammer is there.
        self.damper = 0.0;
        let key = f64::from(note.key);
        let size = f64::from(v[params::SIZE]);
        // Whoever regulates it hears a key that sticks out, and where partial 1 is most of it that is easily put right.
        let own = bump(keybed::hz(key, size)).max(0.3).powf(-0.9 * ((key - 48.0) / 18.0).clamp(0.0, 1.0));
        self.strings.string(Setup { key: note.key, size, detune: f64::from(v[params::DETUNE]) }, LOUD * own * keybed::even(key));

        // No two blows are the same, but the same song always sounds the same.
        let seed = (stamp as u32).wrapping_mul(131).wrapping_add(u32::from(note.key));
        let touch = 0.7 + (f64::from(velocity) - 0.7) * f64::from(v[params::DYNAMICS]);
        let speed = speed(touch) * (1.0 + 0.03 * chance(seed, 1));
        let hard = f64::from(v[params::HAMMER]) + 0.05 * chance(u32::from(note.key), 2);
        let stay = keybed::stay(key) * 3f64.powf(0.5 - hard) * (1.0 + 0.03 * chance(seed, 3));
        let felt = Felt { mass: keybed::hammer_mass(key), power: 2.6 + 0.6 * (key - 21.0).clamp(0.0, 87.0) / 87.0, stay, speed: FIRM, loss: 0.35 };
        let place = keybed::struck_at(key) * (1.0 + 0.03 * chance(u32::from(note.key), 4) + 0.012 * chance(seed, 5));
        self.strings.strike(Hammer::throw(&felt, speed), place);
        // Up there the hammers are light and the keys near a corner of the board.
        let small = (-(key - 50.0).max(0.0) / 18.0).exp2();
        self.wood = (0.0016 * small * (1.0 + 0.2 * chance(seed, 6))) as f32;
    }

    pub fn release(&mut self, v: &Values) {
        if self.held {
            self.held = false;
            if self.note.key < UNDAMPED && self.is_sounding() {
                self.thump = ((THUMP / self.strings.dt()) as usize, 0.002 * v[params::KNOCK]);
            }
        }
    }

    /// Fades it out within a few milliseconds.
    pub fn cut(&mut self) {
        (self.held, self.cut) = (false, true);
    }

    pub fn stop(&mut self) {
        self.strings.clear();
        (self.held, self.cut, self.thump, self.peak) = (false, false, (0, 0.0), 0.0);
    }

    pub fn express_gain(&mut self, gain: f32) {
        self.gain[1] = gain;
    }
    pub fn express_tuning(&mut self, semitones: f32) {
        self.tuning[1] = semitones;
    }
    pub fn express_pan(&mut self, pan: f32) {
        self.pan[1] = pan;
    }

    /// Adds the next frames to both sides and to what pulls at the board.
    pub fn render(&mut self, cx: &Common, left: &mut [f32; STEP], right: &mut [f32; STEP], pull: &mut Pull) {
        let seconds = STEP as f64 / cx.rate;
        let sides = |pan: f32| [(1.0 - pan).min(1.0), (1.0 + pan).min(1.0)];
        let from = sides(self.pan[0]).map(|s| s * self.gain[0] * self.fade);
        let glide = (1.0 - (-seconds / 0.006).exp()) as f32;
        for x in [&mut self.gain, &mut self.tuning, &mut self.pan] {
            let d = x[1] - x[0];
            x[0] = if d.abs() < 1e-4 { x[1] } else { x[0] + d * glide };
        }
        if self.cut {
            self.fade = (self.fade - (seconds / CUT) as f32).max(0.0);
        }
        let to = sides(self.pan[0]).map(|s| s * self.gain[0] * self.fade);

        // Half way up the felt only brushes; at the top there is none.
        let lift = if self.held || self.note.key >= UNDAMPED { 1.0 } else { f64::from(cx.pedal) };
        let down = (1.0 - lift).powi(3);
        let sunk = self.damper + (down - self.damper) * (1.0 - (-seconds / SINK).exp());
        self.damper = if (sunk - down).abs() < 1e-3 { down } else { sunk };
        let damper = self.damper / f64::from(cx.values[params::RELEASE]);
        let pitch = f64::from((cx.bend + self.tuning[0]) / 12.0).exp2();
        let decay = f64::from(cx.values[params::DECAY]);

        let (mut l, mut r, mut blow) = ([0.0f32; STEP], [0.0f32; STEP], [0.0f32; STEP]);
        self.strings.render(&mut l, &mut r, &mut blow, [pitch, decay, damper]);
        let knock = cx.values[params::KNOCK];
        let long = (THUMP * cx.rate) as f32;
        let (mut most, mut force) = (0.0f32, [0.0f32; STEP]);
        for i in 0..STEP {
            let part = (i + 1) as f32 / STEP as f32;
            let x = l[i] * (from[0] + (to[0] - from[0]) * part);
            let y = r[i] * (from[1] + (to[1] - from[1]) * part);
            left[i] += x;
            right[i] += y;
            force[i] = 0.5 * (x + y);
            most = most.max(x.abs()).max(y.abs());
            pull.knock[i] += knock * self.wood * blow[i];
            if self.thump.0 > 0 {
                let turn = self.thump.0 as f32 / long;
                pull.knock[i] += self.thump.1 * (std::f32::consts::PI * turn.min(1.0)).sin().powi(2);
                self.thump.0 -= 1;
            }
        }
        pull.add(self.note.key, &force);
        self.peak = most.max(self.peak * (1.0 - glide));
        if self.fade <= 0.0 || !most.is_finite() {
            self.stop();
        }
    }
}
