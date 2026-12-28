//! No step makes a sound of any length: a short call would use up the memory, and the window with it.

use super::*;
use crate::sound_tools::{args::Args, steps};

/// As long as a sound may get, in frames.
const MOST: usize = 60_000_000;
const REFUSED: &str = "more than twenty minutes";

/// Silence on one side. Its memory is only used where something is written.
fn long(frames: usize, rate: f64) -> Sound {
    Sound::new(vec![vec![0.0; frames]], rate)
}

/// One step on a sound that is in no file.
fn step(ws: &mut Workspace, sound: &mut Sound, step: Value) -> Result<String, String> {
    let (op, args, _) = steps::OPS.iter().find(|known| step["op"] == known.0).unwrap();
    let known: Vec<&str> = std::iter::once("op").chain(args.iter().copied()).collect();
    steps::step(ws, sound, op, &Args::new(&step, &known).unwrap())
}

#[test]
fn a_lower_pitch_makes_no_sound_that_is_too_long() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    folder.wav("sounds/Low.wav", &long(MOST / 16 + 1000, RATE));
    call(&mut ws, "sample_load", json!({"files": ["Low.wav"]}));
    let revision = ws.revision();
    let why = refused(&mut ws, "sample_edit", json!({"sample": "Low", "steps": [{"op": "pitch", "semitones": -48}]}));
    assert!(why.contains(REFUSED), "{why}");
    assert_eq!(ws.revision(), revision);
}

#[test]
fn a_sound_that_is_too_long_already_can_still_be_raised() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let mut sound = long(MOST + 10_000, RATE);
    step(&mut ws, &mut sound, json!({"op": "pitch", "semitones": 12, "range": ["0 frames", "4000 frames"]})).unwrap();
    assert_eq!(sound.frames(), MOST + 8000);
    let lower = json!({"op": "pitch", "semitones": -12, "range": ["0 frames", "4000 frames"]});
    let why = step(&mut ws, &mut sound, lower).unwrap_err();
    assert!(why.contains(REFUSED), "{why}");
}

#[test]
fn a_higher_pitch_at_the_same_length_is_not_too_long_on_the_way() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let mut sound = long(MOST / 16 + 1000, RATE);
    let why = step(&mut ws, &mut sound, json!({"op": "pitch", "semitones": 48, "keep_length": true})).unwrap_err();
    assert!(why.contains(REFUSED) && why.contains("range"), "{why}");
    step(&mut ws, &mut sound, json!({"op": "pitch", "semitones": 48, "keep_length": true, "range": [0, 0.05]})).unwrap();
}

#[test]
fn a_tail_makes_no_sound_that_is_too_long() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    stage(&mut ws).player = Some(Box::new(|render| Sound::new(vec![vec![0.5; frames_of(render)]; 2], RATE)));
    let echo = |tail: Value| json!({"op": "apply_machine", "plugin": "Test Echo", "tail": tail, "range": ["99.99%", "end"]});
    let mut sound = long(MOST - 1000, RATE);
    let why = step(&mut ws, &mut sound, echo(json!(1))).unwrap_err();
    assert!(why.contains(REFUSED), "{why}");
    assert_eq!((sound.frames(), sound.channels.len()), (MOST - 1000, 1));
    step(&mut ws, &mut sound, echo(json!("cut"))).unwrap();
}

#[test]
fn a_sound_of_a_low_rate_goes_through_an_effect_only_if_it_is_not_too_long_at_the_rate_of_the_engine() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    stage(&mut ws).player = Some(Box::new(|render| Sound::new(vec![vec![0.5; frames_of(render)]; 2], RATE)));
    let mut sound = long(700_000, 500.0);
    let why = step(&mut ws, &mut sound, json!({"op": "apply_machine", "plugin": "Test Echo"})).unwrap_err();
    assert!(why.contains(REFUSED) && why.contains("range"), "{why}");
    step(&mut ws, &mut sound, json!({"op": "apply_machine", "plugin": "Test Echo", "range": [0, 1]})).unwrap();
}
