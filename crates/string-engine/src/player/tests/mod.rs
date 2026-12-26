//! A stage to play on, and what must be true whatever is played.

mod changes;
mod keys;
mod patterns;
mod pointed;
mod songs;
mod strokes;
mod wild;

use super::*;
use crate::kind::RIGHT_KEYS;
use crate::patch::{Degree, Grid, Patch, Step, Stroke};

pub(super) const RATE: f64 = 48_000.0;

/// What is known of a string from the actions alone.
#[derive(Clone, Copy, Debug)]
struct Wire {
    fret: f32,
    /// Semitones the finger pushes it up.
    pushed: f32,
    stopped: bool,
    /// Struck or bowed since it was last damped.
    rings: bool,
    bowed: bool,
}

/// A player, a clock, and everything it did.
pub(super) struct Stage {
    pub p: Player,
    pub kind: Kind,
    pub now: u64,
    pub out: Vec<(u64, Action)>,
    pub block: usize,
    /// Tempo and the beat the song starts at; None: it does not run.
    pub bpm: f64,
    pub song: Option<f64>,
    wires: [Wire; MAX_STRINGS],
    thrown: bool,
}

impl Stage {
    pub fn new(patch: &Patch) -> Self {
        let mut p = Player::new(patch.kind, RATE);
        p.set_grooves(&patch.grooves);
        p.set_values(&patch.values);
        p.stand_on(crate::rig::wah(&patch.rig, &crate::params::knobs(&patch.values)));
        let wires = [Wire { fret: 0.0, pushed: 0.0, stopped: false, rings: false, bowed: false }; MAX_STRINGS];
        Self { p, kind: patch.kind, now: 0, out: Vec::new(), block: 256, bpm: 120.0, song: None, wires, thrown: false }
    }
    /// Without chance and without touch turning styles into others.
    pub fn exact(kind: Kind) -> Self {
        Self::new(&plain(kind))
    }
    pub fn with(kind: Kind, values: &[(&str, f32)]) -> Self {
        Self::new(&values.iter().fold(plain(kind), |p, (key, v)| p.with(key, *v)))
    }

    pub fn on(&mut self, key: u8, velocity: f32) -> &mut Self {
        self.p.note_on(key, velocity);
        self
    }
    pub fn off(&mut self, key: u8) -> &mut Self {
        self.p.note_off(key);
        self
    }
    pub fn chord(&mut self, keys: &[u8]) -> &mut Self {
        keys.iter().for_each(|k| self.p.note_on(*k, 0.78));
        self
    }
    pub fn let_go(&mut self, keys: &[u8]) -> &mut Self {
        keys.iter().for_each(|k| self.p.note_off(*k));
        self
    }

    /// Plays on to a frame, in blocks, and checks every action on its way.
    pub fn until(&mut self, end: u64) -> &mut Self {
        while self.now < end {
            let n = self.block.min((end - self.now) as usize);
            let beat = self.song.map(|from| from + self.now as f64 / RATE * self.bpm / 60.0);
            self.p.transport(self.bpm, beat);
            let (mut last, now, first) = (0, self.now, self.out.len());
            let out = &mut self.out;
            self.p.advance(n, |offset, action| {
                assert!(offset < n && offset >= last, "in order and inside the block");
                last = offset;
                out.push((now + offset as u64, action));
            });
            for i in first..self.out.len() {
                let (t, action) = self.out[i];
                if let Err(wrong) = self.follow(action) {
                    let same = |a: &&(u64, Action)| a.1.string() == action.string();
                    let before: Vec<_> = self.out[..i].iter().rev().filter(same).take(8).map(|e| format!("  {e:?}\n")).collect();
                    panic!("{:?} at {t}: {action:?}: {wrong}\nbefore it:\n{}", self.kind, before.concat());
                }
            }
            self.now += n as u64;
        }
        self
    }
    pub fn seconds(&mut self, seconds: f64) -> &mut Self {
        self.until(self.now + (seconds * RATE).round() as u64)
    }
    /// Plays on to a beat, counted from frame 0 at the tempo of now.
    pub fn beats(&mut self, beat: f64) -> &mut Self {
        self.until((beat * 60.0 / self.bpm * RATE).round() as u64)
    }

    /// What a string can and cannot do.
    fn follow(&mut self, action: Action) -> Result<(), String> {
        let part = |v: f32| (0.0..=1.0).contains(&v);
        let kind = self.kind;
        if action.string().is_some_and(|s| s as usize >= kind.tuning().len()) {
            return Err("no such string".into());
        }
        let must = |ok: bool, what: &str, w: &Wire| if ok { Ok(()) } else { Err(format!("{what}; {w:?}")) };
        let w = action.string().map(|s| s as usize).map(|s| &mut self.wires[s]);
        match (action, w) {
            (Action::Stop { string, fret, how, noise }, Some(w)) => {
                must(fret <= f32::from(kind.frets()) && fret >= if string == 0 { -4.0 } else { 0.0 }, "on the neck", w)?;
                must(part(noise), "noise", w)?;
                match how {
                    Landing::Set => (w.rings, w.pushed) = (false, 0.0),
                    _ => must(w.stopped && w.rings, "only on a string that rings", w)?,
                }
                match how {
                    Landing::Hammer(f) => must(part(f) && fret > w.fret, "hammers go up", w)?,
                    Landing::Pull(f) => must(part(f) && fret < w.fret, "pulls go down", w)?,
                    Landing::Slide(t) => must(t > 0.0 && t < 1.5 && (w.fret != 0.0 || string == 0), "slides start at a fret", w)?,
                    Landing::Set => {}
                }
                (w.fret, w.stopped) = (fret, true);
            }
            (Action::Damp { seconds, .. }, Some(w)) => {
                must(seconds > 0.0 && seconds < 30.0, "numbers", w)?;
                must(!w.bowed, "the bow leaves first", w)?;
                (w.stopped, w.rings) = (false, false);
            }
            (Action::Touch { node, .. }, Some(w)) => must(node >= 0.0 && (w.stopped || node == 0.0), "on a stopped string", w)?,
            (Action::Push { semitones, seconds, .. }, Some(w)) => {
                must((0.0..=3.0).contains(&semitones) && seconds > 0.0 && w.rings, "only while it rings", w)?;
                w.pushed = semitones;
            }
            (Action::Strike { strike: k, .. }, Some(w)) => {
                let swings = kind.scale_length() as f32 * 2f32.powf(-w.fret / 12.0);
                must(k.place > 0.0 && k.place < 0.6 * swings, "where it swings", w)?;
                must([k.hardness, k.strength, k.snap, k.palm].into_iter().all(part) && k.strength > 0.0, "numbers", w)?;
                w.rings = w.stopped;
            }
            (Action::Bow { force, speed, place, seconds, .. }, Some(w)) => {
                must(part(force) && part(speed) && place > 0.0 && seconds > 0.0, "numbers", w)?;
                w.bowed = force > 0.0;
                w.rings |= w.bowed;
            }
            (Action::Throw { on }, _) => self.thrown = on,
            (action, _) => {
                let fine = match action {
                    Action::Palm { amount, .. } => part(amount),
                    Action::Bend { semitones } => semitones.abs() <= 24.0,
                    Action::Vibrato { semitones, hz, seconds } => (0.0..=1.0).contains(&semitones) && hz > 0.0 && seconds > 0.0,
                    Action::Knock { place, strength } => part(place) && part(strength),
                    Action::Splash { strength } => part(strength),
                    Action::Foot { to, seconds } => part(to) && seconds >= 0.0,
                    _ => false,
                };
                return if fine { Ok(()) } else { Err("numbers".into()) };
            }
        }
        Ok(())
    }

    /// Nothing rings, nothing is planned, nobody holds anything.
    pub fn assert_silent(&self, why: &str) {
        for (s, w) in self.wires.iter().enumerate() {
            assert!(!w.rings && !w.bowed, "{why}: {:?} string {s} still {w:?}", self.kind);
            let c = &self.p.hands.courses[s];
            assert!(!self.p.hands.sounds(s) && c.holder == Holder::Nobody, "{why}: {:?} string {s}: {c:?}", self.kind);
        }
        assert!(!self.thrown, "{why}: the echo is still open");
        assert!(self.p.is_idle(), "{why}: {:?} is not idle", self.kind);
    }

    pub fn strikes(&self) -> Vec<(u64, u8, Strike)> {
        self.strikes_from(0)
    }
    pub fn strikes_from(&self, frame: u64) -> Vec<(u64, u8, Strike)> {
        let strike = |(t, a): &(u64, Action)| match a {
            Action::Strike { string, strike } if *t >= frame => Some((*t, *string, *strike)),
            _ => None,
        };
        self.out.iter().filter_map(strike).collect()
    }
    /// The notes struck, as keys, with their frames; not the dead ones.
    pub fn notes(&self) -> Vec<(u64, u8)> {
        let mut at = [None; MAX_STRINGS];
        let mut out = Vec::new();
        for (t, a) in &self.out {
            match *a {
                Action::Stop { string, fret, .. } => at[string as usize] = Some(fret),
                Action::Damp { string, .. } => at[string as usize] = None,
                Action::Strike { string, .. } | Action::Bow { string, .. } => {
                    if let Some(fret) = at[string as usize] {
                        out.push((*t, (f32::from(self.kind.tuning()[string as usize]) + fret) as u8));
                    }
                }
                _ => {}
            }
        }
        out
    }
    pub fn keys(&self) -> Vec<u8> {
        self.notes().into_iter().map(|n| n.1).collect()
    }
    /// The keys that ring now, from the lowest string.
    pub fn sounding(&self) -> Vec<u8> {
        let ringing = self.wires.iter().zip(self.kind.tuning()).filter(|(w, _)| w.rings);
        ringing.map(|(w, open)| (f32::from(*open) + w.fret + w.pushed).round() as u8).collect()
    }
    /// Where a string was taken without being struck: hammers, pulls and slides.
    pub fn moves(&self) -> Vec<(u64, u8, Landing)> {
        let of = |(t, a): &(u64, Action)| match *a {
            Action::Stop { string, fret, how, .. } if how != Landing::Set => {
                Some((*t, (f32::from(self.kind.tuning()[string as usize]) + fret) as u8, how))
            }
            _ => None,
        };
        self.out.iter().filter_map(of).collect()
    }
}

fn plain(kind: Kind) -> Patch {
    let patch = Patch::init(kind).with("play_human", 0.0).with("play_touch", 0.0).with("groove_vary", 0.0).with("groove_swing", 0.0);
    patch.with("groove_feel", 0.0).with("play_velocity", 1.0)
}

/// Frames of milliseconds.
fn ms(ms: f64) -> u64 {
    (ms * 0.001 * RATE).round() as u64
}

fn style(kind: Kind, name: &str) -> u8 {
    kind.style_named(name).unwrap_or_else(|| panic!("{kind:?} has no {name}")) as u8
}

/// The key of a style.
fn style_key(kind: Kind, name: &str) -> u8 {
    kind.style_key() + style(kind, name)
}

/// A pattern of sixteenths: a style name or "." for each step.
fn pattern(kind: Kind, grid: Grid, steps: &str) -> Groove {
    let mut g = Groove::empty();
    g.grid = grid;
    let mut n = 0;
    for (step, word) in g.steps.iter_mut().zip(steps.split_whitespace()) {
        n += 1;
        if word != "." {
            *step = Step { on: true, style: style(kind, word), velocity: 0.78, ..Step::OFF };
        }
    }
    g.len = n;
    g
}

/// Keys for a note or a chord in the middle of each instrument.
fn some_keys(kind: Kind) -> &'static [u8] {
    if kind.is_guitar() { &[57, 60, 64] } else { &[36] }
}
