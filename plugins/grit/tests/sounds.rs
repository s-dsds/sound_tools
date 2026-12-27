//! The presets as a host lists and loads them, without the window.

mod common;

use common::{load, music, rms, Rig};
use grit::doc;
use grit::params::{self, DEFS, SOUND};
use grit_engine::factory_presets;
use plugin_host::{Error, Plugin};

/// The parameters of the sound as the host reads them.
fn values(plugin: &Plugin) -> Vec<f64> {
    DEFS[..SOUND].iter().map(|def| plugin.param_value(def.id).unwrap()).collect()
}

/// The name that goes into a project.
fn named(plugin: &Plugin) -> Option<String> {
    doc::load_state(&plugin.save_state().unwrap()).unwrap().preset
}

#[test]
fn the_list_is_that_of_the_window() {
    let plugin = load();
    let listed: Vec<_> = plugin.sounds().iter().map(|s| (s.name.as_str(), s.group.as_str(), s.user)).collect();
    // The menu shows them shelf by shelf, in the order the shelves first appear.
    let presets = factory_presets();
    let mut shelves: Vec<&str> = Vec::new();
    presets.iter().for_each(|p| if !shelves.contains(&p.group) { shelves.push(p.group) });
    let menu = shelves.iter().flat_map(|shelf| presets.iter().filter(move |p| p.group == *shelf));
    assert_eq!(listed, menu.map(|p| (p.name, p.group, false)).collect::<Vec<_>>());
    let mut names: Vec<_> = listed.iter().map(|sound| sound.0).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), listed.len(), "every name is there once");
    assert_eq!(plugin.current_sound(), None, "a new instance has none");
    println!("Grit: {} sounds: {}", listed.len(), listed.iter().map(|s| s.0).collect::<Vec<_>>().join(", "));
}

#[test]
fn every_preset_loads_with_its_values_and_can_be_played_through() {
    let mut plugin = load();
    for (index, preset) in factory_presets().iter().enumerate() {
        let name = preset.name;
        plugin.load_sound(index).unwrap();
        let wanted: Vec<f64> = params::values(&preset.settings).iter().zip(&DEFS).map(|(v, def)| def.sanitize(*v)).collect();
        assert_eq!(values(&plugin), wanted, "{name}");
        assert_eq!(named(&plugin).as_deref(), Some(name));
        assert_eq!(plugin.current_sound(), Some(index), "{name}");
        let mut fresh = load();
        fresh.load_sound(index).unwrap();
        let mut rig = Rig::new(&mut fresh);
        let [left, right] = rig.play(&music(48_000), &[], &[256]);
        assert!(left.iter().chain(&right).all(|x| x.is_finite()), "{name}");
        assert!(rms(&left) > 0.005, "{name} is silent: {}", rms(&left));
        fresh.deactivate(rig.processor).unwrap();
    }
}

#[test]
fn a_preset_loads_while_playing_and_a_place_behind_the_end_is_refused() {
    let mut plugin = load();
    let mut rig = Rig::new(&mut plugin);
    let input = music(4_096);
    rig.play(&input, &[], &[512]);
    plugin.load_sound(3).unwrap();
    rig.play(&input, &[], &[512]);
    let loaded = (values(&plugin), plugin.current_sound());
    assert_eq!(loaded.1, Some(3));
    let count = plugin.sounds().len();
    assert_eq!(plugin.load_sound(count), Err(Error::UnknownSound(count)));
    assert_eq!((values(&plugin), plugin.current_sound()), loaded);
}
