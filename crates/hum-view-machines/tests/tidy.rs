//! Boxes in order: the command, and what a hand does to it.

mod common;

use common::{small, Small};
use hum_screen::input::{Key, Mods};
use hum_song::{MachineId, MachineKind, Song};
use hum_ui::Harness;
use hum_view_machines::MachinesView;

fn open(song: Song) -> Harness<MachinesView> {
    let mut h = Harness::new(MachinesView::new()).with_song(song);
    h.draw();
    h
}

fn places(h: &Harness<MachinesView>) -> Vec<(MachineId, (i32, i32))> {
    h.song().machines.iter().map(|m| (m.id, m.place)).collect()
}

fn place(h: &Harness<MachinesView>, id: MachineId) -> (i32, i32) {
    h.song().machine(id).unwrap().place
}

/// A tape to the master, as a tool would add it.
fn add_tape(h: &mut Harness<MachinesView>) -> MachineId {
    h.ws.edit("Add", |song| {
        let id = song.add_machine("", MachineKind::Tape, (400, 400))?;
        song.connect_audio(id, song.master_id())?;
        Ok(id)
    })
    .unwrap()
}

#[test]
fn one_key_puts_all_boxes_in_order_from_left_to_right_as_one_step() {
    let Small { song, master, synth, echo, hub, knobs, .. } = small();
    let mut h = open(song);
    let before = places(&h);
    assert!(!h.song().tidy, "somebody put them there");
    h.press_with(Mods::ALT, Key::Char('t'));
    let x = |id| place(&h, id).0;
    assert!(x(hub) < x(synth) && x(synth) < x(echo) && x(echo) < x(master));
    assert!(place(&h, knobs).1 < place(&h, echo).1);
    assert!(h.song().tidy && h.said().is_empty());
    assert_eq!(h.ws.undo().as_deref(), Some("Put the boxes in order"));
    assert_eq!((places(&h), h.song().tidy, h.ws.undo()), (before, false, None));
}

#[test]
fn a_box_that_is_moved_by_hand_keeps_all_boxes_where_they_are_until_the_song_is_tidied() {
    let Small { mut song, synth, .. } = small();
    song.tidy_up();
    let mut h = open(song);
    h.session.machine = Some(synth);
    h.press_with(Mods::CTRL, Key::Up);
    assert!(!h.song().tidy);
    let before = places(&h);
    let tape = add_tape(&mut h);
    assert_eq!((&places(&h)[..before.len()], place(&h, tape)), (&before[..], (400, 400)));
    h.press_with(Mods::ALT, Key::Char('t'));
    assert!(h.song().tidy && place(&h, tape).0 < 0);
}

#[test]
fn all_boxes_stay_in_sight_while_a_tool_builds_a_song() {
    let mut h = open(Song::new());
    for _ in 0..14 {
        add_tape(&mut h);
        h.draw();
    }
    let text = h.text();
    let shown = h.song().machines.iter().filter(|m| text.contains(&m.name)).count();
    assert_eq!(shown, 15, "{text}");
}

#[test]
fn a_box_added_in_a_tidy_song_is_put_in_order_with_the_others() {
    let Small { mut song, master, echo, .. } = small();
    song.tidy_up();
    let mut h = open(song);
    h.session.machine = Some(master);
    h.press(Key::Insert);
    h.type_text("tape");
    h.press(Key::Enter);
    let tape = h.session.machine.unwrap();
    assert_eq!(place(&h, tape).0, place(&h, echo).0, "both lead to the master");
    assert!(h.song().tidy);
}
