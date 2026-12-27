use super::*;
use layers_engine::{Layer, RawFormat, Source, Wave};
use std::time::{Duration, Instant};

fn wait(core: &Core) {
    let end = Instant::now() + Duration::from_secs(20);
    while core.is_loading() {
        assert!(Instant::now() < end, "never loaded");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// A file that is gone after the test.
struct Temp(std::path::PathBuf);

impl Temp {
    fn new(name: &str, bytes: &[u8]) -> Self {
        let path = std::env::temp_dir().join(format!("layers-core-{}-{name}", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        Self(path)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn empty() -> Arc<Core> {
    Core::with_state(State::default())
}

#[test]
fn a_new_instance_makes_sound() {
    let core = Core::new();
    let program = core.snapshot();
    assert!(!program.instrument.layers.is_empty() && program.samples.iter().all(Option::is_some));
    assert!(!core.can_undo() && core.take_news() == News::default(), "and nothing has happened yet");
}

#[test]
fn edits_reach_the_audio_thread_and_undo_takes_them_back() {
    let core = empty();
    core.snapshot();
    assert_eq!(core.add_layer(Layer::wave(Wave::Saw)), Some(0));
    let program = core.take_program().expect("published");
    assert!(program.samples[0].is_some() && core.take_program().is_none());
    assert_eq!(program.instrument.name, "Saw", "called after its first layer");
    assert!(core.take_news().dirty);
    core.edit_layer(0, |l| l.gain = 99.0);
    assert_eq!(core.instrument().layers[0].gain, 36.0, "brought into range");
    core.edit_layer(0, |l| l.gain = 40.0);
    core.edit_layer(7, |l| l.gain = 1.0);
    assert!(core.undo(), "what changed nothing left no step");
    assert_eq!(core.instrument().layers[0].gain, 0.0);
    assert!(core.redo() && core.instrument().layers[0].gain == 36.0 && !core.redo());
    core.begin_gesture();
    (0..20).for_each(|i| core.edit_layer(0, |l| l.gain = i as f32));
    core.end_gesture();
    assert!(core.undo() && core.instrument().layers[0].gain == 36.0, "a drag is one step");
}

#[test]
fn a_preset_brings_its_parameters_and_undo_brings_back_the_old_ones() {
    let core = empty();
    let cutoff = layers_engine::params::CUTOFF;
    core.params.set(cutoff, 123.0);
    let preset = layers_engine::presets::named("Squelch").unwrap();
    core.take_preset(&preset);
    assert_eq!((core.params.get(cutoff), core.instrument().layers.len()), (260.0, 1));
    assert!(core.take_news().values, "the host has to look at the values again");
    assert!(core.undo() && core.params.get(cutoff) == 123.0 && core.instrument().layers.is_empty());
    assert!(core.redo() && core.params.get(cutoff) == 260.0);
}

#[test]
fn a_saved_state_comes_back_whole() {
    let core = empty();
    let mut layer = Layer::file("/no/such/file.wav");
    layer.set_slices(&[0, 100, 200], 40);
    core.add_layer(layer);
    core.params.set(layers_engine::params::GAIN, 12.5);
    core.set_view(|v| v.folder = Some("/tmp".into()));
    let bytes = core.save_state();
    let other = Core::new();
    other.load_state(&bytes).unwrap();
    wait(&other);
    assert_eq!(other.save_state(), bytes);
    assert!(matches!(other.status(&Source::file("/no/such/file.wav")), Status::Failed(why) if why.contains("cannot read")));
    assert_eq!(other.key_names(), [(40, "file 1".to_owned()), (41, "file 2".to_owned()), (42, "file 3".to_owned())]);
    assert!(other.load_state(b"{").is_err() && other.save_state() == bytes, "a broken state changes nothing");
}

#[test]
fn a_file_is_read_in_the_background_and_again_when_its_format_changes() {
    let file = Temp::new("words.txt", &b"noise with love ".repeat(100));
    let core = empty();
    core.add_layer(Layer::file(&file.0));
    wait(&core);
    let source = Source::file(&file.0);
    let Status::Ready(sound) = core.status(&source) else { panic!("not loaded") };
    assert!(sound.raw == Some(RawFormat::default()) && sound.data.frames() == 1600);
    assert_eq!(core.snapshot().samples[0].as_ref().unwrap().frames(), 1600);
    let wide = Source::File { path: file.0.clone(), raw: Some(RawFormat { sixteen_bit: true, ..RawFormat::default() }) };
    core.edit_layer(0, |l| l.source = wide.clone());
    wait(&core);
    assert_eq!(core.snapshot().samples[0].as_ref().unwrap().frames(), 800);
    assert!(matches!(core.status(&source), Status::Loading), "the old one is forgotten");
}

#[test]
fn nothing_the_audio_thread_holds_is_freed_by_it() {
    let core = empty();
    core.add_layer(Layer::wave(Wave::Sine));
    let held = core.snapshot();
    core.edit(|i| i.layers.clear());
    core.take_program();
    core.collect_garbage();
    assert!(Arc::strong_count(&held) > 1, "the core holds it as long as the audio thread does");
    let weak = Arc::downgrade(&held);
    drop(held);
    assert!(weak.upgrade().is_some());
    core.collect_garbage();
    assert!(weak.upgrade().is_none(), "and no longer");
}

#[test]
fn the_mouse_holds_one_key_and_a_mailbox_nobody_empties_stays_small() {
    let core = empty();
    core.press_pointer(60, 1.0);
    core.press_pointer(60, 1.0);
    core.press_pointer(62, 0.5);
    core.editor_gone();
    let mut commands = Vec::with_capacity(MAILBOX_LIMIT + 8);
    core.take_commands(&mut commands);
    let notes: Vec<_> = commands
        .iter()
        .filter_map(|c| match c {
            Command::NoteOn(k, _) => Some((*k, true)),
            Command::NoteOff(k) => Some((*k, false)),
            _ => None,
        })
        .collect();
    assert_eq!(notes, [(60, true), (60, false), (62, true), (62, false)]);
    (0..2000).for_each(|i| core.press_pointer(i as u8 % 100, 1.0));
    commands.clear();
    core.take_commands(&mut commands);
    assert!(commands.len() <= MAILBOX_LIMIT + 1);
}

#[test]
fn shutting_down_waits_for_the_background_and_ends_it() {
    let core = empty();
    core.add_layer(Layer::file(std::env::current_exe().unwrap()));
    core.preview(Source::file("/no/such/file"));
    core.shutdown();
    assert!(lock(&core.workers).is_empty() && !core.spawn("late", |_| {}));
}
