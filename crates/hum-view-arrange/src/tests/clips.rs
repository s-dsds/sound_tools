//! Placing, moving, stretching, splitting and copying clips: the same keys give the same song in both orientations.

use super::*;
use hum_screen::input::{Key, Mods, Physical};
use hum_ui::{Action, FileRequest, View, Which};

/// The key that goes later in time, and the one that goes to the lane after.
fn later(bench: &Bench) -> Key {
    if bench.session.horizontal { Key::Right } else { Key::Down }
}

fn after(bench: &Bench) -> Key {
    if bench.session.horizontal { Key::Down } else { Key::Right }
}

#[test]
fn two_digits_put_a_pattern_at_its_own_length_and_go_on_behind_it() {
    for mut bench in both() {
        at(&mut bench, BASS, 16.0);
        bench.type_text("01");
        assert_eq!(clips(&bench, BASS), [(8.0, 8.0), (16.0, 8.0)]);
        assert_eq!(bench.session.beat, 24.0);
        bench.type_text("0002");
        assert_eq!(numbers(&bench, BASS), [2, 1, 0, 2]);
        assert_eq!(clips(&bench, BASS)[2..], [(24.0, 16.0), (40.0, 8.0)]);
        assert_eq!(bench.ws.undo().as_deref(), Some("Place pattern"));
    }
}

#[test]
fn the_top_row_types_digits_on_a_french_keyboard_too() {
    let mut bench = down();
    at(&mut bench, BASS, 16.0);
    for (sign, place) in [('à', Physical::Digit0), ('&', Physical::Digit1)] {
        bench.key(hum_screen::input::KeyEvent::typed(sign).at(place));
    }
    assert_eq!(numbers(&bench, BASS), [2, 1]);
}

#[test]
fn a_number_no_pattern_has_puts_nothing() {
    let mut bench = down();
    bench.type_text("7F");
    assert_eq!(bench.said(), ["There is no pattern 7F; N makes a new one"]);
    assert_eq!(numbers(&bench, DRUMS), [0, 1]);
}

#[test]
fn a_pattern_put_into_a_clip_ends_it_and_lasts_until_the_next() {
    for mut bench in both() {
        at(&mut bench, DRUMS, 8.0);
        bench.type_text("00");
        assert_eq!(clips(&bench, DRUMS), [(0.0, 8.0), (8.0, 8.0), (16.0, 8.0)]);
        assert_eq!(numbers(&bench, DRUMS), [0, 0, 1]);
    }
}

#[test]
fn a_number_typed_over_a_block_fills_it() {
    for mut bench in both() {
        let (later, after) = (later(&bench), after(&bench));
        at(&mut bench, DRUMS, 32.0);
        for key in [later, later, later, after] {
            bench.press_with(Mods::SHIFT, key);
        }
        bench.type_text("01");
        assert_eq!(clips(&bench, DRUMS)[2], (32.0, 16.0));
        assert_eq!(clips(&bench, BASS)[1], (32.0, 16.0));
    }
}

#[test]
fn a_pattern_is_found_in_the_list_by_typing_its_name() {
    let mut bench = down();
    at(&mut bench, VOICE, 32.0);
    bench.press(Key::Enter);
    assert!(bench.shows("Pattern to put here"));
    bench.type_text("lin");
    bench.press(Key::Enter);
    assert_eq!(numbers(&bench, VOICE), [2]);
}

#[test]
fn enter_opens_the_pattern_or_the_sample_under_the_cursor() {
    for mut bench in both() {
        at(&mut bench, DRUMS, 20.0);
        bench.press(Key::Enter);
        assert_eq!(bench.session.pattern, Some(FILL));
        at(&mut bench, VOICE, 8.0);
        bench.press(Key::Enter);
        assert_eq!(bench.session.sample, Some(TAKE));
        assert!(matches!(bench.take_actions()[..], [Action::Show(Which::Pattern), Action::Show(Which::Samples)]));
    }
}

#[test]
fn a_new_pattern_has_a_track_for_the_instrument_and_is_opened() {
    for mut bench in both() {
        at(&mut bench, BASS, 16.0);
        bench.press(Key::Char('n'));
        let new = bench.song().patterns.last().unwrap().clone();
        assert_eq!((new.rows, new.tracks.len(), new.tracks[0].instrument), (64, 1, 1));
        assert_eq!(bench.session.pattern, Some(new.id));
        assert_eq!(clips(&bench, BASS), [(8.0, 8.0), (16.0, 16.0)]);
        assert!(matches!(bench.take_actions()[..], [Action::Show(Which::Pattern)]));
    }
}

#[test]
fn a_new_pattern_in_an_empty_song_brings_its_lane() {
    let mut bench = Harness::new(ArrangeView::new());
    bench.press(Key::Char('n'));
    assert_eq!(bench.song().lanes.len(), 1);
    assert_eq!(bench.song().lanes[0].clips.len(), 1);
    bench.ws.undo();
    assert_eq!((bench.song().lanes.len(), bench.song().patterns.len()), (0, 0), "all of it was one step");
}

#[test]
fn a_clip_can_get_a_pattern_of_its_own() {
    let mut bench = down();
    bench.type_text("");
    bench.press_with(Mods::SHIFT, Key::Char('N'));
    assert_eq!(numbers(&bench, DRUMS), [3, 1]);
    assert_eq!(bench.song().patterns[3].name, "Beat copy");
}

#[test]
fn clips_move_in_time_and_between_lanes_and_the_cursor_goes_with_them() {
    for mut bench in both() {
        let (later, after) = (later(&bench), after(&bench));
        at(&mut bench, DRUMS, 16.0);
        bench.press_with(Mods::ALT, later);
        bench.press_with(Mods::ALT, after);
        assert_eq!(clips(&bench, BASS), [(8.0, 8.0), (20.0, 8.0)]);
        assert_eq!((bench.session.beat, bench.session.lane), (20.0, Some(BASS)));
        bench.press_with(Mods::ALT | Mods::SHIFT, later);
        assert!((clips(&bench, BASS)[1].0 - 20.0 - 1.0 / 96.0).abs() < 1e-9);
    }
}

#[test]
fn clips_never_leave_the_song() {
    let mut bench = down();
    bench.press_with(Mods::ALT, Key::Up);
    bench.press_with(Mods::ALT, Key::Left);
    assert_eq!(clips(&bench, DRUMS), [(0.0, 16.0), (16.0, 8.0)]);
}

#[test]
fn a_sound_clip_brings_a_tape_machine_to_the_lane_it_moves_to() {
    let mut bench = down();
    at(&mut bench, VOICE, 4.0);
    bench.press_with(Mods::ALT, Key::Left);
    let tape = bench.song().lane(BASS).unwrap().tape.expect("a tape");
    assert_eq!(bench.song().machine(tape).unwrap().kind, MachineKind::Tape);
    assert!(bench.song().cables.iter().any(|cable| cable.from == tape && cable.to == MachineId(0)));
}

#[test]
fn clips_get_longer_and_shorter_by_a_row_and_back_to_their_own_length() {
    for mut bench in both() {
        let longer = later(&bench);
        at(&mut bench, DRUMS, 16.0);
        for _ in 0..3 {
            bench.press_with(Mods::CTRL | Mods::SHIFT, longer);
        }
        assert_eq!(clips(&bench, DRUMS)[1], (16.0, 20.0));
        bench.press(Key::Char('t'));
        assert_eq!(clips(&bench, DRUMS)[1], (16.0, 8.0));
        // The voice cannot go on where its sample ends.
        at(&mut bench, VOICE, 4.0);
        bench.press_with(Mods::CTRL | Mods::SHIFT, longer);
        assert_eq!(clips(&bench, VOICE), [(4.0, 8.0)]);
    }
}

#[test]
fn a_split_leaves_both_halves_playing_what_they_played() {
    for mut bench in both() {
        at(&mut bench, DRUMS, 4.0);
        bench.press(Key::Char('s'));
        assert_eq!(clips(&bench, DRUMS), [(0.0, 4.0), (4.0, 12.0), (16.0, 8.0)]);
        let second = bench.song().lane(DRUMS).unwrap().clips.iter().find(|clip| clip.start == 4.0).unwrap();
        assert_eq!(second.content, ClipContent::Pattern { pattern: BEAT, first_row: 16 });
        at(&mut bench, VOICE, 8.0);
        bench.press(Key::Char('s'));
        assert_eq!(clips(&bench, VOICE), [(4.0, 4.0), (8.0, 4.0)]);
        let second = bench.song().lane(VOICE).unwrap().clips.iter().find(|clip| clip.start == 8.0).unwrap().id;
        assert_eq!((audio(&bench, SUNG).offset, audio(&bench, second).offset), (0.0, 2.0));
    }
}

#[test]
fn a_fade_never_lasts_longer_than_what_is_left_of_its_clip() {
    let faded = || {
        let mut song = song();
        edit::each_sound(&mut song, &[SUNG], |_, audio, _| audio.fade_out = 3.0).unwrap();
        song
    };
    let fade = |song: &Song| match &edit::find_clip(song, SUNG).unwrap().1.content {
        ClipContent::Audio(audio) => audio.fade_out,
        _ => panic!(),
    };
    let mut typed = faded();
    edit::place_pattern(&mut typed, VOICE, 6.0, 4.0, FILL, None).unwrap();
    let mut cut = faded();
    edit::remove_time(&mut cut, None, 6.0, 4.0).unwrap();
    assert_eq!((fade(&typed), fade(&cut)), (1.0, 2.0), "a second is left, and two");
}

/// The offset of a clip that runs backwards counts from the end of its sample: so the tape machine plays it.
#[test]
fn a_clip_that_runs_backwards_is_cut_and_trimmed_as_the_tape_plays_it() {
    let mut song = song();
    edit::move_ends(&mut song, &[SUNG], -2.0).unwrap();
    edit::each_sound(&mut song, &[SUNG], edit::turn).unwrap();
    let offset = |song: &Song, id| match &edit::find_clip(song, id).unwrap().1.content {
        ClipContent::Audio(audio) => audio.offset,
        _ => panic!(),
    };
    assert_eq!(offset(&song, SUNG), 1.0, "it still plays the first three of its four seconds, the third one first");
    let half = edit::split_clips(&mut song, &[SUNG], 6.0).unwrap()[0];
    assert_eq!((offset(&song, SUNG), offset(&song, half)), (1.0, 2.0));
    edit::move_starts(&mut song, &[half], 1.0).unwrap();
    assert_eq!(offset(&song, half), 2.5);
    edit::move_ends(&mut song, &[half], 100.0).unwrap();
    assert_eq!(edit::find_clip(&song, half).unwrap().1.length, 3.0, "a second and a half is left");
    edit::each_sound(&mut song, &[SUNG], edit::turn).unwrap();
    assert_eq!(offset(&song, SUNG), 2.0, "forwards again it plays the same second");
}

#[test]
fn sound_keeps_its_time_under_a_tempo_that_moves() {
    let mut song = song();
    let tempo = EnvTarget::Param(ParamTarget { machine: song.master_id(), param: MASTER_TEMPO });
    let envelope = edit::add_envelope(&mut song, DRUMS, tempo).unwrap();
    let to = |bpm: f64| edit::param(&song, tempo).unwrap().normalized(bpm) as f32;
    let (slow, fast) = (to(60.0), to(180.0));
    edit::set_point(&mut song, envelope, 0.0, slow).unwrap();
    edit::set_point(&mut song, envelope, 16.0, fast).unwrap();
    for (from, seconds) in [(0.0, 3.0), (5.5, 7.0), (12.0, 9.0), (10.0, -4.0), (40.0, 1.0)] {
        let beats = edit::beats(&song, from, seconds);
        assert!((edit::seconds(&song, from, beats) - seconds).abs() < 1e-6, "{seconds} s from {from}: {beats}");
    }
    let id = edit::place_sample(&mut song, BASS, 20.0, TAKE).unwrap();
    assert!((edit::find_clip(&song, id).unwrap().1.length - 12.0).abs() < 1e-3, "four seconds at three beats a second");
    let id = edit::place_sample(&mut song, BASS, 0.0, TAKE).unwrap();
    let half = edit::split_clips(&mut song, &[id], 3.0).unwrap()[0];
    let ClipContent::Audio(audio) = &edit::find_clip(&song, half).unwrap().1.content else { panic!() };
    assert!((audio.offset - edit::seconds(&song, 0.0, 3.0)).abs() < 1e-9 && audio.offset > 2.0, "{}", audio.offset);
}

#[test]
fn duplicating_goes_on_behind_what_was_there_each_time() {
    for mut bench in both() {
        at(&mut bench, DRUMS, 16.0);
        bench.press_with(Mods::CTRL, Key::Char('d'));
        bench.press_with(Mods::CTRL, Key::Char('d'));
        assert_eq!(clips(&bench, DRUMS), [(0.0, 16.0), (16.0, 8.0), (24.0, 8.0), (32.0, 8.0)]);
        assert_eq!(bench.session.beat, 32.0);
    }
}

#[test]
fn a_block_of_several_lanes_is_copied_and_pasted_as_it_was() {
    for mut bench in both() {
        let (later, after) = (later(&bench), after(&bench));
        at(&mut bench, DRUMS, 0.0);
        for key in [later, later, later, after] {
            bench.press_with(Mods::SHIFT, key);
        }
        bench.press_with(Mods::CTRL, Key::Char('c'));
        at(&mut bench, DRUMS, 32.0);
        bench.view.unmark();
        bench.press_with(Mods::CTRL, Key::Char('v'));
        assert_eq!(clips(&bench, DRUMS)[2], (32.0, 16.0));
        assert_eq!(clips(&bench, BASS)[1], (40.0, 8.0));
        assert_eq!(bench.view.picks.len(), 2, "what was pasted is picked");
    }
}

#[test]
fn pasting_takes_the_place_of_what_is_there() {
    let mut bench = down();
    at(&mut bench, DRUMS, 16.0);
    bench.press_with(Mods::CTRL, Key::Char('c'));
    at(&mut bench, DRUMS, 4.0);
    bench.press_with(Mods::CTRL, Key::Char('v'));
    assert_eq!(clips(&bench, DRUMS), [(0.0, 4.0), (4.0, 8.0), (12.0, 4.0), (16.0, 8.0)]);
}

#[test]
fn cutting_and_deleting_leave_a_gap() {
    for mut bench in both() {
        bench.press_with(Mods::CTRL, Key::Char('x'));
        assert_eq!(clips(&bench, DRUMS), [(16.0, 8.0)]);
        at(&mut bench, DRUMS, 16.0);
        bench.press(Key::Delete);
        assert_eq!(clips(&bench, DRUMS), []);
        bench.press(Key::Delete);
        assert_eq!(bench.said().last(), Some(&"There is no clip here"));
    }
}

#[test]
fn clips_are_picked_one_by_one_and_all_change_together() {
    let mut bench = down();
    bench.press_with(Mods::CTRL, Key::Space);
    at(&mut bench, BASS, 8.0);
    bench.press_with(Mods::CTRL, Key::Space);
    bench.press(Key::Down);
    bench.press(Key::Char('m'));
    let muted = |bench: &Bench, id| edit::find_clip(bench.song(), id).unwrap().1.muted;
    assert!(muted(&bench, C1) && muted(&bench, C3) && !muted(&bench, C2));
    bench.press(Key::Char('u'));
    assert!(bench.view.picks.is_empty());
    bench.press_with(Mods::CTRL, Key::Char('a'));
    assert_eq!(bench.view.picks, [C3]);
    bench.press_with(Mods::CTRL, Key::Char('a'));
    assert_eq!(bench.view.picks.len(), 4);
}

#[test]
fn time_is_inserted_and_taken_out_in_one_lane_or_all() {
    for mut bench in both() {
        bench.ws.edit("Marker", |song| Ok(edit::set_marker(song, 8.0, "Drop"))).unwrap();
        at(&mut bench, DRUMS, 16.0);
        bench.press(Key::Insert);
        assert_eq!(clips(&bench, DRUMS), [(0.0, 16.0), (20.0, 8.0)]);
        assert_eq!(clips(&bench, BASS), [(8.0, 8.0)]);
        bench.press(Key::Backspace);
        assert_eq!(clips(&bench, DRUMS), [(0.0, 16.0), (16.0, 8.0)]);
        at(&mut bench, DRUMS, 4.0);
        bench.press_with(Mods::CTRL, Key::Insert);
        assert_eq!((clips(&bench, BASS), clips(&bench, VOICE)), (vec![(12.0, 8.0)], vec![(8.0, 8.0)]));
        assert_eq!(bench.song().markers[0].at, 12.0);
        bench.press_with(Mods::CTRL, Key::Backspace);
        assert_eq!((clips(&bench, BASS), clips(&bench, VOICE)), (vec![(8.0, 8.0)], vec![(4.0, 8.0)]));
        assert_eq!(clips(&bench, DRUMS), [(0.0, 12.0), (16.0, 8.0)], "what played into the row got shorter by it");
        assert_eq!(bench.song().markers[0].at, 8.0);
    }
}

#[test]
fn the_loop_is_set_from_the_block_and_switched() {
    for mut bench in both() {
        let later = later(&bench);
        at(&mut bench, BASS, 8.0);
        bench.press_with(Mods::SHIFT, later);
        bench.press(Key::Char('l'));
        assert_eq!((bench.song().loop_on, bench.song().loop_start, bench.song().loop_end), (true, 8.0, 16.0));
        bench.press_with(Mods::SHIFT, Key::Char('L'));
        assert!(!bench.song().loop_on);
    }
}

#[test]
fn markers_are_named_renamed_and_visited() {
    let mut bench = down();
    at(&mut bench, DRUMS, 16.0);
    bench.press(Key::Char('k'));
    bench.type_text("Drop");
    bench.press(Key::Enter);
    assert_eq!(bench.song().markers, [Marker { at: 16.0, name: "Drop".into() }]);
    assert!(bench.shows("Drop"));
    bench.press(Key::Home);
    bench.press(Key::Char('j'));
    assert_eq!(bench.session.beat, 16.0);
    bench.press(Key::Char('k'));
    bench.type_text("Break");
    bench.press(Key::Enter);
    assert_eq!(bench.song().markers.len(), 1);
    bench.press_with(Mods::SHIFT, Key::Char('K'));
    assert!(bench.song().markers.is_empty());
}

#[test]
fn lanes_are_added_named_moved_muted_and_removed() {
    for mut bench in both() {
        let after = after(&bench);
        bench.press_with(Mods::CTRL, Key::Enter);
        bench.press(Key::Char('r'));
        bench.type_text("Pads");
        bench.press(Key::Enter);
        let names = |bench: &Bench| bench.song().lanes.iter().map(|lane| lane.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&bench), ["Drums", "Pads", "Bass", "Voice"]);
        bench.press_with(Mods::CTRL, after);
        assert_eq!(names(&bench), ["Drums", "Bass", "Pads", "Voice"]);
        bench.press_with(Mods::CTRL, Key::Char('m'));
        bench.press_with(Mods::CTRL, Key::Char('l'));
        assert!(bench.song().lanes[2].muted && bench.song().lanes[2].solo);
        bench.press_with(Mods::CTRL, Key::Delete);
        assert_eq!(names(&bench), ["Drums", "Bass", "Voice"]);
        assert_eq!(bench.session.lane, Some(VOICE));
    }
}

#[test]
fn importing_asks_for_a_file_for_the_lane_and_beat_of_the_cursor() {
    let mut bench = down();
    at(&mut bench, BASS, 8.0);
    bench.press(Key::Char('i'));
    let actions = bench.take_actions();
    let wanted = FileRequest::ImportSound { raw: false, replace: None, place: Some((BASS, 8.0)) };
    assert!(matches!(&actions[..], [Action::Ask(request)] if *request == wanted));
}

#[test]
fn the_sound_that_was_asked_for_is_the_clip_one_works_on_though_a_pattern_lies_over_it() {
    let mut bench = down();
    at(&mut bench, BASS, 0.0);
    let before = clips(&bench, BASS);
    bench.press(Key::Char('i'));
    bench.with(|view, ctx| view.leave(ctx));
    bench.with(|view, ctx| view.enter(ctx));
    bench.draw();
    bench.ws.edit("Import", |song| song.add_audio_clip(BASS, TAKE, 0.0).map_err(|why| why.to_string())).unwrap();
    bench.draw();
    bench.press_with(Mods::ALT, Key::Down);
    let after = clips(&bench, BASS);
    assert_eq!(after.len(), before.len() + 1);
    assert!(before.iter().all(|clip| after.contains(clip)), "the patterns stay: {after:?}");
    // Nothing came, and one goes on with something else: that ends the waiting.
    bench.press(Key::Char('i'));
    assert!(bench.view.awaited.is_some());
    bench.press(Key::Down);
    assert!(bench.view.awaited.is_none());
}

#[test]
fn a_sample_of_the_pool_is_put_on_a_lane_at_its_length() {
    let mut bench = down();
    at(&mut bench, BASS, 32.0);
    bench.press(Key::Char('o'));
    bench.press(Key::Enter);
    assert_eq!(clips(&bench, BASS)[1], (32.0, 8.0));
    assert!(bench.song().lane(BASS).unwrap().tape.is_some());
}

#[test]
fn gain_fades_and_direction_of_a_sound_have_keys() {
    for mut bench in both() {
        let louder = after(&bench);
        at(&mut bench, VOICE, 8.0);
        bench.press_with(Mods::CTRL | Mods::SHIFT, louder);
        assert!((audio(&bench, SUNG).gain - 1.122).abs() < 0.001);
        bench.press_with(Mods::ALT, Key::Home);
        assert_eq!(audio(&bench, SUNG).fade_in, 2.0);
        bench.press_with(Mods::ALT, Key::End);
        assert_eq!((audio(&bench, SUNG).fade_in, audio(&bench, SUNG).fade_out), (2.0, 2.0));
        bench.press(Key::Char('x'));
        assert!(audio(&bench, SUNG).reverse);
    }
}
