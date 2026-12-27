//! The audio thread never allocates or frees: every allocation and every free made on a watched
//! thread while it does audio-thread work is counted.

#[path = "common/hosted.rs"]
mod hosted;

use clack_host::events::event_types::{MidiEvent, NoteOffEvent, NoteOnEvent, ParamValueEvent};
use clack_host::prelude::*;
use pads::core::Core;
use pads::doc::{save_state, Document, LayerDoc};
use pads::params::{self, DEFS};
use pads::processor::Player;
use plugin_kit::Params;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::ffi::CString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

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

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note();
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        note();
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        note();
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

/// Runs `work` as the audio thread would, counting what it allocates and frees.
fn audio<R>(work: impl FnOnce() -> R) -> R {
    WATCHED.with(|w| w.set(true));
    let result = work();
    WATCHED.with(|w| w.set(false));
    result
}

/// Allocations and frees counted on this thread.
fn counted() -> usize {
    EVENTS.with(Cell::get)
}

const SR: f64 = 48_000.0;

#[test]
fn the_counter_sees_what_the_watched_thread_allocates_and_frees() {
    let before = counted();
    let boxed = audio(|| Box::new([1u8; 64]));
    assert_eq!(counted(), before + 1);
    audio(|| drop(boxed));
    assert_eq!(counted(), before + 2);
    drop(Box::new(1u64));
    assert_eq!(counted(), before + 2, "other work is not counted");
}

/// A mono 32-bit float WAV at 48 kHz.
fn write_wav(path: &Path, samples: &[f32]) {
    let data = samples.len() * 4;
    let mut b = Vec::with_capacity(44 + data);
    b.extend(b"RIFF");
    b.extend(((36 + data) as u32).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(3u16.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend((SR as u32).to_le_bytes());
    b.extend((SR as u32 * 4).to_le_bytes());
    b.extend(4u16.to_le_bytes());
    b.extend(32u16.to_le_bytes());
    b.extend(b"data");
    b.extend((data as u32).to_le_bytes());
    for v in samples {
        b.extend(v.to_le_bytes());
    }
    std::fs::write(path, b).unwrap();
}

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("pads-realtime-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn wav(&self, name: &str, frames: usize) -> PathBuf {
        let path = self.0.join(format!("{name}.wav"));
        write_wav(&path, &(0..frames).map(|i| (0.5 * (i as f64 * 0.02).sin()) as f32).collect::<Vec<_>>());
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn render(player: &mut Player, core: &Core, frames: usize) -> f32 {
    let mut peak = 0.0f32;
    player.receive(core);
    player.render(core, frames, |engine, _, n| {
        for bus in 0..pads_engine::OUTPUTS {
            let (l, r) = engine.bus(bus);
            peak = l[..n].iter().chain(&r[..n]).fold(peak, |m, v| m.max(v.abs()));
        }
    });
    peak
}

/// Hits `pad` until it sounds (its file is decoded in the background), then silences everything.
fn wait_until_audible(player: &mut Player, core: &Core, pad: usize) {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        core.press_pad(pad, 1.0);
        if audio(|| render(player, core, 256)) > 0.0 {
            break;
        }
        assert!(Instant::now() < end, "the file never loaded");
        std::thread::sleep(Duration::from_millis(5));
    }
    audio(|| player.reset(core));
}

#[test]
fn the_audio_thread_neither_allocates_nor_frees_while_kits_samples_and_auditions_come_and_go() {
    let dir = TempDir::new("player");
    let (short, long) = (dir.wav("short", 2000), dir.wav("long", 24_000));
    let core = Core::with_document(Document::factory());
    core.params.set(params::GLUE, 0.5);
    core.params.set(params::CLIP, 0.3);
    core.params.set(params::HUMANIZE, 0.5);
    let mut player = Player::new(&core, SR, 256);
    let before = counted();

    core.edit(|doc| {
        doc.add_layer(16, LayerDoc::file(&short));
        doc.add_layer(17, LayerDoc::file(&long));
        doc.pads[17].set("output", 5.0);
    });
    wait_until_audible(&mut player, &core, 16);
    wait_until_audible(&mut player, &core, 17);

    for round in 0..3 {
        for pad in [0, 2, 6, 10, 13, 16, 17] {
            core.press_pad(pad, 0.9);
        }
        audio(|| render(&mut player, &core, 1000));
        // The long file leaves the kit while it plays: its voice keeps it until it ends.
        core.edit(|doc| doc.clear_pad(17));
        core.clear_history();
        core.press_pointer(13, 0.5);
        audio(|| render(&mut player, &core, 4096));
        core.release_pointer();
        core.collect_garbage();
        audio(|| {
            for _ in 0..100 {
                render(&mut player, &core, 256);
            }
        });
        core.collect_garbage();

        // Auditions replaced, stopped and ending by themselves.
        core.audition(&short);
        audio(|| render(&mut player, &core, 256));
        core.audition(&long);
        let end = Instant::now() + Duration::from_secs(20);
        while audio(|| render(&mut player, &core, 256)) == 0.0 {
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(2));
        }
        core.stop_audition();
        audio(|| render(&mut player, &core, 1024));
        core.audition(&short);
        audio(|| render(&mut player, &core, 8192));
        core.collect_garbage();

        // And back again, for the next round.
        core.edit(|doc| {
            doc.add_layer(17, LayerDoc::file(&long));
        });
        wait_until_audible(&mut player, &core, 17);
        core.all_off();
        audio(|| render(&mut player, &core, 2048));
        core.collect_garbage();
        assert_eq!(counted(), before, "round {round}: {} allocations or frees on the audio thread", counted() - before);
    }
    core.shutdown();
}

// ---- through CLAP -------------------------------------------------------------------------

struct HostShared;

impl SharedHandler<'_> for HostShared {
    fn request_restart(&self) {}
    fn request_process(&self) {}
    fn request_callback(&self) {}
}

struct HostMain;

impl MainThreadHandler<'_> for HostMain {}

struct TestHost;

impl HostHandlers for TestHost {
    type Shared<'a> = HostShared;
    type MainThread<'a> = HostMain;
    type AudioProcessor<'a> = ();
}

#[test]
fn processing_neither_allocates_nor_frees_whatever_the_host_sends() {
    let dir = TempDir::new("clap");
    let file = dir.wav("hit", 6000);
    // SAFETY: the descriptor is the plugin's own static entry point.
    let entry = unsafe { PluginEntry::load_from_raw(&pads::clap_entry, c"/test/pads.clap") }.unwrap();
    let info = HostInfo::new("test host", "dsds", "", "0").unwrap();
    let id = CString::new(pads::PLUGIN_ID).unwrap();
    let mut instance = PluginInstance::<TestHost>::new(|_| HostShared, |_| HostMain, &entry, &id, &info).unwrap();
    let config = PluginAudioConfiguration { sample_rate: SR, min_frames_count: 1, max_frames_count: 2048 };
    let mut processor = instance.activate(|_, _| (), config).unwrap().start_processing().unwrap();
    let mut ports = AudioPorts::with_capacity(32, 16);
    let mut buffers = vec![[vec![0.0f32; 2048], vec![0.0f32; 2048]]; 16];

    let states: Vec<Vec<u8>> = (0..3)
        .map(|k| {
            let mut doc = Document::factory();
            doc.add_layer(k, LayerDoc::file(&file));
            doc.pads[k + 1].set("output", 2.0 + k as f32);
            let p = Params::new(&DEFS);
            p.set(params::GLUE, 0.3 * k as f64);
            save_state(&p, &doc)
        })
        .collect();

    let before = counted();
    let mut seen = 0.0f32;
    for round in 0..40 {
        if round % 10 == 5 {
            let mut plugin = instance.plugin_handle();
            let state = plugin.get_extension::<clack_extensions::state::PluginState>().unwrap();
            state.load(&mut plugin, &mut &states[round / 10 % states.len()][..]).unwrap();
        }
        let frames = [256, 1, 2048, 37, 1000][round % 5];
        let mut events = EventBuffer::new();
        let key = |k: u8| Pckn::new(0u16, 0u16, u16::from(k), 0u32);
        for (i, k) in (36..52u8).enumerate() {
            let at = (i * 13 % frames.max(1)) as u32;
            events.push(&NoteOnEvent::new(at, key(k), 0.8));
        }
        events.push(&MidiEvent::new(0, 0, [0x90, 40, 100]));
        events.push(&ParamValueEvent::new(0, ClapId::new(1), Pckn::match_all(), -6.0 - round as f64 % 7.0));
        events.push(&ParamValueEvent::new(0, ClapId::new(7), Pckn::match_all(), (round % 3) as f64 * 0.4));
        events.push(&ParamValueEvent::new(0, ClapId::new(100), Pckn::match_all(), -3.0));
        events.push(&NoteOffEvent::new(0, key(36), 0.0));
        if round % 7 == 3 {
            events.push(&MidiEvent::new(0, 0, [0xB0, 123, 0]));
        }
        let mut out_events = EventBuffer::new();
        let input = InputEvents::from_buffer(&events);
        let mut output = OutputEvents::from_buffer(&mut out_events);
        let given = if round % 4 == 1 { 1 } else { 16 };
        let mut outputs = ports.with_output_buffers(buffers.iter_mut().take(given).map(|[l, r]| AudioPortBuffer {
            latency: 0,
            channels: AudioPortBufferType::f32_output_only([&mut l[..frames], &mut r[..frames]]),
        }));
        let inputs = InputAudioBuffers::empty();
        audio(|| processor.process(&inputs, &mut outputs, &input, &mut output, None, None)).unwrap();
        let peak = buffers.iter().flatten().flat_map(|c| &c[..frames]).fold(0.0f32, |m, v| m.max(v.abs()));
        seen = seen.max(peak);
        instance.call_on_main_thread_callback();
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(seen > 0.0, "it played");
    assert_eq!(counted(), before, "{} allocations or frees while processing", counted() - before);
    instance.deactivate(processor.stop_processing());
}

#[test]
fn kits_that_a_host_loads_while_it_plays_neither_allocate_nor_free_on_the_audio_thread() {
    use plugin_host::Event;
    let mut plugin = hosted::hosted();
    let mut playing = hosted::Playing::new(&mut plugin);
    let (before, mut loudest) = (counted(), 0.0f32);
    for round in 0..3 {
        for index in 0..plugin.sounds().len() {
            let hits: [Event; 16] = std::array::from_fn(|pad| Event::note_on(pad as u32, 36 + pad as i16, 0.9));
            loudest = audio(|| playing.block(&hits).iter().fold(loudest, |m, v| m.max(v.abs())));
            plugin.load_sound(index).unwrap();
            for _ in 0..4 {
                loudest = audio(|| playing.block(&[]).iter().fold(loudest, |m, v| m.max(v.abs())));
                plugin.poll();
            }
            assert_eq!(counted(), before, "round {round}, kit {index}: {} allocations or frees", counted() - before);
        }
    }
    assert!(loudest > 0.05, "it played: {loudest}");
    plugin.deactivate(playing.processor).unwrap();
}
