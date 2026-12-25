//! What happens while something else is under way: background work, automation, saving, loading;
//! and what files and hosts may bring along.

use super::*;

/// A mono 16-bit WAV of `seconds` seconds that takes no room on the disk: a tone, then silence.
fn long_wav(dir: &TempDir, seconds: u64) -> PathBuf {
    let tone: Vec<f32> = (0..48_001).map(|i| 0.6 * (i as f32 * 0.0072).sin()).collect();
    let path = dir.wav("long.wav", &tone);
    let bytes = 2 * 48_000 * seconds;
    let mut file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
    use std::io::{Seek, SeekFrom, Write};
    for (at, size) in [(4, 36 + bytes), (40, bytes)] {
        file.seek(SeekFrom::Start(at)).unwrap();
        file.write_all(&(size as u32).to_le_bytes()).unwrap();
    }
    file.set_len(44 + bytes).unwrap();
    path
}

#[test]
fn an_import_that_comes_too_late_leaves_the_new_sound_alone() {
    let dir = TempDir::new();
    let core = dir.core();
    let file = long_wav(&dir, 10);
    core.import_table(1, &file);
    core.load_patch(Patch::named("Other", "Test"));
    let other = core.patch();
    wait(|| core.task().is_none());
    assert_eq!(core.patch(), other);
    let notice = core.take_notice().unwrap().text;
    assert!(notice.contains("dropped"), "{notice}");
    // A project: what waits is forgotten, what runs is dropped.
    core.import_table(1, &file);
    core.import_table(2, &file);
    core.load_state(Patch::init().to_json().as_bytes()).unwrap();
    wait(|| core.task().is_none());
    assert_eq!(core.patch(), Patch::init());
    assert!(!core.can_undo());
    core.shutdown();
}

#[test]
fn an_import_that_ends_during_a_drag_is_a_step_of_its_own() {
    let dir = TempDir::new();
    let core = dir.core();
    core.import_table(1, &long_wav(&dir, 10));
    core.param_edit(POS, Edit::Begin);
    core.param_edit(POS, Edit::Value(0.7));
    wait(|| core.task().is_none());
    let imported = |core: &Core| matches!(core.doc().tables[1], TableRef::User(_));
    assert!(imported(&core), "{:?}", core.take_notice());
    core.param_edit(POS, Edit::Value(0.8));
    core.param_edit(POS, Edit::Value(0.9));
    core.param_edit(POS, Edit::End);
    assert!(core.undo());
    assert_eq!((core.params.get(POS), imported(&core)), (0.7f64, true), "the rest of the drag");
    assert!(core.undo());
    assert_eq!((core.params.get(POS), imported(&core)), (0.7, false), "the import");
    assert!(core.undo());
    assert_eq!((core.patch(), core.can_undo()), (Patch::init(), false), "the start of the drag");
    core.shutdown();
}

#[test]
fn saving_or_deleting_the_preset_does_not_stop_a_resampling() {
    for delete in [false, true] {
        let dir = TempDir::new();
        let core = dir.core();
        let id = core.save_preset("Mine", "x").unwrap();
        core.resample();
        if delete {
            core.delete_preset(&id).unwrap();
        } else {
            core.save_preset("Mine too", "x").unwrap();
        }
        wait(|| core.task().is_none());
        assert_eq!(core.take_notice(), None);
        assert!(core.doc().name.ends_with("resampled"), "{}", core.doc().name);
        core.shutdown();
    }
}

#[test]
fn shutting_down_does_not_wait_for_long_work() {
    let limit = Duration::from_millis(200);
    let soon = |core: &Core, what: &str| {
        std::thread::sleep(Duration::from_millis(20));
        let start = Instant::now();
        core.shutdown();
        println!("{what}: {:?}", start.elapsed());
        assert!(start.elapsed() < limit, "{what}: {:?}", start.elapsed());
    };
    let core = core();
    core.load_patch(factory_patches()[5].clone());
    core.settle();
    core.resample();
    soon(&core, "resampling");

    let dir = TempDir::new();
    let core = dir.core();
    core.import_table(0, &long_wav(&dir, 1500));
    soon(&core, "importing 25 minutes");

    let folder = dir.0.join("presets");
    std::fs::create_dir_all(&folder).unwrap();
    let samples: Vec<f32> = (0..256 * wavetable::FRAME).map(|i| ((i * 7919) % 65536) as f32 / 65536.0 - 0.5).collect();
    let mut big = Patch::init();
    big.tables[0] = TableRef::User(Arc::new(UserTable { name: "t".into(), samples }));
    big.sanitize();
    std::fs::write(folder.join("0.growl"), big.to_json()).unwrap();
    for i in 1..1000 {
        std::os::unix::fs::symlink(folder.join("0.growl"), folder.join(format!("{i}.growl"))).unwrap();
    }
    soon(&Core::with_folder(Some(folder)), "reading 1000 big presets");
}

#[test]
fn a_copy_of_the_sound_is_never_a_mix_of_two() {
    let core = core();
    let sounds: Vec<Patch> = (0..4)
        .map(|k| {
            let mut patch = Patch::named(&format!("{k}"), "Test");
            for i in 0..PARAMS {
                patch.values[i] = bass_engine::params::table()[i].spec.from_normalized(k as f32 / 3.0);
            }
            patch
        })
        .collect();
    core.load_patch(sounds[0].clone());
    let stop = Arc::new(AtomicBool::new(false));
    let loader = {
        let (core, stop, sounds) = (Arc::clone(&core), Arc::clone(&stop), sounds.clone());
        std::thread::spawn(move || {
            let mut pause = 1;
            for sound in sounds.iter().cycle() {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                core.load_patch(sound.clone());
                // Uneven pauses, so the reader gets in at every moment.
                pause = (pause * 7919 + 13) % 3001;
                (0..pause).for_each(|_| std::hint::spin_loop());
            }
        })
    };
    let end = Instant::now() + Duration::from_millis(1000);
    let mut mixed = 0;
    while Instant::now() < end {
        let got = core.patch();
        let k: usize = got.name.parse().unwrap();
        mixed += usize::from(got.values != sounds[k].values);
    }
    stop.store(true, Ordering::Relaxed);
    loader.join().unwrap();
    assert_eq!(mixed, 0);
}

#[test]
fn automation_that_arrives_during_an_edit_stays() {
    let core = core();
    core.edit(|p| {
        p.steps.0[0] = 0.3;
        p.values[POS] = 0.5;
        core.params.set(CUTOFF, 5000.0); // the audio thread, meanwhile
    });
    assert_eq!((core.params.get(CUTOFF), core.params.get(POS)), (5000.0, 0.5));
    core.undo();
    assert_eq!((core.params.get(CUTOFF), core.params.get(POS)), (5000.0, 0.0), "it is no part of the step either");
}

#[test]
fn what_changed_while_a_preset_was_written_shows_as_modified() {
    let dir = TempDir::new();
    let core = dir.core();
    let (written, sound) = core.snapshot();
    core.params.set(CUTOFF, 5000.0);
    core.edit(|p| p.steps.0[0] = 0.77);
    core.mark_saved(PresetId::User("x".into()), written, sound);
    assert!(core.is_modified());
    core.edit(|p| p.steps.0[0] = Patch::init().steps.0[0]);
    assert!(core.is_modified());
    core.params.set(CUTOFF, f64::from(Patch::init().values[CUTOFF]));
    assert!(!core.is_modified());
    // Another sound by now: it is not the one that was saved.
    let (written, sound) = core.snapshot();
    core.next_preset();
    let id = core.preset();
    core.mark_saved(PresetId::User("y".into()), written, sound);
    assert_eq!(core.preset(), id);
}

#[test]
fn names_in_files_are_kept_short() {
    let dir = TempDir::new();
    let folder = dir.0.join("presets");
    std::fs::create_dir_all(&folder).unwrap();
    let mut patch = Patch::init();
    (patch.name, patch.category) = ("n".repeat(100_000), "c\n".repeat(100_000));
    let TableRef::User(table) = sine_table("t", 1.0) else { panic!() };
    patch.tables[0] = TableRef::User(Arc::new(UserTable { name: "t".repeat(100_000), samples: table.samples.clone() }));
    std::fs::write(folder.join("a.growl"), patch.to_json()).unwrap();
    let core = dir.core();
    let list = core.presets();
    let listed = list.last().unwrap();
    assert!(listed.is_user() && listed.name.len() == 48 && listed.category == "c".repeat(48));
    core.load_preset(&listed.id).unwrap();
    let doc = core.doc();
    assert_eq!((&doc.name, &doc.category), (&listed.name, &listed.category));
    let TableRef::User(table) = &doc.tables[0] else { panic!() };
    assert_eq!(table.name.len(), 48);
    core.shutdown();
}

#[test]
fn opening_a_project_does_not_mark_it_changed() {
    let core = core();
    core.param_set(POS, 0.4);
    core.edit(|p| p.name = "x".into());
    core.load_state(factory_patches()[2].to_json().as_bytes()).unwrap();
    assert!(!core.take_state_dirty());
    core.init();
    assert!(core.take_state_dirty(), "loading a preset does");
}

#[test]
fn asking_and_saving_agree_on_a_name() {
    let dir = TempDir::new();
    let core = dir.core();
    let long = "l".repeat(100);
    for name in ["", "a\nb", " x ", &long] {
        assert!(!core.preset_exists(name), "{name:?}");
        let id = core.save_preset(name, "").unwrap();
        assert!(core.preset_exists(name), "{name:?}");
        assert_eq!(core.save_preset(name, "").unwrap(), id);
    }
    assert!(core.preset_exists("Untitled"));
    core.shutdown();
}

#[test]
fn a_pitch_wheel_held_with_the_mouse_springs_back_with_it() {
    let core = core();
    let sent = |core: &Core| {
        let mut out = Vec::with_capacity(MAILBOX_LIMIT + 8);
        core.take_commands(&mut out);
        out
    };
    core.pitch_bend(0.5);
    core.release_pointer();
    core.release_pointer();
    assert_eq!(sent(&core), [Command::Bend(0.5), Command::Bend(0.0)]);
    core.pitch_bend(0.5);
    core.pitch_bend(0.0);
    core.release_pointer();
    assert_eq!(sent(&core), [Command::Bend(0.5), Command::Bend(0.0)], "it is back already");
}

#[test]
fn two_instances_can_save_the_same_preset_at_once() {
    let dir = TempDir::new();
    let cores = [dir.core(), dir.core()];
    let failed: Vec<PresetError> = std::thread::scope(|s| {
        let save = |core: &Core| (0..150).filter_map(|_| core.save_preset("Same", "X").err()).collect::<Vec<_>>();
        let savers = cores.each_ref().map(|core| s.spawn(move || save(core)));
        savers.into_iter().flat_map(|saver| saver.join().unwrap()).collect()
    });
    assert!(failed.is_empty(), "{} of 300 failed, the first with: {}", failed.len(), failed[0]);
    let left: Vec<_> = std::fs::read_dir(dir.0.join("presets")).unwrap().flatten().map(|f| f.file_name()).collect();
    assert_eq!(left, ["Same.growl"]);
    cores.iter().for_each(|core| core.shutdown());
}
