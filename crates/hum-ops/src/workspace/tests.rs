//! Steps, undo and redo, and who made them.

use super::*;
use hum_link::Fake;

fn workspace() -> Workspace {
    Workspace::new(Box::new(Fake::new()))
}

/// The next capture finds this state in one of the machines.
fn plugin_has(ws: &mut Workspace, state: u8) {
    let machine = ws.song().master_id();
    let fake = ws.link().as_any().downcast_mut::<Fake>().unwrap();
    fake.states.insert(machine, hum_song::Blob::from_bytes(vec![state]));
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
    plugin_has(&mut ws, 1);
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
    plugin_has(&mut ws, 1);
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
        plugin_has(ws, 1);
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

#[test]
fn a_capture_that_finds_nothing_new_is_no_step_and_leaves_what_could_be_brought_again() {
    let mut ws = workspace();
    ws.edit("Title", |song| Ok(song.title = "One".into())).unwrap();
    ws.undo();
    let revision = ws.revision();
    ws.capture("Sound");
    assert_eq!((ws.undo_label(), ws.redo_label(), ws.revision()), (None, Some("Title"), revision));
}

/// What `work` panics with, as the caller of a tool catches it.
fn panics(work: impl FnOnce()) -> &'static str {
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work));
    caught.unwrap_err().downcast_ref::<&str>().copied().unwrap()
}

#[test]
fn a_tool_that_panics_leaves_the_next_edits_to_the_user() {
    let mut ws = workspace();
    ws.edit_more("Title", |song| Ok(song.title = "One".into())).unwrap();
    let why = panics(|| {
        ws.by_tool(|ws| {
            ws.by_tool(|ws| ws.settle());
            assert_eq!(ws.hand, Hand::Tool, "the inner one gives back the outer hand");
            panic!("broken")
        })
    });
    assert_eq!(why, "broken", "whoever catches it hears why");
    ws.edit_more("Title", |song| Ok(song.title = "Two".into())).unwrap();
    assert_eq!(ws.undo_steps().iter().map(|step| step.by).collect::<Vec<_>>(), [Hand::User], "one stream, by one hand");
}

#[test]
fn edits_made_together_that_panic_leave_song_history_and_revision_as_they_were() {
    let mut ws = workspace();
    ws.edit("Title", |song| Ok(song.title = "One".into())).unwrap();
    ws.undo();
    let (song, revision) = (ws.song().clone(), ws.revision());
    panics(|| {
        let both = |ws: &mut Workspace| {
            ws.edit("Author", |song| Ok(song.author = "Me".into()))?;
            ws.together("Inner", |ws| ws.edit("Title", |_| -> Result<(), String> { panic!("broken") }))
        };
        ws.by_tool(|ws| ws.together("Both", both)).unwrap()
    });
    assert!(Arc::ptr_eq(ws.song(), &song));
    assert_eq!((ws.revision(), ws.undo_label(), ws.redo_label()), (revision, None, Some("Title")));
    let fake = ws.link().as_any().downcast_mut::<Fake>().unwrap();
    assert_eq!(fake.song.as_deref(), Some(&*song), "the engine plays the old song again");
    ws.edit("One", |song| Ok(song.lpb = 6)).unwrap();
    ws.edit("Two", |song| Ok(song.lpb = 8)).unwrap();
    assert_eq!(ws.undo_steps().len(), 2, "the group is over");
}
