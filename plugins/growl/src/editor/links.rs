//! Connections of the matrix as the editor sees them: adding, finding and describing them.

use bass_engine::params::{self, Param};
use bass_engine::patch::{Slot, SLOTS};
use bass_engine::{Patch, Source};

/// How far a source dropped on a knob moves it at first.
pub const FIRST_AMOUNT: f32 = 0.25;

/// Why two things cannot be connected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// All the slots are taken.
    Full,
    /// The parameter is a switch or a list.
    Fixed,
}

impl Refusal {
    pub fn text(self) -> &'static str {
        match self {
            Refusal::Full => "All 32 connections are in use: remove one on the Matrix page first",
            Refusal::Fixed => "This one cannot be modulated",
        }
    }
}

/// A new connection from `source` to parameter `index`, whose knob is at `position` (0..=1).
/// Near the top of its range it goes down, as nothing would be heard going up. Returns its slot;
/// if there is such a connection already that one is returned, switched on.
pub fn connect(slots: &mut Vec<Slot>, source: Source, index: usize, position: f32) -> Result<usize, Refusal> {
    let param = params::table().get(index).filter(|p| p.modulatable()).ok_or(Refusal::Fixed)?;
    if let Some(i) = slots.iter().position(|s| s.source == source && s.target == param.key) {
        slots[i].off = false;
        return Ok(i);
    }
    if slots.len() >= SLOTS {
        return Err(Refusal::Full);
    }
    let amount = if position > 0.9 { -FIRST_AMOUNT } else { FIRST_AMOUNT };
    slots.push(Slot { source, target: param.key.clone(), amount, centered: false, bend: 0.0, via: None, off: false });
    Ok(slots.len() - 1)
}

/// For every parameter, the slots that move it.
pub fn by_param(slots: &[Slot]) -> Vec<Vec<usize>> {
    let mut map = vec![Vec::new(); params::PARAMS];
    for (i, slot) in slots.iter().enumerate().take(SLOTS) {
        if let Some(list) = params::index_of(&slot.target).and_then(|index| map.get_mut(index)) {
            list.push(i);
        }
    }
    map
}

/// The slot whose amount the handle on a knob changes: the one touched last, else one of the
/// source on show, else the last.
pub fn at_hand(slots: &[Slot], links: &[usize], touched: Option<usize>, shown: Source) -> Option<usize> {
    let there = |i: &&usize| slots.get(**i).is_some();
    links
        .iter()
        .filter(there)
        .find(|i| Some(**i) == touched)
        .or_else(|| links.iter().filter(there).rev().find(|i| slots[**i].source == shown))
        .or_else(|| links.iter().filter(there).next_back())
        .copied()
}

/// How far a connection can move a knob at `position`: the two ends, in range, low to high.
pub fn reach(slot: &Slot, position: f32) -> (f32, f32) {
    let (a, b) = if slot.source.bipolar() {
        (position - slot.amount, position + slot.amount)
    } else if slot.centered {
        (position - 0.5 * slot.amount, position + 0.5 * slot.amount)
    } else {
        (position, position + slot.amount)
    };
    (a.min(b).clamp(0.0, 1.0), a.max(b).clamp(0.0, 1.0))
}

/// A source's name: macros by the name the sound gives them.
pub fn source_name(patch: &Patch, source: Source) -> String {
    match macro_index(source).and_then(|i| patch.macro_names.get(i)) {
        Some(name) if !name.trim().is_empty() => name.clone(),
        _ => source.name().to_owned(),
    }
}

/// Which macro a source is, from 0.
pub fn macro_index(source: Source) -> Option<usize> {
    source.index().checked_sub(Source::Macro1.index()).filter(|i| *i < bass_engine::patch::MACROS)
}

/// "+25 %", "-100 %".
pub fn amount_text(amount: f32) -> String {
    let percent = (amount * 100.0).round() as i32;
    if percent > 0 { format!("+{percent} %") } else { format!("{percent} %") }
}

/// The short name of a parameter for tight places: "Filter 1 Cutoff" but "Macro 3".
pub fn target_name(param: &Param) -> &str {
    param.name.strip_prefix("Master ").unwrap_or(&param.name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bass_engine::params::{filter, osc, FILTER, OSC};

    fn cutoff() -> usize {
        FILTER.at(0, filter::CUTOFF)
    }

    #[test]
    fn a_dropped_source_makes_one_connection_of_a_quarter() {
        let mut slots = Vec::new();
        assert_eq!(connect(&mut slots, Source::Wobble, cutoff(), 0.3), Ok(0));
        assert_eq!((slots[0].target.as_str(), slots[0].amount), ("filter1_cutoff", 0.25));
        slots[0].off = true;
        assert_eq!(connect(&mut slots, Source::Wobble, cutoff(), 0.3), Ok(0), "the same again finds it");
        assert!(!slots[0].off && slots.len() == 1);
        assert_eq!(connect(&mut slots, Source::Lfo1, cutoff(), 1.0), Ok(1));
        assert_eq!(slots[1].amount, -0.25, "a knob at the top goes down");
    }

    #[test]
    fn switches_and_a_full_matrix_refuse() {
        let mut slots = Vec::new();
        assert_eq!(connect(&mut slots, Source::Env2, OSC.at(0, osc::ON), 0.0), Err(Refusal::Fixed));
        assert_eq!(connect(&mut slots, Source::Env2, usize::MAX, 0.0), Err(Refusal::Fixed));
        let free = (0..params::PARAMS).filter(|&i| params::table()[i].modulatable());
        for i in free.take(SLOTS) {
            connect(&mut slots, Source::Env2, i, 0.0).unwrap();
        }
        assert_eq!(connect(&mut slots, Source::Env3, cutoff(), 0.0), Err(Refusal::Full));
        assert_eq!(slots.len(), SLOTS);
    }

    #[test]
    fn slots_are_found_by_parameter_and_unknown_targets_are_passed_over() {
        let mut slots = Vec::new();
        connect(&mut slots, Source::Wobble, cutoff(), 0.0).unwrap();
        connect(&mut slots, Source::Lfo2, cutoff(), 0.0).unwrap();
        let mut lost = slots[0].clone();
        lost.target = "gone".into();
        slots.push(lost);
        let map = by_param(&slots);
        assert_eq!(map[cutoff()], [0, 1]);
        assert_eq!(map.iter().map(Vec::len).sum::<usize>(), 2);
        assert_eq!(at_hand(&slots, &map[cutoff()], None, Source::Wobble), Some(0), "the source on show");
        assert_eq!(at_hand(&slots, &map[cutoff()], Some(1), Source::Wobble), Some(1), "the one touched last");
        assert_eq!(at_hand(&slots, &map[cutoff()], None, Source::Key), Some(1), "the last");
        assert_eq!(at_hand(&slots, &[], None, Source::Key), None);
        assert_eq!(at_hand(&slots, &[99], Some(99), Source::Key), None, "a slot that is gone");
    }

    #[test]
    fn the_reach_of_a_connection_follows_its_source_and_stays_in_range() {
        let mut slots = Vec::new();
        connect(&mut slots, Source::Wobble, cutoff(), 0.0).unwrap();
        let near = |(a, b): (f32, f32), (c, d): (f32, f32)| (a - c).abs() < 1e-6 && (b - d).abs() < 1e-6;
        assert!(near(reach(&slots[0], 0.5), (0.5, 0.75)));
        slots[0].centered = true;
        assert!(near(reach(&slots[0], 0.5), (0.375, 0.625)));
        slots[0].source = Source::Chaos;
        assert!(near(reach(&slots[0], 0.5), (0.25, 0.75)));
        slots[0].amount = -1.0;
        assert!(near(reach(&slots[0], 0.9), (0.0, 1.0)));
    }

    #[test]
    fn macros_go_by_the_name_the_sound_gives_them() {
        let mut patch = Patch::init();
        patch.macro_names[1] = "Dirt".into();
        patch.macro_names[2] = " ".into();
        assert_eq!(source_name(&patch, Source::Macro2), "Dirt");
        assert_eq!(source_name(&patch, Source::Macro3), "Macro 3");
        assert_eq!(source_name(&patch, Source::Env1), "Env 1");
        assert_eq!((macro_index(Source::Chaos), macro_index(Source::Macro8), macro_index(Source::Velocity)), (None, Some(7), None));
        assert_eq!((amount_text(0.25), amount_text(-1.0), amount_text(0.0)), ("+25 %".into(), "-100 %".into(), "0 %".into()));
    }
}
