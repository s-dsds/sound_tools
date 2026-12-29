//! The hard kick in a song: found, added with a sound, played, saved and opened again.

use super::common::*;
use sample_ops::Sound;
use serde_json::json;

const ADDED: &str = "Stomp type=Stomp sound=\"Raw Bite\" to=\"Master gain=-6dB\"\n\
    Low type=Stomp sound=\"Tail Bass\" to=\"Master gain=-6dB\"";

#[test]
fn a_kick_and_a_bass_of_its_tail_play_and_survive_the_file() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let types = call(&mut ws, "machine_types", json!({}));
    assert!(types.contains("Stomp"), "{types}");
    call(&mut ws, "song_set", json!({"bpm": 150}));
    call(&mut ws, "machine_add", json!({"text": ADDED}));
    call(&mut ws, "machine_set", json!({"machine": "Low", "params": {"Scream To": "1500 Hz"}}));
    call(&mut ws, "pattern_write", json!({"pattern": "Kicks", "rows": 32, "text": "hits Stomp G-2 X..."}));
    call(&mut ws, "pattern_write", json!({"pattern": "Line", "rows": 16, "text": "line Low step=4 G-2 A#2 F-2 G-2"}));
    let sounds = call(&mut ws, "machine_read", json!({"machine": "Stomp"}));
    assert!(sounds.contains("Raw Bite"), "{sounds}");

    call(&mut ws, "render", json!({"what": "Kicks", "at": "Stomp", "to_sample": "Kicks before"}));
    call(&mut ws, "render", json!({"what": "Line", "at": "Low", "to_sample": "Line before"}));
    let kicks = sound(&mut ws, "Kicks before");
    // A beat at 150 is 19200 frames. Every kick is the first one again, and none slides out of the last.
    let beat = |sound: &Sound, n: usize| sound.channels[0][19_200 * n..][..19_000].to_vec();
    for n in 1..8 {
        let (late, same) = fit(&beat(&kicks, 0), &beat(&kicks, n), 4);
        assert!(late == 0 && same > 0.999, "kick {n}: {late} frames late, {same:.5} alike");
    }

    call(&mut ws, "song_save", json!({"path": "kick/song"}));
    call(&mut ws, "song_open", json!({}));
    let opened = call(&mut ws, "song_open", json!({"path": "kick"}));
    assert!(!opened.contains("warning"), "{opened}");
    for (what, at) in [("Kicks", "Stomp"), ("Line", "Low")] {
        call(&mut ws, "render", json!({"what": what, "at": at, "to_sample": format!("{what} after")}));
        let (before, after) = (sound(&mut ws, &format!("{what} before")), sound(&mut ws, &format!("{what} after")));
        assert!(power(&before.channels[0]) > 0.001, "{what} is heard");
        assert_eq!(before.channels, after.channels, "{what}: the same to the last bit");
    }
}
