use super::*;
use std::time::Instant;

#[test]
fn the_screen_names_the_pattern_its_tracks_and_what_is_typed_next() {
    let mut h = stage("00: C-4 01 7F  40~ | C-5\n04: ===");
    let screen = h.text();
    for text in ["Pattern 00 One", "Rows 16", "Beat 4", "Instrument 01 Bass", "Octave 4", "Step 1", "1 Bass", "2 Lead", "Cutoff"] {
        assert!(screen.contains(text), "{text} is missing in\n{screen}");
    }
    assert!(screen.contains("00 "), "rows have numbers");
    assert!(screen.contains("40↓"), "a glide points down to the next value");
    assert!(screen.contains("Note C-4 on 01 Bass"));
    assert!(screen.contains("··· ·· ·· ···"), "empty fields are dots");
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
            let start = Instant::now();
            h.draw();
            start.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    times.sort_by(f64::total_cmp);
    println!("a full screen takes {:.2} ms, at best {:.2}", times[30], times[0]);
    // In a release build the aim is two. The machine that runs this may be busy with other things, so only what is
    // far off is a failure here.
    assert!(times[0] < 60.0, "{:.2} ms", times[0]);
}
