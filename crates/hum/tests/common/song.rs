//! A small song of real plugins, as a file.

use super::plugins;
use super::Home;
use hum_engine::{Engine, Plugins};
use hum_link::Link;
use hum_song::{Builder, MachineId, TrackSpec};
use std::path::PathBuf;

/// Two bars at 120 beats per minute: an upright bass through the dub rig in the first pattern, "A", then the bass
/// alone up an octave in "B". Four seconds. The folder of the song is `small` in the home.
pub fn small(home: &Home) -> PathBuf {
    static ONCE: std::sync::Once = std::sync::Once::new();
    // Plugins look for the user's presets. They are to find none.
    ONCE.call_once(|| {
        for name in ["XDG_DATA_HOME", "XDG_CONFIG_HOME", "XDG_CACHE_HOME"] {
            std::env::set_var(name, std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("home"));
        }
    });
    let mut engine = Engine::new(Plugins { folders: vec![plugins::folder().to_owned()], ..Plugins::default() }, 48_000);
    engine.rescan().unwrap();
    let mut b = Builder::new("Small", 120.0);
    let mut add = |b: &mut Builder, id: &str, name: &str| -> MachineId {
        let template = engine.template("clap", id).unwrap();
        b.plugin(name, id, template.ports, template.params)
    };
    let bass = add(&mut b, "com.dsds.upright", "Bass");
    let rig = add(&mut b, "com.dsds.dubwise", "Rig");
    b.through(bass, rig);
    b.volume(0.5);
    let number = b.instrument(bass);
    let tracks = [TrackSpec::notes("Bass", number, 1)];
    let first = b.pattern("A", 16, &tracks, "00: C-3 .. 7F \n 08: G-2 .. 60 \n 0E: ===");
    let second = b.pattern("B", 16, &tracks, "00: C-4 .. 7F \n 0E: ===");
    b.play(first, 0.0);
    b.play(second, 4.0);
    let folder = home.path("small");
    std::fs::create_dir_all(&folder).unwrap();
    hum_song::save(&b.build(), &folder.join(hum_song::FILE_NAME)).unwrap();
    folder
}
