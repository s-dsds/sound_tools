use super::*;
use hum_song::LoopMode;

fn turn(h: &H) -> Option<(u64, u64)> {
    first(h).looping.map(|turn| (turn.start, turn.end))
}

#[test]
fn the_loop_is_set_from_the_selection_or_end_by_end() {
    let mut h = one(1000);
    select(&mut h, 200..700);
    keys(&mut h, "Ctrl+L");
    assert_eq!(turn(&h), Some((200, 700)));
    h.view.place.go(300, false, 1000);
    keys(&mut h, "Ctrl+Home");
    assert_eq!(turn(&h), Some((300, 700)));
    h.view.place.go(600, false, 1000);
    keys(&mut h, "Ctrl+End");
    assert_eq!(turn(&h), Some((300, 600)));
    h.view.place.go(100, false, 1000);
    keys(&mut h, "Ctrl+End");
    assert_eq!(turn(&h), Some((300, 600)), "an end before the start is refused");
    keys(&mut h, "Alt+W");
    assert_eq!(first(&h).looping.unwrap().mode, LoopMode::PingPong);
    keys(&mut h, "Ctrl+Shift+L");
    assert_eq!(turn(&h), None);
}

#[test]
fn a_good_end_is_found_and_pressing_again_gives_the_next_best() {
    let mut h = harness(&[vec![wave(8000)]]);
    select(&mut h, 1000..3037);
    keys(&mut h, "Ctrl+L Ctrl+U");
    let (start, end) = turn(&h).unwrap();
    assert_eq!((start, end % 100), (1000, 0), "a whole number of waves: {end}");
    keys(&mut h, "Ctrl+U");
    let next = turn(&h).unwrap().1;
    assert!(next != end && next % 100 == 0, "{next}");
}

#[test]
fn the_loop_is_crossfaded_and_what_is_around_it_cut_away() {
    let mut h = one(1000);
    select(&mut h, 200..700);
    keys(&mut h, "Ctrl+L Alt+V");
    answer(&mut h, "100");
    let faded = stored(&mut h).unwrap().channels.remove(0);
    assert!((faded[699] - ramp(1000)[199]).abs() < 1e-4, "the last frame leads into the first");
    assert_eq!(faded[..600], ramp(1000)[..600]);
    keys(&mut h, "Alt+L");
    let cut = carry_out(&mut h);
    assert_eq!(cut.sample.frames, 700);
    keys(&mut h, "Alt+B");
    let cut = carry_out(&mut h);
    assert_eq!((cut.sample.frames, turn(&h)), (500, Some((0, 500))));
}
