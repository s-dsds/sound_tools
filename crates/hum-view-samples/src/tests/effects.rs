//! Ctrl+P: the sample through effects of the song and through any other.

use super::*;
use hum_ui::Station;
use hum_song::MachineId;

fn asked(h: &mut H) -> Option<(Range<usize>, Vec<Station>, f64)> {
    h.take_actions().into_iter().find_map(|action| match action {
        Action::Do(Deed::Through { frames, chain, tail, .. }) => Some((frames, chain, tail)),
        _ => None,
    })
}

fn with_an_echo(h: &mut H) -> MachineId {
    let mut b = Builder { song: h.song().clone() };
    b.synth("Bass", &[]);
    let echo = b.effect("Echo", &[]);
    h.ws.edit("Machines", |song| Ok(*song = b.song)).unwrap();
    echo
}

fn plugin(sound: Option<&str>) -> Station {
    Station::plugin("test.echo", sound)
}

#[test]
fn the_selection_goes_through_an_effect_of_the_song() {
    let mut h = one(1000);
    let echo = with_an_echo(&mut h);
    select(&mut h, 100..500);
    keys(&mut h, "Ctrl+P");
    assert!(h.shows("Process through effects") && h.shows("Echo") && !h.shows("Bass"));
    assert!(h.shows("is kept until it is silent, 10 s at most"));
    keys(&mut h, "Left Left Enter");
    assert_eq!(asked(&mut h), Some((100..500, vec![Station::Machine(echo)], 2.0)));
}

#[test]
fn every_effect_plugin_is_offered_with_its_sounds() {
    let mut h = one(1000);
    keys(&mut h, "Ctrl+P");
    assert!(h.shows("Test Echo") && !h.shows("Test Synth"), "the song has no machine, and needs none");
    let song = h.ws.song().clone();
    keys(&mut h, "Enter");
    assert!(h.shows("A sound for Test Echo") && h.shows("As it comes") && h.shows("Second"));
    assert_eq!(h.ws.song(), &song);
    keys(&mut h, "Esc");
    assert!(h.shows("Process through effects"), "Esc goes back to the effects");
    keys(&mut h, "Enter Down Down Enter");
    assert_eq!(asked(&mut h), Some((0..1000, vec![plugin(Some("Test/Second"))], 10.0)));
    keys(&mut h, "Ctrl+P Enter Enter");
    assert_eq!(asked(&mut h).unwrap().1, [plugin(None)]);
    keys(&mut h, "Ctrl+R");
    assert_eq!(asked(&mut h), Some((0..1000, vec![plugin(None)], 10.0)), "the last edit again");
}

#[test]
fn several_effects_go_in_a_row() {
    let mut h = one(1000);
    let echo = with_an_echo(&mut h);
    keys(&mut h, "Ctrl+P Insert");
    assert!(h.shows("Go: Echo"));
    // Below the line that goes stand the machine and then the plugin.
    keys(&mut h, "Down Down Insert Down Insert");
    assert!(h.shows("Go: Echo → Test Echo \"First\""), "{}", h.text());
    keys(&mut h, "Down Insert Backspace Enter");
    assert_eq!(asked(&mut h).unwrap().1, [Station::Machine(echo), plugin(Some("Test/First"))]);
    // Enter on one more takes it along.
    keys(&mut h, "Ctrl+P Insert Down Down Enter");
    assert!(h.shows("After Echo"));
    keys(&mut h, "Enter");
    assert_eq!(asked(&mut h).unwrap().1, [Station::Machine(echo), plugin(None)]);
    keys(&mut h, "Ctrl+P Esc");
    assert!(!h.shows("Process through effects"));
}

#[test]
fn nothing_rings_on_behind_a_loop_or_the_last_slice_unless_it_is_asked_for() {
    let mut h = one(1000);
    h.ws.edit("Slice", |song| Ok(song.samples[0].clone()).map(|sample| song.sample_mut(sample.id).unwrap().slices = vec![500])).unwrap();
    keys(&mut h, "Ctrl+P");
    assert!(h.shows("is cut"));
    keys(&mut h, "Enter Enter");
    assert_eq!(asked(&mut h).unwrap().2, 0.0);
    select(&mut h, 0..500);
    keys(&mut h, "Ctrl+P");
    assert!(h.shows("is kept until it is silent"), "in the middle it is mixed into what follows");
}

#[test]
fn a_double_click_chooses_and_a_click_beside_closes() {
    let mut h = one(1000);
    keys(&mut h, "Ctrl+P");
    let (col, row) = h.draw().find("Test Echo").unwrap();
    let (x, y) = h.middle_of(col, row);
    let down = hum_screen::input::MouseEvent { clicks: 2, ..hum_screen::input::MouseEvent::down(x, y) };
    h.mouse(down);
    assert!(h.shows("A sound for Test Echo"));
    h.click(3, 3);
    assert!(!h.shows("A sound for") && asked(&mut h).is_none());
}
