//! The window under a pretended pointer. Needs an X display (a hidden one will do) and the feature `dev`:
//! `DISPLAY=:N cargo test -p duck --features dev --test window -- --test-threads 1`.
#![cfg(feature = "dev")]

use std::sync::Arc;
use duck::core::Core;
use duck::editor::{point_at, Editor, Point, HEIGHT, WIDTH};
use duck_engine::params::*;
use ui_kit::window::{Act, Snapshot};
use ui_kit::{open, Pos, WindowOptions};

/// Plays `script` in a window over `core`, and closes it.
fn play(core: &Arc<Core>, script: Vec<Act>) -> bool {
    if std::env::var_os("DISPLAY").is_none() {
        eprintln!("skipped: no display");
        return false;
    }
    let path = std::env::temp_dir().join(format!("duck-window-{}.png", std::process::id()));
    let snapshot = Some(Snapshot { path: path.clone(), frame: 6 + script.len() as u64 });
    let options =
        WindowOptions { title: "Duck test".into(), width: WIDTH, height: HEIGHT, snapshot, script, ..WindowOptions::default() };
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

fn close(a: Pos, b: Pos) -> bool {
    (a.x - b.x).abs() < 1.5 && (a.y - b.y).abs() < 1.5
}

#[test]
fn each_point_of_a_curve_follows_the_pointer() {
    for (band, point, by) in [
        (0, Point::Stay, Pos::new(60.0, 0.0)),
        (0, Point::Back, Pos::new(-70.0, 0.0)),
        (1, Point::Bottom, Pos::new(12.0, 60.0)),
        (1, Point::Back, Pos::new(40.0, 0.0)),
    ] {
        let core = Core::new();
        let before = core.settings();
        let at = point_at(&before, band, point);
        if !play(&core, pull(at, by)) {
            return;
        }
        let after = core.settings();
        let now = point_at(&after, band, point);
        assert!(close(now, at + by), "{band} {point:?}: {at:?} by {by:?} to {now:?}");
        assert!(!core.edits.is_empty(), "the host hears of it");
        let moved = (0..COUNT).filter(|i| before.get(*i) != after.get(*i)).count();
        assert_eq!(moved, if point == Point::Bottom { 2 } else { 1 }, "{point:?}");
    }
}

#[test]
fn the_middle_bends_and_a_double_click_goes_back() {
    let core = Core::new();
    let at = point_at(&core.settings(), 0, Point::Bend);
    if !play(&core, pull(at, Pos::new(0.0, 40.0))) {
        return;
    }
    let s = core.settings();
    assert!(s.get(LOW.bend) > 0.4, "pulled down it comes back later: {}", s.get(LOW.bend));
    let now = point_at(&s, 0, Point::Bend);
    assert!(now.y > at.y);
    play(&core, vec![Act::Move(now), Act::Press, Act::Release, Act::Double, Act::Release, Act::Wait]);
    assert_eq!(core.settings(), Core::new().settings());
}
