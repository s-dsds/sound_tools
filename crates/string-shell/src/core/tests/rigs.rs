//! The rig as a part of the sound: edited, undone, saved, and handed to the engine.

use super::*;
use string_engine::params::box_at;
use string_engine::rig::{names, End, Grip, Handle, BOXES, KNOBS};
use string_engine::rigs;

/// A rig that is unlike the one a new sound has.
fn a_rig() -> string_engine::Board {
    rigs::rigs()[0].board
}

/// How many boxes a rig has.
fn boxes(core: &Core) -> usize {
    core.doc().rig.boxes.iter().flatten().count()
}

#[test]
fn a_state_and_a_preset_bring_back_the_rig_with_its_knobs() {
    let dir = TempDir::new();
    // One of them is a plain cable.
    for (i, preset) in rigs::rigs().iter().filter(|r| r.board.rig.device(0).is_some()).enumerate() {
        let a = dir.core();
        a.edit_rig("Rig", |board| {
            *board = preset.board;
            board.rig.hands[0] = Some(Grip { on: Handle::Knob { place: 0, knob: 0 }, to: 0.75 });
            let cable = board.rig.cables.iter_mut().flatten().next().unwrap();
            cable.gain = 0.37;
        });
        a.param_set(box_at(0, 0), 0.0);
        // One that turns smoothly: a list is written down as what it stands at.
        let rig = a.doc().rig;
        let smooth = (0..BOXES).flat_map(|p| (1..=KNOBS).map(move |k| box_at(p, k)));
        let mut smooth = smooth.filter(|i| names::in_use(&rig, KIND, *i) && names::positions(&rig, KIND, *i).is_none());
        a.param_set(smooth.next().unwrap(), 0.625);
        let b = core();
        b.load_state(&a.save_state()).unwrap();
        assert_eq!(b.board(), a.board(), "{}", preset.name());
        assert_eq!(b.patch(), a.patch());
        assert_eq!((b.params.get(box_at(0, 0)), b.doc().rig.hands[0].unwrap().to), (0.0, 0.75));
        if i == 0 {
            let id = a.save_preset("Rigged", "Test").unwrap();
            let c = dir.core();
            c.load_preset(&id).unwrap();
            assert_eq!((c.board(), c.is_modified()), (a.board(), false));
            c.edit_rig("Remove box", |board| board.rig.remove(0));
            assert!(c.is_modified());
            c.shutdown();
        }
        a.shutdown();
    }
}

#[test]
fn an_edit_of_the_rig_is_one_undo_step_that_says_what_it_was() {
    let core = core();
    let before = core.patch();
    assert_eq!((core.undo_label(), core.redo_label()), (None, None));
    core.edit_rig("Another rig", |board| *board = a_rig());
    let rigged = core.patch();
    core.edit_rig("Remove box", |board| board.rig.remove(1));
    assert_eq!((boxes(&core), core.undo_label()), (rigged.rig.boxes.iter().flatten().count() - 1, Some("Remove box")));
    core.undo();
    assert_eq!(core.patch(), rigged);
    assert_eq!((core.undo_label(), core.redo_label()), (Some("Another rig"), Some("Remove box")));
    core.undo();
    assert_eq!(core.patch(), before);
    assert!(!core.can_undo() && !core.is_modified());
    core.redo();
    assert_eq!(core.patch(), rigged);
    core.param_set(PLACE, 0.77);
    assert_eq!(core.undo_label(), None, "nobody says what turning a knob is");
}

#[test]
fn an_exchanged_box_gets_its_knobs_back_with_an_undo() {
    let core = core();
    core.edit_rig("", |board| *board = a_rig());
    for knob in 0..=2 {
        core.param_set(box_at(0, knob), 1.0);
    }
    let before = core.patch();
    let other = if before.rig.device(0).unwrap().key == "tape_echo" { "spring" } else { "tape_echo" };
    core.edit_rig("Exchange", |board| assert!(board.exchange(0, other)));
    let after = core.patch();
    assert!(after.rig.device(0).unwrap().key == other && after.values != before.values);
    // Even if somebody turned the knobs of the new one to where those of the old one were.
    for i in 0..=8 {
        core.params.set(box_at(0, i), f64::from(before.values[box_at(0, i)]));
    }
    core.undo();
    assert_eq!(core.patch(), before);
    core.redo();
    assert_eq!(core.patch().rig, after.rig);
}

#[test]
fn what_makes_no_sense_in_a_rig_is_cleared_away() {
    let core = core();
    core.edit_rig("", |board| {
        *board = a_rig();
        board.rig.remove(0);
        let cable = board.rig.cables.iter_mut().find(|c| c.is_none()).unwrap();
        *cable = Some(string_engine::rig::Cable { from: End::Box(0), to: End::Box(200), gain: f32::NAN });
        board.rig.hands[1] = Some(Grip { on: Handle::Knob { place: 0, knob: 7 }, to: 9.0 });
        board.rig.boxes[1].as_mut().unwrap().x = f32::INFINITY;
    });
    let board = core.board();
    assert!(board == board.sanitized() && board.rig.hands[1].is_none() && board.rig.boxes[1].unwrap().x.is_finite());
    assert!(board.rig.cables.iter().flatten().all(|c| c.gain.is_finite() && c.from != End::Box(0)));
    core.shutdown();
}

#[test]
fn a_drag_in_the_rig_is_one_step_and_so_are_notches_in_a_row() {
    let core = core();
    core.edit_rig("", |board| *board = a_rig());
    let cable = core.doc().rig.cables.iter().position(Option::is_some).unwrap();
    let gain = |core: &Core| core.doc().rig.cables[cable].unwrap().gain;
    let was = gain(&core);
    core.begin_gesture();
    for i in 1..=9 {
        core.edit_rig("Move box", |board| board.rig.boxes[0].as_mut().unwrap().x = i as f32);
    }
    core.end_gesture();
    for i in 1..=9 {
        core.nudge_rig(Nudge::Cable(cable), "Cable level", |board| {
            board.rig.cables[cable].as_mut().unwrap().gain = i as f32 * 0.125;
        });
    }
    assert_eq!((gain(&core), core.undo_label()), (1.125, Some("Cable level")));
    core.undo();
    assert_eq!((gain(&core), core.undo_label()), (was, Some("Move box")));
    core.undo();
    assert_eq!(core.board(), a_rig().sanitized());
}

#[test]
fn the_host_hears_of_new_names_only_when_there_are_new_names() {
    let core = core();
    core.edit_rig("", |board| *board = a_rig());
    assert!(core.take_names_changed() && !core.take_names_changed());
    core.edit_rig("", |board| board.rig.boxes[0].as_mut().unwrap().x += 40.0);
    core.edit_rig("", |board| board.rig.cables.iter_mut().flatten().next().unwrap().gain = 0.1);
    core.param_set(box_at(0, 1), 0.9);
    core.edit(|p| p.name = "x".into());
    assert!(!core.take_names_changed());
    core.edit_rig("", |board| board.rig.remove(0));
    assert!(core.take_names_changed());
    core.undo();
    assert!(core.take_names_changed());
    core.load_patch(Patch::init(KIND));
    assert!(core.take_names_changed());
}

#[test]
fn only_what_is_there_can_be_turned() {
    let core = core();
    core.edit_rig("", |board| {
        *board = string_engine::Board::EMPTY;
        board.put("tape_echo", (0.0, 0.0), &[]);
    });
    let knobs = core.doc().rig.device(0).unwrap().knobs.len();
    assert!((0..=knobs).all(|k| core.in_use(box_at(0, k))));
    assert!((knobs + 1..=8).all(|k| !core.in_use(box_at(0, k))) && !core.in_use(box_at(1, 0)));
    while core.can_undo() {
        core.undo();
    }
    core.redo();
    core.param_set(box_at(1, 1), 0.9);
    core.param_set(box_at(0, 1), 0.9);
    assert_eq!((core.params.get(box_at(1, 1)), core.params.get(box_at(0, 1))), (0.0, 0.9));
    // Taken away while it is held: the end of that still arrives.
    core.param_edit(box_at(0, 2), Edit::Begin);
    core.edit_rig("", |board| board.rig.remove(0));
    core.param_edit(box_at(0, 2), Edit::End);
    assert!(core.can_undo(), "nothing is left open");
}

#[test]
fn a_busy_engine_gets_the_rig_of_last_and_nothing_is_left_lying_about() {
    let core = core();
    let (mut sheet, mut engine) = (Sheet::new(), Shelf::default());
    core.attach(48_000.0, |patch| engine.rig = Some(patch.rig));
    assert_eq!(core.refresh(&mut sheet, &mut engine), News::Grooves);
    core.edit_rig("", |board| *board = a_rig());
    assert!(core.devices_in_the_mail() > 0);
    engine.busy = true;
    assert_eq!(core.refresh(&mut sheet, &mut engine), News::Later);
    assert!(sheet.behind, "the knobs may be those of the other rig already");
    let last = rigs::rigs()[1].board;
    core.edit_rig("", |board| *board = last);
    core.param_set(PLACE, 0.31);
    engine.busy = false;
    assert_eq!(core.refresh(&mut sheet, &mut engine), News::Values);
    assert_eq!((engine.rig, sheet.behind, sheet.values[PLACE]), (Some(last.rig), false, 0.31));
    assert_eq!(sheet.values, core.patch().values);
    assert!(sheet.litter);
    core.sweep();
    assert_eq!(core.devices_in_the_mail(), 0);
    // Moving a box, or an undo before the engine looked, is no work for it.
    core.edit_rig("", |board| board.rig.boxes[0].as_mut().unwrap().y += 9.0);
    core.edit_rig("", |board| board.rig.remove(0));
    core.undo();
    assert_eq!(core.devices_in_the_mail(), 0);
    // The engine is gone: nobody makes devices any more.
    core.detach();
    core.edit_rig("", |board| *board = a_rig());
    assert_eq!(core.devices_in_the_mail(), 0);
}
