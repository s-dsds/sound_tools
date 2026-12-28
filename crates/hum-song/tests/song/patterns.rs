use crate::common::{place, point, small, target, Small};
use hum_song::*;

fn sparse(song: &Song, id: PatternId) -> String {
    song.pattern(id).unwrap().to_text(TextForm::Sparse)
}

#[test]
fn a_new_pattern_has_the_tracks_that_were_described() {
    let Small { mut song, bass, .. } = small();
    let tracks = [TrackSpec::notes("Bass", 3, 2).value(bass, 0).fine_value(bass, 1)];
    let id = song.add_pattern("Break", 48, &tracks).unwrap();
    let pattern = song.pattern(id).unwrap();
    assert_eq!((pattern.name.as_str(), pattern.rows, pattern.lpb), ("Break", 48, 0));
    let track = &pattern.tracks[0];
    assert_eq!((track.name.as_str(), track.instrument, track.columns.len()), ("Bass", 3, 4));
    assert!(track.columns.iter().all(|column| column.len() == 48));
    let kinds = track.columns.iter().map(|column| match column {
        Column::Notes(_) => None,
        Column::Param(param) => Some((param.target, param.digits)),
    });
    assert_eq!(kinds.collect::<Vec<_>>(), [None, None, Some((target(bass, 0), 2)), Some((target(bass, 1), 4))]);
}

#[test]
fn a_pattern_needs_rows_and_parameters_that_exist() {
    let Small { mut song, bass, pattern, .. } = small();
    let before = song.clone();
    for rows in [0, MAX_ROWS + 1] {
        assert!(matches!(song.add_pattern("", rows, &[]), Err(EditError::BadValue(_))));
        assert!(song.edit_pattern(pattern, |pattern| pattern.resize(rows)).is_err());
    }
    let missing = EditError::NoParam { machine: "Bass".into(), param: 8 };
    let track = TrackSpec::values("").value(bass, 8);
    assert_eq!(song.add_pattern("", 4, &[track.clone()]), Err(missing.clone()));
    assert_eq!(song.add_track(pattern, 0, &track), Err(missing.clone()));
    assert_eq!(song.add_column(pattern, 0, 0, track.columns[0]), Err(missing.clone()));
    assert_eq!(song.add_curve(pattern, target(bass, 8)), Err(missing));
    let digits = ColumnSpec::Param { target: target(bass, 0), digits: 3 };
    assert!(matches!(song.add_column(pattern, 0, 0, digits), Err(EditError::BadValue(_))));
    assert_eq!(song, before);
}

#[test]
fn a_copied_pattern_has_the_same_cells_and_its_own_id_and_name() {
    let Small { mut song, pattern, .. } = small();
    let last = song.add_pattern("Z", 4, &[]).unwrap();
    let copy = song.copy_pattern(pattern).unwrap();
    assert_ne!(copy, pattern);
    assert_eq!(song.patterns.iter().map(|pattern| pattern.id).collect::<Vec<_>>(), [pattern, copy, last]);
    assert_eq!(song.pattern(copy).unwrap().name, "A 2");
    assert_eq!(sparse(&song, copy), sparse(&song, pattern));
    let third = song.copy_pattern(copy).unwrap();
    assert_eq!(song.pattern(third).unwrap().name, "A 3");
    song.rename_pattern(third, "B").unwrap();
    assert_eq!(song.pattern(third).unwrap().name, "B");
}

#[test]
fn a_removed_pattern_takes_its_clips_along() {
    let Small { mut song, pattern, lane, .. } = small();
    let copy = song.copy_pattern(pattern).unwrap();
    let kept = song.add_pattern_clip(lane, copy, 8.0).unwrap();
    song.remove_pattern(pattern).unwrap();
    assert!(song.pattern(pattern).is_none());
    assert_eq!(song.lane(lane).unwrap().clips.iter().map(|clip| clip.id).collect::<Vec<_>>(), [kept]);
    assert_eq!(song.remove_pattern(pattern), Err(EditError::NoPattern(pattern)));
}

#[test]
fn a_pattern_keeps_its_cells_when_its_size_changes() {
    let Small { mut song, pattern, .. } = small();
    song.edit_pattern(pattern, |pattern| pattern.resize(5)).unwrap();
    assert_eq!(sparse(&song, pattern), "00: C-3 01 7F  E-3  40~ | 8000\n04: G-3 .. .. .. .. O40\n");
    song.edit_pattern(pattern, |pattern| pattern.resize(300)).unwrap();
    assert_eq!(sparse(&song, pattern), "000: C-3 01 7F  E-3  40~ | 8000\n004: G-3 .. .. .. .. O40\n");
    assert!(song.pattern(pattern).unwrap().tracks[0].columns.iter().all(|column| column.len() == 300));
}

#[test]
fn tracks_and_columns_are_added_moved_and_removed_across_machines() {
    let Small { mut song, bass, echo, pattern, .. } = small();
    song.add_track(pattern, 1, &TrackSpec::notes("New", 2, 1)).unwrap();
    song.add_column(pattern, 1, 0, ColumnSpec::Param { target: target(bass, 1), digits: 2 }).unwrap();
    let names = |song: &Song| song.pattern(pattern).unwrap().tracks.iter().map(|t| t.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&song), ["Bass", "New", "Echo"]);
    song.edit_pattern(pattern, |pattern| {
        pattern.set_cell_text(place(1, 0, 3), "99")?;
        // The column of the echo joins those of the bass, in front.
        pattern.move_column((2, 0), (0, 0))?;
        pattern.move_column((0, 0), (0, 3))?;
        pattern.move_track(0, 2)
    })
    .unwrap();
    assert_eq!(names(&song), ["New", "Echo", "Bass"]);
    let tracks = &song.pattern(pattern).unwrap().tracks;
    assert_eq!(tracks.iter().map(|track| track.columns.len()).collect::<Vec<_>>(), [2, 0, 4]);
    assert!(matches!(&tracks[2].columns[3], Column::Param(param) if param.target == target(echo, 0) && param.digits == 4));
    song.edit_pattern(pattern, |pattern| {
        assert_eq!(pattern.remove_track(1)?.name, "Echo");
        pattern.remove_column(1, 0)
    })
    .unwrap();
    assert_eq!(sparse(&song, pattern).lines().next(), Some("00: .. | E-3  40~  8000"));
    assert_eq!(song.validate(), []);
}

#[test]
fn what_is_outside_of_the_pattern_is_refused_and_nothing_changes() {
    let Small { mut song, pattern, .. } = small();
    let before = song.clone();
    let mut refused = |edit: fn(&mut Pattern) -> Edit| song.edit_pattern(pattern, edit).unwrap_err();
    assert_eq!(refused(|p| p.set_note(place(2, 0, 0), NoteCell::default())), EditError::NoTrack(2));
    assert_eq!(refused(|p| p.set_note(place(0, 3, 0), NoteCell::default())), EditError::NoColumn { track: 0, column: 3 });
    assert_eq!(refused(|p| p.set_note(place(0, 0, 16), NoteCell::default())), EditError::NoRow { row: 16, rows: 16 });
    let wrong = EditError::WrongColumn { track: 0, column: 2, wanted: "notes" };
    assert_eq!(refused(|p| p.set_note(place(0, 2, 0), NoteCell::default())), wrong);
    let wrong = EditError::WrongColumn { track: 0, column: 0, wanted: "values" };
    assert_eq!(refused(|p| p.set_value(place(0, 0, 0), ParamCell::default())), wrong);
    assert_eq!(refused(|p| p.remove_track(2).map(|_| ())), EditError::NoTrack(2));
    assert_eq!(refused(|p| p.move_track(0, 2)), EditError::NoTrack(2));
    assert_eq!(refused(|p| p.move_track(2, 0)), EditError::NoTrack(2));
    assert_eq!(refused(|p| p.move_column((0, 0), (0, 3))), EditError::NoColumn { track: 0, column: 3 });
    assert_eq!(refused(|p| p.move_column((0, 0), (1, 2))), EditError::NoColumn { track: 1, column: 2 });
    assert_eq!(refused(|p| p.move_column((0, 0), (5, 0))), EditError::NoTrack(5));
    assert_eq!(refused(|p| p.insert_rows(Scope::Track(2), 0, 1)), EditError::NoTrack(2));
    assert_eq!(refused(|p| p.delete_rows(Scope::Pattern, 16, 1)), EditError::NoRow { row: 16, rows: 16 });
    assert!(matches!(refused(|p| p.set_cell_text(place(0, 0, 0), "H-1")), EditError::Notation(_)));
    let odd = |p: &mut Pattern| {
        p.rows = 3;
        Ok(())
    };
    assert!(matches!(refused(odd), EditError::BadValue(_)), "an edit cannot leave columns of the wrong length");
    assert_eq!(song, before);
}

#[test]
fn cells_that_cannot_be_written_are_refused() {
    let Small { mut song, pattern, .. } = small();
    let bad = [
        NoteCell { note: Note::Key(120), ..NoteCell::default() },
        NoteCell { volume: Some(0x80), ..NoteCell::default() },
        NoteCell { pan: Some(0x81), ..NoteCell::default() },
        NoteCell { fx: [Fx { command: b'?', value: 0 }, Fx::default()], ..NoteCell::default() },
    ];
    for cell in bad {
        let refused = song.edit_pattern(pattern, |pattern| pattern.set_note(place(0, 0, 0), cell));
        assert!(matches!(refused, Err(EditError::BadValue(_))), "{cell:?}");
        let block = Cells { columns: vec![CellColumn::Notes(vec![cell])] };
        assert!(song.edit_pattern(pattern, |pattern| pattern.write_block(place(0, 0, 0), &block)).is_err());
    }
    let small = NoteCell { fx: [Fx { command: b'o', value: 1 }, Fx { command: 0, value: 9 }], ..NoteCell::default() };
    song.edit_pattern(pattern, |pattern| pattern.set_note(place(0, 0, 0), small)).unwrap();
    let kept = song.pattern(pattern).unwrap().note(place(0, 0, 0)).unwrap();
    assert_eq!(kept.fx, [Fx { command: b'O', value: 1 }, Fx::default()]);
}

#[test]
fn a_block_is_read_and_written_across_tracks_whatever_its_corners() {
    let Small { mut song, pattern, .. } = small();
    let block = Block { first: place(1, 0, 4), last: place(0, 1, 0) };
    let cells = song.pattern(pattern).unwrap().read_block(block).unwrap();
    assert_eq!((cells.columns.len(), cells.rows()), (3, 5));
    song.edit_pattern(pattern, |pattern| {
        pattern.clear_block(pattern.all().unwrap())?;
        pattern.write_block(place(0, 1, 9), &cells)
    })
    .unwrap();
    assert_eq!(sparse(&song, pattern), "09: ...  E-3  40~ | 8000\n");
}

#[test]
fn a_block_goes_only_where_it_fits_and_can_be_cut_down_to_that() {
    let Small { mut song, pattern, .. } = small();
    let whole = song.pattern(pattern).unwrap().all().unwrap();
    let mut cells = song.pattern(pattern).unwrap().read_block(whole).unwrap();
    let before = song.clone();
    let mut write = |at, cells: &Cells| song.edit_pattern(pattern, |pattern| pattern.write_block(at, cells));
    assert_eq!(write(place(0, 0, 8), &cells), Err(EditError::NoRow { row: 23, rows: 16 }));
    assert_eq!(write(place(0, 1, 0), &cells), Err(EditError::NoTrack(2)));
    cells.crop(2, 2);
    assert_eq!(write(place(0, 1, 0), &cells), Err(EditError::WrongColumn { track: 0, column: 2, wanted: "notes" }));
    cells.crop(2, 1);
    write(place(0, 1, 14), &cells).unwrap();
    assert_ne!(song, before);
    assert_eq!(sparse(&song, pattern).lines().last(), Some("0F: ... | FFFF"));
    assert!(sparse(&song, pattern).contains("0E: ...  C-3 01 7F\n"));
}

#[test]
fn rows_are_inserted_into_a_column_a_track_or_the_whole_pattern() {
    let Small { song, pattern, .. } = small();
    let after = |edit: fn(&mut Pattern) -> Edit| {
        let mut song = song.clone();
        song.edit_pattern(pattern, edit).unwrap();
        assert_eq!(song.pattern(pattern).unwrap().rows, 16);
        sparse(&song, pattern)
    };
    let column = after(|p| p.insert_rows(Scope::Column { track: 0, column: 0 }, 1, 2));
    assert_eq!(column, "00: C-3 01 7F  E-3  40~ | 8000\n06: G-3 .. .. .. .. O40\n08: ...  ===  80\n0A: ===\n0F: ... | FFFF\n");
    let track = after(|p| p.insert_rows(Scope::Track(0), 0, 1));
    assert_eq!(track, "00: ... | 8000\n01: C-3 01 7F  E-3  40~\n05: G-3 .. .. .. .. O40\n09: ===  ===  80\n0F: ... | FFFF\n");
    let all = after(|p| p.insert_rows(Scope::Pattern, 5, 1));
    assert_eq!(all, "00: C-3 01 7F  E-3  40~ | 8000\n04: G-3 .. .. .. .. O40\n09: ===  ===  80\n", "the last row falls out");
    let gone = after(|p| p.insert_rows(Scope::Pattern, 0, 1_000));
    assert_eq!(gone, "");
}

#[test]
fn deleted_rows_let_the_ones_below_move_up() {
    let Small { mut song, pattern, .. } = small();
    song.edit_pattern(pattern, |p| p.delete_rows(Scope::Pattern, 0, 4)).unwrap();
    assert_eq!(sparse(&song, pattern), "00: G-3 .. .. .. .. O40\n04: ===  ===  80\n0B: ... | FFFF\n");
    song.edit_pattern(pattern, |p| p.delete_rows(Scope::Column { track: 1, column: 0 }, 2, 9)).unwrap();
    assert_eq!(sparse(&song, pattern), "00: G-3 .. .. .. .. O40\n02: ... | FFFF\n04: ===  ===  80\n");
}

#[test]
fn curves_move_with_the_rows_of_the_whole_pattern_only() {
    let Small { mut song, bass, pattern, .. } = small();
    let curve = song.add_curve(pattern, target(bass, 0)).unwrap();
    song.edit_pattern(pattern, |pattern| {
        for at in [0.0, 4.5, 8.0] {
            add_point(&mut pattern.curves[curve].points, point(at, 0.5, Shape::Line))?;
        }
        Ok(())
    })
    .unwrap();
    let mut places = |edit: fn(&mut Pattern) -> Edit| {
        song.edit_pattern(pattern, edit).unwrap();
        song.pattern(pattern).unwrap().curves[curve].points.iter().map(|point| point.at).collect::<Vec<_>>()
    };
    assert_eq!(places(|p| p.insert_rows(Scope::Track(0), 0, 1)), [0.0, 4.5, 8.0]);
    assert_eq!(places(|p| p.insert_rows(Scope::Pattern, 2, 3)), [0.0, 7.5, 11.0]);
    assert_eq!(places(|p| p.delete_rows(Scope::Pattern, 7, 2)), [0.0, 9.0]);
}

#[test]
fn a_block_is_transposed_as_a_whole_or_not_at_all() {
    let Small { mut song, pattern, .. } = small();
    let first = Block { first: place(0, 0, 0), last: place(0, 0, 15) };
    song.edit_pattern(pattern, |pattern| pattern.transpose_block(first, 12)).unwrap();
    assert!(sparse(&song, pattern).starts_with("00: C-4 01 7F  E-3  40~ | 8000\n04: G-4 .. .. .. .. O40\n08: ===  ==="));
    let before = song.clone();
    let mut block = song.pattern(pattern).unwrap().all().unwrap();
    let refused = song.edit_pattern(pattern, |pattern| pattern.transpose_block(block, 65));
    assert_eq!(refused, Err(EditError::KeyOutOfRange { track: 0, column: 0, row: 4 }));
    let mut alone = song.pattern(pattern).unwrap().clone();
    assert!(alone.transpose_block(block, 65).is_err() && alone.transpose_block(block, i32::MIN).is_err());
    assert_eq!((&song, &alone), (&before, song.pattern(pattern).unwrap()));
    block.last.row = 0;
    song.edit_pattern(pattern, |pattern| pattern.transpose_block(block, 65)).unwrap();
}

#[test]
fn clearing_a_block_leaves_what_is_around_it() {
    let Small { mut song, pattern, .. } = small();
    let block = Block { first: place(0, 1, 0), last: place(0, 2, 7) };
    song.edit_pattern(pattern, |pattern| pattern.clear_block(block)).unwrap();
    assert_eq!(sparse(&song, pattern), "00: C-3 01 7F | 8000\n04: G-3 .. .. .. .. O40\n08: ===  ===  80\n0F: ... | FFFF\n");
    let outside = Block { first: place(0, 0, 0), last: place(0, 0, 16) };
    let refused = song.edit_pattern(pattern, |pattern| pattern.clear_block(outside));
    assert_eq!(refused, Err(EditError::NoRow { row: 16, rows: 16 }));
}

#[test]
fn a_pattern_without_columns_has_no_block() {
    let mut song = Song::new();
    let id = song.add_pattern("", 4, &[TrackSpec::values("")]).unwrap();
    assert_eq!(song.pattern(id).unwrap().all(), None);
}

#[test]
fn no_pattern_gets_so_big_that_its_file_could_not_be_opened_again() {
    let mut song = Song::new();
    let wide = |columns| [(0..columns).fold(TrackSpec::values("Wide"), |track, _| track.value(MachineId(0), MASTER_TEMPO))];
    let id = song.add_pattern("Most", 65_536, &wide(256)).unwrap();
    assert!(song.add_column(id, 0, 256, ColumnSpec::Notes).unwrap_err().to_string().contains("257 columns"));
    assert_eq!(song.pattern(id).unwrap().tracks[0].columns.len(), 256, "it is as it was");
    assert!(song.add_pattern("More", 65_536, &wide(257)).is_err());
    // Four of them are all that a song holds.
    let one = song.patterns[0].clone();
    song.patterns.extend([one.clone(), one.clone(), one]);
    assert!(song.copy_pattern(id).unwrap_err().to_string().contains("together"));
    assert!(song.add_pattern("One more", 1, &wide(1)).is_err());
    song.edit_pattern(id, |pattern| pattern.resize(64)).unwrap();
    song.copy_pattern(id).unwrap();
}
