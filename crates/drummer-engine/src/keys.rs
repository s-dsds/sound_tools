//! Which key plays what. The first sixteen are laid out as on most drum machines, so that a pattern written for
//! another kit plays here too; above them is what only a kit with a drummer can do.

use crate::pieces::{CRASHES, HATS, KICK, RIDE, SNARE, SPLASH, TOMS};

/// The key of the kick: C-3 of a tracker, C2 of a keyboard.
pub const FIRST: u8 = 36;

/// What a key asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Kick,
    CrossStick,
    Snare,
    /// A soft stroke now and the loud one 24 ms later.
    Flam,
    RimShot,
    /// From the highest (0) to the lowest (3).
    Tom(u8),
    /// With the foot where Hat Foot says.
    Hat,
    /// The foot closes the pair.
    HatFoot,
    HatOpen,
    /// The foot half off while the key is down, the shoulder of the stick on the edge.
    HatHalf,
    /// The foot claps the pair and lets it ring.
    HatSplash,
    Crash(u8),
    Ride,
    RideBell,
    RideEdge,
    Splash,
    /// Both hands close on the cymbals.
    Hush,
    /// The stick pressed into the snare, as long as the key is down, 120 ms at most.
    Buzz,
}

impl Act {
    /// The piece it is heard on.
    pub fn piece(self) -> Option<usize> {
        Some(match self {
            Act::Kick => KICK,
            Act::CrossStick | Act::Snare | Act::Flam | Act::RimShot | Act::Buzz => SNARE,
            Act::Tom(n) => TOMS + usize::from(n.min(3)),
            Act::Hat | Act::HatOpen | Act::HatHalf | Act::HatFoot | Act::HatSplash => HATS,
            Act::Crash(n) => CRASHES + usize::from(n.min(1)),
            Act::Ride | Act::RideBell | Act::RideEdge => RIDE,
            Act::Splash => SPLASH,
            Act::Hush => return None,
        })
    }

    /// Whether a hand does it, and not a foot.
    pub fn by_hand(self) -> bool {
        !matches!(self, Act::Kick | Act::HatFoot | Act::HatSplash)
    }
}

pub struct Key {
    pub act: Act,
    pub name: &'static str,
}

const fn key(act: Act, name: &'static str) -> Key {
    Key { act, name }
}

pub static KEYS: [Key; 24] = [
    key(Act::Kick, "Kick"),
    key(Act::CrossStick, "Cross-stick"),
    key(Act::Snare, "Snare"),
    key(Act::Flam, "Flam (loud 24 ms late)"),
    key(Act::RimShot, "Rim shot"),
    key(Act::Tom(3), "Floor tom"),
    key(Act::Hat, "Hat at Hat Foot"),
    key(Act::Tom(2), "Low tom"),
    key(Act::HatFoot, "Hat closed by foot"),
    key(Act::Tom(1), "Mid tom"),
    key(Act::HatOpen, "Hat open"),
    key(Act::Tom(1), "Mid tom, other key"),
    key(Act::Tom(0), "High tom"),
    key(Act::Crash(0), "Crash 1"),
    key(Act::Tom(0), "High tom, other key"),
    key(Act::Ride, "Ride"),
    key(Act::HatHalf, "Hat half open, held"),
    key(Act::RideBell, "Ride bell"),
    key(Act::HatSplash, "Hat splashed by foot"),
    key(Act::Splash, "Splash"),
    key(Act::Hush, "Hands on the cymbals"),
    key(Act::Crash(1), "Crash 2"),
    key(Act::Buzz, "Snare buzz, held"),
    key(Act::RideEdge, "Ride on the edge"),
];

pub fn act_of(key: u8) -> Option<Act> {
    KEYS.get(usize::from(key.checked_sub(FIRST)?)).map(|k| k.act)
}

/// The first key that does this.
pub fn key_of(act: Act) -> u8 {
    FIRST + KEYS.iter().position(|k| k.act == act).unwrap_or(0) as u8
}
