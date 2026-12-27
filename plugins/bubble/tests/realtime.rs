//! The audio thread never allocates or frees: every allocation and every free made on a watched
//! thread while it does audio-thread work is counted.

use bubble::core::Core;
use bubble::processor::Player;
use bubble_engine::factory;
use bubble_engine::params::{MODEL, PARAMS, SWELL, TABLE, VOLUME};
use clack_host::events::event_types::{
    MidiEvent, NoteChokeEvent, NoteExpressionEvent, NoteExpressionType, NoteOffEvent, NoteOnEvent, ParamValueEvent,
};
use clack_host::prelude::*;
use plugin_kit::Edit;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::ffi::CString;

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

// SAFETY: everything is passed on to the system's allocator unchanged.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note();
        // SAFETY: the caller keeps the contract, which is the same one.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        note();
        // SAFETY: the caller keeps the contract, which is the same one.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        note();
        // SAFETY: the caller keeps the contract, which is the same one.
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

#[test]
fn the_audio_thread_neither_allocates_nor_frees_while_the_sound_is_edited() {
    let core = Core::with_folder(None);
    let mut player = Player::new(&core, SR);
    let (mut l, mut r) = (vec![0.0f32; 1024], vec![0.0f32; 1024]);
    let before = counted();
    let mut peak = 0.0f32;
    let mut run = |blocks: usize| {
        audio(|| {
            for _ in 0..blocks {
                player.receive(&core);
                player.render(&core, &mut l, &mut r);
                peak = l.iter().chain(&r).fold(peak, |m, v| m.max(v.abs()));
            }
        });
    };
    for round in 0..12u8 {
        core.press_key(36 + round, 0.9);
        run(4);
        match round % 3 {
            0 => core.load_patch(&factory()[usize::from(round)].patch, None),
            1 => core.undo(),
            _ => core.redo(),
        }
        core.param_edit(SWELL, Edit::Begin);
        core.param_edit(SWELL, Edit::Value(0.5 + 0.04 * f64::from(round)));
        run(4);
        core.param_edit(SWELL, Edit::End);
        core.param_set(MODEL, f64::from(round % 2));
        core.release_key(36 + round);
        run(4);
        assert_eq!(counted(), before, "round {round}");
    }
    core.press_key(60, 0.9);
    for preset in core.presets().iter() {
        core.load_preset(&preset.id).unwrap();
        let count = counted();
        run(2);
        assert_eq!(counted(), count, "{}", preset.name);
    }
    assert!(peak > 0.02, "it played");
}

struct Quiet;

impl SharedHandler<'_> for Quiet {
    fn request_restart(&self) {}
    fn request_process(&self) {}
    fn request_callback(&self) {}
}

struct TestHost;

impl HostHandlers for TestHost {
    type Shared<'a> = Quiet;
    type MainThread<'a> = ();
    type AudioProcessor<'a> = ();
}

#[test]
fn processing_neither_allocates_nor_frees_whatever_the_host_sends() {
    // SAFETY: the descriptor is the plugin's own static entry point.
    let entry = unsafe { PluginEntry::load_from_raw(&bubble::clap_entry, c"/test/bubble.clap") }.unwrap();
    let info = HostInfo::new("test host", "dsds", "", "0").unwrap();
    let id = CString::new(bubble::PLUGIN_ID).unwrap();
    let mut instance = PluginInstance::<TestHost>::new(|_| Quiet, |_| (), &entry, &id, &info).unwrap();
    let config = PluginAudioConfiguration { sample_rate: SR, min_frames_count: 1, max_frames_count: 2048 };
    let mut processor = instance.activate(|_, _| (), config).unwrap().start_processing().unwrap();
    let mut ports = AudioPorts::with_capacity(2, 1);
    let (mut l, mut r) = (vec![0.0f32; 2048], vec![0.0f32; 2048]);
    let before = counted();
    let mut seen = 0.0f32;
    for round in 0..80usize {
        let frames = [256, 1, 2048, 37, 1000][round % 5];
        let key = |k: u8| Pckn::new(0u16, 0u16, u16::from(k), 0u32);
        let mut list: Vec<(u32, usize)> = (0..24).map(|i| ((i * 13 % frames) as u32, i)).collect();
        list.sort();
        let mut events = EventBuffer::new();
        for (time, i) in list {
            let k = 30 + ((round + i) % 60) as u8;
            match i % 11 {
                0 | 1 => events.push(&NoteOnEvent::new(time, key(k), 0.8)),
                2 => events.push(&NoteOffEvent::new(time, key(k - 1), 0.0)),
                3 => events.push(&NoteExpressionEvent::new(time, key(k), NoteExpressionType::Tuning, 3.0)),
                4 => events.push(&NoteExpressionEvent::new(time, Pckn::match_all(), NoteExpressionType::Volume, 0.6)),
                5 => events.push(&MidiEvent::new(time, 0, [0xe0, 5, (round % 128) as u8])),
                6 => events.push(&MidiEvent::new(time, 0, [0xb0, 64, if round % 2 == 0 { 127 } else { 0 }])),
                7 => events.push(&MidiEvent::new(time, 0, [0xb0, 1, (round * 50 % 128) as u8])),
                8 => events.push(&NoteChokeEvent::new(time, key(k))),
                _ => {
                    // Every parameter gets its turn, at any value but the volume.
                    let index = (round * 24 + i) * 7 % PARAMS;
                    if index != VOLUME {
                        let value = TABLE[index].spec.from_normalized((i * 37 % 100) as f32 / 99.0);
                        let id = ClapId::new(TABLE[index].id);
                        events.push(&ParamValueEvent::new(time, id, Pckn::match_all(), f64::from(value)));
                    }
                }
            }
        }
        // Room for what the plugin tells: a host's own list does not allocate either.
        let mut told = EventBuffer::with_capacity(64);
        let input = InputEvents::from_buffer(&events);
        let mut output = OutputEvents::from_buffer(&mut told);
        let channels = if round % 4 == 1 { vec![&mut l[..frames]] } else { vec![&mut l[..frames], &mut r[..frames]] };
        let channels = AudioPortBufferType::f32_output_only(channels);
        let mut outputs = ports.with_output_buffers([AudioPortBuffer { latency: 0, channels }]);
        let inputs = InputAudioBuffers::empty();
        audio(|| processor.process(&inputs, &mut outputs, &input, &mut output, None, None)).unwrap();
        assert!(l[..frames].iter().all(|v| v.is_finite() && v.abs() <= 1.0), "round {round}");
        seen = l[..frames].iter().fold(seen, |m, v| m.max(v.abs()));
    }
    assert!(seen > 0.02, "it played");
    assert_eq!(counted(), before, "{} allocations or frees while processing", counted() - before);
    audio(|| processor.reset());
    assert_eq!(counted(), before);
    instance.deactivate(processor.stop_processing());
}
