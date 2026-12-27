//! What the tests of this crate share.
#![allow(dead_code)]

use hum_screen::input::{Key, Mods, MouseEvent};
use hum_song::{Instrument, Machine, MachineId, MachineKind, NoteCell, NoteColumn, Note, Pattern, PatternId, PluginRef, Ports, Shown, Song, Track};
use hum_ui::{Harness, View};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// A folder of its own for one test, gone when the test ends.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new(name: &str) -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        static HOME: std::sync::Once = std::sync::Once::new();
        // No test looks into the user's home folder, not even by way of the place called Home.
        HOME.call_once(|| std::env::set_var("HOME", "/nonexistent"));
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        // The name comes first: where a screen cuts a long name off, what is left still tells two folders apart.
        let path = std::env::temp_dir().join(format!("hum-misc-{name}-{}-{count}", std::process::id()));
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
        solo: false,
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

/// Draws again and again, a little later each time, until nothing of the view moves or is still to come.
pub fn settle<V: View>(h: &mut Harness<V>) {
    for _ in 0..2000 {
        h.now += 0.05;
        h.draw();
        if !h.with(|view, ctx| view.lively(ctx)) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    panic!("it never comes to rest:\n{}", h.text());
}

/// The row of the screen that this text is in.
pub fn row_of<V: View>(h: &mut Harness<V>, text: &str) -> i32 {
    match h.draw().find(text) {
        Some((_, row)) => row,
        None => panic!("\"{text}\" is not on the screen:\n{}", h.text()),
    }
}

pub fn click_on<V: View>(h: &mut Harness<V>, text: &str) {
    let (col, row) = h.draw().find(text).unwrap_or_else(|| panic!("\"{text}\" is not on the screen"));
    h.click(col, row);
}

pub fn double_click_on<V: View>(h: &mut Harness<V>, text: &str) {
    let (col, row) = h.draw().find(text).unwrap_or_else(|| panic!("\"{text}\" is not on the screen"));
    let (x, y) = h.middle_of(col, row);
    for clicks in 1..=2 {
        h.mouse(MouseEvent::down(x, y).clicked(clicks));
        h.mouse(MouseEvent::up(x, y).clicked(clicks));
    }
}

/// The colour of the ground a text stands on.
pub fn ground<V: View>(h: &mut Harness<V>, text: &str) -> hum_screen::Color {
    let (col, row) = h.draw().find(text).unwrap_or_else(|| panic!("\"{text}\" is not on the screen"));
    h.screen.cell(col, row).unwrap().bg
}

pub fn ctrl<V: View>(h: &mut Harness<V>, key: char) -> bool {
    h.press_with(Mods::CTRL, Key::Char(key))
}

pub fn alt<V: View>(h: &mut Harness<V>, key: char) -> bool {
    h.press_with(Mods::ALT, Key::Char(key))
}

/// A sound file: 16 bit, mono, 8000 Hz.
pub fn wav(frames: usize) -> Vec<u8> {
    let size = frames as u32 * 2;
    let mut bytes = Vec::new();
    bytes.extend(b"RIFF");
    bytes.extend((36 + size).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    for half in [1u16, 1] {
        bytes.extend(half.to_le_bytes());
    }
    bytes.extend(8000u32.to_le_bytes());
    bytes.extend(16000u32.to_le_bytes());
    for half in [2u16, 16] {
        bytes.extend(half.to_le_bytes());
    }
    bytes.extend(b"data");
    bytes.extend(size.to_le_bytes());
    bytes.extend((0..frames).flat_map(|i| (((i as f32 * 0.3).sin() * 20_000.0) as i16).to_le_bytes()));
    bytes
}
