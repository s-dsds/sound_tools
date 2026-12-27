//! `hum shot`: a screen as a picture.

mod common;

use common::{files_in, song, Home};

/// Width and height, from the head of the file.
fn size(png: &[u8]) -> (u32, u32) {
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    let number = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
    (number(16), number(20))
}

fn shot(home: &Home, words: &[&str]) -> Vec<u8> {
    let command: Vec<&str> = ["shot", "small", "-o", "shot.png"].iter().chain(words).copied().collect();
    home.play(&command).well();
    std::fs::read(home.path("shot.png")).unwrap()
}

#[test]
fn views_themes_and_keys_give_different_pictures_and_the_same_words_the_same_one() {
    let home = Home::new();
    song::small(&home);
    let pattern = shot(&home, &[]);
    assert_eq!(size(&pattern), (1600, 1000));
    assert!(pattern == shot(&home, &["--view", "pattern", "--theme", "amber"]));
    let others = [
        shot(&home, &["--view", "machines"]),
        shot(&home, &["--theme", "slate"]),
        shot(&home, &["--keys", "Down Down"]),
        shot(&home, &["--keys", "F11"]),
    ];
    for (at, one) in others.iter().enumerate() {
        assert!(*one != pattern && others[..at].iter().all(|other| other != one), "picture {at}");
    }
    assert_eq!(size(&shot(&home, &["--size", "800x600"])), (800, 600));
}

#[test]
fn every_view_that_the_help_names_can_be_drawn() {
    let home = Home::new();
    song::small(&home);
    for view in ["machines", "instruments", "samples", "arrange", "song", "files", "setup", "help", "messages"] {
        shot(&home, &["--view", view, "--size", "900x600"]);
    }
}

#[test]
fn no_key_changes_the_song_on_disk() {
    let home = Home::new();
    let folder = song::small(&home);
    let before = std::fs::read(folder.join("song.hum")).unwrap();
    let edited = shot(&home, &["--keys", "Z F10 Return Ctrl+S"]);
    assert!(edited != shot(&home, &[]));
    assert_eq!(std::fs::read(folder.join("song.hum")).unwrap(), before);
    assert_eq!(files_in(&folder), ["song.hum"]);
    assert_eq!(files_in(&home.path("config")), [""; 0]);
}

#[test]
fn what_is_no_view_theme_size_or_key_is_answered_with_what_there_is() {
    let home = Home::new();
    for (words, why) in [
        (["--view", "mixer"], "there is no view \"mixer\". They are: pattern, machines,"),
        (["--theme", "pink"], "there is no theme \"pink\". They are: amber, slate."),
        (["--size", "10x10"], "--size must be like 1600x1000"),
        (["--keys", "Down Bogus"], "\"Bogus\" is no key."),
    ] {
        let told = home.hum(&["shot", "small", "-o", "a.png", words[0], words[1]]);
        assert!(told.code == 2 && told.err.contains(why), "{told:?}");
    }
}
