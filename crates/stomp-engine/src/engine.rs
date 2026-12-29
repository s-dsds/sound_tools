//! Notes in, sound out.
//!
//! Everything is allocated when the engine is made; after that nothing allocates, frees, waits or
//! panics. What comes out does not depend on how the caller cuts the time into blocks: notes start
//! at their frame, and all that is worked out now and then is worked out at frames counted by the
//! engine itself. One kick sounds at a time; the last one fades while the next begins.

use crate::bus::Bus;
use crate::config::Cut;
use crate::params::{self, on, Values, COUNT, TABLE};
use crate::telemetry::{Tape, Telemetry};
use crate::voice::{Common, State, Voice, TICK};
use dsp_kit::oversample::{ratio_for, Down};

/// Room for the kick and for those that are just making room for it.
const SLOTS: usize = 4;
/// Keys remembered while they are down.
const HELD: usize = 32;
/// Semitones of the pitch wheel, each way.
const WHEEL: f64 = 2.0;
/// Most steps of the high rate in a frame.
const MOST: usize = 8;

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
    ratio: usize,
    values: Values,
    cut: Cut,
    voices: [Voice; SLOTS],
    order: u64,
    held: [Note; HELD],
    held_count: usize,
    pedal: bool,
    /// -1..=1.
    wheel: f32,
    bpm: f64,
    /// Frames to the next look at the parameters.
    tick: usize,
    bus: Bus,
    peak: [f32; 2],
    tape: Tape,
}

impl Engine {
    /// Frames from a note to its sound.
    pub const LATENCY: usize = Down::LATENCY;

    pub fn new(sample_rate: f64) -> Self {
        let rate = if sample_rate.is_finite() { sample_rate.clamp(8000.0, 384_000.0) } else { 48_000.0 };
        Self::with_ratio(rate, ratio_for(rate))
    }

    /// For pictures: at a lower high rate than sound needs.
    pub(crate) fn with_ratio(rate: f64, ratio: usize) -> Self {
        let ratio = ratio.clamp(1, MOST);
        let mut engine = Self {
            rate,
            ratio,
            values: params::defaults(),
            cut: Cut::Out,
            voices: std::array::from_fn(|_| Voice::new()),
            order: 0,
            held: [Note::default(); HELD],
            held_count: 0,
            pedal: false,
            wheel: 0.0,
            bpm: 150.0,
            tick: 0,
            bus: Bus::new(rate, ratio),
            peak: [0.0; 2],
            tape: Tape::new(),
        };
        engine.reset();
        engine
    }

    pub fn sample_rate(&self) -> f64 {
        self.rate
    }

    /// Everything as it was at the beginning, but for the parameters.
    pub fn reset(&mut self) {
        self.voices.iter_mut().for_each(|v| v.state = State::Idle);
        (self.order, self.held_count, self.pedal, self.wheel, self.tick) = (0, 0, false, 0.0, 0);
        self.peak = [0.0; 2];
        self.tape.clear();
        self.bus.aim(&self.values, self.cut);
        self.bus.aim_pan(0.0);
        self.bus.settle();
    }

    // ---- parameters ---------------------------------------------------------------------------

    pub fn values(&self) -> &Values {
        &self.values
    }

    /// Sets one parameter by its index. Anything is allowed; it is brought into range. What sounds
    /// follows within a few milliseconds, the next kick has it from its start.
    pub fn set_value(&mut self, index: usize, value: f32) {
        if let (Some(v), Some(p)) = (self.values.get_mut(index), TABLE.get(index)) {
            let value = p.spec.sanitize(value);
            if *v != value {
                *v = value;
                self.voices.iter_mut().for_each(|voice| voice.set_value(index, value));
                self.bus.aim(&self.values, self.cut);
            }
        }
    }

    pub fn set_values(&mut self, values: &Values) {
        (0..COUNT).for_each(|i| self.set_value(i, values[i]));
    }

    /// How far along the chain is heard.
    pub fn listen(&mut self, cut: Cut) {
        if self.cut != cut {
            self.cut = cut;
            self.bus.aim(&self.values, cut);
        }
    }

    /// The host's tempo.
    pub fn tempo(&mut self, bpm: f64) {
        if bpm.is_finite() && bpm > 0.0 {
            self.bpm = bpm.clamp(10.0, 999.0);
        }
    }

    // ---- notes --------------------------------------------------------------------------------

    /// `velocity` in 0..=1. A key past 127 is ignored.
    pub fn note_on(&mut self, note: Note, velocity: f32) {
        if note.key > 127 {
            return;
        }
        let velocity = if velocity.is_finite() { velocity.clamp(0.0, 1.0) } else { 0.0 };
        self.forget(|n| n.key == note.key && n.channel == note.channel);
        let tied = self.held_count > 0;
        self.remember(note);
        let common = self.common();
        let slides = tied && params::index(&self.values, params::TIED_MODE) == 0 && !on(&self.values, params::ONE_SHOT);
        let glide = self.glide();
        if let Some(voice) = self.voices.iter_mut().find(|v| slides && v.state == State::Down && !v.is_one_shot()) {
            voice.slide_to(note, Some(velocity), glide, &common);
            return;
        }
        self.voices.iter_mut().for_each(Voice::cut);
        self.bus.aim_pan(0.0);
        if self.is_idle() {
            self.bus.settle();
        }
        self.order += 1;
        // With none free, the one that has been fading longest is gone all but for a hair.
        let slot = (0..SLOTS).min_by_key(|i| (self.voices[*i].state != State::Idle, self.voices[*i].order)).unwrap_or(0);
        self.voices[slot].start(note, velocity, self.order, &self.values, &common);
    }

    fn glide(&self) -> f64 {
        f64::from(self.values[params::GLIDE]) / 1000.0
    }

    pub fn note_off(&mut self, who: Who) {
        self.forget(|n| who.is(n));
        // The kick goes back to the key that is still down.
        let slides = params::index(&self.values, params::TIED_MODE) == 0;
        let back = self.held[..self.held_count].last().copied().filter(|_| slides);
        let (common, glide, pedal) = (self.common(), self.glide(), self.pedal);
        for voice in self.voices.iter_mut().filter(|v| v.state == State::Down && !v.is_one_shot() && who.is(&v.note)) {
            match back {
                Some(note) => voice.slide_to(note, None, glide, &common),
                None if pedal => voice.pedalled = true,
                None => voice.release(),
            }
        }
    }

    /// Cuts notes at once.
    pub fn choke(&mut self, who: Who) {
        self.forget(|n| who.is(n));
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
        self.held_count = 0;
        self.voices.iter_mut().filter(|v| !v.is_one_shot()).for_each(Voice::release);
    }

    /// Silence within a few milliseconds.
    pub fn all_off(&mut self) {
        self.choke(Who::default());
    }

    pub fn express(&mut self, who: Who, what: Expression) {
        for voice in self.voices.iter_mut().filter(|v| v.sounds() && who.is(&v.note)) {
            match what {
                Expression::Volume(g) if g.is_finite() => voice.set_level(g.clamp(0.0, 4.0)),
                Expression::Pan(p) if p.is_finite() => self.bus.aim_pan(f64::from(p.clamp(-1.0, 1.0))),
                Expression::Tuning(s) if s.is_finite() => voice.set_tuning(s.clamp(-120.0, 120.0)),
                _ => {}
            }
        }
    }

    /// The pitch wheel, -1..=1 of two semitones.
    pub fn pitch_bend(&mut self, bend: f32) {
        self.wheel = if bend.is_finite() { bend.clamp(-1.0, 1.0) } else { 0.0 };
    }

    fn remember(&mut self, note: Note) {
        if self.held_count == HELD {
            self.held.copy_within(1.., 0);
            self.held_count -= 1;
        }
        self.held[self.held_count] = note;
        self.held_count += 1;
    }

    fn forget(&mut self, gone: impl Fn(&Note) -> bool) {
        let mut kept = 0;
        for i in 0..self.held_count {
            if !gone(&self.held[i]) {
                self.held[kept] = self.held[i];
                kept += 1;
            }
        }
        self.held_count = kept;
    }

    // ---- sound --------------------------------------------------------------------------------

    fn common(&self) -> Common {
        Common { rate: self.rate, ratio: self.ratio, bpm: self.bpm, wheel: f64::from(self.wheel) * WHEEL, cut: self.cut }
    }

    /// Nothing sounds and nothing rings on.
    pub fn is_idle(&self) -> bool {
        self.bus.is_quiet() && self.voices.iter().all(|v| v.state == State::Idle)
    }

    /// Renders the next frames over what `left` and `right` hold. If they differ in length, the
    /// shorter one counts.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let frames = left.len().min(right.len());
        let mut done = 0;
        while done < frames {
            if self.tick == 0 {
                self.tick = TICK;
                let common = self.common();
                self.voices.iter_mut().for_each(|v| v.look(&common));
            }
            let n = self.tick.min(frames - done);
            self.part(&mut left[done..done + n], &mut right[done..done + n]);
            self.tick -= n;
            done += n;
        }
    }

    fn part(&mut self, left: &mut [f32], right: &mut [f32]) {
        if self.is_idle() {
            left.fill(0.0);
            right.fill(0.0);
        } else {
            let steps = left.len() * self.ratio;
            let (mut main, mut tail) = ([0.0; TICK * MOST], [0.0; TICK * MOST]);
            let common = self.common();
            let mut sounding = 0;
            for voice in self.voices.iter_mut().filter(|v| v.state != State::Idle) {
                sounding = sounding.max(voice.render(&common, &mut main[..steps], &mut tail[..steps]));
            }
            let parts = main[..steps].chunks_exact_mut(self.ratio).zip(tail[..steps].chunks_exact_mut(self.ratio));
            for (i, ((l, r), (main, tail))) in left.iter_mut().zip(right.iter_mut()).zip(parts).enumerate() {
                if i < sounding {
                    self.bus.wake();
                }
                [*l, *r] = self.bus.frame(main, tail);
                self.peak = [self.peak[0].max(l.abs()), self.peak[1].max(r.abs())];
            }
        }
        self.tape.write(left, right);
    }

    /// The state of things, and the peaks since the last call.
    pub fn telemetry(&mut self) -> Telemetry {
        let mut t = Telemetry { peak: std::mem::take(&mut self.peak), scope: self.tape.scope(), ..Telemetry::default() };
        if let Some(voice) = self.voices.iter().filter(|v| v.sounds()).max_by_key(|v| v.order) {
            let (ms, scream) = voice.report(self.rate);
            (t.key, t.ms, t.scream) = (Some(voice.note.key), ms, scream);
        }
        t
    }
}
