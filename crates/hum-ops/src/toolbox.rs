//! The tools: what an assistant (through the remote control) or a script can do to the open song.
//!
//! A tool is a name, a description, a schema for its arguments and a function. All of them work on the same
//! [`Workspace`] as the interface does: a tool call that changes the song is one undo step.

use crate::Workspace;
use serde_json::Value;

/// What a call can do, for the hints a client shows its user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Changes nothing.
    Reads,
    /// Changes the song or plays it; can be undone.
    Changes,
    /// Can lose something for good: a file written over, an unsaved song dropped.
    CanLose,
}

/// A tool's function: arguments in, text out. An `Err` is a mistake of the caller, said in words that tell what to
/// do instead; the song is then as it was.
pub type Run = fn(&mut Workspace, &Value) -> Result<Reply, String>;

#[derive(Clone)]
pub struct Tool {
    /// `pattern_write`: lower case with underscores.
    pub name: &'static str,
    /// "Write a pattern".
    pub title: &'static str,
    pub description: String,
    /// JSON Schema of the arguments: an object.
    pub schema: Value,
    pub effect: Effect,
    /// Calling it twice with the same arguments leaves the same song as calling it once.
    pub idempotent: bool,
    pub run: Run,
}

/// What a tool answers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reply {
    pub text: String,
    /// A picture to go with it, as PNG bytes.
    pub image: Option<Vec<u8>>,
}

impl Reply {
    pub fn text(text: impl Into<String>) -> Self {
        Self { text: text.into(), image: None }
    }
}

impl From<String> for Reply {
    fn from(text: String) -> Self {
        Self::text(text)
    }
}

/// The answer to a call: what the tool said, or why it refused.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub reply: Reply,
    pub is_error: bool,
}

/// The tools on offer.
#[derive(Clone, Default)]
pub struct Toolbox {
    tools: Vec<Tool>,
}

impl Toolbox {
    /// All the tools this crate has.
    pub fn new() -> Self {
        let mut toolbox = Self::default();
        for tool in crate::song_tools::tools().into_iter().chain(crate::sound_tools::tools()) {
            toolbox.add(tool);
        }
        toolbox
    }

    /// Adds a tool, or replaces the one of that name. The program adds those that need more than a workspace.
    pub fn add(&mut self, tool: Tool) {
        match self.tools.iter_mut().find(|known| known.name == tool.name) {
            Some(known) => *known = tool,
            None => self.tools.push(tool),
        }
    }

    pub fn tools(&self) -> &[Tool] {
        &self.tools
    }

    pub fn tool(&self, name: &str) -> Option<&Tool> {
        self.tools.iter().find(|tool| tool.name == name)
    }

    /// Calls a tool. An unknown name and a refusal are answers too, marked as errors.
    pub fn call(&self, ws: &mut Workspace, name: &str, arguments: &Value) -> Answer {
        let Some(tool) = self.tool(name) else {
            let known: Vec<&str> = self.tools.iter().map(|tool| tool.name).collect();
            return Answer { reply: Reply::text(format!("There is no tool \"{name}\". The tools are: {}.", known.join(", "))), is_error: true };
        };
        match (tool.run)(ws, arguments) {
            Ok(reply) => Answer { reply, is_error: false },
            Err(why) => Answer { reply: Reply::text(why), is_error: true },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hum_link::Fake;
    use serde_json::json;

    fn title(ws: &mut Workspace, arguments: &Value) -> Result<Reply, String> {
        let title = arguments["title"].as_str().ok_or("Give a title, as text.")?.to_owned();
        ws.edit("Title", |song| Ok(song.title = title))?;
        Ok(Reply::text(format!("The song is now called \"{}\".", ws.song().title)))
    }

    fn tool() -> Tool {
        Tool {
            name: "title_set",
            title: "Name the song",
            description: "Sets the title.".into(),
            schema: json!({"type": "object", "required": ["title"], "properties": {"title": {"type": "string"}}}),
            effect: Effect::Changes,
            idempotent: true,
            run: title,
        }
    }

    fn setup() -> (Toolbox, Workspace) {
        let mut toolbox = Toolbox::default();
        toolbox.add(tool());
        (toolbox, Workspace::new(Box::new(Fake::new())))
    }

    #[test]
    fn a_call_changes_the_song_as_one_step_and_answers_in_words() {
        let (toolbox, mut ws) = setup();
        let answer = toolbox.call(&mut ws, "title_set", &json!({"title": "Dub One"}));
        assert_eq!(answer, Answer { reply: Reply::text("The song is now called \"Dub One\"."), is_error: false });
        assert_eq!(ws.undo().as_deref(), Some("Title"));
        assert_eq!(ws.song().title, "");
    }

    #[test]
    fn a_refusal_is_an_answer_marked_as_an_error_and_changes_nothing() {
        let (toolbox, mut ws) = setup();
        let answer = toolbox.call(&mut ws, "title_set", &json!({"title": 5}));
        assert!(answer.is_error);
        assert_eq!(answer.reply.text, "Give a title, as text.");
        assert!(!ws.is_dirty());
    }

    #[test]
    fn an_unknown_tool_is_answered_with_the_names_that_exist() {
        let (toolbox, mut ws) = setup();
        let answer = toolbox.call(&mut ws, "title_get", &json!({}));
        assert!(answer.is_error);
        assert!(answer.reply.text.contains("title_set"), "{}", answer.reply.text);
    }

    #[test]
    fn adding_a_tool_of_a_known_name_replaces_it() {
        let (mut toolbox, _) = setup();
        toolbox.add(Tool { title: "Another", ..tool() });
        assert_eq!(toolbox.tools().len(), 1);
        assert_eq!(toolbox.tool("title_set").unwrap().title, "Another");
    }
}
