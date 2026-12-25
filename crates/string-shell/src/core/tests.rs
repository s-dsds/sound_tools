use super::*;
use crate::params::{RIGHT_KEYS, VOLUME};
use plugin_kit::Edit;
use std::sync::atomic::AtomicUsize;
use std::time::{Duration, Instant};
use string_engine::factory_patches;
use string_engine::params::{echo, hand, table, wah, ECHO, HAND, PARAMS, WAH};
use string_engine::patch::{Groove, Step};

mod meanwhile;

const KIND: Kind = Kind::Roots;
const PLACE: usize = HAND.at(hand::PLACE);
const TIME: usize = ECHO.at(echo::MS);

/// A folder of its own for a test, removed afterwards.
pub(crate) struct TempDir(pub PathBuf);

impl TempDir {
    pub(crate) fn new() -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let n = COUNT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("string-shell-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    /// A core whose user presets are in here.
    pub(crate) fn core(&self) -> Arc<Core> {
        self.core_of(KIND)
    }

    fn core_of(&self, kind: Kind) -> Arc<Core> {
        let core = Core::with_folder(kind, Some(self.0.join("presets")));
        wait(|| !core.is_scanning());
        core
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn wait(mut done: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(60);
    while !done() {
        assert!(Instant::now() < end, "it never happened");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// A core without a folder for presets.
fn core() -> Arc<Core> {
    Core::with_folder(KIND, None)
}

fn init() -> Patch {
    Patch::init(KIND)
}

fn start(index: usize) -> f64 {
    f64::from(init().values[index])
}

/// A pattern with one step on.
fn groove(at: usize) -> Groove {
    let mut g = Groove::empty();
    g.set_name("One");
    g.steps[at].on = true;
    g
}

#[test]
fn a_new_core_holds_the_init_sound_unmodified() {
    for kind in Kind::ALL {
        let core = Core::with_folder(kind, None);
        assert_eq!((core.patch(), core.kind()), (Patch::init(kind), kind));
        assert!(!core.is_modified() && !core.can_undo() && !core.can_redo());
        assert!(!core.take_values_changed() && !core.take_state_dirty() && !core.take_key_names_changed());
    }
}

// ---- editing and undo ---------------------------------------------------------------------

#[test]
fn an_edit_is_one_undo_step_whatever_it_touches() {
    let core = core();
    let before = core.patch();
    core.edit(|p| {
        p.name = "Mine".into();
        p.values[PLACE] = 0.5;
        p.values[TIME] = 200.0;
        p.grooves[2] = groove(3);
    });
    assert_eq!(core.params.get(PLACE), 0.5);
    assert!(core.is_modified() && core.take_values_changed() && core.take_state_dirty());
    let after = core.patch();
    assert_eq!((after.name.as_str(), after.grooves[2].steps[3].on, after.values[TIME]), ("Mine", true, 200.0));
    assert!(core.undo());
    assert_eq!(core.patch(), before);
    assert!(!core.is_modified() && !core.can_undo());
    assert!(core.redo());
    assert_eq!(core.patch(), after);
    assert!(!core.redo());
}

#[test]
fn an_edit_that_changes_nothing_is_not_a_step_and_wakes_nobody() {
    let core = core();
    let (revision, woken) = (core.revision(), Arc::new(AtomicUsize::new(0)));
    let count = Arc::clone(&woken);
    core.set_waker(Some(Box::new(move || {
        count.fetch_add(1, Ordering::SeqCst);
    })));
    assert_eq!(core.edit(|p| p.name.len()), 4);
    assert!(!core.can_undo() && !core.take_state_dirty());
    assert_eq!((core.revision(), woken.load(Ordering::SeqCst)), (revision, 0));
    core.edit(|p| p.name.push('!'));
    assert!(core.revision() > revision && woken.load(Ordering::SeqCst) > 0);
}

#[test]
fn edits_are_brought_in_range_and_names_cleaned() {
    let core = core();
    let hidden = string_engine::params::index_of("chord_strum").unwrap();
    core.edit(|p| {
        p.values[PLACE] = 9.0;
        p.values[VOLUME] = f32::NAN;
        p.values[hidden] = 150.0;
        p.name = format!("a\nb{}", "x".repeat(500));
        p.grooves[0].len = 200;
        p.grooves[0].steps[0] = Step { on: true, style: 99, velocity: f32::NAN, ..Step::OFF };
    });
    let patch = core.patch();
    assert_eq!((patch.values[PLACE], patch.values[VOLUME]), (1.0, table(KIND)[VOLUME].spec.default));
    assert_eq!(patch.values[hidden], table(KIND)[hidden].spec.default, "a bass has no strum: it stays as the table says");
    assert_eq!((patch.grooves[0].len, patch.grooves[0].steps[0].style), (32, 11));
    assert!(patch.name.starts_with("abx") && patch.name.len() <= 48);
    assert!(core.doc().values == string_engine::params::defaults(KIND), "the shared part carries no values");
}

#[test]
fn a_knob_drag_is_one_step_and_reaches_the_host() {
    let core = core();
    let asked = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&asked);
    core.set_host_notifier(Some(Box::new(move || {
        count.fetch_add(1, Ordering::SeqCst);
    })));
    core.param_edit(PLACE, Edit::Begin);
    core.param_edit(PLACE, Edit::Begin);
    for i in 1..=10 {
        core.param_edit(PLACE, Edit::Value(f64::from(i) / 10.0));
        assert!(!core.can_undo(), "not while it is held");
    }
    core.param_edit(PLACE, Edit::End);
    core.param_edit(PLACE, Edit::End);
    assert!(core.can_undo() && core.is_modified() && !core.edits.is_empty());
    assert_eq!(asked.load(Ordering::SeqCst), 12, "a begin, ten values, an end");
    assert!(!core.take_values_changed(), "the host hears of it as events");
    assert!(core.undo());
    assert_eq!(core.params.get(PLACE), start(PLACE));
    assert!(core.take_values_changed(), "undo has the host read the values again");
    assert!(!core.can_undo());
}

#[test]
fn parameters_the_instrument_does_not_have_cannot_be_edited() {
    let core = Core::with_folder(Kind::Upright, None);
    let pedal = WAH.at(wah::PEDAL);
    let before = core.params.get(pedal);
    core.param_set(pedal, 0.9);
    core.param_edit(PARAMS + 5, Edit::Value(1.0));
    assert!(core.params.get(pedal) == before && !core.can_undo() && core.edits.is_empty());
}

#[test]
fn a_grab_without_a_move_is_not_a_step() {
    let core = core();
    core.param_edit(PLACE, Edit::Begin);
    core.param_edit(PLACE, Edit::End);
    core.begin_gesture();
    core.edit(|p| p.name = "x".into());
    core.edit(|p| p.name = "Init".into());
    core.end_gesture();
    core.param_set(PLACE, core.params.get(PLACE));
    assert!(!core.can_undo());
}

#[test]
fn everything_in_a_gesture_is_one_step() {
    let core = core();
    core.begin_gesture();
    core.edit(|p| p.grooves[0].steps[1].velocity = 0.9);
    core.param_edit(PLACE, Edit::Begin);
    core.param_edit(PLACE, Edit::Value(0.3));
    core.param_edit(TIME, Edit::Begin);
    core.param_edit(PLACE, Edit::End);
    core.edit(|p| p.grooves[0].steps[1].velocity = 0.1);
    core.end_gesture();
    assert!(!core.can_undo(), "the echo time is still held");
    core.param_edit(TIME, Edit::Value(100.0));
    core.param_edit(TIME, Edit::End);
    assert!(core.undo());
    assert_eq!(core.patch(), init());
    assert!(!core.can_undo());
}

#[test]
fn wheel_notches_in_a_row_are_one_step() {
    let core = core();
    for i in 1..=5 {
        core.param_set(PLACE, f64::from(i) / 10.0);
    }
    core.param_set(TIME, 300.0);
    core.undo();
    assert_eq!(core.params.get(PLACE), 0.5);
    core.undo();
    assert_eq!((core.params.get(PLACE), core.can_undo()), (start(PLACE), false));
}

#[test]
fn undo_leaves_alone_what_the_host_automated_since() {
    let core = core();
    core.param_set(PLACE, 0.5);
    core.params.set(TIME, 1234.0); // as the audio thread does for the host
    core.undo();
    assert_eq!((core.params.get(PLACE), core.params.get(TIME)), (start(PLACE), 1234.0));
    core.redo();
    assert_eq!((core.params.get(PLACE), core.params.get(TIME)), (0.5, 1234.0));
    assert!(core.can_undo() && !core.can_redo());
}

#[test]
fn undo_in_the_middle_of_a_drag_takes_the_drag_back() {
    let core = core();
    core.param_edit(PLACE, Edit::Begin);
    core.param_edit(PLACE, Edit::Value(0.7));
    assert!(core.undo());
    assert_eq!(core.params.get(PLACE), start(PLACE));
    core.param_edit(PLACE, Edit::End);
    assert!(core.can_redo(), "the end of a drag that is over changes nothing");
    core.param_edit(PLACE, Edit::Begin);
    core.param_edit(PLACE, Edit::Value(0.2));
    core.end_gestures();
    assert!(core.can_undo() && !core.can_redo());
}

#[test]
fn the_history_is_bounded() {
    let core = core();
    for i in 0..HISTORY + 20 {
        core.edit(|p| p.name = format!("n{i}"));
    }
    let mut steps = 0;
    while core.undo() {
        steps += 1;
    }
    assert_eq!((steps, core.doc().name.as_str()), (HISTORY, "n19"));
}

// ---- presets ------------------------------------------------------------------------------

#[test]
fn loading_a_sound_is_one_step_and_starts_unmodified() {
    let core = core();
    core.param_set(PLACE, 0.5);
    let edited = core.patch();
    core.take_values_changed();
    let sound = Patch::named(KIND, "Dub", "Test").with("hand_place", 0.8).groove(1, groove(0));
    core.load_patch(sound.clone());
    assert_eq!(core.patch(), sound);
    assert!(!core.is_modified() && core.preset().is_none());
    assert!(core.take_values_changed(), "the host is to read the values again");
    core.param_set(PLACE, 0.1);
    assert!(core.is_modified());
    core.param_set(PLACE, f64::from(0.8f32));
    assert!(!core.is_modified(), "turned back: as it was");
    core.edit(|p| p.grooves[1].steps[0].on = false);
    assert!(core.is_modified());
    core.edit(|p| p.grooves[1].steps[0].on = true);
    assert!(!core.is_modified());
    while core.doc().name == "Dub" {
        assert!(core.undo());
    }
    assert_eq!(core.patch(), edited);
    assert!(core.is_modified(), "back to the init sound with an edit");
    core.init();
    assert_eq!(core.patch(), init());
    assert!(!core.is_modified());
}

#[test]
fn the_sound_id_changes_with_loads_and_not_with_edits_or_saves() {
    let dir = TempDir::new();
    let core = dir.core();
    let first = core.sound_id();
    core.param_set(PLACE, 0.5);
    core.edit(|p| p.name = "Mine".into());
    core.save_preset("Mine", "x").unwrap();
    core.undo();
    assert_eq!(core.sound_id(), first);
    let mut seen = vec![first];
    let mut new = |what: &str| {
        assert!(!seen.contains(&core.sound_id()), "{what}");
        seen.push(core.sound_id());
    };
    core.next_preset();
    new("a preset");
    core.init();
    new("init");
    let init = core.sound_id();
    core.load_state(&core.save_state()).unwrap();
    new("a project, even with the same sound");
    let project = core.sound_id();
    assert_ne!(init, project);
    core.next_preset();
    new("the next one");
    let next = core.sound_id();
    core.undo();
    assert_eq!(core.sound_id(), project, "undo across the load");
    core.redo();
    assert_eq!(core.sound_id(), next);
    core.shutdown();
}

#[test]
fn next_and_previous_go_round_every_preset() {
    let dir = TempDir::new();
    let core = dir.core();
    for name in ["Zed", "Alpha"] {
        core.save_preset(name, "Mine").unwrap();
    }
    let presets = core.presets();
    assert_eq!(presets.len(), factory_patches(KIND).len() + 2);
    let last: Vec<&str> = presets[presets.len() - 2..].iter().map(|p| p.name.as_str()).collect();
    assert_eq!(last, ["Alpha", "Zed"], "the user's come last, in order");
    core.load_preset(&presets[0].id).unwrap();
    for p in presets.iter().skip(1).chain(&presets[..1]) {
        core.next_preset();
        assert_eq!(core.preset().as_ref(), Some(&p.id));
        assert_eq!(core.doc().name, p.name);
    }
    core.previous_preset();
    assert_eq!(core.doc().name, "Zed");
    // A file that vanished is passed over.
    let PresetId::User(alpha) = &presets[presets.len() - 2].id else { panic!() };
    std::fs::remove_file(alpha).unwrap();
    core.previous_preset();
    assert_eq!(core.preset().as_ref(), Some(&presets[presets.len() - 3].id));
    core.shutdown();
}

#[test]
fn presets_of_a_category_stay_together() {
    for kind in Kind::ALL {
        let presets = Core::with_folder(kind, None).presets();
        let mut seen: Vec<&str> = Vec::new();
        for p in presets.iter() {
            if seen.last() != Some(&p.category.as_str()) {
                assert!(!seen.contains(&p.category.as_str()), "{} is split", p.category);
                seen.push(&p.category);
            }
        }
    }
}

#[test]
fn a_saved_preset_is_found_again_by_another_instance() {
    let dir = TempDir::new();
    let core = dir.core();
    core.edit(|p| {
        p.grooves[1] = groove(4);
        p.values[PLACE] = 0.25;
    });
    assert!(core.is_modified() && !core.preset_exists("My: Bass"));
    let id = core.save_preset("  My: Bass ", "Dub").unwrap();
    assert!(!core.is_modified() && core.preset_exists(" My: Bass"));
    assert_eq!(core.preset(), Some(id.clone()));
    let PresetId::User(path) = &id else { panic!("{id:?}") };
    assert_eq!(path.file_name().unwrap(), "My_ Bass.roots");
    assert!(core.presets().iter().any(|p| p.id == id && p.name == "My: Bass" && p.category == "Dub"));
    let saved = core.patch();

    // Undo reaches past the save.
    core.undo();
    assert_eq!(core.patch(), init());
    core.redo();
    assert_eq!((core.patch(), core.is_modified()), (saved.clone(), false));

    let other = dir.core();
    assert!(other.presets().iter().any(|p| p.id == id && p.name == "My: Bass" && p.category == "Dub"));
    other.load_preset(&id).unwrap();
    assert_eq!(other.patch(), saved);

    // The same name replaces it, a name that only makes the same file name does not.
    core.param_set(PLACE, 0.75);
    assert_eq!(core.save_preset("My: Bass", "Dub").unwrap(), id);
    assert_ne!(core.save_preset("My? Bass", "Dub").unwrap(), id);
    assert_eq!(core.presets().iter().filter(|p| p.is_user()).count(), 2);
    other.load_preset(&id).unwrap();
    assert_eq!(other.params.get(PLACE), 0.75);

    core.load_preset(&id).unwrap();
    core.delete_preset(&id).unwrap();
    assert!(!path.exists() && core.preset().is_none());
    assert_eq!(core.doc().name, "My: Bass", "the sound stays");
    assert!(core.delete_preset(&id).is_err());
    assert_eq!(core.presets().iter().filter(|p| p.is_user()).count(), 1);
    let left: Vec<_> = std::fs::read_dir(path.parent().unwrap()).unwrap().flatten().collect();
    assert_eq!(left.len(), 1, "no temporary files left behind");
    core.shutdown();
    other.shutdown();
}

#[test]
fn only_the_users_own_presets_can_be_deleted() {
    let dir = TempDir::new();
    let core = dir.core();
    assert!(core.delete_preset(&PresetId::Factory(0)).is_err());
    let stranger = dir.0.join("stranger.roots");
    std::fs::write(&stranger, init().to_json()).unwrap();
    core.load_file(&stranger).unwrap();
    assert!(core.delete_preset(&PresetId::User(stranger.clone())).is_err() && stranger.exists());
    assert!(self::core().save_preset("x", "y").is_err(), "without a folder nothing can be saved");
    core.shutdown();
}

#[test]
fn file_names_are_safe() {
    let name = library::file_name;
    assert_eq!(name("One Drop"), "One Drop");
    assert_eq!(name("../../etc/passwd"), "_.._etc_passwd");
    assert_eq!(name("a\0b\\c/d:e*f?g\"h<i>j|k"), "a_b_c_d_e_f_g_h_i_j_k");
    for empty in ["", "   ", ".", "..", ". ."] {
        assert_eq!(name(empty), "Untitled", "{empty:?}");
    }
    assert!(name(&"é".repeat(500)).len() < 200);
}

#[test]
fn files_that_are_not_presets_are_not_listed_and_change_nothing() {
    let dir = TempDir::new();
    let folder = dir.0.join("presets");
    std::fs::create_dir_all(folder.join("Pack.roots")).unwrap();
    std::fs::write(folder.join("broken.roots"), "{").unwrap();
    std::fs::write(folder.join("other.roots"), r#"{"format": "other"}"#).unwrap();
    std::fs::write(folder.join("wah.roots"), Patch::named(Kind::Wacka, "Wah", "x").to_json()).unwrap();
    std::fs::write(folder.join("notes.txt"), init().to_json()).unwrap();
    std::fs::write(folder.join("Pack.roots").join("inside.roots"), r#"{"format": "dsds.strings", "kind": "roots"}"#).unwrap();
    let core = dir.core();
    let user: Vec<_> = core.presets().iter().filter(|p| p.is_user()).map(|p| (p.name.clone(), p.category.clone())).collect();
    assert_eq!(user, [("inside".to_owned(), "User".to_owned())], "folders inside are read; a nameless preset has its file's name");
    for bad in ["broken.roots", "other.roots", "wah.roots", "Pack.roots", "gone.roots"] {
        assert!(core.load_file(&folder.join(bad)).is_err(), "{bad}");
    }
    assert_eq!(core.patch(), init());
    assert!(!core.can_undo());
    core.shutdown();
}

#[test]
fn every_instrument_has_a_folder_of_its_own() {
    let folders: Vec<_> = Kind::ALL.iter().filter_map(|k| user_folder(*k)).collect();
    for (folder, kind) in folders.iter().zip(Kind::ALL) {
        assert!(folder.ends_with(format!("dsds/{}", kind.key())), "{}", folder.display());
    }
    let dir = TempDir::new();
    let core = dir.core_of(Kind::Offbeat);
    let PresetId::User(path) = core.save_preset("Skank", "x").unwrap() else { panic!() };
    assert_eq!(path.file_name().unwrap(), "Skank.offbeat");
    core.shutdown();
}

// ---- saved state --------------------------------------------------------------------------

#[test]
fn a_state_brings_back_the_sound_and_forgets_the_history() {
    let a = core();
    a.edit(|p| {
        p.name = "Project".into();
        p.grooves[7] = groove(15);
        p.values[PLACE] = 0.123;
    });
    let state = a.save_state();
    let b = core();
    b.param_set(PLACE, 0.9);
    b.take_values_changed();
    b.load_state(&state).unwrap();
    assert_eq!(b.patch(), a.patch());
    assert!(!b.can_undo() && !b.can_redo());
    assert!(b.take_values_changed());
    assert_eq!(b.save_state(), state);
    for bad in [&b""[..], b"{}", b"[1]", b"\xff\xfe", &state[..state.len() / 2], Patch::init(Kind::Wacka).to_json().as_bytes()] {
        assert!(b.load_state(bad).is_err());
    }
    assert_eq!(b.patch(), a.patch(), "a refused state changes nothing");
}

#[test]
fn a_state_knows_its_factory_preset() {
    let core = core();
    let last = factory_patches(KIND).len() - 1;
    core.load_preset(&PresetId::Factory(last)).unwrap();
    let state = core.save_state();
    core.load_patch(Patch::named(KIND, "Other", "Test"));
    core.load_state(&state).unwrap();
    assert_eq!(core.preset(), Some(PresetId::Factory(last)));
}

// ---- the audio thread's side --------------------------------------------------------------

#[test]
fn the_audio_thread_copies_patterns_only_when_they_changed() {
    let core = core();
    let mut sheet = Sheet::new();
    assert_eq!(core.refresh(&mut sheet), News::Grooves);
    assert_eq!(core.refresh(&mut sheet), News::Values);
    assert_eq!((sheet.values, sheet.grooves), (init().values, init().grooves));
    core.param_set(PLACE, 0.5);
    core.edit(|p| p.name = "x".into());
    assert_eq!((core.refresh(&mut sheet), sheet.values[PLACE]), (News::Values, 0.5));
    core.edit(|p| p.grooves[3] = groove(1));
    assert_eq!(core.refresh(&mut sheet), News::Grooves);
    assert!(sheet.grooves[3].steps[1].on);
    core.undo();
    assert_eq!(core.refresh(&mut sheet), News::Grooves);
    assert!(!sheet.grooves[3].steps[1].on);
    let _held = lock(&core.mail);
    core.params.set(PLACE, 0.9);
    assert_eq!((core.refresh(&mut sheet), sheet.values[PLACE]), (News::Later, 0.5), "never waits");
}

#[test]
fn the_mailbox_stays_bounded_and_ends_in_silence() {
    let core = core();
    for i in 0..10 * MAILBOX_LIMIT {
        core.press_key((i % 128) as u8, 1.0);
    }
    core.press_key(200, 1.0);
    let mut out = Vec::with_capacity(MAILBOX_LIMIT + 8);
    core.take_commands(&mut out);
    assert!(out.len() <= MAILBOX_LIMIT && out[0] == Command::AllOff);
    out.clear();
    core.press_pointer(40, 0.5);
    core.press_pointer(40, 0.5);
    core.press_pointer(41, 0.5);
    assert_eq!(core.pointer_key(), Some(41));
    core.release_pointer();
    core.release_pointer();
    core.take_commands(&mut out);
    let on = |key| Command::NoteOn { key, velocity: 0.5 };
    assert_eq!(out, [on(40), on(41), Command::NoteOff(40), Command::NoteOff(41)]);
}

#[test]
fn peaks_are_held_until_read() {
    let core = core();
    for peak in [[0.5, 0.1], [0.2, 0.3]] {
        core.store_telemetry(&Telemetry { peak, ..Telemetry::default() });
    }
    assert_eq!(core.take_peaks(), [0.5, 0.3]);
    assert_eq!(core.take_peaks(), [0.0, 0.0]);
}

#[test]
fn the_host_hears_once_when_the_right_hand_keys_change_their_job() {
    let core = core();
    let asked = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&asked);
    core.set_main_thread_notifier(Some(Box::new(move || {
        count.fetch_add(1, Ordering::SeqCst);
    })));
    assert_eq!(core.right_keys(), RightKeys::Strokes);
    core.param_set(RIGHT_KEYS, 2.0);
    assert!(asked.load(Ordering::SeqCst) > 0);
    assert!(core.take_key_names_changed() && !core.take_key_names_changed() && core.right_keys() == RightKeys::Patterns);
    core.undo();
    assert!(core.take_key_names_changed());
}

#[test]
fn keys_held_to_listen_to_a_pattern_come_up_again() {
    let core = core();
    let mut told = Vec::with_capacity(64);
    let mut sent = |core: &Core| {
        told.clear();
        core.take_commands(&mut told);
        told.clone()
    };
    core.hold_keys(&[40, 43, 200]);
    assert!(core.is_holding());
    assert_eq!(sent(&core), [Command::Listen { keys: 1 << 40 | 1 << 43, turn: 1 }]);
    core.hold_keys(&[45]);
    core.listen_ended(1);
    assert!(core.is_holding(), "that was another one");
    assert_eq!(sent(&core), [Command::Listen { keys: 1 << 45, turn: 2 }], "the player lets go of those before");
    core.let_ring();
    core.let_ring();
    assert_eq!((sent(&core), core.is_holding()), (vec![Command::LetRing], false));
    // The audio thread they were for is gone: nothing is left to let go of.
    core.hold_keys(&[40]);
    core.clear_commands();
    core.let_ring();
    assert_eq!((sent(&core), core.is_holding()), (vec![], false));
}
