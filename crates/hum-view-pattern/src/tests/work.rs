//! A piece of work as a musician does it, from a song without patterns, with the keys alone.

use super::*;

#[test]
fn a_beat_and_a_bass_line_from_nothing() {
    let mut b = Builder::new("Work", 170.0);
    let drums = b.synth("Drums", &["Punch"]);
    let bass = b.synth("Bass", &["Fold", "Cutoff"]);
    let macros = b.song.add_machine("Dirt", hum_song::MachineKind::Macro, (0, 0)).unwrap();
    (b.instrument(drums), b.instrument(bass));
    let mut h = Harness::new(PatternView::new()).with_song(b.build());

    // A pattern of two bars, the kick on every beat.
    keys(&mut h, "Enter Ctrl+L");
    h.type_text("32");
    keys(&mut h, "Enter Alt+4");
    for _ in 0..8 {
        h.tap(C);
    }
    assert_eq!(h.view.cursor.row, 28, "the last beat: there is no row to go on to");
    // The snare in a column of its own, on the second and the fourth beat.
    keys(&mut h, "Ctrl+Shift+N Ctrl+PageUp Down");
    h.tap(D);
    keys(&mut h, "Down");
    h.tap(D);
    let first_bar = "00: C-4 01\n04: C-4 01  D-4 01\n08: C-4 01\n0C: C-4 01  D-4 01\n10: C-4 01\n14: C-4 01\n18: C-4 01\n1C: C-4 01";
    assert_eq!(text(&h), first_bar);
    // It goes into the second bar as well.
    keys(&mut h, "Ctrl+PageUp Alt+D Ctrl+C PageDown Ctrl+V Alt+U");
    assert_eq!(text(&h).matches("D-4").count(), 4);

    // A bass on a track of its own, with volumes from the second note on.
    keys(&mut h, "Ctrl+T");
    h.type_text("Bass");
    keys(&mut h, "Enter Ctrl+PageUp Alt+Down Alt+Down Alt+3");
    assert_eq!((h.session.instrument, h.session.octave), (2, 2));
    h.tap(C);
    put_right(&mut h, 4);
    h.type_text("60");
    keys(&mut h, "Home");
    assert_eq!(at(&h), (1, 0, Stop::Note, 6));
    h.tap(E);
    h.tap(C);
    keys(&mut h, "` Ctrl+PageUp");
    let bass_line = |h: &Stage| {
        let lines = pattern(h).to_text(TextForm::Sparse);
        lines.lines().filter_map(|line| Some(format!("{} {}", &line[..2], line.split(" | ").nth(1)?))).collect::<Vec<_>>().join(", ")
    };
    assert_eq!(bass_line(&h), "00 C-2 02, 03 ... .. 60, 06 E-2 02 60, 09 C-2 02 60, 0C ===");

    // The second bar a third higher; two steps back and one forward.
    keys(&mut h, "Alt+D Ctrl+C PageDown Ctrl+V Alt+D Alt+Q Alt+Q Alt+Q");
    let high = "00 C-2 02, 03 ... .. 60, 06 E-2 02 60, 09 C-2 02 60, 0C ===, 10 D#2 02, 13 ... .. 60, 16 G-2 02 60, 19 D#2 02 60, 1C ===";
    assert_eq!(bass_line(&h), high);
    assert_eq!(h.ws.undo().as_deref(), Some("Transpose"));
    h.ws.undo();
    assert!(bass_line(&h).contains("10 C#2 02"));
    h.ws.redo();
    assert!(bass_line(&h).contains("10 D-2 02"));

    // The cutoff opens over the whole pattern; the knob of a macro is found in the same way.
    keys(&mut h, "Alt+U Ctrl+PageUp Ctrl+Shift+P");
    assert!(h.shows("Bass"));
    h.press(Key::Enter);
    h.type_text("Cut");
    h.press(Key::Enter);
    h.type_text("20");
    keys(&mut h, "Ctrl+PageDown");
    h.type_text("e0");
    keys(&mut h, "Alt+L Alt+K");
    let Column::Param(param) = &pattern(&h).tracks[1].columns[1] else { panic!("a column of values") };
    let values: Vec<_> = param.cells.iter().map(|cell| cell.value.unwrap() >> 8).collect();
    assert_eq!((values.len(), values[0], values[31]), (32, 0x20, 0xE0));
    assert!(values.windows(2).all(|pair| pair[0] < pair[1]));
    keys(&mut h, "Ctrl+Shift+P");
    h.type_text("Dirt");
    h.press(Key::Enter);
    h.press(Key::Enter);
    let Column::Param(param) = &pattern(&h).tracks[1].columns[2] else { panic!("a column of values") };
    assert_eq!(param.target, hum_song::ParamTarget { machine: macros, param: 0 });

    // And back to nothing, every step.
    while h.ws.undo().is_some() {}
    assert!(h.shows("This song has no pattern"));
}

fn put_right(h: &mut Stage, times: usize) {
    down(h, Mods::NONE, Key::Right, times);
}
