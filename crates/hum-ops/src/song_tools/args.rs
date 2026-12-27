//! What a tool is called with, and what it answers.
//!
//! Arguments come from a language model: numbers arrive as text and text as numbers, a list as one string. All of that
//! is taken as it is meant. A name that no argument has is refused, since what was meant by it would be lost.

use crate::text::names::{nearest, setting, short, words};
use crate::text::units::parse_number;
use crate::toolbox::Reply;
use crate::{Hand, Workspace};
use serde_json::{json, Map, Value};

/// No answer is longer than this.
const MOST_CHARACTERS: usize = 20_000;
/// The state behind a change has at most so many lines.
const MOST_LINES: usize = 80;

pub struct Args<'a> {
    all: Option<&'a Map<String, Value>>,
}

/// A value as the text somebody would have typed.
fn as_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(on) => Some(if *on { "on" } else { "off" }.to_owned()),
        _ => None,
    }
}

impl<'a> Args<'a> {
    /// `names` are all the arguments that the tool has.
    pub fn new(value: &'a Value, names: &[&str]) -> Result<Self, String> {
        let all = match value {
            Value::Null => None,
            Value::Object(all) => Some(all),
            _ => return Err("The arguments have to be a JSON object, like {\"pattern\": \"Beat\"}.".into()),
        };
        if let Some(wrong) = all.into_iter().flat_map(Map::keys).find(|key| !names.contains(&key.as_str()) && *key != "expect_revision") {
            let known: Vec<String> = names.iter().map(|&name| name.to_owned()).collect();
            let near = nearest(wrong, &known).first().map_or(String::new(), |name| format!(" Did you mean {name}?"));
            return Err(format!("There is no argument \"{}\" here.{near} There are: {}.", short(wrong, 40), names.join(", ")));
        }
        Ok(Self { all })
    }

    pub fn value(&self, name: &str) -> Option<&'a Value> {
        self.all?.get(name).filter(|value| !value.is_null())
    }

    pub fn text(&self, name: &str) -> Result<Option<String>, String> {
        let Some(value) = self.value(name) else { return Ok(None) };
        if let Some(lines) = value.as_array().and_then(|lines| lines.iter().map(as_text).collect::<Option<Vec<_>>>()) {
            return Ok(Some(lines.join("\n")));
        }
        as_text(value).map(Some).ok_or_else(|| format!("{name} has to be text."))
    }

    /// `example` shows what could stand there.
    pub fn need(&self, name: &str, example: &str) -> Result<String, String> {
        let text = self.text(name)?.filter(|text| !text.trim().is_empty());
        text.ok_or_else(|| format!("{name} is missing. Give it like {name}={example}"))
    }

    pub fn number(&self, name: &str) -> Result<Option<f64>, String> {
        let Some(value) = self.value(name) else { return Ok(None) };
        let number = value.as_f64().or_else(|| value.as_str().and_then(parse_number)).filter(|number| number.is_finite());
        number.map(Some).ok_or_else(|| format!("{name} has to be a number."))
    }

    /// A whole number from `low` to `high`.
    pub fn whole(&self, name: &str, low: u32, high: u32) -> Result<Option<u32>, String> {
        let Some(number) = self.number(name)? else { return Ok(None) };
        if number.fract() == 0.0 && (f64::from(low)..=f64::from(high)).contains(&number) {
            return Ok(Some(number as u32));
        }
        Err(format!("{name} has to be a whole number from {low} to {high}, not {number}."))
    }

    pub fn flag(&self, name: &str) -> Result<Option<bool>, String> {
        let Some(text) = self.value(name).map(|value| as_text(value).unwrap_or_default()) else { return Ok(None) };
        crate::text::units::read_switch(&text).map(Some).map_err(|_| format!("{name} has to be true or false."))
    }

    /// A list of texts, or one text with commas or line breaks between them.
    pub fn list(&self, name: &str) -> Result<Vec<String>, String> {
        let pieces = |text: &str| {
            let pieces = text.lines().flat_map(|line| crate::text::names::split(line, ','));
            pieces.filter(|piece| !piece.is_empty()).map(str::to_owned).collect::<Vec<_>>()
        };
        match self.value(name) {
            None => Ok(Vec::new()),
            Some(Value::Array(list)) => {
                let list = list.iter().map(as_text).collect::<Option<Vec<_>>>();
                list.ok_or_else(|| format!("{name} has to be a list of texts, like [\"Drums\", \"Bass\"]."))
            }
            Some(value) => as_text(value).map(|text| pieces(&text)).ok_or_else(|| format!("{name} has to be a list of texts.")),
        }
    }

    /// Names with their values: a JSON object, or text like `Cutoff=800Hz "Osc 1 Level"=-6dB`.
    pub fn settings(&self, name: &str) -> Result<Vec<(String, String)>, String> {
        let form = || format!("{name} has to be an object of names and values, like {{\"Cutoff\": \"800 Hz\", \"Mix\": \"35%\"}}.");
        match self.value(name) {
            None => Ok(Vec::new()),
            Some(Value::Object(all)) => {
                all.iter().map(|(key, value)| Some((key.clone(), as_text(value)?))).collect::<Option<Vec<_>>>().ok_or_else(form)
            }
            Some(Value::String(text)) => {
                let pieces = text.lines().flat_map(words).filter(|word| *word != ",").map(|word| setting(word.trim_end_matches(',')));
                pieces.map(|piece| piece.map(|setting| (setting.key, setting.value))).collect::<Option<Vec<_>>>().ok_or_else(form)
            }
            _ => Err(form()),
        }
    }

    /// One of a few words.
    pub fn choice(&self, name: &str, choices: &[&'static str], usual: &'static str) -> Result<&'static str, String> {
        let Some(text) = self.text(name)? else { return Ok(usual) };
        let found = choices.iter().find(|choice| choice.eq_ignore_ascii_case(text.trim()));
        found.copied().ok_or_else(|| format!("{name} cannot be \"{}\"; it is one of: {}.", short(&text, 40), choices.join(", ")))
    }

    pub fn has(&self, name: &str) -> bool {
        self.value(name).is_some()
    }
}

/// The schema of a tool that only reads. `properties` in the order in which they shall be read.
pub fn reads(properties: Value, required: &[&str]) -> Value {
    json!({"type": "object", "additionalProperties": false, "properties": properties, "required": required})
}

/// The schema of a tool that changes the song.
pub fn changes(mut properties: Value, required: &[&str]) -> Value {
    let what = "Refuse if the song has changed since this revision (every answer names the revision)";
    if let Some(all) = properties.as_object_mut() {
        all.insert("expect_revision".into(), json!({"type": "integer", "description": what}));
    }
    reads(properties, required)
}

/// What a change came to.
#[derive(Debug, Default)]
pub struct Done {
    /// In a line: "Cutoff of Bass = 800 Hz (was 200 Hz)."
    pub what: String,
    pub warnings: Vec<String>,
    /// The changed part as it is now, in the notation in which it can be sent back.
    pub state: String,
}

/// Runs a tool that changes the song: one undo step of an assistant, or nothing at all.
pub fn change(ws: &mut Workspace, args: &Args, label: &str, work: impl FnOnce(&mut Workspace) -> Result<Done, String>) -> Result<Reply, String> {
    check_revision(ws, args)?;
    let before = ws.revision();
    let problems = super::warn::about(ws.song());
    let done = ws.by_tool(|ws| ws.together(label, work))?;
    let mut text = format!("revision {}. {}", ws.revision(), done.what);
    if ws.revision() == before {
        text = format!("revision {before}. Nothing changed: the song was like this already. {}", done.what);
    }
    let new = super::warn::about(ws.song()).into_iter().filter(|warning| !problems.contains(warning));
    for warning in done.warnings.into_iter().chain(new) {
        text.push_str(&format!("\nWarning: {warning}"));
    }
    if !done.state.is_empty() {
        text.push('\n');
        let lines: Vec<&str> = done.state.lines().collect();
        lines.iter().take(MOST_LINES).for_each(|line| text.extend(["\n", line]));
        if lines.len() > MOST_LINES {
            text.push_str(&format!("\n; and {} more lines: the reading tools show all.", lines.len() - MOST_LINES));
        }
    }
    Ok(page(&text, 1, "").into())
}

/// The same as [`check_revision`] for a tool that reads its arguments in its own way.
pub fn check_revision_in(ws: &Workspace, arguments: &Value) -> Result<(), String> {
    check_revision(ws, &Args { all: arguments.as_object() })
}

pub fn check_revision(ws: &Workspace, args: &Args) -> Result<(), String> {
    let (Some(wanted), now) = (args.number("expect_revision")?, ws.revision()) else { return Ok(()) };
    if wanted == now as f64 {
        return Ok(());
    }
    let since: Vec<_> = ws.undo_steps().iter().filter(|step| step.before as f64 >= wanted).collect();
    let who = |by| if by == Hand::User { "the user" } else { "a tool" };
    let steps = since.iter().rev().take(8).rev().map(|step| format!("\"{}\" by {}", step.label, who(step.by))).collect::<Vec<_>>();
    let steps = if steps.is_empty() { String::new() } else { format!(" Since then: {}.", steps.join(", ")) };
    Err(format!("The song is at revision {now}, not {wanted}: it has changed, and nothing was done.{steps} Read again what you want to change, then call with expect_revision={now}."))
}

/// As much of a text as one answer holds, from a line on (counted from 1), with a last line that says how to go on.
/// `how` is what to call for that, without the number of the line.
pub fn page(text: &str, from: u32, how: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let start = (from.max(1) as usize - 1).min(lines.len());
    let mut answer = String::new();
    for (index, line) in lines.iter().enumerate().skip(start) {
        if answer.len() + line.len() > MOST_CHARACTERS && index > start {
            let rest = lines.len() - index;
            answer.push_str(&format!("\n; {rest} more lines. "));
            answer.push_str(&if how.is_empty() { "The reading tools show them.".to_owned() } else { format!("Go on with {how} from_line={}.", index + 1) });
            return answer;
        }
        if index > start {
            answer.push('\n');
        }
        // One endless line is cut as well.
        answer.push_str(&short(line, MOST_CHARACTERS));
    }
    answer
}

#[cfg(test)]
mod tests {
    use super::*;
    use hum_link::Fake;

    #[test]
    fn values_are_taken_as_they_are_meant() {
        let value = json!({"a": "5", "b": 5, "c": true, "d": "x, y", "e": ["x", 2], "f": null, "g": {"Cutoff": 800, "On": true}, "h": "Cutoff=800 \"Osc 1\"=2"});
        let args = Args::new(&value, &["a", "b", "c", "d", "e", "f", "g", "h"]).unwrap();
        assert_eq!((args.number("a"), args.text("b")), (Ok(Some(5.0)), Ok(Some("5".into()))));
        assert_eq!((args.flag("c"), args.has("f")), (Ok(Some(true)), false));
        assert_eq!((args.list("d").unwrap(), args.list("e").unwrap()), (vec!["x".to_owned(), "y".into()], vec!["x".to_owned(), "2".into()]));
        assert_eq!(args.settings("g").unwrap(), [("Cutoff".to_owned(), "800".to_owned()), ("On".into(), "on".into())]);
        assert_eq!(args.settings("h").unwrap(), [("Cutoff".to_owned(), "800".to_owned()), ("Osc 1".into(), "2".into())]);
        assert!(args.whole("a", 1, 4).unwrap_err().contains("1 to 4"));
        assert!(args.need("f", "1").unwrap_err().contains("f is missing"));
    }

    #[test]
    fn an_argument_that_does_not_exist_is_refused_with_the_nearest() {
        let error = Args::new(&json!({"patern": "A"}), &["pattern", "text"]).err().unwrap();
        assert!(error.contains("Did you mean pattern?") && error.contains("pattern, text"), "{error}");
        assert!(Args::new(&json!([1]), &[]).is_err());
        assert!(Args::new(&json!({"expect_revision": 1}), &[]).is_ok());
    }

    #[test]
    fn a_change_answers_its_revision_and_new_warnings_and_is_one_step_of_a_tool() {
        let mut ws = Workspace::new(Box::new(Fake::with_plugins()));
        let value = json!({});
        let args = Args::new(&value, &[]).unwrap();
        let add = |ws: &mut Workspace| {
            ws.edit("One", |song| Ok(song.title = "A".into()))?;
            ws.edit("Two", |song| Ok(song.add_pattern("Beat", 16, &[])?))?;
            Ok(Done { what: "Made Beat.".into(), warnings: vec!["Look out.".into()], state: "x\n".repeat(100) })
        };
        let text = change(&mut ws, &args, "Make", add).unwrap().text;
        assert!(text.starts_with("revision 3. Made Beat.\nWarning: Look out.\nWarning: pattern Beat is not in the sequence"), "{text}");
        assert!(text.contains("; and 20 more lines"), "{text}");
        assert_eq!((ws.undo_steps().len(), ws.undo_steps()[0].by, ws.undo_steps()[0].label.as_str()), (1, Hand::Tool, "Make"));
        let text = change(&mut ws, &args, "Nothing", |ws| ws.edit("X", |song| Ok(song.title = "A".into())).map(|()| Done::default())).unwrap().text;
        assert!(text.starts_with("revision 3. Nothing changed"), "{text}");
        assert_eq!(ws.undo_steps().len(), 1);
    }

    #[test]
    fn a_change_for_an_older_revision_is_refused_and_tells_what_happened() {
        let mut ws = Workspace::new(Box::new(Fake::new()));
        ws.edit("Title", |song| Ok(song.title = "Mine".into())).unwrap();
        let value = json!({"expect_revision": 1});
        let args = Args::new(&value, &[]).unwrap();
        let error = change(&mut ws, &args, "Title", |_| panic!("must not run")).unwrap_err();
        assert!(error.contains("revision 2, not 1") && error.contains("\"Title\" by the user") && error.contains("expect_revision=2"), "{error}");
        let value = json!({"expect_revision": "2"});
        let args = Args::new(&value, &[]).unwrap();
        assert!(change(&mut ws, &args, "Title", |_| Ok(Done::default())).is_ok());
    }

    #[test]
    fn a_long_answer_stops_and_says_how_to_go_on() {
        let text: String = (1..=3000).map(|n| format!("line {n}\n")).collect();
        let first = page(&text, 1, "song_read part=all");
        assert!(first.len() < MOST_CHARACTERS + 100);
        let next: u32 = first.rsplit_once("from_line=").unwrap().1.trim_end_matches('.').parse().unwrap();
        let second = page(&text, next, "song_read part=all");
        assert!(second.starts_with(&format!("line {next}\n")) && second.ends_with("line 3000"));
        assert_eq!(page("a\nb", 9, ""), "");
    }
}
