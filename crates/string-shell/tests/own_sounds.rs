//! The user's own presets as a host lists and loads them. By itself, since where they are is said to the whole process.

mod common;
#[path = "common/hosted.rs"]
mod hosted;

use hosted::{hosted, sound};
use plugin_host::{Error, Notice};
use std::time::{Duration, Instant};
use string_engine::{Kind, Patch};

#[test]
fn ones_own_sounds_come_behind_the_factorys_as_soon_as_they_have_been_read() {
    let kind = Kind::Roots;
    // Sends the presets elsewhere, once, so that it does not do so later.
    common::raw_entry(kind);
    let data = std::env::temp_dir().join(format!("string-shell-own-sounds-{}", std::process::id()));
    let folder = data.join("dsds").join(kind.key());
    std::fs::create_dir_all(&folder).unwrap();
    std::env::set_var("XDG_DATA_HOME", &data);
    // So many that they are still being read when the plugin is there already.
    let own = |i: usize| Patch::named(kind, &format!("Mine {i:03}"), "Late").with("hand_mute", i as f64 as f32 / 1000.0);
    (0..500).for_each(|i| std::fs::write(folder.join(format!("{i}.{}", kind.key())), own(i).to_json()).unwrap());

    let mut plugin = hosted(kind);
    let (factory, begun) = (string_engine::factory_patches(kind).len() * kind.takes().len(), Instant::now());
    let mut told = 0;
    while plugin.sounds().len() < factory + 500 {
        assert_eq!(plugin.sounds().len(), factory, "all or none");
        assert!(begun.elapsed() < Duration::from_secs(60), "they never came");
        std::thread::sleep(Duration::from_millis(2));
        told += plugin.poll().iter().filter(|notice| **notice == Notice::SoundsChanged).count();
    }
    assert!(told <= 1);
    println!("told {told} times after {:?}", begun.elapsed());
    let last = plugin.sounds().last().unwrap();
    assert_eq!((last.name.as_str(), last.group.as_str(), last.user), ("Mine 499", "Late", true));

    plugin.load_sound(factory + 77).unwrap();
    assert_eq!(sound(&plugin), own(77));
    assert_eq!(plugin.current_sound(), Some(factory + 77));
    std::fs::remove_file(folder.join(format!("78.{}", kind.key()))).unwrap();
    assert_eq!(plugin.load_sound(factory + 78), Err(Error::Refused("the sound")), "its file is gone");
    assert_eq!((sound(&plugin), plugin.current_sound()), (own(77), Some(factory + 77)));
    drop(plugin);
    let _ = std::fs::remove_dir_all(data);
}
