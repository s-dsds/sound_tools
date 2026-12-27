use super::*;
use hum_screen::input::{MouseEvent, MouseKind};

/// The cell of the screen where a text begins.
fn find(h: &mut Stage, text: &str) -> (i32, i32) {
    h.draw().find(text).unwrap_or_else(|| panic!("{text:?} is not on the screen"))
}

fn wheel(h: &mut Stage, at: (i32, i32), mods: Mods, y: f32) {
    let (x, y_px) = h.middle_of(at.0, at.1);
    h.mouse(MouseEvent { kind: MouseKind::Wheel { x: 0.0, y }, mods, ..MouseEvent::moved(x, y_px) });
}

#[test]
fn a_click_places_the_cursor_on_the_digit_under_it() {
    let mut h = stage("03: C-4 01 57 | E-5 02 33");
    let (col, row) = find(&mut h, "E-5 02 33");
    h.click(col + 8, row);
    assert_eq!(at(&h), (1, 0, Stop::Volume(1), 3));
    h.click(col + 1, row + 2);
    assert_eq!(at(&h), (1, 0, Stop::Note, 5));
    assert_eq!(h.view.mark, None);
}

#[test]
fn a_drag_marks_a_block_and_a_drag_of_the_block_moves_it() {
    let mut h = stage("00: C-4 01 | C-5 02\n01: D-4 01");
    let (col, row) = find(&mut h, "C-4 01");
    h.drag((col, row), (col + 2, row + 1));
    let mark = h.view.mark.unwrap();
    assert_eq!((mark.first.row, mark.last.row, mark.last.column), (0, 1, 0));
    h.drag((col, row), (col, row + 4));
    assert_eq!(text(&h), "00: ... | C-5 02\n04: C-4 01\n05: D-4 01");
    assert_eq!(h.view.mark.unwrap().first.row, 4);
    assert_eq!(h.ws.undo().as_deref(), Some("Move block"));
}

#[test]
fn the_right_button_opens_the_menu_and_a_click_on_a_command_runs_it() {
    let mut h = stage("00: C-4 01");
    let (col, row) = find(&mut h, "C-4 01");
    h.right_click(col, row);
    let (menu, line) = find(&mut h, "Track   ");
    h.click(menu, line);
    let (command, line) = find(&mut h, "Mute  ");
    h.click(command, line);
    assert!(pattern(&h).tracks[0].muted);
    assert!(h.view.popup.is_none());
}

#[test]
fn drawing_in_a_graph_writes_the_values_as_one_step() {
    let mut h = stage("");
    put(&mut h, 0, 1, Stop::Value(0), 0);
    keys(&mut h, "Ctrl+Shift+G");
    h.draw();
    let grid = h.view.grid.clone();
    let (from, width) = grid.layout.column(0, 1).unwrap().graph.unwrap();
    let (left, right) = (grid.col(from), grid.col(from) + width - 1);
    let row = h.view.grid.cells.row;
    h.drag((left, row), (right, row + 4));
    let Column::Param(param) = &pattern(&h).tracks[0].columns[1] else { panic!() };
    let values: Vec<_> = param.cells.iter().take(6).map(|cell| cell.value.map(|value| value >> 8)).collect();
    assert!(values[0].unwrap() < 0x10 && values[4].unwrap() > 0xF0 && values[5].is_none(), "{values:X?}");
    assert!(values[..5].windows(2).all(|pair| pair[0] < pair[1]), "{values:X?}");
    h.ws.undo();
    assert_eq!(text(&h), "");
}

#[test]
fn the_wheel_scrolls_rows_and_with_ctrl_changes_the_number_under_it() {
    let mut h = stage_of(256, |_| vec![TrackSpec::notes("Bass", BASS, 1)], "00: C-4 01 40");
    let (col, row) = find(&mut h, "C-4 01 40");
    wheel(&mut h, (col + 7, row), Mods::CTRL, 1.0);
    assert_eq!(text(&h), "00: C-4 01 41");
    wheel(&mut h, (col, row), Mods::CTRL, -1.0);
    assert_eq!(text(&h), "00: B-3 01 41");
    wheel(&mut h, (col, row), Mods::NONE, -2.0);
    h.draw();
    assert_eq!(h.view.grid.top, 8);
    assert_eq!(at(&h).3, 0, "the cursor stays where it is");
}

#[test]
fn clicks_on_the_heads_mute_and_rename_and_choose() {
    let mut h = stage("");
    let (col, row) = find(&mut h, "2 Lead");
    let mute = {
        let track = h.view.grid.layout.tracks[1];
        h.view.grid.col(track.at + track.width - 1)
    };
    h.click(mute, row);
    assert!(pattern(&h).tracks[1].muted);
    h.click(mute, row);
    assert!(!pattern(&h).tracks[1].muted);
    let (x, y) = h.middle_of(col + 3, row);
    h.mouse(MouseEvent { clicks: 2, ..MouseEvent::down(x, y) });
    assert!(h.shows("Rename track"));
    h.press(Key::Esc);
    let (col, row) = find(&mut h, "Rows 16");
    h.click(col, row);
    assert!(h.shows("Number of rows"));
    h.press(Key::Esc);
    let (col, row) = find(&mut h, "Octave");
    wheel(&mut h, (col, row), Mods::NONE, 1.0);
    assert_eq!(h.session.octave, 5);
}

#[test]
fn a_drag_over_the_row_numbers_marks_whole_rows() {
    let mut h = stage("");
    h.draw();
    let row = h.view.grid.cells.row;
    h.drag((1, row + 2), (1, row + 5));
    let mark = h.view.mark.unwrap();
    assert_eq!((mark.first.track, mark.first.row, mark.last.track, mark.last.column, mark.last.row), (0, 2, 1, 1, 5));
}
