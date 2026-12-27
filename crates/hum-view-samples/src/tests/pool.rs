use super::*;
use hum_song::{ClipContent, LaneId};
use hum_ui::{FileRequest, Which};

fn three() -> H {
    harness(&[vec![ramp(1000)], vec![ramp(200), ramp(200)], vec![ramp(300)]])
}

fn names(h: &H) -> Vec<&str> {
    h.song().samples.iter().map(|sample| sample.name.as_str()).collect()
}

#[test]
fn the_list_shows_number_name_length_rate_and_channels() {
    let mut h = three();
    let text = h.text();
    assert!(text.contains("01 Break") && text.contains("1.000   1.0 mo"), "{text}");
    assert!(text.contains("02 Kick") && text.contains("0.200   1.0 st"));
    h.ws.edit("Marks", |song| {
        let sample = song.sample_mut(song.samples[0].id).unwrap();
        (sample.slices, sample.looping) = (vec![5], Some(hum_song::Loop { start: 0, end: 9, mode: Default::default() }));
        Ok(())
    })
    .unwrap();
    assert!(h.text().contains("1.000   1.0 mo LS"));
}

#[test]
fn the_list_is_walked_with_the_arrows_once_it_has_them() {
    let mut h = three();
    keys(&mut h, "Tab Down");
    assert_eq!(h.session.sample, Some(h.song().samples[1].id));
    assert_eq!(h.view.frames, 200);
    keys(&mut h, "Enter Down");
    assert_eq!(h.session.sample, Some(h.song().samples[1].id), "the wave has the arrows again");
    keys(&mut h, "Ctrl+PageDown Ctrl+PageDown");
    assert_eq!(h.session.sample, Some(h.song().samples[2].id));
    keys(&mut h, "Ctrl+PageUp");
    assert_eq!(h.session.sample, Some(h.song().samples[1].id));
}

#[test]
fn samples_are_renamed_moved_copied_and_deleted() {
    let mut h = three();
    keys(&mut h, "Alt+N");
    answer(&mut h, "Big one");
    assert_eq!(names(&h), ["Big one", "Kick", "Stab"]);
    keys(&mut h, "Ctrl+Shift+PageDown");
    assert_eq!(names(&h), ["Kick", "Big one", "Stab"]);
    keys(&mut h, "Alt+P");
    assert_eq!(names(&h), ["Kick", "Big one", "Big one copy", "Stab"]);
    assert_eq!(h.song().samples[1].file, h.song().samples[2].file);
    assert_eq!(h.session.sample, Some(h.song().samples[2].id), "the copy is up");
    keys(&mut h, "Alt+D");
    assert_eq!(names(&h), ["Kick", "Big one", "Stab"]);
    assert_eq!(h.session.sample, Some(h.song().samples[2].id));
    h.ws.undo();
    assert_eq!(names(&h).len(), 4);
}

#[test]
fn a_sample_that_clips_play_is_only_deleted_when_that_is_wanted() {
    let mut h = three();
    keys(&mut h, "Alt+4");
    assert!(h.take_actions().iter().any(|action| matches!(action, Action::Show(Which::Arrange))));
    keys(&mut h, "Alt+D");
    assert!(h.shows("One clip plays \"Break\""));
    keys(&mut h, "Esc");
    assert_eq!(names(&h).len(), 3);
    keys(&mut h, "Alt+D Enter");
    assert_eq!(names(&h), ["Kick", "Stab"]);
    assert!(h.song().lanes[0].clips.is_empty());
}

#[test]
fn a_selection_goes_to_the_timeline_as_a_clip_of_that_part() {
    let mut h = three();
    let lane: LaneId = h.ws.edit("Lane", |song| Ok(song.add_lane("Breaks"))).unwrap();
    (h.session.lane, h.session.beat) = (Some(lane), 8.0);
    select(&mut h, 250..750);
    keys(&mut h, "Alt+4");
    let clip = &h.song().lane(lane).unwrap().clips[0];
    assert_eq!((clip.start, clip.length), (8.0, 1.0));
    assert!(matches!(&clip.content, ClipContent::Audio(audio) if audio.offset == 0.25));
}

#[test]
fn files_are_asked_for_with_the_right_request() {
    let mut h = three();
    let id = first(&h).id;
    select(&mut h, 10..20);
    keys(&mut h, "Ctrl+O Ctrl+Shift+O Alt+R Ctrl+Shift+E");
    let asked: Vec<FileRequest> =
        h.take_actions().into_iter().filter_map(|action| if let Action::Ask(request) = action { Some(request) } else { None }).collect();
    let import = |raw, replace| FileRequest::ImportSound { raw, replace, place: None };
    let export = FileRequest::ExportSound { sample: id, frames: Some(10..20) };
    assert_eq!(asked, [import(false, None), import(true, None), import(false, Some(id)), export]);
}

#[test]
fn a_selection_becomes_a_sample_of_its_own() {
    let mut h = three();
    select(&mut h, 100..150);
    keys(&mut h, "Ctrl+Shift+C");
    let stored = stored(&mut h).unwrap();
    assert_eq!((stored.replace, stored.sample.name.as_str(), stored.sample.frames), (None, "Break part", 50));
    assert_eq!(stored.channels[0], ramp(1000)[100..150]);
}

#[test]
fn the_selection_goes_through_an_effect_of_the_song() {
    let mut h = three();
    keys(&mut h, "Ctrl+P");
    assert!(h.said()[0].contains("no effect machine"));
    let mut b = hum_song::Builder { song: h.song().clone() };
    b.synth("Bass", &[]);
    let echo = b.effect("Echo", &[]);
    h.ws.edit("Machines", |song| Ok(*song = b.song)).unwrap();
    select(&mut h, 100..500);
    keys(&mut h, "Ctrl+P");
    assert!(h.shows("Process through a machine") && h.shows("Echo") && !h.shows("Bass"));
    keys(&mut h, "Right Right Enter");
    let id = first(&h).id;
    let asked = h.take_actions().into_iter().find_map(|action| match action {
        Action::Do(Deed::Through { sample, frames, machine, tail }) => Some((sample, frames, machine, tail)),
        _ => None,
    });
    assert_eq!(asked, Some((id, 100..500, echo, 2.0)));
}

#[test]
fn the_root_key_is_typed_or_heard() {
    let mut h = harness(&[vec![(0..16_000).map(|i| 0.5 * (i as f32 * 110.0 / 8000.0 * std::f32::consts::TAU).sin()).collect()]]);
    keys(&mut h, "Alt+K");
    answer(&mut h, "F#3");
    assert_eq!(first(&h).root, 42);
    keys(&mut h, "Alt+Shift+K");
    answer(&mut h, "-12");
    assert_eq!(first(&h).cents, -12.0);
    let id = first(&h).id;
    let sound = h.fake().sounds[&id].channels().to_vec();
    h.fake().sounds.insert(id, Arc::new(SampleData::new(sound, 8000.0)));
    keys(&mut h, "Ctrl+K");
    assert_eq!((first(&h).root, first(&h).cents), (45, 0.0), "110 Hz is the A below");
}
