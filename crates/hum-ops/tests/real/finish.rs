//! The end of the chain: a machine for the master that makes a song loud and keeps it under its ceiling.

use super::common::*;
use serde_json::json;

/// The number before a word: "-9.4 LUFS".
fn before(text: &str, word: &str) -> f64 {
    let at = text.find(word).unwrap_or_else(|| panic!("no {word} in {text}"));
    let number = text[..at].trim_end().rsplit([' ', '\n', '(']).next().unwrap();
    number.parse().unwrap_or_else(|_| panic!("{number} before {word} in {text}"))
}

#[test]
fn a_mix_through_finish_gets_louder_and_the_song_remembers_how() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let types = call(&mut ws, "machine_types", json!({"find": "Finish"}));
    assert!(types.contains("Finish") && types.contains("effect"), "{types}");
    let sounds = call(&mut ws, "machine_types", json!({"type": "Finish"}));
    assert!(sounds.contains("Bass Music") && sounds.contains("Clip Above"), "{sounds}");

    let (_, pads) = machine(&mut ws, "com.dsds.pads", "Drummer");
    pattern(&mut ws, "Groove", 16, &[hum_song::TrackSpec::notes("Drums", pads, 1)], "00: C-3 .. 7F\n04: D-3 .. 70\n08: C-3 .. 78\n0C: D-3 .. 7F");
    call(&mut ws, "machine_add", json!({"type": "Finish", "name": "End", "sound": "Clean and Loud", "to": ["Master"]}));
    call(&mut ws, "cable_remove", json!({"cables": ["Drummer -> Master"]}));
    call(&mut ws, "cable_set", json!({"cables": [{"from": "Drummer", "to": "End"}]}));
    let mut loud = |drive: &str| {
        call(&mut ws, "machine_set", json!({"machine": "End", "params": {"Drive": drive}}));
        let text = call(&mut ws, "measure", json!({"what": "Groove", "at": "End"}));
        before(&text, " LUFS")
    };
    let (quiet, pushed) = (loud("0 dB"), loud("9 dB"));
    assert!(pushed > quiet + 2.0, "{quiet} and {pushed}");

    let was = call(&mut ws, "machine_read", json!({"machine": "End"}));
    assert!(was.contains("Clean and Loud") || was.contains("Drive"), "{was}");
    call(&mut ws, "song_save", json!({"path": "loud.hum"}));
    call(&mut ws, "song_open", json!({}));
    call(&mut ws, "song_open", json!({"path": folder.join("loud.hum").display().to_string()}));
    assert_eq!(call(&mut ws, "machine_read", json!({"machine": "End"})), was);
    let text = call(&mut ws, "measure", json!({"what": "Groove", "at": "End"}));
    assert_eq!(before(&text, " LUFS"), pushed);
}
