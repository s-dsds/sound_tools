//! The user's own presets as a host lists and loads them. By itself, since where they are is said to the whole process.

#[path = "common/hosted.rs"]
mod hosted;

use bubble_engine::patch::EXTENSION;
use bubble_engine::{factory, Patch};
use hosted::hosted;
use plugin_host::Error;

#[test]
fn ones_own_sounds_come_behind_the_factorys_without_the_window() {
    let data = std::env::temp_dir().join(format!("bubble-own-sounds-{}", std::process::id()));
    let folder = data.join("dsds").join("bubble");
    std::fs::create_dir_all(&folder).unwrap();
    std::env::set_var("XDG_DATA_HOME", &data);
    let own = Patch { name: "Mine".into(), category: "User".into(), ..factory()[5].patch.clone() };
    let file = folder.join(format!("Mine.{EXTENSION}"));
    std::fs::write(&file, own.to_json()).unwrap();

    let mut plugin = hosted();
    let count = factory().len();
    assert_eq!(plugin.sounds().len(), count + 1);
    let last = &plugin.sounds()[count];
    assert_eq!((last.name.as_str(), last.group.as_str(), last.user), ("Mine", "User", true));
    plugin.load_sound(count).unwrap();
    assert_eq!(Patch::from_json(&plugin.save_state().unwrap()).unwrap(), own);
    assert_eq!(plugin.current_sound(), Some(count));
    plugin.load_sound(1).unwrap();
    std::fs::remove_file(&file).unwrap();
    assert_eq!(plugin.load_sound(count), Err(Error::Refused("the sound")), "its file is gone");
    assert_eq!(plugin.current_sound(), Some(1));
    drop(plugin);
    let _ = std::fs::remove_dir_all(data);
}
