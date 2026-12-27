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
    assert!(wrong.err.starts_with("There is no option \"--fast\"."), "{}", wrong.err);
}

#[test]
fn the_window_program_says_that_it_is_not_there_yet() {
    let home = Home::new();
    let no_words: [&str; 0] = [];
    for words in [home.hum(&no_words), home.hum(&["."])] {
        assert_eq!((words.code, words.out.as_str()), (2, ""));
        assert!(words.err.starts_with("The window of Hum is not built yet."), "{}", words.err);
    }
}

#[test]
fn a_reader_that_goes_away_is_no_failure() {
    let home = Home::new();
    let mut shell = std::process::Command::new("sh");
    shell.args(["-c", "\"$0\" --help | true; \"$0\" tools > /dev/full; echo $?", env!("CARGO_BIN_EXE_hum")]);
    let ended = finish(shell.current_dir(&home.0).env("HOME", &home.0), "");
    assert_eq!((ended.out.as_str(), ended.err.as_str()), ("0\n", ""));
}
