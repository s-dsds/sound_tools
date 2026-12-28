//! `hum run`: songs made by scripts, with real plugins.

mod common;

use common::{files_in, finish, Ended, Home};
use sample_kit::loader::load;

const FIRST: &str = include_str!("../examples/first.hum.txt");
/// A bass that plays one note, for scripts about something else.
const SMALL: &str = "@machine_add\nBass type=Upright\n@pattern_write pattern=A rows=8\nline Bass once D-3\n@sequence_write mode=all\nlane Bass: A\n";

fn run(home: &Home, words: &[&str], script: &str) -> Ended {
    home.write("song.hum.txt", script);
    finish(home.with_plugins().args(["run", "song.hum.txt"]).args(words), "")
}

#[test]
fn the_example_makes_a_song_that_is_heard_and_the_same_file_every_time() {
    let home = Home::new();
    let render = || {
        let told = run(&home, &["--save", "first"], FIRST).well();
        assert!(told.ends_with("7 calls, all went well.\n"), "{told}");
        std::fs::read(home.path("first/renders/first.wav")).unwrap()
    };
    let once = render();
    let sound = load(&home.path("first/renders/first.wav")).unwrap();
    let peak = sound.channels().iter().flatten().fold(0.0f32, |peak, v| peak.max(v.abs()));
    assert!((0.05..0.99).contains(&peak), "peak {peak}");
    // Four bars and the ring of the room, and something in every beat of them.
    assert!((11.0..12.0).contains(&sound.duration()), "{} s", sound.duration());
    let beat = 48_000 * 60 / 126;
    for (at, beat) in sound.channels()[0].chunks(beat).take(16).enumerate() {
        assert!(beat.iter().any(|v| v.abs() > 0.01), "beat {at} is silent");
    }
    assert_eq!(files_in(&home.path("first")), ["renders/first.wav", "song.hum"]);
    assert!(!home.path("renders").exists(), "nothing is left beside the script");
    assert!(once == render());
    // The song that was saved is the song that was heard.
    home.play(&["render", "first", "-o", "again.wav"]).well();
    assert!(once == std::fs::read(home.path("again.wav")).unwrap());
}

#[test]
fn a_render_with_stems_goes_on_to_its_end_where_there_is_no_window() {
    let home = Home::new();
    let told = run(&home, &["--save", "made"], &format!("{SMALL}@render file=all stems=machines\n@expect all - Bass.wav\n"));
    assert_eq!(told.code, 0, "{told:?}");
    home.play(&["call", "render", r#"{"file": "again", "stems": "machines"}"#, "--song", "made"]).well();
    let files = ["renders/again - Bass.wav", "renders/again.wav", "renders/all - Bass.wav", "renders/all.wav", "song.hum"];
    assert_eq!(files_in(&home.path("made")), files);
}

#[test]
fn a_script_throws_its_own_changes_away_with_discard_and_no_copy_is_made() {
    let home = Home::new();
    let told = run(&home, &["--save", "made"], "@song_set title=One\n@song_open discard=true\n@song_set title=Two\n").well();
    assert!(told.contains("An empty song is open") && !told.contains("kept"), "{told}");
    assert!(files_in(&home.path("data")).is_empty());
}

#[test]
fn each_call_is_printed_with_the_answer_that_an_assistant_gets() {
    let home = Home::new();
    let told = run(&home, &[], "@song_set title=One\n@history\n");
    assert_eq!(told.err, "note: the song was not saved after its last change; --save DIR does it, or song_save at the end of the script.\n");
    let alone = home.hum(&["call", "song_set", r#"{"title": "One"}"#]).out;
    assert!(told.out.starts_with(&format!("@song_set\n{alone}\n@history\n")), "{}", told.out);
    assert!(told.out.ends_with("\n2 calls, all went well.\n"), "{}", told.out);
}

#[test]
fn a_refused_call_ends_the_script_with_1_its_line_and_the_reason() {
    let home = Home::new();
    let script = "@song_set title=One\n\n@pattern_write pattern=A rows=8\nline Bass D-3\n@song_set title=Two\n";
    let told = run(&home, &["--save", "kept"], script);
    assert_eq!(told.code, 1);
    assert!(told.err.starts_with("hum run: line 3: pattern_write: "), "{}", told.err);
    assert!(told.err.ends_with("The script was stopped there, at call 2. Nothing was saved by --save.\n"), "{}", told.err);
    assert!(!told.out.contains("Two") && !home.path("kept").exists(), "{}", told.out);
}

#[test]
fn keep_going_carries_out_the_rest_saves_and_still_ends_with_1() {
    let home = Home::new();
    let script = "@nothing\nof the kind\n@expect never asked\n@song_set title=One\n@expect Two\n@song_set author=Me\n";
    let told = run(&home, &["--save", "kept", "--keep-going", "--quiet"], script);
    assert_eq!((told.code, told.out.as_str()), (1, ""));
    for wanted in ["line 1: nothing: There is no tool", "line 5: The last answer does not have \"Two\"", "2 of the script's lines failed"] {
        assert!(told.err.contains(wanted), "{}", told.err);
    }
    let song = hum_song::load(&home.path("kept/song.hum")).unwrap().song;
    assert_eq!((song.title.as_str(), song.author.as_str()), ("One", "Me"));
}

#[test]
fn a_script_can_go_on_with_a_song_that_is_there_and_quiet_means_quiet() {
    let home = Home::new();
    assert_eq!(run(&home, &["--save", "small", "--quiet"], SMALL).well(), "");
    let told = run(&home, &["--song", "small"], "@render file=a.wav\n@song_set title=Changed\n@song_save\n").well();
    assert!(told.contains("small/renders/a.wav"), "paths count from the song's folder: {told}");
    let song = hum_song::load(&home.path("small/song.hum")).unwrap().song;
    assert_eq!((song.title.as_str(), song.patterns.len()), ("Changed", 1));
}

#[test]
fn the_folder_to_save_in_is_the_songs_from_the_first_call_on_and_renders_can_go_elsewhere() {
    let home = Home::new();
    let script = format!("{SMALL}@render file=a.wav\n@expect made/renders/a.wav\n@render what=Bass notes=[\"D-3\"] to_sample=Hit\n");
    let told = run(&home, &["--save", "made"], &script).well();
    assert!(told.contains("Saved as ") && !told.contains("copied"), "its sounds were with it all the time: {told}");
    assert_eq!(files_in(&home.path("made")), ["renders/a.wav", "samples/Hit.wav", "song.hum"]);
    // The person at the command line may name any place; the script still may not.
    let told = run(&home, &["--save", "made", "--renders", "out/here", "--quiet"], &script.replace("made/renders", "out/here"));
    assert_eq!((told.code, files_in(&home.path("out")).as_slice()), (0, ["here/a.wav".to_owned()].as_slice()), "{told:?}");
    let (elsewhere, none) = (Home::new(), Vec::<String>::new());
    let away = elsewhere.path("b.wav");
    let told = run(&home, &["--renders", "out"], &format!("{SMALL}@render file={}\n", away.display()));
    assert!(told.code == 1 && told.err.contains("Renders are written to ") && files_in(&elsewhere.path("")) == none, "{told:?}");
}

#[test]
fn a_song_that_is_opened_and_saved_elsewhere_writes_to_its_new_folder_and_leaves_the_old_one_alone() {
    let home = Home::new();
    run(&home, &["--save", "one"], &format!("{SMALL}@render what=Bass notes=[\"D-3\"] to_sample=Hit\n")).well();
    let before = files_in(&home.path("one"));
    run(&home, &["--song", "one", "--save", "one/two"], "@song_set title=Two\n@render file=b.wav\n@song_save\n").well();
    assert_eq!(files_in(&home.path("one/two")), ["renders/b.wav", "samples/Hit.wav", "song.hum"]);
    assert_eq!(files_in(&home.path("one")).len(), before.len() + 3);
    assert_ne!(hum_song::load(&home.path("one/song.hum")).unwrap().song.title, "Two");
}

#[test]
fn a_script_can_come_from_standard_input_and_make_samples_that_are_saved_with_the_song() {
    let home = Home::new();
    let script = format!("{SMALL}@render what=Bass notes=[\"D-3\"] to_sample=Hit sampler=true\n@song_save path=made/one\n");
    std::fs::create_dir_all(home.path("made")).unwrap();
    let told = finish(home.with_plugins().args(["run", "-"]), &script);
    assert_eq!(told.code, 1, "there is no sampler among the plugins: {told:?}");
    let told = finish(home.with_plugins().args(["run", "-"]), &script.replace(" sampler=true", ""));
    assert_eq!((told.code, told.err.as_str()), (0, ""), "{told:?}");
    assert_eq!(files_in(&home.path("made")), ["one-samples/Hit.wav", "one.hum"]);
    assert!(files_in(&home.path("cache")).iter().all(|file| !file.contains("Hit")));
}

#[test]
fn a_script_that_is_not_there_or_calls_nothing_is_a_failure() {
    let home = Home::new();
    let told = home.hum(&["run", "none.txt"]);
    assert!(told.code == 1 && told.err.starts_with("hum run: the script \"none.txt\" cannot be read: "), "{told:?}");
    let told = run(&home, &[], "# only a comment\n");
    assert!(told.code == 1 && told.err.contains("the script calls nothing"), "{told:?}");
}
