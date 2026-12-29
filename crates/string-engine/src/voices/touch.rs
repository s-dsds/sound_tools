//! From what a hand does to what a string feels: which finger, how hard, at what angle.

use crate::kind::Kind;
use crate::player::{Strike, Tool};
use string_model::{Pluck, Tip};

/// Angle of the hardest snap, in radians: enough to slap back, and still partly across the board,
/// which is where the bridge listens.
const STEEPEST: f64 = 1.3;
/// That of a pop: all but straight up.
const POPPED: f64 = 1.4;
/// Below this hardness a pick is hardly held.
const LOOSELY: f64 = 0.4;

/// What strikes the string: a tool of the player with this much Attack.
pub fn tip(kind: Kind, tool: Tool, hardness: f32) -> Tip {
    let h = f64::from(hardness);
    match tool {
        Tool::Thumb => Tip::THUMB.blend(Tip::SIDE, (1.6 * h).min(1.0)),
        // On a double bass the whole side of the finger, on the others its tip.
        Tool::Finger if kind == Kind::Upright => Tip::hardness(0.22 + 0.55 * h),
        Tool::Finger | Tool::Pop => Tip::hardness(0.36 + 0.42 * h),
        // A thin pick gives way before the string does; a thick one lets go at once. Held loosely it
        // only strokes the string.
        Tool::Pick if h < LOOSELY => Tip::SIDE.blend(Tip::NAIL, h / LOOSELY),
        Tool::Pick => Tip::NAIL.blend(Tip::PICK, (h - LOOSELY) / (1.0 - LOOSELY)),
        Tool::Felt => Tip::FELT.blend(Tip::NAIL, 0.5 * h),
        Tool::Palm | Tool::Slap => Tip::THUMB,
    }
}

/// How much is heard of skin and pick on the windings, against what the model has for a tool: on a
/// string that rings, and on a dead one, where it is half of the sound. A microphone in front of a
/// double bass hears the finger; under an amp that brightens it, a pick needs little to be heard.
const CONTACT: [(f64, f64); Kind::INSTRUMENTS.len()] = [(1.2, 1.0), (0.65, 0.4), (0.65, 0.48), (1.0, 1.0)];
/// Fingertips on the thin strings of a guitar.
const FINGERTIPS: f64 = 0.4;
/// How much longer it goes on rubbing on a dead string than the model has it.
const DEAD: f64 = 1.5;

/// One stroke on one string. `ring_on`: how much of what still rings the finger leaves alone. `dead`:
/// other fingers lie on it.
pub fn pluck(kind: Kind, s: &Strike, ring_on: f64, dead: bool) -> Pluck {
    let tip = tip(kind, s.tool, s.hardness);
    let (rings, dies) = CONTACT[kind as usize];
    let skin = if kind.is_guitar() && s.tool != Tool::Pick { FINGERTIPS } else { 1.0 };
    // Soft flesh rolls over the windings, a nail and a pick catch on them.
    let h = f64::from(s.hardness);
    let brushes = if s.tool == Tool::Pick { (0.1 + 0.9 * h / LOOSELY).min(1.0) } else { 1.0 };
    // A light touch glides where a hard one bites: the noise falls faster than the note does.
    let bites = (f64::from(s.strength) / 0.5).powf(if dead { 1.0 } else { 0.8 });
    let catches = (0.35 + 1.2 * h) * brushes * bites;
    let scrape = (tip.scrape * catches * skin * if dead { dies } else { rings }).min(1.0);
    // The harder it goes, the sooner it is over the string.
    let rub = tip.rub * if dead { DEAD } else { 1.0 } * (1.25 - 0.5 * f64::from(s.strength));
    let tip = Tip { scrape, rub, ..tip };
    Pluck {
        place: s.place.into(),
        strength: s.strength.into(),
        // Little by little: only a finger that hooks under the string pulls it off the board.
        angle: if s.tool == Tool::Pop { POPPED } else { STEEPEST * f64::from(s.snap.clamp(0.0, 1.0)).powf(1.2) },
        tip,
        ring_on,
    }
}

/// The flat hand on the strings.
pub fn slap(s: &Strike) -> string_model::Strike {
    string_model::Strike { place: s.place.into(), strength: s.strength.into(), hard: 0.2 + 0.5 * f64::from(s.hardness) }
}

/// The thumb of a hand that slaps: hard, there is bone in it.
pub fn thump(s: &Strike) -> string_model::Strike {
    // The model never throws it slower than some speed; a thumb that falls half as hard falls half as fast.
    let strength = (1.29 * f64::from(s.strength) - 0.15).clamp(0.0, 1.0);
    string_model::Strike { place: s.place.into(), strength, hard: 0.75 + 0.25 * f64::from(s.hardness) }
}

/// How fast the string hits the last frets under this stroke, for [`string_model::Rig::clack`]. `growl`: how close it
/// lies to them. Thin strings weigh less.
pub fn clack(s: &Strike, string: usize, growl: f64) -> f64 {
    let by = match s.tool {
        Tool::Slap => 0.9,
        Tool::Pop => 3.1,
        _ => return 0.0,
    };
    by * f64::from(s.strength) * (0.6 + growl) * if s.tool == Tool::Slap { [1.0, 1.0, 0.85, 0.7][string.min(3)] } else { 1.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn harder_is_narrower_and_quicker_with_every_tool() {
        for kind in Kind::INSTRUMENTS {
            for tool in [Tool::Thumb, Tool::Finger, Tool::Pick, Tool::Felt] {
                let all = [0.0, 0.5, 1.0].map(|h| tip(kind, tool, h));
                assert!(all.windows(2).all(|w| w[1].width <= w[0].width && w[1].release <= w[0].release), "{kind:?} {tool:?}: {all:?}");
            }
        }
        assert!(tip(Kind::Roots, Tool::Thumb, 1.0).release > tip(Kind::Roots, Tool::Felt, 0.0).release);
    }
}
