use super::*;
use crate::commands::TABLE;
use hum_screen::input::KeyEvent;
use hum_song::{Loop, LoopMode};

#[test]
fn an_edit_changes_the_selection_and_sends_the_whole_sound() {
    let mut h = one(1000);
    select(&mut h, 100..200);
    keys(&mut h, "Alt+G");
    let stored = stored(&mut h).unwrap();
    let mut wanted = ramp(1000);
    wanted[100..200].reverse();
    assert_eq!(stored.channels, [wanted]);
    assert_eq!((stored.label.as_str(), stored.replace), ("Reverse", Some(first(&h).id)));
    assert_eq!(stored.sample, *first(&h), "nothing else about it changed");
    assert_eq!(selection(&h), Some(100..200));
}

#[test]
fn without_a_selection_an_edit_is_about_everything() {
    let mut h = one(1000);
    keys(&mut h, "Alt+I");
    assert_eq!(stored(&mut h).unwrap().channels[0][999], -0.0999);
}

#[test]
fn the_amplifier_opens_on_what_just_does_not_clip_and_goes_far_beyond() {
    let mut h = harness(&[vec![vec![0.0, 0.1, -0.25, 0.2]]]);
    keys(&mut h, "Alt+M");
    assert!(h.shows("400"), "a quarter of full level: 400 percent");
    answer(&mut h, "1000");
    let stored = carry_out(&mut h);
    assert_eq!(stored.channels, [[0.0, 1.0, -1.0, 1.0]]);
    assert_eq!(h.ws.undo_label(), Some("Amplify 1000 %"));
    keys(&mut h, "Alt+M");
    answer(&mut h, "loud");
    assert!(h.shows("That is no number"));
}

#[test]
fn each_simple_edit_does_what_it_is_called() {
    let sound = [vec![0.1, 0.2, 0.3, 0.4], vec![-0.1, -0.2, -0.3, 0.0]];
    for (key, wanted) in [
        ("Ctrl+W", vec![vec![0.1, -0.2, -0.3, 0.4], vec![-0.1, 0.2, 0.3, 0.0]]),
        ("Alt+Delete", vec![vec![0.1, 0.0, 0.0, 0.4], vec![-0.1, 0.0, 0.0, 0.0]]),
        ("Delete", vec![vec![0.1, 0.4], vec![-0.1, 0.0]]),
        ("Ctrl+T", vec![vec![0.2, 0.3], vec![-0.2, -0.3]]),
        ("Ctrl+1", vec![vec![0.0, 0.0, 0.0, 0.2]]),
        ("Ctrl+F", vec![vec![0.1, 0.0, 0.3, 0.4], vec![-0.1, 0.0, -0.3, 0.0]]),
        ("Ctrl+Shift+F", vec![vec![0.1, 0.2, 0.0, 0.4], vec![-0.1, -0.2, 0.0, 0.0]]),
        ("Ctrl+N", vec![vec![0.1, 0.2 / 0.3, 1.0, 0.4], vec![-0.1, -0.2 / 0.3, -1.0, 0.0]]),
        ("Alt+H", vec![vec![0.1, -0.05, 0.05, 0.4], vec![-0.1, 0.05, -0.05, 0.0]]),
    ] {
        let mut h = harness(&[sound.to_vec()]);
        select(&mut h, 1..3);
        keys(&mut h, key);
        let got = stored(&mut h).unwrap_or_else(|| panic!("{key} sends a sound")).channels;
        let same = got.len() == wanted.len()
            && got.iter().zip(&wanted).all(|(a, b): (&Vec<f32>, &Vec<f32>)| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6));
        assert!(same, "{key}: {got:?}");
    }
}

#[test]
fn prompts_that_change_length_send_that_length() {
    for (key, text, frames, rate) in [
        ("Alt+E", "2000", 2000, 2000),
        ("Alt+T", "12", 500, 1000),
        ("Alt+Shift+T", "12", 1000, 1000),
        ("Ctrl+Shift+T", "150", 1500, 1000),
        ("Ctrl+Shift+B", "4", 2000, 1000),
        ("Ctrl+Insert", "1b", 1500, 1000),
        ("Ctrl+Insert", "0.25", 1250, 1000),
    ] {
        let mut h = harness(&[vec![wave(1000)]]);
        keys(&mut h, key);
        answer(&mut h, text);
        let stored = stored(&mut h).unwrap_or_else(|| panic!("{key} sends a sound"));
        assert_eq!((stored.sample.frames, stored.sample.rate), (frames, rate), "{key} {text}");
        assert_eq!(stored.sound.frames(), frames as usize);
    }
}

#[test]
fn cut_and_paste_move_a_piece_and_each_paste_follows_the_last() {
    let mut h = one(1000);
    select(&mut h, 100..200);
    keys(&mut h, "Ctrl+X");
    assert_eq!(carry_out(&mut h).channels[0].len(), 900);
    assert_eq!((h.view.place.cursor, selection(&h)), (100, None));
    keys(&mut h, "Home Ctrl+V");
    carry_out(&mut h);
    assert_eq!(h.view.place.cursor, 100);
    keys(&mut h, "Ctrl+V");
    let twice = carry_out(&mut h);
    let all = ramp(1000);
    assert_eq!(twice.channels[0], [&all[100..200], &all[100..200], &all[..100], &all[200..]].concat());
    assert_eq!(h.view.place.cursor, 200);
    keys(&mut h, "Backspace");
    assert_eq!(selection(&h), Some(100..200), "what was pasted last can be selected");
}

#[test]
fn paste_over_and_mix_paste_leave_the_length() {
    let mut h = one(1000);
    select(&mut h, 500..600);
    keys(&mut h, "Ctrl+C Home Ctrl+Shift+V");
    let over = stored(&mut h).unwrap().channels.remove(0);
    assert_eq!((over.len(), over[99], over[100]), (1000, 0.0599, 0.01));
    keys(&mut h, "Home Ctrl+M");
    let mixed = stored(&mut h).unwrap().channels.remove(0);
    assert!((mixed[99] - (0.0599 + 0.0099)).abs() < 1e-6 && mixed.len() == 1000);
}

#[test]
fn nothing_is_left_behind_empty() {
    let mut h = one(1000);
    keys(&mut h, "Delete");
    assert!(stored(&mut h).is_none());
    keys(&mut h, "Ctrl+A Ctrl+X");
    assert!(h.said()[0].contains("leave nothing"));
    assert!(stored(&mut h).is_none());
}

#[test]
fn the_last_edit_can_be_done_again_somewhere_else() {
    let mut h = one(1000);
    keys(&mut h, "Ctrl+R");
    assert_eq!(h.said(), ["Nothing was edited yet"]);
    select(&mut h, 0..10);
    keys(&mut h, "Alt+I");
    carry_out(&mut h);
    select(&mut h, 20..30);
    keys(&mut h, "Ctrl+R");
    let twice = stored(&mut h).unwrap().channels.remove(0);
    assert!(twice[9] < 0.0 && twice[10] > 0.0 && twice[29] < 0.0);
}

#[test]
fn loop_and_slices_follow_an_edit() {
    let mut h = one(1000);
    h.ws.edit("Marks", |song| {
        let sample = song.sample_mut(song.samples[0].id).unwrap();
        (sample.slices, sample.looping) = (vec![400, 700], Some(Loop { start: 500, end: 900, mode: LoopMode::PingPong }));
        Ok(())
    })
    .unwrap();
    select(&mut h, 0..100);
    keys(&mut h, "Delete");
    let sample = stored(&mut h).unwrap().sample;
    assert_eq!(sample.slices, [300, 600]);
    assert_eq!(sample.looping, Some(Loop { start: 400, end: 800, mode: LoopMode::PingPong }));
}

#[test]
fn a_click_is_repaired_from_what_is_around_it() {
    let mut sound = wave(4000);
    sound[2000] = 0.9;
    sound[2001] = -0.9;
    let mut h = harness(&[vec![sound]]);
    select(&mut h, 2000..2002);
    keys(&mut h, "Alt+X");
    let fixed = stored(&mut h).unwrap().channels.remove(0);
    assert!((fixed[2000] - wave(4000)[2000]).abs() < 0.02, "{}", fixed[2000]);
    select(&mut h, 100..3000);
    keys(&mut h, "Alt+X");
    assert!(stored(&mut h).is_none(), "a second is no click");
}

/// Three clicks in a quiet tone, long enough for the search.
fn clicks() -> H {
    let mut sound: Vec<f32> = (0..40_000).map(|i| 0.4 * (i as f32 * 0.05).sin()).collect();
    [9000, 20_000, 34_000].into_iter().for_each(|at| sound[at] += 0.5);
    let mut h = harness(&[vec![sound.clone()]]);
    // A click is a millisecond or so: that takes a real rate.
    let id = first(&h).id;
    h.fake().sounds.insert(id, Arc::new(SampleData::new(vec![sound], 44_100.0)));
    h.ws.edit("Rate", |song| Ok(song.sample_mut(id).unwrap().rate = 44_100)).unwrap();
    h.draw();
    h
}

#[test]
fn clicks_are_found_and_stepped_through_and_repaired_one_by_one_or_all() {
    let mut h = clicks();
    keys(&mut h, "Alt+Shift+X");
    assert!(h.shows("Clicks: 1 of 3"));
    let at = |h: &H| selection(h).map(|range| range.start.next_multiple_of(100));
    assert_eq!(at(&h), Some(9000));
    keys(&mut h, "Right");
    assert_eq!(at(&h), Some(20_000));
    keys(&mut h, "Left Left");
    assert_eq!(at(&h), Some(34_000));
    assert!(h.shows("Clicks: 3 of 3"));
    keys(&mut h, "Enter");
    let fixed = carry_out(&mut h).channels.remove(0);
    assert!((fixed[34_000] - 0.4 * (34_000.0f32 * 0.05).sin()).abs() < 0.01);
    assert!(h.shows("Clicks: 2 of 2"), "it stays open for the others");
    keys(&mut h, "Ctrl+Enter");
    let fixed = carry_out(&mut h).channels.remove(0);
    assert!((fixed[9000] - 0.4 * (9000.0f32 * 0.05).sin()).abs() < 0.01);
    assert!(h.shows("Clicks: none"));
    keys(&mut h, "Esc");
    assert!(!h.shows("Clicks:"));
}

#[test]
fn a_click_repaired_by_hand_leaves_the_list_and_any_other_edit_closes_it() {
    let mut h = clicks();
    keys(&mut h, "Alt+Shift+X Right Alt+X");
    carry_out(&mut h);
    assert!(h.shows("Clicks: 2 of 2"), "{}", h.text());
    keys(&mut h, "Alt+G");
    carry_out(&mut h);
    assert!(!h.shows("Clicks:"), "turned round, they are elsewhere");
}

#[test]
fn long_work_shows_itself_and_the_screen_goes_on() {
    let mut h = one(10_000);
    h.view.small = 0;
    keys(&mut h, "Alt+G");
    assert!(stored(&mut h).is_none(), "not done yet, or not told");
    assert!(h.view.working.is_some());
    keys(&mut h, "Alt+I");
    assert!(h.said()[0].starts_with("Still at work"));
    let began = std::time::Instant::now();
    while h.view.working.is_some() && began.elapsed().as_secs() < 20 {
        h.draw();
    }
    assert_eq!(stored(&mut h).unwrap().label, "Reverse");
}

#[test]
fn work_in_progress_can_be_stopped() {
    let mut h = one(10_000);
    h.view.small = 0;
    keys(&mut h, "Alt+G Esc");
    assert!(h.view.working.is_none());
    std::thread::sleep(std::time::Duration::from_millis(50));
    h.draw();
    assert!(stored(&mut h).is_none());
}

#[test]
fn work_on_a_sample_that_was_changed_meanwhile_is_dropped() {
    let mut h = one(10_000);
    h.view.small = 0;
    keys(&mut h, "Alt+G");
    let id = first(&h).id;
    h.fake().sounds.insert(id, Arc::new(SampleData::new(vec![ramp(500)], RATE)));
    while h.view.working.is_some() {
        h.draw();
    }
    assert!(h.said().iter().any(|said| said.contains("changed meanwhile")));
    assert!(stored(&mut h).is_none());
}

#[test]
fn the_menu_runs_a_command_and_so_does_its_key_from_anywhere_in_it() {
    let mut h = one(1000);
    keys(&mut h, "Esc");
    assert!(h.shows("Level") && h.view_captures());
    keys(&mut h, "Alt+G");
    assert_eq!(stored(&mut h).unwrap().label, "Reverse");
    keys(&mut h, "Esc");
    h.type_text("e");
    keys(&mut h, "Enter");
    assert!(h.shows("Crop to the selection"));
    keys(&mut h, "Esc");
    assert!(h.shows("In and out"), "out of a group, back to the groups");
    keys(&mut h, "Esc");
    assert!(!h.view_captures());
}

#[test]
fn a_key_of_the_program_closes_what_is_open_to_choose_from_but_no_text() {
    let mut h = one(1000);
    for open in ["Esc", "Ctrl+P"] {
        keys(&mut h, open);
        assert!(h.view_captures(), "{open} opens nothing");
        assert!(hum_ui::View::close_menu(&mut h.view) && !h.view_captures(), "{open} stays open");
    }
    keys(&mut h, "Alt+M");
    assert!(!hum_ui::View::close_menu(&mut h.view) && h.view_captures());
}

trait Captures {
    fn view_captures(&self) -> bool;
}

impl Captures for H {
    fn view_captures(&self) -> bool {
        hum_ui::View::captures_keys(&self.view)
    }
}

#[test]
fn a_command_that_lacks_something_says_what() {
    let mut h = one(1000);
    keys(&mut h, "Ctrl+T Ctrl+V Ctrl+Space Alt+2 Ctrl+W");
    let missing = ["Select a part first", "Nothing was cut or copied yet", "This sample has no loop", "This sample has no slices", "This sample is mono"];
    assert_eq!(h.said(), missing);
    let mut h = harness(&[]);
    TABLE.iter().filter(|row| row.need != crate::commands::Need::Nothing).for_each(|row| run(&mut h, row.cmd));
    assert!(h.said().iter().all(|said| *said == "There is no sample"), "{:?}", h.said());
}

#[test]
fn digits_of_a_french_keyboard_reach_a_number_prompt() {
    use hum_screen::input::Physical;
    let mut h = harness(&[vec![vec![0.0, 0.1]]]);
    keys(&mut h, "Alt+M");
    for (ch, place) in [('é', Physical::Digit2), ('à', Physical::Digit0), ('à', Physical::Digit0)] {
        h.key(KeyEvent::typed(ch).at(place));
    }
    keys(&mut h, "Enter");
    assert_eq!(stored(&mut h).unwrap().channels, [[0.0, 0.2]]);
}
