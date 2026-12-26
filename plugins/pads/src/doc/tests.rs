use super::*;
use crate::params::{self, DEFS};
use drum_synth::Model;
use pads_engine::{factory_kit, factory_pad_names};
use plugin_kit::Params;
use crate::pool::SampleStatus;
use sample_kit::{Peaks, SampleData};
use std::sync::Arc;

fn snare() -> Sound {
    Sound::new(Model::Snare)
}

/// `sound` with its first parameter moved off its default (whatever the model's parameters are).
fn tweaked(sound: Sound) -> Sound {
    let spec = &sound.model.specs()[0];
    let mid = 0.5 * (spec.min + spec.max);
    sound.with(spec.key, if spec.default == mid { spec.max } else { mid })
}

fn wav(name: &str) -> PathBuf {
    PathBuf::from(format!("/samples/{name}.wav"))
}

fn doc_with_file(pad: usize, path: &Path) -> Document {
    let mut doc = Document::empty();
    doc.add_layer(pad, LayerDoc::file(path)).unwrap();
    doc
}

fn round_trip(doc: &Document) -> Document {
    load_state(&save_state(&Params::new(&DEFS), doc)).unwrap().1
}

fn json(bytes: &[u8]) -> serde_json::Value {
    serde_json::from_slice(bytes).unwrap()
}

#[test]
fn the_factory_document_names_bank_a_and_leaves_the_other_banks_empty() {
    let doc = Document::default();
    assert_eq!(doc, Document::factory());
    assert_eq!((doc.kit_name.as_str(), doc.base_key, doc.pads.len()), ("Dry Seventies", 36, PADS));
    for (i, name) in factory_pad_names().iter().enumerate() {
        assert_eq!(doc.pads[i].name, *name);
        assert_eq!(doc.pads[i].layer_count(), 1, "{name}");
    }
    assert!(doc.pads[BANK_PADS..].iter().all(PadDoc::is_blank));
}

#[test]
fn the_factory_document_builds_exactly_the_engines_factory_kit() {
    assert_eq!(build_kit(&Document::factory(), &SamplePool::new()), factory_kit());
}

#[test]
fn keys_start_at_the_base_key_and_only_pads_that_play_have_names() {
    let mut doc = Document::factory();
    assert_eq!((doc.key_of(0), doc.key_of(63), doc.key_of(64)), (Some(36), Some(99), None));
    assert_eq!((doc.pad_at_key(35), doc.pad_at_key(36), doc.pad_at_key(99), doc.pad_at_key(100)), (None, Some(0), Some(63), None));
    let names = doc.key_names();
    assert_eq!(names.len(), BANK_PADS);
    assert_eq!(names[0], (36, factory_pad_names()[0].to_owned()));
    doc.base_key = 60;
    doc.rename_pad(2, "Fat snare");
    assert_eq!(doc.key_names()[2], (62, "Fat snare".to_owned()));
    assert_eq!(pad_at(60, 123), Some(63));
    assert_eq!(pad_at(60, 124), None);
    doc.base_key = 200;
    doc.sanitize();
    assert_eq!(doc.base_key, MAX_BASE_KEY);
    assert_eq!(doc.key_of(63), Some(127));
}

#[test]
fn a_pad_is_labelled_by_its_name_then_its_first_layer_then_its_number() {
    let mut doc = Document::empty();
    assert_eq!(doc.label(4), "Pad 5");
    doc.add_layer(4, LayerDoc::file("/x/Big Kick.wav"));
    assert_eq!(doc.label(4), "Big Kick");
    doc.set_layer_source(4, 0, SourceDoc::Synth(snare()));
    assert_eq!(doc.label(4), Model::Snare.name());
    doc.rename_pad(4, "  Mine ");
    assert_eq!(doc.label(4), "Mine");
    assert_eq!(doc.label(64), "");
    assert_eq!((bank_of(0), bank_of(15), bank_of(16), bank_of(63), bank_of(999)), (0, 0, 1, 3, 3));
}

#[test]
fn names_lose_control_characters_and_are_cut_to_length() {
    let mut doc = Document::empty();
    doc.rename_pad(0, "a\u{7}b\nc");
    assert_eq!(doc.pads[0].name, "abc");
    doc.rename_pad(1, &"é".repeat(40));
    assert_eq!(doc.pads[1].name.chars().count(), MAX_NAME);
    doc.kit_name = "x".repeat(100);
    doc.sanitize();
    assert_eq!(doc.kit_name.len(), MAX_NAME);
    assert!(!doc.rename_pad(64, "nope"));
}

#[test]
fn state_round_trips_the_document_and_the_parameters() {
    let mut doc = Document::factory();
    doc.kit_name = "Session".into();
    doc.base_key = 48;
    doc.view = View { selected_pad: 21, browser_dir: Some("/samples".into()), follow_keys: true, sample_dir: Some("/drums".into()) };
    doc.set_pad_color(1, 5);
    doc.pads[1].set("output", 3.0);
    doc.add_layer(1, LayerDoc::file(wav("clap")).with("tune", -2.0).with("reverse", 1.0));
    doc.add_layer(20, LayerDoc::new(SourceDoc::Sample { path: wav("break"), start: 10, end: 2000 }));
    doc.add_layer(20, LayerDoc::synth(tweaked(snare())));
    doc.layer_mut(20, 1).unwrap().mute = true;
    doc.move_layer(20, 1, 5);
    let p = Params::new(&DEFS);
    p.set(params::VOLUME, -10.0);
    p.set(params::trim_index(3, params::TRIM_TUNE), 5.0);

    let bytes = save_state(&p, &doc);
    let (values, back) = load_state(&bytes).unwrap();
    assert_eq!(back, doc);
    let q = Params::new(&DEFS);
    q.load(&values);
    assert_eq!(q.get(params::VOLUME), -10.0);
    assert_eq!(q.get(params::trim_index(3, params::TRIM_TUNE)), 5.0);
    assert_eq!(save_state(&q, &back), bytes, "saving again writes the same bytes");
}

#[test]
fn saved_state_is_tagged_and_keyed_by_name() {
    let mut doc = Document::empty();
    doc.init_pad_with_sound(0, "Snare", snare());
    let v = json(&save_state(&Params::new(&DEFS), &doc));
    assert_eq!((v["format"].as_str(), v["version"].as_u64()), (Some("dsds.pads"), Some(1)));
    assert_eq!(v["params"]["volume"].as_f64(), Some(-3.0));
    assert_eq!(v["params"]["pad16_decay"].as_f64(), Some(1.0));
    let pad = &v["doc"]["pads"][0];
    assert_eq!((pad["index"].as_u64(), pad["name"].as_str()), (Some(0), Some("Snare")));
    assert_eq!(pad["values"]["output"].as_f64(), Some(1.0));
    let layer = &pad["layers"][0];
    assert_eq!(layer["synth"]["model"].as_str(), Some(Model::Snare.key()));
    assert_eq!(layer["values"]["vel_level"].as_f64(), Some(1.0));
    for spec in Model::Snare.specs() {
        assert!(layer["synth"]["values"].get(spec.key).is_some(), "{}", spec.key);
    }
}

#[test]
fn empty_pads_and_empty_slots_are_not_written() {
    let mut doc = Document::empty();
    let empty = save_state(&Params::new(&DEFS), &doc);
    assert_eq!(json(&empty)["doc"]["pads"].as_array().unwrap().len(), 0);
    assert!(empty.len() < 2500, "{} bytes for an empty kit", empty.len());
    doc.add_layer(7, LayerDoc::file(wav("a")));
    doc.move_layer(7, 0, 6);
    doc.rename_pad(9, "named but empty");
    let v = json(&save_state(&Params::new(&DEFS), &doc));
    let pads = v["doc"]["pads"].as_array().unwrap();
    assert_eq!(pads.len(), 2, "the pad with a layer and the named pad");
    let layers = pads[0]["layers"].as_array().unwrap();
    assert_eq!((layers.len(), layers[0]["slot"].as_u64()), (1, Some(6)));
    assert!(layers[0]["sample"].get("end").is_none(), "a whole file has no end");
    assert_eq!(round_trip(&doc), doc);
}

#[test]
fn a_state_without_pads_is_the_drum_machine_it_was_made_with_and_a_list_replaces_it_whole() {
    let none = br#"{"format":"dsds.pads","version":1}"#;
    let (values, doc) = load_state(none).unwrap();
    assert!(values.is_empty());
    assert_eq!(doc, Document::synthetic());
    assert_ne!(doc.pads, Document::factory().pads);
    assert_eq!((doc.kit_name.as_str(), doc.room), ("Factory", RoomKind::Smooth));
    let listed = br#"{"format":"dsds.pads","version":1,"doc":{"pads":[{"index":40,"name":"Only"}]}}"#;
    let doc = load_state(listed).unwrap().1;
    assert!(doc.pads.iter().enumerate().all(|(i, p)| (i == 40) != p.is_blank()));
    assert_eq!((doc.kit_name.as_str(), doc.base_key), ("", DEFAULT_BASE_KEY));
}

#[test]
fn a_project_from_before_the_played_kits_is_what_it_was() {
    // Saved by the last version without them, from its factory kit with a few changes.
    let before = include_bytes!("../../tests/data/before-played-kits.json");
    let (values, doc) = load_state(before).unwrap();
    let mut was = Document::synthetic();
    was.kit_name = "Old project".into();
    was.pads[2].set("level", -4.5);
    assert_eq!(doc, was);
    let p = Params::new(&DEFS);
    p.set(params::GRIT, 0.7);
    p.load(&values);
    assert_eq!((p.get(params::ROOM), p.get(params::GLUE), p.get(params::GRIT)), (0.35, 0.25, 0.0), "no tape then");
}

#[test]
fn every_ready_made_kit_survives_saving_with_its_room() {
    for ready in pads_engine::kits::kits() {
        let doc = Document::from_ready(&ready);
        assert_eq!(doc.kit_name, ready.name);
        assert_eq!(build_kit(&doc, &SamplePool::new()), ready.kit, "{}", ready.name);
        assert_eq!(round_trip(&doc), doc, "{}", ready.name);
        assert_eq!(load_kit(&save_kit(&doc)).unwrap().room, ready.kit.room, "{}", ready.name);
    }
}

#[test]
fn unknown_keys_and_models_are_ignored_and_values_are_brought_into_range() {
    let text = r#"{"format":"dsds.pads","version":1,"future":{"a":1},
        "params":{"volume":-6.0,"no_such_param":1.0},
        "doc":{"kit_name":"K\u0001it","base_key":120,"view":{"selected_pad":900},"extra":true,
          "pads":[
            {"index":0,"color":99,"values":{"level":40.0,"cut":3.7,"output":0.0,"unknown":5.0},"wobble":1,
             "layers":[
               {"slot":0,"synth":{"model":"theremin","values":{}}},
               {"slot":1,"synth":{"model":"snare","values":{"nonsense":1.0}},"values":{"tune":-99.0,"nope":2.0}},
               {"slot":1,"sample":{"path":"/a.wav"}},
               {"slot":42,"sample":{"path":"/b.wav","start":5,"end":9}},
               {"values":{}},
               {"sample":{"path":""}}
             ]},
            {"index":64,"name":"off the end"},
            {"name":"no index"}
          ]}}"#;
    let (values, doc) = load_state(text.as_bytes()).unwrap();
    assert_eq!(values.get("volume"), Some(&-6.0));
    let p = Params::new(&DEFS);
    p.load(&values);
    assert_eq!(p.get(params::VOLUME), -6.0);
    assert_eq!((doc.kit_name.as_str(), doc.base_key, doc.view.selected_pad), ("Kit", MAX_BASE_KEY, PADS - 1));
    let pad = &doc.pads[0];
    assert_eq!((pad.color, pad.get("level"), pad.get("cut"), pad.get("output")), (0, 12.0, 4.0, 1.0));
    assert_eq!(pad.layers[1].as_ref().unwrap().source, SourceDoc::Synth(snare()));
    assert_eq!(pad.layers[1].as_ref().unwrap().get("tune"), -36.0);
    let spilled: Vec<_> = pad.layers.iter().flatten().filter_map(|l| l.source.path()).collect();
    assert_eq!(spilled, [Path::new("/a.wav"), Path::new("/b.wav")], "taken slots and bad slots go to free ones");
    assert_eq!(pad.layer_count(), 3, "the unknown model and the layers without a source are dropped");
    assert!(doc.pads[1..].iter().all(PadDoc::is_blank));
}

#[test]
fn foreign_too_new_and_corrupt_state_is_refused() {
    let state = |text: &str| load_state(text.as_bytes());
    assert!(matches!(state(r#"{"format":"dsds.glitch","version":1}"#), Err(StateError::Foreign)));
    assert!(matches!(state(r#"{"format":"dsds.pads-kit","version":1}"#), Err(StateError::Foreign)));
    assert!(matches!(state(r#"{"format":"dsds.pads","version":2}"#), Err(StateError::TooNew(2))));
    assert!(matches!(state("{\"format\":\"dsds.pads\""), Err(StateError::Corrupt(_))));
    assert!(matches!(load_state(&[0xff, 0, 3]), Err(StateError::Corrupt(_))));
    assert!(matches!(state("{}"), Err(StateError::Corrupt(_))));
    for e in [StateError::Foreign, StateError::TooNew(9), StateError::Corrupt("x".into())] {
        assert!(!e.to_string().is_empty());
    }
}

#[test]
fn one_badly_typed_value_costs_only_itself() {
    let text = r#"{"format":"dsds.pads","version":1,
        "params":{"volume":-6,"glue":null,"room":"lots"},
        "doc":{"kit_name":7,"base_key":40.0,"view":[],"pads":[
            {"index":0,"name":"Boom","color":300,"values":{"level":-3.5,"pan":null,"tune":"up"},"layers":[
                {"slot":1.0,"synth":{"model":"MODEL","values":{"decay":null}},"values":{"level":-2,"tune":null},"mute":"yes"},
                5,
                {"sample":{"path":"/x.wav","start":-20,"end":1e12},"slot":"two"}]},
            {"index":2.4,"name":["no"],"layers":"none","values":7},
            "not a pad"]}}"#
        .replace("MODEL", Model::Kick.key());
    let (values, doc) = load_state(text.as_bytes()).expect("a few bad values do not lose the project");
    assert_eq!(values.get("volume"), Some(&-6.0));
    assert!(!values.contains_key("glue") && !values.contains_key("room"), "those take their defaults");
    assert_eq!((doc.kit_name.as_str(), doc.base_key, doc.view.clone()), ("", 40, View::default()));
    let pad = &doc.pads[0];
    assert_eq!((pad.name.as_str(), pad.color, pad.get("level")), ("Boom", 0, -3.5));
    assert_eq!((pad.get("pan"), pad.get("tune")), (0.0, 0.0));
    let synth = pad.layers[1].as_ref().expect("the slot, from 1.0");
    assert_eq!(synth.source, SourceDoc::Synth(Sound::new(Model::Kick)));
    assert_eq!((synth.get("level"), synth.get("tune"), synth.mute), (-2.0, 0.0, false));
    let sample = pad.layers[0].as_ref().expect("a slot that is no number: the first free one");
    assert_eq!(sample.source, SourceDoc::Sample { path: "/x.wav".into(), start: 0, end: u32::MAX });
    assert_eq!(pad.layer_count(), 2, "the entry that is no layer is skipped");
    assert!(doc.pads[2].is_blank(), "index 2.4 is pad 3, with nothing readable");

    let high = load_state(br#"{"format":"dsds.pads","version":1,"doc":{"base_key":300,"pads":7}}"#).unwrap().1;
    assert_eq!(high.base_key, MAX_BASE_KEY, "brought into range");
    assert_eq!(high.pads, Document::synthetic().pads, "pads that are no list: as if absent");
}

#[test]
fn kit_files_carry_the_kit_but_not_the_keys_or_the_view() {
    let mut doc = Document::factory();
    doc.kit_name = "Dusty".into();
    doc.base_key = 50;
    doc.view.selected_pad = 30;
    doc.add_layer(30, LayerDoc::file(wav("dust")));
    let bytes = save_kit(&doc);
    let v = json(&bytes);
    assert_eq!(v["format"].as_str(), Some("dsds.pads-kit"));
    assert!(v["doc"].get("base_key").is_none() && v["doc"].get("view").is_none());
    let kit = load_kit(&bytes).unwrap();
    assert_eq!((kit.kit_name.as_str(), &kit.pads), ("Dusty", &doc.pads));
    assert_eq!((kit.base_key, kit.view.selected_pad), (DEFAULT_BASE_KEY, 0));
    let from_state = load_kit(&save_state(&Params::new(&DEFS), &doc)).unwrap();
    assert_eq!((from_state.pads, from_state.base_key), (doc.pads.clone(), DEFAULT_BASE_KEY), "a project's kit loads too");
    assert!(matches!(load_state(&bytes), Err(StateError::Foreign)), "a kit file is not a plugin state");
    assert!(matches!(load_kit(br#"{"format":"dsds.pads-kit","version":3}"#), Err(StateError::TooNew(3))));
}

#[test]
fn swapping_pads_moves_their_links_with_them() {
    let mut doc = Document::empty();
    doc.init_pad_with_sound(0, "A", snare());
    doc.init_pad_with_sound(5, "B", Sound::new(Model::Kick));
    doc.pads[9].set("link", 1.0);
    doc.pads[10].set("link", 6.0);
    doc.pads[0].set("link", 6.0);
    assert!(doc.swap_pads(0, 5));
    assert_eq!((doc.pads[0].name.as_str(), doc.pads[5].name.as_str()), ("B", "A"));
    assert_eq!((doc.pads[9].get("link"), doc.pads[10].get("link")), (6.0, 1.0));
    assert_eq!(doc.pads[5].get("link"), 1.0, "A still links to B, now pad 1");
    let before = doc.clone();
    assert!(!doc.swap_pads(0, 64));
    assert_eq!(doc, before);
}

#[test]
fn copying_and_clearing_pads_affect_only_their_target() {
    let mut doc = Document::factory();
    assert!(doc.copy_pad(2, 40));
    assert_eq!(doc.pads[40], doc.pads[2]);
    assert!(doc.clear_pad(2));
    assert!(doc.pads[2].is_blank());
    assert!(!doc.pads[40].is_empty());
    assert!(!doc.copy_pad(64, 0) && !doc.copy_pad(0, 64) && !doc.clear_pad(64));
    assert!(doc.init_pad_with_sound(40, "Fresh", snare()));
    let pad = &doc.pads[40];
    assert_eq!((pad.name.as_str(), pad.layer_count(), pad.get("send")), ("Fresh", 1, PadDoc::new().get("send")));
    assert_eq!(pad.layers[0].as_ref().unwrap().get("vel_level"), 1.0);
    assert!(doc.set_pad_color(40, 7));
    assert_eq!(doc.pads[40].color, 7);
    doc.set_pad_color(40, COLORS + 1);
    assert_eq!(doc.pads[40].color, 0);
}

#[test]
fn layers_are_added_removed_moved_and_duplicated_in_their_slots() {
    let mut doc = Document::empty();
    let files: Vec<PathBuf> = (0..3).map(|i| wav(&format!("l{i}"))).collect();
    for (i, f) in files.iter().enumerate() {
        assert_eq!(doc.add_layer(0, LayerDoc::file(f)), Some(i));
    }
    let at = |doc: &Document, slot: usize| doc.layer(0, slot).and_then(|l| l.source.path()).map(Path::to_owned);
    assert!(doc.remove_layer(0, 1));
    assert!(!doc.remove_layer(0, 1), "already empty");
    assert_eq!(doc.add_layer(0, LayerDoc::file(wav("fill"))), Some(1), "the first free slot");
    assert!(doc.move_layer(0, 0, 3));
    assert_eq!((at(&doc, 0), at(&doc, 2), at(&doc, 3)), (Some(wav("fill")), None, Some(files[0].clone())));
    assert!(doc.move_layer(0, 3, 0));
    assert_eq!((at(&doc, 0), at(&doc, 1), at(&doc, 2)), (Some(files[0].clone()), Some(wav("fill")), Some(files[2].clone())));
    assert!(!doc.move_layer(0, 5, 0), "nothing to move");
    assert!(!doc.move_layer(0, 0, LAYERS));
    assert_eq!(doc.duplicate_layer(0, 2), Some(3));
    assert_eq!(doc.layer(0, 3), doc.layer(0, 2));
    while doc.duplicate_layer(0, 0).is_some() {}
    assert_eq!(doc.pads[0].layer_count(), LAYERS);
    assert_eq!(doc.add_layer(0, LayerDoc::file(wav("x"))), None, "a full pad takes no more");
    assert_eq!(doc.add_layer(64, LayerDoc::file(wav("x"))), None);
    assert_eq!(doc.duplicate_layer(1, 0), None);

    let mut doc = Document::empty();
    doc.add_layer(3, LayerDoc::file(wav("a")).with("tune", 4.0));
    assert!(doc.set_layer_source(3, 0, SourceDoc::Synth(snare())));
    assert_eq!(doc.layer(3, 0).unwrap().get("tune"), 4.0, "the layer keeps its settings");
    assert!(doc.set_layer_source(3, 5, SourceDoc::file(wav("b"))));
    assert_eq!(doc.layer(3, 5).unwrap().values, LayerDoc::file(wav("b")).values);
    assert!(!doc.set_layer_source(3, LAYERS, SourceDoc::file(wav("b"))));
}

#[test]
fn slicing_puts_each_slice_on_its_own_pad_named_after_the_file() {
    let mut doc = Document::factory();
    doc.clear_pad(16);
    doc.add_layer(16, LayerDoc::new(SourceDoc::Sample { path: wav("amen"), start: 100, end: 10_000 }).with("tune", 2.0));
    doc.pads[16].set("level", -4.0);
    doc.set_pad_color(16, 3);
    let pads = doc.slice_to_pads(16, 0, &[50, 100, 100, 2000, 6000, 10_000, 12_000], 20, false);
    assert_eq!(pads, 20..23);
    let slices: Vec<_> = pads.clone().map(|i| doc.layer(i, 0).unwrap().source.clone()).collect();
    let part = |start, end| SourceDoc::Sample { path: wav("amen"), start, end };
    assert_eq!(slices, [part(100, 2000), part(2000, 6000), part(6000, 10_000)]);
    for (k, i) in pads.enumerate() {
        let pad = &doc.pads[i];
        assert_eq!(pad.name, format!("amen {}", k + 1));
        assert_eq!((pad.get("level"), pad.color, pad.layer_count()), (-4.0, 3, 1));
        assert_eq!(doc.layer(i, 0).unwrap().get("tune"), 2.0);
        assert_eq!((pad.get("cut"), pad.get("cut_by")), (0.0, 0.0));
    }
    assert_eq!(doc.pads[23], PadDoc::new(), "nothing past the last slice");
}

#[test]
fn slicing_a_region_starts_at_the_region_and_the_slices_do_not_follow_the_link() {
    let mut doc = Document::empty();
    doc.add_layer(0, LayerDoc::new(SourceDoc::Sample { path: wav("loop"), start: 1000, end: 9000 }));
    doc.pads[0].set("link", 5.0);
    let pads = doc.slice_to_pads(0, 0, &[0, 2500, 5000, 7500], 16, false);
    assert_eq!(pads, 16..20);
    let part = |start, end| SourceDoc::Sample { path: wav("loop"), start, end };
    let slices: Vec<_> = pads.clone().map(|i| doc.layer(i, 0).unwrap().source.clone()).collect();
    assert_eq!(slices, [part(1000, 2500), part(2500, 5000), part(5000, 7500), part(7500, 9000)], "nothing before the first cut is lost");
    assert!(pads.clone().all(|i| doc.pads[i].get("link") == 0.0), "a slice does not also hit pad 5");
    assert_eq!(doc.pads[0].get("link"), 5.0, "the source pad keeps its link");
    assert_eq!(doc.slice_to_pads(0, 0, &[1000, 1000, 400], 32, false), 32..33, "the region's start once, cuts before it dropped");
    assert_eq!(doc.layer(32, 0).unwrap().source, part(1000, 9000));
}

#[test]
fn exclusive_slices_share_the_lowest_choke_group_no_other_pad_uses() {
    let mut doc = Document::factory();
    doc.add_layer(32, LayerDoc::file(wav("loop")));
    doc.pads[40].set("cut_by", 2.0);
    let pads = doc.slice_to_pads(32, 0, &[0, 10, 20, 30], 48, true);
    assert_eq!(pads, 48..52);
    for i in pads.clone() {
        assert_eq!((doc.pads[i].get("cut"), doc.pads[i].get("cut_by")), (3.0, 3.0), "the hats use 1, pad 41 uses 2");
    }
    assert_eq!(doc.layer(51, 0).unwrap().source, SourceDoc::Sample { path: wav("loop"), start: 30, end: u32::MAX });
    let again = doc.slice_to_pads(32, 0, &[0, 5, 8, 9], 48, true);
    assert_eq!(doc.pads[again.start].get("cut"), 3.0, "slicing again over the same pads reuses their group");
    let fewer = doc.slice_to_pads(32, 0, &[0, 5], 48, true);
    assert_eq!(doc.pads[fewer.start].get("cut"), 4.0, "pads 51 and 52 still use group 3");

    let mut full = Document::empty();
    for g in 1..=CHOKE_GROUPS {
        full.pads[g].set("cut", g as f32);
    }
    full.add_layer(0, LayerDoc::file(wav("loop")));
    full.slice_to_pads(0, 0, &[0, 10], 60, true);
    assert_eq!(full.pads[60].get("cut"), CHOKE_GROUPS as f32, "every group taken: the last");
}

#[test]
fn slicing_stops_at_the_last_pad_and_refuses_what_is_not_a_sample() {
    let mut doc = Document::factory();
    doc.add_layer(60, LayerDoc::file(wav("long")));
    let cuts: Vec<usize> = (0..10).map(|i| i * 100).collect();
    assert_eq!(doc.slice_to_pads(60, 0, &cuts, 61, false), 61..64);
    let before = doc.clone();
    assert_eq!(doc.slice_to_pads(0, 0, &cuts, 20, false), 0..0, "a synthesized layer");
    assert_eq!(doc.slice_to_pads(60, 1, &cuts, 20, false), 0..0, "an empty slot");
    assert_eq!(doc.slice_to_pads(60, 0, &[], 20, false), 0..0);
    assert_eq!(doc.slice_to_pads(60, 0, &cuts, 64, false), 0..0);
    assert_eq!(doc, before);
    assert_eq!(numbered(&"z".repeat(40), 12).chars().count(), MAX_NAME);
    assert!(numbered(&"z".repeat(40), 12).ends_with("z 12"));
}

#[test]
fn files_dropped_as_layers_stack_on_one_pad() {
    let mut doc = Document::empty();
    let files = [wav("one"), PathBuf::from("/notes.txt"), wav("two"), PathBuf::from("/x/three.FLAC")];
    assert_eq!(doc.drop_files(5, &files, DropAs::Layers), 3);
    assert_eq!(doc.pads[5].name, "one", "an empty pad takes its first file's name");
    assert_eq!(doc.pads[5].layer_count(), 3);
    assert_eq!(doc.layer(5, 2).unwrap().source, SourceDoc::file("/x/three.FLAC"));
    let many: Vec<PathBuf> = (0..20).map(|i| wav(&format!("m{i}"))).collect();
    assert_eq!(doc.drop_files(5, &many, DropAs::Layers), LAYERS - 3, "until the pad is full");
    assert_eq!(doc.pads[5].name, "one");
    assert_eq!(doc.drop_files(64, &many, DropAs::Layers), 0);
}

#[test]
fn files_dropped_as_pads_go_one_per_pad_and_keep_what_is_there() {
    let mut doc = Document::factory();
    for _ in 0..LAYERS - 1 {
        doc.duplicate_layer(1, 0);
    }
    let files: Vec<PathBuf> = ["a", "b", "c", "d"].map(wav).into();
    assert_eq!(doc.drop_files(0, &files, DropAs::Pads), 3, "pad 2 is full, its file is skipped");
    assert_eq!(doc.pads[0].name, factory_pad_names()[0], "a pad that plays keeps its name");
    assert_eq!(doc.pads[0].layer_count(), 2);
    assert_eq!(doc.layer(0, 1).unwrap().source, SourceDoc::file(wav("a")));
    assert_eq!(doc.pads[1].layer_count(), LAYERS);
    assert_eq!(doc.layer(3, 1).unwrap().source, SourceDoc::file(wav("d")));
    assert_eq!(doc.drop_files(62, &files, DropAs::Pads), 2, "until the last pad");
    assert_eq!((doc.pads[62].name.as_str(), doc.pads[63].name.as_str()), ("a", "b"));
    assert_eq!(doc.layer(62, 0).unwrap().source, SourceDoc::file(wav("a")));
    assert_eq!(doc.drop_files(10, &[PathBuf::from("/readme.md")], DropAs::Pads), 0);
}

#[test]
fn the_kit_plays_samples_once_they_are_ready_and_nothing_before() {
    let doc = doc_with_file(2, &wav("kick"));
    let mut pool = SamplePool::new();
    let silent = |kit: &Kit| match &kit.pads[2].layers[0].as_ref().unwrap().source {
        Source::Sample { data, start: 0, end: u32::MAX } => data.is_none(),
        other => panic!("{other:?}"),
    };
    assert!(silent(&build_kit(&doc, &pool)), "not in the pool");
    pool.insert(wav("kick"), SampleStatus::Loading);
    assert!(silent(&build_kit(&doc, &pool)));
    pool.insert(wav("kick"), SampleStatus::Failed("missing".into()));
    assert!(silent(&build_kit(&doc, &pool)));
    let data = Arc::new(SampleData::new(vec![vec![0.5; 100]], 48_000.0));
    pool.insert(wav("kick"), SampleStatus::Ready { peaks: Arc::new(Peaks::build(&data)), data: Arc::clone(&data) });
    let kit = build_kit(&doc, &pool);
    assert!(!silent(&kit));
    assert_eq!(kit.pads[2].layers[0].as_ref().unwrap().source, Source::file(Some(data)));
    assert!(kit.pads.iter().enumerate().all(|(i, p)| (i == 2) != p.is_empty()));
}

#[test]
fn the_sample_paths_list_every_file_once() {
    let mut doc = Document::factory();
    doc.add_layer(0, LayerDoc::file(wav("a")));
    doc.add_layer(5, LayerDoc::file(wav("a")));
    doc.add_layer(33, LayerDoc::file(wav("b")));
    let paths: Vec<_> = doc.sample_paths().into_iter().collect();
    assert_eq!(paths, [wav("a").as_path(), wav("b").as_path()]);
}

#[test]
fn the_view_is_not_part_of_the_kit() {
    let mut a = Document::factory();
    let mut b = a.clone();
    b.view.selected_pad = 40;
    b.view.browser_dir = Some("/tmp".into());
    assert!(a.same_kit(&b) && a != b);
    a.base_key = 37;
    assert!(!a.same_kit(&b));
}
