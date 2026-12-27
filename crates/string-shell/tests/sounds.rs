//! The presets as a host lists and loads them, without the window.

mod common;
#[path = "common/hosted.rs"]
mod hosted;

use clack_extensions::preset_discovery::{preset_data::Location, PluginPresetLoad};
use common::peak;
use hosted::{heard, hosted, sound};
use plugin_host::{Error, Notice};
use std::ffi::CString;
use string_engine::params::{exposed, table};
use string_engine::{factory_patches, factory_take, Kind, Patch};
use string_shell::core::{Core, PresetId};

/// Every line of the window's browser, once in each of its takes: name, category, the sound.
fn browser(kind: Kind) -> Vec<(String, String, &'static Patch)> {
    let core = Core::with_folder(kind, None);
    let mut all = Vec::new();
    for preset in core.presets().iter() {
        let PresetId::Factory(index) = preset.id else { panic!("there are no others here") };
        for take in 0..kind.takes().len().max(1) {
            let name = kind.takes().get(take).map_or(preset.name.clone(), |t| format!("{} ({})", preset.name, t.name));
            all.push((name, preset.category.clone(), factory_take(kind, index, take)));
        }
    }
    core.shutdown();
    all
}

#[test]
fn the_list_is_that_of_the_window_with_every_take() {
    for kind in Kind::ALL {
        let plugin = hosted(kind);
        let expected: Vec<_> = browser(kind).into_iter().map(|(name, group, _)| (name, group, false)).collect();
        let listed: Vec<_> = plugin.sounds().iter().map(|s| (s.name.clone(), s.group.clone(), s.user)).collect();
        assert_eq!(listed, expected, "{kind:?}");
        assert_eq!(listed.len(), factory_patches(kind).len() * kind.takes().len().max(1));
        let mut names: Vec<_> = listed.iter().map(|sound| &sound.0).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), listed.len(), "{kind:?}: every name is there once");
        let first: Vec<_> = listed.iter().take(3).map(|sound| &sound.0).collect();
        println!("{}: {} sounds, {first:?}", kind.name(), listed.len());
        // It starts with the first one, as the window says too.
        assert_eq!(plugin.current_sound(), listed.iter().position(|s| s.0.starts_with("Init")), "{kind:?}");
    }
}

#[test]
fn every_sound_loads_as_the_engine_has_it_and_sounds_like_it() {
    for kind in Kind::ALL {
        let mut one = hosted(kind);
        let mut silent = Vec::new();
        for (index, (name, _, patch)) in browser(kind).into_iter().enumerate() {
            one.load_sound(index).unwrap();
            assert_eq!(sound(&one), *patch, "{name}");
            assert_eq!(one.current_sound(), Some(index), "{name}");
            let (mut other, mut opened) = (hosted(kind), hosted(kind));
            other.load_sound(index).unwrap();
            opened.load_state(patch.to_json().as_bytes()).unwrap();
            assert_eq!(opened.current_sound(), Some(index), "{name}: a project knows it too");
            // One that plays a groove may begin with a rest: that is listened to for longer.
            let mut made = heard(other, 12);
            assert!(made == heard(opened, 12), "{name} does not sound like itself");
            if peak(&made) < 0.001 {
                let mut again = hosted(kind);
                again.load_sound(index).unwrap();
                made = heard(again, 100);
            }
            if peak(&made) < 0.001 {
                silent.push(name);
            }
        }
        assert!(silent.is_empty(), "{kind:?}: {silent:?}");
    }
}

#[test]
fn a_sound_that_is_loaded_is_news_for_the_project_and_the_parameters_but_not_for_the_list() {
    for kind in Kind::ALL {
        let mut plugin = hosted(kind);
        plugin.poll();
        plugin.load_sound(3).unwrap();
        let notices = plugin.poll();
        assert!(notices.contains(&Notice::StateDirty), "{kind:?}: {notices:?}");
        assert!(notices.iter().any(|n| matches!(n, Notice::ParamsRescanned { values: true, .. })), "{kind:?}: {notices:?}");
        assert!(!notices.contains(&Notice::SoundsChanged));
        let loaded = sound(&plugin);
        for (param, index) in plugin.params().iter().zip(exposed(kind)) {
            let key = &table(kind)[*index].key;
            assert_eq!(plugin.param_value(param.id).map(|shown| shown as f32), loaded.get(key), "{kind:?} {key}");
        }
        plugin.load_sound(3).unwrap();
        assert_eq!(sound(&plugin), loaded, "twice is the same");
        let count = plugin.sounds().len();
        assert_eq!(plugin.load_sound(count), Err(Error::UnknownSound(count)));
        assert_eq!((sound(&plugin), plugin.current_sound()), (loaded, Some(3)));
    }
}

#[test]
fn another_host_loads_a_factory_sound_by_its_name() {
    let mut instance = common::new_instance(Kind::Roots);
    let (name, _, patch) = browser(Kind::Roots).swap_remove(5);
    let mut load = |key: &str| {
        let mut plugin = instance.plugin_handle();
        let presets = plugin.get_extension::<PluginPresetLoad>().unwrap();
        presets.load_from_location(&mut plugin, Location::Plugin, Some(&CString::new(key).unwrap())).is_ok()
    };
    assert!(load(&name));
    assert!(!load("No such sound"));
    assert_eq!(Patch::from_json(Kind::Roots, &common::save(&mut instance)).unwrap(), *patch);
}
