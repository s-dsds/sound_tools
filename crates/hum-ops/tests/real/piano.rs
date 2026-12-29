//! The acoustic piano in a song: found, added, played with its pedal, saved and opened again.

use super::common::*;
use serde_json::json;

const CHORDS: &str = "row: Piano | Piano | Piano | Piano.Pedal
00: C-3 .. 60 | E-4 .. 58 | G-4 .. 5C | 100%
04: OFF | OFF | OFF
08: C-3 .. 7F | E-4 .. 7F | G-4 .. 7F | 0%
0A: OFF | OFF | OFF";

#[test]
fn the_piano_is_found_plays_with_its_pedal_and_comes_back_with_the_song() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    assert!(call(&mut ws, "machine_types", json!({"find": "Piano"})).contains("Piano: plays notes"));
    let sounds = call(&mut ws, "machine_types", json!({"type": "Piano"}));
    let all = ["Upright Dry", "Dance Hall Upright", "Soft Felt", "Studio Grand", "Bright Evening Grand"];
    assert!(all.iter().all(|sound| sounds.contains(sound)), "{sounds}");
    call(&mut ws, "machine_add", json!({"type": "Piano", "name": "Piano", "sound": "Dance Hall Upright", "to": ["Master"]}));
    call(&mut ws, "pattern_write", json!({"pattern": "Chords", "rows": 16, "text": CHORDS}));
    call(&mut ws, "render", json!({"what": "Chords", "to_sample": "Before"}));
    let before = sound(&mut ws, "Before");
    let row = before.frames() / 16;
    let part = |from: usize, to: usize| power(&before.channels[0][from * row..to * row]);
    println!("held {:.2e}, by the pedal {:.2e}, damped {:.2e}", part(2, 4), part(5, 7), part(13, 15));
    assert!(part(0, 2) > 1e-5, "it is heard");
    assert!(part(5, 7) > 0.05 * part(2, 4) && part(13, 15) < 1e-3 * part(5, 7), "the pedal holds what the keys let go");

    call(&mut ws, "machine_set", json!({"machine": "Piano", "params": {"Hammer": "20 %", "Detune": 0.3, "Tune": 2}}));
    call(&mut ws, "render", json!({"what": "Chords", "to_sample": "Set"}));
    let set = sound(&mut ws, "Set");
    let was = call(&mut ws, "machine_read", json!({"machine": "Piano"}));
    call(&mut ws, "song_save", json!({"path": "piano/song"}));
    call(&mut ws, "song_open", json!({}));
    let opened = call(&mut ws, "song_open", json!({"path": "piano"}));
    assert!(!opened.contains("warning"), "{opened}");
    assert_eq!(call(&mut ws, "machine_read", json!({"machine": "Piano"})), was);
    call(&mut ws, "render", json!({"what": "Chords", "to_sample": "After"}));
    let after = sound(&mut ws, "After");
    let same = alike(&set.channels[0], &after.channels[0]);
    assert!(same > 0.999 && alike(&before.channels[0], &after.channels[0]) < 0.99, "{same}");
}
