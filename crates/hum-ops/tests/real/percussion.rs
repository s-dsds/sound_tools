//! Hand drums and a shaker in a song: found, added, played from the two patterns of the card, saved and opened again.

use super::common::*;
use serde_json::json;

const CONGAS: &str = "row: Perc
00: C#3 .. 48
01: D#3 .. 28
02: F-3 .. 68
03: D#3 .. 30
04: C#3 .. 40
05: D#3 .. 28
06: E-3 .. 70
07: E-3 .. 5C
08: C#3 .. 48
09: D#3 .. 28
0A: F-3 .. 6C
0B: D-3 .. 74
0C: C#3 .. 38
0D: D-3 .. 60
0E: E-3 .. 72
0F: E-3 .. 50";

const SHAKER: &str = "row: Perc
00: E-4 .. 68
01: F-4 .. 30
02: E-4 .. 48
03: F-4 .. 38
04: E-4 .. 70
05: F-4 .. 30
06: E-4 .. 48
07: F-4 .. 3C
08: E-4 .. 68
09: F-4 .. 30
0A: E-4 .. 48
0B: F-4 .. 38
0C: E-4 .. 72
0D: F-4 .. 34
0E: E-4 .. 4C
0F: F-4 .. 44";

#[test]
fn hands_and_a_shaker_are_found_play_their_patterns_and_come_back_with_the_song() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let types = call(&mut ws, "machine_types", json!({}));
    assert!(types.contains("Percussion"), "{types}");
    let sounds = call(&mut ws, "machine_types", json!({"type": "Percussion"}));
    assert!(["Funk Congas", "Evening Percussion", "Street Corner", "Dry Close"].iter().all(|s| sounds.contains(s)), "{sounds}");
    call(&mut ws, "machine_add", json!({"type": "Percussion", "name": "Perc", "sound": "Funk Congas", "to": ["Master"]}));
    for (name, text) in [("Congas", CONGAS), ("Shaker", SHAKER)] {
        call(&mut ws, "pattern_write", json!({"pattern": name, "rows": 16, "text": text}));
        call(&mut ws, "render", json!({"what": name, "to_sample": name}));
        let heard = sound(&mut ws, name);
        let row = heard.frames() / 16;
        let each: Vec<f32> = (0..16).map(|i| power(&heard.channels[0][i * row..(i + 1) * row])).collect();
        assert!(each.iter().all(|p| *p > 1e-8), "{name}: every sixteenth is heard, {each:?}");
    }
    let before = sound(&mut ws, "Congas");
    call(&mut ws, "machine_set", json!({"machine": "Perc", "params": {"Skins Tune": 3, "Room": 0.6}}));
    call(&mut ws, "render", json!({"what": "Congas", "to_sample": "Tuned"}));
    let tuned = sound(&mut ws, "Tuned");
    call(&mut ws, "song_save", json!({"path": "perc/song"}));
    call(&mut ws, "song_open", json!({}));
    let opened = call(&mut ws, "song_open", json!({"path": "perc"}));
    assert!(!opened.contains("warning"), "{opened}");
    call(&mut ws, "render", json!({"what": "Congas", "to_sample": "After"}));
    let after = sound(&mut ws, "After");
    let same = alike(&tuned.channels[0], &after.channels[0]);
    assert!(same > 0.999 && alike(&before.channels[0], &after.channels[0]) < 0.99, "{same}");
}
