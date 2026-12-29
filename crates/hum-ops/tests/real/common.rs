//! A workspace on the real engine.

use hum_engine::{Engine, Plugins};
use hum_link::Happened;
use hum_ops::pool::{self, Places};
use hum_ops::{Toolbox, Workspace};
use hum_song::{MachineId, PatternId, TrackSpec};
use sample_ops::Sound;
use serde_json::Value;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

pub const RATE: u32 = 48_000;

/// An empty folder that goes when the test is over.
pub struct Folder(PathBuf);

impl Folder {
    pub fn new() -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let name = format!("hum-ops-real-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir(&path).unwrap();
        Self(path)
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

/// The plugins that `cargo test` built from the folder `examples`, never those installed on this computer.
fn plugins() -> Plugins {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        // Plugins look for the user's presets. They are to find none, and to leave nothing there.
        for name in ["XDG_DATA_HOME", "XDG_CONFIG_HOME", "XDG_CACHE_HOME"] {
            std::env::set_var(name, Path::new(env!("CARGO_TARGET_TMPDIR")).join("home"));
        }
    });
    let tests = std::env::current_exe().unwrap();
    let folder = tests.ancestors().skip(1).map(|folder| folder.join("examples")).find(|folder| folder.join("libreal_layers.so").is_file());
    let folder = folder.expect("no plugins: `cargo test --test …` does not build them, `cargo build --examples` does");
    let files = [
        "layers", "pads", "dubwise", "raver", "duck", "drummer", "percussion", "piano", "finish", "stomp", "strip", "sway",
        "glass", "sweep", "space",
    ];
    let files = files.map(|name| folder.join(format!("libreal_{name}.so")));
    Plugins { folders: Vec::new(), files: files.into(), ..Plugins::default() }
}

pub fn workspace(folder: &Folder) -> Workspace {
    let mut ws = Workspace::new(Box::new(Engine::new(plugins(), RATE)));
    ws.link().rescan().unwrap();
    ws.places = Places::new(folder.join("cache"));
    ws.places.songs = Some(folder.to_path_buf());
    ws
}

#[track_caller]
pub fn call(ws: &mut Workspace, tool: &str, arguments: Value) -> String {
    let answer = Toolbox::new().call(ws, tool, &arguments);
    assert!(!answer.is_error, "{tool} refused: {}", answer.reply.text);
    println!("--- {tool} {arguments}\n{}\n", answer.reply.text);
    let mut news = Vec::new();
    ws.link().happened(&mut news);
    let bad = |news: &&Happened| matches!(news, Happened::MachineFailed { .. } | Happened::SampleFailed { .. } | Happened::Message(_));
    let bad: Vec<_> = news.iter().filter(bad).collect();
    assert!(bad.is_empty(), "{tool}: the engine says {bad:?}");
    answer.reply.text
}

/// A machine as the program adds it: with a cable to the master, and an instrument number if it takes notes.
#[track_caller]
pub fn machine(ws: &mut Workspace, id: &str, name: &str) -> (MachineId, u8) {
    let template = ws.link().template("clap", id).unwrap();
    ws.edit("Add machine", |song| {
        let plays = template.ports.audio_in.is_empty();
        let machine = song.add_plugin(name, template.plugin, template.ports, template.params, (0, 0))?;
        song.connect_audio(machine, song.master_id())?;
        let number = if plays { song.add_instrument(machine, None, "")? } else { 0 };
        Ok((machine, number))
    })
    .unwrap()
}

#[track_caller]
pub fn pattern(ws: &mut Workspace, name: &str, rows: u32, tracks: &[TrackSpec], text: &str) -> PatternId {
    ws.edit("Pattern", |song| {
        let id = song.add_pattern(name, rows, tracks)?;
        song.edit_pattern(id, |pattern| Ok(pattern.set_text(text)?))?;
        Ok(id)
    })
    .unwrap()
}

pub fn sound(ws: &mut Workspace, name: &str) -> Sound {
    let id = ws.song().samples.iter().find(|sample| sample.name == name).unwrap_or_else(|| panic!("no sample {name}")).id;
    pool::open(ws, id).unwrap().1
}

pub fn power(wave: &[f32]) -> f64 {
    wave.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / wave.len().max(1) as f64
}

/// How much two waves are the same: 1 if one is the other, louder or quieter.
pub fn alike(a: &[f32], b: &[f32]) -> f64 {
    let sum = |x: &[f32], y: &[f32]| x.iter().zip(y).map(|(x, y)| f64::from(*x) * f64::from(*y)).sum::<f64>();
    sum(a, b) / (sum(a, a) * sum(b, b)).sqrt().max(1e-12)
}

/// Where `b` fits `a` best, in frames later, and how well.
pub fn fit(a: &[f32], b: &[f32], most: usize) -> (i64, f64) {
    let most = most as i64;
    let at = |lag: i64| {
        let (x, y) = if lag >= 0 { (a, &b[lag as usize..]) } else { (&a[(-lag) as usize..], b) };
        (lag, alike(x, y))
    };
    (-most..=most).map(at).max_by(|x, y| x.1.total_cmp(&y.1)).unwrap()
}
