//! The drummer: a kit of Pads on its own engine, with its room, its glue and its grit, so that what
//! is heard is what Pads gives; and somebody who plays it.

mod chop;
mod feel;
pub mod tour;

pub use chop::Break;
pub use feel::{Feel, Marks, Time};

use crate::sound::{frames, silence, Sound, RATE};
use amp_kit::{Echo, EchoSettings};
use feel::{Mark, Stroke, Written};
use pads_engine::{kit_named, BusSettings, Controls, Engine, Kit};
use std::sync::Arc;

/// The pads of every ready-made kit.
pub const KICK: usize = 0;
pub const STICK: usize = 1;
pub const SNARE: usize = 2;
pub const CLAP: usize = 3;
/// A timbale, a rim shot, or brushes drawn over the head: see the kit.
pub const SNARE_2: usize = 4;
pub const FLOOR: usize = 5;
pub const CLOSED: usize = 6;
pub const FLOOR_2: usize = 7;
pub const PEDAL: usize = 8;
pub const LOW: usize = 9;
pub const OPEN: usize = 10;
pub const MID: usize = 11;
pub const HIGH_MID: usize = 12;
pub const CRASH: usize = 13;
pub const HIGH: usize = 14;
pub const RIDE: usize = 15;

/// Who hits what.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Limb {
    /// The hand that keeps time.
    Time,
    Foot,
    Hand,
    OtherFoot,
}

pub fn limb(pad: usize) -> Limb {
    match pad {
        KICK => Limb::Foot,
        PEDAL => Limb::OtherFoot,
        CLOSED | OPEN | CRASH | RIDE => Limb::Time,
        _ => Limb::Hand,
    }
}

/// A kit and the settings of the bus it runs into.
pub struct Desk {
    pub kit: Arc<Kit>,
    pub controls: Controls,
}

pub struct Drummer {
    desk: Desk,
    pub feel: Feel,
    rows: Vec<(usize, Marks)>,
    fills: Vec<(f64, f64)>,
    broken: Option<Break>,
    /// Loudness in the mix, in LUFS.
    pub level: f32,
    /// What goes on the tape: strokes of these pads between two beats.
    throws: Vec<(usize, f64, f64)>,
    tape: EchoSettings,
    problem: Option<String>,
}

impl Drummer {
    /// Somebody at a ready-made kit of Pads.
    pub fn new(kit: &str, feel: Feel, level: f32) -> Self {
        let ready = kit_named(kit);
        let problem = ready.is_none().then(|| format!("there is no kit {kit:?}"));
        let bus = ready.as_ref().map_or_else(BusSettings::default, |k| k.bus);
        let controls = bus.on(Controls { volume: 1.0, ..Controls::default() });
        let desk = Desk { kit: Arc::new(ready.map_or_else(Kit::new, |k| k.kit)), controls };
        let (rows, fills, throws) = (Vec::new(), Vec::new(), Vec::new());
        Self { desk, feel, rows, fills, broken: None, level, throws, tape: EchoSettings::default(), problem }
    }
    /// Turns the knobs of the room and the bus away from where the kit has them.
    pub fn bus(mut self, change: impl FnOnce(&mut Controls)) -> Self {
        change(&mut self.desk.controls);
        self
    }
    /// A pad louder or softer than in the kit, in dB.
    pub fn turned(mut self, pad: usize, db: f32) -> Self {
        let p = &mut Arc::make_mut(&mut self.desk.kit).pads[pad];
        *p = p.clone().with("level", p.get("level") + db);
        self
    }
    /// What is played on a pad.
    pub fn on(mut self, pad: usize, marks: &[Marks]) -> Self {
        self.rows.push((pad, marks.concat()));
        self
    }
    /// One stroke at each of these beats.
    pub fn hits(self, pad: usize, hits: &[(f64, f32)]) -> Self {
        let marks = hits.iter().map(|h| Written { beat: h.0, step: 0.25, mark: Mark::Stroke(h.1) }).collect();
        self.on(pad, &[marks])
    }
    /// From one beat to another it is a fill: it leans forward and grows.
    pub fn fills(mut self, spans: &[(f64, f64)]) -> Self {
        self.fills.extend_from_slice(spans);
        self
    }
    /// A break that is cut up, besides what is played.
    pub fn chopped(mut self, broken: Result<Break, String>) -> Self {
        match broken {
            Ok(b) => self.broken = Some(b),
            Err(e) => drop(self.problem.get_or_insert(e)),
        }
        self
    }
    /// The strokes of a drum between two beats go on the tape, `beats` long.
    pub fn throw(mut self, pad: usize, spans: &[(f64, f64)], beats: f64, bpm: f64) -> Self {
        self.throws.extend(spans.iter().map(|s| (pad, s.0, s.1)));
        let time = (beats * 60.0 / bpm) as f32;
        self.tape = EchoSettings { time, feedback: 0.62, tone: 0.4, wear: 0.5, send: 1.0, throw: false, duck: 0.0, width: 0.7 };
        self
    }

    /// What is written, as somebody plays it: the hand that keeps time leaves its hat for a crash (the
    /// foot closes that then), and for a fill, which takes both hands.
    fn played(&self) -> Vec<(usize, Marks)> {
        let near = |a: f64, b: f64| (a - b).abs() < 0.01;
        let crashes: Vec<f64> = self.rows.iter().filter(|r| r.0 == CRASH).flat_map(|r| r.1.iter().map(|w| w.beat)).collect();
        let crash = |w: &Written| crashes.iter().any(|c| near(*c, w.beat));
        let fill = |w: &Written| self.fills.iter().any(|f| (f.0..f.1).contains(&w.beat));
        let mut out = Vec::new();
        for (pad, marks) in &self.rows {
            if !matches!(*pad, CLOSED | OPEN | RIDE) {
                out.push((*pad, marks.clone()));
                continue;
            }
            out.push((*pad, marks.iter().filter(|w| !crash(w) && !fill(w)).copied().collect()));
            if *pad == CLOSED {
                let feet = marks.iter().filter(|w| crash(w)).map(|w| Written { mark: Mark::Stroke(0.4), ..*w }).collect();
                out.push((PEDAL, feet));
            }
        }
        out
    }

    /// Whether the kit is there, and whether somebody with two hands and two feet can play this.
    pub fn check(&self) -> Result<(), String> {
        if let Some(p) = &self.problem {
            return Err(p.clone());
        }
        two_hands(&self.played())?;
        self.broken.as_ref().map_or(Ok(()), |b| two_hands(&b.rows))
    }

    /// Everything from the beat `from` on.
    pub fn render(&self, bpm: f64, from: f64, length: usize) -> Sound {
        let seed = self.rows.len() as u32 * 31 + bpm as u32;
        let strokes = |rows: &[(usize, Marks)]| -> Vec<Stroke> {
            let start = from * 60.0 / bpm;
            // A stroke just before the first beat is of that beat.
            let all = self.feel.play(rows, &self.fills, bpm, seed);
            all.into_iter().filter(|s| s.0 > start - 0.04).map(|s| ((s.0 - start).max(0.0), s.1, s.2)).collect()
        };
        let played = self.played();
        let mut out = perform(&self.desk.kit, self.desk.controls, &strokes(&played), length);
        if let Some(b) = &self.broken {
            mix(&mut out, &b.render(&self.desk, &self.feel, bpm, from, length, seed), 1.0);
        }
        if !self.throws.is_empty() {
            let kept = |pad: usize, beat: f64| self.throws.iter().any(|t| t.0 == pad && (t.1..t.2).contains(&beat));
            let rows: Vec<(usize, Marks)> =
                played.iter().map(|(pad, m)| (*pad, m.iter().filter(|w| kept(*pad, w.beat)).copied().collect())).collect();
            let near = Controls { room: 0.0, glue: 0.0, grit: 0.0, clip: 0.0, ..self.desk.controls };
            self.echo(&perform(&self.desk.kit, near, &strokes(&rows), length), &mut out);
        }
        out
    }

    fn echo(&self, from: &Sound, out: &mut Sound) {
        let mut echo = Echo::new(RATE);
        echo.set(&self.tape);
        let mut wet = [[0.0f32; 64]; 2];
        for start in (0..from[0].len()).step_by(64) {
            let end = (start + 64).min(from[0].len());
            let n = end - start;
            let [l, r] = &mut wet;
            echo.process([&from[0][start..end], &from[1][start..end]], [&mut l[..n], &mut r[..n]]);
            for (side, wet) in out.iter_mut().zip(&wet) {
                side[start..end].iter_mut().zip(wet).for_each(|(a, b)| *a += 0.8 * b);
            }
        }
    }
}

fn mix(to: &mut Sound, from: &Sound, gain: f32) {
    for (to, from) in to.iter_mut().zip(from) {
        to.iter_mut().zip(from).for_each(|(a, b)| *a += gain * b);
    }
}

/// Strokes on a kit, through an engine as in the plugin. `strokes` are in order.
fn perform(kit: &Arc<Kit>, controls: Controls, strokes: &[Stroke], length: usize) -> Sound {
    const BLOCK: usize = 512;
    let mut engine = Engine::new(RATE, BLOCK);
    engine.controls = controls;
    drop(engine.set_kit(Arc::clone(kit)));
    let mut out = silence(length);
    let mut next = strokes.iter().peekable();
    let mut at = 0;
    while at < length {
        while let Some(&&(_, pad, force)) = next.peek().filter(|s| frames(s.0) <= at) {
            engine.note_on(pad, force);
            next.next();
        }
        let until = next.peek().map_or(length, |s| frames(s.0)).min(length).min(at + BLOCK);
        engine.process(until - at);
        let (l, r) = engine.bus(0);
        out[0][at..until].copy_from_slice(l);
        out[1][at..until].copy_from_slice(r);
        at = until;
    }
    out
}

/// No more than two strokes of hands on one step, each foot once.
fn two_hands(rows: &[(usize, Marks)]) -> Result<(), String> {
    let mut all: Vec<(i64, Limb)> =
        rows.iter().flat_map(|(pad, marks)| marks.iter().map(move |w| ((w.beat * 1000.0).round() as i64, limb(*pad)))).collect();
    all.sort_by_key(|x| x.0);
    for at in all.chunk_by(|a, b| b.0 - a.0 < 15) {
        let hands = at.iter().filter(|x| matches!(x.1, Limb::Time | Limb::Hand)).count();
        if hands > 2 {
            let beat = at[0].0 as f64 / 1000.0;
            return Err(format!("three hands at beat {:.2} of bar {}", beat % 4.0 + 1.0, (beat / 4.0) as usize));
        }
    }
    Ok(())
}
