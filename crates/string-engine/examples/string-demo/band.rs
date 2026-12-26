//! Who plays in a track: a factory preset, what its hands and its knobs do, and its channel in the mix.

use crate::desk::{Channel, Effect, Spans, Strip};
use crate::score::{chords, line, Manner};
use crate::sound::{silence, Sound, RATE};
use string_engine::kind::Kind;
use string_engine::params::{index_of, knobs, set_knobs, Values};
use string_engine::player::{Action, Player};
use string_engine::render::engine;
use string_engine::rig::{wah, words};
use string_engine::{factory_patches, Engine, Patch, RenderNote, Rig, RigChange};

/// The factory preset of that name.
pub fn preset(kind: Kind, name: &str) -> Result<Patch, String> {
    let all = factory_patches(kind);
    all.iter().find(|p| p.name == name).cloned().ok_or_else(|| {
        let names: Vec<&str> = all.iter().map(|p| p.name.as_str()).collect();
        format!("{} has no preset {name:?} any more. It has: {}.", kind.name(), names.join(", "))
    })
}

/// What a hand or a mouse moves during the song.
#[derive(Clone, Copy, PartialEq)]
enum Knob {
    Param(usize),
    /// What is said to the rig: see `string_engine::rig::words`.
    Word(&'static str),
    Wheel,
    Pressure,
}

/// A knob and where it is at which beat.
#[derive(Clone)]
struct Turn {
    knob: Knob,
    points: Vec<(f64, f32)>,
    /// Straight lines between the points, or a click to each.
    glides: bool,
}

impl Turn {
    /// None before its first point.
    fn at(&self, beat: f64) -> Option<f32> {
        let next = self.points.iter().position(|p| p.0 > beat).unwrap_or(self.points.len());
        let before = *self.points.get(next.checked_sub(1)?)?;
        match self.points.get(next).filter(|_| self.glides) {
            Some(after) => Some(before.1 + (after.1 - before.1) * ((beat - before.0) / (after.0 - before.0)) as f32),
            None => Some(before.1),
        }
    }
}

/// One player. What is wrong with a part (a preset that is gone, a word that means nothing) is kept
/// until somebody asks: see [`Part::check`].
#[derive(Clone)]
pub struct Part {
    pub label: &'static str,
    pub patch: Patch,
    pub notes: Vec<RenderNote>,
    turns: Vec<Turn>,
    pub channel: Channel,
    bpm: f64,
    problem: Option<String>,
}

impl Part {
    pub fn new(label: &'static str, kind: Kind, name: &str, bpm: f64) -> Self {
        let (patch, problem) = match preset(kind, name) {
            Ok(patch) => (patch, None),
            Err(e) => (Patch::init(kind), Some(e)),
        };
        Self { label, patch, notes: Vec::new(), turns: Vec::new(), channel: Channel::new(-20.0, 0.0), bpm, problem }
    }
    /// The same sound recorded another way: see `Kind::takes`. Without this it is the first of them.
    pub fn take(mut self, key: &str) -> Self {
        match self.patch.kind.take_named(key).and_then(|t| self.patch.in_take(t)) {
            Some(patch) => self.patch = patch,
            None => self.fails(format!("no take {key:?}")),
        }
        self
    }
    pub fn mix(mut self, level: f32, pan: f32) -> Self {
        (self.channel.level, self.channel.pan) = (level, pan);
        self
    }
    pub fn fade(mut self, points: &[(f64, f32)]) -> Self {
        self.channel.fader = points.to_vec();
        self
    }
    /// Dubwise behind it.
    pub fn through(mut self, effect: Effect) -> Self {
        self.channel.through = Some(Box::new(effect));
        self
    }
    /// dB to the effect of the track: always, or in some spans.
    pub fn sends(mut self, db: f32) -> Self {
        self.channel.sends(db);
        self
    }
    pub fn throws(mut self, spans: Spans, db: f32) -> Self {
        self.channel.throws(spans, db);
        self
    }
    pub fn check(&self) -> Result<(), String> {
        self.problem.as_ref().map_or(Ok(()), |p| Err(p.clone())).and(self.channel.check()).map_err(|e| format!("{}: {e}", self.label))
    }
    /// Nobody touches this any more.
    pub fn forget(&mut self, key: &str) {
        let knob = index_of(key).map(Knob::Param);
        self.turns.retain(|t| Some(t.knob) != knob);
    }
    fn fails(&mut self, what: String) {
        self.problem.get_or_insert(what);
    }
    fn add(&mut self, notes: Result<Vec<RenderNote>, String>) {
        match notes {
            Ok(notes) => self.notes.extend(notes),
            Err(e) => self.fails(e),
        }
    }

    /// Chords held down, for patterns or as they are: see [`chords`].
    pub fn holds(mut self, start: f64, text: &str) -> Self {
        let early = 0.012 * self.bpm / 60.0;
        self.add(chords(start, early, text));
        self
    }
    /// A line in sixteenths, straight.
    pub fn plays(self, start: f64, text: &str) -> Self {
        self.plays_in(start, 0.25, 0.0, text)
    }
    /// A line in steps of so many beats, with swing: see [`line`].
    pub fn plays_in(mut self, start: f64, step: f64, swing: f64, text: &str) -> Self {
        let beats = |seconds: f64| seconds * self.bpm / 60.0;
        let slide = f64::from(self.patch.get("play_slide").unwrap_or(90.0)) * 0.001;
        // The ear takes the arrival for the note, but hears the start: something in between.
        let how = Manner { step, swing, slide: beats((0.6 * slide).min(0.1)), rake: beats(0.075) };
        let notes = line(self.patch.kind, start, how, text);
        self.add(notes);
        self
    }

    /// Picks a pattern of the preset by its name, from a beat on, and turns the groove on; "" stops it.
    pub fn pattern(mut self, beat: f64, name: &str) -> Self {
        let slot = self.patch.grooves.iter().position(|g| !g.is_empty() && g.name() == name);
        if slot.is_none() && !name.is_empty() {
            let names: Vec<&str> = self.patch.grooves.iter().filter(|g| !g.is_empty()).map(|g| g.name()).collect();
            let has = names.join(", ");
            self.fails(format!("no pattern {name:?} any more; it has: {has}"));
        }
        // Before the chord that is meant for it, which is held a hair early.
        let beat = beat - 0.02 * self.bpm / 60.0;
        let part = self.click("groove_on", &[(beat, f32::from(u8::from(slot.is_some())))]);
        match slot {
            Some(slot) => part.click("groove_slot", &[(beat, slot as f32)]),
            None => part,
        }
    }
    /// Sets a parameter for the whole song.
    pub fn set(mut self, key: &str, value: f32) -> Self {
        match self.patch.get(key) {
            Some(_) => _ = self.patch.set(key, value),
            None => self.fails(format!("no parameter {key:?}")),
        }
        self
    }
    /// Turns a parameter, "wheel" or "pressure" along straight lines between (beat, value).
    pub fn turn(self, key: &str, points: &[(f64, f32)]) -> Self {
        self.moves(key, points, true)
    }
    /// The same in steps: switches, lists.
    pub fn click(self, key: &str, points: &[(f64, f32)]) -> Self {
        self.moves(key, points, false)
    }
    fn moves(mut self, key: &str, points: &[(f64, f32)], glides: bool) -> Self {
        let knob = match key {
            "wheel" => Some(Knob::Wheel),
            "pressure" => Some(Knob::Pressure),
            _ => {
                let word = words::spec(key).map(|w| Knob::Word(w.key));
                word.or(index_of(words::parameter(key)).map(Knob::Param))
            }
        };
        match knob {
            Some(new @ (Knob::Param(_) | Knob::Word(_))) if !glides => {
                // One switch, however many calls it is written in.
                let same = self.turns.iter_mut().find(|t| !t.glides && t.knob == new);
                match same {
                    Some(turn) => {
                        turn.points.extend(points);
                        turn.points.sort_by(|a, b| a.0.total_cmp(&b.0));
                    }
                    None => self.turns.push(Turn { knob: new, points: points.to_vec(), glides }),
                }
            }
            Some(knob) => self.turns.push(Turn { knob, points: points.to_vec(), glides }),
            None => self.fails(format!("no parameter {key:?}")),
        }
        self
    }

    /// Plays the part from the beat `from` for so many frames. `act` gets it all in order.
    fn perform(&self, from: f64, frames: usize, mut act: impl FnMut(Do)) {
        let beat_of = |frame: usize| from + frame as f64 / RATE * self.bpm / 60.0;
        let frame_of = |beat: f64| ((beat - from).max(0.0) * 60.0 / self.bpm * RATE).round() as usize;
        let mut events: Vec<(usize, bool, u8, f32)> = Vec::with_capacity(2 * self.notes.len());
        for n in &self.notes {
            let on = frame_of(n.beat);
            events.push((on, true, n.key, n.velocity));
            events.push((frame_of(n.beat + n.beats).max(on + 1), false, n.key, 0.0));
        }
        events.sort_by_key(|e| (e.0, e.1));
        // The rig as it gets by and by, and the rest of the knobs.
        let mut patch = self.patch.clone();
        let mut values = self.patch.values;
        let (mut at, mut next) = (0, 0);
        while at < frames {
            for turn in &self.turns {
                match (turn.knob, turn.at(beat_of(at))) {
                    (Knob::Param(i), Some(v)) => values[i] = v,
                    (Knob::Word(word), Some(v)) if patch.get(word) != Some(v) => {
                        let before = patch.rig;
                        patch.set(word, v);
                        set_knobs(&mut values, &knobs(&patch.values));
                        if patch.rig != before {
                            act(Do::Rig(&patch.rig, &values));
                        }
                    }
                    (Knob::Wheel, v) => act(Do::Wheel(v.unwrap_or(0.0))),
                    (Knob::Pressure, v) => act(Do::Pressure(v.unwrap_or(0.0))),
                    _ => {}
                }
            }
            act(Do::Values(&values));
            act(Do::Place(self.bpm, beat_of(at)));
            while let Some(&(_, on, key, velocity)) = events.get(next).filter(|e| e.0 <= at) {
                act(if on { Do::Press(key, velocity) } else { Do::Lift(key) });
                next += 1;
            }
            let end = events.get(next).map_or(frames, |e| e.0).min(at + 64).min(frames);
            act(Do::Run(at, end));
            at = end;
        }
    }

    pub fn render(&self, from: f64, frames: usize) -> Sound {
        self.play_on(silence(frames), from)
    }
    /// The sound at its place in the mix.
    pub fn strip(&self, from: f64, frames: usize) -> Strip {
        self.channel.strip(self.label, self.render(from, frames), from, self.bpm)
    }

    /// Plays over `out`: an effect takes what is there and gives it back at the same time, an instrument does
    /// not listen.
    pub fn play_on(&self, mut out: Sound, from: f64) -> Sound {
        let mut e: Engine = engine(&self.patch, RATE);
        let mut next: Option<RigChange> = None;
        let (frames, late) = (out[0].len(), e.latency());
        out.iter_mut().for_each(|x| x.resize(frames + late, 0.0));
        self.perform(from, frames + late, |what| match what {
            Do::Rig(rig, values) => next = Some(RigChange::new(e.rig(), rig, values, RATE)),
            Do::Values(v) => match &mut next {
                // The last one may still be coming in.
                Some(change) => {
                    change.values = *v;
                    if e.set_rig(change) {
                        next = None;
                    }
                }
                None => e.set_values(v),
            },
            Do::Place(bpm, beat) => e.transport(bpm, Some(beat)),
            Do::Wheel(v) => e.mod_wheel(v),
            Do::Pressure(v) => e.pressure(v),
            Do::Press(k, v) => e.note_on(k, v),
            Do::Lift(k) => e.note_off(k),
            Do::Run(a, b) => {
                let [l, r] = &mut out;
                e.process(&mut l[a..b], &mut r[a..b]);
            }
        });
        out.iter_mut().for_each(|x| drop(x.drain(..late)));
        out
    }

    /// The movements of its hands, at seconds from the start: for reading and checking.
    pub fn hands(&self, from: f64, frames: usize) -> Vec<(f64, Action)> {
        let mut p = Player::new(self.patch.kind, RATE);
        p.set_grooves(&self.patch.grooves);
        p.set_values(&self.patch.values);
        let mut rig = self.patch.rig;
        p.stand_on(wah(&rig, &knobs(&self.patch.values)));
        // As the engine has it: keys are heard so much later.
        p.lag(32);
        let mut out = Vec::new();
        self.perform(from, frames, |what| match what {
            Do::Rig(new, _) => rig = *new,
            Do::Values(v) => {
                p.set_values(v);
                p.stand_on(wah(&rig, &knobs(v)));
            }
            Do::Place(bpm, beat) => p.transport(bpm, Some(beat)),
            Do::Wheel(v) => p.mod_wheel(v),
            Do::Pressure(v) => p.pressure(v),
            Do::Press(k, v) => p.note_on(k, v),
            Do::Lift(k) => p.note_off(k),
            Do::Run(a, b) => p.advance(b - a, |offset, action| out.push(((a + offset) as f64 / RATE, action))),
        });
        out
    }
}

enum Do<'a> {
    /// Another rig, with the values that go with it.
    Rig(&'a Rig, &'a Values),
    Values(&'a Values),
    /// Tempo, and the beat this is.
    Place(f64, f64),
    Wheel(f32),
    Pressure(f32),
    Press(u8, f32),
    Lift(u8),
    /// From frame to frame.
    Run(usize, usize),
}
