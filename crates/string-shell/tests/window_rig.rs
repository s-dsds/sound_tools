//! The Rig page with a pretend user who does one thing per frame: what one can do with boxes, cables and
//! the shelf, that each of it is one step to undo, and that odd rigs and odd users break nothing.
//!
//! Skipped quietly where there is no display.

#[path = "common/pretend.rs"]
mod pretend;

use pretend::{click, nothing, on, play, seen, undos};
use std::path::PathBuf;
use std::sync::Arc;
use string_engine::params::{box_at, play as playing, PLAY};
use string_engine::rig::{model, Board, Cable, End, Grip, Handle, BOXES};
use string_engine::rigs::named;
use string_engine::{Kind, Rig};
use string_shell::core::Core;
use string_shell::editor::{spots, Tab};
use ui_kit::window::Act;
use ui_kit::{Key, Pos};

const IN: End = End::Input(0);
const OUT: End = End::Output;

/// Strings, squeeze, amp, speakers, out; and an echo that nothing leads to.
fn board() -> Board {
    let mut b = Board::EMPTY;
    for (device, at) in [("squeeze", (2.0, 0.5)), ("amp_fliptop", (3.0, 0.5)), ("cab_bass15", (4.0, 0.5)), ("tape_echo", (3.0, 1.5))] {
        b.put(device, at, &[]).unwrap();
    }
    for (from, to) in [(IN, End::Box(0)), (End::Box(0), End::Box(1)), (End::Box(1), End::Box(2)), (End::Box(2), OUT)] {
        b.rig.connect(from, to, 1.0).unwrap();
    }
    b
}

/// Roots with that rig and nothing to undo; None where there is no display.
fn bass(board: Board) -> Option<Arc<Core>> {
    if !seen() {
        return None;
    }
    let core = Core::with_folder(Kind::Roots, None);
    core.edit_rig("Start", |b| *b = board);
    Some(core)
}

/// Undoes until the rig is as at the start; how many steps that took.
fn steps_back(core: &Core, start: &Board) -> usize {
    let mut steps = 0;
    while core.board() != *start && core.undo() {
        steps += 1;
    }
    assert_eq!(core.board(), *start, "undone to the start");
    steps
}

fn drag(way: &[Pos]) -> Vec<Act> {
    let mut acts = vec![Act::Move(way[0]), Act::Press];
    for to in way.windows(2) {
        // Not in one leap: hands are not that quick.
        acts.push(Act::Move(Pos::new(0.5 * (to[0].x + to[1].x), 0.5 * (to[0].y + to[1].y))));
        acts.push(Act::Move(to[1]));
    }
    acts.extend([Act::Wait, Act::Release, Act::Wait]);
    acts
}

fn at(core: &Core) -> string_shell::editor::Laid {
    spots::boxes(core.kind(), &core.board().rig)
}

/// What is plugged to what.
fn cables(core: &Core) -> Vec<(End, End)> {
    let mut all: Vec<(End, End)> = core.board().rig.cables.iter().flatten().map(|c| (c.from, c.to)).collect();
    all.sort_by_key(|(a, b)| (format!("{a:?}"), format!("{b:?}")));
    all
}

fn has(core: &Core, from: End, to: End) -> bool {
    core.board().rig.between(from, to).is_some()
}

fn device(core: &Core, place: usize) -> Option<&'static str> {
    core.board().rig.device(place).map(|m| m.key)
}

/// Empty canvas.
fn nowhere() -> Pos {
    let r = spots::canvas();
    Pos::new(r.x + 60.0, r.bottom() - 30.0)
}

#[test]
fn a_device_from_the_shelf_goes_into_the_cable_it_is_dropped_on() {
    let start = board();
    let Some(core) = bass(start) else { return };
    // The first pedal is the squeeze.
    let cable = start.rig.between(End::Box(1), End::Box(2)).unwrap();
    let to = at(&core).arrow(cable).unwrap();
    play(&core, Tab::Rig, drag(&[spots::device(0).center(), Pos::new(400.0, 300.0), to]), nothing);
    let new = (0..BOXES).find(|i| start.rig.boxes[*i].is_none()).unwrap();
    assert_eq!(device(&core, new), Some("squeeze"));
    let new = End::Box(new as u8);
    assert!(has(&core, End::Box(1), new) && has(&core, new, End::Box(2)) && !has(&core, End::Box(1), End::Box(2)));
    assert_eq!(steps_back(&core, &start), 1);

    // On empty ground it stands alone; back on the shelf nothing happens.
    play(&core, Tab::Rig, drag(&[spots::device(0).center(), nowhere()]), nothing);
    assert_eq!((core.board().rig.boxes.iter().flatten().count(), cables(&core).len()), (5, 4));
    assert_eq!(steps_back(&core, &start), 1);
    play(&core, Tab::Rig, drag(&[spots::device(0).center(), nowhere(), spots::device(3).center()]), nothing);
    assert_eq!(core.board(), start);
    core.shutdown();
}

#[test]
fn a_double_click_in_the_shelf_puts_a_device_in_front_of_the_output() {
    let start = board();
    let Some(core) = bass(start) else { return };
    let tile = spots::device(1).center();
    play(&core, Tab::Rig, vec![Act::Move(tile), Act::Press, Act::Release, Act::Double, Act::Release, Act::Wait], nothing);
    assert_eq!(device(&core, 4), Some("wah"));
    assert!(has(&core, End::Box(2), End::Box(4)) && has(&core, End::Box(4), OUT) && !has(&core, End::Box(2), OUT));
    assert_eq!(steps_back(&core, &start), 1);
    core.shutdown();
}

#[test]
fn cables_are_plugged_from_port_to_port_and_pulled_out_again() {
    let start = board();
    let Some(core) = bass(start) else { return };
    let laid = at(&core);
    // From the speakers into the echo; a near miss snaps.
    let (from, to) = (laid.port(End::Box(2), true).unwrap(), laid.port(End::Box(3), false).unwrap());
    play(&core, Tab::Rig, drag(&[from, Pos::new(to.x - 9.0, to.y + 9.0)]), nothing);
    assert!(has(&core, End::Box(2), End::Box(3)) && cables(&core).len() == 5);
    // Backwards from a way in: the echo comes back in front of the amp, and that is a loop.
    let (from, to) = (laid.port(End::Box(3), true).unwrap(), laid.port(End::Box(0), false).unwrap());
    play(&core, Tab::Rig, drag(&[from, to]), nothing);
    let back = core.board().rig.between(End::Box(3), End::Box(0)).unwrap();
    assert!(core.board().rig.plan().late[back]);
    assert_eq!(steps_back(&core, &start), 2);

    // The plug that is in a port comes out; let go of in the open it is gone, on another port it is moved.
    let plug = laid.port(End::Box(2), false).unwrap();
    play(&core, Tab::Rig, drag(&[plug, nowhere()]), nothing);
    assert_eq!(cables(&core).len(), 3);
    assert_eq!(steps_back(&core, &start), 1);
    play(&core, Tab::Rig, drag(&[plug, laid.port(End::Box(3), false).unwrap()]), nothing);
    assert!(has(&core, End::Box(1), End::Box(3)) && !has(&core, End::Box(1), End::Box(2)) && cables(&core).len() == 4);
    assert_eq!(steps_back(&core, &start), 1);

    // A click alone pulls nothing out.
    play(&core, Tab::Rig, click(plug).to_vec(), nothing);
    assert_eq!(core.board(), start);
    core.shutdown();
}

#[test]
fn a_cable_let_go_of_in_the_open_asks_for_a_device() {
    let start = board();
    let Some(core) = bass(start) else { return };
    let from = at(&core).port(End::Box(2), true).unwrap();
    let mut script = drag(&[from, Pos::new(from.x + 40.0, from.y + 150.0)]);
    script.extend([Act::Wait, Act::Type("wah".into()), Act::Wait, Act::Key(Key::Enter), Act::Wait, Act::Wait]);
    play(&core, Tab::Rig, script, nothing);
    assert_eq!(device(&core, 4), Some("wah"));
    assert!(has(&core, End::Box(2), End::Box(4)) && has(&core, End::Box(2), OUT));
    assert_eq!(steps_back(&core, &start), 1);
    core.shutdown();
}

#[test]
fn a_box_is_moved_put_into_a_cable_and_thrown_out() {
    let start = board();
    let Some(core) = bass(start) else { return };
    let laid = at(&core);
    // Hold it at the bottom, clear of its lamp.
    let hold = |place: u8| laid.place(place).map(|r| Pos::new(r.center().x, r.bottom() - 8.0)).unwrap();
    let echo = hold(3);
    play(&core, Tab::Rig, drag(&[echo, Pos::new(echo.x + 150.0, echo.y)]), nothing);
    let now = core.board().rig.boxes[3].unwrap();
    assert_eq!((now.x, now.y), (4.0, 1.5), "one column to the right");
    assert_eq!(steps_back(&core, &start), 1);

    // Its middle over the arrow between amp and speakers.
    let arrow = laid.arrow(start.rig.between(End::Box(1), End::Box(2)).unwrap()).unwrap();
    let middle = laid.place(3).unwrap().center();
    let to = Pos::new(echo.x + arrow.x - middle.x, echo.y + arrow.y - middle.y);
    play(&core, Tab::Rig, drag(&[echo, to]), nothing);
    assert!(has(&core, End::Box(1), End::Box(3)) && has(&core, End::Box(3), End::Box(2)), "{:?}", cables(&core));
    assert_eq!(steps_back(&core, &start), 1);

    // Off the canvas: the gap closes.
    play(&core, Tab::Rig, drag(&[hold(1), Pos::new(600.0, 560.0)]), nothing);
    assert_eq!(device(&core, 1), None);
    assert!(has(&core, End::Box(0), End::Box(2)));
    assert_eq!(steps_back(&core, &start), 1);

    // Escape leaves it where it was.
    let mut script = drag(&[hold(1), Pos::new(600.0, 560.0)]);
    let end = script.len() - 2;
    script.insert(end, Act::Key(Key::Escape));
    play(&core, Tab::Rig, script, nothing);
    assert_eq!(core.board(), start);
    core.shutdown();
}

#[test]
fn the_arrow_of_a_cable_is_its_level() {
    let start = board();
    let Some(core) = bass(start) else { return };
    let cable = start.rig.between(End::Box(1), End::Box(2)).unwrap();
    let arrow = at(&core).arrow(cable).unwrap();
    let gain = |core: &Core| core.board().rig.cables[cable].unwrap().gain;
    play(&core, Tab::Rig, drag(&[arrow, Pos::new(arrow.x, arrow.y + 42.5)]), nothing);
    assert!((gain(&core) - 0.5).abs() < 0.01, "{}", gain(&core));
    assert_eq!(steps_back(&core, &start), 1);
    play(&core, Tab::Rig, vec![Act::Move(arrow), Act::Wheel(-1.0), Act::Wheel(-1.0), Act::Wait], nothing);
    assert!((gain(&core) - 0.9).abs() < 0.001, "{}", gain(&core));
    play(&core, Tab::Rig, vec![Act::Move(arrow), Act::Double, Act::Release, Act::Wait], nothing);
    assert_eq!(gain(&core), 1.0);
    core.undo();
    assert!((gain(&core) - 0.9).abs() < 0.001, "the double click taken back");
    assert_eq!(steps_back(&core, &start), 1, "a turn of the wheel is one step");
    core.shutdown();
}

#[test]
fn the_lamp_of_a_box_is_its_switch() {
    let Some(core) = bass(board()) else { return };
    let lamp = at(&core).lamp(1).unwrap();
    let before = undos(&core);
    core.redo();
    play(&core, Tab::Rig, on(lamp).to_vec(), nothing);
    assert_eq!(core.params.get(box_at(1, 0)), 0.0);
    play(&core, Tab::Rig, on(lamp).to_vec(), nothing);
    assert_eq!(core.params.get(box_at(1, 0)), 1.0);
    assert_eq!(undos(&core), before + 2);
    core.shutdown();
}

#[test]
fn a_double_click_opens_a_list_to_find_a_device_in() {
    let start = board();
    let Some(core) = bass(start) else { return };
    let find = |at: Pos, text: &str, then: Key| {
        let mut script = vec![Act::Move(at), Act::Press, Act::Release, Act::Double, Act::Release, Act::Wait];
        script.extend([Act::Type(text.into()), Act::Wait, Act::Key(then), Act::Wait, Act::Wait]);
        script
    };
    play(&core, Tab::Rig, find(nowhere(), "plate", Key::Enter), nothing);
    assert_eq!((device(&core, 4), cables(&core).len()), (Some("plate"), 4));
    assert_eq!(steps_back(&core, &start), 1);
    play(&core, Tab::Rig, find(nowhere(), "plate", Key::Escape), nothing);
    assert_eq!(core.board(), start);

    // On a cable beside its arrow, it goes in between.
    let laid = at(&core);
    let cable = start.rig.between(End::Box(2), OUT).unwrap();
    let (a, b) = (laid.port(End::Box(2), true).unwrap(), laid.arrow(cable).unwrap());
    play(&core, Tab::Rig, find(Pos::new(0.5 * (a.x + b.x), a.y), "plate", Key::Enter), nothing);
    assert!(has(&core, End::Box(2), End::Box(4)) && has(&core, End::Box(4), OUT), "{:?}", cables(&core));
    assert_eq!(steps_back(&core, &start), 1);

    // Another speaker in the place of this one: the list stays open, so one can try some more.
    let mut script = on(laid.place(2).unwrap()).to_vec();
    script.extend(on(spots::exchange()));
    script.extend([Act::Type("scoop".into()), Act::Wait, Act::Key(Key::Enter), Act::Wait, Act::Wait]);
    play(&core, Tab::Rig, script, nothing);
    assert_eq!(device(&core, 2), Some("cab_scoop18"));
    assert_eq!(cables(&core).len(), 4, "with its cables");
    assert_eq!(steps_back(&core, &start), 1);
    core.shutdown();
}

#[test]
fn the_keys_do_what_they_do_everywhere() {
    let start = board();
    let Some(core) = bass(start) else { return };
    let choose = on(at(&core).place(1).unwrap()).to_vec();
    let with = |keys: &[Act]| choose.iter().cloned().chain(keys.iter().cloned()).chain([Act::Wait]).collect::<Vec<_>>();
    let ctrl = |letter: char| [Act::Ctrl(true), Act::Key(Key::Char(letter)), Act::Ctrl(false), Act::Wait];
    let boxes = |core: &Core| core.board().rig.boxes.iter().flatten().count();

    play(&core, Tab::Rig, with(&[Act::Key(Key::Delete)]), nothing);
    assert!(device(&core, 1).is_none() && has(&core, End::Box(0), End::Box(2)));
    assert_eq!(steps_back(&core, &start), 1);
    play(&core, Tab::Rig, with(&ctrl('d')), nothing);
    assert_eq!((boxes(&core), device(&core, 4)), (5, Some("amp_fliptop")));
    assert_eq!(steps_back(&core, &start), 1);
    let twice: Vec<Act> = ctrl('c').into_iter().chain(ctrl('v')).chain(ctrl('v')).collect();
    play(&core, Tab::Rig, with(&twice), nothing);
    assert_eq!(boxes(&core), 6);
    assert_eq!(steps_back(&core, &start), 2);
    play(&core, Tab::Rig, with(&[Act::Key(Key::Down), Act::Key(Key::Down)]), nothing);
    assert_eq!(core.board().rig.boxes[1].unwrap().y, start.rig.boxes[1].unwrap().y + 1.0);
    assert_eq!(steps_back(&core, &start), 1, "a run of arrow keys is one step");
    let all: Vec<Act> = ctrl('a').into_iter().chain([Act::Key(Key::Delete)]).collect();
    play(&core, Tab::Rig, with(&all), nothing);
    assert_eq!((boxes(&core), cables(&core)), (0, vec![(IN, OUT)]), "never silent");
    assert_eq!(steps_back(&core, &start), 1);
    core.shutdown();
}

#[test]
fn several_boxes_are_chosen_with_a_frame_or_with_shift_and_go_together() {
    let mut three = board();
    three.rig.remove(3);
    let Some(core) = bass(three) else { return };
    let start = core.board();
    let laid = at(&core);
    let (a, b) = (laid.place(0).unwrap(), laid.place(1).unwrap());
    let hold = Pos::new(b.center().x, b.bottom() - 8.0);
    let mut framed = drag(&[Pos::new(a.x - 12.0, a.y - 12.0), Pos::new(b.right() + 8.0, b.bottom() + 8.0)]);
    framed.extend(drag(&[hold, Pos::new(hold.x, hold.y + 113.0)]));
    let mut shifted = on(a).to_vec();
    shifted.push(Act::Shift(true));
    shifted.extend(on(b));
    shifted.push(Act::Shift(false));
    shifted.extend(drag(&[hold, Pos::new(hold.x, hold.y + 113.0)]));
    for script in [framed, shifted] {
        play(&core, Tab::Rig, script, nothing);
        for i in [0, 1] {
            let (now, then) = (core.board().rig.boxes[i].unwrap(), start.rig.boxes[i].unwrap());
            assert_eq!((now.x, now.y), (then.x, then.y + 1.0), "box {i}");
        }
        assert_eq!(core.board().rig.boxes[2], start.rig.boxes[2]);
        assert_eq!(steps_back(&core, &start), 1);
    }
    core.shutdown();
}

#[test]
fn the_handle_of_the_wheel_is_dragged_onto_what_it_moves() {
    let start = board();
    let Some(core) = bass(start) else { return };
    let wheel = PLAY.at(playing::WHEEL);
    let before = core.params.get(wheel);
    let rig = (playing::TARGETS.len() - 1) as f64;
    assert_ne!(before, rig);
    let mut script = on(at(&core).place(1).unwrap()).to_vec();
    script.extend(drag(&[spots::grip(0, false).center(), Pos::new(900.0, 540.0), spots::box_knob(1).center()]));
    play(&core, Tab::Rig, script, nothing);
    let on = core.board().rig.hands[0].map(|grip| grip.on);
    assert_eq!(on, Some(Handle::Knob { place: 1, knob: 1 }));
    assert_eq!(core.params.get(wheel), rig, "and it moves that from now on");
    assert_eq!(steps_back(&core, &start), 1);
    assert_eq!(core.params.get(wheel), before, "undone with it");

    let cable = start.rig.between(End::Box(1), End::Box(2)).unwrap();
    let arrow = at(&core).arrow(cable).unwrap();
    play(&core, Tab::Rig, drag(&[spots::grip(1, false).center(), Pos::new(900.0, 400.0), arrow]), nothing);
    assert_eq!(core.board().rig.hands[1], Some(Grip { on: Handle::Cable(cable as u8), to: 0.0 }));
    assert_eq!(steps_back(&core, &start), 1);
    core.shutdown();
}

#[test]
fn the_large_picture_is_dragged_and_turns_the_knobs() {
    let start = board();
    let Some(core) = bass(start) else { return };
    // The tone of the amp: bass is the first dot of the right half.
    let knob = |key: &str| box_at(1, model(start.rig.boxes[1].unwrap().device).unwrap().knob(key).unwrap() + 1);
    let room = spots::picture();
    let steps = undos(&core);
    core.redo();
    let mut script = on(at(&core).place(1).unwrap()).to_vec();
    // The dot of the drive is on the curve at the left: from there up to the right.
    let left = Pos::new(room.x + 0.2 * room.w, room.center().y);
    script.extend(drag(&[left, Pos::new(left.x - 60.0, left.y - 30.0)]));
    let before = core.params.get(knob("drive"));
    play(&core, Tab::Rig, script, nothing);
    assert_ne!(core.params.get(knob("drive")), before);
    assert_eq!(undos(&core), steps + 1, "one step");
    core.shutdown();
}

#[test]
fn an_echo_in_an_instrument_still_works_and_can_go_but_the_shelf_has_no_other() {
    let start = board();
    let Some(core) = bass(start) else { return };
    // Its lamp, and then out of the window with it.
    let lamp = at(&core).lamp(3).unwrap();
    play(&core, Tab::Rig, on(lamp).to_vec(), nothing);
    assert_eq!(core.params.get(box_at(3, 0)), 0.0);
    assert!(core.undo());
    let hold = at(&core).place(3).map(|r| Pos::new(r.x + 20.0, r.bottom() - 10.0)).unwrap();
    play(&core, Tab::Rig, drag(&[hold, spots::device(3).center()]), nothing);
    assert_eq!(device(&core, 3), None);
    assert_eq!(steps_back(&core, &start), 1);
    // Nothing is found under its name: Enter takes nothing.
    let mut script = drag(&[at(&core).port(End::Box(2), true).unwrap(), nowhere()]);
    script.extend([Act::Wait, Act::Type("tape echo".into()), Act::Wait, Act::Key(Key::Enter), Act::Wait, Act::Wait]);
    play(&core, Tab::Rig, script, nothing);
    assert_eq!(core.board(), start);
    core.shutdown();
}

#[test]
fn a_whole_rig_is_tried_on_with_a_click_and_undo_brings_the_old_one_back() {
    let start = board();
    let Some(core) = bass(start) else { return };
    // The first row is a heading.
    play(&core, Tab::Rig, on(spots::whole_rig(1)).to_vec(), nothing);
    let name = core.board().rig.name;
    let shop = named(name.as_str()).expect("one of the shop's");
    assert!(shop.fits.kind(Kind::Roots));
    assert_eq!(core.board(), shop.board);
    assert_eq!(steps_back(&core, &start), 1);
    // And the button that tidies up.
    core.edit_rig("Heap", |b| b.rig.boxes.iter_mut().flatten().enumerate().for_each(|(i, b)| b.x += 0.5 * i as f32));
    play(&core, Tab::Rig, on(spots::tidy()).to_vec(), nothing);
    let mut tidied = start.rig;
    string_engine::rig::tidy::tidy(&mut tidied);
    assert_eq!(core.board().rig, tidied);
    core.shutdown();
}

/// A folder of its own for a test, taken away again at the end.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("string-shell-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_rig_is_saved_listed_tried_and_deleted() {
    if !seen() {
        return;
    }
    let folder = Folder::new("rig-page");
    let core = Core::with_folder(Kind::Roots, Some(folder.0.clone()));
    core.edit_rig("Start", |b| *b = board());
    let mut script = on(spots::save_rig()).to_vec();
    script.extend([Act::Type("My yard".into()), Act::Wait, Act::Key(Key::Enter), Act::Wait, Act::Wait]);
    play(&core, Tab::Rig, script, nothing);
    let own = core.own_rigs();
    assert_eq!(own.iter().map(|rig| rig.name.as_str()).collect::<Vec<_>>(), ["My yard"]);
    assert_eq!(core.board().rig.name.as_str(), "My yard");

    // Under "Your own" at the top of the list: a click brings it back.
    core.edit_rig("Away", |b| *b = Board::EMPTY);
    let row = spots::whole_rig(1);
    play(&core, Tab::Rig, on(row).to_vec(), nothing);
    assert_eq!(core.board().rig.boxes, board().rig.boxes);
    // The cross asks once.
    let cross = Pos::new(row.right() - 11.0, row.center().y);
    play(&core, Tab::Rig, click(cross).to_vec(), nothing);
    assert_eq!(core.own_rigs().len(), 1);
    play(&core, Tab::Rig, [click(cross), click(cross)].concat(), nothing);
    assert!(core.own_rigs().is_empty() && !own[0].path.exists());
    core.shutdown();
}

#[test]
fn the_rig_may_change_under_the_hand_at_any_time() {
    let start = board();
    let Some(core) = bass(start) else { return };
    let laid = at(&core);
    let port = laid.port(End::Box(2), true).unwrap();
    let place = laid.place(1).map(|r| Pos::new(r.center().x, r.bottom() - 8.0)).unwrap();
    let arrow = laid.arrow(1).unwrap();
    let far = Pos::new(700.0, 330.0);
    for from in [port, place, arrow, spots::device(2).center(), spots::grip(0, false).center(), nowhere()] {
        for when in [2, 3, 5] {
            core.edit_rig("Start", |b| *b = start);
            // The boxes go, and later come others.
            let host = move |core: &Core, act: usize| match act {
                n if n == when => core.edit_rig("Host", |b| *b = Board::EMPTY),
                n if n == when + 2 => core.edit_rig("Host", |b| *b = named("Big Scoop").unwrap().board),
                _ => {}
            };
            play(&core, Tab::Rig, drag(&[from, far, Pos::new(far.x + 90.0, far.y - 200.0)]), host);
        }
    }
    core.shutdown();
}

/// Numbers that look like chance and are the same every time.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % sides as u64) as usize
    }
}

#[test]
fn no_rig_and_no_user_is_too_odd() {
    if !seen() {
        return;
    }
    // One on a heap, one far away and with numbers that are none, one full to the last cable.
    let mut heap = board();
    heap.rig.boxes.iter_mut().flatten().for_each(|b| (b.x, b.y) = (0.0, 0.0));
    let mut far = board();
    far.rig.boxes.iter_mut().flatten().for_each(|b| (b.x, b.y) = (f32::NAN, 1e30));
    far.rig.cables[0] = Some(Cable { from: End::Box(11), to: End::Input(7), gain: f32::NAN });
    far.knobs[0] = [f32::INFINITY; 9];
    let mut full = Board::EMPTY;
    for i in 0..BOXES {
        full.put(["tape_echo", "isolator", "wah"][i % 3], (i as f32 % 6.0, (i / 6) as f32), &[]);
    }
    for i in 0..24u8 {
        full.rig.connect(End::Box(i % 12), if i % 5 == 0 { OUT } else { End::Box((i * 7 + 1) % 12) }, 1.0);
    }
    let area = spots::canvas();
    for (nth, odd) in [heap, far, full, Board { rig: Rig::EMPTY, ..Board::EMPTY }].into_iter().enumerate() {
        let core = Core::with_folder(Kind::INSTRUMENTS[nth], None);
        core.edit_rig("Odd", |b| *b = odd);
        let mut dice = Dice(0x9e37_79b9 + nth as u64);
        let mut script = Vec::new();
        for _ in 0..260 {
            // Mostly on the canvas, but anywhere on the page.
            let on_canvas = dice.roll(3) > 0;
            let (x, y, w, h) = if on_canvas { (area.x, area.y, area.w, area.h) } else { (0.0, 52.0, 1240.0, 580.0) };
            let to = Pos::new(x + w * 0.001 * dice.roll(1000) as f32, y + h * 0.001 * dice.roll(1000) as f32);
            script.push(match dice.roll(22) {
                0..=7 => Act::Move(to),
                8..=11 => Act::Press,
                12..=15 => Act::Release,
                16 => Act::Double,
                17 => Act::RightPress,
                18 => Act::Wheel(dice.roll(9) as f32 - 4.0),
                19 => Act::Key([Key::Delete, Key::Escape, Key::Enter, Key::Left, Key::Down, Key::Up][dice.roll(6)]),
                20 => Act::Shift(dice.roll(2) == 0),
                _ => Act::Middle(dice.roll(2) == 0),
            });
        }
        play(&core, Tab::Rig, script, nothing);
        let board = core.board();
        assert_eq!(board, board.sanitized(), "what is left is a rig that can be played");
        core.shutdown();
    }
}
