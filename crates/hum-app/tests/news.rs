//! What the engine noticed reaches the song, the status line and the view in front.

mod common;

use common::{machine, Rig};
use hum_link::Happened;
use hum_screen::input::{Key, Mods};
use hum_song::{Blob, MachineId, ParamTarget};

const LEVEL: ParamTarget = ParamTarget { machine: MachineId(5), param: 0 };
const TONE: ParamTarget = ParamTarget { machine: MachineId(5), param: 1 };

/// A song with one machine that has a plugin's window open.
fn rig(name: &str) -> Rig {
    let mut rig = Rig::new(name);
    rig.app.workspace().edit("Machine", |song| Ok(song.machines.push(machine(5, "Bass")))).unwrap();
    rig
}

fn hear(rig: &mut Rig, news: Vec<Happened>) {
    rig.fake().news = news;
    rig.turn();
}

fn value(rig: &mut Rig, target: ParamTarget) -> f64 {
    let song = rig.app.workspace().song().clone();
    let machine = song.machine(target.machine).unwrap();
    machine.params.iter().find(|param| param.id == target.param).unwrap().value
}

fn moved(target: ParamTarget, plain: f64) -> Happened {
    Happened::ParamMoved { target, plain }
}

fn held(target: ParamTarget, held: bool) -> Happened {
    Happened::ParamHeld { target, held }
}

#[test]
fn a_knob_turned_in_a_plugins_window_is_one_undo_step() {
    let mut rig = rig("knob");
    hear(&mut rig, vec![held(LEVEL, true), moved(LEVEL, 0.6)]);
    hear(&mut rig, vec![moved(LEVEL, 0.7)]);
    hear(&mut rig, vec![moved(LEVEL, 0.8), held(LEVEL, false)]);
    assert_eq!(value(&mut rig, LEVEL), 0.8);
    assert_eq!(rig.app.workspace().undo_label(), Some("Level of Bass"));
    // At once again: a second gesture, though it follows closely.
    hear(&mut rig, vec![held(LEVEL, true), moved(LEVEL, 0.1), held(LEVEL, false)]);
    rig.press_with(Mods::CTRL, Key::Char('z'));
    assert_eq!(value(&mut rig, LEVEL), 0.8);
    rig.press_with(Mods::CTRL, Key::Char('z'));
    assert_eq!(value(&mut rig, LEVEL), 0.5);
}

#[test]
fn a_pad_that_moves_two_knobs_in_turn_is_one_undo_step_too() {
    let mut rig = rig("pad");
    hear(&mut rig, vec![held(LEVEL, true), held(TONE, true)]);
    for step in 1..5 {
        let at = f64::from(step) / 10.0;
        hear(&mut rig, vec![moved(LEVEL, at), moved(TONE, 1.0 - at)]);
    }
    hear(&mut rig, vec![held(LEVEL, false), held(TONE, false)]);
    assert_eq!((value(&mut rig, LEVEL), value(&mut rig, TONE)), (0.4, 0.6));
    rig.app.workspace().undo();
    assert_eq!((value(&mut rig, LEVEL), value(&mut rig, TONE)), (0.5, 0.5));
}

#[test]
fn a_hundred_moves_between_two_ticks_are_one_edit() {
    let mut rig = rig("stream");
    let before = rig.fake().calls.len();
    hear(&mut rig, (0..=100).map(|at| moved(LEVEL, f64::from(at) / 100.0)).collect());
    let told = rig.fake().calls[before..].iter().filter(|call| *call == "set_song").count();
    assert_eq!((told, value(&mut rig, LEVEL)), (1, 1.0));
}

#[test]
fn a_move_that_changes_nothing_or_means_nothing_leaves_no_step() {
    let mut rig = rig("nothing");
    let elsewhere = ParamTarget { machine: MachineId(99), param: 0 };
    let unknown = ParamTarget { machine: MachineId(5), param: 99 };
    hear(&mut rig, vec![moved(LEVEL, 0.5), moved(elsewhere, 1.0), moved(unknown, 1.0), moved(TONE, f64::NAN)]);
    assert_eq!(rig.app.workspace().undo_label(), Some("Machine"));
    assert_eq!(rig.app.message(), None);
}

#[test]
fn a_sound_chosen_in_a_plugins_window_is_captured() {
    let mut rig = rig("capture");
    rig.engine();
    rig.fake().states.insert(MachineId(5), Blob::from_bytes(vec![1]));
    hear(&mut rig, vec![Happened::StateChanged(MachineId(5))]);
    assert_eq!(rig.engine(), ["capture"]);
    assert_eq!(rig.app.workspace().undo_label(), Some("Sound of Bass"));
    rig.now += 1.0;
    rig.fake().states.insert(MachineId(5), Blob::from_bytes(vec![2]));
    hear(&mut rig, vec![Happened::ShapeChanged(MachineId(5))]);
    assert_eq!(rig.app.workspace().undo_label(), Some("Parameters of Bass"));
    // It says so again without a reason, as some do after an undo.
    rig.app.workspace().undo();
    rig.fake().states.insert(MachineId(5), Blob::from_bytes(vec![1]));
    rig.now += 1.0;
    hear(&mut rig, vec![Happened::StateChanged(MachineId(5))]);
    assert_eq!(rig.app.workspace().redo_label(), Some("Parameters of Bass"));
}

#[test]
fn what_a_machine_says_that_is_not_in_the_song_any_more_is_no_step() {
    let mut rig = rig("gone");
    rig.engine();
    hear(&mut rig, vec![Happened::ShapeChanged(MachineId(99)), Happened::StateChanged(MachineId(99))]);
    assert_eq!((rig.engine().len(), rig.app.workspace().undo_label()), (0, Some("Machine")), "the step of the rig itself");
}

#[test]
fn a_plugin_that_never_stops_saying_so_is_captured_twice_a_second() {
    let mut rig = rig("chatter");
    rig.engine();
    let until = rig.now + 1.9;
    while rig.now < until {
        hear(&mut rig, vec![Happened::StateChanged(MachineId(5)), Happened::StateChanged(MachineId(5))]);
    }
    assert_eq!(rig.engine().len(), 4);
    // The last word counts, even if it came too soon after the one before.
    rig.now += 1.0;
    rig.turn();
    assert_eq!(rig.engine(), ["capture"]);
}

#[test]
fn failures_and_messages_are_said_and_logged() {
    let mut rig = rig("failures");
    hear(&mut rig, vec![Happened::MachineFailed { machine: MachineId(5), why: "the plugin was not found".into() }]);
    assert_eq!(rig.app.message(), Some("Bass: the plugin was not found"));
    hear(&mut rig, vec![Happened::Message("The sound card went away.".into())]);
    assert_eq!(rig.app.message(), Some("The sound card went away."));
}

#[test]
fn the_view_in_front_hears_all_of_it_after_the_song_knows() {
    let mut rig = rig("view-hears");
    let news = vec![
        moved(LEVEL, 0.2),
        Happened::NotePlayed { instrument: 1, key: 60, velocity: 1.0, beat: 4.0 },
        Happened::Message("Hello".into()),
    ];
    hear(&mut rig, news.clone());
    assert_eq!(rig.probe.seen().news, news);
    rig.press(Key::F3);
    hear(&mut rig, vec![Happened::SourcesChanged]);
    assert_eq!(rig.probe.seen().news.len(), 3, "only the view in front");
}
