//! Scripts: tool calls in a text file, run one after the other. Hum's own demo songs are made this way.
//!
//! ```text
//! # A line that begins with # is a comment.
//! @song_set title="Night Bus" bpm=172
//! @machine_add type=Growl name=Bass params={"Cutoff": "800 Hz"}
//! @pattern_write pattern=Riff rows=32
//! row: Bass
//! 00: D-3
//! @expect Made pattern Riff
//! ```
//!
//! A line that begins with `@` calls a tool, with its arguments as `key=value` or as a JSON object. The lines up to
//! the next `@` are the tool's `text`, as they are. `@expect` ends the script if the last answer does not have these
//! words in it. To begin a line of text with `#` or `@`, write a backslash before it.

use crate::{Toolbox, Workspace};
use serde_json::{Map, Value};

/// What running a script came to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ran {
    pub calls: usize,
    /// The first call that was refused, with its number (from 1), the line it began on and what it said. The
    /// script stops there.
    pub failed: Option<(usize, usize, String)>,
}

/// A line with an `@`, and the text under it.
struct Call<'a> {
    line: usize,
    name: &'a str,
    /// The rest of its line, and the lines after it.
    rest: String,
}

/// Runs a script. `heard` gets every call's name and answer as it happens.
pub fn run(toolbox: &Toolbox, ws: &mut Workspace, script: &str, heard: &mut dyn FnMut(&str, &str)) -> Ran {
    let mut ran = Ran::default();
    let mut last = String::new();
    let calls = match read(script) {
        Ok(calls) => calls,
        Err((line, why)) => return Ran { calls: 0, failed: Some((0, line, why)) },
    };
    for call in calls {
        if call.name == "expect" {
            let wanted = crate::text::names::unquote(call.rest.lines().next().unwrap_or(""));
            if !last.to_lowercase().contains(&wanted.to_lowercase()) {
                let why = format!("The last answer does not have \"{wanted}\" in it. It was:\n{last}");
                ran.failed = Some((ran.calls, call.line, why));
                return ran;
            }
            continue;
        }
        ran.calls += 1;
        let schema = toolbox.tool(call.name).map(|tool| &tool.schema["properties"]);
        let answer = match arguments(&call.rest, schema) {
            Ok(arguments) => ws.by_tool(|ws| toolbox.call(ws, call.name, &arguments)),
            Err(why) => {
                ran.failed = Some((ran.calls, call.line, format!("{}: {why}", call.name)));
                return ran;
            }
        };
        heard(call.name, &answer.reply.text);
        if answer.is_error {
            ran.failed = Some((ran.calls, call.line, format!("{}: {}", call.name, answer.reply.text)));
            return ran;
        }
        last = answer.reply.text;
    }
    ran
}

fn read(script: &str) -> Result<Vec<Call<'_>>, (usize, String)> {
    let mut calls: Vec<Call> = Vec::new();
    for (number, line) in (1..).zip(script.lines()) {
        let line = line.trim_end();
        if line.starts_with('#') {
            continue;
        }
        if let Some(call) = line.strip_prefix('@') {
            let end = call.find(char::is_whitespace).unwrap_or(call.len());
            calls.push(Call { line: number, name: &call[..end], rest: call[end..].trim_start().to_owned() });
            continue;
        }
        let text = line.strip_prefix('\\').filter(|rest| rest.starts_with(['#', '@'])).unwrap_or(line);
        match calls.last_mut() {
            Some(call) => {
                call.rest.push('\n');
                call.rest.push_str(text);
            }
            None if line.is_empty() => {}
            None => return Err((number, "A script begins with a call, a line like: @song_set bpm=172".to_owned())),
        }
    }
    Ok(calls)
}

/// One JSON value at the beginning of a text, and what comes behind it. It may go on over several lines.
fn json(text: &str) -> Result<(Value, &str), String> {
    let mut stream = serde_json::Deserializer::from_str(text).into_iter::<Value>();
    match stream.next() {
        Some(Ok(value)) => Ok((value, &text[stream.byte_offset()..])),
        Some(Err(why)) => Err(format!("the JSON is not right: {why}")),
        None => Err("there is no JSON".to_owned()),
    }
}

/// The arguments from the text behind a tool's name. `properties` are those of its schema.
fn arguments(text: &str, properties: Option<&Value>) -> Result<Value, String> {
    let mut all = Map::new();
    let mut rest = text;
    loop {
        rest = rest.trim_start_matches([' ', '\t', ',']);
        if rest.is_empty() || rest.starts_with('\n') {
            break;
        }
        if rest.starts_with('{') {
            let (value, after) = json(rest)?;
            all.extend(value.as_object().cloned().unwrap_or_default());
            rest = after;
            continue;
        }
        let line = rest.lines().next().unwrap_or("");
        let Some((key, _)) = line.split_once('=').filter(|(key, _)| !key.contains([' ', '"', '\t'])) else {
            let shown = crate::text::names::short(line, 60);
            return Err(format!("\"{shown}\" is not understood: arguments are written as key=value, with quotes around a value that has blanks."));
        };
        let value = &rest[key.len() + 1..];
        if value.starts_with(['{', '[']) {
            let (value, after) = json(value)?;
            all.insert(key.to_owned(), value);
            rest = after;
        } else {
            let word = crate::text::names::words(value.lines().next().unwrap_or("")).first().copied().filter(|word| value.starts_with(word)).unwrap_or("");
            all.insert(key.to_owned(), as_meant(word, properties.map(|all| &all[key])));
            rest = &value[word.len()..];
        }
    }
    let body = rest.trim_matches('\n').trim_end();
    if !body.trim().is_empty() {
        if properties.is_some_and(|all| all.get("text").is_none()) {
            return Err("this tool takes no text in the lines under it".to_owned());
        }
        if all.insert("text".to_owned(), body.into()).is_some() {
            return Err("text is given twice: in the line of the call and in the lines under it".to_owned());
        }
    }
    Ok(Value::Object(all))
}

/// A word as the kind of value that the tool's schema asks for.
fn as_meant(word: &str, property: Option<&Value>) -> Value {
    let text = crate::text::names::unquote(word);
    let number = || crate::text::units::parse_number(&text);
    let whole = || text.parse::<i64>().ok();
    match property.and_then(|property| property["type"].as_str()) {
        Some("integer") => whole().map_or_else(|| text.clone().into(), Value::from),
        Some("number") => whole().map(Value::from).or_else(|| number().map(Value::from)).unwrap_or_else(|| text.clone().into()),
        Some("boolean") => match text.as_str() {
            "true" | "yes" | "on" => true.into(),
            "false" | "no" | "off" => false.into(),
            _ => text.into(),
        },
        Some("array") => {
            let kind = property.map(|property| &property["items"]);
            text.split(',').map(|item| as_meant(item.trim(), kind)).collect::<Vec<_>>().into()
        }
        _ => text.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Effect, Reply, Tool};
    use hum_link::Fake;
    use serde_json::json;

    /// Answers with its arguments, and refuses if there is a `refuse` among them.
    fn echo(_: &mut Workspace, arguments: &Value) -> Result<Reply, String> {
        if arguments["refuse"].is_null() { Ok(arguments.to_string().into()) } else { Err("No.".into()) }
    }

    fn setup() -> (Toolbox, Workspace) {
        let mut toolbox = Toolbox::default();
        let kinds = [("text", "string"), ("name", "string"), ("rows", "integer"), ("gain", "number"), ("on", "boolean"), ("refuse", "string")];
        let mut properties: Map<String, Value> = kinds.iter().map(|(name, kind)| ((*name).to_owned(), json!({"type": kind}))).collect();
        properties.insert("list".into(), json!({"type": "array", "items": {"type": "string"}}));
        let tool = |name, properties: Value| Tool {
            name,
            title: "Echo",
            description: String::new(),
            schema: json!({"type": "object", "properties": properties}),
            effect: Effect::Reads,
            idempotent: true,
            run: echo,
        };
        properties.remove("params");
        toolbox.add(tool("echo", properties.into()));
        toolbox.add(tool("mute", json!({"name": {"type": "string"}})));
        (toolbox, Workspace::new(Box::new(Fake::new())))
    }

    fn answers(script: &str) -> (Ran, Vec<Value>) {
        let (toolbox, mut ws) = setup();
        let mut heard = Vec::new();
        let ran = run(&toolbox, &mut ws, script, &mut |_, answer| heard.push(serde_json::from_str(answer).unwrap_or(Value::Null)));
        (ran, heard)
    }

    #[test]
    fn words_become_what_the_schema_asks_for() {
        let (ran, heard) = answers("@echo name=12 rows=64 gain=-3.5 on=yes list=A,B\n@echo name=\"Two words\" rows=\"8\" list=[\"A, a\", \"B\"]");
        assert_eq!(ran, Ran { calls: 2, failed: None });
        assert_eq!(heard[0], json!({"name": "12", "rows": 64, "gain": -3.5, "on": true, "list": ["A", "B"]}));
        assert_eq!(heard[1], json!({"name": "Two words", "rows": 8, "list": ["A, a", "B"]}));
    }

    #[test]
    fn the_lines_under_a_call_are_its_text_and_comments_are_left_out() {
        let script = "# A comment\n\n@echo name=A\n\n  row: Drums ; as it is\n# no part of it\n\\#3 | \\@\n00: C-3\n\n@echo name=B\n";
        let (_, heard) = answers(script);
        assert_eq!(heard, [json!({"name": "A", "text": "  row: Drums ; as it is\n#3 | \\@\n00: C-3"}), json!({"name": "B"})]);
    }

    #[test]
    fn a_json_object_may_go_on_over_lines_and_text_may_follow_it() {
        let (ran, heard) = answers("@echo rows=4 {\"name\": \"A\",\n  \"list\": [\"x\"]}\ntext here\n@echo params={\"Cutoff\":\n\"800 Hz\"} name=C");
        assert_eq!(ran.failed, None);
        assert_eq!(heard[0], json!({"rows": 4, "name": "A", "list": ["x"], "text": "text here"}));
        assert_eq!(heard[1], json!({"params": {"Cutoff": "800 Hz"}, "name": "C"}));
    }

    #[test]
    fn a_script_stops_at_the_first_refusal_and_says_where() {
        let (ran, heard) = answers("@echo name=A\n@echo\nrefused text\n@echo refuse=yes\n@echo name=never");
        assert_eq!(ran, Ran { calls: 3, failed: Some((3, 4, "echo: No.".into())) });
        assert_eq!(heard.len(), 3);
        let (ran, _) = answers("\n@nothing a=b");
        let (call, line, why) = ran.failed.unwrap();
        assert!((call, line) == (1, 2) && why.contains("no tool \"nothing\""), "{why}");
    }

    #[test]
    fn expect_fails_if_the_last_answer_does_not_have_the_words() {
        assert_eq!(answers("@echo name=Beat\n@expect beat\n@expect \"name\"").0.failed, None);
        let (ran, _) = answers("@echo name=Beat\n@expect Bass");
        let (call, line, why) = ran.failed.unwrap();
        assert!((call, line) == (1, 2) && why.contains("\"Bass\"") && why.contains("Beat"), "{why}");
    }

    #[test]
    fn mistakes_in_the_script_itself_are_named() {
        for (script, line, wanted) in [
            ("hello", 1, "begins with a call"),
            ("@echo\n@echo name", 2, "key=value"),
            ("@echo {\"a\":", 1, "JSON"),
            ("@mute name=A\ntext", 1, "takes no text"),
            ("@echo text=a\nb", 1, "twice"),
        ] {
            let (_, at, why) = answers(script).0.failed.unwrap();
            assert!(at == line && why.contains(wanted), "{script}: {at} {why}");
        }
    }

    #[test]
    fn random_scripts_never_panic() {
        let pieces = ["@echo", "@expect", " ", "\n", "name=", "\"", "{", "}", "[", "]", ":", ",", "a", "é", "rows=", "\\", "#", "@", "=", "\t", "1"];
        let mut seed = 5u32;
        for _ in 0..4000 {
            let mut script = String::new();
            for _ in 0..12 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                script.push_str(pieces[(seed >> 16) as usize % pieces.len()]);
            }
            answers(&script);
        }
    }
}
