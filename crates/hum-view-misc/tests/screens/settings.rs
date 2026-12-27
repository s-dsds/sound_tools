use crate::common::Folder;
use hum_view_misc::Settings;
use std::path::PathBuf;

fn full() -> Settings {
    Settings {
        theme: "slate".into(),
        scale: 2,
        tall_font: false,
        output: "hw:1,0".into(),
        sample_rate: 44_100,
        period_frames: 128,
        midi_off: vec!["Keys = 25 ".into(), "Pads".into()],
        plugin_folders: vec![PathBuf::from("/opt/my plugins"), PathBuf::from("/srv/clap")],
        recent: vec![PathBuf::from("/songs/b.hum"), PathBuf::from("/songs/a.hum")],
        folders: vec![PathBuf::from("/sounds")],
        assistants: true,
        other: vec!["# mine".into(), "colour = blue".into()],
    }
}

#[test]
fn what_is_written_is_read_again() {
    let folder = Folder::new("settings");
    let file = folder.path().join("deep/hum/settings");
    full().save(&file).unwrap();
    assert_eq!(Settings::load(&file), full());
}

#[test]
fn a_missing_file_gives_the_defaults() {
    let folder = Folder::new("settings");
    assert_eq!(Settings::load(&folder.path().join("none")), Settings::default());
}

/// They named the device that was switched on last, and all others were left out.
#[test]
fn midi_devices_that_an_older_version_wrote_down_do_not_silence_the_others() {
    let folder = Folder::new("settings");
    let settings = Settings::load(&folder.file("settings", b"midi = Pads\nmidi_off = Keys\n"));
    assert_eq!((settings.midi_off, settings.other), (vec!["Keys".to_owned()], Vec::new()));
}

#[test]
fn unknown_lines_are_kept_and_written_again() {
    let folder = Folder::new("settings");
    let file = folder.file("settings", b"# a remark\ntheme = slate\nfuture = 1\nnot a pair\n");
    let mut settings = Settings::load(&file);
    assert_eq!(settings.theme, "slate");
    assert_eq!(settings.other, ["# a remark", "future = 1", "not a pair"]);
    settings.scale = 3;
    settings.save(&file).unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    for line in ["# a remark", "future = 1", "not a pair", "scale = 3", "theme = slate"] {
        assert!(text.lines().any(|l| l == line), "{line} is missing in\n{text}");
    }
    assert_eq!(Settings::load(&file), settings, "and nothing doubles");
}

#[test]
fn values_that_make_no_sense_leave_the_default() {
    let folder = Folder::new("settings");
    let file = folder.file("settings", b"theme = pink\nscale = 9\nfont = round\nsample_rate = fast\nperiod_frames = 0\nassistants = maybe\n");
    let settings = Settings::load(&file);
    assert_eq!(Settings { other: Vec::new(), ..settings }, Settings::default());
}

#[test]
fn an_empty_output_is_none_and_stays_none() {
    let folder = Folder::new("settings");
    let file = folder.path().join("settings");
    Settings { output: String::new(), ..Settings::default() }.save(&file).unwrap();
    assert_eq!(Settings::load(&file).output, "");
}

#[test]
fn a_file_that_cannot_be_written_says_so_and_leaves_no_rest() {
    let folder = Folder::new("settings");
    folder.file("in the way", b"");
    assert!(Settings::default().save(&folder.path().join("in the way/settings")).is_err());
    assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 1);
}
