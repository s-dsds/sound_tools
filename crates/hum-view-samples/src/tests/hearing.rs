use super::*;
use hum_screen::input::{Mods, Physical};
use hum_song::{Loop, LoopMode};

fn last(h: &mut H) -> String {
    h.fake().calls.last().unwrap().clone()
}

#[test]
fn space_plays_the_selection_or_from_the_cursor_and_stops() {
    let mut h = one(4000);
    h.view.place.go(1000, false, 4000);
    keys(&mut h, "Space");
    assert_eq!(last(&mut h), "audition 1000..4000 false");
    keys(&mut h, "Space");
    assert_eq!(last(&mut h), "audition_stop");
    select(&mut h, 500..900);
    keys(&mut h, "Space");
    assert_eq!(last(&mut h), "audition 500..900 false");
    h.now += 10.0;
    keys(&mut h, "Space");
    assert_eq!(last(&mut h), "audition 500..900 false", "the first is long over");
    keys(&mut h, "Shift+Space");
    assert_eq!(last(&mut h), "audition 500..900 true");
    keys(&mut h, "Enter");
    assert_eq!(last(&mut h), "audition 0..4000 false");
}

#[test]
fn the_play_line_runs_while_it_plays() {
    let mut h = one(4000);
    keys(&mut h, "Space");
    let lively = |h: &mut H| h.with(|view, ctx| hum_ui::View::lively(view, ctx));
    let before = h.draw().pixels().to_vec();
    h.now += 1.0;
    assert!(h.draw().pixels() != before && lively(&mut h));
    h.now += 4.0;
    h.draw();
    assert!(!lively(&mut h));
}

#[test]
fn the_loop_plays_round_or_there_and_back() {
    let mut h = one(4000);
    h.ws.edit("Loop", |song| {
        Ok(song.sample_mut(song.samples[0].id).unwrap().looping = Some(Loop { start: 100, end: 600, mode: LoopMode::Forward }))
    })
    .unwrap();
    keys(&mut h, "Ctrl+Space");
    assert_eq!(last(&mut h), "audition 100..600 true");
    keys(&mut h, "Alt+W Ctrl+Space");
    assert_eq!(last(&mut h), "audition 0..1000 true");
}

#[test]
fn the_join_is_heard_without_the_selection() {
    let mut h = one(4000);
    select(&mut h, 1500..2000);
    keys(&mut h, "Ctrl+J");
    assert_eq!(last(&mut h), "audition 0..2000 false", "a second on each side");
}

#[test]
fn piano_keys_play_the_sample_at_pitches_by_the_place_of_the_key() {
    let mut h = one(4000);
    h.session.octave = 5;
    h.tap(Physical::KeyZ);
    assert_eq!(last(&mut h), "audition 0..4000 false");
    assert_eq!(h.view.playing.as_ref().unwrap().at(1.0), Some(1000));
    h.tap(Physical::KeyQ);
    assert_eq!(h.view.playing.as_ref().unwrap().at(1.0), Some(2000), "an octave up, twice as fast");
    select(&mut h, 100..200);
    h.tap(Physical::KeyQ);
    assert_eq!(last(&mut h), "audition 0..100 false", "the selection, copied at another rate");
}

#[test]
fn a_looped_note_sounds_as_long_as_its_key_is_down() {
    let mut h = one(4000);
    h.ws.edit("Loop", |song| {
        Ok(song.sample_mut(song.samples[0].id).unwrap().looping = Some(Loop { start: 100, end: 600, mode: LoopMode::Forward }))
    })
    .unwrap();
    h.hold(Physical::KeyC);
    assert!(last(&mut h).starts_with("audition 0.."));
    h.release(Physical::KeyX);
    assert_ne!(last(&mut h), "audition_stop");
    h.release(Physical::KeyC);
    assert_eq!(last(&mut h), "audition_stop");
}

#[test]
fn number_keys_play_slices_once_there_are_some() {
    let mut h = one(4000);
    h.tap(Physical::Digit1);
    assert!(!h.fake().calls.iter().any(|call| call.starts_with("audition")));
    h.ws.edit("Slices", |song| Ok(song.sample_mut(song.samples[0].id).unwrap().slices = (1..12).map(|i| i * 300).collect())).unwrap();
    h.tap(Physical::Digit2);
    assert_eq!(last(&mut h), "audition 300..600 false");
    assert_eq!(h.view.place.cursor, 300);
    h.tap(Physical::Digit0);
    assert_eq!(last(&mut h), "audition 2700..3000 false");
    h.tap_with(Mods::SHIFT, Physical::Digit2);
    assert_eq!(last(&mut h), "audition 3300..4000 false");
    h.session.octave = 5;
    h.tap(Physical::KeyZ);
    assert_eq!(last(&mut h), "audition 3300..4000 false", "the piano plays the slice at the cursor");
}

#[test]
fn leaving_the_view_makes_it_quiet() {
    let mut h = one(4000);
    keys(&mut h, "Space");
    h.with(|view, ctx| hum_ui::View::leave(view, ctx));
    assert_eq!(last(&mut h), "audition_stop");
}
