//! Presets, and the state a project keeps.

use super::*;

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
    for kind in Kind::INSTRUMENTS {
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
    let folders: Vec<_> = Kind::INSTRUMENTS.iter().filter_map(|k| user_folder(*k)).collect();
    for (folder, kind) in folders.iter().zip(Kind::INSTRUMENTS) {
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

#[test]
fn a_host_that_lists_the_presets_hears_of_another_list_and_of_nothing_else() {
    let dir = TempDir::new();
    let core = dir.core();
    let asked = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&asked);
    core.set_main_thread_notifier(Some(Box::new(move || {
        count.fetch_add(1, Ordering::SeqCst);
    })));
    assert!(!core.take_presets_changed(), "the folder is empty");
    let id = core.save_preset("Mine", "Own").unwrap();
    assert!(core.take_presets_changed() && !core.take_presets_changed());
    assert!(asked.load(Ordering::SeqCst) > 0, "the main thread is called for it");
    core.save_preset("Mine", "Own").unwrap();
    core.rescan_presets();
    wait(|| !core.is_scanning());
    core.load_preset(&PresetId::Factory(2)).unwrap();
    assert!(!core.take_presets_changed(), "it is the same list");
    core.delete_preset(&id).unwrap();
    assert!(core.take_presets_changed());
    core.shutdown();
}
