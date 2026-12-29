//! What the tests of sounds need: a folder of their own, generated sounds, and an engine that hands out sound where
//! the stand-in of hum-link has none.

use super::{sounds::write_file, Places};
use crate::deed::sampler;
use crate::Workspace;
use hum_link::{Fake, Happened, Link, NoteSeen, Play, PluginChoice, Point, Recorded, Render, Rendered, Result, Source, Status, Template};
use hum_song::{CableId, MachineId, Param, ParamTarget, PluginRef, Ports, SampleId, Song};
use sample_kit::sample::{Peaks, SampleData};
use sample_kit::wav::WavFormat;
use sample_ops::Sound;
use std::f64::consts::TAU;
use std::ops::{Deref, Range};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

/// An empty folder that goes when the test is over.
pub struct Folder(PathBuf);

impl Folder {
    pub fn new() -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let name = format!("hum-ops-test-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }

    /// Writes a sound as a WAV file with its marks.
    pub fn wav(&self, name: &str, sound: &Sound) -> PathBuf {
        let path = self.0.join(name);
        write_file(&path, sound, WavFormat::Float32).unwrap();
        path
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Deref for Folder {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

pub const RATE: f64 = 48_000.0;

/// The same tone on both sides, its peak at `db`.
pub fn sine(hz: f64, db: f64, seconds: f64) -> Sound {
    let peak = 10f64.powf(db / 20.0);
    let wave: Vec<f32> = (0..(seconds * RATE) as usize).map(|i| (peak * (TAU * hz * i as f64 / RATE).sin()) as f32).collect();
    Sound::new(vec![wave.clone(), wave], RATE)
}

/// Hits on a sixteenth grid: `x` a low one, `o` a bright one, `-` a short quiet one, `.` none.
pub fn drums(pattern: &str, bpm: f64) -> Sound {
    let step = 15.0 / bpm * RATE;
    let mut wave = vec![0.0f32; (step * pattern.len() as f64).round() as usize];
    let mut seed = 1u32;
    for (hit, at) in pattern.chars().zip(0..) {
        let start = (f64::from(at) * step).round() as usize;
        for (i, out) in wave[start..].iter_mut().enumerate().take(step as usize) {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let (t, noise) = (i as f64 / RATE, f64::from(seed as i32) / 2_147_483_648.0);
            *out = match hit {
                // It starts away from the middle, as a beater does.
                'x' => (0.9 * (TAU * 60.0 * t + 1.0).sin() * (-t * 30.0).exp()) as f32,
                'o' => ((0.4 * noise + 0.3 * (TAU * 190.0 * t).sin()) * (-t * 40.0).exp()) as f32,
                '-' => (0.15 * noise * (-t * 200.0).exp()) as f32,
                _ => 0.0,
            };
        }
    }
    Sound::new(vec![wave.clone(), wave], RATE)
}

type Player = Box<dyn FnMut(&Render) -> Sound>;

/// The stand-in of hum-link, but with an ear: `render` gives what `player` makes of the song, in memory and as a
/// file, and a recording holds `recorded`.
#[derive(Default)]
pub struct Stage {
    pub fake: Fake,
    pub player: Option<Player>,
    pub rendered: Vec<Render>,
    pub recorded: Option<(Sound, Option<f64>)>,
    pub leads_nowhere: Vec<(MachineId, u16, f32)>,
    recording: Option<PathBuf>,
}

/// The sampler plugin as an engine would describe it.
fn add_layers(fake: &mut Fake) {
    let plugin = PluginRef { format: "clap".into(), id: sampler::PLUGIN.into(), name: "Layers".into(), path: "/test/layers.clap".into() };
    let (format, id, name, path) = (plugin.format.clone(), plugin.id.clone(), plugin.name.clone(), plugin.path.clone());
    fake.choices.push(PluginChoice { format, id, name, vendor: "Test".into(), path, instrument: true, features: vec!["sampler".into()] });
    let params = layers_engine::PARAMS.iter().map(|param| Param {
        id: param.id,
        name: param.spec.name.to_owned(),
        module: param.module.to_owned(),
        min: param.spec.min.into(),
        max: param.spec.max.into(),
        default: param.spec.default.into(),
        value: param.spec.default.into(),
        stepped: param.spec.is_stepped(),
        hidden: false,
        automatable: true,
    });
    let outputs = (1..=8).map(|number| format!("Out {number}")).collect();
    let ports = Ports { audio_out: outputs, note_in: vec!["Notes".into()], ..Ports::default() };
    fake.templates.insert(sampler::PLUGIN.into(), Template { plugin, ports, params: params.collect() });
}

/// A workspace on such an engine, with a cache and a folder of samples below `folder`.
pub fn workspace(folder: &Folder) -> Workspace {
    let mut stage = Stage { fake: Fake::with_plugins(), ..Stage::default() };
    add_layers(&mut stage.fake);
    let mut ws = Workspace::new(Box::new(stage));
    let samples = folder.join("sounds");
    std::fs::create_dir_all(&samples).unwrap();
    let (songs, rescue) = (Some(folder.to_path_buf()), Some(folder.join("rescued")));
    ws.places = Places { samples: vec![samples], songs, rescue, ..Places::new(folder.join("cache")) };
    ws
}

pub fn stage(ws: &mut Workspace) -> &mut Stage {
    ws.link().as_any().downcast_mut().unwrap()
}

/// How long a render without tempo changes is, in frames.
pub fn frames_of(render: &Render) -> usize {
    let seconds = (render.to - render.from) * 60.0 / render.song.tempo() + render.tail;
    (seconds * f64::from(render.sample_rate)).round() as usize
}

impl Link for Stage {
    fn as_any(&mut self) -> &mut dyn std::any::Any {
        self
    }
    fn render(&mut self, what: &Render, progress: &mut dyn FnMut(f32) -> bool) -> Result<Rendered> {
        self.rendered.push(what.clone());
        if !progress(0.5) {
            return Err("stopped".into());
        }
        let player = self.player.as_mut().ok_or("the test gave nothing to play")?;
        let sound = player(what);
        if let Some(file) = &what.file {
            write_file(file, &sound, WavFormat::Float32).unwrap();
        }
        let peak = sound.channels.iter().flatten().fold(0.0f32, |peak, v| peak.max(v.abs()));
        let (frames, sample_rate) = (sound.frames() as u64, what.sample_rate);
        let began = if what.run_up == hum_link::RunUp::None { what.from } else { (what.from - 16.0).max(0.0) };
        let sound = what.keep.then(|| Arc::new(sound.into_sample().0));
        Ok(Rendered { began, leads_nowhere: self.leads_nowhere.clone(), sound, file: what.file.clone(), frames, sample_rate, peak, loudness: -20.0 })
    }
    fn record_start(&mut self, point: Point, file: &Path) -> Result<()> {
        self.recording = Some(file.to_owned());
        self.fake.record_start(point, file)
    }
    fn record_stop(&mut self) -> Result<Recorded> {
        self.fake.status.recording = None;
        let file = self.recording.take().ok_or("nothing is being recorded")?;
        let (sound, started_at) = self.recorded.take().ok_or("the test gave nothing to record")?;
        write_file(&file, &sound, WavFormat::Float32).unwrap();
        Ok(Recorded { file, frames: sound.frames() as u64, sample_rate: sound.sample_rate as u32, started_at })
    }

    fn set_song(&mut self, song: &Arc<Song>) {
        self.fake.set_song(song)
    }
    fn capture(&mut self, song: &mut Song) {
        self.fake.capture(song)
    }
    fn not_captured(&self) -> Vec<MachineId> {
        self.fake.not_captured()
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
    fn param_text(&mut self, target: ParamTarget, plain: f64) -> Option<String> {
        self.fake.param_text(target, plain)
    }
    fn sounds(&mut self, machine: MachineId) -> Vec<(String, String)> {
        self.fake.sounds(machine)
    }
    fn load_sound(&mut self, machine: MachineId, index: usize) -> Result<()> {
        self.fake.load_sound(machine, index)
    }
    fn has_editor(&self, machine: MachineId) -> bool {
        self.fake.has_editor(machine)
    }
    fn open_editor(&mut self, machine: MachineId) -> Result<()> {
        self.fake.open_editor(machine)
    }
    fn close_editor(&mut self, machine: MachineId) {
        self.fake.close_editor(machine)
    }
    fn status(&self) -> Status {
        self.fake.status()
    }
    fn play(&mut self, what: Play) {
        self.fake.play(what)
    }
    fn stop(&mut self) {
        self.fake.stop()
    }
    fn seek(&mut self, beat: f64) {
        self.fake.seek(beat)
    }
    fn note_on(&mut self, instrument: u8, key: u8, velocity: f32) {
        self.fake.note_on(instrument, key, velocity)
    }
    fn note_off(&mut self, instrument: u8, key: u8) {
        self.fake.note_off(instrument, key)
    }
    fn hush(&mut self) {
        self.fake.hush()
    }
    fn follow(&mut self, instrument: u8) {
        self.fake.follow(instrument)
    }
    fn set_param(&mut self, target: ParamTarget, plain: f64) {
        self.fake.set_param(target, plain)
    }
    fn param_now(&self, target: ParamTarget) -> Option<f64> {
        self.fake.param_now(target)
    }
    fn level(&mut self, point: Point) -> (f32, f32) {
        self.fake.level(point)
    }
    fn watch(&mut self, slot: usize, point: Option<Point>) {
        self.fake.watch(slot, point)
    }
    fn scope(&mut self, slot: usize, out: &mut Vec<[f32; 2]>) {
        self.fake.scope(slot, out)
    }
    fn notes_seen(&mut self, cable: CableId, out: &mut Vec<NoteSeen>) {
        self.fake.notes_seen(cable, out)
    }
    fn happened(&mut self, out: &mut Vec<Happened>) {
        self.fake.happened(out)
    }
    fn sound(&mut self, sample: SampleId) -> Option<Arc<SampleData>> {
        self.fake.sound(sample)
    }
    fn peaks(&mut self, sample: SampleId) -> Option<Arc<Peaks>> {
        self.fake.peaks(sample)
    }
    fn audition(&mut self, sound: Arc<SampleData>, frames: Range<usize>, looped: bool) {
        self.fake.audition(sound, frames, looped)
    }
    fn audition_stop(&mut self) {
        self.fake.audition_stop()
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
        self.fake.connect_source(id, on)
    }
}
