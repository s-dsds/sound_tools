//! The window under a pretended pointer. Needs an X display (a hidden one will do) and the feature `dev`:
//! `DISPLAY=:N cargo test -p strip --features dev --test window -- --test-threads 1`.
#![cfg(feature = "dev")]

use std::sync::Arc;
use strip::core::Core;
use strip::editor::{band_point, ceiling_point, squeeze_point, tamer_point, Editor, HEIGHT, WIDTH};
use strip_engine::params::*;
use ui_kit::window::{Act, Snapshot};
use ui_kit::{open, Pos, WindowOptions};

/// Plays `script` in a window over `core`, and closes it.
fn play(core: &Arc<Core>, script: Vec<Act>) -> bool {
    if std::env::var_os("DISPLAY").is_none() {
        eprintln!("skipped: no display");
        return false;
    }
    let path = std::env::temp_dir().join(format!("strip-window-{}.png", std::process::id()));
    let snapshot = Some(Snapshot { path: path.clone(), frame: 6 + script.len() as u64 });
    let options =
        WindowOptions { title: "Strip test".into(), width: WIDTH, height: HEIGHT, snapshot, script, ..WindowOptions::default() };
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
fn a_point_of_the_curve_follows_the_pointer() {
    let core = Core::new();
    let at = band_point(&core.settings(), 2);
    let by = Pos::new(-60.0, -70.0);
    if !play(&core, pull(at, by)) {
        return;
    }
    let now = band_point(&core.settings(), 2);
    assert!((now.x - at.x - by.x).abs() < 1.5 && (now.y - at.y - by.y).abs() < 1.5, "{at:?} to {now:?}");
    assert!(core.settings().get(MID2_GAIN) > 5.0 && core.settings().get(MID2_FREQ) < 2000.0);
    assert!(!core.edits.is_empty(), "the host hears of it");
    // A double click takes it back.
    play(&core, vec![Act::Move(now), Act::Press, Act::Release, Act::Double, Act::Release, Act::Wait]);
    let back = core.settings();
    assert_eq!((back.get(MID2_GAIN), back.get(MID2_FREQ)), (0.0, 2500.0));
}

#[test]
fn the_tamer_is_pulled_at_its_point_and_comes_on() {
    let core = Core::new();
    let at = tamer_point(&core.settings());
    if !play(&core, pull(at, Pos::new(40.0, 30.0))) {
        return;
    }
    let (s, now) = (core.settings(), tamer_point(&core.settings()));
    assert!(s.on(TAMER_ON) && (now.x - at.x - 40.0).abs() < 1.5 && (now.y - at.y - 30.0).abs() < 1.5, "{at:?} to {now:?}");
    assert_eq!(s.get(MID2_GAIN), 0.0);
}

#[test]
fn pulling_at_a_filter_that_is_off_turns_it_on() {
    let core = Core::new();
    let at = strip::editor::edge_point(&core.settings(), 0);
    if !play(&core, pull(at, Pos::new(200.0, 0.0))) {
        return;
    }
    let s = core.settings();
    assert!(s.get(HP_SLOPE) == 2.0 && s.get(HP_FREQ) > 100.0, "{} {}", s.get(HP_SLOPE), s.get(HP_FREQ));
}

#[test]
fn the_ceiling_is_pulled_at_its_line_and_the_drive_beside_it() {
    let core = Core::new();
    let at = ceiling_point(&core.settings());
    if !play(&core, pull(at, Pos::new(0.0, 25.0))) {
        return;
    }
    let s = core.settings();
    let now = ceiling_point(&s);
    assert!((now.y - at.y - 25.0).abs() < 1.5 && s.on(LIMIT_ON), "{at:?} to {now:?}");
    assert_eq!(s.get(LIMIT_DRIVE), 0.0);
    play(&core, pull(Pos::new(now.x, now.y + 50.0), Pos::new(0.0, -25.0)));
    let after = core.settings();
    assert!(after.get(CEILING) == s.get(CEILING) && after.get(LIMIT_DRIVE) > 3.0, "{}", after.get(LIMIT_DRIVE));
}

#[test]
fn the_square_of_the_compressor_takes_threshold_and_ratio() {
    let core = Core::new();
    let before = core.settings();
    if !play(&core, pull(squeeze_point(), Pos::new(-30.0, 30.0))) {
        return;
    }
    let s = core.settings();
    assert!(s.on(COMP_ON) && s.get(THRESHOLD) < before.get(THRESHOLD) - 5.0, "{}", s.get(THRESHOLD));
    assert!(s.get(RATIO) > before.get(RATIO) + 0.5, "pulled down it holds back more: {}", s.get(RATIO));
}
