//! Loading, analysing and auditioning in the background, and what they hold on to.

use super::*;
use crate::doc::SourceDoc;
use clack_plugin::events::event_types::{ParamGestureBeginEvent, ParamGestureEndEvent, ParamValueEvent};
use clack_plugin::events::io::{EventBuffer, OutputEvents};

fn state_with(core: &Core, files: &[&Path]) -> Vec<u8> {
    let mut doc = Document::empty();
    for (pad, file) in files.iter().enumerate() {
        doc.add_layer(pad, LayerDoc::file(*file));
    }
    doc::save_state(&core.params, &doc)
}

fn frames(core: &Core, file: &Path) -> Option<usize> {
    core.sample_status(file).and_then(|s| s.data().map(|d| d.frames()))
}

#[test]
fn a_file_that_failed_is_tried_again_when_dropped_picked_or_loaded_with_a_project() {
    let dir = TempDir::new("retry");
    let core = Core::with_document(Document::empty());
    let dropped = dir.path("dropped.wav");
    core.edit(|doc| doc.add_layer(0, LayerDoc::file(&dropped)));
    settle(&core);
    assert!(matches!(core.sample_status(&dropped), Some(SampleStatus::Failed(_))));
    write_wav(&dropped, &[tone(100)]);
    core.drop_files(1, &[dropped.clone()], DropAs::Pads);
    settle(&core);
    assert_eq!(frames(&core, &dropped), Some(100), "dropped again");

    let picked = dir.path("picked.wav");
    core.edit(|doc| doc.add_layer(2, LayerDoc::file(&picked)));
    settle(&core);
    write_wav(&picked, &[tone(200)]);
    assert!(core.set_layer_source(3, 0, SourceDoc::file(&picked)));
    settle(&core);
    assert_eq!(frames(&core, &picked), Some(200), "picked again");

    let saved = dir.path("saved.wav");
    let state = state_with(&core, &[&saved]);
    core.load_state(&state).unwrap();
    settle(&core);
    assert!(matches!(core.sample_status(&saved), Some(SampleStatus::Failed(_))));
    write_wav(&saved, &[tone(300)]);
    core.load_state(&state).unwrap();
    settle(&core);
    assert_eq!(frames(&core, &saved), Some(300), "the project loaded again");
}

#[test]
fn a_decoded_file_that_changed_on_disk_is_decoded_again_when_a_project_or_kit_is_loaded() {
    let dir = TempDir::new("stale");
    let file = dir.wav("loop", &[tone(1000)]);
    let core = Core::with_document(Document::empty());
    let state = state_with(&core, &[&file]);
    core.load_state(&state).unwrap();
    settle(&core);
    let first = core.sample_status(&file).unwrap().data().unwrap().clone();
    core.load_state(&state).unwrap();
    settle(&core);
    assert!(Arc::ptr_eq(&first, core.sample_status(&file).unwrap().data().unwrap()), "unchanged: kept as it is");

    write_wav(&file, &[tone(2000)]);
    core.load_state(&state).unwrap();
    settle(&core);
    assert_eq!(frames(&core, &file), Some(2000), "changed: decoded again");

    let kit = dir.path("kit.padskit");
    core.save_kit(&kit).unwrap();
    write_wav(&file, &[tone(3000)]);
    core.load_kit(&kit).unwrap();
    settle(&core);
    assert_eq!(frames(&core, &file), Some(3000), "the same when a kit is loaded");

    std::fs::remove_file(&file).unwrap();
    core.load_state(&state).unwrap();
    settle(&core);
    assert_eq!(frames(&core, &file), Some(3000), "gone from disk: the audio it had still plays");
}

#[test]
fn a_failure_to_start_loading_never_replaces_decoded_audio() {
    let core = Core::with_document(Document::empty());
    let (ready, waiting) = (Path::new("/ready.wav"), Path::new("/waiting.wav"));
    {
        let mut pool = lock(&core.pool);
        let data = Arc::new(SampleData::new(vec![vec![0.5; 10]], SR));
        let peaks = Arc::new(sample_kit::Peaks::build(&data));
        pool.insert(ready.to_owned(), SampleStatus::Ready { data, peaks });
        pool.insert(waiting.to_owned(), SampleStatus::Loading);
    }
    core.fail_loading([ready, waiting].into_iter(), "no threads");
    assert!(core.sample_status(ready).unwrap().is_ready());
    assert!(matches!(core.sample_status(waiting), Some(SampleStatus::Failed(why)) if why == "no threads"));
}

#[test]
fn the_keys_are_published_with_the_kit_they_belong_to() {
    let core = Core::with_document(Document::factory());
    core.take_key_names_changed();
    {
        // As a thread publishing late finds it: a newer document than the keys it has.
        let mut history = lock(&core.history);
        let mut doc = Document::clone(&history.doc);
        doc.base_key = 50;
        history.doc = Arc::new(doc);
    }
    core.republish();
    assert_eq!(core.base_key(), 50);
    assert_eq!(core.key_names()[0].0, 50);
    assert!(core.take_key_names_changed());
}

#[test]
fn a_stop_wins_over_an_audition_still_on_its_way_and_a_full_mailbox_stops_auditions() {
    let core = Core::with_document(Document::empty());
    let data = Arc::new(SampleData::new(vec![vec![0.5; 100]], SR));
    let decoding = core.audition_generation.load(Ordering::SeqCst);
    core.stop_audition();
    core.start_audition(Path::new("/late.wav"), Arc::clone(&data), decoding);
    assert_eq!(commands(&core), [Command::Audition(None)], "the decode that ends after the stop is not played");
    assert!(lock(&core.audition).is_none());

    let current = core.audition_generation.load(Ordering::SeqCst);
    core.start_audition(Path::new("/now.wav"), Arc::clone(&data), current);
    for _ in 0..MAILBOX_LIMIT {
        core.press_pad(0, 1.0);
    }
    let out = commands(&core);
    assert!(out.contains(&Command::Audition(None)) && !out.contains(&Command::Audition(Some(data))), "{out:?}");
}

#[test]
fn only_the_latest_transient_request_waits_and_one_for_a_reloaded_file_is_thrown_away() {
    let dir = TempDir::new("latest");
    let file = dir.wav("hits", &[tone(48_000)]);
    let core = Core::with_document(Document::empty());
    core.edit(|doc| doc.add_layer(0, LayerDoc::file(&file)));
    settle(&core);
    // As if the analysis thread were busy: the requests queue up behind it.
    lock(&core.analyses).busy = true;
    for sensitivity in [0.1, 0.2, 0.3] {
        assert_eq!(core.transients(&file, sensitivity), None);
    }
    lock(&core.analyses).busy = false;
    assert_eq!(core.transients(&file, 0.3), None);
    settle(&core);
    assert!(core.transients(&file, 0.3).is_some());
    let done: Vec<u32> = lock(&core.analyses).done.iter().map(|(r, _)| r.sensitivity).collect();
    assert_eq!(done, [30], "the requests it replaced were never worked out");

    // An analysis running while its file is decoded again does not count.
    let request = work::Request { path: file.clone(), sensitivity: 70 };
    lock(&core.analyses).running = Some((request.clone(), false));
    core.reload_sample(&file);
    core.analysed(request, vec![0, 1, 2]);
    settle(&core);
    assert!(lock(&core.analyses).done.is_empty(), "the reload forgot the others too");
    assert!(core.transients(&file, 0.7).is_none(), "worked out again");
}

#[test]
fn a_sample_reloaded_under_a_sounding_voice_plays_on_until_the_voice_ends() {
    let dir = TempDir::new("reload");
    let file = dir.wav("hit", &[tone(9600)]);
    let core = plain(Document::empty());
    let mut player = Player::new(&core, SR, 256);
    core.edit(|doc| doc.add_layer(0, LayerDoc::file(&file)));
    settle(&core);
    let old = Arc::downgrade(core.sample_status(&file).unwrap().data().unwrap());
    core.press_pad(0, 1.0);
    let before = render(&mut player, &core, 512);

    write_wav(&file, &[vec![0.25; 9600]]);
    core.reload_sample(&file);
    let during = render(&mut player, &core, 512);
    assert!(peak(&during) > 0.0, "the voice plays on");
    assert_eq!(during[0][..64], tone(1024)[512..576], "the old audio, where it was");
    core.collect_garbage();
    assert!(old.upgrade().is_some(), "held while the voice plays it");
    render(&mut player, &core, 16_384);
    settle(&core);
    core.collect_garbage();
    assert!(old.upgrade().is_none(), "freed once it ended, off the audio thread");
    core.press_pad(0, 1.0);
    let after = render(&mut player, &core, 256);
    assert_eq!(after[0][..256], [0.25; 256], "the new audio");
    assert!(peak(&before) > 0.0);
}

#[test]
fn a_project_with_other_files_frees_the_sounding_sample_only_once_its_voice_ends() {
    let dir = TempDir::new("swap-project");
    let (a, b) = (dir.wav("a", &[tone(9600)]), dir.wav("b", &[vec![0.25; 4800]]));
    let core = plain(Document::empty());
    let mut player = Player::new(&core, SR, 256);
    core.load_state(&state_with(&core, &[&a])).unwrap();
    settle(&core);
    let old = Arc::downgrade(core.sample_status(&a).unwrap().data().unwrap());
    core.press_pad(0, 1.0);
    render(&mut player, &core, 256);

    core.load_state(&state_with(&core, &[&b])).unwrap();
    assert!(core.sample_status(&a).is_none(), "the project no longer has it");
    core.collect_garbage();
    assert!(old.upgrade().is_some(), "the voice still plays it");
    assert!(peak(&render(&mut player, &core, 256)) > 0.0);
    render(&mut player, &core, 16_384);
    core.collect_garbage();
    assert!(old.upgrade().is_none(), "freed once the voice ended");
    settle(&core);
    core.press_pad(0, 1.0);
    assert_eq!(render(&mut player, &core, 256)[0][..256], [0.25; 256], "the new project plays");
}

#[test]
fn undo_steps_go_once_the_audio_only_they_hold_is_over_the_budget() {
    let dir = TempDir::new("budget");
    let files: Vec<PathBuf> = ["a", "b", "c"].iter().map(|n| dir.wav(n, &[tone(48_000)])).collect();
    let core = Core::with_document(Document::empty());
    let one = 48_000 * std::mem::size_of::<f32>();
    core.pinned_budget.store(one + one / 2, Ordering::Relaxed);
    core.edit(|doc| doc.add_layer(0, LayerDoc::file(&files[0])));
    settle(&core);
    core.set_layer_source(0, 0, SourceDoc::file(&files[1]));
    settle(&core);
    assert!(core.sample_status(&files[0]).is_some(), "one file held by undo: within the budget");
    core.set_layer_source(0, 0, SourceDoc::file(&files[2]));
    settle(&core);
    assert!(core.sample_status(&files[0]).is_none(), "two are over it: the oldest goes");
    assert!(core.sample_status(&files[1]).is_some());
    assert!(core.undo(), "the latest steps stay");
    assert_eq!(core.doc().pads[0].layers[0].as_ref().unwrap().source.path(), Some(files[1].as_path()));
    assert!(!core.undo(), "the steps before are gone");
}

#[test]
fn a_window_closing_mid_drag_ends_every_gesture_it_opened_once() {
    let core = Core::with_document(Document::factory());
    core.param_edit(params::VOLUME, Edit::Begin);
    core.param_edit(params::VOLUME, Edit::Begin);
    core.param_edit(params::VOLUME, Edit::Value(-6.0));
    core.param_edit(params::GLUE, Edit::End);
    core.begin_gesture();
    core.edit(|doc| doc.rename_pad(0, "a"));
    core.end_gestures();
    core.end_gestures();
    core.edit(|doc| doc.rename_pad(0, "b"));
    assert!(core.undo() && core.undo(), "the undo gesture ended: two steps");

    let mut buffer = EventBuffer::new();
    core.edits.drain_into(&core.params, &mut OutputEvents::from_buffer(&mut buffer), 0);
    let volume = params::DEFS[params::VOLUME].id;
    let mut seen = Vec::new();
    for event in buffer.iter() {
        if let Some(e) = event.as_event::<ParamGestureBeginEvent>() {
            seen.push(("begin", e.param_id().map(|id| id.get())));
        } else if let Some(e) = event.as_event::<ParamValueEvent>() {
            seen.push(("value", e.param_id().map(|id| id.get())));
        } else if let Some(e) = event.as_event::<ParamGestureEndEvent>() {
            seen.push(("end", e.param_id().map(|id| id.get())));
        }
    }
    assert_eq!(seen, [("begin", Some(volume)), ("value", Some(volume)), ("end", Some(volume))]);
}
