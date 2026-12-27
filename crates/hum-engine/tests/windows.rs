//! The plugins' own windows. The windows themselves are tested in hum-editors.

mod common;

use common::*;
use hum_engine::Engine;
use hum_link::{Happened, Link};
use hum_song::{Builder, MachineId, ParamTarget, Song};
use std::sync::Arc;

fn song(engine: &mut Engine) -> (Song, MachineId) {
    let mut b = Builder::new("Windows", 120.0);
    let gate = add_gate(engine, &mut b, "Gate");
    (b.build(), gate)
}

#[test]
fn without_a_display_the_song_plays_and_a_window_is_refused_with_a_reason() {
    let mut engine = Engine::new(hum_engine::Plugins { display: Some(":64999".to_owned()), ..plugins() }, RATE);
    let (song, gate) = song(&mut engine);
    engine.set_song(&Arc::new(song.clone()));
    assert!(engine.has_editor(gate) && !engine.has_editor(song.master_id()) && !engine.has_editor(MachineId(99)));
    let why = engine.open_editor(gate).unwrap_err();
    assert!(why.contains("display"), "{why}");
    engine.close_editor(gate);
    assert!(engine.open_editor(song.master_id()).is_err());
    assert_eq!(news(&mut engine), []);
}

/// On the display that the environment names. With none this is skipped, as under `cargo test` it mostly will be.
#[test]
fn a_window_that_closes_by_itself_or_with_its_machine_is_reported() {
    if std::env::var_os("DISPLAY").is_none_or(|display| display.is_empty()) {
        eprintln!("skipped: no display");
        return;
    }
    let mut engine = engine();
    let (mut song, gate) = song(&mut engine);
    engine.set_song(&Arc::new(song.clone()));
    engine.open_editor(gate).unwrap();
    engine.open_editor(gate).unwrap();
    assert_eq!(news(&mut engine), []);
    // The fixture says that its editor was closed.
    engine.set_param(ParamTarget { machine: gate, param: 99 }, 8.0);
    assert_eq!(news(&mut engine), [Happened::EditorClosed(gate)]);
    engine.open_editor(gate).unwrap();
    // A render has plugins of its own and leaves the window alone.
    render(&mut engine, &hum_link::Render { to: 1.0, ..everything(&Arc::new(song.clone())) });
    assert_eq!(news(&mut engine), []);
    engine.close_editor(gate);
    assert_eq!(news(&mut engine), [], "whoever closes it knows");
    engine.open_editor(gate).unwrap();
    song.remove_machine(gate).unwrap();
    engine.set_song(&Arc::new(song));
    assert_eq!(news(&mut engine), [Happened::EditorClosed(gate)]);
}
