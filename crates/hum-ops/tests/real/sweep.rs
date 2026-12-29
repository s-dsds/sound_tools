//! Risers that a song writer sets by their first row: silent on the drop, whatever the tempo does before it.

use super::common::*;
use hum_ops::Workspace;
use serde_json::json;

/// Four bars of riser, then a kick and an impact on the drop.
fn song(folder: &Folder, tempo: &str) -> Workspace {
    let mut ws = workspace(folder);
    let types = call(&mut ws, "machine_types", json!({}));
    assert!(types.contains("Sweep"), "{types}");
    call(&mut ws, "machine_add", json!({"text":
        "Rise type=Sweep sound=\"Saw Riser\" Length=\"16 beats\" to=\"Master gain=-6dB\"\n\
         Boom type=Sweep sound=\"Deep Impact\" to=\"Master gain=-6dB\"\n\
         Kit type=Pads sound=\"Synthetic\" to=Master"}));
    call(&mut ws, "pattern_write", json!({"pattern": "Build", "rows": 64, "text": "line Rise step=64 C-4"}));
    call(&mut ws, "pattern_write", json!({"pattern": "Drop", "rows": 64, "text": "row: Kit | Boom\n00: C-3 .. 7F | F-2 .. 7F"}));
    call(&mut ws, "sequence_write", json!({"text": "at b1 Build\nat b5 Drop"}));
    call(&mut ws, "automation_write", json!({"target": "Master.Tempo", "points": tempo}));
    ws
}

fn heard(ws: &mut Workspace, at: &str) -> Vec<f32> {
    call(ws, "render", json!({"what": "song", "at": at, "to_sample": format!("At {at}"), "overwrite": true}));
    sound(ws, &format!("At {at}")).channels[0].clone()
}

#[test]
fn a_riser_ends_where_the_kick_of_the_drop_begins_through_tempo_ramps() {
    // Steady; the ramps of a song that goes from 145 to 160 and from there to 200; one within the riser; and a jump in it.
    for tempo in ["b1=145", "b1=145 b5=160", "b1=160 b5=200", "b1=145 hold b3=145 b4=200 hold", "b1=145 hold b3=200 hold"] {
        let folder = Folder::new();
        let mut ws = song(&folder, tempo);
        let (rise, kit) = (heard(&mut ws, "Rise"), heard(&mut ws, "Kit"));
        let top = kit.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let kick = kit.iter().position(|v| v.abs() > 0.005 * top).unwrap();
        let last = rise.iter().rposition(|v| v.abs() > 1e-3).unwrap() + 1;
        let off = (last as f64 - kick as f64) / 48.0;
        println!("{tempo}: the riser is silent {off:.2} ms after the first sound of the kick");
        assert!(off.abs() < 1.0, "{tempo}: {off:.2} ms");
        assert!(power(&rise[kick - 4800..kick - 240]) > 0.001, "{tempo}: full until then");
    }
}

#[test]
fn a_song_keeps_the_length_that_was_typed_and_sounds_the_same_again() {
    let folder = Folder::new();
    let mut ws = song(&folder, "b1=150");
    call(&mut ws, "machine_set", json!({"machine": "Rise", "params": {"Length": "8", "Noise High Cut To": "7 kHz"}}));
    let read = |ws: &mut Workspace| call(ws, "machine_read", json!({"machine": "Rise", "find": "length"}));
    let before = read(&mut ws);
    assert!(before.contains("8 beats"), "a number is beats: {before}");
    let waves = ["Rise", "Boom"].map(|at| heard(&mut ws, at));
    assert!(waves.iter().all(|w| power(w) > 1e-4));
    let place = folder.join("kept");
    call(&mut ws, "song_save", json!({"path": place.to_str().unwrap()}));
    call(&mut ws, "song_open", json!({"path": place.to_str().unwrap(), "discard": true}));
    assert_eq!(read(&mut ws), before);
    assert!(["Rise", "Boom"].map(|at| heard(&mut ws, at)) == waves, "to the last bit");
}
