//! The drummer: the drum synth played from bars written as text, in a room, with a tape echo at hand.

use crate::sound::{frames, silence, Sound, RATE};
use amp_kit::{Echo, EchoSettings};
use bass_fx::{Reverb, ReverbSettings};
use drum_synth::{factory_kit, factory_sounds, render, Hit, Sound as Drum};

/// When (in beats) and how hard.
pub type Hits = Vec<(f64, f32)>;

/// Something to hit, and all the times it is.
struct Pad {
    name: &'static str,
    sound: Drum,
    gain: f32,
    pan: f32,
    /// Choked after so many beats, as a foot closes a hat.
    ring: f64,
    hits: Hits,
}

pub struct Kit {
    pads: Vec<Pad>,
    /// Loudness in the mix, in LUFS.
    pub level: f32,
    room: ReverbSettings,
    /// How far into its own soft ceiling the whole kit is driven: 0 is not at all.
    pub crunch: f32,
    /// What goes on the tape: hits of these pads between two beats.
    throws: Vec<(&'static str, f64, f64)>,
    tape: EchoSettings,
    problem: Option<String>,
}

impl Kit {
    pub fn new(level: f32) -> Self {
        let room = ReverbSettings { size: 0.25, decay: 0.5, damp: 0.5, lowcut: 180.0, duck: 0.0, mix: 0.12 };
        Self { pads: Vec::new(), level, room, crunch: 0.0, throws: Vec::new(), tape: EchoSettings::default(), problem: None }
    }
    pub fn room(mut self, size: f32, decay: f32, mix: f32) -> Self {
        (self.room.size, self.room.decay, self.room.mix) = (size, decay, mix);
        self
    }
    pub fn crunch(mut self, amount: f32) -> Self {
        self.crunch = amount;
        self
    }
    pub fn check(&self) -> Result<(), String> {
        self.problem.as_ref().map_or(Ok(()), |p| Err(p.clone()))
    }
    /// A sound of the default kit or of the factory list, by name, with some of its values changed.
    pub fn pad(mut self, name: &'static str, gain: f32, pan: f32, tweaks: &[(&str, f32)], hits: &[Hits]) -> Self {
        let all = factory_kit().into_iter().chain(factory_sounds());
        let Some((_, sound)) = all.into_iter().find(|s| s.0 == name) else {
            self.problem.get_or_insert(format!("there is no drum {name:?}"));
            return self;
        };
        let sound = tweaks.iter().fold(sound, |s, &(key, v)| s.with(key, v));
        let mut hits = hits.concat();
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        self.pads.push(Pad { name, sound, gain, pan, ring: 16.0, hits });
        self
    }
    /// Of the last pad.
    pub fn choked(mut self, beats: f64) -> Self {
        if let Some(p) = self.pads.last_mut() {
            p.ring = beats;
        }
        self
    }
    /// The hits of a drum between two beats go on the tape, `beats` long.
    pub fn throw(mut self, name: &'static str, spans: &[(f64, f64)], beats: f64, bpm: f64) -> Self {
        self.throws.extend(spans.iter().map(|s| (name, s.0, s.1)));
        let time = (beats * 60.0 / bpm) as f32;
        self.tape = EchoSettings { time, feedback: 0.62, tone: 0.4, wear: 0.5, send: 1.0, throw: false, duck: 0.0, width: 0.7 };
        self
    }

    /// Everything from the beat `from` on.
    pub fn render(&self, bpm: f64, from: f64, length: usize) -> Sound {
        let (mut out, mut tape) = (silence(length), silence(length));
        for (p, pad) in self.pads.iter().enumerate() {
            let at = |beat: f64| frames(((beat - from) * 60.0 / bpm).max(0.0));
            let sides = [(1.0 - pad.pan).min(1.0) * pad.gain, (1.0 + pad.pan).min(1.0) * pad.gain];
            for (i, &(beat, velocity)) in pad.hits.iter().enumerate().filter(|(_, h)| h.0 >= from) {
                let start = at(beat);
                // The next hit takes the place of this one, as on one and the same drum.
                let cut = pad.hits.get(i + 1).map_or(usize::MAX, |n| at(n.0) - start).min(frames(pad.ring * 60.0 / bpm));
                const FADE: usize = 1200;
                let seconds = (cut.saturating_add(FADE).min(length.saturating_sub(start)) as f64 / RATE).min(6.0);
                let hit = Hit { velocity, vary: 0.3, seed: (i * 7919 + p * 104_729 + 13) as u32, tune: 0.0 };
                let (l, r) = render(&pad.sound, hit, RATE, seconds);
                let thrown = self.throws.iter().any(|t| t.0 == pad.name && (t.1..t.2).contains(&beat));
                for (side, x) in [l, r].iter().enumerate() {
                    let room = length.saturating_sub(start);
                    for (k, x) in x.iter().enumerate().take(room.min(cut.saturating_add(FADE))) {
                        let open = if k < cut { 1.0 } else { 1.0 - (k - cut) as f32 / FADE as f32 };
                        let v = x * sides[side] * open;
                        out[side][start + k] += v;
                        if thrown {
                            tape[side][start + k] += v;
                        }
                    }
                }
            }
        }
        if !self.throws.is_empty() {
            self.echo(&tape, &mut out);
        }
        if self.room.mix > 0.0 {
            let mut room = Reverb::new(RATE);
            room.set(&self.room);
            let [l, r] = &mut out;
            room.process(l, r);
        }
        if self.crunch > 0.0 {
            let drive = 1.0 + 3.0 * self.crunch;
            out.iter_mut().flatten().for_each(|x| *x = (*x * drive).tanh() / drive.sqrt());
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

/// How the bars of a drummer are read.
#[derive(Clone, Copy)]
pub struct Time {
    /// Steps of a beat: 4 for sixteenths, 3 for a shuffle.
    pub steps: usize,
    /// Every other step is late, at 1 by a third of a step, as the Swing of the instruments.
    pub swing: f64,
}

impl Time {
    /// Hits from a pattern repeated over the bars `from..to`: X hard, x normal, o soft, `.` a ghost,
    /// `-` nothing; spaces and `|` are for the eye. It is one bar long, or some, from the first on.
    pub fn bars(&self, from: usize, to: usize, pattern: &str) -> Hits {
        let steps: Vec<char> = pattern.chars().filter(|c| !matches!(c, ' ' | '|')).collect();
        let bar = 4 * self.steps;
        assert_eq!(steps.len() % bar, 0, "not whole bars: {pattern}");
        let start = from * bar;
        (start..to * bar)
            .filter_map(|i| {
                let velocity: f32 = match steps[(i - start) % steps.len()] {
                    'X' => 1.0,
                    'x' => 0.8,
                    'o' => 0.55,
                    '.' => 0.3,
                    _ => return None,
                };
                // No two strokes of a hand are as hard.
                let differs = 0.06 * (((i * 7919 + 31) % 23) as f32 / 11.0 - 1.0);
                let late = if i % 2 == 1 { self.swing / 3.0 } else { 0.0 };
                Some(((i as f64 + late) / self.steps as f64, (velocity + differs).clamp(0.05, 1.0)))
            })
            .collect()
    }
}
