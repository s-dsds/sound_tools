//! Sampler machines made of samples, and how they follow them.

use super::*;
use crate::deed::sampler;
use hum_song::{Machine, Note, Place};
use layers_engine::{LoopMode, State};

/// A break of a bar at 125, a slice on each beat.
fn sliced(ws: &mut Workspace, folder: &Folder, bpm: f64) -> SampleId {
    let mut sound = drums("x...o...x...o...", bpm);
    let beat = (60.0 / bpm * RATE).round() as usize;
    sound.marks.markers = (1..4).map(|k| Marker { frame: k * beat, name: String::new() }).collect();
    load(ws, &folder.wav("Break.wav", &sound))
}

fn sampler_of(ws: &Workspace) -> &Machine {
    ws.song().machines.iter().find(|machine| sampler::is_sampler(machine)).unwrap()
}

fn state(ws: &Workspace) -> State {
    sampler::read(sampler_of(ws)).unwrap()
}

#[test]
fn slices_lie_on_the_keys_of_a_new_sampler_that_is_heard_and_has_a_number() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let id = sliced(&mut ws, &folder, 125.0);
    let line = act(&mut ws, Deed::ToSampler(id)).unwrap();
    assert_eq!(line, "Instrument 01 \"Break\" plays the 4 slices of \"Break\" on the keys C-3 to D#3.");
    let (song, state) = (ws.song(), state(&ws));
    let layer = &state.instrument.layers[0];
    assert_eq!(layer.source.path().unwrap(), file_of(&ws, id));
    assert_eq!((layer.slices.on, layer.slices.base_key, &layer.slices.markers[..]), (true, 36, &[0, 23_040, 46_080, 69_120][..]));
    let machine = sampler_of(&ws);
    assert!(song.cables_out_of(machine.id).any(|cable| cable.to == song.master_id()));
    let instrument = song.instrument(1).unwrap();
    assert_eq!((instrument.machine, instrument.offset_param), (machine.id, Some(5)));
    let scope = machine.params.iter().find(|param| param.name == "New Note Scope").unwrap();
    assert_eq!(scope.value, 1.0, "a slice ends the one before it, and the song says so too");
    // The plugin starts with an instrument of its own, whose filter would stay if the state did not speak of it.
    let known = |param: &layers_engine::Param| state.params.contains_key(param.spec.key);
    assert!(layers_engine::PARAMS.iter().all(known), "all is said: {:?}", state.params);
    ws.undo();
    assert_eq!(ws.song().machines.len(), 1);
}

#[test]
fn a_pattern_plays_the_slices_at_the_songs_tempo() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let id = sliced(&mut ws, &folder, 170.0);
    let line = act(&mut ws, Deed::SlicesToPattern(id)).unwrap();
    assert!(line.starts_with("Pattern \"Break slices\" (16 rows) plays them in order. The sample counts as 4 beats, which is 170.0"), "{line}");
    let pattern = &ws.song().patterns[0];
    let keys = [0, 4, 8, 12].map(|row| pattern.note(Place { track: 0, column: 0, row }).map(|cell| (cell.note, cell.delay)).ok());
    assert_eq!(keys, [36, 37, 38, 39].map(|key| Some((Note::Key(key), 0))));
    ws.undo();
    assert!(ws.song().patterns.is_empty() && ws.song().machines.len() == 1, "one step");
}

#[test]
fn a_sampler_follows_its_sample_through_an_edit_and_back() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let id = sliced(&mut ws, &folder, 125.0);
    act(&mut ws, Deed::ToSampler(id)).unwrap();
    let before = state(&ws);
    let (sample, mut sound) = pool::open(&mut ws, id).unwrap();
    sound.marks.markers.pop();
    pool::store(&mut ws, &sound, &sample, Some(id), "Edit").unwrap();
    let layer = state(&ws).instrument.layers[0].clone();
    assert_eq!(layer.source.path().unwrap(), file_of(&ws, id));
    assert_eq!(layer.slices.markers, [0, 23_040, 46_080], "the slices are the new ones");
    ws.undo();
    assert_eq!(state(&ws), before);
}

#[test]
fn a_whole_sample_plays_at_its_root_with_its_loop() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let mut sound = sine(220.0, -6.0, 1.0);
    sound.marks = Marks { loops: vec![Loop { start: 1000, end: 20_000, kind: LoopKind::PingPong }], markers: Vec::new(), root: 57.25 };
    let id = load(&mut ws, &folder.wav("Tone.wav", &sound));
    let sample = ws.song().sample(id).unwrap().clone();
    let made = sampler::prepare(&mut ws, &sample).unwrap();
    let layer = &made.state.instrument.layers[0];
    assert_eq!((layer.root, layer.cents, layer.slices.on, &made.keys[..]), (57, -25.0, false, &[57][..]));
    assert_eq!((layer.main_loop.mode, layer.main_loop.start, layer.main_loop.end), (LoopMode::PingPong, 1000, Some(20_000)));
}

#[test]
fn a_sample_without_slices_becomes_an_instrument_over_all_keys_and_another_one_its_second_layer() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let low = load(&mut ws, &folder.wav("Low.wav", &sine(220.0, -6.0, 1.0)));
    let high = load(&mut ws, &folder.wav("High.wav", &sine(880.0, -6.0, 1.0)));
    let why = act(&mut ws, Deed::ToLayer(high, 1)).unwrap_err();
    assert_eq!(why, "There is no instrument 01: make one of the sample first.");
    let line = act(&mut ws, Deed::ToSampler(low)).unwrap();
    assert!(line.starts_with("Instrument 01 \"Low\" plays \"Low\" on all keys, as it was recorded on "), "{line}");
    assert_eq!(state(&ws).instrument.layers[0].keys, [0, 127]);
    let line = act(&mut ws, Deed::ToLayer(high, 1)).unwrap();
    assert!(line.starts_with("\"High\" is layer 2 of instrument 01 \"Low\"."), "{line}");
    let files: Vec<_> = state(&ws).instrument.layers.iter().map(|layer| layer.source.path().unwrap().to_owned()).collect();
    assert_eq!(files, [file_of(&ws, low), file_of(&ws, high)]);
    ws.undo();
    assert_eq!(state(&ws).instrument.layers.len(), 1, "one step");
    let master = ws.song().master_id();
    ws.edit("Other", |song| Ok(song.instruments[0].machine = master)).unwrap();
    let why = act(&mut ws, Deed::ToLayer(high, 1)).unwrap_err();
    assert!(why.contains("is no sampler"), "{why}");
}

#[test]
fn too_many_slices_for_the_keys_are_refused_and_many_begin_lower() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let id = load(&mut ws, &folder.wav("Tone.wav", &sine(220.0, -6.0, 1.0)));
    let mut cut = |count: u64| {
        ws.edit("Cut", |song| {
            song.sample_mut(id).unwrap().slices = (1..count).map(|k| k * 100).collect();
            Ok(())
        })
        .unwrap();
        let sample = ws.song().sample(id).unwrap().clone();
        sampler::prepare(&mut ws, &sample).map(|made| (made.keys[0], made.keys.len()))
    };
    assert_eq!(cut(100), Ok((20, 100)));
    assert!(cut(121).unwrap_err().contains("only 120 keys"));
}

#[test]
fn the_sampler_plays_from_the_song_folder_after_saving_and_after_moving() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let id = sliced(&mut ws, &folder, 125.0);
    act(&mut ws, Deed::ToSampler(id)).unwrap();
    fs::create_dir(folder.join("Song")).unwrap();
    act(&mut ws, Deed::SaveSong(Some(folder.join("Song")))).unwrap();
    let path = |ws: &Workspace| state(ws).instrument.layers[0].source.path().unwrap().to_owned();
    assert_eq!(path(&ws), folder.join("Song/samples/Break.wav"));

    fs::rename(folder.join("Song"), folder.join("Moved")).unwrap();
    let line = act(&mut ws, Deed::OpenSong(folder.join("Moved"))).unwrap();
    assert_eq!(line, "Opened \"song.hum\".", "nothing is missing");
    assert_eq!(path(&ws), folder.join("Moved/samples/Break.wav"));
    fs::remove_file(folder.join("Moved/samples/Break.wav")).unwrap();
    let line = act(&mut ws, Deed::OpenSong(folder.join("Moved"))).unwrap();
    assert!(line.contains("1 sound files missing"), "said once, not for the sample and for the sampler: {line}");
}

#[test]
fn a_value_that_was_set_on_a_sampler_survives_an_edit_of_its_sample_and_saving() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let id = sliced(&mut ws, &folder, 125.0);
    act(&mut ws, Deed::ToSampler(id)).unwrap();
    let gain = |ws: &Workspace| sampler_of(ws).params.iter().find(|param| param.name == "Gain").map(|param| (param.id, param.value)).unwrap();
    // The plugin was asked for its state, which names every parameter.
    let (machine, held) = (sampler_of(&ws).id, state(&ws).with("gain", 0.0));
    ws.edit("Capture", |song| sampler::write(song, machine, held)).unwrap();
    // As with a knob or machine_set: the song has the new value, the state of the plugin still the old one.
    let target = hum_song::ParamTarget { machine, param: gain(&ws).0 };
    ws.edit("Set", |song| Ok(song.set_param(target, -12.0)?)).unwrap();
    let (sample, mut sound) = pool::open(&mut ws, id).unwrap();
    sound.marks.markers.pop();
    pool::store(&mut ws, &sound, &sample, Some(id), "Edit").unwrap();
    assert_eq!(gain(&ws).1, -12.0, "after an edit");
    fs::create_dir(folder.join("Song")).unwrap();
    act(&mut ws, Deed::SaveSong(Some(folder.join("Song")))).unwrap();
    assert_eq!(gain(&ws).1, -12.0, "after saving");
    act(&mut ws, Deed::OpenSong(folder.join("Song"))).unwrap();
    assert_eq!((gain(&ws).1, state(&ws).params["gain"]), (-12.0, -12.0), "in the song that was saved, and in the state there");
}

#[test]
fn without_the_plugin_there_is_no_sampler_and_a_word_why() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    stage(&mut ws).fake.templates.clear();
    let id = sliced(&mut ws, &folder, 125.0);
    let why = act(&mut ws, Deed::ToSampler(id)).unwrap_err();
    assert!(why.contains("Layers could not be loaded"), "{why}");
}
