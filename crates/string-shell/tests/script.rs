//! The editor with a pretend user who does one thing per frame, while the host does its own.
//!
//! Skipped quietly where there is no display.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use string_engine::params::{groove, hand, GROOVE, HAND, PLAY};
use string_engine::patch::{Grid, Groove, Step};
use string_engine::Kind;
use string_shell::core::{Command, Core};
use string_shell::editor::{spots, Editor, Tab, HEIGHT, WIDTH};
use string_shell::looks;
use ui_kit::window::{Act, Snapshot};
use ui_kit::{open, App, Key, Pos, Rect, Ui, WindowOptions};

const SLOT: usize = GROOVE.at(groove::SLOT);

/// Runs before each frame, with the number of the act that comes with it.
type Host = Box<dyn FnMut(&Core, usize) + Send>;

/// The real editor, with the host's turn before every frame.
struct Played {
    editor: Editor,
    core: Arc<Core>,
    frames: usize,
    host: Host,
    sent: Arc<Mutex<Vec<Command>>>,
}

impl App for Played {
    fn frame(&mut self, ui: &mut Ui) {
        self.frames += 1;
        // The first act comes with the third frame.
        if let Some(act) = self.frames.checked_sub(3) {
            (self.host)(&self.core, act);
        }
        self.editor.frame(ui);
        let mut commands = Vec::new();
        self.core.take_commands(&mut commands);
        self.sent.lock().unwrap().extend(commands);
    }

    fn poll(&mut self) -> bool {
        true
    }
}

/// Plays `script` on a page over `core`; what the audio thread was sent meanwhile.
fn play(core: &Arc<Core>, tab: Tab, script: Vec<Act>, host: impl FnMut(&Core, usize) + Send + 'static) -> Vec<Command> {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let n = COUNT.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("string-shell-script-{}-{n}.png", std::process::id()));
    let options = WindowOptions {
        title: format!("string-shell script {n}"), width: WIDTH, height: HEIGHT,
        // The window closes once the last act is played.
        snapshot: Some(Snapshot { path: path.clone(), frame: 1 }), script, ..WindowOptions::default()
    };
    let sent = Arc::new(Mutex::new(Vec::new()));
    let window = open(options, None, {
        let (core, sent) = (core.clone(), sent.clone());
        move |_| {
            let mut editor = Editor::new(core.clone(), looks::of(core.kind()));
            editor.show(tab);
            Played { editor, core, frames: 0, host: Box::new(host), sent }
        }
    });
    window.expect("a window").run_until_closed().expect("it ran");
    let _ = std::fs::remove_file(path);
    let sent = std::mem::take(&mut *sent.lock().unwrap());
    sent
}

fn nothing(_: &Core, _: usize) {}

/// Automation picks the second pattern as act `at` is played.
fn second_at(at: usize) -> impl FnMut(&Core, usize) + Send + 'static {
    move |core, act| {
        if act == at {
            core.params.set(SLOT, 1.0);
        }
    }
}

fn pattern(steps: &[usize], name: &str) -> Groove {
    let mut g = Groove::empty();
    g.set_name(name);
    for &i in steps {
        g.steps[i] = Step { on: true, velocity: 0.9, length: 0.5, ..Step::OFF };
    }
    g
}

/// Roots with two patterns, the first on show; None where there is no display.
fn two_patterns() -> Option<Arc<Core>> {
    if !cfg!(target_os = "linux") || std::env::var_os("DISPLAY").is_none_or(|d| d.is_empty()) {
        return None;
    }
    let core = Core::with_folder(Kind::Roots, None);
    core.edit(|p| {
        p.grooves[0] = pattern(&[0, 4], "First");
        p.grooves[1] = pattern(&[2, 4], "Second");
    });
    Some(core)
}

fn steps(core: &Core, slot: usize) -> Vec<usize> {
    let doc = core.doc();
    let steps = doc.grooves[slot].steps.iter().enumerate();
    steps.filter(|(_, s)| s.on).map(|(i, _)| i).collect()
}

fn names(core: &Core) -> [String; 2] {
    [0, 1].map(|i| core.doc().grooves[i].name().to_owned())
}

/// How many times something can be undone.
fn undos(core: &Core) -> usize {
    std::iter::from_fn(|| core.undo().then_some(())).count()
}

/// Step `i` in the row of the root, while a pattern like the two is on show.
fn step(i: usize) -> Pos {
    spots::cell(Kind::Roots, &pattern(&[0], ""), i, &Step::OFF).center()
}

/// The note at step `i` of such a pattern.
fn note(i: usize) -> Pos {
    spots::note(Kind::Roots, &pattern(&[i], ""), i).center()
}

/// A click in the middle of something.
fn on(rect: Rect) -> [Act; 5] {
    click(rect.center())
}

fn click(at: Pos) -> [Act; 5] {
    [Act::Move(at), Act::Press, Act::Wait, Act::Release, Act::Wait]
}

#[test]
fn a_quick_second_click_plays_the_key_again() {
    let Some(core) = two_patterns() else { return };
    let mut script = on(spots::key(Kind::Roots, 40)).to_vec();
    script.extend([Act::Double, Act::Wait, Act::Release, Act::Wait]);
    let sent = play(&core, Tab::Play, script, nothing);
    let struck = sent.iter().filter(|c| matches!(c, Command::NoteOn { key: 40, .. })).count();
    assert_eq!(struck, 2, "{sent:?}");
    core.shutdown();
}

#[test]
fn a_double_click_brings_a_slider_home() {
    let Some(core) = two_patterns() else { return };
    let place = HAND.at(hand::PLACE);
    let home = core.params.def(place).default;
    core.params.set(place, 0.2);
    let at = spots::touch(hand::PLACE).center();
    play(&core, Tab::Play, vec![Act::Move(at), Act::Double, Act::Release, Act::Wait], nothing);
    assert_eq!(core.params.get(place), home);
    core.shutdown();
}

#[test]
fn a_value_can_be_typed_over_a_slider() {
    let Some(core) = two_patterns() else { return };
    let length = HAND.at(hand::LENGTH);
    let script = |text: &str| vec![
        Act::Move(spots::touch(hand::LENGTH).center()), Act::RightPress, Act::Wait, Act::Type(text.into()), Act::Wait,
        Act::Key(Key::Enter), Act::Wait,
    ];
    play(&core, Tab::Play, script("0.4 s"), nothing);
    assert!((core.params.get(length) - 400.0).abs() < 0.01, "{}", core.params.get(length));
    play(&core, Tab::Play, script("long"), nothing);
    assert!((core.params.get(length) - 400.0).abs() < 0.01, "nonsense changes nothing");
    core.shutdown();
}

#[test]
fn every_page_opens_by_its_tab_and_a_slot_plays_its_pattern() {
    let Some(core) = two_patterns() else { return };
    // From the Play page to the pattern, where a step is taken out.
    let mut script = on(spots::tab(Tab::Rig)).to_vec();
    script.extend(on(spots::tab(Tab::Groove)));
    script.extend(on(spots::slot(1)));
    script.extend(click(note(2)));
    script.extend([Act::Double, Act::Release, Act::Wait]);
    play(&core, Tab::Play, script, nothing);
    assert_eq!([steps(&core, 0), steps(&core, 1)], [vec![0, 4], vec![4]]);
    let on_now = |core: &Core| core.params.get(GROOVE.at(groove::ON));
    assert_eq!((core.params.get(SLOT), on_now(&core)), (1.0, 1.0));
    // One click, one step to undo.
    core.undo();
    core.undo();
    assert_eq!((core.params.get(SLOT), on_now(&core)), (0.0, 0.0));
    core.redo();
    play(&core, Tab::Play, on(spots::slot(1)).to_vec(), nothing);
    assert_eq!((core.params.get(SLOT), on_now(&core)), (1.0, 0.0), "a second click goes back to playing by hand");
    core.shutdown();
}

#[test]
fn undo_and_redo_are_buttons_too() {
    let Some(core) = two_patterns() else { return };
    let style = PLAY.at(string_engine::params::play::STYLE);
    play(&core, Tab::Play, on(spots::style(4)).to_vec(), nothing);
    assert_eq!(core.params.get(style), 4.0);
    play(&core, Tab::Play, on(spots::undo(true)).to_vec(), nothing);
    assert_eq!(core.params.get(style), 0.0);
    play(&core, Tab::Rig, on(spots::undo(false)).to_vec(), nothing);
    assert_eq!(core.params.get(style), 4.0);
    core.shutdown();
}

#[test]
fn a_click_changes_the_pattern_it_began_on() {
    let Some(core) = two_patterns() else { return };
    let long = Act::Move(step(9));
    let script = vec![Act::Move(step(6)), Act::Press, Act::Wait, long, Act::Release, Act::Wait];
    play(&core, Tab::Groove, script, second_at(2));
    assert_eq!([steps(&core, 0), steps(&core, 1)], [vec![0, 4, 6], vec![2, 4]], "a note put there");
    assert!(core.doc().grooves[0].steps[6].length > 2.5, "and made longer");

    core.params.set(SLOT, 0.0);
    let (menu, clear) = spots::pattern_tools(Kind::Roots);
    let mut script = on(menu).to_vec();
    script.push(Act::Wait);
    script.extend(click(menu.center() + Pos::new(-20.0, 34.0 + 26.0 * clear as f32)));
    script.push(Act::Wait);
    play(&core, Tab::Groove, script, second_at(5));
    assert_eq!([steps(&core, 0), steps(&core, 1)], [vec![], vec![2, 4]], "all notes taken out");
    core.shutdown();
}

#[test]
fn a_drawn_line_stays_in_the_pattern_it_began_in() {
    let Some(core) = two_patterns() else { return };
    let mut script = on(spots::brush(false, 0)).to_vec();
    script.extend([Act::Move(step(6)), Act::Press]);
    script.extend((7..14).map(|i| Act::Move(step(i))));
    script.extend([Act::Release, Act::Wait]);
    play(&core, Tab::Groove, script, second_at(10));
    let all: Vec<usize> = [0, 4].into_iter().chain(6..14).collect();
    assert_eq!([steps(&core, 0), steps(&core, 1)], [all, vec![2, 4]]);
    assert_eq!(core.params.get(SLOT), 1.0, "the host's choice stands");
    core.shutdown();
}

#[test]
fn an_open_menu_is_about_the_pattern_it_was_opened_on() {
    let Some(core) = two_patterns() else { return };
    let [out, _] = spots::note_menu(Kind::Roots, &core.doc().grooves[0], 4, 0);
    let mut script = vec![Act::Move(note(4)), Act::RightPress, Act::Wait, Act::Wait];
    script.extend(on(out));
    script.push(Act::Wait);
    play(&core, Tab::Groove, script, second_at(3));
    assert_eq!([steps(&core, 0), steps(&core, 1)], [vec![0], vec![2, 4]]);

    core.params.set(SLOT, 0.0);
    assert!(core.doc().grooves.iter().all(|g| g.grid == Grid::Sixteenth));
    let mut script = on(spots::grid()).to_vec();
    script.push(Act::Wait);
    script.extend(click(spots::grid().center() + Pos::new(0.0, 30.0)));
    script.push(Act::Wait);
    play(&core, Tab::Groove, script, second_at(5));
    let grids = [0, 1].map(|i| core.doc().grooves[i].grid);
    assert!(grids[0] != Grid::Sixteenth && grids[1] == Grid::Sixteenth, "{grids:?}");
    core.shutdown();
}

#[test]
fn a_typed_name_goes_to_the_pattern_it_is_of() {
    let Some(core) = two_patterns() else { return };
    let typed = |then: &[Act]| {
        let mut script = on(spots::pattern_name()).to_vec();
        script.push(Act::Type(" x".into()));
        script.extend_from_slice(then);
        script
    };
    play(&core, Tab::Groove, typed(&[Act::Wait, Act::Key(Key::Enter), Act::Wait]), second_at(6));
    assert_eq!(names(&core), ["First x", "Second"], "automation picks another meanwhile");

    // A right click on a slider takes the keyboard to type a value.
    core.params.set(SLOT, 0.0);
    let knob = spots::ghosts().center();
    let mut away = vec![Act::Move(knob), Act::RightPress, Act::Wait, Act::Wait];
    play(&core, Tab::Groove, typed(&away), nothing);
    assert_eq!(names(&core), ["First x x", "Second"], "kept when the keyboard goes elsewhere");

    away.extend([Act::Key(Key::Escape), Act::Wait]);
    away.extend(on(spots::slot(1)));
    away.extend(on(spots::pattern_name()));
    away.extend([Act::Key(Key::Enter), Act::Wait]);
    core.undo();
    play(&core, Tab::Groove, typed(&away), nothing);
    assert_eq!(names(&core), ["First x x", "Second"], "and it does not wait for the next pattern");
    assert_eq!(core.params.get(SLOT), 1.0);

    core.params.set(SLOT, 0.0);
    play(&core, Tab::Groove, typed(&[Act::Key(Key::Escape), Act::Wait]), nothing);
    assert_eq!(names(&core), ["First x x", "Second"], "Escape leaves it as it was");
    core.shutdown();
}

#[test]
fn the_wheel_does_nothing_while_something_is_dragged() {
    let Some(core) = two_patterns() else { return };
    let mute = HAND.at(hand::MUTE);
    let at = spots::touch(hand::MUTE);
    let from = Pos::new(at.x + 20.0, at.center().y);
    let drag = |wheel: bool| {
        let mut script = vec![Act::Move(from), Act::Press];
        for i in 1..12 {
            script.push(Act::Move(Pos::new(from.x + 4.0 * i as f32, from.y)));
            if wheel && i == 4 {
                script.push(Act::Wheel(1.0));
            }
        }
        script.extend([Act::Release, Act::Wait]);
        script
    };
    let start = core.params.get(mute);
    let before = undos(&core);
    assert_eq!(before, 1, "the two patterns");
    let mut ends = Vec::new();
    for wheel in [false, true] {
        // Slowly: changes that follow each other at once would be one step anyway.
        play(&core, Tab::Play, drag(wheel), |_, act| if act == 9 { std::thread::sleep(Duration::from_millis(600)) });
        ends.push(core.params.get(mute));
        assert_ne!(ends[0], start, "it was dragged");
        assert_eq!(undos(&core), 1, "one step, with the wheel: {wheel}");
        assert_eq!(core.params.get(mute), start);
    }
    assert_eq!(ends[0], ends[1]);
    core.shutdown();
}

#[test]
fn a_turn_of_the_wheel_over_a_pattern_is_one_step() {
    let Some(core) = two_patterns() else { return };
    undos(&core);
    core.edit(|p| p.grooves[0] = pattern(&[0, 4], "First"));
    let before = core.doc().grooves[0];
    let mut script = vec![Act::Move(spots::length().center())];
    script.extend([Act::Wheel(-1.0), Act::Wheel(-1.0), Act::Wait, Act::Wheel(-1.0), Act::Wait]);
    // Fewer steps are wider ones.
    let mut shorter = before;
    shorter.len -= 3;
    script.push(Act::Move(spots::note(Kind::Roots, &shorter, 4).center()));
    script.extend([Act::Wheel(1.0), Act::Wheel(1.0), Act::Wait, Act::Wheel(1.0), Act::Wait]);
    play(&core, Tab::Groove, script, nothing);
    let after = core.doc().grooves[0];
    assert_eq!(after.len, before.len - 3);
    assert!(after.steps[4].velocity > before.steps[4].velocity + 0.05, "harder");
    assert!(core.undo());
    assert_eq!((core.doc().grooves[0].len, core.doc().grooves[0].steps), (after.len, before.steps), "the note");
    assert!(core.undo());
    assert_eq!(core.doc().grooves[0], before, "the length");
    core.shutdown();
}
