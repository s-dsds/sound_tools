use crate::common::*;
use hum_screen::input::{Key, Mods, Physical};
use hum_song::Builder;
use hum_song::{Song, TrackSpec};
use hum_ui::Harness;
use hum_view_misc::SongView;

fn open(song: Song) -> Harness<SongView> {
    let mut h = Harness::new(SongView::new()).with_song(song);
    h.draw();
    h
}

/// Down to a field by its place in the list of fields.
fn go(h: &mut Harness<SongView>, field: usize) {
    for _ in 0..field {
        h.press(Key::Down);
    }
}

#[test]
fn a_title_typed_is_one_step_to_undo() {
    let mut h = open(Song::new());
    h.type_text("Night Bus");
    assert_eq!(h.song().title, "Night Bus");
    assert!(h.shows("Night Bus"));
    h.press(Key::Down);
    h.type_text("me");
    assert_eq!(h.song().author, "me");
    assert_eq!(h.ws.undo().as_deref(), Some("Author"));
    assert_eq!(h.ws.undo().as_deref(), Some("Song title"));
    assert_eq!(h.song().title, "");
    assert!(!h.shows("Night Bus"), "the field follows the undo");
}

#[test]
fn numbers_are_typed_or_stepped() {
    let mut h = open(Song::new());
    go(&mut h, 2);
    h.type_text("174.5");
    assert_eq!(h.song().tempo(), 125.0, "not before it is taken");
    h.press(Key::Enter);
    assert_eq!(h.song().tempo(), 174.5);
    assert_eq!(h.ws.undo_label(), Some("Tempo"));
    h.press(Key::Right);
    assert_eq!(h.song().lpb, 5, "Enter went on to the rows per beat");
    h.press(Key::Down);
    h.press(Key::Left);
    assert_eq!(h.song().tpl, 5);
    h.press(Key::Down);
    h.type_text("3");
    h.press(Key::Down);
    assert_eq!(h.song().beats_per_bar, 3, "going on takes the number too");
}

#[test]
fn a_number_typed_counts_when_the_screen_is_left() {
    let mut h = open(Song::new());
    go(&mut h, 2);
    h.type_text("90");
    h.with(|view, ctx| hum_ui::View::leave(view, ctx));
    assert_eq!(h.song().tempo(), 90.0);
}

#[test]
fn the_loop_is_switched_on_and_never_ends_before_it_starts() {
    let mut h = open(Song::new());
    alt(&mut h, 'l');
    assert!(h.song().loop_on);
    go(&mut h, 7);
    h.type_text("20");
    h.press(Key::Enter);
    assert_eq!((h.song().loop_start, h.song().loop_end), (20.0, 36.0), "the loop moves as a whole");
    assert!(h.shows("bar 6, beat 1") && h.shows("bar 10, beat 1"));
    h.type_text("8");
    h.press(Key::Enter);
    assert_eq!(h.song().loop_end, 36.0);
    assert_eq!(h.said(), ["The loop ends after its start, beat 20"]);
    assert!(h.shows("36"), "the field shows what the song has");
}

fn arranged() -> Song {
    let mut b = Builder::new("Warehouse 91", 120.0);
    let bass = b.synth("Bass", &["Tone"]);
    let number = b.instrument(bass);
    let pattern = b.pattern("A", 16, &[TrackSpec::notes("Bass", number, 1)], "");
    for bar in 0..5 {
        b.play(pattern, f64::from(bar) * 4.0);
    }
    b.build()
}

#[test]
fn the_song_is_counted_and_looped_as_a_whole() {
    let mut h = open(arranged());
    for words in ["5 bars   20 beats   10.00 s", "2   1 cable", "1 lane   5 clips"] {
        assert!(h.shows(words), "{words}\n{}", h.text());
    }
    alt(&mut h, 'w');
    let song = h.song();
    assert_eq!((song.loop_on, song.loop_start, song.loop_end), (true, 0.0, 20.0));
}

#[test]
fn the_message_takes_many_lines() {
    let mut h = open(Song::new());
    alt(&mut h, 'm');
    h.type_text("play loud");
    h.press(Key::Enter);
    h.type_text("then louder");
    assert_eq!(h.song().message, "play loud\nthen louder");
    assert_eq!(row_of(&mut h, "then louder"), row_of(&mut h, "play loud") + 1);
    assert_eq!(h.ws.undo().as_deref(), Some("Message"));
    assert!(!h.shows("louder"));
}

#[test]
fn letters_in_a_field_are_text_and_play_no_notes() {
    let mut h = open(band());
    h.tap(Physical::KeyZ);
    assert!(!h.fake().calls.iter().any(|call| call.starts_with("note_on")));
    assert!(h.song().title.contains('z'));
}

#[test]
fn the_instruments_stand_beside_and_take_the_keys_with_tab() {
    let mut h = open(band());
    for words in ["01  Kick", "0A  Pad", "Growl"] {
        assert!(h.shows(words), "{words}\n{}", h.text());
    }
    h.press_with(Mods::SHIFT, Key::Tab);
    h.press(Key::Down);
    assert_eq!(h.session.instrument, 2);
    ctrl(&mut h, 'r');
    h.type_text("Break");
    h.press(Key::Enter);
    assert_eq!(h.song().instrument(2).unwrap().name, "Break");
    h.press(Key::Tab);
    h.type_text("x");
    assert!(h.song().title.contains('x'), "Tab goes round to the first field");
}

#[test]
fn a_click_takes_the_keys_to_a_field_and_a_number_typed_before_counts() {
    let mut h = open(Song::new());
    go(&mut h, 2);
    h.type_text("99");
    let row = row_of(&mut h, "Author");
    h.click(24, row);
    assert_eq!(h.song().tempo(), 99.0);
    h.type_text("me");
    assert_eq!(h.song().author, "me");
}

#[test]
fn the_menu_has_the_songs_commands_and_the_lists() {
    let mut h = open(arranged());
    h.press(Key::Esc);
    for what in ["Play the loop round and round", "Loop the whole song", "Add an instrument for a machine"] {
        assert!(h.shows(what), "{what}");
    }
    click_on(&mut h, "Loop the whole song");
    assert!(h.song().loop_on);
    assert!(!h.shows("Loop the whole song"), "the menu has closed");
}

#[test]
fn what_the_song_contains_is_told_in_every_window() {
    let mut h = open(band());
    for (width, height) in [(1600, 1000), (1024, 600), (640, 400), (512, 300)] {
        h.screen.resize(width, height);
        let text = h.text();
        for part in ["Contents", "Length", "Machines", "Patterns", "Arrangement", "Samples", "Title", "Loop to beat", "Message", "Instruments", "all commands"] {
            assert!(text.contains(part), "{part} at {width}\n{text}");
        }
        // Whole words or none.
        assert!(!text.contains('…'), "{width}\n{text}");
    }
}
