use super::*;
use plugin_kit::Edit;
use sweep_engine::params::{NOISE_HIGH_TO, SUB_LEVEL};
use std::sync::atomic::AtomicUsize;

/// A folder of this test's own, gone with it.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("sweep-core-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_drag_is_one_step_and_undo_leaves_automation_alone() {
    let core = Core::with_folder(None);
    let (cutoff, reso) = (core.params.get(NOISE_HIGH_TO), core.params.get(SUB_LEVEL));
    core.param_edit(NOISE_HIGH_TO, Edit::Begin);
    for v in [500.0, 600.0, 700.0] {
        core.param_edit(NOISE_HIGH_TO, Edit::Value(v));
    }
    assert!(!core.can_undo(), "the drag goes on");
    core.param_edit(NOISE_HIGH_TO, Edit::End);
    // The host moves another one.
    core.params.set(SUB_LEVEL, 0.77);
    assert!(core.is_modified() && core.undo() && !core.can_undo());
    assert_eq!((core.params.get(NOISE_HIGH_TO), core.params.get(SUB_LEVEL)), (cutoff, 0.77));
    assert!(core.redo());
    assert_eq!(core.params.get(NOISE_HIGH_TO), 700.0);
    assert_ne!(reso, 0.77);
}

#[test]
fn two_parameters_dragged_together_are_one_step() {
    let core = Core::with_folder(None);
    let before = (core.params.get(NOISE_HIGH_TO), core.params.get(SUB_LEVEL));
    core.params_set(&[(NOISE_HIGH_TO, 3000.0), (SUB_LEVEL, 0.9)]);
    core.undo();
    assert_eq!((core.params.get(NOISE_HIGH_TO), core.params.get(SUB_LEVEL)), before);
    assert!(!core.can_undo());
}

#[test]
fn loading_a_sound_is_a_step_and_the_host_hears_of_it() {
    let core = Core::with_folder(None);
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&calls);
    core.set_main_thread_notifier(Some(Box::new(move || {
        counted.fetch_add(1, Ordering::SeqCst);
    })));
    let first = core.patch();
    core.step_sound(1);
    assert_ne!(core.name(), first.name);
    assert!(!core.is_modified() && core.take_values_changed() && core.take_state_dirty());
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    core.undo();
    assert_eq!(core.patch(), first);
    core.step_sound(-1);
    assert_eq!(core.sound_id(), core.sounds().last().map(|s| s.id.clone()), "around the end of the list");
}

#[test]
fn the_state_comes_back_whole_without_a_history() {
    let core = Core::with_folder(None);
    core.param_set(NOISE_HIGH_TO, 432.1);
    let saved = core.save_state();
    let other = Core::with_folder(None);
    other.step_sound(5);
    other.load_state(&saved).unwrap();
    assert_eq!(other.patch(), core.patch());
    assert!(!other.can_undo() && !other.take_state_dirty() && other.take_values_changed());
    assert_eq!(other.sound_id(), core.sound_id(), "it still knows which sound it was");
    let before = other.patch();
    assert!(other.load_state(b"{}").is_err() && other.load_state(b"").is_err());
    assert_eq!(other.patch(), before, "a refused state changes nothing");
}

#[test]
fn sounds_are_saved_listed_loaded_and_deleted() {
    let folder = Folder::new("files");
    let core = Core::with_folder(Some(folder.0.clone()));
    let factory = core.sounds().len();
    core.param_set(NOISE_HIGH_TO, 1111.0);
    let id = core.save_sound("My / own: one").unwrap();
    assert_eq!((core.sounds().len(), core.name().as_str()), (factory + 1, "My / own: one"));
    assert!(!core.is_modified());
    core.param_set(NOISE_HIGH_TO, 2222.0);
    core.save_sound("My / own: one").unwrap();
    assert_eq!(core.sounds().len(), factory + 1, "written over");
    core.step_sound(1);
    core.load_sound(&id).unwrap();
    assert_eq!(core.params.get(NOISE_HIGH_TO), 2222.0);
    // Something else in the folder does no harm.
    std::fs::write(folder.0.join("broken.sweep"), "nonsense").unwrap();
    core.rescan();
    assert_eq!(core.sounds().len(), factory + 1);
    assert!(core.delete_sound(&SoundId::Factory(0)).is_err());
    assert!(core.delete_sound(&SoundId::File(folder.0.join("broken.sweep"))).is_err(), "only what is listed");
    core.delete_sound(&id).unwrap();
    assert_eq!(core.sounds().len(), factory);
    assert!(Core::with_folder(None).save_sound("x").is_err());
}

#[test]
fn the_host_is_to_hear_of_another_list_and_only_of_another() {
    let folder = Folder::new("told");
    let core = Core::with_folder(Some(folder.0.clone()));
    core.take_sounds_changed();
    let id = core.save_sound("Mine").unwrap();
    assert!(core.take_sounds_changed() && !core.take_sounds_changed(), "once");
    core.save_sound("Mine").unwrap();
    core.rescan();
    core.load_sound(&id).unwrap();
    assert!(!core.take_sounds_changed(), "the same names");
    core.delete_sound(&id).unwrap();
    assert!(core.take_sounds_changed());
}

#[test]
fn the_mailbox_stays_bounded_and_the_mouse_holds_one_key() {
    let core = Core::with_folder(None);
    core.press_pointer(60, 1.0);
    core.press_pointer(60, 1.0);
    core.press_pointer(62, 1.0);
    core.release_pointer();
    core.release_pointer();
    let mut out = Vec::with_capacity(MAILBOX_LIMIT + 8);
    core.take_commands(&mut out);
    let on = |key| Command::NoteOn { key, velocity: 1.0 };
    assert_eq!(out, [on(60), on(62), Command::NoteOff(60), Command::NoteOff(62)]);
    out.clear();
    for _ in 0..1000 {
        core.press_pointer(60, 1.0);
        core.release_pointer();
    }
    core.take_commands(&mut out);
    assert!(out.len() <= MAILBOX_LIMIT + 1 && out.contains(&Command::AllOff));
}
