//! Hum, the program: its command line, and what joins the crates below it.
//!
//! One module per command. [`command`] knows how a command line is read and how help looks; [`remote`] is how
//! assistants reach the tools, here and in the window program.

mod call;
pub mod command;
mod mcp;
pub mod pieces;
mod plugins;
pub mod remote;
mod render;
mod run;
mod shot;
mod tools;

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
        // This program itself, started to look into one plugin file: see [`pieces::plugins`].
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
        None => window(&words),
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
            command::complain(&format!("hum {}: {why}", command.name));
            ExitCode::from(1)
        }
        Err(Stop::Usage(why)) => {
            let name = command.name;
            command::complain(&format!("hum {name}: {why}\n\n{}\n\"hum {name} --help\" says more.", command.usage()));
            ExitCode::from(2)
        }
    }
}

/// `hum` and `hum SONG`. The window program takes the place of this.
fn window(words: &[OsString]) -> ExitCode {
    let names = COMMANDS.iter().map(|command| command.name).collect::<Vec<_>>().join(", ");
    match words.first() {
        Some(word) if word.to_string_lossy().starts_with('-') => {
            command::complain(&format!("There is no option \"{}\". \"hum --help\" shows what there is.", word.to_string_lossy()));
        }
        Some(word) if !Path::new(word).exists() => {
            command::complain(&format!(
                "\"{}\" is neither a command of Hum nor a song on this computer. The commands are: {names}. \
                 \"hum --help\" says what they do.",
                word.to_string_lossy()
            ));
        }
        _ => command::complain(&format!(
            "The window of Hum is not built yet. What works without it: {names}. \"hum --help\" says what they do."
        )),
    }
    ExitCode::from(2)
}

fn help() -> String {
    let widest = COMMANDS.iter().map(|command| command.name.len()).max().unwrap_or(0);
    let mut text = format!("{ABOUT}\n\nusage:\n");
    for command in COMMANDS {
        text += &format!("  {}\n", command.line());
    }
    text += "  hum COMMAND --help\n  hum --version\n\ncommands:\n";
    for command in COMMANDS {
        text += &format!("  {:widest$}  {}\n", command.name, command.about);
    }
    text + "\n" + MORE
}
