use super::*;
use bubble_engine::params::{BAR_8, SWELL, VOLUME};
use plugin_kit::Edit;

fn folder(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("bubble-core-{}-{name}", std::process::id()))
}

#[test]
fn a_whole_drag_is_one_step_for_undo() {
    let core = Core::with_folder(None);
    let before = core.params.get(SWELL);
    core.param_edit(SWELL, Edit::Begin);
    [0.2, 0.3, 0.41].into_iter().for_each(|v| core.param_edit(SWELL, Edit::Value(v)));
    core.param_edit(SWELL, Edit::End);
    assert!(!core.title().2, "no longer as it was loaded");
    core.undo();
    assert_eq!(core.params.get(SWELL), before);
    assert!(core.title().2 && !core.can_undo());
    core.redo();
    assert!((core.params.get(SWELL) - 0.41).abs() < 1e-6);
}

#[test]
fn undoing_a_change_leaves_alone_what_the_host_moved_since() {
    let core = Core::with_folder(None);
    core.param_set(BAR_8, 3.0);
    core.params.set(SWELL, 0.25);
    core.undo();
    assert_eq!(core.params.get(SWELL), 0.25);
}

#[test]
fn loading_a_preset_can_be_undone_with_its_name() {
    let core = Core::with_folder(None);
    let first = core.patch();
    let revision = core.revision();
    core.step_preset(1);
    assert_ne!(core.revision(), revision);
    assert_eq!(core.preset(), Some(PresetId::Factory(1)));
    assert_eq!(core.patch(), bubble_engine::factory()[1].patch);
    assert!(core.take_values_changed() && core.take_state_dirty());
    core.undo();
    assert_eq!((core.patch(), core.preset()), (first, Some(PresetId::Factory(0))));
    core.step_preset(-1);
    assert_eq!(core.preset(), Some(PresetId::Factory(bubble_engine::factory().len() - 1)), "round the end");
}

#[test]
fn a_saved_sound_is_found_again_and_only_the_users_own_can_be_deleted() {
    let folder = folder("saved");
    let core = Core::with_folder(Some(folder.clone()));
    core.param_set(VOLUME, -7.5);
    let id = core.save_preset("  My/../Organ ").unwrap();
    let PresetId::User(path) = &id else { panic!("a file") };
    assert_eq!(path.parent(), Some(folder.as_path()), "a name is never a path");
    assert!(core.preset_exists("My/../Organ") && core.title().2);

    let other = Core::with_folder(Some(folder.clone()));
    assert_eq!(other.presets().len(), bubble_engine::factory().len(), "the folder is read when asked");
    other.rescan_presets();
    other.load_preset(&id).unwrap();
    assert_eq!((other.params.get(VOLUME), other.title().0.as_str()), (-7.5, "My/../Organ"));

    assert!(matches!(other.delete_preset(&PresetId::Factory(0)), Err(PresetError::NotFound)));
    assert!(matches!(other.delete_preset(&PresetId::User(folder.join("unknown.bubble"))), Err(PresetError::NotFound)));
    other.delete_preset(&id).unwrap();
    assert!(!path.exists());
    assert!(core.load_preset(&id).is_err(), "gone");
    std::fs::remove_dir(&folder).unwrap();
}

#[test]
fn the_host_is_to_hear_of_another_list_and_only_of_another() {
    let folder = folder("told");
    let core = Core::with_folder(Some(folder.clone()));
    core.read_presets_once();
    assert!(!core.take_presets_changed(), "no folder adds nothing");
    let id = core.save_preset("Mine").unwrap();
    assert!(core.take_presets_changed() && !core.take_presets_changed(), "once");
    core.save_preset("Mine").unwrap();
    core.load_preset(&id).unwrap();
    assert!(!core.take_presets_changed(), "the same names");
    core.delete_preset(&id).unwrap();
    assert!(core.take_presets_changed());
    std::fs::remove_dir(&folder).unwrap();
}

#[test]
fn a_damaged_state_changes_nothing() {
    let core = Core::with_folder(None);
    let before = core.patch();
    assert!(core.load_state(b"{\"format\":").is_err() && core.load_state(b"{}").is_err());
    assert_eq!(core.patch(), before);
}

#[test]
fn a_flood_of_keys_ends_in_silence_not_in_hanging_notes() {
    let core = Core::with_folder(None);
    (0..MAILBOX_LIMIT + 1).for_each(|i| core.press_key(i as u8 & 127, 1.0));
    let mut out = Vec::new();
    core.take_commands(&mut out);
    assert_eq!(out[0], Command::AllOff);
    assert_eq!(out.len(), 2);
}
