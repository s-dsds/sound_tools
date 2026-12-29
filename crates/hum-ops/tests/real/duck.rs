//! Room for the kick, wired as a script does it: on the second input of a Duck, or by the beat through a tempo ramp.

use super::common::*;
use hum_ops::Workspace;
use serde_json::json;

/// The kick on every beat for four bars, from 145 to 200, and one bass note held under it.
fn song(folder: &Folder, duck: &str) -> Workspace {
    let mut ws = workspace(folder);
    call(&mut ws, "machine_add", json!({"text": format!(
        "Kit type=Pads sound=\"Synthetic\" to=Master\nRoom type=Duck {duck} to=Master\nBass type=Raver sound=\"Rolling Sub\" to=Room")}));
    call(&mut ws, "cable_set", json!({"text": "Kit -> Room:2"}));
    let rows: String = (0..16).map(|beat| format!("{:02X}: C-3 .. 7F{}\n", 4 * beat, if beat == 0 { " | A-2 .. 7F" } else { "" })).collect();
    call(&mut ws, "pattern_write", json!({"pattern": "Beat", "rows": 64, "text": format!("row: Kit | Bass\n{rows}")}));
    call(&mut ws, "sequence_write", json!({"text": "at b1 Beat"}));
    call(&mut ws, "automation_write", json!({"target": "Master.Tempo", "points": "b1=145 b5=200"}));
    ws
}

/// A render of the whole song at one machine.
fn heard(ws: &mut Workspace, at: &str) -> Vec<f32> {
    call(ws, "render", json!({"what": "song", "at": at, "to_sample": format!("At {at}"), "overwrite": true}));
    sound(ws, &format!("At {at}")).channels[0].clone()
}

/// The first frame of every kick: it comes out of silence, or well over what is left of the last one.
fn kicks(kit: &[f32]) -> Vec<usize> {
    let mut found: Vec<usize> = Vec::new();
    let top = kit.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    for i in 0..kit.len() {
        let before = kit[i.saturating_sub(600)..i].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let after = kit[i..(i + 240).min(kit.len())].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        if after > 0.2 * top && kit[i].abs() > 2.0 * before + 0.002 * top && found.last().is_none_or(|last| i > last + 4800) {
            found.push(i);
        }
    }
    found
}

/// How loud the bass behind the Duck is, against the one before it, in `ms` milliseconds from `at` on, dB.
fn left(ducked: &[f32], open: &[f32], at: usize, ms: usize) -> f64 {
    let part = |x: &[f32]| power(&x[at..(at + 48 * ms).min(x.len())]);
    10.0 * (part(ducked).max(1e-12) / part(open).max(1e-12)).log10()
}

#[test]
fn the_kick_on_its_second_input_or_the_beat_makes_room_through_a_tempo_ramp() {
    for duck in ["sound=\"Fast Kick Pump\"", "sound=\"Fast Kick Pump\" Trigger=Beat"] {
        let folder = Folder::new();
        let mut ws = song(&folder, duck);
        let (kit, open, ducked) = (heard(&mut ws, "Kit"), heard(&mut ws, "Bass"), heard(&mut ws, "Room"));
        let found = kicks(&kit);
        println!("{duck}: kicks at {found:?}");
        assert_eq!(found.len(), 16);
        // The renders are lined up by the host, whatever the machine is late by.
        for (i, at) in found.iter().enumerate().skip(1) {
            let (down, back) = (left(&ducked, &open, at + 48, 20), left(&ducked, &open, at + 48 * 170, 40));
            let before = left(&ducked, &open, at - 48 * 30, 20);
            println!("  kick {i}: {before:.1} dB before it, {down:.1} dB in its first 20 ms, {back:.1} dB after 170 ms");
            assert!(down < -25.0 && back.abs() < 0.5 && before.abs() < 0.5, "kick {i}");
        }
    }
}

#[test]
fn a_song_keeps_what_was_set() {
    let folder = Folder::new();
    let mut ws = song(&folder, "sound=\"House Swell\" \"Low Back\"=300ms");
    ws.capture("Sound");
    let read = |ws: &mut Workspace| call(ws, "machine_read", json!({"machine": "Room", "find": "low"}));
    let before = read(&mut ws);
    assert!(before.contains("300 ms") && before.contains("24.0 dB"), "{before}");
    let wave = heard(&mut ws, "Room");
    let place = folder.join("kept");
    call(&mut ws, "song_save", json!({"path": place.to_str().unwrap()}));
    call(&mut ws, "song_open", json!({"path": place.to_str().unwrap(), "discard": true}));
    assert_eq!(read(&mut ws), before);
    assert!(heard(&mut ws, "Room") == wave, "and sounds the same");
}

/// Twelve distorted kicks, one every `step` rows of a sixteenth, played by a hub on the kick and on a Duck. The bass gets
/// there late, through a Strip that looks ahead.
fn roll(folder: &Folder, bpm: u32, step: usize, duck: &str) -> Workspace {
    let mut ws = workspace(folder);
    call(&mut ws, "song_set", json!({"bpm": bpm}));
    call(&mut ws, "machine_add", json!({"text": format!(
        "Hits type=note_hub\nKick type=Stomp sound=\"Frenchcore Bounce\" to=Master\nRoom type=Duck {duck} \"Split On\"=Off to=Master\n\
         Tight type=Strip \"Limiter On\"=On to=Room\nBass type=Raver sound=\"Rolling Sub\" to=Tight")}));
    call(&mut ws, "cable_set", json!({"text": "Hits -> Kick notes\nHits -> Room notes\nKick -> Room:2"}));
    // The first `n` of the roll: what differs from one to the next begins with a kick.
    for n in 1..=12 {
        let hit = |row: usize| if row >= 4 && (row - 4) % step == 0 && (row - 4) / step < n { "G-2 .. 7F" } else { "... .. .." };
        let line = |row: usize| format!("{row:02X}: {} | {}\n", hit(row), if row == 0 { "A-2 .. 7F" } else { "... .. .." });
        let text: String = (0..32).map(line).collect();
        call(&mut ws, "pattern_write", json!({"pattern": format!("Roll {n}"), "rows": 32, "text": format!("row: Hits | Bass\n{text}")}));
    }
    ws
}

fn heard_in(ws: &mut Workspace, pattern: &str, at: &str) -> Vec<f32> {
    let name = format!("{pattern} at {at}");
    call(ws, "render", json!({"what": pattern, "at": at, "to_sample": name, "overwrite": true}));
    sound(ws, &name).channels[0].clone()
}

/// The frames at which a sound that was there falls silent.
fn silences(x: &[f32], open: &[f32]) -> Vec<usize> {
    let silent = |i: usize| x[i..(i + 48).min(x.len())].iter().all(|v| *v == 0.0);
    (1..x.len()).filter(|i| x[*i] == 0.0 && x[i - 1] != 0.0 && silent(*i) && power(&open[*i..(i + 480).min(open.len())]) > 1e-6).collect()
}

#[test]
fn every_distorted_kick_of_a_roll_ducks_the_bass_by_its_note() {
    for bpm in [150, 175, 200] {
        for step in [2, 1] {
            let folder = Folder::new();
            let mut ws = roll(&folder, bpm, step, "sound=\"Fast Hard Kick by Notes\"");
            let mut rolls: Vec<_> = (1..=12).map(|n| heard_in(&mut ws, &format!("Roll {n}"), "Kick")).collect();
            rolls.insert(0, vec![0.0; rolls[0].len()]);
            let kicks: Vec<usize> = rolls.windows(2).map(|pair| (0..pair[0].len()).find(|i| pair[0][*i] != pair[1][*i]).unwrap()).collect();
            let (open, ducked) = (heard_in(&mut ws, "Roll 12", "Tight"), heard_in(&mut ws, "Roll 12", "Room"));
            let down = silences(&ducked, &open);
            let after: Vec<i64> = down.iter().zip(&kicks).map(|(down, kick)| *down as i64 - *kick as i64).collect();
            call(&mut ws, "machine_set", json!({"machine": "Room", "params": {"Trigger": "Key"}}));
            let by_ear = silences(&heard_in(&mut ws, "Roll 12", "Room"), &open).len();
            println!("ROLL {bpm} 1/{}: {} ducks for {} kicks, silent {after:?} frames after the first sample; by ear {by_ear}", 16 / step, down.len(), kicks.len());
            assert_eq!((kicks.len(), down.len()), (12, 12));
            assert!(after.iter().all(|frames| frames.abs() <= 48), "within a millisecond");
            // And before each the bass was on its way back.
            for down in &down {
                assert!(power(&ducked[down - 480..down - 240]) > 0.0);
            }
        }
    }
}
