//! What a view asks for is carried out: in order, and each request as the deed it stands for.

mod common;

use common::{pattern, put, Rig};
use hum_link::Point;
use hum_ops::{Deed, RenderWhat};
use hum_screen::input::{Key, KeyEvent, Mods};
use hum_screen::{Font, Screen, Theme};
use hum_song::{LaneId, MachineId, PatternId, SampleId};
use hum_ui::{Action, FileRequest, Look, Which};

fn chosen(request: FileRequest, path: &str) -> Action {
    Action::Chosen { request, path: path.into(), raw: None }
}

#[test]
fn actions_are_carried_out_in_the_order_they_were_asked_for() {
    let mut rig = Rig::new("order");
    let machines = put(&mut rig.app, Which::Machines, "Machines");
    rig.view_asks(vec![
        Action::Say("First".into()),
        Action::Do(Deed::RecordStart(Point::Master)),
        Action::Show(Which::Machines),
        Action::Say("Last".into()),
    ]);
    assert_eq!(rig.probe.calls(), ["key Enter", "leave"]);
    assert_eq!(machines.calls(), ["enter"]);
    assert_eq!(rig.deeds(), ["record"]);
    assert_eq!(rig.app.message(), Some("Last"));
}

#[test]
fn back_leads_to_the_screen_before() {
    let mut rig = Rig::new("back");
    rig.press(Key::F4);
    rig.press(Key::F2);
    rig.view_asks(vec![Action::Back]);
    assert_eq!(rig.app.in_front(), Which::Machines);
    rig.press(Key::F2);
    rig.press(Key::F3);
    rig.press(Key::F2);
    rig.view_asks(vec![Action::Back, Action::Back]);
    assert_eq!(rig.app.in_front(), Which::Machines, "from the samples on to the one before them");
}

#[test]
fn back_never_leads_to_a_list_of_files_that_was_left() {
    let mut rig = Rig::new("back-files");
    rig.press(Key::F4);
    rig.press(Key::F9);
    rig.press(Key::F2);
    rig.view_asks(vec![Action::Back]);
    assert_eq!(rig.app.in_front(), Which::Machines);
}

#[test]
fn a_screen_knows_whether_one_comes_back_to_it_or_asks_for_it() {
    let mut rig = Rig::new("come-back");
    rig.press(Key::F9);
    rig.press(Key::Esc);
    rig.press(Key::Esc);
    assert_eq!(rig.app.in_front(), Which::Pattern);
    assert!(rig.probe.calls().contains(&"come back".to_owned()));
    rig.press(Key::F9);
    rig.press(Key::F4);
    rig.press(Key::F2);
    let calls = rig.probe.calls();
    assert!(calls.contains(&"enter".to_owned()) && !calls.contains(&"come back".to_owned()), "{calls:?}");
}

#[test]
fn help_on_the_files_screen_leads_back_to_it() {
    let mut rig = Rig::new("help-files");
    rig.press(Key::F10);
    rig.press(Key::F1);
    rig.press(Key::F1);
    rig.press(Key::F1);
    assert_eq!(rig.app.in_front(), Which::Files);
}

#[test]
fn asking_for_a_file_shows_the_files_screen_and_a_choice_leads_back() {
    let mut rig = Rig::new("ask");
    rig.view_asks(vec![Action::Ask(FileRequest::ImportSound { raw: false, replace: None, place: None })]);
    assert_eq!(rig.app.in_front(), Which::Files);
    let files = put(&mut rig.app, Which::Files, "Files");
    files.then(|ctx| ctx.act(chosen(FileRequest::ImportSound { raw: false, replace: None, place: None }, "/kick.wav")));
    rig.press(Key::Enter);
    assert_eq!(rig.app.in_front(), Which::Pattern);
    rig.rest();
    assert_eq!(rig.deeds(), ["import /kick.wav raw false replace None place None"]);
}

#[test]
fn a_new_song_is_saved_beside_the_last_one_and_not_among_the_sounds() {
    let mut rig = Rig::new("beside");
    let (songs, sounds) = (common::folder("beside-songs"), common::folder("beside-sounds"));
    rig.view_asks(vec![chosen(FileRequest::OpenSong, songs.join("dub.hum").to_str().unwrap())]);
    rig.rest();
    rig.view_asks(vec![Action::Ask(FileRequest::ImportSound { raw: false, replace: None, place: None })]);
    rig.text();
    rig.press_with(Mods::CTRL, Key::Char('l'));
    sounds.to_str().unwrap().chars().for_each(|letter| rig.app.key(&KeyEvent::typed(letter)));
    rig.press(Key::Enter);
    assert!(rig.text().contains("beside-sounds"));
    rig.press(Key::F2);
    rig.view_asks(vec![Action::Do(Deed::NewSong)]);
    rig.rest();
    rig.press(Key::F10);
    let text = rig.text();
    assert!(text.contains("Save the song") && text.contains("beside-songs") && !text.contains("beside-sounds"), "{text}");
}

#[test]
fn each_request_becomes_its_deed() {
    let mut rig = Rig::new("deeds");
    let place = Some((LaneId(4), 8.0));
    let import = FileRequest::ImportSound { raw: true, replace: Some(SampleId(3)), place };
    let export = FileRequest::ExportSound { sample: SampleId(3), frames: Some(10..20) };
    let render = FileRequest::RenderFile { what: RenderWhat::Pattern(PatternId(1)), point: Point::Master, tail: 2.0 };
    let expected = [
        (FileRequest::OpenSong, "open /a.hum"),
        (FileRequest::SaveSong, "save /a.hum"),
        (import, "import /a.hum raw false replace Some(SampleId(3)) place Some((LaneId(4), 8.0))"),
        (export, "export 3 Some(10..20) /a.hum"),
        (render, "render Pattern(PatternId(1)) Master File(\"/a.hum\") 2"),
    ];
    for (request, deed) in expected {
        rig.view_asks(vec![chosen(request, "/a.hum")]);
        rig.rest();
        assert_eq!(rig.deeds(), [deed]);
    }
}

#[test]
fn a_long_deed_waits_for_a_frame_that_says_so() {
    let mut rig = Rig::new("working");
    let render = Deed::Render {
        what: RenderWhat::Song,
        point: Point::Master,
        to: hum_ops::RenderTo::Sample("Loop".into()),
        tail: 0.0,
    };
    rig.view_asks(vec![Action::Do(render), Action::Show(Which::Samples)]);
    assert_eq!(rig.app.message(), Some("Working..."));
    assert_eq!(rig.deeds(), Vec::<String>::new());
    assert!(rig.app.tick(0.1), "there is something to draw first");
    assert_eq!(rig.deeds(), Vec::<String>::new());
    assert!(rig.text().contains("Working..."));
    assert_eq!(rig.app.in_front(), Which::Pattern, "what comes after the deed waits for it");
    rig.app.tick(0.2);
    assert_eq!(rig.deeds().len(), 1);
    assert_eq!((rig.app.message(), rig.app.in_front()), (Some("Done."), Which::Samples));
}

#[test]
fn a_long_deed_is_done_even_if_nobody_draws() {
    let mut rig = Rig::new("headless");
    rig.view_asks(vec![Action::Do(Deed::ToSampler(SampleId(1)))]);
    rig.app.tick(0.1);
    rig.app.tick(0.2);
    assert_eq!(rig.deeds(), ["slices 1"]);
}

#[test]
fn progress_can_be_watched_and_a_long_deed_given_up() {
    let mut rig = Rig::new("progress");
    rig.view_asks(vec![Action::Do(Deed::ToSampler(SampleId(1)))]);
    rig.app.tick(0.1);
    let mut heard = Vec::new();
    rig.app.tick_with(0.2, &mut |done| {
        heard.push(done);
        false
    });
    assert_eq!((heard, rig.app.message()), (vec![0.5], Some("Given up.")));
}

#[test]
fn what_becomes_of_long_work_stays_to_be_read_however_long_it_took() {
    let mut rig = Rig::new("minutes");
    rig.view_asks(vec![Action::Do(Deed::ToSampler(SampleId(1)))]);
    rig.app.tick(0.1);
    rig.app.tick(0.2);
    // Three minutes went by in there.
    rig.app.tick(180.2);
    assert!(rig.text().contains("Done."));
    rig.app.tick(190.0);
    assert!(rig.text().contains("Done."));
    rig.app.tick(196.0);
    assert!(!rig.text().contains("Done."), "but not for ever");
}

#[test]
fn a_deed_that_fails_says_why_and_one_that_panics_does_too() {
    let mut rig = Rig::new("failing");
    rig.touch("One");
    rig.view_asks(vec![chosen(FileRequest::SaveSong, "/full disk")]);
    rig.rest();
    assert_eq!(rig.app.message(), Some("The disk is full."));
    rig.view_asks(vec![Action::Do(Deed::RecordStop)]);
    assert_eq!(rig.app.message(), Some("That went wrong: the recorder is gone"));
    assert_eq!(rig.title(), "One");
}

#[test]
fn a_change_of_the_look_is_seen_in_the_next_frame() {
    let mut rig = Rig::new("look");
    rig.view_asks(vec![Action::SetLook(Look { theme: "slate", scale: 9, font: Font::Dense })]);
    assert_eq!(rig.app.look(), Look { theme: "slate", scale: 4, font: Font::Dense });
    let mut screen = Screen::new(800, 480);
    rig.app.draw(&mut screen);
    assert_eq!(screen.rows(), 60);
    assert_eq!(rig.probe.seen().area.unwrap().rows, 58);
    assert_eq!(screen.get(799, 470), Some(Theme::SLATE.background));
    rig.view_asks(vec![Action::SetLook(Look { theme: "no such", scale: 0, font: Font::Tall })]);
    assert_eq!(rig.app.look(), Look { theme: "slate", scale: 1, font: Font::Tall });
}

#[test]
fn the_session_is_settled_after_a_view_and_after_a_deed() {
    let mut rig = Rig::new("settle");
    rig.view_does(|ctx| {
        ctx.edit("Patterns", |song| Ok(song.patterns.extend([pattern(1), pattern(2)])));
        ctx.session.pattern = Some(PatternId(2));
    });
    assert_eq!(rig.app.session().pattern, Some(PatternId(2)));
    rig.view_does(|ctx| {
        ctx.edit("Delete", |song| Ok(song.patterns.truncate(1)));
    });
    assert_eq!(rig.app.session().pattern, Some(PatternId(1)));
    rig.app.workspace().mark_saved();
    rig.view_asks(vec![Action::Do(Deed::NewSong)]);
    assert_eq!(rig.app.session().pattern, None);
}

#[test]
fn screens_that_show_each_other_for_ever_do_not_hang_the_program() {
    let mut rig = Rig::new("ping-pong");
    let samples = put(&mut rig.app, Which::Samples, "Samples");
    samples.seen().at_enter = Some(|ctx| ctx.show(Which::Pattern));
    rig.probe.seen().at_enter = Some(|ctx| ctx.show(Which::Samples));
    rig.press(Key::F3);
    rig.probe.seen().at_enter = None;
    rig.rest();
    assert_eq!(rig.app.in_front(), Which::Pattern);
}

fn numbered(number: u8, machine: u32) -> hum_song::Instrument {
    hum_song::Instrument { number, name: String::new(), machine: MachineId(machine), transpose: 0, offset_param: None, z_param: None }
}

/// In the place of the deeds: one that adds a sample, a sampler with a number and a pattern.
fn makes_things(ws: &mut hum_ops::Workspace, deed: Deed) -> Result<String, String> {
    ws.edit("Make", |song| {
        match deed {
            Deed::RecordStop => _ = song.add_sample("Take", "take.wav", 100, 48_000, 2)?,
            Deed::ToSampler(_) => {
                song.machines.push(common::machine(40, "Break"));
                song.instruments.push(numbered(2, 40));
            }
            Deed::SlicesToPattern(_) => _ = song.add_pattern("Break slices", 16, &[])?,
            _ => {}
        }
        Ok(())
    })?;
    Ok("Made.".into())
}

#[test]
fn what_a_deed_made_is_in_hand_afterwards() {
    let mut rig = Rig::new("made");
    rig.app.set_perform(Box::new(|ws, deed, _| makes_things(ws, deed)));
    rig.view_does(|ctx| {
        ctx.edit("Before", |song| {
            song.add_sample("Old", "old.wav", 100, 48_000, 2)?;
            song.machines.push(common::machine(30, "Bass"));
            song.instruments.push(numbered(1, 30));
            song.patterns.push(pattern(1));
            Ok(())
        });
    });
    let old = rig.app.session().clone();
    assert_eq!((old.instrument, old.pattern), (1, Some(PatternId(1))));
    rig.view_asks(vec![Action::Do(Deed::RecordStop)]);
    let made = rig.app.workspace().song().samples[1].id;
    assert_eq!(rig.app.session().sample, Some(made), "the sample editor shows what was recorded");
    rig.view_asks(vec![Action::Do(Deed::ToSampler(made))]);
    rig.rest();
    let now = rig.app.session().clone();
    assert_eq!((now.instrument, now.machine, now.sample), (2, Some(MachineId(40)), Some(made)), "the keys play the new sampler");
    rig.view_asks(vec![Action::Do(Deed::SlicesToPattern(made))]);
    rig.rest();
    assert_ne!(rig.app.session().pattern, old.pattern);
    let now = rig.app.session().clone();
    rig.view_asks(vec![Action::Do(Deed::ExportSound { sample: made, frames: None, path: "/a.wav".into() })]);
    rig.rest();
    assert_eq!(*rig.app.session(), now, "a deed that adds nothing leaves the hand alone");
}

#[test]
fn another_song_is_looked_at_with_a_fresh_machine_view() {
    let mut rig = Rig::new("fresh");
    let machines = put(&mut rig.app, Which::Machines, "Machines");
    rig.press(Key::F4);
    machines.calls();
    let made = machines.seen().made;
    machines.then(|ctx| ctx.act(Action::Do(Deed::NewSong)));
    rig.press(Key::Enter);
    let calls: Vec<String> = machines.calls().into_iter().filter(|call| !call.starts_with("up ")).collect();
    assert_eq!(machines.seen().made, made + 1);
    assert_eq!(calls[calls.len() - 2..], ["leave", "enter"], "{calls:?}");
}
