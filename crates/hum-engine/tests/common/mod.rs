//! Engines with the plugins that were built along with the tests, and songs for them.
#![allow(dead_code)]

use hum_engine::{Engine, Plugins};
use hum_link::{Happened, Link, Point, Render, Rendered};
use hum_song::{Builder, MachineId, PatternId, Song};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const RATE: u32 = 48_000;

pub const FIXTURE: &str = "test.fixture";
pub const GAIN: u32 = 10;
pub const VOICE: u32 = 20;
/// The output of the fixture that is a tenth of the velocity while a note lasts.
pub const HELD: u16 = 1;

/// Something `cargo test` has built from the folder `examples`. Where that is from here depends on the cargo.
fn example(name: &str) -> PathBuf {
    let tests = std::env::current_exe().unwrap();
    let found = tests.ancestors().skip(1).map(|folder| folder.join("examples").join(name)).find(|path| path.is_file());
    found.unwrap_or_else(|| panic!("no example {name}: `cargo test --test …` does not build it, `cargo build --examples` does"))
}

/// Only those built along with the tests, never what is installed on this computer.
pub fn plugins() -> Plugins {
    let files = ["fixture", "growl", "pads", "roots", "dubwise", "repeater"];
    let files = files.map(|name| example(&format!("libplugin_{name}.so"))).to_vec();
    Plugins { folders: Vec::new(), files, ..Plugins::default() }
}

pub fn engine() -> Engine {
    Engine::new(plugins(), RATE)
}

/// Adds a plugin as the program does, cabled to the master from its first output.
#[track_caller]
pub fn add(engine: &mut Engine, b: &mut Builder, id: &str, name: &str) -> MachineId {
    let template = engine.template("clap", id).unwrap();
    b.plugin(name, id, template.ports, template.params)
}

/// The fixture, whose second output goes to the master instead of the first.
#[track_caller]
pub fn add_gate(engine: &mut Engine, b: &mut Builder, name: &str) -> MachineId {
    let gate = add(engine, b, FIXTURE, name);
    let cable = b.song.cables_out_of(gate).next().unwrap().id;
    b.song.disconnect(cable).unwrap();
    let master = b.song.master_id();
    b.song.connect_audio((gate, HELD), (master, 0)).unwrap();
    gate
}

pub fn everything(song: &Arc<Song>) -> Render {
    Render {
        song: song.clone(),
        pattern: None,
        from: 0.0,
        to: song.length(),
        tail: 0.0,
        point: Point::Master,
        sample_rate: RATE,
        file: None,
        bits: 32,
        keep: true,
    }
}

pub fn of_pattern(song: &Arc<Song>, pattern: PatternId) -> Render {
    let to = song.pattern_beats(song.pattern(pattern).unwrap());
    Render { pattern: Some(pattern), to, ..everything(song) }
}

#[track_caller]
pub fn render(engine: &mut Engine, what: &Render) -> Rendered {
    engine.render(what, &mut |_| true).unwrap()
}

/// Both sides of what is heard.
#[track_caller]
pub fn hear(engine: &mut Engine, what: &Render) -> [Vec<f32>; 2] {
    let sound = render(engine, what).sound.unwrap();
    [sound.channels()[0].clone(), sound.channels()[1].clone()]
}

pub fn news(engine: &mut Engine) -> Vec<Happened> {
    let mut news = Vec::new();
    engine.happened(&mut news);
    news
}

/// The frames at which a sound that is a gate opens: where it is not zero after having been.
pub fn onsets(sound: &[f32]) -> Vec<usize> {
    (0..sound.len()).filter(|at| sound[*at] != 0.0 && (*at == 0 || sound[*at - 1] == 0.0)).collect()
}

pub fn peak(sound: &[f32]) -> f32 {
    sound.iter().fold(0.0, |peak, sample| peak.max(sample.abs()))
}

/// The first frame at which two sounds differ.
#[track_caller]
pub fn assert_same(a: &[Vec<f32>; 2], b: &[Vec<f32>; 2]) {
    for (a, b) in a.iter().zip(b) {
        assert_eq!(a.len(), b.len());
        if let Some(at) = (0..a.len()).find(|at| a[*at] != b[*at]) {
            panic!("frame {at} of {}: {} and {}", a.len(), a[at], b[at]);
        }
    }
}

/// A folder that is gone after the test.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new() -> Self {
        static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let folder = std::env::temp_dir().join(format!("hum-engine-tests-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    pub fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn write_wav(path: &Path, channels: &[Vec<f32>], rate: f64) {
    use sample_kit::{marks::Marks, wav};
    wav::write(path, channels, rate, wav::WavFormat::Float32, &Marks::default(), &|_| true).unwrap();
}
