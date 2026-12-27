//! Hum, the program: its command line, and what joins the crates below it.
//!
//! One module per command. [`command`] knows how a command line is read and how help looks; [`remote`] is how
//! assistants reach the tools, here and in the window program.

mod call;
pub mod command;
pub mod look;
mod mcp;
pub mod pieces;
mod plugins;
pub mod remote;
mod render;
mod run;
mod shot;
mod tools;
mod window;

use command::{Args, Command, Stop};
use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

/// In the order in which `hum --help` lists them.
pub const COMMANDS: &[&Command] = &[
    &run::COMMAND,
    &call::COMMAND,
    &tools::COMMAND,
    &render::COMMAND,
    &plugins::COMMAND,
    &shot::COMMAND,
    &mcp::COMMAND,
];

const ABOUT: &str = "Hum, a modular tracker: machines wired with cables, patterns, a sequencer.";

const MORE: &str = "\
Plugins are looked for in the folders given with --plugins, and only there. Without it, in the folders that the
environment variable HUM_PLUGINS names (separated by colons), and only there. Without either, in the folders of Hum's
settings and in the usual ones for CLAP plugins.

Hum ends with 0 when all went well, 1 when the work failed, and 2 when the command line was wrong.";

/// The whole program: `words` is the command line without the program's own name.
pub fn main(words: Vec<OsString>) -> ExitCode {
    let first = words.first().and_then(|word| word.to_str()).unwrap_or("");
    match first {
        // This program itself, started to look into one plugin file: see [`pieces::SCAN`].
        pieces::SCAN => {
            if let Some(file) = words.get(1) {
                plugin_host::print_scan(Path::new(file));
            }
            return ExitCode::SUCCESS;
        }
        "--help" | "-h" | "help" => {
            command::say(&help());
            return ExitCode::SUCCESS;
        }
        "--version" | "-V" => {
            command::say(&format!("hum {}", env!("CARGO_PKG_VERSION")));
            return ExitCode::SUCCESS;
        }
        _ => {}
    }
    match COMMANDS.iter().find(|command| command.name == first) {
        Some(command) => carry_out(command, words[1..].to_vec()),
        None => window(words),
    }
}

fn carry_out(command: &Command, words: Vec<OsString>) -> ExitCode {
    let done = match Args::read(command, words) {
        Ok(args) if args.wants_help => {
            command::say(&command.help());
            Ok(())
        }
        Ok(args) => (command.run)(&args),
        Err(why) => Err(Stop::Usage(why)),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(Stop::Failed(why)) => {
            command::complain(&format!("{}: {why}", command.called()));
            ExitCode::from(1)
        }
        Err(Stop::Usage(why)) => {
            let called = command.called();
            command::complain(&format!("{called}: {why}\n\n{}\n\"{called} --help\" says more.", command.usage()));
            ExitCode::from(2)
        }
    }
}

/// `hum` and `hum SONG`: the window, unless the first word looks like a command that was mistyped.
fn window(words: Vec<OsString>) -> ExitCode {
    let first = words.first().filter(|word| !word.to_string_lossy().starts_with('-'));
    if let Some(word) = first.filter(|word| !Path::new(word).exists()) {
        let names = COMMANDS.iter().map(|command| command.name).collect::<Vec<_>>().join(", ");
        command::complain(&format!(
            "\"{}\" is neither a command of Hum nor a song on this computer. The commands are: {names}. \
             \"hum --help\" says what they do.",
            word.to_string_lossy()
        ));
        return ExitCode::from(2);
    }
    carry_out(&window::COMMAND, words)
}

fn help() -> String {
    let widest = COMMANDS.iter().map(|command| command.name.len()).max().unwrap_or(0);
    let window = &window::COMMAND;
    let mut text = format!("{ABOUT}\n\nusage:\n  {}\n", window.line());
    for command in COMMANDS {
        text += &format!("  {}\n", command.line());
    }
    text += "  hum COMMAND --help\n  hum --version\n\ncommands:\n";
    for command in COMMANDS {
        text += &format!("  {:widest$}  {}\n", command.name, command.about);
    }
    text + "\nWithout a command, Hum opens its window:\n" + &window.table() + "\n" + window.more + "\n\n" + MORE
}
