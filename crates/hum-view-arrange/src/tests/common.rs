//! The menu, the help, moving about, and a song that changes behind the view's back.

use super::*;
use crate::commands::{self, Group, TABLE};
use crate::grid::Step;
use hum_screen::input::{Key, Mods, Physical, Shortcut};
use hum_ui::View;
use std::collections::HashMap;

#[test]
fn the_time_and_the_lane_under_a_pixel_are_found_again_at_every_zoom() {
    let mut bench = across();
    for zoom in [0.7, 3.0, 16.0, 101.5, 400.0] {
        (bench.view.zoom, bench.view.from) = (zoom, 3.0);
        let layout = layout(&bench);
        for beat in [3.0, 3.25, 4.0] {
            let x = layout.px_of(beat);
            assert!((layout.beat_at(x, 100) - beat).abs() <= 0.5 / zoom + 1e-9, "{beat} at {zoom}");
        }
        for slot in &layout.slots {
            let (x, y) = layout.px(slot.clips).center();
            assert_eq!(layout.slot_at(x, y).unwrap().id, slot.id);
        }
    }
    let mut bench = down();
    for step in [Step::Row, Step::Beat, Step::Bars(1), Step::Bars(4)] {
        bench.view.step = step;
        let (layout, beats) = (layout(&bench), step.beats(bench.song()));
        for row in 0..5 {
            assert_eq!(layout.px_of(f64::from(row) * beats), layout.body_px().y + row * 16);
            let under = layout.beat_at(300, layout.body_px().y + row * 16 + 8);
            assert!((under - (f64::from(row) + 0.5) * beats).abs() < 1e-9);
        }
        for slot in &layout.slots {
            let (x, y) = layout.px(slot.clips).center();
            assert_eq!(layout.slot_at(x, y).unwrap().id, slot.id);
        }
    }
}

#[test]
fn the_same_keys_in_the_direction_of_time_move_the_cursor_in_both_orientations() {
    for (mut bench, later, next) in [(down(), Key::Down, Key::Right), (across(), Key::Right, Key::Down)] {
        bench.press(later);
        bench.press(later);
        bench.press(next);
        assert_eq!((bench.session.beat, bench.session.lane), (8.0, Some(BASS)));
        bench.press(Key::End);
        assert_eq!(bench.session.beat, 24.0);
        bench.press(Key::Home);
        assert_eq!(bench.session.beat, 0.0);
        bench.press(Key::PageDown);
        assert_eq!(bench.session.beat, 16.0);
    }
}

#[test]
fn rows_get_shorter_and_longer_from_a_pattern_row_to_sixteen_bars() {
    let mut bench = down();
    let mut seen = vec![bench.view.step.beats(bench.song())];
    for _ in 0..4 {
        bench.press_with(Mods::CTRL, Key::PageUp);
        seen.push(bench.view.step.beats(bench.song()));
    }
    assert_eq!(seen, [4.0, 1.0, 0.5, 0.25, 0.25]);
    for _ in 0..12 {
        bench.press(Key::Char('+'));
    }
    assert_eq!(bench.view.step.beats(bench.song()), 64.0);
}

#[test]
fn no_key_stands_for_two_commands_and_every_command_is_in_the_menu() {
    for across in [false, true] {
        let mut keys: HashMap<Shortcut, &str> = HashMap::new();
        for entry in TABLE {
            for shortcut in commands::shortcuts(entry, across) {
                let before = keys.insert(shortcut, entry.what);
                assert_eq!(before, None, "{shortcut} is also {}", entry.what);
                assert_eq!(commands::find(&shortcut.event(), across), Some(entry.cmd), "{shortcut}");
            }
            assert!(Group::ALL.contains(&entry.group));
        }
        assert!(commands::help(across).len() > TABLE.len());
    }
}

#[test]
fn escape_opens_a_menu_whose_groups_hold_every_command_with_its_key() {
    let mut bench = down();
    bench.press(Key::Esc);
    assert!(bench.view.captures_keys());
    let text = bench.text();
    assert!(text.contains("Lanes…") && text.contains("Render…") && text.contains("Ctrl+D"), "{text}");
    for group in Group::ALL {
        let mut bench = down();
        bench.press(Key::Esc);
        while !bench.view.ask.is_none() && !on_group(&bench, group) {
            bench.press(Key::Down);
        }
        bench.press(Key::Enter);
        let text = bench.text();
        for entry in TABLE.iter().filter(|entry| entry.group == group) {
            assert!(text.contains(entry.what), "{} is not in {}", entry.what, group.name());
        }
    }
}

#[test]
fn arrows_and_enter_belong_to_the_menu_while_it_is_open() {
    let mut bench = down();
    bench.press(Key::Esc);
    while !on_group(&bench, Group::Moving) {
        bench.press(Key::Down);
    }
    bench.press(Key::Enter);
    assert!(bench.shows("The song's start"), "the first command of the menu, which has Enter as its key, is not run");
    for _ in 0..5 {
        bench.press(Key::Down);
    }
    assert_eq!((bench.view.captures_keys(), bench.session.beat), (true, 0.0));
    bench.press(Key::Enter);
    assert_eq!((bench.view.captures_keys(), bench.session.beat), (false, 16.0), "four bars later is the sixth line");
}

/// The arrows of the open menu are on this group.
fn on_group(bench: &Bench, group: Group) -> bool {
    let Some(crate::ask::Ask::Menu(menus)) = &bench.view.ask else { return false };
    menus.selected() == Some(8 + Group::ALL.iter().position(|other| *other == group).unwrap())
}

#[test]
fn choosing_in_the_menu_runs_the_command_and_its_keys_work_there_too() {
    let mut bench = down();
    bench.press(Key::Esc);
    bench.press_with(Mods::CTRL, Key::Enter);
    assert_eq!(bench.song().lanes.len(), 4, "the key of a command that is in a closed group");
    assert!(!bench.view.captures_keys());
    bench.right_click(12, 5);
    let (col, row) = bench.draw().find("Mute").unwrap();
    bench.click(col, row);
    assert!(edit::find_clip(bench.song(), C1).unwrap().1.muted);
}

#[test]
fn a_lane_or_a_clip_removed_behind_the_views_back_does_no_harm() {
    for mut bench in both() {
        at(&mut bench, DRUMS, 16.0);
        bench.tap(Physical::KeyV);
        bench.press(Key::Esc);
        bench.press_with(Mods::CTRL, Key::Space);
        bench.press_with(Mods::SHIFT, Key::Down);
        bench.view.clicked = Some(C2);
        bench.view.picks = vec![C1, C2];
        bench.press(Key::Char('q'));
        bench.ws.edit("Elsewhere", |song| Ok(song.lanes.remove(0))).unwrap();
        bench.text();
        assert!(bench.view.picks.is_empty() && bench.view.clicked.is_none() && bench.view.mark.is_none());
        assert_eq!(bench.session.lane, Some(BASS));
        for key in [Key::Delete, Key::Enter, Key::Down, Key::Char('m')] {
            bench.press(key);
            bench.text();
        }
        // Enter on an empty place asks for a pattern, and what is typed then finds one.
        for _ in 0..3 {
            if bench.view.captures_keys() {
                bench.press(Key::Esc);
            }
        }
        bench.ws.edit("Elsewhere", |song| Ok(song.lanes.clear())).unwrap();
        assert!(bench.text().contains("no lanes yet"));
        for entry in TABLE {
            let mut bench = if bench.session.horizontal { across() } else { down() };
            bench.ws.edit("Elsewhere", |song| Ok(song.lanes.clear())).unwrap();
            bench.with(|view, ctx| view.run(ctx, entry.cmd));
            bench.draw();
        }
    }
}

#[test]
fn the_form_for_a_clip_is_closed_when_the_clip_goes() {
    let mut bench = down();
    bench.press(Key::Char('q'));
    assert!(bench.shows("Clip 00 Beat"));
    bench.ws.edit("Elsewhere", |song| edit::remove_clips(song, &[C1])).unwrap();
    bench.text();
    assert!(!bench.view.captures_keys());
}

#[test]
fn the_form_for_a_clip_changes_its_numbers() {
    let mut bench = down();
    at(&mut bench, VOICE, 4.0);
    bench.press(Key::Char('q'));
    bench.type_text("6");
    bench.press(Key::Tab);
    assert_eq!(clips(&bench, VOICE), [(6.0, 8.0)]);
    for _ in 0..2 {
        bench.press(Key::Tab);
    }
    bench.type_text("-6");
    bench.press(Key::Enter);
    assert!((audio(&bench, SUNG).gain - 0.501).abs() < 0.001, "{}", audio(&bench, SUNG).gain);
    bench.press(Key::Up);
    assert_eq!(audio(&bench, SUNG).pitch, 1.0);
    bench.press(Key::Esc);
    assert!(!bench.view.captures_keys());
}

#[test]
fn the_whole_song_comes_on_screen_and_goes_again() {
    for mut bench in both() {
        bench.ws.edit("Longer", |song| edit::move_clips(song, &[C2], 4000.0, 0)).unwrap();
        let before = (bench.view.zoom, bench.view.step);
        bench.tap(Physical::KeyZ);
        bench.draw();
        let layout = layout(&bench);
        assert!(layout.from == 0.0 && layout.span() >= 4024.0, "{}", layout.span());
        bench.tap(Physical::KeyZ);
        assert_eq!((bench.view.zoom, bench.view.step), before);
    }
}

#[test]
fn what_plays_stays_in_sight_while_following_and_only_then() {
    for mut bench in both() {
        bench.ws.edit("Longer", |song| edit::move_clips(song, &[C2], 4000.0, 0)).unwrap();
        bench.fake().status.playing = true;
        bench.fake().status.beat = 2000.0;
        bench.draw();
        let shown = layout(&bench);
        assert!(shown.from <= 2000.0 && shown.from + shown.span() > 2000.0);
        assert!(bench.with(|view, ctx| view.lively(ctx)));
        bench.press(Key::ScrollLock);
        bench.fake().status.beat = 100.0;
        bench.draw();
        assert_eq!(layout(&bench).from, shown.from);
    }
}

#[test]
fn who_goes_elsewhere_while_the_song_plays_stays_there_until_it_comes_by() {
    for mut bench in both() {
        bench.ws.edit("Longer", |song| edit::move_clips(song, &[C2], 4000.0, 0)).unwrap();
        bench.fake().status.playing = true;
        let plays = |bench: &mut Bench, beat: f64| {
            bench.fake().status.beat = beat;
            bench.draw();
            layout(bench)
        };
        assert_eq!(plays(&mut bench, 10.0).from, 0.0);
        let turned = plays(&mut bench, 260.0);
        assert!(turned.from > 200.0 && turned.from <= 260.0, "the page turns when it runs out of sight: {}", turned.from);
        bench.press(Key::Home);
        assert_eq!(plays(&mut bench, 261.0).from, 0.0);
        assert_eq!(plays(&mut bench, 262.0).from, 0.0, "and it is not pulled back a moment later");
        assert_eq!(plays(&mut bench, 1.0).from, 0.0);
        let turned = plays(&mut bench, 260.0);
        assert!(turned.from > 200.0, "it came by, so the view goes along again: {}", turned.from);
    }
}

#[test]
fn playing_from_the_cursor_starts_where_it_stands() {
    let mut bench = down();
    bench.press(Key::Down);
    let play = bench.with(|view, ctx| view.play_from_cursor(ctx));
    assert_eq!(play, Some(hum_link::Play::Song { from: 4.0 }));
}

/// Sixteen lanes with forty clips each, half of them seen at once.
#[test]
fn a_busy_screen_is_drawn_fast() {
    for (name, turned) in [("down", false), ("across", true)] {
        let mut bench = down();
        bench
            .ws
            .edit("Busy", |song| {
                for (n, pattern) in song.patterns.clone().iter().enumerate() {
                    let keys: Vec<(usize, u8)> = (0..32).map(|row| (row, 30 + (row * 7 % 40) as u8)).collect();
                    song.patterns[n] = super::pattern(pattern.id, &pattern.name, pattern.rows, &keys);
                }
                song.lanes = (0..16)
                    .map(|l| {
                        let which = |c: u32| [BEAT, FILL, LINE][(c % 3) as usize];
                        let one = |c: u32| clip(ClipId(5000 + l * 100 + c), which(c), f64::from(c) * 8.0, 8.0);
                        let mut lane = (*lane(LaneId(3000 + l), &format!("Lane {l}"), (0..40).map(one).collect())).clone();
                        if l % 4 == 0 {
                            let sung = song.lanes[2].clips[0].clone();
                            lane.clips = vec![Clip { length: 300.0, id: ClipId(9000 + l), ..sung }];
                        }
                        Arc::new(lane)
                    })
                    .collect();
                Ok(())
            })
            .unwrap();
        bench.session.horizontal = turned;
        bench.view.zoom = 8.0;
        bench.draw();
        let (started, times) = (busy(), 20);
        for _ in 0..times {
            bench.draw();
        }
        let clear = busy();
        for _ in 0..times {
            bench.screen.clear(bench.theme.background);
        }
        println!("{name}: {:.3} ms of it to clear the screen", (busy() - clear) * 1000.0 / f64::from(times));
        let each = (clear - started) * 1000.0 / f64::from(times);
        println!("{name}: {each:.3} ms a drawing");
        assert!(each < 60.0, "{name}: {each:.3} ms, and this build is only so much slower than a release");
    }
}

/// Seconds that this thread was at work. A clock on the wall would also count what else the machine does.
fn busy() -> f64 {
    let text = std::fs::read_to_string("/proc/thread-self/schedstat").unwrap();
    text.split_whitespace().next().unwrap().parse::<f64>().unwrap() / 1e9
}

#[test]
fn a_key_of_the_program_closes_what_is_open_to_choose_from_but_no_text() {
    for mut bench in both() {
        at(&mut bench, DRUMS, 0.0);
        for open in [Key::Esc, Key::Char('p'), Key::Char('v'), Key::Char('q')] {
            bench.press(open);
            assert!(bench.view.captures_keys(), "{open:?} opens nothing");
            assert!(bench.view.close_menu(), "{open:?} stays open");
            assert!(!bench.view.captures_keys() && !bench.view.close_menu());
        }
        // A number of the clip that is being typed, and a name.
        bench.press(Key::Char('q'));
        bench.type_text("2");
        assert!(!bench.view.close_menu() && bench.view.captures_keys());
        bench.press(Key::Esc);
        bench.press(Key::Esc);
        bench.press(Key::Char('r'));
        bench.type_text("Dr");
        assert!(!bench.view.close_menu() && bench.view.captures_keys());
    }
}
