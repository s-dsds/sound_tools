//! Notes in, sound out.
//!
//! Sound is made in steps of [`STEP`] frames on a grid counted from the engine's own first frame. Whatever
//! happens between two grid lines counts from the next one, so at most a third of a millisecond late, and how
//! the host cuts the time into blocks changes nothing.
//!
//! A key has its own strings: played again they are struck again, moving as they are.
//!
//! Everything is allocated when the engine is made; after that nothing allocates, frees, waits or panics.

use crate::board::{Board, Pull};
use crate::halo::Halo;
use crate::params::{self, Values, COUNT, TABLE};
use crate::strings::STEP;
use crate::telemetry::{Tape, Telemetry};
use crate::voice::{Common, Voice};
use dsp_kit::filter::{one_pole_coef, OnePole};

/// Keys that can sound at once.
pub const KEYS: usize = 32;
/// With room for some that fade while others start.
const SLOTS: usize = KEYS + 8;
/// How soon knobs, wheel and pedal arrive, seconds.
const GLIDE: f64 = 0.010;

/// A note as the host names it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Note {
    pub key: u8,
    pub channel: u8,
    pub id: Option<u32>,
}

/// Which notes an event is about. What is not given matches all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Who {
    pub key: Option<u8>,
    pub channel: Option<u8>,
    pub id: Option<u32>,
}

impl Who {
    pub fn key(key: u8) -> Self {
        Self { key: Some(key), ..Self::default() }
    }

    pub fn is(&self, note: &Note) -> bool {
        self.key.is_none_or(|key| key == note.key)
            && self.channel.is_none_or(|channel| channel == note.channel)
            && (self.id.is_none() || note.id.is_none() || self.id == note.id)
    }
}

/// A change to a note while it sounds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Expression {
    /// Linear gain, 1 as played.
    Volume(f32),
    /// -1 left to 1 right.
    Pan(f32),
    /// Semitones.
    Tuning(f32),
}

pub struct Engine {
    rate: f64,
    /// The sound as set, and as it is just now.
    values: Values,
    live: Values,
    voices: Box<[Voice]>,
    order: u64,
    /// The pedal of the player, 0..=1; the parameter lifts the dampers too. Where it is, where it goes.
    pedal: [f32; 2],
    wheel: [f32; 2],
    board: Board,
    halo: Halo,
    lid: [OnePole; 2],
    lid_coef: f32,
    /// Volume, side against middle, highs, straight and through the board: in use, to glide from.
    mix: [f32; 5],
    glide: f32,
    out: [[f32; STEP]; 2],
    used: usize,
    asleep: bool,
    last: (u8, f32),
    peak: [f32; 2],
    tape: Tape,
}

fn unit(x: f32) -> f32 {
    if x.is_finite() { x.clamp(0.0, 1.0) } else { 0.0 }
}

fn from_db(db: f32) -> f32 {
    10f32.powf(0.05 * db)
}

impl Engine {
    pub fn new(sample_rate: f64) -> Self {
        let rate = if sample_rate.is_finite() { sample_rate.clamp(8000.0, 384_000.0) } else { 48_000.0 };
        let values = params::defaults();
        let mut engine = Self {
            rate,
            values,
            live: values,
            voices: (0..SLOTS).map(|_| Voice::new(rate)).collect(),
            order: 0,
            pedal: [0.0; 2],
            wheel: [0.0; 2],
            board: Board::new(rate),
            halo: Halo::new(rate),
            lid: [OnePole::default(); 2],
            lid_coef: one_pole_coef(1900.0, rate),
            mix: [0.0; 5],
            glide: (1.0 - (-(STEP as f64) / (GLIDE * rate)).exp()) as f32,
            out: [[0.0; STEP]; 2],
            used: STEP,
            asleep: true,
            last: (60, 0.0),
            peak: [0.0; 2],
            tape: Tape::new(),
        };
        engine.settle();
        engine
    }

    pub fn sample_rate(&self) -> f64 {
        self.rate
    }

    /// Everything as it was at the beginning, but for the parameters.
    pub fn reset(&mut self) {
        self.voices.iter_mut().for_each(Voice::stop);
        (self.order, self.pedal, self.wheel) = (0, [0.0; 2], [0.0; 2]);
        self.rest();
        self.used = STEP;
        self.peak = [0.0; 2];
        self.last = (60, 0.0);
        self.tape.clear();
        self.settle();
    }

    fn rest(&mut self) {
        self.board.clear();
        self.halo.clear();
        self.lid.iter_mut().for_each(OnePole::reset);
        self.out = [[0.0; STEP]; 2];
        self.asleep = true;
    }

    /// Takes over the parameters at once.
    fn settle(&mut self) {
        self.live = self.values;
        self.wheel[0] = self.wheel[1];
        self.pedal[0] = self.lifted();
        self.board.resize(f64::from(self.live[params::SIZE]));
        self.mix = self.mixed();
    }

    /// Where the pedal goes: the player's or the parameter's, whichever is further down.
    fn lifted(&self) -> f32 {
        self.pedal[1].max(self.values[params::PEDAL])
    }

    fn mixed(&self) -> [f32; 5] {
        let v = &self.live;
        let volume = if v[params::VOLUME] <= TABLE[params::VOLUME].spec.min { 0.0 } else { from_db(v[params::VOLUME]) };
        let lid = v[params::LID];
        let highs = from_db(if lid < 0.6 { -11.0 * (1.0 - lid / 0.6) } else { 4.0 * (lid - 0.6) / 0.4 });
        let board = v[params::BOARD];
        [volume, 2.0 * v[params::WIDTH], highs, (1.0 - board) / 0.65, board / 0.35]
    }

    // ---- parameters ---------------------------------------------------------------------------

    pub fn values(&self) -> &Values {
        &self.values
    }

    /// Sets one parameter by its index. Anything is allowed; it is brought into range.
    pub fn set_value(&mut self, index: usize, value: f32) {
        if let (Some(v), Some(p)) = (self.values.get_mut(index), TABLE.get(index)) {
            *v = p.spec.sanitize(value);
        }
    }

    pub fn set_values(&mut self, values: &Values) {
        for (i, v) in values.iter().enumerate() {
            self.set_value(i, *v);
        }
    }

    // ---- notes --------------------------------------------------------------------------------

    /// `velocity` in 0..=1. A key past 127 is ignored.
    pub fn note_on(&mut self, note: Note, velocity: f32) {
        if note.key > 127 {
            return;
        }
        if self.asleep {
            self.settle();
            self.asleep = false;
        }
        let velocity = unit(velocity);
        self.order += 1;
        self.last = (note.key, velocity);
        let same = self.voices.iter().position(|v| v.is_sounding() && !v.cut && v.note.key == note.key);
        let slot = same.unwrap_or_else(|| self.slot());
        // The knobs as they are set now, not as they glide: a program change comes with its notes.
        self.voices[slot].start(note, velocity, &self.values, self.order);
    }

    /// A free place, after cutting the softest key let go of, or else the softest, if too many sound.
    fn slot(&mut self) -> usize {
        while self.voices.iter().filter(|v| v.is_sounding() && !v.cut).count() >= KEYS {
            let going = self.voices.iter_mut().filter(|v| v.is_sounding() && !v.cut);
            match going.min_by(|a, b| (a.held, a.peak).partial_cmp(&(b.held, b.peak)).unwrap_or(std::cmp::Ordering::Equal)) {
                Some(voice) => voice.cut(),
                None => break,
            }
        }
        let free = self.voices.iter().position(|v| !v.is_sounding());
        free.unwrap_or_else(|| {
            let i = (0..SLOTS).min_by_key(|i| (!self.voices[*i].cut, self.voices[*i].stamp)).unwrap_or(0);
            self.voices[i].stop();
            i
        })
    }

    pub fn note_off(&mut self, who: Who) {
        self.voices.iter_mut().filter(|v| v.held && who.is(&v.note)).for_each(|v| v.release(&self.values));
    }

    /// Cuts notes at once.
    pub fn choke(&mut self, who: Who) {
        self.voices.iter_mut().filter(|v| v.is_sounding() && who.is(&v.note)).for_each(Voice::cut);
    }

    /// The pedal, 0..=1, on top of the parameter.
    pub fn pedal(&mut self, down: f32) {
        self.pedal[1] = unit(down);
    }

    /// Lets go of every key and of the pedal.
    pub fn all_notes_off(&mut self) {
        self.pedal[1] = 0.0;
        self.note_off(Who::default());
    }

    /// Silence within a few milliseconds.
    pub fn all_off(&mut self) {
        self.choke(Who::default());
        self.pedal[1] = 0.0;
        self.board.clear();
        self.halo.clear();
    }

    pub fn express(&mut self, who: Who, what: Expression) {
        for voice in self.voices.iter_mut().filter(|v| v.is_sounding() && who.is(&v.note)) {
            match what {
                Expression::Volume(g) if g.is_finite() => voice.express_gain(g.clamp(0.0, 4.0)),
                Expression::Pan(p) if p.is_finite() => voice.express_pan(p.clamp(-1.0, 1.0)),
                Expression::Tuning(s) if s.is_finite() => voice.express_tuning(s.clamp(-48.0, 48.0)),
                _ => {}
            }
        }
    }

    /// The pitch wheel, -1..=1 of its range.
    pub fn pitch_bend(&mut self, bend: f32) {
        self.wheel[1] = if bend.is_finite() { bend.clamp(-1.0, 1.0) } else { 0.0 };
    }

    // ---- sound --------------------------------------------------------------------------------

    /// Nothing sounds and nothing rings on.
    pub fn is_idle(&self) -> bool {
        self.asleep
    }

    /// Partials that sound now, of all keys; each is two modes.
    pub fn partials(&self) -> usize {
        self.voices.iter().map(Voice::awake).sum()
    }

    /// Renders the next frames over what `left` and `right` hold. If they differ in length, the
    /// shorter one counts.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let frames = left.len().min(right.len());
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
        self.tape.write(&left[..frames], &right[..frames]);
    }

    fn step(&mut self) {
        for i in 0..COUNT {
            let (from, to) = (self.live[i], self.values[i]);
            let spec = &TABLE[i].spec;
            let near = (to - from).abs() <= 1e-4 * (spec.max - spec.min).min(to.abs().max(1.0));
            self.live[i] = if near || spec.is_stepped() { to } else { from + self.glide * (to - from) };
        }
        let (down, wheel) = (self.lifted(), self.wheel[1]);
        for (x, to) in [(&mut self.pedal[0], down), (&mut self.wheel[0], wheel)] {
            *x = if (*x - to).abs() < 1e-3 { to } else { *x + self.glide * (to - *x) };
        }
        self.board.resize(f64::from(self.live[params::SIZE]));

        let common = Common {
            values: &self.live,
            bend: self.wheel[0] * self.live[params::BEND] + self.live[params::TUNE],
            pedal: self.pedal[0],
            rate: self.rate,
        };
        let mut straight = [[0.0f32; STEP]; 2];
        let mut pull = Pull::default();
        let [l, r] = &mut straight;
        for voice in self.voices.iter_mut().filter(|v| v.is_sounding()) {
            voice.render(&common, l, r, &mut pull);
        }
        let mut round = [[0.0f32; STEP]; 2];
        let [l, r] = &mut round;
        self.board.render(&pull, l, r);
        let all: [f32; STEP] = std::array::from_fn(|i| pull.places[0][i] + pull.places[1][i] + pull.places[2][i] + 0.05 * pull.knock[i]);
        // Half way down the dampers still hold most of them.
        let [l, r] = &mut straight;
        self.halo.render(&all, self.pedal[0].powi(2), 0.35 * self.live[params::RINGING], l, r);

        let to = self.mixed();
        let by = std::array::from_fn::<f32, 5, _>(|k| (to[k] - self.mix[k]) / STEP as f32);
        for i in 0..STEP {
            let [volume, side, highs, near, far] = std::array::from_fn(|k| self.mix[k] + by[k] * (i + 1) as f32);
            let x = [0, 1].map(|s| near * straight[s][i] + far * round[s][i]);
            let (middle, apart) = (0.5 * (x[0] + x[1]), 0.5 * side * (x[0] - x[1]));
            for (s, x) in [middle + apart, middle - apart].into_iter().enumerate() {
                let high = x - self.lid[s].low(self.lid_coef, x);
                self.out[s][i] = volume * (x + (highs - 1.0) * high);
            }
        }
        self.mix = to;
        if self.out.iter().flatten().any(|x| !x.is_finite()) {
            // Nothing upstream should do this; if it does, one step is lost and not the session.
            self.voices.iter_mut().for_each(Voice::stop);
            self.rest();
            return;
        }
        for (peak, side) in self.peak.iter_mut().zip(&self.out) {
            *peak = side.iter().fold(*peak, |m, x| m.max(x.abs()));
        }
        if self.board.is_silent() && self.halo.is_silent() && self.voices.iter().all(|v| !v.is_sounding()) {
            // What is left in the lid's filter is far under hearing.
            self.asleep = true;
            self.lid.iter_mut().for_each(OnePole::reset);
        }
    }

    /// The state of things, and the peaks since the last call.
    pub fn telemetry(&mut self) -> Telemetry {
        let mut t = Telemetry {
            partials: self.partials() as u16,
            strikes: self.order as u32,
            key: self.last.0,
            touch: self.last.1,
            pedal: self.pedal[0],
            peak: std::mem::take(&mut self.peak),
            scope: self.tape.scope(),
            ..Telemetry::default()
        };
        for voice in self.voices.iter().filter(|v| v.is_sounding()) {
            let (word, bit) = (usize::from(voice.note.key / 64), 1u64 << (voice.note.key % 64));
            t.voices += 1;
            t.keys[word] |= bit;
            if voice.held {
                t.held[word] |= bit;
            }
        }
        t
    }
}
