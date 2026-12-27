//! What of a song is worth listening to by itself: its sections, its machines, and one machine without the rest.

use hum_song::{CableKind, ClipContent, MachineId, MachineKind, Song};

/// More sections than this are no help.
const MOST: usize = 40;

/// A stretch of the arrangement, in beats.
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub name: String,
    pub from: f64,
    pub to: f64,
}

/// The sections between two beats: from marker to marker, or without markers as long as the same patterns and
/// sounds play. What is shorter than a bar belongs to the section before it.
pub fn sections(song: &Song, from: f64, to: f64) -> Vec<Section> {
    let bar = f64::from(song.beats_per_bar.max(1));
    let inside = |beat: &f64| *beat > from + 1e-6 && *beat < to - 1e-6;
    let marked = song.markers.iter().any(|marker| marker.at < to - 1e-6 && !marker.name.trim().is_empty());
    let clips = song.lanes.iter().filter(|lane| song.lane_sounds(lane)).flat_map(|lane| &lane.clips);
    let mut lines: Vec<f64> = match marked {
        true => song.markers.iter().map(|marker| marker.at).filter(inside).collect(),
        false => clips.filter(|clip| !clip.muted).flat_map(|clip| [clip.start, clip.end()]).filter(inside).collect(),
    };
    lines.push(from);
    lines.sort_by(f64::total_cmp);
    lines.dedup();
    let name = |beat: f64| match marked {
        true => song.markers.iter().rfind(|marker| marker.at <= beat + 1e-6).map_or("before the first marker".to_owned(), |marker| marker.name.clone()),
        false => playing(song, beat),
    };
    let mut found: Vec<Section> = Vec::new();
    for (k, line) in lines.iter().enumerate() {
        let end = lines.get(k + 1).copied().unwrap_or(to);
        let name = name(*line);
        match found.last_mut() {
            Some(last) if last.name == name || end - line < bar - 1e-6 => last.to = end,
            _ => found.push(Section { name, from: *line, to: end }),
        }
    }
    if found.len() > MOST {
        // Too restless for that: equal parts of whole bars.
        let long = (((to - from) / bar / 16.0).ceil().max(1.0) as u32).next_power_of_two();
        let long = f64::from(long) * bar;
        let count = ((to - from) / long).ceil() as usize;
        let part = |k: usize| from + k as f64 * long;
        return (0..count).map(|k| Section { name: playing(song, part(k)), from: part(k), to: part(k + 1).min(to) }).collect();
    }
    found
}

/// `Beat + Bass`, by the names of the patterns and samples that play at a beat.
fn playing(song: &Song, beat: f64) -> String {
    let mut names: Vec<&str> = Vec::new();
    for (_, clip) in song.clips_at(beat + 1e-6) {
        let name = match &clip.content {
            ClipContent::Pattern { pattern, .. } => song.pattern(*pattern).map(|pattern| pattern.name.as_str()),
            ClipContent::Audio(audio) => song.sample(audio.sample).map(|sample| sample.name.as_str()),
        };
        if let Some(name) = name.filter(|name| !names.contains(name)) {
            names.push(name);
        }
    }
    match names.len() {
        0 => "(nothing)".to_owned(),
        count @ 5.. => format!("{} + {} more", names[..3].join(" + "), count - 3),
        _ => names.join(" + "),
    }
}

/// Every machine whose sound, notes or knobs reach this one, itself among them.
pub fn sources_of(song: &Song, machine: MachineId) -> Vec<MachineId> {
    let mut found = vec![machine];
    let mut next = 0;
    while let Some(id) = found.get(next).copied() {
        let new: Vec<MachineId> = song.cables_into(id).map(|cable| cable.from).filter(|from| !found.contains(from)).collect();
        found.extend(new);
        next += 1;
    }
    found
}

/// Whether sound of one machine reaches another through cables that are on.
pub fn reaches(song: &Song, from: MachineId, to: MachineId) -> bool {
    let mut found = vec![from];
    let mut next = 0;
    while let Some(id) = found.get(next).copied() {
        if id == to {
            return true;
        }
        let sound = song.cables_out_of(id).filter(|cable| !cable.muted && matches!(cable.kind, CableKind::Audio { .. }));
        let new: Vec<MachineId> = sound.map(|cable| cable.to).filter(|to| !found.contains(to)).collect();
        found.extend(new);
        next += 1;
    }
    false
}

/// The song without all that has no part in the sound of one machine, which renders much faster.
pub fn alone(song: &Song, machine: MachineId) -> Song {
    let mut small = song.clone();
    let mut kept = sources_of(song, machine);
    // What moves the tempo stays too.
    kept.extend(sources_of(song, song.master_id()).into_iter().filter(|id| {
        *id == song.master_id() || song.machine(*id).is_some_and(|machine| machine.kind == MachineKind::Macro)
    }));
    let gone: Vec<MachineId> = song.machines.iter().map(|machine| machine.id).filter(|id| !kept.contains(id)).collect();
    for lane in song.lanes.iter().filter(|lane| lane.tape.is_some_and(|tape| gone.contains(&tape))) {
        if let Some(lane) = small.lane_mut(lane.id) {
            lane.clips.retain(|clip| !clip.content.is_audio());
        }
    }
    for id in gone {
        // A machine that will not go is only slower.
        let _ = small.remove_machine(id);
    }
    small
}

/// How a machine takes part in the mix.
#[derive(Clone, Debug, PartialEq)]
pub struct Voice {
    pub machine: MachineId,
    pub port: u16,
    pub name: String,
    /// The gain of the loudest cable that takes its sound away, in dB; None if no cable does, or all are muted.
    pub gain: Option<f64>,
    /// It makes sound of its own: nothing goes into it.
    pub source: bool,
    /// Straight into the master.
    pub direct: bool,
    pub muted: bool,
}

/// Every output of a machine from which sound can come, in the order of the song; without the master.
pub fn voices(song: &Song) -> Vec<Voice> {
    let mut found = Vec::new();
    for machine in song.machines.iter().filter(|machine| machine.kind != MachineKind::Master) {
        for (port, output) in machine.ports.audio_out.iter().enumerate().take(64) {
            let (mut gain, mut direct): (Option<f64>, bool) = (None, false);
            for cable in song.cables_out_of(machine.id).filter(|cable| !cable.muted) {
                if let CableKind::Audio { from_port, gain: linear, .. } = cable.kind {
                    if usize::from(from_port) == port {
                        let db = 20.0 * f64::from(linear).max(1e-6).log10();
                        gain = Some(gain.map_or(db, |gain| gain.max(db)));
                        direct |= cable.to == song.master_id();
                    }
                }
            }
            if port > 0 && gain.is_none() {
                continue;
            }
            let source = !song.cables_into(machine.id).any(|cable| matches!(cable.kind, CableKind::Audio { .. }));
            let name = if port == 0 { machine.name.clone() } else { format!("{}:{output}", machine.name) };
            found.push(Voice { machine: machine.id, port: port as u16, name, gain, source, direct, muted: machine.muted });
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use hum_song::{Builder, TrackSpec};

    fn names(sections: &[Section]) -> Vec<(&str, f64, f64)> {
        sections.iter().map(|section| (section.name.as_str(), section.from, section.to)).collect()
    }

    #[test]
    fn sections_go_from_marker_to_marker_or_by_what_plays() {
        let mut b = Builder::new("", 125.0);
        let (beat, bass) = (b.pattern("Beat", 16, &[], ""), b.pattern("Bass", 32, &[], ""));
        for start in [0.0, 4.0, 8.0, 12.0] {
            b.play(beat, start);
        }
        let lane = b.lane("Low");
        b.clip(lane, bass, 8.0);
        assert_eq!(names(&sections(&b.song, 0.0, 16.0)), [("Beat", 0.0, 8.0), ("Beat + Bass", 8.0, 16.0)]);
        assert_eq!(names(&sections(&b.song, 6.0, 10.0)), [("Beat", 6.0, 10.0)], "less than a bar belongs to what was before");
        b.song.add_marker(4.0, "Drop").unwrap();
        assert_eq!(names(&sections(&b.song, 0.0, 16.0)), [("before the first marker", 0.0, 4.0), ("Drop", 4.0, 16.0)]);
        assert_eq!(names(&sections(&b.song, 8.0, 16.0)), [("Drop", 8.0, 16.0)]);
    }

    #[test]
    fn a_restless_song_is_cut_into_equal_parts() {
        let mut b = Builder::new("", 125.0);
        for k in 0..100 {
            let pattern = b.pattern(&format!("P{k}"), 16, &[], "");
            b.play(pattern, f64::from(k) * 4.0);
        }
        let parts = sections(&b.song, 0.0, 400.0);
        assert_eq!((parts.len(), parts[1].name.as_str(), parts[1].from, parts[12].to), (13, "P8", 32.0, 400.0));
    }

    #[test]
    fn a_machine_alone_keeps_all_that_feeds_it() {
        let mut b = Builder::new("", 125.0);
        let (drums, bass, room) = (b.synth("Drums", &[]), b.synth("Bass", &[]), b.effect("Room", &[]));
        b.through(drums, room);
        let (one, two) = (b.instrument(drums), b.instrument(bass));
        let pattern = b.pattern("A", 16, &[TrackSpec::notes("a", one, 1), TrackSpec::notes("b", two, 1)], "");
        b.play(pattern, 0.0);
        let sample = b.sample("Tape", "a.wav", 100);
        let lane = b.lane("Tape");
        b.audio(lane, sample, 0.0);
        let small = alone(&b.song, room);
        let left: Vec<&str> = small.machines.iter().map(|machine| machine.name.as_str()).collect();
        assert_eq!(left, ["Master", "Drums", "Room"]);
        assert_eq!(small.patterns, b.song.patterns);
        assert_eq!((reaches(&b.song, drums, b.song.master_id()), reaches(&b.song, room, drums)), (true, false));
    }

    #[test]
    fn voices_know_their_cables() {
        let mut b = Builder::new("", 125.0);
        let (drums, room) = (b.synth("Drums", &[]), b.effect("Room", &[]));
        let cable = b.through(drums, room);
        b.song.set_cable_gain(cable, 0.5).unwrap();
        let of = voices(&b.song);
        assert_eq!((of[0].name.as_str(), of[0].source, of[0].direct), ("Drums", true, false));
        assert!((of[0].gain.unwrap() + 6.02).abs() < 0.01, "{:?}", of[0]);
        assert_eq!((of[1].name.as_str(), of[1].source, of[1].direct, of[1].gain), ("Room", false, true, Some(0.0)));
        b.song.mute_cable(cable, true).unwrap();
        assert_eq!(voices(&b.song)[0].gain, None);
    }
}
