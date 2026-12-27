use super::*;
use crate::scale::Scale;

#[test]
fn the_arrows_move_by_a_pixel_a_screen_and_a_zero_crossing() {
    let mut h = harness(&[vec![wave(48_000)]]);
    let step = h.view.place.scale.step();
    assert!(step > 1);
    keys(&mut h, "Right Right");
    assert_eq!(h.view.place.cursor, 2 * step);
    keys(&mut h, "Left");
    assert_eq!(h.view.place.cursor, step);
    h.view.place.scale = Scale::of(0..2400, 48_000, h.view.place.scale.width);
    keys(&mut h, "Home Ctrl+Right");
    assert!(h.view.place.cursor.abs_diff(2400) <= 1);
    keys(&mut h, "Alt+Right");
    assert_eq!(h.view.place.cursor % 50, 0, "at a crossing");
    let at = h.view.place.cursor;
    keys(&mut h, "Alt+Right Alt+Right Alt+Left");
    assert_eq!(h.view.place.cursor, at + 50);
    keys(&mut h, "End");
    assert_eq!(h.view.place.cursor, 48_000);
}

#[test]
fn shift_selects_with_every_move() {
    let mut h = harness(&[vec![wave(5000)]]);
    h.ws.edit("Slices", |song| Ok(song.sample_mut(song.samples[0].id).unwrap().slices = vec![1000, 3000])).unwrap();
    keys(&mut h, "PageDown");
    assert_eq!((h.view.place.cursor, selection(&h)), (1000, None));
    keys(&mut h, "Shift+PageDown");
    assert_eq!(selection(&h), Some(1000..3000));
    keys(&mut h, "Alt+Shift+Left");
    assert_eq!(selection(&h), Some(1000..2950));
    keys(&mut h, "Shift+Home");
    assert_eq!(selection(&h), Some(0..1000));
    keys(&mut h, "Shift+End");
    assert_eq!(selection(&h), Some(1000..5000));
    keys(&mut h, "Left");
    assert_eq!(selection(&h), None);
}

#[test]
fn all_none_the_slice_and_the_selection_before() {
    let mut h = one(5000);
    h.ws.edit("Slices", |song| Ok(song.sample_mut(song.samples[0].id).unwrap().slices = vec![1000, 3000])).unwrap();
    keys(&mut h, "Ctrl+A");
    assert_eq!(selection(&h), Some(0..5000));
    keys(&mut h, "Home PageDown Right Ctrl+E");
    assert_eq!(selection(&h), Some(1000..3000));
    keys(&mut h, "Ctrl+D");
    assert_eq!(selection(&h), None);
    keys(&mut h, "Backspace");
    assert_eq!(selection(&h), Some(1000..3000));
    keys(&mut h, "Backspace");
    assert_eq!(selection(&h), Some(0..5000));
}

#[test]
fn the_ends_of_the_selection_go_to_the_nearest_zero_crossings() {
    let mut h = harness(&[vec![wave(5000)]]);
    select(&mut h, 110..488);
    keys(&mut h, "Ctrl+B");
    assert_eq!(selection(&h), Some(100..500));
}

#[test]
fn the_selection_doubles_halves_and_steps_on_by_its_length() {
    let mut h = one(5000);
    select(&mut h, 1000..1200);
    keys(&mut h, "Ctrl+Shift+Up");
    assert_eq!(selection(&h), Some(1000..1400));
    keys(&mut h, "Alt+PageDown");
    assert_eq!(selection(&h), Some(1400..1800));
    keys(&mut h, "Ctrl+Shift+Down Alt+PageUp");
    assert_eq!(selection(&h), Some(1200..1400));
}

#[test]
fn zooming_goes_round_the_cursor_down_to_single_samples_and_back() {
    let mut h = one(48_000);
    h.view.place.go(24_000, false, 48_000);
    let x = h.view.place.scale.x(24_000);
    keys(&mut h, "Up Up Up");
    assert!((h.view.place.scale.x(24_000) - x).abs() <= 1);
    keys(&mut h, "Alt+Up");
    assert_eq!(h.view.place.scale.name(), "32:1");
    keys(&mut h, "Right");
    assert_eq!(h.view.place.cursor, 24_001, "a pixel is less than a frame: one frame at least");
    keys(&mut h, "Ctrl+Down");
    assert!(h.view.place.scale.is_whole(48_000));
    select(&mut h, 1000..2215);
    keys(&mut h, "Ctrl+Up");
    assert_eq!(h.view.place.scale.first, 1000.0);
}

#[test]
fn a_place_can_be_typed_as_frames_seconds_or_beats() {
    let mut h = one(5000);
    keys(&mut h, "Ctrl+G");
    answer(&mut h, "2b");
    assert_eq!(h.view.place.cursor, 1000);
    keys(&mut h, "Ctrl+G");
    answer(&mut h, "0.5s 1500");
    assert_eq!(selection(&h), Some(500..1500));
    keys(&mut h, "Ctrl+G");
    answer(&mut h, "over there");
    assert!(h.shows("Frames as 12000"), "it says what it wants and stays open");
    keys(&mut h, "Esc");
    assert_eq!(selection(&h), Some(500..1500));
}

#[test]
fn a_sample_that_shrinks_or_goes_behind_the_views_back_takes_the_cursor_along() {
    let mut h = harness(&[vec![ramp(5000)], vec![ramp(300)]]);
    select(&mut h, 4000..5000);
    let id = h.song().samples[0].id;
    h.fake().sounds.insert(id, Arc::new(SampleData::new(vec![ramp(1000)], RATE)));
    h.draw();
    assert_eq!((h.view.place.cursor, selection(&h)), (1000, None));
    h.ws.edit("Gone", |song| song.remove_sample(id, true).map_err(|e| e.to_string())).unwrap();
    h.with(|_, _| ());
    assert!(h.shows("Kick"));
    assert_eq!((h.view.frames, h.view.place.cursor), (300, 0));
    let id = h.song().samples[0].id;
    h.ws.edit("Gone", |song| song.remove_sample(id, true).map_err(|e| e.to_string())).unwrap();
    // Without the program's look at the session in between.
    assert!(h.shows("The pool is empty"));
    keys(&mut h, "Right Shift+End Space Ctrl+X Z");
    h.draw();
}
