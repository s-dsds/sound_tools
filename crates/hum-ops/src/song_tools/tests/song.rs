//! guide, song_read, song_build, song_set and history.

use super::Bench;
use crate::text::samples::{renumbered, rich};
use crate::Workspace;
use hum_link::Fake;
use serde_json::json;

#[test]
fn the_guide_says_what_it_has_and_every_topic_fits_one_answer() {
    let mut bench = Bench::new();
    let start = bench.call("guide", json!({}));
    assert!(start.contains("C-5 is middle C") && start.contains("HEX"));
    let tool = bench.toolbox.tool("guide").unwrap().clone();
    for topic in tool.schema["properties"]["topic"]["enum"].as_array().unwrap() {
        let text = bench.call("guide", json!({"topic": topic}));
        assert!(text.len() > 1000 && !text.contains("more lines"), "{topic}");
        assert!(text.lines().all(|line| line.chars().count() <= 130), "{topic}");
        assert!(tool.description.contains(topic.as_str().unwrap()) || topic == "start", "{topic} is named in the description");
    }
    assert!(bench.refused("guide", json!({"topic": "cooking"})).contains("song_text"));
}

#[test]
fn the_overview_shows_the_song_and_what_is_wrong_with_it() {
    let mut bench = Bench::small();
    bench.call("pattern_write", json!({"pattern": "Idle", "text": "row: Bass\n00: C-3"}));
    let text = bench.call("song_read", json!({}));
    for wanted in [
        "Song \"Small\"",
        "120 BPM",
        "length 4 bars, 16 beats, 0:08",
        "01 Drums (Test Synth) -> Master 0 dB",
        "02 Bass (Test Synth) -> Master -6 dB, Echo -12 dB",
        "-- Heat (macro) -> Bass.Tone",
        "Beat rows=16, in 1 clip: Drums, Bass",
        "Main: bar 1 Beat x3, bar 4 Fill",
        "pattern Idle is not in the sequence",
    ] {
        assert!(text.contains(wanted), "{wanted}\n{text}");
    }
}

#[test]
fn every_part_can_be_read_of_any_song() {
    for mut bench in [Bench::new(), Bench::small(), Bench::full()] {
        for part in ["overview", "machines", "cables", "instruments", "patterns", "samples", "sequence", "automation", "all"] {
            assert!(!bench.call("song_read", json!({"part": part})).is_empty(), "{part}");
        }
    }
    let mut bench = Bench::small();
    let error = bench.refused("song_read", json!({"part": "everything"}));
    assert!(error.contains("overview, machines"), "{error}");
}

#[test]
fn the_parts_of_a_song_can_be_sent_back_and_change_nothing() {
    let mut bench = Bench::full();
    let before = bench.ws.song().clone();
    for part in ["machines", "cables", "instruments", "samples", "sequence"] {
        let text = bench.call("song_read", json!({"part": part}));
        let answer = bench.call("song_build", json!({"text": text}));
        assert_eq!(renumbered(bench.ws.song()), renumbered(&before), "{part}\n{text}\n{answer}");
    }
}

#[test]
fn all_of_a_song_can_be_read_and_built_into_an_empty_one() {
    let mut bench = Bench::full();
    let text = bench.call("song_read", json!({"part": "all"}));
    let mut other = Bench::new();
    // The machines of the test are installed nowhere, so their types are put in place of them.
    let text = text.replace("type=test.synth", "type=\"Test Synth\"");
    let error = other.refused("song_build", json!({"text": text, "mode": "new"}));
    assert!(error.contains("no plugin or machine type"), "{error}");
    let (answer, song) = bench.change("song_set", json!({"title": "Other"}));
    assert!(answer.contains("title \"Other\""));
    bench.call("song_build", json!({"text": text, "mode": "new"}));
    assert_eq!(renumbered(bench.ws.song()), renumbered(&rich()));
    assert_ne!(renumbered(bench.ws.song()), renumbered(&song));
}

#[test]
fn building_answers_with_the_song_and_a_dry_run_changes_nothing() {
    let mut bench = Bench::small();
    let text = "machine Pad type=\"Test Synth\"\npattern Pads rows=32\nline Pad step=16 D-4+F-4 C-4";
    let revision = bench.ws.revision();
    let before = bench.ws.song().clone();
    let dry = bench.call("song_build", json!({"text": text, "dry_run": true}));
    assert!(dry.starts_with("The text is right.") && dry.contains("03 Pad (Test Synth)"), "{dry}");
    assert_eq!((bench.ws.revision(), bench.ws.song()), (revision, &before));
    let (answer, song) = bench.change("song_build", json!({"text": text}));
    assert!(answer.contains("Built machines Pad; patterns Pads."), "{answer}");
    assert!(answer.contains("Warning: machine Pad is not heard") && answer.contains("Warning: pattern Pads is not in the sequence"), "{answer}");
    assert_eq!((song.machines.len(), song.patterns.len()), (before.machines.len() + 1, before.patterns.len() + 1));
    let error = bench.refused("song_build", json!({"text": "machine Bas type=Nothing", "dry_run": true}));
    assert!(error.contains("Line 1"), "{error}");
}

#[test]
fn the_settings_of_the_song_are_set_by_name() {
    let mut bench = Bench::small();
    let (answer, song) = bench.change("song_set", json!({"title": "New", "bpm": 172.5, "volume": "-6 dB", "lpb": 8, "loop": "b2 b3 on", "markers": "b1 Intro\nmarker b3 \"The Drop\""}));
    assert_eq!((song.title.as_str(), song.tempo(), song.lpb), ("New", 172.5, 8));
    assert!((song.master().params[0].value - 0.501).abs() < 0.004);
    assert_eq!((song.loop_on, song.loop_start, song.loop_end), (true, 4.0, 8.0));
    assert_eq!(song.markers.iter().map(|marker| (marker.at, marker.name.as_str())).collect::<Vec<_>>(), [(0.0, "Intro"), (8.0, "The Drop")]);
    assert!(answer.contains("tempo 172.5 BPM") && answer.contains("marker b3 \"The Drop\""), "{answer}");
    let (_, song) = bench.change("song_set", json!({"markers": "b1 remove\nb4 \"the drop\"", "loop": "off"}));
    assert_eq!(song.markers.iter().map(|marker| marker.at).collect::<Vec<_>>(), [12.0], "a marker of that name moves");
    assert!(!song.loop_on);
    assert!(bench.refused("song_set", json!({})).contains("bpm"));
    assert!(bench.refused("song_set", json!({"title": "X", "bpm": 5000})).contains("999"));
    let answer = bench.call("song_set", json!({"lpb": 8}));
    assert!(answer.contains("Nothing changed"), "{answer}");
}

#[test]
fn history_stops_at_a_change_of_the_user_unless_told_otherwise() {
    let mut bench = Bench::small();
    let revision = bench.ws.revision();
    bench.ws.edit("Title", |song| Ok(song.title = "Mine".into())).unwrap();
    bench.call("song_set", json!({"bpm": 100}));
    bench.call("song_set", json!({"bpm": 101}));
    let list = bench.call("history", json!({}));
    assert!(list.contains("\"Song settings\" by a tool") && list.contains("\"Title\" by the user"), "{list}");
    let answer = bench.call("history", json!({"action": "undo", "steps": 5}));
    assert!(answer.contains("Took back \"Song settings\", \"Song settings\".") && answer.contains("Stopped before \"Title\""), "{answer}");
    assert_eq!((bench.ws.song().title.as_str(), bench.ws.song().tempo()), ("Mine", 120.0));
    assert!(bench.refused("history", json!({"action": "undo"})).contains("the user did"));
    bench.call("history", json!({"action": "redo", "steps": 2}));
    assert_eq!(bench.ws.song().tempo(), 101.0);
    assert!(bench.refused("history", json!({"to_revision": 999})).contains("no way back"));
    bench.call("history", json!({"to_revision": revision, "include_user": true}));
    assert_eq!((bench.ws.song().title.as_str(), bench.ws.song().tempo()), ("Small", 120.0));
    assert!(bench.refused("history", json!({"action": "undo", "steps": 0})).contains("1 to 1000"));
}

#[test]
fn a_song_that_was_never_changed_has_no_history() {
    let mut bench = Bench::new();
    assert!(bench.call("history", json!({})).contains("Nothing was changed"));
    assert!(bench.refused("history", json!({"action": "undo"})).contains("nothing to undo"));
    assert!(bench.refused("history", json!({"action": "redo"})).contains("nothing to redo"));
    bench.ws = Workspace::new(Box::new(Fake::new()));
    assert!(bench.call("song_read", json!({})).contains("machines 0"));
}
