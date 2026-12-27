use super::*;
use hum_link::{Happened, Play};
use hum_ui::{Action, Deed, FileRequest, RenderTo, RenderWhat, View};

/// The song plays: the pattern lies on a lane at beat 0 and at beat 8, and has four beats.
fn on_air(text: &str) -> Stage {
    let mut h = stage(text);
    let id = h.session.pattern.unwrap();
    h.ws.edit("Clips", |song| {
        let lane = song.add_lane("Lane");
        song.add_pattern_clip(lane, id, 0.0).map_err(|why| why.to_string())?;
        song.add_pattern_clip(lane, id, 8.0).map_err(|why| why.to_string())
    })
    .unwrap();
    h.fake().status.playing = true;
    h.now = 100.0;
    h
}

/// The row whose number is drawn in the colour of what plays.
fn lit(h: &mut Stage) -> Option<String> {
    let live = h.theme.live;
    let screen = h.draw();
    let row = (0..screen.rows()).find(|row| screen.cell(1, *row).is_some_and(|cell| cell.fg == live && cell.ch != ' '))?;
    Some(screen.text_at(1, row, 2))
}

#[test]
fn the_row_that_plays_is_shown_for_a_pattern_alone_and_for_the_song() {
    let mut h = on_air("");
    let id = h.session.pattern.unwrap();
    h.fake().status.pattern = Some((id, 5.7));
    assert_eq!(lit(&mut h).as_deref(), Some("05"));
    h.fake().status.pattern = None;
    h.fake().status.beat = 2.3;
    assert_eq!(lit(&mut h).as_deref(), Some("09"));
    h.fake().status.beat = 11.0;
    assert_eq!(lit(&mut h).as_deref(), Some("0C"));
    h.fake().status.beat = 5.0;
    assert_eq!(lit(&mut h), None, "no clip plays the pattern there");
    h.fake().status.beat = 0.0;
    h.fake().status.playing = false;
    assert_eq!(lit(&mut h), None);
}

#[test]
fn another_pattern_that_plays_alone_lights_nothing_here() {
    let mut h = on_air("");
    let other = add_pattern(&mut h, "Two", 16, &[TrackSpec::notes("Bass", BASS, 1)], "");
    h.fake().status.pattern = Some((other, 3.0));
    assert_eq!(lit(&mut h), None);
}

#[test]
fn a_note_played_while_recording_goes_into_the_row_that_plays_and_says_how_late_it_came() {
    let mut h = on_air("");
    h.session.record = true;
    put(&mut h, 0, 0, Stop::Note, 9);
    h.fake().status.beat = 1.125; // Row 4 and a half.
    h.hold(C);
    assert_eq!(text(&h), "04: C-4 01 .. .. 80");
    assert_eq!(at(&h).3, 9, "the cursor stays");
    h.fake().status.beat = 1.75;
    h.release(C);
    assert_eq!(text(&h), "04: C-4 01 .. .. 80\n07: ===");
    assert!(pattern(&h).tracks[0].columns.iter().any(|c| matches!(c, Column::Notes(n) if n.shown.delay)), "what came late is seen");
}

#[test]
fn without_record_a_note_typed_while_the_song_plays_goes_to_the_cursor() {
    let mut h = on_air("");
    h.fake().status.beat = 1.0;
    put(&mut h, 0, 0, Stop::Note, 9);
    h.tap(C);
    assert_eq!(text(&h), "09: C-4 01");
}

#[test]
fn notes_of_a_midi_keyboard_are_recorded_at_the_beat_they_were_played() {
    let mut h = on_air("");
    h.session.record = true;
    h.fake().status.beat = 9.5; // The news come later than the note.
    let on = |key| Happened::NotePlayed { instrument: BASS, key, velocity: 0.5, beat: 9.0 };
    h.with(|view, ctx| view.happened(ctx, &on(62)));
    assert_eq!(text(&h), "04: D-4 01 40".replace("D-4", "D-5"));
    let off = Happened::NoteReleased { instrument: BASS, key: 62, beat: 9.25 };
    h.with(|view, ctx| view.happened(ctx, &off));
    assert_eq!(text(&h), "04: D-5 01 40\n05: ===");
}

#[test]
fn two_notes_held_at_once_are_recorded_side_by_side() {
    let mut h = on_air("");
    h.session.record = true;
    put(&mut h, 1, 0, Stop::Note, 0);
    h.session.instrument = LEAD;
    h.hold(C);
    h.hold(E);
    assert_eq!(text(&h), "00: ... | C-4 02  E-4 02");
}

#[test]
fn with_the_song_stopped_a_midi_keyboard_types_at_the_cursor_only_while_recording() {
    let mut h = stage("");
    let played = Happened::NotePlayed { instrument: LEAD, key: 60, velocity: 1.0, beat: 0.0 };
    h.with(|view, ctx| view.happened(ctx, &played));
    assert_eq!(text(&h), "");
    h.session.record = true;
    h.with(|view, ctx| view.happened(ctx, &played));
    assert_eq!(text(&h), "00: C-5 02 7F");
    assert_eq!(at(&h).3, 1);
}

fn strike(h: &mut Stage, key: u8, beat: f64) {
    let played = Happened::NotePlayed { instrument: BASS, key, velocity: 0.5, beat };
    h.with(|view, ctx| view.happened(ctx, &played));
}

#[test]
fn a_note_for_a_pattern_that_plays_alone_goes_where_it_was_played_and_not_where_the_news_find_it() {
    let mut h = on_air("");
    let id = h.session.pattern.unwrap();
    h.session.record = true;
    h.fake().status.pattern = Some((id, 9.5));
    strike(&mut h, 60, 1.0);
    let off = Happened::NoteReleased { instrument: BASS, key: 60, beat: 1.75 };
    h.with(|view, ctx| view.happened(ctx, &off));
    // The pattern has four beats, and goes round.
    strike(&mut h, 62, 4.0 * 7.0 + 0.5);
    assert_eq!(text(&h), "02: D-5 01 40\n04: C-5 01 40\n07: ===");
}

#[test]
fn a_key_typed_while_recording_goes_to_the_row_that_is_heard() {
    let mut h = on_air("");
    let id = h.session.pattern.unwrap();
    h.session.record = true;
    (h.fake().status.beat, h.fake().status.ahead) = (1.125, 0.125);
    h.tap(C);
    assert_eq!(text(&h), "04: C-4 01\n05: ===");
    let mut h = on_air("");
    h.session.record = true;
    (h.fake().status.pattern, h.fake().status.ahead) = (Some((id, 0.5)), 0.375);
    h.hold(C);
    assert_eq!(text(&h), "0F: C-4 01", "it is still heard before it went round");
}

#[test]
fn a_chord_played_while_recording_gets_the_columns_that_it_needs_and_notes_that_overlap_do_not() {
    let mut h = on_air("");
    h.session.record = true;
    strike(&mut h, 60, 1.0);
    strike(&mut h, 64, 1.0);
    h.now += 0.02;
    strike(&mut h, 67, 1.0);
    assert_eq!(text(&h), "04: C-5 01 40  E-5 01 40  G-5 01 40");
    let mut h = on_air("");
    h.session.record = true;
    strike(&mut h, 60, 1.0);
    h.now += 0.2;
    strike(&mut h, 62, 1.5);
    assert_eq!(text(&h), "04: C-5 01 40\n06: D-5 01 40");
}

#[test]
fn a_chord_from_a_midi_keyboard_stays_in_the_row_of_the_cursor_while_the_song_stands() {
    let mut h = stage("");
    h.session.record = true;
    for key in [60, 64, 67] {
        strike(&mut h, key, 0.0);
        h.now += 0.01;
        assert_eq!(at(&h), (0, 0, Stop::Note, 1), "on by the step, once");
    }
    h.now += 0.2;
    strike(&mut h, 62, 0.0);
    assert_eq!(text(&h), "00: C-5 01 40  E-5 01 40  G-5 01 40\n01: D-5 01 40");
    assert_eq!(at(&h), (0, 0, Stop::Note, 2));
}

#[test]
fn a_note_that_the_engine_reports_back_is_not_written_twice() {
    let mut h = stage("");
    h.session.record = true;
    h.hold(C);
    let echo = Happened::NotePlayed { instrument: BASS, key: 48, velocity: 0.8, beat: 0.0 };
    h.with(|view, ctx| view.happened(ctx, &echo));
    assert_eq!(text(&h), "00: C-4 01");
    assert_eq!(at(&h).3, 1);
}

#[test]
fn play_the_row_sounds_every_track_and_moves_on() {
    let mut h = stage("00: C-4 01 | C-5 02  E-5\n01: D-4");
    h.fake().calls.clear();
    h.key(hum_screen::input::KeyEvent::typed('8').at(Physical::Digit8));
    assert_eq!(h.fake().calls, ["note_on 1 48", "note_on 2 60", "note_on 2 64"]);
    assert_eq!(at(&h), (0, 0, Stop::Note, 1));
    h.release(Physical::Digit8);
    assert!(h.fake().called("note_off 2 64"));
    h.fake().calls.clear();
    put(&mut h, 0, 1, Stop::Value(0), 0);
    keys(&mut h, "Ctrl+Enter");
    assert!(h.fake().called("note_on 1 48"), "a key that works in every field");
}

#[test]
fn four_plays_the_note_under_the_cursor_with_the_instrument_named_above_it() {
    let mut h = stage("00: C-4 02\n03: G-4");
    put(&mut h, 0, 0, Stop::Note, 3);
    h.fake().calls.clear();
    h.tap(Physical::Digit4);
    assert_eq!(h.fake().calls, ["note_on 2 55", "note_off 2 55"]);
    assert_eq!(at(&h).3, 3);
}

#[test]
fn playing_begins_at_the_top_or_at_the_cursor_and_goes_round() {
    let mut h = stage("");
    let id = h.session.pattern.unwrap();
    put(&mut h, 0, 0, Stop::Note, 6);
    keys(&mut h, "F6 F7 F8");
    for call in [format!("play pattern {} 0 true", id.0), format!("play pattern {} 6 true", id.0), "stop".to_owned()] {
        assert!(h.fake().called(&call), "{call}");
    }
    let from_cursor = h.with(|view, ctx| view.play_from_cursor(ctx));
    assert_eq!(from_cursor, Some(Play::Pattern { pattern: id, from_row: 6, looped: true }));
}

#[test]
fn following_keeps_the_playing_row_in_the_middle_until_the_cursor_is_used() {
    let mut h = stage_of(128, |_| vec![TrackSpec::notes("Bass", BASS, 1)], "");
    let id = h.session.pattern.unwrap();
    h.fake().status.playing = true;
    h.fake().status.pattern = Some((id, 64.0));
    h.now = 10.0;
    h.draw();
    let middle = i64::from(h.view.grid.cells.rows / 2);
    assert_eq!(h.view.grid.top, 64 - middle);
    h.press(Key::Down);
    h.draw();
    assert_eq!(h.view.grid.top, 0, "one works at the cursor");
    h.now = 13.0;
    h.draw();
    assert_eq!(h.view.grid.top, 64 - middle, "and after a while the view goes back to what plays");
    keys(&mut h, "Ctrl+F");
    h.now = 20.0;
    h.draw();
    assert_eq!(h.view.grid.top, 0);
}

#[test]
fn the_view_goes_on_to_the_next_pattern_of_the_lane() {
    let mut h = on_air("");
    let first = h.session.pattern.unwrap();
    let next = add_pattern(&mut h, "Two", 16, &[TrackSpec::notes("Bass", BASS, 1)], "");
    let lane = h.song().lanes[0].id;
    h.ws.edit("Clip", |song| song.add_pattern_clip(lane, next, 4.0).map_err(|why| why.to_string())).unwrap();
    h.fake().status.beat = 1.0;
    h.draw();
    assert_eq!(h.session.pattern, Some(first));
    h.fake().status.beat = 5.0;
    h.draw();
    assert_eq!(h.session.pattern, Some(next));
    assert_eq!(lit(&mut h).as_deref(), Some("04"));
}

/// The song has a second lane with a pattern "Two" at beat 4, where the first lane has nothing.
fn two_lanes() -> (Stage, PatternId, PatternId) {
    let mut h = on_air("");
    h.fake().status.playing = false;
    let first = h.session.pattern.unwrap();
    let other = add_pattern(&mut h, "Two", 16, &[TrackSpec::notes("Bass", BASS, 1)], "");
    h.ws.edit("Clip", |song| {
        let lane = song.add_lane("Other");
        song.add_pattern_clip(lane, other, 4.0).map_err(|why| why.to_string())
    })
    .unwrap();
    (h, first, other)
}

#[test]
fn when_the_song_starts_the_view_goes_to_a_pattern_that_plays() {
    let (mut h, first, other) = two_lanes();
    h.draw();
    (h.fake().status.playing, h.fake().status.beat) = (true, 4.5);
    h.draw();
    assert_eq!(h.session.pattern, Some(other));
    assert_eq!(lit(&mut h).as_deref(), Some("02"));
    // Without the wish to follow it stays, and says what plays.
    h.fake().status.playing = false;
    h.draw();
    (h.session.pattern, h.session.follow) = (Some(first), false);
    h.draw();
    h.fake().status.playing = true;
    assert!(h.shows("Not playing now. Plays: 01 Two"), "{}", h.text());
    assert_eq!(h.session.pattern, Some(first));
}

#[test]
fn a_pattern_opened_while_the_song_plays_another_one_is_shown() {
    let (mut h, first, _) = two_lanes();
    h.draw();
    h.with(|view, ctx| view.leave(ctx));
    (h.fake().status.playing, h.fake().status.beat) = (true, 4.5);
    h.with(|view, ctx| view.enter(ctx));
    h.draw();
    assert_eq!(h.session.pattern, Some(first));
    assert!(h.shows("Not playing now. Plays: 01 Two"));
    h.fake().status.beat = 20.0;
    assert!(h.shows("Not playing now") && !h.shows("Plays:"));
}

#[test]
fn leaving_the_view_ends_what_sounds() {
    let mut h = stage("00: C-4");
    h.hold(C);
    h.with(|view, ctx| view.leave(ctx));
    assert!(h.fake().called("note_off 1 48"));
}

fn cutoff(h: &Stage) -> hum_song::ParamTarget {
    hum_song::ParamTarget { machine: h.song().instrument(BASS).unwrap().machine, param: 0 }
}

#[test]
fn a_knob_moved_while_recording_goes_into_its_column_where_the_song_is() {
    let mut h = on_air("06: ...  11~");
    let moved = |plain: f64, h: &Stage| Happened::ParamMoved { target: cutoff(h), plain };
    h.fake().status.beat = 1.5;
    let what = moved(0.5, &h);
    h.with(|view, ctx| view.happened(ctx, &what));
    assert_eq!(text(&h), "06: ...  11~", "not without Record");
    h.session.record = true;
    h.with(|view, ctx| view.happened(ctx, &what));
    assert_eq!(text(&h), "06: ...  80~");
    h.fake().status.beat = 5.0;
    h.with(|view, ctx| view.happened(ctx, &what));
    assert_eq!(text(&h), "06: ...  80~", "the pattern does not play there");
    // The song stands: only the column under the cursor takes it.
    h.fake().status.playing = false;
    let what = moved(1.0, &h);
    h.with(|view, ctx| view.happened(ctx, &what));
    assert_eq!(text(&h), "06: ...  80~");
    put(&mut h, 0, 1, Stop::Value(0), 2);
    h.with(|view, ctx| view.happened(ctx, &what));
    assert_eq!(text(&h), "02: ...  FF\n06: ...  80~");
}

#[test]
fn the_value_a_parameter_has_now_is_written_with_one_key() {
    let mut h = stage("");
    let target = cutoff(&h);
    h.ws.edit("Set", |song| song.set_param(target, 0.25).map_err(|why| why.to_string())).unwrap();
    put(&mut h, 0, 1, Stop::Value(1), 3);
    keys(&mut h, "Ctrl+W");
    h.fake().live.insert(target, 0.75);
    keys(&mut h, "Ctrl+W");
    assert_eq!(text(&h), "03: ...  40\n04: ...  BF", "what the engine says goes before what the song holds");
    assert_eq!(at(&h), (0, 1, Stop::Value(0), 5));
}

#[test]
fn a_pattern_chosen_by_hand_stays_though_the_song_plays_another_one() {
    let mut h = on_air("");
    let other = add_pattern(&mut h, "Two", 16, &[TrackSpec::notes("Bass", BASS, 1)], "");
    h.fake().status.beat = 1.0;
    h.draw();
    keys(&mut h, "Ctrl+Right");
    h.now += 60.0;
    h.draw();
    assert_eq!(h.session.pattern, Some(other));
}

/// What was asked to be rendered: the pattern, and the new sample's name if it is to be one.
fn renders(h: &mut Stage) -> Vec<(PatternId, Option<String>)> {
    let asked = h.take_actions().into_iter().filter_map(|action| match action {
        Action::Do(Deed::Render { what: RenderWhat::Pattern(id), to: RenderTo::Sample(name), .. }) => Some((id, Some(name))),
        Action::Ask(FileRequest::RenderFile { what: RenderWhat::Pattern(id), .. }) => Some((id, None)),
        _ => None,
    });
    asked.collect()
}

#[test]
fn the_list_of_patterns_renders_the_marked_one_to_a_sample_or_to_a_file() {
    let mut h = stage("00: C-4");
    let one = h.session.pattern.unwrap();
    let two = add_pattern(&mut h, "Two", 4, &[TrackSpec::notes("Bass", BASS, 1)], "");
    keys(&mut h, "Ctrl+P");
    assert!(h.shows("Ctrl+R to a sample") && h.shows("Ctrl+Shift+R to a file"), "{}", h.text());
    keys(&mut h, "Down Ctrl+R");
    assert_eq!(renders(&mut h), [(two, Some("Two".into()))]);
    keys(&mut h, "Up Ctrl+R");
    assert_eq!(renders(&mut h), [(one, Some("One".into()))], "the list stays for the next one");
    keys(&mut h, "Down Ctrl+Shift+R");
    assert_eq!(renders(&mut h), [(two, None)]);
    assert_eq!(h.session.pattern, Some(one), "rendering does not open the pattern");
    keys(&mut h, "Esc Ctrl+Shift+R");
    assert_eq!(renders(&mut h), [(one, None)], "without the list: the pattern that is open");
    // Other lists have nothing to render.
    keys(&mut h, "Alt+I");
    assert!(!h.shows("Ctrl+R"));
    h.press_with(Mods::CTRL, Key::Char('r'));
    assert_eq!(renders(&mut h), []);
}

#[test]
fn the_list_of_patterns_is_there_again_after_the_question_for_a_file() {
    let mut h = stage("00: C-4");
    let two = add_pattern(&mut h, "Two", 4, &[TrackSpec::notes("Bass", BASS, 1)], "");
    let visit = |h: &mut Stage| {
        h.with(|view, ctx| view.leave(ctx));
        h.with(|view, ctx| view.come_back(ctx));
    };
    keys(&mut h, "Ctrl+P Down Ctrl+Shift+R");
    assert_eq!(renders(&mut h), [(two, None)]);
    visit(&mut h);
    assert!(h.shows("Ctrl+Shift+R to a file"), "{}", h.text());
    keys(&mut h, "Ctrl+R");
    assert_eq!(renders(&mut h), [(two, Some("Two".into()))], "the same one is marked");
    visit(&mut h);
    assert!(!h.shows("Ctrl+Shift+R to a file"), "a screen that was chosen by hand closes the list");
    // The question is left by the key of another screen: later one comes to the editor and not to the list.
    keys(&mut h, "Ctrl+P Ctrl+Shift+R");
    h.with(|view, ctx| view.leave(ctx));
    h.with(|view, ctx| view.enter(ctx));
    assert!(!h.shows("Ctrl+Shift+R to a file"));
    visit(&mut h);
    assert!(!h.shows("Ctrl+Shift+R to a file"), "nor by a way back much later");
}
