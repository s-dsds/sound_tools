//! What the parameters are called, given the rig of the patch: "Three Heads: Repeats" instead of "Box 3
//! Knob 4". For the host and the window; not for the audio thread.
//!
//! All of it takes any index of [`params::table`]; what is not a box is as the table says.

use super::graph::{Rig, BOXES};
use crate::kind::Kind;
use crate::params::{self, boxed};
use dsp_kit::spec::Spec;

/// What a parameter of a box is.
#[derive(Clone, Copy)]
enum What {
    /// Nothing stands there, or it has no such knob.
    Nothing,
    Switch,
    Knob(Spec),
}

fn what(rig: &Rig, place: usize, offset: usize) -> What {
    match (rig.device(place), offset) {
        (None, _) => What::Nothing,
        (Some(_), 0) => What::Switch,
        (Some(m), k) => m.knobs.get(k - 1).map_or(What::Nothing, |s| What::Knob(*s)),
    }
}

/// The name of the box at a place; the second of the same kind is "Tape Echo 2".
pub fn box_name(rig: &Rig, place: usize) -> Option<String> {
    let model = rig.device(place)?;
    let same = |i: &usize| rig.device(*i).is_some_and(|m| m.key == model.key);
    let nth = (0..place).filter(same).count();
    Some(if nth == 0 { model.name.to_owned() } else { format!("{} {}", model.name, nth + 1) })
}

/// For the host: "Tape Echo: Repeats".
pub fn name(rig: &Rig, kind: Kind, index: usize) -> String {
    let plain = || params::table(kind).get(index).map_or(String::new(), |p| p.name.clone());
    let Some((place, offset)) = boxed(index) else { return plain() };
    match (what(rig, place, offset), box_name(rig, place)) {
        (What::Switch, Some(name)) => format!("{name}: On"),
        (What::Knob(spec), Some(name)) => format!("{name}: {}", spec.name),
        _ => plain(),
    }
}

/// Whether it does anything in this rig. What does not is hidden from the host's lists, and keeps its id.
pub fn in_use(rig: &Rig, kind: Kind, index: usize) -> bool {
    match boxed(index) {
        Some((place, offset)) => !matches!(what(rig, place, offset), What::Nothing),
        None => params::exposed(kind).contains(&index),
    }
}

/// Range, unit, list and hint, in the unit of the knob: what a control in the window is made from. A box
/// stores the position 0..=1 of it: see [`plain`] and [`stored`].
pub fn spec(rig: &Rig, kind: Kind, index: usize) -> Option<Spec> {
    let own = params::table(kind).get(index)?.spec;
    Some(match boxed(index).map(|(place, offset)| what(rig, place, offset)) {
        Some(What::Knob(spec)) => spec,
        _ => own,
    })
}

/// The value of the parameter in the unit of its [`spec`].
pub fn plain(rig: &Rig, kind: Kind, index: usize, stored: f32) -> f32 {
    match (boxed(index), spec(rig, kind, index)) {
        (Some((_, 1..)), Some(s)) => s.from_normalized(stored),
        (_, Some(s)) => s.sanitize(stored),
        _ => 0.0,
    }
}

/// The other way round.
pub fn stored(rig: &Rig, kind: Kind, index: usize, plain: f32) -> f32 {
    match (boxed(index), spec(rig, kind, index)) {
        (Some((_, 1..)), Some(s)) => s.to_normalized(plain),
        (_, Some(s)) => s.sanitize(plain),
        _ => 0.0,
    }
}

/// As shown: "380 ms", "1/8.", "On".
pub fn text(rig: &Rig, kind: Kind, index: usize, value: f32) -> String {
    spec(rig, kind, index).map_or(String::new(), |s| s.text(plain(rig, kind, index, value)))
}

/// What somebody typed, as it is stored.
pub fn parse(rig: &Rig, kind: Kind, index: usize, typed: &str) -> Option<f32> {
    spec(rig, kind, index)?.parse(typed).map(|v| stored(rig, kind, index, v))
}

/// One sentence for a tooltip.
pub fn hint(rig: &Rig, kind: Kind, index: usize) -> &'static str {
    spec(rig, kind, index).map_or("", |s| s.hint)
}

/// Where it goes back to: how the device comes out of its carton.
pub fn default(rig: &Rig, kind: Kind, index: usize) -> f32 {
    match boxed(index).map(|(place, offset)| what(rig, place, offset)) {
        Some(What::Knob(spec)) => spec.to_normalized(spec.default),
        Some(_) => super::board::REST[boxed(index).map_or(0, |(_, offset)| offset)],
        None => params::table(kind).get(index).map_or(0.0, |p| p.spec.default),
    }
}

/// How many positions it has if they can be counted: 2 for a switch, 5 for a list of five; None: any.
pub fn positions(rig: &Rig, kind: Kind, index: usize) -> Option<usize> {
    spec(rig, kind, index).filter(Spec::is_stepped).map(|s| (s.max - s.min) as usize + 1)
}

/// The indices that differ in name, range or use between two rigs: whether the host has to be told.
pub fn differ(a: &Rig, b: &Rig) -> bool {
    (0..BOXES).any(|i| a.boxes[i].map(|b| b.device) != b.boxes[i].map(|b| b.device))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::box_at;

    #[test]
    fn a_knob_is_called_what_it_is() {
        let mut rig = Rig::straight();
        for _ in 0..2 {
            rig.add("tape_echo", 0.0, 0.0).unwrap();
        }
        let kind = Kind::Roots;
        let feedback = rig.device(1).unwrap().knob("feedback").unwrap();
        let (first, second) = (box_at(0, feedback + 1), box_at(1, feedback + 1));
        assert_eq!((name(&rig, kind, first), name(&rig, kind, second)), ("Tape Echo: Repeats".into(), "Tape Echo 2: Repeats".into()));
        assert_eq!((name(&rig, kind, box_at(1, 0)), name(&rig, kind, box_at(5, 3))), ("Tape Echo 2: On".into(), "Box 6 Knob 3".into()));
        assert!(in_use(&rig, kind, first) && !in_use(&rig, kind, box_at(5, 0)) && in_use(&rig, kind, 0));
        assert_eq!((text(&rig, kind, first, 0.5), parse(&rig, kind, first, "25 %")), ("50 %".into(), Some(0.25)));
        let time = box_at(0, rig.device(0).unwrap().knob("time").unwrap() + 1);
        let at = parse(&rig, kind, time, "1/4").unwrap();
        assert_eq!((text(&rig, kind, time, at), positions(&rig, kind, time)), ("1/4".into(), Some(dsp_kit::rates::RATE_LABELS.len() + 1)));
        assert!(!hint(&rig, kind, first).is_empty() && default(&rig, kind, first) > 0.0);
    }

    #[test]
    fn everything_else_is_as_the_table_says() {
        let rig = Rig::straight();
        for kind in Kind::ALL {
            for (i, p) in params::table(kind).iter().enumerate().take(box_at(0, 0)) {
                assert_eq!((name(&rig, kind, i), default(&rig, kind, i)), (p.name.clone(), p.spec.default));
                assert_eq!(text(&rig, kind, i, p.spec.default), p.spec.text(p.spec.default));
            }
        }
        assert_eq!((name(&rig, Kind::Roots, usize::MAX), spec(&rig, Kind::Roots, usize::MAX).is_none()), (String::new(), true));
    }
}
