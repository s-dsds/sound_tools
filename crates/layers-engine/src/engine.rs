//! The engine: notes, which layers they play, what they do to the notes before them, and the outputs.
//!
//! Note calls act on the voices at once; what they do is heard from the first frame of the next
//! [`Engine::process`], so a plugin splits its blocks where events are.
//!
//! Nothing here allocates, locks or frees after [`Engine::new`].

use crate::instrument::{Pick, LAYERS, OUTPUTS};
use crate::instrument::Quality;
use crate::params::{Controls, Mono, NewNote, Scope};
use crate::reader::Reader;
use crate::voice::{Context, Expression, Note, Program, Voice};
use sample_kit::SampleData;
use std::sync::Arc;

/// Most voices that play at once.
pub const VOICES: usize = 64;
/// More of them, for those that fade out in the few milliseconds after they were cut.
const SPARE: usize = 32;
/// Keys held, remembered for mono notes to go back to.
const HELD: usize = 32;
/// Fade of an audition that is stopped, in seconds.
const AUDITION_FADE: f64 = 0.005;
/// Playheads reported to an editor.
pub const HEADS: usize = 16;

/// Which notes a message is for; None stands for any.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Target {
    pub key: Option<u8>,
    pub channel: Option<i16>,
    pub id: Option<i32>,
}

impl Target {
    pub const ALL: Self = Self { key: None, channel: None, id: None };

    pub fn key(key: u8) -> Self {
        Self { key: Some(key), ..Self::ALL }
    }

    fn matches(&self, note: &Note) -> bool {
        // What the note does not say about itself is no reason to leave it out.
        let id = self.id.is_none_or(|id| note.id == id || (note.id < 0 && self.key.is_some()));
        id && self.key.is_none_or(|k| k == note.key) && self.channel.is_none_or(|c| note.channel < 0 || c == note.channel)
    }
}

/// For lights, meters and playheads, as of the last [`Engine::process`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Telemetry {
    pub voices: usize,
    /// Highest level of each output, left and right.
    pub peaks: [[f32; 2]; OUTPUTS],
    /// Where the newest voices are: the layer and the frame of its file. `heads[..head_count]`.
    pub heads: [(u8, f32); HEADS],
    pub head_count: usize,
    /// The last note that came: its key, its velocity, and how many there have been.
    pub last_note: (u8, f32, u32),
}

impl Default for Telemetry {
    fn default() -> Self {
        Self { voices: 0, peaks: [[0.0; 2]; OUTPUTS], heads: [(0, 0.0); HEADS], head_count: 0, last_note: (0, 0.0, 0) }
    }
}

/// A sample that is previewed.
struct Audition {
    data: Arc<SampleData>,
    pos: f64,
    gain: f32,
    step: f32,
}

/// Layers a note plays, with the slice of each.
#[derive(Clone, Copy)]
struct Chosen {
    list: [(usize, Option<usize>); LAYERS],
    count: usize,
}

impl Chosen {
    fn all(&self) -> &[(usize, Option<usize>)] {
        &self.list[..self.count]
    }
}

pub struct Engine {
    sample_rate: f64,
    max_block: usize,
    program: Arc<Program>,
    controls: Controls,
    bpm: f64,
    bend: f32,
    pedal: bool,
    voices: Vec<Voice>,
    outputs: Vec<[Vec<f32>; 2]>,
    /// Whether each output has something in it.
    written: [bool; OUTPUTS],
    held: Vec<(Note, f32)>,
    stamp: u64,
    turn: usize,
    seed: u64,
    /// The one playing and the one fading out.
    auditions: [Option<Audition>; 2],
    telemetry: Telemetry,
}

/// The context of the voices, borrowing only what it needs of the engine.
macro_rules! context {
    ($engine:expr) => {
        Context { controls: &$engine.controls, sample_rate: $engine.sample_rate, bpm: $engine.bpm, bend: $engine.bend }
    };
}

const SEED: u64 = 0x2545_f491_4f6c_dd1d;

impl Engine {
    /// Allocates everything. `max_block`: the most frames one [`Engine::process`] is asked for.
    pub fn new(sample_rate: f64, max_block: usize) -> Self {
        let sample_rate = if sample_rate.is_finite() && sample_rate >= 1000.0 { sample_rate } else { 48_000.0 };
        let max_block = max_block.max(1);
        // Makes the tables here rather than at the first note.
        Reader::new(Quality::Sinc, 1.0);
        Self {
            sample_rate,
            max_block,
            program: Arc::default(),
            controls: Controls::default(),
            bpm: 120.0,
            bend: 0.0,
            pedal: false,
            voices: (0..VOICES + SPARE).map(|_| Voice::new()).collect(),
            outputs: (0..OUTPUTS).map(|_| [vec![0.0; max_block], vec![0.0; max_block]]).collect(),
            written: [false; OUTPUTS],
            held: Vec::with_capacity(HELD),
            stamp: 0,
            turn: 0,
            seed: SEED,
            auditions: [None, None],
            telemetry: Telemetry::default(),
        }
    }

    pub fn sample_rate(&self) -> f64 {
        self.sample_rate
    }

    pub fn max_block(&self) -> usize {
        self.max_block
    }

    pub fn program(&self) -> &Arc<Program> {
        &self.program
    }

    pub fn telemetry(&self) -> &Telemetry {
        &self.telemetry
    }

    pub fn controls(&self) -> &Controls {
        &self.controls
    }

    /// Takes the parameters. Of what they change, offset and reverse count for the notes that start
    /// from now on, the rest for all.
    pub fn set_controls(&mut self, controls: &Controls) {
        self.controls = *controls;
    }

    /// The tempo that envelopes in beats follow.
    pub fn set_tempo(&mut self, bpm: f64) {
        if bpm.is_finite() {
            self.bpm = bpm.clamp(1.0, 2000.0);
        }
    }

    /// Plays `program` from now on and returns the one before.
    ///
    /// Notes that sound take it on where their layer still plays the same sound; the others play out as
    /// they were. So voices may hold an old program for a while and drop it at any time: the caller
    /// keeps every program it ever passed here until its [`Arc::strong_count`] is 1, and frees it off
    /// the audio thread.
    #[must_use = "the old program must be dropped off the audio thread"]
    pub fn set_program(&mut self, program: Arc<Program>) -> Arc<Program> {
        let old = std::mem::replace(&mut self.program, program);
        let cx = context!(self);
        for voice in self.voices.iter_mut().filter(|v| v.active && !v.leaving) {
            voice.adopt(&self.program, &cx);
        }
        old
    }

    /// Previews a sample on the main output at its own pitch; None stops. What played before fades
    /// out. The caller keeps the sample as it keeps programs (see [`Engine::set_program`]).
    pub fn audition(&mut self, data: Option<Arc<SampleData>>) {
        if let Some(mut old) = self.auditions[0].take() {
            old.step = (1.0 / (AUDITION_FADE * self.sample_rate)) as f32;
            self.auditions[1] = Some(old);
        }
        self.auditions[0] = data.map(|data| Audition { data, pos: 0.0, gain: 1.0, step: 0.0 });
    }

    // ---- notes --------------------------------------------------------------------------------

    /// A note begins. `velocity` is 0 to 1; 0 plays nothing.
    pub fn note_on(&mut self, note: Note, velocity: f32) {
        if !(velocity > 0.0) || note.key > 127 {
            return;
        }
        let velocity = velocity.min(1.0);
        self.telemetry.last_note = (note.key, velocity, self.telemetry.last_note.2.wrapping_add(1));
        self.held.retain(|(n, _)| *n != note);
        if self.held.len() == HELD {
            self.held.remove(0);
        }
        self.held.push((note, velocity));
        self.play(note, velocity);
    }

    fn play(&mut self, note: Note, velocity: f32) {
        let chosen = self.choose(note.key, velocity);
        if chosen.count == 0 {
            return;
        }
        self.stamp += 1;
        let mono = self.controls.mono != Mono::Off;
        let mut glide = 0.0;
        if mono {
            let last = self.voices.iter().filter(|v| v.active && !v.leaving && !v.displaced).max_by_key(|v| v.stamp);
            if let Some((stamp, down, key)) = last.map(|v| (v.stamp, v.key_down, v.sounding_key())) {
                if self.controls.mono == Mono::Legato && down && self.slide(stamp, note, &chosen) {
                    return;
                }
                glide = key - f64::from(note.key);
            }
        }
        self.make_way(note, &chosen, mono);
        for &(layer, slice) in chosen.all() {
            let slot = self.free_slot();
            let cx = context!(self);
            self.voices[slot].start(&self.program, layer, slice, note, velocity, self.stamp, glide, &cx);
        }
    }

    /// Lets the voices of note `stamp` go on as `note`, if they are what it would play.
    fn slide(&mut self, stamp: u64, note: Note, chosen: &Chosen) -> bool {
        let of_it = |v: &&mut Voice| v.active && !v.leaving && v.stamp == stamp;
        let (mut count, mut fits) = (0, true);
        for voice in self.voices.iter_mut().filter(of_it) {
            count += 1;
            fits &= voice.slice().is_none() && chosen.all().contains(&(voice.layer, None));
        }
        if !fits || count != chosen.count {
            return false;
        }
        let (cx, new) = (context!(self), self.stamp);
        for voice in self.voices.iter_mut().filter(of_it) {
            voice.slide_to(note, new, &cx);
        }
        true
    }

    /// What a new note does to those before it.
    fn make_way(&mut self, note: Note, chosen: &Chosen, mono: bool) {
        let layers = &self.program.instrument.layers;
        let (action, scope) = (self.controls.new_note, self.controls.scope);
        let cx = context!(self);
        for voice in self.voices.iter_mut().filter(|v| v.active && !v.leaving) {
            let choke = layers.get(voice.layer).map_or(0, |l| l.choke);
            if mono || (choke != 0 && chosen.all().iter().any(|(l, _)| layers[*l].choke == choke)) {
                voice.cut(&cx);
                continue;
            }
            let meant = !voice.displaced
                && match scope {
                    Scope::Key => voice.note.key == note.key,
                    Scope::Layer => chosen.all().iter().any(|(l, _)| *l == voice.layer),
                    Scope::Channel => voice.note.channel == note.channel,
                    Scope::All => true,
                };
            if !meant {
                continue;
            }
            match action {
                NewNote::Cut => voice.cut(&cx),
                NewNote::Continue => {}
                NewNote::Off => voice.release(&cx),
                NewNote::Fade => voice.fade_away(&cx),
            }
            voice.displaced = true;
        }
    }

    /// The layers that `key` at `velocity` plays.
    fn choose(&mut self, key: u8, velocity: f32) -> Chosen {
        let velocity = (velocity * 127.0).round().clamp(1.0, 127.0) as u8;
        let mut chosen = Chosen { list: [(0, None); LAYERS], count: 0 };
        for (i, layer) in self.program.instrument.layers.iter().enumerate().take(LAYERS) {
            if layer.matches(key, velocity) && self.program.layer(i).is_some() {
                chosen.list[chosen.count] = (i, layer.slice_of(key));
                chosen.count += 1;
            }
        }
        if chosen.count > 1 && self.program.instrument.pick != Pick::All {
            let last = chosen.all().iter().position(|(l, _)| l + 1 == self.turn);
            let pick = if self.program.instrument.pick == Pick::Turn {
                chosen.all().iter().position(|(l, _)| *l >= self.turn).unwrap_or(0)
            } else {
                // One of the others.
                let others = chosen.count - usize::from(last.is_some());
                self.seed ^= self.seed << 13;
                self.seed ^= self.seed >> 7;
                self.seed ^= self.seed << 17;
                let k = (self.seed >> 33) as usize % others;
                k + usize::from(last.is_some_and(|l| k >= l))
            };
            chosen.list[0] = chosen.list[pick];
            chosen.count = 1;
            self.turn = chosen.list[0].0 + 1;
        }
        chosen
    }

    /// A voice to start: a free one, after stopping one of those that play if there are too many.
    fn free_slot(&mut self) -> usize {
        let limit = self.controls.voices.clamp(1, VOICES);
        let playing = self.voices.iter().filter(|v| v.active && !v.leaving).count();
        if playing >= limit {
            // Not one of the same note, if it can be helped; rather one that was let go of; the quietest.
            let (stamp, cx) = (self.stamp, context!(self));
            let rank = |v: &Voice| (v.stamp == stamp, v.key_down && !v.displaced, (v.peak * 1e6) as u64, v.stamp);
            if let Some(voice) = self.voices.iter_mut().filter(|v| v.active && !v.leaving).min_by_key(|v| rank(v)) {
                voice.cut(&cx);
            }
        }
        if let Some(slot) = self.voices.iter().position(|v| !v.active) {
            return slot;
        }
        let quietest = self.voices.iter().enumerate().filter(|(_, v)| v.leaving).min_by(|a, b| a.1.peak.total_cmp(&b.1.peak));
        let slot = quietest.map_or(0, |(i, _)| i);
        self.voices[slot].stop();
        slot
    }

    /// Keys come up.
    pub fn note_off(&mut self, target: Target) {
        let sounding = self.voices.iter().filter(|v| v.active && !v.displaced && !v.leaving).max_by_key(|v| v.stamp).map(|v| v.note);
        self.held.retain(|(n, _)| !target.matches(n));
        if self.controls.mono != Mono::Off && target != Target::ALL && sounding.is_some_and(|n| target.matches(&n)) {
            if let Some(&(note, velocity)) = self.held.last() {
                // Back to the key that is still down.
                self.play(note, velocity);
                return;
            }
        }
        // A message without an id is for the newest note of a key, and for older ones only if there is
        // none: two times on and two times off must leave nothing sounding.
        let named = target.id.is_some() || target == Target::ALL;
        let is_meant = |v: &Voice| v.active && v.key_down && target.matches(&v.note);
        let newest = named || self.voices.iter().any(|v| is_meant(v) && !v.displaced);
        let (cx, pedal) = (context!(self), self.pedal);
        for voice in self.voices.iter_mut().filter(|v| is_meant(v) && (named || v.displaced != newest)) {
            if pedal {
                voice.key_down = false;
            } else {
                voice.release(&cx);
            }
        }
    }

    /// Notes stop at once, whatever their layers say.
    pub fn choke(&mut self, target: Target) {
        self.held.retain(|(n, _)| !target.matches(n));
        let cx = context!(self);
        for voice in self.voices.iter_mut().filter(|v| v.active && target.matches(&v.note)) {
            voice.cut(&cx);
        }
    }

    /// The host moves a note that sounds. Without an id it is meant for the newest note of a key.
    pub fn express(&mut self, target: Target, expression: Expression) {
        let expression = match expression {
            Expression::Volume(v) if v.is_finite() => Expression::Volume(v.clamp(0.0, 4.0)),
            Expression::Pan(v) if v.is_finite() => Expression::Pan(v.clamp(-1.0, 1.0)),
            Expression::Tuning(v) if v.is_finite() => Expression::Tuning(v.clamp(-120.0, 120.0)),
            _ => return,
        };
        for voice in self.voices.iter_mut() {
            if voice.active && !voice.leaving && target.matches(&voice.note) && (target.id.is_some() || !voice.displaced) {
                voice.express(expression);
            }
        }
    }

    /// The pitch wheel, in semitones.
    pub fn bend(&mut self, semitones: f32) {
        if semitones.is_finite() {
            self.bend = semitones;
        }
    }

    /// The sustain pedal: while it is down, keys that come up go on sounding.
    pub fn pedal(&mut self, down: bool) {
        self.pedal = down;
        if !down {
            let cx = context!(self);
            for voice in self.voices.iter_mut().filter(|v| v.active && !v.key_down) {
                voice.release(&cx);
            }
        }
    }

    /// Fades every voice out quickly and lets go of every key.
    pub fn all_off(&mut self) {
        self.pedal = false;
        self.choke(Target::ALL);
    }

    /// Silence at once. What follows plays as from a new engine.
    pub fn reset(&mut self) {
        for voice in &mut self.voices {
            voice.stop();
        }
        for [l, r] in &mut self.outputs {
            l.fill(0.0);
            r.fill(0.0);
        }
        self.written = [false; OUTPUTS];
        self.held.clear();
        (self.pedal, self.bend) = (false, 0.0);
        (self.stamp, self.turn, self.seed) = (0, 0, SEED);
        self.auditions = [None, None];
        self.telemetry = Telemetry::default();
    }

    // ---- sound --------------------------------------------------------------------------------

    /// Renders the next `frames` frames (at most [`Engine::max_block`]) to [`Engine::output`].
    pub fn process(&mut self, frames: usize) {
        let frames = frames.min(self.max_block);
        for ([l, r], written) in self.outputs.iter_mut().zip(&mut self.written) {
            if std::mem::take(written) {
                l.fill(0.0);
                r.fill(0.0);
            }
        }
        let cx = context!(self);
        for voice in self.voices.iter_mut().filter(|v| v.active) {
            let output = voice.output().min(OUTPUTS - 1);
            let [l, r] = &mut self.outputs[output];
            voice.render([&mut l[..frames], &mut r[..frames]], &cx);
            self.written[output] = true;
        }
        self.play_auditions(frames);
        self.report(frames);
    }

    fn play_auditions(&mut self, frames: usize) {
        for slot in &mut self.auditions {
            let Some(a) = slot else { continue };
            let speed = a.data.sample_rate() / self.sample_rate;
            let reader = Reader::new(Quality::Sinc, speed);
            let [l, r] = &mut self.outputs[0];
            self.written[0] = true;
            for (l, r) in l[..frames].iter_mut().zip(&mut r[..frames]) {
                let x = reader.read(&a.data, a.pos, None);
                *l += x[0] * a.gain;
                *r += x[1] * a.gain;
                a.pos += speed;
                a.gain = (a.gain - a.step).max(0.0);
            }
            if a.gain == 0.0 || a.pos >= a.data.frames() as f64 {
                *slot = None;
            }
        }
    }

    fn report(&mut self, frames: usize) {
        let t = &mut self.telemetry;
        t.voices = 0;
        t.head_count = 0;
        for voice in self.voices.iter().filter(|v| v.active) {
            t.voices += 1;
            if t.head_count < HEADS {
                t.heads[t.head_count] = (voice.layer as u8, voice.position() as f32);
                t.head_count += 1;
            }
        }
        for ((peaks, output), written) in t.peaks.iter_mut().zip(&self.outputs).zip(self.written) {
            let peak = |c: &Vec<f32>| c[..frames].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            *peaks = if written { [peak(&output[0]), peak(&output[1])] } else { [0.0; 2] };
        }
    }

    /// What the last [`Engine::process`] put on output `index`, left and right.
    pub fn output(&self, index: usize) -> (&[f32], &[f32]) {
        let [l, r] = &self.outputs[index];
        (l, r)
    }

    /// Whether anything played on that output; if not it is silence.
    pub fn is_written(&self, index: usize) -> bool {
        self.written[index]
    }
}
