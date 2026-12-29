//! The audio thread never allocates or frees: every allocation and every free made on a watched
//! thread while it does audio-thread work is counted.

use clack_extensions::state::PluginState;
use clack_host::events::event_types::{MidiEvent, NoteChokeEvent, NoteExpressionEvent, NoteExpressionType, NoteOffEvent, NoteOnEvent, ParamValueEvent};
use clack_host::prelude::*;
use plugin_kit::Edit;
use sweep::core::Core;
use sweep::processor::Player;
use sweep_engine::params::{self, TABLE};
use sweep_engine::{factory_patches, Patch};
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

// SAFETY: every call goes to the system's allocator as it came; counting changes nothing.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note();
        // SAFETY: the caller's promises are passed on.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        note();
        // SAFETY: as above.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        note();
        // SAFETY: as above.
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

/// Everything on, everything moving.
fn everything() -> Patch {
    let mut patch = factory_patches().remove(0).pick("direction", "Backwards").pick("length", "4 beats");
    for key in ["noise_level", "tone_level", "tone_voices", "pulse_depth", "rush", "alarm", "sub_level", "body_level", "smear", "ring_level"] {
        patch = patch.with(key, 7.0);
    }
    patch
}

#[test]
fn the_audio_thread_neither_allocates_nor_frees_while_the_sound_is_edited() {
    let core = Core::with_folder(None);
    let mut player = Player::new(&core, SR);
    let (mut l, mut r) = (vec![0.0f32; 1024], vec![0.0f32; 1024]);
    let before = counted();
    let mut peak = 0.0f32;
    let mut run = |player: &mut Player, blocks: usize| {
        audio(|| {
            for _ in 0..blocks {
                player.receive(&core);
                player.render(&core, 0, &mut l, &mut r);
                peak = l.iter().chain(&r).fold(peak, |m, v| m.max(v.abs()));
            }
        });
    };
    for round in 0..12usize {
        core.press_pointer(36 + round as u8, 0.9);
        run(&mut player, 4);
        match round % 4 {
            0 => core.load_patch(&everything(), None),
            1 => core.step_sound(round as isize),
            2 => {
                core.undo();
                core.undo();
                core.redo();
            }
            _ => core.params_set(&[(params::NOISE_HIGH_TO, 4000.0), (params::PULSE_RATE, 5.0)]),
        }
        run(&mut player, 4);
        core.param_edit(params::SUB_LEVEL, Edit::Begin);
        core.param_edit(params::SUB_LEVEL, Edit::Value(0.8));
        run(&mut player, 2);
        core.param_edit(params::SUB_LEVEL, Edit::End);
        core.release_pointer();
        if round % 4 == 3 {
            core.all_off();
        }
        run(&mut player, 2);
        assert_eq!(counted(), before, "round {round}: {} allocations or frees on the audio thread", counted() - before);
    }
    core.press_pointer(48, 0.9);
    for (i, sound) in core.sounds().iter().enumerate() {
        core.load_sound(&sound.id).unwrap();
        run(&mut player, 2);
        assert_eq!(counted(), before, "sound {i}");
    }
    audio(|| player.engine.reset());
    assert_eq!(counted(), before);
    assert!(peak > 0.05, "it played");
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
    // The instance looks for the user's presets: not the real ones.
    std::env::set_var("XDG_DATA_HOME", std::env::temp_dir().join("sweep-realtime-tests-no-presets"));
    // SAFETY: the descriptor is the plugin's own static entry point.
    let entry = unsafe { PluginEntry::load_from_raw(&sweep::clap_entry, c"/test/sweep.clap") }.unwrap();
    let info = HostInfo::new("test host", "dsds", "", "0").unwrap();
    let id = CString::new(sweep::PLUGIN_ID).unwrap();
    let mut instance = PluginInstance::<TestHost>::new(|_| HostShared, |_| HostMain, &entry, &id, &info).unwrap();
    let config = PluginAudioConfiguration { sample_rate: SR, min_frames_count: 1, max_frames_count: 2048 };
    let mut processor = instance.activate(|_, _| (), config).unwrap().start_processing().unwrap();
    let mut ports = AudioPorts::with_capacity(2, 1);
    let (mut l, mut r) = (vec![0.0f32; 2048], vec![0.0f32; 2048]);
    let states = [everything().to_json(), factory_patches()[12].to_json(), Patch::init().to_json()];

    let before = counted();
    let mut seen = 0.0f32;
    for round in 0..60usize {
        if round % 10 == 5 {
            let mut plugin = instance.plugin_handle();
            let state = plugin.get_extension::<PluginState>().unwrap();
            state.load(&mut plugin, &mut states[round / 10 % states.len()].as_bytes()).unwrap();
        }
        let frames = [256, 1, 2048, 37, 1000][round % 5];
        let at = |i: usize| (i * 13 % frames) as u32;
        let key = |k: u8| Pckn::new(0u16, 0u16, u16::from(k), 0u32);
        let mut list: Vec<(u32, usize)> = (0..24).map(|i| (at(i), i)).collect();
        list.sort();
        let mut events = EventBuffer::new();
        for (time, i) in list {
            let k = 30 + ((round + i) % 60) as u8;
            match i % 12 {
                0 | 1 => events.push(&NoteOnEvent::new(time, key(k), 0.8)),
                2 => events.push(&NoteOffEvent::new(time, key(k.wrapping_sub(1)), 0.0)),
                3 => events.push(&NoteExpressionEvent::new(time, key(k), NoteExpressionType::Tuning, 3.0)),
                4 => events.push(&NoteExpressionEvent::new(time, Pckn::match_all(), NoteExpressionType::Pressure, 0.6)),
                5 => events.push(&MidiEvent::new(time, 0, [0xe0, 5, (round % 128) as u8])),
                6 => events.push(&MidiEvent::new(time, 0, [0xb0, 64, if round % 2 == 0 { 127 } else { 0 }])),
                7 => events.push(&MidiEvent::new(time, 0, [0xd0, 90, 0])),
                8 => events.push(&MidiEvent::new(time, 0, [0x90, 88, 100])),
                9 => events.push(&NoteChokeEvent::new(time, key(k))),
                _ => {
                    // Every parameter gets its turn, at any value but the volume.
                    let p = &TABLE[(round * 24 + i) * 7 % TABLE.len()];
                    if p.spec.key != "volume" {
                        let value = p.spec.from_normalized((i * 37 % 100) as f32 / 99.0);
                        events.push(&ParamValueEvent::new(time, ClapId::new(p.id), Pckn::match_all(), f64::from(value)));
                    }
                }
            }
        }
        let mut out_events = EventBuffer::new();
        let input = InputEvents::from_buffer(&events);
        let mut output = OutputEvents::from_buffer(&mut out_events);
        let channels = if round % 4 == 1 { vec![&mut l[..frames]] } else { vec![&mut l[..frames], &mut r[..frames]] };
        let mut outputs = ports.with_output_buffers([AudioPortBuffer { latency: 0, channels: AudioPortBufferType::f32_output_only(channels) }]);
        let inputs = InputAudioBuffers::empty();
        audio(|| processor.process(&inputs, &mut outputs, &input, &mut output, None, None)).unwrap();
        assert!(l[..frames].iter().all(|v| v.is_finite()), "round {round}");
        seen = l[..frames].iter().fold(seen, |m, v| m.max(v.abs()));
        instance.call_on_main_thread_callback();
    }
    assert!(seen > 0.0, "it played");
    assert_eq!(counted(), before, "{} allocations or frees while processing", counted() - before);
    audio(|| processor.reset());
    assert_eq!(counted(), before);
    instance.deactivate(processor.stop_processing());
}
