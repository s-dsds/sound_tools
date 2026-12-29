//! The acoustic kit in a song: found, added, played, its microphones wired apart, saved and opened again.

use super::common::*;
use hum_ops::Workspace;
use serde_json::json;

const BEAT: &str = "row: Kit | Kit.Hat Foot
00: C-3 .. 7F
02: F#3 .. 50
04: D-3 .. 70
06: F#3 .. 30 | 80%
07: D-3 .. 20
08: C-3 .. 78 | 0%
0A: F#3 .. 50
0C: D-3 .. 7F
0E: A#3 .. 50";

fn played(folder: &Folder) -> Workspace {
    let mut ws = workspace(folder);
    let types = call(&mut ws, "machine_types", json!({}));
    assert!(types.contains("Drummer"), "{types}");
    let kits = call(&mut ws, "machine_types", json!({"type": "Drummer"}));
    assert!(["Dry Funk", "Tight Ska", "Big Evening", "Open Room", "Soft Sticks"].iter().all(|kit| kits.contains(kit)), "{kits}");
    call(&mut ws, "machine_add", json!({"type": "Drummer", "name": "Kit", "sound": "Tight Ska", "to": ["Master"]}));
    call(&mut ws, "pattern_write", json!({"pattern": "Beat", "rows": 16, "text": BEAT}));
    ws
}

#[test]
fn the_kit_is_found_plays_a_pattern_and_comes_back_with_the_song() {
    let folder = Folder::new();
    let mut ws = played(&folder);
    call(&mut ws, "render", json!({"what": "Beat", "to_sample": "Before"}));
    let before = sound(&mut ws, "Before");
    assert!(power(&before.channels[0]) > 1e-5, "it is heard");
    call(&mut ws, "machine_set", json!({"machine": "Kit", "params": {"Snare Tune": 3, "Mic Room": -20}}));
    call(&mut ws, "render", json!({"what": "Beat", "to_sample": "Tuned"}));
    let tuned = sound(&mut ws, "Tuned");
    call(&mut ws, "song_save", json!({"path": "kit/song"}));
    call(&mut ws, "song_open", json!({}));
    let opened = call(&mut ws, "song_open", json!({"path": "kit"}));
    assert!(!opened.contains("warning"), "{opened}");
    call(&mut ws, "render", json!({"what": "Beat", "to_sample": "After"}));
    let after = sound(&mut ws, "After");
    let same = alike(&tuned.channels[0], &after.channels[0]);
    assert!(same > 0.999 && alike(&before.channels[0], &after.channels[0]) < 0.99, "{same}");
}

#[test]
fn its_microphones_can_be_wired_one_by_one() {
    let folder = Folder::new();
    let mut ws = played(&folder);
    let read = call(&mut ws, "machine_read", json!({"machine": "Kit"}));
    assert!(["Kick", "Snare", "Overheads", "Room"].iter().all(|port| read.contains(port)), "{read}");
    call(&mut ws, "machine_set", json!({"machine": "Kit", "params": {"Direct outs": 1, "Bleed": 0}}));
    call(&mut ws, "cable_remove", json!({"cables": ["Kit -> Master"]}));
    call(&mut ws, "cable_set", json!({"text": "Kit:3 -> Master"}));
    call(&mut ws, "render", json!({"what": "Beat", "to_sample": "Snare"}));
    let snare = sound(&mut ws, "Snare");
    let row = snare.frames() / 16;
    let part = |from: usize, to: usize| power(&snare.channels[0][from * row / 2..to * row / 2]);
    println!("first beat {:.2e}, second {:.2e}", part(0, 7), part(8, 12));
    assert!(part(8, 12) > 100.0 * part(0, 7), "only the snare, on two and four");
}
