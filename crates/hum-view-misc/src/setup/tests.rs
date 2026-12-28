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
    assert!(Settings::load(&h.view.file).midi_off.is_empty(), "all that is not switched off is listened to");
    h.press(Key::Space);
    assert!(h.fake().called("connect_source 9 false"));
    assert_eq!(Settings::load(&h.view.file).midi_off, ["Pads"]);
    end(h);
}

#[test]
fn two_midi_devices_of_one_name_are_switched_together() {
    let mut h = open("twins");
    let twin = |id| Source { id, name: "Keys".into(), connected: true };
    h.view.sources = vec![twin(4), twin(9)];
    h.draw();
    let (col, row) = h.screen.find("■ Keys").unwrap();
    h.click(col, row);
    assert!(h.fake().called("connect_source 4 false") && h.fake().called("connect_source 9 false"));
    assert!(!h.shows("■ Keys"), "the settings could not tell them apart the next time");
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

#[test]
fn in_a_narrow_window_no_word_of_the_setup_is_cut() {
    let mut h = open("narrow");
    for (width, height) in [(1024, 600), (800, 600), (640, 400), (512, 300)] {
        h.screen.resize(width, height);
        let mut seen = String::new();
        for zone in ZONES {
            h.view.go(zone, false);
            seen.push_str(&h.text());
        }
        // Whether in one line or in two.
        let words = seen.split_whitespace().collect::<Vec<_>>().join(" ");
        let row = |text: &str| assert!(words.contains(text), "{text} at {width}\n{seen}");
        row("44100 │ 48000 │ 88200 │ 96000 Hz");
        row("64 │ 128 │ 256 │ 512 │ 1024 │ 2048 5.3 ms");
        row("window pixels to a pixel");
        for part in ["Sound card", "Stream", "MIDI devices", "□ Keys", "□ Pads", "Look and remote control", "Plugin folders", "Plugins", "all commands"] {
            row(part);
        }
        assert!(seen.contains("remote control") && !seen.contains("thro…"), "{seen}");
        let lines: Vec<&str> = seen.lines().collect();
        let first = lines.iter().position(|line| line.contains("may work on the open song")).expect("the sentence");
        let both = format!("{} {}", lines[first], lines[first + 1]);
        for word in "may work on the open song through the remote control".split(' ') {
            assert!(both.contains(word), "{word} at {width}: {both}");
        }
    }
    end(h);
}

#[test]
fn where_the_parts_of_the_setup_do_not_all_fit_a_mark_says_so_and_tab_leads_there() {
    let mut h = open("stack");
    assert!(!h.shows("more"));
    h.screen.resize(512, 300);
    assert!(h.shows("▼ more") && h.shows("Sound card") && !h.shows("Plugin folders"), "{}", h.text());
    h.press_with(Mods::SHIFT, Key::Tab);
    assert!(h.shows("▲ more") && h.shows("Plugins") && !h.shows("Sound card"), "{}", h.text());
    // What is out of sight takes no click.
    let before = h.view.zone;
    for row in 0..18 {
        h.with(|view, _| view.go(before, false));
        h.draw();
        h.click(3, row);
        assert!(matches!(h.view.zone, Zone::Plugins | Zone::Folders), "row {row}");
    }
    end(h);
}
