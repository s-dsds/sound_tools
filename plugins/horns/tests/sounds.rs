//! The presets as a host lists and loads them, without the window.

#[path = "common/hosted.rs"]
mod hosted;

use horns::core::{Core, PresetId};
use horns_engine::{factory_patches, Patch};
use hosted::{hosted, Playing};
use plugin_host::{Error, Event, Notice, Plugin};
use std::sync::Once;

/// Without the user's own presets.
fn alone() -> Plugin {
    static ELSEWHERE: Once = Once::new();
    ELSEWHERE.call_once(|| std::env::set_var("XDG_DATA_HOME", std::env::temp_dir().join("horns-sounds-tests-no-presets")));
    hosted()
}

/// The lines of the window's menu: name, category, the sound.
fn menu() -> Vec<(String, String, Patch)> {
    let core = Core::with_folder(None);
    let line = |p: &horns::core::Preset| match p.id {
        PresetId::Factory(index) => (p.name.clone(), p.category.clone(), factory_patches()[index].clone()),
        PresetId::User(_) => panic!("there are no others here"),
    };
    let all = core.presets().iter().map(line).collect();
    core.shutdown();
    all
}

fn sound(plugin: &Plugin) -> Patch {
    Patch::from_json(&plugin.save_state().unwrap()).unwrap()
}

/// A note held for a second and a half: brass takes its time.
fn heard(plugin: &mut Plugin) -> Vec<f32> {
    let mut playing = Playing::new(plugin);
    let (note, mut all) = ([Event::note_on(0, 58, 0.9)], Vec::new());
    for i in 0..140 {
        all.extend_from_slice(playing.block(if i == 0 { &note } else { &[] }));
    }
    plugin.deactivate(playing.processor).unwrap();
    all
}

#[test]
fn the_list_is_that_of_the_window() {
    let plugin = alone();
    let expected: Vec<_> = menu().into_iter().map(|(name, group, _)| (name, group, false)).collect();
    let listed: Vec<_> = plugin.sounds().iter().map(|s| (s.name.clone(), s.group.clone(), s.user)).collect();
    assert_eq!(listed, expected);
    assert_eq!(listed.len(), factory_patches().len());
    let mut names: Vec<_> = listed.iter().map(|sound| &sound.0).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), listed.len(), "every name is there once");
    let mut headings: Vec<_> = listed.iter().map(|sound| &sound.1).collect();
    headings.dedup();
    let count = headings.len();
    headings.sort();
    headings.dedup();
    assert_eq!(headings.len(), count, "the sounds of one group stand together");
    let shown = plugin.current_sound().map(|i| listed[i].0.clone());
    assert_eq!(shown, Some(sound(&plugin).name), "the one a new instance starts with");
    println!("Horns: {} sounds: {}", listed.len(), listed.iter().map(|s| s.0.as_str()).collect::<Vec<_>>().join(", "));
}

#[test]
fn every_sound_loads_as_the_engine_has_it_and_can_be_played() {
    let mut plugin = alone();
    for (index, (name, _, patch)) in menu().into_iter().enumerate() {
        plugin.load_sound(index).unwrap();
        assert_eq!(sound(&plugin), patch, "{name}");
        assert_eq!(plugin.current_sound(), Some(index), "{name}");
        let mut fresh = alone();
        fresh.load_sound(index).unwrap();
        let peak = heard(&mut fresh).iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak > 0.01, "{name} is silent: {peak}");
        assert!(peak < 1.0, "{name} clips: {peak}");
    }
}

#[test]
fn a_loaded_sound_is_news_for_the_project_and_the_parameters_but_not_for_the_list() {
    let mut plugin = alone();
    plugin.poll();
    plugin.load_sound(3).unwrap();
    let (notices, loaded) = (plugin.poll(), sound(&plugin));
    assert!(notices.contains(&Notice::StateDirty), "{notices:?}");
    assert!(notices.iter().any(|n| matches!(n, Notice::ParamsRescanned { values: true, .. })), "{notices:?}");
    assert!(!notices.contains(&Notice::SoundsChanged));
    plugin.load_sound(3).unwrap();
    assert_eq!(sound(&plugin), loaded, "twice is the same");
    let count = plugin.sounds().len();
    assert_eq!(plugin.load_sound(count), Err(Error::UnknownSound(count)));
    assert_eq!((sound(&plugin), plugin.current_sound()), (loaded, Some(3)));
}
