//! The Desk page of the effect with a pretend user who does one thing per frame, and the takes of the
//! instruments in the bar over it.
//!
//! Skipped quietly where there is no display.

#[path = "common/pretend.rs"]
mod pretend;

use pretend::{click, nothing, on, play, seen, undos};
use std::sync::{Arc, Mutex};
use string_engine::params::{box_at, desk, master, rig as throw, DESK, MASTER, RIG};
use string_engine::rig::{Board, End};
use string_engine::rigs::desks;
use string_engine::{Kind, Telemetry};
use string_shell::core::{Command, Core, PresetId};
use string_shell::editor::{spots, OnDesk, Tab};
use ui_kit::window::Act;
use ui_kit::{Key, Pos};

const THROW: usize = RIG.at(throw::THROW);
const DROP: usize = DESK.at(desk::DROP);
const HOLD: usize = DESK.at(desk::HOLD);
const KICK: usize = DESK.at(desk::KICK);
const HAND: [usize; 2] = [DESK.at(desk::HAND1), DESK.at(desk::HAND2)];
const ENDS: [usize; 2] = [DESK.at(desk::INPUT), MASTER.at(master::VOLUME)];

/// The effect with the big desk of the presets, and nothing to undo; None where there is no display.
fn station() -> Option<Arc<Core>> {
    with(desks::named("Dub Station")?.board)
}

fn with(board: Board) -> Option<Arc<Core>> {
    if !seen() {
        return None;
    }
    let core = Core::with_folder(Kind::Dubwise, None);
    let mut patch = core.patch();
    patch.set_board(&board);
    core.load_patch(patch);
    // What is there to undo now is the loading.
    Some(core)
}

/// Boxes one after the other between the way in and the way out.
fn row(devices: &[&'static str]) -> Board {
    let mut b = Board::EMPTY;
    let mut from = End::Input(0);
    for (i, device) in devices.iter().enumerate() {
        let to = End::Box(b.put(device, (1.0 + i as f32, 0.5), &[]).unwrap());
        b.rig.connect(from, to, 1.0).unwrap();
        from = to;
    }
    b.rig.connect(from, End::Output, 1.0).unwrap();
    b
}

fn laid(core: &Core) -> OnDesk {
    spots::desk(&core.board().rig)
}

fn place(core: &Core, device: &str) -> usize {
    let rig = core.board().rig;
    (0..rig.boxes.len()).find(|i| rig.device(*i).is_some_and(|m| m.key == device)).unwrap()
}

fn knob(core: &Core, device: &str, key: &str) -> usize {
    let place = place(core, device);
    box_at(place, core.board().rig.device(place).unwrap().knob(key).unwrap() + 1)
}

fn drag(from: Pos, by: (f32, f32)) -> Vec<Act> {
    let mut acts = vec![Act::Move(from), Act::Press];
    acts.extend((1..=6).map(|i| Act::Move(Pos::new(from.x + by.0 * i as f32 / 6.0, from.y + by.1 * i as f32 / 6.0))));
    acts.extend([Act::Wait, Act::Release, Act::Wait]);
    acts
}

fn twice(at: Pos) -> Vec<Act> {
    vec![Act::Move(at), Act::Press, Act::Release, Act::Double, Act::Release, Act::Wait]
}

fn all(core: &Core) -> Vec<f64> {
    (0..core.params.len()).map(|i| core.params.get(i)).collect()
}

/// Undoes one step, after which everything is as it was.
#[track_caller]
fn one_step(core: &Core, before: &(Vec<f64>, Board)) {
    assert!(core.undo(), "there is something to undo");
    assert_eq!((all(core), core.board()), *before, "in one step");
}

#[test]
fn the_echo_is_pulled_sideways_for_its_time_and_up_for_its_repeats() {
    let Some(core) = station() else { return };
    let (time, again) = (knob(&core, "tape_echo", "time"), knob(&core, "tape_echo", "feedback"));
    let before = (all(&core), core.board());
    // Anywhere in the picture will do.
    let view = laid(&core).picture(place(&core, "tape_echo")).unwrap();
    let at = Pos::new(view.x + 0.6 * view.w, view.center().y);
    play(&core, Tab::Desk, drag(at, (90.0, -30.0)), nothing);
    // Knobs of boxes are 0..=1 to the host; this one has 22 steps, slowest first.
    let step = |v: f64| 21.0 * v;
    let longer = step(before.0[time]) - step(core.params.get(time));
    assert!(longer > 0.9 && (longer - longer.round()).abs() < 1e-4, "a longer note value, {longer} steps on");
    assert!(core.params.get(again) > before.0[again] + 0.05);
    one_step(&core, &before);
    play(&core, Tab::Desk, drag(at, (-60.0, 0.0)), nothing);
    assert!(core.params.get(time) > before.0[time] + 0.04, "and to the other side a shorter one");
    one_step(&core, &before);
    // Up and out of the window: as far as it goes, and no further.
    play(&core, Tab::Desk, drag(at, (4000.0, -4000.0)), nothing);
    assert_eq!(core.params.get(again), 1.0);
    one_step(&core, &before);
    core.shutdown();
}

#[test]
fn a_double_click_on_a_picture_brings_it_back_as_it_came() {
    let Some(core) = with(row(&["tape_echo"])) else { return };
    let (time, again) = (knob(&core, "tape_echo", "time"), knob(&core, "tape_echo", "feedback"));
    let came = (core.params.get(time), core.params.get(again));
    let view = laid(&core).picture(0).unwrap();
    play(&core, Tab::Desk, drag(view.center(), (120.0, -60.0)), nothing);
    assert_ne!((core.params.get(time), core.params.get(again)), came);
    play(&core, Tab::Desk, twice(view.center()), nothing);
    assert_eq!((core.params.get(time), core.params.get(again)), came);
    core.shutdown();
}

#[test]
fn the_way_into_an_echo_is_pulled_up_and_down() {
    let Some(core) = station() else { return };
    let before = (all(&core), core.board());
    let into = End::Box(place(&core, "tape_echo") as u8);
    let rig = before.1.rig;
    let cable = rig.cables.iter().position(|c| c.is_some_and(|c| c.to == into)).unwrap();
    let gain = |core: &Core| core.board().rig.cables[cable].unwrap().gain;
    let at = laid(&core).way(cable).unwrap();
    let was = gain(&core);
    play(&core, Tab::Desk, drag(at, (0.0, -60.0)), nothing);
    assert!(gain(&core) > was + 0.1, "{} from {was}", gain(&core));
    one_step(&core, &before);
    play(&core, Tab::Desk, drag(at, (0.0, 900.0)), nothing);
    assert_eq!(gain(&core), 0.0, "closed at the bottom");
    one_step(&core, &before);
    play(&core, Tab::Desk, twice(at), nothing);
    assert_eq!(gain(&core), 1.0);
    assert_eq!(core.board().rig.cables.iter().flatten().count(), rig.cables.iter().flatten().count());
    core.shutdown();
}

#[test]
fn a_pad_is_on_for_as_long_as_it_is_held_and_leaves_nothing_to_undo() {
    let Some(core) = station() else { return };
    let steps = undos(&core);
    while core.redo() {}
    for (pad, index) in [THROW, DROP, HOLD, KICK].into_iter().enumerate() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&seen);
        let at = laid(&core).pads()[pad].center();
        let script = vec![Act::Move(at), Act::Press, Act::Wait, Act::Wait, Act::Wait, Act::Release, Act::Wait, Act::Wait];
        play(&core, Tab::Desk, script, move |core, _| log.lock().unwrap().push(core.params.get(index)));
        let seen = seen.lock().unwrap();
        assert!(seen.contains(&1.0), "pad {pad} while it is held: {seen:?}");
        assert_eq!((seen[0], core.params.get(index)), (0.0, 0.0), "pad {pad} before and after");
    }
    assert_eq!(undos(&core), steps);
    core.shutdown();
}

#[test]
fn the_lock_or_a_right_click_keeps_a_pad_on_and_a_press_lets_go_of_it() {
    let Some(core) = station() else { return };
    for (pad, index) in [THROW, DROP, HOLD].into_iter().enumerate() {
        let (at, lock) = (laid(&core).pads()[pad].center(), laid(&core).locks()[pad]);
        play(&core, Tab::Desk, on(lock).to_vec(), nothing);
        assert_eq!(core.params.get(index), 1.0, "pad {pad} by its lock");
        play(&core, Tab::Desk, on(lock).to_vec(), nothing);
        assert_eq!(core.params.get(index), 0.0, "pad {pad} by its lock again");
        play(&core, Tab::Desk, vec![Act::Move(at), Act::RightPress, Act::Wait], nothing);
        assert_eq!(core.params.get(index), 1.0, "pad {pad} by a right click");
        play(&core, Tab::Desk, click(at).to_vec(), nothing);
        assert_eq!(core.params.get(index), 0.0, "pad {pad} let go of");
    }
    core.shutdown();
}

#[test]
fn a_press_on_the_springs_kicks_them_harder_further_down() {
    let Some(core) = station() else { return };
    let tank = place(&core, "spring");
    let before = (all(&core), core.board());
    let view = laid(&core).picture(tank).unwrap();
    // Above the floor with the dot on it.
    let kicks: Vec<f32> = [0.08, 0.55]
        .into_iter()
        .flat_map(|down| play(&core, Tab::Desk, click(Pos::new(view.x + 0.3 * view.w, view.y + down * view.h)).to_vec(), nothing))
        .filter_map(|c| match c {
            Command::Kick { place, strength } if usize::from(place) == tank => Some(strength),
            _ => None,
        })
        .collect();
    assert!(kicks.len() == 2 && kicks[0] > 0.2 && kicks[1] > kicks[0] + 0.2 && kicks[1] <= 1.0, "{kicks:?}");
    assert_eq!((all(&core), core.board()), before, "and nothing is turned");
    core.shutdown();
}

#[test]
fn a_finger_on_a_ribbon_is_where_the_hand_is() {
    let Some(core) = station() else { return };
    let before = (all(&core), core.board());
    for (hand, index) in HAND.into_iter().enumerate() {
        let bar = laid(&core).ribbons()[hand];
        play(&core, Tab::Desk, click(Pos::new(bar.center().x, bar.y + 4.0)).to_vec(), nothing);
        assert_eq!(core.params.get(index), 1.0, "at the top");
        one_step(&core, &before);
        play(&core, Tab::Desk, drag(bar.center(), (0.0, -20.0)), nothing);
        assert!((0.55..0.85).contains(&core.params.get(index)), "{}", core.params.get(index));
        one_step(&core, &before);
        play(&core, Tab::Desk, twice(bar.center()), nothing);
        assert_eq!(core.params.get(index), 0.0, "let go");
        while (all(&core), core.board()) != before && core.undo() {}
    }
    core.shutdown();
}

#[test]
fn a_lamp_switches_a_box_and_a_disc_does_too() {
    let Some(core) = with(row(&["squeeze", "isolator", "tape_echo", "spring", "plate", "phaser"])) else { return };
    let before = (all(&core), core.board());
    let lamp = laid(&core).lamp(2).unwrap();
    play(&core, Tab::Desk, on(lamp).to_vec(), nothing);
    assert_eq!(core.params.get(box_at(2, 0)), 0.0);
    one_step(&core, &before);
    // There is no room for a sixth picture.
    let disc = laid(&core).disc(0).expect("a disc");
    play(&core, Tab::Desk, click(disc).to_vec(), nothing);
    assert_eq!(core.params.get(box_at(0, 0)), 0.0);
    one_step(&core, &before);
    core.shutdown();
}

#[test]
fn what_comes_in_and_goes_out_is_pulled_on_its_beam() {
    let Some(core) = station() else { return };
    let before = (all(&core), core.board());
    for (end, index) in ENDS.into_iter().enumerate() {
        let at = laid(&core).handle(end, core.params.normalized(index) as f32);
        play(&core, Tab::Desk, drag(at, (0.0, 80.0)), nothing);
        assert!(core.params.get(index) < before.0[index] - 3.0, "end {end}: {}", core.params.get(index));
        play(&core, Tab::Desk, twice(Pos::new(at.x, at.y + 80.0)), nothing);
        assert_eq!(core.params.get(index), f64::from(core.params.def(index).default), "end {end}: a double click");
        while (all(&core), core.board()) != before && core.undo() {}
    }
    core.shutdown();
}

#[test]
fn an_empty_desk_leads_to_the_rig_and_its_pads_do_no_harm() {
    let Some(core) = with(row(&[])) else { return };
    // Every pad and both ribbons are pressed: nothing happens but that they say why.
    let at = laid(&core);
    let everywhere: Vec<Act> = at.pads().into_iter().chain(at.ribbons()).chain(at.ends()).flat_map(on).collect();
    play(&core, Tab::Desk, everywhere, nothing);
    assert!(core.board().rig.boxes.iter().flatten().next().is_none());
    // On the Rig page a double click on the canvas asks for a device; here it would do nothing.
    let mut script = on(at.build()).to_vec();
    let ground = Pos::new(spots::canvas().center().x, spots::canvas().y + 60.0);
    script.extend(twice(ground));
    script.extend([Act::Wait, Act::Type("spring".into()), Act::Wait, Act::Key(Key::Enter), Act::Wait, Act::Wait]);
    play(&core, Tab::Desk, script, nothing);
    assert_eq!(core.board().rig.device(0).map(|m| m.key), Some("spring"));
    core.shutdown();
}

/// Numbers as a broken host or engine might tell them.
fn nonsense(turn: usize) -> Telemetry {
    let odd = [0.0, 1.0, f32::NAN, f32::INFINITY, -4.0, 1e30][turn % 6];
    let mut tel = Telemetry { input: [odd; 2], peak: [0.5, odd], ..Telemetry::default() };
    for b in &mut tel.rig.boxes {
        (b.output, b.turn, b.seconds) = (odd, odd, odd);
    }
    tel.rig.cables.fill(odd);
    (tel.pads.hold, tel.pads.drop, tel.pads.throw) = (turn % 2 == 0, turn % 3 == 0, turn % 5 == 0);
    tel
}

#[test]
fn every_sound_is_drawn_whatever_the_engine_tells() {
    if !seen() {
        return;
    }
    let core = Core::with_folder(Kind::Dubwise, None);
    let count = string_engine::factory_patches(Kind::Dubwise).len();
    let script = vec![Act::Wait; 6 * count];
    play(&core, Tab::Desk, script, move |core, act| {
        if act % 6 == 0 {
            core.load_preset(&PresetId::Factory(act / 6 % count)).unwrap();
            [THROW, DROP, HOLD].into_iter().for_each(|i| core.params.set(i, f64::from(u8::from(act % 4 == 0))));
        }
        core.store_telemetry(&nonsense(act));
    });
    core.shutdown();
}

#[test]
fn the_rig_may_change_under_the_hand_at_any_time() {
    let Some(core) = station() else { return };
    let start = core.board();
    let at = laid(&core);
    let ways = (0..start.rig.cables.len()).filter_map(|i| at.way(i));
    let pictures = (0..3).filter_map(|i| at.picture(i)).map(|r| r.center());
    let rest = at.pads().into_iter().chain(at.ribbons()).chain(at.ends()).map(|r| r.center());
    let from: Vec<Pos> = ways.chain(pictures).chain(rest).collect();
    assert!(from.len() > 10);
    let others = [row(&[]), row(&["spring"]), row(&["phaser", "amp_fliptop", "tape_echo"]), Board::EMPTY];
    for (i, from) in from.into_iter().enumerate() {
        core.edit_rig("Start", |b| *b = start);
        let other = others[i % others.len()];
        play(&core, Tab::Desk, drag(from, (30.0, -50.0)), move |core, act| match act {
            4 => core.edit_rig("Host", |b| *b = other),
            6 => core.edit_rig("Host", |b| *b = start),
            _ => {}
        });
        for index in [THROW, DROP, HOLD, KICK] {
            assert_eq!(core.params.get(index), 0.0, "nothing hangs");
        }
    }
    core.shutdown();
}

#[test]
fn another_take_is_a_click_beside_the_name_and_stays_from_sound_to_sound() {
    if !seen() {
        return;
    }
    for kind in Kind::INSTRUMENTS {
        let core = Core::with_folder(kind, None);
        core.load_preset(&PresetId::Factory(2)).unwrap();
        let first = core.patch();
        assert_eq!(core.take(), Some(0));
        play(&core, Tab::Play, on(spots::take_of(kind, 1)).to_vec(), nothing);
        assert_eq!(core.take(), Some(1));
        assert_eq!(core.patch().name, first.name);
        assert!(core.patch().values != first.values, "{kind:?}: it sounds different");
        assert!(!core.is_modified(), "it is the factory's own");
        // On to the next sound: in the same take.
        core.next_preset();
        assert_eq!(core.take(), Some(1), "{kind:?}");
        assert!(core.undo() && core.undo());
        assert_eq!(core.patch(), first, "{kind:?}: one step each");
        core.shutdown();
    }
}
