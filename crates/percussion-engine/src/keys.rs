//! Which key plays what.

/// The lowest key: C-3 of a tracker, C2 of a keyboard.
pub const FIRST: u8 = 36;

/// How a hand meets a skin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Touch {
    /// Fingers near the edge that jump off: the note of the drum.
    Open,
    /// Finger tips that snap on it and leave: a crack with little note under it.
    Slap,
    /// The same, and the hand stays: a crack and nothing after it.
    Closed,
    /// The palm in the middle.
    Bass,
    /// The heel of a hand that lies on the skin.
    Heel,
    /// The finger tips of a hand that lies on the skin.
    Tip,
    /// A stick.
    Stick,
}

/// What a key asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// A drum of [`crate::skin::DRUMS`] and how it is struck.
    Skin(u8, Touch),
    BellMouth,
    BellNeck,
    /// Struck, shaken forward, struck with a hand on the jingles, shaken back.
    Tambourine,
    TambourineShake,
    TambourineHeld,
    TambourineBack,
    ShakerForward,
    ShakerBack,
    Claps,
    Snap,
    Shell,
    Woodblock,
    Clave,
    TriangleOpen,
    TriangleHeld,
}

pub const TUMBA: u8 = 0;
pub const CONGA: u8 = 1;
pub const QUINTO: u8 = 2;
pub const BONGO_LOW: u8 = 3;
pub const BONGO_HIGH: u8 = 4;
pub const TIMBALE_HIGH: u8 = 5;
pub const TIMBALE_LOW: u8 = 6;
/// Skins: the pieces from 0 on.
pub const SKINS: usize = 7;
pub const BELL: usize = 7;
pub const SHELL: usize = 8;
pub const TRIANGLE: usize = 9;
pub const TAMBOURINE: usize = 10;
pub const SHAKER: usize = 11;
pub const CLAPS: usize = 12;
pub const SNAP: usize = 13;
pub const WOODBLOCK: usize = 14;
pub const CLAVE: usize = 15;
pub const PIECES: usize = 16;

/// The six groups that have a fader of their own.
pub const SKIN_GROUP: usize = 0;
pub const BELL_GROUP: usize = 1;
pub const TAMBOURINE_GROUP: usize = 2;
pub const SHAKER_GROUP: usize = 3;
pub const CLAP_GROUP: usize = 4;
pub const WOOD_GROUP: usize = 5;
pub const GROUPS: usize = 6;

/// Which group a piece belongs to.
pub fn group_of(piece: usize) -> usize {
    match piece {
        BELL | SHELL | TRIANGLE => BELL_GROUP,
        TAMBOURINE => TAMBOURINE_GROUP,
        SHAKER => SHAKER_GROUP,
        CLAPS | SNAP => CLAP_GROUP,
        WOODBLOCK | CLAVE => WOOD_GROUP,
        _ => SKIN_GROUP,
    }
}

impl Act {
    /// The piece it is heard on.
    pub fn piece(self) -> usize {
        match self {
            Act::Skin(drum, _) => usize::from(drum).min(SKINS - 1),
            Act::BellMouth | Act::BellNeck => BELL,
            Act::Shell => SHELL,
            Act::TriangleOpen | Act::TriangleHeld => TRIANGLE,
            Act::Tambourine | Act::TambourineShake | Act::TambourineHeld | Act::TambourineBack => TAMBOURINE,
            Act::ShakerForward | Act::ShakerBack => SHAKER,
            Act::Claps => CLAPS,
            Act::Snap => SNAP,
            Act::Woodblock => WOODBLOCK,
            Act::Clave => CLAVE,
        }
    }
}

pub struct Key {
    pub act: Act,
    pub name: &'static str,
}

const fn key(act: Act, name: &'static str) -> Key {
    Key { act, name }
}

pub static KEYS: [Key; 27] = [
    key(Act::Skin(TUMBA, Touch::Bass), "Tumba bass"),
    key(Act::Skin(CONGA, Touch::Heel), "Conga heel"),
    key(Act::Skin(TUMBA, Touch::Open), "Tumba open"),
    key(Act::Skin(CONGA, Touch::Tip), "Conga tip"),
    key(Act::Skin(CONGA, Touch::Open), "Conga open"),
    key(Act::Skin(CONGA, Touch::Slap), "Conga slap"),
    key(Act::Skin(QUINTO, Touch::Open), "Quinto open"),
    key(Act::Skin(CONGA, Touch::Closed), "Conga closed slap"),
    key(Act::Skin(BONGO_LOW, Touch::Open), "Bongo low"),
    key(Act::Skin(BONGO_HIGH, Touch::Open), "Bongo high"),
    key(Act::BellMouth, "Cowbell mouth"),
    key(Act::BellNeck, "Cowbell neck"),
    key(Act::Tambourine, "Tambourine hit"),
    key(Act::TambourineShake, "Tambourine shake"),
    key(Act::TambourineHeld, "Tambourine held"),
    key(Act::TambourineBack, "Tambourine shake back"),
    key(Act::ShakerForward, "Shaker forward"),
    key(Act::ShakerBack, "Shaker back"),
    key(Act::Claps, "Claps"),
    key(Act::Snap, "Finger snap"),
    key(Act::Skin(TIMBALE_HIGH, Touch::Stick), "Timbale high"),
    key(Act::Skin(TIMBALE_LOW, Touch::Stick), "Timbale low"),
    key(Act::Shell, "Timbale shell"),
    key(Act::Woodblock, "Woodblock"),
    key(Act::Clave, "Clave"),
    key(Act::TriangleOpen, "Triangle open"),
    key(Act::TriangleHeld, "Triangle held"),
];

pub fn act_of(key: u8) -> Option<Act> {
    KEYS.get(usize::from(key.checked_sub(FIRST)?)).map(|k| k.act)
}

/// The key that does this.
pub fn key_of(act: Act) -> u8 {
    FIRST + KEYS.iter().position(|k| k.act == act).unwrap_or(0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_are_where_the_patterns_expect_them() {
        // C-3, E-3, C-4, E-4, C-5 of a tracker.
        let at = |key: u8| act_of(key).unwrap();
        assert_eq!(at(36), Act::Skin(TUMBA, Touch::Bass));
        assert_eq!(at(40), Act::Skin(CONGA, Touch::Open));
        assert_eq!((at(48), at(52), at(60), at(62)), (Act::Tambourine, Act::ShakerForward, Act::Clave, Act::TriangleHeld));
        assert_eq!((act_of(35), act_of(63)), (None, None));
        for (i, k) in KEYS.iter().enumerate() {
            assert_eq!(key_of(k.act), 36 + i as u8, "{} is there twice", k.name);
            assert!(k.act.piece() < PIECES);
        }
    }
}
