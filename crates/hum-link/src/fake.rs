//! An engine that does nothing but remember what it was asked, for tests of everything that talks to one.

use crate::{Happened, Link, NoteSeen, Output, Play, PluginChoice, Point, Recorded, Render, Rendered, Result, Source, Status, Template};
use hum_song::{Blob, CableId, MachineId, Param, ParamTarget, PluginRef, Ports, SampleId, Song};
use sample_kit::sample::{Peaks, SampleData};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

#[derive(Default)]
pub struct Fake {
    /// Set what tests need; `play`, `stop` and `seek` change it as an engine would.
    pub status: Status,
    /// Every call, in order, as text: "play song 0", "note_on 1 60", "set_song".
    pub calls: Vec<String>,
    pub song: Option<Arc<Song>>,
    pub choices: Vec<PluginChoice>,
    /// What `template` gives for a plugin id.
    pub templates: HashMap<String, Template>,
    pub levels: HashMap<Point, (f32, f32)>,
    /// What `scope` appends, for any slot.
    pub wave: Vec<[f32; 2]>,
    /// What `scope_lost` says, for any slot.
    pub lost: u64,
    pub sounds: HashMap<SampleId, Arc<SampleData>>,
    /// Handed out by `happened`, then emptied.
    pub news: Vec<Happened>,
    pub live: HashMap<ParamTarget, f64>,
    pub watched: [Option<Point>; 4],
    pub open_editors: Vec<MachineId>,
    /// The sound cards there are; "null" alone if this is empty. Those in `refused` do not open, for the reason given.
    pub cards: Vec<(String, String)>,
    pub refused: HashMap<String, String>,
    /// Rates that no card does.
    pub refused_rates: Vec<u32>,
    /// The states that `capture` finds in the plugins of these machines.
    pub states: HashMap<MachineId, Blob>,
    /// What `not_captured` says.
    pub not_captured: Vec<MachineId>,
    pub output: Output,
}

impl Fake {
    pub fn new() -> Self {
        Self::default()
    }

    /// An instrument and an effect to choose from, each with two parameters.
    pub fn with_plugins() -> Self {
        let mut fake = Self::new();
        for (id, name, instrument) in [("test.synth", "Test Synth", true), ("test.echo", "Test Echo", false)] {
            let plugin = PluginRef { format: "clap".into(), id: id.into(), name: name.into(), path: format!("/test/{name}.clap") };
            fake.choices.push(PluginChoice {
                format: "clap".into(),
                id: id.into(),
                name: name.into(),
                vendor: "Test".into(),
                path: plugin.path.clone(),
                instrument,
                features: Vec::new(),
            });
            let param = |id, name: &str| Param {
                id,
                name: name.into(),
                module: String::new(),
                min: 0.0,
                max: 1.0,
                default: 0.5,
                value: 0.5,
                stepped: false,
                hidden: false,
                automatable: true,
            };
            let ports = Ports {
                audio_in: if instrument { Vec::new() } else { vec!["In".into()] },
                audio_out: vec!["Out".into()],
                note_in: if instrument { vec!["Notes".into()] } else { Vec::new() },
                note_out: Vec::new(),
            };
            fake.templates.insert(id.into(), Template { plugin, ports, params: vec![param(0, "Level"), param(1, "Tone")] });
        }
        fake
    }

    pub fn called(&self, call: &str) -> bool {
        self.calls.iter().any(|c| c == call)
    }

    fn note(&mut self, call: String) {
        self.calls.push(call);
    }
}

impl Link for Fake {
    fn as_any(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn set_song(&mut self, song: &Arc<Song>) {
        self.song = Some(song.clone());
        self.note("set_song".into());
    }

    fn capture(&mut self, song: &mut Song) {
        for (machine, state) in &self.states {
            if let Some(machine) = song.machine_mut(*machine) {
                machine.state = Some(state.clone());
            }
        }
        self.note("capture".into());
    }

    fn not_captured(&self) -> Vec<MachineId> {
        self.not_captured.clone()
    }

    fn plugins(&self) -> Vec<PluginChoice> {
        self.choices.clone()
    }

    fn rescan(&mut self) -> Result<usize> {
        self.note("rescan".into());
        Ok(self.choices.len())
    }

    fn template(&mut self, _format: &str, id: &str) -> Result<Template> {
        self.templates.get(id).cloned().ok_or_else(|| format!("no plugin \"{id}\""))
    }

    fn param_text(&mut self, _target: ParamTarget, plain: f64) -> Option<String> {
        Some(format!("{plain:.2}"))
    }

    fn sounds(&mut self, _machine: MachineId) -> Vec<(String, String)> {
        vec![("Test".into(), "First".into()), ("Test".into(), "Second".into())]
    }

    fn load_sound(&mut self, machine: MachineId, index: usize) -> Result<()> {
        self.note(format!("load_sound {} {index}", machine.0));
        if index < 2 {
            Ok(())
        } else {
            Err(format!("no sound {index}"))
        }
    }

    fn has_editor(&self, _machine: MachineId) -> bool {
        true
    }

    fn open_editor(&mut self, machine: MachineId) -> Result<()> {
        self.note(format!("open_editor {}", machine.0));
        self.open_editors.push(machine);
        Ok(())
    }

    fn close_editor(&mut self, machine: MachineId) {
        self.note(format!("close_editor {}", machine.0));
        self.open_editors.retain(|m| *m != machine);
    }

    fn status(&self) -> Status {
        self.status.clone()
    }

    fn play(&mut self, what: Play) {
        self.status.playing = true;
        match what {
            Play::Song { from } => {
                self.status.beat = from;
                self.status.pattern = None;
                self.note(format!("play song {from}"));
            }
            Play::Pattern { pattern, from_row, looped } => {
                self.status.pattern = Some((pattern, f64::from(from_row)));
                self.note(format!("play pattern {} {from_row} {looped}", pattern.0));
            }
        }
    }

    fn stop(&mut self) {
        self.status.playing = false;
        self.status.pattern = None;
        self.note("stop".into());
    }

    fn seek(&mut self, beat: f64) {
        self.status.beat = beat;
        self.note(format!("seek {beat}"));
    }

    fn note_on(&mut self, instrument: u8, key: u8, _velocity: f32) {
        self.note(format!("note_on {instrument} {key}"));
    }

    fn note_off(&mut self, instrument: u8, key: u8) {
        self.note(format!("note_off {instrument} {key}"));
    }

    fn hush(&mut self) {
        self.note("hush".into());
    }

    fn follow(&mut self, instrument: u8) {
        self.note(format!("follow {instrument}"));
    }

    fn set_param(&mut self, target: ParamTarget, plain: f64) {
        self.live.insert(target, plain);
        self.note(format!("set_param {} {} {plain}", target.machine.0, target.param));
    }

    fn param_now(&self, target: ParamTarget) -> Option<f64> {
        self.live.get(&target).copied()
    }

    fn level(&mut self, point: Point) -> (f32, f32) {
        self.levels.get(&point).copied().unwrap_or((0.0, 0.0))
    }

    fn watch(&mut self, slot: usize, point: Option<Point>) {
        if let Some(watched) = self.watched.get_mut(slot) {
            *watched = point;
        }
    }

    fn scope(&mut self, slot: usize, out: &mut Vec<[f32; 2]>) {
        if self.watched.get(slot).is_some_and(Option::is_some) {
            out.extend_from_slice(&self.wave);
        }
    }

    fn scope_lost(&self, _slot: usize) -> u64 {
        self.lost
    }

    fn notes_seen(&mut self, _cable: CableId, _out: &mut Vec<NoteSeen>) {}

    fn happened(&mut self, out: &mut Vec<Happened>) {
        out.append(&mut self.news);
    }

    fn sound(&mut self, sample: SampleId) -> Option<Arc<SampleData>> {
        self.sounds.get(&sample).cloned()
    }

    fn peaks(&mut self, sample: SampleId) -> Option<Arc<Peaks>> {
        self.sounds.get(&sample).map(|sound| Arc::new(Peaks::build(sound)))
    }

    fn audition(&mut self, _sound: Arc<SampleData>, frames: std::ops::Range<usize>, looped: bool) {
        self.note(format!("audition {}..{} {looped}", frames.start, frames.end));
    }

    fn audition_stop(&mut self) {
        self.note("audition_stop".into());
    }

    fn render(&mut self, what: &Render, _progress: &mut dyn FnMut(f32) -> bool) -> Result<Rendered> {
        self.note(format!("render {}..{}", what.from, what.to));
        Ok(Rendered { began: what.from, leads_nowhere: Vec::new(), sound: None, file: what.file.clone(), frames: 0, sample_rate: what.sample_rate, peak: 0.0, loudness: -120.0 })
    }

    fn record_start(&mut self, point: Point, _file: &Path) -> Result<()> {
        self.status.recording = Some((point, 0));
        self.note("record_start".into());
        Ok(())
    }

    fn record_stop(&mut self) -> Result<Recorded> {
        self.status.recording = None;
        self.note("record_stop".into());
        Err("the stand-in records nothing".into())
    }

    fn outputs(&self) -> Vec<(String, String)> {
        if self.cards.is_empty() { vec![("null".into(), "Nothing".into())] } else { self.cards.clone() }
    }

    fn output(&self) -> Output {
        self.output.clone()
    }

    fn open_output(&mut self, device: &str, sample_rate: u32, period_frames: u32) -> Result<()> {
        self.note(format!("open_output {device}"));
        let no_rate = self.refused_rates.contains(&sample_rate).then(|| format!("no {sample_rate} Hz"));
        let trouble = self.refused.get(device).cloned().or(no_rate);
        self.status.running = !device.is_empty() && trouble.is_none();
        self.status.sample_rate = sample_rate;
        let open = if self.status.running { device.to_owned() } else { String::new() };
        self.output = Output { device: open, sample_rate, period_frames, trouble: trouble.clone() };
        trouble.map_or(Ok(()), Err)
    }

    fn sources(&self) -> Vec<Source> {
        Vec::new()
    }

    fn connect_source(&mut self, id: u32, on: bool) {
        self.note(format!("connect_source {id} {on}"));
    }
}
