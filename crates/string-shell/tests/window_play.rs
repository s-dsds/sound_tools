//! The Play page with a pretend user: what is dragged on the stage and in the pictures, and notes played
//! on the strings of the picture.
//!
//! Skipped quietly where there is no display, or one that never shows anything.

mod common;
#[path = "common/pretend.rs"]
mod pretend;

use clack_extensions::gui::{GuiApiType, GuiConfiguration, PluginGui};
use clack_host::events::io::EventBuffer;
use common::{peak, Rig};
use pretend::{click, nothing, seen, undos};
use std::ffi::CString;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use string_engine::params::{chord, hand, master, pickup, play, strings, CHORD, HAND, MASTER, PICKUP, PLAY, STRINGS};
use string_engine::{Engine, Kind, Patch};
use string_shell::core::{Command, Core};
use string_shell::editor::{spots, Tab, WIDTH};
use ui_kit::window::Act;
use ui_kit::{Pos, Rect};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ButtonPressEvent, ConnectionExt, EventMask, ImageFormat, KeyButMask, Motion, MotionNotifyEvent, Window, BUTTON_PRESS_EVENT,
    BUTTON_RELEASE_EVENT, MOTION_NOTIFY_EVENT,
};
use x11rb::rust_connection::RustConnection;

/// The tests take turns: a window under another one is not drawn, and gets the real pointer when that one goes.
fn one_window() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    TURN.lock().unwrap_or_else(|e| e.into_inner())
}

// ---- One act for each frame.

/// Plays `script` on the Play page; the keys that went down (true) and up meanwhile, in their order.
fn act(core: &Arc<Core>, script: Vec<Act>, host: impl FnMut(&Core, usize) + Send + 'static) -> Vec<(u8, bool)> {
    let keys = pretend::play(core, Tab::Play, script, host).into_iter().filter_map(|c| match c {
        Command::NoteOn { key, .. } => Some((key, true)),
        Command::NoteOff(key) => Some((key, false)),
        _ => None,
    });
    keys.collect()
}

/// A drag in eight steps.
fn drag(from: Pos, by: Pos) -> Vec<Act> {
    let mut script = vec![Act::Move(from), Act::Wait, Act::Press];
    script.extend((1..=8).map(|i| Act::Move(Pos::new(from.x + by.x * i as f32 / 8.0, from.y + by.y * i as f32 / 8.0))));
    script.extend([Act::Release, Act::Wait]);
    script
}

fn new(kind: Kind, values: &[(usize, f64)]) -> Arc<Core> {
    let core = Core::with_folder(kind, None);
    values.iter().for_each(|(index, value)| core.params.set(*index, *value));
    core
}

/// Drags a handle, which changes `index` upward (or down) and nothing outside of `also`, in one step to undo.
#[track_caller]
fn drags(core: &Arc<Core>, what: Rect, by: (f32, f32), index: usize, up: bool, also: &[usize]) {
    let all = |core: &Core| (0..core.params.len()).map(|i| core.params.normalized(i)).collect::<Vec<_>>();
    let name = format!("{} {}", core.kind().name(), core.params.def(index).name);
    let before = all(core);
    act(core, drag(what.center(), Pos::new(by.0, by.1)), nothing);
    let after = all(core);
    let moved = after[index] - before[index];
    assert!(if up { moved > 0.04 } else { moved < -0.04 }, "{name}: moved by {moved}");
    for i in (0..after.len()).filter(|i| *i != index && !also.contains(i)) {
        assert_eq!(before[i], after[i], "{name} moves {} too", core.params.def(i).name);
    }
    assert_eq!(undos(core), 1, "{name}: one step");
    assert_eq!(all(core), before, "{name}: undone");
}

const PLACE: usize = HAND.at(hand::PLACE);
const HARD: usize = HAND.at(hand::HARD);
const MUTE: usize = HAND.at(hand::MUTE);
const NECK: usize = PLAY.at(play::NECK);

#[test]
fn what_strikes_the_strings_is_dragged_along_them_for_the_place_and_across_for_what_it_is() {
    if !seen() { return }
    let _alone = one_window();
    for kind in Kind::INSTRUMENTS {
        let core = new(kind, &[(PLACE, 0.4), (HARD, 0.5)]);
        let at = spots::hand(kind, 0.4, 0.5);
        drags(&core, at, (70.0, 0.0), PLACE, true, &[HARD]);
        drags(&core, at, (-70.0, 0.0), PLACE, false, &[HARD]);
        drags(&core, at, (0.0, -24.0), HARD, true, &[]);
        core.shutdown();
    }
}

#[test]
fn the_palm_is_pulled_in_from_the_bridge() {
    if !seen() { return }
    let _alone = one_window();
    for kind in Kind::INSTRUMENTS {
        let core = new(kind, &[(MUTE, 0.0)]);
        drags(&core, spots::palm(kind, 0.0), (-150.0, 0.0), MUTE, true, &[]);
        core.shutdown();
    }
}

#[test]
fn the_frame_on_the_neck_goes_with_the_pointer_and_off_the_end_of_it_the_hand_is_free() {
    if !seen() { return }
    let _alone = one_window();
    for kind in Kind::INSTRUMENTS {
        let core = new(kind, &[(NECK, 5.0)]);
        drags(&core, spots::neck(kind, 5), (150.0, 0.0), NECK, true, &[]);
        act(&core, drag(spots::neck(kind, 5).center(), Pos::new(-420.0, 0.0)), nothing);
        assert_eq!(core.params.get(NECK), 0.0, "{}", kind.name());
        core.shutdown();
    }
}

#[test]
fn a_click_chooses_a_pickup() {
    if !seen() { return }
    let _alone = one_window();
    for kind in [Kind::Wacka, Kind::Offbeat, Kind::Roots] {
        let select = PICKUP.at(pickup::SELECT);
        let core = new(kind, &[]);
        // Two that are heard together have no name of their own.
        let single = (0..kind.pickup_names().len()).filter_map(|i| Some((i, spots::pickup(kind, i)?)));
        let single: Vec<_> = single.collect();
        assert!(single.len() > 2);
        for (entry, name) in single {
            core.params.set(select, if entry == 0 { 1.0 } else { 0.0 });
            act(&core, click(name.center()).to_vec(), nothing);
            assert_eq!(core.params.get(select), entry as f64, "{}", kind.name());
            assert_eq!(undos(&core), 1);
        }
        core.shutdown();
    }
}

#[test]
fn a_click_chooses_the_right_hand_of_the_bass() {
    if !seen() { return }
    let _alone = one_window();
    let core = new(Kind::Roots, &[]);
    let hand = PLAY.at(play::HAND);
    for i in [1, 0] {
        act(&core, click(spots::right_hand(i).center()).to_vec(), nothing);
        assert_eq!(core.params.get(hand), i as f64);
        assert_eq!(undos(&core), 1);
        core.params.set(hand, i as f64);
    }
    core.shutdown();
}

#[test]
fn every_handle_in_the_pictures_moves_its_parameter() {
    if !seen() { return }
    let _alone = one_window();
    let [bright, sustain, growl] = [strings::BRIGHT, strings::SUSTAIN, strings::ACTION].map(|i| STRINGS.at(i));
    let [soft, hard] = [play::SOFT, play::HARD].map(|i| PLAY.at(i));
    for kind in Kind::INSTRUMENTS {
        let core = new(kind, &[(bright, 0.5), (sustain, 0.5), (growl, 0.5)]);
        let at = |i: usize| core.params.normalized(i) as f32;
        let fresh = spots::strings(0.5, 0.5);
        drags(&core, fresh, (60.0, 0.0), bright, true, &[]);
        drags(&core, fresh, (0.0, 25.0), sustain, false, &[]);
        drags(&core, spots::growl(0.5), (0.0, 8.0), growl, true, &[]);
        drags(&core, spots::border(at(soft)), (50.0, 0.0), soft, true, &[]);
        drags(&core, spots::border(at(hard)), (-50.0, 0.0), hard, false, &[]);
        if kind.is_guitar() {
            let time = CHORD.at(chord::STRUM);
            drags(&core, spots::strum(at(time)), (60.0, 0.0), time, true, &[]);
        } else {
            let release = HAND.at(hand::RELEASE);
            drags(&core, spots::release(at(release)), (30.0, 0.0), release, true, &[]);
        }
        if kind == Kind::Roots {
            let weight = MASTER.at(master::WEIGHT);
            drags(&core, spots::weight(at(weight)), (0.0, -20.0), weight, true, &[]);
        }
        core.shutdown();
    }
}

#[test]
fn a_click_on_a_string_plays_what_a_finger_there_would() {
    if !seen() { return }
    let _alone = one_window();
    for kind in [Kind::Roots, Kind::Offbeat, Kind::Wacka] {
        let core = new(kind, &[]);
        let last = kind.tuning().len() - 1;
        for (string, fret) in [(0, 3), (last, 9)] {
            let key = kind.tuning()[string] + fret;
            let keys = act(&core, click(spots::fret(kind, string, fret).center()).to_vec(), nothing);
            assert_eq!(keys, [(key, true), (key, false)], "{} string {string} fret {fret}", kind.name());
        }
        assert_eq!(undos(&core), 0, "a note is nothing to undo");
        core.shutdown();
    }
}

/// Plays `script` on the Play page to a real player, in its time; the strings held after every block, each with
/// its fret. After every block and not every frame: a busy machine draws fewer frames than a chop is long.
fn held(kind: Kind, values: &[(usize, f64)], script: Vec<Act>) -> Vec<Vec<(usize, u8)>> {
    let core = new(kind, values);
    let blocks = Arc::new(Mutex::new(Vec::new()));
    let mut engine = Engine::new(kind, 48_000.0, 256);
    engine.set_values(&std::array::from_fn(|i| if i < core.params.len() { core.params.get(i) as f32 } else { 0.0 }));
    // The time a frame begins, as the window counts it, is the player's too.
    let (begun, now) = (Instant::now(), Arc::new(AtomicU64::new(0)));
    let (seen, clock, mut played) = (Arc::clone(&blocks), Arc::clone(&now), 0);
    let host = move |_: &Core, _| {
        std::thread::sleep(Duration::from_millis(8));
        now.store(begun.elapsed().as_millis() as u64, Ordering::Relaxed);
    };
    pretend::play_to(&core, Tab::Play, script, host, move |core, sent| {
        for command in sent {
            match command {
                Command::NoteOn { key, velocity, string: Some(string) } => engine.note_on_string(key, velocity, string),
                Command::NoteOn { key, velocity, .. } => engine.note_on(key, velocity),
                Command::NoteOff(key) => engine.note_off(key),
                _ => {}
            }
        }
        let due = clock.load(Ordering::Relaxed) * 48 / 256;
        for _ in played..due {
            engine.process(&mut [0.0; 256], &mut [0.0; 256]);
            let strings = engine.telemetry().strings;
            let strings = strings.iter().enumerate().filter(|(_, s)| s.held);
            seen.lock().unwrap().push(strings.map(|(i, s)| (i, s.fret.round() as u8)).collect());
        }
        played = due;
        core.store_telemetry(&engine.telemetry());
    });
    core.shutdown();
    let mut blocks = std::mem::take(&mut *blocks.lock().unwrap());
    blocks.retain(|held: &Vec<_>| !held.is_empty());
    blocks.dedup();
    blocks
}

#[test]
fn the_string_that_is_clicked_is_the_one_that_is_held_wherever_else_the_key_could_be() {
    if !seen() { return }
    let _alone = one_window();
    for kind in Kind::INSTRUMENTS {
        let tuning = kind.tuning();
        for string in 0..2 {
            // The same key on two strings: at the fifth fret of the higher one and further up the lower one.
            let fret = tuning[1] + 5 - tuning[string];
            let frames = held(kind, &[], click(spots::fret(kind, string, fret).center()).to_vec());
            assert!(!frames.is_empty(), "{}: nothing is held", kind.name());
            assert!(frames.iter().all(|held| *held == [(string, fret)]), "{} {string} {fret}: {frames:?}", kind.name());
        }
    }
}

#[test]
fn a_finger_that_slides_fast_stays_on_its_string_and_gets_there() {
    if !seen() { return }
    let _alone = one_window();
    // Without a legato as well, with which two keys of a guitar are a chord.
    for (kind, legato) in Kind::INSTRUMENTS.into_iter().flat_map(|kind| [(kind, 0.0), (kind, 3.0)]) {
        let [from, to] = [6, 9].map(|fret| spots::fret(kind, 0, fret).center());
        let mut script = drag(from, to - from);
        let up = script.len() - 2;
        script.splice(up..up, vec![Act::Wait; 40]);
        let frames = held(kind, &[(PLAY.at(play::LEGATO), legato)], script);
        let what = format!("{} {legato}: {frames:?}", kind.name());
        assert!(frames.iter().all(|held| held.len() == 1 && held[0].0 == 0), "{what}");
        assert_eq!((frames.first(), frames.last()), (Some(&vec![(0, 6)]), Some(&vec![(0, 9)])), "{what}");
    }
}

#[test]
fn along_a_string_the_note_slides() {
    if !seen() { return }
    let _alone = one_window();
    let core = new(Kind::Roots, &[]);
    let [from, to] = [3, 5].map(|fret| spots::fret(Kind::Roots, 1, fret).center());
    let keys = act(&core, drag(from, to - from), nothing);
    let struck: Vec<u8> = keys.iter().filter(|k| k.1).map(|k| k.0).collect();
    assert_eq!(struck, [36, 37, 38], "{keys:?}");
    assert_eq!(keys.last(), Some(&(38, false)));
    core.shutdown();
}

#[test]
fn across_the_strings_a_guitar_is_strummed_and_a_bass_goes_from_string_to_string() {
    if !seen() { return }
    let _alone = one_window();
    let across = |kind: Kind| {
        let strings = kind.tuning().len();
        let mut script = vec![Act::Move(spots::over_body(kind, 0).center()), Act::Press];
        script.extend((1..strings).map(|i| Act::Move(spots::over_body(kind, i).center())));
        script.extend([Act::Release, Act::Wait]);
        script
    };
    let down = |keys: &[(u8, bool)]| {
        let mut held: Vec<u8> = Vec::new();
        let mut most = 0;
        for (key, on) in keys {
            if *on { held.push(*key) } else { held.retain(|k| k != key) }
            most = most.max(held.len());
        }
        assert!(held.is_empty(), "left down: {held:?}");
        most
    };
    let core = new(Kind::Wacka, &[]);
    let keys = act(&core, across(Kind::Wacka), nothing);
    assert_eq!(down(&keys), 6, "the whole chord at once: {keys:?}");
    core.shutdown();
    let core = new(Kind::Roots, &[]);
    let keys = act(&core, across(Kind::Roots), nothing);
    let struck: Vec<u8> = keys.iter().filter(|k| k.1).map(|k| k.0).collect();
    assert_eq!((struck.as_slice(), down(&keys)), (Kind::Roots.tuning(), 1), "one after the other: {keys:?}");
    core.shutdown();
}

#[test]
fn every_style_is_drawn_whatever_the_parameters_say() {
    if !seen() { return }
    let _alone = one_window();
    for kind in Kind::INSTRUMENTS {
        let core = new(kind, &[]);
        // Each style with everything at one end, then at the other.
        let ends = move |core: &Core, act: usize| {
            for i in (0..core.params.len()).filter(|i| *i != PLAY.at(play::STYLE)) {
                core.params.set_normalized(i, (act % 2) as f64);
            }
            core.params.set(PLAY.at(play::STYLE), (act / 2) as f64);
        };
        act(&core, vec![Act::Wait; 24], ends);
        core.shutdown();
    }
}

// ---- The window of the plugin, with a pretend mouse, and what is heard.

/// Finds the deepest window titled `title`: the window manager's frame carries the title too.
fn find_window(conn: &RustConnection, parent: Window, title: &[u8], depth: u32) -> Option<(u32, Window)> {
    let children = conn.query_tree(parent).ok()?.reply().ok()?.children;
    let deeper = children.into_iter().filter_map(|c| find_window(conn, c, title, depth + 1)).max_by_key(|m| m.0);
    deeper.or_else(|| {
        let name = conn.get_property(false, parent, AtomEnum::WM_NAME, AtomEnum::ANY, 0, 256).ok()?.reply().ok()?;
        (name.value == title).then_some((depth, parent))
    })
}

struct Mouse {
    conn: RustConnection,
    root: Window,
    window: Window,
    scale: f32,
}

impl Mouse {
    fn go(&self, held: bool, at: Pos) {
        let state = if held { KeyButMask::BUTTON1 } else { KeyButMask::default() };
        let event = MotionNotifyEvent {
            response_type: MOTION_NOTIFY_EVENT, detail: Motion::NORMAL, sequence: 0, time: x11rb::CURRENT_TIME, root: self.root,
            event: self.window, child: x11rb::NONE, root_x: 0, root_y: 0, event_x: (at.x * self.scale) as i16,
            event_y: (at.y * self.scale) as i16, state, same_screen: true,
        };
        self.conn.send_event(false, self.window, EventMask::NO_EVENT, event).unwrap();
        self.conn.flush().unwrap();
    }

    /// The button, with the place right before it.
    fn button(&self, down: bool, at: Pos) {
        self.go(!down, at);
        let (response_type, state) =
            if down { (BUTTON_PRESS_EVENT, KeyButMask::default()) } else { (BUTTON_RELEASE_EVENT, KeyButMask::BUTTON1) };
        let event = ButtonPressEvent {
            response_type, detail: 1, sequence: 0, time: x11rb::CURRENT_TIME, root: self.root, event: self.window,
            child: x11rb::NONE, root_x: 0, root_y: 0, event_x: (at.x * self.scale) as i16, event_y: (at.y * self.scale) as i16,
            state, same_screen: true,
        };
        self.conn.send_event(false, self.window, EventMask::NO_EVENT, event).unwrap();
        self.conn.flush().unwrap();
    }
}

/// Opens the window of the plugin; None where nothing can be seen.
fn open(rig: &mut Rig, title: &str) -> Option<(PluginGui, Mouse)> {
    let gui = rig.instance.plugin_handle().get_extension::<PluginGui>().unwrap();
    let plugin = rig.instance.plugin_handle();
    gui.create(&plugin, GuiConfiguration { api_type: GuiApiType::X11, is_floating: true }).unwrap();
    gui.set_scale(&plugin, 1.0).unwrap();
    gui.suggest_title(&plugin, &CString::new(title).unwrap());
    gui.show(&plugin).unwrap();
    let (conn, screen) = x11rb::connect(None).unwrap();
    let root = conn.setup().roots[screen].root;
    let (mut found, mut stable) = (None, 0);
    for _ in 0..300 {
        let now = find_window(&conn, root, title.as_bytes(), 0);
        stable = if now.is_some() && now == found { stable + 1 } else { 0 };
        found = now;
        if stable >= 10 {
            break;
        }
        listen(rig, 10);
    }
    let window = found.expect("the editor window should appear").1;
    let size = conn.get_geometry(window).unwrap().reply().unwrap();
    let drawn = (0..30).any(|_| {
        listen(rig, 100);
        let image = conn.get_image(ImageFormat::Z_PIXMAP, window, 0, 0, size.width, size.height, !0).unwrap().reply();
        image.is_ok_and(|image| image.data.chunks(4).any(|pixel| pixel != &image.data[..4]))
    });
    if !drawn {
        eprintln!("skipped: the editor window never drew on this display");
        gui.destroy(&rig.instance.plugin_handle());
        return None;
    }
    Some((gui, Mouse { scale: f32::from(size.width) / WIDTH, conn, root, window }))
}

/// Plays for `milliseconds` while the host's event loop runs; the highest peak heard.
fn listen(rig: &mut Rig, milliseconds: u64) -> f32 {
    let mut top = 0.0f32;
    for _ in 0..milliseconds.div_ceil(5) {
        rig.instance.call_on_main_thread_callback();
        top = top.max(peak(&rig.block(256, 2, &EventBuffer::new())[0]));
        std::thread::sleep(Duration::from_millis(5));
    }
    top
}

/// The same until it is as loud as that, or as quiet, but for no longer than 8 s.
fn until(rig: &mut Rig, so: impl Fn(f32) -> bool) -> bool {
    let begun = Instant::now();
    while begun.elapsed() < Duration::from_secs(8) {
        if so(listen(rig, 100)) {
            return true;
        }
    }
    false
}

#[test]
fn a_string_held_with_the_mouse_is_heard_and_let_go_when_the_window_is_hidden() {
    if !seen() { return }
    let _alone = one_window();
    let kind = Kind::Wacka;
    // Long notes, so that only letting go ends them.
    let patch = Patch::init(kind).with("play_style", 6.0).with("strings_sustain", 1.0);
    let mut rig = Rig::with(&patch);
    let Some((gui, mouse)) = open(&mut rig, "Wacka string test") else { return };
    let string = spots::fret(kind, 3, 7).center();
    for turn in ["at first", "after it was hidden"] {
        mouse.go(false, string);
        listen(&mut rig, 60);
        mouse.button(true, string);
        assert!(until(&mut rig, |loud| loud > 0.03), "{turn}: a string pressed with the mouse sounds");
        gui.hide(&rig.instance.plugin_handle()).unwrap();
        assert!(until(&mut rig, |loud| loud < 0.004), "{turn}: it rings on in a hidden window");
        gui.show(&rig.instance.plugin_handle()).unwrap();
        listen(&mut rig, 500);
        mouse.go(false, string);
        assert!(listen(&mut rig, 500) < 0.01, "{turn}: shown again, the mouse without a button plays");
        mouse.button(false, string);
        listen(&mut rig, 60);
    }
    gui.hide(&rig.instance.plugin_handle()).unwrap();
    gui.destroy(&rig.instance.plugin_handle());
}
