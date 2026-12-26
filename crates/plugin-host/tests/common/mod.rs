//! The fixture as a host finds it, and an engine that plays it.
#![allow(dead_code)]

pub mod fixture;
pub mod voice;

use plugin_host::*;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const RATE: f64 = 48_000.0;

static ENTRY: clap_sys::entry::clap_plugin_entry = clack_plugin::clack_entry!(fixture::FixtureEntry);

pub fn host() -> Host {
    Host { name: "tests".into(), vendor: "dsds".into(), url: String::new(), version: "0".into() }
}

/// The one that is linked into the tests.
pub fn load() -> Plugin {
    // SAFETY: made by clack.
    let file = unsafe { PluginFile::linked(&ENTRY, Path::new("/tests/fixture.clap")) }.unwrap();
    file.load(fixture::ID, &host()).unwrap()
}

/// Something `cargo test` has built from the folder `examples`. Where that is from here depends on the cargo.
pub fn example(name: &str) -> PathBuf {
    let tests = std::env::current_exe().unwrap();
    let found = tests.ancestors().skip(1).map(|folder| folder.join("examples").join(name)).find(|path| path.is_file());
    found.unwrap_or_else(|| panic!("no example {name}: `cargo test --test …` does not build it, `cargo build --examples` does"))
}

/// The fixture as a plugin file with this name, in a folder of its own.
pub struct File {
    pub folder: PathBuf,
    pub path: PathBuf,
}

impl File {
    pub fn new(name: &str) -> Self {
        static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let folder = std::env::temp_dir().join(format!("plugin-host-tests-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join(name);
        std::fs::copy(example("libfixture.so"), &path).unwrap();
        Self { folder, path }
    }
}

impl Drop for File {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// Plays a processor as an engine would, and moves the song on.
pub struct Rig {
    pub processor: Processor,
    pub inputs: AudioBuffers,
    pub outputs: AudioBuffers,
    pub said: EventList,
    pub transport: Transport,
    pub time: u64,
    pub status: Status,
}

impl Rig {
    /// For the ports of the fixture.
    pub fn new(processor: Processor) -> Self {
        Self::with(processor, &[2], &[2, 2, 1], 4096)
    }

    pub fn with(processor: Processor, inputs: &[usize], outputs: &[usize], frames: usize) -> Self {
        Self {
            processor,
            inputs: AudioBuffers::new(inputs, frames),
            outputs: AudioBuffers::new(outputs, frames),
            said: EventList::with_capacity(256),
            transport: Transport::default().playing(),
            time: 0,
            status: Status::Continue,
        }
    }

    pub fn block(&mut self, frames: usize, events: &[Event]) -> Status {
        self.said.clear();
        self.status = self.processor.process(&mut Block {
            frames,
            steady_time: self.time,
            transport: &self.transport,
            inputs: self.inputs.ports(),
            outputs: self.outputs.ports_mut(),
            events,
            events_out: &mut self.said,
        });
        self.time += frames as u64;
        self.transport = self.transport.after(frames, RATE);
        self.status
    }

    pub fn command(&mut self, command: u32) -> Status {
        self.block(64, &[Event::param(0, fixture::COMMAND, command.into())])
    }

    pub fn main(&self, frames: usize) -> &[f32] {
        &self.outputs.channel(0, 0)[..frames]
    }
}

pub fn active() -> (Plugin, Rig) {
    let mut plugin = load();
    let rig = Rig::new(plugin.activate(RATE, 512).unwrap());
    (plugin, rig)
}

/// What the plugin logged, among other notices.
pub fn logs(notices: &[Notice]) -> Vec<&str> {
    notices.iter().filter_map(|n| if let Notice::Log { text, .. } = n { Some(text.as_str()) } else { None }).collect()
}

/// Polls like an event loop until a notice comes that fits, for no longer than 4 s. Returns all that came.
pub fn poll_until(plugin: &mut Plugin, fits: impl Fn(&Notice) -> bool) -> Vec<Notice> {
    let (begun, mut all) = (Instant::now(), Vec::new());
    while !all.iter().any(&fits) && begun.elapsed() < Duration::from_secs(4) {
        all.extend(plugin.poll());
        std::thread::sleep(Duration::from_millis(1));
    }
    all
}
