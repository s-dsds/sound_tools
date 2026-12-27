//! `hum render`: a song as a sound file.

mod common;

use common::{files_in, song, Home};
use sample_kit::loader::load;
use std::path::Path;

fn peak(file: &Path) -> f32 {
    load(file).unwrap().channels().iter().flatten().fold(0.0, |peak, v| peak.max(v.abs()))
}

#[test]
fn a_song_becomes_a_file_with_sound_in_it_and_is_not_changed() {
    let home = Home::new();
    let folder = song::small(&home);
    let before = std::fs::read(folder.join("song.hum")).unwrap();
    let told = home.play(&["render", "small", "-o", "out/small.wav", "--tail", "1"]).well();
    let file = home.path("out/small.wav");
    let sound = load(&file).unwrap();
    assert_eq!((sound.frames(), sound.sample_rate(), sound.channels().len()), (5 * 48_000, 48_000.0, 2));
    let peak = peak(&file);
    assert!((0.02..0.99).contains(&peak), "peak {peak}");
    assert!(told.starts_with("Wrote ") && told.contains("out/small.wav (5.0"), "{told}");
    assert!(told.contains("LUFS") && !told.contains("warning"), "{told}");
    assert_eq!(std::fs::read(folder.join("song.hum")).unwrap(), before);
    assert_eq!(files_in(&folder), ["song.hum"]);
}

#[test]
fn the_same_song_gives_the_same_file_and_writes_over_the_old_one() {
    let home = Home::new();
    song::small(&home);
    let render = || {
        home.play(&["render", "small/song.hum", "-o", "same.wav"]).well();
        std::fs::read(home.path("same.wav")).unwrap()
    };
    assert!(render() == render());
}

#[test]
fn a_part_a_pattern_a_rate_and_a_depth_can_be_asked_for() {
    let home = Home::new();
    song::small(&home);
    let frames = |words: &[&str]| {
        let command: Vec<&str> = ["render", "small", "-o", "part.wav"].iter().chain(words).copied().collect();
        home.play(&command).well();
        let sound = load(&home.path("part.wav")).unwrap();
        let bytes = std::fs::metadata(home.path("part.wav")).unwrap().len() as usize / sound.frames() / 2;
        (sound.frames(), sound.sample_rate(), bytes)
    };
    assert_eq!(frames(&["--from", "2", "--to", "4", "--bits", "16"]), (48_000, 48_000.0, 2));
    assert_eq!(frames(&["--from", "bar 2", "--tail", "0", "--bits", "32"]), (96_000, 48_000.0, 4));
    assert_eq!(frames(&["--pattern", "B", "--rate", "44100"]), (88_200, 44_100.0, 3));
}

#[test]
fn what_cannot_be_rendered_is_told_and_leaves_no_file() {
    let home = Home::new();
    song::small(&home);
    for (words, code, why) in [
        (["render", "none", "-o", "a.wav", "--tail", "0"], 1, "none"),
        (["render", "small", "-o", "a.wav", "--pattern", "C"], 1, "no pattern \"C\". Its patterns are: A, B."),
        (["render", "small", "-o", "a.wav", "--pattern", "Bass"], 1, "no pattern \"Bass\""),
        (["render", "small", "-o", "a.wav", "--from", "9"], 1, "nothing from"),
        (["render", "small", "-o", "a.wav", "--bits", "12"], 2, "--bits must be 16, 24 or 32, not \"12\"."),
        (["render", "small", "-o", "a.wav", "--rate", "50"], 2, "--rate must be from 8000 to 384000"),
        (["render", "small", "-o", "small", "--tail", "0"], 2, "\"small\" is a folder"),
    ] {
        let told = home.play(&words);
        assert_eq!(told.code, code, "{told:?}");
        assert!(told.err.starts_with("hum render: ") && told.err.contains(why), "{told:?}");
    }
    let told = home.play(&["render", "small", "-o", "a.wav", "--pattern", "A", "--from", "1"]);
    assert!(told.code == 2 && told.err.contains("--from has no place beside it"), "{told:?}");
    assert!(!home.path("a.wav").exists());
}

#[test]
fn a_song_whose_plugins_are_missing_says_so() {
    let home = Home::new();
    song::small(&home);
    let told = home.hum(&["render", "small", "-o", "a.wav"]);
    assert!(told.err.contains("2 plugins missing"), "{told:?}");
}

#[test]
fn a_pattern_called_song_does_not_take_the_place_of_the_song() {
    let home = Home::new();
    let script = "@machine_add\nBass type=Upright\n@pattern_write pattern=Song rows=8\nline Bass once D-3\n\
                  @sequence_write mode=all\nlane Bass: Song x3\n@song_set bpm=120\n";
    home.write("song.hum.txt", script);
    home.play(&["run", "song.hum.txt", "--save", "one"]).well();
    let frames = |more: &[&str]| {
        home.play(&["render", "one", "-o", "a.wav", "--tail", "0"].iter().chain(more).copied().collect::<Vec<_>>()).well();
        load(&home.path("a.wav")).unwrap().frames()
    };
    assert_eq!((frames(&[]), frames(&["--pattern", "song"])), (3 * 48_000, 48_000));
}
