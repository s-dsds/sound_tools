//! The engine: notes in, sound out.
//!
//! ```text
//! note_on ─ rate keys │ mono, legato, poly ─ voices ─┬─▶ effects bus ─ ½ rate ─ low split ─┬─ rack ─┬─ pump ─ output
//!                                                    │                                     └─ low ──┤
//!                                                    └─▶ clean bus ─── ½ rate ──────────────────────┘
//! ```
//!
//! Sound is made in steps of [`STEP`] frames on a grid counted from the engine's own first frame.
//! Whatever happens between two grid lines (notes, knobs, the song position) counts from the next
//! one, so at most 0.7 ms late, and the size of the host's blocks changes nothing.
//!
//! Nothing here allocates, locks or frees after [`Engine::new`].

use crate::lfo::{Clock, Time};
use crate::matrix::{Knobs, Signals, Stage};
use crate::params::{self, chaos, macros, master, seq, squash, voice as vp, wobble, Values, CHAOS, MACROS, MASTER, SEQ, SQUASH, VOICE, WOBBLE};
use crate::patch::{Patch, Source, MACROS as MACRO_COUNT, OSCS};
use crate::program::Program;
use crate::rack::{quiet, ramp, Rack, Side};
use crate::telemetry::{Scope, Telemetry};
use crate::voice::{hz, Buses, Context, Voice, OVER, SILENCE, STEP};
use crate::wobble::{soft, ChaosPlayer, StepPlayer, WobblePlayer, RATE_KEY, RATE_KEYS};
use bass_fx::{Down, Down2};
use std::sync::Arc;

/// Notes of a chord.
pub const POLY: usize = 8;
/// With room for as many fading out while their successors start.
const VOICES: usize = 2 * POLY;
/// Time constant of the wheels and of pressure, which come in coarse steps.
const WHEEL_TIME: f64 = 0.004;
/// Quiet for this long after the last voice, the engine goes to sleep.
const SLEEP: f64 = 0.03;
/// Fade of `all_off`.
const OFF: f64 = 0.004;

/// Keys that are down, the latest last.
#[derive(Clone, Copy)]
struct Keys {
    list: [(u8, f32); 128],
    len: usize,
}

impl Keys {
    const NONE: Self = Self { list: [(0, 0.0); 128], len: 0 };
    fn down(&self) -> &[(u8, f32)] {
        &self.list[..self.len]
    }
    fn holds(&self, key: u8) -> bool {
        self.down().iter().any(|k| k.0 == key)
    }
    fn press(&mut self, key: u8, velocity: f32) {
        self.lift(key);
        // Each key is in the list once and there are 128 of them, so there is always room.
        self.list[self.len] = (key, velocity);
        self.len += 1;
    }
    fn lift(&mut self, key: u8) -> bool {
        let Some(i) = self.down().iter().position(|k| k.0 == key) else { return false };
        self.list.copy_within(i + 1..self.len, i);
        self.len -= 1;
        true
    }
    fn last(&self) -> Option<(u8, f32)> {
        self.down().last().copied()
    }
}

pub struct Engine {
    /// Plain, unmodulated parameter values; write them at any time.
    pub values: Values,
    sample_rate: f64,
    max_block: usize,
    program: Arc<Program>,
    /// The one before it, whose wavetables may still be fading out.
    before: Arc<Program>,
    /// The next one, waiting for a fade to end. Without one there is a spare to give back for it:
    /// whatever `set_program` takes, it returns something, and nothing is ever freed here.
    next: Option<Arc<Program>>,
    spare: Option<Arc<Program>>,
    /// The one it was made with. Nobody else has it, so it stays: were it ever handed out as the
    /// last copy, dropping it would free memory on the audio thread.
    _first: Arc<Program>,
    knobs: Knobs,
    /// Effect and output parameters after modulation.
    globals: Values,
    /// The sources all voices share.
    shared: Signals,
    voices: Vec<Voice>,
    /// The last voice started: its sources move the effects, even after it has ended.
    newest: usize,
    count: u64,
    keys: Keys,
    rate_keys: Keys,
    clock: Clock,
    /// Beats since the first note of the phrase, at the next step.
    phrase: f64,
    wobble: WobblePlayer,
    /// A note came since the last step.
    noted: bool,
    steps: StepPlayer,
    chaos: ChaosPlayer,
    /// Bend, wheel and pressure: where they are, where they go.
    wheels: [(f32, f32); 3],
    wheel_coef: f32,
    buses: Box<Buses>,
    down: [Down2; 2],
    /// The same for the clean quality, which gives the voices more room and so works in steps
    /// half as long.
    clean_down: [Down; 2],
    clean: bool,
    /// Silent for a moment at 0 while the quality changes under a note.
    turning: f32,
    rack: Rack,
    /// The step being handed out, and how much of it is gone.
    out: [Side; 2],
    used: usize,
    /// Frames handed out since the start.
    frame: u64,
    asleep: bool,
    /// Frames of silence so far.
    quiet: usize,
    /// 1, except after `all_off`: then down to 0 and up again.
    gate: f32,
    closing: bool,
    peak: [f32; 2],
    peak_fall: f32,
    scope: Scope,
}

impl Engine {
    /// Allocates everything; nothing after this allocates. Starts with [`Patch::init`].
    pub fn new(sample_rate: f64, max_block: usize) -> Self {
        let sr = if sample_rate.is_finite() { sample_rate.clamp(8000.0, 768_000.0) } else { 48_000.0 };
        let patch = Patch::init();
        let step = STEP as f64 / sr;
        let program = Arc::new(Program::new(&patch));
        Self {
            values: patch.values,
            sample_rate: sr,
            max_block,
            before: program.clone(),
            next: None,
            spare: Some(program.clone()),
            _first: program.clone(),
            program,
            knobs: Knobs::new(step),
            globals: patch.values,
            shared: Signals::default(),
            voices: (0..VOICES).map(|_| Voice::new(sr, clean_over(sr) as f64 * sr)).collect(),
            newest: 0,
            count: 0,
            keys: Keys::NONE,
            rate_keys: Keys::NONE,
            clock: Clock::new(sr),
            phrase: 0.0,
            wobble: WobblePlayer::default(),
            noted: false,
            steps: StepPlayer::default(),
            chaos: ChaosPlayer::default(),
            wheels: [(0.0, 0.0); 3],
            wheel_coef: (1.0 - (-step / WHEEL_TIME).exp()) as f32,
            buses: Box::new(Buses { fx: SILENCE, clean: SILENCE }),
            down: [Down2::new(), Down2::new()],
            clean_down: std::array::from_fn(|_| Down::new(clean_over(sr))),
            clean: false,
            turning: 1.0,
            rack: Rack::new(sr),
            out: [[0.0; STEP]; 2],
            used: STEP,
            frame: 0,
            asleep: true,
            quiet: 0,
            gate: 1.0,
            closing: false,
            peak: [0.0; 2],
            peak_fall: (-step / 0.01).exp() as f32,
            scope: Scope::new(sr),
        }
    }

    pub fn sample_rate(&self) -> f64 {
        self.sample_rate
    }
    /// What `new` was given. Longer blocks work too: sound is made in steps of its own.
    pub fn max_block(&self) -> usize {
        self.max_block
    }
    /// Frames by which everything comes late: some while the squash is on and its Catch is up,
    /// which listens ahead, else none. Follows [`Engine::values`].
    pub fn latency(&self) -> usize {
        if self.hears_ahead() { self.rack.latency() } else { 0 }
    }
    fn hears_ahead(&self) -> bool {
        self.values[SQUASH.at(0, squash::ON)] >= 0.5 && self.values[SQUASH.at(0, squash::CATCH)] > 0.0
    }

    /// The program set last.
    pub fn program(&self) -> &Arc<Program> {
        self.next.as_ref().unwrap_or(&self.program)
    }

    /// Plays `program` from the next step on, sounding notes included; wavetables that changed
    /// fade over, and a program that arrives during such a fade waits for its end.
    ///
    /// Returns a program the engine has no use for any more, to be dropped off the audio thread.
    /// That is not always the one that was playing: it may be kept for a few calls longer.
    #[must_use = "a program must be dropped off the audio thread"]
    pub fn set_program(&mut self, program: Arc<Program>) -> Arc<Program> {
        match (self.next.replace(program), self.spare.take()) {
            // One of them is always there.
            (Some(old), _) | (None, Some(old)) => old,
            (None, None) => self.before.clone(),
        }
    }

    /// Lets the waiting program in, unless a wavetable is still fading. Says which oscillators
    /// got another one.
    fn take_program(&mut self) -> [bool; OSCS] {
        if self.voices.iter().any(|v| v.active && v.fading()) {
            return [false; OSCS];
        }
        let Some(next) = self.next.take() else { return [false; OSCS] };
        let last = std::mem::replace(&mut self.program, next);
        self.spare = Some(std::mem::replace(&mut self.before, last));
        std::array::from_fn(|i| !Arc::ptr_eq(&self.program.tables[i], &self.before.tables[i]))
    }

    /// A key goes down. The rate keys (C6 to B6) play the wobble's speed while Rate Keys is on.
    pub fn note_on(&mut self, key: u8, velocity: f32) {
        let key = key.min(127);
        let velocity = if velocity.is_finite() { velocity.clamp(0.0, 1.0) } else { 1.0 };
        if (RATE_KEY..RATE_KEY + RATE_KEYS).contains(&key) && self.values[WOBBLE.at(0, wobble::KEYS)] >= 0.5 {
            self.rate_keys.press(key, velocity);
            return;
        }
        let first = self.keys.len == 0;
        if first {
            self.phrase = 0.0;
            self.clock.restart(self.next_step());
        }
        self.wake();
        self.noted = true;
        self.keys.press(key, velocity);
        match self.mode() {
            Mode::Poly => {
                // The same key again takes over from itself.
                for v in self.voices.iter_mut().filter(|v| v.active && v.key == key) {
                    v.cut_off();
                }
                self.make_room(POLY - 1);
                self.start(key, velocity, !first);
            }
            Mode::Legato if !first => match self.sounding() {
                Some(v) => self.voices[v].slide(key, true),
                None => self.start(key, velocity, true),
            },
            _ => {
                self.make_room(0);
                self.start(key, velocity, !first);
            }
        }
    }

    pub fn note_off(&mut self, key: u8) {
        if self.rate_keys.lift(key) || !self.keys.lift(key) {
            return;
        }
        let mode = self.mode();
        if mode != Mode::Poly {
            if let (Some((back, velocity)), Some(v)) = (self.keys.last(), self.sounding()) {
                // Back to the key still held, if the one let go was the one heard.
                if self.voices[v].key == key {
                    if mode == Mode::Legato {
                        self.voices[v].slide(back, true);
                    } else {
                        self.make_room(0);
                        self.start(back, velocity, true);
                    }
                }
            }
        }
        // Whatever the mode was when they started: no voice outlives its key.
        for v in self.voices.iter_mut().filter(|v| v.gate && !self.keys.holds(v.key)) {
            v.let_go();
        }
    }

    /// Cuts the key's note without its release.
    pub fn choke(&mut self, key: u8) {
        self.note_off(key);
        for v in self.voices.iter_mut().filter(|v| v.active && v.key == key) {
            v.cut_off();
        }
    }

    /// Releases every key.
    pub fn all_notes_off(&mut self) {
        self.keys = Keys::NONE;
        self.rate_keys = Keys::NONE;
        for v in self.voices.iter_mut().filter(|v| v.gate) {
            v.let_go();
        }
    }

    /// Silence within a few milliseconds, tails included.
    pub fn all_off(&mut self) {
        self.keys = Keys::NONE;
        self.rate_keys = Keys::NONE;
        for v in self.voices.iter_mut().filter(|v| v.active) {
            v.cut_off();
        }
        self.closing = !self.asleep;
    }

    /// The pitch wheel, -1..=1.
    pub fn pitch_bend(&mut self, bend: f32) {
        self.wheels[0].1 = if bend.is_finite() { bend.clamp(-1.0, 1.0) } else { 0.0 };
    }
    /// 0..=1.
    pub fn mod_wheel(&mut self, value: f32) {
        self.wheels[1].1 = if value.is_finite() { value.clamp(0.0, 1.0) } else { 0.0 };
    }
    /// 0..=1.
    pub fn pressure(&mut self, value: f32) {
        self.wheels[2].1 = if value.is_finite() { value.clamp(0.0, 1.0) } else { 0.0 };
    }

    /// Tempo, and the song position in beats at the next frame: None when the host has none or
    /// is stopped. A clock of our own then goes on, and starts again with the first note of a
    /// phrase.
    pub fn transport(&mut self, bpm: f64, beat: Option<f64>) {
        self.clock.set(bpm, beat, self.frame);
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
            self.frame += n as u64;
            done += n;
        }
    }

    /// Nothing sounds and no tail rings: until the next note, `process` only writes silence.
    pub fn is_idle(&self) -> bool {
        self.asleep
    }

    /// As new, with the same program and values.
    pub fn reset(&mut self) {
        self.voices.iter_mut().for_each(Voice::clear);
        self.knobs = Knobs::new(STEP as f64 / self.sample_rate);
        self.shared = Signals::default();
        self.newest = 0;
        self.count = 0;
        self.keys = Keys::NONE;
        self.rate_keys = Keys::NONE;
        self.clock = Clock::new(self.sample_rate);
        self.phrase = 0.0;
        self.wobble = WobblePlayer::default();
        self.steps = StepPlayer::default();
        self.chaos = ChaosPlayer::default();
        self.wheels = [(0.0, 0.0); 3];
        self.used = STEP;
        self.frame = 0;
        self.sleep();
    }

    /// A snapshot for the editor, for at most about 100 times a second.
    pub fn telemetry(&self) -> Telemetry {
        let newest = &self.voices[self.newest];
        let mut t = Telemetry {
            sources: newest.signals.values,
            lfo_phase: newest.lfos.map(|l| l.shown),
            wobble_step: self.wobble.step,
            wobble_phase: self.wobble.shown,
            seq_step: self.steps.step,
            wobble_key: self.rate_key(),
            voices: self.voices.iter().filter(|v| v.active).count() as u8,
            peak: self.peak,
            squash_gain: self.rack.squash_gains(),
            ..Telemetry::default()
        };
        self.scope.copy(&mut t.scope);
        // Knobs as the caller has them now: they must show while nothing plays, too.
        let table = params::table();
        let ranges = self.knobs.ranges();
        let mut positions = [0.0; params::PARAMS];
        let mut values = [0.0; params::PARAMS];
        for i in 0..params::PARAMS {
            values[i] = ranges[i].clean(self.values[i], table[i].spec.default);
            positions[i] = ranges[i].position(values[i]);
        }
        if self.asleep {
            for i in 0..MACRO_COUNT {
                t.sources[Source::Macro1.index() + i] = values[MACROS.at(i, macros::VALUE)];
            }
            for (s, w) in WHEELS.iter().zip(&self.wheels) {
                t.sources[s.index()] = w.1;
            }
        }
        let still = values;
        let signals = Signals { values: t.sources, depths: newest.signals.depths };
        self.program().matrix.apply_all(ranges, &positions, &signals, &mut values);
        for i in 0..params::PARAMS {
            t.modulated[i] = if values[i] == still[i] { positions[i] } else { ranges[i].position(values[i]) };
        }
        t
    }

    /// The rate key held, 0..12.
    fn rate_key(&self) -> Option<u8> {
        self.rate_keys.last().map(|k| k.0 - RATE_KEY)
    }

    fn mode(&self) -> Mode {
        match self.values[VOICE.at(0, vp::MODE)] {
            m if m >= 1.5 => Mode::Poly,
            m if m >= 0.5 => Mode::Legato,
            _ => Mode::Mono,
        }
    }

    /// The first frame whose sound is not made yet.
    fn next_step(&self) -> u64 {
        self.frame + (STEP - self.used) as u64
    }

    /// The voice of the mono modes: the newest one still held.
    fn sounding(&self) -> Option<usize> {
        let v = &self.voices[self.newest];
        (v.active && v.gate && !v.cut()).then_some(self.newest)
    }

    /// Cuts voices until at most `keep` go on: released ones first, then the oldest.
    fn make_room(&mut self, keep: usize) {
        loop {
            let going = self.voices.iter().enumerate().filter(|(_, v)| v.active && !v.cut());
            if going.clone().count() <= keep {
                return;
            }
            let Some((i, _)) = going.min_by_key(|(_, v)| (v.gate, v.stamp)) else { return };
            self.voices[i].cut_off();
        }
    }

    fn start(&mut self, key: u8, velocity: f32, overlap: bool) {
        // A free voice; else, after more than eight cuts in 3 ms, the one closest to silence.
        let free = self.voices.iter().position(|v| !v.active);
        let quietest = || {
            let all = self.voices.iter().enumerate();
            all.min_by(|(_, a), (_, b)| a.loudness().total_cmp(&b.loudness())).map_or(0, |(i, _)| i)
        };
        let i = free.unwrap_or_else(quietest);
        let always = self.values[VOICE.at(0, vp::GLIDE_MODE)] >= 0.5;
        let from = (self.count > 0 && (overlap || always)).then(|| self.voices[self.newest].pitch);
        self.voices[i].start(key, velocity, from, self.count);
        self.newest = i;
        self.count += 1;
    }

    fn wake(&mut self) {
        self.quiet = 0;
        if self.asleep {
            self.asleep = false;
            self.turn();
            // The players stood still: they start where the song is, with the keys held now.
            self.wobble.wake(self.rate_key());
            self.steps = StepPlayer::default();
            // Knobs turned in silence have long arrived.
            self.knobs.jump();
            for w in &mut self.wheels {
                w.0 = w.1;
            }
        }
    }

    /// Whether the knob asks for the quality that is not on.
    fn wants_turn(&self) -> bool {
        (self.values[MASTER.at(0, master::QUALITY)] >= 0.5) != self.clean
    }

    /// Takes over the quality the knob asks for, while nothing is heard.
    fn turn(&mut self) {
        self.turning = 1.0;
        if self.wants_turn() {
            self.clean = !self.clean;
            let rate = self.sample_rate * self.over() as f64;
            self.voices.iter_mut().for_each(|v| v.turn(self.clean, rate));
            self.rack.turn(self.clean);
            self.forget_downs();
        }
    }

    /// How many times the host's rate the voices work at.
    fn over(&self) -> usize {
        if self.clean { clean_over(self.sample_rate) } else { 2 }
    }

    fn forget_downs(&mut self) {
        self.down.iter_mut().for_each(Down2::reset);
        self.clean_down.iter_mut().for_each(Down::reset);
    }

    fn sleep(&mut self) {
        self.asleep = true;
        (self.gate, self.closing) = (1.0, false);
        self.quiet = 0;
        self.rack.reset();
        self.forget_downs();
        self.out = [[0.0; STEP]; 2];
        self.peak = [0.0; 2];
        self.scope.clear();
    }

    /// Makes the next [`STEP`] frames.
    fn step(&mut self) {
        let changed = self.take_program();
        self.knobs.step(&self.values);
        // The voices always play as many samples at a time; with more of them to a frame, twice.
        let passes = self.over() * STEP / OVER;
        let frames = STEP / passes;
        let beats = frames as f64 * self.clock.bpm / (60.0 * self.sample_rate);
        let mut clean = [[0.0; STEP]; 2];
        let mut sounding = false;
        let mut beat = 0.0;
        for pass in 0..passes {
            beat = self.clock.beat(self.frame + (frames * (pass + 1)) as u64);
            self.phrase += beats;
            let seconds = frames as f64 / self.sample_rate;
            let time = Time { beat, phrase: self.phrase, beats, seconds, bpm: self.clock.bpm };
            self.move_shared(&time, pass == 0);
            sounding |= self.play_voices(time, if pass == 0 { changed } else { [false; OSCS] });
            let at = pass * frames..(pass + 1) * frames;
            for (i, (from, into)) in [(&self.buses.fx, &mut self.out), (&self.buses.clean, &mut clean)].into_iter().enumerate() {
                let [l, r] = into;
                let (from, into) = ([&from[0][..], &from[1][..]], [&mut l[at.clone()], &mut r[at.clone()]]);
                if self.clean { self.clean_down[i].process(from, into) } else { self.down[i].process(from, into) }
            }
        }

        let newest = &self.voices[self.newest];
        self.globals = self.knobs.values;
        self.program.matrix.apply(Stage::Global, self.knobs.ranges(), &self.knobs.positions, &newest.signals, &mut self.globals);
        let late = self.hears_ahead();
        self.rack.process(&self.globals, &self.program.order, late, self.clock.bpm, beat, &mut self.out, &mut clean);

        let seconds = STEP as f64 / self.sample_rate;
        if self.turning < 1.0 || self.wants_turn() {
            let step = (seconds / OFF) as f32;
            let to = if self.wants_turn() { (self.turning - step).max(0.0) } else { (self.turning + step).min(1.0) };
            ramp(&mut self.out, soft(self.turning), soft(to));
            self.turning = to;
            if to == 0.0 {
                self.turn();
                self.turning = 0.0;
            }
        }
        if self.closing || self.gate < 1.0 {
            let step = (seconds / OFF) as f32;
            let to = if self.closing { (self.gate - step).max(0.0) } else { (self.gate + step).min(1.0) };
            ramp(&mut self.out, soft(self.gate), soft(to));
            self.gate = to;
            if self.closing && to == 0.0 {
                // Notes started in the meantime come up again, over effects that have forgotten.
                self.closing = false;
                self.rack.reset();
                self.forget_downs();
            }
        }
        for side in &mut self.out {
            // Nothing upstream should do this; if it does, one step is lost and not the session.
            if side.iter().any(|x| !x.is_finite()) {
                *side = [0.0; STEP];
                self.rack.reset();
            }
        }
        for (peak, side) in self.peak.iter_mut().zip(&self.out) {
            *peak = side.iter().fold(*peak * self.peak_fall, |p, x| p.max(x.abs()));
        }
        self.scope.write(hz(self.voices[self.newest].note()), &self.out);

        if sounding || !quiet(&self.out) || !self.rack.idle() {
            self.quiet = 0;
        } else {
            self.quiet += STEP;
            if self.quiet as f64 > SLEEP * self.sample_rate {
                self.sleep();
            }
        }
    }

    /// Fills the buses with what the voices play up to `time`. Says whether any did.
    fn play_voices(&mut self, time: Time, changed: [bool; OSCS]) -> bool {
        self.buses.fx = SILENCE;
        self.buses.clean = SILENCE;
        let rate = self.sample_rate * self.over() as f64;
        let cx = Context {
            time,
            program: &self.program,
            before: &self.before,
            changed,
            waiting: self.next.is_some(),
            knobs: &self.knobs,
            shared: &self.shared,
            sample_rate: self.sample_rate,
            rate,
        };
        let mut sounding = false;
        for (i, v) in self.voices.iter_mut().enumerate() {
            if v.active {
                v.render(&cx, &mut self.buses);
                sounding = true;
            } else if i == self.newest {
                // Its modulators go on under the tails of the effects.
                v.control(&cx, &time);
            }
        }
        sounding
    }

    /// The sources that belong to no voice; `first` in a step of the engine, the wheels move, too.
    fn move_shared(&mut self, time: &Time, first: bool) {
        for (s, w) in WHEELS.into_iter().zip(&mut self.wheels) {
            let d = w.1 - w.0;
            if first {
                w.0 = if d.abs() < 1e-4 { w.1 } else { w.0 + d * self.wheel_coef };
            }
            self.shared.set(s, w.0);
        }
        let (matrix, ranges, positions) = (&self.program.matrix, self.knobs.ranges(), &self.knobs.positions);
        // What the newest voice had a step ago, with the shared ones as they become known.
        let mut sources = self.voices[self.newest].signals;
        for s in WHEELS {
            sources.set(s, self.shared.values[s.index()]);
        }
        let values = &mut self.globals;
        *values = self.knobs.values;
        let key = self.rate_keys.last().map(|k| k.0 - RATE_KEY);
        let shared = &mut self.shared;
        let mut found = |source: Source, value: f32, sources: &mut Signals| {
            shared.set(source, value);
            sources.set(source, value);
        };
        matrix.apply(Stage::Macros, ranges, positions, &sources, values);
        for i in 0..MACRO_COUNT {
            found(Source::ALL[Source::Macro1.index() + i], values[MACROS.at(i, macros::VALUE)], &mut sources);
        }
        matrix.apply(Stage::Chaos, ranges, positions, &sources, values);
        let value = self.chaos.advance(time, &values[CHAOS.at(0, 0)..CHAOS.at(0, chaos::COUNT)]);
        found(Source::Chaos, value, &mut sources);
        matrix.apply(Stage::Steps, ranges, positions, &sources, values);
        let value = self.steps.advance(time, &values[SEQ.at(0, 0)..SEQ.at(0, seq::COUNT)], &self.program);
        found(Source::Steps, value, &mut sources);
        matrix.apply(Stage::Wobble, ranges, positions, &sources, values);
        let value = self.wobble.advance(time, &values[WOBBLE.at(0, 0)..WOBBLE.at(0, wobble::COUNT)], &self.program.lane, key, std::mem::take(&mut self.noted));
        found(Source::Wobble, value, &mut sources);
        self.shared.depths[Source::Wobble.index()] = self.wobble.depth;
    }
}

/// Room for the voices in the clean quality: four times the host's rate, or twice a high one.
fn clean_over(sample_rate: f64) -> usize {
    if sample_rate < 80_000.0 { 4 } else { 2 }
}

const WHEELS: [Source; 3] = [Source::PitchBend, Source::ModWheel, Source::Pressure];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode { Mono, Legato, Poly }
