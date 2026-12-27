//! Finding the parts of a song by what they are called.

use super::args::short;
use crate::deed::render::point_name;
use hum_link::Point;
use hum_song::{CableKind, Machine, Pattern, Sample, Song};

/// The candidates most like `name`, the nearest first; only those that could be meant.
pub(super) fn nearest<'a>(name: &str, candidates: impl Iterator<Item = &'a str>, count: usize) -> Vec<&'a str> {
    let name = name.to_lowercase();
    let mut scored: Vec<(usize, &str)> = candidates
        .map(|candidate| {
            let other = candidate.to_lowercase();
            let inside = !name.is_empty() && (other.contains(&name) || name.contains(&other)) && !other.is_empty();
            (if inside { 1 } else { distance(&name, &other) }, candidate)
        })
        .filter(|(distance, candidate)| *distance <= 1 + candidate.chars().count().max(name.chars().count()) / 2)
        .collect();
    scored.sort_by_key(|(distance, _)| *distance);
    scored.into_iter().map(|(_, candidate)| candidate).take(count).collect()
}

/// Letters to change, add or take away to make one of the other.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().take(60).collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().take(60).enumerate() {
        let mut left_up = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let change = left_up + usize::from(x != *y);
            left_up = row[j + 1];
            row[j + 1] = change.min(row[j] + 1).min(left_up + 1);
        }
    }
    row[b.len()]
}

/// "There is no sample "Braek". The nearest are: Break, Break 2."
fn unknown<'a>(what: &str, name: &str, known: impl Iterator<Item = &'a str> + Clone, none: &str) -> String {
    let name = short(name);
    let near = nearest(&name, known.clone(), 5);
    let all: Vec<&str> = known.take(12).collect();
    match (near.is_empty(), all.is_empty()) {
        (_, true) => format!("There is no {what} \"{name}\": {none}."),
        (true, _) => format!("There is no {what} \"{name}\". There are: {}.", all.join(", ")),
        _ => format!("There is no {what} \"{name}\". The nearest are: {}.", near.join(", ")),
    }
}

fn is(name: &str, wanted: &str) -> bool {
    name.trim().to_lowercase() == wanted.trim().trim_matches('"').to_lowercase()
}

pub(super) fn sample<'a>(song: &'a Song, name: &str) -> Result<&'a Sample, String> {
    let found = song.samples.iter().find(|sample| is(&sample.name, name));
    let names = song.samples.iter().map(|sample| sample.name.as_str());
    let none = "the song has none yet; sample_load brings a file in, and render with to_sample makes one";
    found.map(|sample| &**sample).ok_or_else(|| unknown("sample", name, names, none))
}

pub(super) fn machine<'a>(song: &'a Song, name: &str) -> Result<&'a Machine, String> {
    let found = song.machines.iter().find(|machine| is(&machine.name, name));
    let names = song.machines.iter().map(|machine| machine.name.as_str());
    found.map(|machine| &**machine).ok_or_else(|| unknown("machine", name, names, "the song has none"))
}

pub(super) fn pattern<'a>(song: &'a Song, name: &str) -> Result<&'a Pattern, String> {
    let found = song.patterns.iter().find(|pattern| is(&pattern.name, name));
    let names = song.patterns.iter().map(|pattern| pattern.name.as_str());
    found.map(|pattern| &**pattern).ok_or_else(|| unknown("pattern", name, names, "the song has none yet"))
}

/// Where sound passes: `Master`, a machine, `Drums:2` or `Drums:Kick` for one of its outputs, or a cable as
/// `Drums -> Room`.
pub(super) fn point(song: &Song, text: &str) -> Result<Point, String> {
    if let Some((from, to)) = text.split_once("->") {
        let (from, to) = (machine(song, from)?, machine(song, to)?);
        let mut cables = song.cables.iter().filter(|cable| matches!(cable.kind, CableKind::Audio { .. }) && cable.from == from.id);
        let cable = cables.clone().find(|cable| cable.to == to.id);
        return cable.map(|cable| Point::Cable(cable.id)).ok_or_else(|| {
            let there: Vec<String> = cables.by_ref().map(|cable| point_name(song, Point::Cable(cable.id))).collect();
            let there = if there.is_empty() { "It has no sound cables.".to_owned() } else { format!("There are: {}.", there.join(", ")) };
            format!("No sound cable goes from \"{}\" to \"{}\". {there}", from.name, to.name)
        });
    }
    if let Ok(machine) = machine(song, text) {
        if machine.id == song.master_id() {
            return Ok(Point::Master);
        }
        return Ok(Point::Machine { machine: machine.id, port: 0 });
    }
    let Some((name, output)) = text.rsplit_once(':') else {
        return Err(machine(song, text).map(|_| String::new()).unwrap_err());
    };
    let of = machine(song, name)?;
    let outputs = &of.ports.audio_out;
    let port = outputs.iter().position(|name| is(name, output));
    let port = port.or_else(|| output.trim().parse::<usize>().ok().and_then(|number| number.checked_sub(1)).filter(|port| *port < outputs.len()));
    let port = port.ok_or_else(|| format!("\"{}\" has no output \"{}\"; it has: {}.", of.name, short(output), outputs.join(", ")))?;
    Ok(Point::Machine { machine: of.id, port: port as u16 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use hum_song::Builder;

    #[test]
    fn a_wrong_name_is_answered_with_the_nearest_right_ones() {
        let mut b = Builder::new("", 125.0);
        for name in ["Break", "Break 02", "Kick", "Stab"] {
            b.sample(name, "a.wav", 100);
        }
        assert_eq!(sample(&b.song, "BREAK").unwrap().name, "Break");
        assert_eq!(sample(&b.song, "Braek").unwrap_err(), "There is no sample \"Braek\". The nearest are: Break, Break 02.");
        assert_eq!(sample(&b.song, "xyzzy").unwrap_err(), "There is no sample \"xyzzy\". There are: Break, Break 02, Kick, Stab.");
        assert!(sample(&Song::new(), "Kick").unwrap_err().contains("none yet"));
    }

    #[test]
    fn a_point_is_a_machine_an_output_or_a_cable() {
        let mut b = Builder::new("", 125.0);
        let (drums, room) = (b.synth("Drums", &[]), b.effect("Room", &[]));
        let cable = b.through(drums, room);
        b.song.machine_mut(drums).unwrap().ports.audio_out.push("Kick".into());
        assert_eq!(point(&b.song, "master"), Ok(Point::Master));
        assert_eq!(point(&b.song, "drums"), Ok(Point::Machine { machine: drums, port: 0 }));
        assert_eq!(point(&b.song, "Drums:kick"), Ok(Point::Machine { machine: drums, port: 1 }));
        assert_eq!(point(&b.song, "Drums:2"), Ok(Point::Machine { machine: drums, port: 1 }));
        assert_eq!(point(&b.song, "Drums -> Room"), Ok(Point::Cable(cable)));
        assert_eq!(point(&b.song, "Drums->Master").unwrap_err(), "No sound cable goes from \"Drums\" to \"Master\". There are: Drums -> Room.");
        assert!(point(&b.song, "Drums:9").unwrap_err().contains("it has: Out, Kick"));
        for text in ["", "->", ":", "a -> ", "Drums:", "Drums:0", "\u{0}"] {
            assert!(point(&b.song, text).is_err(), "{text:?}");
        }
    }

    #[test]
    fn a_word_is_near_when_little_must_change() {
        assert_eq!(distance("kitten", "sitting"), 3);
        assert_eq!(nearest("normalize", ["normalise", "reverse", "stretch"].into_iter(), 3), ["normalise"]);
        assert!(nearest("", ["a", "bcdefg"].into_iter(), 3).len() <= 1);
    }
}
