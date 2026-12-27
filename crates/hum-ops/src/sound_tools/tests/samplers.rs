//! `instrument_set`, and samplers made by the other tools.

use super::*;
use crate::deed::sampler;
use hum_song::Song;
use layers_engine::{Clip, State, Trigger, Unit};

fn state(song: &Song, name: &str) -> State {
    sampler::read(super::super::names::machine(song, name).unwrap()).unwrap()
}

/// Three samples: Kick, Snare and the sliced Break.
fn with_samples(folder: &Folder) -> Workspace {
    let mut ws = with_break(folder);
    folder.wav("sounds/Kick.wav", &sine(50.0, -6.0, 0.3));
    folder.wav("sounds/Snare.wav", &drums("o", 125.0));
    call(&mut ws, "sample_load", json!({"files": [{"path": "Kick.wav", "root": "G-3"}, "Snare.wav"]}));
    ws
}

#[test]
fn a_kit_puts_each_sample_on_a_key_where_it_sounds_as_it_is() {
    let folder = Folder::new();
    let mut ws = with_samples(&folder);
    let text = call(&mut ws, "instrument_set", json!({"machine": "Kit", "kit": ["Kick", "snare", "Break"], "from_key": "C-3"}));
    assert!(text.starts_with("3 samples on keys from C-3.\n\nsampler \"Kit\", instrument 01\n"), "{text}");
    assert!(text.contains("\n   1  \"Kick\"  C-3, root C-3\n   2  \"Snare\"  C#3, root C#3\n   3  \"Break\"  D-3, root D-3"), "{text}");
    let read = call(&mut ws, "instrument_set", json!({"machine": "kit"}));
    assert!(text.contains(&read), "with nothing to change it only shows: {read}");
    assert_eq!(ws.undo().as_deref(), Some("New sampler"));
    assert_eq!(ws.song().machines.len(), 1);
}

#[test]
fn slices_are_written_by_their_numbers() {
    let folder = Folder::new();
    let mut ws = with_samples(&folder);
    call(&mut ws, "sample_edit", json!({"sample": "Kick", "op": "slice", "count": 8}));
    call(&mut ws, "instrument_set", json!({"machine": "Chops", "layers": [{"sample": "Kick", "slices": "D-4"}]}));
    call(&mut ws, "instrument_set", json!({"machine": "Whole", "kit": ["Snare"]}));
    let text = "slices Chops step=2  1 2 | 3/60*2 . 1 x2 8/Q82 ===\nslices Chops:2 at=1C once  1+4";
    call(&mut ws, "pattern_write", json!({"pattern": "Order", "rows": 32, "text": text}));
    let read = call(&mut ws, "pattern_read", json!({"pattern": "Order", "rows": "00-0F"}));
    for (row, cell) in [("00", "D-4"), ("02", "D#4"), ("04", "E-4 .. 60"), ("0A", "D-4"), ("0C", "D-4"), ("0E", "A-4 .. .. .. .. Q82")] {
        assert!(read.lines().any(|line| line.starts_with(&format!("{row}:")) && line.contains(cell)), "{row} {cell}: {read}");
    }
    let read = call(&mut ws, "pattern_read", json!({"pattern": "Order", "columns": ["Chops:2", "Chops:3"]}));
    assert!(read.lines().any(|line| line.starts_with("1C:") && line.contains("D-4") && line.contains("F-4")), "{read}");
    let why = refused(&mut ws, "pattern_write", json!({"pattern": "Order", "text": "slices Chops 1 9"}));
    assert!(why.contains("Chops has the slices 1 to 8, and no 9"), "{why}");
    assert!(refused(&mut ws, "pattern_write", json!({"pattern": "Order", "text": "slices Whole 1"})).contains("Whole plays no slices"));
}

#[test]
fn a_new_sampler_goes_where_it_is_told() {
    let folder = Folder::new();
    let mut ws = with_samples(&folder);
    let gains = |ws: &Workspace, name: &str| {
        let song = ws.song();
        let id = super::super::names::machine(song, name).unwrap().id;
        let gain = |cable: &hum_song::Cable| if let hum_song::CableKind::Audio { gain, .. } = cable.kind { (20.0 * gain.log10()).round() } else { 0.0 };
        song.cables_out_of(id).map(|cable| (song.machine(cable.to).unwrap().name.clone(), gain(cable))).collect::<Vec<_>>()
    };
    let template = ws.link().template("clap", "test.echo").unwrap();
    ws.edit("Add", |song| Ok(song.add_plugin("Drum Bus", template.plugin, template.ports, template.params, (0, 0))?)).unwrap();
    call(&mut ws, "instrument_set", json!({"machine": "Kit", "kit": ["Kick"], "to": "\"Drum Bus\" gain=-3dB, Master gain=-12dB"}));
    assert_eq!(gains(&ws, "Kit"), [("Drum Bus".to_owned(), -3.0), ("Master".to_owned(), -12.0)]);
    assert_eq!(ws.undo().as_deref(), Some("New sampler"));
    call(&mut ws, "instrument_set", json!({"machine": "Kit", "kit": ["Kick"], "to": ["Drum Bus"]}));
    call(&mut ws, "instrument_set", json!({"machine": "Lone Kit", "kit": ["Kick"], "to": "none"}));
    assert_eq!((gains(&ws, "Kit"), gains(&ws, "Lone Kit")), (vec![("Drum Bus".to_owned(), 0.0)], vec![]));
    assert!(refused(&mut ws, "instrument_set", json!({"machine": "New", "kit": ["Kick"], "to": "Drum Buss"})).contains("Did you mean \"Drum Bus\""));
    assert!(refused(&mut ws, "instrument_set", json!({"machine": "Kit", "to": "Master"})).contains("cable_set"));
}

#[test]
fn layers_envelopes_and_new_note_actions_are_set_and_shown() {
    let folder = Folder::new();
    let mut ws = with_samples(&folder);
    let text = call(&mut ws, "instrument_set", json!({"machine": "Stab",
        "layers": [{"sample": "Kick", "keys": "C-2 to B-3", "gain": "400%", "clip": "soft", "velocity": [64, 127], "loop": {"from": 0.1, "to": 0.2, "crossfade": 5}},
            {"wave": "saw", "tune": -12, "level": -6, "pan": 0.5, "one_shot": true}],
        "envelopes": {"volume": {"points": [[0, 1], [0.4, 0.5, -0.5], [1, 0]], "sustain": 2}, "pitch": {"points": [[0, 12], [0.05, 0]], "unit": "beats"}},
        "fade_out": 0.3, "new_note": "fade", "scope": "channel"}));
    for words in [
        "1  \"Kick\"  C-2 to B-3, root G-3  loops from 0.10 s to 0.20 s, faded over 5 ms  velocity 64 to 127  gain +12.0 dB into soft clipping",
        "2  wave Saw  all keys, root C-3  tuned -12.00  level -6.0 dB  pan +0.50  to its end whatever the key does",
        "a new note fades out the old one of the same track",
        "volume envelope: 0 s 1, 0.4 s 0.5, 1 s 0; while held point 2",
        "pitch envelope: 0 beats 12 semitones, 0.05 beats 0 semitones",
        "fades out over 0.3 s once the key is up",
    ] {
        assert!(text.contains(words), "{words}\n{text}");
    }
    let state = state(ws.song(), "Stab");
    let layer = &state.instrument.layers[0];
    assert!((layer.clip, layer.keys, layer.velocities, layer.main_loop.start) == (Clip::Soft, [24, 47], [64, 127], 4800), "{layer:?}");
    assert!((layer.gain - 12.04).abs() < 0.01 && state.instrument.layers[1].trigger == Trigger::OneShot);
    assert!(state.instrument.envelopes.pitch.unit == Unit::Beats && state.instrument.envelopes.volume.sustain == Some([1, 1]));
    let machine = super::super::names::machine(ws.song(), "Stab").unwrap();
    let value = |name: &str| machine.params.iter().find(|param| param.name == name).unwrap().value;
    assert_eq!((value("New Note"), value("New Note Scope")), (3.0, 2.0), "the parameters say the same as the state");
}

#[test]
fn one_layer_is_changed_added_and_taken_out_by_its_name_or_number() {
    let folder = Folder::new();
    let mut ws = with_samples(&folder);
    call(&mut ws, "instrument_set", json!({"machine": "Kit", "kit": ["Kick", "Snare"]}));
    let text = call(&mut ws, "instrument_set", json!({"machine": "Kit", "change": [{"layer": "snare", "gain": 9, "reverse": true}, {"layer": 1, "choke": 2}]}));
    assert!(text.starts_with("layer 2 changed; layer 1 changed.") && text.contains("\"Snare\"  C#3, root C#3  gain +9.0 dB into hard clipping  backwards"), "{text}");
    let text = call(&mut ws, "instrument_set", json!({"machine": "Kit", "remove": [1], "add": [{"sample": "Break", "slices": "C-5"}], "rename": "Mix"}));
    assert!(text.contains("sampler \"Mix\"") && text.contains("1  \"Snare\"") && text.contains("2  \"Break\"  slices 1 to 5 on C-5 to E-5"), "{text}");
    // Another sample in a layer: what is its own comes with it, what was set stays.
    call(&mut ws, "instrument_set", json!({"machine": "Mix", "change": [{"layer": 1, "sample": "Kick"}]}));
    let layer = state(ws.song(), "Mix").instrument.layers[0].clone();
    assert_eq!((layer.gain, layer.reverse, layer.root, layer.keys), (9.0, true, 43, [37, 37]));
}

#[test]
fn a_layer_has_a_filter_and_envelopes_of_its_own_and_layers_take_turns() {
    let folder = Folder::new();
    let mut ws = with_samples(&folder);
    let kick = json!({"sample": "Kick", "tracking": 0, "adsr": {"decay": 0.2, "sustain": 0}, "filter": {"cutoff": 900, "drive": 12},
        "envelopes": {"pitch": {"points": [[0, 24], [0.05, 0]]}}});
    let text = call(&mut ws, "instrument_set", json!({"machine": "Kit", "layers": [kick, "Snare"], "pick": "turn"}));
    for words in [
        "2 layers; pick: turn.",
        "its layers play in turn",
        "tracking 0  its own attack 0 s, decay 0.2 s, sustain 0, release 0.01 s  its own filter low12 at 900 Hz, resonance 0.2, drive 12 dB",
        "its own pitch envelope: 0 s 24 semitones, 0.05 s 0 semitones",
    ] {
        assert!(text.contains(words), "{words}\n{text}");
    }
    let layers = state(ws.song(), "Kit").instrument.layers;
    assert!(layers[0].envelopes.as_ref().unwrap().pitch.on && layers[1].envelopes.is_none() && layers[1].filter.is_none());
    let change = json!([{"layer": 1, "adsr": "off", "filter": {"kind": "high24"}, "envelopes": "off", "tracking": 1}]);
    call(&mut ws, "instrument_set", json!({"machine": "Kit", "change": change, "pick": "all"}));
    let layer = state(ws.song(), "Kit").instrument.layers.remove(0);
    let filter = layer.filter.unwrap();
    assert!(layer.adsr.is_none() && layer.envelopes.is_none() && layer.key_tracking == 1.0);
    assert_eq!((filter.cutoff, super::super::instrument::filter_word(filter.kind)), (900.0, "high24"), "the rest of it stays");
    assert!(refused(&mut ws, "instrument_set", json!({"machine": "Kit", "change": [{"layer": 1, "filter": {"cutof": 3}}]})).contains("In \"filter\": "));
}

#[test]
fn an_instrument_tells_which_of_its_parameters_are_turned() {
    let folder = Folder::new();
    let mut ws = with_samples(&folder);
    assert!(!call(&mut ws, "instrument_set", json!({"machine": "Kit", "layers": ["Kick"]})).contains("turned"));
    let (id, turned) = {
        let machine = ws.song().machines.iter().find(|machine| machine.name == "Kit").unwrap();
        (machine.id, state(ws.song(), "Kit").with("filter", 1.0).with("cutoff", 7000.0))
    };
    ws.edit("Turn", |song| crate::deed::sampler::write(song, id, turned)).unwrap();
    let text = call(&mut ws, "instrument_set", json!({"machine": "Kit"}));
    assert!(text.contains("parameters that are turned: Filter Low 12, Cutoff 7000 Hz"), "{text}");
}

#[test]
fn mistakes_in_an_instrument_are_answered_with_what_is_right() {
    let folder = Folder::new();
    let mut ws = with_samples(&folder);
    call(&mut ws, "instrument_set", json!({"machine": "Kit", "kit": ["Kick"]}));
    let mut why = |arguments: Value| {
        let mut arguments = arguments;
        arguments["machine"] = json!("Kit");
        refused(&mut ws, "instrument_set", arguments)
    };
    assert!(why(json!({"layers": [{"sample": "Kick"}, {"sample": "Hat"}]})).starts_with("Layer 2: There is no sample \"Hat\""));
    assert!(why(json!({"layers": [{"gain": 3}]})).contains("needs a \"sample\""));
    assert!(why(json!({"add": [{"sample": "Kick", "volume": 3}]})).contains("no argument \"volume\""));
    assert!(why(json!({"change": [{"layer": 4}]})).contains("no layer 4; there are: 1 \"Kick\""));
    assert!(why(json!({"add": [{"sample": "Kick", "slices": true}]})).contains("cut it with sample_edit first"));
    assert!(why(json!({"add": [{"sample": "Kick", "loop": "sample"}]})).contains("no loop of its own"));
    assert!(why(json!({"add": [{"sample": "Break", "slices": "A-9"}]})).contains("5 slices do not fit above A-9; begin at G-9 or lower"));
    assert!(why(json!({"envelopes": {"volume": {"points": [[0, 3]]}}})).contains("from 0 to 1"));
    assert!(why(json!({"envelopes": {"volume": {"points": [[0, 1], [1, 0]], "sustain": 3}}})).contains("points from 1 to 2"));
    assert!(why(json!({"kit": vec!["Kick"; 17]})).contains("at most 16 layers"));
    assert!(refused(&mut ws, "instrument_set", json!({"machine": "Master", "add": ["Kick"]})).contains("is no sampler"));
    assert!(refused(&mut ws, "instrument_set", json!({"machine": "Kitt"})).contains("The nearest are: Kit"));
}

#[test]
fn slices_become_a_sampler_and_a_pattern_and_the_sample_says_who_plays_it() {
    let folder = Folder::new();
    let mut ws = with_break(&folder);
    let text = call(&mut ws, "sample_edit", json!({"sample": "Break", "op": "slices_to_pattern"}));
    assert!(text.contains("Pattern \"Break slices\" (16 rows)") && text.contains("0A: D#3"), "{text}");
    let text = call(&mut ws, "sample_read", json!({"sample": "Break"}));
    assert!(text.contains("used by   instrument 01 \"Break\""), "{text}");
    call(&mut ws, "sample_edit", json!({"sample": "Break", "op": "slice", "count": 8}));
    assert_eq!(state(ws.song(), "Break").instrument.layers[0].slices.markers.len(), 8, "the sampler has the new slices");
}

#[test]
fn a_render_becomes_a_sampler_in_one_step() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let template = ws.link().template("clap", "test.synth").unwrap();
    ws.edit("Add", |song| Ok(song.add_plugin("Pad", template.plugin, template.ports, template.params, (0, 0))?)).unwrap();
    stage(&mut ws).player = Some(Box::new(|_| sine(220.0, -12.0, 1.0)));
    let text = call(&mut ws, "render", json!({"what": "Pad", "notes": ["A-3"], "to_sample": "Tone", "sampler": true}));
    assert!(text.contains("Instrument 01 \"Tone\" plays it on A-3."), "{text}");
    assert_eq!(state(ws.song(), "Tone").instrument.layers[0].root, 45);
    ws.undo();
    assert!(ws.song().samples.is_empty() && ws.song().machines.len() == 2);
}
