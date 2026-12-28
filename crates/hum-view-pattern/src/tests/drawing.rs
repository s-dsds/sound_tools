use super::*;

#[test]
fn the_screen_names_the_pattern_its_tracks_and_what_is_typed_next() {
    let mut h = stage("00: C-4 01 7F  40~ | C-5\n04: ===");
    let screen = h.text();
    for text in ["Pattern 00 One", "Rows 16", "Beat 4", "1 Bass", "2 Lead", "Cutoff"] {
        assert!(screen.contains(text), "{text} is missing in\n{screen}");
    }
    assert!(screen.contains("00 "), "rows have numbers");
    assert!(screen.contains("40↓"), "a glide points down to the next value");
    assert!(screen.contains("Note C-4 on 01 Bass"));
    assert!(screen.contains("··· ·· ·· ···"), "empty fields are dots");
}

#[test]
fn the_header_tells_of_the_pattern_and_leaves_the_rest_to_the_line_above_it() {
    let mut h = stage("00: C-4 01");
    let screen = h.text();
    for word in ["Instrument 01", "Octave", "Step", "Rec", "Follow"] {
        assert!(!screen.contains(word), "{word} stands twice\n{screen}");
    }
    keys(&mut h, "Ctrl+N");
    assert!(h.shows("Pattern 01   Rows"), "a pattern that is called by its number is named once\n{}", h.text());
}

#[test]
fn in_a_narrow_window_the_header_says_what_the_top_line_has_no_room_for() {
    let (song, session) = (stage("").song().clone(), stage("").session.clone());
    let mut h = Harness::sized(PatternView::new(), 512, 300).with_song(song);
    h.session = session;
    for word in ["Pattern 00 One", "● Rec", "Oct 4", "Step 1", "In 01"] {
        assert!(h.shows(word), "{word}\n{}", h.text());
    }
}

#[test]
fn in_a_narrow_header_the_instrument_stays_longest_and_nothing_is_cut_in_two() {
    let mut b = Builder::new("Test", 120.0);
    let bass = b.synth("Bass", &[]);
    let number = b.instrument(bass);
    b.pattern("Two Step Push", 64, &[TrackSpec::notes("Bass", number, 1)], "");
    let session = stage("").session.clone();
    let mut h = Harness::sized(PatternView::new(), 512, 300).with_song(b.build());
    h.session = session;
    assert!(h.shows("● Rec  In 01"), "{}", h.text());
    let screen = h.text();
    let header = screen.lines().find(|line| line.contains("Rec")).unwrap();
    assert!(header.trim_end().ends_with("In 01") || header.trim_end().ends_with("Oct 4"), "{header}");
}

#[test]
fn a_long_name_of_a_parameter_stands_whole_over_its_column() {
    let mut b = Builder::new("Test", 120.0);
    let bass = b.synth("Bass", &["Cutoff", "Filter/FX Filter Cutoff"]);
    let echo = b.synth("Ping Pong Echo", &["Feedback"]);
    let number = b.instrument(bass);
    let track = |one| TrackSpec::notes("Bass", number, 1).value(bass, one).value(echo, 0);
    b.pattern("Short", 16, &[TrackSpec::notes("Bass", number, 1).value(bass, 0)], "");
    b.pattern("Long", 16, &[track(1)], "00: C-4");
    let mut h = Harness::new(PatternView::new()).with_song(b.build());
    h.draw();
    let short = h.view.grid.cells.row;
    keys(&mut h, "Ctrl+Right");
    let screen = h.draw();
    let (first, second) = (screen.find("FX Filter ").unwrap(), screen.find("Cutoff").unwrap());
    assert_eq!((first.0, first.1 + 1), second, "in two lines, one below the other");
    assert_eq!(screen.find("not ").unwrap().1, second.1, "the names of the parts are beside the lower one");
    assert!(screen.find("Ping Pong Echo").is_some() && screen.find("Feedback").is_some());
    assert_eq!(h.view.grid.cells.row, short + 1, "the second line is there only where it is needed");
}

#[test]
fn a_note_for_another_instrument_is_told_apart_while_the_numbers_are_hidden() {
    let mut h = stage("00: C-4 01\n01: D-4 02\n02: E-4\n03: F-4 01");
    assert!(!h.shows("D-4*"), "the number says it");
    show(&mut h, 0, 0, NOTES_ONLY);
    assert!(h.shows("D-4*") && h.shows("E-4*"), "a number holds for the notes after it\n{}", h.text());
    assert!(!h.shows("C-4*") && !h.shows("F-4*"));
}

#[test]
fn tracks_scroll_sideways_with_the_cursor() {
    let many = |_: &Machines| (0..24).map(|i| TrackSpec::notes(&format!("Track{i}"), BASS, 1)).collect();
    let mut h = stage_of(16, many, "");
    assert!(h.shows("Track0") && !h.shows("Track20"));
    assert!(h.shows("of 24"));
    down(&mut h, Mods::NONE, Key::Tab, 20);
    assert!(h.shows("Track20") && !h.shows("Track0 "));
}

#[test]
fn it_draws_on_the_smallest_and_the_largest_screens() {
    for (width, height) in [(160, 80), (8, 16), (0, 0), (320, 200), (3840, 2160)] {
        let (song, session) = {
            let h = stage("00: C-4 01 40  10 | C-5");
            (h.song().clone(), h.session.clone())
        };
        let mut h = Harness::sized(PatternView::new(), width, height).with_song(song);
        h.session = session;
        for keys_of in ["Esc", "Esc", "Alt+H", "Esc", "Ctrl+Shift+P", "Esc", "Ctrl+Shift+B", "Esc", "Ctrl+L", "Esc", "PageDown"] {
            keys(&mut h, keys_of);
            h.draw();
        }
        h.click(1, 3);
        h.draw();
    }
}

#[test]
fn a_full_screen_takes_little_time() {
    let tracks = |m: &Machines| (0..12).map(|i| TrackSpec::notes(&format!("Track {i}"), BASS, 1).value(m.bass, 0)).collect();
    let row = vec!["C-4 01 7F .. .. D04  80~"; 12].join(" | ");
    let text: String = (0..64).map(|i| format!("{i:02X}: {row}\n")).collect();
    let mut h = stage_of(64, tracks, &text);
    h.draw();
    let mut times: Vec<f64> = (0..60)
        .map(|_| {
            let start = busy_ms();
            h.draw();
            busy_ms() - start
        })
        .collect();
    times.sort_by(f64::total_cmp);
    println!("a full screen takes {:.2} ms of the processor, at best {:.2}", times[30], times[0]);
    // In a release build the aim is two. The machine that runs this may be busy with other things, so only what is
    // far off is a failure here.
    assert!(times[0] < 60.0, "{:.2} ms", times[0]);
}

#[test]
fn in_a_track_wider_than_the_screen_the_column_of_the_cursor_is_seen() {
    let mut h = stage_of(16, |_| vec![TrackSpec::notes("Wide", BASS, 30)], "04: C-4");
    put(&mut h, 0, 25, Stop::Note, 4);
    h.tap(Physical::KeyB);
    assert!(h.shows("G-4 01") && !h.shows("C-4"));
    keys(&mut h, "Home");
    assert!(h.shows("C-4") && !h.shows("G-4 01"));
}

#[test]
fn the_meters_are_drawn_until_they_have_fallen() {
    use hum_ui::View;
    let mut h = stage("");
    let machine = h.song().instrument(BASS).unwrap().machine;
    let point = hum_link::Point::Machine { machine, port: 0 };
    let lively = |h: &mut Stage| {
        h.draw();
        h.with(|view, ctx| view.lively(ctx))
    };
    h.now = 5.0;
    assert!(!lively(&mut h), "nothing sounds: nothing has to be drawn again");
    h.hold(C);
    h.now = 9.0;
    assert!(lively(&mut h), "a key is held");
    h.release(C);
    h.fake().levels.insert(point, (0.5, 0.1));
    assert!(lively(&mut h));
    h.fake().levels.clear();
    assert!(lively(&mut h), "the meter is still falling");
    for _ in 0..60 {
        h.draw();
    }
    assert!(!lively(&mut h));
}

#[test]
fn a_machine_that_a_solo_cuts_off_shows_no_level() {
    use hum_ui::View;
    let mut h = stage("");
    let machine = h.song().instrument(BASS).unwrap().machine;
    let song = h.song();
    let other = song.machines.iter().map(|m| m.id).find(|&id| id != machine && song.can_be_solo(id)).unwrap();
    h.now = 5.0;
    h.fake().levels.insert(hum_link::Point::Machine { machine, port: 0 }, (0.5, 0.1));
    let lively = |h: &mut Stage| {
        for _ in 0..60 {
            h.draw();
        }
        h.with(|view, ctx| view.lively(ctx))
    };
    assert!(lively(&mut h));
    h.ws.edit("Solo", |song| Ok(song.machine_mut(other).unwrap().solo = true)).unwrap();
    assert!(h.song().silenced_by_solo().contains(&machine));
    assert!(!lively(&mut h));
}

/// What this thread has had of the processor: waiting for other programs does not count.
fn busy_ms() -> f64 {
    let times = std::fs::read_to_string("/proc/thread-self/schedstat").expect("the times of this thread");
    times.split(' ').next().and_then(|ns| ns.parse::<f64>().ok()).expect("a number") / 1e6
}
