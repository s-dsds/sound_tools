//! The plugin as a host sees it.

mod common;

use common::*;
use grit::params::{self, DEFS};
use grit_engine::{factory_presets, Engine, Model, Settings, LATENCY};
use plugin_host::*;

fn id(index: usize) -> u32 {
    DEFS[index].id
}

#[test]
fn it_introduces_itself_as_an_effect_with_one_stereo_pair_and_notes() {
    let plugin = load();
    let info = plugin.info();
    assert_eq!((info.id.as_str(), info.name.as_str()), ("com.dsds.grit", "Grit"));
    assert_eq!(info.kind, Kind::from_features(&["audio-effect"]));
    for ports in [plugin.audio_inputs(), plugin.audio_outputs()] {
        assert_eq!((ports.len(), ports[0].channels, ports[0].main), (1, 2, true));
    }
    assert_eq!((plugin.note_inputs().len(), plugin.note_outputs().len()), (1, 0));
    assert!(plugin.note_inputs()[0].supports(NoteDialect::Midi));
}

#[test]
fn the_host_hears_of_the_delay_and_finds_it_in_the_sound() {
    let mut plugin = load();
    let mut rig = Rig::new(&mut plugin);
    assert_eq!(plugin.latency() as usize, LATENCY, "known once it is active");
    let input = music(20_000);
    let dry = [Event::param(0, id(params::MIX), 0.0)];
    let output = rig.play(&input, &dry, &[256]);
    // The mix takes a moment to arrive.
    for (input, output) in input.iter().zip(&output) {
        assert_eq!(output[12_000..], input[12_000 - LATENCY..20_000 - LATENCY]);
    }
}

#[test]
fn every_parameter_is_there_with_words_and_back() {
    let plugin = load();
    assert_eq!(plugin.params().len(), DEFS.len());
    for (info, def) in plugin.params().iter().zip(&DEFS) {
        assert_eq!((info.id, info.name.as_str(), info.min, info.max, info.default), (def.id, def.name, def.min, def.max, def.default));
        assert!(info.flags.automatable && !info.module.is_empty(), "{}", def.name);
        assert_eq!(plugin.param_value(def.id), Some(def.default));
        let text = plugin.param_text(def.id, def.default).unwrap();
        let back = plugin.param_from_text(def.id, &text).unwrap_or_else(|| panic!("{} does not read its own {text:?}", def.name));
        assert!((back - def.default).abs() <= 0.01 * (def.max - def.min), "{}: {text} became {back}", def.name);
    }
    assert_eq!(plugin.param_text(id(params::MODEL), 2.0).as_deref(), Some("Micro 8"));
    assert_eq!(plugin.param_text(id(params::BITS), 0.0).as_deref(), Some("Model"));
}

#[test]
fn it_sounds_as_the_engine_alone_does() {
    let input = music(30_000);
    for preset in factory_presets().iter().step_by(4) {
        let [mut left, mut right] = input.clone();
        let mut engine = Engine::new(RATE);
        engine.settings = preset.settings;
        for (l, r) in left.chunks_mut(256).zip(right.chunks_mut(256)) {
            engine.process(l, r, 120.0);
        }
        let output = through(&input, &sets(&preset.settings), &[256]);
        assert!(output == [left, right], "{}", preset.name);
    }
}

#[test]
fn blocks_of_any_size_give_the_same_sound() {
    let input = music(40_000);
    let mut events = sets(&factory_presets()[4].settings);
    events.extend([
        Event::note_on(9_001, 60, 1.0),
        Event::param(12_345, id(params::DRIVE), 12.0),
        Event::note_off(20_777, 60),
        Event::param(25_000, id(params::MODEL), 3.0),
        Event::param(31_111, id(params::PITCH), -7.0),
    ]);
    let whole = through(&input, &events, &[1_024]);
    assert!(rms(&whole[0]) > 0.01);
    for blocks in [vec![1], vec![64], vec![7, 501, 33]] {
        assert!(through(&input, &events, &blocks) == whole, "{blocks:?}");
    }
}

/// Whether the sound repeats itself every `period` frames from `from` on, for `frames`.
fn repeats(sound: &[f32], from: usize, period: usize, frames: usize) -> bool {
    let (a, b) = (&sound[from..from + frames], &sound[from + period..from + period + frames]);
    let apart: Vec<f32> = a.iter().zip(b).map(|(a, b)| a - b).collect();
    rms(&apart) < 0.25 * rms(a)
}

#[test]
fn a_key_a_midi_note_and_the_parameter_all_hold_the_last_beat() {
    // A quarter at 120 bpm.
    let beat = 24_000;
    let input = music(120_000);
    let note = |on: bool, frame| Event::midi(frame, if on { [0x90, 60, 100] } else { [0x80, 60, 0] });
    let hold = |on: bool, frame| Event::param(frame, id(params::HOLD), if on { 1.0 } else { 0.0 });
    let begun = 26_000;
    for (name, on, off) in [
        ("key", Event::note_on(begun, 60, 1.0), Event::note_off(90_000, 60)),
        ("midi", note(true, begun), note(false, 90_000)),
        ("parameter", hold(true, begun), hold(false, 90_000)),
    ] {
        let output = through(&input, &[on, off], &[480]);
        assert!(repeats(&output[1], 30_000, beat, 20_000), "{name}: the beat comes again");
        assert!(!repeats(&output[1], 93_000, beat, 2_000), "{name}: and no more after letting go");
    }
    let free = through(&input, &[], &[480]);
    for (from, frames) in [(30_000, 20_000), (93_000, 2_000)] {
        assert!(!repeats(&free[1], from, beat, frames), "the sound itself does not repeat");
    }
}

#[test]
fn the_held_beat_follows_the_hosts_tempo_unless_told_otherwise() {
    let input = music(120_000);
    let play = |tempo: f64, events: &[Event]| {
        let mut plugin = load();
        let mut rig = Rig::new(&mut plugin);
        rig.transport.tempo = tempo;
        rig.play(&input, events, &[480]).concat()
    };
    let note = Event::note_on(40_000, 60, 1.0);
    let right = 120_000;
    // At 160 bpm a quarter is 18000 frames, at 120 bpm 24000.
    assert!(repeats(&play(160.0, &[note])[right..], 45_000, 18_000, 20_000));
    let alone = [Event::param(0, id(params::SYNC), 0.0), Event::param(0, id(params::BPM), 120.0), note];
    assert!(repeats(&play(160.0, &alone)[right..], 45_000, 24_000, 20_000));
}

#[test]
fn silence_stays_silence_in_every_preset_without_noise() {
    let silence = [vec![0.0f32; 12_000], vec![0.0f32; 12_000]];
    for preset in factory_presets().iter().filter(|p| p.settings.noise.is_none()) {
        let output = through(&silence, &sets(&preset.settings), &[512]);
        assert!(output.iter().flatten().all(|x| *x == 0.0), "{}", preset.name);
    }
}

#[test]
fn a_saved_state_brings_everything_back() {
    let mut plugin = load();
    for (n, def) in DEFS.iter().enumerate() {
        let part = (n * 37 % 100) as f64 / 100.0;
        plugin.set_param(def.id, def.min + (def.max - def.min) * part).unwrap();
    }
    let state = plugin.save_state().unwrap();
    let mut other = load();
    other.load_state(&state).unwrap();
    for def in &DEFS {
        assert_eq!(other.param_value(def.id), plugin.param_value(def.id), "{}", def.name);
    }
    assert_ne!(other.param_value(id(params::DRIVE)), Some(DEFS[params::DRIVE].default));
    assert_eq!(other.save_state().unwrap(), state);
}

#[test]
fn a_state_that_is_not_its_own_is_refused_and_changes_nothing() {
    let mut plugin = load();
    plugin.set_param(id(params::DRIVE), 9.0).unwrap();
    for bad in [&b"junk"[..], br#"{"format":"dsds.glitch","version":1,"params":{"drive":1}}"#, br#"{"format":"dsds.grit","version":2,"params":{"drive":1}}"#] {
        assert!(plugin.load_state(bad).is_err());
        assert_eq!(plugin.param_value(id(params::DRIVE)), Some(9.0));
    }
    plugin.load_state(br#"{"format":"dsds.grit","version":1,"params":{"mix":0.5,"from later":3}}"#).unwrap();
    assert_eq!((plugin.param_value(id(params::MIX)), plugin.param_value(id(params::DRIVE))), (Some(0.5), Some(0.0)));
}

#[test]
fn each_machine_sounds_different_from_the_moment_it_is_chosen() {
    let input = music(24_000);
    let sounds: Vec<_> = (0..Model::ALL.len())
        .map(|m| through(&input, &[Event::param(0, id(params::MODEL), m as f64)], &[512]))
        .collect();
    for (i, a) in sounds.iter().enumerate() {
        assert!(rms(&a[1][8_000..]) > 0.02, "{i} is heard");
        for b in &sounds[i + 1..] {
            let apart: Vec<f32> = a[1][8_000..].iter().zip(&b[1][8_000..]).map(|(a, b)| a - b).collect();
            assert!(rms(&apart) > 0.003, "{i} is not another one");
        }
    }
    assert_eq!(Settings::default().model, Model::ALL[0]);
}
