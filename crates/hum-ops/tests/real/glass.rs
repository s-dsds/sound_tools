//! The clean synthesiser as a machine: found, played, and the same again from the file of the song.

use super::common::*;
use hum_song::TrackSpec;
use serde_json::json;

#[test]
fn glass_is_found_plays_and_comes_back_with_the_song() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let types = call(&mut ws, "machine_types", json!({"find": "Glass"}));
    assert!(types.contains("Glass"), "{types}");
    let sounds = call(&mut ws, "machine_types", json!({"type": "Glass"}));
    assert!(sounds.contains("Glass Piano") && sounds.contains("Bright Evening Brass") && sounds.contains("Round Bass"), "{sounds}");

    call(&mut ws, "machine_add", json!({"type": "Glass", "name": "Keys", "sound": "Ballad Glass", "to": ["Master"]}));
    call(&mut ws, "machine_set", json!({"machine": "Keys", "params": {"Bell": "3 dB", "Op 2 Level": "-20 dB"}}));
    let number = ws.song().instruments.iter().map(|i| i.number).next().unwrap();
    pattern(&mut ws, "Chords", 16, &[TrackSpec::notes("Keys", number, 1)], "00: C-5 .. 30\n04: E-5 .. 70\n08: G-5 .. 7F\n0C: === .. ..");
    call(&mut ws, "render", json!({"what": "Chords", "to_sample": "Once"}));
    let once = sound(&mut ws, "Once");
    let quarter = once.frames() / 4;
    let level = |n: usize| 10.0 * power(&once.channels[0][n * quarter..(n + 1) * quarter]).max(1e-20).log10();
    println!("the quarters: {:.1} {:.1} {:.1} {:.1} dB", level(0), level(1), level(2), level(3));
    assert!(level(0) > -60.0 && level(1) > level(0) + 6.0, "velocity is heard");

    let was = call(&mut ws, "machine_read", json!({"machine": "Keys"}));
    call(&mut ws, "song_save", json!({"path": "glass.hum"}));
    call(&mut ws, "song_open", json!({}));
    call(&mut ws, "song_open", json!({"path": folder.join("glass.hum").display().to_string()}));
    assert_eq!(call(&mut ws, "machine_read", json!({"machine": "Keys"})), was);
    call(&mut ws, "render", json!({"what": "Chords", "to_sample": "Twice"}));
    assert!(sound(&mut ws, "Twice").channels == once.channels, "the same to the last bit");
}
