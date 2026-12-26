//! How long a rig goes on after the last sound, for the host: it has to know when it may stop listening.

use super::graph::{End, Handle, Rig, BOXES, CABLES, HANDS};
use super::shelf::Model;
use super::Knobs;
use amp_kit::Category;
use dsp_kit::rates::RATE_BEATS;

/// So many dB down nothing is heard any more.
const GONE: f32 = 70.0;
/// Seconds after which one may as well say for ever.
const LONGEST: f32 = 90.0;
/// What amps, filters and tape need to come to rest.
const REST: f32 = 0.1;
/// And a tape that hisses: the noise goes a while after the music.
const HISS: f32 = 2.5;

/// Seconds in which something in the box goes round once, by the plain values of its knobs; 0: nothing does.
pub(super) fn round(model: &Model, value: impl Fn(usize) -> f32, bpm: f64) -> f32 {
    let value = |key: &str| model.knob(key).map(&value);
    // A length in the time of the song, or one of its own.
    if let Some(time) = value("time") {
        return match RATE_BEATS.get(time as usize) {
            Some(beats) => (60.0 * beats / bpm) as f32,
            None => value("free").map(|ms| 0.001 * ms).or(value("hz").map(|hz| 1.0 / hz)).unwrap_or(0.0),
        };
    }
    value("rate").map_or(0.0, |hz| 1.0 / hz.max(0.01))
}

/// Rounds of a loop with this gain until its sound is gone.
fn rounds(gain: f32) -> f32 {
    if gain < 1e-3 { 0.0 } else { GONE / (-20.0 * gain.min(0.999).log10()) }
}

impl Rig {
    /// Seconds until the last sound is gone, rather too many than too few; None: it goes on for ever, or nearly.
    pub fn tail(&self, knobs: &Knobs, hands: [f32; HANDS], bpm: f64) -> Option<f64> {
        let taken = |at: f32, on: Handle| {
            let pull = |(grip, up): (&Option<super::Grip>, f32)| grip.filter(|g| g.on == on).map_or(0.0, |g| (g.to - at) * up);
            at + self.hands.iter().zip(hands).map(pull).sum::<f32>()
        };
        let plan = self.plan();
        let gain = |i: usize| self.cables[i].map_or(0.0, |c| taken(c.gain, Handle::Cable(i as u8)));
        // Of every box: how long it rings by itself, how long one of its rounds is, and how much of it goes round.
        let (mut rings, mut turn, mut keeps) = ([0.0f32; BOXES], [0.0f32; BOXES], [0.0f32; BOXES]);
        for i in (0..BOXES).filter(|i| plan.heard[*i] && knobs[*i][0] >= 0.5) {
            let Some(m) = self.device(i) else { continue };
            let plain = |k: usize| {
                let on = Handle::Knob { place: i as u8, knob: k as u8 };
                m.knobs[k].from_normalized(taken(knobs[i][k + 1], on).clamp(0.0, 1.0))
            };
            let value = |key: &str| m.knob(key).map_or(0.0, plain);
            rings[i] = REST;
            match m.category {
                Category::Echoes => {
                    let heads = m.knob("heads").is_some();
                    turn[i] = round(&m, plain, bpm) * if heads { 3.0 } else { 1.0 };
                    // From 0.9 on it feeds itself.
                    keeps[i] = value("feedback") / 0.9;
                    rings[i] += turn[i] * (1.0 + rounds(keeps[i])) + if value("spring") > 0.0 { 3.0 } else { 0.0 };
                }
                Category::Spaces => rings[i] += value("decay") * GONE / 60.0 * 1.2 + 0.001 * value("predelay"),
                _ if value("hiss") > 0.0 => rings[i] += HISS,
                _ => {}
            }
        }
        let early = |to: End| (0..CABLES).filter(move |i| !plan.late[*i] && self.cables[*i].is_some_and(|c| c.to == to));
        let from = |i: usize| match self.cables[i].map(|c| c.from) {
            Some(End::Box(b)) => Some(usize::from(b)),
            _ => None,
        };
        // Along the longest way.
        let mut until = [0.0f32; BOXES];
        let longest = |to: End, until: &[f32; BOXES]| early(to).filter(|i| gain(*i) > 0.0).filter_map(from).fold(0.0, |t, b| until[b].max(t));
        for i in plan.order.map(usize::from) {
            until[i] = rings[i] + longest(End::Box(i as u8), &until);
        }
        // What comes back by a cable goes the same way again, every time softer by all it passes.
        let mut back = 0.0;
        for i in (0..CABLES).filter(|i| plan.late[*i] && gain(*i) > 0.0) {
            let Some((Some(start), End::Box(end))) = self.cables[i].map(|c| (from(i), c.to)) else { continue };
            let mut way = [0.0f32; BOXES];
            way[usize::from(end)] = 1.0;
            for b in plan.order.map(usize::from).into_iter().filter(|b| *b != usize::from(end)) {
                way[b] = early(End::Box(b as u8)).filter_map(|i| from(i).map(|f| way[f] * gain(i))).fold(0.0, f32::max);
            }
            back += way[start] * gain(i);
        }
        let kept = keeps.iter().fold(0.0, |a: f32, b| a.max(*b)) + back;
        let mut seconds = longest(End::Output, &until);
        if back > 0.0 {
            seconds += (turn.iter().sum::<f32>() + REST) * rounds(kept);
        }
        (kept < 0.98 && seconds < LONGEST).then_some(f64::from(seconds))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rig::Board;

    fn seconds(board: &Board, hands: [f32; 2]) -> Option<f64> {
        board.rig.tail(&board.knobs, hands, 120.0)
    }

    #[test]
    fn a_tail_is_as_long_as_its_longest_way() {
        let mut b = Board::EMPTY;
        let dotted = RATE_BEATS.iter().position(|beats| *beats == 1.5).unwrap() as f32;
        let echo = b.put("tape_echo", (0.0, 0.0), &[("time", dotted), ("feedback", 0.45), ("mix", 1.0)]).unwrap();
        let tank = b.put("spring", (0.0, 0.0), &[("decay", 3.0), ("mix", 1.0)]).unwrap();
        b.rig.connect(End::Input(0), End::Output, 1.0);
        assert_eq!(seconds(&b, [0.0; 2]), Some(0.0));
        b.rig.connect(End::Input(0), End::Box(tank), 1.0);
        b.rig.connect(End::Box(tank), End::Output, 1.0);
        let spring = seconds(&b, [0.0; 2]).unwrap();
        assert!((3.5..5.5).contains(&spring), "{spring}");
        // Dotted quarters of 0.75 s that lose 6 dB each.
        b.rig.connect(End::Input(0), End::Box(echo), 1.0);
        b.rig.connect(End::Box(echo), End::Box(tank), 1.0);
        let both = seconds(&b, [0.0; 2]).unwrap() - spring;
        assert!((9.0..11.0).contains(&both), "{both}");
        // A cable back makes it longer, and in the end endless; so does a hand on the repeats.
        let back = b.rig.connect(End::Box(tank), End::Box(echo), 0.2).unwrap();
        assert!(seconds(&b, [0.0; 2]).unwrap() > spring + both + 2.0);
        b.rig.hands[1] = Some(crate::rig::Grip { on: Handle::Cable(back as u8), to: 1.0 });
        assert_eq!(seconds(&b, [0.0, 1.0]), None);
        b.set(echo.into(), "feedback", 0.95);
        assert_eq!(seconds(&b, [0.0; 2]), None);
    }
}
