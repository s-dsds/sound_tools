use super::*;
use keys_engine::params::index_of;
use plugin_kit::Edit;
use std::sync::atomic::AtomicUsize;
use std::time::{Duration, Instant};

/// A folder of its own for each test, gone afterwards.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let n = COUNT.fetch_add(1, Ordering::Relaxed);
        Self(std::env::temp_dir().join(format!("keys-core-tests-{}-{n}", std::process::id())))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn wait(mut done: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !done() {
        assert!(Instant::now() < end, "it takes too long");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn index(key: &str) -> usize {
    index_of(key).unwrap()
}

/// Turns a knob in a few steps, as a drag does.
fn drag(core: &Core, key: &str, to: f64) {
    let i = index(key);
    core.param_edit(i, Edit::Begin);
    core.param_edit(i, Edit::Value(0.5 * (to + core.params.get(i))));
    core.param_edit(i, Edit::Value(to));
    core.param_edit(i, Edit::End);
}

#[test]
fn a_new_core_holds_the_init_sound_unmodified() {
    let core = Core::with_folder(None);
    assert_eq!(core.patch(), Patch::init());
    assert!(!core.is_modified() && !core.can_undo() && !core.can_redo());
    assert_eq!(core.preset(), Some(PresetId::Factory(0)));
    assert_eq!(core.presets().len(), keys_engine::factory_patches().len());
}

#[test]
fn a_drag_is_one_undo_step_and_two_parameters_held_at_once_are_one_too() {
    let core = Core::with_folder(None);
    let (gap, height) = (index("tine_gap"), index("tine_height"));
    drag(&core, "keys_hardness", 0.9);
    core.param_edit(gap, Edit::Begin);
    core.param_edit(height, Edit::Begin);
    core.param_edit(gap, Edit::Value(0.1));
    core.param_edit(height, Edit::Value(-0.4));
    core.param_edit(gap, Edit::End);
    core.param_edit(height, Edit::End);
    assert!(core.is_modified());
    assert!(core.undo());
    let init = Patch::init();
    assert_eq!((core.patch().get("tine_gap"), core.patch().get("tine_height")), (init.get("tine_gap"), init.get("tine_height")));
    assert_eq!(core.patch().get("keys_hardness"), 0.9);
    assert!(core.undo() && !core.undo());
    assert!(!core.is_modified());
    assert!(core.redo() && core.redo() && !core.redo());
    assert_eq!(core.patch().get("tine_height"), -0.4);
}

#[test]
fn taking_hold_without_moving_is_not_a_step() {
    let core = Core::with_folder(None);
    core.param_edit(3, Edit::Begin);
    core.param_edit(3, Edit::End);
    assert!(!core.can_undo());
}

#[test]
fn loading_a_preset_is_one_step_that_brings_the_name_back_too() {
    let core = Core::with_folder(None);
    let told = Arc::new(AtomicUsize::new(0));
    core.set_main_thread_notifier(Some(Box::new({
        let told = Arc::clone(&told);
        move || {
            told.fetch_add(1, Ordering::Relaxed);
        }
    })));
    drag(&core, "tine_gap", 0.2);
    let sound = core.sound_id();
    core.load_preset(&PresetId::Factory(5)).unwrap();
    assert_eq!(core.patch(), keys_engine::factory_patches()[5]);
    assert!(!core.is_modified() && core.sound_id() != sound);
    assert!(told.load(Ordering::Relaxed) > 0 && core.take_values_changed() && core.take_state_dirty());
    assert!(!core.take_values_changed() && !core.take_state_dirty(), "said once");
    assert!(core.undo());
    assert_eq!((core.title().0.as_str(), core.patch().get("tine_gap"), core.sound_id()), ("Init", 0.2, sound));
    assert!(core.is_modified());
    core.redo();
    assert_eq!(core.patch(), keys_engine::factory_patches()[5]);
    core.shutdown();
}

#[test]
fn undo_leaves_alone_what_the_host_automated_since() {
    let core = Core::with_folder(None);
    drag(&core, "tine_gap", 0.2);
    core.params.set(index("reed_gap"), 0.77);
    core.undo();
    assert!((core.patch().get("reed_gap") - 0.77).abs() < 1e-6);
}

#[test]
fn the_history_is_bounded() {
    let core = Core::with_folder(None);
    for i in 0..HISTORY + 10 {
        core.load_preset(&PresetId::Factory(i % 7)).unwrap();
    }
    let mut steps = 0;
    while core.undo() {
        steps += 1;
    }
    assert_eq!(steps, HISTORY);
}

#[test]
fn a_saved_preset_is_listed_loaded_and_deleted() {
    let folder = Folder::new();
    let core = Core::with_folder(Some(folder.0.clone()));
    wait(|| !core.is_scanning());
    drag(&core, "tine_gap", 0.123);
    assert!(!core.preset_exists("Mine / own"));
    let id = core.save_preset(" Mine / own ", "Test").unwrap();
    assert!(core.preset_exists("Mine / own") && !core.is_modified());
    assert_eq!(core.preset().as_ref(), Some(&id));

    // Another instance finds it.
    let other = Core::with_folder(Some(folder.0.clone()));
    wait(|| !other.is_scanning());
    let found = other.presets().iter().find(|p| p.is_user()).cloned().unwrap();
    assert_eq!((found.name.as_str(), found.category.as_str()), ("Mine / own", "Test"));
    other.load_preset(&found.id).unwrap();
    assert_eq!(other.patch(), core.patch());

    core.delete_preset(&id).unwrap();
    assert!(core.presets().iter().all(|p| !p.is_user()) && core.preset().is_none());
    assert!(core.delete_preset(&PresetId::Factory(1)).is_err());
    assert_eq!(core.patch().get("tine_gap"), 0.123, "the sound stays");
    core.shutdown();
    other.shutdown();
    assert!(matches!(Core::with_folder(None).save_preset("x", ""), Err(PresetError::NoFolder)));
}

#[test]
fn the_host_is_to_hear_of_another_list_and_only_of_another() {
    let folder = Folder::new();
    let core = Core::with_folder(Some(folder.0.clone()));
    wait(|| !core.is_scanning());
    assert!(!core.take_presets_changed(), "an empty folder adds nothing");
    let id = core.save_preset("Mine", "Test").unwrap();
    assert!(core.take_presets_changed() && !core.take_presets_changed(), "once");
    core.save_preset("Mine", "Test").unwrap();
    core.rescan_presets();
    wait(|| !core.is_scanning());
    core.load_preset(&id).unwrap();
    assert!(!core.take_presets_changed(), "the same names");
    core.delete_preset(&id).unwrap();
    assert!(core.take_presets_changed());
    core.shutdown();
}

#[test]
fn next_and_previous_go_round_every_preset() {
    let core = Core::with_folder(None);
    let count = core.presets().len();
    let mut names = std::collections::HashSet::new();
    for _ in 0..count {
        core.next_preset();
        names.insert(core.title().0);
    }
    assert_eq!((names.len(), core.title().0.as_str()), (count, "Init"));
    core.previous_preset();
    assert_eq!(core.title().0, core.presets()[count - 1].name);
}

#[test]
fn a_project_brings_its_sound_and_no_history() {
    let core = Core::with_folder(None);
    core.load_preset(&PresetId::Factory(3)).unwrap();
    drag(&core, "amp_drive", 0.9);
    let saved = core.save_state();
    let other = Core::with_folder(None);
    drag(&other, "amp_drive", 0.1);
    other.load_state(&saved).unwrap();
    assert_eq!(other.patch(), core.patch());
    assert!(!other.can_undo() && !other.take_state_dirty() && other.take_values_changed());
    assert_eq!(other.preset(), Some(PresetId::Factory(3)));
    assert!(other.load_state(b"{}").is_err());
    assert_eq!(other.patch(), core.patch(), "a refused state changes nothing");
}

#[test]
fn a_full_mailbox_becomes_silence_and_the_mouse_holds_one_key() {
    let core = Core::with_folder(None);
    let mut out = Vec::with_capacity(MAILBOX_LIMIT + 8);
    core.press_pointer(60, 0.5);
    core.press_pointer(62, 0.5);
    core.release_pointer();
    core.release_pointer();
    core.take_commands(&mut out);
    let on = |key| Command::NoteOn { key, velocity: 0.5 };
    assert_eq!(out, [on(60), on(62), Command::NoteOff(60), Command::NoteOff(62)]);
    out.clear();
    for _ in 0..=MAILBOX_LIMIT {
        core.press_key(60, 1.0);
    }
    core.take_commands(&mut out);
    assert_eq!(out[0], Command::AllOff);
    assert!(out.len() < 4);
}
