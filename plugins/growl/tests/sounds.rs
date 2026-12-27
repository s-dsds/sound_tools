//! The presets as a host lists and loads them, without the window.

#[path = "common/hosted.rs"]
mod hosted;

use bass_engine::{factory_patches, Patch};
use growl::core::{Core, PresetId};
use hosted::{hosted, Playing};
use plugin_host::{Error, Event, Notice, Plugin};
use std::sync::Once;

/// Without the user's own presets.
fn alone() -> Plugin {
    static ELSEWHERE: Once = Once::new();
    ELSEWHERE.call_once(|| std::env::set_var("XDG_DATA_HOME", std::env::temp_dir().join("growl-sounds-tests-no-presets")));
    hosted()
}

fn sound(plugin: &Plugin) -> Patch {
    Patch::from_json(&plugin.save_state().unwrap()).unwrap()
}

/// The lines of the window's browser: name, category, the sound.
fn browser() -> Vec<(String, String, &'static Patch)> {
    let core = Core::with_folder(None);
    let line = |p: &growl::core::Preset| match p.id {
        PresetId::Factory(index) => (p.name.clone(), p.category.clone(), &factory_patches()[index]),
        PresetId::User(_) => panic!("there are no others here"),
    };
    let all = core.presets().iter().map(line).collect();
    core.shutdown();
    all
}

fn heard(mut plugin: Plugin) -> Vec<f32> {
    let mut playing = Playing::new(&mut plugin);
    let (note, mut all) = ([Event::note_on(0, 40, 0.9)], Vec::new());
    for i in 0..24 {
        all.extend_from_slice(playing.block(if i == 0 { &note } else { &[] }));
        // What the engine cannot make by itself is made in the background.
        plugin.poll();
    }
    all
}

#[test]
fn the_list_is_that_of_the_window() {
    let plugin = alone();
    let expected: Vec<_> = browser().into_iter().map(|(name, group, _)| (name, group, false)).collect();
    let listed: Vec<_> = plugin.sounds().iter().map(|s| (s.name.clone(), s.group.clone(), s.user)).collect();
    assert_eq!(listed, expected);
    assert_eq!(listed.len(), factory_patches().len());
    let mut names: Vec<_> = listed.iter().map(|sound| &sound.0).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), listed.len(), "every name is there once");
    println!("Growl: {} sounds, {:?}", listed.len(), listed.iter().take(3).map(|sound| &sound.0).collect::<Vec<_>>());
}

#[test]
fn every_sound_loads_as_the_engine_has_it_and_sounds_like_it() {
    let mut one = alone();
    for (index, (name, _, patch)) in browser().into_iter().enumerate() {
        one.load_sound(index).unwrap();
        assert_eq!(sound(&one), *patch, "{name}");
        assert_eq!(one.current_sound(), Some(index), "{name}");
        let (mut other, mut opened) = (alone(), alone());
        other.load_sound(index).unwrap();
        opened.load_state(patch.to_json().as_bytes()).unwrap();
        assert_eq!(opened.current_sound(), Some(index), "{name}: a project knows it too");
        let made = heard(other);
        assert!(made == heard(opened), "{name} does not sound like itself");
        assert!(made.iter().any(|v| v.abs() > 0.001), "{name} is silent");
    }
}

#[test]
fn a_sound_that_is_loaded_is_news_for_the_project_and_the_parameters_but_not_for_the_list() {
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
