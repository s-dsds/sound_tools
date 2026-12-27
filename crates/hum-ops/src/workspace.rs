//! The open song, its undo history and the engine that plays it.

use crate::measure::Memory;
use crate::pool::Places;
use hum_link::Link;
use hum_song::Song;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Steps kept for undo. Old songs share almost everything with the current one, so this is cheap.
const HISTORY: usize = 2000;
/// Edits under the same name closer together than this are one step: typing, dragging.
const TOGETHER: Duration = Duration::from_millis(700);

/// One step of the history: what was done, and the song before it.
#[derive(Clone)]
pub struct Step {
    pub label: String,
    song: Arc<Song>,
}

pub struct Workspace {
    song: Arc<Song>,
    undo: Vec<Step>,
    redo: Vec<Step>,
    link: Box<dyn Link>,
    /// The song file, once the song has one.
    pub path: Option<PathBuf>,
    /// The folders for sounds and songs, as the program gave them.
    pub places: Places,
    /// What the tools have heard of its machines.
    pub(crate) memory: Memory,
    /// The song as it is on disk, to know whether there is something to save.
    saved: Arc<Song>,
    last_edit: Option<(Instant, bool)>,
}

impl Workspace {
    /// An empty song, played by `link`.
    pub fn new(mut link: Box<dyn Link>) -> Self {
        let song = Arc::new(Song::new());
        link.set_song(&song);
        Self { saved: song.clone(), song, undo: Vec::new(), redo: Vec::new(), link, path: None, places: Places::default(), memory: Memory::default(), last_edit: None }
    }

    pub fn song(&self) -> &Arc<Song> {
        &self.song
    }

    pub fn link(&mut self) -> &mut dyn Link {
        &mut *self.link
    }

    /// The song and the engine at once, for code that reads one while it talks to the other.
    pub fn parts(&mut self) -> (&Arc<Song>, &mut dyn Link) {
        (&self.song, &mut *self.link)
    }

    /// Changes the song. `change` gets a copy; if it returns an error the copy is thrown away and nothing happened.
    /// Otherwise the copy becomes the song, the old one becomes an undo step under `label`, and the engine is told.
    pub fn edit<T>(&mut self, label: &str, change: impl FnOnce(&mut Song) -> Result<T, String>) -> Result<T, String> {
        self.change(label, false, change)
    }

    /// Like [`edit`](Self::edit), for changes that come in a stream (a drag, digits typed into one cell): several
    /// in a row under the same label within a short time are one undo step.
    pub fn edit_more<T>(&mut self, label: &str, change: impl FnOnce(&mut Song) -> Result<T, String>) -> Result<T, String> {
        self.change(label, true, change)
    }

    fn change<T>(&mut self, label: &str, more: bool, change: impl FnOnce(&mut Song) -> Result<T, String>) -> Result<T, String> {
        let mut next = (*self.song).clone();
        let result = change(&mut next)?;
        let now = Instant::now();
        let joins = more
            && self.undo.last().is_some_and(|step| step.label == label)
            && self.last_edit.is_some_and(|(at, was_more)| was_more && now.duration_since(at) < TOGETHER);
        if !joins {
            self.undo.push(Step { label: label.to_owned(), song: self.song.clone() });
            if self.undo.len() > HISTORY {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
        self.last_edit = Some((now, more));
        self.song = Arc::new(next);
        self.link.set_song(&self.song);
        Ok(result)
    }

    /// Brings what the plugins hold (their state, their parameters' values and lists) into the song as one undo
    /// step: after a sound was chosen in a plugin's own window, or its parameter list changed.
    pub fn capture(&mut self, label: &str) {
        let mut next = (*self.song).clone();
        self.link.capture(&mut next);
        self.undo.push(Step { label: label.to_owned(), song: self.song.clone() });
        if self.undo.len() > HISTORY {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.last_edit = None;
        self.song = Arc::new(next);
        self.link.set_song(&self.song);
    }

    /// The same without an undo step, and without telling the engine (it is where the news came from): before
    /// the song is saved or rendered, so that the file holds what one hears.
    pub fn capture_quietly(&mut self) {
        let was_saved = Arc::ptr_eq(&self.song, &self.saved);
        let mut next = (*self.song).clone();
        self.link.capture(&mut next);
        self.song = Arc::new(next);
        if was_saved {
            self.saved = self.song.clone();
        }
    }

    /// Ends a stream of [`edit_more`](Self::edit_more): the next one starts a new step.
    pub fn settle(&mut self) {
        self.last_edit = None;
    }

    /// Takes back the last step. Gives its label.
    pub fn undo(&mut self) -> Option<String> {
        let step = self.undo.pop()?;
        self.redo.push(Step { label: step.label.clone(), song: std::mem::replace(&mut self.song, step.song) });
        self.last_edit = None;
        self.link.set_song(&self.song);
        Some(step.label)
    }

    pub fn redo(&mut self) -> Option<String> {
        let step = self.redo.pop()?;
        self.undo.push(Step { label: step.label.clone(), song: std::mem::replace(&mut self.song, step.song) });
        self.last_edit = None;
        self.link.set_song(&self.song);
        Some(step.label)
    }

    /// What undo and redo would take back or bring again.
    pub fn undo_label(&self) -> Option<&str> {
        self.undo.last().map(|step| step.label.as_str())
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|step| step.label.as_str())
    }

    /// Another song altogether (new, or read from a file): the history starts again.
    pub fn replace(&mut self, song: Song, path: Option<PathBuf>) {
        self.song = Arc::new(song);
        self.saved = self.song.clone();
        self.undo.clear();
        self.redo.clear();
        self.last_edit = None;
        self.path = path;
        self.link.set_song(&self.song);
    }

    /// Something changed since the song was read or written.
    pub fn is_dirty(&self) -> bool {
        !Arc::ptr_eq(&self.song, &self.saved)
    }

    /// The song as it is now is what the file holds.
    pub fn mark_saved(&mut self) {
        self.saved = self.song.clone();
    }

    /// Where the song's samples and recordings live: the folder of its file.
    pub fn folder(&self) -> Option<&Path> {
        self.path.as_deref().and_then(Path::parent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hum_link::Fake;

    fn workspace() -> Workspace {
        Workspace::new(Box::new(Fake::new()))
    }

    #[test]
    fn an_edit_can_be_taken_back_and_brought_again() {
        let mut ws = workspace();
        ws.edit("Title", |song| Ok(song.title = "One".into())).unwrap();
        assert_eq!(ws.song().title, "One");
        assert_eq!(ws.undo().as_deref(), Some("Title"));
        assert_eq!(ws.song().title, "");
        assert_eq!(ws.redo().as_deref(), Some("Title"));
        assert_eq!(ws.song().title, "One");
    }

    #[test]
    fn an_edit_that_fails_changes_nothing_and_leaves_no_step() {
        let mut ws = workspace();
        let failed: Result<(), String> = ws.edit("Broken", |song| {
            song.title = "Half done".into();
            Err("no".into())
        });
        assert_eq!(failed, Err("no".to_owned()));
        assert_eq!(ws.song().title, "");
        assert_eq!(ws.undo(), None);
        assert!(!ws.is_dirty());
    }

    #[test]
    fn a_new_edit_forgets_what_could_be_brought_again() {
        let mut ws = workspace();
        ws.edit("One", |song| Ok(song.title = "One".into())).unwrap();
        ws.undo();
        ws.edit("Two", |song| Ok(song.title = "Two".into())).unwrap();
        assert_eq!(ws.redo(), None);
    }

    #[test]
    fn a_stream_of_edits_under_one_name_is_one_step() {
        let mut ws = workspace();
        for lpb in 5..9 {
            ws.edit_more("Rows per beat", |song| Ok(song.lpb = lpb)).unwrap();
        }
        assert_eq!(ws.song().lpb, 8);
        ws.undo();
        assert_eq!(ws.song().lpb, 4, "all four went back at once");
        assert_eq!(ws.undo(), None);
    }

    #[test]
    fn a_settled_stream_starts_a_new_step() {
        let mut ws = workspace();
        ws.edit_more("Rows per beat", |song| Ok(song.lpb = 6)).unwrap();
        ws.settle();
        ws.edit_more("Rows per beat", |song| Ok(song.lpb = 8)).unwrap();
        ws.undo();
        assert_eq!(ws.song().lpb, 6);
    }

    #[test]
    fn the_song_is_dirty_until_it_is_marked_saved() {
        let mut ws = workspace();
        assert!(!ws.is_dirty());
        ws.edit("Title", |song| Ok(song.title = "One".into())).unwrap();
        assert!(ws.is_dirty());
        ws.mark_saved();
        assert!(!ws.is_dirty());
        ws.undo();
        assert!(ws.is_dirty(), "the file now holds something else than the song");
    }

    #[test]
    fn capturing_the_plugins_is_a_step_that_can_be_taken_back() {
        let mut ws = workspace();
        ws.edit("Title", |song| Ok(song.title = "One".into())).unwrap();
        ws.capture("Sound chosen");
        assert_eq!(ws.undo_label(), Some("Sound chosen"));
        ws.undo();
        assert_eq!(ws.undo_label(), Some("Title"));
        assert_eq!(ws.song().title, "One");
    }

    #[test]
    fn capturing_quietly_leaves_no_step_and_a_saved_song_stays_saved() {
        let mut ws = workspace();
        ws.capture_quietly();
        assert_eq!(ws.undo_label(), None);
        assert!(!ws.is_dirty(), "nothing was edited: what the plugins hold is what the file holds");
        ws.edit("Title", |song| Ok(song.title = "One".into())).unwrap();
        ws.capture_quietly();
        assert!(ws.is_dirty());
        assert_eq!(ws.undo_label(), Some("Title"));
    }

    #[test]
    fn an_edit_shares_what_it_did_not_touch() {
        let mut ws = workspace();
        let before = ws.song().clone();
        ws.edit("Title", |song| Ok(song.title = "One".into())).unwrap();
        assert!(Arc::ptr_eq(&before.machines[0], &ws.song().machines[0]));
    }
}
