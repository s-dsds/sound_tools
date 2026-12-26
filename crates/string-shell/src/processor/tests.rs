//! What the engine is told, for everything a host or the window can send. Notes and controllers
//! only: that it sounds is for tests/host.rs.

use super::*;
use clack_plugin::events::event_types::{
    MidiEvent, NoteChokeEvent, NoteExpressionEvent, NoteOffEvent, NoteOnEvent, ParamValueEvent,
};
use clack_plugin::events::Pckn;
use clack_plugin::utils::ClapId;
use std::sync::Arc;
use string_engine::params::{index_of, table, Values};
use string_engine::rig::Unit;
use string_engine::{Grooves, Kind, Patch, RigChange, Telemetry};
use crate::sound::Devices;

#[derive(Clone, Debug, PartialEq)]
enum Told {
    On(u8, f32),
    /// The same on a string.
    OnString(u8, f32, u8),
    Off(u8),
    Choke(u8),
    AllNotesOff,
    AllOff,
    Bend(f32),
    Wheel(f32),
    Pressure(f32),
    Kick(u8, f32),
    Grooves(usize),
    /// How many boxes the rig has.
    Rigged(usize),
    Load,
    Reset,
}
use Told::*;

/// Writes down what it is told; its sound is the number of things told.
struct Diary {
    kind: Kind,
    /// The highest key that is a note of a chord although it lies in the right hand's octave.
    high: u8,
    told: Vec<Told>,
    values: Vec<Values>,
    beats: Vec<(f64, Option<f64>)>,
    blocks: Vec<usize>,
}

impl Diary {
    fn new(kind: Kind) -> Self {
        Self { kind, high: 0, told: Vec::new(), values: Vec::new(), beats: Vec::new(), blocks: Vec::new() }
    }
}

fn boxes(rig: &string_engine::Rig) -> usize {
    rig.boxes.iter().flatten().count()
}

impl Devices for Diary {
    fn set_rig(&mut self, change: &mut RigChange) -> bool {
        self.told.push(Rigged(boxes(&change.rig)));
        true
    }
    fn retired(&mut self) -> Option<Unit> {
        None
    }
}

impl Sound for Diary {
    fn load(&mut self, _: &Patch) {
        self.told.push(Load);
    }
    fn is_note(&self, key: u8) -> bool {
        let (low, high) = self.kind.range();
        (low..=high.max(self.high)).contains(&key)
    }
    fn set_values(&mut self, values: &Values) {
        self.values.push(*values);
    }
    fn set_grooves(&mut self, grooves: &Grooves) {
        self.told.push(Grooves(grooves.iter().filter(|g| !g.is_empty()).count()));
    }
    fn note_on(&mut self, key: u8, velocity: f32) {
        self.told.push(On(key, velocity));
    }
    fn note_on_string(&mut self, key: u8, velocity: f32, string: u8) {
        self.told.push(OnString(key, velocity, string));
    }
    fn note_off(&mut self, key: u8) {
        self.told.push(Off(key));
    }
    fn choke(&mut self, key: u8) {
        self.told.push(Choke(key));
    }
    fn all_notes_off(&mut self) {
        self.told.push(AllNotesOff);
    }
    fn all_off(&mut self) {
        self.told.push(AllOff);
    }
    fn pitch_bend(&mut self, bend: f32) {
        self.told.push(Bend(bend));
    }
    fn mod_wheel(&mut self, value: f32) {
        self.told.push(Wheel(value));
    }
    fn pressure(&mut self, value: f32) {
        self.told.push(Pressure(value));
    }
    fn kick(&mut self, place: u8, strength: f32) {
        self.told.push(Kick(place, strength));
    }
    fn transport(&mut self, bpm: f64, beat: Option<f64>) {
        self.beats.push((bpm, beat));
    }
    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.blocks.push(left.len());
        left.fill(self.told.len() as f32);
        right.fill(0.0);
    }
    fn reset(&mut self) {
        self.told.push(Reset);
    }
    fn telemetry(&self) -> Telemetry {
        Telemetry { strokes: 7, ..Telemetry::default() }
    }
}

struct Rig {
    core: Arc<Core>,
    player: Player<Diary>,
}

impl Rig {
    fn new(kind: Kind) -> Self {
        let core = Core::with_folder(kind, None);
        let mut player = Player::with_engine(&core, Diary::new(kind), 48_000.0, 256);
        assert_eq!(player.engine.told[..], [Load, Grooves(0), Bend(0.0), Reset]);
        player.engine.told.clear();
        Self { core, player }
    }

    fn event(&mut self, event: &impl AsRef<UnknownEvent>) -> Option<usize> {
        self.player.event(&self.core, event.as_ref(), 0)
    }

    fn midi(&mut self, data: [u8; 3]) {
        self.event(&MidiEvent::new(0, 0, data));
    }

    /// Notes told since the last call: bends of zero and pressure come with every note.
    fn told(&mut self) -> Vec<Told> {
        self.player.engine.told.drain(..).filter(|t| !matches!(t, Bend(0.0) | Pressure(0.0))).collect()
    }

    fn block(&mut self) {
        let _ = self.player.receive(&self.core);
        self.player.render(&self.core, &mut [0.0; 64], &mut [0.0; 64], 0);
    }
}

fn note(key: u8, id: Option<u32>) -> Pckn {
    let id = id.map_or(Match::All, Match::Specific);
    Pckn { port_index: Match::Specific(0), channel: Match::Specific(0), key: Match::Specific(u16::from(key)), note_id: id }
}

#[test]
fn every_way_to_say_a_note_is_understood() {
    let mut rig = Rig::new(Kind::Roots);
    rig.event(&NoteOnEvent::new(0, note(40, None), 0.5));
    rig.event(&NoteOffEvent::new(0, note(40, None), 0.0));
    assert_eq!(rig.told(), [On(40, 0.5), Off(40)]);
    rig.midi([0x93, 41, 127]);
    rig.midi([0x83, 41, 0]);
    rig.midi([0x90, 42, 127]);
    rig.midi([0x90, 42, 0]);
    assert_eq!(rig.told(), [On(41, 1.0), Off(41), On(42, 1.0), Off(42)], "a MIDI note of velocity 0 is a release");
    rig.event(&NoteOnEvent::new(0, note(43, None), 0.0));
    assert_eq!(rig.told(), [On(43, 0.0)], "a CLAP one is a very soft note");
    rig.event(&NoteChokeEvent::new(0, note(43, None)));
    rig.event(&NoteOffEvent::new(0, note(43, None), 0.0));
    assert_eq!(rig.told(), [Choke(43)], "and its end after that says nothing more");
    rig.event(&NoteOffEvent::new(0, note(50, None), 0.0));
    assert_eq!(rig.told(), [], "nor does the end of a note that never was");
}

#[test]
fn the_end_of_an_earlier_note_does_not_end_a_later_one_on_the_same_key() {
    let mut rig = Rig::new(Kind::Upright);
    rig.event(&NoteOnEvent::new(0, note(40, Some(1)), 1.0));
    rig.event(&NoteOnEvent::new(0, note(40, Some(2)), 1.0));
    rig.event(&NoteOffEvent::new(0, note(40, Some(1)), 0.0));
    assert_eq!(rig.told(), [On(40, 1.0), On(40, 1.0)]);
    rig.event(&NoteOffEvent::new(0, note(40, Some(2)), 0.0));
    assert_eq!(rig.told(), [Off(40)]);
    // An end that only gives the id.
    rig.event(&NoteOnEvent::new(0, note(41, Some(3)), 1.0));
    rig.event(&NoteOffEvent::new(0, Pckn { key: Match::All, ..note(0, Some(3)) }, 0.0));
    assert_eq!(rig.told(), [On(41, 1.0), Off(41)]);
    // Everything.
    rig.event(&NoteOffEvent::new(0, Pckn::match_all(), 0.0));
    rig.event(&NoteChokeEvent::new(0, Pckn::match_all()));
    assert_eq!(rig.told(), [AllNotesOff, AllNotesOff, AllOff]);
}

#[test]
fn the_pedal_holds_notes_but_not_style_keys_or_the_right_hand() {
    let mut rig = Rig::new(Kind::Roots);
    let style = Kind::Roots.style_key();
    rig.midi([0xb0, 64, 127]);
    for key in [40, 43, style, 86] {
        rig.midi([0x90, key, 127]);
        rig.midi([0x80, key, 0]);
    }
    assert_eq!(rig.told(), [On(40, 1.0), On(43, 1.0), On(style, 1.0), Off(style), On(86, 1.0), Off(86)]);
    // Played again while the pedal holds it, and still down when the pedal comes up.
    rig.midi([0x90, 43, 127]);
    rig.midi([0xb0, 64, 0]);
    assert_eq!(rig.told(), [On(43, 1.0), Off(40)]);
    rig.midi([0x80, 43, 0]);
    assert_eq!(rig.told(), [Off(43)]);
}

#[test]
fn the_top_of_a_high_chord_is_a_note_with_a_pedal_and_pressure() {
    let mut rig = Rig::new(Kind::Wacka);
    // Two octaves up the neck: the engine takes the highest key for a part of the chord.
    rig.player.engine.high = 86;
    rig.midi([0xb0, 64, 127]);
    rig.midi([0x90, 86, 127]);
    rig.midi([0xa0, 86, 127]);
    // What it was when it was pressed counts, whatever the engine says by now.
    rig.player.engine.high = 0;
    rig.midi([0x80, 86, 0]);
    assert_eq!(rig.told(), [On(86, 1.0), Pressure(1.0)], "the pedal holds it");
    rig.midi([0xb0, 64, 0]);
    assert_eq!(rig.told(), [Off(86)]);
    // The next one is a stroke of the right hand: it leaves the bend and the pressure alone.
    rig.midi([0x90, 86, 127]);
    rig.midi([0x80, 86, 0]);
    assert!(rig.player.engine.told.iter().all(|told| matches!(told, On(86, _) | Off(86))), "{:?}", rig.player.engine.told);
}

#[test]
fn controllers_reach_the_engine_and_a_reset_brings_them_home() {
    let mut rig = Rig::new(Kind::Wacka);
    rig.midi([0xb0, 1, 127]);
    rig.midi([0xd0, 127, 0]);
    rig.midi([0xe0, 127, 127]);
    rig.block();
    assert_eq!(rig.told(), [Wheel(1.0), Pressure(1.0), Bend(1.0)]);
    rig.midi([0xe0, 0, 0]);
    rig.block();
    assert_eq!(rig.told(), [Bend(-1.0)]);
    rig.midi([0xb0, 121, 0]);
    rig.block();
    assert_eq!(rig.told(), [Wheel(0.0)], "and bend and pressure of nothing");
    rig.midi([0xb0, 123, 0]);
    rig.midi([0xb0, 120, 0]);
    assert_eq!(rig.told(), [AllNotesOff, AllNotesOff, AllOff]);
}

#[test]
fn pressure_is_the_harder_of_channel_and_newest_note() {
    let mut rig = Rig::new(Kind::Roots);
    rig.midi([0x90, 40, 127]);
    rig.midi([0xa0, 40, 127]);
    rig.midi([0xa0, 30, 64]);
    rig.midi([0xd0, 64, 0]);
    rig.event(&NoteExpressionEvent::new(0, note(40, None), NoteExpressionType::Pressure, 0.25));
    let half = 64.0 / 127.0;
    assert_eq!(rig.told(), [On(40, 1.0), Pressure(1.0), Pressure(1.0), Pressure(half)], "another key's does not count");
}

#[test]
fn note_tuning_and_the_wheel_make_one_bend() {
    let mut rig = Rig::new(Kind::Roots);
    let range = params::BEND;
    let tune = |rig: &mut Rig, semitones| rig.event(&NoteExpressionEvent::new(
        0, note(40, None), NoteExpressionType::Tuning, semitones,
    ));
    rig.event(&NoteOnEvent::new(0, note(40, None), 1.0));
    rig.told();
    tune(&mut rig, 1.0);
    rig.block();
    assert_eq!(rig.told(), [Bend(0.5)], "one semitone of the two of the wheel");
    assert_eq!(rig.player.engine.values.last().unwrap()[range], 2.0);
    tune(&mut rig, 12.0);
    rig.block();
    assert_eq!(rig.told(), [Bend(0.5)], "twelve of the widest range there is");
    assert_eq!(rig.player.engine.values.last().unwrap()[range], 24.0);
    assert_eq!(rig.core.params.get(range), 2.0, "the knob stays");
    // The next note starts without it.
    rig.event(&NoteOnEvent::new(0, note(41, None), 1.0));
    assert_eq!(rig.told(), [On(41, 1.0)]);
    assert_eq!(rig.player.engine.values.last().unwrap()[range], 2.0);
    for bad in [f64::NAN, f64::INFINITY] {
        rig.event(&NoteExpressionEvent::new(0, note(41, None), NoteExpressionType::Tuning, bad));
    }
    rig.block();
    assert_eq!(rig.told(), []);
}

#[test]
fn a_parameter_changed_before_a_note_counts_for_it() {
    let mut rig = Rig::new(Kind::Offbeat);
    let style = index_of("play_style").unwrap();
    let event = |index: usize, value| ParamValueEvent::new(
        0, ClapId::new(table(Kind::Offbeat)[index].id), Pckn::match_all(), value,
    );
    assert_eq!(rig.event(&event(style, 3.0)), Some(style));
    let heard = rig.player.engine.values.len();
    rig.event(&NoteOnEvent::new(0, note(50, None), 1.0));
    assert_eq!(rig.player.engine.values.len(), heard + 1, "told once, with the note");
    assert_eq!(rig.player.engine.values.last().unwrap()[style], 3.0);
    // A guitar has no double bass body: to the host there is no such parameter.
    let air = index_of("body_air").unwrap();
    assert_eq!(rig.event(&event(air, 0.9)), None);
    assert_ne!(rig.core.params.get(air), 0.9);
}

#[test]
fn edits_and_keys_of_the_window_arrive_with_the_next_block() {
    let mut rig = Rig::new(Kind::Wacka);
    rig.core.press_key(60, 0.5);
    rig.core.pitch_bend(0.5);
    rig.core.mod_wheel(0.3);
    rig.core.release_key(60);
    rig.block();
    assert_eq!(rig.told(), [On(60, 0.5), Wheel(0.3), Off(60), Bend(0.5)]);
    rig.core.edit(|p| p.grooves[1].steps[0].on = true);
    rig.block();
    assert_eq!(rig.told(), [Grooves(1), Bend(0.5)]);
    let quiet = rig.player.engine.told.len();
    rig.core.load_patch(Patch::init(Kind::Wacka));
    rig.core.all_off();
    rig.block();
    assert_eq!(rig.player.engine.told.len() - quiet, 4, "{:?}", rig.player.engine.told);
}

#[test]
fn a_kick_from_the_window_reaches_the_box() {
    let mut rig = Rig::new(Kind::Wacka);
    rig.core.kick(5, 0.8);
    rig.core.kick(1, f32::NAN);
    rig.core.kick(4000, 1.0);
    rig.block();
    assert_eq!(rig.told(), [Kick(5, 0.8), Kick(1, 0.0)]);
}

#[test]
fn another_rig_comes_before_the_values_and_keys_that_belong_to_it() {
    let mut rig = Rig::new(Kind::Roots);
    let board = string_engine::rigs::rigs()[0].board;
    rig.core.edit_rig("", |b| *b = board);
    rig.core.param_set(index_of("hand_place").unwrap(), 0.42);
    rig.core.press_key(40, 0.5);
    let heard = rig.player.engine.values.len();
    assert!(rig.player.receive(&rig.core), "somebody has to drop what is left of it");
    rig.core.sweep();
    assert_eq!(rig.told(), [Rigged(boxes(&board.rig)), On(40, 0.5)]);
    assert_eq!(rig.player.engine.values[heard], rig.core.patch().values);
    assert!(!rig.player.receive(&rig.core));
    assert_eq!(rig.told(), []);
}

#[test]
fn long_blocks_are_rendered_in_parts_that_follow_the_song() {
    let mut rig = Rig::new(Kind::Upright);
    let (mut l, mut r) = ([9.0; 1000], [9.0; 1000]);
    rig.player.render(&rig.core, &mut l, &mut r, 0);
    assert_eq!(rig.player.engine.blocks, [256, 256, 256, 232]);
    assert_eq!(rig.player.engine.beats[0], (DEFAULT_BPM, None));
    assert!(l.iter().chain(&r).all(|v| *v != 9.0));
    assert_eq!(rig.core.telemetry.load().strokes, 7, "reported about 90 times a second");
    assert!(!rig.core.transport.from_host());
}

#[test]
fn a_reset_forgets_everything_held() {
    let mut rig = Rig::new(Kind::Roots);
    rig.midi([0xb0, 64, 127]);
    rig.midi([0x90, 40, 127]);
    rig.midi([0xe0, 127, 127]);
    rig.player.reset(&rig.core);
    rig.told();
    rig.midi([0x80, 40, 0]);
    rig.midi([0x90, 41, 127]);
    rig.midi([0x80, 41, 0]);
    rig.block();
    assert_eq!(rig.told(), [On(41, 1.0), Off(41)], "no key, no pedal, no bend");
}

#[test]
fn a_string_somebody_points_at_goes_along_with_the_note_and_with_no_other() {
    let mut rig = Rig::new(Kind::Roots);
    rig.core.press_string(38, 0.5, 1);
    rig.block();
    assert_eq!(rig.told(), [OnString(38, 0.5, 1)]);
    // The finger slides, and the key is let go of like any other.
    rig.core.press_string(40, 0.5, 1);
    rig.core.release_pointer();
    rig.core.press_pointer(38, 0.5);
    rig.core.release_pointer();
    rig.block();
    assert_eq!(rig.told(), [OnString(40, 0.5, 1), Off(38), Off(40), On(38, 0.5), Off(38)]);
    rig.midi([0x90, 38, 127]);
    assert_eq!(rig.told(), [On(38, 1.0)]);
}

#[test]
fn a_key_sounds_while_anybody_holds_it() {
    let mut rig = Rig::new(Kind::Roots);
    // Listen, the mouse and the host all hold a low A.
    rig.core.hold_keys(&[33]);
    rig.block();
    assert_eq!(rig.told(), [On(33, 0.75)]);
    rig.core.press_pointer(33, 0.5);
    rig.core.release_pointer();
    rig.block();
    assert_eq!(rig.told(), [On(33, 0.5)], "plucked again, and still held");
    rig.midi([0x90, 33, 127]);
    rig.midi([0x80, 33, 0]);
    rig.midi([0x80, 33, 0]);
    assert_eq!(rig.told(), [On(33, 1.0)]);
    assert!(rig.core.is_holding());
    rig.midi([0x90, 33, 127]);
    rig.core.let_ring();
    rig.block();
    assert_eq!(rig.told(), [On(33, 1.0)], "now the host holds it");
    assert!(!rig.core.is_holding());
    rig.midi([0x80, 33, 0]);
    assert_eq!(rig.told(), [Off(33)]);
}

#[test]
fn listening_ends_when_everything_does() {
    for way in ["CC 123", "CC 120", "all notes off", "all choked", "both choked", "a reset", "silence", "a full mailbox"] {
        let mut rig = Rig::new(Kind::Wacka);
        rig.core.hold_keys(&[57, 60]);
        rig.block();
        assert_eq!(rig.told(), [On(57, 0.75), On(60, 0.75)]);
        let all = Pckn::match_all();
        match way {
            "CC 123" => rig.midi([0xb0, 123, 0]),
            "CC 120" => rig.midi([0xb0, 120, 0]),
            "all notes off" => drop(rig.event(&NoteOffEvent::new(0, all, 0.0))),
            "all choked" => drop(rig.event(&NoteChokeEvent::new(0, all))),
            "both choked" => {
                rig.event(&NoteChokeEvent::new(0, note(57, None)));
                assert!(rig.core.is_holding(), "one still sounds");
                rig.event(&NoteChokeEvent::new(0, note(60, None)));
            }
            "a reset" => rig.player.reset(&rig.core),
            "silence" => rig.core.all_off(),
            _ => (0..300).for_each(|_| rig.core.press_key(40, 1.0)),
        }
        if way == "silence" {
            rig.block();
        }
        assert!(!rig.core.is_holding(), "{way}: nothing sounds, and the button says Stop");
        rig.block();
        rig.told();
        rig.core.hold_keys(&[64]);
        rig.block();
        assert_eq!((rig.told(), rig.core.is_holding()), (vec![On(64, 0.75)], true), "{way}: and again");
    }
}

#[test]
fn a_new_listen_is_not_ended_by_what_ended_the_last() {
    let mut rig = Rig::new(Kind::Roots);
    rig.core.hold_keys(&[33]);
    rig.block();
    rig.core.let_ring();
    rig.core.hold_keys(&[33]);
    // It has not reached the audio thread yet.
    rig.midi([0xb0, 123, 0]);
    assert!(rig.core.is_holding());
    rig.told();
    rig.block();
    assert_eq!(rig.told(), [On(33, 0.75)]);
}
