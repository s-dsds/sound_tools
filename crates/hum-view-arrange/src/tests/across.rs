//! What stands where when time runs right.

use super::*;

#[test]
fn clips_are_boxes_from_their_start_to_their_end() {
    let mut bench = across();
    bench.draw();
    let layout = layout(&bench);
    let theme = bench.theme;
    let body = layout.body_px();
    let drums = layout.px(layout.slots[0].clips);
    // Sixteen pixels to the beat: the second clip begins 256 pixels in and is 128 wide.
    let (left, y) = (body.x + 256, drums.y + 40);
    assert_eq!(bench.screen.get(left, y), Some(theme.grid));
    assert_eq!(bench.screen.get(left + 127, y), Some(theme.grid));
    assert_eq!(bench.screen.find_px("01 Fill"), Some((left + 4, drums.y)));
    assert_eq!(bench.screen.find_px("Drums").map(|at| at.1), Some(drums.y));
    let voice = layout.px(layout.slots[2].clips);
    assert_eq!(bench.screen.find_px("voice take"), Some((body.x + 64 + 4 + 16, voice.y)));
}

#[test]
fn the_notes_of_a_pattern_are_drawn_where_they_sound() {
    let mut bench = across();
    bench.draw();
    let layout = layout(&bench);
    let bass = layout.px(layout.slots[1].clips);
    let picture = |from: i32, to: i32| {
        let rows = bass.y + 18..bass.bottom() - 2;
        let all = rows.flat_map(|y| (from..to).map(move |x| (x, y)));
        all.filter(|(x, y)| bench.screen.get(*x, *y) == Some(bench.theme.note)).map(|(_, y)| y).min()
    };
    let start = layout.px_of(8.0);
    // The first note lasts for six rows of four pixels, then a higher one follows.
    let (first, second) = (picture(start + 2, start + 20).unwrap(), picture(start + 26, start + 120).unwrap());
    assert!(second < first, "{second} is above {first}");
}

#[test]
fn a_waveform_is_drawn_from_the_peaks_of_the_sample() {
    let mut bench = across();
    bench.draw();
    let layout = layout(&bench);
    let voice = layout.px(layout.slots[2].clips);
    let lit = |second: f64| {
        let x = layout.px_of(4.0 + second * 2.0);
        (voice.y + 17..voice.bottom()).filter(|y| bench.screen.get(x, *y) == Some(bench.theme.audio)).count()
    };
    // Silent, loud, silent, loud, for a second each; the picture is 47 pixels high.
    assert_eq!((lit(0.5), lit(2.5)), (1, 1));
    assert!(lit(1.5) > 30 && lit(3.5) > 30, "{} {}", lit(1.5), lit(3.5));
}

#[test]
fn a_sound_that_is_not_loaded_yet_is_an_empty_box_with_its_name() {
    let mut bench = across();
    bench.fake().sounds.clear();
    bench.draw();
    assert!(bench.screen.find_px("voice take").is_some());
    let voice = layout(&bench).px(layout(&bench).slots[2].clips);
    let audio = (voice.x..voice.right()).flat_map(|x| (voice.y..voice.bottom()).map(move |y| (x, y)));
    assert_eq!(audio.filter(|(x, y)| bench.screen.get(*x, *y) == Some(bench.theme.audio)).count(), 0);
}

#[test]
fn a_name_ends_where_a_later_clip_lies_over_it() {
    let mut bench = across();
    bench.ws.edit("Over", |song| edit::move_clips(song, &[C2], -14.0, 0)).unwrap();
    // The cursor out of the way.
    at(&mut bench, VOICE, 32.0);
    bench.draw();
    let layout = layout(&bench);
    let y = layout.px(layout.slots[0].clips).y;
    let first = bench.screen.runs().into_iter().find(|run| run.y == y && run.text.starts_with("00")).unwrap();
    assert_eq!(first.x, layout.px_of(0.0) + 4);
    let over = layout.px_of(2.0);
    // The strip of the second clip's name begins with its frame and its own ground, not with the end of "Beat".
    for x in over + 1..over + 4 {
        for dy in 1..14 {
            assert_eq!(bench.screen.get(x, y + dy), Some(bench.theme.raised));
        }
    }
}

#[test]
fn clips_that_were_picked_are_filled_and_the_one_at_the_cursor_only_has_an_outline() {
    for mut bench in both() {
        bench.draw();
        let shown = layout(&bench);
        // On the grid's own ground, a little before the end of the clip and beside its line, notes and text.
        let ground = |bench: &Bench, lane: usize, beat: f64| {
            let (x, y) = shown.point(&shown.slots[lane], beat, 0.0);
            let place = shown.px(shown.slots[lane].clips);
            let (x, y) = if shown.across { (x - 5, place.bottom() - 4) } else { (place.right() - 3, y - 5) };
            bench.screen.get(x, y) == Some(bench.theme.selection())
        };
        let all = |bench: &Bench| [ground(bench, 0, 16.0), ground(bench, 0, 24.0), ground(bench, 1, 16.0)];
        assert_eq!(all(&bench), [false; 3], "the cursor is on the first clip");
        bench.view.picks = vec![C1, C3];
        bench.draw();
        assert_eq!(all(&bench), [true, false, true]);
    }
}

#[test]
fn lanes_with_sound_or_a_curve_are_higher_until_someone_sizes_them() {
    let mut bench = across();
    let rows = |bench: &Bench| layout(bench).slots.iter().map(|slot| slot.clips.rows).collect::<Vec<_>>();
    assert_eq!(rows(&bench), [4, 4, 7]);
    bench.ws.edit("Curve", |song| edit::add_envelope(song, BASS, EnvTarget::CableGain(CableId(60)))).unwrap();
    assert_eq!(rows(&bench), [4, 6, 7]);
    at(&mut bench, VOICE, 0.0);
    bench.press_with(hum_screen::input::Mods::ALT, hum_screen::input::Key::PageDown);
    assert_eq!(rows(&bench), [4, 6, 8]);
}

#[test]
fn the_ruler_shows_bars_markers_and_the_loop() {
    let mut bench = across();
    bench.ws.edit("Marker", |song| Ok(edit::set_marker(song, 8.0, "Drop"))).unwrap();
    bench.ws.edit("Loop", |song| edit::set_loop(song, 8.0, 16.0)).unwrap();
    bench.draw();
    let layout = layout(&bench);
    let ruler = layout.px(layout.ruler);
    assert_eq!(bench.screen.find_px("Drop"), Some((layout.px_of(8.0) + 4, ruler.y)));
    let numbers: Vec<_> = bench.screen.runs().into_iter().filter(|run| run.y == ruler.y + 16 && run.x >= ruler.x).collect();
    assert_eq!((numbers[2].text.as_str(), numbers[2].x), ("3", layout.px_of(8.0) + 4));
    assert_eq!(bench.screen.get(layout.px_of(12.0), ruler.bottom() - 2), Some(bench.theme.live));
    assert_ne!(bench.screen.get(layout.px_of(17.0), ruler.bottom() - 2), Some(bench.theme.live));
}

/// Where the lines are at which the pattern of the only clip begins again, from the left edge of the lanes.
fn repeats(length: f64, first_row: u32, from: f64) -> Vec<i32> {
    let mut bench = across();
    bench.ws.edit("One", |song| {
        let mut long = clip(C1, BEAT, 0.0, length);
        long.content = ClipContent::Pattern { pattern: BEAT, first_row };
        song.lanes = vec![lane(DRUMS, "Drums", vec![long])];
        // No notes between the lines, and none of the lines of the grid.
        song.patterns[0] = pattern(BEAT, "Beat", 64, &[]);
        Ok(())
    })
    .unwrap();
    bench.view.from = from;
    bench.draw();
    let layout = layout(&bench);
    let (body, row) = (layout.lanes_px(), layout.px(layout.slots[0].clips));
    let line = |x: &i32| (row.y + 20..row.y + 40).all(|y| bench.screen.get(body.x + *x, y) == Some(bench.theme.grid));
    (1..body.w).filter(line).collect()
}

#[test]
fn a_clip_of_any_length_is_drawn_as_far_as_it_is_seen() {
    let (done, wait) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let all = [(1e15, 0, 0.0), (1e300, 0, 0.0), (1e15, 16, 1000.0)];
        let _ = done.send(all.map(|(length, first_row, from)| repeats(length, first_row, from)));
    });
    let [far, farther, later] = wait.recv_timeout(std::time::Duration::from_secs(20)).expect("the picture is not done");
    // 64 rows at four in a beat and 16 pixels to the beat.
    assert_eq!(far[..2], [256, 512], "{far:?}");
    assert_eq!(far, farther);
    // Four beats fewer the first time: at 12, 28 and so on, of which 1004 is the first in sight.
    assert_eq!(later[..2], [4 * 16, 20 * 16], "{later:?}");
    assert_eq!(repeats(40.0, 0, 8.0)[..2], [128, 384], "one that is not seen from its beginning");
}
