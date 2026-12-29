//! Listening in the middle of a song: a held note, a room that rings, and an output that leads nowhere.

use super::common::*;
use hum_ops::pool;
use hum_song::TrackSpec;
use sample_ops::Sound;
use serde_json::json;

/// Sixteen bars at 120: a chord that is held from bar 3 to bar 12, a note in bar 1, and a room of four
/// seconds beside them.
fn held(ws: &mut hum_ops::Workspace) {
    let (pad, pads) = machine(ws, "com.dsds.raver", "Pad");
    let (room, _) = machine(ws, "com.dsds.space", "Room");
    call(ws, "machine_set", json!({"machine": "Room", "params": {"Decay": "4 s"}}));
    let tracks = [TrackSpec::notes("Pad", pads, 3)];
    let text = "00: C-5 .. 70 \n 10: === \n 20: C-4 .. 60  D#4 .. 50  G-4 .. 50 \n B0: ===  ===  ===";
    let chord = pattern(ws, "Chord", 256, &tracks, text);
    ws.edit("Song", |song| {
        song.connect_audio(pad, room)?;
        let lane = song.add_lane("Pad");
        song.add_clip(lane, 0.0, 64.0, hum_song::ClipContent::Pattern { pattern: chord, first_row: 0 })?;
        song.set_param(hum_song::ParamTarget { machine: song.master_id(), param: hum_song::MASTER_TEMPO }, 120.0)?;
        Ok(())
    })
    .unwrap();
}

fn level(wave: &[f32]) -> f64 {
    10.0 * power(wave).max(1e-20).log10()
}

fn file(folder: &Folder, name: &str) -> Sound {
    pool::read_file(&folder.join("renders").join(name)).unwrap()
}

#[test]
fn a_part_from_the_middle_sounds_as_the_same_bars_of_the_whole_song() {
    let still = json!({"Restart": "On", "Drift": "0%", "LFO 1 Start": "Note", "LFO 2 Start": "Note", "Ensemble": "Off"});
    parts_against_the_whole(still, 0.1);
}

/// This sound of Raver has a chorus and two LFOs, and the room a movement, that run on whether a note sounds or not. It
/// begins the waves of a note where a chance puts them that counts the notes since the start. After a short run-up all of
/// these stand elsewhere, so a held chord beats in another place: only the whole way there is right. How far off it may
/// be is no promise.
#[test]
fn of_what_runs_freely_in_an_instrument_only_the_whole_way_there_is_right() {
    parts_against_the_whole(json!({}), 2.0);
}

/// Bars around and behind the held chord, once after a short run-up, which may be so many decibels off, and once from the
/// start of the song, which may differ by the last bits: blocks are cut where the part begins.
fn parts_against_the_whole(params: serde_json::Value, within: f64) {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    held(&mut ws);
    let free = params.as_object().unwrap().is_empty();
    if !free {
        call(&mut ws, "machine_set", json!({"machine": "Pad", "params": params}));
        call(&mut ws, "machine_set", json!({"machine": "Room", "params": {"Movement": "0%"}}));
    }
    call(&mut ws, "render", json!({"file": "whole", "format": "wav32f", "tail": 0}));
    let whole = file(&folder, "whole.wav");
    let bar = 2 * RATE as usize;
    for (from, to) in [(7, 9), (10, 12), (13, 14)] {
        let words = json!({"from": format!("bar {from}"), "to": format!("bar {to}"), "tail": 0, "format": "wav32f"});
        let with = |more: &[(&str, &str)]| {
            let mut words = words.clone();
            more.iter().for_each(|(name, value)| words[*name] = json!(value));
            words
        };
        let expected = &whole.channels[0][(from - 1) * bar..(to - 1) * bar];
        let text = call(&mut ws, "render", with(&[("file", "short")]));
        assert!(text.contains("run-up    played from bar "), "{text}");
        let part = file(&folder, "short.wav");
        assert_eq!(part.frames(), expected.len());
        let off = level(&part.channels[0]) - level(expected);
        println!("runs freely {free}, bar {from} to {to}: whole {:.2} dB, part {off:+.3} dB", level(expected));
        assert!(level(expected) > -70.0 && off.abs() < within, "bar {from}: {off:+.3} dB beside {:.1}", level(expected));
        call(&mut ws, "render", with(&[("file", "exact"), ("run_up", "whole")]));
        let exact = file(&folder, "exact.wav");
        assert!(exact.channels[0].iter().zip(expected).all(|(a, b)| (a - b).abs() < 1e-5), "bar {from}");
        for name in ["short.wav", "exact.wav"] {
            std::fs::remove_file(folder.join("renders").join(name)).unwrap();
        }
    }
    // Without it the note is missing: that was the fault.
    let text = call(&mut ws, "render", json!({"file": "cold", "from": "bar 7", "to": "bar 9", "tail": 0, "run_up": "none"}));
    assert!(text.contains("begun in silence at bar 7"), "{text}");
    assert!(level(&file(&folder, "cold.wav").channels[0]) < -100.0);
}

#[test]
fn an_output_that_sounds_and_has_no_cable_is_named() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let (kit, number) = machine(&mut ws, "com.dsds.pads", "Kit");
    let text = "00: C-3 \n 04: ...  D-3 \n 08: C-3 \n 0C: ...  D-3";
    let hits = pattern(&mut ws, "Hits", 16, &[TrackSpec::notes("Kit", number, 2)], text);
    ws.edit("Song", |song| {
        let lane = song.add_lane("Kit");
        Ok(song.add_clip(lane, 0.0, 4.0, hum_song::ClipContent::Pattern { pattern: hits, first_row: 0 })?)
    })
    .unwrap();
    let text = call(&mut ws, "measure", json!({}));
    assert!(!text.contains("no cable leads"), "{text}");
    call(&mut ws, "machine_set", json!({"machine": "Kit", "params": {"Pad 3 Output": "Out 2"}}));
    for (tool, words) in [("measure", json!({})), ("render", json!({"file": "kit"})), ("measure", json!({"each": "machine"}))] {
        let text = call(&mut ws, tool, words);
        let lines: Vec<&str> = text.lines().filter(|line| line.contains("no cable leads from this output")).collect();
        assert!(lines.len() == 1 && lines[0].contains("Kit (Out 2) sounds (peak -"), "{text}");
    }
    let master = ws.song().master_id();
    ws.edit("Cable", |song| Ok(song.connect_audio((kit, 1), (master, 0))?)).unwrap();
    assert!(!call(&mut ws, "measure", json!({})).contains("no cable leads"));
}

/// The direct outs of Drummer repeat what its first output has: whoever leaves some without a cable has lost nothing.
#[test]
fn a_microphone_of_the_drummer_without_a_cable_is_no_loss() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let (_, number) = machine(&mut ws, "com.dsds.drummer", "Kit");
    let hits = pattern(&mut ws, "Hits", 16, &[TrackSpec::notes("Kit", number, 1)], "00: C-3 \n 04: D-3 \n 08: C-3 \n 0C: D-3");
    ws.edit("Song", |song| {
        let lane = song.add_lane("Kit");
        Ok(song.add_clip(lane, 0.0, 4.0, hum_song::ClipContent::Pattern { pattern: hits, first_row: 0 })?)
    })
    .unwrap();
    call(&mut ws, "machine_set", json!({"machine": "Kit", "params": {"Direct outs": "On"}}));
    let text = call(&mut ws, "measure", json!({}));
    assert!(text.contains("loudness") && !text.contains("no cable leads"), "{text}");
}
