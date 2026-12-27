//! `hum tools`: what a script or an assistant can do to a song.

use crate::command::{say, Args, Command, Stop, Word};
use crate::remote;
use hum_ops::{Effect, Tool, Toolbox};
use serde_json::{Map, Value};

pub const COMMAND: Command = Command {
    name: "tools",
    about: "lists the tools that scripts and assistants call, or explains one of them",
    more: "\
A script for \"hum run\" is made of calls of these tools, \"hum call\" makes a single one, and an assistant that works
on the open song calls the same ones.",
    words: &[Word { name: "NAME", needed: false, about: "a tool: shows what it does and the arguments it takes" }],
    options: &[],
    examples: &["hum tools", "hum tools pattern_write"],
    run,
};

fn run(args: &Args) -> Result<(), Stop> {
    let toolbox = Toolbox::new();
    match args.word(0) {
        None => say(&overview(&toolbox)),
        Some(name) => {
            let name = name.to_string_lossy();
            let tool = toolbox.tool(&name).ok_or_else(|| {
                format!("there is no tool \"{name}\". \"hum tools\" lists those there are.")
            })?;
            say(&explain(tool));
        }
    }
    Ok(())
}

fn overview(toolbox: &Toolbox) -> String {
    let widest = toolbox.tools().iter().map(|tool| tool.name.len()).max().unwrap_or(0);
    let mut text = format!("{}\n", remote::instructions());
    for tool in toolbox.tools() {
        text += &format!("\n  {:widest$}  {}", tool.name, tool.title);
    }
    text + "\n\n\"hum tools NAME\" explains one of them."
}

fn explain(tool: &Tool) -> String {
    let effect = match tool.effect {
        Effect::Reads => "Changes nothing.",
        Effect::Changes => "Changes the song or plays it.",
        Effect::CanLose => "Can lose something for good.",
    };
    let mut text = format!("{}: {}\n{effect}\n\n{}\n\narguments:", tool.name, tool.title, tool.description);
    let before = text.len();
    fields(&tool.schema, 1, &mut text);
    if text.len() == before {
        text += " none";
    }
    text
}

/// The fields of an object, one a line, with those of the objects inside further in.
fn fields(schema: &Value, depth: usize, text: &mut String) {
    let Some(properties) = schema["properties"].as_object() else { return };
    let needed = |name: &str| schema["required"].as_array().is_some_and(|all| all.iter().any(|one| one == name));
    // Those that must be there come first.
    let (first, then): (Vec<_>, Vec<_>) = properties.iter().partition(|(name, _)| needed(name));
    for (name, field) in first.into_iter().chain(then) {
        let mut facts = vec![kind(field)];
        facts.extend(needed(name).then(|| "needed".to_owned()));
        facts.extend(rest(field));
        text.push_str(&format!("\n{}{name} ({})", "  ".repeat(depth), facts.join(", ")));
        if let Some(about) = field["description"].as_str() {
            text.push_str(&format!(": {}", about.replace('\n', &format!("\n{}", "  ".repeat(depth + 1)))));
        }
        fields(field, depth + 1, text);
        fields(&field["items"], depth + 1, text);
    }
}

/// "integer", "text", "list of numbers": the type in words, or the schema itself where it has none.
fn kind(field: &Value) -> String {
    let one = |name: &str| match name {
        "string" => "text".to_owned(),
        "boolean" => "true or false".to_owned(),
        "array" if field["items"].is_object() => format!("list of {}", kind(&field["items"])),
        "array" => "list".to_owned(),
        other => other.to_owned(),
    };
    match &field["type"] {
        Value::String(name) => one(name),
        Value::Array(names) => names.iter().filter_map(Value::as_str).map(one).collect::<Vec<_>>().join(" or "),
        _ => ["oneOf", "anyOf"]
            .iter()
            .find_map(|key| field[*key].as_array())
            .map(|ways| ways.iter().map(kind).collect::<Vec<_>>().join(" or "))
            .unwrap_or_else(|| "anything".to_owned()),
    }
}

/// What else the schema says about a field, so that nothing of it is lost: "one of a, b", "minimum 0".
fn rest(field: &Value) -> Vec<String> {
    let nothing = Map::new();
    let known = ["type", "description", "properties", "required", "items", "oneOf", "anyOf", "additionalProperties"];
    let facts = field.as_object().unwrap_or(&nothing).iter().filter(|(key, _)| !known.contains(&key.as_str()));
    facts
        .map(|(key, value)| match (key.as_str(), value.as_array()) {
            ("enum", Some(choices)) => format!("one of {}", choices.iter().map(plain).collect::<Vec<_>>().join(", ")),
            _ => format!("{key} {}", plain(value)),
        })
        .collect()
}

fn plain(value: &Value) -> String {
    value.as_str().map_or_else(|| value.to_string(), str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hum_ops::Reply;
    use serde_json::json;

    fn tool(schema: Value) -> Tool {
        Tool {
            name: "note_set",
            title: "Set a note",
            description: "Writes one note.".into(),
            schema,
            effect: Effect::Changes,
            idempotent: true,
            run: |_, _| Ok(Reply::text("")),
        }
    }

    #[test]
    fn an_explanation_names_every_argument_with_its_type_and_what_the_schema_says_of_it() {
        let schema = json!({"type": "object", "required": ["row"], "properties": {
            "cells": {"type": "array", "description": "What to write.", "items": {"type": "object", "required": ["key"],
                "properties": {"key": {"type": "string"}, "volume": {"type": ["integer", "null"], "maximum": 127}}}},
            "mode": {"enum": ["over", "into"], "type": "string"},
            "row": {"type": "integer", "minimum": 0, "description": "From the top."},
        }});
        let text = explain(&tool(schema));
        let wanted = "note_set: Set a note\nChanges the song or plays it.\n\nWrites one note.\n\narguments:\
            \n  row (integer, needed, minimum 0): From the top.\
            \n  cells (list of object): What to write.\
            \n    key (text, needed)\
            \n    volume (integer or null, maximum 127)\
            \n  mode (text, one of over, into)";
        assert_eq!(text, wanted);
    }

    #[test]
    fn a_tool_without_arguments_says_so() {
        assert!(explain(&tool(json!({"type": "object"}))).ends_with("\narguments: none"));
    }
}
