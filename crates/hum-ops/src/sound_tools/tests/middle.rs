//! What the answers say of a part from the middle, of notes that are held too long and of outputs that lead nowhere.

use super::listening::{listening, song_with};
use super::*;
use hum_link::RunUp;
use hum_song::{Builder, MachineId, TrackSpec};

#[test]
fn a_part_from_the_middle_says_from_where_it_was_played_and_can_be_told() {
    let folder = Folder::new();
    let mut ws = listening(&folder, song_with(&["Drums", "Bass"]));
    let text = call(&mut ws, "measure", json!({"from": "bar 9", "to": "bar 11"}));
    assert!(text.contains("\nrun-up    played from bar 5 on, 8.00 s before bar 9, unheard, with held notes"), "{text}");
    call(&mut ws, "measure", json!({"from": "bar 9", "to": "bar 11", "run_up": "whole"}));
    let text = call(&mut ws, "measure", json!({"from": "bar 9", "to": "bar 11", "run_up": "none"}));
    assert!(text.contains("\nrun-up    none: begun in silence at bar 9, so notes that began before it"), "{text}");
    let run_ups: Vec<RunUp> = stage(&mut ws).rendered.iter().map(|render| render.run_up).collect();
    assert_eq!(run_ups, [RunUp::Short, RunUp::From(0.0), RunUp::None]);
    // All of the song has none, nor has a pattern.
    for words in [json!({}), json!({"what": "Bass A"})] {
        assert!(!call(&mut ws, "measure", words).contains("run-up"));
    }
    assert!(refused(&mut ws, "measure", json!({"from": "bar 9", "run_up": "long"})).contains("short"));
}

#[test]
fn stems_are_played_from_the_same_place_as_their_mix_and_a_loop_from_its_own_start() {
    let folder = Folder::new();
    let mut ws = listening(&folder, song_with(&["Drums", "Bass"]));
    call(&mut ws, "render", json!({"file": "part", "stems": "machines", "from": "bar 9", "to": "bar 11"}));
    call(&mut ws, "render", json!({"file": "loop", "loop": true, "from": "bar 9", "to": "bar 11"}));
    let run_ups: Vec<RunUp> = stage(&mut ws).rendered.iter().map(|render| render.run_up).collect();
    assert_eq!(run_ups, [RunUp::Short, RunUp::From(16.0), RunUp::From(16.0), RunUp::None]);
}

#[test]
fn a_machine_measured_with_another_run_up_is_listened_to_again() {
    let folder = Folder::new();
    let mut ws = listening(&folder, song_with(&["Drums", "Bass"]));
    for (run_up, rendered) in [("short", 3), ("short", 4), ("none", 7)] {
        call(&mut ws, "measure", json!({"from": "bar 9", "to": "bar 11", "each": "machine", "run_up": run_up}));
        assert_eq!(stage(&mut ws).rendered.len(), rendered, "{run_up}");
    }
}

#[test]
fn a_note_that_nothing_ends_is_told_by_whatever_plays_or_writes_it() {
    let folder = Folder::new();
    let mut b = Builder::new("Pick-up", 120.0);
    let (bass, pad) = (b.synth("Bass", &[]), b.synth("Pad", &[]));
    let tracks = [TrackSpec::notes("Bass", b.instrument(bass), 1), TrackSpec::notes("Pad", b.instrument(pad), 1)];
    b.pattern("Verse", 64, &tracks, "00: C-3 | ... \n 3C: ... | E-4");
    b.pattern("Break", 64, &tracks, "00: C-3 | ...");
    b.lane("Song");
    let mut ws = listening(&folder, b.song);
    let held = "a note is held 8 bars longer than its pattern: E-4 at Pad row 3C of Verse, from bar 4 beat 4 to bar 13";
    let text = call(&mut ws, "sequence_write", json!({"text": "lane Song: Verse, Break x2"}));
    assert!(text.contains(&format!("Warning: {held}")), "{text}");
    assert!(call(&mut ws, "measure", json!({})).contains(held));
    assert!(call(&mut ws, "render", json!({"file": "a"})).contains(&format!("warning: {held}")));
    assert!(!call(&mut ws, "measure", json!({"to": "bar 5"})).contains(" is held "), "it is not over its end there");
    let text = call(&mut ws, "sequence_write", json!({"text": "lane Song: Verse x3"}));
    assert!(!text.contains(" is held "), "{text}");
}

#[test]
fn an_output_without_a_cable_is_named_with_its_peak() {
    let folder = Folder::new();
    let mut song = song_with(&["Drums"]);
    let drums = song.machines[1].id;
    song.machine_mut(drums).unwrap().ports.audio_out = vec!["Main".into(), "Snare".into()];
    let mut ws = listening(&folder, song);
    stage(&mut ws).leads_nowhere = vec![(MachineId(drums.0), 1, 0.25)];
    let words = "Drums (Snare) sounds (peak -12 dB) and is not heard: no cable leads from this output";
    assert!(call(&mut ws, "measure", json!({})).contains(&format!("- {words}")));
    assert!(call(&mut ws, "render", json!({"file": "a"})).contains(&format!("warning: {words}")));
}
