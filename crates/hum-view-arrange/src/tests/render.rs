//! What each command for rendering asks for.

use super::*;
use crate::commands::Cmd;
use hum_link::Point as At;
use hum_screen::input::{Key, Mods};
use hum_ui::{Action, Deed, FileRequest, RenderTo, RenderWhat};

/// The one thing that was asked for besides lines for the status bar.
fn asked(bench: &mut Bench) -> Option<(RenderWhat, Option<String>, f64)> {
    let mut found = None;
    for action in bench.take_actions() {
        found = match action {
            Action::Do(Deed::Render { what, point: At::Master, to: RenderTo::Sample(name), tail }) => Some((what, Some(name), tail)),
            Action::Ask(FileRequest::RenderFile { what, point: At::Master, tail }) => Some((what, None, tail)),
            Action::Say(_) => continue,
            _ => panic!("something else was asked for"),
        };
    }
    found
}

fn run(bench: &mut Bench, cmd: Cmd) -> Option<(RenderWhat, Option<String>, f64)> {
    bench.with(|view, ctx| view.run(ctx, cmd));
    asked(bench)
}

#[test]
fn every_render_command_asks_for_its_part_of_the_song() {
    for mut bench in both() {
        at(&mut bench, DRUMS, 16.0);
        let clip = RenderWhat::Clip { lane: DRUMS, clip: C2 };
        assert_eq!(run(&mut bench, Cmd::ClipToSample), Some((clip.clone(), Some("Fill".into()), 0.0)));
        assert_eq!(run(&mut bench, Cmd::ClipToFile), Some((clip, None, 0.0)));
        let alone = RenderWhat::PatternAt { pattern: FILL, beat: 16.0 };
        assert_eq!(run(&mut bench, Cmd::PatternToSample), Some((alone.clone(), Some("Fill".into()), 0.0)));
        assert_eq!(run(&mut bench, Cmd::PatternToFile), Some((alone, None, 0.0)));
        assert_eq!(run(&mut bench, Cmd::SongToSample), Some((RenderWhat::Song, Some("Song".into()), 4.0)));
        assert_eq!(run(&mut bench, Cmd::SongToFile), Some((RenderWhat::Song, None, 4.0)));
        assert_eq!(run(&mut bench, Cmd::RangeToSample), None, "nothing is marked");
        let later = if bench.session.horizontal { Key::Right } else { Key::Down };
        bench.press_with(Mods::SHIFT, later);
        let range = RenderWhat::Range { from: 16.0, to: 24.0 };
        assert_eq!(run(&mut bench, Cmd::RangeToSample), Some((range.clone(), Some("Bars 5.1 to 7.1".into()), 0.0)));
        assert_eq!(run(&mut bench, Cmd::RangeToFile), Some((range, None, 0.0)));
    }
}

#[test]
fn the_keys_for_rendering_go_into_samples() {
    let mut bench = down();
    bench.press_with(Mods::CTRL, Key::Char('r'));
    assert_eq!(asked(&mut bench).unwrap().0, RenderWhat::Clip { lane: DRUMS, clip: C1 });
    bench.press_with(Mods::SHIFT, Key::Char('R'));
    assert_eq!(asked(&mut bench).unwrap().0, RenderWhat::PatternAt { pattern: BEAT, beat: 0.0 });
}

#[test]
fn several_clips_are_rendered_as_the_time_they_take_together() {
    let mut bench = down();
    bench.view.picks = vec![C3, C2];
    assert_eq!(run(&mut bench, Cmd::ClipToSample).unwrap().0, RenderWhat::Range { from: 8.0, to: 24.0 });
}

#[test]
fn a_song_without_clips_is_not_rendered() {
    let mut bench = Harness::new(ArrangeView::new());
    assert_eq!(run(&mut bench, Cmd::SongToSample), None);
}
