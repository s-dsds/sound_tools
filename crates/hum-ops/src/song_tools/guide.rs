//! `guide`: how Hum works, for an assistant that sees it for the first time.

use super::args::{page, reads, Args};
use crate::text::names::{loose, short};
use crate::toolbox::{Effect, Reply, Tool};
use crate::Workspace;
use serde_json::{json, Value};

const TOPICS: [(&str, &str); 7] = [
    ("start", include_str!("guide/start.txt")),
    ("pattern", include_str!("guide/pattern.txt")),
    ("effects", include_str!("guide/effects.txt")),
    ("song_text", include_str!("guide/song_text.txt")),
    ("mixing", include_str!("guide/mixing.txt")),
    ("samples", include_str!("guide/samples.txt")),
    ("styles", include_str!("guide/styles.txt")),
];

/// The styles with a part of their own in the text of all, which begins with "== dub".
pub const STYLES: [&str; 8] = ["jungle", "rave", "gabber", "ska", "dub", "funk", "city pop", "dnb"];

pub fn tool() -> Tool {
    let topics: Vec<&str> = TOPICS.iter().map(|topic| topic.0).chain(STYLES).collect();
    Tool {
        name: "guide",
        title: "How to use Hum",
        description: "How to work with Hum. Call this first, once: without arguments it explains the song, the tools and how names, values and times are \
                      written. Then topic=pattern before writing notes, topic=song_text before song_build. Other topics: effects (commands in \
                      patterns), mixing, samples (making breaks, stabs and kicks out of machines), and \
                      styles: drums, bass, sounds and form of jungle, rave, gabber, ska, dub, funk, city pop and dnb, all in one or each as a topic of its own."
            .into(),
        schema: reads(json!({"topic": {"type": "string", "enum": topics, "default": "start"}}), &[]),
        effect: Effect::Reads,
        idempotent: true,
        run,
    }
}

fn run(_: &mut Workspace, value: &Value) -> Result<Reply, String> {
    let args = Args::new(value, &["topic"])?;
    let wanted = args.text("topic")?.unwrap_or_else(|| "start".to_owned());
    match text(&wanted) {
        Some(text) => Ok(page(&text, 1, "").into()),
        None => {
            let topics: Vec<&str> = TOPICS.iter().map(|topic| topic.0).chain(STYLES).collect();
            Err(format!("There is no topic \"{}\". There are: {}.", short(&wanted, 40), topics.join(", ")))
        }
    }
}

pub fn text(topic: &str) -> Option<String> {
    if let Some(topic) = TOPICS.iter().find(|known| loose(known.0) == loose(topic)) {
        return Some(topic.1.to_owned());
    }
    let style = STYLES.iter().find(|style| loose(style) == loose(topic))?;
    // What holds for all of them stands before the first.
    let mut parts = TOPICS[TOPICS.len() - 1].1.split("\n== ");
    let all = parts.next()?;
    let part = parts.find_map(|part| part.strip_prefix(style)?.strip_prefix('\n'))?;
    Some(format!("{}\n\n{all}", part.trim_end()))
}
