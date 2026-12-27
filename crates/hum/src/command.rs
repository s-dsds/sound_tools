//! How a command line is read, how help looks, and how a command ends.
//!
//! A [`Command`] says which words and options it takes; reading, `--help` and the usage after a mistake all come
//! from that one description, so that they cannot disagree.

use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::path::PathBuf;

/// Why a command did not do its work. The text tells what went wrong and what to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Stop {
    /// The command line makes no sense: the usage follows, and Hum ends with 2.
    Usage(String),
    /// The work failed: Hum ends with 1.
    Failed(String),
}

impl From<String> for Stop {
    fn from(why: String) -> Self {
        Stop::Failed(why)
    }
}

pub struct Command {
    /// Empty for the program without a command, which is its window.
    pub name: &'static str,
    /// One line for the list of commands.
    pub about: &'static str,
    /// What `--help` says beyond that.
    pub more: &'static str,
    pub words: &'static [Word],
    pub options: &'static [Opt],
    /// One or more command lines that work.
    pub examples: &'static [&'static str],
    pub run: fn(&Args) -> Result<(), Stop>,
}

/// A word that has its place: `SCRIPT`.
pub struct Word {
    pub name: &'static str,
    pub needed: bool,
    pub about: &'static str,
}

pub struct Opt {
    /// With its dashes.
    pub name: &'static str,
    /// What follows it: `DIR`. Empty for a switch.
    pub value: &'static str,
    /// Must be there.
    pub needed: bool,
    /// May be given several times.
    pub many: bool,
    pub about: &'static str,
}

impl Opt {
    pub const fn switch(name: &'static str, about: &'static str) -> Self {
        Self { name, value: "", needed: false, many: false, about }
    }

    pub const fn value(name: &'static str, value: &'static str, about: &'static str) -> Self {
        Self { name, value, needed: false, many: false, about }
    }

    pub const fn needed(self) -> Self {
        Self { needed: true, ..self }
    }

    fn shown(&self) -> String {
        if self.value.is_empty() { self.name.to_owned() } else { format!("{} {}", self.name, self.value) }
    }
}

impl Command {
    /// What one types: "hum run".
    pub fn called(&self) -> String {
        format!("hum {}", self.name).trim_end().to_owned()
    }

    /// The usage on one line, without the word before it.
    pub fn line(&self) -> String {
        self.parts().join(" ")
    }

    /// The usage on lines that fit a terminal.
    pub fn usage(&self) -> String {
        let (start, mut lines) = ("usage: ", vec![String::new()]);
        for part in self.parts() {
            let line = lines.last_mut().expect("never empty");
            if !line.is_empty() && line.len() + part.len() > 100 {
                lines.push(format!("    {part}"));
            } else {
                *line += if line.is_empty() { "" } else { " " };
                *line += &part;
            }
        }
        start.to_owned() + &lines.join(&format!("\n{}", " ".repeat(start.len())))
    }

    fn parts(&self) -> Vec<String> {
        let words = self.words.iter().map(|word| if word.needed { word.name.to_owned() } else { format!("[{}]", word.name) });
        let options = self.options.iter().map(|option| match (option.needed, option.many) {
            (true, _) => option.shown(),
            (false, true) => format!("[{}]...", option.shown()),
            (false, false) => format!("[{}]", option.shown()),
        });
        [self.called()].into_iter().chain(words).chain(options).collect()
    }

    pub fn help(&self) -> String {
        let mut text = format!("{}: {}\n\n{}\n{}", self.called(), self.about, self.usage(), self.table());
        if !self.more.is_empty() {
            text += &format!("\n{}\n", self.more);
        }
        text += if self.examples.len() == 1 { "\nexample:" } else { "\nexamples:" };
        for example in self.examples {
            text += &format!("\n  {example}");
        }
        text
    }

    /// Every word and option with what it is for.
    pub fn table(&self) -> String {
        let mut text = String::new();
        let rows: Vec<(String, &str)> = (self.words.iter().map(|word| (word.name.to_owned(), word.about)))
            .chain(self.options.iter().map(|option| (option.shown(), option.about)))
            .collect();
        let widest = rows.iter().map(|(name, _)| name.len()).max().unwrap_or(0);
        for (at, (name, about)) in rows.iter().enumerate() {
            text += if at == 0 { "\n" } else { "" };
            // What goes over several lines stays in its column.
            let about = about.replace('\n', &format!("\n{}", " ".repeat(widest + 4)));
            text += &format!("  {name:widest$}  {about}\n");
        }
        text
    }
}

/// What a command line said, once it fits its command.
#[derive(Debug, Default)]
pub struct Args {
    words: Vec<OsString>,
    /// By name; a switch has an empty value.
    options: Vec<(&'static str, OsString)>,
    pub wants_help: bool,
}

impl Args {
    /// The error says what is wrong with it.
    pub fn read(command: &Command, words: Vec<OsString>) -> Result<Args, String> {
        // Who asks for help gets it, whatever else is wrong.
        if words.iter().take_while(|word| *word != "--").any(|word| word == "--help" || word == "-h") {
            return Ok(Args { wants_help: true, ..Args::default() });
        }
        let mut args = Args::default();
        let mut only_words = false;
        let mut rest = words.into_iter().peekable();
        while let Some(word) = rest.next() {
            let text = word.to_string_lossy().into_owned();
            // A single dash is a word: standard input.
            if only_words || !text.starts_with('-') || text == "-" {
                args.words.push(word);
                continue;
            }
            if text == "--" {
                only_words = true;
                continue;
            }
            let (name, joined) = match text.split_once('=') {
                Some((name, value)) if name.starts_with("--") => (name, Some(OsString::from(value))),
                _ => (text.as_str(), None),
            };
            let option = command.options.iter().find(|option| option.name == name);
            let option = option.ok_or_else(|| format!("there is no option {name}."))?;
            if !option.many && args.has(option.name) {
                return Err(format!("{name} was given twice."));
            }
            let value = if option.value.is_empty() {
                if joined.is_some() {
                    return Err(format!("{name} takes no value."));
                }
                OsString::new()
            } else {
                // Another option in the value's place is a forgotten value; "-" and "-3" are values.
                let next = || rest.next_if(|next| !next.to_string_lossy().starts_with("--"));
                let value = joined.or_else(next).filter(|value| !value.is_empty());
                value.ok_or_else(|| format!("{name} needs a value: {}.", option.shown()))?
            };
            args.options.push((option.name, value));
        }
        if let Some(missing) = command.words.iter().skip(args.words.len()).find(|word| word.needed) {
            return Err(format!("{} is missing.", missing.name));
        }
        if let Some(extra) = args.words.get(command.words.len()) {
            return Err(format!("\"{}\" is one word too many.", extra.to_string_lossy()));
        }
        if let Some(missing) = command.options.iter().find(|option| option.needed && !args.has(option.name)) {
            return Err(format!("{} is missing.", missing.shown()));
        }
        Ok(args)
    }

    /// The word at a place, from 0.
    pub fn word(&self, at: usize) -> Option<&OsStr> {
        self.words.get(at).map(OsString::as_os_str)
    }

    pub fn has(&self, name: &str) -> bool {
        self.options.iter().any(|(known, _)| *known == name)
    }

    pub fn value(&self, name: &str) -> Option<&OsStr> {
        self.options.iter().find(|(known, _)| *known == name).map(|(_, value)| value.as_os_str())
    }

    pub fn values<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a OsStr> {
        self.options.iter().filter(move |(known, _)| *known == name).map(|(_, value)| value.as_os_str())
    }

    pub fn path(&self, name: &str) -> Option<PathBuf> {
        self.value(name).map(PathBuf::from)
    }

    /// The value as a number of whatever kind is asked for; `kind` says in words what would be right.
    pub fn number<T: std::str::FromStr>(&self, name: &str, kind: &str) -> Result<Option<T>, Stop> {
        let Some(value) = self.value(name) else { return Ok(None) };
        let value = value.to_string_lossy();
        value.parse().map(Some).map_err(|_| Stop::Usage(format!("{name} must be {kind}, not \"{value}\".")))
    }
}

/// Prints to standard output. A reader that has gone away (`hum tools | head`) is no reason to stop working.
pub fn say(text: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{text}").and_then(|()| out.flush());
}

/// Prints to standard error.
pub fn complain(text: &str) {
    let _ = writeln!(std::io::stderr().lock(), "{text}");
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEMO: Command = Command {
        name: "demo",
        about: "shows how it is done.",
        more: "",
        words: &[
            Word { name: "SONG", needed: true, about: "the song" },
            Word { name: "PLACE", needed: false, about: "where" },
        ],
        options: &[
            Opt::value("-o", "FILE", "what to write").needed(),
            Opt::value("--from", "BEAT", "where to start"),
            Opt::switch("--quiet", "say less"),
            Opt { many: true, ..Opt::value("--plugins", "DIR", "a folder\nof plugins") },
        ],
        examples: &["hum demo a -o b"],
        run: |_| Ok(()),
    };

    fn read(line: &str) -> Result<Args, String> {
        Args::read(&DEMO, line.split_whitespace().map(OsString::from).collect())
    }

    #[test]
    fn words_and_options_may_come_in_any_order() {
        let args = read("--plugins one song -o=x --from -3.5 --plugins=two --quiet").unwrap_err();
        assert_eq!(args, "there is no option -o=x.", "short options are not joined with an equals sign");
        let args = read("--plugins one song -o x --from -3.5 --plugins=two --quiet").unwrap();
        assert_eq!((args.word(0), args.word(1)), (Some(OsStr::new("song")), None));
        assert_eq!(args.values("--plugins").collect::<Vec<_>>(), ["one", "two"]);
        assert_eq!(args.path("-o"), Some(PathBuf::from("x")));
        assert_eq!(args.number("--from", "a beat"), Ok(Some(-3.5)));
        assert!(args.has("--quiet"));
    }

    #[test]
    fn a_dash_is_a_word_and_after_two_dashes_everything_is() {
        assert_eq!(read("- -o x").unwrap().word(0), Some(OsStr::new("-")));
        let args = read("-o x -- --quiet").unwrap();
        assert_eq!((args.word(0), args.has("--quiet")), (Some(OsStr::new("--quiet")), false));
    }

    #[test]
    fn each_mistake_is_named() {
        for (line, why) in [
            ("", "SONG is missing."),
            ("a", "-o FILE is missing."),
            ("a b c -o x", "\"c\" is one word too many."),
            ("a -o x --fast", "there is no option --fast."),
            ("a -o x --quiet=1", "--quiet takes no value."),
            ("a -o x -o y", "-o was given twice."),
            ("a -o x --from", "--from needs a value: --from BEAT."),
            ("a -o --quiet", "-o needs a value: -o FILE."),
        ] {
            assert_eq!(read(line).unwrap_err(), why, "{line}");
        }
        let wrong = read("a -o x --from soon").unwrap().number::<f64>("--from", "a beat, like 16");
        assert_eq!(wrong, Err(Stop::Usage("--from must be a beat, like 16, not \"soon\".".into())));
    }

    #[test]
    fn asking_for_help_wins_over_every_mistake() {
        assert!(read("a b c d --fast --from --help").unwrap().wants_help);
    }

    #[test]
    fn usage_and_help_come_from_the_same_description() {
        assert_eq!(DEMO.line(), "hum demo SONG [PLACE] -o FILE [--from BEAT] [--quiet] [--plugins DIR]...");
        let help = DEMO.help();
        assert!(help.contains("\n  --plugins DIR  a folder\n                 of plugins\n"), "{help}");
        assert!(help.ends_with("\nexample:\n  hum demo a -o b"), "{help}");
    }
}
