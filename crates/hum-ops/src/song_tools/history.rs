//! `history`: what was done, and taking it back.

use super::args::{changes, check_revision, Args};
use crate::toolbox::{Effect, Reply, Tool};
use crate::{Hand, Step, Workspace};
use serde_json::{json, Value};

pub fn tool() -> Tool {
    Tool {
        name: "history",
        title: "Undo and redo",
        description: "Take back changes of the song or bring them again. Every call of a tool is one step. Without include_user it stops before a change \
                      that the user made on the screen, so that their work is not lost. action=list shows the last steps, who made them and the \
                      revision before each; to_revision goes back to the song as it was at that revision. Example: action=undo steps=2."
            .into(),
        schema: changes(
            json!({
                "action": {"type": "string", "enum": ["list", "undo", "redo"], "default": "list"},
                "steps": {"type": "integer", "minimum": 1, "maximum": 1000, "default": 1, "description": "How many"},
                "to_revision": {"type": "integer", "minimum": 1, "description": "Undo until the song is as it was at this revision"},
                "include_user": {"type": "boolean", "default": false, "description": "Also take back what the user did. Ask them first"}
            }),
            &[],
        ),
        effect: Effect::Changes,
        idempotent: false,
        run,
    }
}

fn who(by: Hand) -> &'static str {
    match by {
        Hand::User => "the user",
        Hand::Tool => "a tool",
    }
}

fn run(ws: &mut Workspace, value: &Value) -> Result<Reply, String> {
    let args = Args::new(value, &["action", "steps", "to_revision", "include_user"])?;
    let action = args.choice("action", &["list", "undo", "redo"], if args.has("to_revision") { "undo" } else { "list" })?;
    let steps = args.whole("steps", 1, 1000)?;
    let target = args.whole("to_revision", 1, u32::MAX)?.map(u64::from);
    let include_user = args.flag("include_user")?.unwrap_or(false);
    if action == "list" {
        return Ok(list(ws, steps.unwrap_or(20) as usize).into());
    }
    check_revision(ws, &args)?;
    let undo = action == "undo";
    let steps = match target {
        Some(_) if !undo => return Err("to_revision goes with action=undo.".into()),
        Some(target) => steps_back_to(ws, target)?,
        None => steps.unwrap_or(1) as usize,
    };
    let mut done = Vec::new();
    let mut stopped = None;
    while done.len() < steps {
        let step = if undo { ws.undo_steps().last() } else { ws.redo_steps().last() };
        let Some(Step { label, by, .. }) = step else { break };
        if *by == Hand::User && !include_user {
            stopped = Some(format!("Stopped before \"{label}\", which the user did. With include_user=true it goes on, but ask them first."));
            break;
        }
        done.extend(if undo { ws.undo() } else { ws.redo() });
    }
    let word = if undo { "Took back" } else { "Brought again" };
    if done.is_empty() {
        let nothing = format!("There is nothing to {action}.");
        return Err(stopped.map_or(nothing, |stopped| format!("Nothing was done. {stopped}")));
    }
    let labels: Vec<_> = done.iter().map(|label| format!("\"{label}\"")).collect();
    let stopped = stopped.map_or(String::new(), |stopped| format!("\n{stopped}"));
    Ok(format!("revision {}. {word} {}.{stopped}\n\n{}", ws.revision(), labels.join(", "), list(ws, 5)).into())
}

/// How many steps lie between the song as it is and as it was at a revision.
fn steps_back_to(ws: &Workspace, target: u64) -> Result<usize, String> {
    let steps = ws.undo_steps();
    match steps.iter().rposition(|step| step.before == target) {
        Some(at) => Ok(steps.len() - at),
        None if target == ws.revision() => Err(format!("The song is at revision {target}.")),
        None => {
            let known: Vec<_> = steps.iter().rev().take(12).map(|step| step.before.to_string()).collect();
            let known = if known.is_empty() { "There is nothing to take back.".to_owned() } else { format!("It can go back to {}.", known.join(", ")) };
            Err(format!("There is no way back to revision {target}. {known}"))
        }
    }
}

fn list(ws: &Workspace, most: usize) -> String {
    let steps = ws.undo_steps();
    if steps.is_empty() && ws.redo_steps().is_empty() {
        return format!("revision {}. Nothing was changed since the song was opened.", ws.revision());
    }
    let mut lines = vec![format!("The song is at revision {}. Steps that can be taken back, the last first:", ws.revision())];
    lines.extend(steps.iter().rev().take(most).map(|step| format!("  \"{}\" by {} (before it: revision {})", step.label, who(step.by), step.before)));
    if steps.len() > most {
        lines.push(format!("  and {} more", steps.len() - most));
    }
    let redo: Vec<_> = ws.redo_steps().iter().rev().take(most).map(|step| format!("\"{}\" by {}", step.label, who(step.by))).collect();
    if !redo.is_empty() {
        lines.push(format!("Steps that can be brought again: {}", redo.join(", ")));
    }
    lines.join("\n")
}
