//! The clean leads in a song: found, added, turned, played, saved and opened again.

use super::common::*;
use serde_json::json;

const ADDED: &str = "Lead type=Raver sound=\"Anthem Lead\" to=\"Master gain=-6dB\"\n\
    Shriek type=Raver sound=\"Hard Screech\" to=\"Master gain=-9dB\"";

#[test]
fn a_clean_lead_and_a_screech_play_and_survive_the_file() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    call(&mut ws, "song_set", json!({"bpm": 160}));
    call(&mut ws, "machine_add", json!({"text": ADDED}));
    let turned = json!({"Low Cut": "300 Hz", "Air": "70 %", "Distortion Quality": "Clean"});
    call(&mut ws, "machine_set", json!({"machine": "Lead", "params": turned}));
    let read = call(&mut ws, "machine_read", json!({"machine": "Lead", "find": "Low Cut"}));
    assert!(read.contains("300 Hz"), "{read}");
    let sounds = call(&mut ws, "machine_read", json!({"machine": "Shriek"}));
    assert!(sounds.contains("Hard Screech"), "{sounds}");
    call(&mut ws, "pattern_write", json!({"pattern": "Tune", "rows": 16, "text": "line Lead step=4 G-5 A#5 D-6 C-6"}));
    call(&mut ws, "pattern_write", json!({"pattern": "Cry", "rows": 16, "text": "line Shriek step=8 G-5 D-6"}));

    let parts = [("Tune", "Lead"), ("Cry", "Shriek")];
    for (what, at) in parts {
        call(&mut ws, "render", json!({"what": what, "at": at, "to_sample": format!("{what} before")}));
    }
    call(&mut ws, "song_save", json!({"path": "lead/song"}));
    call(&mut ws, "song_open", json!({}));
    let opened = call(&mut ws, "song_open", json!({"path": "lead"}));
    assert!(!opened.contains("warning"), "{opened}");
    for (what, at) in parts {
        call(&mut ws, "render", json!({"what": what, "at": at, "to_sample": format!("{what} after")}));
        let (before, after) = (sound(&mut ws, &format!("{what} before")), sound(&mut ws, &format!("{what} after")));
        assert!(power(&before.channels[0]) > 0.0001 && before.channels[0] != before.channels[1], "{what} is heard, and wide");
        assert_eq!(before.channels, after.channels, "{what}: the same to the last bit");
    }
}
