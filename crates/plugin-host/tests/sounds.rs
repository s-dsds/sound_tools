//! A plugin's sounds, listed and loaded without its editor.

mod common;

use common::fixture::{command, COMMAND, GAIN};
use common::{active, host, load, logs};
use plugin_host::*;

fn names(plugin: &Plugin) -> Vec<&str> {
    plugin.sounds().iter().map(|sound| sound.name.as_str()).collect()
}

fn state(plugin: &Plugin) -> String {
    String::from_utf8(plugin.save_state().unwrap()).unwrap()
}

#[test]
fn sounds_are_listed_with_their_groups_and_whose_they_are() {
    let mut plugin = load();
    let sound = |group: &str, name: &str, user| Sound { name: name.into(), group: group.into(), user };
    let factory = [("Levels", "Quiet"), ("Levels", "Loud"), ("Tones", "Bright"), ("Tones", "Broken")];
    assert_eq!(plugin.sounds(), factory.map(|(group, name)| sound(group, name, false)));
    plugin.set_param(COMMAND, command::SAVE_SOUND.into()).unwrap();
    assert_eq!(plugin.sounds().len(), 4, "not before the poll");
    assert_eq!(plugin.poll(), [Notice::SoundsChanged]);
    assert_eq!(plugin.sounds()[0], sound("Own", "Mine", true));
    assert_eq!(names(&plugin), ["Mine", "Quiet", "Loud", "Bright", "Broken"]);
    plugin.set_param(COMMAND, command::SAVE_SOUND.into()).unwrap();
    assert_eq!(plugin.poll(), [], "the same list is no news");
}

#[test]
fn a_sound_that_is_loaded_is_the_current_one_and_the_lists_are_the_new_ones() {
    let mut plugin = load();
    assert_eq!(plugin.current_sound(), None);
    plugin.load_sound(1).unwrap();
    assert_eq!((plugin.current_sound(), state(&plugin).as_str()), (Some(1), "fixture 2 1"));
    assert_eq!(plugin.param_value(GAIN), Some(2.0));
    plugin.load_sound(2).unwrap();
    assert_eq!((plugin.current_sound(), state(&plugin).as_str()), (Some(2), "fixture 1 3"));
    assert_eq!((plugin.param(GAIN).unwrap().name.as_str(), plugin.note_names()[1].name.as_str()), ("Feedback", "Très low"));
    assert_eq!(plugin.poll(), [Notice::StateDirty]);
    plugin.load_sound(2).unwrap();
    assert_eq!(state(&plugin), "fixture 1 3", "twice is the same");
}

#[test]
fn a_sound_that_is_not_there_or_does_not_load_changes_nothing() {
    let mut plugin = load();
    plugin.load_sound(0).unwrap();
    plugin.poll();
    assert_eq!(plugin.load_sound(4), Err(Error::UnknownSound(4)));
    assert_eq!(plugin.load_sound(usize::MAX), Err(Error::UnknownSound(usize::MAX)));
    assert_eq!(plugin.load_sound(1 << 32), Err(Error::UnknownSound(1 << 32)));
    assert_eq!(plugin.load_sound(3), Err(Error::Refused("the sound")));
    assert_eq!((plugin.current_sound(), state(&plugin).as_str()), (Some(0), "fixture 0.5 1"));
    assert!(logs(&plugin.poll()).iter().any(|line| line.contains("it is broken")), "the plugin says why");
}

#[test]
fn a_place_means_the_sound_that_was_seen_there_even_before_the_news_of_another_list() {
    let mut plugin = load();
    plugin.load_sound(1).unwrap();
    plugin.set_param(COMMAND, command::SAVE_SOUND_NOW.into()).unwrap();
    assert_eq!((names(&plugin)[1], plugin.current_sound()), ("Loud", Some(1)));
    plugin.load_sound(0).unwrap();
    assert_eq!((state(&plugin).as_str(), plugin.current_sound()), ("fixture 0.5 1", Some(0)));
    assert_eq!(plugin.poll(), [Notice::SoundsChanged, Notice::StateDirty]);
    assert_eq!(plugin.current_sound(), Some(1), "Quiet has moved on");
}

#[test]
fn values_set_before_the_sound_are_not_applied_on_top_of_it() {
    let (mut plugin, mut rig) = active();
    (0..3000).for_each(|_| plugin.set_param(GAIN, 0.125).unwrap());
    assert_eq!(plugin.load_sound(3), Err(Error::Refused("the sound")));
    rig.block(64, &[]);
    assert_eq!(plugin.param_value(GAIN), Some(0.125), "without the sound they stand");
    (0..3000).for_each(|_| plugin.set_param(GAIN, 0.25).unwrap());
    plugin.load_sound(1).unwrap();
    for _ in 0..5 {
        rig.block(64, &[]);
        plugin.poll();
    }
    assert_eq!(plugin.param_value(GAIN), Some(2.0));
}

#[test]
fn a_sound_loaded_while_a_note_plays_is_heard_with_the_next_block() {
    let (mut plugin, mut rig) = active();
    rig.block(64, &[Event::note_on(0, 60, 1.0)]);
    let peak = |rig: &common::Rig| rig.main(256).iter().fold(0.0f32, |max, v| max.max(v.abs()));
    rig.block(256, &[]);
    let before = peak(&rig);
    plugin.load_sound(1).unwrap();
    rig.block(256, &[]);
    assert!((peak(&rig) / before - 2.0).abs() < 0.05, "{} after {before}", peak(&rig));
}

#[test]
fn a_plugin_without_sounds_has_an_empty_list_and_refuses() {
    // SAFETY: the plugin's own static entry point.
    let file = unsafe { PluginFile::linked(&repeater::clap_entry, std::path::Path::new("/tests/repeater.clap")) }.unwrap();
    let id = file.plugins()[0].id.clone();
    let mut plugin = file.load(&id, &host()).unwrap();
    assert_eq!((plugin.sounds(), plugin.current_sound()), (&[][..], None));
    assert_eq!(plugin.load_sound(0), Err(Error::NotOffered("sounds")));
}
