//! `hum plugins`: what scanning finds.

use crate::command::{say, Args, Command, Stop};
use crate::pieces::{self, PLUGINS, RATE};
use hum_link::{Happened, Link, PluginChoice};
use hum_song::Ports;
use plugin_host::Kind;

pub const COMMAND: Command = Command {
    name: "plugins",
    about: "lists the plugins that Hum finds, with their ids and ports, and the files that hold none",
    more: "\
Each file is looked into by a process of its own, so one that crashes or hangs is told here and does no harm. To list
its ports a plugin has to be loaded, which can take a moment.",
    words: &[],
    options: &[PLUGINS],
    examples: &["hum plugins", "hum plugins --plugins target/plugins"],
    run,
};

fn run(args: &Args) -> Result<(), Stop> {
    let mut engine = pieces::engine(args, RATE)?;
    let mut news = Vec::new();
    engine.happened(&mut news);
    let found = engine.plugins();
    for choice in &found {
        // One by one, so that the last line names the culprit should one of them take the program down.
        say(&title(choice));
        say(&match engine.template(&choice.format, &choice.id) {
            Ok(template) => ports(&template.ports),
            Err(why) => format!("    cannot be loaded: {why}"),
        });
    }
    let failed: Vec<String> = news.into_iter().filter_map(|one| if let Happened::Message(why) = one { Some(why) } else { None }).collect();
    let folders = pieces::plugins(args).folders;
    let folders = folders.iter().map(|folder| folder.display().to_string()).collect::<Vec<_>>().join(", ");
    let count = match found.len() {
        0 => "No plugins".to_owned(),
        1 => "1 plugin".to_owned(),
        count => format!("{count} plugins"),
    };
    say(&format!("{}{count} in {folders}", if found.is_empty() { "" } else { "\n" }));
    if !failed.is_empty() {
        say("\nFiles that could not be used:");
        failed.iter().for_each(|why| say(&format!("  {why}")));
    }
    Ok(())
}

fn title(choice: &PluginChoice) -> String {
    let kind = match Kind::from_features(&choice.features) {
        Kind::Instrument => "instrument",
        Kind::Effect => "effect",
        Kind::NoteEffect => "note effect",
        Kind::Other => "of no kind it tells",
    };
    format!("{} ({kind})\n    {} {}  {}", choice.name, choice.format, choice.id, choice.path)
}

fn ports(ports: &Ports) -> String {
    let sides = [
        ("sound in", &ports.audio_in),
        ("sound out", &ports.audio_out),
        ("notes in", &ports.note_in),
        ("notes out", &ports.note_out),
    ];
    let sides = sides.iter().filter(|(_, names)| !names.is_empty()).map(|(side, names)| format!("{side}: {}", names.join(", ")));
    let sides: Vec<String> = sides.collect();
    format!("    {}", if sides.is_empty() { "no ports".to_owned() } else { sides.join("; ") })
}
