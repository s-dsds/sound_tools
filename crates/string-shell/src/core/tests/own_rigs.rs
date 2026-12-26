//! The user's own rigs, as files.

use super::*;
use string_engine::rig::graph::NAME;

const RIG: usize = 3;

/// A core with a rig of the shop.
fn rigged(dir: &TempDir) -> Arc<Core> {
    let core = dir.core();
    core.edit_rig("Try rig", |board| *board = string_engine::rigs::rigs()[RIG].board);
    core
}

fn names(core: &Core) -> Vec<String> {
    core.own_rigs().iter().map(|rig| rig.name.clone()).collect()
}

fn files(core: &Core) -> usize {
    std::fs::read_dir(core.rig_folder().unwrap()).map_or(0, |d| d.flatten().count())
}

#[test]
fn a_saved_rig_is_found_by_every_instrument() {
    let dir = TempDir::new();
    let core = rigged(&dir);
    assert!(core.own_rigs().is_empty() && !core.own_rig_exists("Yard"));
    let rig = core.save_rig("  Yard ").unwrap();
    assert_eq!((rig.name.as_str(), names(&core)), ("Yard", vec!["Yard".to_owned()]));
    assert!(core.own_rig_exists(" Yard") && rig.path.starts_with(core.rig_folder().unwrap()));
    let mut board = core.board();
    assert_eq!(board.rig.name.as_str(), "Yard", "it is called so in the sound too");
    let other = dir.core_of(Kind::Upright);
    assert_eq!(names(&other), ["Yard"]);
    let read = other.read_rig(&rig.path).unwrap();
    board.rig = read.rig;
    assert_eq!(read, board, "with its knobs");
    core.shutdown();
    other.shutdown();
}

#[test]
fn saving_under_a_name_that_is_there_replaces_that_one_only() {
    let dir = TempDir::new();
    let core = rigged(&dir);
    let first = core.save_rig("Up: Town").unwrap();
    // The same file name, but not the same name.
    let second = core.save_rig("Up? Town").unwrap();
    assert_ne!(first.path, second.path);
    core.edit_rig("Empty rig", |board| (0..string_engine::rig::BOXES as u8).for_each(|b| board.rig.remove(b)));
    assert_eq!(core.save_rig("Up: Town").unwrap().path, first.path);
    assert_eq!((names(&core), files(&core)), (vec!["Up: Town".to_owned(), "Up? Town".to_owned()], 2), "nothing else is left lying there");
    let boxes = |path: &Path| core.read_rig(path).unwrap().rig.boxes.iter().flatten().count();
    assert_eq!(boxes(&first.path), 0);
    assert!(boxes(&second.path) > 0);
    core.shutdown();
}

#[test]
fn any_name_will_do() {
    let dir = TempDir::new();
    let core = rigged(&dir);
    let long = "é".repeat(200);
    for (name, called) in [("", "Untitled"), ("  ", "Untitled"), ("../../up", "../../up"), ("a/b\0c", ""), (&long, ""), ("..", "..")] {
        let rig = core.save_rig(name).unwrap();
        assert_eq!(rig.path.parent(), core.rig_folder(), "{name:?} stays in the folder");
        assert!(rig.name.len() <= NAME && (called.is_empty() || rig.name == called), "{name:?} became {:?}", rig.name);
        assert!(core.own_rig_exists(&rig.name) && core.read_rig(&rig.path).is_ok());
    }
    // Asked by the name as it was typed, however long.
    assert!(core.own_rig_exists(&long));
    core.shutdown();
}

#[test]
fn only_a_listed_rig_is_deleted_and_the_sound_keeps_it() {
    let dir = TempDir::new();
    let core = rigged(&dir);
    let rig = core.save_rig("Mine").unwrap();
    let board = core.board();
    let stranger = dir.0.join("stranger.rig");
    std::fs::copy(&rig.path, &stranger).unwrap();
    assert!(core.delete_rig(&stranger).is_err() && stranger.exists());
    core.delete_rig(&rig.path).unwrap();
    assert!(!rig.path.exists() && core.own_rigs().is_empty());
    assert!(core.delete_rig(&rig.path).is_err());
    assert_eq!(core.board(), board);
    core.shutdown();
    let without = self::core();
    assert!(without.save_rig("x").is_err() && without.rig_folder().is_none(), "without a folder nothing can be saved");
}

#[test]
fn files_that_are_no_rigs_are_not_listed() {
    let dir = TempDir::new();
    let folder = dir.0.join("presets").join(RIGS);
    std::fs::create_dir_all(folder.join("folder.rig")).unwrap();
    let mut nameless = string_engine::rigs::rigs()[RIG].board;
    nameless.rig.name = string_engine::rig::Name::new("");
    std::fs::write(folder.join("From a friend.rig"), nameless.to_json()).unwrap();
    std::fs::write(folder.join("broken.rig"), "{").unwrap();
    std::fs::write(folder.join("other.rig"), r#"{"format": "other"}"#).unwrap();
    // A whole sound has a rig in it.
    std::fs::write(folder.join("Of a sound.rig"), init().to_json()).unwrap();
    std::fs::write(folder.join("odd.rig"), [0xff, 0xfe, 0]).unwrap();
    std::fs::write(folder.join("notes.txt"), nameless.to_json()).unwrap();
    let core = dir.core();
    assert_eq!(names(&core), ["From a friend", "Of a sound"], "called as their files, having no names of their own");
    assert!(core.presets().iter().all(|p| !p.is_user()), "and none of them is a preset");
    for bad in ["broken.rig", "other.rig", "odd.rig", "folder.rig", "gone.rig"] {
        assert!(core.read_rig(&folder.join(bad)).is_err(), "{bad}");
    }
    core.shutdown();
}
