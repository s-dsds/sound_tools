//! A song to look at: an instrument for each kind of box, and every kind of cable.
#![allow(dead_code)]

use hum_song::{
    Cable, CableId, CableKind, Instrument, Machine, MachineId, MachineKind, MidiSource, NoteRule, Param, ParamTarget, PluginRef, Ports,
    SampleId, Song, Transfer,
};
use hum_link::{
    Fake, Happened, Link, NoteSeen, Play, PluginChoice, Point, Recorded, Render, Rendered, Source, Status, Template,
};
use hum_ui::{Harness, Workspace};
use hum_view_machines::MachinesView;
use sample_kit::sample::{Peaks, SampleData};
use std::cell::RefCell;
use std::sync::Arc;

pub fn param(id: u32, module: &str, name: &str, value: f64) -> Param {
    Param {
        id,
        name: name.into(),
        module: module.into(),
        min: 0.0,
        max: 1.0,
        default: 0.5,
        value,
        stepped: false,
        hidden: false,
        automatable: true,
    }
}

pub fn ports(audio_in: bool, audio_out: bool, note_in: bool, note_out: bool) -> Ports {
    let port = |on: bool, name: &str| if on { vec![name.to_owned()] } else { Vec::new() };
    Ports { audio_in: port(audio_in, "In"), audio_out: port(audio_out, "Out"), note_in: port(note_in, "Notes"), note_out: port(note_out, "Notes") }
}

pub fn plugin(name: &str) -> MachineKind {
    MachineKind::Plugin(PluginRef {
        format: "clap".into(),
        id: format!("test.{name}"),
        name: name.into(),
        path: format!("/test/{name}.clap"),
    })
}

pub fn machine(song: &mut Song, name: &str, kind: MachineKind, ports: Ports, params: Vec<Param>, place: (i32, i32)) -> MachineId {
    let id = MachineId(song.fresh_id());
    let machine = Machine { id, name: name.into(), kind, place, muted: false, bypassed: false, solo: false, ports, params, state: None };
    song.machines.push(Arc::new(machine));
    id
}

pub fn cable(song: &mut Song, from: MachineId, to: MachineId, kind: CableKind) -> CableId {
    let id = CableId(song.fresh_id());
    song.cables.push(Cable { id, from, to, muted: false, kind });
    id
}

pub fn audio(gain: f32) -> CableKind {
    CableKind::Audio { from_port: 0, to_port: 0, gain, pan: 0.0 }
}

pub fn notes(low: u8, high: u8, transpose: i8) -> CableKind {
    let rule = NoteRule { key_low: low, key_high: high, transpose, ..NoteRule::default() };
    CableKind::Notes { from_port: 0, to_port: 0, rule }
}

pub fn control(knob: u32, param: u32, points: &[(f32, f32)]) -> CableKind {
    CableKind::Control { knob, param, transfer: Transfer { points: points.to_vec() } }
}

/// Synth to echo to master, with a macro and a note hub.
pub struct Small {
    pub song: Song,
    pub master: MachineId,
    pub synth: MachineId,
    pub echo: MachineId,
    pub knobs: MachineId,
    pub hub: MachineId,
    pub synth_echo: CableId,
    pub echo_master: CableId,
    pub hub_synth: CableId,
    pub knob_echo: CableId,
}

pub fn small() -> Small {
    let mut song = Song::new();
    let master = song.master().id;
    song.move_machine(master, (40, 30)).unwrap();
    let two = || vec![param(0, "", "Level", 0.5), param(1, "", "Tone", 0.5)];
    let synth = machine(&mut song, "Synth", plugin("Test Synth"), ports(false, true, true, false), two(), (40, 10));
    let echo = machine(&mut song, "Echo", plugin("Test Echo"), ports(true, true, false, false), two(), (40, 20));
    let knobs = machine(&mut song, "Macro", MachineKind::Macro, Ports::default(), vec![param(0, "", "Knob 1", 0.75), param(1, "", "Knob 2", 0.0)], (70, 10));
    let hub = machine(&mut song, "Hub", MachineKind::NoteHub, ports(false, false, true, true), Vec::new(), (10, 10));
    let synth_echo = cable(&mut song, synth, echo, audio(1.0));
    let echo_master = cable(&mut song, echo, master, audio(0.5));
    let hub_synth = cable(&mut song, hub, synth, notes(0, 127, 0));
    let knob_echo = cable(&mut song, knobs, echo, control(0, 1, &[(0.0, 0.0), (0.75, 0.33), (1.0, 1.0)]));
    song.instruments.push(Instrument { number: 1, name: "Synth".into(), machine: synth, transpose: 0, offset_param: None, z_param: None });
    Small { song, master, synth, echo, knobs, hub, synth_echo, echo_master, hub_synth, knob_echo }
}

/// About what the specimen of the screen shows, and a little more.
pub fn busy() -> Song {
    let mut song = Song::new();
    let master = song.master().id;
    song.move_machine(master, (72, 46)).unwrap();
    let synth = |name: &str| -> Vec<Param> {
        let mut all = vec![];
        for (i, (module, what, value)) in [
            ("Oscillator", "Wave", 0.2),
            ("Oscillator", "Pitch", 0.5),
            ("Oscillator", "Detune", 0.12),
            ("Oscillator", "Unison", 0.6),
            ("Filter", "Cutoff", 0.63),
            ("Filter", "Resonance", 0.41),
            ("Filter", "Drive", 0.28),
            ("Filter", "Envelope", 0.55),
            ("Envelope", "Attack", 0.02),
            ("Envelope", "Decay", 0.35),
            ("Envelope", "Sustain", 0.7),
            ("Envelope", "Release", 0.22),
            ("Output", "Width", 0.9),
            ("Output", "Level", 0.8),
        ].iter().enumerate() {
            all.push(param(i as u32, module, what, *value));
        }
        all.truncate(if name.len() > 4 { 14 } else { 9 });
        all
    };
    let keys = machine(&mut song, "Keys", MachineKind::MidiIn(MidiSource::All), ports(false, false, false, true), vec![], (8, 0));
    let hub = machine(&mut song, "Split", MachineKind::NoteHub, ports(false, false, true, true), vec![], (40, 0));
    let knobs = (0..8).map(|i| {
        let name = ["Brightness", "Dirt", "Space", "Width", "Knob 5", "Knob 6", "Knob 7", "Knob 8"][i as usize];
        param(i, "", name, [0.75, 0.3, 0.45, 0.6, 0.0, 0.0, 0.0, 0.0][i as usize])
    });
    let macros = machine(&mut song, "Macro", MachineKind::Macro, Ports::default(), knobs.collect(), (104, 0));
    let names = [("Kick", "Drum synth", 0), ("Break", "Sampler", 24), ("Growl", "Wavetable", 48), ("Strings", "Bowed strings", 72), ("Stab", "Rave synth", 96)];
    let mut made = Vec::new();
    for (i, (name, what, col)) in names.iter().enumerate() {
        let id = machine(&mut song, name, plugin(what), ports(false, true, true, false), synth(name), (*col, 15));
        let number = i as u8 + 1;
        song.instruments.push(Instrument { number, name: (*name).into(), machine: id, transpose: 0, offset_param: None, z_param: None });
        made.push(id);
    }
    let effect = |song: &mut Song, name: &str, what: &str, place| {
        let params = vec![param(0, "", "Mix", 0.4), param(1, "", "Time", 0.5), param(2, "", "Feedback", 0.6), param(3, "", "Tone", 0.3)];
        machine(song, name, plugin(what), ports(true, true, false, false), params, place)
    };
    let crusher = effect(&mut song, "Crusher", "Old sampler", (24, 30));
    let echo = effect(&mut song, "Dub echo", "Tape echo", (84, 30));
    let glue = effect(&mut song, "Glue", "Compressor", (36, 46));
    let vocal = machine(&mut song, "Vocal", MachineKind::Tape, ports(false, true, false, false), vec![], (112, 30));
    cable(&mut song, keys, hub, notes(0, 127, 0));
    cable(&mut song, hub, made[1], notes(0, 59, 0));
    cable(&mut song, hub, made[2], notes(36, 71, -12));
    cable(&mut song, hub, made[3], notes(60, 127, 0));
    cable(&mut song, made[0], glue, audio(0.9));
    cable(&mut song, made[1], crusher, audio(1.0));
    cable(&mut song, crusher, glue, audio(0.7));
    cable(&mut song, made[2], glue, audio(0.5));
    cable(&mut song, made[3], echo, audio(0.6));
    cable(&mut song, made[4], echo, audio(0.8));
    cable(&mut song, echo, master, audio(0.5));
    cable(&mut song, glue, master, audio(0.95));
    cable(&mut song, vocal, master, audio(0.8));
    cable(&mut song, macros, made[2], control(0, 4, &[(0.0, 0.1), (1.0, 0.95)]));
    cable(&mut song, macros, made[4], control(0, 4, &[(0.0, 0.0), (0.75, 0.33), (1.0, 1.0)]));
    cable(&mut song, macros, echo, control(2, 2, &[(0.0, 0.2), (0.4, 0.25), (0.8, 0.8), (1.0, 0.85)]));
    cable(&mut song, macros, made[2], control(1, 6, &[(0.0, 0.0), (1.0, 0.7)]));
    song
}

thread_local! {
    /// Notes that pass a cable: the next question for them gets them.
    pub static PASSING: RefCell<Vec<(CableId, NoteSeen)>> = const { RefCell::new(Vec::new()) };
}

pub fn passes(cable: CableId, key: u8, velocity: f32) {
    PASSING.with_borrow_mut(|all| all.push((cable, NoteSeen { key, velocity, beat: 0.0 })));
}

/// The stand-in engine, and notes on its cables.
pub struct WithNotes(Fake);

macro_rules! hand_on {
    ($(fn $name:ident(&mut self $(, $arg:ident: $what:ty)*) $(-> $out:ty)?;)* $(ask $ask:ident(&self $(, $a:ident: $w:ty)*) -> $o:ty;)*) => {
        $(fn $name(&mut self $(, $arg: $what)*) $(-> $out)? { self.0.$name($($arg),*) })*
        $(fn $ask(&self $(, $a: $w)*) -> $o { self.0.$ask($($a),*) })*
    };
}

impl Link for WithNotes {
    fn as_any(&mut self) -> &mut dyn std::any::Any {
        &mut self.0
    }

    fn notes_seen(&mut self, cable: CableId, out: &mut Vec<NoteSeen>) {
        PASSING.with_borrow_mut(|all| all.retain(|(at, note)| *at != cable || { out.push(*note); false }));
    }

    hand_on! {
        fn set_song(&mut self, song: &Arc<Song>);
        fn capture(&mut self, song: &mut Song);
        fn rescan(&mut self) -> Result<usize, String>;
        fn template(&mut self, format: &str, id: &str) -> Result<Template, String>;
        fn param_text(&mut self, target: ParamTarget, plain: f64) -> Option<String>;
        fn sounds(&mut self, machine: MachineId) -> Vec<(String, String)>;
        fn load_sound(&mut self, machine: MachineId, index: usize) -> Result<(), String>;
        fn open_editor(&mut self, machine: MachineId) -> Result<(), String>;
        fn close_editor(&mut self, machine: MachineId);
        fn play(&mut self, what: Play);
        fn stop(&mut self);
        fn seek(&mut self, beat: f64);
        fn note_on(&mut self, instrument: u8, key: u8, velocity: f32);
        fn note_off(&mut self, instrument: u8, key: u8);
        fn hush(&mut self);
        fn follow(&mut self, instrument: u8);
        fn set_param(&mut self, target: ParamTarget, plain: f64);
        fn level(&mut self, point: Point) -> (f32, f32);
        fn watch(&mut self, slot: usize, point: Option<Point>);
        fn scope(&mut self, slot: usize, out: &mut Vec<[f32; 2]>);
        fn happened(&mut self, out: &mut Vec<Happened>);
        fn sound(&mut self, sample: SampleId) -> Option<Arc<SampleData>>;
        fn peaks(&mut self, sample: SampleId) -> Option<Arc<Peaks>>;
        fn audition(&mut self, sound: Arc<SampleData>, frames: std::ops::Range<usize>, looped: bool);
        fn audition_stop(&mut self);
        fn render(&mut self, what: &Render, progress: &mut dyn FnMut(f32) -> bool) -> Result<Rendered, String>;
        fn record_start(&mut self, point: Point, file: &std::path::Path) -> Result<(), String>;
        fn record_stop(&mut self) -> Result<Recorded, String>;
        fn open_output(&mut self, device: &str, sample_rate: u32, period_frames: u32) -> Result<(), String>;
        fn connect_source(&mut self, id: u32, on: bool);
        ask plugins(&self) -> Vec<PluginChoice>;
        ask has_editor(&self, machine: MachineId) -> bool;
        ask status(&self) -> Status;
        ask param_now(&self, target: ParamTarget) -> Option<f64>;
        ask outputs(&self) -> Vec<(String, String)>;
        ask sources(&self) -> Vec<Source>;
    }
}

/// A harness whose engine can let notes pass.
pub fn with_notes(width: i32, height: i32, song: Song) -> Harness<MachinesView> {
    let mut h = Harness::sized(MachinesView::new(), width, height);
    h.ws = Workspace::new(Box::new(WithNotes(Fake::with_plugins())));
    h.with_song(song)
}
