//! The engine: notes in, sound out.
//!
//! Sound is made in steps of [`STEP`] frames on a grid counted from the engine's own first frame.
//! Whatever happens between two grid lines (notes, knobs) counts from the next one, so at most a third
//! of a millisecond late, and the size of the host's blocks changes nothing. The voices run at twice
//! the host's rate, so that the harmonics the pickups make do not fold back; from 88.2 kHz up at the
//! host's own.
//!
//! A key has one tine, one reed or one string: played again it is struck again, moving as it is.
//!
//! Nothing here allocates, locks or frees after [`Engine::new`].

use crate::knobs::Knobs;
use crate::output::Output;
use crate::params::{keys, master, Values, KEYS, MASTER};
use crate::patch::Patch;
use crate::telemetry::{Scope, Telemetry};
use crate::voice::{Context, Kind, Voice, OVER, STEP};

/// Keys that can sound at once.
pub const POLY: usize = 32;
/// With room for some that fade while others start.
const VOICES: usize = POLY + 8;
/// Quiet for this long after the last voice, the engine goes to sleep.
const SLEEP: f64 = 0.05;
/// Fade of `all_off`.
const OFF: f64 = 0.004;

pub struct Engine {
    /// Plain parameter values; write them at any time.
    pub values: Values,
    rate: f64,
    /// Samples of the voices per frame.
    over: usize,
    max_block: usize,
    knobs: Knobs,
    voices: Vec<Voice>,
    newest: usize,
    count: u64,
    /// The pedal the player holds, 0..=1; the parameter lifts the dampers too.
    pedal: f32,
    /// The pitch wheel: where it is, where it goes.
    wheel: [f32; 2],
    buses: Box<[[f32; OVER]; Kind::COUNT]>,
    output: Output,
    out: [[f32; STEP]; 2],
    used: usize,
    asleep: bool,
    quiet: usize,
    /// 1, except after `all_off`: then down to 0.
    gate: f32,
    closing: bool,
    peak: [f32; 2],
    peak_fall: f32,
    scope: Scope,
}

fn unit(x: f32, or: f32) -> f32 {
    if x.is_finite() { x.clamp(0.0, 1.0) } else { or }
}

impl Engine {
    /// Allocates everything; nothing after this allocates. Starts with [`Patch::init`].
    pub fn new(sample_rate: f64, max_block: usize) -> Self {
        let rate = if sample_rate.is_finite() { sample_rate.clamp(8000.0, 768_000.0) } else { 48_000.0 };
        let over = if rate < 80_000.0 { 2 } else { 1 };
        let step = STEP as f64 / rate;
        let values = Patch::init().values;
        let mut output = Output::new(rate, over);
        output.reset(&values);
        Self {
            values,
            rate,
            over,
            max_block,
            knobs: Knobs::new(step),
            voices: (0..VOICES).map(|_| Voice::new(rate * over as f64)).collect(),
            newest: 0,
            count: 0,
            pedal: 0.0,
            wheel: [0.0; 2],
            buses: Box::new([[0.0; OVER]; Kind::COUNT]),
            output,
            out: [[0.0; STEP]; 2],
            used: STEP,
            asleep: true,
            quiet: 0,
            gate: 1.0,
            closing: false,
            peak: [0.0; 2],
            peak_fall: (-step / 0.01).exp() as f32,
            scope: Scope::new(rate),
        }
    }

    pub fn sample_rate(&self) -> f64 {
        self.rate
    }
    /// What `new` was given. Longer blocks work too.
    pub fn max_block(&self) -> usize {
        self.max_block
    }

    /// A key goes down, `velocity` 0..=1.
    pub fn note_on(&mut self, key: u8, velocity: f32) {
        let (key, velocity) = (key.min(127), unit(velocity, 1.0));
        self.wake();
        let kind = Kind::of(&self.values);
        let same = self.voices.iter().position(|v| v.active && !v.cut && v.key == key && v.kind == kind);
        let i = same.unwrap_or_else(|| self.room());
        self.count += 1;
        // The knobs as they are now, not as they glide: a program change comes with its notes.
        self.voices[i].start(key, velocity, kind, &self.values, self.count);
        self.newest = i;
    }

    pub fn note_off(&mut self, key: u8) {
        for v in self.voices.iter_mut().filter(|v| v.active && v.held && v.key == key) {
            v.let_go(&self.values);
        }
    }

    /// Cuts the key's note without letting it fall silent by itself.
    pub fn choke(&mut self, key: u8) {
        for v in self.voices.iter_mut().filter(|v| v.active && v.key == key) {
            v.held = false;
            v.cut_off();
        }
    }

    /// Lets go of every key, and of the pedal.
    pub fn all_notes_off(&mut self) {
        self.pedal = 0.0;
        for v in self.voices.iter_mut().filter(|v| v.active && v.held) {
            v.let_go(&self.values);
        }
    }

    /// Silence within a few milliseconds.
    pub fn all_off(&mut self) {
        self.pedal = 0.0;
        for v in self.voices.iter_mut().filter(|v| v.active) {
            v.held = false;
            v.cut_off();
        }
        self.closing = !self.asleep;
    }

    /// The sustain pedal, 0..=1, on top of the parameter: whichever is further down counts.
    pub fn pedal(&mut self, down: f32) {
        self.pedal = unit(down, 0.0);
    }

    /// The pitch wheel, -1..=1.
    pub fn pitch_bend(&mut self, bend: f32) {
        self.wheel[1] = if bend.is_finite() { bend.clamp(-1.0, 1.0) } else { 0.0 };
    }

    /// Loudness of a sounding key (None: of all), as a factor, until it is struck again.
    pub fn note_gain(&mut self, key: Option<u8>, gain: f32) {
        let gain = if gain.is_finite() { gain.clamp(0.0, 4.0) } else { 1.0 };
        for v in self.voices.iter_mut().filter(|v| v.active && key.is_none_or(|k| k == v.key)) {
            v.express_gain(gain);
        }
    }

    /// Pitch of a sounding key (None: of all) in semitones, until it is struck again.
    pub fn note_tuning(&mut self, key: Option<u8>, semitones: f32) {
        let semitones = if semitones.is_finite() { semitones.clamp(-48.0, 48.0) } else { 0.0 };
        for v in self.voices.iter_mut().filter(|v| v.active && key.is_none_or(|k| k == v.key)) {
            v.express_tuning(semitones);
        }
    }

    /// Renders the next frames, over what `left` and `right` hold.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let frames = left.len().min(right.len());
        left[frames..].fill(0.0);
        right[frames..].fill(0.0);
        let mut done = 0;
        while done < frames {
            if self.used == STEP {
                if self.asleep {
                    self.out = [[0.0; STEP]; 2];
                } else {
                    self.step();
                }
                self.used = 0;
            }
            let n = (STEP - self.used).min(frames - done);
            left[done..done + n].copy_from_slice(&self.out[0][self.used..self.used + n]);
            right[done..done + n].copy_from_slice(&self.out[1][self.used..self.used + n]);
            self.used += n;
            done += n;
        }
    }

    /// Nothing sounds: until the next note, `process` only writes silence.
    pub fn is_idle(&self) -> bool {
        self.asleep
    }

    /// As new, with the same values.
    pub fn reset(&mut self) {
        self.voices.iter_mut().for_each(Voice::clear);
        (self.newest, self.count, self.pedal, self.wheel) = (0, 0, 0.0, [0.0; 2]);
        self.used = STEP;
        self.sleep();
    }

    /// A snapshot for the editor, for at most about 100 times a second.
    pub fn telemetry(&self) -> Telemetry {
        let newest = &self.voices[self.newest];
        let mut t = Telemetry {
            key: newest.active.then_some(newest.key),
            swing: if newest.active { newest.swing() } else { 0.0 },
            strikes: self.count,
            sway: self.output.sway,
            peak: self.peak,
            ..Telemetry::default()
        };
        for v in self.voices.iter().filter(|v| v.active) {
            t.voices += 1;
            t.sounding[usize::from(v.key / 64)] |= 1 << (v.key % 64);
            if v.held {
                t.held[usize::from(v.key / 64)] |= 1 << (v.key % 64);
            }
        }
        self.scope.copy(&mut t.scope);
        t
    }

    /// A voice for another key: a free one; while [`POLY`] sound, one of those has to go first, one let
    /// go of before one held, the quietest before a loud one.
    fn room(&mut self) -> usize {
        let going = |v: &&mut Voice| v.active && !v.cut;
        while self.voices.iter_mut().filter(going).count() >= POLY {
            let first = self.voices.iter_mut().filter(going).min_by(|a, b| {
                (a.held, a.peak).partial_cmp(&(b.held, b.peak)).unwrap_or(std::cmp::Ordering::Equal)
            });
            match first {
                Some(v) => v.cut_off(),
                None => break,
            }
        }
        // More than eight cut within 3 ms: the one that began to fade first goes at once.
        let free = self.voices.iter().position(|v| !v.active);
        free.unwrap_or_else(|| {
            let i = (0..VOICES).min_by_key(|i| (!self.voices[*i].cut, self.voices[*i].stamp)).unwrap_or(0);
            self.voices[i].clear();
            i
        })
    }

    fn wake(&mut self) {
        self.quiet = 0;
        if self.asleep {
            self.asleep = false;
            // Knobs turned in silence have long arrived.
            self.knobs.jump(&self.values);
            self.output.reset(&self.knobs.values);
            self.wheel[0] = self.wheel[1];
        }
    }

    fn sleep(&mut self) {
        (self.asleep, self.quiet) = (true, 0);
        (self.gate, self.closing) = (1.0, false);
        self.out = [[0.0; STEP]; 2];
        self.peak = [0.0; 2];
        self.scope.clear();
    }

    /// Makes the next [`STEP`] frames.
    fn step(&mut self) {
        self.knobs.step(&self.values);
        let v = &self.knobs.values;
        let seconds = STEP as f64 / self.rate;
        let d = self.wheel[1] - self.wheel[0];
        self.wheel[0] = if d.abs() < 1e-4 { self.wheel[1] } else { self.wheel[0] + d * 0.08 };
        let cx = Context {
            values: v,
            bend: self.wheel[0] * v[MASTER.at(master::BEND)] + v[MASTER.at(master::TUNE)],
            pedal: self.pedal.max(v[KEYS.at(keys::PEDAL)]),
            rate: self.rate * self.over as f64,
        };
        *self.buses = [[0.0; OVER]; Kind::COUNT];
        let mut sounding = false;
        for voice in self.voices.iter_mut().filter(|v| v.active) {
            voice.render(&cx, &mut self.buses, STEP * self.over);
            sounding = true;
        }
        self.output.process(v, &mut self.buses, &mut self.out);
        if self.closing {
            let to = (self.gate - (seconds / OFF) as f32).max(0.0);
            for side in &mut self.out {
                for (i, x) in side.iter_mut().enumerate() {
                    *x *= self.gate + (to - self.gate) * (i + 1) as f32 / STEP as f32;
                }
            }
            self.gate = to;
            if to == 0.0 {
                // Notes started in the meantime go on, past circuits that have forgotten.
                (self.closing, self.gate) = (false, 1.0);
                self.output.reset(v);
            }
        }
        if self.out.iter().flatten().any(|x| !x.is_finite()) {
            // Nothing upstream should do this; if it does, one step is lost and not the session.
            self.out = [[0.0; STEP]; 2];
            self.output.reset(v);
        }
        let mut loud = 0.0f32;
        for (peak, side) in self.peak.iter_mut().zip(&self.out) {
            let now = side.iter().fold(0.0f32, |p, x| p.max(x.abs()));
            loud = loud.max(now);
            *peak = now.max(*peak * self.peak_fall);
        }
        self.scope.write(&self.out);
        if sounding || loud > 1e-5 {
            self.quiet = 0;
        } else {
            self.quiet += STEP;
            if self.quiet as f64 > SLEEP * self.rate {
                self.sleep();
            }
        }
    }
}
