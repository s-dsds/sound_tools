//! An effect that widens what stands in the middle, as a song wires it in.

use super::common::*;
use serde_json::json;

/// How alike both sides are, from the line "stereo    correlation 0.62, ...".
fn alike(text: &str) -> f64 {
    let rest = text.split("correlation ").nth(1).unwrap_or_else(|| panic!("no correlation in {text}"));
    let number = rest.split([',', ' ']).next().unwrap();
    number.parse().unwrap_or_else(|_| panic!("{number} in {text}"))
}

#[test]
fn a_synth_in_the_middle_gets_wide_and_the_song_remembers_how() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let types = call(&mut ws, "machine_types", json!({"find": "Sway"}));
    assert!(types.contains("Sway") && types.contains("effect"), "{types}");
    let sounds = call(&mut ws, "machine_types", json!({"type": "Sway"}));
    assert!(sounds.contains("Clean Guitar Chorus") && sounds.contains("Low Keep"), "{sounds}");

    let (_, synth) = machine(&mut ws, "com.dsds.raver", "Synth");
    pattern(&mut ws, "Chords", 16, &[hum_song::TrackSpec::notes("Synth", synth, 1)], "00: C-5 .. 70\n08: G-4 .. 70");
    call(&mut ws, "machine_add", json!({"type": "Sway", "name": "Wide", "sound": "Wide Electric Piano", "to": ["Master"]}));
    call(&mut ws, "cable_remove", json!({"cables": ["Synth -> Master"]}));
    call(&mut ws, "cable_set", json!({"cables": ["Synth -> Wide"]}));
    let mut wide = |params: serde_json::Value| {
        call(&mut ws, "machine_set", json!({"machine": "Wide", "params": params}));
        call(&mut ws, "measure", json!({"what": "Chords", "at": "Wide"}))
    };
    let dry = alike(&wide(json!({"Mix": "0 %"})));
    let moving = alike(&wide(json!({"Mix": "50 %"})));
    assert!(moving < dry - 0.1, "{moving} and {dry}");
    // Words and notes are understood.
    let text = wide(json!({"Kind": "Phaser", "Stages": "6", "Rate Sync": "1 Bar", "Feedback": "25 %"}));

    let was = call(&mut ws, "machine_read", json!({"machine": "Wide"}));
    assert!(was.contains("Phaser") && was.contains("1 Bar"), "{was}");
    call(&mut ws, "song_save", json!({"path": "wide.hum"}));
    call(&mut ws, "song_open", json!({}));
    call(&mut ws, "song_open", json!({"path": folder.join("wide.hum").display().to_string()}));
    assert_eq!(call(&mut ws, "machine_read", json!({"machine": "Wide"})), was);
    assert_eq!(alike(&call(&mut ws, "measure", json!({"what": "Chords", "at": "Wide"}))), alike(&text));
}
