//! The tools as somebody calls them who sees nothing but their answers.

mod edits;
mod feel;
mod machines;
mod patterns;
mod sequence;
mod song;

use crate::text::samples::rich;
use crate::{Hand, Toolbox, Workspace};
use hum_link::Fake;
use hum_song::Song;
use serde_json::{json, Value};

pub struct Bench {
    pub toolbox: Toolbox,
    pub ws: Workspace,
}

impl Bench {
    /// An empty song.
    pub fn new() -> Self {
        Self { toolbox: Toolbox::new(), ws: Workspace::new(Box::new(Fake::with_plugins())) }
    }

    /// Drums and Bass, an echo and a macro, two patterns and a lane.
    pub fn small() -> Self {
        let mut bench = Self::new();
        let text = "song \"Small\" bpm=120
            machine Drums type=\"Test Synth\" to=Master
            machine Bass type=\"Test Synth\" to=\"Master gain=-6dB, Echo gain=-12dB\"
            machine Echo type=\"Test Echo\" to=Master
            machine Heat type=macro knobs=\"Filter\"
            Heat.Filter -> Bass.Tone 0%=0.2 100%=0.8
            pattern Beat rows=16
            hits Drums C-3 X...
            hits Drums:2 D-3 ....X...
            line Bass step=4 D-3 F-3
            end
            pattern Fill rows=16
            hits Drums C-3 XX..
            end
            lane Main: Beat x3, Fill";
        bench.call("song_build", json!({"text": text, "mode": "new"}));
        bench
    }

    pub fn full() -> Self {
        let mut bench = Self::new();
        bench.ws.replace(rich(), None);
        bench
    }

    pub fn call(&mut self, name: &str, arguments: Value) -> String {
        let answer = self.toolbox.call(&mut self.ws, name, &arguments);
        assert!(!answer.is_error, "{name} {arguments}: {}", answer.reply.text);
        assert_eq!(self.ws.song().validate(), [], "{name} {arguments}");
        answer.reply.text
    }

    pub fn refused(&mut self, name: &str, arguments: Value) -> String {
        let before = (self.ws.song().clone(), self.ws.undo_steps().len(), self.ws.revision());
        let answer = self.toolbox.call(&mut self.ws, name, &arguments);
        assert!(answer.is_error, "{name} {arguments} was not refused: {}", answer.reply.text);
        let after = (self.ws.song().clone(), self.ws.undo_steps().len(), self.ws.revision());
        assert!(before == after, "{name} {arguments}: a refusal changed something");
        answer.reply.text
    }

    /// Calls a tool that changes the song and gives its answer and the song then. One undo step brings the old one back.
    pub fn change(&mut self, name: &str, arguments: Value) -> (String, Song) {
        let (before, steps) = (self.ws.song().clone(), self.ws.undo_steps().len());
        let answer = self.call(name, arguments.clone());
        let after = self.ws.song().clone();
        assert_ne!(before, after, "{name} {arguments}: {answer}");
        assert!(answer.starts_with(&format!("revision {}.", self.ws.revision())), "{answer}");
        assert_eq!(self.ws.undo_steps().len(), steps + 1, "{name} is one step");
        assert_eq!(self.ws.undo_steps()[steps].by, Hand::Tool);
        self.ws.undo();
        assert_eq!(*self.ws.song(), before, "{name}: undo brings back the song before");
        self.ws.redo();
        assert_eq!(*self.ws.song(), after);
        (answer, (*after).clone())
    }
}

#[test]
fn every_tool_is_described_and_its_schema_is_small_and_in_order() {
    let toolbox = Toolbox::new();
    assert!(toolbox.tools().len() >= super::tools().len());
    for tool in super::tools() {
        let name = tool.name;
        assert!(name.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'), "{name}");
        assert!((60..4096).contains(&tool.description.len()), "{name}: {} characters", tool.description.len());
        assert!(!tool.description.contains("  \n") && !tool.title.is_empty(), "{name}");
        assert!(tool.schema.to_string().len() < 5000, "{name}: {}", tool.schema.to_string().len());
        assert_eq!(tool.schema["type"], "object", "{name}");
        assert_eq!(tool.schema["additionalProperties"], false, "{name}");
        assert!(tool.schema.get("oneOf").is_none() && tool.schema.get("anyOf").is_none(), "{name}");
        let properties = tool.schema["properties"].as_object().unwrap();
        for wanted in tool.schema["required"].as_array().unwrap() {
            assert!(properties.contains_key(wanted.as_str().unwrap()), "{name}: {wanted}");
        }
        for (key, property) in properties {
            assert!(property["type"].is_string(), "{name}.{key} says what it is");
        }
    }
}

#[test]
fn every_argument_of_a_schema_is_known_to_its_tool_and_no_other() {
    for tool in super::tools() {
        let mut bench = Bench::small();
        let properties = tool.schema["properties"].as_object().unwrap().clone();
        for key in properties.keys() {
            let answer = bench.toolbox.call(&mut bench.ws, tool.name, &json!({key.as_str(): null, "surely_not": 1}));
            assert!(answer.is_error && answer.reply.text.contains("no argument \"surely_not\""), "{}: {}", tool.name, answer.reply.text);
            if key != "expect_revision" {
                assert!(answer.reply.text.contains(key.as_str()), "{} does not know {key}: {}", tool.name, answer.reply.text);
            }
        }
    }
}

#[test]
fn odd_arguments_are_refused_or_answered_but_never_panic() {
    let odd = [json!(null), json!(""), json!("x"), json!(-1), json!(1e300), json!(true), json!([]), json!([1, null]), json!({}), json!({"a": [1]}), json!("Beat"), json!("b1 b2"), json!("-> ="), json!("é\n\"")];
    let mut bench = Bench::small();
    for tool in super::tools() {
        let keys: Vec<String> = tool.schema["properties"].as_object().unwrap().keys().filter(|key| *key != "expect_revision").cloned().collect();
        for value in &odd {
            for key in &keys {
                let mut all: serde_json::Map<String, Value> = keys.iter().map(|key| (key.clone(), json!("Beat"))).collect();
                for arguments in [json!({key.as_str(): value}), { all.insert(key.clone(), value.clone()); Value::Object(all.clone()) }] {
                    let before = bench.ws.song().clone();
                    let answer = bench.toolbox.call(&mut bench.ws, tool.name, &arguments);
                    assert!(!answer.reply.text.is_empty());
                    assert_eq!(bench.ws.song().validate(), [], "{} {arguments}", tool.name);
                    if answer.is_error {
                        assert_eq!(*bench.ws.song(), before, "{} {arguments}", tool.name);
                    }
                }
            }
        }
    }
}
