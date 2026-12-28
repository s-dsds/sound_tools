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
    /// the song, the history and the revision are as they were. A step that changed nothing leaves no trace either.
    pub fn together<T>(&mut self, label: &str, work: impl FnOnce(&mut Self) -> Result<T, String>) -> Result<T, String> {
        let before = (self.song.clone(), self.revision);
        if self.group.is_some() {
            // Within another group: a failure takes back only this part.
            let result = work(self);
            if result.is_err() && !Arc::ptr_eq(&self.song, &before.0) {
                self.take_over(before.0);
            }
            return result;
        }
        let redo = self.redo.clone();
        self.group = Some(Group { label: label.to_owned(), pushed: false });
        let result = work(self);
        let pushed = self.group.take().is_some_and(|group| group.pushed);
        self.last_edit = None;
        let is_same = || *self.song == *before.0;
        if pushed && (result.is_err() || is_same()) {
            self.undo.pop();
            self.redo = redo;
            self.song = before.0;
            self.link.set_song(&self.song);
            self.revision = before.1;
        }
        result
    }

    /// The steps that `work` makes are marked as made through a tool.
    pub fn by_tool<T>(&mut self, work: impl FnOnce(&mut Self) -> T) -> T {
        let hand = std::mem::replace(&mut self.hand, Hand::Tool);
        let result = work(self);
        self.hand = hand;
        result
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
    /// step: after a sound was chosen in a plugin's own window, or its parameter list changed.
    pub fn capture(&mut self, label: &str) {
        let mut next = (*self.song).clone();
        self.link.capture(&mut next);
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

    /// Adds a tape that sounds.
    fn add(ws: &mut Workspace) -> (i32, i32) {
        let add = |song: &mut Song| {
            let id = song.add_machine("", hum_song::MachineKind::Tape, (500, 500))?;
            song.connect_audio(id, song.master_id())?;
            Ok(id)
        };
        let id = ws.edit("Add", add).unwrap();
        ws.song().machine(id).unwrap().place
    }

    #[test]
    fn an_edit_that_adds_or_removes_machines_lays_a_tidy_song_out_within_its_own_step() {
        let mut ws = workspace();
        let (first, second) = (add(&mut ws), add(&mut ws));
        assert!(first.0 < 0 && second.0 == first.0 && second.1 != 500, "{first:?} {second:?}");
        assert_eq!(ws.undo_steps().len(), 2);
        let tape = ws.song().machines[2].id;
        ws.edit_linked("Remove", |song, _| Ok(song.remove_machine(tape)?)).unwrap();
        assert_eq!(ws.song().machines[1].place, first, "as before there was a second");
        ws.undo();
        assert_eq!(ws.song().machines[2].place, second);
    }

    #[test]
    fn a_song_that_somebody_laid_out_by_hand_keeps_its_places_until_it_is_tidied() {
        let mut ws = workspace();
        add(&mut ws);
        let master = ws.song().master_id();
        ws.edit("Move", |song| Ok(song.move_machine(master, (9, 9))?)).unwrap();
        let before: Vec<_> = ws.song().machines.iter().map(|machine| machine.place).collect();
        assert_eq!(add(&mut ws), (500, 500));
        assert!(ws.song().machines.iter().zip(before).all(|(machine, place)| machine.place == place));
        crate::perform(&mut ws, crate::Deed::Tidy, &mut |_| true).unwrap();
        assert!(ws.song().tidy && ws.song().machines[2].place.0 < 0);
        assert_eq!(ws.undo().as_deref(), Some("Put the boxes in order"));
        assert_eq!((ws.song().tidy, ws.song().machines[2].place), (false, (500, 500)));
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

    #[test]
    fn the_revision_grows_with_every_change_and_stays_after_one_that_failed() {
        let mut ws = workspace();
        let start = ws.revision();
        ws.edit("Title", |song| Ok(song.title = "One".into())).unwrap();
        assert_eq!(ws.revision(), start + 1);
        _ = ws.edit("Broken", |_| Err::<(), _>("no".into()));
        assert_eq!(ws.revision(), start + 1);
        ws.undo();
        ws.redo();
        ws.capture("Sound");
        assert_eq!(ws.revision(), start + 4, "undo, redo and a captured sound are changes");
        ws.capture_quietly();
        assert_eq!(ws.revision(), start + 4);
        ws.replace(Song::new(), None);
        assert_eq!(ws.revision(), start + 5);
    }

    #[test]
    fn edits_made_together_are_one_step() {
        let mut ws = workspace();
        ws.together("Both", |ws| {
            ws.edit("Title", |song| Ok(song.title = "One".into()))?;
            ws.edit("Author", |song| Ok(song.author = "Me".into()))
        })
        .unwrap();
        assert_eq!(ws.undo_steps().len(), 1);
        assert_eq!(ws.undo().as_deref(), Some("Both"));
        assert_eq!((ws.song().title.as_str(), ws.song().author.as_str()), ("", ""));
        ws.edit("Title", |song| Ok(song.title = "Two".into())).unwrap();
        assert_eq!(ws.undo_label(), Some("Title"), "the group is over");
    }

    #[test]
    fn edits_made_together_that_fail_leave_song_history_and_revision_as_they_were() {
        let mut ws = workspace();
        ws.edit("Title", |song| Ok(song.title = "One".into())).unwrap();
        ws.undo();
        let (song, revision) = (ws.song().clone(), ws.revision());
        let failed = ws.together("Both", |ws| {
            ws.edit("Author", |song| Ok(song.author = "Me".into()))?;
            ws.capture("Sound");
            Err::<(), _>("no".to_owned())
        });
        assert!(failed.is_err());
        assert!(Arc::ptr_eq(ws.song(), &song));
        assert_eq!((ws.revision(), ws.undo_label(), ws.redo_label()), (revision, None, Some("Title")));
        let fake = ws.link().as_any().downcast_mut::<Fake>().unwrap();
        assert_eq!(fake.song.as_deref(), Some(&*song), "the engine plays the old song again");
    }

    #[test]
    fn edits_made_together_that_change_nothing_in_the_end_leave_no_step() {
        let mut ws = workspace();
        let revision = ws.revision();
        ws.together("Same", |ws| ws.edit("Title", |song| Ok(song.title = String::new()))).unwrap();
        assert_eq!((ws.undo_label(), ws.revision()), (None, revision));
    }

    #[test]
    fn a_group_within_a_group_that_fails_takes_back_only_its_own_part() {
        let mut ws = workspace();
        ws.together("Outer", |ws| {
            ws.edit("Title", |song| Ok(song.title = "One".into()))?;
            _ = ws.together("Inner", |ws| {
                ws.edit("Title", |song| Ok(song.title = "Two".into()))?;
                Err::<(), _>("no".to_owned())
            });
            Ok(())
        })
        .unwrap();
        assert_eq!(ws.song().title, "One");
        ws.undo();
        assert_eq!(ws.song().title, "");
    }

    #[test]
    fn a_step_tells_whether_a_tool_made_it_and_keeps_that_through_undo_and_redo() {
        let mut ws = workspace();
        ws.edit("Title", |song| Ok(song.title = "One".into())).unwrap();
        ws.by_tool(|ws| ws.edit("Author", |song| Ok(song.author = "Me".into()))).unwrap();
        let hands = |ws: &Workspace| ws.undo_steps().iter().map(|step| step.by).collect::<Vec<_>>();
        assert_eq!(hands(&ws), [Hand::User, Hand::Tool]);
        ws.undo();
        ws.undo();
        ws.redo();
        ws.redo();
        assert_eq!(hands(&ws), [Hand::User, Hand::Tool]);
        ws.edit("Title", |song| Ok(song.title = "Two".into())).unwrap();
        assert_eq!(hands(&ws).last(), Some(&Hand::User));
    }
}
