//! What the guide shows can be sent as it stands: nobody learns a notation from examples that are refused.

use crate::studio::Studio;
use hum_ops::{Toolbox, Workspace};
use serde_json::{json, Value};

struct Desk {
    toolbox: Toolbox,
    ws: Workspace,
}

impl Desk {
    fn new() -> Self {
        Self { toolbox: Toolbox::new(), ws: Workspace::new(Box::new(Studio::new())) }
    }

    fn call(&mut self, name: &str, arguments: Value) -> String {
        let answer = self.toolbox.call(&mut self.ws, name, &arguments);
        assert!(!answer.is_error, "{name}: {}\n{arguments}", answer.reply.text);
        answer.reply.text
    }

    fn topic(&mut self, topic: &str) -> String {
        self.call("guide", json!({"topic": topic}))
    }
}

/// The part of a text from one word on up to another.
fn between<'a>(text: &'a str, from: &str, to: &str) -> &'a str {
    let rest = &text[text.find(from).unwrap_or_else(|| panic!("no {from}"))..];
    &rest[..rest.find(to).unwrap_or_else(|| panic!("no {to}"))]
}

/// How many steps the words of a line take.
fn steps(words: &str) -> f64 {
    let mut lengths: Vec<f64> = Vec::new();
    for word in words.split_whitespace().filter(|word| *word != "|") {
        match word.strip_prefix('x').and_then(|times| times.parse::<usize>().ok()) {
            Some(times) => lengths.extend(vec![*lengths.last().unwrap(); times - 1]),
            None => lengths.push(word.rsplit_once('*').map_or(1.0, |(_, length)| length.parse().unwrap())),
        }
    }
    lengths.iter().sum()
}

#[test]
fn the_song_in_the_guide_can_be_built() {
    let mut desk = Desk::new();
    let text = desk.topic("song_text");
    let song = between(&text, "song \"First Light\"", "THE LINES").replace(" sound=\"...\"", "");
    desk.call("song_build", json!({"text": song, "mode": "new"}));
    let song = desk.ws.song();
    assert_eq!((song.title.as_str(), song.machines.len(), song.patterns.len(), song.lanes.len()), ("First Light", 5, 2, 2));
}

#[test]
fn the_pattern_in_the_guide_can_be_written() {
    let mut desk = Desk::new();
    let text = desk.topic("pattern");
    desk.call("machine_add", json!({"text": "Drums type=Pads\nBass type=Growl"}));
    let whole = between(&text, "pattern_write pattern=Beat", "\n\nThe keys");
    let answer = desk.call("pattern_write", json!({"pattern": "Beat", "rows": 64, "text": whole.split_once("text=").unwrap().1}));
    assert!(answer.contains("Made pattern Beat"), "{answer}");
    let hits = between(&text, "hits Drums   C-3", "\n\nhits COLUMN");
    desk.call("pattern_write", json!({"pattern": "Hits", "rows": 64, "text": hits}));
    let grid = between(&text, "row: Drums     |", "\n\nHead");
    desk.call("pattern_write", json!({"pattern": "Grid", "rows": 64, "text": grid}));
}

#[test]
fn the_new_order_of_a_break_in_the_guide_can_be_written() {
    let mut desk = Desk::new();
    let text = desk.topic("samples");
    desk.call("machine_add", json!({"type": "Raver", "name": "Break"}));
    for (name, from, to) in [("Letters", "hits Break", "\nor as a line"), ("Line", "line Break", "\nO80")] {
        let answer = desk.call("pattern_write", json!({"pattern": name, "rows": 32, "text": between(&text, from, to)}));
        assert!(!answer.contains("do not"), "{answer}");
    }
    let notes: Vec<usize> = desk.ws.song().patterns.iter().map(|pattern| pattern.note_count()).collect();
    assert_eq!(notes, [13, 15]);
}

#[test]
fn the_grooves_of_every_style_can_be_written_and_come_out_even() {
    for style in ["jungle", "rave", "gabber", "ska", "dub", "funk", "city pop", "dnb"] {
        let mut desk = Desk::new();
        let text = desk.topic(style);
        let blocks: Vec<&str> = text.split("\npattern ").skip(1).map(|block| block.split_once("\nend").unwrap().0).collect();
        assert!(!blocks.is_empty(), "{style}");
        for block in blocks {
            let (head, body) = block.split_once('\n').unwrap();
            let rows: f64 = between(&format!("{head} "), "rows=", " ").trim_start_matches("rows=").parse().unwrap();
            for line in body.lines().filter(|line| !line.starts_with(';')) {
                let line = line.split(" ;").next().unwrap();
                let mut words = line.split_whitespace();
                let (kind, column) = (words.next().unwrap(), words.next().unwrap());
                let name = column.split(':').next().unwrap();
                if !desk.ws.song().machines.iter().any(|machine| machine.name == name) {
                    desk.call("machine_add", json!({"type": "Raver", "name": name}));
                }
                let step = words.clone().find_map(|word| word.strip_prefix("step=")).map_or(1.0, |step| step.parse().unwrap());
                let rest: Vec<&str> = words.filter(|word| !word.contains('=')).collect();
                let count = if kind == "line" { steps(&rest.join(" ")) } else { rest[1..].concat().chars().filter(|c| *c != '|').count() as f64 };
                assert_eq!(rows % (count * step), 0.0, "{style}: {count} steps of {step} do not go into {rows} rows: {line}");
            }
            let name = head.split(" rows=").next().unwrap().trim_matches('"');
            let answer = desk.call("pattern_write", json!({"pattern": name, "rows": rows, "text": body}));
            assert!(!answer.contains("Warning: ") || answer.contains("is not in the sequence"), "{style}: {answer}");
        }
        assert!(text.contains("BPM") && text.contains("Form:") && text.contains("For all of them"), "{style}");
    }
}
