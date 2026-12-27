//! `guide`: how Hum works, for an assistant that sees it for the first time.

use super::args::{page, reads, Args};
use crate::text::names::loose;
use crate::toolbox::{Effect, Reply, Tool};
use crate::Workspace;
use serde_json::{json, Value};

const TOPICS: [(&str, &str); 5] = [
    ("start", include_str!("guide/start.txt")),
    ("pattern", include_str!("guide/pattern.txt")),
    ("effects", include_str!("guide/effects.txt")),
    ("song_text", include_str!("guide/song_text.txt")),
    ("mixing", include_str!("guide/mixing.txt")),
];

pub fn tool() -> Tool {
    let topics: Vec<&str> = TOPICS.iter().map(|topic| topic.0).collect();
    Tool {
        name: "guide",
        title: "How to use Hum",
        description: "How to work with Hum. Call this first, once: without arguments it explains the song, the tools and how names, values and times are \
                      written. Then topic=pattern before writing notes, topic=song_text before song_build. Other topics: effects (commands in \
                      patterns), mixing."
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
    match TOPICS.iter().find(|topic| loose(topic.0) == loose(&wanted)) {
        Some(topic) => Ok(page(topic.1, 1, "").into()),
        None => Err(format!("There is no topic \"{wanted}\". There are: {}.", TOPICS.map(|topic| topic.0).join(", "))),
    }
}
