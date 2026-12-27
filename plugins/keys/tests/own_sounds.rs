//! The user's own presets as a host lists and loads them. By itself, since where they are is said to the whole process.

mod common;

use keys_engine::{factory_patches, Patch};
use plugin_host::{Error, Host, Plugin, PluginFile};
use std::path::Path;
use std::time::{Duration, Instant};

#[test]
fn ones_own_sounds_come_behind_the_factorys_as_soon_as_they_have_been_read() {
    let data = std::env::temp_dir().join(format!("keys-own-sounds-{}", std::process::id()));
    let folder = data.join("dsds").join("keys");
    std::fs::create_dir_all(&folder).unwrap();
    std::env::set_var("XDG_DATA_HOME", &data);
    // So many that they are still being read when the plugin is there already.
    let own = |i: usize| Patch { name: format!("Mine {i:03}"), category: "Late".into(), ..factory_patches()[i % 5].clone() };
    (0..500).for_each(|i| std::fs::write(folder.join(format!("{i}.keys")), own(i).to_json()).unwrap());

    // Not `common::load`: that sends the plugin elsewhere for its presets.
    // SAFETY: the entry is the plugin's own, made by clack.
    let file = unsafe { PluginFile::linked(&keys::clap_entry, Path::new("/tests/keys.clap")) }.unwrap();
    let host = Host { name: "tests".into(), vendor: "dsds".into(), url: String::new(), version: "0".into() };
    let mut plugin: Plugin = file.load(keys::PLUGIN_ID, &host).unwrap();
    let (factory, begun) = (factory_patches().len(), Instant::now());
    while plugin.sounds().len() < factory + 500 {
        assert_eq!(plugin.sounds().len(), factory, "all or none");
        assert!(begun.elapsed() < Duration::from_secs(60), "they never came");
        std::thread::sleep(Duration::from_millis(2));
        plugin.poll();
    }
    let last = plugin.sounds().last().unwrap();
    assert_eq!((last.name.as_str(), last.group.as_str(), last.user), ("Mine 499", "Late", true));
    let sound = |plugin: &Plugin| Patch::from_json(&plugin.save_state().unwrap()).unwrap();
    plugin.load_sound(factory + 77).unwrap();
    assert_eq!((sound(&plugin), plugin.current_sound()), (own(77), Some(factory + 77)));
    std::fs::remove_file(folder.join("78.keys")).unwrap();
    assert_eq!(plugin.load_sound(factory + 78), Err(Error::Refused("the sound")), "its file is gone");
    assert_eq!((sound(&plugin), plugin.current_sound()), (own(77), Some(factory + 77)));
    drop(plugin);
    let _ = std::fs::remove_dir_all(data);
}
