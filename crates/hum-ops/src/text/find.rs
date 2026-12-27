//! From a name to a part of the song, and from the part to a name that finds it again.
//!
//! Names are free text and nothing keeps two machines from having the same. The second "Drums" is then `Drums#2`.

use super::names::{cut, find_outside, loose, quote, short, unknown, unquote};
use hum_song::{CableId, CableKind, LaneId, Machine, MachineId, ParamTarget, PatternId, PortSide, SampleId, Song};
use std::collections::HashMap;

/// The name and which of those that have it: `Drums#2`.
fn ordinal(raw: &str) -> Option<(String, usize)> {
    let raw = raw.trim();
    let at = raw.rfind('#').filter(|&at| find_outside(&raw[at..], "#") == Some(0))?;
    let number = raw[at + 1..].parse::<usize>().ok().filter(|&number| number > 0)?;
    Some((unquote(&raw[..at]), number))
}

/// The name for a new part: without the number that told it from others in the text it comes from.
pub fn new_name(raw: &str) -> String {
    ordinal(raw).map_or_else(|| unquote(raw), |(name, _)| name)
}

fn pick<T: Copy>(raw: &str, parts: &[(&str, T)]) -> Option<T> {
    let name = unquote(raw);
    let nth = |name: &str, number: usize| parts.iter().filter(|part| part.0 == name).nth(number - 1);
    let nth_loose = |name: &str, number: usize| parts.iter().filter(|p| p.0.to_lowercase() == name.to_lowercase()).nth(number - 1);
    let exact = nth(&name, 1).or_else(|| ordinal(raw).and_then(|(name, number)| nth(&name, number)));
    let any_case = || nth_loose(&name, 1).or_else(|| ordinal(raw).and_then(|(name, number)| nth_loose(&name, number)));
    let without_signs = || {
        let wanted = loose(&name);
        let mut like = parts.iter().filter(|part| !wanted.is_empty() && loose(part.0) == wanted);
        like.next().filter(|_| like.next().is_none())
    };
    exact.or_else(any_case).or_else(without_signs).map(|part| part.1)
}

/// The name that finds the part at `index` among the others.
fn handle<'a>(names: impl Iterator<Item = &'a str>, index: usize) -> String {
    let names: Vec<_> = names.take(index + 1).collect();
    let Some(name) = names.last() else { return String::new() };
    match names.iter().filter(|other| *other == name).count() {
        1 => quote(name),
        number => format!("{}#{number}", quote(name)),
    }
}

macro_rules! parts {
    ($find:ident, $name:ident, $list:ident, $id:ty, $what:literal) => {
        pub fn $find(song: &Song, raw: &str) -> Result<$id, String> {
            let parts: Vec<_> = song.$list.iter().map(|part| (part.name.as_str(), part.id)).collect();
            pick(raw, &parts).ok_or_else(|| {
                let names: Vec<_> = song.$list.iter().map(|part| $name(song, part.id)).collect();
                unknown($what, &unquote(raw), &names)
            })
        }

        pub fn $name(song: &Song, id: $id) -> String {
            match song.$list.iter().position(|part| part.id == id) {
                Some(index) => handle(song.$list.iter().map(|part| part.name.as_str()), index),
                None => format!("missing-{}", id.0),
            }
        }
    };
}

parts!(machine, machine_name, machines, MachineId, "machine");
parts!(pattern, pattern_name, patterns, PatternId, "pattern");
parts!(lane, lane_name, lanes, LaneId, "lane");
parts!(sample, sample_name, samples, SampleId, "sample");

/// Names of a machine's parameters that tell them apart: the name alone, or with its group before it, or with its id.
/// Hidden ones do not take a short name away from the others.
pub fn param_labels(machine: &Machine) -> Vec<String> {
    let grouped = |param: &hum_song::Param| match param.module.trim() {
        "" => param.name.trim().to_owned(),
        module => format!("{module}/{}", param.name.trim()),
    };
    let mut names: HashMap<String, usize> = HashMap::new();
    let mut groups: HashMap<String, usize> = HashMap::new();
    for param in &machine.params {
        *names.entry(param.name.trim().to_lowercase()).or_default() += if param.hidden { 2 } else { 1 };
        *groups.entry(grouped(param).to_lowercase()).or_default() += 1;
    }
    let hidden_too = |name: &str| machine.params.iter().filter(|p| !p.hidden && p.name.trim().to_lowercase() == name).count();
    let label = |param: &hum_song::Param| {
        let (name, group) = (param.name.trim(), grouped(param));
        let key = name.to_lowercase();
        let is_only = names[&key] == 1 || (!param.hidden && hidden_too(&key) == 1);
        if is_only && !name.is_empty() {
            name.to_owned()
        } else if groups[&group.to_lowercase()] == 1 && !group.is_empty() {
            group
        } else {
            format!("{name}#{}", param.id)
        }
    };
    machine.params.iter().map(label).collect()
}

pub fn param_label(machine: &Machine, id: u32) -> String {
    let index = machine.params.iter().position(|param| param.id == id);
    index.map_or_else(|| format!("#{id}"), |index| param_labels(machine).swap_remove(index))
}

/// A parameter by its name as [`param_labels`] writes it, or by anything that can only mean this one.
pub fn param(song: &Song, machine: &Machine, text: &str) -> Result<u32, String> {
    let (text, labels) = (text.trim(), param_labels(machine));
    let find = |is_it: &dyn Fn(usize) -> bool| {
        let mut found = (0..labels.len()).filter(|&index| is_it(index));
        found.next().map(|index| (machine.params[index].id, found.next().is_none()))
    };
    let lower = text.to_lowercase();
    let wanted = loose(text);
    let by_id = text.rsplit_once('#').and_then(|(_, id)| id.parse::<u32>().ok());
    if let Some((id, true)) = find(&|index| labels[index].to_lowercase() == lower) {
        return Ok(id);
    }
    if let Some((id, _)) = by_id.and_then(|id| find(&|index| machine.params[index].id == id)) {
        return Ok(id);
    }
    let of_name = find(&|index| !machine.params[index].hidden && machine.params[index].name.trim().to_lowercase() == lower);
    let of_loose = || find(&|index| !wanted.is_empty() && loose(&labels[index]) == wanted);
    let name = machine_name(song, machine.id);
    match of_name.or_else(of_loose) {
        Some((id, true)) => Ok(id),
        Some((_, false)) => {
            let same: Vec<_> = labels.iter().filter(|label| loose(label).contains(&wanted)).take(12).map(|l| quote(l)).collect();
            Err(format!("{name} has several parameters called \"{text}\": {}. Say which.", same.join(", ")))
        }
        None if machine.params.is_empty() => Err(format!("{name} has no parameters.")),
        None => {
            let shown = labels.iter().zip(&machine.params).filter(|(_, param)| !param.hidden).map(|(label, _)| label.clone());
            let text = unknown("parameter", text, &shown.collect::<Vec<_>>()).replacen("There is no", &format!("{name} has no"), 1);
            Err(format!("{text} machine_read shows them all."))
        }
    }
}

/// `Bass.Cutoff`, `"Low Bass"."Osc 1 Level"`; also without quotes, since the machines' names are known.
pub fn target(song: &Song, raw: &str) -> Result<ParamTarget, String> {
    let raw = raw.trim();
    let of = |machine: MachineId, name: &str| {
        let owner = song.machine(machine).ok_or("the machine is gone")?;
        param(song, owner, &unquote(name)).map(|param| ParamTarget { machine, param })
    };
    let dots: Vec<usize> = raw.match_indices('.').map(|(at, _)| at).filter(|&at| is_outside(raw, at)).collect();
    // The longest name that is a machine's: a name may have a dot in it.
    let known = dots.iter().rev().find_map(|&at| Some((machine(song, &raw[..at]).ok()?, at)));
    match (known, dots.first()) {
        (Some((machine, at)), _) => of(machine, &raw[at + 1..]),
        (None, Some(&at)) => machine(song, &raw[..at]).and_then(|machine| of(machine, &raw[at + 1..])),
        (None, None) => Err(format!("\"{}\" is not a parameter: write Machine.Parameter, like Bass.Cutoff.", short(raw, 60))),
    }
}

fn is_outside(text: &str, at: usize) -> bool {
    find_outside(&text[at..], ".") == Some(0) && text[..at].matches('"').count() % 2 == 0
}

pub fn target_name(song: &Song, target: ParamTarget) -> String {
    let param = song.machine(target.machine).map_or_else(|| format!("#{}", target.param), |of| param_label(of, target.param));
    format!("{}.{}", machine_name(song, target.machine), quote(&param))
}

/// One end of a sound or note cable, with a port if one is named: `Drums`, `Drums:2`, `Drums:Kick`.
pub struct End {
    pub machine: MachineId,
    port: Option<String>,
}

pub fn end(song: &Song, raw: &str) -> Result<End, String> {
    if let Ok(machine) = machine(song, raw) {
        return Ok(End { machine, port: None });
    }
    match cut(raw, ":") {
        Some((name, port)) => Ok(End { machine: machine(song, name)?, port: Some(unquote(port)) }),
        None => machine(song, raw).map(|machine| End { machine, port: None }),
    }
}

impl End {
    /// Whether it can mean this port: it does if it names none.
    pub fn fits(&self, song: &Song, side: PortSide, port: u16) -> bool {
        self.port.is_none() || self.port(song, side) == Ok(port)
    }

    /// The number of the port on one side of the machine, from 0; the first if none is named.
    pub fn port(&self, song: &Song, side: PortSide) -> Result<u16, String> {
        let Some(port) = &self.port else { return Ok(0) };
        let name = machine_name(song, self.machine);
        let there = song.machine(self.machine).map_or(&[][..], |machine| machine.ports.side(side));
        let by_number = port.parse::<usize>().ok().filter(|number| (1..=there.len()).contains(number)).map(|number| number - 1);
        let by_name = || there.iter().position(|name| name.eq_ignore_ascii_case(port));
        match by_name().or(by_number) {
            Some(port) => Ok(port as u16),
            None if there.is_empty() => Err(format!("{name} has no {side}.")),
            None => {
                let ports: Vec<_> = there.iter().enumerate().map(|(i, port)| format!("{} \"{port}\"", i + 1)).collect();
                Err(format!("{name} has no {side} \"{port}\"; it has {}.", ports.join(", ")))
            }
        }
    }
}

fn end_name(song: &Song, machine: MachineId, side: PortSide, port: u16) -> String {
    let name = machine_name(song, machine);
    let has_choice = song.machine(machine).is_some_and(|machine| machine.ports.side(side).len() > 1);
    if port > 0 || has_choice {
        format!("{name}:{}", port + 1)
    } else {
        name
    }
}

/// `Drums -> Room`, `Heat."Knob 1" -> Bass.Cutoff`: finds the cable again.
pub fn cable_name(song: &Song, id: CableId) -> String {
    let Some(cable) = song.cable(id) else { return format!("missing-{}", id.0) };
    match cable.kind {
        CableKind::Audio { from_port, to_port, .. } => {
            let from = end_name(song, cable.from, PortSide::AudioOut, from_port);
            format!("{from} -> {}", end_name(song, cable.to, PortSide::AudioIn, to_port))
        }
        CableKind::Notes { from_port, to_port, .. } => {
            let from = end_name(song, cable.from, PortSide::NoteOut, from_port);
            format!("{from} -> {}", end_name(song, cable.to, PortSide::NoteIn, to_port))
        }
        CableKind::Control { knob, param, .. } => {
            let from = target_name(song, ParamTarget { machine: cable.from, param: knob });
            format!("{from} -> {}", target_name(song, ParamTarget { machine: cable.to, param }))
        }
    }
}

/// The audio cable of that name. Without ports in it, the only one between the two or that of the first ports.
pub fn audio_cable(song: &Song, raw: &str) -> Result<CableId, String> {
    let (from, to) = cut(raw, "->").ok_or_else(|| format!("\"{}\" is not a cable: write it as Drums -> Room.", short(raw, 60)))?;
    let (from, to) = (end(song, from)?, end(song, to)?);
    let between: Vec<_> = song.cables.iter().filter(|cable| cable.from == from.machine && cable.to == to.machine).collect();
    let audio = |cable: &&&hum_song::Cable| matches!(cable.kind, CableKind::Audio { .. });
    let sound: Vec<_> = between.iter().filter(audio).collect();
    if let ([cable], None, None) = (&sound[..], &from.port, &to.port) {
        return Ok(cable.id);
    }
    let ports = (from.port(song, PortSide::AudioOut)?, to.port(song, PortSide::AudioIn)?);
    let is_it = |cable: &&&&hum_song::Cable| match cable.kind {
        CableKind::Audio { from_port, to_port, .. } => (from_port, to_port) == ports,
        _ => false,
    };
    sound.iter().find(is_it).map(|cable| cable.id).ok_or_else(|| {
        let names: Vec<_> = song.cables.iter().filter(|c| matches!(c.kind, CableKind::Audio { .. })).map(|c| cable_name(song, c.id)).collect();
        let make = format!("cable_set text=\"{} -> {} gain=off\"", machine_name(song, from.machine), machine_name(song, to.machine));
        format!("{} To make it: {make}, or with another gain.", unknown("audio cable", raw, &names))
    })
}

/// The lowest instrument number that plays a machine.
pub fn instrument_of(song: &Song, machine: MachineId) -> Option<u8> {
    song.instruments.iter().find(|instrument| instrument.machine == machine).map(|instrument| instrument.number)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hum_song::{Builder, Param};

    fn song() -> Song {
        let mut b = Builder::new("Names", 120.0);
        let one = b.synth("Drums", &["Level", "Tone"]);
        let two = b.synth("Drums", &["Level"]);
        b.synth("Low.Bass", &["Osc 1 Level"]);
        b.effect("Room", &["Mix"]);
        let same = |id, module: &str, hidden| Param { module: module.into(), hidden, ..Param::unit(id, "Level") };
        b.song.machine_mut(one).unwrap().params.extend([same(5, "Amp", false), same(6, "Amp", false), same(7, "", true)]);
        b.song.machine_mut(two).unwrap().params.push(same(9, "Rig", true));
        b.song
    }

    #[test]
    fn every_machine_is_found_by_the_name_that_is_written_for_it() {
        let song = song();
        for part in &song.machines {
            let name = machine_name(&song, part.id);
            assert_eq!(machine(&song, &name), Ok(part.id), "{name}");
        }
        assert_eq!(machine_name(&song, song.machines[2].id), "Drums#2");
        assert_eq!(new_name("Drums#2"), "Drums");
    }

    #[test]
    fn case_and_signs_do_not_matter_where_only_one_can_be_meant() {
        let song = song();
        assert_eq!(machine(&song, "drums"), Ok(song.machines[1].id));
        assert_eq!(machine(&song, "low bass"), Ok(song.machines[3].id));
        assert!(machine(&song, "Dums").unwrap_err().contains("Did you mean Drums"));
    }

    #[test]
    fn every_parameter_has_a_name_of_its_own_and_is_found_by_it() {
        let song = song();
        for of in &song.machines {
            for (label, there) in param_labels(of).iter().zip(&of.params) {
                assert_eq!(param(&song, of, label), Ok(there.id), "{label}");
                let id = ParamTarget { machine: of.id, param: there.id };
                assert_eq!(target(&song, &target_name(&song, id)), Ok(id), "{}", target_name(&song, id));
            }
        }
        assert_eq!(param_labels(&song.machines[2]), ["Level", "Rig/Level"], "a hidden one does not take the short name");
        let several = param(&song, &song.machines[1], "Level").unwrap_err();
        assert!(several.contains("several") && several.contains("Level#5"), "{several}");
    }

    #[test]
    fn a_target_is_found_with_and_without_quotes_and_with_dots_in_the_name() {
        let song = song();
        let wanted = Ok(ParamTarget { machine: song.machines[3].id, param: 0 });
        assert_eq!(target(&song, "Low.Bass.Osc 1 Level"), wanted);
        assert_eq!(target(&song, "\"Low.Bass\".\"osc 1 level\""), wanted);
        assert_eq!(target(&song, "low_bass.osc1level"), wanted);
        let wrong = target(&song, "Room.Mx").unwrap_err();
        assert!(wrong.starts_with("Room has no parameter \"Mx\". Did you mean Mix?"), "{wrong}");
        assert!(target(&song, "Room").unwrap_err().contains("Machine.Parameter"));
    }

    #[test]
    fn a_cable_is_found_by_its_ends() {
        let song = song();
        let first = song.cables[0].id;
        assert_eq!(cable_name(&song, first), "Drums -> Master");
        assert_eq!(audio_cable(&song, "drums->master"), Ok(first));
        assert_eq!(audio_cable(&song, "Drums#2 -> Master"), Ok(song.cables[1].id));
        assert!(audio_cable(&song, "Drums -> Room").unwrap_err().contains("audio cable"));
        assert!(audio_cable(&song, "Drums").unwrap_err().contains("Drums -> Room"));
    }

    #[test]
    fn odd_texts_find_nothing_and_do_no_harm() {
        let song = song();
        for text in ["", "#", "#1", ".", "..", "\"", "a.\"b", "->", "a->", ":", ":::", "Drums:", "Drums.", "é.é", "Drums#0", "Drums#99999999999999999999"] {
            _ = (machine(&song, text), target(&song, text), audio_cable(&song, text), new_name(text));
            _ = end(&song, text).and_then(|end| end.port(&song, PortSide::AudioOut));
        }
    }
}
