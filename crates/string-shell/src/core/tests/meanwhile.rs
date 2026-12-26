//! What happens while something else is under way: automation, saving, loading; and what files and
//! hosts may bring along.

use super::*;

#[test]
fn shutting_down_does_not_wait_for_a_large_folder() {
    let dir = TempDir::new();
    let folder = dir.0.join("presets");
    std::fs::create_dir_all(&folder).unwrap();
    let mut big = init().to_json();
    big.push_str(&" ".repeat(2_000_000));
    std::fs::write(folder.join("0.roots"), big).unwrap();
    for i in 1..1500 {
        std::os::unix::fs::symlink(folder.join("0.roots"), folder.join(format!("{i}.roots"))).unwrap();
    }
    let core = Core::with_folder(KIND, Some(folder));
    std::thread::sleep(Duration::from_millis(20));
    let start = Instant::now();
    core.shutdown();
    assert!(start.elapsed() < Duration::from_millis(200), "{:?}", start.elapsed());
}

#[test]
fn a_copy_of_the_sound_is_never_a_mix_of_two() {
    let core = core();
    let sounds: Vec<Patch> = (0..4)
        .map(|k| {
            let mut patch = Patch::named(KIND, &format!("{k}"), "Test");
            patch.set_board(&string_engine::rigs::rigs()[k].board);
            for &i in string_engine::params::exposed(KIND) {
                if string_engine::rig::names::in_use(&patch.rig, KIND, i) {
                    patch.values[i] = table(KIND)[i].spec.from_normalized(k as f32 / 3.0);
                }
            }
            patch.grooves = [groove(k); 8];
            patch
        })
        .collect();
    core.load_patch(sounds[0].clone());
    let mut engine = Shelf::default();
    core.attach(48_000.0, |patch| engine.rig = Some(patch.rig));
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
    let end = Instant::now() + Duration::from_millis(1500);
    let (mut mixed, mut taken, mut sheet) = (0, 0, Sheet::new());
    while Instant::now() < end {
        let got = core.patch();
        let k: usize = got.name.parse().unwrap();
        mixed += usize::from(got.values != sounds[k].values);
        // And the audio thread's copy, with the devices of the engine.
        if core.refresh(&mut sheet, &mut engine) != News::Later {
            let k = (0..4).find(|k| sheet.grooves[0].steps[*k].on).unwrap();
            mixed += usize::from(sheet.values != sounds[k].values || engine.rig != Some(sounds[k].rig));
            taken += 1;
        }
    }
    stop.store(true, Ordering::Relaxed);
    loader.join().unwrap();
    assert_eq!(mixed, 0, "of {taken}");
    assert!(taken > 20, "{taken}");
}

#[test]
fn automation_that_arrives_during_an_edit_stays() {
    let core = core();
    core.edit(|p| {
        p.grooves[0] = groove(0);
        p.values[PLACE] = 0.5;
        core.params.set(TIME, 1500.0); // the audio thread, meanwhile
    });
    assert_eq!((core.params.get(TIME), core.params.get(PLACE)), (1500.0, 0.5));
    core.undo();
    assert_eq!((core.params.get(TIME), core.params.get(PLACE)), (1500.0, start(PLACE)), "it is no part of the step either");
}

#[test]
fn what_changed_while_a_preset_was_written_shows_as_modified() {
    let dir = TempDir::new();
    let core = dir.core();
    let (written, sound) = core.snapshot();
    core.params.set(TIME, 1500.0);
    core.edit(|p| p.grooves[0] = groove(0));
    core.mark_saved(PresetId::User("x".into()), written, sound);
    assert!(core.is_modified());
    core.edit(|p| p.grooves[0] = Groove::empty());
    assert!(core.is_modified());
    core.params.set(TIME, start(TIME));
    assert!(!core.is_modified());
    // Another sound by now: it is not the one that was saved.
    let (written, sound) = core.snapshot();
    core.next_preset();
    let id = core.preset();
    core.mark_saved(PresetId::User("y".into()), written, sound);
    assert_eq!(core.preset(), id);
    core.shutdown();
}

#[test]
fn names_in_files_are_kept_short() {
    let dir = TempDir::new();
    let folder = dir.0.join("presets");
    std::fs::create_dir_all(&folder).unwrap();
    let mut patch = init();
    (patch.name, patch.category) = ("n".repeat(100_000), "c\n".repeat(100_000));
    std::fs::write(folder.join("a.roots"), patch.to_json()).unwrap();
    let core = dir.core();
    let list = core.presets();
    let listed = list.last().unwrap();
    assert!(listed.is_user() && listed.name.len() == 48 && listed.category == "c".repeat(48));
    core.load_preset(&listed.id).unwrap();
    let doc = core.doc();
    assert_eq!((&doc.name, &doc.category), (&listed.name, &listed.category));
    core.shutdown();
}

#[test]
fn opening_a_project_does_not_mark_it_changed() {
    let core = core();
    core.param_set(PLACE, 0.4);
    core.edit(|p| p.name = "x".into());
    core.load_state(init().to_json().as_bytes()).unwrap();
    assert!(!core.take_state_dirty());
    core.load_patch(Patch::named(KIND, "Other", "Test"));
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
    assert_eq!(left, ["Same.roots"]);
    cores.iter().for_each(|core| core.shutdown());
}
