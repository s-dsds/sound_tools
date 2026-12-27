//! The audio thread never allocates or frees, whatever the host and the editor send: every allocation and
//! every free made on a watched thread while it does audio-thread work is counted.

use clack_extensions::state::PluginState;
use clack_host::events::event_types::{
    MidiEvent, NoteExpressionEvent, NoteExpressionType, NoteOffEvent, NoteOnEvent, ParamValueEvent,
};
use clack_host::prelude::*;
use layers::core::Core;
use layers::processor::Player;
use layers_engine::{presets, Layer, Source, State, Wave};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::ffi::CString;
use std::time::{Duration, Instant};

const SR: f64 = 48_000.0;

struct Counting;

thread_local! {
    static WATCHED: Cell<bool> = const { Cell::new(false) };
    /// Per thread, so tests running side by side do not count each other.
    static EVENTS: Cell<usize> = const { Cell::new(0) };
}

fn note() {
    if WATCHED.with(Cell::get) {
        EVENTS.with(|e| e.set(e.get() + 1));
    }
}

// SAFETY: every call goes on to the system's allocator as it came.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note();
        // SAFETY: the caller's promises are the ones asked for here.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        note();
        // SAFETY: as above.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        note();
        // SAFETY: as above.
        unsafe { System.realloc(ptr, layout, size) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

fn audio<R>(work: impl FnOnce() -> R) -> R {
    WATCHED.with(|w| w.set(true));
    let result = work();
    WATCHED.with(|w| w.set(false));
    result
}

fn counted() -> usize {
    EVENTS.with(Cell::get)
}

#[test]
fn the_counter_sees_what_the_watched_thread_does() {
    let before = counted();
    let boxed = audio(|| Box::new([1u8; 64]));
    audio(|| drop(boxed));
    assert_eq!(counted(), before + 2);
    drop(Box::new(1u64));
    assert_eq!(counted(), before + 2, "other work is not counted");
}

/// A file of noise that is gone after the test.
struct Temp(std::path::PathBuf);

impl Temp {
    fn new(name: &str, bytes: usize) -> Self {
        let path = std::env::temp_dir().join(format!("layers-realtime-{}-{name}", std::process::id()));
        std::fs::write(&path, (0..bytes).map(|i| (i * i / 7) as u8).collect::<Vec<_>>()).unwrap();
        Self(path)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn render(player: &mut Player, core: &Core, frames: usize) -> f32 {
    let mut peak = 0.0f32;
    player.receive(core);
    player.render(frames, |engine, _, n| peak = engine.output(0).0[..n].iter().fold(peak, |m, v| m.max(v.abs())));
    peak
}

#[test]
fn edits_files_undo_and_previews_leave_the_audio_thread_nothing_to_free() {
    let (short, long) = (Temp::new("short", 3000), Temp::new("long", 40_000));
    let core = Core::new();
    let mut player = Player::new(&core, SR, 256);
    let before = counted();
    let until_heard = |player: &mut Player| {
        let end = Instant::now() + Duration::from_secs(20);
        while audio(|| render(player, &core, 256)) == 0.0 {
            assert!(Instant::now() < end, "never heard");
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    for round in 0..4 {
        for key in [30, 40, 50] {
            core.press_pointer(key, 0.9);
            audio(|| render(&mut player, &core, 700));
        }
        // The sound is taken away while it plays.
        core.edit(|i| i.layers = vec![Layer::file(&long.0), Layer::wave(Wave::ALL[round])]);
        core.collect_garbage();
        until_heard(&mut player);
        audio(|| render(&mut player, &core, 3000));
        core.undo();
        core.redo();
        core.collect_garbage();
        audio(|| render(&mut player, &core, 256));
        core.take_preset(&presets::presets()[round]);
        core.release_pointer();
        core.collect_garbage();
        audio(|| render(&mut player, &core, 48_000));
        core.collect_garbage();
        // Previews replaced, stopped and ending by themselves.
        core.preview(Source::file(&long.0));
        until_heard(&mut player);
        core.preview(Source::file(&short.0));
        std::thread::sleep(Duration::from_millis(30));
        audio(|| render(&mut player, &core, 1000));
        core.stop_preview();
        audio(|| render(&mut player, &core, 48_000));
        core.collect_garbage();
        assert_eq!(counted(), before, "round {round}");
    }
    // Every preset, one after the other under a held note.
    core.press_pointer(36, 0.9);
    for preset in presets::presets() {
        core.take_preset(&preset);
        core.collect_garbage();
        audio(|| render(&mut player, &core, 700));
        assert_eq!(counted(), before, "{}", preset.name);
    }
    core.shutdown();
}

struct HostShared;

impl SharedHandler<'_> for HostShared {
    fn request_restart(&self) {}
    fn request_process(&self) {}
    fn request_callback(&self) {}
}

struct TestHost;

impl HostHandlers for TestHost {
    type Shared<'a> = HostShared;
    type MainThread<'a> = ();
    type AudioProcessor<'a> = ();
}

#[test]
fn processing_neither_allocates_nor_frees_whatever_the_host_sends() {
    // SAFETY: the descriptor is the plugin's own static entry point.
    let entry = unsafe { PluginEntry::load_from_raw(&layers::clap_entry, c"/test/layers.clap") }.unwrap();
    let info = HostInfo::new("test host", "dsds", "", "0").unwrap();
    let id = CString::new(layers::PLUGIN_ID).unwrap();
    let mut instance = PluginInstance::<TestHost>::new(|_| HostShared, |_| (), &entry, &id, &info).unwrap();
    let config = PluginAudioConfiguration { sample_rate: SR, min_frames_count: 1, max_frames_count: 2048 };
    let mut processor = instance.activate(|_, _| (), config).unwrap().start_processing().unwrap();
    let mut ports = AudioPorts::with_capacity(32, 16);
    let mut buffers = vec![[vec![0.0f32; 2048], vec![0.0f32; 2048]]; 8];
    let states: Vec<Vec<u8>> = presets::presets().into_iter().map(|p| State::to_json(&p.state)).collect();
    let before = counted();
    let mut seen = 0.0f32;
    for round in 0..120usize {
        if round % 10 == 5 {
            let mut plugin = instance.plugin_handle();
            let state = plugin.get_extension::<PluginState>().unwrap();
            state.load(&mut plugin, &mut &states[round / 10 % states.len()][..]).unwrap();
        }
        let frames = [256, 1, 2048, 37, 1000][round % 5];
        let mut events = EventBuffer::new();
        let note = |k: usize| Pckn::new(0u16, 0u16, (30 + k % 40) as u16, (round * 8 + k) as u32);
        for k in 0..8 {
            let at = (k * 13 % frames) as u32;
            events.push(&ParamValueEvent::new(at, ClapId::new(5), Pckn::match_all(), k as f64 * 0.1));
            events.push(&NoteOnEvent::new(at, note(k), 0.8));
            events.push(&NoteExpressionEvent::new(at, note(k), NoteExpressionType::Pan, 0.3));
        }
        let last = frames as u32 - 1;
        events.push(&NoteOffEvent::new(last, note(3), 0.0));
        events.push(&MidiEvent::new(last, 0, [0xe0, 0, round as u8 % 128]));
        events.push(&ParamValueEvent::new(last, ClapId::new(8), Pckn::match_all(), (round % 7) as f64));
        events.push(&ParamValueEvent::new(last, ClapId::new(23), Pckn::match_all(), (round % 4) as f64));
        let mut out_events = EventBuffer::new();
        let input = InputEvents::from_buffer(&events);
        let mut output = OutputEvents::from_buffer(&mut out_events);
        let given = if round % 4 == 1 { 1 } else { 8 };
        let mut outputs = ports.with_output_buffers(buffers.iter_mut().take(given).map(|[l, r]| AudioPortBuffer {
            latency: 0,
            channels: AudioPortBufferType::f32_output_only([&mut l[..frames], &mut r[..frames]]),
        }));
        audio(|| processor.process(&InputAudioBuffers::empty(), &mut outputs, &input, &mut output, None, None)).unwrap();
        seen = buffers.iter().flatten().flat_map(|c| &c[..frames]).fold(seen, |m, v| m.max(v.abs()));
        instance.call_on_main_thread_callback();
    }
    assert!(seen > 0.1, "it played");
    assert_eq!(counted(), before);
    instance.deactivate(processor.stop_processing());
}
