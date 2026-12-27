//! `transport`: playing for whoever sits before the speakers.

use super::args::{reads, Args};
use crate::text::find::{self, pattern_name};
use crate::text::units::{bar_in_words, number, read_row, read_time};
use crate::toolbox::{Effect, Reply, Tool};
use crate::Workspace;
use hum_link::Play;
use serde_json::{json, Value};

pub fn tool() -> Tool {
    Tool {
        name: "transport",
        title: "Play and stop",
        description: "Play the song or one pattern aloud, or stop. Only when the user asks to hear something: you cannot hear it, measure tells you how it \
                      sounds. action=play from=b17 plays the song from bar 17; pattern=Beat loop=true plays one pattern again and again; action=status \
                      only tells where it is."
            .into(),
        schema: reads(
            json!({
                "action": {"type": "string", "enum": ["status", "play", "stop"], "default": "status"},
                "from": {"type": "string", "description": "For the song: b17, b17+2, 64 or a marker's name. For a pattern: a row in hex"},
                "pattern": {"type": "string", "description": "Play this pattern alone instead of the song"},
                "loop": {"type": "boolean", "default": false, "description": "Play the pattern again and again"}
            }),
            &[],
        ),
        effect: Effect::Changes,
        idempotent: true,
        run,
    }
}

fn run(ws: &mut Workspace, value: &Value) -> Result<Reply, String> {
    let args = Args::new(value, &["action", "from", "pattern", "loop"])?;
    let action = args.choice("action", &["status", "play", "stop"], if args.has("from") || args.has("pattern") { "play" } else { "status" })?;
    let (song, link) = ws.parts();
    let from = args.text("from")?;
    match action {
        "play" => {
            let looped = args.flag("loop")?.unwrap_or(false);
            match args.text("pattern")? {
                Some(name) => {
                    let id = find::pattern(song, &name)?;
                    let rows = song.pattern(id).map_or(1, |pattern| pattern.rows);
                    let from_row = from.map_or(Ok(0), |from| read_row(&from, rows))?;
                    link.play(Play::Pattern { pattern: id, from_row, looped });
                }
                None if looped => return Err("loop goes with pattern. For a part of the song: song_set loop=\"b5 b9 on\".".into()),
                None => link.play(Play::Song { from: from.map_or(Ok(0.0), |from| read_time(song, &from))? }),
            }
        }
        "stop" => link.stop(),
        _ => {}
    }
    let status = link.status();
    let device = if status.running { "" } else { " No sound card is open, so nothing is heard." };
    let text = match status.pattern {
        _ if !status.playing => format!("Stopped at {}.", bar_in_words(song, status.beat)),
        Some((id, row)) => format!("Playing pattern {} from row {:02X}.{device}", pattern_name(song, id), row.max(0.0) as u32),
        None => format!("Playing the song at {}, {} BPM.{device}", bar_in_words(song, status.beat), number(status.tempo, 2)),
    };
    Ok(text.into())
}
