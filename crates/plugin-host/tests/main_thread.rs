//! What the main thread can ask of a plugin and tell it.

mod common;

use common::fixture::{command, COMMAND, GAIN, LATENCY, METER, SPARE, VOICE};
use common::{active, host, load, logs, File, Rig, RATE};
use plugin_host::*;

#[test]
fn a_plugin_from_a_file_works_and_the_file_may_be_closed_before_it() {
    let file = File::new("fine.clap");
    let mut plugin = PluginFile::open(&file.path).unwrap().load(common::fixture::ID, &host()).unwrap();
    assert_eq!(plugin.info().name, "Fixture");
    let mut rig = Rig::new(plugin.activate(RATE, 512).unwrap());
    rig.block(256, &[Event::note_on(0, 60, 1.0)]);
    assert!(rig.main(256).iter().any(|sample| *sample != 0.0));
    plugin.deactivate(rig.processor).unwrap();
}

#[test]
fn an_id_that_is_not_in_the_file_is_an_error() {
    let file = File::new("fine.clap");
    let opened = PluginFile::open(&file.path).unwrap();
    assert!(matches!(opened.load("someone.else", &host()), Err(Error::Create(_))));
}

#[test]
fn ports_are_listed_with_their_channels_and_dialects() {
    let plugin = load();
    let port = |id, name: &str, channels, main| AudioPort { id, name: name.into(), channels, main };
    assert_eq!(plugin.audio_inputs(), [port(100, "In", 2, true)]);
    let outputs = [port(100, "Main", 2, true), port(101, "Second", 2, false), port(102, "Bend", 1, false)];
    assert_eq!(plugin.audio_outputs(), outputs);
    let [keys, old] = plugin.note_inputs() else { panic!() };
    assert_eq!((keys.id, keys.name.as_str(), keys.preferred), (200, "Keys", Some(NoteDialect::Clap)));
    assert_eq!(keys.dialects, [NoteDialect::Clap, NoteDialect::Midi]);
    assert!(!old.supports(NoteDialect::Clap) && old.supports(NoteDialect::Midi));
    assert_eq!(plugin.note_outputs().len(), 1);
}

#[test]
fn parameters_are_listed_with_their_ranges_groups_and_flags() {
    let plugin = load();
    assert_eq!(plugin.params().iter().map(|p| p.id).collect::<Vec<_>>(), [GAIN, VOICE, SPARE, METER, COMMAND]);
    let gain = plugin.param(GAIN).unwrap();
    assert_eq!((gain.name.as_str(), gain.module.as_str()), ("Gain", "Main"));
    assert_eq!((gain.min, gain.max, gain.default), (0.0, 2.0, 1.0));
    assert_eq!(gain.flags, ParamFlags { automatable: true, ..ParamFlags::default() });
    let voice = plugin.param(VOICE).unwrap();
    assert!(voice.flags.stepped && voice.flags.choice && voice.module == "Main/Tone");
    assert!(plugin.param(SPARE).unwrap().flags.hidden);
    assert!(plugin.param(METER).unwrap().flags.read_only);
    assert_eq!(plugin.param(12345), None);
}

#[test]
fn values_are_written_and_read_the_way_the_plugin_does_it() {
    let plugin = load();
    assert_eq!(plugin.param_text(GAIN, 0.5).as_deref(), Some("50 %"));
    assert_eq!(plugin.param_from_text(GAIN, "150 %"), Some(1.5));
    assert_eq!(plugin.param_from_text(GAIN, "loud"), None);
    assert_eq!(plugin.param_from_text(GAIN, "nan"), None);
    assert_eq!(plugin.param_value(12345), None);
}

#[test]
fn a_parameter_set_while_stopped_is_there_after_activation() {
    let mut plugin = load();
    plugin.set_param(GAIN, 0.5).unwrap();
    assert_eq!(plugin.param_value(GAIN), Some(0.5), "at once, since nothing plays");
    let mut rig = Rig::new(plugin.activate(RATE, 512).unwrap());
    rig.inputs.channel_mut(0, 0).fill(0.8);
    rig.block(64, &[]);
    assert_eq!(rig.main(64), [0.4; 64]);
}

#[test]
fn a_parameter_set_while_playing_reaches_the_next_block_from_its_first_frame() {
    let (mut plugin, mut rig) = active();
    rig.inputs.channel_mut(0, 0).fill(0.8);
    rig.block(64, &[]);
    assert_eq!(rig.main(64), [0.8; 64]);
    plugin.set_param(GAIN, 2.0).unwrap();
    plugin.set_param(GAIN, 0.5).unwrap();
    assert!(rig.processor.wants_process());
    rig.block(64, &[]);
    assert_eq!(rig.main(64), [0.4; 64], "the last value counts");
    assert_eq!(plugin.param_value(GAIN), Some(0.5));
    assert!(!rig.processor.wants_process());
}

#[test]
fn values_are_kept_to_the_range_and_steps_and_nonsense_is_refused() {
    let mut plugin = load();
    plugin.set_param(GAIN, 99.0).unwrap();
    assert_eq!(plugin.param_value(GAIN), Some(2.0));
    plugin.set_param(VOICE, 1.7).unwrap();
    assert_eq!(plugin.param_value(VOICE), Some(2.0));
    assert!(matches!(plugin.set_param(GAIN, f64::NAN), Err(Error::Refused(_))));
    assert_eq!(plugin.set_param(12345, 0.0), Err(Error::UnknownParam(12345)));
    assert_eq!(plugin.set_param(METER, 0.0), Err(Error::ReadOnlyParam(METER)));
}

#[test]
fn more_values_than_the_queue_holds_all_arrive_in_order() {
    let (mut plugin, mut rig) = active();
    for i in 0..=5000 {
        plugin.set_param(GAIN, f64::from(i) / 5000.0).unwrap();
    }
    let mut before = -1.0;
    for _ in 0..50 {
        rig.block(16, &[]);
        let now = plugin.param_value(GAIN).unwrap();
        assert!(now >= before);
        before = now;
        plugin.poll();
    }
    assert_eq!(before, 1.0);
}

#[test]
fn values_still_on_their_way_are_not_lost_when_the_plugin_is_deactivated() {
    let (mut plugin, rig) = active();
    for i in 0..=3000 {
        plugin.set_param(GAIN, f64::from(i) / 3000.0).unwrap();
    }
    plugin.deactivate(rig.processor).unwrap();
    assert_eq!(plugin.param_value(GAIN), Some(1.0));
}

#[test]
fn a_flush_brings_values_to_a_plugin_that_is_left_out_of_the_sound() {
    let (mut plugin, mut rig) = active();
    plugin.set_param(GAIN, 0.5).unwrap();
    rig.processor.flush();
    assert_eq!(plugin.param_value(GAIN), Some(0.5));
}

#[test]
fn state_is_saved_and_loaded_and_what_does_not_fit_is_refused() {
    let mut plugin = load();
    plugin.set_param(GAIN, 0.5).unwrap();
    plugin.set_param(VOICE, 3.0).unwrap();
    let state = plugin.save_state().unwrap();
    let mut other = load();
    other.load_state(&state).unwrap();
    assert_eq!((other.param_value(GAIN), other.param_value(VOICE)), (Some(0.5), Some(3.0)));
    assert!(matches!(other.load_state(b"something else"), Err(Error::Refused(_))));
    assert_eq!(other.param_value(GAIN), Some(0.5));
}

#[test]
fn a_value_set_before_a_state_was_loaded_does_not_change_it_afterwards() {
    let (mut plugin, mut rig) = active();
    let state = plugin.save_state().unwrap();
    for _ in 0..2000 {
        plugin.set_param(GAIN, 0.25).unwrap();
    }
    plugin.load_state(&state).unwrap();
    rig.block(64, &[]);
    plugin.poll();
    rig.block(64, &[]);
    assert_eq!(plugin.param_value(GAIN), Some(1.0));
}

#[test]
fn the_most_specific_name_of_a_key_is_found() {
    let plugin = load();
    let name = |key| NoteName::find(plugin.note_names(), 0, 0, key).map(|name| name.name.as_str());
    assert_eq!((name(36), name(37)), (Some("Low"), Some("Any key")));
}

#[test]
fn latency_and_tail_are_known_once_it_is_active() {
    let (plugin, _rig) = active();
    assert_eq!((plugin.latency(), plugin.tail()), (LATENCY, Some(Tail::Frames(100))));
}

#[test]
fn it_can_be_activated_again_with_another_rate_and_only_with_its_own_processor() {
    let (mut plugin, rig) = active();
    assert!(matches!(plugin.activate(RATE, 64), Err(Error::StillActive)));
    let (mut other, other_rig) = active();
    assert_eq!(plugin.deactivate(other_rig.processor), Err(Error::WrongProcessor));
    assert!(plugin.is_active());
    plugin.deactivate(rig.processor).unwrap();
    assert!(!plugin.is_active());
    assert_eq!(plugin.deactivate_dropped(), Err(Error::NotActive));
    assert_eq!(other.deactivate_dropped(), Ok(()));
    for (rate, frames) in [(0.0, 64), (f64::NAN, 64), (RATE, 0), (-1.0, 64)] {
        assert!(matches!(plugin.activate(rate, frames), Err(Error::BadConfiguration)));
    }
    assert_eq!(plugin.activate(96_000.0, 64).unwrap().sample_rate(), 96_000.0);
}

#[test]
fn a_processor_that_outlives_its_plugin_still_works() {
    let (plugin, mut rig) = active();
    drop(plugin);
    rig.inputs.channel_mut(0, 0).fill(0.5);
    rig.block(64, &[]);
    assert_eq!(rig.main(64), [0.5; 64]);
}

#[test]
fn a_processor_that_is_still_out_holds_up_the_deactivation() {
    let (mut plugin, rig) = active();
    assert_eq!(plugin.deactivate_dropped(), Err(Error::StillActive));
    std::thread::spawn(move || drop(rig)).join().unwrap();
    assert_eq!(plugin.deactivate_dropped(), Ok(()));
}

#[test]
fn the_plugin_can_tell_the_threads_apart() {
    let (mut plugin, mut rig) = active();
    let mut rig = std::thread::spawn(move || {
        rig.command(command::TELL_THREADS);
        rig
    })
    .join()
    .unwrap();
    let main_then_audio = |notices: &[Notice]| {
        let mut said = logs(notices).into_iter().map(str::to_owned).collect::<Vec<_>>();
        said.sort();
        assert_eq!(said, ["on audio: (Some(false), Some(true))", "on main: (Some(true), Some(false))"]);
    };
    main_then_audio(&plugin.poll());
    // An export may do it all on one thread.
    rig.command(command::TELL_THREADS);
    main_then_audio(&plugin.poll());
}
