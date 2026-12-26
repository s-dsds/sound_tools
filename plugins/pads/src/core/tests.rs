use super::*;
use crate::doc::{DropAs, LayerDoc};
use crate::pool::SampleStatus;
use pads_engine::PADS;
use crate::processor::Player;
use drum_synth::{Model, Sound};
use std::sync::atomic::AtomicUsize;
use std::time::{Duration, Instant};

const SR: f64 = 48_000.0;

/// A folder of test files, removed afterwards.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let n = COUNT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("pads-core-{}-{name}-{n}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// A 32-bit float WAV at 48 kHz.
    fn wav(&self, name: &str, channels: &[Vec<f32>]) -> PathBuf {
        let path = self.path(&format!("{name}.wav"));
        write_wav(&path, channels);
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn write_wav(path: &Path, channels: &[Vec<f32>]) {
    let count = channels.len() as u16;
    let frames = channels[0].len();
    let data = frames * usize::from(count) * 4;
    let mut b = Vec::with_capacity(44 + data);
    b.extend(b"RIFF");
    b.extend(((36 + data) as u32).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(3u16.to_le_bytes());
    b.extend(count.to_le_bytes());
    b.extend((SR as u32).to_le_bytes());
    b.extend((SR as u32 * u32::from(count) * 4).to_le_bytes());
    b.extend((count * 4).to_le_bytes());
    b.extend(32u16.to_le_bytes());
    b.extend(b"data");
    b.extend((data as u32).to_le_bytes());
    for i in 0..frames {
        for c in channels {
            b.extend(c[i].to_le_bytes());
        }
    }
    std::fs::write(path, b).unwrap();
}

/// Something that is easy to recognise: a decaying tone.
fn tone(frames: usize) -> Vec<f32> {
    (0..frames).map(|i| (0.6 * (i as f64 * 0.05).sin() * (-(i as f64) / 3000.0).exp()) as f32).collect()
}

/// Waits until no file is loading and every background thread has finished.
fn settle(core: &Core) {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        let workers: Vec<_> = lock(&core.workers).drain(..).collect();
        let idle = workers.is_empty();
        for worker in workers {
            worker.join().unwrap();
        }
        if idle && !core.is_loading() {
            return;
        }
        assert!(Instant::now() < end, "loading never finished");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// The core with the master at unity and no room, so a sample plays exactly as it is.
fn plain(doc: Document) -> Arc<Core> {
    let core = Core::with_document(doc);
    core.params.set(params::VOLUME, 0.0);
    core.params.set(params::ROOM, 0.0);
    core
}

/// What the audio thread does for `frames` frames: takes the kit and commands, then renders the
/// main output.
fn render(player: &mut Player, core: &Core, frames: usize) -> [Vec<f32>; 2] {
    let mut out = [Vec::new(), Vec::new()];
    player.receive(core);
    player.render(core, frames, |engine, _, n| {
        let (l, r) = engine.bus(0);
        out[0].extend_from_slice(&l[..n]);
        out[1].extend_from_slice(&r[..n]);
    });
    out
}

fn peak(out: &[Vec<f32>; 2]) -> f32 {
    out.iter().flatten().fold(0.0, |m, v| m.max(v.abs()))
}

fn commands(core: &Core) -> Vec<Command> {
    let mut out = Vec::new();
    core.take_commands(&mut out);
    out
}

fn kick() -> Sound {
    Sound::new(Model::Kick)
}

// ---- edits and undo ---------------------------------------------------------------------------

#[test]
fn an_edit_reaches_the_audio_thread_and_marks_the_project_changed() {
    let core = Core::with_document(Document::empty());
    let mut player = Player::new(&core, SR, 256);
    core.press_pad(0, 1.0);
    assert_eq!(peak(&render(&mut player, &core, 2048)), 0.0, "an empty pad");
    assert!(!core.take_state_dirty());
    let revision = core.revision();
    core.edit(|doc| doc.init_pad_with_sound(0, "Kick", kick()));
    assert!(core.take_state_dirty());
    assert!(!core.take_state_dirty(), "said once");
    assert!(core.revision() > revision);
    core.press_pad(0, 1.0);
    assert!(peak(&render(&mut player, &core, 2048)) > 0.05, "the new kit plays");
}

#[test]
fn an_edit_that_changes_nothing_or_only_the_view_is_no_undo_step() {
    let core = Core::with_document(Document::factory());
    core.edit(|doc| doc.rename_pad(0, &doc.pads[0].name.clone()));
    let level = core.doc().pads[0].get("level");
    core.edit(|doc| doc.pads[0].set("level", 99.0) && doc.pads[0].set("level", level));
    core.set_view(|view| view.selected_pad = 40);
    core.edit(|doc| doc.view.browser_dir = Some("/tmp".into()));
    assert!(!core.can_undo());
    assert!(!core.take_state_dirty());
    assert!(core.take_pending_kit_for_test().is_none(), "nothing to rebuild");
    assert_eq!(core.doc().view.selected_pad, 40);
    core.set_view(|view| view.selected_pad = 1000);
    assert_eq!(core.doc().view.selected_pad, PADS - 1, "the view is sanitised too");
}

#[test]
fn undo_and_redo_walk_the_history_and_leave_the_view_alone() {
    let core = Core::with_document(Document::factory());
    let original = core.doc().pads[0].name.clone();
    core.edit(|doc| doc.rename_pad(0, "A"));
    core.edit(|doc| doc.rename_pad(0, "B"));
    core.set_view(|view| view.selected_pad = 20);
    assert!(core.can_undo() && !core.can_redo());
    assert!(core.undo());
    assert_eq!(core.doc().pads[0].name, "A");
    assert_eq!(core.doc().view.selected_pad, 20);
    assert!(core.take_state_dirty(), "undo changes the project");
    assert!(core.undo());
    assert_eq!(core.doc().pads[0].name, original);
    assert!(!core.undo() && !core.can_undo());
    assert!(core.redo());
    assert_eq!(core.doc().pads[0].name, "A");
    core.edit(|doc| doc.rename_pad(1, "X"));
    assert!(!core.can_redo(), "a new edit drops what could be redone");
    assert!(!core.redo());
    core.clear_history();
    assert!(!core.can_undo());
    assert_eq!(core.doc().pads[1].name, "X");
}

#[test]
fn a_gesture_makes_one_undo_step_however_many_edits_it_has() {
    let core = Core::with_document(Document::factory());
    let level = core.doc().pads[0].get("level");
    core.begin_gesture();
    core.end_gesture();
    assert!(!core.can_undo(), "a gesture without edits leaves nothing");
    core.begin_gesture();
    for i in 1..=10 {
        core.edit(|doc| doc.pads[0].set("level", -(i as f32)));
        core.begin_gesture();
    }
    core.end_gesture();
    core.edit(|doc| doc.pads[0].set("pan", 0.5));
    assert!(core.undo());
    assert_eq!(core.doc().pads[0].get("level"), -10.0);
    assert!(core.undo());
    assert_eq!(core.doc().pads[0].get("level"), level, "the whole drag at once");
    assert!(!core.can_undo());
}

#[test]
fn the_history_keeps_the_last_sixty_four_steps() {
    let core = Core::with_document(Document::factory());
    for i in 0..HISTORY + 10 {
        core.edit(|doc| doc.rename_pad(0, &format!("{i}")));
    }
    let mut steps = 0;
    while core.undo() {
        steps += 1;
    }
    assert_eq!(steps, HISTORY);
    assert_eq!(core.doc().pads[0].name, "9");
}

#[test]
fn loading_state_starts_a_new_history_and_refused_state_changes_nothing() {
    let a = Core::with_document(Document::factory());
    a.edit(|doc| doc.rename_pad(2, "Crack"));
    a.params.set(params::GLUE, 0.4);
    let saved = a.save_state();

    let b = Core::with_document(Document::empty());
    b.edit(|doc| doc.rename_pad(0, "here before"));
    b.take_state_dirty();
    b.take_key_names_changed();
    assert!(b.load_state(&saved).is_ok());
    assert!(b.doc().same_kit(&a.doc()));
    assert_eq!(b.params.get(params::GLUE), 0.4);
    assert!(!b.can_undo(), "the history of the project before is gone");
    assert!(!b.take_state_dirty(), "loading is not a change to the project");
    assert!(b.take_key_names_changed());
    assert_eq!(b.save_state(), saved);

    assert!(matches!(b.load_state(b"{\"format\":\"dsds.pads\",\"version\":99}"), Err(StateError::TooNew(99))));
    assert!(b.load_state(b"nonsense").is_err());
    assert_eq!(b.save_state(), saved, "untouched");
}

#[test]
fn kit_files_round_trip_and_loading_one_can_be_undone() {
    let dir = TempDir::new("kits");
    let core = Core::with_document(Document::factory());
    core.edit(|doc| {
        doc.rename_pad(0, "Saved kick");
        doc.base_key = 40;
    });
    let file = dir.path("mine.padskit");
    core.save_kit(&file).unwrap();
    assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 1, "no temporary file left");
    core.edit(|doc| {
        doc.clear_pad(0);
        doc.kit_name.clear();
    });
    core.set_view(|view| view.selected_pad = 33);
    core.load_kit(&file).unwrap();
    let doc = core.doc();
    assert_eq!((doc.pads[0].name.as_str(), doc.kit_name.as_str()), ("Saved kick", FACTORY));
    assert_eq!((doc.base_key, doc.view.selected_pad), (40, 33), "the keys and the view stay");
    assert!(core.undo());
    assert!(core.doc().pads[0].is_blank(), "loading a kit is one undo step");

    core.save_kit(&file).unwrap();
    core.edit(|doc| doc.rename_pad(5, "x"));
    core.load_kit(&file).unwrap();
    assert_eq!(core.doc().kit_name, "mine", "a kit without a name takes the file's");

    let before = core.doc();
    std::fs::write(dir.path("bad.padskit"), b"{\"format\":\"dsds.glitch\",\"version\":1}").unwrap();
    assert!(matches!(core.load_kit(&dir.path("bad.padskit")), Err(KitError::Format(StateError::Foreign))));
    assert!(matches!(core.load_kit(&dir.path("missing.padskit")), Err(KitError::Io(_))));
    assert!(matches!(core.save_kit(&dir.path("no/such/folder.padskit")), Err(KitError::Io(_))));
    assert_eq!(core.doc(), before);
}

#[test]
fn a_ready_made_kit_brings_its_room_and_bus_and_one_undo_brings_all_of_it_back() {
    let core = Core::new();
    let first = crate::params::bus_values(&pads_engine::kits::kits()[0].bus);
    let bus = |core: &Core| params::BUS.map(|i| core.params.get(i));
    assert_eq!(bus(&core), first, "a new instance has the bus of its kit");
    core.param_set(params::GLUE, 0.9);
    let mine = bus(&core);
    core.param_set(params::VOLUME, -9.0);
    let ready = pads_engine::kit_named("Break Room").unwrap();
    core.take_ready_kit(Some(&ready));
    assert_eq!((core.doc().kit_name.as_str(), core.doc().room), ("Break Room", ready.kit.room));
    assert_eq!(bus(&core), params::bus_values(&ready.bus));
    assert_eq!(core.params.get(params::VOLUME), -9.0);
    // An edit after it is a step of its own, which leaves the bus alone.
    core.edit(|d| d.pads[0].set("level", -3.0));
    core.param_set(params::ROOM, 0.77);
    assert!(core.undo());
    assert_eq!(core.params.get(params::ROOM), 0.77);
    assert!(core.undo());
    assert_eq!((core.doc().kit_name.as_str(), bus(&core)), (FACTORY, mine));
    assert!(core.redo());
    assert_eq!((core.doc().kit_name.as_str(), core.params.get(params::ROOM)), ("Break Room", 0.77));
    core.take_ready_kit(None);
    assert!(core.doc().pads.iter().all(|p| p.is_empty()));
    assert_eq!((core.doc().room, core.params.get(params::ROOM)), (ready.kit.room, 0.77), "an empty kit wants nothing of the room");
}

const FACTORY: &str = "Dry Seventies";

impl Core {
    fn take_pending_kit_for_test(&self) -> Option<Arc<Kit>> {
        lock(&self.pending_kit).take()
    }
}

// ---- keys -------------------------------------------------------------------------------------

#[test]
fn key_names_follow_the_kit_and_the_host_hears_when_they_change() {
    let core = Core::with_document(Document::factory());
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&calls);
    core.set_main_thread_notifier(Some(Box::new(move || {
        counter.fetch_add(1, Ordering::SeqCst);
    })));
    assert!(!core.take_key_names_changed());
    core.edit(|doc| doc.rename_pad(0, "Boom"));
    assert!(calls.load(Ordering::SeqCst) > 0, "the host is asked for its main thread");
    assert!(core.take_key_names_changed());
    assert_eq!(core.key_names()[0], (36, "Boom".to_owned()));
    core.edit(|doc| doc.set_pad_color(0, 3));
    assert!(!core.take_key_names_changed(), "a colour is no name");
    core.edit(|doc| doc.base_key = 48);
    assert!(core.take_key_names_changed());
    assert_eq!((core.base_key(), core.key_names()[0].0), (48, 48));
    core.edit(|doc| doc.init_pad_with_sound(40, "", kick()));
    assert_eq!(core.key_names().last().unwrap(), &(88, Model::Kick.name().to_owned()));
}

#[test]
fn host_notes_are_reported_for_the_editor_to_follow() {
    let core = Core::with_document(Document::factory());
    let mut player = Player::new(&core, SR, 256);
    assert_eq!(core.last_note(), None);
    player.key_on(&core, 38, 0.5);
    let hit = core.last_note().unwrap();
    assert_eq!((hit.pad, hit.serial), (2, 1));
    assert!((hit.velocity - 0.5).abs() < 0.01);
    player.key_on(&core, 38, 1.0);
    assert_eq!(core.last_note().unwrap().serial, 2, "the same pad again is a new hit");
    player.key_on(&core, 20, 1.0);
    assert_eq!(core.last_note().unwrap().serial, 2, "a key below the pads is no hit");
    core.press_pad(5, 1.0);
    render(&mut player, &core, 64);
    assert_eq!(core.last_note().unwrap().pad, 2, "only notes from the host count");
}

// ---- playing ----------------------------------------------------------------------------------

#[test]
fn the_pointer_holds_one_pad_at_a_time() {
    let core = Core::with_document(Document::factory());
    core.press_pointer(3, 0.8);
    assert_eq!(core.pointer_pad(), Some(3));
    core.press_pointer(5, 0.2);
    core.release_pointer();
    core.release_pointer();
    core.press_pointer(PADS, 1.0);
    assert_eq!(core.pointer_pad(), None);
    assert_eq!(
        commands(&core),
        [
            Command::NoteOn { pad: 3, velocity: 0.8 },
            Command::NoteOff(3),
            Command::NoteOn { pad: 5, velocity: 0.2 },
            Command::NoteOff(5)
        ]
    );
}

#[test]
fn the_mailbox_stays_bounded_while_nobody_empties_it() {
    let core = Core::with_document(Document::factory());
    for _ in 0..MAILBOX_LIMIT + 10 {
        core.press_pad(1, 0.5);
    }
    let out = commands(&core);
    assert!(out.len() <= MAILBOX_LIMIT);
    assert_eq!(out[..2], [Command::AllOff, Command::Audition(None)], "and nothing is left sounding");
    assert!(commands(&core).is_empty());
    core.press_pad(1, 0.5);
    let _ = core.snapshot();
    assert!(commands(&core).is_empty(), "a new audio processor does not get old notes");
}

#[test]
fn meters_keep_the_highest_levels_until_the_editor_reads_them() {
    let core = Core::with_document(Document::factory());
    let mut loud = Telemetry::default();
    loud.pads[3] = 0.8;
    loud.peak = [0.5, 0.25];
    loud.voices = 4;
    let mut quiet = Telemetry::default();
    quiet.pads[3] = 0.1;
    quiet.pads[7] = 0.3;
    quiet.voices = 2;
    core.store_telemetry(loud);
    core.store_telemetry(quiet);
    let m = core.meters();
    assert_eq!((m.pads[3], m.pads[7], m.peak, m.voices), (0.8, 0.3, [0.5, 0.25], 2));
    assert_eq!(core.telemetry.load(), quiet);
    let again = core.meters();
    assert_eq!((again.pads[3], again.peak, again.voices), (0.0, [0.0, 0.0], 2));
}

// ---- samples ----------------------------------------------------------------------------------

#[test]
fn a_dropped_file_loads_in_the_background_then_plays_exactly() {
    let dir = TempDir::new("plays");
    let audio = tone(6000);
    let file = dir.wav("tone", &[audio.clone()]);
    let core = plain(Document::empty());
    let mut player = Player::new(&core, SR, 256);
    assert_eq!(core.drop_files(4, &[file.clone()], DropAs::Pads), 1);
    assert!(matches!(core.sample_status(&file), Some(SampleStatus::Loading) | Some(SampleStatus::Ready { .. })));
    settle(&core);
    let status = core.sample_status(&file).unwrap();
    assert_eq!(status.data().unwrap().frames(), 6000);
    core.press_pad(4, 1.0);
    let out = render(&mut player, &core, 8000);
    assert_eq!(out[0][..6000], audio[..], "left, bit for bit");
    assert_eq!(out[1][..6000], audio[..], "right, bit for bit");
    assert!(out[0][6000..].iter().all(|v| *v == 0.0));
}

#[test]
fn a_missing_file_is_a_silent_layer_with_a_reason() {
    let dir = TempDir::new("missing");
    let file = dir.path("gone.wav");
    let core = plain(Document::empty());
    let mut player = Player::new(&core, SR, 256);
    core.edit(|doc| doc.add_layer(0, LayerDoc::file(&file)));
    settle(&core);
    let Some(SampleStatus::Failed(why)) = core.sample_status(&file) else { panic!("{:?}", core.sample_status(&file)) };
    assert!(!why.is_empty());
    core.press_pad(0, 1.0);
    assert_eq!(peak(&render(&mut player, &core, 1024)), 0.0);

    // The file turns up after all.
    write_wav(&file, &[tone(500)]);
    core.reload_sample(&file);
    settle(&core);
    assert!(core.sample_status(&file).unwrap().is_ready());
    core.press_pad(0, 1.0);
    assert!(peak(&render(&mut player, &core, 1024)) > 0.1);
    assert!(core.sample_status(Path::new("/never/used.wav")).is_none());
}

#[test]
fn a_folder_dropped_on_a_pad_brings_its_audio_files_in_name_order() {
    let dir = TempDir::new("folder");
    dir.wav("b", &[tone(100)]);
    dir.wav("a", &[tone(100)]);
    std::fs::write(dir.path("notes.txt"), "not audio").unwrap();
    let core = Core::with_document(Document::empty());
    assert_eq!(core.drop_files(10, &[dir.0.clone()], DropAs::Pads), 2);
    let doc = core.doc();
    assert_eq!((doc.label(10), doc.label(11)), ("a".to_owned(), "b".to_owned()));
    assert!(core.undo());
    assert!(core.doc().pads[10].is_empty(), "the whole drop is one step");
    settle(&core);
}

#[test]
fn a_sample_stays_while_undo_can_bring_it_back_and_is_freed_once_nobody_holds_it() {
    let dir = TempDir::new("graveyard");
    let file = dir.wav("hit", &[tone(4800)]);
    let core = plain(Document::empty());
    let mut player = Player::new(&core, SR, 256);
    core.edit(|doc| doc.add_layer(0, LayerDoc::file(&file)));
    settle(&core);
    let weak = Arc::downgrade(core.sample_status(&file).unwrap().data().unwrap());

    // Playing: the audio thread's kit and voice hold the sample.
    core.press_pad(0, 1.0);
    render(&mut player, &core, 256);

    core.edit(|doc| doc.clear_pad(0));
    assert!(core.sample_status(&file).is_some(), "undo still needs it");
    core.clear_history();
    assert!(core.sample_status(&file).is_none(), "nothing needs it any more");
    core.collect_garbage();
    assert!(weak.upgrade().is_some(), "but the audio thread still plays it");
    assert_eq!(core.graveyard.len(), 1);

    // The audio thread takes the new kit; the voice plays out.
    render(&mut player, &core, 256);
    core.collect_garbage();
    assert!(weak.upgrade().is_some(), "the voice still plays it");
    render(&mut player, &core, 8192);
    core.collect_garbage();
    assert!(weak.upgrade().is_none(), "freed, on this thread");
    assert_eq!(core.graveyard.len(), 0);
}

#[test]
fn the_graveyard_holds_each_sample_once() {
    let graveyard = Graveyard::default();
    let data = Arc::new(SampleData::new(vec![vec![0.0; 10]], SR));
    let weak = Arc::downgrade(&data);
    graveyard.bury(&data);
    graveyard.bury(&data);
    assert_eq!(graveyard.len(), 1);
    graveyard.collect();
    assert!(weak.upgrade().is_some(), "still held outside");
    drop(data);
    graveyard.collect();
    assert!(weak.upgrade().is_none());
}

#[test]
fn audition_plays_a_file_and_stops() {
    let dir = TempDir::new("audition");
    let audio: Vec<f32> = (0..SR as usize).map(|i| (0.5 * (i as f64 * 0.03).sin()) as f32).collect();
    let file = dir.wav("long", &[audio]);
    let core = plain(Document::empty());
    let mut player = Player::new(&core, SR, 256);
    core.audition(&file);
    let end = Instant::now() + Duration::from_secs(10);
    while peak(&render(&mut player, &core, 256)) == 0.0 {
        assert!(Instant::now() < end, "the audition never started");
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(core.sample_status(&file).is_none(), "auditioning does not put the file in the kit");
    core.stop_audition();
    render(&mut player, &core, 4800);
    assert_eq!(peak(&render(&mut player, &core, 1024)), 0.0, "stopped");

    // A file the kit has is played from the kit's copy.
    core.edit(|doc| doc.add_layer(0, LayerDoc::file(&file)));
    settle(&core);
    core.audition(&file);
    let kit_copy = core.sample_status(&file).unwrap().data().unwrap().clone();
    assert!(lock(&core.audition).as_ref().is_some_and(|(_, d)| Arc::ptr_eq(d, &kit_copy)));
    assert!(peak(&render(&mut player, &core, 256)) > 0.0);
    core.shutdown();
}

#[test]
fn transients_are_found_in_the_background_and_remembered() {
    let dir = TempDir::new("slices");
    let mut audio = vec![0.0f32; 2 * SR as usize];
    let mut seed = 1u32;
    let hits = [9_600, 28_800, 52_800, 72_000];
    for at in hits {
        for (i, v) in audio[at..].iter_mut().take(2400).enumerate() {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = (seed >> 8) as f32 / (1 << 24) as f32 * 2.0 - 1.0;
            *v += 0.8 * noise * (-(i as f32) / 300.0).exp();
        }
    }
    let file = dir.wav("loop", &[audio]);
    let core = Core::with_document(Document::empty());
    assert_eq!(core.transients(&file, 0.5), None, "not in the kit");
    core.edit(|doc| doc.add_layer(0, LayerDoc::file(&file)));
    settle(&core);
    let revision = core.revision();
    assert_eq!(core.transients(&file, 0.5), None, "being worked out");
    settle(&core);
    assert!(core.revision() > revision, "the editor is told");
    let cuts = core.transients(&file, 0.5).unwrap();
    assert_eq!(cuts.len(), 1 + hits.len(), "{cuts:?}");
    for (cut, hit) in cuts[1..].iter().zip(hits) {
        assert!(*cut <= hit && cut + 200 >= hit, "{cut} for a hit at {hit}");
    }
    assert_eq!(core.transients(&file, 0.504), Some(cuts.clone()), "the same sensitivity, to the percent");
    assert_eq!(core.grid(&file, 0, u32::MAX, 4).unwrap(), [0, 24_000, 48_000, 72_000]);
    assert_eq!(core.grid(&file, 1000, 9000, 4).unwrap(), [1000, 3000, 5000, 7000], "a layer's region");
    assert_eq!(core.grid(&file, 90_000, u32::MAX, 3).unwrap(), [90_000, 92_000, 94_000], "to the end of the file");
    assert!(core.guess_bpm(&file).is_some_and(|bpm| (bpm - 120.0).abs() < 0.01), "one bar at 120");
    assert_eq!(core.grid(Path::new("/nope.wav"), 0, u32::MAX, 4), None);
}

#[test]
fn synth_previews_are_drawn_in_the_background_for_the_latest_sound_and_remembered() {
    let core = Core::with_document(Document::empty());
    let kick = Sound::new(Model::Kick);
    let longer = kick.with("decay", 1.5);
    let revision = core.revision();
    assert_eq!(core.synth_preview(&kick), None, "being drawn");
    assert_eq!(core.synth_preview(&longer), None, "a newer sound replaces the request");
    settle(&core);
    assert!(core.revision() > revision, "the editor is told");
    let drawn = core.synth_preview(&longer).expect("the latest sound is drawn");
    assert_eq!(drawn.sound, longer);
    assert!(Arc::ptr_eq(&drawn, &core.synth_preview(&longer).unwrap()), "and remembered");
    assert!(lock(&core.previews).done.len() <= 2 && !lock(&core.previews).busy);
}

#[test]
fn shutting_down_stops_between_files_waits_for_the_threads_and_forgets_the_callbacks() {
    let dir = TempDir::new("shutdown");
    let files: Vec<PathBuf> = (0..8).map(|i| dir.wav(&format!("f{i}"), &[tone(480_000), tone(480_000)])).collect();
    let core = Core::with_document(Document::empty());
    let woken = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&woken);
    core.set_waker(Some(Box::new(move || {
        counter.fetch_add(1, Ordering::SeqCst);
    })));
    core.drop_files(0, &files, DropAs::Layers);
    core.audition(&dir.wav("heard", &[tone(480_000)]));
    core.shutdown();
    assert_eq!(Arc::weak_count(&core), 1, "no background thread is left holding the core");
    assert!(files.iter().any(|f| core.sample_status(f).is_some_and(|s| s.is_loading())), "the files after the one in hand wait");
    let after = woken.load(Ordering::SeqCst);
    core.edit(|doc| doc.rename_pad(0, "later"));
    core.audition(&files[0]);
    assert_eq!(woken.load(Ordering::SeqCst), after, "no callback after shutdown");
    assert!(lock(&core.workers).is_empty(), "and no new work");
}

mod background;
