//! The window under a pretended pointer. Needs an X display (a hidden one will do) and the feature `dev`:
//! `DISPLAY=:N cargo test -p space --features dev --test window -- --test-threads 1`.
#![cfg(feature = "dev")]

use space::core::Core;
use space::editor::{grip, kind_button, Editor, HEIGHT, WIDTH};
use space_engine::params::*;
use std::sync::Arc;
use ui_kit::window::{Act, Snapshot};
use ui_kit::{open, Pos, WindowOptions};

/// Plays `script` in a window over `core`, and closes it.
fn play(core: &Arc<Core>, script: Vec<Act>) -> bool {
    if std::env::var_os("DISPLAY").is_none() {
        eprintln!("skipped: no display");
        return false;
    }
    let path = std::env::temp_dir().join(format!("space-window-{}.png", std::process::id()));
    let snapshot = Some(Snapshot { path: path.clone(), frame: 6 + script.len() as u64 });
    let options =
        WindowOptions { title: "Space test".into(), width: WIDTH, height: HEIGHT, snapshot, script, ..WindowOptions::default() };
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

fn pull(from: Pos, by: f32) -> Vec<Act> {
    let to = |part: f32| Pos::new(from.x + by * part, from.y);
    vec![Act::Move(from), Act::Press, Act::Move(to(0.5)), Act::Move(to(1.0)), Act::Release, Act::Wait]
}

#[test]
fn the_tail_is_pulled_longer_and_the_silence_at_its_edge() {
    let core = Core::new();
    let before = core.settings();
    if !play(&core, pull(grip(&before, 0), 80.0)) {
        return;
    }
    let s = core.settings();
    assert!(s.get(DECAY) > before.get(DECAY) * 1.5 && s.get(PRE) == 0.0, "{}", s.get(DECAY));
    assert!(!core.edits.is_empty(), "the host hears of it");
    play(&core, pull(grip(&s, 1), 60.0));
    let after = core.settings();
    assert!(after.get(PRE) > 10.0 && after.get(DECAY) == s.get(DECAY), "{}", after.get(PRE));
}

#[test]
fn a_kind_is_chosen_with_one_click() {
    let core = Core::new();
    if !play(&core, vec![Act::Move(kind_button(2)), Act::Press, Act::Release, Act::Wait]) {
        return;
    }
    assert_eq!(core.settings().choice(TYPE), 2);
}
