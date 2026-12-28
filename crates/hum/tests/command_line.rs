//! What the program says when it is asked for help, and when the command line is wrong.

mod common;

use common::{finish, Home};

#[test]
fn help_lists_every_command_with_its_usage_and_ends_well() {
    let home = Home::new();
    let help = home.hum(&["--help"]);
    assert_eq!((help.code, help.err.as_str()), (0, ""));
    for command in hum::COMMANDS {
        assert!(help.out.contains(&format!("\n  hum {}", command.name)), "{} is not in {}", command.name, help.out);
        assert!(help.out.contains(command.about), "{}", command.name);
    }
    assert!(help.out.contains("\n  hum [SONG] [--no-audio] [--plugins DIR]... [--socket PATH]\n"), "{}", help.out);
    assert_eq!(home.hum(&["help"]).out, help.out);
}

#[test]
fn every_command_explains_itself_even_if_the_rest_of_the_line_is_wrong() {
    let home = Home::new();
    for command in hum::COMMANDS {
        let help = home.hum(&[command.name, "--nonsense", "--help"]);
        assert_eq!((help.code, help.err.as_str()), (0, ""), "{}", command.name);
        assert!(help.out.contains(&format!("usage: hum {}", command.name)), "{}", help.out);
        for option in command.options {
            assert!(help.out.contains(option.name), "{} is not in {}", option.name, help.out);
        }
        assert!(!command.examples.is_empty() && help.out.contains(command.examples[0]), "{}", help.out);
    }
}

#[test]
fn the_examples_of_call_are_taken_by_the_program() {
    let home = Home::new();
    std::fs::create_dir_all(home.path("songs/dub")).unwrap();
    hum_song::save(&hum_song::Song::new(), &home.path("songs/dub/song.hum")).unwrap();
    for example in hum::COMMANDS.iter().find(|command| command.name == "call").unwrap().examples {
        // What stands in single quotes is one word, as in a shell.
        let parts = example.split('\'').enumerate();
        let words = parts.flat_map(|(at, part)| if at % 2 == 1 { vec![part] } else { part.split_whitespace().collect() });
        home.hum(&words.skip(1).collect::<Vec<_>>()).well();
    }
}

#[test]
fn the_first_script_that_the_help_of_run_shows_is_in_the_repository() {
    let example = hum::COMMANDS.iter().find(|command| command.name == "run").unwrap().examples[0];
    let script = example.split(' ').nth(2).unwrap();
    assert!(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")).join(script).is_file(), "{script}");
}

#[test]
fn the_version_is_that_of_the_build() {
    let version = Home::new().hum(&["--version"]);
    assert_eq!((version.code, version.out.as_str()), (0, concat!("hum ", env!("CARGO_PKG_VERSION"), "\n")));
}

#[test]
fn a_wrong_command_line_ends_with_2_and_shows_the_usage_of_that_command() {
    let home = Home::new();
    let wrong = home.hum(&["mcp", "--sockets", "x"]);
    assert_eq!((wrong.code, wrong.out.as_str()), (2, ""));
    assert_eq!(
        wrong.err,
        "hum mcp: there is no option --sockets.\n\nusage: hum mcp [--socket PATH]\n\"hum mcp --help\" says more.\n"
    );
}

#[test]
fn an_unknown_command_is_answered_with_those_that_exist() {
    let home = Home::new();
    let wrong = home.hum(&["rnu"]);
    assert_eq!((wrong.code, wrong.out.as_str()), (2, ""));
    assert!(wrong.err.starts_with("\"rnu\" is neither a command of Hum nor a song on this computer."), "{}", wrong.err);
    for command in hum::COMMANDS {
        assert!(wrong.err.contains(command.name), "{} is not in {}", command.name, wrong.err);
    }
    let wrong = home.hum(&["--fast"]);
    assert_eq!(wrong.code, 2);
    assert!(wrong.err.starts_with("hum: there is no option --fast."), "{}", wrong.err);
}

#[test]
fn without_a_screen_the_window_program_says_so_and_ends() {
    let home = Home::new();
    let no_words: [&str; 0] = [];
    for words in [home.hum(&no_words), home.hum(&["--no-audio", "."])] {
        assert_eq!((words.code, words.out.as_str()), (1, ""));
        assert!(words.err.starts_with("hum: There is no X server to open a window on"), "{}", words.err);
    }
    let wrong = home.hum(&["--no-audio", "nowhere"]);
    assert!(wrong.code == 2 && wrong.err.starts_with("hum: there is no song \"nowhere\"."), "{}", wrong.err);
}

#[test]
fn a_reader_that_goes_away_is_no_failure() {
    let home = Home::new();
    let mut shell = std::process::Command::new("sh");
    shell.args(["-c", "\"$0\" --help | true; \"$0\" tools > /dev/full; echo $?", env!("CARGO_BIN_EXE_hum")]);
    let ended = finish(shell.current_dir(&home.0).env("HOME", &home.0), "");
    assert_eq!((ended.out.as_str(), ended.err.as_str()), ("0\n", ""));
}
