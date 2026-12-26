//! What Drop takes out of a rig: the dry sound, and nothing that echoes or rings.
//!
//! *Wet* is a box that echoes or rings and is switched on. An end is *dry* if no wet box stands anywhere before
//! it. What goes past the wet boxes is closed where it leaves the way to them, or where it joins what comes out
//! of them; a wet box with a Mix that hears only dry sound gives only what it adds. The ways into the echoes
//! stay as open as they are, so what is thrown is heard, and what is sent all the time goes on softly.

use super::graph::{End, Rig, BOXES, CABLES, INPUTS};
use super::Knobs;
use amp_kit::Category;

/// As bits: cable 0, box 0 and so on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Cut {
    /// These cables close.
    pub cables: u32,
    /// These boxes give only what they add.
    pub alone: u16,
    /// There is no way past a wet box, or no such box, or an echo would not be heard any more behind it: the inputs close.
    pub inputs: bool,
}

/// Bits of ends: boxes first, then inputs, then the output.
fn bit(e: End) -> u16 {
    1 << match e {
        End::Box(i) => usize::from(i),
        End::Input(i) => BOXES + usize::from(i),
        End::Output => BOXES + INPUTS,
    }
}

/// What Drop does to a rig, for a picture of it: made of the same as the sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dropped {
    /// These cables close.
    pub cables: [bool; CABLES],
    /// These boxes echo or ring and are in the way of the dry sound: they give only what they add.
    pub boxes: [bool; BOXES],
}

impl Rig {
    /// What Drop closes with the knobs like this. If there is no way past an echo or a space, the cables of the
    /// inputs, but for a throw.
    pub fn dropped(&self, knobs: &Knobs) -> Dropped {
        let cut = of(self, &self.plan().late, knobs);
        let input = |i: usize| cut.inputs && self.cables[i].is_some_and(|c| matches!(c.from, End::Input(_)));
        Dropped {
            cables: std::array::from_fn(|i| cut.cables >> i & 1 == 1 || input(i)),
            boxes: std::array::from_fn(|i| cut.alone >> i & 1 == 1),
        }
    }

    /// The cables that Throw opens: those that lead into an echo, but for the way back in a loop.
    pub fn thrown(&self) -> [bool; CABLES] {
        let late = self.plan().late;
        let echo = |e: End| matches!(e, End::Box(b) if self.device(b.into()).is_some_and(|m| m.category == Category::Echoes));
        std::array::from_fn(|i| !late[i] && self.cables[i].is_some_and(|c| echo(c.to)))
    }
}

/// What to close with the knobs like this.
pub(super) fn of(rig: &Rig, late: &[bool; CABLES], knobs: &Knobs) -> Cut {
    let (mut wet, mut mixed) = (0, 0);
    for (i, knobs) in knobs.iter().enumerate() {
        let Some(model) = rig.device(i).filter(|m| matches!(m.category, Category::Echoes | Category::Spaces)) else { continue };
        wet |= u16::from(knobs[0] >= 0.5) << i;
        mixed |= u16::from(model.knob("mix").is_none_or(|k| knobs[k + 1] < 0.995)) << i;
    }
    cut(rig, late, wet, mixed)
}

/// `wet`: the boxes that echo or ring and are on. `mixed`: those of them that let dry sound through as well.
fn cut(rig: &Rig, late: &[bool; CABLES], wet: u16, mixed: u16) -> Cut {
    let all = || rig.cables.iter().zip(late).enumerate().filter_map(|(i, (c, late))| c.map(|c| (i, bit(c.from), bit(c.to), *late)));
    // From the output back to all that is heard, leaving out some cables.
    let heard = |without: u32| {
        let mut heard = bit(End::Output);
        for _ in 0..=BOXES {
            heard = all().filter(|c| without >> c.0 & 1 == 0 && heard & c.2 != 0).fold(heard, |all, c| all | c.1);
        }
        heard
    };
    let whole = heard(0);
    let wet = wet & whole;
    let closed = Cut { inputs: true, ..Cut::default() };
    if wet == 0 {
        return closed;
    }
    // What stands before a wet box, and what behind one.
    let (mut before, mut after) = (0, 0);
    for _ in 0..=BOXES {
        for (_, from, to, _) in all().filter(|c| !c.3) {
            before |= if (wet | before) & to != 0 { from } else { 0 };
            after |= if (wet | after) & from != 0 { to } else { 0 };
        }
    }
    let past = |&(_, from, to, _): &(usize, u16, u16, bool)| {
        let dry = (wet | after) & from == 0;
        let leaves = if wet & to != 0 { mixed & after & to != 0 } else { before & to == 0 || after & to != 0 };
        dry && whole & to != 0 && leaves
    };
    let cables = all().filter(past).fold(0, |all, c| all | 1 << c.0);
    let alone = wet & mixed & !after;
    let lost = wet & !heard(cables) != 0;
    if lost || (cables, alone) == (0, 0) {
        return closed;
    }
    Cut { cables, alone, inputs: false }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rig::Board;

    /// Boxes a, b, c... and cables "in>a a>out"; capitals are wet, those in `mixed` let dry sound through. What
    /// is cut, written the same way.
    fn dropped(cables: &str, mixed: &str) -> (Vec<String>, String, bool) {
        let mut board = Board::EMPTY;
        let names: Vec<char> = {
            let mut all: Vec<char> = cables.split([' ', '>']).filter(|w| w.len() == 1).flat_map(str::chars).collect();
            all.sort_by_key(char::to_ascii_lowercase);
            all.dedup();
            all
        };
        names.iter().for_each(|_| {
            board.put("console", (0.0, 0.0), &[]).unwrap();
        });
        let place = |name: &str| names.iter().position(|n| name.starts_with(*n)).unwrap() as u8;
        for c in cables.split(' ') {
            let (from, to) = c.split_once('>').unwrap();
            let from = if from == "in" { End::Input(0) } else { End::Box(place(from)) };
            let to = if to == "out" { End::Output } else { End::Box(place(to)) };
            board.rig.connect(from, to, 1.0).unwrap();
        }
        let bits = |is: &dyn Fn(&char) -> bool| names.iter().enumerate().filter(|(_, n)| is(n)).fold(0, |all, (i, _)| all | 1 << i);
        let cut = super::cut(&board.rig, &board.rig.plan().late, bits(&|n| n.is_uppercase()), bits(&|n| mixed.contains(*n)));
        let closed = cables.split(' ').enumerate().filter(|(i, _)| cut.cables >> i & 1 == 1).map(|(_, c)| c.to_owned()).collect();
        (closed, names.iter().enumerate().filter(|(i, _)| cut.alone >> i & 1 == 1).map(|(_, n)| *n).collect(), cut.inputs)
    }

    #[test]
    fn the_way_past_an_echo_closes_and_the_way_into_it_stays() {
        let none = String::new;
        assert_eq!(dropped("in>out in>a a>E E>out", ""), (vec!["in>out".into()], none(), false));
        assert_eq!(dropped("in>a a>out a>E E>S S>out E>out", ""), (vec!["a>out".into()], none(), false));
        // A desk behind everything: what is dry goes in front of it.
        assert_eq!(dropped("in>a a>b a>E E>b b>out", ""), (vec!["a>b".into()], none(), false));
        // A dry branch of its own is cut where it begins.
        let (closed, ..) = dropped("in>a a>out in>E E>out", "");
        assert!(closed.contains(&"in>a".to_owned()) && !closed.contains(&"in>E".to_owned()));
    }

    #[test]
    fn an_echo_in_the_row_keeps_the_dry_sound_to_itself() {
        assert_eq!(dropped("in>a a>E E>b b>out", "E"), (vec![], "E".into(), false));
        // Behind an echo a tank must go on letting that echo through.
        assert_eq!(dropped("in>E E>S S>out", "ES"), (vec![], "E".into(), false));
        // And if it hears both, the dry sound does not get into it any more.
        assert_eq!(dropped("in>E E>S in>S S>out", "S"), (vec!["in>S".into()], String::new(), false));
    }

    #[test]
    fn where_nothing_goes_past_the_input_closes() {
        for cables in ["in>a a>out", "in>out", "in>P P>out", "in>a a>P P>b b>out"] {
            assert_eq!(dropped(cables, ""), (vec![], String::new(), true), "{cables}");
        }
        // The echo is only heard through the box that also brings the dry sound.
        assert_eq!(dropped("in>a a>E E>a a>out", ""), (vec![], String::new(), true));
        // A box that nobody hears is no way past.
        assert_eq!(dropped("in>P P>out in>a", ""), (vec![], String::new(), true));
    }
}
