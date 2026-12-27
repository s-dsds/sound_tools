//! The view as its user meets it: keys and the mouse in; the song, the engine's calls and the screen out.

mod blocks;
mod drawing;
mod life;
mod mouse;
mod playing;
mod shaping;
mod typing;
mod work;

use crate::cursor::Cursor;
use crate::fields::Stop;
use crate::PatternView;
use hum_screen::input::{Key, Mods, Physical, Shortcut};
use hum_song::{Builder, Column, MachineId, Pattern, PatternId, Shown, TextForm, TrackSpec};
use hum_ui::Harness;

pub type Stage = Harness<PatternView>;

pub const BASS: u8 = 1;
pub const LEAD: u8 = 2;

/// The machines of the test song: a bass with a cutoff and a fold, and a lead with a cutoff.
pub struct Machines {
    pub bass: MachineId,
    pub lead: MachineId,
}

/// A song with one pattern of these tracks.
pub fn stage_of(rows: u32, tracks: impl FnOnce(&Machines) -> Vec<TrackSpec>, text: &str) -> Stage {
    let mut b = Builder::new("Test", 120.0);
    let machines = Machines { bass: b.synth("Bass", &["Cutoff", "Fold"]), lead: b.synth("Lead", &["Cutoff"]) };
    assert_eq!([b.instrument(machines.bass), b.instrument(machines.lead)], [BASS, LEAD]);
    b.pattern("One", rows, &tracks(&machines), text);
    Harness::new(PatternView::new()).with_song(b.build())
}

/// Sixteen rows: a bass with one note column and its cutoff, a lead with two note columns.
pub fn stage(text: &str) -> Stage {
    let tracks = |m: &Machines| vec![TrackSpec::notes("Bass", BASS, 1).value(m.bass, 0), TrackSpec::notes("Lead", LEAD, 2)];
    stage_of(16, tracks, text)
}

pub fn pattern(h: &Stage) -> &Pattern {
    h.session.pattern.and_then(|id| h.song().pattern(id)).expect("the song has a pattern")
}

/// The rows with something in them, as text.
pub fn text(h: &Stage) -> String {
    pattern(h).to_text(TextForm::Sparse).trim_end().to_owned()
}

pub fn put(h: &mut Stage, track: usize, column: usize, stop: Stop, row: u32) {
    h.view.cursor = Cursor { track, column, stop, row };
}

pub fn at(h: &Stage) -> (usize, usize, Stop, u32) {
    let Cursor { track, column, stop, row } = h.view.cursor;
    (track, column, stop, row)
}

/// A command by its key, as the menu writes it.
pub fn keys(h: &mut Stage, keys: &str) {
    for key in keys.split(' ') {
        let shortcut: Shortcut = key.parse().unwrap_or_else(|e| panic!("{e}"));
        let event = shortcut.event();
        assert!(h.key(event.clone()), "nobody took {key}");
        h.key(hum_screen::input::KeyEvent { down: false, ..event });
    }
}

pub fn show(h: &mut Stage, track: usize, column: usize, shown: Shown) {
    let id = h.session.pattern.unwrap();
    let set = |pattern: &mut Pattern| {
        if let Column::Notes(notes) = &mut pattern.tracks[track].columns[column] {
            notes.shown = shown;
        }
        Ok(())
    };
    h.ws.edit("Show", |song| song.edit_pattern(id, set).map_err(|why| why.to_string())).unwrap();
}

pub const ALL: Shown = Shown { instrument: true, volume: true, pan: true, delay: true, effects: 2 };
pub const NOTES_ONLY: Shown = Shown { instrument: false, volume: false, pan: false, delay: false, effects: 0 };

/// Marks from one cell to another.
pub fn mark(h: &mut Stage, from: (usize, usize, u32), to: (usize, usize, u32)) {
    put(h, from.0, from.1, Stop::Note, from.2);
    h.with(|view, ctx| view.settle(ctx));
    keys(h, "Alt+B");
    put(h, to.0, to.1, Stop::Note, to.2);
    h.with(|view, ctx| view.settle(ctx));
    keys(h, "Alt+E");
}

pub fn down(h: &mut Stage, mods: Mods, key: Key, times: usize) {
    (0..times).for_each(|_| _ = h.press_with(mods, key));
}

/// A second pattern in the song.
pub fn add_pattern(h: &mut Stage, name: &str, rows: u32, tracks: &[TrackSpec], text: &str) -> PatternId {
    h.ws.edit("Add", |song| {
        let id = song.add_pattern(name, rows, tracks).map_err(|why| why.to_string())?;
        song.edit_pattern(id, |pattern| Ok(pattern.set_text(text)?)).map_err(|why| why.to_string())?;
        Ok(id)
    })
    .unwrap()
}

/// The piano keys used in the tests.
pub const C: Physical = Physical::KeyZ;
pub const D: Physical = Physical::KeyX;
pub const E: Physical = Physical::KeyC;
