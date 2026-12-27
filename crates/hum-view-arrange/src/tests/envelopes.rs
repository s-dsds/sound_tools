//! Envelopes by the keyboard.

use super::*;
use hum_screen::input::{Key, Mods};

fn points(bench: &Bench, lane: LaneId) -> Vec<(f64, f32)> {
    bench.song().lane(lane).unwrap().envelopes[0].points.iter().map(|point| (point.at, point.value)).collect()
}

/// An envelope for the cutoff on the lane of the bass, taken up.
fn with_cutoff(mut bench: Bench) -> Bench {
    at(&mut bench, BASS, 0.0);
    bench.press(Key::Char('v'));
    bench.type_text("gro");
    bench.press(Key::Enter);
    bench.type_text("cut");
    bench.press(Key::Enter);
    bench
}

#[test]
fn an_envelope_is_added_for_a_parameter_found_by_typing() {
    let mut bench = with_cutoff(across());
    let envelope = &bench.song().lane(BASS).unwrap().envelopes[0];
    assert_eq!(envelope.target, EnvTarget::Param(ParamTarget { machine: SYNTH, param: 7 }));
    assert_eq!(points(&bench, BASS), [(0.0, 0.25)], "it begins with the value the parameter has");
    assert_eq!(bench.view.envelope, Some(bench.song().lane(BASS).unwrap().envelopes[0].id));
    let text = bench.text();
    assert!(text.contains("Growl Cutoff") && text.contains("Value 0.25"), "{text}");
}

#[test]
fn an_envelope_for_the_gain_of_a_cable_stands_in_decibels() {
    let mut bench = down();
    bench.press(Key::Char('v'));
    bench.type_text("growl to");
    bench.press(Key::Enter);
    let envelope = &bench.song().lane(DRUMS).unwrap().envelopes[0];
    assert_eq!((envelope.target, envelope.points[0].value), (EnvTarget::CableGain(CableId(60)), 0.5));
    bench.type_text("-12");
    bench.press(Key::Enter);
    assert!((points(&bench, DRUMS)[0].1 - 0.2506).abs() < 1e-3);
    assert!(bench.shows("-12.0 dB"));
}

#[test]
fn the_head_of_a_lane_says_which_cable_an_envelope_turns_up() {
    for mut bench in both() {
        bench.ws.edit("Envelope", |song| edit::add_envelope(song, BASS, EnvTarget::CableGain(CableId(60)))).unwrap();
        let text = bench.text();
        assert!(text.contains("Growl → "), "{text}");
    }
}

#[test]
fn a_length_is_told_in_bars_and_beats() {
    let song = song();
    let told = [0.5, 1.0, 4.0, 6.0, 406.303].map(|beats| crate::words::length(&song, beats));
    assert_eq!(told, ["0.5 beats", "1 beat", "1 bar", "1 bar 2 beats", "101 bars 2.3 beats"]);
}

#[test]
fn points_are_typed_nudged_moved_and_removed_at_the_cursor() {
    for (bench, later, more) in [(down(), Key::Down, Key::Right), (across(), Key::Right, Key::Up)] {
        let mut bench = with_cutoff(bench);
        bench.press(later);
        bench.type_text("80");
        bench.press(Key::Enter);
        assert_eq!(points(&bench, BASS), [(0.0, 0.25), (4.0, 0.8)]);
        bench.press(more);
        bench.press(more);
        assert!((points(&bench, BASS)[1].1 - 0.82).abs() < 1e-6);
        bench.press(later);
        bench.press(more);
        assert_eq!(points(&bench, BASS).len(), 3, "a nudge where there is no point makes one");
        bench.press_with(Mods::ALT, later);
        assert_eq!((points(&bench, BASS)[2].0, bench.session.beat), (12.0, 12.0));
        bench.press(Key::Delete);
        assert_eq!(points(&bench, BASS).len(), 2);
        assert_eq!(clips(&bench, BASS), [(8.0, 8.0)], "the clip under the point is still there");
    }
}

#[test]
fn the_shape_of_a_point_goes_from_line_to_hold_to_smooth() {
    let mut bench = with_cutoff(down());
    bench.press(Key::Down);
    bench.press(Key::Down);
    bench.type_text("100");
    bench.press(Key::Enter);
    let value = |bench: &Bench, at| edit::value_at(&bench.song().lane(BASS).unwrap().envelopes[0].points, at).unwrap();
    assert!((value(&bench, 2.0) - 0.4375).abs() < 1e-6);
    bench.press(Key::Up);
    bench.press(Key::Char('y'));
    assert_eq!(value(&bench, 7.9), 0.25);
    bench.press(Key::Char('y'));
    assert!((value(&bench, 2.0) - (0.25 + 0.75 * 0.15625)).abs() < 1e-6);
    bench.press(Key::Char('y'));
    assert_eq!(bench.song().lane(BASS).unwrap().envelopes[0].points[0].shape, Shape::Line);
}

#[test]
fn an_envelope_is_hidden_and_shown_and_removed() {
    let mut bench = with_cutoff(across());
    let shown = |bench: &Bench| bench.song().lane(BASS).unwrap().envelopes[0].shown;
    bench.press(Key::Char('h'));
    assert!(!shown(&bench));
    bench.press(Key::Char('w'));
    assert_eq!(bench.view.envelope, None);
    bench.press(Key::Char('w'));
    assert!(shown(&bench) && bench.view.envelope.is_some(), "taking it up shows it");
    bench.press_with(Mods::SHIFT, Key::Char('V'));
    assert!(bench.song().lane(BASS).unwrap().envelopes.is_empty());
}

#[test]
fn removing_time_takes_the_points_along() {
    let mut song = song();
    let id = edit::add_envelope(&mut song, BASS, EnvTarget::CableGain(CableId(60))).unwrap();
    for (at, value) in [(4.0, 0.1), (8.0, 0.2), (12.0, 0.3)] {
        edit::set_point(&mut song, id, at, value).unwrap();
    }
    edit::remove_time(&mut song, Some(BASS), 4.0, 4.0).unwrap();
    let at: Vec<f64> = song.lane(BASS).unwrap().envelopes[0].points.iter().map(|point| point.at).collect();
    assert_eq!(at, [0.0, 4.0, 8.0]);
    edit::insert_time(&mut song, None, 4.0, 1.0).unwrap();
    let at: Vec<f64> = song.lane(BASS).unwrap().envelopes[0].points.iter().map(|point| point.at).collect();
    assert_eq!(at, [0.0, 5.0, 9.0]);
}
