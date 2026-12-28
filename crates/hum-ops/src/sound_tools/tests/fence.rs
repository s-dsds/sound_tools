//! What an assistant can do behind the fence, and where the fence stands. What it tries in vain at the door of the
//! window is told in the tests of the program hum.

use super::*;
use crate::deed::sampler;
use crate::{perform, Deed};
use std::os::unix::fs::symlink;
use std::path::Path;

/// Hum's folder for songs is not there yet; the sample folder has one sound.
pub(super) fn guarded(folder: &Folder) -> Workspace {
    let mut ws = workspace(folder);
    folder.wav("sounds/Kick.wav", &sine(50.0, -6.0, 0.3));
    folder.wav("Diary.wav", &sine(500.0, -6.0, 0.3));
    ws.places.songs = Some(folder.join("data/songs"));
    stage(&mut ws).player = Some(Box::new(|_| sine(440.0, -12.0, 1.92)));
    ws
}

#[track_caller]
pub(super) fn asked(ws: &mut Workspace, tool: &str, arguments: Value) -> String {
    let answer = ws.behind_fence(|ws| Toolbox::new().call(ws, tool, &arguments));
    assert!(!answer.is_error, "{tool} refused: {}", answer.reply.text);
    answer.reply.text
}

#[track_caller]
pub(super) fn denied(ws: &mut Workspace, tool: &str, arguments: Value) -> String {
    ws.behind_fence(|ws| refused(ws, tool, arguments))
}

pub(super) fn person(ws: &mut Workspace, deed: Deed) {
    perform(ws, deed, &mut |_| true).unwrap();
}

#[test]
fn an_assistant_makes_a_song_from_nothing_in_the_folder_for_songs() {
    let folder = Folder::new();
    let mut ws = guarded(&folder);
    let songs = folder.join("data/songs");
    asked(&mut ws, "sample_load", json!({"files": ["Kick.wav"]}));
    asked(&mut ws, "song_build", json!({"text": "machine Bass type=\"Test Synth\"\npattern A rows=16\nline Bass step=4 C-3\nend\nlane Bass: A"}));
    assert!(!songs.exists(), "it is made when it is needed");
    asked(&mut ws, "render", json!({"file": "try", "what": "A"}));
    assert!(songs.join("renders/try.wav").is_file());
    asked(&mut ws, "measure", json!({"file": "try", "from": 0}));
    asked(&mut ws, "render", json!({"to_sample": "Stab", "what": "A"}));
    asked(&mut ws, "sample_edit", json!({"sample": "Stab", "op": "reverse"}));
    assert!(asked(&mut ws, "song_save", json!({"path": "first"})).contains("sounds copied next to it"));
    assert!(songs.join("first.hum").is_file() && songs.join("first-samples/Kick.wav").is_file());
    // Its own sounds and renders are its own, by every name.
    for name in ["Kick.wav", "first-samples/Kick.wav", "renders/try.wav", songs.join("first-samples/Kick.wav").to_str().unwrap()] {
        asked(&mut ws, "sample_load", json!({"files": [name]}));
    }
    asked(&mut ws, "render", json!({"file": "try", "what": "A", "overwrite": true}));
    // Back to where its sounds were in no song's folder yet, and saved from there.
    while ws.undo().is_some() {}
    while ws.redo_steps().len() > 5 {
        ws.redo();
    }
    asked(&mut ws, "sample_read", json!({"sample": "Kick"}));
    asked(&mut ws, "song_save", json!({}));
    asked(&mut ws, "song_save", json!({"path": "later/second"}));
    asked(&mut ws, "song_open", json!({"path": songs.join("first")}));
    asked(&mut ws, "song_open", json!({"path": "later/second.hum"}));
    asked(&mut ws, "sample_read", json!({"sample": "Kick"}));
}

#[test]
fn an_assistant_works_in_the_folder_of_the_song_that_the_person_opened_also_after_it_opened_another() {
    let folder = Folder::new();
    let mut ws = guarded(&folder);
    asked(&mut ws, "sample_load", json!({"files": ["Kick.wav"]}));
    denied(&mut ws, "song_save", json!({"path": folder.join("dub/one")}));
    person(&mut ws, Deed::SaveSong(Some(folder.join("dub/one.hum"))));
    asked(&mut ws, "song_save", json!({}));
    asked(&mut ws, "song_save", json!({"path": "two"}));
    asked(&mut ws, "song_save", json!({"path": folder.join("data/songs/three")}));
    for back in ["dub/one.hum", "dub/two.hum", "data/songs/three.hum"] {
        asked(&mut ws, "song_open", json!({"path": folder.join(back)}));
        asked(&mut ws, "sample_read", json!({"sample": "Kick"}));
    }
    assert!(denied(&mut ws, "song_save", json!({"path": folder.join("dub/one"), "overwrite": true})).contains("another song"));
    // A song that the person begins anew has no folder, so the one from before is closed again.
    person(&mut ws, Deed::NewSong);
    let why = denied(&mut ws, "song_open", json!({"path": folder.join("dub/one.hum")}));
    assert!(why.contains(folder.join("data/songs").to_str().unwrap()) && !why.contains("/dub,"), "{why}");
}

#[test]
fn a_song_does_not_take_over_folders_that_were_there() {
    let folder = Folder::new();
    let mut ws = guarded(&folder);
    // The person keeps a song in the midst of all their files.
    person(&mut ws, Deed::SaveSong(Some(folder.join("mine.hum"))));
    for private in ["samples", "old-samples", "film/renders"] {
        fs::create_dir_all(folder.join(private)).unwrap();
        folder.wav(&format!("{private}/Voice.wav"), &sine(300.0, -6.0, 0.1));
    }
    for name in ["song", "old", "film/new"] {
        let why = denied(&mut ws, "song_save", json!({"path": name}));
        assert!(why.contains("not this song's"), "{why}");
        assert!(!folder.join(name).with_extension("hum").exists());
    }
    denied(&mut ws, "sample_load", json!({"files": ["Diary.wav"]}));
    denied(&mut ws, "sample_load", json!({"files": ["samples/Voice.wav"]}));
    asked(&mut ws, "song_save", json!({"path": "new"}));
}

#[test]
fn folders_of_the_song_that_lead_out_of_it_are_closed() {
    let folder = Folder::new();
    let mut ws = guarded(&folder);
    fs::create_dir_all(folder.join("private")).unwrap();
    folder.wav("private/Voice.wav", &sine(300.0, -6.0, 0.1));
    person(&mut ws, Deed::SaveSong(Some(folder.join("dub/song.hum"))));
    for inside in ["dub/samples", "dub/renders"] {
        symlink(folder.join("private"), folder.join(inside)).unwrap();
        denied(&mut ws, "sample_load", json!({"files": [folder.join(inside).join("Voice.wav")]}));
    }
    denied(&mut ws, "sample_load", json!({"files": ["Kick.wav"]}));
    denied(&mut ws, "song_save", json!({}));
    for file in ["x", "Voice"] {
        denied(&mut ws, "render", json!({"what": "Master", "to": 4, "file": file, "overwrite": true}));
        denied(&mut ws, "measure", json!({"file": file}));
    }
    assert_eq!(fs::read_dir(folder.join("private")).unwrap().count(), 1);
}

/// A song with something to render, which the person saved at `dub/song.hum`.
pub(super) fn with_bass(folder: &Folder) -> Workspace {
    let mut ws = guarded(folder);
    let text = "song title=\"Tune\"\nmachine Bass type=\"Test Synth\"\npattern A rows=16\nline Bass step=4 C-3\nend\nlane Bass: A\ncable Bass -> Master";
    call(&mut ws, "song_build", json!({"text": text}));
    person(&mut ws, Deed::SaveSong(Some(folder.join("dub/song.hum"))));
    ws
}

pub(super) fn names_in(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

#[test]
fn a_render_that_was_given_no_name_is_not_written_through_a_folder_that_leads_out() {
    let folder = Folder::new();
    let mut ws = with_bass(&folder);
    let private = folder.join("private");
    fs::create_dir_all(&private).unwrap();
    symlink(&private, folder.join("dub/renders")).unwrap();
    // An assistant can also open such a song by itself, from a folder inside.
    fs::create_dir_all(folder.join("dub/more")).unwrap();
    fs::copy(folder.join("dub/song.hum"), folder.join("dub/more/song.hum")).unwrap();
    symlink(&private, folder.join("dub/more/renders")).unwrap();
    for song in ["dub", "dub/more"] {
        asked(&mut ws, "song_open", json!({"path": folder.join(song), "discard": true}));
        let calls = [json!({}), json!({"stems": "machines"}), json!({"stems": "machines", "overwrite": true}), json!({"file": "Tune", "overwrite": true})];
        let told = calls.clone().map(|arguments| denied(&mut ws, "render", arguments));
        assert!(told.iter().all(|why| why.contains("is a link to another place")), "{told:?}");
        assert!(names_in(&private).is_empty());
        // What is there already is not told, neither by the words nor by a number in a name.
        for name in ["Tune.wav", "Tune - Bass.wav"] {
            fs::write(private.join(name), "the person's").unwrap();
        }
        assert_eq!(calls.map(|arguments| denied(&mut ws, "render", arguments)), told);
        assert!(["Tune.wav", "Tune - Bass.wav"].iter().all(|name| fs::read(private.join(name)).unwrap() == b"the person's"));
        assert_eq!(names_in(&private).len(), 2);
        ["Tune.wav", "Tune - Bass.wav"].iter().for_each(|name| fs::remove_file(private.join(name)).unwrap());
    }
    // The person is not fenced.
    call(&mut ws, "render", json!({"stems": "machines"}));
    assert_eq!(names_in(&private), ["Tune - Bass.wav", "Tune.wav"]);
}

#[test]
fn a_stem_is_not_written_through_a_link_among_the_renders() {
    let folder = Folder::new();
    let mut ws = with_bass(&folder);
    fs::create_dir_all(folder.join("dub/renders")).unwrap();
    fs::write(folder.join("mine.wav"), "the person's").unwrap();
    for to in ["mine.wav", "gone.wav"] {
        let link = folder.join("dub/renders/mix - Bass.wav");
        symlink(folder.join(to), &link).unwrap();
        for overwrite in [false, true] {
            let why = denied(&mut ws, "render", json!({"file": "mix", "stems": "machines", "overwrite": overwrite}));
            assert!(why.contains("nowhere else"), "{why}");
        }
        assert_eq!(names_in(&folder.join("dub/renders")), ["mix - Bass.wav"], "nothing is begun that cannot be ended");
        fs::remove_file(link).unwrap();
    }
    assert!(fs::read(folder.join("mine.wav")).unwrap() == b"the person's" && !folder.join("gone.wav").exists());
    asked(&mut ws, "render", json!({"stems": "machines"}));
    asked(&mut ws, "render", json!({"file": "mix", "stems": "machines"}));
    let all = ["Tune - Bass.wav", "Tune.wav", "mix - Bass.wav", "mix.wav"];
    assert_eq!(names_in(&folder.join("dub/renders")), all);
}

/// Everything beside the song would be the song's own by such a link: other songs' sounds, and texts to be read raw.
#[test]
fn a_folder_of_the_song_that_is_a_link_to_another_place_beside_it_is_closed_too() {
    for (to, there) in [(".", "dub"), ("other-samples", "dub/other-samples")] {
        let folder = Folder::new();
        let mut ws = with_bass(&folder);
        fs::create_dir_all(folder.join("dub/other-samples")).unwrap();
        folder.wav("dub/other-samples/Voice.wav", &sine(300.0, -6.0, 0.1));
        folder.wav("dub/Voice.wav", &sine(300.0, -6.0, 0.1));
        for inside in ["samples", "renders"] {
            symlink(to, folder.join("dub").join(inside)).unwrap();
            for name in [folder.join("dub").join(inside).join("Voice.wav"), Path::new(inside).join("Voice.wav")] {
                denied(&mut ws, "sample_load", json!({"files": [name], "raw": true}));
            }
        }
        let before = names_in(&folder.join(there));
        for (tool, arguments) in [
            ("render", json!({})),
            ("render", json!({"file": "Voice", "overwrite": true})),
            ("render", json!({"to_sample": "Stab"})),
            ("measure", json!({"file": "Voice"})),
            ("sample_load", json!({"files": ["Kick.wav"]})),
            ("song_save", json!({})),
        ] {
            denied(&mut ws, tool, arguments);
        }
        assert_eq!(names_in(&folder.join(there)), before);
        // Under another name the song has folders of its own for its sounds; those for renders are shared.
        asked(&mut ws, "song_save", json!({"path": "two"}));
        asked(&mut ws, "sample_load", json!({"files": ["Kick.wav"]}));
        assert!(folder.join("dub/two-samples/Kick.wav").is_file());
        // An edit is refused as well once its folder is replaced by a link.
        fs::rename(folder.join("dub/two-samples"), folder.join("dub/was")).unwrap();
        symlink("was", folder.join("dub/two-samples")).unwrap();
        denied(&mut ws, "sample_edit", json!({"sample": "Kick", "op": "reverse"}));
        assert_eq!(names_in(&folder.join("dub/was")), ["Kick.wav"]);
    }
}

#[test]
fn renders_do_not_go_among_the_sounds_of_the_song_by_a_link() {
    let folder = Folder::new();
    let mut ws = with_bass(&folder);
    asked(&mut ws, "sample_load", json!({"files": ["Kick.wav"]}));
    symlink("samples", folder.join("dub/renders")).unwrap();
    for arguments in [json!({}), json!({"file": "x"}), json!({"stems": "machines"})] {
        denied(&mut ws, "render", arguments);
    }
    assert_eq!(names_in(&folder.join("dub/samples")), ["Kick.wav"]);
    asked(&mut ws, "render", json!({"to_sample": "Stab"}));
}

#[test]
fn a_song_in_a_folder_that_is_itself_reached_through_a_link_has_its_folders() {
    let folder = Folder::new();
    let mut ws = with_bass(&folder);
    symlink(folder.join("dub"), folder.join("disk")).unwrap();
    person(&mut ws, Deed::OpenSong(folder.join("disk/song.hum")));
    asked(&mut ws, "sample_load", json!({"files": ["Kick.wav"]}));
    asked(&mut ws, "render", json!({}));
    asked(&mut ws, "song_save", json!({}));
    assert!(folder.join("dub/samples/Kick.wav").is_file() && folder.join("dub/renders/Tune.wav").is_file());
}

/// A sample and a sampler play a file far from the song, for the person said so, as a script or a plugin's window can.
/// The file of the song says it too.
pub(super) fn far_away(folder: &Folder) -> Workspace {
    let mut ws = guarded(folder);
    call(&mut ws, "sample_load", json!({"files": ["Kick.wav"]}));
    call(&mut ws, "instrument_set", json!({"machine": "Kit", "kit": ["Kick"]}));
    person(&mut ws, Deed::SaveSong(Some(folder.join("dub/song.hum"))));
    let file = folder.join("Diary.wav").to_str().unwrap().to_owned();
    ws.edit("Far", |song| {
        let old = song.samples[0].clone();
        let new = hum_song::Sample { file, ..(*old).clone() };
        std::sync::Arc::make_mut(&mut song.samples[0]).file = new.file.clone();
        Ok(assert_eq!(sampler::follow(song, Path::new(""), &old, &new), 1))
    })
    .unwrap();
    hum_song::save(ws.song(), &folder.join("dub/song.hum")).unwrap();
    fs::remove_dir_all(folder.join("dub/samples")).unwrap();
    ws
}

#[test]
fn a_file_far_from_the_song_that_names_it_is_neither_read_nor_copied_for_an_assistant() {
    let folder = Folder::new();
    let mut ws = far_away(&folder);
    call(&mut ws, "sample_read", json!({"sample": "Kick"}));
    for (tool, arguments) in [
        ("sample_read", json!({"sample": "Kick"})),
        ("sample_edit", json!({"sample": "Kick", "op": "reverse"})),
        ("instrument_set", json!({"machine": "New", "kit": ["Kick"]})),
    ] {
        let why = denied(&mut ws, tool, arguments);
        assert!(why.contains("Kick") && why.contains("outside"), "{why}");
    }
    let told = asked(&mut ws, "song_save", json!({"path": "two"}));
    assert!(told.contains("were not copied") && told.contains("Kick"), "{told}");
    assert!(!folder.join("dub/two-samples").exists());
    let song = hum_song::load(&folder.join("dub/two.hum")).unwrap().song;
    assert_eq!(song.samples[0].file, folder.join("Diary.wav").to_str().unwrap(), "the song says what it said");
    // For the person, who named it, it is brought along.
    person(&mut ws, Deed::SaveSong(None));
    assert!(folder.join("dub/two-samples/Diary.wav").is_file());
}

#[test]
fn a_song_that_an_assistant_closes_is_put_aside_whole_but_a_file_far_from_it_is_named_and_not_copied() {
    let folder = Folder::new();
    let mut ws = far_away(&folder);
    ws.edit("Title", |song| Ok(song.title = "Mine".into())).unwrap();
    let told = asked(&mut ws, "song_open", json!({"discard": true}));
    let kept = ws.rescued.take().unwrap();
    assert!(told.contains(kept.to_str().unwrap()), "{told}");
    let song = hum_song::load(&kept).unwrap().song;
    assert_eq!((song.title.as_str(), song.samples[0].file.as_str()), ("Mine", folder.join("Diary.wav").to_str().unwrap()));
    assert!(!kept.with_file_name("samples").join("Diary.wav").exists());
    // The place is Hum's and the user's: an assistant does not open songs there.
    denied(&mut ws, "song_open", json!({"path": kept}));
    person(&mut ws, Deed::OpenSong(kept));
    assert_eq!(ws.song().title, "Mine");
}

#[test]
fn an_assistant_opens_no_song_that_would_have_other_files_read() {
    let folder = Folder::new();
    let mut ws = far_away(&folder);
    let mut song = (**ws.song()).clone();
    let why = denied(&mut ws, "song_open", json!({"path": "song.hum", "discard": true}));
    assert!(why.contains("Diary.wav") && why.contains("Only the user can open it"), "{why}");
    // By the sampler alone as well, and also if the file is gone.
    song.samples.clear();
    hum_song::save(&song, &folder.join("dub/song.hum")).unwrap();
    let open = json!({"path": "song.hum", "discard": true});
    denied(&mut ws, "song_open", open.clone());
    fs::remove_file(folder.join("Diary.wav")).unwrap();
    denied(&mut ws, "song_open", open.clone());
    call(&mut ws, "song_open", open);
}

#[test]
fn the_text_of_a_song_can_be_sent_back_whatever_files_it_names() {
    let folder = Folder::new();
    let mut ws = far_away(&folder);
    let gone = "/nowhere/gone.wav".to_owned();
    ws.edit("Gone", |song| Ok(_ = song.add_sample("Gone", &gone, 100, 48_000, 1)?)).unwrap();
    let text = asked(&mut ws, "song_read", json!({"part": "samples"}));
    let lines: Vec<&str> = text.lines().filter(|line| line.starts_with("sample ")).collect();
    assert!(lines.len() == 2 && lines[1].contains(&gone), "{text}");
    let before = ws.song().samples.clone();
    asked(&mut ws, "song_build", json!({"text": lines.join("\n"), "mode": "add"}));
    assert_eq!(ws.song().samples, before);
    asked(&mut ws, "song_build", json!({"text": lines.join("\n"), "mode": "new"}));
    assert_eq!(ws.song().samples[1].file, gone);
    // Only the very name counts, and only that of a sample.
    for file in ["/nowhere/../nowhere/gone.wav", "gone.wav", "/nowhere/gone"] {
        denied(&mut ws, "song_build", json!({"text": format!("sample X file=\"{file}\" frames=5"), "mode": "add"}));
    }
    asked(&mut ws, "song_build", json!({"text": "sample New file=Kick.wav\nsample Same file=../sounds/../sounds/Kick.wav"}));
    let kick = folder.join("sounds/Kick.wav").canonicalize().unwrap();
    assert!(ws.song().samples[2..].iter().all(|sample| Path::new(&sample.file) == kick && sample.frames == 14_400), "{:?}", ws.song().samples);
}

#[test]
fn the_fence_stands_for_one_call_and_not_for_the_person() {
    let folder = Folder::new();
    let mut ws = guarded(&folder);
    let away = json!({"path": folder.join("away/x")});
    denied(&mut ws, "song_save", away.clone());
    call(&mut ws, "song_save", away);
    let text = format!("sample K file=\"{}\" frames=100", folder.join("Diary.wav").display());
    denied(&mut ws, "song_build", json!({"text": text}));
    call(&mut ws, "song_build", json!({"text": text}));
    let places = ws.places.clone();
    ws.behind_fence(|ws| {
        ws.behind_fence(|_| ());
        assert_ne!(ws.places, places, "a fence within a fence does not take it down");
    });
    assert_eq!(ws.places, places);
}
