use super::*;
use horns_engine::factory_patches;
use horns_engine::params::index_of;
use plugin_kit::Edit;
use std::path::Path;

fn core() -> Arc<Core> {
    Core::with_folder(None)
}

/// A folder of a test's own under the system's temporary one, gone afterwards.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("horns-core-tests-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn with_presets(folder: &Path) -> Arc<Core> {
    let core = Core::with_folder(Some(folder.to_owned()));
    let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while core.is_scanning() {
        assert!(std::time::Instant::now() < end);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    core
}

#[test]
fn a_drag_is_one_undo_step_and_the_host_hears_it_as_a_gesture() {
    let core = core();
    let (fall, scoop) = (index_of("sax_fall").unwrap(), index_of("sax_fall_time").unwrap());
    let before = core.params.get(fall);
    core.param_edit(fall, Edit::Begin);
    core.param_edit(scoop, Edit::Begin);
    for v in [10.0, 11.0, 12.0] {
        core.param_edit(fall, Edit::Value(v));
        core.param_edit(scoop, Edit::Value(50.0 * v));
    }
    assert!(!core.can_undo(), "not while the button is down");
    core.param_edit(fall, Edit::End);
    core.param_edit(scoop, Edit::End);
    assert_eq!((core.params.get(fall), core.params.get(scoop)), (12.0, 600.0));
    assert!(core.is_modified() && core.undo());
    assert_eq!(core.params.get(fall), before);
    assert!(!core.can_undo() && !core.is_modified(), "both went back in one step");
    assert!(core.redo());
    assert_eq!((core.params.get(fall), core.params.get(scoop)), (12.0, 600.0));
}

#[test]
fn undo_leaves_alone_what_the_host_automated_since() {
    let core = core();
    let (volume, air) = (index_of("volume").unwrap(), index_of("air").unwrap());
    let before = core.params.get(volume);
    core.param_set(volume, -6.0);
    core.params.set(air, 0.9);
    core.undo();
    assert_eq!((core.params.get(volume), core.params.get(air)), (before, 0.9));
}

#[test]
fn presets_load_as_one_step_and_go_around() {
    let core = core();
    assert_eq!(core.preset(), Some(PresetId::Factory(0)));
    core.next_preset();
    let first = &factory_patches()[1];
    assert_eq!((core.patch(), core.is_modified()), (first.clone(), false));
    assert!(core.take_values_changed() && core.take_state_dirty());
    core.previous_preset();
    core.previous_preset();
    let last = factory_patches().last().unwrap();
    assert_eq!(core.patch().name, last.name);
    core.undo();
    assert_eq!(core.patch().name, "Init");
}

#[test]
fn a_state_round_trips_and_a_bad_one_changes_nothing() {
    let (a, b) = (core(), core());
    a.load_patch(factory_patches()[9].clone());
    a.param_set(index_of("trumpet_pan").unwrap(), -0.33);
    b.load_state(&a.save_state()).unwrap();
    assert_eq!(b.patch(), a.patch());
    assert_eq!(b.preset(), Some(PresetId::Factory(9)));
    assert!(b.take_values_changed() && !b.take_state_dirty() && !b.can_undo(), "opening a project does not change it");
    for bad in [&b"{"[..], b"{}", b"{\"format\":\"dsds.growl\"}"] {
        assert!(b.load_state(bad).is_err());
    }
    assert_eq!(b.patch(), a.patch());
}

#[test]
fn the_users_presets_are_files_that_come_and_go() {
    let folder = Folder::new("files");
    let core = with_presets(&folder.0);
    core.param_set(index_of("air").unwrap(), 0.8);
    let id = core.save_preset(" My/Horns ", "Mine").unwrap();
    assert!(!core.is_modified() && core.preset() == Some(id.clone()));
    assert!(core.preset_exists("My/Horns"));
    // Another instance finds it.
    let other = with_presets(&folder.0);
    let listed = other.presets().iter().find(|p| p.is_user()).cloned().unwrap();
    assert_eq!((listed.name.as_str(), listed.category.as_str()), ("My/Horns", "Mine"));
    other.load_preset(&listed.id).unwrap();
    assert_eq!(other.patch(), core.patch());
    core.delete_preset(&id).unwrap();
    assert!(core.presets().iter().all(|p| !p.is_user()) && core.preset().is_none());
    assert!(matches!(core.delete_preset(&PresetId::Factory(1)), Err(PresetError::NotFound)));
    (core.shutdown(), other.shutdown());
}

#[test]
fn the_host_is_to_hear_of_another_list_and_only_of_another() {
    let folder = Folder::new("told");
    let core = with_presets(&folder.0);
    core.take_presets_changed();
    let id = core.save_preset("Mine", "Test").unwrap();
    assert!(core.take_presets_changed() && !core.take_presets_changed(), "once");
    core.save_preset("Mine", "Test").unwrap();
    core.load_preset(&id).unwrap();
    assert!(!core.take_presets_changed(), "the same names");
    core.delete_preset(&id).unwrap();
    assert!(core.take_presets_changed());
    core.shutdown();
}

#[test]
fn the_mailbox_does_not_grow_and_the_pointer_holds_one_key() {
    let core = core();
    core.press_pointer(60, 0.8);
    core.press_pointer(62, 0.8);
    core.release_pointer();
    let mut commands = Vec::new();
    core.take_commands(&mut commands);
    let on = |key| Command::NoteOn { key, velocity: 0.8 };
    assert_eq!(commands, [on(60), on(62), Command::NoteOff(60), Command::NoteOff(62)]);
    (0..3 * MAILBOX_LIMIT).for_each(|_| core.press_key(60, 1.0));
    commands.clear();
    core.take_commands(&mut commands);
    assert!(commands.len() <= MAILBOX_LIMIT && commands[0] == Command::AllOff);
}
