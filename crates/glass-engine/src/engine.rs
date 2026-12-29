//! Notes in, sound out.
//!
//! Everything is allocated when the engine is made; after that nothing allocates, frees, waits or
//! panics. What comes out does not depend on how the caller cuts the time into blocks: notes start
//! at their frame, and all that is worked out now and then is worked out at frames counted by the
//! engine itself.

use crate::halve::{self, Halver};
use crate::params::{self, Values, COUNT, TABLE};
use crate::sine::sine;
use crate::telemetry::{Tape, Telemetry};
use crate::voice::{Common, Plan, State, Voice, TICK};
use dsp_kit::filter::DcBlocker;

/// Most notes sounding at once.
pub const VOICES: usize = 16;
/// Room for them and for the ones that are just being cut.
const SLOTS: usize = 2 * VOICES;
/// Samples of the inner rate the voices play at once at most.
const SPAN: usize = 8 * TICK;
/// An operator at 0 dB comes out at this level.
const LEVEL: f32 = 0.2;
/// Highest frequency that is heard: nothing may fold back to under it.
const HEARD: f64 = 20_500.0;
/// Once the notes are over, the rest is done when it stays under this: 160 dB down.
const NOTHING: f32 = 1e-8;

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
    Pressure(f32),
    Brightness(f32),
}

pub struct Engine {
    rate: f64,
    over: usize,
    /// The sound as set, and as it is just now: it follows within a few milliseconds.
    values: Values,
    live: Values,
    moving: bool,
    plan: Plan,
    voices: Box<[Voice]>,
    order: u64,
    pedal: bool,
    /// -1..=1.
    wheel_bend: f32,
    wheel: f32,
    pressure: f32,
    /// Turns of the tremolo, the same for all notes.
    turn: f64,
    /// Frames to the next look at the parameters.
    tick: usize,
    /// Frames since anything came out, and whether nothing will before the next note.
    since: usize,
    done: bool,
    halvers: [Halver; 2],
    dc: [DcBlocker; 2],
    /// Of the left and right side, with the tremolo in them.
    gain: [f32; 2],
    gain_step: [f32; 2],
    peak: [f32; 2],
    tape: Tape,
}

impl Engine {
    pub fn new(sample_rate: f64) -> Self {
        let rate = if sample_rate.is_finite() { sample_rate.clamp(8000.0, 384_000.0) } else { 48_000.0 };
        let values = params::defaults();
        let mut engine = Self {
            rate,
            // Twice the usual rates; the high ones have room enough of their own.
            over: if rate >= 88_200.0 { 1 } else { 2 },
            values,
            live: values,
            moving: false,
            plan: Plan::new(&values, 1),
            voices: (0..SLOTS).map(|_| Voice::new()).collect(),
            order: 0,
            pedal: false,
            wheel_bend: 0.0,
            wheel: 0.0,
            pressure: 0.0,
            turn: 0.0,
            tick: 0,
            since: 0,
            done: true,
            halvers: Default::default(),
            dc: [DcBlocker::new(4.0, rate); 2],
            gain: [0.0; 2],
            gain_step: [0.0; 2],
            peak: [0.0; 2],
            tape: Tape::new(),
        };
        engine.reset();
        engine
    }

    pub fn sample_rate(&self) -> f64 {
        self.rate
    }

    /// Frames from a note to its first sound: the way back from twice the rate.
    pub fn latency(&self) -> usize {
        if self.over == 2 { halve::LATE } else { 0 }
    }

    /// Everything as it was at the beginning, but for the parameters.
    pub fn reset(&mut self) {
        self.voices.iter_mut().for_each(Voice::stop);
        self.order = 0;
        (self.pedal, self.wheel_bend, self.wheel, self.pressure) = (false, 0.0, 0.0, 0.0);
        (self.turn, self.tick) = (0.0, 0);
        self.quiet();
        self.peak = [0.0; 2];
        self.tape.clear();
        self.settle();
    }

    /// Nothing rings on.
    fn quiet(&mut self) {
        self.halvers.iter_mut().for_each(Halver::reset);
        self.dc.iter_mut().for_each(DcBlocker::reset);
        (self.done, self.since) = (true, 0);
    }

    /// Takes over the parameters at once.
    fn settle(&mut self) {
        self.live = self.values;
        self.moving = false;
        self.plan = Plan::new(&self.live, self.plan.version + 1);
        self.gain = self.gains();
        self.gain_step = [0.0; 2];
    }

    /// The volume with the tremolo at its place.
    fn gains(&self) -> [f32; 2] {
        let db = self.live[params::VOLUME];
        if db <= TABLE[params::VOLUME].spec.min {
            return [0.0; 2];
        }
        let volume = LEVEL * 10f32.powf(db / 20.0);
        let half = self.live[params::TREMOLO_ANGLE] * self.live[params::WIDTH] / 720.0;
        // It begins at its loudest.
        [half, -half].map(|by| volume * (1.0 - self.live[params::TREMOLO] * (0.5 - 0.5 * sine(self.turn as f32 + 0.25 + by))))
    }

    // ---- parameters ---------------------------------------------------------------------------

    pub fn values(&self) -> &Values {
        &self.values
    }

    /// Sets one parameter by its index. Anything is allowed; it is brought into range.
    pub fn set_value(&mut self, index: usize, value: f32) {
        if let (Some(v), Some(p)) = (self.values.get_mut(index), TABLE.get(index)) {
            let value = p.spec.sanitize(value);
            if *v != value {
                *v = value;
                self.moving = true;
            }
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
        if self.is_idle() {
            // The first note after a rest finds the tremolo at its beginning, wherever it falls.
            self.turn = 0.0;
            self.tick = 0;
            self.settle();
        } else if self.moving {
            // What was set just before the note counts for it: its algorithm, its unison.
            (0..COUNT).filter(|i| TABLE[*i].spec.is_stepped()).for_each(|i| self.live[i] = self.values[i]);
            self.plan = Plan::new(&self.live, self.plan.version + 1);
        }
        let velocity = if velocity.is_finite() { velocity.clamp(0.0, 1.0) } else { 0.0 };
        let again = |n: &Note| n.key == note.key && n.channel == note.channel;
        self.voices.iter_mut().filter(|v| again(&v.note)).for_each(Voice::release);
        self.order += 1;
        let slot = self.slot();
        self.voices[slot].start(note, velocity, self.order, &self.plan);
        self.done = false;
    }

    /// A free place, after cutting the oldest note if too many sound.
    fn slot(&mut self) -> usize {
        if self.voices.iter().filter(|v| v.is_sounding()).count() >= VOICES {
            // Those already let go first.
            let oldest = self.voices.iter_mut().filter(|v| v.is_sounding()).min_by_key(|v| (v.state == State::Down, v.order));
            if let Some(voice) = oldest {
                voice.cut();
            }
        }
        let free = self.voices.iter().position(|v| v.state == State::Idle);
        // With none free, the one that has been dying longest is gone all but for a hair.
        free.or_else(|| (0..SLOTS).filter(|i| self.voices[*i].state == State::Dying).min_by_key(|i| self.voices[*i].order)).unwrap_or(0)
    }

    pub fn note_off(&mut self, who: Who) {
        let pedal = self.pedal;
        for voice in self.voices.iter_mut().filter(|v| v.state == State::Down && who.is(&v.note)) {
            if pedal {
                voice.pedalled = true;
            } else {
                voice.release();
            }
        }
    }

    /// Cuts notes at once.
    pub fn choke(&mut self, who: Who) {
        self.voices.iter_mut().filter(|v| who.is(&v.note)).for_each(Voice::cut);
    }

    pub fn pedal(&mut self, down: bool) {
        self.pedal = down;
        if !down {
            self.voices.iter_mut().filter(|v| v.pedalled).for_each(Voice::release);
        }
    }

    /// Lets go of every key, whatever the pedal says.
    pub fn all_notes_off(&mut self) {
        self.voices.iter_mut().for_each(Voice::release);
    }

    /// Silence within a few milliseconds.
    pub fn all_off(&mut self) {
        self.choke(Who::default());
    }

    pub fn express(&mut self, who: Who, what: Expression) {
        for voice in self.voices.iter_mut().filter(|v| v.is_sounding() && who.is(&v.note)) {
            let t = &mut voice.touch;
            match what {
                Expression::Volume(g) if g.is_finite() => t.gain = g.clamp(0.0, 4.0),
                Expression::Pan(p) if p.is_finite() => t.pan = p.clamp(-1.0, 1.0),
                Expression::Tuning(s) if s.is_finite() => t.tuning = s.clamp(-120.0, 120.0),
                Expression::Pressure(p) if p.is_finite() => t.pressure = p.clamp(0.0, 1.0),
                Expression::Brightness(b) if b.is_finite() => t.brightness = b.clamp(0.0, 1.0),
                _ => continue,
            }
        }
    }

    /// The pitch wheel, -1..=1 of its range.
    pub fn pitch_bend(&mut self, bend: f32) {
        self.wheel_bend = if bend.is_finite() { bend.clamp(-1.0, 1.0) } else { 0.0 };
    }

    pub fn mod_wheel(&mut self, value: f32) {
        self.wheel = if value.is_finite() { value.clamp(0.0, 1.0) } else { 0.0 };
    }

    /// Pressure on all notes.
    pub fn pressure(&mut self, value: f32) {
        self.pressure = if value.is_finite() { value.clamp(0.0, 1.0) } else { 0.0 };
    }

    // ---- sound --------------------------------------------------------------------------------

    /// Nothing sounds and nothing rings on.
    pub fn is_idle(&self) -> bool {
        self.done
    }

    /// Everything that is looked at once every tick.
    fn look(&mut self, frames: usize) {
        if self.moving {
            // A millisecond and a half: no steps to be heard, and in time for the note.
            let ease = 1.0 - (-(frames as f32) / (0.0015 * self.rate as f32)).exp();
            self.moving = false;
            for i in 0..COUNT {
                let (from, to) = (self.live[i], self.values[i]);
                let spec = &TABLE[i].spec;
                let near = (to - from).abs() <= 1e-4 * (spec.max - spec.min).min(to.abs().max(1.0));
                self.live[i] = if near || spec.is_stepped() { to } else { from + ease * (to - from) };
                self.moving |= self.live[i] != to;
            }
            self.plan = Plan::new(&self.live, self.plan.version + 1);
        }
        self.turn = (self.turn + f64::from(self.live[params::TREMOLO_SPEED]) * frames as f64 / self.rate).fract();
        let to = self.gains();
        self.gain_step = std::array::from_fn(|side| (to[side] - self.gain[side]) / frames as f32);
    }

    /// Renders the next frames over what `left` and `right` hold. If they differ in length, the
    /// shorter one counts.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let frames = left.len().min(right.len());
        let tick = TICK / self.over;
        let mut done = 0;
        while done < frames {
            if self.done {
                // Nothing moves in silence: the next note finds everything as it was set.
                left[done..frames].fill(0.0);
                right[done..frames].fill(0.0);
                self.tape.write(&left[done..frames], &right[done..frames]);
                return;
            }
            if self.tick == 0 {
                self.look(tick);
                self.tick = tick;
            }
            // While the sound stands still the voices need not wait for the next look.
            let n = (if self.moving { self.tick } else { SPAN / self.over }).min(frames - done);
            self.part(&mut left[done..done + n], &mut right[done..done + n]);
            done += n;
        }
    }

    fn part(&mut self, left: &mut [f32], right: &mut [f32]) {
        let steps = left.len() * self.over;
        let (mut l, mut r) = ([0.0f32; SPAN], [0.0f32; SPAN]);
        let rate = self.rate * self.over as f64;
        let common = Common {
            plan: &self.plan,
            rate,
            ceiling: (rate - HEARD.min(0.46 * self.rate)) as f32,
            bend: self.wheel_bend * self.live[params::BEND],
            wheel: self.wheel.max(self.pressure),
        };
        for voice in self.voices.iter_mut().filter(|v| v.state != State::Idle) {
            voice.render(&common, &mut l[..steps], &mut r[..steps]);
        }
        let mut done = 0;
        while done < left.len() {
            if self.tick == 0 {
                self.look(TICK / self.over);
                self.tick = TICK / self.over;
            }
            let n = self.tick.min(left.len() - done);
            let mut since = [self.since; 2];
            for (side, (bus, out)) in [(&l, &mut *left), (&r, &mut *right)].into_iter().enumerate() {
                for (i, y) in out[done..done + n].iter_mut().enumerate() {
                    let i = done + i;
                    let x = if self.over == 2 { self.halvers[side].next([bus[2 * i], bus[2 * i + 1]]) } else { bus[i] };
                    let x = self.dc[side].tick(x);
                    since[side] = if x.abs() > NOTHING { 0 } else { since[side] + 1 };
                    self.gain[side] += self.gain_step[side];
                    *y = x * self.gain[side];
                    self.peak[side] = self.peak[side].max(y.abs());
                }
            }
            self.since = since[0].min(since[1]);
            self.tick -= n;
            done += n;
            // Only where a tick ends, so that it is the same frame however the time is cut.
            if self.tick == 0 && self.since > halve::LEN && self.voices.iter().all(|v| v.state == State::Idle) {
                self.quiet();
                left[done..].fill(0.0);
                right[done..].fill(0.0);
                break;
            }
        }
        self.tape.write(left, right);
    }

    /// The state of things, and the peaks since the last call.
    pub fn telemetry(&mut self) -> Telemetry {
        let mut t = Telemetry { peak: std::mem::take(&mut self.peak), scope: self.tape.scope(), ..Telemetry::default() };
        let mut newest = 0;
        for voice in self.voices.iter().filter(|v| v.is_sounding()) {
            t.voices += 1;
            t.keys[usize::from(voice.note.key / 64)] |= 1 << (voice.note.key % 64);
            if voice.order > newest {
                newest = voice.order;
                t.ops = voice.levels();
            }
        }
        t
    }
}
