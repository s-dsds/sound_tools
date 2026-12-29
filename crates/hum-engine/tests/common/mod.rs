//! Engines with the plugins that were built along with the tests, and songs for them.
#![allow(dead_code)]

use hum_engine::{Engine, Plugins};
use hum_link::{Happened, Link, Point, Render, Rendered};
use hum_song::{Builder, MachineId, PatternId, Song};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const RATE: u32 = 48_000;

pub const FIXTURE: &str = "test.fixture";
const FILE: &str = "libplugin_fixture.so";
pub const GAIN: u32 = 10;
pub const VOICE: u32 = 20;
/// Only to be read.
pub const METER: u32 = 50;
/// Its value makes the fixture do something, see `fixture_commands.rs` of plugin-host.
pub const COMMAND: u32 = 99;
/// Frames from what the fixture gets to what it makes of it.
pub const LATE: usize = 32;
/// The output of the fixture that is a tenth of the velocity while a note lasts.
pub const HELD: u16 = 1;

/// The plugins that `cargo test` has built from the folder `examples`, never what is installed on this computer. Where
/// they are from here depends on the cargo.
pub fn plugins() -> Plugins {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        // Plugins look for the user's presets. They are to find none, and to leave nothing there.
        for name in ["XDG_DATA_HOME", "XDG_CONFIG_HOME", "XDG_CACHE_HOME"] {
            std::env::set_var(name, Path::new(env!("CARGO_TARGET_TMPDIR")).join("home"));
        }
    });
    let tests = std::env::current_exe().unwrap();
    let folder = tests.ancestors().skip(1).map(|folder| folder.join("examples")).find(|folder| folder.join(FILE).is_file());
    let folder = folder.expect("no plugins: `cargo test --test …` does not build them, `cargo build --examples` does");
    let files = ["fixture", "growl", "pads", "roots", "dubwise", "repeater"].map(|name| folder.join(format!("libplugin_{name}.so")));
    let files = files.into_iter().filter(|file| file.is_file()).collect();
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

/// Six instruments of this repository side by side, two of them through an effect each: something to share out
/// between threads. A pattern of eight beats in which each plays another key, this many times.
#[track_caller]
pub fn side_by_side(engine: &mut Engine, times: u32) -> Arc<Song> {
    let mut b = Builder::new("Wide", 140.0);
    let ids = ["com.dsds.growl", "com.dsds.roots", "com.dsds.pads", "com.dsds.growl", "com.dsds.roots", "com.dsds.pads"];
    let players: Vec<_> = ids.iter().zip(0..).map(|(id, n)| add(engine, &mut b, id, &format!("{} {n}", &id[9..]))).collect();
    let echoes = ["com.dsds.dubwise", "com.dsds.repeater"].map(|id| add(engine, &mut b, id, &id[9..]));
    b.through(players[0], echoes[0]);
    b.through(players[1], echoes[1]);
    let tracks: Vec<_> = players.iter().map(|player| hum_song::TrackSpec::notes("Notes", b.instrument(*player), 1)).collect();
    let keys = ["C-2", "E-3", "G-3", "A-2", "D-4", "F-3"];
    let cell = |n: usize| format!("{} .. 7F", keys[n % keys.len()]);
    let row = |shift: usize| (0..keys.len()).map(|n| cell(n + shift)).collect::<Vec<_>>().join(" | ");
    let text: String = (0..32).step_by(4).map(|n| format!("{n:02X}: {}\n", row(n / 4))).collect();
    let pattern = b.pattern("P", 32, &tracks, &text);
    (0..times).for_each(|n| _ = b.play(pattern, 8.0 * f64::from(n)));
    Arc::new(b.build())
}

pub fn everything(song: &Arc<Song>) -> Render {
    Render {
        song: song.clone(),
        pattern: None,
        from: 0.0,
        run_up: hum_link::RunUp::None,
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

/// What an engine without a sound card plays when it is asked for frames in blocks of these lengths, over and over: from
/// the first frame on in which the song can be heard.
pub fn pull(engine: &mut Engine, frames: usize, blocks: &[usize]) -> [Vec<f32>; 2] {
    let late = engine.latency() as usize;
    let mut sides = [vec![0.0; late + frames], vec![0.0; late + frames]];
    let (mut at, mut blocks) = (0, blocks.iter().cycle());
    while at < late + frames {
        let end = (at + blocks.next().unwrap()).min(late + frames);
        let [left, right] = &mut sides;
        assert!(engine.pull(&mut left[at..end], &mut right[at..end]));
        at = end;
    }
    sides.map(|side| side[late..].to_vec())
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
