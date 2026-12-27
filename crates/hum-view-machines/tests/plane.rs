//! The boxes and cables, by keyboard: selecting, adding, connecting, deleting, playing.

mod common;

use common::{small, Small};
use hum_link::Point;
use hum_screen::input::{Key, Mods, Physical};
use hum_song::{Cable, CableKind, MachineId, MachineKind, Song};
use hum_ui::{Action, Deed, Harness, View};
use hum_view_machines::MachinesView;

const CTRL_SHIFT: Mods = Mods { ctrl: true, shift: true, alt: false, meta: false };

fn open(song: Song) -> Harness<MachinesView> {
    let mut h = Harness::new(MachinesView::new()).with_song(song);
    h.draw();
    h
}

fn alt(h: &mut Harness<MachinesView>, ch: char) {
    h.press_with(Mods::ALT, Key::Char(ch));
}

fn named(h: &Harness<MachinesView>, name: &str) -> MachineId {
    h.song().machines.iter().find(|m| m.name == name).unwrap_or_else(|| panic!("no {name}")).id
}

/// Every cable as "Synth>Echo sound".
fn wiring(h: &Harness<MachinesView>) -> Vec<String> {
    let name = |id| h.song().machine(id).map_or("gone", |m| m.name.as_str()).to_owned();
    let kind = |cable: &Cable| match cable.kind {
        CableKind::Audio { .. } => "sound",
        CableKind::Notes { .. } => "notes",
        CableKind::Control { .. } => "control",
    };
    let mut all: Vec<String> = h.song().cables.iter().map(|c| format!("{}>{} {}", name(c.from), name(c.to), kind(c))).collect();
    all.sort();
    all
}

/// Chooses a machine in the list that Insert opens.
fn add(h: &mut Harness<MachinesView>, name: &str) {
    h.press(Key::Insert);
    h.type_text(name);
    h.press(Key::Enter);
    assert!(h.actions.is_empty(), "{:?}", h.said());
    // A plugin is loaded after a frame that says so.
    h.draw();
    h.draw();
}

#[test]
fn arrows_select_the_box_that_lies_that_way() {
    let Small { song, master, synth, echo, knobs, hub, .. } = small();
    let mut h = open(song);
    h.session.machine = Some(echo);
    for (key, machine) in [(Key::Up, synth), (Key::Left, hub), (Key::Right, synth), (Key::Right, knobs), (Key::Down, echo), (Key::Down, master)] {
        h.press(key);
        assert_eq!(h.session.machine, Some(machine), "after {key:?}");
    }
    h.press(Key::Down);
    assert_eq!(h.session.machine, Some(master), "there is nothing below");
}

#[test]
fn control_and_arrows_move_the_box_and_all_of_it_is_one_undo_step() {
    let Small { song, synth, .. } = small();
    let mut h = open(song);
    h.session.machine = Some(synth);
    h.press_with(Mods::CTRL, Key::Right);
    h.press_with(Mods::CTRL, Key::Down);
    h.press_with(CTRL_SHIFT, Key::Right);
    assert_eq!(h.song().machine(synth).unwrap().place, (45, 12));
    assert_eq!(h.ws.undo().as_deref(), Some("Move Synth"));
    assert_eq!(h.song().machine(synth).unwrap().place, (40, 10));
}

#[test]
fn page_keys_walk_through_the_cables_of_the_box_and_an_arrow_leads_to_its_end() {
    let Small { song, synth, echo, synth_echo, hub_synth, .. } = small();
    let mut h = open(song);
    h.session.machine = Some(synth);
    h.press(Key::PageDown);
    assert_eq!(h.session.cable, Some(synth_echo));
    h.press(Key::PageDown);
    assert_eq!(h.session.cable, Some(hub_synth));
    h.press(Key::PageDown);
    assert_eq!(h.session.cable, Some(synth_echo), "round again");
    assert!(h.shows("Synth → Echo"));
    h.press(Key::Down);
    assert_eq!((h.session.machine, h.session.cable), (Some(echo), None));
}

#[test]
fn a_new_generator_is_cabled_to_the_master_gets_a_number_and_can_be_played() {
    let mut h = open(Song::new());
    h.press(Key::Insert);
    h.type_text("synth");
    h.press(Key::Enter);
    assert!(h.shows("Loading Test Synth"), "the screen says so before the plugin is loaded");
    assert_eq!(h.song().machines.len(), 1);
    h.draw();
    let synth = named(&h, "Test Synth");
    assert_eq!(wiring(&h), ["Test Synth>Master sound"]);
    assert_eq!(h.song().instrument(1).map(|i| i.machine), Some(synth));
    assert_eq!(h.session.machine, Some(synth));
    h.tap(Physical::KeyZ);
    assert!(h.fake().called("note_on 1 48") && h.fake().called("note_off 1 48"));
    assert_eq!(h.ws.undo().as_deref(), Some("Add Test Synth"), "all of it is one step");
    assert_eq!(h.song().machines.len(), 1);
}

#[test]
fn a_new_effect_is_put_right_behind_the_selected_machine() {
    let Small { song, synth, .. } = small();
    let mut h = open(song);
    h.session.machine = Some(synth);
    add(&mut h, "test echo");
    let found: Vec<String> = wiring(&h).into_iter().filter(|c| c.ends_with("sound")).collect();
    assert_eq!(found, ["Echo>Master sound", "Synth>Test Echo sound", "Test Echo>Echo sound"]);
}

#[test]
fn a_new_effect_goes_to_the_master_if_nothing_else_is_selected() {
    let mut h = open(Song::new());
    add(&mut h, "test echo");
    assert_eq!(wiring(&h), ["Test Echo>Master sound"]);
}

#[test]
fn each_of_hums_own_machines_can_be_added() {
    for (name, kind) in [("macro", "Macro"), ("note hub", "Note hub"), ("midi in", "MIDI in"), ("tape", "Tape")] {
        let mut h = open(Song::new());
        add(&mut h, name);
        let id = named(&h, kind);
        assert_eq!(h.session.machine, Some(id));
        let machine = h.song().machine(id).unwrap().clone();
        match name {
            "macro" => assert_eq!((machine.kind, machine.params.len() >= 4), (MachineKind::Macro, true)),
            "note hub" => {
                assert_eq!((machine.ports.note_in.len(), machine.ports.note_out.len()), (1, 1));
                assert_eq!(h.song().instruments.iter().map(|i| (i.number, i.machine)).collect::<Vec<_>>(), [(1, id)], "patterns can play it");
                assert_eq!(h.session.instrument, 1);
            }
            "midi in" => assert_eq!(machine.ports.note_out.len(), 1),
            _ => assert_eq!(wiring(&h), ["Tape>Master sound"]),
        }
        assert!(machine.place != (0, 0), "not on the master");
    }
}

#[test]
fn the_list_of_machines_has_groups_to_turn_through() {
    let mut h = open(Song::new());
    h.press(Key::Insert);
    assert!(h.shows("Test Synth") && h.shows("Test Echo") && h.shows("Note hub"));
    h.press(Key::Right);
    assert!(h.shows("Test Synth") && !h.shows("Test Echo"));
    h.press(Key::Right);
    assert!(!h.shows("Test Synth") && h.shows("Test Echo"));
    h.press(Key::Right);
    assert!(!h.shows("Test Echo") && h.shows("Note hub"));
}

#[test]
fn connecting_asks_for_the_kind_where_several_are_possible() {
    let Small { song, master, synth, .. } = small();
    let mut h = open(song);
    h.session.machine = Some(synth);
    alt(&mut h, 'c');
    h.press(Key::Down);
    h.press(Key::Down);
    assert!(h.shows("Connect Synth to Master"));
    h.press(Key::Enter);
    assert!(h.shows("Control: a knob moves a parameter"));
    h.press(Key::Enter);
    let cable = h.song().cables.last().unwrap().clone();
    assert_eq!((cable.from, cable.to), (synth, master));
    assert!(matches!(cable.kind, CableKind::Audio { gain, .. } if gain == 1.0));
    assert_eq!(h.session.cable, Some(cable.id), "the new cable is selected");
    assert_eq!(h.ws.undo_label(), Some("Connect Synth to Master"));
}

#[test]
fn notes_are_the_only_way_from_a_hub_to_a_generator() {
    let Small { mut song, synth, hub, .. } = small();
    song.cables.clear();
    let mut h = open(song);
    h.session.machine = Some(hub);
    alt(&mut h, 'c');
    h.press(Key::Right);
    h.press(Key::Enter);
    let cable = h.song().cables.last().expect("made without a question").clone();
    assert_eq!((cable.from, cable.to), (hub, synth));
    assert!(matches!(cable.kind, CableKind::Notes { .. }));
}

#[test]
fn a_control_cable_asks_for_the_knob_and_for_what_it_moves() {
    let Small { mut song, synth, knobs, .. } = small();
    song.cables.clear();
    let mut h = open(song);
    h.session.machine = Some(knobs);
    alt(&mut h, 'c');
    h.press(Key::Left);
    h.press(Key::Enter);
    assert!(h.shows("Which knob of Macro moves Synth?"));
    h.type_text("knob 2");
    h.press(Key::Enter);
    assert!(h.shows("What does Knob 2 move in Synth?"));
    h.type_text("tone");
    h.press(Key::Enter);
    let cable = h.song().cables.last().unwrap();
    assert_eq!((cable.from, cable.to), (knobs, synth));
    assert!(matches!(cable.kind, CableKind::Control { knob: 1, param: 1, .. }));
}

#[test]
fn a_loop_is_refused_and_the_reason_shown() {
    let Small { mut song, synth, echo, .. } = small();
    let machine = song.machine_mut(synth).unwrap();
    machine.ports.audio_in = vec!["In".into()];
    machine.params.clear();
    let mut h = open(song);
    h.session.machine = Some(echo);
    let before = h.song().cables.len();
    alt(&mut h, 'c');
    h.press(Key::Up);
    h.press(Key::Enter);
    assert_eq!(h.song().cables.len(), before);
    assert_eq!(h.said().len(), 1, "one reason: {:?}", h.said());
}

#[test]
fn a_second_cable_between_the_same_ports_is_refused_and_the_reason_shown() {
    let Small { song, echo, .. } = small();
    let mut h = open(song);
    h.session.machine = Some(echo);
    let before = h.song().cables.len();
    alt(&mut h, 'c');
    h.press(Key::Down);
    h.press(Key::Enter);
    h.press(Key::Enter);
    assert_eq!(h.song().cables.len(), before);
    assert_eq!(h.said().len(), 1);
}

#[test]
fn machines_with_no_port_for_each_other_are_not_joined_and_the_reason_is_shown() {
    let Small { mut song, hub, knobs, .. } = small();
    song.cables.clear();
    let mut h = open(song);
    h.session.machine = Some(hub);
    alt(&mut h, 'c');
    h.press(Key::Right);
    h.press(Key::Right);
    h.press(Key::Enter);
    assert!(h.song().cables.is_empty());
    assert_eq!(h.said(), ["Hub gives nothing that Macro takes"]);
    let _ = knobs;
}

#[test]
fn escape_gives_up_connecting() {
    let Small { song, synth, .. } = small();
    let mut h = open(song);
    h.session.machine = Some(synth);
    alt(&mut h, 'c');
    h.press(Key::Down);
    h.press(Key::Esc);
    assert!(!h.shows("Connect Synth"));
    assert!(!h.view.captures_keys(), "no menu opened either");
}

#[test]
fn deleting_a_machine_takes_its_cables_and_its_number_and_undo_brings_all_back() {
    let Small { song, synth, echo, .. } = small();
    let mut h = open(song);
    h.session.machine = Some(synth);
    h.press(Key::Delete);
    assert!(h.song().machine(synth).is_none());
    assert_eq!(wiring(&h), ["Echo>Master sound", "Macro>Echo control"]);
    assert!(h.song().instrument(1).is_none());
    assert_eq!(h.session.machine, Some(echo), "what it led to is selected now");
    assert!(h.fake().called("capture"), "what the plugin held is in the song that undo brings back");
    assert_eq!(h.ws.undo().as_deref(), Some("Delete Synth"));
    assert_eq!(h.song().cables.len(), 4);
}

#[test]
fn the_master_cannot_be_deleted() {
    let Small { song, master, .. } = small();
    let mut h = open(song);
    h.session.machine = Some(master);
    h.press(Key::Delete);
    assert!(h.song().machine(master).is_some());
    assert_eq!(h.said().len(), 1);
}

#[test]
fn deleting_with_a_cable_selected_removes_only_the_cable() {
    let Small { song, synth, .. } = small();
    let mut h = open(song);
    h.session.machine = Some(synth);
    h.press(Key::PageDown);
    h.press(Key::Delete);
    assert!(h.song().machine(synth).is_some());
    assert!(!wiring(&h).contains(&"Synth>Echo sound".to_owned()));
    assert_eq!(h.session.machine, Some(synth));
}

#[test]
fn an_effect_can_be_taken_out_with_its_cables_joined() {
    let Small { song, echo, .. } = small();
    let mut h = open(song);
    h.session.machine = Some(echo);
    h.press_with(Mods::CTRL, Key::Delete);
    assert_eq!(wiring(&h), ["Hub>Synth notes", "Synth>Master sound"]);
    let CableKind::Audio { gain, .. } = h.song().cables.iter().find(|c| matches!(c.kind, CableKind::Audio { .. })).unwrap().kind else {
        unreachable!()
    };
    assert_eq!(gain, 0.5, "both gains count");
}

#[test]
fn an_effect_can_be_put_into_a_cable() {
    let Small { song, synth, .. } = small();
    let mut h = open(song);
    h.session.machine = Some(synth);
    h.press(Key::PageDown);
    alt(&mut h, 'e');
    assert!(h.shows("effect") && !h.shows("generator"), "only effects are offered");
    h.press(Key::Enter);
    h.draw();
    h.draw();
    let found: Vec<String> = wiring(&h).into_iter().filter(|c| c.ends_with("sound")).collect();
    assert_eq!(found, ["Echo>Master sound", "Synth>Test Echo sound", "Test Echo>Echo sound"]);
}

#[test]
fn mute_bypass_and_rename_change_the_song() {
    let Small { song, echo, .. } = small();
    let mut h = open(song);
    h.session.machine = Some(echo);
    alt(&mut h, 'm');
    alt(&mut h, 'b');
    let machine = h.song().machine(echo).unwrap();
    assert!(machine.muted && machine.bypassed);
    assert!(h.shows("mute") && h.shows("bypass"));
    alt(&mut h, 'n');
    h.type_text("Tape loop");
    h.press(Key::Enter);
    assert_eq!(h.song().machine(echo).unwrap().name, "Tape loop");
    assert!(h.shows("Tape loop"));
}

#[test]
fn a_solo_is_a_switch_of_the_box_that_undo_takes_back() {
    let Small { song, synth, .. } = small();
    let mut h = open(song);
    h.session.machine = Some(synth);
    alt(&mut h, 's');
    assert!(h.song().machine(synth).unwrap().solo && !h.song().machines.iter().any(|m| m.muted));
    assert!(h.shows("solo") && h.shows("Solo"), "{}", h.text());
    assert_eq!(*h.said().last().unwrap(), "Only what passes through Synth is heard");
    assert_eq!(h.ws.undo().as_deref(), Some("Solo Synth"));
    assert!(!h.song().machine(synth).unwrap().solo);
    let master = h.song().master_id();
    h.session.machine = Some(master);
    alt(&mut h, 's');
    assert_eq!(*h.said().last().unwrap(), "everything goes through the master anyway");
}

#[test]
fn a_machine_becomes_an_instrument_and_its_number_can_be_typed() {
    let Small { mut song, synth, .. } = small();
    song.instruments.clear();
    let mut h = open(song);
    h.session.machine = Some(synth);
    alt(&mut h, 'i');
    assert_eq!(h.song().instrument(1).map(|i| i.machine), Some(synth));
    assert_eq!(h.session.instrument, 1);
    alt(&mut h, 'i');
    h.type_text("0c");
    h.press(Key::Enter);
    assert_eq!(h.song().instruments.len(), 1);
    assert_eq!(h.song().instrument(12).map(|i| i.machine), Some(synth));
}

#[test]
fn enter_opens_the_plugins_own_window() {
    let Small { song, synth, .. } = small();
    let mut h = open(song);
    h.session.machine = Some(synth);
    h.press(Key::Enter);
    assert_eq!(h.fake().open_editors, [synth]);
}

#[test]
fn piano_keys_play_the_selected_instrument_and_nothing_for_other_boxes() {
    let Small { song, synth, echo, .. } = small();
    let mut h = open(song);
    h.session.octave = 5;
    h.session.machine = Some(synth);
    h.hold(Physical::KeyQ);
    h.press(Key::Down);
    assert_eq!(h.session.machine, Some(echo));
    h.release(Physical::KeyQ);
    assert!(h.fake().called("note_on 1 72") && h.fake().called("note_off 1 72"), "it ends though another box is selected");
    let before = h.fake().calls.len();
    h.tap(Physical::KeyQ);
    assert_eq!(h.fake().calls.len(), before);
}

#[test]
fn leaving_the_view_ends_held_notes_and_stops_watching() {
    let Small { song, synth, synth_echo, .. } = small();
    let mut h = open(song);
    h.session.machine = Some(synth);
    h.session.cable = Some(synth_echo);
    h.draw();
    assert_eq!(h.fake().watched[0], Some(Point::Cable(synth_echo)));
    h.hold(Physical::KeyZ);
    h.with(|view, ctx| view.leave(ctx));
    assert!(h.fake().called("note_off 1 48"));
    assert_eq!(h.fake().watched[0], None);
}

#[test]
fn recording_a_cable_starts_and_stops_with_the_same_key() {
    let Small { song, synth, synth_echo, .. } = small();
    let mut h = open(song);
    h.session.machine = Some(synth);
    h.session.cable = Some(synth_echo);
    h.press_with(CTRL_SHIFT, Key::Char('R'));
    assert!(matches!(h.take_actions()[..], [Action::Do(Deed::RecordStart(Point::Cable(id)))] if id == synth_echo));
    h.fake().status.recording = Some((Point::Cable(synth_echo), 48_000));
    assert!(h.shows("Recording 1.0 s"));
    h.press_with(CTRL_SHIFT, Key::Char('R'));
    assert!(matches!(h.take_actions()[..], [Action::Do(Deed::RecordStop)]));
}

#[test]
fn the_menu_lists_every_command_with_its_key_and_runs_it() {
    let Small { song, echo, .. } = small();
    let mut h = open(song);
    h.session.machine = Some(echo);
    h.press(Key::Esc);
    assert!(h.view.captures_keys());
    let screen = h.text();
    for line in h.view.help().iter().take(19) {
        let row = screen.lines().find(|row| row.contains(&line.what)).unwrap_or_else(|| panic!("{} is missing", line.what));
        assert!(row.contains(line.keys.split(", ").next().unwrap()), "{} without its key", line.what);
    }
    h.type_text("b");
    h.press(Key::Enter);
    assert!(h.song().machine(echo).unwrap().bypassed);
    assert!(!h.view.captures_keys());
    // One of the last group, behind the lines between the groups.
    h.press(Key::Esc);
    h.type_text("f");
    h.press(Key::Enter);
    assert!(h.shows("Find a machine") && h.shows("Type to find"));
}

/// A piece of work from an empty song, with the keyboard only.
#[test]
fn a_patch_is_built_played_ruled_and_taken_back_without_the_mouse() {
    let mut h = open(Song::new());
    add(&mut h, "test synth");
    add(&mut h, "test echo");
    assert_eq!(wiring(&h), ["Test Echo>Master sound", "Test Synth>Test Echo sound"]);
    let (synth, echo) = (named(&h, "Test Synth"), named(&h, "Test Echo"));
    add(&mut h, "macro");
    // One knob, two machines: 75 % of it is 33 % at the echo and 75 % at the synth.
    for (machine, name) in [(synth, "Test Synth"), (echo, "Test Echo")] {
        h.press_with(Mods::CTRL, Key::Char('f'));
        h.type_text("macro");
        h.press(Key::Enter);
        alt(&mut h, 'c');
        // The arrows go from box to box; which way it is depends on where the layout has put them.
        let found = [Key::Left, Key::Left, Key::Up, Key::Down, Key::Right].into_iter().any(|key| {
            h.press(key);
            h.shows(&format!("Connect Macro to {name}:"))
        });
        assert!(found, "{}", h.text().lines().nth(1).unwrap());
        h.press(Key::Enter);
        assert!(h.shows(&format!("Which knob of Macro moves {name}?")));
        h.press(Key::Enter);
        h.type_text("tone");
        h.press(Key::Enter);
        let cable = h.song().cables.last().unwrap();
        assert_eq!((cable.to, h.session.cable), (machine, Some(cable.id)));
    }
    h.press(Key::Tab);
    for _ in 0..10 {
        h.press(Key::Down);
    }
    h.press(Key::Insert);
    h.press(Key::Enter);
    h.type_text("75 33");
    h.press(Key::Enter);
    h.press(Key::Tab);
    h.press(Key::Left);
    h.press_with(Mods::CTRL, Key::Char('f'));
    h.type_text("macro");
    h.press(Key::Enter);
    h.press(Key::Tab);
    h.type_text("knob 1");
    h.press(Key::Enter);
    h.type_text("75%");
    h.press(Key::Enter);
    let text = h.text();
    let line = |what: &str| text.lines().find(|l| l.contains(what)).unwrap_or_else(|| panic!("no {what}:\n{text}")).to_owned();
    assert!(line("→ Test Synth Tone").contains("75 %") && line("→ Test Echo Tone").contains("33 %"));
    h.press(Key::Tab);
    h.press_with(Mods::CTRL, Key::Char('f'));
    h.type_text("test synth");
    h.press(Key::Enter);
    h.tap(Physical::KeyZ);
    assert!(h.fake().called("note_on 1 48"));
    assert!(h.said().is_empty(), "{:?}", h.said());
    while h.ws.undo().is_some() {
        h.draw();
    }
    assert_eq!((h.song().machines.len(), h.song().cables.len(), h.song().instruments.len()), (1, 0, 0));
    while h.ws.redo().is_some() {}
    assert_eq!(h.song().cables.len(), 4);
}

#[test]
fn a_machine_is_found_by_its_name() {
    let Small { song, knobs, .. } = small();
    let mut h = open(song);
    h.press_with(Mods::CTRL, Key::Char('f'));
    h.type_text("mac");
    h.press(Key::Enter);
    assert_eq!(h.session.machine, Some(knobs));
}

#[test]
fn a_selection_that_is_gone_from_the_song_does_no_harm() {
    let Small { song, synth, synth_echo, .. } = small();
    let mut h = open(song);
    h.session.machine = Some(synth);
    h.session.cable = Some(synth_echo);
    h.press(Key::Tab);
    h.draw();
    // Behind the view's back, and before the program has settled the session.
    h.ws.replace(Song::new(), None);
    assert!(h.shows("Master"));
    for key in [Key::Up, Key::Down, Key::Right, Key::Delete, Key::Enter, Key::PageDown, Key::Tab, Key::Left, Key::PageUp, Key::Esc, Key::Esc] {
        h.press(key);
        h.draw();
    }
}

#[test]
fn every_size_of_window_and_an_empty_song_can_be_drawn_and_used() {
    for (width, height) in [(160, 80), (8, 32), (640, 200), (3840, 2160)] {
        for song in [Song::new(), common::busy()] {
            let mut h = Harness::sized(MachinesView::new(), width, height).with_song(song);
            let cables: Vec<_> = h.song().cables.iter().map(|c| c.id).collect();
            for cable in cables.into_iter().map(Some).chain([None]) {
                h.session.cable = cable;
                h.draw();
            }
            for key in [Key::Tab, Key::Down, Key::Right, Key::Tab, Key::Insert, Key::Enter, Key::Esc, Key::Down, Key::Enter, Key::Esc, Key::Home] {
                h.press(key);
                h.draw();
            }
            alt(&mut h, 'z');
            alt(&mut h, 't');
            h.mouse(hum_screen::input::MouseEvent::down(width / 2, height / 2));
            h.mouse(hum_screen::input::MouseEvent::moved(width * 2, -height));
            h.mouse(hum_screen::input::MouseEvent::up(width * 2, -height));
            h.draw();
        }
    }
}

#[test]
fn levels_are_shown_on_boxes_and_cables() {
    let Small { song, synth, synth_echo, .. } = small();
    let mut h = open(song);
    let count = |h: &mut Harness<MachinesView>| {
        let audio = h.theme.audio;
        let screen = h.draw();
        let width = screen.width() - 480;
        (0..screen.height() - 16).flat_map(|y| (0..width).map(move |x| (x, y))).filter(|(x, y)| screen.get(*x, *y) == Some(audio)).count()
    };
    let quiet = count(&mut h);
    h.fake().levels.insert(Point::Machine { machine: synth, port: 0 }, (1.0, 1.0));
    h.now = 1.0;
    let box_only = count(&mut h);
    // The bar of the box: about 127 by 3 pixels. At full level it has the accent, so a little less is given.
    h.fake().levels.insert(Point::Machine { machine: synth, port: 0 }, (0.9, 0.9));
    h.now = 100.0;
    let bar = count(&mut h);
    assert!(bar > quiet + 300, "{quiet} {box_only} {bar}");
    h.fake().levels.insert(Point::Cable(synth_echo), (0.5, 0.5));
    assert!(count(&mut h) > bar + 50, "the bar beside the arrow and the bright line");
}

/// Milliseconds that this thread has really computed: other programs that keep the computer busy do not count.
fn busy_time() -> f64 {
    let text = std::fs::read_to_string("/proc/thread-self/schedstat").unwrap_or_default();
    text.split(' ').next().and_then(|ns| ns.parse::<f64>().ok()).unwrap_or(0.0) / 1e6
}

#[test]
fn a_busy_screen_is_drawn_in_under_two_milliseconds() {
    let mut h = open(common::busy());
    h.session.cable = h.song().cables.iter().find(|c| matches!(c.kind, CableKind::Audio { .. })).map(|c| c.id);
    h.fake().wave = vec![[0.3, -0.2]; 800];
    let mut times: Vec<f64> = (0..200)
        .map(|i| {
            h.now = f64::from(i) / 60.0;
            let start = busy_time();
            h.draw();
            busy_time() - start
        })
        .collect();
    times.sort_by(f64::total_cmp);
    println!("drawing a busy screen: middle {:.2} ms, best {:.2} ms, worst {:.2} ms", times[100], times[0], times[199]);
    // Two milliseconds on a computer that is at rest. Where others keep it busy all takes longer, filling the screen too,
    // which is otherwise under half a millisecond.
    let mut screen = hum_screen::Screen::new(1600, 1000);
    let fill = |_| {
        let start = busy_time();
        screen.clear(hum_screen::Color::BLACK);
        busy_time() - start
    };
    let fill = (0..50).map(fill).fold(f64::MAX, f64::min);
    println!("filling the screen: {fill:.2} ms");
    if !cfg!(debug_assertions) {
        assert!(times[0] < f64::max(2.0, 7.0 * fill), "{:.2} ms", times[0]);
    }
}

#[test]
fn a_key_of_the_program_closes_a_menu_or_a_list_but_no_text() {
    let s = small();
    let mut h = Harness::new(MachinesView::new()).with_song(s.song);
    h.session.machine = Some(s.synth);
    h.draw();
    for open in ["Esc", "Insert", "Ctrl+F"] {
        let event = open.parse::<hum_screen::input::Shortcut>().unwrap().event();
        assert!(h.key(event));
        assert!(h.view.captures_keys(), "{open} opens nothing");
        assert!(h.view.close_menu(), "{open} stays open");
        assert!(!h.view.captures_keys() && !h.view.close_menu());
    }
    // The name of the box, to be typed.
    alt(&mut h, 'n');
    h.type_text("Low");
    assert!(!h.view.close_menu() && h.view.captures_keys());
    h.press(Key::Enter);
    named(&h, "Low");
}
