//! The window under a pretended pointer. Needs an X display (a hidden one will do) and the feature `dev`:
//! `DISPLAY=:N cargo test -p finish --features dev --test window -- --test-threads 1`.
#![cfg(feature = "dev")]

use std::sync::Arc;
use finish::core::Core;
use finish::editor::{band_point, line_point, split_point, Editor, HEIGHT, WIDTH};
use finish_engine::params::*;
use ui_kit::window::{Act, Snapshot};
use ui_kit::{open, Pos, WindowOptions};

/// Plays `script` in a window over `core`, and closes it.
fn play(core: &Arc<Core>, script: Vec<Act>) -> bool {
    if std::env::var_os("DISPLAY").is_none() {
        eprintln!("skipped: no display");
        return false;
    }
    let path = std::env::temp_dir().join(format!("finish-window-{}.png", std::process::id()));
    let snapshot = Some(Snapshot { path: path.clone(), frame: 6 + script.len() as u64 });
    let options =
        WindowOptions { title: "Finish test".into(), width: WIDTH, height: HEIGHT, snapshot, script, ..WindowOptions::default() };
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
    let half = Pos::new(from.x + by.x * 0.5, from.y + by.y * 0.5);
    vec![Act::Move(from), Act::Press, Act::Move(half), Act::Move(from + by), Act::Release, Act::Wait]
}

#[test]
fn a_split_follows_the_pointer_and_a_band_pulled_at_is_switched_on() {
    let core = Core::new();
    let at = split_point(&core.settings(), 0);
    if !play(&core, pull(at, Pos::new(60.0, 0.0))) {
        return;
    }
    let now = split_point(&core.settings(), 0);
    assert!((now.x - at.x - 60.0).abs() < 1.5 && !core.settings().on(BANDS_ON), "{at:?} to {now:?}");
    assert!(!core.edits.is_empty(), "the host hears of it");
    let at = band_point(&core.settings(), 1);
    play(&core, pull(at, Pos::new(0.0, -50.0)));
    let (s, now) = (core.settings(), band_point(&core.settings(), 1));
    assert!((now.y - at.y + 50.0).abs() < 1.5 && s.on(BANDS_ON) && s.get(BAND_GAIN[1]) > 2.0, "{at:?} to {now:?}");
    // A double click takes it back.
    play(&core, vec![Act::Move(now), Act::Press, Act::Release, Act::Double, Act::Release, Act::Wait]);
    assert_eq!(core.settings().get(BAND_GAIN[1]), 0.0);
}

#[test]
fn both_lines_are_pulled_in_the_meter_and_the_drive_beside_them() {
    let core = Core::new();
    let at = line_point(&core.settings(), 0);
    if !play(&core, pull(at, Pos::new(0.0, 25.0))) {
        return;
    }
    let s = core.settings();
    assert!((line_point(&s, 0).y - at.y - 25.0).abs() < 1.5 && s.get(DRIVE) == 0.0);
    let at = line_point(&s, 1);
    play(&core, pull(at, Pos::new(0.0, -20.0)));
    let s = core.settings();
    assert!((line_point(&s, 1).y - at.y + 20.0).abs() < 1.5 && s.on(CLIP_ON), "it is switched on by that");
    play(&core, pull(Pos::new(at.x, at.y + 120.0), Pos::new(0.0, -25.0)));
    let after = core.settings();
    assert!(after.get(CEILING) == s.get(CEILING) && after.get(DRIVE) > 2.0, "{}", after.get(DRIVE));
}
