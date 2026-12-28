//! The open song, its undo history and the engine that plays it.

use crate::measure::Memory;
use crate::pool::Places;
use hum_link::Link;
use hum_song::Song;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Steps kept for undo. Old songs share almost everything with the current one, so this is cheap.
const HISTORY: usize = 2000;
/// Edits under the same name closer together than this are one step: typing, dragging.
const TOGETHER: Duration = Duration::from_millis(700);

/// Who made a change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hand {
    /// Somebody at the screen.
    #[default]
    User,
    /// An assistant or a script, through a tool.
    Tool,
}

/// One step of the history: what was done, and the song before it.
#[derive(Clone)]
pub struct Step {
    pub label: String,
    pub by: Hand,
    /// The revision of the song before it.
    pub before: u64,
    song: Arc<Song>,
}

pub struct Workspace {
    song: Arc<Song>,
    undo: Vec<Step>,
    redo: Vec<Step>,
    link: Box<dyn Link>,
    /// The song file, once the song has one.
    pub path: Option<PathBuf>,
    /// The file that the song was read from, if it holds more than was understood and was not kept as it is yet.
    pub(crate) unknown_in: Option<PathBuf>,
    /// The folders for sounds and songs, as the program gave them.
    pub places: Places,
    /// Is told how far a tool is that renders, from 0 to 1, and gives it up by answering false. For a program with
    /// somebody before it: a tool may take a minute.
    pub watch: Option<Box<dyn FnMut(f32) -> bool>>,
    /// It has answered so. Stays until somebody takes it away: whoever has more calls waiting asks for it.
    pub gave_up: bool,
    /// The file of the song that a tool put aside last (see [`Places::rescue`]), until the program takes it to tell
    /// the user of it.
    pub rescued: Option<PathBuf>,
    /// What the tools have heard of its machines.
    pub(crate) memory: Memory,
    /// The song as it is on disk, to know whether there is something to save.
    saved: Arc<Song>,
    last_edit: Option<(Instant, bool)>,
    revision: u64,
    hand: Hand,
    /// Inside [`together`](Self::together): the step that all edits belong to, and whether it is there yet.
    group: Option<Group>,
}

struct Group {
    label: String,
    pushed: bool,
}

impl Workspace {
    /// An empty song, played by `link`.
    pub fn new(mut link: Box<dyn Link>) -> Self {
        let song = Arc::new(Song::new());
        link.set_song(&song);
        Self {
            saved: song.clone(),
            song,
            undo: Vec::new(),
            redo: Vec::new(),
            link,
            path: None,
            unknown_in: None,
            places: Places::default(),
            watch: None,
            gave_up: false,
            rescued: None,
            memory: Memory::default(),
            last_edit: None,
            revision: 1,
            hand: Hand::User,
            group: None,
        }
    }

    pub fn song(&self) -> &Arc<Song> {
        &self.song
    }

    /// A number that grows with every change of the song, whoever makes it; undo and redo are changes too. Two equal
    /// numbers mean that nothing happened in between.
    pub fn revision(&self) -> u64 {
        self.revision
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
    /// If the places of its boxes are the layout's own and it has other machines or cables now, the layout runs again
    /// within the same step.
    pub fn edit<T>(&mut self, label: &str, change: impl FnOnce(&mut Song) -> Result<T, String>) -> Result<T, String> {
        self.change(label, false, change)
    }

    /// Like [`edit`](Self::edit), for changes that come in a stream (a drag, digits typed into one cell): several
    /// in a row under the same label within a short time are one undo step.
    pub fn edit_more<T>(&mut self, label: &str, change: impl FnOnce(&mut Song) -> Result<T, String>) -> Result<T, String> {
        self.change(label, true, change)
    }

    /// Like [`edit`](Self::edit), for a change that has to ask the engine: for the words of a parameter's values, for
    /// what a plugin offers. The engine still has the song from before the change.
    pub fn edit_linked<T>(
        &mut self,
        label: &str,
        change: impl FnOnce(&mut Song, &mut dyn Link) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut next = (*self.song).clone();
        let result = change(&mut next, &mut *self.link)?;
        next.stay_tidy(&self.song);
        self.push_step(label);
        self.redo.clear();
        self.last_edit = None;
        self.take_over(Arc::new(next));
        Ok(result)
    }

    fn change<T>(&mut self, label: &str, more: bool, change: impl FnOnce(&mut Song) -> Result<T, String>) -> Result<T, String> {
        let mut next = (*self.song).clone();
        let result = change(&mut next)?;
        next.stay_tidy(&self.song);
        let now = Instant::now();
        let joins = more
            && self.group.is_none()
            && self.undo.last().is_some_and(|step| step.label == label && step.by == self.hand)
            && self.last_edit.is_some_and(|(at, was_more)| was_more && now.duration_since(at) < TOGETHER);
        if !joins {
            self.push_step(label);
        }
        self.redo.clear();
        self.last_edit = Some((now, more));
        self.take_over(Arc::new(next));
        Ok(result)
    }

    /// Remembers the song as it is now as the one before a step. Within a group only the first edit does.
    fn push_step(&mut self, label: &str) {
        let label = match &mut self.group {
            Some(group) if group.pushed => return,
            Some(group) => {
                group.pushed = true;
                group.label.clone()
            }
            None => label.to_owned(),
        };
        self.undo.push(Step { label, by: self.hand, before: self.revision, song: self.song.clone() });
        if self.undo.len() > HISTORY {
            self.undo.remove(0);
        }
    }

    fn take_over(&mut self, song: Arc<Song>) {
        self.song = song;
        self.revision += 1;
        self.link.set_song(&self.song);
    }

    /// Several edits as one: all that `work` does to the song is a single undo step under `label`, and if it fails
    /// the song, the history and the revision are as they were. A step that changed nothing leaves no trace either. A
    /// panic in `work` goes on to the caller, and leaves no more behind than an error.
    pub fn together<T>(&mut self, label: &str, work: impl FnOnce(&mut Self) -> Result<T, String>) -> Result<T, String> {
        let before = (self.song.clone(), self.revision);
        if self.group.is_some() {
            // Within another group: a failure takes back only this part.
            let result = catch_unwind(AssertUnwindSafe(|| work(self)));
            if !matches!(result, Ok(Ok(_))) && !Arc::ptr_eq(&self.song, &before.0) {
                self.take_over(before.0);
            }
            return result.unwrap_or_else(|panic| resume_unwind(panic));
        }
        let (redo, last_edit) = (self.redo.clone(), self.last_edit);
        self.group = Some(Group { label: label.to_owned(), pushed: false });
        let result = catch_unwind(AssertUnwindSafe(|| work(self)));
        let pushed = self.group.take().is_some_and(|group| group.pushed);
        self.last_edit = last_edit.filter(|_| result.is_err());
        let is_same = || *self.song == *before.0;
        if pushed && (!matches!(result, Ok(Ok(_))) || is_same()) {
            self.undo.pop();
            self.redo = redo;
            (self.song, self.revision) = before;
            self.link.set_song(&self.song);
        }
        result.unwrap_or_else(|panic| resume_unwind(panic))
    }

    /// The steps that `work` makes are marked as made through a tool. After a panic in it, which goes on to the caller, the
    /// next steps are again those of whoever made them before.
    pub fn by_tool<T>(&mut self, work: impl FnOnce(&mut Self) -> T) -> T {
        let (hand, last_edit, revision) = (std::mem::replace(&mut self.hand, Hand::Tool), self.last_edit, self.revision);
        let result = catch_unwind(AssertUnwindSafe(|| work(self)));
        self.hand = hand;
        result.unwrap_or_else(|panic| {
            self.last_edit = last_edit.filter(|_| self.revision == revision);
            resume_unwind(panic)
        })
    }

    /// Runs a call of an assistant: until `work` is done, files are read and written only where assistants may, which
    /// [`crate::pool`] tells. The program calls this at the door; no tool can.
    pub fn behind_fence<T>(&mut self, work: impl FnOnce(&mut Self) -> T) -> T {
        let before = std::mem::replace(&mut self.places.fenced, true);
        let result = work(self);
        self.places.fenced = before;
        result
    }

    /// For the renders of a tool: `work` is given the [`watch`](Self::watch).
    pub(crate) fn watched<T>(&mut self, work: impl FnOnce(&mut Self, &mut dyn FnMut(f32) -> bool) -> T) -> T {
        let mut watch = self.watch.take();
        let mut gave_up = false;
        let result = work(self, &mut |share| {
            let go_on = watch.as_mut().is_none_or(|watch| watch(share));
            gave_up |= !go_on;
            go_on
        });
        self.watch = watch;
        self.gave_up |= gave_up;
        result
    }

    /// Brings what the plugins hold (their state, their parameters' values and lists) into the song as one undo
    /// step: after a sound was chosen in a plugin's own window, or its parameter list changed. If the song has all of
    /// that already it is no step: a plugin may say again and again that something changed, and after an undo as well.
    pub fn capture(&mut self, label: &str) {
        let mut next = (*self.song).clone();
        self.link.capture(&mut next);
        if next == *self.song {
            return;
        }
        self.push_step(label);
        self.redo.clear();
        self.last_edit = None;
        self.take_over(Arc::new(next));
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
        self.redo.push(Step { song: self.song.clone(), before: self.revision, ..step.clone() });
        self.last_edit = None;
        self.take_over(step.song);
        Some(step.label)
    }

    pub fn redo(&mut self) -> Option<String> {
        let step = self.redo.pop()?;
        self.undo.push(Step { song: self.song.clone(), before: self.revision, ..step.clone() });
        self.last_edit = None;
        self.take_over(step.song);
        Some(step.label)
    }

    /// What undo and redo would take back or bring again.
    pub fn undo_label(&self) -> Option<&str> {
        self.undo.last().map(|step| step.label.as_str())
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|step| step.label.as_str())
    }

    /// The steps that can be taken back, the oldest first.
    pub fn undo_steps(&self) -> &[Step] {
        &self.undo
    }

    /// The steps that can be brought again; the next one is the last.
    pub fn redo_steps(&self) -> &[Step] {
        &self.redo
    }

    /// The song as it is and as undo and redo would make it, the newest first.
    pub(crate) fn songs(&self) -> impl Iterator<Item = &Song> {
        let steps = self.undo.iter().rev().chain(self.redo.iter().rev()).map(|step| &*step.song);
        std::iter::once(&*self.song).chain(steps)
    }

    /// Another song altogether (new, or read from a file): the history starts again.
    pub fn replace(&mut self, song: Song, path: Option<PathBuf>) {
        self.song = Arc::new(song);
        self.saved = self.song.clone();
        self.undo.clear();
        self.redo.clear();
        self.last_edit = None;
        self.path = path;
        self.unknown_in = None;
        self.revision += 1;
        self.link.set_song(&self.song);
    }

    /// Something changed since the song was read or written.
    pub fn is_dirty(&self) -> bool {
        !Arc::ptr_eq(&self.song, &self.saved)
    }

    /// Somebody at the screen has a part in what changed since then. Not so when all of it was done through tools.
    pub fn has_unsaved_of_user(&self) -> bool {
        // From the saved song on, forwards, or back to it if it was undone. Without a trace of it all steps count.
        let since = |steps: &[Step]| steps.iter().rposition(|step| Arc::ptr_eq(&step.song, &self.saved));
        let steps = match (since(&self.undo), since(&self.redo)) {
            (Some(at), _) => &self.undo[at..],
            (None, Some(at)) => &self.redo[at..],
            (None, None) => &self.undo[..],
        };
        self.is_dirty() && steps.iter().any(|step| step.by == Hand::User)
    }

    /// The song as it is now is what the file holds.
    pub fn mark_saved(&mut self) {
        self.saved = self.song.clone();
    }

    /// The file that whatever is written for the song goes next to: the one it is going to have, or the one it has.
    pub fn file(&self) -> Option<&Path> {
        self.places.home.as_deref().or(self.path.as_deref())
    }

    /// Where the song's samples and recordings live: the folder of its file.
    pub fn folder(&self) -> Option<&Path> {
        self.path.as_deref().and_then(Path::parent)
    }
}

#[cfg(test)]
mod tests;
