use crate::{Action, Session, Which};
use hum_link::Link;
use hum_ops::{Deed, Workspace};
use hum_screen::Theme;
use hum_song::Song;
use std::sync::Arc;

/// What a view gets for the length of one call.
pub struct Ctx<'a> {
    /// The open song, its undo history and the engine.
    pub ws: &'a mut Workspace,
    pub session: &'a mut Session,
    pub theme: &'a Theme,
    /// What the view asks of the program; carried out after the call returns.
    pub actions: &'a mut Vec<Action>,
    /// Seconds since the program started. For blinking and fading, never for music.
    pub now: f64,
}

impl Ctx<'_> {
    pub fn song(&self) -> &Arc<Song> {
        self.ws.song()
    }

    pub fn link(&mut self) -> &mut dyn Link {
        self.ws.link()
    }

    pub fn act(&mut self, action: Action) {
        self.actions.push(action);
    }

    /// A line for the status bar.
    pub fn say(&mut self, text: impl Into<String>) {
        self.actions.push(Action::Say(text.into()));
    }

    pub fn show(&mut self, which: Which) {
        self.actions.push(Action::Show(which));
    }

    pub fn perform(&mut self, deed: Deed) {
        self.actions.push(Action::Do(deed));
    }

    /// Changes the song as one undo step under `label`. A refusal goes to the status bar, and None comes back.
    pub fn edit<T>(&mut self, label: &str, change: impl FnOnce(&mut Song) -> Result<T, String>) -> Option<T> {
        let result = self.ws.edit(label, change);
        self.heard(result)
    }

    /// Like [`edit`](Self::edit) for changes that come in a stream (a drag, digits typed into one cell): those
    /// that follow each other closely under one label are one undo step.
    pub fn edit_more<T>(&mut self, label: &str, change: impl FnOnce(&mut Song) -> Result<T, String>) -> Option<T> {
        let result = self.ws.edit_more(label, change);
        self.heard(result)
    }

    fn heard<T>(&mut self, result: Result<T, String>) -> Option<T> {
        match result {
            Ok(value) => Some(value),
            Err(why) => {
                self.say(why);
                None
            }
        }
    }
}
