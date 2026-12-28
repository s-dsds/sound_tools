use super::*;

fn slices(h: &H) -> Vec<u64> {
    first(h).slices.clone()
}

/// A second and a half with hits at these frames, at 8000 samples a second.
const HITS: [usize; 3] = [3000, 6000, 9000];

fn hits() -> H {
    let mut seed = 1u32;
    let mut noise = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / (1 << 23) as f32 - 1.0
    };
    let mut sound = vec![0.0f32; 12_000];
    for (at, loud) in HITS.into_iter().zip([0.9, 0.05, 0.9]) {
        (0..2000).for_each(|i| sound[at + i] = loud * noise() * (-(i as f32) / 300.0).exp());
    }
    let mut h = harness(&[vec![sound.clone()]]);
    let id = first(&h).id;
    h.fake().sounds.insert(id, Arc::new(SampleData::new(vec![sound], 8000.0)));
    h.ws.edit("Rate", |song| Ok(song.sample_mut(id).unwrap().rate = 8000)).unwrap();
    h.draw();
    h
}

#[test]
fn a_point_is_put_at_the_cursor_and_the_nearest_one_removed() {
    let mut h = one(1000);
    keys(&mut h, "Insert");
    assert_eq!(h.said(), ["The first slice begins there already"]);
    for at in [600, 300] {
        h.view.place.go(at, false, 1000);
        keys(&mut h, "Insert");
    }
    assert_eq!(slices(&h), [300, 600]);
    assert_eq!(h.ws.undo_label(), Some("Slice point"));
    h.view.place.go(500, false, 1000);
    keys(&mut h, "Ctrl+Delete");
    assert_eq!(slices(&h), [300]);
    keys(&mut h, "Ctrl+Shift+Delete");
    assert!(slices(&h).is_empty());
    h.ws.undo();
    assert_eq!(slices(&h), [300]);
}

#[test]
fn hits_are_sliced_with_a_sensitivity_that_moves_the_points_live() {
    let mut h = hits();
    keys(&mut h, "Ctrl+H");
    assert!(h.shows("Slice by hits"));
    let count = |h: &H| h.view.tool.as_ref().unwrap().slices(&[], h.view.frames).unwrap().len();
    (0..20).for_each(|_| keys(&mut h, "Left"));
    let few = count(&h);
    (0..40).for_each(|_| keys(&mut h, "Right"));
    assert!(few < 3 && count(&h) == 3, "{few}, {}", count(&h));
    assert!(slices(&h).is_empty(), "nothing is changed until they are taken");
    keys(&mut h, "Enter");
    let found = slices(&h);
    assert!(found.len() == 3 && found.iter().zip(HITS).all(|(at, hit)| (*at as usize).abs_diff(hit) < 60), "{found:?}");
    assert_eq!(h.ws.undo_label(), Some("Slice by hits"));
    assert!(!h.shows("Slice by hits"));
    keys(&mut h, "Ctrl+Shift+Delete Ctrl+H Esc");
    assert!(slices(&h).is_empty(), "left without taking them");
}

#[test]
fn even_slices_and_slices_by_beats_fill_the_sample_or_the_selection() {
    let mut h = one(2000);
    keys(&mut h, "Ctrl+Shift+H");
    answer(&mut h, "4");
    assert_eq!(slices(&h), [500, 1000, 1500]);
    select(&mut h, 1000..1500);
    keys(&mut h, "Alt+Shift+H");
    answer(&mut h, "1/2");
    assert_eq!(slices(&h), [500, 1000, 1250, 1500], "those outside stay");
    keys(&mut h, "Ctrl+D Alt+Shift+H");
    answer(&mut h, "2");
    assert_eq!(slices(&h), [1000]);
}

#[test]
fn points_go_to_zero_crossings_one_or_all() {
    let mut h = harness(&[vec![wave(1000)]]);
    h.ws.edit("Slices", |song| Ok(song.sample_mut(song.samples[0].id).unwrap().slices = vec![110, 390, 720])).unwrap();
    h.view.place.go(400, false, 1000);
    keys(&mut h, "Alt+Z");
    assert_eq!(slices(&h), [110, 400, 720]);
    keys(&mut h, "Alt+Shift+Z");
    assert_eq!(slices(&h), [100, 400, 700]);
}

#[test]
fn the_ways_out_ask_the_program_for_this_sample() {
    let mut h = one(1000);
    h.ws.edit("Slices", |song| Ok(song.sample_mut(song.samples[0].id).unwrap().slices = vec![500])).unwrap();
    let id = first(&h).id;
    keys(&mut h, "Alt+1 Alt+2 Alt+3");
    let actions = h.take_actions();
    assert!(matches!(actions[0], Action::Do(Deed::ToSampler(of)) if of == id));
    assert!(matches!(actions[1], Action::Do(Deed::SlicesToPattern(of)) if of == id));
    assert!(matches!(actions[2], Action::Do(Deed::SlicesToSamples(of)) if of == id));
}

#[test]
fn a_sample_without_slices_becomes_an_instrument_or_a_layer_of_the_one_in_hand() {
    let mut h = one(1000);
    h.session.instrument = 7;
    let id = first(&h).id;
    keys(&mut h, "Alt+1 Alt+5");
    let actions = h.take_actions();
    assert!(matches!(actions[0], Action::Do(Deed::ToSampler(of)) if of == id));
    assert!(matches!(actions[1], Action::Do(Deed::ToLayer(of, 7)) if of == id));
}

#[test]
fn a_tool_says_its_keys_in_a_narrow_window_too() {
    let mut h = hits();
    h.screen.resize(512, 300);
    keys(&mut h, "Ctrl+H");
    let text = h.text();
    assert!(["slices", "%", "Enter", "Esc"].into_iter().all(|word| text.lines().any(|line| line.contains("slices") && line.contains(word))), "{text}");
    h.screen.resize(1024, 600);
    let text = h.text();
    assert!(text.contains("Slice by hits: ") && text.contains("Left Right fewer or more   Enter takes them   Esc leaves"), "{text}");
}
