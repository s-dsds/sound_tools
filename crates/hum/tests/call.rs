//! `hum call`: one call of a tool from the shell.

mod common;

use common::{files_in, song, Home};

#[test]
fn the_answer_is_that_of_the_tool_and_the_song_on_disk_stays_as_it_is() {
    let home = Home::new();
    let folder = song::small(&home);
    let before = std::fs::read(folder.join("song.hum")).unwrap();
    let told = home.play(&["call", "render", r#"{"what": "B", "to_sample": "Low"}"#, "--song", "small"]);
    assert_eq!((told.code, told.err.as_str()), (0, "note: the song was changed but not saved; --save writes it back.\n"), "{told:?}");
    assert!(told.out.starts_with("New sample \"Low\""), "{}", told.out);
    assert_eq!(std::fs::read(folder.join("song.hum")).unwrap(), before);
}

#[test]
fn save_writes_the_song_back_with_its_sounds() {
    let home = Home::new();
    let folder = song::small(&home);
    let told = home.play(&["call", "render", r#"{"what": "B", "to_sample": "Low"}"#, "--song", "small", "--save"]).well();
    assert!(told.contains("Saved as "), "{told}");
    assert_eq!(files_in(&folder), ["samples/Low.wav", "song.hum"]);
    let read = home.play(&["call", "sample_read", r#"{"sample": "Low"}"#, "--song", "small"]).well();
    assert!(read.contains("Low"), "{read}");
}

#[test]
fn without_a_song_nothing_is_left_behind() {
    let home = Home::new();
    song::small(&home);
    home.play(&["call", "song_open", r#"{"path": "small"}"#]).well();
    home.write("noise.raw", vec![90u8; 9000]);
    let told = home.play(&["call", "sample_load", r#"{"files": ["noise.raw"], "raw": {}}"#]);
    assert_eq!(told.code, 0, "{told:?}");
    let left = files_in(&home.path("cache"));
    assert!(left.iter().all(|file| file.starts_with("hum/plugins-")), "{left:?}");
}

#[test]
fn a_refusal_ends_with_1_and_a_wrong_command_line_with_2() {
    let home = Home::new();
    for (words, code, why) in [
        (vec!["call", "no_such_tool"], 1, "There is no tool \"no_such_tool\"."),
        (vec!["call", "song_open", r#"{"path": "nowhere"}"#], 1, "nowhere"),
        (vec!["call", "song_open", "path=x"], 2, "the arguments are no JSON"),
        (vec!["call", "song_open", "[]"], 2, "must be a JSON object"),
        (vec!["call", "song_open", "{}", "--save"], 2, "it needs --song DIR"),
        (vec!["call", "song_open", "{}", "--song", "nowhere"], 1, "nowhere"),
    ] {
        let told = home.hum(&words);
        assert_eq!((told.code, told.out.as_str()), (code, ""), "{told:?}");
        assert!(told.err.starts_with("hum call: ") && told.err.contains(why), "{told:?}");
    }
}

#[test]
fn a_picture_in_the_answer_is_written_where_png_says() {
    let home = Home::new();
    song::small(&home);
    home.play(&["call", "render", r#"{"what": "B", "to_sample": "Low"}"#, "--song", "small", "--save"]).well();
    let read = |more: &[&str]| {
        let words = ["call", "sample_read", r#"{"sample": "Low", "picture": true}"#, "--song", "small"];
        home.play(&words.iter().chain(more).copied().collect::<Vec<_>>())
    };
    read(&["--png", "low.png"]).well();
    assert!(std::fs::read(home.path("low.png")).unwrap().starts_with(b"\x89PNG"));
    assert_eq!(read(&[]).err, "note: the answer has a picture; --png FILE keeps it.\n");
    let none = home.play(&["call", "song_read", "--song", "small", "--png", "none.png"]);
    assert_eq!((none.code, none.err.as_str()), (0, "note: the answer has no picture, so --png wrote nothing.\n"));
    assert!(!home.path("none.png").exists());
}

#[test]
fn a_sound_outside_the_folders_is_refused_in_words_for_the_person_and_names_each_folder_once() {
    let (home, away) = (Home::new(), Home::new());
    let sound = away.write("noise.raw", vec![90u8; 900]);
    std::fs::create_dir_all(home.path("dub")).unwrap();
    hum_song::save(&hum_song::Song::new(), &home.path("dub/song.hum")).unwrap();
    let words = serde_json::json!({"files": [sound], "raw": {}}).to_string();
    for (song, folders) in [(vec![], vec![""]), (vec!["--song", "dub"], vec!["", "dub"])] {
        let told = home.hum(&[vec!["call", "sample_load", &words], song].concat());
        let folders: Vec<String> = folders.iter().map(|folder| home.path(folder).display().to_string().trim_end_matches('/').to_owned()).collect();
        assert!(told.code == 1 && told.err.contains(&format!("may come from ({}).", folders.join(", "))), "{told:?}");
        assert!(told.err.contains("Copy the file into one of them, or load it in Hum's window.") && !told.err.contains("Ask the user"), "{told:?}");
    }
}

#[test]
fn a_call_and_a_script_write_renders_to_the_same_places_and_the_person_names_another_with_an_option() {
    let home = Home::new();
    song::small(&home);
    let elsewhere = home.path("mixes/a.wav");
    let words = serde_json::json!({"what": "B", "file": elsewhere}).to_string();
    let script = home.write("one.txt", format!("@render what=B file={}\n", elsewhere.display()));
    let script = script.to_str().unwrap();
    // The folder that the command was called in, and that of the script, are not the song's.
    for command in [["call", "render", words.as_str()].to_vec(), ["run", script].to_vec()] {
        let with = |more: &[&str]| home.play(&[&command[..], &["--song", "small"], more].concat());
        let told = with(&[]);
        assert!(told.code == 1 && told.err.contains("Renders are written to ") && told.err.contains("--renders FOLDER"), "{told:?}");
        assert!(!elsewhere.exists());
        with(&["--renders", "mixes"]).well();
        std::fs::remove_file(&elsewhere).unwrap();
    }
    // A plain name goes where it always went.
    home.play(&["call", "render", r#"{"what": "B", "file": "b.wav"}"#, "--song", "small"]).well();
    assert!(home.path("small/renders/b.wav").is_file());
}
