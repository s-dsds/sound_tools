//! Notes in, sound out.
//!
//! Everything is allocated when the engine is made; after that nothing allocates, frees, waits or
//! panics. What comes out does not depend on how the caller cuts the time into blocks: notes start
//! at their frame, and all that is worked out now and then is worked out at frames counted by the
//! engine itself.

use crate::chord::{self, Chord};
use crate::drive::{self, Change, Clean, Drive};
use crate::ensemble::Ensemble;
use crate::finish::{Air, LowCut};
use crate::half::Halver;
use crate::osc::{self, SPAN};
use crate::params::{self, on, Values, COUNT, LFOS, TABLE};
use crate::shape::{Glide, LfoShape, Turns};
use crate::telemetry::{Tape, Telemetry};
use crate::voice::{Common, Out, Start, State, Voice, TICK};
use dsp_kit::filter::DcBlocker;

/// Most notes sounding at once; a chord takes one for each of its notes.
pub const VOICES: usize = 16;
/// Room for them and for the ones that are just being cut.
const SLOTS: usize = 2 * VOICES;
/// Keys remembered while they are down.
const HELD: usize = 32;
/// A single wave at full level comes out at this level.
const LEVEL: f32 = 0.22;
/// Seconds the ensemble goes on after the last note.
const TAIL: f64 = 0.1;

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
    voices: Box<[Voice]>,
    order: u64,
    seed: u32,
    held: [Note; HELD],
    held_count: usize,
    /// Where each note of the chord was last.
    last: [Option<f32>; chord::NOTES],
    pedal: bool,
    /// -1..=1.
    wheel_bend: f32,
    wheel: f32,
    pressure: f32,
    bpm: f64,
    /// The song's position in beats, if it is running, and frames since that was said.
    beat: Option<f64>,
    since_beat: usize,
    free: [f64; LFOS],
    turns: [Turns; LFOS],
    /// Frames to the next look at the parameters.
    tick: usize,
    /// Frames of silence before the ensemble is done.
    tail: usize,
    drives: [Drive; 2],
    cleans: [Clean; 2],
    quality: Change,
    halvers: [Halver; 2],
    dc: [DcBlocker; 2],
    low_cut: LowCut,
    ensemble: Ensemble,
    air: Air,
    gain: f32,
    gain_step: f32,
    peak: [f32; 2],
    tape: Tape,
}

impl Engine {
    pub fn new(sample_rate: f64) -> Self {
        osc::prepare();
        let rate = if sample_rate.is_finite() { sample_rate.clamp(8000.0, 384_000.0) } else { 48_000.0 };
        let values = params::defaults();
        // Twice the usual rates; the high ones have room enough of their own.
        let over = if rate > 80_000.0 { 1 } else { 2 };
        let fast = rate * over as f64;
        let mut engine = Self {
            rate,
            over,
            values,
            live: values,
            moving: false,
            voices: (0..SLOTS).map(|_| Voice::new(fast)).collect(),
            order: 0,
            seed: 0x1234_5678,
            held: [Note::default(); HELD],
            held_count: 0,
            last: [None; chord::NOTES],
            pedal: false,
            wheel_bend: 0.0,
            wheel: 0.0,
            pressure: 0.0,
            bpm: 120.0,
            beat: None,
            since_beat: 0,
            free: [0.0; LFOS],
            turns: [Turns(0.0); LFOS],
            tick: 0,
            tail: 0,
            drives: Default::default(),
            cleans: [Clean::new(fast), Clean::new(fast)],
            quality: Change::default(),
            halvers: Default::default(),
            dc: [DcBlocker::new(8.0, rate); 2],
            low_cut: LowCut::default(),
            ensemble: Ensemble::new(rate),
            air: Air::default(),
            gain: 0.0,
            gain_step: 0.0,
            peak: [0.0; 2],
            tape: Tape::new(),
        };
        engine.reset();
        engine
    }

    pub fn sample_rate(&self) -> f64 {
        self.rate
    }

    /// Frames by which everything comes late: some while the clean distortion is at work, else none.
    /// Follows [`Engine::values`].
    pub fn latency(&self) -> usize {
        let clean = params::index(&self.values, params::DIST_QUALITY) == 1 && params::index(&self.values, params::DIST) != 0;
        if clean { Clean::WHOLE / self.over } else { 0 }
    }

    /// Everything as it was at the beginning, but for the parameters.
    pub fn reset(&mut self) {
        self.voices.iter_mut().for_each(Voice::stop);
        (self.order, self.seed, self.held_count) = (0, 0x1234_5678, 0);
        self.last = [None; chord::NOTES];
        (self.pedal, self.wheel_bend, self.wheel, self.pressure) = (false, 0.0, 0.0, 0.0);
        (self.beat, self.since_beat, self.free, self.tick, self.tail) = (None, 0, [0.0; LFOS], 0, 0);
        self.drives = Default::default();
        self.cleans.iter_mut().for_each(Clean::reset);
        self.air.reset();
        self.halvers.iter_mut().for_each(Halver::reset);
        self.dc.iter_mut().for_each(DcBlocker::reset);
        self.ensemble.reset();
        self.peak = [0.0; 2];
        self.tape.clear();
        self.settle();
    }

    /// Takes over the parameters at once.
    fn settle(&mut self) {
        self.live = self.values;
        self.moving = false;
        self.gain = self.volume();
        self.gain_step = 0.0;
        let clean = params::index(&self.live, params::DIST_QUALITY) == 1;
        self.quality.aim(clean, self.rate * self.over as f64, true);
        self.ensemble.settle(&self.live);
        self.low_cut.settle(&self.live);
    }

    fn volume(&self) -> f32 {
        let db = self.live[params::VOLUME];
        if db <= TABLE[params::VOLUME].spec.min {
            0.0
        } else {
            LEVEL * 10f32.powf(db / 20.0)
        }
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

    /// The host's tempo, and the song's position in beats at the next frame while it runs.
    pub fn transport(&mut self, bpm: f64, beat: Option<f64>) {
        if bpm.is_finite() && bpm > 0.0 {
            self.bpm = bpm.clamp(10.0, 999.0);
        }
        self.beat = beat.filter(|b| b.is_finite());
        self.since_beat = 0;
    }

    // ---- notes --------------------------------------------------------------------------------

    /// `velocity` in 0..=1. A key past 127 is ignored.
    pub fn note_on(&mut self, note: Note, velocity: f32) {
        if note.key > 127 {
            return;
        }
        if self.moving && self.is_idle() {
            self.settle();
        } else if self.moving {
            // What was set just before the note counts for it: its chord, its mode.
            for i in (0..COUNT).filter(|i| TABLE[*i].spec.is_stepped()) {
                self.live[i] = self.values[i];
            }
        }
        let velocity = if velocity.is_finite() { velocity.clamp(0.0, 1.0) } else { 0.0 };
        let v = self.live;
        let mode = params::index(&v, params::MODE);
        let again = |n: &Note| n.key == note.key && n.channel == note.channel;
        self.forget(again);
        let tied = self.held_count > 0;
        self.remember(note);
        let time = if tied || !on(&v, params::GLIDE_TIED) { self.values[params::GLIDE] } else { 0.0 };

        let sounding = |voice: &Voice| voice.state == State::Down;
        if mode == 2 && tied && self.voices.iter().any(sounding) {
            self.voices.iter_mut().filter(|v| sounding(v)).for_each(|voice| voice.retarget(note, time));
            return;
        }
        // Where the pitch is now: a glide can begin in the middle of another.
        let mut newest = [0; chord::NOTES];
        for voice in self.voices.iter().filter(|v| v.is_sounding() && v.order > 0) {
            if voice.order > newest[voice.part] {
                newest[voice.part] = voice.order;
                self.last[voice.part] = Some(voice.glide.now());
            }
        }
        for voice in self.voices.iter_mut() {
            if mode != 0 {
                voice.cut();
            } else if voice.state == State::Down && again(&voice.note) {
                voice.release(&v);
            }
        }
        for (part, add) in Chord::of(&v).notes().iter().copied().enumerate() {
            self.order += 1;
            self.seed = self.seed.wrapping_mul(0x5bd1_e995).wrapping_add(0x3c6e_f35f);
            let to = f32::from(note.key) + f32::from(add);
            let from = self.last[part].unwrap_or(to);
            self.last[part] = Some(to);
            let start = Start { note, part, add, velocity, glide: Glide::between(from, to, time), seed: self.seed, order: self.order };
            let common = self.common(&v);
            let slot = self.slot();
            self.voices[slot].start(start, &common);
        }
        self.tail = (TAIL * self.rate) as usize;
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
        self.forget(|n| who.is(n));
        let v = self.live;
        let one = params::index(&v, params::MODE) != 0;
        let back = self.held[..self.held_count].last().copied().filter(|_| one);
        let pedal = self.pedal;
        for voice in self.voices.iter_mut().filter(|v| v.state == State::Down && who.is(&v.note)) {
            match back {
                // One voice goes back to the key that is still down.
                Some(note) => voice.retarget(note, v[params::GLIDE]),
                None if pedal => voice.pedalled = true,
                None => voice.release(&v),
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
            let v = self.live;
            self.voices.iter_mut().filter(|v| v.pedalled).for_each(|voice| voice.release(&v));
        }
    }

    /// Lets go of every key, whatever the pedal says.
    pub fn all_notes_off(&mut self) {
        self.held_count = 0;
        let v = self.live;
        self.voices.iter_mut().for_each(|voice| voice.release(&v));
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
            voice.interrupt();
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

    fn common<'a>(&self, values: &'a Values) -> Common<'a> {
        Common {
            values,
            rate: self.rate,
            over: self.over,
            bpm: self.bpm,
            bend: self.wheel_bend * values[params::BEND],
            wheel: self.wheel,
            pressure: self.pressure,
            turns: self.turns,
        }
    }

    /// Nothing sounds and nothing rings on.
    pub fn is_idle(&self) -> bool {
        self.tail == 0 && self.voices.iter().all(|v| v.state == State::Idle)
    }

    /// Everything that is looked at once every [`TICK`] frames.
    fn look(&mut self) {
        if self.moving {
            // A millisecond and a half: no steps to be heard, and in time for the note.
            let ease = 1.0 - (-(TICK as f32) / (0.0015 * self.rate as f32)).exp();
            self.moving = false;
            for i in 0..COUNT {
                let (from, to) = (self.live[i], self.values[i]);
                let spec = &TABLE[i].spec;
                let near = (to - from).abs() <= 1e-4 * (spec.max - spec.min).min(to.abs().max(1.0));
                self.live[i] = if near || spec.is_stepped() { to } else { from + ease * (to - from) };
                self.moving |= self.live[i] != to;
            }
        }
        self.gain_step = (self.volume() - self.gain) / TICK as f32;
        let beat = self.beat.map(|b| b + self.since_beat as f64 * self.bpm / 60.0 / self.rate);
        for n in 0..LFOS {
            let shape = LfoShape::of(&self.live, n);
            let hz = shape.hz(self.bpm);
            self.turns[n] = match (shape.mode, beat) {
                (2, Some(beat)) => Turns(beat * 60.0 / self.bpm * hz),
                _ => Turns(self.free[n]),
            };
            self.free[n] += hz * TICK as f64 / self.rate;
        }
        if self.voices.iter().any(|v| v.state != State::Idle) {
            self.tail = (TAIL * self.rate) as usize;
        } else {
            self.tail = self.tail.saturating_sub(TICK);
        }
    }

    /// Renders the next frames over what `left` and `right` hold. If they differ in length, the
    /// shorter one counts.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let frames = left.len().min(right.len());
        let mut done = 0;
        while done < frames {
            if self.tick == 0 {
                self.look();
                self.tick = TICK;
            }
            let n = self.tick.min(frames - done);
            self.part(&mut left[done..done + n], &mut right[done..done + n]);
            self.tick -= n;
            self.since_beat += n;
            done += n;
        }
    }

    fn part(&mut self, left: &mut [f32], right: &mut [f32]) {
        let n = left.len();
        if self.is_idle() {
            left.fill(0.0);
            right.fill(0.0);
            self.gain += self.gain_step * n as f32;
            self.tape.write(left, right);
            return;
        }
        let steps = n * self.over;
        let (mut l, mut r) = ([0.0; SPAN], [0.0; SPAN]);
        let (mut cl, mut cr) = ([0.0; SPAN], [0.0; SPAN]);
        let live = self.live;
        let common = self.common(&live);
        let mut out = Out { main: [&mut l, &mut r], clean: [&mut cl, &mut cr] };
        for voice in self.voices.iter_mut().filter(|v| v.state != State::Idle) {
            voice.render(&common, n, &mut out);
        }
        if params::index(&live, params::DIST_PLACE) == 1 {
            let kind = drive::Kind::ALL[params::index(&live, params::DIST).min(3)];
            let rate = self.rate * self.over as f64;
            let c = drive::Setting::new(kind, live[params::DIST_DRIVE], live[params::DIST_TONE], live[params::DIST_MIX], rate);
            let sides = [&mut l[..steps], &mut r[..steps]];
            self.quality.aim(params::index(&live, params::DIST_QUALITY) == 1, rate, false);
            for ((drive, clean), x) in self.drives.iter_mut().zip(&mut self.cleans).zip(sides) {
                self.quality.run(&c, drive, clean, x);
            }
            self.quality.advance(steps);
        } else {
            self.cleans.iter_mut().for_each(Clean::reset);
        }
        for (side, (bus, clean), out) in [(0, (&l, &cl), &mut *left), (1, (&r, &cr), &mut *right)] {
            let halver = &mut self.halvers[side];
            for (i, y) in out.iter_mut().enumerate() {
                let x = if self.over == 2 {
                    halver.next([bus[2 * i] + clean[2 * i], bus[2 * i + 1] + clean[2 * i + 1]])
                } else {
                    bus[i] + clean[i]
                };
                *y = self.dc[side].tick(x);
            }
        }
        self.low_cut.run(&live, self.rate, [&mut *left, &mut *right]);
        self.ensemble.run(&live, left, right);
        self.air.run(&live, self.rate, [&mut *left, &mut *right]);
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            self.gain += self.gain_step;
            *l *= self.gain;
            *r *= self.gain;
            self.peak = [self.peak[0].max(l.abs()), self.peak[1].max(r.abs())];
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
            // The key itself rather than its chord.
            if voice.part == 0 && voice.order > newest {
                newest = voice.order;
                t.ms = Some(voice.ms());
                t.envs = voice.positions();
                t.lfos = voice.lfo_turns().map(|turn| turn.rem_euclid(1.0) as f32);
                t.cutoff = voice.cutoff;
            }
        }
        t
    }
}
