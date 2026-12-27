use crate::common::*;
use hum_screen::input::{Key, Mods};
use hum_screen::Font;
use hum_ui::{Action, Harness, Look, View};
use hum_view_misc::{Settings, SetupView};
use std::path::PathBuf;

fn open_with(folder: &Folder, settings: Settings) -> (Harness<SetupView>, PathBuf) {
    let file = folder.path().join("settings");
    let mut h = Harness::new(SetupView::new(settings, file.clone()));
    h.draw();
    (h, file)
}

fn open(folder: &Folder) -> (Harness<SetupView>, PathBuf) {
    open_with(folder, Settings::default())
}

fn looks(h: &mut Harness<SetupView>) -> Vec<Look> {
    h.take_actions().into_iter().filter_map(|action| if let Action::SetLook(look) = action { Some(look) } else { None }).collect()
}

#[test]
fn a_sound_card_is_opened_and_remembered() {
    let folder = Folder::new("setup");
    let (mut h, file) = open(&folder);
    assert!(h.shows("■ none") && h.shows("□ Nothing"));
    h.press(Key::Down);
    h.press(Key::Enter);
    assert!(h.fake().called("open_output null"));
    assert!(h.shows("■ Nothing") && h.shows("48000 Hz") && h.shows("no gaps so far"), "{}", h.text());
    assert_eq!(Settings::load(&file).output, "null");
    ctrl(&mut h, 'o');
    assert!(h.fake().called("open_output "), "and closed");
    assert!(h.shows("■ none"));
    assert_eq!(Settings::load(&file).output, "");
}

#[test]
fn another_rate_opens_the_card_again_at_once() {
    let folder = Folder::new("setup");
    let (mut h, file) = open(&folder);
    h.press(Key::Tab);
    h.press(Key::Left);
    assert!(!h.fake().calls.iter().any(|call| call.starts_with("open_output")), "a closed card stays closed");
    h.press_with(Mods::SHIFT, Key::Tab);
    h.press(Key::Down);
    h.press(Key::Enter);
    assert_eq!(h.fake().status.sample_rate, 44_100);
    h.press(Key::Tab);
    h.press(Key::Right);
    assert_eq!(h.fake().status.sample_rate, 48_000);
    h.press(Key::Down);
    h.press(Key::Left);
    let settings = Settings::load(&file);
    assert_eq!((settings.sample_rate, settings.period_frames), (48_000, 128));
    assert!(h.shows("2.7 ms"));
}

#[test]
fn load_and_gaps_are_shown_while_the_card_is_open() {
    let folder = Folder::new("setup");
    let (mut h, _) = open(&folder);
    assert!(!h.shows("load"));
    let status = &mut h.fake().status;
    (status.running, status.load, status.underruns) = (true, 0.42, 3);
    assert!(h.shows("load 42%   3 gaps since it was opened"));
    assert!(h.with(|view, ctx| view.lively(ctx)));
}

#[test]
fn the_look_is_asked_of_the_program_and_remembered() {
    let folder = Folder::new("setup");
    let (mut h, file) = open(&folder);
    ctrl(&mut h, 't');
    ctrl(&mut h, 'f');
    let all = looks(&mut h);
    assert_eq!(all[0], Look { theme: "slate", scale: 1, font: Font::Tall });
    assert_eq!(all[1], Look { theme: "slate", scale: 1, font: Font::Dense });
    let (col, row) = h.draw().find(" 1 │ 2 │ 3 ").unwrap();
    h.click(col + 5, row);
    assert_eq!(looks(&mut h), [Look { theme: "slate", scale: 2, font: Font::Dense }]);
    let settings = Settings::load(&file);
    assert_eq!((settings.theme.as_str(), settings.scale, settings.tall_font), ("slate", 2, false));
    assert_eq!(h.view.settings(), &settings);
}

#[test]
fn a_plugin_folder_is_chosen_searched_and_taken_off_again() {
    let folder = Folder::new("setup");
    let old = folder.dir("plugins/one");
    let new = folder.dir("plugins/two");
    let (mut h, file) = open_with(&folder, Settings { plugin_folders: vec![old.clone()], ..Settings::default() });
    h.press(Key::Insert);
    settle(&mut h);
    assert!(h.shows("A folder with plugins") && h.shows("this folder") && h.shows("one/"), "{}", h.text());
    h.type_text("tw");
    h.press(Key::Enter);
    settle(&mut h);
    h.press_with(Mods::CTRL, Key::Enter);
    assert_eq!(h.view.settings().plugin_folders, [old.clone(), new.clone()]);
    assert!(h.shows("plugins/two"));
    ctrl(&mut h, 'r');
    assert!(h.shows("searching"), "it says so before it goes silent");
    h.draw();
    assert!(h.fake().called("rescan"));
    assert!(h.said().last().unwrap().starts_with("Found "));
    h.press(Key::Delete);
    assert_eq!(Settings::load(&file).plugin_folders, [old]);
}

#[test]
fn what_was_found_is_listed_with_its_kind_and_can_be_searched() {
    let folder = Folder::new("setup");
    let (mut h, _) = open(&folder);
    let names: Vec<String> = h.fake().choices.iter().map(|plugin| plugin.name.clone()).collect();
    assert!(!names.is_empty());
    for name in &names {
        assert!(h.shows(name), "{name}");
    }
    assert!(h.shows("instrument") && h.shows("effect"));
    h.press_with(Mods::SHIFT, Key::Tab);
    h.type_text(&names[1].to_lowercase());
    assert!(h.shows(&format!("/test/{}.clap", names[1])), "{}", h.text());
}

#[test]
fn settings_changed_by_the_program_are_written_too() {
    let folder = Folder::new("setup");
    let (mut h, file) = open(&folder);
    h.view.change(|settings| settings.recent.insert(0, "/songs/a.hum".into())).unwrap();
    assert_eq!(Settings::load(&file).recent, [PathBuf::from("/songs/a.hum")]);
}

#[test]
fn a_settings_file_that_cannot_be_written_is_complained_about() {
    let folder = Folder::new("setup");
    let in_the_way = folder.file("file", b"");
    let mut h = Harness::new(SetupView::new(Settings::default(), in_the_way.join("settings")));
    ctrl(&mut h, 't');
    assert!(h.said()[0].starts_with("The settings could not be written to"));
}

#[test]
fn assistants_are_let_in_by_a_switch() {
    let folder = Folder::new("setup");
    let (mut h, file) = open(&folder);
    let row = row_of(&mut h, "Assistants");
    let (col, _) = h.draw().find("may work on the open song").unwrap();
    h.click(col - 9, row);
    assert!(Settings::load(&file).assistants, "{}", h.text());
}

/// As ALSA lists the devices of a computer with one card, shortened.
fn cards(h: &mut Harness<SetupView>) {
    let list = [
        ("null", "Discard all samples (playback) or generate zero samples (capture)"),
        ("lavrate", "Rate Converter Plugin Using Libav/FFmpeg Library"),
        ("pipewire", "PipeWire Sound Server"),
        ("default", "Default ALSA Output (currently PipeWire Media Server)"),
        ("hw:CARD=Box,DEV=0", "Box, Analog, Direct hardware device without any conversions"),
        ("plughw:CARD=Box,DEV=0", "Box, Analog, Hardware device with all software conversions"),
        ("front:CARD=Box,DEV=0", "Box, Analog, Front output / input"),
    ];
    h.fake().cards = list.map(|(name, words)| (name.into(), words.into())).into();
    ctrl(h, 'd');
}

#[test]
fn the_default_card_stands_first_and_the_plumbing_last_under_a_line() {
    let folder = Folder::new("setup");
    let (mut h, _) = open(&folder);
    cards(&mut h);
    let rows = ["Default", "PipeWire Sound Server", "direct", "with conversions", "none", "── ", "Discard", "Rate Converter", "Front output"];
    let rows = rows.map(|words| row_of(&mut h, words));
    assert!(rows.windows(2).all(|two| two[1] == two[0] + 1), "{rows:?}\n{}", h.text());
    ctrl(&mut h, 'o');
    assert!(h.fake().called("open_output default"));
}

#[test]
fn the_keys_pass_over_the_line_and_a_click_on_it_opens_nothing() {
    let folder = Folder::new("setup");
    let (mut h, _) = open(&folder);
    cards(&mut h);
    for _ in 0..5 {
        h.press(Key::Down);
    }
    h.press(Key::Enter);
    assert_eq!(h.fake().output.device, "null", "the first one below it");
    h.press(Key::Up);
    h.press(Key::Enter);
    assert_eq!(h.fake().output.device, "", "and above it is none");
    let count = h.fake().calls.len();
    let (col, row) = h.draw().find("── ").unwrap();
    h.click(col, row);
    h.press(Key::Enter);
    h.press(Key::Space);
    assert!(!h.fake().calls[count..].iter().any(|call| call.starts_with("open_output")));
}

#[test]
fn a_program_started_without_audio_says_so_and_opens_a_card_only_when_one_is_chosen() {
    let folder = Folder::new("setup");
    let (mut h, _) = open(&folder);
    h.view.set_without_audio(true);
    cards(&mut h);
    assert!(h.shows("Started with --no-audio: no sound card") && h.shows("closed") && h.shows("■ none"), "{}", h.text());
    h.press(Key::Tab);
    h.press(Key::Left);
    h.press(Key::Down);
    h.press(Key::Right);
    h.with(|view, ctx| view.enter(ctx));
    assert!(!h.fake().calls.iter().any(|call| call.starts_with("open_output")), "{:?}", h.fake().calls);
    ctrl(&mut h, 'o');
    assert!(h.shows("Default output is open") && !h.shows("no sound card was opened"), "{}", h.text());
}

#[test]
fn a_rate_that_the_card_cannot_do_leaves_it_playing_at_the_one_before() {
    let folder = Folder::new("setup");
    let (mut h, file) = open(&folder);
    cards(&mut h);
    h.press(Key::Enter);
    h.fake().refused_rates.push(96_000);
    h.press(Key::Tab);
    h.press(Key::Right);
    h.press(Key::Right);
    let open = h.fake().output.clone();
    assert_eq!((open.device.as_str(), open.sample_rate), ("default", 88_200));
    assert!(h.shows("does not open") && h.shows("goes on at 88200 Hz"), "{}", h.text());
    assert_eq!(Settings::load(&file).sample_rate, 88_200);
}

#[test]
fn the_screen_says_which_card_is_open_and_how() {
    let folder = Folder::new("setup");
    let (mut h, _) = open(&folder);
    cards(&mut h);
    h.press(Key::Down);
    h.press(Key::Down);
    h.press(Key::Enter);
    assert!(h.fake().called("open_output hw:CARD=Box,DEV=0"), "{:?}", h.fake().calls);
    assert!(h.shows("Box, Analog (direct) is open") && h.shows("48000 Hz   blocks of 256   load 0%   no gaps so far"), "{}", h.text());
    assert!(h.shows("■ Box, Analog") && h.shows("hw:CARD=Box,DEV=0"));
}

#[test]
fn a_card_that_does_not_open_leaves_its_reason_and_the_one_before_goes_on() {
    let folder = Folder::new("setup");
    let (mut h, file) = open(&folder);
    cards(&mut h);
    h.press(Key::Enter);
    h.fake().refused.insert("hw:CARD=Box,DEV=0".into(), "cannot open the device: Device or resource busy (16)".into());
    h.press(Key::Down);
    h.press(Key::Down);
    h.press(Key::Enter);
    h.take_actions();
    assert_eq!(h.fake().output.device, "default");
    assert_eq!(Settings::load(&file).output, "default");
    let text = h.text();
    assert!(h.shows("Box, Analog (direct) does not open") && h.shows("resource busy") && h.shows("goes on"), "{text}");
    assert!(h.shows("Default output is open"), "{text}");
    h.press(Key::Up);
    h.press(Key::Enter);
    assert!(!h.shows("does not open"), "until another is chosen");
}

#[test]
fn why_there_was_no_sound_at_the_start_is_still_on_the_screen() {
    let folder = Folder::new("setup");
    let (mut h, _) = open(&folder);
    h.fake().output.trouble = Some("cannot open the device: No such file or directory (2)".into());
    assert!(h.shows("does not play: cannot open the device: No such file"), "{}", h.text());
}

#[test]
fn a_key_of_the_program_closes_the_menu_but_not_the_name_of_a_folder() {
    let folder = Folder::new("setup");
    let (mut h, _) = open(&folder);
    h.press(Key::Esc);
    assert!(h.view.captures_keys() && h.view.close_menu());
    assert!(!h.view.captures_keys() && !h.view.close_menu());
    // The same where a folder is looked for: its menu closes, a name that is being typed stays.
    h.press(Key::Insert);
    h.draw();
    h.press(Key::Esc);
    assert!(h.view.captures_keys() && h.view.close_menu() && !h.view.captures_keys());
    ctrl(&mut h, 'n');
    h.type_text("mine");
    assert!(h.view.captures_keys() && !h.view.close_menu() && h.view.captures_keys());
}
