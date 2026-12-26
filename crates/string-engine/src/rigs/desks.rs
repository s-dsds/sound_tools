//! The factory sounds of the effect. Written like the rigs of the shop: see the module above.
//!
//! What goes into echoes and springs has cables of its own beside the dry sound, for that is what the pads of
//! the desk work on: Throw opens the way into the echoes, Drop closes the dry one.

use super::{read, Fits, Recipe};
use crate::rig::Board;
use std::sync::LazyLock;

/// Shelves of the effect: the category of its sounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    Echo,
    Springs,
    Rooms,
    Desks,
    Sweeps,
}

impl Group {
    pub const ALL: [Group; 5] = [Group::Echo, Group::Springs, Group::Rooms, Group::Desks, Group::Sweeps];
    pub const fn name(self) -> &'static str {
        ["Echo", "Springs", "Rooms & Plates", "Whole Desks", "Sweeps"][self as usize]
    }
}

/// One factory sound of the effect.
#[derive(Clone, Debug)]
pub struct Desk {
    pub group: Group,
    /// What it is and what it is for, in a sentence or two.
    pub about: &'static str,
    /// Its name is in its rig.
    pub board: Board,
    /// Parameters besides the rig, by key.
    pub values: &'static [(&'static str, f32)],
}

impl Desk {
    pub fn name(&self) -> &str {
        self.board.rig.name.as_str()
    }
}

/// How one is written down: as a [`Recipe`], with what is only here.
struct Plan {
    name: &'static str,
    group: Group,
    about: &'static str,
    boxes: &'static [(&'static str, &'static str, &'static str)],
    cables: &'static str,
    /// What the two hands move, and how far.
    hands: [(&'static str, f32); 2],
    values: &'static [(&'static str, f32)],
}

fn build(p: &Plan) -> Result<Board, String> {
    let (group, fits) = (super::Group::Clean, Fits::Both);
    read(&Recipe { name: p.name, group, fits, about: p.about, boxes: p.boxes, cables: p.cables, hands: p.hands })
}

static DESKS: LazyLock<Vec<Desk>> = LazyLock::new(|| {
    let made = |p: &Plan| build(p).ok().map(|board| Desk { group: p.group, about: p.about, board, values: p.values });
    PLANS.iter().filter_map(made).collect()
});

/// All of them, by group. Built on first use, not for the audio thread.
pub fn desks() -> &'static [Desk] {
    &DESKS
}

pub fn named(name: &str) -> Option<&'static Desk> {
    desks().iter().find(|d| d.name().eq_ignore_ascii_case(name))
}

/// What a new effect holds: nothing is heard of it until somebody throws, kicks or pulls something up.
pub fn start() -> Board {
    build(&START).unwrap_or(Board::EMPTY)
}

const START: Plan = Plan {
    name: "",
    group: Group::Desks,
    about: "",
    boxes: &[
        ("cut", "big_knob", "highpass=250_Hz lowpass=5000"),
        ("echo", "tape_echo", "time=1/4. feedback=0.45 tone=0.4 wear=0.35 duck=0.2 width=0.5 mix=1"),
        ("tank", "spring", "decay=2.4 drip=0.5 tone=0.45 mix=1"),
    ],
    cables: "in > out | in > cut > echo*0 > out*0.8 | cut > tank*0 > out*0.5 | echo > tank*0.3",
    hands: [("cut > echo", 1.0), ("cut > tank", 1.0)],
    values: &[],
};

const PLANS: &[Plan] = &[
    Plan {
        name: "Dub Station",
        group: Group::Desks,
        about: "Echo into springs behind the big knob, and the dry sound past it all. For a skank, or anything with holes in it.",
        boxes: &[
            ("cut", "big_knob", "highpass=250_Hz"),
            ("echo", "tape_echo", "time=1/8. feedback=0.55 tone=0.4 wear=0.45 duck=0.25 width=0.5 mix=1"),
            ("tank", "spring", "decay=2.4 drip=0.55 tone=0.45 mix=1"),
        ],
        cables: "in > out | in > cut > echo*0.25 > out*0.8 | cut > tank*0.3 > out*0.5 | echo > tank*0.35",
        hands: [("cut > echo", 1.2), ("echo.feedback", 0.88)],
        values: &[],
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_plan_can_be_built() {
        let wrong: Vec<String> = PLANS.iter().chain([&START]).filter_map(|p| build(p).err().map(|e| format!("{}: {e}", p.name))).collect();
        assert!(wrong.is_empty(), "{wrong:#?}");
    }
}
