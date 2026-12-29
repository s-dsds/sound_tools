//! The tools as an assistant calls them.

mod elsewhere;
mod evening;
mod fence;
mod fence_paths;
mod given_up;
mod leaving;
mod lengths;
mod listening;
mod middle;
mod samplers;

use crate::pool::stage::{drums, frames_of, sine, stage, workspace, Folder, RATE};
use crate::pool::{self, Places};
use crate::{perform, Deed, Toolbox, Workspace};
use sample_kit::{Loop, LoopKind, Marker};
use sample_ops::Sound;
use serde_json::{json, Value};
use std::fs;

#[track_caller]
pub(super) fn call(ws: &mut Workspace, tool: &str, arguments: Value) -> String {
    let answer = Toolbox::new().call(ws, tool, &arguments);
    assert!(!answer.is_error, "{tool} refused: {}", answer.reply.text);
    answer.reply.text
}

/// A call that must be refused, and must not change the song.
#[track_caller]
pub(super) fn refused(ws: &mut Workspace, tool: &str, arguments: Value) -> String {
    let before = ws.song().clone();
    let answer = Toolbox::new().call(ws, tool, &arguments);
    assert!(answer.is_error, "{tool} took it: {}", answer.reply.text);
    assert_eq!(*ws.song(), before);
    answer.reply.text
}

/// A song with a break of a bar, sliced into its hits.
fn with_break(folder: &Folder) -> Workspace {
    let mut ws = workspace(folder);
    folder.wav("sounds/Break.wav", &drums("x...o...x.x.o...", 125.0));
    call(&mut ws, "sample_load", json!({"files": ["Break.wav"]}));
    call(&mut ws, "sample_edit", json!({"sample": "Break", "op": "slice", "hits": 0.5}));
    ws
}

fn sound(ws: &mut Workspace, name: &str) -> Sound {
    let id = super::names::sample(ws.song(), name).unwrap().id;
    pool::open(ws, id).unwrap().1
}

#[test]
fn every_tool_says_what_it_does_within_the_limits() {
    for tool in super::tools() {
        assert!(tool.description.chars().count() < 4096, "{}: {}", tool.name, tool.description.chars().count());
        assert!(tool.description.contains("Example: {"), "{}", tool.name);
        let schema = tool.schema.to_string();
        assert!(schema.len() < 5000, "{}: {}", tool.name, schema.len());
        assert!(tool.schema["type"] == "object" && tool.schema.get("oneOf").is_none(), "{}", tool.name);
        assert_eq!(tool.schema["additionalProperties"], json!(false), "{}", tool.name);
        let example = tool.description.split("Example: ").nth(1).unwrap().lines().next().unwrap();
        let example: Value = serde_json::from_str(example).unwrap_or_else(|why| panic!("{}: {why}: {example}", tool.name));
        for name in example.as_object().unwrap().keys() {
            assert!(tool.schema["properties"].get(name).is_some(), "{}: {name}", tool.name);
        }
    }
}

#[test]
fn a_change_is_a_step_of_a_tool_and_is_refused_for_an_older_song() {
    let folder = Folder::new();
    let mut ws = with_break(&folder);
    assert!(ws.undo_steps().iter().all(|step| step.by == crate::Hand::Tool));
    let old = ws.revision();
    ws.edit("Title", |song| Ok(song.title = "Mine".into())).unwrap();
    let kit = |revision: u64| json!({"machine": "Kit", "kit": ["Break"], "expect_revision": revision});
    let why = refused(&mut ws, "instrument_set", kit(old));
    assert!(why.contains("\"Title\" by the user") && why.contains(&format!("expect_revision={}", old + 1)), "{why}");
    let text = call(&mut ws, "instrument_set", kit(old + 1));
    assert!(text.ends_with(&format!("\n\nrevision {}", ws.revision())), "{text}");
    for tool in super::tools().iter().filter(|tool| tool.effect != crate::Effect::Reads) {
        assert!(refused(&mut ws, tool.name, json!({"expect_revision": 1})).contains("not 1"), "{}", tool.name);
        assert!(tool.schema["properties"].get("expect_revision").is_some(), "{}", tool.name);
    }
}

#[test]
fn every_operation_and_its_arguments_are_in_the_schema() {
    let tools = super::tools();
    let edit = tools.iter().find(|tool| tool.name == "sample_edit").unwrap();
    for (op, args, _) in super::steps::OPS {
        assert!(edit.schema["properties"]["op"]["enum"].as_array().unwrap().contains(&json!(op)));
        for arg in *args {
            assert!(edit.schema["properties"].get(arg).is_some(), "{op}: {arg}");
        }
    }
}

#[test]
fn files_are_found_by_words_and_loaded_by_the_path_that_was_shown() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    fs::create_dir_all(folder.join("sounds/breaks/old")).unwrap();
    folder.wav("sounds/breaks/old/Rolling 165bpm.wav", &drums("x.o.x.o.x.o.x.o.", 165.0));
    folder.wav("sounds/Low F.wav", &sine(87.3, -6.0, 0.5));
    fs::write(folder.join("sounds/readme.txt"), "no sound").unwrap();
    let all = call(&mut ws, "sample_find", json!({}));
    assert!(all.starts_with("The song has no samples yet.\nFiles 1 to 2 of 2"), "{all}");
    assert!(all.contains("Low F.wav  0.50 s  sounds F-3"), "{all}");
    assert!(all.contains("breaks/old/Rolling 165bpm.wav  1.45 s  165 beats per minute by its name"), "{all}");
    let loops = call(&mut ws, "sample_find", json!({"kind": "loop", "query": "roll OLD"}));
    assert!(loops.contains("Files 1 to 1 of 1") && !loops.contains("Low F"), "{loops}");
    assert!(call(&mut ws, "sample_find", json!({"query": "snare"})).contains("No sound files match"));
    let page = call(&mut ws, "sample_find", json!({"limit": 1}));
    assert!(page.contains("\"from\": 2"), "{page}");
    assert!(call(&mut ws, "sample_find", json!({"limit": 1, "from": 2})).contains("Rolling"));
    assert!(refused(&mut ws, "sample_find", json!({"folder": "../"})).contains("no folder"));

    let loaded = call(&mut ws, "sample_load", json!({"files": [
        {"path": "breaks/old/Rolling 165bpm.wav", "name": "Break"}, {"path": "Low F.wav", "root": "F-3", "lane": "Bass", "at": "bar 2"}]}));
    assert!(loaded.starts_with("Loaded 2 samples.") && loaded.contains("\"Break\"  1.45 s"), "{loaded}");
    assert_eq!((ws.song().samples[1].root, ws.song().lanes[0].clips[0].start), (41, 4.0));
    assert!(call(&mut ws, "sample_find", json!({"query": "break"})).starts_with("In the song, 1 of 2 samples:\n  \"Break\""));
    ws.undo();
    assert!(ws.song().samples.is_empty() && ws.song().lanes.is_empty(), "one call is one step");
}

#[test]
fn a_load_is_all_or_nothing_and_keeps_to_the_sample_folders() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    folder.wav("sounds/a.wav", &sine(440.0, -6.0, 0.1));
    let why = refused(&mut ws, "sample_load", json!({"files": ["a.wav", "b.wav"]}));
    assert!(why.contains("no file \"b.wav\"") && why.contains("sample_find"), "{why}");
    let secret = Folder::new();
    fs::write(secret.join("secret.txt"), "secret").unwrap();
    let path = secret.join("secret.txt").display().to_string();
    let why = refused(&mut ws, "sample_load", json!({"files": [path], "raw": true}));
    assert!(why.contains("outside the folders"), "{why}");
    std::os::unix::fs::symlink(secret.join("secret.txt"), folder.join("sounds/link.txt")).unwrap();
    assert!(refused(&mut ws, "sample_load", json!({"files": ["link.txt"], "raw": true})).contains("outside"));
    assert!(refused(&mut ws, "sample_load", json!({"files": []})).contains("missing"));
    assert!(refused(&mut ws, "sample_load", json!({"files": [{"path": "a.wav", "volume": 3}]})).contains("no argument \"volume\""));

    fs::write(folder.join("sounds/any.bin"), [0u8, 64, 127, 128]).unwrap();
    assert!(refused(&mut ws, "sample_load", json!({"files": ["any.bin"]})).contains("raw"));
    let text = call(&mut ws, "sample_load", json!({"files": ["any.bin"], "raw": {"rate": 22050, "signed": false}}));
    assert!(text.contains("read as raw bytes") && text.contains("mono 22050 Hz"), "{text}");
    assert_eq!(sound(&mut ws, "any").channels[0], [-1.0, -0.5, -1.0 / 128.0, 0.0]);
}

#[test]
fn reading_a_sample_tells_its_slices_apart() {
    let folder = Folder::new();
    let mut ws = with_break(&folder);
    let text = call(&mut ws, "sample_read", json!({"sample": "break"}));
    assert!(text.contains("4 beats at the song's 125 beats per minute"), "{text}");
    assert!(text.contains("slices    5"), "{text}");
    let slices: Vec<&str> = text.lines().filter(|line| line.contains("  beat ")).collect();
    assert!(slices[0].contains("low (a kick") && slices[1].contains("snare"), "{text}");
    assert!(slices[1].contains("beat 1 ") && slices[3].contains("beat 2.5"), "{text}");
    assert!(text.contains("used by   nothing yet") && text.contains('█'), "{text}");
    let answer = Toolbox::new().call(&mut ws, "sample_read", &json!({"sample": "Break", "picture": true}));
    assert!(answer.reply.image.unwrap().starts_with(b"\x89PNG"));
    assert!(refused(&mut ws, "sample_read", json!({"sample": "Brake"})).contains("The nearest are: Break"));
    assert!(refused(&mut ws, "sample_read", json!({})).contains("\"sample\" is missing"));
}

#[test]
fn a_kick_is_driven_into_clipping_the_old_way_and_undone_in_one_step() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    folder.wav("sounds/Kick.wav", &sine(50.0, -6.0, 0.3));
    call(&mut ws, "sample_load", json!({"files": ["Kick.wav"]}));
    let steps = json!([{"op": "gain", "db": "400%"}, {"op": "fade_out", "length": "60 ms"}, {"op": "root", "key": "G-3"}]);
    let text = call(&mut ws, "sample_edit", json!({"sample": "Kick", "steps": steps.clone(), "as": "Hard Kick"}));
    assert!(text.starts_with("New sample \"Hard Kick\" from \"Kick\": gain +12.0 dB, "), "{text}");
    assert!(text.contains("% of it now flat at full scale; faded out over 0.06 s"), "{text}");
    assert_eq!(ws.song().samples.len(), 2);
    let hard = sound(&mut ws, "Hard Kick");
    assert!(hard.channels[0].iter().filter(|v| **v == 1.0).count() > 1000 && hard.channels[0].last() == Some(&0.0));
    assert_eq!((hard.marks.root, sound(&mut ws, "Kick").channels[0][240] < 0.51), (43.0, true));
    ws.undo();
    assert_eq!(ws.song().samples.len(), 1);
    call(&mut ws, "sample_edit", json!({"sample": "Kick", "steps": steps}));
    assert_eq!(ws.undo().as_deref(), Some("Sample edit"));
    assert!(sound(&mut ws, "Kick").channels[0].iter().all(|v| *v < 0.51));
}

#[test]
fn one_slice_is_reversed_and_the_others_stay() {
    let folder = Folder::new();
    let mut ws = with_break(&folder);
    let before = sound(&mut ws, "Break");
    let text = call(&mut ws, "sample_edit", json!({"sample": "Break", "op": "reverse", "slice": 2}));
    assert!(text.starts_with("\"Break\": reversed in slice 2."), "{text}");
    let after = sound(&mut ws, "Break");
    let (from, to) = (before.marks.markers[0].frame, before.marks.markers[1].frame);
    assert_eq!(after.marks.markers, before.marks.markers);
    assert_eq!(after.channels[0][..from], before.channels[0][..from]);
    assert_eq!(after.channels[0][to..], before.channels[0][to..]);
    assert_eq!(after.channels[0][from], before.channels[0][to - 1]);
    assert!(refused(&mut ws, "sample_edit", json!({"sample": "Break", "op": "reverse", "slice": 9})).contains("no slice 9"));
}

#[test]
fn each_way_of_slicing_cuts_where_it_says() {
    let folder = Folder::new();
    let mut ws = with_break(&folder);
    let cuts = |ws: &mut Workspace| ws.song().samples[0].slices.clone();
    assert_eq!(cuts(&mut ws).len(), 4);
    call(&mut ws, "sample_edit", json!({"sample": "Break", "op": "slice", "count": 16}));
    assert_eq!((cuts(&mut ws).len(), cuts(&mut ws)[0]), (15, 5760));
    call(&mut ws, "sample_edit", json!({"sample": "Break", "op": "slice", "beats": 1}));
    assert_eq!(cuts(&mut ws), [23_040, 46_080, 69_120]);
    call(&mut ws, "sample_edit", json!({"sample": "Break", "op": "slice", "at": ["1 beat", 1.0]}));
    assert_eq!(cuts(&mut ws), [23_040, 48_000]);
    let part = json!({"sample": "Break", "op": "slice", "count": 2, "range": ["slice 3", "end"]});
    call(&mut ws, "sample_edit", part);
    assert_eq!(cuts(&mut ws), [23_040, 48_000, 70_080], "the slices before the part stay");
    assert!(refused(&mut ws, "sample_edit", json!({"sample": "Break", "op": "slice", "count": 2, "beats": 1})).contains("by one of"));
    call(&mut ws, "sample_edit", json!({"sample": "Break", "op": "unslice"}));
    assert!(cuts(&mut ws).is_empty());
    let text = call(&mut ws, "sample_edit", json!({"sample": "Break", "steps": [{"op": "slice", "count": 4}]}));
    assert!(text.contains("cut into 4 slices"), "{text}");
    let text = call(&mut ws, "sample_edit", json!({"sample": "Break", "op": "slices_to_samples"}));
    assert!(text.contains("\"Break 04\"  0.48 s"), "{text}");
}

#[test]
fn every_operation_runs_and_says_what_it_did() {
    let folder = Folder::new();
    let mut ws = with_break(&folder);
    folder.wav("sounds/Hat.wav", &sine(8000.0, -12.0, 0.1));
    call(&mut ws, "sample_load", json!({"files": ["Hat.wav"]}));
    let seconds = |ws: &mut Workspace| (sound(ws, "Break").duration() * 100.0).round() / 100.0;
    let steps = [
        (json!({"op": "copy"}), "as it was", 1.92),
        (json!({"op": "normalise"}), "normalised", 1.92),
        (json!({"op": "normalise", "lufs": -14, "over": "soft"}), "normalised", 1.92),
        (json!({"op": "envelope", "points": [[0, 0], ["1 beat", "-20 dB"]]}), "volume drawn through 2 points", 1.92),
        (json!({"op": "fade_in", "length": "5 ms", "curve": "smooth"}), "faded in over 0.01 s", 1.92),
        (json!({"op": "delete", "range": ["75%", "end"]}), "deleted from 1.44 s to 1.92 s", 1.44),
        (json!({"op": "silence", "slice": 1}), "silenced in slice 1", 1.44),
        (json!({"op": "insert_silence", "at": "start", "length": "1 beat"}), "0.48 s of silence", 1.92),
        (json!({"op": "trim"}), "trimmed", 0.84),
        (json!({"op": "repeat", "times": 3, "range": [0, 0.1]}), "3 times", 1.04),
        (json!({"op": "mix", "with": "Hat", "at": 0.5, "db": -6}), "\"Hat\" mixed in at 0.50 s", 1.04),
        (json!({"op": "append", "with": "Hat"}), "\"Hat\" put behind it", 1.14),
        (json!({"op": "loop", "range": [0.2, 1.0], "mode": "pingpong", "crossfade": "10 ms"}), "loops back and forth", 1.14),
        (json!({"op": "loop", "range": [0.2, 1.0], "find": true}), "closes best", 1.14),
        (json!({"op": "loop", "off": true}), "no loop", 1.14),
        (json!({"op": "pitch", "semitones": 12}), "now 0.57 s", 0.57),
        (json!({"op": "pitch", "semitones": -3, "keep_length": true}), "as long as before", 0.57),
        (json!({"op": "stretch", "to": "4 beats", "material": "old", "cycle": 30}), "stretched to 1.92 s", 1.92),
        (json!({"op": "stretch", "percent": 50, "material": "drums"}), "(50 %)", 0.96),
        (json!({"op": "resample", "rate": 22050}), "22050 Hz", 0.96),
        (json!({"op": "bits", "bits": 8}), "in 8 bits", 0.96),
        (json!({"op": "declick"}), "clicks repaired", 0.96),
        (json!({"op": "repair", "range": ["0.5 s", "0.501 s"]}), "redrawn", 0.96),
        (json!({"op": "smooth"}), "smoothed", 0.96),
        (json!({"op": "dc"}), "offset", 0.96),
        (json!({"op": "invert"}), "upside down", 0.96),
        (json!({"op": "swap"}), "swapped", 0.96),
        (json!({"op": "mono", "from": "left"}), "mono from the left side", 0.96),
        (json!({"op": "stereo"}), "stereo", 0.96),
        (json!({"op": "root", "key": "F#3"}), "plays as it is on F#3", 0.96),
        (json!({"op": "crop", "range": [0.1, 0.3]}), "kept only from 0.10 s", 0.2),
        (json!({"op": "gain", "db": -3, "range": [0, 0.1]}), "gain -3.0 dB from 0.00 s to 0.10 s", 0.2),
        (json!({"op": "reverse"}), "reversed", 0.2),
        (json!({"op": "fade_out"}), "faded out", 0.2),
    ];
    let mut seen: Vec<String> = Vec::new();
    for (step, words, long) in steps {
        let mut call_it = step.clone();
        call_it["sample"] = json!("Break");
        let text = call(&mut ws, "sample_edit", call_it);
        assert!(text.contains(words), "{step}: {text}");
        assert_eq!(seconds(&mut ws), long, "{step}");
        seen.push(step["op"].as_str().unwrap().to_owned());
    }
    let left: Vec<&str> = super::steps::OPS.iter().map(|op| op.0).filter(|op| !seen.iter().any(|seen| seen == op)).collect();
    assert_eq!(left, ["slice", "unslice", "apply_machine"], "tested elsewhere");
}

#[test]
fn a_wrong_step_is_named_and_nothing_is_done() {
    let folder = Folder::new();
    let mut ws = with_break(&folder);
    let mut why = |arguments: Value| {
        let mut arguments = arguments;
        arguments["sample"] = json!("Break");
        refused(&mut ws, "sample_edit", arguments)
    };
    let steps = json!({"steps": [{"op": "reverse"}, {"op": "crop", "range": [5, 6]}]});
    assert!(why(steps).starts_with("Step 2 (crop): There is nothing in that range; the sample is 1.92 s long"));
    assert!(why(json!({"op": "normalize up"})).contains("there is normalise"));
    assert!(why(json!({"op": "gain", "amount": 3})).contains("no argument \"amount\""));
    assert!(why(json!({"op": "gain"})).contains("\"db\" is missing"));
    assert!(why(json!({"op": "delete"})).contains("needs a part"));
    assert!(why(json!({"op": "delete", "range": [0, "end"]})).contains("all of the sound"));
    assert!(why(json!({})).contains("Say what to do"));
    assert!(why(json!({"steps": [{"op": "reverse"}], "db": 3})).contains("belongs into one of the steps"));
    assert!(why(json!({"steps": [{"op": "reverse"}, {"op": "remove"}]})).contains("a call of its own"));
    assert!(why(json!({"op": "pitch", "semitones": 100})).contains("-48 to 48"));
    assert!(why(json!({"op": "repeat", "times": 1000})).contains("2 to 512"));
    assert!(why(json!({"op": "apply_machine", "machine": "Echo"})).contains("There is no machine \"Echo\""));
    assert!(refused(&mut ws, "sample_edit", json!({"op": "reverse"})).contains("\"sample\" is missing"));
}

#[test]
fn a_sample_goes_through_a_machine_by_its_name() {
    let folder = Folder::new();
    let mut ws = with_break(&folder);
    let template = ws.link().template("clap", "test.echo").unwrap();
    ws.edit("Add", |song| Ok(song.add_plugin("Crusher", template.plugin, template.ports, template.params, (0, 0))?)).unwrap();
    stage(&mut ws).player = Some(Box::new(|render| {
        let song = &render.song;
        let input = pool::read_file(std::path::Path::new(&song.samples[0].file)).unwrap();
        Sound::new(input.channels.iter().map(|channel| channel.iter().map(|v| v * 0.5).collect()).collect(), RATE)
    }));
    let before = sound(&mut ws, "Break");
    let text = call(&mut ws, "sample_edit", json!({"sample": "Break", "op": "apply_machine", "machine": "crusher", "slice": 1}));
    assert!(text.starts_with("\"Break\": through Crusher in slice 1."), "{text}");
    let after = sound(&mut ws, "Break");
    assert_eq!(after.channels[0][500], before.channels[0][500] * 0.5);
    assert_eq!((after.channels[0][50_000], after.marks), (before.channels[0][50_000], before.marks));
}

#[test]
fn who_watches_a_tool_hears_how_far_it_is_and_can_give_it_up() {
    let folder = Folder::new();
    let mut ws = with_break(&folder);
    let heard = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let told = heard.clone();
    ws.watch = Some(Box::new(move |share| {
        told.borrow_mut().push(share);
        false
    }));
    let step = json!({"sample": "Break", "op": "apply_machine", "plugin": "Test Echo"});
    assert!(refused(&mut ws, "sample_edit", step.clone()).contains("stopped"), "what the engine said of it");
    assert!(refused(&mut ws, "measure", json!({"from": 0, "to": 4})).contains("stopped"));
    assert_eq!(*heard.borrow(), [0.5, 0.5], "it goes on watching");
}

#[test]
fn a_sample_goes_through_plugins_that_are_not_in_the_song() {
    let folder = Folder::new();
    let mut ws = with_break(&folder);
    stage(&mut ws).player = Some(Box::new(|render| {
        let input = pool::read_file(std::path::Path::new(&render.song.samples[0].file)).unwrap();
        let mut sound = Sound::new(input.channels.iter().map(|channel| channel.iter().map(|v| v * 0.5).collect()).collect(), RATE);
        // It rings for a second, if it may.
        let long = frames_of(render).min(sound.frames() + 48_000);
        sound.channels.iter_mut().for_each(|channel| channel.resize(long, 0.1));
        sound
    }));
    let (machines, steps) = (ws.song().machines.clone(), ws.undo_steps().len());
    let mut edit = |more: Value| {
        let mut arguments = json!({"sample": "Break", "op": "apply_machine"});
        arguments.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        let text = call(&mut ws, "sample_edit", arguments);
        let long = sound(&mut ws, "Break").frames();
        assert_eq!((&ws.song().machines, ws.undo_steps().len()), (&machines, steps + 1), "one step, and the song has no new machine");
        ws.undo();
        (text.lines().next().unwrap().to_owned(), long)
    };
    let (text, long) = edit(json!({"plugin": "Test Echo", "sound": "second", "params": {"Tone": 0.25}}));
    assert_eq!((text.as_str(), long), ("\"Break\": through Test Echo \"Second\".", 92_160), "what rings on is cut unless it is asked for");
    let (_, long) = edit(json!({"plugin": "test.echo", "tail": "keep"}));
    assert!(long.abs_diff(92_160 + 48_000) < 10, "{long}");
    let (_, long) = edit(json!({"plugin": "test.echo", "tail": 0.5}));
    assert!(long.abs_diff(92_160 + 24_000) < 10, "{long}");
    let (text, _) = edit(json!({"chain": [{"plugin": "Test Echo", "sound": "First"}, "Test Echo"]}));
    assert_eq!(text, "\"Break\": through Test Echo \"First\", Test Echo.");
}

#[test]
fn a_wrong_effect_for_a_sample_is_refused_in_words_that_say_what_there_is() {
    let folder = Folder::new();
    let mut ws = with_break(&folder);
    let mut why = |mut arguments: Value| {
        (arguments["sample"], arguments["op"]) = (json!("Break"), json!("apply_machine"));
        refused(&mut ws, "sample_edit", arguments)
    };
    assert!(why(json!({"machine": "Test Echo"})).contains("There is a plugin of that name: \"plugin\": \"Test Echo\""));
    assert!(why(json!({"plugin": "Test Ecko"})).contains("Test Echo"));
    assert!(why(json!({"plugin": "macro"})).contains("is no effect"));
    assert!(why(json!({"plugin": "Test Synth"})).contains("choose an effect"));
    assert!(why(json!({"plugin": "Test Echo", "sound": "Third"})).contains("has no sound \"Third\""));
    assert!(why(json!({"plugin": "Test Echo", "params": {"Colour": 1}})).contains("Tone"));
    assert!(why(json!({"plugin": "Test Echo", "params": "Tone"})).contains("is an object of names and values"));
    assert!(why(json!({"plugin": "Test Echo", "machine": "Master"})).contains("\"chain\""));
    assert!(why(json!({"machine": "Master", "sound": "First"})).contains("goes with \"plugin\""));
    assert!(why(json!({"chain": []})).contains("1 to 8 effects"));
    assert!(why(json!({"chain": ["Test Echo"], "plugin": "Test Echo"})).contains("belongs into one of its effects"));
    assert!(why(json!({"chain": [{"plug": "Test Echo"}]})).contains("no argument \"plug\""));
    assert!(why(json!({"plugin": "Test Echo", "tail": "long"})).contains("\"keep\""));
    assert!(why(json!({"plugin": "Test Echo", "tail": 90})).contains("0 to 60"));
}

#[test]
fn a_sample_is_renamed_and_taken_out() {
    let folder = Folder::new();
    let mut ws = with_break(&folder);
    assert!(call(&mut ws, "sample_edit", json!({"sample": "Break", "op": "rename", "to": "Amber"})).starts_with("sample \"Amber\""));
    ws.edit("Clip", |song| {
        let (lane, sample) = (song.add_lane("Tape"), song.samples[0].id);
        Ok(song.add_audio_clip(lane, sample, 0.0)?)
    })
    .unwrap();
    assert!(refused(&mut ws, "sample_edit", json!({"sample": "Amber", "op": "remove"})).contains("with_clips"));
    call(&mut ws, "sample_edit", json!({"sample": "Amber", "op": "remove", "with_clips": true}));
    assert!(ws.song().samples.is_empty());
}

#[test]
fn a_song_is_saved_and_opened_by_name_and_nothing_is_lost_by_accident() {
    let folder = Folder::new();
    let mut ws = with_break(&folder);
    assert!(refused(&mut ws, "song_save", json!({})).contains("never saved"));
    assert!(refused(&mut ws, "song_open", json!({})).contains("discard"));
    let text = call(&mut ws, "song_save", json!({"path": "dub one"}));
    assert!(text.contains("dub one.hum") && folder.join("dub one-samples/Break-2.wav").is_file(), "{text}");
    call(&mut ws, "song_open", json!({}));
    assert!(ws.song().samples.is_empty());
    assert!(refused(&mut ws, "song_save", json!({"path": "dub one"})).contains("overwrite"));
    let text = call(&mut ws, "song_open", json!({"path": "dub one"}));
    assert!(text.contains("Opened \"dub one.hum\".\n1 machines, 0 patterns") && text.contains("1 samples"), "{text}");
    call(&mut ws, "song_save", json!({}));
    call(&mut ws, "song_save", json!({"path": "two.hum"}));
    call(&mut ws, "song_save", json!({"path": "dub one.hum", "overwrite": true}));
    assert!(refused(&mut ws, "song_open", json!({"path": "nothing"})).contains("nothing.hum"));
    std::fs::write(folder.join("later.hum"), "{\"format\": 1, \"swing\": 3}").unwrap();
    let text = call(&mut ws, "song_open", json!({"path": "later"}));
    assert!(text.contains("\"swing\"") && text.contains("the first save"), "{text}");
    ws.places = Places::default();
    ws.path = None;
    assert!(refused(&mut ws, "song_open", json!({"path": "x", "discard": true})).contains("whole path"));
}

#[test]
fn no_song_is_closed_while_a_recording_for_it_runs() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    perform(&mut ws, Deed::RecordStart(hum_link::Point::Master), &mut |_| true).unwrap();
    assert!(refused(&mut ws, "song_open", json!({"discard": true})).contains("recording is running"));
    stage(&mut ws).recorded = Some((sine(440.0, -6.0, 1.0), None));
    perform(&mut ws, Deed::RecordStop, &mut |_| true).unwrap();
    call(&mut ws, "song_open", json!({"discard": true}));
}

#[test]
fn loops_and_slices_of_a_file_are_told_when_it_is_loaded() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let mut sound = drums("x.o.", 125.0);
    sound.marks.loops = vec![Loop { start: 0, end: 10_000, kind: LoopKind::Backward }];
    sound.marks.markers = vec![Marker { frame: 9000, name: String::new() }];
    folder.wav("sounds/a.wav", &sound);
    let text = call(&mut ws, "sample_load", json!({"files": "a.wav"}));
    assert!(text.contains("the file brought 2 slices, a loop, its loop ran backwards"), "{text}");
}

#[test]
fn random_arguments_are_answered_and_never_break_anything() {
    let folder = Folder::new();
    let mut ws = with_break(&folder);
    let values = [
        json!(null), json!(true), json!(-1), json!(0), json!(1e300), json!(7.5), json!(""), json!("Break"), json!("end"), json!("slice 2"), json!("-6 dB"),
        json!("3 beats"), json!("é\u{0}∞"), json!([]), json!([0, "end"]), json!([[0, 0], [1, 2]]), json!({}), json!({"op": "gain"}), json!([{"op": "reverse"}]),
    ];
    let mut seed = 11u32;
    let mut next = |n: usize| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as usize % n
    };
    let toolbox = Toolbox::new();
    let mine: Vec<_> = super::tools();
    for _ in 0..400 {
        let tool = &mine[next(mine.len())];
        let names: Vec<&String> = tool.schema["properties"].as_object().unwrap().keys().collect();
        let mut arguments = json!({});
        for _ in 0..next(4) {
            arguments[names[next(names.len())]] = values[next(values.len())].clone();
        }
        if tool.name == "sample_edit" {
            arguments["sample"] = json!("Break");
            arguments["op"] = json!(super::steps::OPS[next(super::steps::OPS.len())].0);
        }
        let answer = toolbox.call(&mut ws, tool.name, &arguments);
        assert!(!answer.reply.text.is_empty(), "{} {arguments}", tool.name);
        if ws.song().samples.iter().all(|sample| sample.name != "Break") || ws.song().samples[0].frames > 200_000 {
            while ws.undo().is_some() {}
            ws.redo();
        }
        if ws.song().samples.is_empty() {
            ws = with_break(&Folder::new());
        }
    }
}

#[test]
fn a_sample_with_slices_behind_its_end_can_be_read() {
    let folder = Folder::new();
    let mut ws = with_break(&folder);
    call(&mut ws, "song_build", json!({"text": format!("sample Break slices=100,99999999,{}", u64::MAX)}));
    let text = call(&mut ws, "sample_read", json!({"sample": "Break", "picture": true}));
    assert!(text.contains("slices    4;"), "{text}");
}
