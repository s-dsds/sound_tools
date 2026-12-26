//! The Groove page with a pretend user who does one thing per frame.
//!
//! Skipped quietly where there is no display.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use string_engine::params::{foot, groove, FOOT, GROOVE};
use string_engine::patch::{Degree, Grid, Groove, Part, Step, Stroke, GROOVES, STEPS};
use string_engine::{factory_patches, Kind, Telemetry};
use string_shell::core::Core;
use string_shell::editor::{spots, Editor, Tab, HEIGHT, WIDTH};
use string_shell::looks;
use ui_kit::window::{Act, Snapshot};
use ui_kit::{open, App, Input, Key, Pos, Rect, Ui, WindowOptions};

const ON: usize = GROOVE.at(groove::ON);
const SLOT: usize = GROOVE.at(groove::SLOT);
const MOTION: usize = FOOT.at(foot::MOTION);

/// The editor; a letter as a key comes with Ctrl.
struct Played(Editor);

impl App for Played {
    fn frame(&mut self, ui: &mut Ui) {
        if ui.input.keys.iter().any(|key| matches!(key, Key::Char(_))) {
            ui.input = Box::leak(Box::new(Input { ctrl: true, ..ui.input.clone() }));
        }
        self.0.frame(ui);
    }
    fn poll(&mut self) -> bool {
        true
    }
}

fn play(core: &Arc<Core>, script: Vec<Act>) {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let n = COUNT.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("string-shell-groove-{}-{n}.png", std::process::id()));
    let options = WindowOptions {
        title: format!("string-shell groove {n}"), width: WIDTH, height: HEIGHT,
        // The window closes once the last act is played.
        snapshot: Some(Snapshot { path: path.clone(), frame: 1 }), script, ..WindowOptions::default()
    };
    let window = open(options, None, {
        let core = core.clone();
        move |_| {
            let mut editor = Editor::new(core.clone(), looks::of(core.kind()));
            editor.show(Tab::Groove);
            Played(editor)
        }
    });
    window.expect("a window").run_until_closed().expect("it ran");
    let _ = std::fs::remove_file(path);
}

/// An instrument with one pattern; None where there is no display.
fn with(kind: Kind, groove: Groove) -> Option<Arc<Core>> {
    if !cfg!(target_os = "linux") || std::env::var_os("DISPLAY").is_none_or(|d| d.is_empty()) {
        return None;
    }
    let core = Core::with_folder(kind, None);
    core.edit(|p| p.grooves[0] = groove);
    Some(core)
}

fn on(at: Pos) -> Vec<Act> {
    vec![Act::Move(at), Act::Press, Act::Wait, Act::Release, Act::Wait]
}

/// From one place to another with the button down, over some places between.
fn drag(from: Pos, to: Pos) -> Vec<Act> {
    let mut all = vec![Act::Move(from), Act::Press];
    all.extend((1..=6).map(|i| i as f32 / 6.0).map(|u| Act::Move(Pos::new(from.x + (to.x - from.x) * u, from.y + (to.y - from.y) * u))));
    all.extend([Act::Wait, Act::Release, Act::Wait]);
    all
}

/// A step of a pattern.
fn note(degree: Degree, length: f32) -> Step {
    Step { on: true, degree, length, velocity: 0.6, ..Step::OFF }
}

fn pattern(notes: &[(usize, Step)]) -> Groove {
    let mut g = Groove::empty();
    notes.iter().for_each(|(i, step)| g.steps[*i] = *step);
    g
}

fn shown(core: &Core) -> Groove {
    core.doc().grooves[core.params.get(SLOT) as usize]
}

fn steps(g: &Groove) -> Vec<usize> {
    (0..STEPS).filter(|i| g.steps[*i].on).collect()
}

fn right(rect: Rect) -> Pos {
    Pos::new(rect.right() - 2.0, rect.center().y)
}

fn undos(core: &Core) -> usize {
    std::iter::from_fn(|| core.undo().then_some(())).count()
}

#[test]
fn a_note_is_put_where_the_pointer_is_as_long_and_hard_as_it_is_pulled() {
    let before = pattern(&[(0, note(Degree::Root, 0.9))]);
    let Some(core) = with(Kind::Roots, before) else { return };
    let cell = |i| spots::cell(Kind::Roots, &before, i, &note(Degree::Fifth, 1.0)).center();
    play(&core, on(cell(4)));
    let put = shown(&core).steps[4];
    assert_eq!((steps(&shown(&core)), put.degree), (vec![0, 4], Degree::Fifth));
    // To the end of the third step on, and up.
    let edge = cell(8).x - 0.5 * spots::lane().w / 16.0;
    play(&core, drag(cell(5), Pos::new(edge, cell(5).y - 40.0)));
    let long = shown(&core).steps[5];
    assert_eq!((long.length, long.degree), (3.0, Degree::Fifth));
    assert!(long.velocity > put.velocity + 0.1, "{} after {}", long.velocity, put.velocity);
    assert_eq!(undos(&core), 3, "the pattern, and one step for each note");
    core.shutdown();
}

#[test]
fn a_note_is_moved_pulled_longer_and_made_harder_by_its_parts() {
    for kind in [Kind::Upright, Kind::Wacka] {
        let first = Step { part: Part::High, style: 1, ..note(Degree::Root, 1.0) };
        let g = pattern(&[(2, first), (12, Step { style: 1, ..note(Degree::Fifth, 0.5) })]);
        let Some(core) = with(kind, g) else { return };
        let block = spots::note(kind, &g, 2);
        // The end, to the end of step 6.
        play(&core, drag(right(block), Pos::new(right(block).x + 3.0 * spots::lane().w / 16.0, block.center().y)));
        assert_eq!(shown(&core).steps[2].length, 4.0, "{kind:?}");
        // The upper edge, up.
        let top = Pos::new(block.center().x, block.y);
        play(&core, drag(top, Pos::new(top.x, top.y - 20.0)));
        assert!(shown(&core).steps[2].velocity > 0.75, "{kind:?}: {}", shown(&core).steps[2].velocity);
        // The middle, five steps on and into the row of the other note.
        let to = spots::cell(kind, &g, 7, &g.steps[12]);
        let (from, to) = (Pos::new(block.x + 12.0, block.center().y), Pos::new(to.x + 12.0, to.center().y));
        play(&core, drag(from, to));
        let now = shown(&core);
        assert_eq!(steps(&now), [7, 12], "{kind:?}");
        let there = now.steps[7];
        if kind.is_guitar() {
            assert_eq!(there.part, Part::All);
        } else {
            assert_eq!(there.degree, Degree::Fifth);
        }
        assert!(there.velocity > 0.75 && there.length == 4.0, "it takes its force and length with it");
        core.undo();
        core.undo();
        core.undo();
        assert_eq!(shown(&core), g, "{kind:?}: one step for each");
        core.shutdown();
    }
}

#[test]
fn a_double_click_an_eraser_and_the_menu_take_notes_out() {
    let g = pattern(&[(0, note(Degree::Root, 0.9)), (3, note(Degree::Fifth, 0.9)), (6, note(Degree::Fifth, 0.9)), (9, note(Degree::Root, 0.9))]);
    let Some(core) = with(Kind::Upright, g) else { return };
    let at = |i| spots::note(Kind::Upright, &g, i).center();
    let mut script = on(at(0));
    script.extend([Act::Double, Act::Release, Act::Wait]);
    play(&core, script);
    assert_eq!(steps(&shown(&core)), [3, 6, 9]);
    // Two clicks in an empty cell are not a double click: the first has put what the second would take.
    let empty = spots::cell(Kind::Upright, &g, 12, &g.steps[0]).center();
    let mut script = on(empty);
    script.extend([Act::Double, Act::Release, Act::Wait]);
    play(&core, script);
    assert_eq!(steps(&shown(&core)), [3, 6, 9, 12]);
    core.undo();
    let mut script = on(spots::brush(false, 12).center());
    script.extend(drag(Pos::new(at(3).x - 30.0, at(3).y), at(6)));
    play(&core, script);
    assert_eq!(steps(&shown(&core)), [9], "both that were passed");
    core.undo();
    assert_eq!(steps(&shown(&core)), [3, 6, 9], "in one step");
    core.shutdown();
}

#[test]
fn a_brush_draws_notes_of_its_style_and_changes_those_that_are_there() {
    let old = Step { style: 1, ..note(Degree::Root, 0.9) };
    let Some(core) = with(Kind::Wacka, pattern(&[(2, old)])) else { return };
    let g = shown(&core);
    let foot = (0..12).any(|i| core.doc().rig.device(i).is_some_and(|m| m.key == "wah"));
    let slide = 5;
    let mut script = on(spots::brush(foot, slide).center());
    let row = |i| spots::cell(Kind::Wacka, &g, i, &old).center();
    script.extend(drag(row(1), row(5)));
    script.extend([Act::Key(Key::Escape), Act::Wait]);
    script.extend(on(row(9)));
    play(&core, script);
    let now = shown(&core);
    assert_eq!(steps(&now), [1, 2, 3, 4, 5, 9]);
    assert!((1..6).all(|i| usize::from(now.steps[i].style) == slide && now.steps[i].part == Part::All));
    core.undo();
    core.undo();
    assert_eq!(shown(&core), g);
    core.shutdown();
}

#[test]
fn the_menu_of_a_note_stays_open_while_things_are_tried() {
    let g = pattern(&[(4, note(Degree::Third, 0.9))]);
    let Some(core) = with(Kind::Roots, g) else { return };
    let block = spots::note(Kind::Roots, &g, 4);
    let [out, slide] = spots::note_menu(Kind::Roots, &g, 4, 6);
    let [_, hammer] = spots::note_menu(Kind::Roots, &g, 4, 8);
    let mut script = vec![Act::Move(block.center()), Act::RightPress, Act::Wait];
    script.extend(on(slide.center()));
    script.extend(on(hammer.center()));
    play(&core, script.clone());
    assert_eq!((shown(&core).steps[4].style, steps(&shown(&core))), (8, vec![4]), "nothing went through the menu to the stage");
    core.undo();
    assert_eq!(shown(&core).steps[4].style, 6);
    // Its button takes the note out and closes it: the next click is for the stage again.
    script.extend(on(out.center()));
    script.extend(on(out.center()));
    play(&core, script);
    let now = shown(&core);
    assert!(!now.steps[4].on && steps(&now).len() == 1, "{:?}", steps(&now));
    core.shutdown();
}

#[test]
fn several_notes_are_chosen_moved_copied_and_deleted_together() {
    let g = pattern(&[(0, note(Degree::Root, 0.9)), (2, note(Degree::Fifth, 0.9)), (8, note(Degree::Octave, 0.9))]);
    let Some(core) = with(Kind::Upright, g) else { return };
    let lane = spots::lane();
    let band = {
        let mut script = vec![Act::Shift(true)];
        // Over the first two, from above.
        script.extend(drag(Pos::new(lane.x + 30.0, lane.y + 4.0), Pos::new(lane.x + 3.4 * lane.w / 16.0, lane.bottom() - 40.0)));
        script.push(Act::Shift(false));
        script
    };
    let then = |more: &[Act]| [band.clone(), more.to_vec(), vec![Act::Wait]].concat();
    let key = |key| [Act::Key(key), Act::Wait];
    play(&core, then(&key(Key::Char('d'))));
    assert_eq!(steps(&shown(&core)), [0, 2, 4, 6, 8], "again behind them, on the next beat");
    core.undo();
    play(&core, then(&key(Key::Delete)));
    assert_eq!(steps(&shown(&core)), [8]);
    core.undo();
    play(&core, then(&[key(Key::Right), key(Key::Right), key(Key::Up)].concat()));
    let now = shown(&core);
    assert_eq!((steps(&now), now.steps[2].degree, now.steps[4].degree), (vec![2, 4, 8], Degree::Above, Degree::Sixth));
    core.undo();
    assert_eq!(shown(&core), g, "keys in a row are one step");
    // Dragged by one of them, both go.
    let from = spots::note(Kind::Upright, &g, 2).center();
    play(&core, then(&drag(from, Pos::new(from.x + 3.0 * lane.w / 16.0, from.y))));
    assert_eq!(steps(&shown(&core)), [3, 5, 8]);
    core.undo();
    play(&core, then(&[key(Key::Char('c')), key(Key::Char('a')), key(Key::Char('x')), key(Key::Char('v'))].concat()));
    assert_eq!(steps(&shown(&core)), [0, 2, 8], "all cut and put back at the start");
    core.shutdown();
}

#[test]
fn the_beats_over_the_pattern_choose_what_is_under_them() {
    let all: Vec<(usize, Step)> = (0..16).map(|i| (i, note(Degree::Root, 0.5))).collect();
    let Some(core) = with(Kind::Roots, pattern(&all)) else { return };
    let ruler = spots::ruler();
    let mut script = on(Pos::new(ruler.x + 5.5 * ruler.w / 16.0, ruler.center().y));
    script.extend([Act::Key(Key::Delete), Act::Wait]);
    play(&core, script);
    assert_eq!(steps(&shown(&core)), [0, 1, 2, 3, 8, 9, 10, 11, 12, 13, 14, 15]);
    core.shutdown();
}

#[test]
fn the_foots_line_is_drawn_and_the_foot_follows_it() {
    let Some(core) = with(Kind::Wacka, Groove::empty()) else { return };
    let wacka = factory_patches(Kind::Wacka).iter().find(|p| p.values[MOTION] == 4.0).expect("a sound with a foot");
    core.load_patch(wacka.clone());
    core.edit(|p| p.grooves[0] = pattern(&[(0, note(Degree::Root, 0.9))]));
    core.param_set(MOTION, 0.0);
    core.param_set(SLOT, 0.0);
    let before = shown(&core);
    let lane = spots::lane();
    let x = |step: f32| lane.x + (step + 0.5) * lane.w / 16.0;
    let mut script = on(spots::groove_mode(true, 2).center());
    script.extend(drag(Pos::new(x(4.0), spots::groove_level(0.0)), Pos::new(x(12.0), spots::groove_level(1.0))));
    play(&core, script);
    let now = shown(&core);
    let drawn: Vec<f32> = now.steps[4..=12].iter().map(|s| s.wah).collect();
    assert!(drawn[0] < 0.02 && drawn[8] > 0.98 && drawn.windows(2).all(|w| w[0] < w[1]), "{drawn:?}");
    assert_eq!((steps(&now), core.params.get(MOTION)), (vec![0], 4.0), "no note came of it");
    assert!(core.undo());
    assert_eq!((shown(&core), core.params.get(MOTION)), (before, 0.0), "the line and the foot's motion are one step");
    core.shutdown();
}

#[test]
fn force_is_drawn_over_all_notes_at_once() {
    let all: Vec<(usize, Step)> = (0..16).step_by(2).map(|i| (i, note(Degree::Root, 0.5))).collect();
    let g = pattern(&all);
    let Some(core) = with(Kind::Offbeat, g) else { return };
    let lane = spots::lane();
    let x = |step: f32| lane.x + (step + 0.5) * lane.w / 16.0;
    let mut script = on(spots::groove_mode(false, 1).center());
    script.extend(drag(Pos::new(x(0.0), spots::groove_level(1.0)), Pos::new(x(15.0), spots::groove_level(0.2))));
    play(&core, script);
    let forces: Vec<f32> = shown(&core).steps.iter().filter(|s| s.on).map(|s| s.velocity).collect();
    assert_eq!(forces.len(), 8);
    assert!(forces[0] > 0.95 && forces[7] < 0.35 && forces.windows(2).all(|w| w[0] >= w[1]), "{forces:?}");
    core.undo();
    assert_eq!(shown(&core), g);
    core.shutdown();
}

#[test]
fn a_pattern_from_the_shelf_is_tried_by_a_click_and_kept_by_a_drag_onto_a_letter() {
    for kind in Kind::INSTRUMENTS {
        let Some(core) = with(kind, pattern(&[(0, note(Degree::Root, 0.9))])) else { return };
        let before = core.doc();
        let ours = |g: &Groove| factory_patches(kind).iter().any(|p| p.grooves.contains(g));
        play(&core, on(spots::shelf_card(1).center()));
        let tried = core.doc().grooves[0];
        assert!(ours(&tried) && tried != before.grooves[0] && core.params.get(ON) == 1.0, "{kind:?}");
        core.undo();
        assert!(core.doc().grooves == before.grooves && core.params.get(ON) == 0.0, "{kind:?}: undo brings it back");
        play(&core, drag(spots::shelf_card(1).center(), spots::slot(5).center()));
        let now = core.doc();
        assert!(now.grooves[5] == tried && (0..GROOVES).all(|i| i == 5 || now.grooves[i] == before.grooves[i]), "{kind:?}");
        assert_eq!(core.params.get(SLOT), 0.0, "what is on show stays");
        // Dropped anywhere else it is just gone; the letter of the pattern goes the same way.
        play(&core, drag(spots::shelf_card(0).center(), spots::lane().center()));
        assert!(core.doc().grooves == now.grooves, "{kind:?}");
        play(&core, drag(spots::letter().center(), spots::slot(2).center()));
        assert!(core.doc().grooves[2] == before.grooves[0], "{kind:?}");
        core.shutdown();
    }
}

#[test]
fn the_shelf_is_searched_by_typing() {
    let Some(core) = with(Kind::Roots, Groove::empty()) else { return };
    let mut script = on(spots::shelf_search().center());
    script.extend([Act::Type("one drop".into()), Act::Wait, Act::Key(Key::Enter), Act::Wait]);
    script.extend(on(spots::shelf_card(0).center()));
    play(&core, script);
    let found = shown(&core);
    let from = factory_patches(Kind::Roots).iter().find(|p| p.grooves.contains(&found)).expect("a factory pattern");
    let words = format!("{} {} {}", found.name(), from.name, from.category).to_lowercase();
    assert!(words.contains("one") && words.contains("drop"), "{words}");
    core.shutdown();
}

#[test]
fn another_take_is_a_click_away() {
    let Some(core) = with(Kind::Offbeat, Groove::empty()) else { return };
    let seed = GROOVE.at(groove::SEED);
    core.param_set(seed, 99.0);
    let at = spots::take().center();
    play(&core, on(at));
    assert_eq!(core.params.get(seed), 1.0, "round and round");
    play(&core, vec![Act::Move(at), Act::Wheel(1.0), Act::Wait]);
    assert_eq!(core.params.get(seed), 2.0);
    core.shutdown();
}

/// Patterns nobody would draw, and all lengths and grids.
fn odd_ones() -> Vec<Groove> {
    let wild = Step {
        on: true, style: 255, velocity: f32::NAN, length: f32::INFINITY, degree: Degree::Walk, part: Part::Low, stroke: Stroke::Up, shift: i8::MIN,
        wah: f32::NAN,
    };
    let mut all = vec![Groove::empty()];
    for (len, grid) in [(1, Grid::Eighth), (2, Grid::SixteenthTriplet), (7, Grid::EighthTriplet), (32, Grid::Sixteenth), (0, Grid::Sixteenth), (255, Grid::Eighth)] {
        let mut g = Groove::empty();
        (g.len, g.grid) = (len, grid);
        g.steps = [wild; STEPS];
        all.push(g);
        g.steps = std::array::from_fn(|i| Step {
            on: true, style: (i % 12) as u8, degree: Degree::ALL[i % 14], part: Part::ALL[i % 4], length: 0.0, velocity: 0.0, shift: 12, ..wild
        });
        all.push(g);
    }
    all
}

#[test]
fn odd_patterns_do_no_harm() {
    for kind in [Kind::Wacka, Kind::Roots] {
        let Some(core) = with(kind, Groove::empty()) else { return };
        let mut tel = Telemetry::default();
        for (i, g) in odd_ones().into_iter().enumerate() {
            core.edit(|p| p.grooves[0] = g);
            core.param_set(ON, 1.0);
            // A step the pattern does not have any more.
            tel.groove = Some((0, 31));
            tel.wah = f32::NAN;
            core.store_telemetry(&tel);
            let lane = spots::lane();
            let at = |x: f32, y: f32| Pos::new(lane.x + x * lane.w, lane.y + y * lane.h);
            let mut script = on(at(0.5, 0.5));
            script.extend([Act::Move(at(0.3, 0.2)), Act::Wheel(1.0), Act::RightPress, Act::Wait, Act::Key(Key::Escape), Act::Wait]);
            if i % 3 == 0 {
                script.extend(on(spots::groove_mode(kind == Kind::Wacka, 1).center()));
                script.extend(drag(at(0.0, 0.0), at(1.0, 1.0)));
            } else {
                script.extend(drag(at(0.1, 0.9), at(1.2, -0.3)));
                script.extend([Act::Key(Key::Char('a')), Act::Key(Key::Char('d')), Act::Key(Key::Right), Act::Key(Key::Down), Act::Wait]);
            }
            play(&core, script);
        }
        core.shutdown();
    }
}
