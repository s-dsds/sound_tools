//! Renders that the user gives up.

use super::listening::{listening, song_with};
use super::*;
use std::cell::Cell;
use std::rc::Rc;

/// The names of all files in the folder for renders.
fn files(folder: &Folder) -> Vec<String> {
    let Ok(all) = fs::read_dir(folder.join("renders")) else { return Vec::new() };
    let mut all: Vec<String> = all.map(|one| one.unwrap().file_name().into_string().unwrap()).collect();
    all.sort();
    all
}

/// Goes on through so many renders, and then no further.
fn gives_up_after(ws: &mut Workspace, renders: usize) {
    let left = Rc::new(Cell::new(renders));
    ws.watch = Some(Box::new(move |_| {
        let now = left.get();
        left.set(now.saturating_sub(1));
        now > 0
    }));
}

#[test]
fn stems_that_are_given_up_leave_no_half_set_behind() {
    let folder = Folder::new();
    let mut ws = listening(&folder, song_with(&["Drums", "Bass", "Pad"]));
    let stems = json!({"file": "all", "stems": "machines", "tail": 0});
    gives_up_after(&mut ws, 2);
    let why = refused(&mut ws, "render", stems.clone());
    assert!(why.contains("stopped"), "{why}");
    assert_eq!(files(&folder), [""; 0]);
    assert!(std::mem::take(&mut ws.gave_up), "for who has more calls waiting");
    // Nobody watches a script or a test: it goes on to the end.
    ws.watch = None;
    call(&mut ws, "render", stems);
    assert_eq!(files(&folder), ["all - Bass.wav", "all - Drums.wav", "all - Pad.wav", "all.wav"]);
    assert!(!ws.gave_up);
}

#[test]
fn files_that_would_be_written_over_are_as_they_were_after_a_render_that_was_given_up() {
    let folder = Folder::new();
    let mut ws = listening(&folder, song_with(&["Drums", "Bass", "Pad"]));
    fs::create_dir(folder.join("renders")).unwrap();
    fs::write(folder.join("renders/all.wav"), "mine").unwrap();
    gives_up_after(&mut ws, 3);
    refused(&mut ws, "render", json!({"file": "all", "stems": "machines", "tail": 0, "overwrite": true}));
    assert_eq!(files(&folder), ["all.wav"]);
    assert_eq!(fs::read(folder.join("renders/all.wav")).unwrap(), b"mine");
}

#[test]
fn all_places_for_stems_are_looked_at_before_the_first_is_rendered() {
    let folder = Folder::new();
    let mut ws = listening(&folder, song_with(&["Drums", "Bass", "Pad"]));
    fs::create_dir_all(folder.join("renders/all - Pad.wav")).unwrap();
    let why = refused(&mut ws, "render", json!({"file": "all", "stems": "machines", "tail": 0, "overwrite": true}));
    assert!(why.contains("all - Pad.wav") && why.contains("folder"), "{why}");
    assert!(files(&folder) == ["all - Pad.wav"] && stage(&mut ws).rendered.is_empty());
}
