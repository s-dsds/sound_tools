//! From what a hand does to what a string feels: which finger, how hard, at what angle.

use crate::kind::Kind;
use crate::player::{Strike, Tool};
use string_model::{Pluck, Tip};

/// Angle of the hardest snap, in radians: enough to slap back, and still partly across the board,
/// which is where the bridge listens.
const STEEPEST: f64 = 1.3;
/// Below this hardness a pick is hardly held.
const LOOSELY: f64 = 0.4;

/// What strikes the string: a tool of the player with this much Attack.
pub fn tip(kind: Kind, tool: Tool, hardness: f32) -> Tip {
    let h = f64::from(hardness);
    match tool {
        Tool::Thumb => Tip::THUMB.blend(Tip::SIDE, (1.6 * h).min(1.0)),
        // On a double bass the whole side of the finger, on the others its tip.
        Tool::Finger if kind == Kind::Upright => Tip::hardness(0.22 + 0.55 * h),
        Tool::Finger => Tip::hardness(0.36 + 0.42 * h),
        // A thin pick gives way before the string does; a thick one lets go at once. Held loosely it
        // only strokes the string.
        Tool::Pick if h < LOOSELY => Tip::SIDE.blend(Tip::NAIL, h / LOOSELY),
        Tool::Pick => Tip::NAIL.blend(Tip::PICK, (h - LOOSELY) / (1.0 - LOOSELY)),
        Tool::Felt => Tip::FELT.blend(Tip::NAIL, 0.5 * h),
        Tool::Palm => Tip::THUMB,
    }
}

/// One stroke on one string. `ring_on`: how much of what still rings the finger leaves alone.
pub fn pluck(kind: Kind, s: &Strike, ring_on: f64) -> Pluck {
    Pluck {
        place: s.place.into(),
        strength: s.strength.into(),
        // Little by little: only a finger that hooks under the string pulls it off the board.
        angle: STEEPEST * f64::from(s.snap.clamp(0.0, 1.0)).powf(1.2),
        tip: tip(kind, s.tool, s.hardness),
        ring_on,
    }
}

/// The flat hand on the strings.
pub fn slap(s: &Strike) -> string_model::Strike {
    string_model::Strike { place: s.place.into(), strength: s.strength.into(), hard: 0.2 + 0.5 * f64::from(s.hardness) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn harder_is_narrower_and_quicker_with_every_tool() {
        for kind in Kind::ALL {
            for tool in [Tool::Thumb, Tool::Finger, Tool::Pick, Tool::Felt] {
                let all = [0.0, 0.5, 1.0].map(|h| tip(kind, tool, h));
                assert!(all.windows(2).all(|w| w[1].width <= w[0].width && w[1].release <= w[0].release), "{kind:?} {tool:?}: {all:?}");
            }
        }
        assert!(tip(Kind::Roots, Tool::Thumb, 1.0).release > tip(Kind::Roots, Tool::Felt, 0.0).release);
    }
}
