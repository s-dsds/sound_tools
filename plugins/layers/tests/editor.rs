//! The window with a pretend user: what is dragged on the pictures reaches the instrument.
//!
//! cargo test -p layers --features dev --test editor
//!
//! Needs a display; without one the tests pass over themselves.
#![cfg(feature = "dev")]

use layers::core::Core;
use layers::editor::{Editor, Tab, Tool, HEIGHT, WIDTH};
use layers_engine::params::{ATTACK, CUTOFF, FILTER, RELEASE, RESONANCE, SUSTAIN};
use layers_engine::{Instrument, Layer, LoopMode, Point, Source, State, Wave};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use ui_kit::window::Act::{self, Double, Move, Press, Release, RightPress, Wait};
use ui_kit::window::Snapshot;
use ui_kit::{open, Key, Pos, WindowOptions};

/// One window at a time.
static TURN: Mutex<()> = Mutex::new(());

fn to(x: f32, y: f32) -> Act {
    Move(Pos::new(x, y))
}

/// Press at the first place, over to the others, release.
fn drag(places: &[(f32, f32)]) -> Vec<Act> {
    let mut all = vec![to(places[0].0, places[0].1), Press];
    all.extend(places[1..].iter().map(|p| to(p.0, p.1)));
    all.extend([Release, Wait]);
    all
}

/// Lets the pretend user do `script` in a window over `core`. False if there is no display.
fn play(core: &Arc<Core>, script: Vec<Act>, show: impl FnOnce(&mut Editor) + Send + 'static) -> bool {
    if std::env::var_os("DISPLAY").is_none() {
        eprintln!("no display: passed over");
        return false;
    }
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let path = std::env::temp_dir().join(format!("layers-editor-{}.png", std::process::id()));
    let snapshot = Some(Snapshot { path: path.clone(), frame: 4 });
    let options = WindowOptions { title: "Layers".into(), width: WIDTH, height: HEIGHT, snapshot, script, ..WindowOptions::default() };
    let shown = Arc::clone(core);
    let window = open(options, None, move |waker| {
        shown.set_waker(Some(Box::new(move || waker.wake())));
        let mut editor = Editor::new(shown);
        show(&mut editor);
        editor
    });
    window.expect("a window").run_until_closed().expect("the window ran");
    core.set_waker(None);
    let _ = std::fs::remove_file(path);
    true
}

fn sine() -> Arc<Core> {
    Core::with_state(State::new(Instrument::of(Layer { main_loop: Default::default(), ..Layer::wave(Wave::Kick) })))
}

/// The middle of the waveform, and of the panels under it.
const WAVE_Y: f32 = 380.0;
const GAIN: (f32, f32) = (1013.0, 580.0);
const FILTER_AT: (f32, f32) = (785.0, 580.0);

#[test]
fn dragging_over_the_waveform_makes_a_loop_and_its_ends_are_dragged_on() {
    let core = sine();
    let mut script = drag(&[(400.0, WAVE_Y), (500.0, WAVE_Y), (600.0, WAVE_Y)]);
    script.extend(drag(&[(600.0, WAVE_Y), (650.0, WAVE_Y), (700.0, WAVE_Y)]));
    if !play(&core, script, |e| e.show_tool(Tool::Loop)) {
        return;
    }
    let l = core.instrument().layers[0].main_loop;
    // 36000 frames on 878 pixels, moved to a crossing of zero nearby.
    let frame = |x: f32| (x - 230.0) / 878.0 * 36_000.0;
    assert_eq!(l.mode, LoopMode::Forward);
    assert!((l.start as f32 - frame(400.0)).abs() < 260.0 && (l.end.unwrap() as f32 - frame(700.0)).abs() < 260.0, "{l:?}");
    assert!(core.undo() && core.undo() && !core.can_undo(), "two drags are two steps");
}

#[test]
fn slices_are_put_down_dragged_and_taken_away() {
    let core = sine();
    let mut script = Vec::new();
    for x in [300.0, 500.0, 700.0] {
        script.extend([to(x, WAVE_Y), Press, Release, Double, Release, Wait]);
    }
    script.extend(drag(&[(500.0, WAVE_Y), (560.0, WAVE_Y), (600.0, WAVE_Y)]));
    script.extend([to(300.0, WAVE_Y), RightPress, Wait]);
    if !play(&core, script, |e| e.show_tool(Tool::Slices)) {
        return;
    }
    let slices = core.instrument().layers[0].slices.clone();
    let x = |frame: u32| 230.0 + frame as f32 / 36_000.0 * 878.0;
    assert!(slices.on && slices.markers.len() == 2, "{slices:?}");
    assert!((x(slices.markers[0]) - 600.0).abs() < 8.0 && (x(slices.markers[1]) - 700.0).abs() < 8.0, "{slices:?}");
}

#[test]
fn pulling_the_picture_of_the_gain_up_turns_it_up() {
    let core = sine();
    if !play(&core, drag(&[GAIN, (GAIN.0, GAIN.1 - 20.0), (GAIN.0, GAIN.1 - 40.0)]), |_| {}) {
        return;
    }
    assert!((core.instrument().layers[0].gain - 10.0).abs() < 0.01, "{}", core.instrument().layers[0].gain);
    assert!(core.undo() && core.instrument().layers[0].gain == 0.0 && !core.can_undo(), "one step");
}

#[test]
fn reaching_for_the_filter_switches_it_on_and_moves_cutoff_and_resonance() {
    let core = sine();
    let (x, y) = FILTER_AT;
    if !play(&core, drag(&[(x, y), (x - 30.0, y - 20.0), (x - 60.0, y - 40.0)]), |_| {}) {
        return;
    }
    let p = &core.params;
    assert_eq!(p.get(FILTER), 2.0);
    assert!(p.get(CUTOFF) < 500.0 && p.get(CUTOFF) > 100.0 && p.get(RESONANCE) > 0.4, "{} {}", p.get(CUTOFF), p.get(RESONANCE));
}

#[test]
fn an_envelope_is_begun_with_a_click_and_shaped_by_its_points() {
    let core = sine();
    // The panel lies at 230..652, 490..712: the graph at 248..634, 560..660 with 1.3 seconds on it.
    let at = |time: f32, value: f32| (248.0 + time / 1.3 * 386.0, 660.0 - value * 100.0);
    let mut script = vec![to(440.0, 600.0), Press, Release, Wait];
    let (point, up) = (at(0.3, 0.6), at(0.5, 0.9));
    script.extend(drag(&[point, up]));
    let new = at(0.75, 0.2);
    script.extend([to(new.0, new.1), Press, Release, Double, Release, Wait]);
    if !play(&core, script, |e| e.show_tab(Tab::Volume)) {
        return;
    }
    let e = core.instrument().envelopes.volume.clone();
    assert!(e.is_on() && e.points.len() == 5, "{e:?}");
    let near = |p: &Point, time: f32, value: f32| (p.time - time).abs() < 0.03 && (p.value - value).abs() < 0.06;
    assert!(near(&e.points[2], 0.5, 0.9) && near(&e.points[3], 0.75, 0.2), "{:?}", e.points);
    assert_eq!(e.sustain, Some([2, 2]), "it is still held at the point that moved");
}

#[test]
fn the_plain_envelope_is_dragged_by_its_corners() {
    let core = sine();
    let before = [ATTACK, SUSTAIN, RELEASE].map(|i| core.params.get(i));
    // No attack yet: its corner is at the top left. The next one is the decay's, at full sustain.
    let mut script = drag(&[(250.0, 536.0), (270.0, 536.0), (290.0, 536.0)]);
    script.extend(drag(&[(290.0, 536.0), (300.0, 536.0)]));
    if !play(&core, script, |e| e.show_tab(Tab::Quick)) {
        return;
    }
    let after = [ATTACK, SUSTAIN, RELEASE].map(|i| core.params.get(i));
    assert!(after[0] > before[0] && after[1..] == before[1..], "{before:?} {after:?}");
}

#[test]
fn a_zone_is_dragged_by_its_side() {
    let core = sine();
    // The map lies at 230..1108: a key is 6.86 wide.
    let x = |key: f32| 230.0 + key * 878.0 / 128.0;
    let mut script = drag(&[(x(0.0) + 2.0, 100.0), (x(20.0), 100.0), (x(36.0) + 2.0, 100.0)]);
    script.extend(drag(&[(x(128.0) - 2.0, 100.0), (x(100.0), 100.0), (x(61.0) - 2.0, 100.0)]));
    if !play(&core, script, |_| {}) {
        return;
    }
    assert_eq!(core.instrument().layers[0].keys, [36, 60]);
    assert_eq!(core.instrument().layers[0].velocities, [1, 127]);
}

/// A folder with one file in it, gone after the test.
struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn any_file_is_added_from_the_browser_as_bytes() {
    let folder = Folder(std::env::temp_dir().join(format!("layers-editor-files-{}", std::process::id())));
    std::fs::create_dir_all(&folder.0).unwrap();
    let file = folder.0.join("words.txt");
    std::fs::write(&file, "noise with love ".repeat(400)).unwrap();
    let core = sine();
    let dir = folder.0.clone();
    let script = vec![to(600.0, 400.0), Act::Key(Key::Down), Wait, Act::Key(Key::Enter), Wait];
    if !play(&core, script, move |e| e.show_files(Some(&dir), None)) {
        return;
    }
    let instrument = core.instrument();
    assert_eq!(instrument.layers.len(), 2);
    assert_eq!(instrument.layers[1].source, Source::file(&file));
    core.shutdown();
}

#[test]
fn a_sound_added_while_the_files_are_listed_is_shown_in_their_place() {
    let folder = Folder(std::env::temp_dir().join(format!("layers-editor-empty-{}", std::process::id())));
    std::fs::create_dir_all(&folder.0).unwrap();
    let core = sine();
    let dir = folder.0.clone();
    let mut script = vec![to(167.0, 556.0), Press, Release, Wait, Act::Key(Key::Down), Wait, Act::Key(Key::Enter), Wait, Wait];
    // Over the list this would do nothing.
    script.extend(drag(&[(400.0, WAVE_Y), (500.0, WAVE_Y), (600.0, WAVE_Y)]));
    let show = move |e: &mut Editor| {
        e.show_tool(Tool::Loop);
        e.show_files(Some(&dir), None);
    };
    if !play(&core, script, show) {
        return;
    }
    let layers = core.instrument().layers.clone();
    assert_eq!(layers.len(), 2);
    assert!(Wave::ALL.iter().all(|wave| Layer::wave(*wave).main_loop != layers[1].main_loop), "{:?}", layers[1].main_loop);
    core.shutdown();
}
