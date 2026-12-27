//! The plugin as a host sees it.

mod common;

use common::*;
use keys_engine::params::{table, PARAMS};
use keys_engine::{factory_patches, render, Patch, RenderNote};
use plugin_host::*;

/// No noises, nothing out of line, nothing after the pickups.
fn plain() -> Patch {
    Patch::named("Plain", "Test").with("keys_age", 0.0).with("keys_noise", 0.0).with("amp_on", 0.0)
}

const A3: f64 = 220.0;

/// Strength of `hz` in `x`.
fn tone(x: &[f32], hz: f64) -> f64 {
    let n = x.len() as f64;
    let (mut re, mut im) = (0.0, 0.0);
    for (i, v) in x.iter().enumerate() {
        let w = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n).cos();
        let (s, c) = (std::f64::consts::TAU * hz * i as f64 / RATE).sin_cos();
        re += w * f64::from(*v) * c;
        im += w * f64::from(*v) * s;
    }
    4.0 * re.hypot(im) / n
}

/// Whether `x` sounds at `semitones` above A3 rather than at A3 or a little beside.
fn sounds_at(x: &[f32], semitones: f64) -> bool {
    let at = |s: f64| tone(x, A3 * (s / 12.0).exp2());
    [-1.0, -0.5, 0.5, 1.0].iter().all(|off| at(semitones) > 3.0 * at(semitones + off))
}

#[test]
fn it_introduces_itself_as_an_instrument_with_a_stereo_output_and_notes() {
    let plugin = load();
    let info = plugin.info();
    assert_eq!((info.id.as_str(), info.name.as_str()), ("com.dsds.keys", "Keys"));
    assert_eq!(info.kind, Kind::from_features(&["instrument", "synthesizer", "stereo"]));
    assert!(plugin.audio_inputs().is_empty());
    let out = plugin.audio_outputs();
    assert_eq!((out.len(), out[0].channels, out[0].main), (1, 2, true));
    assert_eq!((plugin.note_inputs().len(), plugin.note_outputs().len()), (1, 0));
    assert!(plugin.note_inputs()[0].supports(NoteDialect::Midi) && plugin.note_inputs()[0].supports(NoteDialect::Clap));
}

#[test]
fn every_parameter_is_there_with_words_and_back() {
    let plugin = load();
    assert_eq!(plugin.params().len(), PARAMS);
    for (info, p) in plugin.params().iter().zip(table()) {
        assert_eq!((info.id, info.name.as_str(), info.default as f32), (p.id, p.name.as_str(), p.spec.default));
        assert!(info.flags.automatable && info.module == p.block.name, "{}", p.key);
        let text = plugin.param_text(p.id, info.default).unwrap();
        let back = plugin.param_from_text(p.id, &text).unwrap_or_else(|| panic!("{} does not read its own {text:?}", p.key));
        assert!((back - info.default).abs() <= 0.01 * (info.max - info.min), "{}: {text} became {back}", p.key);
    }
    assert_eq!(plugin.param_text(id("keys_model"), 2.0).as_deref(), Some("Struck strings"));
    assert_eq!(plugin.param_text(id("strings_pickup"), 3.0).as_deref(), Some("Out of phase"));
}

#[test]
fn it_sounds_as_the_engine_alone_does() {
    for patch in factory_patches().iter().step_by(6) {
        let notes = [RenderNote { beat: 0.0, beats: 0.4, key: 45, velocity: 0.75 }, RenderNote { beat: 0.1, beats: 0.2, key: 64, velocity: 0.5 }];
        let alone = render(patch, RATE, &notes, 60.0, 0.6);
        let events = [Event::note_on(0, 45, 0.75), Event::note_on(4800, 64, 0.5), Event::note_off(14_400, 64), Event::note_off(19_200, 45)];
        let here = play(patch, alone[0].len(), &events, &[256]);
        assert!(rms(&alone[0]) > 0.003);
        assert!(here == alone, "{}", patch.name);
    }
}

#[test]
fn blocks_of_any_size_give_the_same_sound() {
    for model in 0..3 {
        let events = [
            Event::note_on(100, 40, 0.9),
            Event::midi(3000, [0xe0, 0, 100]),
            Event::param(5001, id("master_volume"), -20.0),
            Event::param(6000, id("tine_gap"), 0.1),
            Event::note_on(7777, 47, 0.7),
            Event::midi(8100, [0xb0, 64, 127]),
            Event::note_off(9000, 47),
            Event::midi(12_000, [0xb0, 64, 0]),
        ];
        let patch = Patch::init().with("keys_model", model as f32);
        let whole = play(&patch, 16_000, &events, &[1024]);
        assert!(rms(&whole[0]) > 0.003);
        for blocks in [vec![1], vec![64], vec![7, 501, 33]] {
            assert!(play(&patch, 16_000, &events, &blocks) == whole, "{model} in {blocks:?}");
        }
    }
}

#[test]
fn a_note_starts_at_its_frame_and_ends_when_it_is_let_go() {
    let clap = [Event::note_on(1000, 57, 0.8), Event::note_off(20_000, 57)];
    let midi = [Event::midi(1000, [0x93, 57, 100]), Event::midi(20_000, [0x83, 57, 0])];
    let zero = [Event::midi(1000, [0x90, 57, 100]), Event::midi(20_000, [0x90, 57, 0])];
    let all = [Event::note_on(1000, 57, 0.8), Event::new(20_000, EventKind::NoteOff { note: NoteAddress::ALL, velocity: 0.0 })];
    for events in [clap, midi, zero, all] {
        let [l, _] = play(&plain(), 48_000, &events, &[256]);
        assert!(l[..1000].iter().all(|x| *x == 0.0), "nothing before the note");
        assert!(rms(&l[1000..2000]) > 1e-3 && sounds_at(&l[5000..20_000], 0.0));
        assert!(rms(&l[44_000..]) < 1e-4 * rms(&l[5000..20_000]).max(0.1), "it ends");
    }
}

#[test]
fn the_end_of_an_earlier_note_does_not_end_a_later_one_on_the_same_key() {
    let note = |id| NoteAddress { id, ..NoteAddress::key(57) };
    let events = [
        Event::new(0, EventKind::NoteOn { note: note(1), velocity: 0.8 }),
        Event::new(5000, EventKind::NoteOn { note: note(2), velocity: 0.8 }),
        Event::new(6000, EventKind::NoteOff { note: note(1), velocity: 0.0 }),
        Event::new(24_000, EventKind::NoteOff { note: note(2), velocity: 0.0 }),
    ];
    let [l, _] = play(&plain(), 48_000, &events, &[256]);
    let sounding = rms(&l[8000..12_000]);
    assert!(rms(&l[20_000..24_000]) > 0.5 * sounding, "the second note goes on");
    assert!(rms(&l[44_000..]) < 0.01 * sounding, "until its own end");
}

#[test]
fn choke_all_notes_off_and_all_sound_off_silence_it_even_against_the_pedal() {
    let choke = EventKind::NoteChoke { note: NoteAddress::key(57) };
    for stop in [Event::new(8000, choke), Event::midi(8000, [0xb0, 123, 0]), Event::midi(8000, [0xb0, 120, 0])] {
        let [l, _] = play(&plain(), 30_000, &[Event::midi(0, [0xb0, 64, 127]), Event::note_on(0, 57, 0.8), stop], &[256]);
        assert!(rms(&l[26_000..]) < 0.003 * rms(&l[4000..8000]), "{stop:?}");
    }
}

#[test]
fn the_pedal_holds_what_is_let_go() {
    let events = |down: u8| [Event::midi(0, [0xb0, 64, down]), Event::note_on(0, 57, 0.8), Event::note_off(9600, 57), Event::midi(24_000, [0xb0, 64, 0])];
    let late = |down: u8| {
        let [l, _] = play(&plain(), 48_000, &events(down), &[256]);
        (rms(&l[20_000..24_000]), rms(&l[44_000..]))
    };
    assert!(late(127).0 > 100.0 * late(0).0 && late(127).1 < 0.01 * late(127).0);
}

#[test]
fn wheel_and_expressions_bend_the_pitch_and_one_key_of_a_chord_alone() {
    let express = |key: i16, expression, value| Event::new(4800, EventKind::NoteExpression { note: NoteAddress::key(key), expression, value });
    let play = |events: &[Event]| play(&plain(), 40_000, events, &[256])[0][20_000..].to_vec();
    assert!(sounds_at(&play(&[Event::note_on(0, 57, 0.6), Event::midi(4800, [0xe0, 127, 127])]), 2.0));
    assert!(sounds_at(&play(&[Event::note_on(0, 57, 0.6), Event::midi(4800, [0xe0, 0, 0])]), -2.0));
    assert!(sounds_at(&play(&[Event::note_on(0, 57, 0.6), express(57, Expression::Tuning, 3.5)]), 3.5));
    assert!(sounds_at(&play(&[Event::note_on(0, 57, 0.6), express(58, Expression::Tuning, 3.5)]), 0.0));
    // Two keys, one of them turned down.
    let chord = [Event::note_on(0, 57, 0.6), Event::note_on(0, 64, 0.6)];
    let both = play(&chord);
    let one = play(&[chord[0], chord[1], express(64, Expression::Volume, 0.0)]);
    let e4 = A3 * (7.0f64 / 12.0).exp2();
    assert!(tone(&one, e4) < 0.1 * tone(&both, e4) && tone(&one, A3) > 0.9 * tone(&both, A3));
}

#[test]
fn a_saved_state_brings_everything_back() {
    let mut plugin = load();
    for (n, p) in plugin.params().to_vec().iter().enumerate() {
        let part = (n * 37 % 100) as f64 / 100.0;
        plugin.set_param(p.id, p.min + (p.max - p.min) * part).unwrap();
    }
    let state = plugin.save_state().unwrap();
    let mut other = load();
    assert_ne!(other.save_state().unwrap(), state);
    other.load_state(&state).unwrap();
    for p in table() {
        // The engine works in f32, and that is what is saved.
        let of = |plugin: &Plugin| plugin.param_value(p.id).unwrap() as f32;
        assert_eq!(of(&other), of(&plugin), "{}", p.key);
    }
    assert_eq!(other.save_state().unwrap(), state);
    let patch = Patch::from_json(&state).expect("a state is a patch file");
    assert_eq!(patch.get("tine_gap"), plugin.param_value(id("tine_gap")).unwrap() as f32);
}

#[test]
fn a_state_that_is_not_its_own_is_refused_and_changes_nothing() {
    let mut plugin = with(&factory_patches()[4]);
    let state = plugin.save_state().unwrap();
    for bad in [&b"junk"[..], b"", br#"{"format":"dsds.growl","version":1}"#, &state[..state.len() / 2]] {
        assert!(plugin.load_state(bad).is_err());
        assert_eq!(plugin.save_state().unwrap(), state);
    }
}
