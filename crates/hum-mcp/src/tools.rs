//! What this crate asks of the tools: a fixed table of them, and a way to call one.

use crate::base64;
use serde_json::{json, Value};
use std::panic::{catch_unwind, AssertUnwindSafe};

/// What a tool does to the song and the world. Assistants' programs ask their user before some kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hints {
    /// Changes nothing.
    pub read_only: bool,
    /// Can lose something, beyond adding and changing.
    pub destructive: bool,
    /// Calling it twice with the same arguments does no more than once.
    pub idempotent: bool,
    /// Reaches beyond the program, into the web.
    pub open_world: bool,
}

impl Hints {
    pub const READS: Hints = Hints { read_only: true, destructive: false, idempotent: true, open_world: false };
    pub const CHANGES: Hints = Hints { read_only: false, destructive: false, idempotent: false, open_world: false };
    pub const CAN_LOSE: Hints = Hints { read_only: false, destructive: true, idempotent: false, open_world: false };

    pub const fn idempotent(self) -> Hints {
        Hints { idempotent: true, ..self }
    }
}

/// One tool, as the assistant reads it. These texts are fixed in the program: never build them from a song.
#[derive(Clone, Debug, PartialEq)]
pub struct Tool {
    /// 1 to 64 of `A-Z a-z 0-9 _ -`.
    pub name: String,
    /// For people.
    pub title: String,
    /// For the assistant: what it does, when to use it, what comes back.
    pub description: String,
    /// JSON Schema of the arguments, with `"type": "object"` at the top.
    pub input: Value,
    pub hints: Hints,
}

impl Tool {
    pub(crate) fn to_json(&self) -> Value {
        json!({
            "name": self.name, "title": self.title, "description": self.description, "inputSchema": self.input,
            "annotations": {
                "readOnlyHint": self.hints.read_only, "destructiveHint": self.hints.destructive,
                "idempotentHint": self.hints.idempotent, "openWorldHint": self.hints.open_world,
            },
        })
    }
}

/// What a call gives back.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reply {
    pub text: String,
    /// The tool failed; the text says what was wrong, that nothing was changed, and what would be right.
    pub is_error: bool,
    /// A picture, as the bytes of a PNG file.
    pub png: Option<Vec<u8>>,
    /// The same answer as data. Some assistants are shown only this, so it must say everything the text says. It
    /// goes out as text when there is a picture, because those assistants would lose the picture.
    pub structured: Option<Value>,
    /// Not done yet: ask [`Tools::later`] with this number. Set by [`Reply::later`]; the rest is not looked at.
    pub later: Option<u64>,
    /// The user stopped this call while it was going on. Those of the same connection that still wait are refused, or
    /// each of them would begin its own long work and have to be stopped in turn.
    pub gave_up: bool,
}

impl Reply {
    pub fn text(text: impl Into<String>) -> Reply {
        Reply { text: text.into(), ..Reply::default() }
    }

    pub fn error(text: impl Into<String>) -> Reply {
        Reply { text: text.into(), is_error: true, ..Reply::default() }
    }

    /// The work goes on somewhere else (a render on its own thread). The ticket is the tools' own number for it.
    pub fn later(ticket: u64) -> Reply {
        Reply { later: Some(ticket), ..Reply::default() }
    }

    pub fn with_png(self, png: Vec<u8>) -> Reply {
        Reply { png: Some(png), ..self }
    }

    pub fn with_structured(self, structured: Value) -> Reply {
        Reply { structured: Some(structured), ..self }
    }

    /// The `result` of `tools/call`, without what the newer protocol adds to every result.
    pub(crate) fn to_json(&self, modern: bool) -> Value {
        let mut content = Vec::new();
        if !self.text.is_empty() || (self.structured.is_none() && self.png.is_none()) {
            content.push(json!({"type": "text", "text": self.text}));
        }
        if let Some(data) = &self.structured {
            content.push(json!({"type": "text", "text": data.to_string()}));
        }
        if let Some(png) = &self.png {
            content.push(json!({"type": "image", "data": base64::encode(png), "mimeType": "image/png"}));
        }
        let mut result = json!({"content": content, "isError": self.is_error});
        // Before 2026-07-28 structured content had to be an object.
        if let Some(data) = self.structured.as_ref().filter(|d| self.png.is_none() && (modern || d.is_object())) {
            result["structuredContent"] = data.clone();
        }
        result
    }
}

/// The tools of the running program.
pub trait Tools {
    /// All of them, always the same and in the same order, whatever song is open.
    fn list(&self) -> &[Tool];

    /// What the assistant should know about the program as a whole. The first 512 characters must stand alone.
    fn instructions(&self) -> &str;

    /// Carries out a call, on the thread that calls [`Server::poll`](crate::Server::poll), so it must be quick; long
    /// work answers [`Reply::later`]. The name is always one of the list and the arguments are always an object;
    /// whether they fit the schema is for the tool to check.
    fn call(&mut self, name: &str, arguments: &Value) -> Reply;

    /// Asked once per frame for a call that answered [`Reply::later`]: `None` while it is not done.
    fn later(&mut self, _ticket: u64) -> Option<Reply> {
        Some(Reply::error("This work was put off, but Hum does not know how to finish it. This is a mistake in Hum."))
    }

    /// Nobody waits for this one any more: stop the work. [`later`](Tools::later) is not asked again.
    fn cancel(&mut self, _ticket: u64) {}
}

/// The part of [`Tools`] that is fixed when the program is built. `hum mcp` answers from it while Hum is closed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub instructions: String,
    pub tools: Vec<Tool>,
}

impl Table {
    pub fn of(tools: &dyn Tools) -> Table {
        Table { instructions: tools.instructions().to_string(), tools: tools.list().to_vec() }
    }
}

/// A mistake in a tool must not take the user's song down with it.
pub(crate) fn guarded<T>(work: impl FnOnce() -> T) -> Result<T, Reply> {
    catch_unwind(AssertUnwindSafe(work)).map_err(|cause| {
        let what = cause.downcast_ref::<String>().map(String::as_str).or(cause.downcast_ref::<&str>().copied());
        let what: String = what.unwrap_or("no reason given").chars().take(200).collect();
        Reply::error(format!(
            "Hum made a mistake while doing this ({what}). It goes on running, but the change may be half done or \
             not done at all: read the song again before you go on, and tell the user."
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_keeps_the_data_out_of_the_field_that_would_hide_it() {
        let reply = Reply::text("wave").with_structured(json!({"peak": 1})).with_png(vec![1, 2, 3]);
        let result = reply.to_json(true);
        assert!(result.get("structuredContent").is_none());
        assert_eq!(result["content"][1]["text"], "{\"peak\":1}");
        assert_eq!(result["content"][2], json!({"type": "image", "data": "AQID", "mimeType": "image/png"}));
    }

    #[test]
    fn data_that_is_no_object_goes_only_to_clients_that_may_get_it() {
        let reply = Reply::default().with_structured(json!([1, 2]));
        assert_eq!(reply.to_json(true)["structuredContent"], json!([1, 2]));
        assert!(reply.to_json(false).get("structuredContent").is_none());
        assert_eq!(reply.to_json(false)["content"], json!([{"type": "text", "text": "[1,2]"}]));
    }

    #[test]
    fn an_empty_answer_still_has_one_block_of_text() {
        assert_eq!(Reply::default().to_json(true)["content"], json!([{"type": "text", "text": ""}]));
    }
}
