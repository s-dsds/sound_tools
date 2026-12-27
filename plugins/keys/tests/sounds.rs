//! The presets as a host lists and loads them, without the window.

mod common;

use common::{load, rms, Rig, LARGEST, RATE};
use keys::core::{Core, PresetId};
use keys_engine::{factory_patches, Patch};
use plugin_host::{Error, Event, Notice, Plugin};

/// The lines of the window's browser: name, category, the sound.
fn browser() -> Vec<(String, String, &'static Patch)> {
    let core = Core::with_folder(None);
    let line = |p: &keys::core::Preset| match p.id {
        PresetId::Factory(index) => (p.name.clone(), p.category.clone(), &factory_patches()[index]),
        PresetId::User(_) => panic!("there are no others here"),
    };
    let all = core.presets().iter().map(line).collect();
    core.shutdown();
    all
}

fn sound(plugin: &Plugin) -> Patch {
    Patch::from_json(&plugin.save_state().unwrap()).unwrap()
}

/// A chord held for a second, both channels.
fn heard(plugin: &mut Plugin) -> Vec<f32> {
    let mut rig = Rig::new(plugin);
    let chord = [57i16, 61, 64].map(|key| Event::note_on(0, key, 0.8));
    let [mut left, right] = rig.play(RATE as usize, &chord, &[LARGEST]);
    plugin.deactivate(rig.processor).unwrap();
    left.extend(right);
    left
}

#[test]
fn the_list_is_that_of_the_window() {
    let plugin = load();
    let expected: Vec<_> = browser().into_iter().map(|(name, group, _)| (name, group, false)).collect();
    let listed: Vec<_> = plugin.sounds().iter().map(|s| (s.name.clone(), s.group.clone(), s.user)).collect();
    assert_eq!(listed, expected);
    assert_eq!(listed.len(), factory_patches().len());
    let mut names: Vec<_> = listed.iter().map(|sound| &sound.0).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), listed.len(), "every name is there once");
    let shown = plugin.current_sound().map(|i| listed[i].0.clone());
    assert_eq!(shown, Some(sound(&plugin).name), "the one a new instance starts with");
    println!("Keys: {} sounds: {}", listed.len(), listed.iter().map(|s| s.0.as_str()).collect::<Vec<_>>().join(", "));
}

#[test]
fn every_sound_loads_as_the_engine_has_it_and_can_be_played() {
    let mut plugin = load();
    for (index, (name, _, patch)) in browser().into_iter().enumerate() {
        plugin.load_sound(index).unwrap();
        assert_eq!(sound(&plugin), *patch, "{name}");
        assert_eq!(plugin.current_sound(), Some(index), "{name}");
        let mut fresh = load();
        fresh.load_sound(index).unwrap();
        let made = heard(&mut fresh);
        let peak = made.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak > 0.01 && rms(&made) > 0.001, "{name} is silent: {peak}");
        assert!(peak < 1.0, "{name} clips: {peak}");
    }
}

#[test]
fn a_loaded_sound_is_news_for_the_project_and_the_parameters_but_not_for_the_list() {
    let mut plugin = load();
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
