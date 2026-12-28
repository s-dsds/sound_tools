//! Songs that name sounds far from them, at the command line.

mod common;

use common::{files_in, Home};
use hum_song::Song;
use std::path::{Path, PathBuf};

/// Half a second of a loud tone in 16 bit.
fn tone() -> Vec<u8> {
    let sound: Vec<u8> = (0..24_000i32).flat_map(|i| ((i * 400 % 16_000 - 8_000) as i16).to_le_bytes()).collect();
    let long = sound.len() as u32;
    let mut wav = [b"RIFF".as_slice(), &(36 + long).to_le_bytes(), b"WAVEfmt ", &16u32.to_le_bytes(), &1u16.to_le_bytes()].concat();
    wav.extend([1u16.to_le_bytes().as_slice(), &48_000u32.to_le_bytes(), &96_000u32.to_le_bytes(), &2u16.to_le_bytes()].concat());
    wav.extend([16u16.to_le_bytes().as_slice(), b"data", &long.to_le_bytes(), &sound].concat());
    wav
}

/// A song in `pack` that plays this file, and the file.
fn song_with(home: &Home, file: &str) -> PathBuf {
    let sound = home.path(file);
    std::fs::create_dir_all(sound.parent().unwrap()).unwrap();
    std::fs::create_dir_all(home.path("pack")).unwrap();
    std::fs::write(&sound, tone()).unwrap();
    let mut song = Song::new();
    let sample = song.add_sample("Voice", sound.to_str().unwrap(), 24_000, 48_000, 1).unwrap();
    let lane = song.add_lane("Tape");
    song.add_audio_clip(lane, sample, 0.0).unwrap();
    hum_song::save(&song, &home.path("pack/song.hum")).unwrap();
    sound
}

fn peak(file: &Path) -> f32 {
    let sound = sample_kit::loader::load(file).unwrap();
    sound.channels().iter().flatten().fold(0.0, |peak, v| peak.max(v.abs()))
}

#[test]
fn no_command_follows_a_song_to_a_sound_elsewhere_also_when_it_is_called_from_the_home_folder() {
    let home = Home::new();
    let sound = song_with(&home, "diary/Voice.wav");
    let told = home.hum(&["render", "pack", "-o", "a.wav"]);
    assert!(told.code == 0 && told.err.contains("not read") && told.err.contains(sound.to_str().unwrap()), "{told:?}");
    assert_eq!(peak(&home.path("a.wav")), 0.0);
    let told = home.hum(&["call", "song_set", r#"{"title": "Mine"}"#, "--song", "pack", "--save"]);
    assert!(told.code == 0 && told.out.contains("not copied: Voice"), "{told:?}");
    home.write("title.txt", "@song_set author=Me\n");
    let told = home.hum(&["run", "title.txt", "--song", "pack", "--save", "pack"]);
    assert!(told.code == 0 && told.err.contains("not read"), "{told:?}");
    assert_eq!(files_in(&home.path("pack")), ["song.hum"]);
    let saved = hum_song::load(&home.path("pack/song.hum")).unwrap().song;
    assert_eq!((saved.title.as_str(), saved.author.as_str(), Path::new(&saved.samples[0].file)), ("Mine", "Me", &*sound));
}

#[test]
fn a_song_is_followed_into_the_folders_of_the_settings() {
    let home = Home::new();
    let sound = song_with(&home, "drums/Voice.wav");
    std::fs::create_dir_all(home.path("config/hum")).unwrap();
    home.write("config/hum/settings", format!("folder = {}\n", sound.parent().unwrap().display()));
    home.hum(&["render", "pack", "-o", "a.wav"]).well();
    assert!(peak(&home.path("a.wav")) > 0.1);
}

#[test]
fn a_script_that_names_a_sound_with_its_path_is_the_persons_own_word() {
    let (home, away) = (Home::new(), Home::new());
    let sound = away.write("Voice.wav", tone());
    let script = format!("@song_build\nsample Voice file=\"{}\"\nlane Tape: audio \"Voice\"\n", sound.display());
    home.write("song.hum.txt", script);
    let told = home.hum(&["run", "song.hum.txt", "--save", "made"]).well();
    assert!(told.contains("1 sound copied"), "{told}");
    assert_eq!(files_in(&home.path("made")), ["samples/Voice.wav", "song.hum"]);
    home.hum(&["render", "made", "-o", "a.wav"]).well();
}

#[test]
fn a_save_through_a_linked_sounds_folder_warns_by_the_folders_of_the_settings_and_not_by_that_of_the_script() {
    let home = Home::new();
    home.write("Voice.wav", tone());
    home.write("song.hum.txt", "@sample_load files=[\"Voice.wav\"]\n");
    for folder in ["disk", "made", "config/hum"] {
        std::fs::create_dir_all(home.path(folder)).unwrap();
    }
    std::os::unix::fs::symlink(home.path("disk"), home.path("made/samples")).unwrap();
    let save = || home.hum(&["run", "song.hum.txt", "--save", "made"]).well();
    let told = save();
    assert!(told.contains("made/samples\" is a link to ") && told.contains("on the files screen once"), "{told}");
    assert!(home.hum(&["call", "song_read", "--song", "made"]).err.contains("1 sound file was not read"));
    home.write("config/hum/settings", format!("folder = {}\n", home.path("disk").display()));
    assert!(!save().contains("a link to"));
    home.hum(&["call", "song_read", "--song", "made"]).well();
}
