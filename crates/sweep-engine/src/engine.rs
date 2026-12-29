//! Notes in, sound out.
//!
//! Everything is allocated when the engine is made; after that nothing allocates, frees, waits or
//! panics. What comes out does not depend on how the caller cuts the time into blocks: notes start
//! at their frame, and all that is worked out now and then is worked out at frames counted from there
//! or by the engine itself. Each key plays one note at a time, and four keys sound together.

use crate::bus::Bus;
use crate::clock::{Clock, News, Song};
use crate::config::Config;
use crate::osc::prepare;
use crate::params::{self, index, on, Values, COUNT, LENGTH_BEATS, TABLE};
use crate::shape::{self, Direction};
use crate::telemetry::{Tape, Telemetry};
use crate::voice::{Common, State, Voice, Way, TICK};
use dsp_kit::oversample::Oversampler;

/// Notes that sound together.
const TOGETHER: usize = 4;
/// Room for them and for those that are just making room.
const SLOTS: usize = 8;
/// Semitones of the pitch wheel, each way.
const WHEEL: f64 = 2.0;
/// Seconds in which a note goes when another takes its place, and when the song is stopped or moved under it.
const CUT: f64 = 0.005;
const STOP: f64 = 0.05;
/// Seconds in which a parameter gets to its new value.
const EASE_SECONDS: f64 = 0.008;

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
    /// As they are to be, and as they are just now.
    wanted: Values,
    values: Values,
    moving: bool,
    ease: f32,
    config: Config,
    voices: [Voice; SLOTS],
    order: u64,
    /// -1..=1.
    wheel: f32,
    clock: Clock,
    /// Frames to the next look at the parameters.
    tick: usize,
    bus: Bus,
    peak: [f32; 2],
    tape: Tape,
}

impl Engine {
    /// Frames from a note to its sound, and from the beat a sound ends on to its silence.
    pub const LATENCY: usize = Oversampler::LATENCY;

    pub fn new(sample_rate: f64) -> Self {
        let rate = if sample_rate.is_finite() { sample_rate.clamp(8000.0, 384_000.0) } else { 48_000.0 };
        prepare();
        let values = params::defaults();
        let mut engine = Self {
            rate,
            wanted: values,
            values,
            moving: false,
            ease: (1.0 - (-(TICK as f64) / (EASE_SECONDS * rate)).exp()) as f32,
            config: Config::new(&values, rate),
            voices: std::array::from_fn(|_| Voice::new(rate)),
            order: 0,
            wheel: 0.0,
            clock: Clock::new(rate),
            tick: 0,
            bus: Bus::new(rate),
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
        (self.order, self.wheel, self.tick) = (0, 0.0, 0);
        self.clock = Clock::new(self.rate);
        self.peak = [0.0; 2];
        self.tape.clear();
        self.bus.clear();
        self.arrive();
    }

    /// Every value where it is to be.
    fn arrive(&mut self) {
        (self.values, self.moving) = (self.wanted, false);
        self.config = Config::new(&self.values, self.rate);
        self.bus.aim(&self.values);
        if self.bus.is_quiet() {
            self.bus.settle();
        }
    }

    // ---- parameters ---------------------------------------------------------------------------

    pub fn values(&self) -> &Values {
        &self.wanted
    }

    /// Sets one parameter by its index. Anything is allowed; it is brought into range. What sounds
    /// follows within a few milliseconds, but goes on in its direction and to its end; the next note
    /// has it from its start.
    pub fn set_value(&mut self, index: usize, value: f32) {
        if let (Some(v), Some(p)) = (self.wanted.get_mut(index), TABLE.get(index)) {
            let value = p.spec.sanitize(value);
            if *v != value {
                *v = value;
                self.moving = true;
                self.settle_new();
            }
        }
    }

    pub fn set_values(&mut self, values: &Values) {
        (0..COUNT).for_each(|i| self.set_value(i, values[i]));
    }

    /// A value that comes at the very frame of a note but behind it still counts for the note.
    fn settle_new(&mut self) {
        let new = |v: &Voice| v.state == State::On && v.is_new();
        if !self.voices.iter().any(new) {
            return;
        }
        if self.voices.iter().all(|v| v.state == State::Idle || v.is_new()) {
            self.arrive();
        }
        for i in 0..SLOTS {
            if new(&self.voices[i]) {
                self.voices[i].way = self.way();
            }
        }
    }

    /// The way of a note that begins now.
    fn way(&self) -> Way {
        let length = index(&self.wanted, params::LENGTH).min(LENGTH_BEATS.len() - 1);
        let start = self.clock.now();
        // On the grid of the song, if there is one.
        let offset = self.clock.offset().unwrap_or(0.0);
        let land = on(&self.wanted, params::LAND) && self.clock.offset().is_some();
        Way {
            direction: Direction::ALL[index(&self.wanted, params::DIRECTION).min(3)],
            start,
            end: shape::end_beat(start + offset, length, land) - offset,
            length: LENGTH_BEATS[length],
            seed: index(&self.wanted, params::SEED) as u64,
        }
    }

    // ---- the song -----------------------------------------------------------------------------

    /// Where the host's song is at the next frame. To be called before each [`process`](Self::process)
    /// while the song plays or its tempo changes.
    pub fn song(&mut self, song: Song) {
        match self.clock.hear(song) {
            News::None => {}
            // What was on its way to a beat of the song has lost it. Hits ring out.
            News::Stopped | News::Moved => {
                let rate = self.rate;
                self.voices.iter_mut().filter(|v| v.way.direction.is_timed()).for_each(|v| v.fade(STOP, rate));
            }
        }
    }

    // ---- notes --------------------------------------------------------------------------------

    /// `velocity` in 0..=1. A key past 127 is ignored.
    pub fn note_on(&mut self, note: Note, velocity: f32) {
        if note.key > 127 {
            return;
        }
        let velocity = if velocity.is_finite() { f64::from(velocity.clamp(0.0, 1.0)) } else { 0.0 };
        let rate = self.rate;
        // One that ends on this very frame is over: the note has the engine to itself.
        let (now, step) = (self.clock.now(), self.clock.step);
        self.voices.iter_mut().filter(|v| v.is_over(now + 0.5 * step, &self.config)).for_each(|v| v.state = State::Idle);
        let same = |v: &Voice| v.note.key == note.key && v.note.channel == note.channel;
        self.voices.iter_mut().filter(|v| same(v)).for_each(|v| v.fade(CUT, rate));
        if self.voices.iter().filter(|v| v.state == State::On).count() >= TOGETHER {
            if let Some(oldest) = self.voices.iter_mut().filter(|v| v.state == State::On).min_by_key(|v| v.order) {
                oldest.fade(CUT, rate);
            }
        }
        if self.voices.iter().all(|v| v.state == State::Idle) {
            self.arrive();
        }
        self.order += 1;
        let way = self.way();
        // With none free, the one that has been fading longest is gone all but for a hair.
        let rank = |v: &Voice| match v.state {
            State::Idle => 0,
            State::Fading => 1,
            State::On => 2,
        };
        let slot = (0..SLOTS).min_by_key(|i| (rank(&self.voices[*i]), self.voices[*i].order)).unwrap_or(0);
        self.voices[slot].start(note, velocity, self.order, way);
    }

    /// The key is up: what that means is a parameter.
    pub fn note_off(&mut self, who: Who) {
        if index(&self.wanted, params::KEY_UP) == 1 {
            self.release(|v| who.is(&v.note));
        }
    }

    fn release(&mut self, which: impl Fn(&Voice) -> bool) {
        let (rate, seconds) = (self.rate, f64::from(self.wanted[params::RELEASE]) / 1000.0);
        self.voices.iter_mut().filter(|v| v.state == State::On && which(v)).for_each(|v| v.fade(seconds, rate));
    }

    /// Cuts notes at once.
    pub fn choke(&mut self, who: Who) {
        let rate = self.rate;
        self.voices.iter_mut().filter(|v| who.is(&v.note)).for_each(|v| v.fade(CUT, rate));
    }

    /// Lets go of every key. What leads somewhere fades; a hit rings out.
    pub fn all_notes_off(&mut self) {
        self.release(|v| v.way.direction.is_timed());
    }

    /// Silence within a few milliseconds.
    pub fn all_off(&mut self) {
        self.choke(Who::default());
    }

    pub fn express(&mut self, who: Who, what: Expression) {
        for voice in self.voices.iter_mut().filter(|v| v.state == State::On && who.is(&v.note)) {
            match what {
                Expression::Volume(g) if g.is_finite() => voice.set_level(f64::from(g.clamp(0.0, 4.0))),
                Expression::Pan(p) if p.is_finite() => voice.set_pan(f64::from(p.clamp(-1.0, 1.0))),
                Expression::Tuning(s) if s.is_finite() => voice.set_tuning(f64::from(s.clamp(-120.0, 120.0))),
                _ => {}
            }
        }
    }

    /// The pitch wheel, -1..=1 of two semitones.
    pub fn pitch_bend(&mut self, bend: f32) {
        self.wheel = if bend.is_finite() { bend.clamp(-1.0, 1.0) } else { 0.0 };
    }

    // ---- sound --------------------------------------------------------------------------------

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
                self.follow();
            }
            let n = self.tick.min(frames - done);
            self.part(&mut left[done..done + n], &mut right[done..done + n]);
            self.clock.pass(n);
            self.tick -= n;
            done += n;
        }
    }

    /// The parameters go on towards what they are to be.
    fn follow(&mut self) {
        if !self.moving {
            return;
        }
        self.moving = false;
        for ((now, to), p) in self.values.iter_mut().zip(&self.wanted).zip(&TABLE) {
            if p.spec.is_stepped() || (*to - *now).abs() <= 1e-4 * (p.spec.max - p.spec.min).min(to.abs().max(1.0)) {
                *now = *to;
            } else {
                *now += self.ease * (*to - *now);
                self.moving = true;
            }
        }
        self.config = Config::new(&self.values, self.rate);
        self.bus.aim(&self.values);
    }

    fn part(&mut self, left: &mut [f32], right: &mut [f32]) {
        if self.is_idle() {
            left.fill(0.0);
            right.fill(0.0);
        } else {
            let frames = left.len();
            let (mut l, mut r) = ([0.0; TICK], [0.0; TICK]);
            let common = Common {
                rate: self.rate,
                clock: self.clock,
                wheel: f64::from(self.wheel) * WHEEL,
            };
            let mut sounding = false;
            for voice in self.voices.iter_mut().filter(|v| v.state != State::Idle) {
                sounding = true;
                voice.render(&common, &self.config, &mut l[..frames], &mut r[..frames]);
            }
            for i in 0..frames {
                if sounding && (l[i] != 0.0 || r[i] != 0.0 || self.voices.iter().any(|v| v.state != State::Idle)) {
                    self.bus.wake();
                }
                [left[i], right[i]] = self.bus.frame(l[i], r[i]);
                self.peak = [self.peak[0].max(left[i].abs()), self.peak[1].max(right[i].abs())];
            }
        }
        self.tape.write(left, right);
    }

    /// The state of things, and the peaks since the last call.
    pub fn telemetry(&mut self) -> Telemetry {
        let mut t = Telemetry { peak: std::mem::take(&mut self.peak), scope: self.tape.scope(), ..Telemetry::default() };
        if let Some(voice) = self.voices.iter().filter(|v| v.state == State::On).max_by_key(|v| v.order) {
            let beat = self.clock.now();
            t.key = Some(voice.note.key);
            t.progress = voice.progress(beat, &self.config, self.rate) as f32;
            t.beats_left = if voice.way.direction.is_timed() { (voice.way.end - beat).max(0.0) as f32 } else { 0.0 };
        }
        t
    }
}
