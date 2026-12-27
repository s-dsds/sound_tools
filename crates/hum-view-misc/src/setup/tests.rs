//! What needs MIDI devices, of which the stand-in engine has none: they are put into the screen by hand.

use super::*;
use hum_ui::Harness;

fn open(name: &str) -> Harness<SetupView> {
    let file = std::env::temp_dir().join(format!("hum-setup-{}-{name}", std::process::id())).join("settings");
    let mut h = Harness::new(SetupView::new(Settings::default(), file));
    let source = |id, name: &str| Source { id, name: name.into(), connected: false };
    h.view.sources = vec![source(4, "Keys"), source(9, "Pads")];
    h.draw();
    h
}

fn end(h: Harness<SetupView>) {
    let _ = std::fs::remove_dir_all(h.view.file.parent().unwrap());
}

#[test]
fn a_midi_device_is_switched_on_and_off_and_remembered_by_name() {
    let mut h = open("keys");
    h.view.go(Zone::Midi, false);
    h.press(Key::Down);
    h.press(Key::Enter);
    assert!(h.fake().called("connect_source 9 true"));
    assert!(h.shows("■ Pads") && h.shows("□ Keys"));
    assert_eq!(Settings::load(&h.view.file).midi, ["Pads"]);
    h.press(Key::Space);
    assert!(h.fake().called("connect_source 9 false"));
    assert!(Settings::load(&h.view.file).midi.is_empty());
    end(h);
}

#[test]
fn a_click_switches_a_midi_device() {
    let mut h = open("mouse");
    let (col, row) = h.screen.find("□ Keys").unwrap();
    h.click(col, row);
    assert!(h.fake().called("connect_source 4 true"));
    end(h);
}

#[test]
fn a_device_pulled_out_goes_from_the_list() {
    let mut h = open("gone");
    h.with(|view, ctx| view.happened(ctx, &Happened::SourcesChanged));
    assert!(h.shows("none found") && !h.shows("Keys"));
    end(h);
}
