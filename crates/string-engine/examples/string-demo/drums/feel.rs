//! How a drummer is not a machine: bars written as text, and what hands and feet make of them. Each
//! limb has a place of its own against the beat and wanders slowly around it, soft strokes are looser
//! than loud ones, force grows through a phrase, and a fill leans forward.

use super::{limb, Limb};

/// What is written on a step.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mark {
    /// One stroke of this force.
    Stroke(f32),
    /// One of the hand that keeps time: its force is in the accents of the [`Feel`].
    Time(f32),
    /// A stroke with a soft one just before it.
    Flam,
    /// Two strokes within the step.
    Double,
    /// The stick bounces through the step.
    Buzz,
}

/// A mark, where it is and how long its step is, in beats.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Written {
    pub beat: f64,
    pub step: f64,
    pub mark: Mark,
}

pub type Marks = Vec<Written>;

/// A stroke as it is played: seconds, pad, force.
pub type Stroke = (f64, usize, f32);

/// How the bars of a drummer are read.
#[derive(Clone, Copy)]
pub struct Time {
    /// Steps of a beat: 4 for sixteenths, 3 for a shuffle.
    pub steps: usize,
    /// Every other step is late, at 1 by a third of a step, as the Swing of the instruments.
    pub swing: f64,
    /// Force of the hand that keeps time, step by step, over and over: strong and weak.
    pub accents: &'static [f32],
}

impl Time {
    /// Marks from a pattern repeated over the bars `from..to`: X hard, x normal, o soft, `.` a ghost,
    /// h the hand that keeps time, F a flam, D a double, B a buzz, `-` nothing; spaces and `|` are for
    /// the eye. It is one bar long, or some, from the first on.
    pub fn bars(&self, from: usize, to: usize, pattern: &str) -> Marks {
        let steps: Vec<char> = pattern.chars().filter(|c| !matches!(c, ' ' | '|')).collect();
        let bar = 4 * self.steps;
        assert_eq!(steps.len() % bar, 0, "not whole bars: {pattern}");
        let start = from * bar;
        (start..to * bar)
            .filter_map(|i| {
                let mark = match steps[(i - start) % steps.len()] {
                    'X' => Mark::Stroke(0.95),
                    'x' => Mark::Stroke(0.7),
                    'o' => Mark::Stroke(0.42),
                    '.' => Mark::Stroke(0.19),
                    'h' => Mark::Time(self.accents[i % self.accents.len()]),
                    'F' => Mark::Flam,
                    'D' => Mark::Double,
                    'B' => Mark::Buzz,
                    '-' => return None,
                    other => panic!("{other:?} is no stroke: {pattern}"),
                };
                let late = if i % 2 == 1 { self.swing / 3.0 } else { 0.0 };
                Some(Written { beat: (i as f64 + late) / self.steps as f64, step: 1.0 / self.steps as f64, mark })
            })
            .collect()
    }
}

/// How somebody plays. Milliseconds are behind the beat, before it where they are negative.
#[derive(Clone, Copy)]
pub struct Feel {
    /// Where the hand that keeps time is, the foot, and the loud strokes of the other hand.
    pub time: f64,
    pub foot: f64,
    pub backbeat: f64,
    /// 1 is a good drummer on a good day, 0 a machine.
    pub loose: f64,
    /// How far before the beat a fill has got at its end.
    pub push: f64,
    /// By how much force grows through the bars of a phrase.
    pub lift: f32,
    pub phrase: usize,
}

impl Feel {
    /// Heavy: everything a little late, the stick latest.
    pub const LAID_BACK: Feel = Feel { time: 1.0, foot: 6.0, backbeat: 11.0, loose: 0.9, push: 5.0, lift: 0.05, phrase: 4 };
    /// The hat pulls, nothing drags.
    pub const DRIVING: Feel = Feel { time: -4.0, foot: 0.0, backbeat: 1.0, loose: 0.7, push: 7.0, lift: 0.08, phrase: 4 };
    pub const POCKET: Feel = Feel { time: -1.0, foot: 0.0, backbeat: 7.0, loose: 0.9, push: 6.0, lift: 0.06, phrase: 4 };
    /// The ride leads, the brushes answer.
    pub const SWINGING: Feel = Feel { time: -5.0, foot: 1.0, backbeat: 5.0, loose: 1.2, push: 4.0, lift: 0.1, phrase: 8 };
    pub const EAGER: Feel = Feel { time: -2.0, foot: -1.0, backbeat: 4.0, loose: 1.1, push: 8.0, lift: 0.06, phrase: 2 };

    /// The strokes of these rows (a pad and what is written for it) at a tempo, in order. A fill is
    /// from one beat to another.
    pub fn play(&self, rows: &[(usize, Marks)], fills: &[(f64, f64)], bpm: f64, seed: u32) -> Vec<Stroke> {
        let second = 60.0 / bpm;
        let mut out: Vec<Stroke> = Vec::new();
        for &(pad, ref marks) in rows {
            let limb = limb(pad);
            for w in marks {
                let i = (w.beat * 96.0).round() as u32;
                let dice = |n: u32| noise(seed ^ (pad as u32 * 977 + n), i);
                let force = match w.mark {
                    Mark::Stroke(force) | Mark::Time(force) => force,
                    Mark::Flam => 0.95,
                    Mark::Double => 0.7,
                    Mark::Buzz => 0.36,
                };
                let ghost = force < 0.3 && limb == Limb::Hand;
                let place = match limb {
                    Limb::Time => self.time,
                    Limb::Foot => self.foot,
                    Limb::Hand if force > 0.6 => self.backbeat,
                    // What is between the backbeats follows neither hand closely.
                    Limb::Hand | Limb::OtherFoot => 0.5 * (self.time + self.backbeat),
                };
                // A limb drifts by a few milliseconds over some bars, and no two strokes are the same.
                let drift = 2.6 * wander(seed ^ (limb as u32 * 7717 + 5), w.beat / 7.0);
                let jitter = if ghost { 4.0 } else { 1.7 } * dice(1);
                // How far into a fill this is, if it is in one.
                let fill = fills.iter().find(|f| (f.0..f.1).contains(&w.beat)).map(|f| (w.beat - f.0) / (f.1 - f.0).max(0.01));
                let lean = fill.map_or(0.0, |at| self.push * at);
                let ms = place + self.loose * (drift + jitter) - lean;

                let bar = w.beat / 4.0;
                let through = (bar / self.phrase as f64).fract() as f32;
                let phrase = 1.0 + self.lift * (through - 0.5) + if bar.fract() < 0.01 && through < 0.01 { 0.03 } else { 0.0 };
                let grows = fill.map_or(1.0, |at| 0.94 + 0.12 * at as f32);
                let force = force * phrase * grows * (1.0 + 0.07 * dice(2) as f32);
                let at = w.beat * second + 0.001 * ms;
                let mut stroke = |later: f64, share: f32| out.push((at + later, pad, (force * share).clamp(0.02, 1.0)));
                let step = w.step * second;
                match w.mark {
                    Mark::Stroke(_) | Mark::Time(_) => stroke(0.0, 1.0),
                    Mark::Flam => {
                        stroke(-0.027 - 0.004 * dice(3), 0.3);
                        stroke(0.0, 1.0);
                    }
                    Mark::Double => {
                        stroke(0.0, 1.0);
                        stroke(0.5 * step, 0.74);
                    }
                    Mark::Buzz => {
                        // It bounces lower and faster until the other hand comes down.
                        let bounces = (step / 0.03).floor().clamp(2.0, 5.0) as i32;
                        for b in 0..bounces {
                            let x = f64::from(b) / f64::from(bounces);
                            stroke(step * x * (1.12 - 0.12 * x), 0.8f32.powi(b));
                        }
                    }
                }
            }
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        out
    }
}

/// From -1 to 1, mostly in the middle, always the same for the same numbers.
fn noise(seed: u32, i: u32) -> f64 {
    let mut x = seed.wrapping_mul(0x9e37_79b9) ^ i.wrapping_mul(0x85eb_ca6b);
    let mut next = || {
        x = x.wrapping_add(0x6d2b_79f5);
        let mut z = (x ^ (x >> 15)).wrapping_mul(x | 1);
        z ^= z.wrapping_add((z ^ (z >> 7)).wrapping_mul(z | 61));
        f64::from(z ^ (z >> 14)) / f64::from(u32::MAX)
    };
    next() + next() - 1.0
}

/// A smooth line through [`noise`].
fn wander(seed: u32, x: f64) -> f64 {
    let (i, t) = (x.floor(), x.fract());
    let at = |k: f64| noise(seed, (i + k) as u32);
    let s = t * t * (3.0 - 2.0 * t);
    at(0.0) + (at(1.0) - at(0.0)) * s
}
