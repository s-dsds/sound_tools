use super::*;
use crate::params::{RIGHT_KEYS, VOLUME};
use crate::sound::Devices;
use plugin_kit::Edit;
use std::sync::atomic::AtomicUsize;
use std::time::{Duration, Instant};
use string_engine::factory_patches;
use string_engine::params::{hand, table, HAND, PARAMS};
use string_engine::patch::{Groove, Step};
use string_engine::rig::Unit;
use string_engine::{Rig, RigChange};

mod meanwhile;
mod own_rigs;
mod presets;
mod rigs;
mod takes;

const KIND: Kind = Kind::Roots;
const PLACE: usize = HAND.at(hand::PLACE);
const TIME: usize = HAND.at(hand::LENGTH);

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

/// Takes every rig at once, as an engine that has nothing else to do.
#[derive(Default)]
struct Shelf {
    rig: Option<Rig>,
    busy: bool,
}

impl Devices for Shelf {
    fn set_rig(&mut self, change: &mut RigChange) -> bool {
        if !self.busy {
            self.rig = Some(change.rig);
        }
        !self.busy
    }
    fn retired(&mut self) -> Option<Unit> {
        None
    }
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
    for kind in Kind::INSTRUMENTS {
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
    let strum = string_engine::params::index_of("chord_strum").unwrap();
    let before = core.params.get(strum);
    core.param_set(strum, 1.5 * before);
    core.param_edit(PARAMS + 5, Edit::Value(1.0));
    assert!(core.params.get(strum) == before && !core.can_undo() && core.edits.is_empty());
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
    assert!(!core.can_undo(), "the length is still held");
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

// ---- the audio thread's side --------------------------------------------------------------

#[test]
fn the_audio_thread_copies_patterns_only_when_they_changed() {
    let core = core();
    let mut sheet = Sheet::new();
    assert_eq!(core.refresh(&mut sheet, &mut Shelf::default()), News::Grooves);
    assert_eq!(core.refresh(&mut sheet, &mut Shelf::default()), News::Values);
    assert_eq!((sheet.values, sheet.grooves), (init().values, init().grooves));
    core.param_set(PLACE, 0.5);
    core.edit(|p| p.name = "x".into());
    assert_eq!((core.refresh(&mut sheet, &mut Shelf::default()), sheet.values[PLACE]), (News::Values, 0.5));
    core.edit(|p| p.grooves[3] = groove(1));
    assert_eq!(core.refresh(&mut sheet, &mut Shelf::default()), News::Grooves);
    assert!(sheet.grooves[3].steps[1].on);
    core.undo();
    assert_eq!(core.refresh(&mut sheet, &mut Shelf::default()), News::Grooves);
    assert!(!sheet.grooves[3].steps[1].on);
    let _held = lock(&core.mail);
    core.params.set(PLACE, 0.9);
    assert_eq!((core.refresh(&mut sheet, &mut Shelf::default()), sheet.values[PLACE]), (News::Later, 0.5), "never waits");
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
    let on = |key| Command::NoteOn { key, velocity: 0.5, string: None };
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
