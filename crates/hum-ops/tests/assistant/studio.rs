//! An engine without sound whose plugins have parameters with words of their own, and sounds that change them: what the
//! tools meet in a real Hum, and [`Fake`] alone does not have.

use hum_link::{Fake, Happened, Link, NoteSeen, Play, PluginChoice, Point, Recorded, Render, Rendered, Result, Source, Status, Template};
use hum_song::{CableId, MachineId, MachineKind, Param, ParamTarget, PluginRef, Ports, SampleId, Song};
use sample_kit::sample::{Peaks, SampleData};
use std::path::Path;
use std::sync::Arc;

/// How a plugin writes the values of a parameter.
#[derive(Clone, Copy)]
enum Unit {
    Percent,
    Decibels,
    Hertz,
    Choice(&'static [&'static str]),
}

struct Kind {
    name: &'static str,
    plays: bool,
    sounds: &'static [(&'static str, &'static str)],
}

const FILTERS: [&str; 3] = ["Low Pass", "High Pass", "Band Pass"];
/// Name, lowest, highest, default. Every plugin has these.
const PARAMS: [(&str, f64, f64, f64, Unit); 6] = [
    ("Volume", -60.0, 12.0, 0.0, Unit::Decibels),
    ("Cutoff", 20.0, 20_000.0, 8000.0, Unit::Hertz),
    ("Filter Drive", 0.0, 1.0, 0.15, Unit::Percent),
    ("Filter", 0.0, 2.0, 0.0, Unit::Choice(&FILTERS)),
    ("Mix", 0.0, 1.0, 0.5, Unit::Percent),
    ("Osc 1 Level", -60.0, 6.0, 0.0, Unit::Decibels),
];

const KINDS: [Kind; 8] = [
    Kind { name: "Pads", plays: true, sounds: &[("Kits", "Break Room"), ("Kits", "One Drop"), ("Kits", "Dry Seventies"), ("Kits", "Synthetic")] },
    Kind { name: "Raver", plays: true, sounds: &[("Basses", "Dark Reese"), ("Basses", "Rolling Sub"), ("Stabs", "Minor Stab"), ("Kicks", "Break Kick")] },
    Kind { name: "Growl", plays: true, sounds: &[("Sub", "Clean Sub"), ("Reese", "Dark Water")] },
    Kind { name: "Roots", plays: true, sounds: &[("Roots", "Old Flats"), ("Dub", "Heavyweight")] },
    Kind { name: "Offbeat", plays: true, sounds: &[("Reggae", "Rub-a-Dub"), ("Ska", "Pork Pie")] },
    Kind { name: "Bubble", plays: true, sounds: &[("Dub", "Dub Stab")] },
    Kind { name: "Dubwise", plays: false, sounds: &[("Echo", "Echo Chamber"), ("Rooms & Plates", "Drum Room")] },
    Kind { name: "Grit", plays: false, sounds: &[("Breaks", "Break through the rack")] },
];

pub struct Studio {
    pub fake: Fake,
    /// Sounds that were loaded since the song was last brought up to date.
    loaded: Vec<(MachineId, usize)>,
}

fn id(name: &str) -> String {
    format!("test.{}", name.to_lowercase())
}

impl Studio {
    pub fn new() -> Self {
        let mut fake = Fake::new();
        for kind in &KINDS {
            let plugin = PluginRef { format: "clap".into(), id: id(kind.name), name: kind.name.into(), path: format!("/test/{}.clap", kind.name) };
            fake.choices.push(PluginChoice {
                format: "clap".into(),
                id: plugin.id.clone(),
                name: plugin.name.clone(),
                vendor: "Test".into(),
                path: plugin.path.clone(),
                instrument: kind.plays,
                features: Vec::new(),
            });
            let param = |(index, &(name, min, max, default, unit)): (usize, &(&str, f64, f64, f64, Unit))| Param {
                id: 100 + index as u32,
                name: name.into(),
                module: String::new(),
                min,
                max,
                default,
                value: default,
                stepped: matches!(unit, Unit::Choice(_)),
                hidden: false,
                automatable: true,
            };
            let some = |is: bool, name: &str| if is { vec![name.to_owned()] } else { Vec::new() };
            let ports = Ports { audio_in: some(!kind.plays, "In"), audio_out: some(true, "Out"), note_in: some(kind.plays, "Notes"), note_out: Vec::new() };
            fake.templates.insert(id(kind.name), Template { plugin, ports, params: PARAMS.iter().enumerate().map(param).collect() });
        }
        Self { fake, loaded: Vec::new() }
    }

    fn kind_of(&self, machine: MachineId) -> Option<&'static Kind> {
        let MachineKind::Plugin(plugin) = &self.fake.song.as_ref()?.machine(machine)?.kind else { return None };
        KINDS.iter().find(|kind| kind.name == plugin.name)
    }
}

impl Link for Studio {
    fn as_any(&mut self) -> &mut dyn std::any::Any {
        self
    }
    fn capture(&mut self, song: &mut Song) {
        for (machine, index) in self.loaded.drain(..) {
            let Some(machine) = song.machine_mut(machine) else { continue };
            machine.params.iter_mut().for_each(|param| param.value = param.default);
            machine.params[1].value = 200.0 * (index + 1) as f64;
        }
    }
    fn param_text(&mut self, target: ParamTarget, plain: f64) -> Option<String> {
        self.kind_of(target.machine)?;
        Some(match PARAMS.get(target.param.checked_sub(100)? as usize)?.4 {
            Unit::Percent => format!("{:.0} %", plain * 100.0),
            Unit::Decibels if plain <= -60.0 => "-inf dB".into(),
            Unit::Decibels => format!("{plain:.1} dB"),
            Unit::Hertz if plain >= 1000.0 => format!("{:.2} kHz", plain / 1000.0),
            Unit::Hertz => format!("{plain:.0} Hz"),
            Unit::Choice(names) => names.get(plain.round() as usize)?.to_string(),
        })
    }
    fn sounds(&mut self, machine: MachineId) -> Vec<(String, String)> {
        let sounds = self.kind_of(machine).map_or(&[][..], |kind| kind.sounds);
        sounds.iter().map(|(group, name)| (group.to_string(), name.to_string())).collect()
    }
    fn load_sound(&mut self, machine: MachineId, index: usize) -> Result<()> {
        let there = self.kind_of(machine).and_then(|kind| kind.sounds.get(index));
        there.ok_or_else(|| format!("no sound {index}"))?;
        self.loaded.push((machine, index));
        Ok(())
    }

    // The rest is the fake's.

    fn set_song(&mut self, song: &Arc<Song>) {
        self.fake.set_song(song);
    }
    fn plugins(&self) -> Vec<PluginChoice> {
        self.fake.plugins()
    }
    fn rescan(&mut self) -> Result<usize> {
        self.fake.rescan()
    }
    fn template(&mut self, format: &str, id: &str) -> Result<Template> {
        self.fake.template(format, id)
    }
    fn has_editor(&self, machine: MachineId) -> bool {
        self.fake.has_editor(machine)
    }
    fn open_editor(&mut self, machine: MachineId) -> Result<()> {
        self.fake.open_editor(machine)
    }
    fn close_editor(&mut self, machine: MachineId) {
        self.fake.close_editor(machine);
    }
    fn status(&self) -> Status {
        self.fake.status()
    }
    fn play(&mut self, what: Play) {
        self.fake.play(what);
    }
    fn stop(&mut self) {
        self.fake.stop();
    }
    fn seek(&mut self, beat: f64) {
        self.fake.seek(beat);
    }
    fn note_on(&mut self, instrument: u8, key: u8, velocity: f32) {
        self.fake.note_on(instrument, key, velocity);
    }
    fn note_off(&mut self, instrument: u8, key: u8) {
        self.fake.note_off(instrument, key);
    }
    fn hush(&mut self) {
        self.fake.hush();
    }
    fn follow(&mut self, instrument: u8) {
        self.fake.follow(instrument);
    }
    fn set_param(&mut self, target: ParamTarget, plain: f64) {
        self.fake.set_param(target, plain);
    }
    fn param_now(&self, target: ParamTarget) -> Option<f64> {
        self.fake.param_now(target)
    }
    fn level(&mut self, point: Point) -> (f32, f32) {
        self.fake.level(point)
    }
    fn watch(&mut self, slot: usize, point: Option<Point>) {
        self.fake.watch(slot, point);
    }
    fn scope(&mut self, slot: usize, out: &mut Vec<[f32; 2]>) {
        self.fake.scope(slot, out);
    }
    fn notes_seen(&mut self, cable: CableId, out: &mut Vec<NoteSeen>) {
        self.fake.notes_seen(cable, out);
    }
    fn happened(&mut self, out: &mut Vec<Happened>) {
        self.fake.happened(out);
    }
    fn sound(&mut self, sample: SampleId) -> Option<Arc<SampleData>> {
        self.fake.sound(sample)
    }
    fn peaks(&mut self, sample: SampleId) -> Option<Arc<Peaks>> {
        self.fake.peaks(sample)
    }
    fn audition(&mut self, sound: Arc<SampleData>, frames: std::ops::Range<usize>, looped: bool) {
        self.fake.audition(sound, frames, looped);
    }
    fn audition_stop(&mut self) {
        self.fake.audition_stop();
    }
    fn render(&mut self, what: &Render, progress: &mut dyn FnMut(f32) -> bool) -> Result<Rendered> {
        self.fake.render(what, progress)
    }
    fn record_start(&mut self, point: Point, file: &Path) -> Result<()> {
        self.fake.record_start(point, file)
    }
    fn record_stop(&mut self) -> Result<Recorded> {
        self.fake.record_stop()
    }
    fn outputs(&self) -> Vec<(String, String)> {
        self.fake.outputs()
    }
    fn open_output(&mut self, device: &str, sample_rate: u32, period_frames: u32) -> Result<()> {
        self.fake.open_output(device, sample_rate, period_frames)
    }
    fn sources(&self) -> Vec<Source> {
        self.fake.sources()
    }
    fn connect_source(&mut self, id: u32, on: bool) {
        self.fake.connect_source(id, on);
    }
}
