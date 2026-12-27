//! What of a song is worth listening to by itself: its sections, its machines, and one machine without the rest.

use crate::text::points::gain_of;
use hum_song::{value_at, Cable, CableId, CableKind, ClipContent, EnvTarget, MachineId, MachineKind, Song};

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

/// The song with a cable as the only way out of its machine, into the master: what is behind it need not be there to
/// hear what it carries.
pub fn cable_alone(song: &Song, id: CableId) -> Song {
    let Some(from) = song.cable(id).map(|cable| cable.from) else { return song.clone() };
    let mut small = song.clone();
    let others: Vec<CableId> = song.cables_out_of(from).map(|cable| cable.id).filter(|other| *other != id).collect();
    for other in others {
        let _ = small.disconnect(other);
    }
    let master = small.master_id();
    for cable in small.cables.iter_mut().filter(|cable| cable.id == id) {
        cable.to = master;
        if let CableKind::Audio { to_port, .. } = &mut cable.kind {
            *to_port = 0;
        }
    }
    alone(&small, from)
}

/// The gain of a cable as an envelope draws it between two beats: the root of its mean power. None if none does.
fn drawn_gain(song: &Song, cable: &Cable, from: f64, to: f64) -> Option<f64> {
    const PLACES: u32 = 512;
    let lanes = song.lanes.iter().filter(|lane| song.lane_sounds(lane));
    let envelope = lanes.flat_map(|lane| &lane.envelopes).find(|one| one.target == EnvTarget::CableGain(cable.id) && !one.points.is_empty())?;
    let gain = |k: u32| value_at(&envelope.points, from + (to - from) * (f64::from(k) + 0.5) / f64::from(PLACES)).map_or(0.0, gain_of);
    Some(((0..PLACES).map(|k| gain(k).powi(2)).sum::<f64>() / f64::from(PLACES)).sqrt())
}

/// Why no sound can come into a machine: the muted ones that it all comes from. None if something else feeds it, or
/// nothing at all.
pub fn muted_before(song: &Song, machine: MachineId) -> Option<Vec<String>> {
    let into = |id: MachineId| song.cables_into(id).filter(|cable| !cable.muted && matches!(cable.kind, CableKind::Audio { .. })).map(|cable| cable.from);
    let mut open: Vec<MachineId> = into(machine).collect();
    let (mut seen, mut names) = (open.clone(), Vec::new());
    while let Some(id) = open.pop() {
        let of = song.machine(id)?;
        if of.muted {
            names.push(of.name.clone());
            continue;
        }
        let new: Vec<MachineId> = into(id).collect();
        if new.is_empty() {
            return None;
        }
        for id in new.into_iter().filter(|id| *id != machine) {
            if !seen.contains(&id) {
                seen.push(id);
                open.push(id);
            }
        }
    }
    names.sort();
    (!names.is_empty()).then_some(names)
}

/// How a machine takes part in the mix.
#[derive(Clone, Debug, PartialEq)]
pub struct Voice {
    pub machine: MachineId,
    pub port: u16,
    pub name: String,
    /// The gain of the loudest cable that takes its sound away, in dB; None if no cable does, or all are muted.
    pub gain: Option<f64>,
    /// That cable, if its gain is drawn over the song: then no single number says how loud the machine is behind it.
    pub drawn: Option<CableId>,
    /// It makes sound of its own: nothing goes into it.
    pub source: bool,
    /// Straight into the master.
    pub direct: bool,
    pub muted: bool,
}

/// Every output of a machine from which sound can come, in the order of the song; without the master. `span` is the
/// part of the song that is asked about, in beats; a pattern alone has none, and hears nothing of what is drawn.
pub fn voices(song: &Song, span: Option<(f64, f64)>) -> Vec<Voice> {
    let mut found = Vec::new();
    for machine in song.machines.iter().filter(|machine| machine.kind != MachineKind::Master) {
        for (port, output) in machine.ports.audio_out.iter().enumerate().take(64) {
            let (mut gain, mut drawn, mut direct): (Option<f64>, Option<CableId>, bool) = (None, None, false);
            for cable in song.cables_out_of(machine.id).filter(|cable| !cable.muted) {
                if let CableKind::Audio { from_port, gain: linear, .. } = cable.kind {
                    if usize::from(from_port) == port {
                        let curve = span.and_then(|(from, to)| drawn_gain(song, cable, from, to));
                        let db = 20.0 * curve.unwrap_or(f64::from(linear.abs())).max(1e-6).log10();
                        if gain.is_none_or(|gain| db > gain) {
                            (gain, drawn) = (Some(db), curve.map(|_| cable.id));
                        }
                        direct |= cable.to == song.master_id();
                    }
                }
            }
            if port > 0 && gain.is_none() {
                continue;
            }
            let source = !song.cables_into(machine.id).any(|cable| matches!(cable.kind, CableKind::Audio { .. }));
            let name = if port == 0 { machine.name.clone() } else { format!("{}:{output}", machine.name) };
            found.push(Voice { machine: machine.id, port: port as u16, name, gain, drawn, source, direct, muted: machine.muted });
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
        let of = voices(&b.song, None);
        assert_eq!((of[0].name.as_str(), of[0].source, of[0].direct), ("Drums", true, false));
        assert!((of[0].gain.unwrap() + 6.02).abs() < 0.01, "{:?}", of[0]);
        assert_eq!((of[1].name.as_str(), of[1].source, of[1].direct, of[1].gain), ("Room", false, true, Some(0.0)));
        b.song.mute_cable(cable, true).unwrap();
        assert_eq!(voices(&b.song, None)[0].gain, None);
    }

    #[test]
    fn a_cable_that_is_drawn_counts_as_it_is_drawn() {
        let mut b = Builder::new("", 125.0);
        let (lead, room) = (b.synth("Lead", &[]), b.effect("Room", &[]));
        let send = b.song.connect_audio(lead, room).unwrap();
        let main = b.song.cables_out_of(lead).find(|cable| cable.to != room).unwrap().id;
        b.song.set_cable_gain(main, 0.0).unwrap();
        b.song.set_cable_gain(send, 0.1).unwrap();
        let lane = b.lane("Draw");
        let envelope = b.song.add_envelope(lane, EnvTarget::CableGain(main)).unwrap();
        let point = |at, value| hum_song::Point { at, value, shape: hum_song::Shape::Hold };
        b.song.lane_mut(lane).unwrap().envelopes.iter_mut().find(|one| one.id == envelope).unwrap().points = vec![point(0.0, 0.0), point(8.0, 0.5)];
        let of = |from, to| voices(&b.song, Some((from, to))).remove(0);
        assert_eq!((of(8.0, 16.0).drawn, of(8.0, 16.0).gain), (Some(main), Some(0.0)));
        assert!((of(0.0, 16.0).gain.unwrap() + 3.01).abs() < 0.01, "open for half of the time");
        assert_eq!(of(0.0, 8.0).drawn, None, "shut all the time: the send is the louder way out");
        let small = cable_alone(&b.song, main);
        assert_eq!((small.machines.len(), small.cables.len(), small.cables[0].id), (2, 1, main));
        assert_eq!(small.lanes, b.song.lanes, "with its envelope");
    }

    #[test]
    fn a_bus_is_silent_because_all_that_feeds_it_is_muted() {
        let mut b = Builder::new("", 125.0);
        let (kick, hat, bus, desk) = (b.synth("Kick", &[]), b.synth("Hat", &[]), b.effect("Bus", &[]), b.effect("Desk", &[]));
        b.through(kick, bus);
        b.through(hat, bus);
        b.through(bus, desk);
        assert_eq!(muted_before(&b.song, desk), None);
        b.song.machine_mut(kick).unwrap().muted = true;
        assert_eq!(muted_before(&b.song, desk), None, "the hat still plays");
        b.song.machine_mut(hat).unwrap().muted = true;
        assert_eq!(muted_before(&b.song, desk), Some(vec!["Hat".into(), "Kick".into()]));
        assert_eq!(muted_before(&b.song, kick), None, "nothing feeds it");
    }
}
