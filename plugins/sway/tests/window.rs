//! The window under a pretended pointer. Needs an X display (a hidden one will do) and the feature `dev`:
//! `DISPLAY=:N cargo test -p sway --features dev --test window -- --test-threads 1`.
#![cfg(feature = "dev")]

use sway::core::Core;
use sway::editor::{kind_button, picture_middle, Editor, HEIGHT, WIDTH};
use sway_engine::params::*;
use std::sync::Arc;
use ui_kit::window::{Act, Snapshot};
use ui_kit::{open, Pos, WindowOptions};

/// Plays `script` in a window over `core`, and closes it.
fn play(core: &Arc<Core>, script: Vec<Act>) -> bool {
    if std::env::var_os("DISPLAY").is_none() {
        eprintln!("skipped: no display");
        return false;
    }
    let path = std::env::temp_dir().join(format!("sway-window-{}.png", std::process::id()));
    let snapshot = Some(Snapshot { path: path.clone(), frame: 6 + script.len() as u64 });
    let options =
        WindowOptions { title: "Sway test".into(), width: WIDTH, height: HEIGHT, snapshot, script, ..WindowOptions::default() };
    let window = open(options, None, {
        let core = core.clone();
        move |waker| {
            core.set_waker(Some(Box::new(move || waker.wake())));
            Editor::new(core)
        }
    })
    .expect("cannot open window");
    window.run_until_closed().expect("window failed");
    let _ = std::fs::remove_file(path);
    true
}

fn pull(from: Pos, by: Pos) -> Vec<Act> {
    let to = |part: f32| Pos::new(from.x + by.x * part, from.y + by.y * part);
    vec![Act::Move(from), Act::Press, Act::Move(to(0.5)), Act::Move(to(1.0)), Act::Release, Act::Wait]
}

#[test]
fn pulling_the_picture_up_deepens_and_sideways_moves_the_middle() {
    let core = Core::new();
    core.load_preset(sway_engine::presets::find("Slow Phase Piano").unwrap());
    let before = core.settings();
    if !play(&core, pull(picture_middle(), Pos::new(60.0, -40.0))) {
        return;
    }
    let s = core.settings();
    assert!(s.get(DEPTH) > before.get(DEPTH) + 0.05 && s.get(MIDDLE) > before.get(MIDDLE) * 1.2, "{s:?}");
    assert!(!core.edits.is_empty(), "the host hears of it");
}

#[test]
fn a_kind_is_chosen_with_one_click() {
    let core = Core::new();
    if !play(&core, vec![Act::Move(kind_button(2)), Act::Press, Act::Release, Act::Wait]) {
        return;
    }
    assert_eq!(core.settings().choice(KIND), 2);
}
