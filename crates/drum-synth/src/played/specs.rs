//! What can be set on the played drums. One table per model; the first entry is the tuning, the
//! last three (Mic, Drive, Level) are the same everywhere.

use crate::{Shape, Spec};

const fn percent(key: &'static str, name: &'static str, default: f32, hint: &'static str) -> Spec {
    Spec { key, name, min: 0.0, max: 1.0, default, shape: Shape::Percent, hint }
}

const fn choice(key: &'static str, name: &'static str, labels: &'static [&'static str], hint: &'static str) -> Spec {
    Spec { key, name, min: 0.0, max: (labels.len() - 1) as f32, default: 0.0, shape: Shape::Choice(labels), hint }
}

const fn tune(hint: &'static str) -> Spec {
    Spec { key: "tune", name: "Tune", min: -12.0, max: 12.0, default: 0.0, shape: Shape::Linear { decimals: 1, unit: "st" }, hint }
}

const fn size(min: f32, max: f32, default: f32, hint: &'static str) -> Spec {
    Spec { key: "size", name: "Size", min, max, default, shape: Shape::Linear { decimals: 1, unit: "in" }, hint }
}

const fn decay(min: f32, max: f32, default: f32, hint: &'static str) -> Spec {
    Spec { key: "decay", name: "Decay", min, max, default, shape: Shape::Log { decimals: 2, unit: "s" }, hint }
}

const fn mic(default: f32) -> Spec {
    percent("mic", "Mic", default, "Where it is heard from: right at the drum, or from above the kit with the floor in it.")
}

const fn drive(default: f32) -> Spec {
    percent("drive", "Drive", default, "How hot it goes to tape: rounds the peak and thickens what is under it.")
}

const LEVEL: Spec = Spec {
    key: "level",
    name: "Level",
    min: -12.0,
    max: 12.0,
    default: 0.0,
    shape: Shape::Linear { decimals: 1, unit: "dB" },
    hint: "How loud this sound is beside the others.",
};

/// Values of the kick, by position in [`KICK`].
pub mod kick {
    pub const SIZE: usize = 1;
    pub const DECAY: usize = 2;
    pub const MUFFLE: usize = 3;
    pub const FRONT: usize = 4;
    pub const BEATER: usize = 5;
    pub const BURY: usize = 6;
    pub const PLACE: usize = 7;
    pub const BEND: usize = 8;
    pub const SLAP: usize = 9;
    pub const MIC: usize = 10;
    pub const DRIVE: usize = 11;
    #[cfg(test)]
    pub const LEVEL: usize = 12;
}

pub const KICK: [Spec; 13] = [
    tune("How tight the heads are; 0 is where a drum of this size sits well."),
    size(16.0, 26.0, 22.0, "Across the head: small is quick and round, large is slow and deep."),
    decay(0.08, 1.5, 0.32, "How long the low note rings if nothing lies on the head."),
    percent("muffle", "Pillow", 0.37, "What lies against the head: it takes the high notes first, then the ring."),
    percent("front", "Front head", 0.21, "Off, with a hole in it, or closed: closed is rounder and rings on."),
    percent("beater", "Beater", 0.2, "What hits it: soft lamb's wool, felt, hard felt, then wood."),
    percent("bury", "Bury", 0.58, "Whether the beater jumps back or is left on the head, which chokes the note."),
    percent("place", "Place", 0.12, "Where the beater lands: the middle is all weight, further out has more note."),
    percent("bend", "Bend", 0.5, "How much a hard hit stretches the head, so that it starts sharp and falls."),
    percent("slap", "Slap", 0.32, "How near a microphone is to the beater: the knock on top of the weight."),
    mic(0.29),
    drive(0.28),
    LEVEL,
];

pub mod snare {
    pub const DECAY: usize = 1;
    pub const MUFFLE: usize = 2;
    pub const DEPTH: usize = 3;
    pub const SHELL: usize = 4;
    pub const BOTTOM: usize = 5;
    pub const WIRES: usize = 6;
    pub const STRAINER: usize = 7;
    pub const WITH: usize = 8;
    pub const RIM: usize = 9;
    pub const TIP: usize = 10;
    pub const PLACE: usize = 11;
    pub const BEND: usize = 12;
    pub const MIC: usize = 13;
    pub const DRIVE: usize = 14;
    #[cfg(test)]
    pub const LEVEL: usize = 15;
}

/// What a snare can be hit with.
pub const WITH: [&str; 3] = ["Stick", "Brush tap", "Brush sweep"];

pub const SNARE: [Spec; 16] = [
    tune("How tight the top head is; 0 is a medium 14-inch drum."),
    decay(0.06, 2.0, 1.45, "How long the heads ring if nothing lies on them."),
    percent("muffle", "Muffle", 0.44, "Tape or a wallet on the head: it takes the high rings first, then the note."),
    Spec {
        key: "depth",
        name: "Depth",
        min: 3.0,
        max: 8.0,
        default: 5.5,
        shape: Shape::Linear { decimals: 1, unit: "in" },
        hint: "Height of the shell: shallow speaks quickly, deep has more weight under it.",
    },
    percent("shell", "Shell", 0.3, "Wood, dry and warm, to bell metal, with a ring of its own."),
    percent("bottom", "Bottom head", 0.5, "How tight the lower head is against the upper: slack is fat, tight is crisp."),
    percent("wires", "Wires", 0.9, "How many strands lie on the lower head; at 0 they are off."),
    percent("strainer", "Strainer", 0.38, "How firmly the wires are pulled up: loose rattles on, tight stops at once."),
    choice("with", "Hit with", &WITH, "A stick, or wire brushes tapped or drawn across the head."),
    percent("rim", "Rim", 0.0, "How much of the stick also lands on the hoop: all of it is a rim shot."),
    percent("tip", "Tip", 0.35, "How hard and light the stick is: a fat wooden one to a small nylon one."),
    percent("place", "Place", 0.16, "Where the stick lands, from the middle to the edge."),
    percent("bend", "Bend", 0.55, "How much a hard hit stretches the head, so that it starts sharp and falls."),
    mic(0.3),
    drive(0.15),
    LEVEL,
];

pub mod tom {
    pub const SIZE: usize = 1;
    pub const DECAY: usize = 2;
    pub const MUFFLE: usize = 3;
    pub const BOTTOM: usize = 4;
    pub const SHELL: usize = 5;
    pub const RIM: usize = 6;
    pub const TIP: usize = 7;
    pub const PLACE: usize = 8;
    pub const BEND: usize = 9;
    pub const MIC: usize = 10;
    pub const DRIVE: usize = 11;
    #[cfg(test)]
    pub const LEVEL: usize = 12;
}

pub const TOM: [Spec; 13] = [
    tune("How tight the heads are; 0 is where a drum of this size sits well."),
    size(8.0, 18.0, 13.0, "Across the head: 10 and 12 are rack toms, 16 and 18 stand on the floor."),
    decay(0.1, 3.0, 0.8, "How long the note rings if nothing lies on the head."),
    percent("muffle", "Muffle", 0.45, "Tape or a cloth on the head: it takes the high rings first, then the note."),
    percent("bottom", "Bottom head", 0.5, "Off, as on concert toms and timbales, or on, which makes the note longer and rounder."),
    percent("shell", "Shell", 0.15, "Wood, dry and warm, to metal, with a ring of its own."),
    percent("rim", "Rim", 0.0, "How much of the stick also lands on the hoop."),
    percent("tip", "Tip", 0.35, "How hard and light the stick is: a felt mallet, a fat wooden one, a thin one."),
    percent("place", "Place", 0.4, "Where the stick lands, from the middle to the edge."),
    percent("bend", "Bend", 0.35, "How much a hard hit stretches the head, so that it starts sharp and falls."),
    mic(0.25),
    drive(0.25),
    LEVEL,
];

pub mod hat {
    pub const OPEN: usize = 1;
    pub const DECAY: usize = 2;
    pub const WITH: usize = 3;
    pub const EDGE: usize = 4;
    pub const WEIGHT: usize = 5;
    pub const SIZZLE: usize = 6;
    pub const TONE: usize = 7;
    pub const TIP: usize = 8;
    pub const MIC: usize = 9;
    pub const DRIVE: usize = 10;
    #[cfg(test)]
    pub const LEVEL: usize = 11;
}

/// What sets a hi-hat off.
pub const HAT_WITH: [&str; 3] = ["Stick", "Foot", "Foot splash"];

pub const HAT: [Spec; 12] = [
    tune("Pitch of the pair; 0 is a medium pair of 14 inches."),
    percent("open", "Open", 0.12, "How far the foot is off: pressed tight, just touching, half open, free."),
    decay(0.1, 4.0, 1.4, "How long the cymbals ring when they hang free; touching each other takes most of it."),
    choice("with", "Hit with", &HAT_WITH, "A stick, the foot closing the pair, or the foot clapping it and letting go."),
    percent("edge", "Edge", 0.35, "Tip on top (small and dry) to shoulder on the edge (wide and loud)."),
    percent("weight", "Weight", 0.45, "Thin and dark to heavy and cutting."),
    percent("sizzle", "Sizzle", 0.4, "How much the two chatter against each other while they nearly touch."),
    percent("tone", "Tone", 0.45, "Old and dull to new and bright."),
    percent("tip", "Tip", 0.45, "How hard the stick is: wood to nylon."),
    mic(0.3),
    drive(0.1),
    LEVEL,
];

pub mod cymbal {
    pub const SIZE: usize = 1;
    pub const DECAY: usize = 2;
    pub const WEIGHT: usize = 3;
    pub const PLACE: usize = 4;
    pub const TIP: usize = 5;
    pub const BLOOM: usize = 6;
    pub const TRASH: usize = 7;
    pub const TONE: usize = 8;
    pub const RIVETS: usize = 9;
    pub const MIC: usize = 10;
    pub const DRIVE: usize = 11;
    #[cfg(test)]
    pub const LEVEL: usize = 12;
}

pub const CYMBAL: [Spec; 13] = [
    tune("Pitch of the whole cymbal."),
    size(8.0, 24.0, 17.0, "Across: 8 to 12 is a splash, 16 to 18 a crash, 20 and more a ride."),
    decay(0.3, 12.0, 4.0, "How long the low part rings; the high part is always gone sooner."),
    percent("weight", "Weight", 0.35, "Thin (dark, opens at once) to heavy (a clear ping, slow to open)."),
    percent("place", "Place", 0.0, "Where it is hit: the edge, the bow, the bell."),
    percent("tip", "Stick", 0.1, "Shoulder of a stick, wooden tip, nylon tip."),
    percent("bloom", "Bloom", 0.55, "How far a hard hit sets the high part going after the low one."),
    percent("trash", "Trash", 0.1, "Hammered even and smooth, to bent and nasty."),
    percent("tone", "Tone", 0.5, "Old and dull to new and bright."),
    percent("rivets", "Rivets", 0.0, "Loose rivets that dance on the cymbal while it rings."),
    mic(0.5),
    drive(0.05),
    LEVEL,
];

pub mod stick {
    pub const KIND: usize = 1;
    pub const DECAY: usize = 2;
    pub const HOLLOW: usize = 3;
    pub const HARD: usize = 4;
    pub const PLACE: usize = 5;
    pub const RING: usize = 6;
    pub const MIC: usize = 7;
    pub const DRIVE: usize = 8;
    #[cfg(test)]
    pub const LEVEL: usize = 9;
}

/// What is struck when it is not a drum or a cymbal.
pub const KINDS: [&str; 7] = ["Side stick", "Rim", "Sticks", "Clave", "Woodblock", "Cowbell", "Hands"];

pub const STICK: [Spec; 10] = [
    tune("Pitch of the wood or metal."),
    choice("kind", "Kind", &KINDS, "What is struck: a stick laid across the snare, its rim, two sticks, small percussion, hands."),
    Spec {
        key: "decay",
        name: "Decay",
        min: 0.3,
        max: 3.0,
        default: 1.0,
        shape: Shape::LogPercent,
        hint: "How long it rings, against what is usual for it.",
    },
    percent("hollow", "Hollow", 0.5, "How much of the drum or the air inside answers under the wood."),
    percent("hard", "Hard", 0.5, "How hard the two things that meet are: a knock to a click."),
    percent("place", "Place", 0.4, "Where it is held or struck, which changes which notes speak."),
    percent("ring", "Ring", 0.25, "How freely it is held: gripped and dry, to loose and singing."),
    mic(0.25),
    drive(0.1),
    LEVEL,
];

pub mod hand {
    pub const SIZE: usize = 1;
    pub const DECAY: usize = 2;
    pub const STROKE: usize = 3;
    pub const SKIN: usize = 4;
    pub const AIR: usize = 5;
    pub const PLACE: usize = 6;
    pub const BEND: usize = 7;
    pub const MIC: usize = 8;
    pub const DRIVE: usize = 9;
    #[cfg(test)]
    pub const LEVEL: usize = 10;
}

/// How a hand meets a skin.
pub const STROKES: [&str; 4] = ["Open", "Slap", "Bass", "Muted"];

pub const HAND: [Spec; 11] = [
    tune("How tight the skin is; 0 is where a drum of this size sits well."),
    size(6.0, 18.0, 11.0, "Across the skin: 7 and 8 are bongos, 11 to 13 congas, 16 and more low drums."),
    decay(0.08, 2.5, 0.55, "How long the note rings."),
    choice("stroke", "Stroke", &STROKES, "Fingers that leave, a slap, the palm in the middle, a hand that stays."),
    percent("skin", "Skin", 0.4, "Thick hide, dark and dry, to thin plastic."),
    percent("air", "Air", 0.5, "How much the air in the body speaks under the note."),
    percent("place", "Place", 0.65, "Where the hand lands, from the middle to the edge."),
    percent("bend", "Bend", 0.3, "How much a hard hit stretches the skin, so that it starts sharp and falls."),
    mic(0.25),
    drive(0.1),
    LEVEL,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_positions_name_the_right_specs() {
        let check = |specs: &[Spec], names: &[(usize, &str)]| {
            assert_eq!(specs.len(), names.len() + 1);
            for &(i, key) in names {
                assert_eq!(specs[i].key, key);
            }
        };
        use kick::*;
        check(
            &KICK,
            &[
                (SIZE, "size"), (DECAY, "decay"), (MUFFLE, "muffle"), (FRONT, "front"), (BEATER, "beater"), (BURY, "bury"),
                (PLACE, "place"), (BEND, "bend"), (SLAP, "slap"), (MIC, "mic"), (DRIVE, "drive"), (LEVEL, "level"),
            ],
        );
        check(
            &SNARE,
            &[
                (snare::DECAY, "decay"), (snare::MUFFLE, "muffle"), (snare::DEPTH, "depth"), (snare::SHELL, "shell"),
                (snare::BOTTOM, "bottom"), (snare::WIRES, "wires"), (snare::STRAINER, "strainer"), (snare::WITH, "with"),
                (snare::RIM, "rim"), (snare::TIP, "tip"), (snare::PLACE, "place"), (snare::BEND, "bend"), (snare::MIC, "mic"),
                (snare::DRIVE, "drive"), (snare::LEVEL, "level"),
            ],
        );
        check(
            &TOM,
            &[
                (tom::SIZE, "size"), (tom::DECAY, "decay"), (tom::MUFFLE, "muffle"), (tom::BOTTOM, "bottom"), (tom::SHELL, "shell"),
                (tom::RIM, "rim"), (tom::TIP, "tip"), (tom::PLACE, "place"), (tom::BEND, "bend"), (tom::MIC, "mic"),
                (tom::DRIVE, "drive"), (tom::LEVEL, "level"),
            ],
        );
        check(
            &HAT,
            &[
                (hat::OPEN, "open"), (hat::DECAY, "decay"), (hat::WITH, "with"), (hat::EDGE, "edge"), (hat::WEIGHT, "weight"),
                (hat::SIZZLE, "sizzle"), (hat::TONE, "tone"), (hat::TIP, "tip"), (hat::MIC, "mic"), (hat::DRIVE, "drive"),
                (hat::LEVEL, "level"),
            ],
        );
        check(
            &CYMBAL,
            &[
                (cymbal::SIZE, "size"), (cymbal::DECAY, "decay"), (cymbal::WEIGHT, "weight"), (cymbal::PLACE, "place"),
                (cymbal::TIP, "tip"), (cymbal::BLOOM, "bloom"), (cymbal::TRASH, "trash"), (cymbal::TONE, "tone"),
                (cymbal::RIVETS, "rivets"), (cymbal::MIC, "mic"), (cymbal::DRIVE, "drive"), (cymbal::LEVEL, "level"),
            ],
        );
        check(
            &STICK,
            &[
                (stick::KIND, "kind"), (stick::DECAY, "decay"), (stick::HOLLOW, "hollow"), (stick::HARD, "hard"),
                (stick::PLACE, "place"), (stick::RING, "ring"), (stick::MIC, "mic"), (stick::DRIVE, "drive"), (stick::LEVEL, "level"),
            ],
        );
        check(
            &HAND,
            &[
                (hand::SIZE, "size"), (hand::DECAY, "decay"), (hand::STROKE, "stroke"), (hand::SKIN, "skin"), (hand::AIR, "air"),
                (hand::PLACE, "place"), (hand::BEND, "bend"), (hand::MIC, "mic"), (hand::DRIVE, "drive"), (hand::LEVEL, "level"),
            ],
        );
    }
}
