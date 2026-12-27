//! The audio thread never allocates or frees: every allocation and every free made on a watched
//! thread while it does audio-thread work is counted.

#[path = "common/hosted.rs"]
mod hosted;

use bass_engine::patch::{TableRef, UserTable};
use bass_engine::{factory_patches, Patch, Source};
use clack_extensions::state::PluginState;
use clack_host::events::event_types::{MidiEvent, NoteChokeEvent, NoteExpressionEvent, NoteExpressionType, NoteOffEvent, NoteOnEvent, ParamValueEvent};
use clack_host::prelude::*;
use growl::core::Core;
use growl::processor::Player;
use plugin_kit::Edit;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::ffi::CString;
use std::sync::Arc;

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

/// Everything on, everything moving.
fn everything() -> Patch {
    let mut patch = Patch::named("Everything", "Test").on(&[
        "osc1", "osc2", "osc3", "sub", "noise", "filter1", "filter2", "dist1", "dist2", "squash", "hyper", "phaser", "fxfilter", "shifter",
        "eq", "delay", "reverb",
    ]);
    for (source, target) in [
        (Source::Wobble, "filter1_cutoff"), (Source::Lfo1, "osc1_pos"), (Source::Steps, "dist1_drive"), (Source::Lfo2, "lfo1_rate"),
        (Source::ModWheel, "fxfilter_cutoff"), (Source::Pressure, "phaser_center"), (Source::Chaos, "osc2_warp"),
    ] {
        patch = patch.route(source, target, 0.5);
    }
    patch.with("osc1_unison", 7.0).with("osc2_fm", 0.5).with("voice_drift", 0.5).with("master_pump", 0.5)
}

fn user_table(turns: f32) -> TableRef {
    let samples = (0..4 * wavetable::FRAME).map(|i| 0.5 * (turns * i as f32 / wavetable::FRAME as f32 * std::f32::consts::TAU).sin()).collect();
    TableRef::User(Arc::new(UserTable { name: "T".into(), samples }))
}

#[test]
fn the_audio_thread_neither_allocates_nor_frees_while_the_sound_is_edited() {
    let core = Core::with_folder(None);
    let mut player = Player::new(&core, SR, 512);
    let (mut l, mut r) = (vec![0.0f32; 1024], vec![0.0f32; 1024]);
    let before = counted();
    let mut peak = 0.0f32;
    let mut run = |player: &mut Player, blocks: usize| {
        audio(|| {
            for _ in 0..blocks {
                player.receive(&core);
                player.render(&core, &mut l, &mut r, 0);
                peak = l.iter().chain(&r).fold(peak, |m, v| m.max(v.abs()));
            }
        });
    };
    let factory = factory_patches();
    for round in 0..12usize {
        core.press_key(36 + round as u8, 0.9);
        core.press_key(86, 1.0);
        run(&mut player, 4);
        match round % 6 {
            0 => core.load_patch(everything()),
            1 => core.edit(|p| p.tables[0] = user_table(1.0 + round as f32)),
            2 => core.load_patch(factory[round % factory.len()].clone()),
            3 => core.randomize(round as u64, 1.0),
            4 => {
                core.undo();
                core.undo();
                core.redo();
            }
            _ => core.init(),
        }
        run(&mut player, 4);
        core.param_edit(0, Edit::Begin);
        core.param_edit(0, Edit::Value(1.0));
        core.pitch_bend(0.5);
        core.mod_wheel(0.7);
        run(&mut player, 2);
        core.param_edit(0, Edit::End);
        core.settle();
        core.collect_garbage();
        run(&mut player, 4);
        core.release_key(36 + round as u8);
        core.release_key(86);
        if round % 4 == 3 {
            core.all_off();
        }
        run(&mut player, 2);
        core.collect_garbage();
        assert_eq!(counted(), before, "round {round}: {} allocations or frees on the audio thread", counted() - before);
    }
    audio(|| player.reset(&core));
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
    std::env::set_var("XDG_DATA_HOME", std::env::temp_dir().join("growl-realtime-tests-no-presets"));
    // SAFETY: the descriptor is the plugin's own static entry point.
    let entry = unsafe { PluginEntry::load_from_raw(&growl::clap_entry, c"/test/growl.clap") }.unwrap();
    let info = HostInfo::new("test host", "dsds", "", "0").unwrap();
    let id = CString::new(growl::PLUGIN_ID).unwrap();
    let mut instance = PluginInstance::<TestHost>::new(|_| HostShared, |_| HostMain, &entry, &id, &info).unwrap();
    let config = PluginAudioConfiguration { sample_rate: SR, min_frames_count: 1, max_frames_count: 2048 };
    let mut processor = instance.activate(|_, _| (), config).unwrap().start_processing().unwrap();
    let mut ports = AudioPorts::with_capacity(2, 1);
    let (mut l, mut r) = (vec![0.0f32; 2048], vec![0.0f32; 2048]);
    let mut other = everything();
    other.tables[1] = user_table(3.0);
    let states = [everything().to_json(), other.to_json(), Patch::init().to_json()];
    let table = bass_engine::params::table();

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
                    let p = &table[(round * 24 + i) * 7 % table.len()];
                    if p.key != "master_volume" {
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
        assert!(l[..frames].iter().all(|v| v.is_finite() && v.abs() <= 1.0), "round {round}");
        seen = l[..frames].iter().fold(seen, |m, v| m.max(v.abs()));
        instance.call_on_main_thread_callback();
    }
    assert!(seen > 0.0, "it played");
    assert_eq!(counted(), before, "{} allocations or frees while processing", counted() - before);
    audio(|| processor.reset());
    assert_eq!(counted(), before);
    instance.deactivate(processor.stop_processing());
}

#[test]
fn sounds_that_a_host_loads_while_it_plays_neither_allocate_nor_free_on_the_audio_thread() {
    use plugin_host::Event;
    std::env::set_var("XDG_DATA_HOME", std::env::temp_dir().join("growl-realtime-tests-no-presets"));
    let mut plugin = hosted::hosted();
    let mut playing = hosted::Playing::new(&mut plugin);
    let (before, mut loudest) = (counted(), 0.0f32);
    for index in 0..plugin.sounds().len() {
        loudest = audio(|| playing.block(&[Event::note_on(0, 40, 0.9)]).iter().fold(loudest, |m, v| m.max(v.abs())));
        plugin.load_sound(index).unwrap();
        for _ in 0..4 {
            loudest = audio(|| playing.block(&[]).iter().fold(loudest, |m, v| m.max(v.abs())));
            plugin.poll();
        }
        assert_eq!(counted(), before, "sound {index}: {} allocations or frees", counted() - before);
    }
    assert!(loudest > 0.05, "it played: {loudest}");
    plugin.deactivate(playing.processor).unwrap();
}
