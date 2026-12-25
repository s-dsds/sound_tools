use super::*;
use crate::params::{RATE_KEYS, TUNE, VOLUME};
use bass_engine::params::{osc, FILTER, MACROS, OSC, PARAMS};
use bass_engine::patch::{TableRef, UserTable};
use bass_engine::{factory_patches, Engine, Source};
use plugin_kit::Edit;
use std::path::Path;
use std::sync::atomic::AtomicUsize;
use std::time::{Duration, Instant};

mod meanwhile;

const POS: usize = OSC.at(0, osc::POS);
const CUTOFF: usize = FILTER.at(0, 2);

/// A folder of its own for a test, removed afterwards.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let n = COUNT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("growl-core-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    /// A core whose user presets are in here.
    fn core(&self) -> Arc<Core> {
        let core = Core::with_folder(Some(self.0.join("presets")));
        wait(|| !core.is_scanning());
        core
    }

    /// A mono 16-bit WAV at 48 kHz.
    fn wav(&self, name: &str, samples: &[f32]) -> PathBuf {
        let path = self.0.join(name);
        let mut b = b"RIFF".to_vec();
        b.extend((36 + 2 * samples.len() as u32).to_le_bytes());
        b.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        b.extend(48_000u32.to_le_bytes());
        b.extend(96_000u32.to_le_bytes());
        b.extend(b"\x02\0\x10\0data");
        b.extend((2 * samples.len() as u32).to_le_bytes());
        b.extend(samples.iter().flat_map(|v| ((v * 32767.0) as i16).to_le_bytes()));
        std::fs::write(&path, b).unwrap();
        path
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
    Core::with_folder(None)
}

fn sine_table(name: &str, turns: f32) -> TableRef {
    let samples = (0..2 * wavetable::FRAME).map(|i| 0.5 * (turns * i as f32 / wavetable::FRAME as f32 * std::f32::consts::TAU).sin()).collect();
    TableRef::User(Arc::new(UserTable { name: name.into(), samples }))
}

#[test]
fn a_new_core_holds_the_init_sound_unmodified() {
    let core = core();
    assert_eq!(core.patch(), Patch::init());
    assert!(!core.is_modified() && !core.can_undo() && !core.can_redo());
    assert!(!core.take_values_changed() && !core.take_state_dirty() && !core.take_key_names_changed());
    assert!(core.preset().is_some(), "init is a factory preset");
}

// ---- editing and undo ---------------------------------------------------------------------

#[test]
fn an_edit_is_one_undo_step_whatever_it_touches() {
    let core = core();
    let before = core.patch();
    core.edit(|p| {
        p.name = "Mine".into();
        p.values[POS] = 0.5;
        p.values[CUTOFF] = 200.0;
        *p = p.clone().route(Source::Lfo1, "filter1_cutoff", 0.4);
    });
    assert_eq!(core.params.get(POS), 0.5);
    assert!(core.is_modified() && core.take_values_changed() && core.take_state_dirty());
    let after = core.patch();
    assert_eq!((after.name.as_str(), after.slots.len(), after.values[CUTOFF]), ("Mine", 1, 200.0));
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
    core.edit(|p| {
        p.values[POS] = 9.0;
        p.values[VOLUME] = f32::NAN;
        p.name = format!("a\nb{}", "x".repeat(500));
        *p = p.clone().route(Source::Lfo1, "osc1_pos", 9.0);
    });
    let patch = core.patch();
    assert_eq!((patch.values[POS], patch.values[VOLUME], patch.slots[0].amount), (1.0, -6.0, 1.0));
    assert!(patch.name.starts_with("abx") && patch.name.len() <= 48);
    assert!(core.doc().values == bass_engine::params::defaults(), "the shared part carries no values");
}

#[test]
fn a_knob_drag_is_one_step_and_reaches_the_host() {
    let core = core();
    let asked = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&asked);
    core.set_host_notifier(Some(Box::new(move || {
        count.fetch_add(1, Ordering::SeqCst);
    })));
    core.param_edit(POS, Edit::Begin);
    core.param_edit(POS, Edit::Begin);
    for i in 1..=10 {
        core.param_edit(POS, Edit::Value(f64::from(i) / 10.0));
        assert!(!core.can_undo(), "not while it is held");
    }
    core.param_edit(POS, Edit::End);
    core.param_edit(POS, Edit::End);
    assert!(core.can_undo() && core.is_modified() && !core.edits.is_empty());
    assert_eq!(asked.load(Ordering::SeqCst), 12, "a begin, ten values, an end");
    assert!(!core.take_values_changed(), "the host hears of it as events");
    assert!(core.undo());
    assert_eq!(core.params.get(POS), 0.0);
    assert!(core.take_values_changed(), "undo has the host read the values again");
    assert!(!core.can_undo());
    core.param_edit(PARAMS + 5, Edit::Value(1.0));
}

#[test]
fn a_grab_without_a_move_is_not_a_step() {
    let core = core();
    core.param_edit(POS, Edit::Begin);
    core.param_edit(POS, Edit::End);
    core.begin_gesture();
    core.edit(|p| p.name = "x".into());
    core.edit(|p| p.name = "Init".into());
    core.end_gesture();
    core.param_set(POS, core.params.get(POS));
    assert!(!core.can_undo());
}

#[test]
fn everything_in_a_gesture_is_one_step() {
    let core = core();
    core.begin_gesture();
    core.edit(|p| p.lfos[0].0[1].y = 0.9);
    core.param_edit(POS, Edit::Begin);
    core.param_edit(POS, Edit::Value(0.3));
    core.param_edit(CUTOFF, Edit::Begin);
    core.param_edit(POS, Edit::End);
    core.edit(|p| p.lfos[0].0[1].y = 0.1);
    core.end_gesture();
    assert!(!core.can_undo(), "the cutoff is still held");
    core.param_edit(CUTOFF, Edit::Value(100.0));
    core.param_edit(CUTOFF, Edit::End);
    assert!(core.undo());
    assert_eq!(core.patch(), Patch::init());
    assert!(!core.can_undo());
}

#[test]
fn wheel_notches_in_a_row_are_one_step() {
    let core = core();
    for i in 1..=5 {
        core.param_set(POS, f64::from(i) / 10.0);
    }
    core.param_set(CUTOFF, 300.0);
    core.undo();
    assert_eq!(core.params.get(POS), 0.5);
    core.undo();
    assert_eq!((core.params.get(POS), core.can_undo()), (0.0, false));
}

#[test]
fn undo_leaves_alone_what_the_host_automated_since() {
    let core = core();
    core.param_set(POS, 0.5);
    core.params.set(CUTOFF, 1234.0); // as the audio thread does for the host
    core.undo();
    assert_eq!((core.params.get(POS), core.params.get(CUTOFF)), (0.0, 1234.0));
    core.redo();
    assert_eq!((core.params.get(POS), core.params.get(CUTOFF)), (0.5, 1234.0));
    assert!(core.can_undo() && !core.can_redo());
}

#[test]
fn undo_in_the_middle_of_a_drag_takes_the_drag_back() {
    let core = core();
    core.param_edit(POS, Edit::Begin);
    core.param_edit(POS, Edit::Value(0.7));
    assert!(core.undo());
    assert_eq!(core.params.get(POS), 0.0);
    core.param_edit(POS, Edit::End);
    assert!(core.can_redo(), "the end of a drag that is over changes nothing");
    core.param_edit(POS, Edit::Begin);
    core.param_edit(POS, Edit::Value(0.2));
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
    core.param_set(POS, 0.5);
    let edited = core.patch();
    core.take_values_changed();
    let sound = Patch::named("Wub", "Test").with("osc1_pos", 0.8).with("macro1", 0.4);
    core.load_patch(sound.clone());
    assert_eq!(core.patch(), sound);
    assert!(!core.is_modified() && core.preset().is_none());
    assert!(core.take_values_changed(), "the host is to read the values again");
    core.param_set(MACROS.at(0, 0), 1.0);
    assert!(core.is_modified());
    core.param_set(MACROS.at(0, 0), f64::from(0.4f32));
    assert!(!core.is_modified(), "turned back: as it was");
    while core.preset().is_none() {
        assert!(core.undo());
    }
    assert_eq!(core.patch(), edited);
    assert!(core.is_modified(), "back to the init sound with an edit");
    core.init();
    assert_eq!(core.patch(), Patch::init());
    assert!(!core.is_modified());
}

#[test]
fn the_sound_id_changes_with_loads_and_not_with_edits_or_saves() {
    let dir = TempDir::new();
    let core = dir.core();
    let first = core.sound_id();
    core.param_set(POS, 0.5);
    core.edit(|p| p.name = "Mine".into());
    core.save_preset("Mine", "x").unwrap();
    core.undo();
    core.randomize(1, 0.5);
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
    core.resample();
    wait(|| core.task().is_none());
    new("a resampled sound");
    let resampled = core.sound_id();
    core.param_set(POS, 0.1);
    core.undo();
    assert_eq!(core.sound_id(), resampled);
    core.undo();
    assert_eq!(core.sound_id(), project, "undo across the load");
    core.redo();
    assert_eq!(core.sound_id(), resampled);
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
    assert_eq!(presets.len(), factory_patches().len() + 2);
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
    let presets = core().presets();
    let mut seen: Vec<&str> = Vec::new();
    for p in presets.iter() {
        if seen.last() != Some(&p.category.as_str()) {
            assert!(!seen.contains(&p.category.as_str()), "{} is split", p.category);
            seen.push(&p.category);
        }
    }
}

#[test]
fn a_saved_preset_is_found_again_by_another_instance() {
    let dir = TempDir::new();
    let core = dir.core();
    core.edit(|p| {
        p.tables[1] = sine_table("Two", 2.0);
        p.values[POS] = 0.25;
    });
    assert!(core.is_modified() && !core.preset_exists("My: Bass"));
    let id = core.save_preset("  My: Bass ", "Neuro").unwrap();
    assert!(!core.is_modified() && core.preset_exists(" My: Bass"));
    assert_eq!(core.preset(), Some(id.clone()));
    let PresetId::User(path) = &id else { panic!("{id:?}") };
    assert_eq!(path.file_name().unwrap(), "My_ Bass.growl");
    assert!(core.presets().iter().any(|p| p.id == id && p.name == "My: Bass" && p.category == "Neuro"));
    let saved = core.patch();

    // Undo reaches past the save.
    core.undo();
    assert_eq!(core.patch(), Patch::init());
    core.redo();
    assert_eq!((core.patch(), core.is_modified()), (saved.clone(), false));

    let other = dir.core();
    assert!(other.presets().iter().any(|p| p.id == id && p.name == "My: Bass" && p.category == "Neuro"));
    other.load_preset(&id).unwrap();
    assert_eq!(other.patch(), saved);

    // The same name replaces it, a name that only makes the same file name does not.
    core.param_set(POS, 0.75);
    assert_eq!(core.save_preset("My: Bass", "Neuro").unwrap(), id);
    assert_ne!(core.save_preset("My? Bass", "Neuro").unwrap(), id);
    assert_eq!(core.presets().iter().filter(|p| p.is_user()).count(), 2);
    other.load_preset(&id).unwrap();
    assert_eq!(other.params.get(POS), 0.75);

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
    let stranger = dir.0.join("stranger.growl");
    std::fs::write(&stranger, Patch::init().to_json()).unwrap();
    core.load_file(&stranger).unwrap();
    assert!(core.delete_preset(&PresetId::User(stranger.clone())).is_err() && stranger.exists());
    assert!(self::core().save_preset("x", "y").is_err(), "without a folder nothing can be saved");
}

#[test]
fn file_names_are_safe() {
    let name = library::file_name;
    assert_eq!(name("Yoi Growl"), "Yoi Growl");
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
    std::fs::create_dir_all(folder.join("Pack.growl")).unwrap();
    std::fs::write(folder.join("broken.growl"), "{").unwrap();
    std::fs::write(folder.join("other.growl"), r#"{"format": "other"}"#).unwrap();
    std::fs::write(folder.join("notes.txt"), Patch::init().to_json()).unwrap();
    std::fs::write(folder.join("Pack.growl").join("inside.growl"), r#"{"format": "dsds.growl"}"#).unwrap();
    let core = dir.core();
    let user: Vec<_> = core.presets().iter().filter(|p| p.is_user()).map(|p| (p.name.clone(), p.category.clone())).collect();
    assert_eq!(user, [("inside".to_owned(), "User".to_owned())], "folders inside are read; a nameless preset has its file's name");
    for bad in ["broken.growl", "other.growl", "Pack.growl", "gone.growl"] {
        assert!(core.load_file(&folder.join(bad)).is_err(), "{bad}");
    }
    assert_eq!(core.patch(), Patch::init());
    assert!(!core.can_undo());
    core.shutdown();
}

// ---- saved state --------------------------------------------------------------------------

#[test]
fn a_state_brings_back_the_sound_and_forgets_the_history() {
    let a = core();
    a.edit(|p| {
        p.name = "Project".into();
        p.tables[0] = sine_table("Mine", 3.0);
        p.wobble.0[0].low = 0.25;
        p.values[POS] = 0.123;
    });
    let state = a.save_state();
    let b = core();
    b.param_set(POS, 0.9);
    b.take_values_changed();
    b.load_state(&state).unwrap();
    assert_eq!(b.patch(), a.patch());
    assert!(!b.can_undo() && !b.can_redo() && !b.is_settling());
    assert!(b.take_values_changed());
    assert_eq!(b.save_state(), state);
    for bad in [&b""[..], b"{}", b"[1]", b"\xff\xfe", &state[..state.len() / 2]] {
        assert!(b.load_state(bad).is_err());
    }
    assert_eq!(b.patch(), a.patch(), "a refused state changes nothing");
}

#[test]
fn a_state_knows_its_factory_preset() {
    let core = core();
    let last = factory_patches().len() - 1;
    core.load_preset(&PresetId::Factory(last)).unwrap();
    let state = core.save_state();
    core.init();
    core.load_state(&state).unwrap();
    assert_eq!(core.preset(), Some(PresetId::Factory(last)));
}

// ---- the audio thread's side --------------------------------------------------------------

#[test]
fn the_audio_thread_gets_program_and_values_together() {
    let core = core();
    let mut engine = Engine::new(48_000.0, 256);
    drop(engine.set_program(core.program()));
    assert!(core.refresh(&mut engine));
    let first = Arc::clone(engine.program());
    core.edit(|p| {
        p.tables[0] = sine_table("Slow", 5.0);
        p.values[POS] = 0.5;
    });
    // The table is built in the background: until then the old sound goes on as it was.
    if core.is_settling() {
        let before = engine.values;
        if !core.refresh(&mut engine) {
            assert!(Arc::ptr_eq(engine.program(), &first));
            assert_eq!(engine.values, before);
        }
    }
    wait(|| core.refresh(&mut engine) && !core.is_settling());
    core.refresh(&mut engine);
    assert!(!Arc::ptr_eq(engine.program(), &first));
    assert_eq!(engine.values[POS], 0.5);
    assert!(Arc::ptr_eq(engine.program().table(0), &core.wavetable(0).unwrap()), "drawn from the table that plays");
    // Same tables: published at once.
    core.edit(|p| p.wobble.0[0].low = 0.5);
    assert!(!core.is_settling() && core.refresh(&mut engine));
    core.shutdown();
}

#[test]
fn programs_are_freed_once_the_audio_thread_let_go() {
    let core = core();
    let mut engine = Engine::new(48_000.0, 256);
    core.refresh(&mut engine);
    core.edit(|p| p.steps.0[0] = 0.1);
    core.refresh(&mut engine);
    let old = Arc::downgrade(engine.program());
    core.edit(|p| p.steps.0[0] = 0.2);
    core.collect_garbage();
    assert!(old.upgrade().is_some(), "still playing");
    core.refresh(&mut engine);
    assert!(old.upgrade().is_some(), "not freed by the audio thread");
    core.collect_garbage();
    assert!(old.upgrade().is_none());
}

#[test]
fn wavetables_to_draw_are_built_in_the_background() {
    let core = core();
    assert!(core.wavetable(0).is_some(), "the init sound's is ready");
    assert!(core.wavetable(7).is_none());
    let table = sine_table("Menu", 1.0);
    let revision = core.revision();
    if core.table(&table).is_none() {
        wait(|| core.table(&table).is_some());
        assert!(core.revision() > revision);
    }
    for t in wavetable::factory_tables().iter().take(3) {
        let table = TableRef::Factory(t.key.into());
        wait(|| core.table(&table).is_some());
    }
    core.shutdown();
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
fn the_host_hears_once_when_the_rate_keys_are_switched() {
    let core = core();
    let asked = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&asked);
    core.set_main_thread_notifier(Some(Box::new(move || {
        count.fetch_add(1, Ordering::SeqCst);
    })));
    assert!(core.rate_keys());
    core.param_set(RATE_KEYS, 0.0);
    assert!(asked.load(Ordering::SeqCst) > 0);
    assert!(core.take_key_names_changed() && !core.take_key_names_changed() && !core.rate_keys());
    core.undo();
    assert!(core.take_key_names_changed());
}

// ---- randomize, resample, import ----------------------------------------------------------

#[test]
fn randomize_is_one_step() {
    let core = core();
    core.randomize(3, 0.8);
    assert!(core.is_modified());
    assert_eq!((core.params.get(TUNE), core.params.get(VOLUME)), (0.0, -6.0));
    core.undo();
    assert_eq!(core.patch(), Patch::init());
    assert!(!core.can_undo());
}

#[test]
fn resampling_happens_in_the_background_as_one_step() {
    let core = core();
    core.resample();
    wait(|| core.task().is_none());
    let expected = bass_engine::resample(&Patch::init());
    assert_eq!(core.patch(), expected);
    assert!(core.undo());
    assert_eq!(core.patch(), Patch::init());
    core.shutdown();
    core.resample();
    assert_eq!(core.task(), None, "nothing starts after the shutdown");
}

#[test]
fn an_audio_file_becomes_the_table_of_an_oscillator() {
    let dir = TempDir::new();
    let core = dir.core();
    let frames: Vec<f32> = (0..4 * wavetable::FRAME).map(|i| (0.7 * (i as f32 / wavetable::FRAME as f32 * std::f32::consts::TAU).sin()).clamp(-0.5, 0.5)).collect();
    let file = dir.wav("Wub Table.wav", &frames);
    core.import_table(1, &file);
    assert!(matches!(core.task(), Some(Task::Importing(1)) | None));
    wait(|| core.task().is_none());
    let notice = core.take_notice().unwrap();
    assert!(!notice.error, "{}", notice.text);
    let patch = core.patch();
    let TableRef::User(table) = &patch.tables[1] else { panic!("{:?}", patch.tables[1]) };
    assert_eq!((table.name.as_str(), table.samples.len()), ("Wub Table", frames.len()));
    assert_eq!(patch.values[OSC.at(1, osc::ON)], 1.0);
    assert!(core.undo());
    assert_eq!(core.patch(), Patch::init());

    let silent = dir.wav("silent.wav", &[0.0; 4096]);
    let text = dir.0.join("text.wav");
    std::fs::write(&text, "hello").unwrap();
    for bad in [silent.as_path(), &text, &dir.0, Path::new("/no/such/file.wav")] {
        core.import_table(0, bad);
        wait(|| core.task().is_none());
        assert!(core.take_notice().unwrap().error, "{}", bad.display());
    }
    assert!(core.take_notice().is_none() && !core.can_undo());
    core.import_table(9, &file);
    assert_eq!(core.task(), None);
    core.shutdown();
}
