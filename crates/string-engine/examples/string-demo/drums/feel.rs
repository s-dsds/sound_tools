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

#[cfg(test)]
mod tests {
    use super::super::{CLOSED, KICK, SNARE};
    use super::*;

    const T: Time = Time { steps: 4, swing: 0.0, accents: &[0.7, 0.2, 0.45, 0.2] };

    /// Milliseconds after the grid of sixteenths, of every stroke on a pad.
    fn offsets(strokes: &[Stroke], pad: usize, bpm: f64) -> Vec<f64> {
        let step = 60.0 / bpm / 4.0;
        strokes.iter().filter(|s| s.1 == pad).map(|s| 1000.0 * (s.0 - (s.0 / step).round() * step)).collect()
    }
    fn mean(x: &[f64]) -> f64 {
        x.iter().sum::<f64>() / x.len() as f64
    }

    #[test]
    fn the_backbeat_is_late_the_hat_early_and_no_two_strokes_are_alike_yet_always_the_same() {
        let rows = [(SNARE, T.bars(0, 16, "---- X--- ---- X---")), (CLOSED, T.bars(0, 16, "h-h- h-h- h-h- h-h-"))];
        let played = Feel::LAID_BACK.play(&rows, &[], 80.0, 7);
        assert_eq!(played, Feel::LAID_BACK.play(&rows, &[], 80.0, 7));
        let (snare, hat) = (offsets(&played, SNARE, 80.0), offsets(&played, CLOSED, 80.0));
        assert!((mean(&snare) - 11.0).abs() < 2.5 && (mean(&hat) - 1.0).abs() < 2.0, "{} {}", mean(&snare), mean(&hat));
        let spread = snare.iter().fold(0.0f64, |m, x| m.max((x - mean(&snare)).abs()));
        assert!((0.5..6.0).contains(&spread), "{spread}");
        assert!(snare.windows(2).all(|w| w[0] != w[1]));
    }

    #[test]
    fn a_fill_leans_forward_and_grows() {
        let rows = [(SNARE, T.bars(0, 8, "xxxx xxxx xxxx xxxx"))];
        let ends = |fills: &[(f64, f64)]| {
            let played = Feel::DRIVING.play(&rows, fills, 120.0, 3);
            let last: Vec<&Stroke> = played.iter().filter(|s| (31.0..32.0).contains(&(s.0 * 2.0 + 0.05))).collect();
            (last.iter().map(|s| s.0).sum::<f64>() / last.len() as f64, last.iter().map(|s| s.2).sum::<f32>())
        };
        let (plain, fill) = (ends(&[]), ends(&[(30.0, 32.0)]));
        assert!((3.0..8.0).contains(&(1000.0 * (plain.0 - fill.0))), "{} s, {} s", plain.0, fill.0);
        assert!(fill.1 > plain.1);
    }

    #[test]
    fn flams_doubles_and_buzzes_are_more_strokes_the_loud_one_where_it_is_written() {
        let of = |p: &str| Feel { loose: 0.0, ..Feel::POCKET }.play(&[(SNARE, T.bars(0, 1, p))], &[], 100.0, 1);
        assert_eq!((of("X--- ---- ---- ----").len(), of("F--- ---- ---- ----").len(), of("D--- ---- ---- ----").len()), (1, 2, 2));
        let flam = of("---- F--- ---- ----");
        assert!(flam[0].2 < 0.5 * flam[1].2 && (0.02..0.035).contains(&(flam[1].0 - flam[0].0)));
        let buzz = of("---- B--- ---- ----");
        assert!(buzz.len() > 3 && buzz.windows(2).all(|w| w[1].2 < w[0].2));
    }

    #[test]
    fn nobody_has_three_hands() {
        let one = || T.bars(0, 1, "X--- ---- ---- ----");
        assert!(super::super::two_hands(&[(KICK, one()), (SNARE, one()), (CLOSED, one())]).is_ok());
        assert!(super::super::two_hands(&[(5, one()), (SNARE, one()), (CLOSED, one())]).is_err());
    }
}
