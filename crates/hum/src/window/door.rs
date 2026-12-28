//! The way in for assistants, open while the switch on the setup screen is on.

use crate::look::{look, LOOK};
use crate::remote::{self, Remote};
use hum_app::{App, Pump};
use hum_mcp::{Reply, Server, Table, Tool, Tools};
use hum_ops::Toolbox;
use hum_ui::Action;
use serde_json::Value;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Another Hum may have the place now and leave it later.
const AGAIN: Duration = Duration::from_secs(5);

pub struct Door {
    socket: Result<PathBuf, String>,
    toolbox: Toolbox,
    table: Table,
    server: Option<Server>,
    /// It could not be opened, which was said; not to be tried again before this.
    refused: Option<Instant>,
    /// The folders of the settings that sounds may come from, as last told. None before the first time.
    folders: Option<Vec<PathBuf>>,
}

impl Door {
    pub fn new(socket: Result<PathBuf, String>) -> Self {
        let toolbox = remote::toolbox();
        let table = remote::table(&toolbox);
        Self { socket, toolbox, table, server: None, refused: None, folders: None }
    }

    fn open(&mut self, app: &mut App) {
        if self.refused.is_some_and(|until| Instant::now() < until) {
            return;
        }
        match self.socket.clone().and_then(|socket| Server::open(&socket)) {
            Ok(server) => {
                self.server = Some(server);
                self.refused = None;
                app.act(Action::Say("Assistants may work on this song now.".into()));
            }
            Err(why) => {
                if self.refused.is_none() {
                    app.act(Action::Say(format!("Assistants cannot get in: {}.", why.trim_end_matches('.'))));
                }
                self.refused = Some(Instant::now() + AGAIN);
            }
        }
    }

    /// The folders that the user has chosen files in. Songs that are opened are followed to sounds there, and assistants may
    /// load sounds from there; neither goes anywhere else.
    fn tell_folders(&mut self, app: &mut App) {
        if self.folders.as_ref() != Some(&app.settings().folders) {
            let folders = app.settings().folders.clone();
            app.workspace().places.samples = folders.clone();
            self.folders = Some(folders);
        }
    }
}

impl Pump for Door {
    fn turn(&mut self, app: &mut App) -> bool {
        self.tell_folders(app);
        if !app.settings().assistants {
            if self.server.take().is_some() {
                app.act(Action::Say("The song is closed to assistants.".into()));
            }
            self.refused = None;
            return false;
        }
        if self.server.is_none() {
            self.open(app);
        }
        let Some(server) = &mut self.server else { return false };
        server.poll(&mut Guest { table: &self.table, toolbox: &self.toolbox, app }) > 0
    }
}

/// The tools over the open app. Those of the song work on its workspace, as everywhere.
struct Guest<'a> {
    table: &'a Table,
    toolbox: &'a Toolbox,
    app: &'a mut App,
}

impl Tools for Guest<'_> {
    fn list(&self) -> &[Tool] {
        &self.table.tools
    }

    fn instructions(&self) -> &str {
        &self.table.instructions
    }

    fn call(&mut self, name: &str, arguments: &Value) -> Reply {
        if name == LOOK {
            return look(self.app, arguments);
        }
        let before = self.app.workspace().revision();
        let reply = Remote { table: self.table, toolbox: self.toolbox, ws: self.app.workspace() }.call(name, arguments);
        // The user sees who did it, and that it can be taken back.
        let ws = self.app.workspace();
        if ws.revision() != before {
            let title = self.toolbox.tool(name).map_or(name, |tool| tool.title);
            let undo = if ws.undo_label().is_some() { "  (Ctrl+Z takes it back)" } else { "" };
            self.app.act(Action::Say(format!("Assistant: {title}{undo}")));
        }
        reply
    }
}

#[cfg(test)]
mod fence;

#[cfg(test)]
mod tests {
    use super::*;
    use hum_link::Fake;
    use hum_view_misc::Settings;
    use serde_json::json;

    fn app(assistants: bool) -> App {
        App::new(Box::new(Fake::new()), Settings { assistants, ..Settings::default() }, "/dev/null/none".into())
    }

    fn socket(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("hum-door-{}-{name}", std::process::id())).join("mcp.sock")
    }

    fn clear(socket: &std::path::Path) {
        std::fs::remove_dir_all(socket.parent().unwrap()).unwrap();
    }

    #[test]
    fn the_door_is_open_only_while_the_switch_is_on() {
        let socket = socket("switch");
        let (mut open, mut shut) = (app(true), app(false));
        let mut door = Door::new(Ok(socket.clone()));
        door.turn(&mut shut);
        assert!(!socket.exists());
        door.turn(&mut open);
        assert!(socket.exists());
        door.turn(&mut shut);
        assert!(!socket.exists());
        assert_eq!(shut.message(), Some("The song is closed to assistants."));
        clear(&socket);
    }

    #[test]
    fn a_place_that_is_taken_is_said_once() {
        let socket = socket("taken");
        let _other = Server::open(&socket).unwrap();
        let mut app = app(true);
        let mut door = Door::new(Ok(socket.clone()));
        door.turn(&mut app);
        assert!(app.message().unwrap().contains("Another Hum is already open to assistants"), "{:?}", app.message());
        app.act(Action::Say("Something else".into()));
        door.turn(&mut app);
        assert_eq!(app.message(), Some("Something else"));
        clear(&socket);
    }

    #[test]
    fn a_call_is_one_step_marked_as_a_tools_and_the_user_reads_of_it() {
        let mut app = app(true);
        let door = Door::new(Err("nowhere".into()));
        let mut guest = Guest { table: &door.table, toolbox: &door.toolbox, app: &mut app };
        let told = guest.call("song_set", &json!({"title": "Dub One"}));
        assert!(!told.is_error, "{}", told.text);
        assert!(guest.call("look", &json!({})).png.is_some());
        assert!(!guest.call("song_read", &json!({})).is_error);
        assert_eq!(app.workspace().song().title, "Dub One");
        let steps = app.workspace().undo_steps();
        assert_eq!((steps.len(), steps[0].by), (1, hum_ops::Hand::Tool));
        assert!(app.message().unwrap().starts_with("Assistant: "), "{:?}", app.message());
    }

    #[test]
    fn the_folders_that_are_used_are_known_without_assistants_too_for_the_songs_that_are_opened() {
        let folder = PathBuf::from("/some/drums");
        let settings = Settings { folders: vec![folder.clone()], assistants: false, ..Settings::default() };
        let mut app = App::new(Box::new(Fake::new()), settings, "/dev/null/none".into());
        Door::new(Err("nowhere".into())).turn(&mut app);
        assert_eq!(app.workspace().places.samples, [folder]);
    }

    #[test]
    fn assistants_load_sounds_from_the_folders_of_the_settings_only() {
        let folder = PathBuf::from("/some/drums");
        let settings = Settings { folders: vec![folder.clone()], assistants: true, ..Settings::default() };
        let mut app = App::new(Box::new(Fake::new()), settings, "/dev/null/none".into());
        Door::new(Err("nowhere".into())).turn(&mut app);
        assert_eq!(app.workspace().places.samples, [folder]);
    }
}
