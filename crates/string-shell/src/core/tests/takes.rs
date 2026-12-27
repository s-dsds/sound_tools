use super::*;
use string_engine::factory_take;

fn sound(core: &Core) -> Patch {
    core.patch()
}

#[test]
fn another_take_is_one_step_and_the_sound_no_more_modified_than_before() {
    for kind in Kind::INSTRUMENTS {
        let dir = TempDir::new();
        let core = dir.core_of(kind);
        core.load_preset(&PresetId::Factory(3)).unwrap();
        let before = sound(&core);
        assert_eq!(core.take(), Some(0));
        assert!(!core.set_take(0) && !core.set_take(9), "there is nothing to go to");
        assert!(core.set_take(1));
        assert_eq!((core.take(), core.undo_label()), (Some(1), Some("Take")));
        assert_eq!(sound(&core), *factory_take(kind, 3, 1), "{kind:?}");
        assert!(!core.is_modified());
        assert_eq!(core.preset(), Some(PresetId::Factory(3)));
        core.undo();
        assert_eq!(sound(&core), before);
        assert!(!core.is_modified());
        core.redo();
        assert_eq!(core.take(), Some(1));
    }
}

#[test]
fn what_was_turned_by_hand_stays_turned_in_the_other_take() {
    let dir = TempDir::new();
    let core = dir.core();
    core.load_preset(&PresetId::Factory(2)).unwrap();
    core.param_set(TIME, 77.0);
    assert!(core.set_take(1));
    assert_eq!(core.params.get(TIME), 77.0);
    assert!(core.is_modified());
    core.param_set(TIME, f64::from(factory_take(KIND, 2, 1).values[TIME]));
    assert!(!core.is_modified(), "it is measured by the sound in this take");
}

#[test]
fn who_likes_a_take_stays_in_it_from_sound_to_sound() {
    let dir = TempDir::new();
    let core = dir.core();
    core.set_take(1);
    core.next_preset();
    assert_eq!(core.take(), Some(1));
    core.load_preset(&PresetId::Factory(5)).unwrap();
    assert_eq!(core.take(), Some(1));
    core.init();
    assert_eq!((core.take(), core.is_modified()), (Some(1), false));
}

#[test]
fn a_sound_of_ones_own_comes_as_it_was_saved_and_says_nothing_about_the_next() {
    let dir = TempDir::new();
    let core = dir.core();
    core.load_preset(&PresetId::Factory(4)).unwrap();
    let mine = core.save_preset("Mine", "Own").unwrap();
    core.load_preset(&PresetId::Factory(4)).unwrap();
    core.set_take(1);
    core.load_preset(&mine).unwrap();
    assert_eq!(core.take(), Some(0), "as it was saved");
    core.load_preset(&PresetId::Factory(5)).unwrap();
    assert_eq!(core.take(), Some(1), "as it is liked");
    // The file says something else then: that can be saved.
    core.load_preset(&mine).unwrap();
    assert!(core.set_take(1) && core.is_modified());
}

#[test]
fn a_project_comes_back_in_its_take_and_an_effect_has_none() {
    let dir = TempDir::new();
    let core = dir.core();
    core.load_preset(&PresetId::Factory(6)).unwrap();
    core.set_take(1);
    let state = core.save_state();
    let other = dir.core();
    other.load_state(&state).unwrap();
    assert_eq!((other.take(), other.is_modified()), (Some(1), false));
    other.next_preset();
    assert_eq!(other.take(), Some(1));
    let effect = dir.core_of(Kind::Dubwise);
    assert_eq!((effect.take(), effect.set_take(1)), (None, false));
}

#[test]
fn a_factory_sound_can_be_asked_for_in_a_take_as_one_step() {
    let dir = TempDir::new();
    let core = dir.core();
    let before = sound(&core);
    core.load_take(4, 1).unwrap();
    assert_eq!(sound(&core), *factory_take(KIND, 4, 1));
    assert_eq!((core.preset(), core.is_modified(), core.take_state_dirty()), (Some(PresetId::Factory(4)), false, true));
    core.load_preset(&PresetId::Factory(5)).unwrap();
    assert_eq!(core.take(), Some(1), "one is in that take now");
    core.undo();
    core.undo();
    assert_eq!((sound(&core), core.can_undo()), (before.clone(), false));
    let count = factory_patches(KIND).len();
    assert!(core.load_take(count, 0).is_err() && core.load_take(0, KIND.takes().len()).is_err());
    assert_eq!((sound(&core), core.can_undo()), (before, false));
}
