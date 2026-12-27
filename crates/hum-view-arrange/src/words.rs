//! Numbers and names as this view prints them.

use crate::edit;
use hum_song::{Cable, CableKind, Clip, ClipContent, EnvTarget, MachineId, Song};

/// A place in the song as bar and beat, both from 1, with hundredths of a beat if it is between two.
pub fn place(song: &Song, beat: f64) -> String {
    let bar = edit::bar(song);
    // Half a hundredth more, so that 3.9999 is the next beat and not 3.99.
    let beat = beat.max(0.0) + 0.005;
    let (bars, beats) = ((beat / bar).floor(), (beat % bar).floor());
    let part = ((beat - beat.floor()) * 100.0).floor();
    if part < 1.0 { format!("{}.{}", bars + 1.0, beats + 1.0) } else { format!("{}.{}.{part:02}", bars + 1.0, beats + 1.0) }
}

/// A length in bars, and what is left of it in beats.
pub fn length(song: &Song, beats: f64) -> String {
    let bars = beats / edit::bar(song);
    let one = |n: f64, word: &str| if (n - 1.0).abs() < 1e-3 { format!("1 {word}") } else { format!("{} {word}s", number(n)) };
    let whole = (bars + 1e-3).floor();
    let rest = beats - whole * edit::bar(song);
    match () {
        _ if whole < 1.0 => one(beats, "beat"),
        _ if rest < 0.005 => one(whole, "bar"),
        _ => format!("{} {}", one(whole, "bar"), one((rest * 100.0).round() / 100.0, "beat")),
    }
}

/// With up to three digits after the point, and none that say nothing.
pub fn number(value: f64) -> String {
    let text = format!("{value:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

pub fn clock(seconds: f64) -> String {
    let whole = seconds.max(0.0).round() as u64;
    format!("{}:{:02}", whole / 60, whole % 60)
}

pub fn db(value: f64) -> String {
    if value < -90.0 { "silent".into() } else { format!("{value:+.1} dB") }
}

/// The number and the name of what a clip plays.
pub fn clip(song: &Song, clip: &Clip) -> (String, String) {
    match &clip.content {
        ClipContent::Pattern { pattern, .. } => match edit::pattern_number(song, *pattern) {
            Some(number) => (format!("{number:02X}"), song.patterns[number].name.clone()),
            None => ("??".into(), "gone".into()),
        },
        ClipContent::Audio(audio) => ("~".into(), song.sample(audio.sample).map_or("gone".into(), |sample| sample.name.clone())),
    }
}

fn machine(song: &Song, id: MachineId) -> &str {
    song.machine(id).map_or("gone", |machine| &machine.name)
}

pub fn cable(song: &Song, cable: &Cable) -> String {
    format!("{} to {}", machine(song, cable.from), machine(song, cable.to))
}

/// What an envelope moves, for the narrow head of its lane. Every cable has a gain: its ends tell it from the next one.
pub fn head(song: &Song, at: EnvTarget) -> String {
    let (of, name) = target(song, at);
    if matches!(at, EnvTarget::CableGain(_)) { of.replacen(" to ", " → ", 1) } else { name }
}

/// What an envelope moves: the machine or the cable, and the parameter.
pub fn target(song: &Song, target: EnvTarget) -> (String, String) {
    match target {
        EnvTarget::Param(at) => {
            let name = edit::param(song, target).map_or("gone".into(), |param| param.name.clone());
            (machine(song, at.machine).to_owned(), name)
        }
        EnvTarget::CableGain(id) => {
            let known = song.cables.iter().find(|cable| cable.id == id && matches!(cable.kind, CableKind::Audio { .. }));
            (known.map_or("cable gone".into(), |known| cable(song, known)), "Gain".into())
        }
    }
}
