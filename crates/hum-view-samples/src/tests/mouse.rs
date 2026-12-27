use super::*;
use hum_screen::input::{Mods, MouseEvent};

/// Goes down at one place, moves and comes up at another.
fn pull(h: &mut H, from: (i32, i32), to: (i32, i32), mods: Mods) {
    h.mouse(MouseEvent::down(from.0, from.1).with(mods));
    let half = ((from.0 + to.0) / 2, (from.1 + to.1) / 2);
    h.mouse(MouseEvent::moved(half.0, half.1).with(mods));
    h.mouse(MouseEvent::moved(to.0, to.1).with(mods));
    h.mouse(MouseEvent::up(to.0, to.1).with(mods));
}

fn x(h: &H, frame: usize) -> i32 {
    h.view.layout.wave.x + h.view.place.scale.x(frame)
}

fn middle(h: &H) -> i32 {
    h.view.layout.wave.center().1
}

#[test]
fn dragging_selects_and_an_end_can_be_pulled_on() {
    let mut h = one(12_000);
    let (a, b, c, y) = (x(&h, 2000), x(&h, 5000), x(&h, 8000), middle(&h));
    pull(&mut h, (a, y), (b, y), Mods::NONE);
    let near = |range: Option<Range<usize>>, wanted: Range<usize>| {
        range.is_some_and(|range| range.start.abs_diff(wanted.start) <= 10 && range.end.abs_diff(wanted.end) <= 10)
    };
    assert!(near(selection(&h), 2000..5000), "{:?}", selection(&h));
    pull(&mut h, (b + 2, y), (c, y), Mods::NONE);
    assert!(near(selection(&h), 2000..8000), "{:?}", selection(&h));
    pull(&mut h, (a - 2, y), (b, y), Mods::NONE);
    assert!(near(selection(&h), 5000..8000), "{:?}", selection(&h));
    pull(&mut h, (a, y), (a, y), Mods::NONE);
    assert_eq!(selection(&h), None);
}

#[test]
fn a_flag_moves_its_slice_point_in_one_step() {
    let mut h = one(12_000);
    h.ws.edit("Slices", |song| Ok(song.sample_mut(song.samples[0].id).unwrap().slices = vec![3000, 9000])).unwrap();
    h.draw();
    let y = h.view.layout.flags.y + 5;
    let (from, to) = (x(&h, 3000), x(&h, 6000));
    pull(&mut h, (from, y), (to, y), Mods::NONE);
    assert!(first(&h).slices[0].abs_diff(6000) <= 10 && first(&h).slices[1] == 9000, "{:?}", first(&h).slices);
    h.ws.undo();
    assert_eq!(first(&h).slices, [3000, 9000]);
    h.draw();
    let at = (x(&h, 4000), middle(&h));
    h.mouse(MouseEvent::down(at.0, at.1).clicked(2));
    assert_eq!(selection(&h), Some(3000..9000), "a double click selects the slice");
}

#[test]
fn a_slice_point_is_taken_by_its_number_too_and_does_not_jump_to_the_pointer() {
    let mut h = one(12_000);
    h.ws.edit("Slices", |song| Ok(song.sample_mut(song.samples[0].id).unwrap().slices = vec![3000, 9000])).unwrap();
    h.draw();
    let y = h.view.layout.flags.y + 5;
    let number = x(&h, 3000) + 9;
    pull(&mut h, (number, y), (number, y), Mods::NONE);
    assert_eq!(first(&h).slices, [3000, 9000], "a click alone moves nothing");
    let far = x(&h, 6000) - x(&h, 3000);
    pull(&mut h, (number, y), (number + far, y), Mods::NONE);
    assert!(first(&h).slices[0].abs_diff(6000) <= 10, "{:?}", first(&h).slices);
    assert_eq!(selection(&h), None, "and nothing was selected");
}

#[test]
fn the_ends_of_the_loop_are_pulled_and_cannot_pass_each_other() {
    let mut h = one(12_000);
    h.ws.edit("Loop", |song| {
        Ok(song.sample_mut(song.samples[0].id).unwrap().looping = Some(hum_song::Loop { start: 3000, end: 6000, mode: Default::default() }))
    })
    .unwrap();
    h.draw();
    let y = h.view.layout.flags.bottom() - 3;
    let (end, to) = (x(&h, 6000), x(&h, 9000));
    pull(&mut h, (end, y), (to, y), Mods::NONE);
    assert!(first(&h).looping.unwrap().end.abs_diff(9000) <= 10);
    let (start, to) = (x(&h, 3000), x(&h, 11_000));
    pull(&mut h, (start, y), (to, y), Mods::NONE);
    let turn = first(&h).looping.unwrap();
    assert_eq!(turn.start + 1, turn.end);
}

#[test]
fn close_up_the_mouse_draws_samples_and_with_shift_selects() {
    let mut h = harness(&[vec![vec![0.0; 1000], vec![0.0; 1000]]]);
    keys(&mut h, "Alt+Up");
    h.draw();
    let lane = crate::draw_wave::lanes(h.view.layout.wave, 2)[0];
    let half = lane.h / 2 - 2;
    let from = (x(&h, 10), lane.y + lane.h / 2 - half / 2);
    let to = (x(&h, 14), from.1);
    pull(&mut h, from, to, Mods::NONE);
    let stored = stored(&mut h).unwrap();
    assert_eq!(stored.label, "Draw samples");
    let near = |v: f32, wanted: f32| (v - wanted).abs() < 0.01;
    assert!(stored.channels[0][10..=14].iter().all(|v| near(*v, 0.5)), "{:?}", &stored.channels[0][8..17]);
    assert_eq!((stored.channels[0][9], stored.channels[0][15]), (0.0, 0.0));
    assert!(stored.channels[1].iter().all(|v| *v == 0.0), "the other channel stays");
    pull(&mut h, from, to, Mods::SHIFT);
    assert_eq!(selection(&h), Some(0..14), "from the cursor on");
}

#[test]
fn the_wheel_zooms_at_the_pointer_and_scrolls_with_shift() {
    let mut h = one(48_000);
    let (at, y) = (x(&h, 36_000), middle(&h));
    (0..5).for_each(|_| _ = h.mouse(MouseEvent::wheel(at, y, 1.0)));
    assert!((x(&h, 36_000) - at).abs() <= 2);
    assert!(!h.view.place.scale.is_whole(48_000));
    let before = h.view.place.scale.first;
    h.mouse(MouseEvent::wheel(at, y, 1.0).with(Mods::SHIFT));
    assert!(h.view.place.scale.first < before);
    h.mouse(MouseEvent::wheel(at, y, 2.0).with(Mods::CTRL));
    assert!(h.view.tall > 1.0);
    let overview = h.view.layout.overview;
    let (x0, y0) = (overview.x + overview.w / 4, overview.center().1);
    pull(&mut h, (x0, y0), (x0, y0), Mods::NONE);
    let scale = h.view.place.scale;
    assert!((scale.first + scale.span() / 2.0 - 12_000.0).abs() < 100.0);
}

#[test]
fn a_click_in_the_list_shows_that_sample_and_the_right_button_the_menu() {
    let mut h = harness(&[vec![ramp(1000)], vec![ramp(200)]]);
    h.draw();
    let (col, row) = h.screen.find("02 Kick").unwrap();
    h.click(col, row);
    assert_eq!(h.session.sample, Some(h.song().samples[1].id));
    h.right_click(100, 20);
    assert!(h.shows("Slices"));
    let (col, row) = h.screen.find("Slices").unwrap();
    h.click(col, row);
    assert!(h.shows("Slice by hits"));
    h.click(0, 50);
    assert!(!h.shows("Slice by hits"), "a click beside it closes it");
}
