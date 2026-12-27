//! The presets as a host lists and loads them, without the window.

#[path = "common/hosted.rs"]
mod hosted;

use hosted::{hosted, Playing};
use layers_engine::presets::presets;
use layers_engine::{State, PARAMS};
use plugin_host::{Error, Event, Notice, Plugin};

fn sound(plugin: &Plugin) -> State {
    State::from_json(&plugin.save_state().unwrap()).unwrap()
}

/// Every parameter, the defaults too.
fn values(state: &State) -> Vec<f32> {
    (0..PARAMS.len()).map(|i| state.value(i)).collect()
}

/// A note on C-3, where the drums are at their own pitch, for half a second.
fn heard(plugin: &mut Plugin) -> Vec<f32> {
    let mut playing = Playing::new(plugin);
    let (note, mut all) = ([Event::note_on(0, 36, 1.0)], Vec::new());
    for i in 0..47 {
        all.extend_from_slice(playing.block(if i == 0 { &note } else { &[] }));
        plugin.poll();
    }
    plugin.deactivate(playing.processor).unwrap();
    all
}

#[test]
fn the_list_is_that_of_the_windows_menu() {
    let plugin = hosted();
    let listed: Vec<_> = plugin.sounds().iter().map(|s| (s.name.as_str(), s.group.as_str(), s.user)).collect();
    // The menu has a submenu for each group, in the order they first appear.
    let all = presets();
    let mut groups: Vec<&str> = Vec::new();
    all.iter().for_each(|p| if !groups.contains(&p.group) { groups.push(p.group) });
    let menu = groups.iter().flat_map(|group| all.iter().filter(move |p| p.group == *group));
    assert_eq!(listed, menu.map(|p| (p.name, p.group, false)).collect::<Vec<_>>());
    let mut names: Vec<_> = listed.iter().map(|sound| sound.0).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), listed.len(), "every name is there once");
    assert_eq!(plugin.current_sound(), Some(0), "the one a new instance starts with");
    println!("Layers: {} sounds: {}", listed.len(), listed.iter().map(|s| s.0).collect::<Vec<_>>().join(", "));
}

#[test]
fn every_preset_loads_as_the_engine_has_it_and_can_be_played() {
    let mut plugin = hosted();
    for (index, preset) in presets().into_iter().enumerate() {
        let name = preset.name;
        plugin.load_sound(index).unwrap();
        let loaded = sound(&plugin);
        let expected = State::from_json(&preset.state.to_json()).unwrap();
        assert_eq!(loaded.instrument, expected.instrument, "{name}");
        assert_eq!(values(&loaded), values(&expected), "{name}");
        assert_eq!(plugin.current_sound(), Some(index), "{name}");
        let mut fresh = hosted();
        fresh.load_sound(index).unwrap();
        let peak = heard(&mut fresh).iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak > 0.05, "{name} is silent: {peak}");
        assert!(peak <= 1.0, "{name} clips at the output: {peak}");
    }
}

#[test]
fn a_loaded_preset_is_news_for_the_project_and_the_parameters_but_not_for_the_list() {
    let mut plugin = hosted();
    plugin.poll();
    plugin.load_sound(3).unwrap();
    let (notices, loaded) = (plugin.poll(), sound(&plugin));
    assert!(notices.contains(&Notice::StateDirty), "{notices:?}");
    assert!(notices.iter().any(|n| matches!(n, Notice::ParamsRescanned { values: true, .. })), "{notices:?}");
    assert!(!notices.contains(&Notice::SoundsChanged));
    let count = plugin.sounds().len();
    assert_eq!(plugin.load_sound(count), Err(Error::UnknownSound(count)));
    assert_eq!((sound(&plugin).instrument, plugin.current_sound()), (loaded.instrument, Some(3)));
}

#[test]
fn a_project_knows_its_preset_and_a_renamed_instrument_is_none_of_them() {
    let mut plugin = hosted();
    plugin.load_sound(5).unwrap();
    let mut other = hosted();
    other.load_state(&plugin.save_state().unwrap()).unwrap();
    assert_eq!(other.current_sound(), Some(5));
    let mut own = sound(&plugin);
    own.instrument.name = "Something of my own".into();
    other.load_state(&own.to_json()).unwrap();
    assert_eq!(other.current_sound(), None);
}
