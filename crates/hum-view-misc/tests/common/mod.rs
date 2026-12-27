//! What the tests of this crate share.
#![allow(dead_code)]

use hum_song::{Instrument, Machine, MachineId, MachineKind, NoteCell, NoteColumn, Note, Pattern, PatternId, PluginRef, Ports, Shown, Song, Track};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// A folder of its own for one test, gone when the test ends.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new(name: &str) -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("hum-misc-{}-{count}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    pub fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, bytes).unwrap();
        path
    }

    pub fn dir(&self, name: &str) -> PathBuf {
        let path = self.0.join(name);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn machine(id: u32, name: &str, plugin: &str) -> Machine {
    Machine {
        id: MachineId(id),
        name: name.into(),
        kind: MachineKind::Plugin(PluginRef { format: "clap".into(), id: plugin.into(), name: plugin.into(), path: String::new() }),
        place: (0, 0),
        muted: false,
        bypassed: false,
        ports: Ports { audio_out: vec!["Out".into()], note_in: vec!["Notes".into()], ..Ports::default() },
        params: Vec::new(),
        state: None,
    }
}

pub fn instrument(number: u8, name: &str, machine: u32) -> Instrument {
    Instrument { number, name: name.into(), machine: MachineId(machine), transpose: 0, offset_param: None, z_param: None }
}

/// Four instruments (1, 2, 3 and 10) on four machines, a fifth machine without one, and a pattern whose rows
/// name instruments 1, 2, 1, 10.
pub fn band() -> Song {
    let mut song = Song::new();
    song.title = "Warehouse 91".into();
    let boxes = [(1, "Kick", "Drum synth"), (2, "Amen", "Sampler"), (3, "Growl", "Wavetable"), (4, "Pad", "Strings"), (5, "Spare", "Organ")];
    for (id, name, plugin) in boxes {
        song.machines.push(Arc::new(machine(id, name, plugin)));
    }
    song.next_id = 100;
    song.instruments = vec![instrument(1, "Kick", 1), instrument(2, "Amen", 2), instrument(3, "Growl", 3), instrument(10, "Pad", 4)];
    let cell = |instrument| NoteCell { note: Note::Key(60), instrument, ..NoteCell::default() };
    let cells = vec![cell(1), cell(2), cell(1), cell(10)];
    let column = hum_song::Column::Notes(NoteColumn { cells, shown: Shown::default() });
    let track = Track { name: "A".into(), instrument: 1, muted: false, collapsed: false, columns: vec![column] };
    song.patterns = vec![Arc::new(Pattern { id: PatternId(50), name: "One".into(), rows: 4, lpb: 0, tracks: vec![track], curves: Vec::new() })];
    song
}

/// The instrument numbers in the first note column of the first pattern.
pub fn named(song: &Song) -> Vec<u8> {
    match &song.patterns[0].tracks[0].columns[0] {
        hum_song::Column::Notes(column) => column.cells.iter().map(|cell| cell.instrument).collect(),
        hum_song::Column::Param(_) => Vec::new(),
    }
}
