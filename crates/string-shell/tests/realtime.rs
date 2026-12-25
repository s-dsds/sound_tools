//! The audio thread never allocates or frees: every allocation and every free made on a watched
//! thread while it does audio-thread work is counted.

mod common;

use clack_host::events::event_types::NoteExpressionType;
use clack_host::prelude::*;
use common::{callback_requests, id, load, Ev, Rig};
use plugin_kit::Edit;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use string_engine::params::table;
use string_engine::patch::{Groove, Step};
use string_engine::{factory_patches, Kind, Patch};
use string_shell::core::Core;
use string_shell::processor::Player;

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

/// Every pedal on, and a pattern in every slot.
fn everything(kind: Kind) -> Patch {
    let mut patch = Patch::named(kind, "Everything", "Test").with("groove_on", 1.0);
    for p in table(kind).iter().filter(|p| p.key.ends_with("_on") && string_engine::params::exposed(kind).contains(&index(&p.key))) {
        patch.set(&p.key, 1.0);
    }
    for slot in 0..patch.grooves.len() {
        let mut groove = Groove::empty();
        for (i, step) in groove.steps.iter_mut().enumerate() {
            *step = Step {
                on: (i + slot) % 3 != 0, style: ((i + slot) % 12) as u8, velocity: 0.7, wah: 0.1 * (i % 10) as f32, ..Step::OFF
            };
        }
        patch = patch.groove(slot, groove);
    }
    patch
}

fn index(key: &str) -> usize {
    string_engine::params::index_of(key).unwrap()
}

#[test]
fn the_audio_thread_neither_allocates_nor_frees_while_the_sound_is_edited() {
    for kind in Kind::ALL {
        let core = Core::with_folder(kind, None);
        let mut player = Player::new(&core, SR, 512);
        let (mut l, mut r) = (vec![0.0f32; 1024], vec![0.0f32; 1024]);
        let before = counted();
        let mut loudest = 0.0f32;
        let mut run = |player: &mut Player, blocks: usize| {
            audio(|| {
                for _ in 0..blocks {
                    player.receive(&core);
                    player.render(&core, &mut l, &mut r, 0);
                    core.store_telemetry(&player.engine.telemetry());
                    loudest = l.iter().fold(loudest, |m, v| m.max(v.abs()));
                }
            });
        };
        let factory = factory_patches(kind);
        let low = kind.range().0;
        let shown = string_engine::params::exposed(kind);
        // Every factory sound has its turn, and every parameter moves while something plays.
        for round in 0..factory.len().max(12).max(shown.len() / 8 + 1) {
            let step = round % 12;
            core.load_patch(factory[round % factory.len()].clone());
            core.press_key(low + step as u8, 0.9);
            core.press_key(86, 1.0);
            core.press_key(kind.style_key() + step as u8, 1.0);
            run(&mut player, 4);
            match round % 5 {
                0 => core.load_patch(everything(kind)),
                1 => core.edit(|p| p.grooves[0].steps[step].on ^= true),
                2 => core.hold_keys(&[low + 5, low + 9]),
                3 => {
                    core.undo();
                    core.undo();
                    core.redo();
                }
                _ => {
                    core.let_ring();
                    core.init();
                }
            }
            run(&mut player, 4);
            let moved = shown.iter().skip(8 * round).take(8);
            for (i, &index) in moved.clone().enumerate() {
                core.param_edit(index, Edit::Begin);
                core.param_edit(index, Edit::Value(f64::from(table(kind)[index].spec.from_normalized((i * 5 % 8) as f32 / 7.0))));
            }
            core.pitch_bend(0.5);
            core.mod_wheel(0.7);
            run(&mut player, 2);
            moved.for_each(|&index| core.param_edit(index, Edit::End));
            run(&mut player, 4);
            core.release_key(low + step as u8);
            core.release_key(86);
            core.release_key(kind.style_key() + step as u8);
            if round % 4 == 3 {
                core.all_off();
            }
            run(&mut player, 2);
            assert_eq!(counted(), before, "{}, round {round}: {} allocations or frees", kind.name(), counted() - before);
        }
        assert!(loudest > 0.05, "{} played: {loudest}", kind.name());
        audio(|| player.reset(&core));
        assert_eq!(counted(), before);
        core.shutdown();
    }
}

#[test]
fn processing_neither_allocates_nor_frees_whatever_the_host_sends() {
    for kind in Kind::ALL {
        let mut rig = Rig::new(kind);
        let states: Vec<String> =
            std::iter::once(everything(kind)).chain(factory_patches(kind).iter().cloned()).map(|p| p.to_json()).collect();
        let table = table(kind);
        let (mut l, mut r) = (vec![0.0f32; 2048], vec![0.0f32; 2048]);
        let mut processor = rig.processor.take().unwrap();
        let before = counted();
        let (mut loudest, mut moved) = (0.0f32, 0);
        for round in 0..60usize.max(3 * states.len()) {
            if round % 3 == 2 {
                assert!(load(&mut rig.instance, states[round / 3 % states.len()].as_bytes()));
            }
            let frames = [256, 1, 2048, 37, 1000][round % 5];
            let mut list: Vec<(u32, usize)> = (0..24).map(|i| ((i * 13 % frames) as u32, i)).collect();
            list.sort();
            let mut events = EventBuffer::new();
            for (time, i) in list {
                // From the style keys to the right hand.
                let k = 20 + ((round + i) % 76) as u8;
                let event = match i % 12 {
                    0 | 1 => Ev::On(k, 0.8),
                    2 => Ev::Off(k - 1),
                    3 => Ev::Express(k, NoteExpressionType::Tuning, 3.0),
                    4 => Ev::Express(k, NoteExpressionType::Pressure, 0.6),
                    5 => Ev::Midi([0xe0, 5, (round % 128) as u8]),
                    6 => Ev::Midi([0xb0, 64, if round % 2 == 0 { 127 } else { 0 }]),
                    7 => Ev::Midi([0xd0, 90, 0]),
                    8 => Ev::Midi([0x90, 88, 100]),
                    9 => Ev::Choke(k),
                    _ => {
                        // Every parameter gets its turn, at any value.
                        let index = moved % table.len();
                        moved += 1;
                        Ev::Param(index, f64::from(table[index].spec.from_normalized((i * 37 % 100) as f32 / 99.0)))
                    }
                };
                event.push(&mut events, time);
            }
            let mut out_events = EventBuffer::new();
            let input = InputEvents::from_buffer(&events);
            let mut output = OutputEvents::from_buffer(&mut out_events);
            let channels = if round % 4 == 1 { vec![&mut l[..frames]] } else { vec![&mut l[..frames], &mut r[..frames]] };
            let mut outputs = rig.ports.with_output_buffers([AudioPortBuffer {
                latency: 0, channels: AudioPortBufferType::f32_output_only(channels),
            }]);
            let inputs = InputAudioBuffers::empty();
            let song = common::transport_at(120.0, round as f64 * 0.1);
            let song = (round % 7 != 0).then_some(&song);
            audio(|| processor.process(&inputs, &mut outputs, &input, &mut output, None, song)).unwrap();
            assert!(l[..frames].iter().all(|v| v.is_finite() && v.abs() <= 1.0), "{}, round {round}", kind.name());
            loudest = l[..frames].iter().fold(loudest, |m, v| m.max(v.abs()));
            rig.instance.call_on_main_thread_callback();
        }
        assert!(loudest > 0.05 && moved > table.len(), "{} played: {loudest}, {moved} movements", kind.name());
        assert_eq!(counted(), before, "{}: {} allocations or frees while processing", kind.name(), counted() - before);
        audio(|| processor.reset());
        assert_eq!(counted(), before);
        assert!(callback_requests(&rig.instance) > 0, "the names of the right hand keys changed with {:?}", id(0));
        rig.processor = Some(processor);
    }
}
