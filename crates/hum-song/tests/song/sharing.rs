//! An edit works on a copy that shares its parts with the old song: the old one must not change, and what the edit
//! does not touch must stay shared, because the engine rebuilds whatever is not.

use crate::common::{place, point, rich, target};
use hum_song::*;
use std::sync::Arc;

/// Names of the parts that the edit did not leave shared. Checks that the old song is untouched.
#[track_caller]
fn touched(edit: impl FnOnce(&mut Song)) -> Vec<String> {
    fn names<T>(new: &[Arc<T>], old: &[Arc<T>], name: impl Fn(&T) -> String) -> Vec<String> {
        new.iter().filter(|part| !old.iter().any(|old| Arc::ptr_eq(old, part))).map(|part| name(part)).collect()
    }
    let old = rich();
    let kept = rich();
    let mut new = old.clone();
    edit(&mut new);
    assert_eq!(old, kept, "the old song changed");
    assert_eq!(new.validate(), []);
    let mut all = names(&new.machines, &old.machines, |machine| format!("machine {}", machine.name));
    all.extend(names(&new.patterns, &old.patterns, |pattern| format!("pattern {}", pattern.name)));
    all.extend(names(&new.lanes, &old.lanes, |lane| format!("lane {}", lane.name)));
    all.extend(names(&new.samples, &old.samples, |sample| format!("sample {}", sample.name)));
    all
}

fn machine(song: &Song, name: &str) -> MachineId {
    song.machines.iter().find(|machine| machine.name == name).unwrap().id
}

#[test]
fn an_edit_touches_only_the_part_it_changes() {
    assert_eq!(touched(|song| song.rename_machine(machine(song, "Bass"), "x").unwrap()), ["machine x"]);
    assert_eq!(touched(|song| _ = song.set_param(target(machine(song, "Bass"), 0), 0.3).unwrap()), ["machine Bass"]);
    let write = |song: &mut Song| {
        let id = song.patterns[0].id;
        song.edit_pattern(id, |pattern| pattern.set_cell_text(place(0, 0, 1), "C-4")).unwrap();
    };
    assert_eq!(touched(write), ["pattern A"]);
    assert_eq!(touched(|song| song.move_clip(song.lanes[0].clips[0].id, song.lanes[0].id, 9.0).unwrap()), ["lane Song"]);
    assert_eq!(touched(|song| _ = song.split_clip(song.lanes[1].clips[0].id, 5.0).unwrap()), ["lane Vocal"]);
    let draw = |song: &mut Song| {
        let id = song.lanes[0].envelopes[0].id;
        song.add_envelope_point(id, point(1.0, 0.5, Shape::Line)).unwrap();
        song.move_envelope_point(id, 1, point(2.0, 0.5, Shape::Line)).unwrap();
        song.simplify_envelope(id, 0.1).unwrap();
        song.remove_envelope_point(id, 0).unwrap();
        assert_eq!(song.move_envelope_point(id, 7, point(0.0, 0.0, Shape::Line)), Err(EditError::NoPoint(7)));
    };
    assert_eq!(touched(draw), ["lane Song"]);
    assert_eq!(touched(|song| song.rename_sample(song.samples[0].id, "x").unwrap()), ["sample x"]);
    assert_eq!(touched(|song| song.rename_lane(song.lanes[1].id, "x").unwrap()), ["lane x"]);
}

#[test]
fn an_edit_of_the_wiring_touches_no_part_at_all() {
    assert_eq!(touched(|song| _ = song.disconnect(song.cables[0].id).unwrap()), [""; 0]);
    assert_eq!(touched(|song| _ = song.add_instrument(machine(song, "Bass"), None, "").unwrap()), [""; 0]);
    assert_eq!(touched(|song| song.renumber_instrument(1, 9, false).unwrap()), [""; 0]);
    assert_eq!(touched(|song| song.renumber_instrument(1, 9, true).unwrap()), ["pattern A"]);
    assert_eq!(touched(|song| song.remove_machine(machine(song, "Knobs")).unwrap()), [""; 0]);
    assert_eq!(touched(|song| song.move_lane(song.lanes[0].id, 1).unwrap()), [""; 0]);
}

#[test]
fn removing_a_part_touches_only_what_named_it() {
    assert_eq!(touched(|song| song.remove_machine(machine(song, "Bass")).unwrap()), ["pattern A", "lane Song"]);
    assert_eq!(touched(|song| song.remove_pattern(song.patterns[0].id).unwrap()), ["lane Song"]);
    assert_eq!(touched(|song| song.remove_sample(song.samples[0].id, true).unwrap()), ["lane Vocal"]);
    let without_clip = |song: &mut Song| {
        song.remove_clip(song.lanes[1].clips[0].id).unwrap();
        song.remove_machine(machine(song, "Tape Vocal")).unwrap();
    };
    assert_eq!(touched(without_clip), ["lane Vocal"]);
}

#[test]
fn a_refused_edit_of_a_pattern_leaves_it_shared() {
    let refused = |song: &mut Song| {
        let id = song.patterns[0].id;
        let edit = song.edit_pattern(id, |pattern| {
            pattern.set_cell_text(place(0, 0, 0), "C-4")?;
            pattern.set_cell_text(place(0, 0, 99), "C-4")
        });
        assert_eq!(edit, Err(EditError::NoRow { row: 99, rows: 16 }));
    };
    assert_eq!(touched(refused), [""; 0]);
}
