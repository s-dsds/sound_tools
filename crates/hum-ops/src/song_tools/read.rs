//! `song_read`: the open song as text, all of it or a part.

use super::args::{page, reads, Args};
use crate::text::find::{instrument_of, lane_name, machine_name, pattern_name, sample_name};
use crate::text::head::{heads, track_name};
use crate::text::names::list;
use crate::text::sequence::{show_lane, LanePart};
use crate::text::units::{bar_in_words, clock, count, number};
use crate::text::{cable, song_out};
use crate::toolbox::{Effect, Reply, Tool};
use crate::Workspace;
use hum_song::{CableKind, ClipContent, Machine, MachineKind, Pattern, PortSide, Song};
use serde_json::{json, Value};

const PARTS: [&str; 9] = ["overview", "machines", "cables", "instruments", "patterns", "samples", "sequence", "automation", "all"];

pub fn tool() -> Tool {
    Tool {
        name: "song_read",
        title: "Read the song",
        description: "The open song as text. Without arguments: an overview with title, tempo, length, machines and where their sound goes, patterns, \
                      lanes, and warnings about what is not heard or not played. Start here, and read again after the user has worked on the song. \
                      Parts: machines (with the parameters that are not at their defaults), cables, instruments, patterns (their columns; pattern_read \
                      gives the notes), samples, sequence (what plays when), automation (envelopes), all (everything, as song_build takes it). \
                      What a part says can be sent back to song_build or to the tool for that part."
            .into(),
        schema: reads(
            json!({
                "part": {"type": "string", "enum": PARTS, "default": "overview", "description": "What to read"},
                "from_line": {"type": "integer", "minimum": 1, "description": "Go on with a long answer from this line"}
            }),
            &[],
        ),
        effect: Effect::Reads,
        idempotent: true,
        run,
    }
}

fn run(ws: &mut Workspace, value: &Value) -> Result<Reply, String> {
    let args = Args::new(value, &["part", "from_line"])?;
    let part = args.choice("part", &PARTS, "overview")?;
    let from = args.whole("from_line", 1, 10_000_000)?.unwrap_or(1);
    let text = match part {
        "overview" => overview(ws),
        part => part_text(ws, part),
    };
    Ok(page(&text, from, &format!("song_read part={part}")).into())
}

fn part_text(ws: &mut Workspace, part: &str) -> String {
    let revision = ws.revision();
    let (song, mut link) = ws.parts();
    let plugins = link.plugins();
    let voice = &mut link;
    let (lines, none) = match part {
        "machines" => {
            let mut lines = song_out::machines(song, voice, &plugins);
            lines.push(format!("; {} is the way out: volume and tempo stand in the line \"song\" of the whole text.", machine_name(song, song.master_id())));
            (lines, "")
        }
        "cables" => (song.cables.iter().map(|cable| format!("cable {}", cable::show(song, voice, cable))).collect(), "There are no cables."),
        "instruments" => (instruments(song), "There are no instruments: machine_add gives one to every machine that takes notes."),
        "patterns" => (song.patterns.iter().map(|pattern| pattern_line(song, pattern)).collect(), "There are no patterns: pattern_write makes them."),
        "samples" => (song.samples.iter().map(|sample| song_out::sample_line(song, sample)).collect(), "There are no samples in the song."),
        "sequence" => (song.lanes.iter().map(|lane| show_lane(song, voice, lane, LanePart::Clips)).collect(), "There are no lanes: sequence_write makes them."),
        "automation" => {
            let drawn = song.lanes.iter().filter(|lane| !lane.envelopes.is_empty());
            (drawn.map(|lane| show_lane(song, voice, lane, LanePart::Envelopes)).collect(), "There are no envelopes: automation_write draws them.")
        }
        _ => {
            let note = format!("; revision {revision}. What a plugin holds beside its parameters is not in this text: song_build takes it from the machine of the same name.");
            (vec![note, song_out::show(song, voice, &plugins)], "")
        }
    };
    if lines.is_empty() { none.to_owned() } else { lines.join("\n") }
}

/// Every instrument, also those that the machines' lines say already.
fn instruments(song: &Song) -> Vec<String> {
    let lines = song.instruments.iter().map(|instrument| {
        let transpose = if instrument.transpose == 0 { String::new() } else { format!(" transpose={:+}", instrument.transpose) };
        let name = crate::text::names::in_quotes(&instrument.name);
        let uses: usize = song.patterns.iter().filter(|pattern| pattern.names_instrument(instrument.number)).count();
        format!("instrument {:02X} {} name={name}{transpose} ; in {}", instrument.number, machine_name(song, instrument.machine), count(uses, "pattern"))
    });
    lines.collect()
}

fn plays(song: &Song, pattern: &Pattern) -> usize {
    let clips = song.lanes.iter().flat_map(|lane| &lane.clips);
    clips.filter(|clip| matches!(clip.content, ClipContent::Pattern { pattern: id, .. } if id == pattern.id)).count()
}

fn pattern_line(song: &Song, pattern: &Pattern) -> String {
    let columns = if pattern.tracks.is_empty() { "no columns".to_owned() } else { heads(song, pattern, &pattern.places(), false).join(" | ") };
    let muted: Vec<_> = (0..pattern.tracks.len()).filter(|&index| pattern.tracks[index].muted).map(|index| track_name(pattern, index)).collect();
    let muted = if muted.is_empty() { String::new() } else { format!(", muted {}", list(&muted)) };
    let beats = number(song.pattern_beats(pattern), 2);
    let notes = count(pattern.note_count(), "note");
    format!("{} ; {beats} beats, {notes}, in {}{muted}: {columns}", song_out::pattern_head(song, pattern), count(plays(song, pattern), "clip"))
}

/// Where the sound, the notes or the values of a machine go, in a few words.
fn way(song: &Song, machine: &Machine) -> String {
    let mut ways = Vec::new();
    for cable in song.cables_out_of(machine.id) {
        let to = machine_name(song, cable.to);
        let muted = if cable.muted { " muted" } else { "" };
        ways.push(match &cable.kind {
            CableKind::Audio { gain, .. } => format!("{to} {}{muted}", crate::text::units::gain_in_words(*gain)),
            CableKind::Notes { .. } => format!("{to} (notes){muted}"),
            CableKind::Control { param, .. } => {
                let param = song.machine(cable.to).map_or(String::new(), |machine| crate::text::find::param_label(machine, *param));
                format!("{to}.{param}{muted}")
            }
        });
    }
    if ways.is_empty() { "nowhere".to_owned() } else { ways.join(", ") }
}

pub fn kind_in_words(machine: &Machine) -> String {
    match &machine.kind {
        MachineKind::Plugin(plugin) => plugin.name.clone(),
        MachineKind::NoteHub => "note hub".into(),
        MachineKind::MidiIn(_) => "MIDI in".into(),
        MachineKind::Tape => "tape".into(),
        MachineKind::Macro => "macro".into(),
        MachineKind::Master => "master".into(),
    }
}

/// `sound` for what makes it from notes, `effect` for what changes it.
pub fn role(machine: &Machine) -> &'static str {
    match machine.kind {
        MachineKind::Plugin(_) if !machine.ports.side(PortSide::AudioIn).is_empty() && machine.ports.note_in.is_empty() => "effect",
        MachineKind::Plugin(_) => "plays notes",
        _ => "built in",
    }
}

/// Length as `56 bars, 1:20`.
pub fn length_in_words(song: &Song) -> String {
    let beats = song.length();
    let bars = number(beats / f64::from(song.beats_per_bar.max(1)), 2);
    format!("{bars} bars, {} beats, {}", number(beats, 2), clock(song.seconds_between(0.0, beats)))
}

pub fn overview(ws: &mut Workspace) -> String {
    let (revision, path, dirty) = (ws.revision(), ws.path.clone(), ws.is_dirty());
    let status = ws.link().status();
    let song = ws.song().clone();
    let song = &*song;
    let title = if song.title.is_empty() { "(no title)".to_owned() } else { crate::text::names::in_quotes(&song.title) };
    let author = if song.author.is_empty() { String::new() } else { format!(" by {}", song.author) };
    let mut lines = vec![
        format!("Song {title}{author}, revision {revision}"),
        format!(
            "{} BPM, {} rows in a beat, {} beats in a bar, volume {}",
            number(song.tempo(), 2),
            song.lpb,
            song.beats_per_bar,
            song_out::volume_in_words(song)
        ),
        format!("length {}", length_in_words(song)),
    ];
    let file = path.map_or("not saved in a file yet".to_owned(), |path| format!("file {}{}", path.display(), if dirty { ", with changes that are not saved" } else { "" }));
    let playing = match (&status.pattern, status.playing) {
        (Some((id, _)), true) => format!("playing pattern {}", pattern_name(song, *id)),
        (None, true) => format!("playing at {}", bar_in_words(song, status.beat)),
        _ => "stopped".to_owned(),
    };
    lines.push(format!("{file}; {playing}"));
    if song.loop_on {
        lines.push(format!("loop from {} to {}", bar_in_words(song, song.loop_start), bar_in_words(song, song.loop_end)));
    }
    if !song.message.is_empty() {
        lines.push(format!("message {}", crate::text::names::short(&crate::text::names::in_quotes(&song.message), 300)));
    }
    let mut part = |title: String, items: Vec<String>| {
        lines.push(String::new());
        lines.push(title);
        lines.extend(items.into_iter().map(|item| format!("  {item}")));
    };
    let machines = song.machines.iter().filter(|machine| machine.kind != MachineKind::Master).map(|machine| {
        let number = instrument_of(song, machine.id).map_or("--".to_owned(), |number| format!("{number:02X}"));
        let state = [(machine.muted, " muted"), (machine.bypassed, " bypassed")].iter().filter(|(is, _)| *is).map(|(_, word)| *word).collect::<String>();
        format!("{number} {} ({}){state} -> {}", machine_name(song, machine.id), kind_in_words(machine), way(song, machine))
    });
    part(format!("machines {} (instrument number, name, type, where it goes)", song.machines.len() - 1), machines.collect());
    if !song.samples.is_empty() {
        let names: Vec<_> = song.samples.iter().map(|sample| sample_name(song, sample.id)).collect();
        part(format!("samples {}", song.samples.len()), vec![names.join(", ")]);
    }
    let patterns = song.patterns.iter().map(|pattern| {
        let lpb = if pattern.lpb == 0 { String::new() } else { format!(" lpb={}", pattern.lpb) };
        let tracks: Vec<_> = (0..pattern.tracks.len()).map(|index| track_name(pattern, index)).collect();
        let tracks = if tracks.is_empty() { "no columns".to_owned() } else { tracks.join(", ") };
        format!("{} rows={}{lpb}, in {}: {tracks}", pattern_name(song, pattern.id), pattern.rows, count(plays(song, pattern), "clip"))
    });
    part(format!("patterns {}", song.patterns.len()), patterns.collect());
    let lanes = song.lanes.iter().map(|lane| {
        let state = [(lane.muted, " muted"), (lane.solo, " solo")].iter().filter(|(is, _)| *is).map(|(_, word)| *word).collect::<String>();
        let envelopes = if lane.envelopes.is_empty() { String::new() } else { format!(", {}", count(lane.envelopes.len(), "envelope")) };
        format!("{}{state}: {}{envelopes}", lane_name(song, lane.id), clips_in_short(song, lane))
    });
    part(format!("lanes {}", song.lanes.len()), lanes.collect());
    if !song.markers.is_empty() {
        let markers: Vec<_> = song.markers.iter().map(|marker| format!("{} {}", bar_in_words(song, marker.at), crate::text::names::in_quotes(&marker.name))).collect();
        part("markers".into(), vec![markers.join(", ")]);
    }
    let warnings = super::warn::about(song);
    if !warnings.is_empty() {
        part("warnings".into(), warnings);
    }
    lines.join("\n")
}

/// What a lane plays, with the bar where each run of the same begins: `bar 1 Intro x2, bar 9 Beat x8`.
pub fn clips_in_short(song: &Song, lane: &hum_song::Lane) -> String {
    const MOST: usize = 24;
    let mut runs: Vec<(String, f64, f64, f64)> = Vec::new();
    for clip in &lane.clips {
        let (name, whole) = match &clip.content {
            ClipContent::Pattern { pattern, .. } => {
                (pattern_name(song, *pattern), song.pattern(*pattern).map_or(1.0, |pattern| song.pattern_beats(pattern)))
            }
            ClipContent::Audio(audio) => (format!("audio {}", sample_name(song, audio.sample)), clip.length),
        };
        let times = clip.length / whole.max(1e-9);
        match runs.last_mut().filter(|run| run.0 == name && run.2 == clip.start) {
            Some(run) => (run.2, run.3) = (clip.end(), run.3 + times),
            None => runs.push((name, clip.start, clip.end(), times)),
        }
    }
    if runs.is_empty() {
        return "empty".to_owned();
    }
    let more = if runs.len() > MOST { format!(", and {} more", runs.len() - MOST) } else { String::new() };
    let runs = runs.iter().take(MOST).map(|(name, start, _, times)| {
        let times = if (times - 1.0).abs() < 1e-9 { String::new() } else { format!(" x{}", number(*times, 2)) };
        format!("{} {name}{times}", bar_in_words(song, *start))
    });
    runs.collect::<Vec<_>>().join(", ") + &more
}
