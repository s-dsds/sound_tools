use super::*;
use crate::place::Place;

#[test]
fn the_numbers_tell_places_levels_and_the_loop() {
    let mut h = harness(&[vec![vec![0.5; 4000]]]);
    select(&mut h, 1000..2000);
    keys(&mut h, "Ctrl+L");
    let text = h.text();
    for part in ["Start         1000    1.0000 s     2.000 b", "End           2000    2.0000 s     4.000 b"] {
        assert!(text.contains(part), "{part}\n{text}");
    }
    assert!(text.contains("Length        1000    1.0000 s     2.000 b"));
    assert!(text.contains("Peak     -6.0 dB") && text.contains("Level    -6.0 dB"));
    assert!(text.contains("Loop     forward") && text.contains("Length   2.000 b"));
}

#[test]
fn a_selected_slice_is_the_current_one_though_the_cursor_is_at_its_end() {
    let mut h = one(4000);
    h.ws.edit("Slices", |song| Ok(song.sample_mut(song.samples[0].id).unwrap().slices = vec![1000, 2000])).unwrap();
    select(&mut h, 1000..2000);
    assert!(h.shows("Slice    2"));
    keys(&mut h, "Ctrl+D");
    assert!(h.shows("Slice    3"), "without one it is the slice at the cursor");
}

#[test]
fn loudness_is_not_told_of_a_part_too_short_for_it() {
    let mut h = harness(&[vec![wave(4000)]]);
    assert!(h.shows("LUFS"));
    select(&mut h, 100..400);
    assert!(h.shows("Loudness too short") && !h.shows("LUFS"));
}

#[test]
fn a_small_screen_names_its_numbers_too() {
    let mut h = one(4000);
    h.screen.resize(1280, 720);
    assert!(h.shows("Fades    line") && h.shows("Stretch  music"));
}

const NUMBERS: [&str; 20] = [
    "Cursor ", "Start ", "End ", "Length ", "Level ", "Peak ", "Mean ", "Loudness ", "Loop ", "Ctrl+L loops the", "selection", "Root     C-5 +0",
    "Tempo    120.00", "Fades    line", "Stretch  music", "Mouse    selects", "Copied   nothing", "Tall     x1.0", "Slice    -", "zoom ",
];

#[test]
fn a_narrow_window_puts_the_rest_of_the_numbers_below() {
    let mut h = one(4000);
    h.screen.resize(1024, 600);
    let text = h.text();
    for number in NUMBERS {
        assert!(text.contains(number), "{number}\n{text}");
    }
    assert!(!text.contains("Alt+S"), "nothing is hidden\n{text}");
}

#[test]
fn a_very_small_window_leafs_through_the_numbers_and_says_that_there_are_more() {
    let mut h = one(4000);
    h.screen.resize(512, 300);
    let mut seen = String::new();
    let first = h.text();
    for page in 1..=4 {
        let text = h.text();
        assert!(text.contains(&format!("Alt+S more {page}/4")), "{text}");
        seen.push_str(&text);
        keys(&mut h, "Alt+S");
    }
    // What has no room is not there, instead of half of it.
    assert!(first.contains("   zoom ") && first.contains("Esc all commands   ") && !first.contains("Space"), "{first}");
    for number in NUMBERS {
        assert!(seen.contains(number), "{number}\n{seen}");
    }
    assert_eq!(h.text(), first, "round and round");
    let (col, row) = h.screen.find("more 1/4").unwrap();
    h.click(col, row);
    assert!(h.shows("more 2/4"));
}

#[test]
fn the_title_tells_what_the_sample_is() {
    let mut h = harness(&[vec![ramp(2500), ramp(2500)]]);
    assert!(h.text().contains("01 Break  Break.wav   1000 Hz   stereo   2.500 s"));
    keys(&mut h, "Ctrl+Shift+H");
    answer(&mut h, "4");
    assert!(h.shows("4 slices"));
}

#[test]
fn a_sample_that_is_still_loading_or_cannot_be_loaded_says_so() {
    let mut h = one(1000);
    let id = first(&h).id;
    h.fake().sounds.clear();
    assert!(h.shows("Loading…"));
    keys(&mut h, "Alt+G");
    assert_eq!(h.said(), ["There is no sound yet"]);
    let failed = hum_link::Happened::SampleFailed { sample: id, why: "no such file".into() };
    h.with(|view, ctx| hum_ui::View::happened(view, ctx, &failed));
    assert!(h.shows("This sound could not be loaded") && h.shows("no such file"));
}

#[test]
fn both_channels_or_one_wave() {
    let buzz = (0..8000).map(|i| if i % 2 == 0 { 0.5 } else { -0.5 }).collect();
    let mut h = harness(&[vec![buzz, vec![0.0; 8000]]]);
    let lit = |h: &mut H, share: f32| {
        let (wave, audio) = (h.view.layout.wave, h.theme.audio);
        h.draw().get(wave.x + 100, wave.y + (wave.h as f32 * share) as i32) == Some(audio)
    };
    assert!(lit(&mut h, 0.14) && !lit(&mut h, 0.4), "the left one above");
    keys(&mut h, "Alt+O");
    assert!(!lit(&mut h, 0.14) && lit(&mut h, 0.4), "the mix at a quarter of full level");
}

#[test]
fn no_size_of_screen_and_no_zoom_breaks_the_drawing() {
    for (width, height) in [(1600, 1000), (1280, 720), (640, 480), (320, 200), (80, 30)] {
        let mut h = harness(&[vec![wave(5000), wave(5000)]]);
        h.screen.resize(width, height);
        for key in ["Ctrl+Shift+H", "Enter", "Ctrl+L", "Alt+Up", "Up", "End", "Ctrl+Down", "Esc", "Enter", "Esc", "Esc", "Alt+U"] {
            keys(&mut h, key);
            h.draw();
        }
    }
}

/// How long this thread has had the processor: other programs do not count.
#[cfg(target_os = "linux")]
fn worked() -> std::time::Duration {
    let read = std::fs::read_to_string("/proc/thread-self/schedstat").ok();
    let nanos = read.and_then(|text| text.split(' ').next()?.parse().ok());
    std::time::Duration::from_nanos(nanos.expect("Linux tells it"))
}

#[test]
#[cfg(target_os = "linux")]
fn a_busy_screen_is_drawn_in_no_time() {
    let mut h = harness(&[vec![wave(3_000_000), wave(3_000_000)]]);
    let began = std::time::Instant::now();
    while h.view.wave.is_busy() || h.view.measured.is_busy() {
        h.draw();
        assert!(began.elapsed().as_secs() < 60);
    }
    // The stand-in builds new peaks at every question; the real engine keeps them.
    h.ws.edit("Slices", |song| Ok(song.sample_mut(song.samples[0].id).unwrap().slices = (1..200).map(|i| i * 15_000).collect())).unwrap();
    // All of it is measured in plain fills of the screen, which are slowed down by other programs just as much.
    let mut plain = hum_screen::Screen::new(1600, 1000);
    let mut worst = 0.0f64;
    for zoom in 0..24 {
        let began = worked();
        (0..10).for_each(|_| _ = h.draw());
        let drawn = worked() - began;
        (0..10).for_each(|_| std::hint::black_box(&mut plain).clear(h.theme.panel));
        let filled = worked() - began - drawn;
        // The harness clears the screen first.
        let fills = drawn.as_secs_f64() / filled.as_secs_f64().max(1e-6) - 1.0;
        println!("{:>7} {:6.2} ms, {fills:.1} fills", h.view.place.scale.name(), drawn.as_secs_f64() * 100.0);
        worst = worst.max(fills);
        let factor = if zoom % 2 == 0 { 0.5 } else { 0.6 };
        h.view.place.scale = h.view.place.scale.zoomed(factor, 1_500_000, 3_000_000);
    }
    assert!(worst < 25.0, "{worst}");
}

#[test]
fn a_new_place_shows_everything() {
    assert!(Place::new(1000, 500).scale.is_whole(1000));
}

#[test]
fn among_square_letters_nothing_is_cut_off_or_covered() {
    let mut h = one(1000);
    let count = |h: &H| h.screen.runs().iter().filter(|run| run.text.contains("Break") || run.text.contains("all commands")).count();
    h.draw();
    let wanted = count(&h);
    h.screen.set_font(hum_screen::Font::Dense);
    h.draw();
    assert_eq!(count(&h), wanted, "{}", h.text());
    let last = h.screen.runs().iter().map(|run| run.y).max().unwrap();
    assert!(last < 1000 - 16, "the hint stands above the status line: {last}");
    let title = h.screen.runs().iter().find(|run| run.text.contains("Break.wav")).map(|run| run.y).expect("the title is there");
    assert!(h.view.layout.overview.y >= title + 16, "the pictures begin under it");
}
