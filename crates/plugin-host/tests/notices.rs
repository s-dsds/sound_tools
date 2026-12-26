//! What a plugin asks for and announces, and what the application hears of it.

mod common;

use common::fixture::{command, COMMAND, GAIN, LATENCY, SPARE};
use common::{active, load, logs, poll_until, Rig};
use plugin_host::*;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::Arc;
use std::time::Instant;

fn gain(change: ParamChange) -> Notice {
    Notice::Param { id: GAIN, change }
}

#[test]
fn nothing_happens_without_a_reason() {
    let (mut plugin, mut rig) = active();
    rig.block(64, &[Event::note_on(0, 60, 1.0), Event::param(0, GAIN, 0.5)]);
    assert_eq!(plugin.poll(), [], "what the host sent does not come back");
}

#[test]
fn names_that_change_are_read_again_and_announced_once() {
    let (mut plugin, mut rig) = active();
    rig.command(command::RENAME);
    assert_eq!(plugin.param(GAIN).unwrap().name, "Gain", "not before the poll");
    let expected = [
        Notice::ParamsRescanned { values: true, texts: true, infos: true, all: false },
        Notice::NoteNamesChanged,
        Notice::StateDirty,
    ];
    assert_eq!(plugin.poll(), expected);
    assert_eq!(plugin.param(GAIN).unwrap().name, "Feedback");
    assert!(!plugin.param(SPARE).unwrap().flags.hidden);
    assert_eq!(plugin.note_names()[1].name, "Très low");
    assert_eq!(plugin.poll(), []);
}

#[test]
fn a_knob_turned_in_the_editor_is_heard_with_its_gesture() {
    let (mut plugin, mut rig) = active();
    rig.command(command::TURN);
    assert_eq!(plugin.poll(), [ParamChange::Begin, ParamChange::Value(0.25), ParamChange::End].map(gain));
}

#[test]
fn a_knob_turned_while_nothing_plays_is_heard_too() {
    let mut plugin = load();
    plugin.set_param(COMMAND, command::TURN.into()).unwrap();
    assert_eq!(plugin.poll(), [ParamChange::Begin, ParamChange::Value(0.25), ParamChange::End].map(gain));
    plugin.set_param(COMMAND, command::WANT_FLUSH.into()).unwrap();
    assert_eq!(plugin.poll(), [gain(ParamChange::Value(0.75))]);
}

#[test]
fn a_flush_that_is_asked_for_while_active_is_left_to_the_audio_thread() {
    let (mut plugin, mut rig) = active();
    rig.command(command::WANT_FLUSH);
    assert_eq!(plugin.poll(), []);
    assert!(rig.processor.wants_process());
    rig.processor.flush();
    assert!(!rig.processor.wants_process());
    assert_eq!(plugin.poll(), [gain(ParamChange::Value(0.75))]);
}

#[test]
fn far_too_many_values_cost_neither_the_end_of_the_gesture_nor_the_last_value() {
    let (mut plugin, mut rig) = active();
    rig.command(command::FLOOD);
    let notices = plugin.poll();
    assert_eq!(notices[0], gain(ParamChange::Begin));
    let end = notices.iter().position(|notice| *notice == gain(ParamChange::End)).unwrap();
    assert!(end < 5000, "most were lost");
    let ask_again = Notice::ParamsRescanned { values: true, texts: false, infos: false, all: false };
    assert_eq!(notices[end + 1..], [ask_again]);
    assert_eq!(plugin.param_value(GAIN), Some(1.0));
}

#[test]
fn a_gesture_the_plugin_forgot_ends_with_the_editor_or_the_activation() {
    let (mut plugin, mut rig) = active();
    plugin.open_floating_editor("Test", None, 1.0).unwrap();
    rig.command(command::HOLD);
    rig.command(command::HOLD);
    let held = |notices: Vec<Notice>| notices.into_iter().filter(|n| matches!(n, Notice::Param { .. })).collect::<Vec<_>>();
    assert_eq!(held(plugin.poll()), [gain(ParamChange::Begin)], "held is held");
    plugin.close_editor();
    assert_eq!(held(plugin.poll()), [gain(ParamChange::End)]);
    rig.command(command::HOLD);
    plugin.deactivate(rig.processor).unwrap();
    assert_eq!(held(plugin.poll()), [gain(ParamChange::Begin), gain(ParamChange::End)]);
}

#[test]
fn a_restart_brings_the_new_latency() {
    let (mut plugin, mut rig) = active();
    rig.command(command::RESTART);
    assert_eq!(plugin.poll(), [Notice::RestartWanted]);
    assert_eq!(plugin.latency(), LATENCY);
    rig.processor = plugin.restart(rig.processor).unwrap();
    assert_eq!(plugin.latency(), 2 * LATENCY);
    assert_ne!(rig.block(64, &[]), Status::Failed);
    assert_eq!(plugin.poll(), []);
}

#[test]
fn new_ports_wait_for_the_restart_they_need() {
    let (mut plugin, mut rig) = active();
    rig.command(command::MORE_PORTS);
    assert_eq!(plugin.poll(), [Notice::RestartWanted]);
    assert_eq!(plugin.audio_outputs().len(), 3);
    rig.block(64, &[]);
    let processor = plugin.restart(rig.processor).unwrap();
    assert_eq!(plugin.poll(), [Notice::AudioPortsChanged]);
    assert_eq!(plugin.audio_outputs()[3].name, "Late");
    let mut rig = Rig::with(processor, &[2], &[2, 2, 1, 2], 512);
    rig.block(64, &[]);
    assert_eq!(rig.outputs.channel(3, 1)[..64], [0.5; 64]);
}

#[test]
fn new_ports_of_a_plugin_that_is_not_active_are_there_at_once() {
    let mut plugin = load();
    plugin.set_param(COMMAND, command::MORE_PORTS.into()).unwrap();
    assert_eq!(plugin.poll(), [Notice::AudioPortsChanged]);
    assert_eq!(plugin.audio_outputs().len(), 4);
}

#[test]
fn a_request_to_forget_the_curves_of_a_parameter_is_passed_on() {
    let (mut plugin, mut rig) = active();
    rig.command(command::CLEAR);
    assert_eq!(plugin.poll(), [Notice::ParamCleared { id: GAIN, automation: true, modulation: false }]);
}

#[test]
fn a_longer_tail_is_announced() {
    let (mut plugin, mut rig) = active();
    rig.command(command::LONGER_TAIL);
    assert_eq!(plugin.poll(), [Notice::TailChanged(Tail::Frames(999))]);
    assert_eq!(plugin.tail(), Some(Tail::Frames(999)));
}

#[test]
fn messages_that_come_too_fast_are_counted() {
    let (mut plugin, mut rig) = active();
    rig.command(command::CHATTER);
    let notices = plugin.poll();
    assert_eq!(logs(&notices), ["chatter"; 64]);
    assert_eq!(notices.last(), Some(&Notice::LogLost(36)));
}

#[test]
fn the_waker_calls_when_there_is_something_to_poll_for() {
    let (mut plugin, mut rig) = active();
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    plugin.poll();
    plugin.set_waker(Box::new(move || {
        count.fetch_add(1, SeqCst);
    }));
    rig.block(64, &[Event::note_on(0, 60, 1.0)]);
    assert_eq!(calls.load(SeqCst), 0);
    rig = std::thread::spawn(move || {
        rig.command(command::RENAME);
        rig.command(command::TURN);
        rig
    })
    .join()
    .unwrap();
    assert_eq!(calls.load(SeqCst), 1, "once is enough");
    plugin.poll();
    rig.command(command::TURN);
    assert!(calls.load(SeqCst) >= 2);
}

#[test]
fn timers_and_file_descriptors_are_looked_after() {
    let mut plugin = load();
    assert_eq!((plugin.next_timer(), plugin.fds()), (None, vec![]));
    plugin.set_param(COMMAND, command::WATCH.into()).unwrap();
    // The callback registers both; the byte is there already.
    let first = plugin.poll();
    assert!(first.contains(&Notice::WatchesChanged));
    assert!(plugin.next_timer().unwrap() > Instant::now() - std::time::Duration::from_secs(1));
    let last = |notice: &Notice| matches!(notice, Notice::Log { text, .. } if text == "timer 2");
    let mut notices = first;
    notices.extend(poll_until(&mut plugin, last));
    assert_eq!(logs(&notices), ["fd x FdFlags(READ)", "timer 1", "timer 2"]);
    assert_eq!((plugin.next_timer(), plugin.fds()), (None, vec![]), "both have been given back");
}
