//! `measure` and `render`, on an engine that plays tones for machines.

use super::*;
use crate::pool::stage::frames_of;
use hum_link::{Point, Render};
use hum_song::{Builder, EnvTarget, MachineId, MachineKind, Song, TrackSpec};

const LEVEL: f64 = -20.0;

/// What a machine of the test sounds like: a tone by its name, on for as long as its patterns play.
fn tone(name: &str) -> (f64, f64) {
    match name {
        "Drums" => (110.0, LEVEL),
        "Bass" => (40.0, LEVEL),
        "Growl" => (112.0, LEVEL),
        "Pad" => (1000.0, LEVEL),
        "Shout" => (700.0, -4.0),
        "Dust" => (3000.0, -55.0),
        _ => (440.0, LEVEL),
    }
}

/// The sum of the tones of all machines that reach the point, each while a clip or the pattern plays its instrument.
fn player(render: &Render) -> Sound {
    let song = &mut Song::clone(&render.song);
    song.solo_to_mutes();
    let song = &*song;
    let end = match render.point {
        Point::Master => song.master_id(),
        Point::Machine { machine, .. } => machine,
        Point::Cable(cable) => song.cable(cable).unwrap().from,
    };
    let frames = frames_of(render);
    let mut out = vec![0.0f32; frames];
    // Behind a cable its drawn gain counts.
    let drawn = |beat: f64| match render.point {
        Point::Cable(cable) => {
            let envelope = song.lanes.iter().flat_map(|lane| &lane.envelopes).find(|one| one.target == EnvTarget::CableGain(cable));
            envelope.and_then(|envelope| hum_song::value_at(&envelope.points, beat)).map_or(1.0, crate::text::points::gain_of)
        }
        _ => 1.0,
    };
    let beat = 60.0 / song.tempo() * RATE;
    for machine in song.machines.iter().filter(|m| !m.muted && crate::measure::parts::reaches(song, m.id, end)) {
        let (hz, db) = tone(&machine.name);
        for (from, to) in plays(render, song, machine.id) {
            let peak = 10f64.powf(db / 20.0);
            let range = ((from - render.from).max(0.0) * beat) as usize..(((to - render.from).max(0.0) * beat) as usize).min(frames);
            for i in range {
                let gain = drawn(render.from + i as f64 / beat);
                out[i] += (gain * peak * (std::f64::consts::TAU * hz * i as f64 / RATE).sin()) as f32;
            }
        }
    }
    Sound::new(vec![out.clone(), out], RATE)
}

fn plays(render: &Render, song: &Song, machine: MachineId) -> Vec<(f64, f64)> {
    let numbers: Vec<u8> = song.instruments.iter().filter(|i| i.machine == machine).map(|i| i.number).collect();
    let names = |id| song.pattern(id).is_some_and(|pattern| numbers.iter().any(|number| pattern.names_instrument(*number)));
    if let Some(id) = render.pattern {
        return if names(id) { vec![(0.0, render.to)] } else { Vec::new() };
    }
    let clips = song.lanes.iter().flat_map(|lane| &lane.clips);
    let clips = clips.filter(|clip| matches!(clip.content, hum_song::ClipContent::Pattern { pattern, .. } if names(pattern)));
    clips.map(|clip| (clip.start, clip.end())).collect()
}

/// Sixteen bars: drums all through, the bass from bar 5 on, a pad in bars 9 to 12.
pub(super) fn song_with(names: &[&str]) -> Song {
    let mut b = Builder::new("First Light", 120.0);
    for (name, (from, bars)) in names.iter().zip([(0.0, 16.0), (4.0, 12.0), (8.0, 4.0), (0.0, 16.0)]) {
        let machine = b.synth(name, &[]);
        let number = b.instrument(machine);
        let pattern = b.pattern(&format!("{name} A"), 16, &[TrackSpec::notes("a", number, 1)], "00: C-3");
        let lane = b.lane(name);
        let clip = b.clip(lane, pattern, from * 4.0);
        b.song.resize_clip(clip, bars * 4.0).unwrap();
    }
    b.song
}

pub(super) fn listening(folder: &Folder, song: Song) -> Workspace {
    let mut ws = workspace(folder);
    ws.replace(song, None);
    stage(&mut ws).player = Some(Box::new(player));
    ws
}

#[test]
fn a_song_is_told_in_numbers_sections_and_warnings() {
    let folder = Folder::new();
    let mut ws = listening(&folder, song_with(&["Drums", "Bass", "Pad"]));
    let text = call(&mut ws, "measure", json!({}));
    assert!(text.starts_with("Song \"First Light\", bar 1 to bar 17, 32.00 s and 3.00 s of tail\nloudness  -"), "{text}");
    assert!(text.contains("a mark is a bar, a step is 3 dB"), "{text}");
    assert!(text.contains("silence   none longer than 0.5 s"), "{text}");
    let sections: Vec<&str> = text.lines().filter(|line| line.contains(" bars ")).collect();
    assert_eq!(sections.len(), 4, "{text}");
    assert!(sections[0].contains("bar 1 ") && sections[0].ends_with("Drums A"), "{text}");
    assert!(sections[2].contains("bar 9") && sections[2].ends_with("Drums A + Bass A + Pad A"), "{text}");
    assert_eq!(stage(&mut ws).rendered.len(), 1);
    assert!(text.contains("warnings"), "{text}");
}

#[test]
fn each_machine_is_heard_alone_and_told_apart() {
    let folder = Folder::new();
    let mut ws = listening(&folder, song_with(&["Drums", "Bass", "Pad", "Growl"]));
    let before = ws.song().clone();
    let text = call(&mut ws, "measure", json!({"each": "machine"}));
    assert_eq!(*ws.song(), before);
    let line = |name: &str| text.lines().find(|line| line.trim_start().starts_with(name) && line.contains("LUFS  peak")).unwrap_or_else(|| panic!("{name}: {text}"));
    assert!(line("Drums").contains("1 different bar of 16") && line("Drums").contains("mostly bass"), "{text}");
    assert!(line("Bass").contains("|····████████████|") && line("Pad").contains("|········████····|"), "{text}");
    assert!(text.contains("1000.0 Hz (B-6 +21c) -20."), "{text}");
    assert!(text.contains("- Drums and Growl fight around 125 Hz for 100 % of the time"), "{text}");
    assert!(text.contains("- Bass: its strongest partial is 40.0 Hz") && !text.contains("Pad and"), "{text}");
    let rendered = &stage(&mut ws).rendered;
    assert_eq!(rendered.len(), 5);
    assert_eq!(rendered[1].song.machines.len(), 2, "only what has a part in it is loaded");
    assert_eq!((rendered[3].from, rendered[3].to), (0.0, 64.0), "all as long as the song");
}

#[test]
fn a_mix_that_was_turned_is_measured_again_without_playing_its_machines_again() {
    let folder = Folder::new();
    let mut ws = listening(&folder, song_with(&["Drums", "Bass", "Pad"]));
    let line = |text: &str| text.lines().find(|line| line.trim_start().starts_with("Bass") && line.contains("LUFS  peak")).unwrap().to_owned();
    let before = line(&call(&mut ws, "measure", json!({"each": "machine"})));
    assert_eq!(stage(&mut ws).rendered.len(), 4);
    let cable = ws.song().cables[1].id;
    ws.edit("Turn", |song| Ok(song.set_cable_gain(cable, 0.5)?)).unwrap();
    let after = line(&call(&mut ws, "measure", json!({"each": "machine"})));
    assert_eq!(stage(&mut ws).rendered.len(), 5, "the whole again, the machines from memory");
    assert_ne!(before, after, "its new gain is counted");
}

#[test]
fn a_machine_whose_cable_is_drawn_is_told_as_loud_as_it_is_drawn() {
    let folder = Folder::new();
    let mut song = song_with(&["Drums", "Bass", "Pad"]);
    let cable = song.cables[2].id;
    song.set_cable_gain(cable, 0.0).unwrap();
    let mut ws = listening(&folder, song);
    let line = |text: &str| text.lines().find(|line| line.trim_start().starts_with("Pad") && !line.contains("different: ")).unwrap().to_owned();
    call(&mut ws, "automation_write", json!({"target": "Pad -> Master", "points": "b1=off hold b11=0dB hold"}));
    let text = call(&mut ws, "measure", json!({"each": "machine", "from": "bar 9", "to": "bar 13"}));
    assert!(line(&text).contains(" -20.2 LUFS  peak  -20.0 dB"), "{text}");
    let picture = line(&text).split('|').nth(1).unwrap().to_owned();
    assert!(picture.starts_with('·') && picture.ends_with('█'), "{text}");
    let text = call(&mut ws, "measure", json!({"each": "machine", "from": "bar 9", "to": "bar 11"}));
    assert!(line(&text).contains("silent") && text.contains("- Pad: its cable is shut here"), "{text}");
}

#[test]
fn a_bus_whose_machines_are_muted_on_purpose_is_no_fault() {
    let folder = Folder::new();
    let mut ws = listening(&folder, song_with(&["Drums", "Bass", "Pad"]));
    let template = ws.link().template("clap", "test.echo").unwrap();
    ws.edit("Bus", |song| {
        let bus = song.add_plugin("Room", template.plugin, template.ports, template.params, (0, 0))?;
        let pad = song.machines[3].id;
        song.connect_audio(pad, bus)?;
        song.connect_audio(bus, song.master_id())?;
        song.machine_mut(pad).unwrap().muted = true;
        Ok(())
    })
    .unwrap();
    let text = call(&mut ws, "measure", json!({"each": "machine"}));
    assert!(text.contains("  Room   silent: Pad muted") && !text.contains("- Room") && text.contains("  muted: Pad"), "{text}");
    let text = call(&mut ws, "measure", json!({"what": "Room"}));
    assert!(text.contains("what goes into \"Room\" is muted: Pad"), "{text}");
}

#[test]
fn a_solo_is_said_with_the_sound_of_the_song_and_keeps_nobody_from_one_machine() {
    let folder = Folder::new();
    let mut ws = listening(&folder, song_with(&["Drums", "Bass", "Pad"]));
    ws.edit("Solo", |song| Ok(song.machine_mut(song.machines[3].id).unwrap().solo = true)).unwrap();
    let text = call(&mut ws, "measure", json!({"each": "machine"}));
    assert!(text.contains("only what passes through Pad is heard: solo is on there"), "{text}");
    assert!(text.contains("not heard, for others are solo: Drums, Bass") && text.contains("  Pad  ") && !text.contains("connect it"), "{text}");
    let text = call(&mut ws, "measure", json!({"what": "Drums"}));
    assert!(!text.contains("solo") && !text.contains("nothing is heard"), "{text}");
    let text = call(&mut ws, "measure", json!({"machines": ["Drums"]}));
    assert!(text.contains("  Drums  ") && !text.contains("not heard, for"), "{text}");
    // The stems are the parts of what is heard.
    let text = call(&mut ws, "render", json!({"file": "alone", "stems": "machines", "tail": 0}));
    assert!(text.contains("alone - Pad.wav") && !text.contains("Drums.wav"), "{text}");
    // Solo and muted: nothing at all, and the reason.
    ws.edit("Mute", |song| Ok(song.machine_mut(song.machines[3].id).unwrap().muted = true)).unwrap();
    let text = call(&mut ws, "measure", json!({}));
    assert!(text.contains("nothing is heard at all: only what passes through Pad"), "{text}");
}

#[test]
fn a_steady_tone_is_drawn_without_gaps_however_short_the_marks_are() {
    let folder = Folder::new();
    let mut song = song_with(&["Drums"]);
    let tempo = hum_song::ParamTarget { machine: song.master_id(), param: hum_song::MASTER_TEMPO };
    song.set_param(tempo, 172.0).unwrap();
    let mut ws = listening(&folder, song);
    let text = call(&mut ws, "measure", json!({"from": "bar 2", "to": "bar 4"}));
    assert!(text.contains(&format!("|{}| a mark is a quarter of a beat", "█".repeat(32))), "{text}");
}

#[test]
fn a_file_that_was_rendered_is_measured_by_its_sections_without_rendering() {
    let folder = Folder::new();
    let mut ws = listening(&folder, song_with(&["Drums", "Bass", "Pad"]));
    let fresh = call(&mut ws, "measure", json!({"each": "section", "tail": 4}));
    call(&mut ws, "render", json!({"file": "mix.wav", "format": "wav32f"}));
    let count = stage(&mut ws).rendered.len();
    let told = call(&mut ws, "measure", json!({"file": "mix.wav", "each": "section"}));
    let path = folder.join("renders/mix.wav");
    let note = format!("read from {}, not rendered again\n", path.display());
    assert!(told.contains(&note), "{told}");
    assert_eq!(told.replace(&note, ""), fresh, "the same as a render says");
    let part = call(&mut ws, "measure", json!({"file": "mix", "from": "bar 9", "to": "bar 13"}));
    assert!(part.starts_with("Song \"First Light\", bar 9 to bar 13, 8.00 s\n") && !part.contains("mostly"), "{part}");
    assert_eq!(stage(&mut ws).rendered.len(), count, "nothing was rendered");

    call(&mut ws, "render", json!({"file": "part.wav", "from": "bar 9", "to": "bar 13"}));
    let alone = call(&mut ws, "measure", json!({"file": "part.wav"}));
    assert!(alone.contains("8.00 s, 48000 Hz, stereo") && alone.contains("shorter than the song: give \"from\"") && alone.contains("LUFS"), "{alone}");
    let part = call(&mut ws, "measure", json!({"file": "part.wav", "from": "bar 9", "to": "bar 13"}));
    assert!(part.starts_with("Song \"First Light\", bar 9 to bar 13, 8.00 s\n"), "{part}");
    assert!(refused(&mut ws, "measure", json!({"file": "part.wav", "from": "bar 1", "to": "bar 13"})).contains("rendered with"));
    assert!(refused(&mut ws, "measure", json!({"file": "none.wav"})).contains("There is no file"));
    assert!(refused(&mut ws, "measure", json!({"file": "mix.wav", "each": "machine"})).contains("one by one"));
    assert!(refused(&mut ws, "measure", json!({"file": "mix.wav", "at": "Bass"})).contains("\"from\" and \"to\""));
    assert!(refused(&mut ws, "measure", json!({"file": "/etc/hostname"})).contains("not to"));
}

#[test]
fn a_client_in_a_hurry_gets_the_machines_in_several_calls() {
    let folder = Folder::new();
    let mut ws = listening(&folder, song_with(&["Drums", "Bass", "Pad"]));
    // The whole alone takes longer than there is time.
    let mut renders = 0;
    stage(&mut ws).player = Some(Box::new(move |render| {
        renders += 1;
        std::thread::sleep(std::time::Duration::from_millis(if renders == 1 { 1100 } else { 0 }));
        player(render)
    }));
    let first = call(&mut ws, "measure", json!({"each": "machine", "within": 1}));
    assert!(first.contains("  not yet: Bass, Pad.") && first.contains("  Drums "), "one is done all the same: {first}");
    let second = call(&mut ws, "measure", json!({"each": "machine", "within": 100_000}));
    assert!(!second.contains("not yet") && second.contains("  Pad "), "{second}");
    assert_eq!(stage(&mut ws).rendered.len(), 2 + 3, "the whole again, and only what was left");
}

#[test]
fn a_machine_far_from_the_others_is_named() {
    let folder = Folder::new();
    let mut ws = listening(&folder, song_with(&["Drums", "Pad", "Shout", "Dust"]));
    let text = call(&mut ws, "measure", json!({"each": "machine"}));
    assert!(text.contains("- Shout: 1") && text.contains("louder than the middle of the others"), "{text}");
    assert!(text.contains("- Dust: 4") && text.contains("dB below Shout: hardly to be heard"), "{text}");
}

#[test]
fn a_part_a_pattern_a_machine_and_notes_by_hand_can_be_listened_to() {
    let folder = Folder::new();
    let mut ws = listening(&folder, song_with(&["Drums", "Bass", "Pad"]));
    let text = call(&mut ws, "measure", json!({"from": "bar 9", "to": "bar 11"}));
    assert!(text.starts_with("Song \"First Light\", bar 9 to bar 11, 4.00 s\n"), "no tail where the song goes on: {text}");
    let text = call(&mut ws, "measure", json!({"what": "bass a"}));
    assert!(text.starts_with("Pattern \"Bass A\", 4 beats, 2.00 s\n") && text.contains("a mark is a quarter of a beat"), "{text}");
    let text = call(&mut ws, "measure", json!({"what": "Pad", "from": "Bass A:0", "to": "bar 12"}));
    assert!(text.starts_with("Song \"First Light\", bar 5 to bar 12, at Pad,"), "{text}");
    assert!(text.contains("silence   7.9") && text.contains(" s from bar 5") && text.contains("partials  1000.0 Hz"), "{text}");
    let text = call(&mut ws, "measure", json!({"what": "Pad", "notes": ["C-4", "D#4"], "beats": 2}));
    assert!(text.starts_with("Pad playing C-4 D#4, at Pad, 1.06 s and 1.00 s of tail"), "{text}");
    let render = stage(&mut ws).rendered.last().unwrap();
    let pattern = render.song.pattern(render.pattern.unwrap()).unwrap();
    assert_eq!((pattern.note_count(), pattern.rows), (2, 17));
    assert_eq!(ws.song().patterns.len(), 3, "the open song knows nothing of it");
}

#[test]
fn silence_is_explained() {
    let folder = Folder::new();
    let mut song = song_with(&["Drums", "Bass"]);
    let id = song.machines[1].id;
    song.machine_mut(id).unwrap().muted = true;
    song.add_machine("Mute", MachineKind::NoteHub, (0, 0)).unwrap();
    let mut ws = listening(&folder, song);
    stage(&mut ws).player = Some(Box::new(|render| Sound::new(vec![vec![0.0; frames_of(render)]; 2], RATE)));
    let text = call(&mut ws, "measure", json!({}));
    assert!(text.contains("- nothing is heard at all: look whether the patterns have notes"), "{text}");
    let instrument = ws.song().instruments[1].number;
    ws.edit("", |song| Ok(song.remove_instrument(instrument)?)).unwrap();
    let text = call(&mut ws, "measure", json!({"what": "Bass"}));
    assert!(text.contains("\"Bass\" has no instrument number"), "{text}");
}

#[test]
fn what_cannot_be_listened_to_is_refused_with_a_way_out() {
    let folder = Folder::new();
    let mut ws = listening(&folder, song_with(&["Drums", "Bass", "Pad"]));
    assert!(refused(&mut ws, "measure", json!({"what": "Bas"})).contains("The nearest are: Bass"));
    assert!(refused(&mut ws, "measure", json!({"what": "Bass A", "from": 4})).contains("leave \"from\" and \"to\" out"));
    assert!(refused(&mut ws, "measure", json!({"from": "bar 9", "to": "bar 5"})).contains("nothing from bar 9 to bar 5"));
    assert!(refused(&mut ws, "measure", json!({"to": 100_000})).contains("20:00.0 are the most"));
    assert!(refused(&mut ws, "measure", json!({"beats": 3})).contains("\"notes\""));
    assert!(refused(&mut ws, "measure", json!({"what": "Master", "notes": ["C-4"]})).contains("takes no notes"));
    ws.replace(Song::new(), None);
    assert!(refused(&mut ws, "measure", json!({})).contains("no clips yet"));
}

#[test]
fn a_render_becomes_a_file_next_to_the_song() {
    let folder = Folder::new();
    let mut ws = listening(&folder, song_with(&["Drums", "Bass", "Pad"]));
    call(&mut ws, "song_save", json!({"path": "light.hum"}));
    let text = call(&mut ws, "render", json!({}));
    let file = folder.join("renders/First Light.wav");
    assert!(text.starts_with(&format!("Wrote {} (36.00 s).\n\nSong \"First Light\"", file.display())), "{text}");
    assert_eq!(pool::read_file(&file).unwrap().frames(), 36 * 48_000);
    assert!(call(&mut ws, "render", json!({})).contains("First Light-2.wav"), "a name of its own is never written over");
    let part = json!({"file": "mixes/part", "from": 0, "to": 4, "format": "wav16"});
    call(&mut ws, "render", part.clone());
    assert!(folder.join("renders/mixes/part.wav").is_file());
    assert!(refused(&mut ws, "render", part.clone()).contains("is there already"));
    let mut again = part;
    again["overwrite"] = json!(true);
    call(&mut ws, "render", again);
    assert!(!ws.is_dirty(), "a file is no change of the song");
}

#[test]
fn stems_are_written_as_they_go_into_the_master() {
    let folder = Folder::new();
    let mut ws = listening(&folder, song_with(&["Drums", "Bass", "Pad"]));
    let text = call(&mut ws, "render", json!({"file": "all", "stems": "machines", "tail": 0}));
    assert!(text.contains("  Drums: all - Drums.wav, -"), "{text}");
    assert!(["all", "all - Drums", "all - Bass", "all - Pad"].iter().all(|name| folder.join(format!("renders/{name}.wav")).is_file()));
    let rendered = &stage(&mut ws).rendered;
    assert!(rendered.len() == 4 && rendered[1..].iter().all(|render| matches!(render.point, Point::Cable(_)) && render.to == 64.0));
}

#[test]
fn renders_stay_in_their_folders() {
    let folder = Folder::new();
    let mut ws = listening(&folder, song_with(&["Drums"]));
    let outside = Folder::new();
    std::os::unix::fs::symlink(&*outside, folder.join("way out")).unwrap();
    for file in ["../../x.wav".to_owned(), outside.join("x.wav").display().to_string(), folder.join("way out/x.wav").display().to_string()] {
        let why = refused(&mut ws, "render", json!({"what": "Drums A", "file": file}));
        assert!(why.contains("Renders are written to"), "{why}");
    }
    assert_eq!(fs::read_dir(&*outside).unwrap().count(), 0);
}

#[test]
fn a_render_never_replaces_the_sound_of_a_sample() {
    let folder = Folder::new();
    let mut ws = listening(&folder, song_with(&["Drums", "Bass"]));
    folder.wav("sounds/Break.wav", &drums("x.o.", 125.0));
    call(&mut ws, "sample_load", json!({"files": ["Break.wav"]}));
    call(&mut ws, "song_save", json!({"path": "dub/song.hum"}));
    let file = folder.join("dub/samples/Break.wav");
    let before = fs::read(&file).unwrap();
    std::os::unix::fs::symlink(&file, folder.join("dub/link.wav")).unwrap();
    for name in [file.to_str().unwrap(), "../samples/../samples/Break.wav", folder.join("dub/link.wav").to_str().unwrap()] {
        let why = refused(&mut ws, "render", json!({"what": "Drums", "file": name, "overwrite": true}));
        assert!(why.contains("\"Break\"") || why.contains("Renders are written to"), "{why}");
    }
    let id = ws.song().samples[0].id;
    let render = crate::Deed::Render { what: crate::RenderWhat::Song, point: Point::Master, to: crate::RenderTo::File(file.clone()), tail: 0.0 };
    let export = crate::Deed::ExportSound { sample: id, frames: Some(0..100), path: file.clone() };
    for deed in [render, export.clone()] {
        let why = crate::perform(&mut ws, deed, &mut |_| true).unwrap_err();
        assert!(why.contains("sample \"Break\""), "{why}");
    }
    // The sample was taken out of the song, and undo can bring it back.
    call(&mut ws, "sample_edit", json!({"sample": "Break", "op": "remove"}));
    assert!(refused(&mut ws, "render", json!({"file": file, "overwrite": true})).contains("\"Break\""));
    // A stem of that name is a file like any other.
    fs::create_dir_all(folder.join("dub/renders")).unwrap();
    let stem = folder.wav("dub/renders/all - Bass.wav", &sine(50.0, -6.0, 0.1));
    let bass = fs::read(&stem).unwrap();
    call(&mut ws, "sample_load", json!({"files": [stem], "raw": false}));
    ws.edit("Far", |song| Ok(std::sync::Arc::make_mut(&mut song.samples[0]).file = stem.to_str().unwrap().into())).unwrap();
    refused(&mut ws, "render", json!({"file": "all", "stems": "machines", "overwrite": true}));
    assert!(fs::read(&file).unwrap() == before && fs::read(&stem).unwrap() == bass);
    assert!(!folder.join("dub/renders/all.wav").exists(), "nothing was written before all was looked at");
    call(&mut ws, "render", json!({"file": "mix", "what": "Drums"}));
    call(&mut ws, "render", json!({"file": "mix", "what": "Drums", "overwrite": true}));
}

#[test]
fn a_chord_becomes_a_sample_that_knows_its_key() {
    let folder = Folder::new();
    let mut ws = listening(&folder, song_with(&["Drums", "Pad"]));
    let text = call(&mut ws, "render", json!({"what": "Pad", "notes": ["F-3"], "beats": 2, "to_sample": "Stab"}));
    assert!(text.starts_with("New sample \"Stab\"  1.06 s") && text.contains("plays as it is on F-3"), "{text}");
    let sample = ws.song().samples[0].clone();
    assert_eq!((sample.root, sample.channels), (41, 1), "both sides are the same");
    let again = json!({"what": "Drums A", "to_sample": "stab", "slice": 4});
    assert!(refused(&mut ws, "render", again.clone()).contains("already"));
    let mut again = again;
    again["overwrite"] = json!(true);
    let text = call(&mut ws, "render", again);
    assert!(text.contains("4 slices"), "{text}");
    assert_eq!((ws.song().samples.len(), &*ws.song().samples[0].name, ws.song().samples[0].slices.len()), (1, "Stab", 3));
    assert_eq!(ws.undo().as_deref(), Some("Render to sample"));
    assert_eq!(ws.song().samples[0], sample);
}

#[test]
fn a_loop_has_its_tail_laid_over_its_start() {
    let folder = Folder::new();
    let mut ws = listening(&folder, song_with(&["Drums"]));
    stage(&mut ws).player = Some(Box::new(|render| {
        let (all, long) = (frames_of(render), ((render.to - render.from) * 0.5 * RATE) as usize);
        let wave: Vec<f32> = (0..all).map(|i| if i < long { 0.25 } else { 0.125 }).collect();
        Sound::new(vec![wave.clone(), wave], RATE)
    }));
    call(&mut ws, "render", json!({"what": "Drums A", "loop": true, "tail": 1, "to_sample": "Loop"}));
    let sound = sound(&mut ws, "Loop");
    assert_eq!((sound.frames(), sound.channels[0][0], sound.channels[0][47_999], sound.channels[0][48_000]), (96_000, 0.375, 0.375, 0.25));
}

#[test]
fn silence_makes_no_sample() {
    let folder = Folder::new();
    let mut ws = listening(&folder, song_with(&["Drums"]));
    stage(&mut ws).player = Some(Box::new(|render| Sound::new(vec![vec![0.0; frames_of(render)]; 2], RATE)));
    assert!(refused(&mut ws, "render", json!({"what": "Drums A", "to_sample": "X"})).contains("made of silence"));
}

#[test]
fn what_a_parameter_adds_is_heard_against_the_same_song_without_it_and_nothing_changes() {
    let folder = Folder::new();
    let mut b = Builder::new("Dirt", 120.0);
    let bass = b.synth("Bass", &["Drive"]);
    let number = b.instrument(bass);
    let pattern = b.pattern("A", 64, &[TrackSpec::notes("a", number, 1).value(bass, 0)], "00: C-3 .. .. .. .. ..  80");
    b.play(pattern, 0.0);
    let mut ws = listening(&folder, b.song);
    // The drive is a hard edge: the higher, the lower it is.
    stage(&mut ws).player = Some(Box::new(|render| {
        let song = &render.song;
        let moved = song.patterns[0].tracks[0].columns.iter().any(|column| matches!(column, hum_song::Column::Param(c) if c.cells[0].value.is_some()));
        let drive = song.machines[1].params[0].value + if moved { 0.5 } else { 0.0 };
        let tone = sine(300.0, -6.0, frames_of(render) as f64 / RATE);
        let edge = 0.6 - 0.5 * drive as f32;
        Sound::new(tone.channels.iter().map(|side| side.iter().map(|v| v.clamp(-edge, edge)).collect()).collect(), RATE)
    }));
    let (before, revision) = (ws.song().clone(), ws.revision());
    let text = call(&mut ws, "measure", json!({"without": ["Bass.Drive"]}));
    assert_eq!((ws.revision(), &before), (revision, ws.song()));
    assert_eq!(stage(&mut ws).rendered.len(), 2);
    assert!(text.contains("\nwithout   Bass.Drive 0.00 (is moved by the song)\n  with it -"), "{text}");
    assert!(text.contains("| 250-1k -18 | 1-2k 0 | "), "{text}");
    assert!(text.contains("  dirty at 1-2k (0 dB)"), "{text}");
    for (without, why) in [(json!(["Bass.Cutof"]), "no parameter"), (json!([]), "names parameters"), (json!([3]), "not 3"), (json!(["Bass"]), "write Machine.Parameter")] {
        let answer = refused(&mut ws, "measure", json!({"without": without}));
        assert!(answer.contains(why), "{answer}");
    }
    let answer = refused(&mut ws, "measure", json!({"without": ["Master.Tempo"]}));
    assert!(answer.contains("has no 0 and no Off"), "{answer}");
}

#[test]
fn the_parts_of_a_mix_are_what_goes_into_the_machine_before_the_master() {
    let folder = Folder::new();
    let mut b = Builder::new("Buses", 120.0);
    let (drums, bass, pad) = (b.synth("Drums", &[]), b.synth("Bass", &[]), b.synth("Pad", &[]));
    let (desk, end) = (b.effect("Desk", &[]), b.effect("End", &[]));
    let tracks = [drums, bass, pad].map(|machine| b.instrument(machine)).map(|number| TrackSpec::notes("a", number, 1));
    for machine in [drums, bass, pad] {
        b.through(machine, desk);
    }
    b.through(desk, end);
    b.song.machine_mut(desk).unwrap().ports.audio_in.push("Key".into());
    b.song.connect_audio((drums, 0), (desk, 1)).unwrap();
    let pattern = b.pattern("A", 16, &tracks, "00: C-3 | C-3 | C-3");
    b.play(pattern, 0.0);
    let mut ws = listening(&folder, b.song);
    let text = call(&mut ws, "render", json!({"file": "mix.wav", "stems": "buses", "tail": 0}));
    let files = ["Drums", "Bass", "Pad"].map(|name| format!("  {name}: mix - {name}.wav, "));
    assert!(files.iter().all(|file| text.contains(file.as_str())), "{text}");
    assert_eq!(text.lines().filter(|line| line.contains("mix - ")).count(), 3, "the key is no part of it: {text}");
    let text = call(&mut ws, "render", json!({"file": "one.wav", "stems": "machines", "tail": 0}));
    assert!(text.contains("  End: one - End.wav, ") && text.lines().filter(|line| line.contains("one - ")).count() == 1, "{text}");
}

#[test]
fn a_room_that_is_far_under_the_song_is_told_to_be_hardly_heard() {
    let folder = Folder::new();
    let mut song = song_with(&["Drums", "Bass", "Pad"]);
    let (drums, port) = (song.machines[1].id, song.machines[1].ports.clone());
    let room = song.add_machine("Room", MachineKind::Tape, (0, 0)).unwrap();
    song.machine_mut(room).unwrap().ports = hum_song::Ports { audio_in: vec!["In".into()], ..port };
    song.connect_audio(drums, room).unwrap();
    let back = song.connect_audio(room, song.master_id()).unwrap();
    song.set_cable_gain(back, 0.04).unwrap();
    let mut ws = listening(&folder, song);
    let text = call(&mut ws, "measure", json!({"each": "machine"}));
    assert!(text.contains("- Room: it comes back 3") && text.contains("dB under the song and is hardly heard"), "{text}");
    assert!(!text.contains("Room: 28 dB below"), "{text}");
}

#[test]
fn a_pattern_by_its_name_is_heard_at_the_tempo_where_it_first_plays() {
    let folder = Folder::new();
    let mut ws = listening(&folder, song_with(&["Drums", "Bass", "Pad"]));
    call(&mut ws, "automation_write", json!({"target": "Master.Tempo", "points": "b1=120 hold b9=180 hold"}));
    // Drums begin with the song and Pad with bar 9.
    let text = call(&mut ws, "measure", json!({"what": "Pad A"}));
    assert!(text.contains("played at 180 beats a minute, as where it first plays in the song"), "{text}");
    let seconds = |ws: &mut Workspace| {
        let render = stage(ws).rendered.last().unwrap();
        (render.to - render.from) * 60.0 / render.song.tempo()
    };
    assert!((seconds(&mut ws) - 4.0 / 3.0).abs() < 1e-6);
    let text = call(&mut ws, "measure", json!({"what": "Drums A"}));
    assert!(!text.contains("beats a minute, as"), "{text}");
    assert_eq!(seconds(&mut ws), 2.0);
}
