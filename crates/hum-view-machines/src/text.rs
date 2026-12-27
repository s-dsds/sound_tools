//! How values are written in this view.

use hum_song::{CableKind, Machine, MachineKind, MidiSource, Song};

/// The lowest gain that is not silence, and the highest, in dB.
pub const GAIN: (f32, f32) = (-60.0, 12.0);

pub fn percent(share: f32) -> String {
    format!("{:.0} %", share * 100.0)
}

pub fn gain(gain: f32) -> String {
    let db = crate::levels::decibels(gain);
    // Never "-0.0".
    if db <= GAIN.0 { "silent".into() } else { format!("{:+.1} dB", if db.abs() < 0.05 { 0.0 } else { db }) }
}

/// Where a gain is between the lowest and the highest.
pub fn gain_share(gain: f32) -> f32 {
    ((crate::levels::decibels(gain) - GAIN.0) / (GAIN.1 - GAIN.0)).clamp(0.0, 1.0)
}

pub fn gain_at(share: f32) -> f32 {
    from_db(GAIN.0 + share.clamp(0.0, 1.0) * (GAIN.1 - GAIN.0))
}

/// Below the lowest it is silence.
pub fn from_db(db: f32) -> f32 {
    if db <= GAIN.0 { 0.0 } else { 10f32.powf(db.min(GAIN.1) / 20.0) }
}

pub fn pan(pan: f32) -> String {
    match (pan * 100.0).round() as i32 {
        0 => "middle".into(),
        left if left < 0 => format!("{} left", -left),
        right => format!("{right} right"),
    }
}

/// What the machine is, in a word.
pub fn kind(machine: &Machine) -> &'static str {
    match &machine.kind {
        MachineKind::Master => "master",
        MachineKind::Plugin(_) if machine.ports.audio_in.is_empty() && !machine.ports.audio_out.is_empty() => "generator",
        MachineKind::Plugin(_) if !machine.ports.audio_in.is_empty() => "effect",
        MachineKind::Plugin(_) => "plugin",
        MachineKind::Tape => "tape",
        MachineKind::Macro => "macro",
        MachineKind::NoteHub => "note hub",
        MachineKind::MidiIn(_) => "MIDI in",
    }
}

/// One sign for the kind, for the box.
pub fn mark(machine: &Machine) -> char {
    match kind(machine) {
        "master" => '■',
        "generator" => '♪',
        "effect" => '»',
        "tape" => '▶',
        "macro" => '↕',
        "note hub" => '▼',
        "MIDI in" => '●',
        _ => '·',
    }
}

/// The second line of a box: the plugin's own name, or the kind.
pub fn what(machine: &Machine) -> String {
    match &machine.kind {
        MachineKind::Plugin(plugin) if plugin.name != machine.name => plugin.name.clone(),
        MachineKind::MidiIn(source) => source_name(source),
        _ => kind(machine).to_owned(),
    }
}

pub fn source_name(source: &MidiSource) -> String {
    match source {
        MidiSource::All => "every device".into(),
        MidiSource::Device(name) => name.clone(),
    }
}

pub fn ports(machine: &Machine) -> String {
    let ports = &machine.ports;
    let all = [("sound in", &ports.audio_in), ("sound out", &ports.audio_out), ("notes in", &ports.note_in), ("notes out", &ports.note_out)];
    let named = all.iter().filter(|(_, names)| !names.is_empty()).map(|(what, names)| match names.len() {
        1 => (*what).to_owned(),
        many => format!("{many} {what}"),
    });
    let text = named.collect::<Vec<_>>().join(", ");
    if text.is_empty() { "none".into() } else { text }
}

pub fn cable_kind(kind: &CableKind) -> &'static str {
    match kind {
        CableKind::Audio { .. } => "sound",
        CableKind::Notes { .. } => "notes",
        CableKind::Control { .. } => "control",
    }
}

pub fn name(song: &Song, machine: hum_song::MachineId) -> &str {
    song.machine(machine).map_or("?", |m| m.name.as_str())
}

/// A parameter's name, with its group if it has one.
pub fn param(song: &Song, machine: hum_song::MachineId, param: u32) -> String {
    match song.machine(machine).and_then(|m| m.params.iter().find(|p| p.id == param)) {
        Some(p) if p.module.is_empty() => p.name.clone(),
        Some(p) => format!("{} / {}", p.module, p.name),
        None => "gone".into(),
    }
}
