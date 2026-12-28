//! What a song file says about sounds that lie neither with it nor in a folder that the person uses.

use super::*;
use crate::deed::sampler;
use crate::{perform, Deed};
use hum_song::{Blob, PluginRef, Ports, Sample, Song};
use layers_engine::{Instrument, Layer, State};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

fn person(ws: &mut Workspace, deed: Deed) -> String {
    perform(ws, deed, &mut |_| true).unwrap()
}

fn open(ws: &mut Workspace, song: PathBuf) -> String {
    person(ws, Deed::OpenSong(song))
}

fn assistant(ws: &mut Workspace, song: &str) -> Result<String, String> {
    let answer = ws.behind_fence(|ws| Toolbox::new().call(ws, "song_open", &json!({"path": song, "discard": true})));
    if answer.is_error { Err(answer.reply.text) } else { Ok(answer.reply.text) }
}

fn plugin(song: &mut Song, name: &str, id: &str, state: &[u8]) {
    let plugin = PluginRef { format: "clap".into(), id: id.into(), name: name.into(), path: String::new() };
    let machine = song.add_plugin(name, plugin, Ports::default(), Vec::new(), (0, 0)).unwrap();
    song.machine_mut(machine).unwrap().state = Some(Blob::from_bytes(state.to_vec()));
}

/// As a stranger could have made it: a sample for each of the files, and a sampler that plays them.
fn stranger(song: &Path, files: &[&Path]) {
    let mut made = Song::new();
    for file in files {
        made.add_sample(&file.file_stem().unwrap().to_string_lossy(), file.to_str().unwrap(), 14_400, 48_000, 2).unwrap();
    }
    let layers = files.iter().map(|file| Layer::file(file)).collect();
    let state = State::new(Instrument { layers, ..Instrument::default() });
    plugin(&mut made, "Kit", sampler::PLUGIN, &state.to_json());
    fs::create_dir_all(song.parent().unwrap()).unwrap();
    hum_song::save(&made, song).unwrap();
}

/// The files that samplers play, and those of the samples.
fn named(song: &Song) -> (Vec<PathBuf>, Vec<PathBuf>) {
    (sampler::files(song), song.samples.iter().map(|sample| PathBuf::from(&sample.file)).collect())
}

fn tone(folder: &Folder, name: &str) -> PathBuf {
    fs::create_dir_all(folder.join(name).parent().unwrap()).unwrap();
    folder.wav(name, &sine(500.0, -6.0, 0.3))
}

#[test]
fn a_song_is_not_followed_to_sounds_elsewhere_and_says_which_it_named() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let (diary, key, song) = (tone(&folder, "Diary.wav"), folder.join("key"), folder.join("pack/song.hum"));
    fs::write(&key, "a secret, word for word").unwrap();
    stranger(&song, &[&diary, &key]);
    let told = open(&mut ws, song.clone());
    assert!(told.contains("2 sound files were not read") && told.contains(diary.to_str().unwrap()) && told.contains(key.to_str().unwrap()), "{told}");
    let (played, samples) = named(ws.song());
    assert_eq!((played.len(), samples.len()), (2, 2), "the song keeps its machines and samples");
    assert!(played.iter().chain(&samples).all(|file| fs::read(file).is_err()), "{played:?} {samples:?}");
    let why = refused(&mut ws, "sample_read", json!({"sample": "Diary"}));
    assert!(why.contains("elsewhere") && why.contains(diary.to_str().unwrap()), "{why}");
    let told = call(&mut ws, "song_open", json!({"path": song}));
    assert_eq!(told.matches("was not read").count(), 2, "{told}");
    assert!(!told.contains("is missing"), "it is not simply gone: {told}");
}

#[test]
fn saving_does_not_copy_what_was_not_read_and_the_file_says_what_it_said() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let (diary, song) = (tone(&folder, "Diary.wav"), folder.join("pack/song.hum"));
    stranger(&song, &[&diary]);
    open(&mut ws, song.clone());
    ws.edit("Title", |song| Ok(song.title = "Mine".into())).unwrap();
    for place in [None, Some(folder.join("mine/two.hum"))] {
        let told = person(&mut ws, Deed::SaveSong(place));
        assert!(told.contains("this sound lies elsewhere and was not copied: Diary") && !told.contains("missing"), "{told}");
        let saved = ws.path.clone().unwrap();
        assert!(!crate::pool::sounds_folder(&saved).exists());
        assert_eq!(named(&hum_song::load(&saved).unwrap().song), (vec![diary.clone()], vec![diary.clone()]));
        assert!(!ws.is_dirty());
    }
    // Once the person uses that folder, the song is whole again.
    ws.places.samples.push(folder.to_path_buf());
    assert!(!open(&mut ws, song).contains("not read"));
    assert_eq!(named(ws.song()), (vec![diary.clone()], vec![diary]));
}

#[test]
fn a_sound_that_was_not_read_is_loaded_by_hand_like_one_that_is_gone() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let (diary, song) = (tone(&folder, "Diary.wav"), folder.join("pack/song.hum"));
    stranger(&song, &[&diary]);
    open(&mut ws, song.clone());
    let id = ws.song().samples[0].id;
    person(&mut ws, Deed::ImportSound { path: diary, raw: None, replace: Some(id), place: None });
    let here = folder.join("pack/samples/Diary.wav");
    assert_eq!(named(ws.song()), (vec![here.clone()], vec![here.clone()]), "the sampler follows");
    person(&mut ws, Deed::SaveSong(None));
    assert_eq!(open(&mut ws, song), "Opened \"song.hum\".");
    assert_eq!(named(ws.song()), (vec![here.clone()], vec![here]));
}

#[test]
fn a_song_is_followed_to_its_own_folders_and_to_those_that_are_used_but_to_nothing_hidden_there() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let song = folder.join("pack/song.hum");
    let fine = ["pack/samples/a.wav", "pack/renders/b.wav", "sounds/c.wav", "sounds/deep/d.wav"].map(|name| tone(&folder, name));
    stranger(&song, &fine.each_ref().map(|file| &**file));
    assert_eq!(open(&mut ws, song.clone()), "Opened \"song.hum\".");
    assert_eq!(named(ws.song()), (fine.to_vec(), fine.to_vec()));
    let mut not = ["pack/beside.wav", "pack/other-samples/e.wav", "sounds/.private/f.wav", "sounds/.g.wav"].map(|name| tone(&folder, name)).to_vec();
    not.push(folder.join("sounds/../Diary.wav"));
    tone(&folder, "Diary.wav");
    for file in not {
        stranger(&song, &[&file]);
        assert!(open(&mut ws, song.clone()).contains("1 sound file was not read, for it lies neither"), "{file:?}");
    }
}

#[test]
fn links_in_a_song_that_lead_elsewhere_are_not_followed() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    tone(&folder, "private/Voice.wav");
    fs::create_dir_all(folder.join("one/samples")).unwrap();
    fs::create_dir_all(folder.join("two")).unwrap();
    symlink(folder.join("private/Voice.wav"), folder.join("one/samples/Voice.wav")).unwrap();
    symlink(folder.join("private"), folder.join("two/samples")).unwrap();
    symlink(folder.join("private"), folder.join("two/renders")).unwrap();
    for file in ["one/samples/Voice.wav", "two/samples/Voice.wav", "two/renders/Voice.wav"] {
        let song = folder.join(&file[..3]).join("song.hum");
        stranger(&song, &[&folder.join(file)]);
        assert!(open(&mut ws, song).contains("not read"), "{file}");
        let (played, samples) = named(ws.song());
        assert!(played.iter().chain(&samples).all(|file| fs::read(file).is_err()), "{file}");
    }
}

#[test]
fn a_save_through_a_linked_sounds_folder_says_that_the_next_opening_does_not_follow_it() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let kick = tone(&folder, "sounds/Kick.wav");
    for name in ["real", "linked", "used"] {
        fs::create_dir_all(folder.join(name)).unwrap();
    }
    for (name, place) in [("linked", "disk"), ("used", "sounds/disk")] {
        fs::create_dir_all(folder.join(place)).unwrap();
        symlink(folder.join(place), folder.join(name).join("samples")).unwrap();
    }
    let told = format!(
        ". The sounds folder \"{}\" is a link to \"{}\", and when the song is opened again Hum does not follow it there, so its sounds will be \
         silent: make it a real folder, or load a sound from the place it leads to on the files screen once, so that it is a folder you use.",
        folder.join("linked/samples").display(), folder.join("disk").canonicalize().unwrap().display()
    );
    for (name, is_told) in [("real", false), ("linked", true), ("used", false)] {
        person(&mut ws, Deed::NewSong);
        person(&mut ws, Deed::ImportSound { path: kick.clone(), raw: None, replace: None, place: None });
        let song = folder.join(name).join("song.hum");
        let line = person(&mut ws, Deed::SaveSong(Some(song.clone())));
        assert_eq!((line.ends_with(&told), line.contains("a link to")), (is_told, is_told), "{line}");
        // From now on new sounds go there at once, and the save has nothing to copy.
        person(&mut ws, Deed::ImportSound { path: tone(&folder, "Two.wav"), raw: None, replace: None, place: None });
        let line = person(&mut ws, Deed::SaveSong(None));
        assert_eq!((line.ends_with(&told), line.contains("copied")), (is_told, false), "{line}");
        assert_eq!(open(&mut ws, song).contains("2 sound files were not read"), is_told, "what was said is what happens");
        assert!(!person(&mut ws, Deed::SaveSong(None)).contains("a link to"), "no sound of the song is there any more");
    }
}

#[test]
fn a_song_whose_folder_was_copied_plays_the_sounds_of_the_copy() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    call(&mut ws, "sample_load", json!({"files": [tone(&folder, "sounds/Kick.wav")]}));
    call(&mut ws, "instrument_set", json!({"machine": "Kit", "kit": ["Kick"]}));
    person(&mut ws, Deed::SaveSong(Some(folder.join("one/song.hum"))));
    fs::create_dir_all(folder.join("two/samples")).unwrap();
    for file in ["song.hum", "samples/Kick.wav"] {
        fs::copy(folder.join("one").join(file), folder.join("two").join(file)).unwrap();
    }
    assert_eq!(open(&mut ws, folder.join("two/song.hum")), "Opened \"song.hum\".");
    let here = folder.join("two/samples/Kick.wav");
    assert_eq!(named(ws.song()), (vec![here.clone()], vec![here]));
}

#[test]
fn whatever_hum_saved_opens_as_it_was() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    // A plugin's own window may have chosen a file that lies beside the song.
    let beside = tone(&folder, "dub/beside.wav");
    person(&mut ws, Deed::SaveSong(Some(folder.join("dub/song.hum"))));
    call(&mut ws, "song_build", json!({"text": format!("sample B file=\"{}\"", beside.display())}));
    person(&mut ws, Deed::SaveSong(None));
    assert_eq!(open(&mut ws, folder.join("dub/song.hum")), "Opened \"song.hum\".");
    assert_eq!(named(ws.song()).1, [folder.join("dub/samples/beside.wav")]);
    // When nothing else is left, a song is kept where the sounds of its session are, and nothing is copied.
    person(&mut ws, Deed::NewSong);
    person(&mut ws, Deed::ImportSound { path: beside, raw: None, replace: None, place: None });
    let sounds = named(ws.song()).1;
    assert!(!person(&mut ws, Deed::SaveSong(Some(folder.join("cache/song.hum")))).contains("copied"));
    assert_eq!(open(&mut ws, folder.join("cache/song.hum")), "Opened \"song.hum\".");
    assert_eq!(named(ws.song()).1, sounds);
}

fn pads(sample: &str) -> String {
    format!(r#"{{"format":"dsds.pads","version":1,"params":{{}},"doc":{{"pads":[{{"index":0}},{{"index":3,"layers":[{{"slot":0}},{{"slot":1,"sample":{sample}}}]}}]}}}}"#)
}

fn scratch(doc: &str) -> String {
    format!(r#"{{"format":"dsds.scratch","version":1,"params":{{}},"doc":{doc}}}"#)
}

/// A song beside the one that the person opened, with a machine that has this state.
fn beside(folder: &Folder, id: &str, state: &str) -> Workspace {
    let mut ws = workspace(folder);
    person(&mut ws, Deed::SaveSong(Some(folder.join("pack/mine.hum"))));
    let mut song = Song::new();
    plugin(&mut song, "Kit", id, state.as_bytes());
    hum_song::save(&song, &folder.join("pack/song.hum")).unwrap();
    ws
}

const PADS: &str = "com.dsds.pads";
const SCRATCH: &str = "com.dsds.scratch";

#[test]
fn an_assistant_opens_no_song_whose_pads_or_scratch_would_read_a_file_elsewhere() {
    let folder = Folder::new();
    let (diary, kick) = (tone(&folder, "Diary.wav"), tone(&folder, "sounds/Kick.wav"));
    let path = |file: &Path| json!(file).to_string();
    let of = |file: &str| [(PADS, pads(&format!(r#"{{"path":{file}}}"#))), (SCRATCH, scratch(&format!(r#"{{"sample_path":{file}}}"#)))];
    for file in [path(&diary), path(&folder.join("gone.wav")), path(Path::new("../Diary.wav")), path(Path::new("Cargo.toml"))] {
        for (id, state) in of(&file) {
            let mut ws = beside(&folder, id, &state);
            let why = assistant(&mut ws, "song.hum").unwrap_err();
            assert!(why.contains("Only the user can open it"), "{id} {file}: {why}");
            assert_eq!(ws.path, Some(folder.join("pack/mine.hum")));
            // For the person nothing changes: kits come from anywhere.
            assert_eq!(open(&mut ws, folder.join("pack/song.hum")), "Opened \"song.hum\", 1 plugin missing.");
            assert_eq!(ws.song().machines[1].state.as_ref().unwrap().as_bytes(), state.as_bytes());
        }
    }
    for (id, state) in of(&path(&kick)) {
        assistant(&mut beside(&folder, id, &state), "song.hum").unwrap();
    }
    for (id, state) in [(PADS, pads("null")), (PADS, pads("{}")), (SCRATCH, scratch("{}")), (SCRATCH, scratch(r#"{"sample_path":null}"#))] {
        assistant(&mut beside(&folder, id, &state), "song.hum").unwrap();
    }
}

#[test]
fn an_assistant_opens_no_song_whose_pads_scratch_or_layers_cannot_be_looked_into() {
    let folder = Folder::new();
    let diary = json!(tone(&folder, "Diary.wav")).to_string();
    // The plugins read a list in the place of an object as well, by the order of what is in it.
    let odd = [
        (PADS, "no JSON".to_owned()),
        (PADS, format!(r#"["dsds.pads",1,{{}},{{"pads":[{{"index":0,"layers":[{{"sample":{{"path":{diary}}}}}]}}]}}]"#)),
        (PADS, pads(&format!("[{diary},0]"))),
        (PADS, pads("{}").replace(r#""version":1"#, r#""version":2"#)),
        (PADS, r#"{"format":"dsds.pads","version":1,"doc":{"pads":[[3,"",0,{},[]]]}}"#.to_owned()),
        (SCRATCH, scratch(&format!("[{diary}]"))),
        (SCRATCH, scratch(r#"{"sample_path":[47,104]}"#)),
        (SCRATCH, "{}".to_owned()),
        (sampler::PLUGIN, "no JSON".to_owned()),
    ];
    for (id, state) in odd {
        let why = assistant(&mut beside(&folder, id, &state), "song.hum").unwrap_err();
        assert!(why.contains("Kit") && why.contains("cannot be looked into"), "{state}: {why}");
    }
}

#[test]
fn a_text_that_names_a_sound_with_its_path_is_the_persons_own_word() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let diary = tone(&folder, "Diary.wav");
    call(&mut ws, "song_build", json!({"text": format!("sample D file=\"{}\"", diary.display())}));
    call(&mut ws, "sample_read", json!({"sample": "D"}));
    let told = person(&mut ws, Deed::SaveSong(Some(folder.join("dub/song.hum"))));
    assert!(told.contains("1 sound copied"), "{told}");
    // The text of a song whose sounds were not read does not bring them in when it is sent back.
    stranger(&folder.join("pack/song.hum"), &[&diary]);
    open(&mut ws, folder.join("pack/song.hum"));
    let text = call(&mut ws, "song_read", json!({"part": "samples"}));
    let line = text.lines().find(|line| line.starts_with("sample ")).unwrap().to_owned();
    call(&mut ws, "song_build", json!({"text": line, "mode": "add"}));
    let files: Vec<&Sample> = ws.song().samples.iter().map(|sample| &**sample).collect();
    assert!(files.iter().all(|sample| fs::read(&sample.file).is_err()), "{files:?}");
}
