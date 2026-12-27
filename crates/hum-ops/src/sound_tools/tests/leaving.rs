//! What becomes of the song that is open when a tool opens another one.

use super::*;
use std::path::PathBuf;

/// The song files that were put aside.
fn kept(folder: &Folder) -> Vec<PathBuf> {
    let Ok(all) = fs::read_dir(folder.join("rescued")) else { return Vec::new() };
    let mut all: Vec<PathBuf> = all.map(|one| one.unwrap().path().join(hum_song::FILE_NAME)).collect();
    all.sort();
    all
}

fn title(ws: &mut Workspace, title: &str) {
    ws.edit("Title", |song| Ok(song.title = title.into())).unwrap();
}

fn discard() -> Value {
    json!({"discard": true})
}

#[test]
fn what_the_user_did_not_save_is_put_aside_before_another_song_is_opened() {
    let folder = Folder::new();
    let mut ws = with_break(&folder);
    title(&mut ws, "An hour of work");
    let why = refused(&mut ws, "song_open", json!({}));
    assert!(why.contains("discard") && why.contains("the user's own"), "{why}");
    let text = call(&mut ws, "song_open", discard());
    let files = kept(&folder);
    assert_eq!(files.len(), 1);
    assert!(text.starts_with("An empty song is open") && text.contains(files[0].to_str().unwrap()), "{text}");
    assert_eq!((ws.song().title.as_str(), &ws.path, ws.is_dirty()), ("", &None, false));
    assert_eq!(ws.rescued.take().as_ref(), Some(&files[0]), "for the program, which tells the user of it");
    // It is whole, with its sounds.
    let text = call(&mut ws, "song_open", json!({"path": files[0]}));
    assert!(text.starts_with("Opened \"An hour of work\".") && text.contains("1 samples"), "{text}");
    assert!(text.contains("kept when an assistant opened another song; it was never saved before"), "{text}");
    assert!(ws.song().samples[0].file.contains("rescued"), "{}", ws.song().samples[0].file);
    // Twice in a second is two places.
    for name in ["One", "Two"] {
        title(&mut ws, name);
        call(&mut ws, "song_open", discard());
    }
    assert_eq!(kept(&folder).len(), 3);
}

#[test]
fn a_song_that_is_put_aside_keeps_its_file_as_it_was_and_if_the_other_cannot_be_opened_stays_open() {
    let folder = Folder::new();
    let mut ws = with_break(&folder);
    call(&mut ws, "song_save", json!({"path": "one.hum"}));
    let saved = fs::read(folder.join("one.hum")).unwrap();
    title(&mut ws, "Changed");
    fs::write(folder.join("broken.hum"), "no song").unwrap();
    let steps = ws.undo_steps().len();
    refused(&mut ws, "song_open", json!({"path": "broken.hum", "discard": true}));
    assert_eq!((ws.path.clone(), ws.is_dirty(), ws.undo_steps().len()), (Some(folder.join("one.hum")), true, steps));
    assert!(kept(&folder).is_empty() && ws.rescued.is_none(), "nothing was lost, so nothing is put aside");
    let text = call(&mut ws, "song_open", json!({"path": "one.hum", "discard": true}));
    assert_eq!(hum_song::load(&kept(&folder)[0]).unwrap().song.title, "Changed", "{text}");
    assert_eq!(ws.song().title, "", "as it was saved");
    assert_eq!(fs::read(folder.join("one.hum")).unwrap(), saved);
}

#[test]
fn if_it_cannot_be_put_aside_the_song_stays_open() {
    let folder = Folder::new();
    let mut ws = with_break(&folder);
    title(&mut ws, "An hour of work");
    fs::write(folder.join("file"), "in the way").unwrap();
    for place in [Some(folder.join("file/rescued")), None] {
        ws.places.rescue = place;
        let why = refused(&mut ws, "song_open", discard());
        assert!(why.contains("is still open") && why.contains("song_save"), "{why}");
        assert!(ws.is_dirty() && ws.undo_label() == Some("Title"));
    }
}

#[test]
fn what_only_tools_have_done_is_thrown_away_as_they_say() {
    let folder = Folder::new();
    let mut ws = with_break(&folder);
    let text = call(&mut ws, "song_open", discard());
    assert!(!text.contains("rescued") && kept(&folder).is_empty(), "{text}");
    // Steps of the user that are in the song's file are not lost either.
    title(&mut ws, "Saved");
    call(&mut ws, "song_save", json!({"path": "one.hum"}));
    call(&mut ws, "song_set", json!({"author": "Somebody"}));
    call(&mut ws, "song_open", discard());
    assert!(kept(&folder).is_empty());
}

#[test]
fn a_step_that_the_user_took_back_after_it_was_saved_is_a_change_too() {
    let folder = Folder::new();
    let mut ws = with_break(&folder);
    title(&mut ws, "Saved");
    call(&mut ws, "song_save", json!({"path": "one.hum"}));
    while ws.undo_label() != Some("Title") {
        ws.undo();
    }
    ws.undo();
    call(&mut ws, "song_open", discard());
    assert_eq!(kept(&folder).len(), 1);
}
