//! The user's own sounds as a host lists and loads them. By itself, since where they are is said to the whole process.

#[path = "common/hosted.rs"]
mod hosted;

use hosted::hosted;
use plugin_host::Error;
use percussion_engine::{factory_patches, Patch};

#[test]
fn ones_own_sounds_come_behind_the_factorys() {
    let data = std::env::temp_dir().join(format!("percussion-own-sounds-{}", std::process::id()));
    let folder = data.join("dsds").join("percussion");
    std::fs::create_dir_all(&folder).unwrap();
    std::env::set_var("XDG_DATA_HOME", &data);
    let own = Patch { name: "Mine".into(), group: "Yours".into(), ..factory_patches()[3].clone() };
    std::fs::write(folder.join("Mine.percussion"), own.to_json()).unwrap();

    let mut plugin = hosted();
    let factory = factory_patches().len();
    assert_eq!(plugin.sounds().len(), factory + 1);
    let last = &plugin.sounds()[factory];
    assert_eq!((last.name.as_str(), last.group.as_str(), last.user), ("Mine", "Yours", true));
    plugin.load_sound(factory).unwrap();
    assert_eq!(Patch::from_json(&plugin.save_state().unwrap()).unwrap(), own);
    assert_eq!(plugin.current_sound(), Some(factory));
    plugin.load_sound(1).unwrap();
    std::fs::remove_file(folder.join("Mine.percussion")).unwrap();
    assert_eq!(plugin.load_sound(factory), Err(Error::Refused("the sound")), "its file is gone");
    assert_eq!(plugin.current_sound(), Some(1));
    drop(plugin);
    let _ = std::fs::remove_dir_all(data);
}
