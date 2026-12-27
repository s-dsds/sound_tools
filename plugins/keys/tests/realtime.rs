//! The audio thread never allocates or frees: each time a watched thread does is counted.

mod common;

use common::*;
use keys::core::{Core, PresetId};
use keys::processor::Player;
use keys_engine::factory_patches;
use keys_engine::params::table;
use plugin_host::*;
use plugin_kit::Edit;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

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

// SAFETY: everything is handed on to the system's allocator as it came.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note();
        // SAFETY: the caller's promise is passed on.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        note();
        // SAFETY: as above.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

fn counted(work: impl FnOnce()) -> usize {
    let before = EVENTS.with(Cell::get);
    WATCHED.with(|w| w.set(true));
    work();
    WATCHED.with(|w| w.set(false));
    EVENTS.with(Cell::get) - before
}

#[test]
fn the_counter_counts() {
    assert_eq!(counted(|| drop(std::hint::black_box(Box::new(5)))), 2);
}

#[test]
fn processing_never_allocates_whatever_the_host_sends() {
    let mut plugin = load();
    let states: Vec<String> = factory_patches().iter().step_by(5).map(|p| p.to_json()).collect();
    let mut rig = Rig::new(&mut plugin);
    let (mut left, mut right) = (vec![0.0f32; LARGEST], vec![0.0f32; LARGEST]);
    let mut loudest = 0.0f32;
    for round in 0..60usize {
        if round % 6 == 3 {
            plugin.load_state(states[round / 6 % states.len()].as_bytes()).unwrap();
        }
        let frames = [256, 1, LARGEST, 37, 1000][round % 5];
        let mut events: Vec<Event> = (0..24)
            .map(|i| {
                let (at, key) = ((i * 13 % frames) as u32, 30 + ((round + i) % 60) as i16);
                match i % 8 {
                    0 | 1 => Event::note_on(at, key, 0.8),
                    2 => Event::note_off(at, key - 1),
                    3 => Event::new(at, EventKind::NoteExpression { note: NoteAddress::ALL, expression: Expression::Tuning, value: 0.3 }),
                    4 => Event::midi(at, [0xe0, 5, (round % 128) as u8]),
                    5 => Event::midi(at, [0xb0, 64, if round % 2 == 0 { 127 } else { 0 }]),
                    6 => Event::new(at, EventKind::NoteChoke { note: NoteAddress::key(key) }),
                    _ => {
                        let p = &table()[(round * 24 + i) % table().len()];
                        let value = if p.key == "master_volume" { -10.0 } else { p.spec.from_normalized((i * 37 % 100) as f32 / 99.0) };
                        Event::param(at, p.id, f64::from(value))
                    }
                }
            })
            .collect();
        events.sort_by_key(|e| e.frame);
        let count = counted(|| rig.block([&mut left[..frames], &mut right[..frames]], &events));
        assert_eq!(count, 0, "round {round}");
        assert!(left[..frames].iter().all(|x| x.is_finite() && x.abs() <= 1.0));
        loudest = left[..frames].iter().fold(loudest, |m, x| m.max(x.abs()));
    }
    assert!(loudest > 0.01, "it played");
}

#[test]
fn nor_while_the_sound_is_edited_in_the_window() {
    let core = Core::with_folder(None);
    let mut player = Player::new(&core, RATE, 512);
    let (mut l, mut r) = (vec![0.0f32; 512], vec![0.0f32; 512]);
    for round in 0..20 {
        core.press_key(40 + round, 0.9);
        core.param_edit(3, Edit::Begin);
        core.param_edit(3, Edit::Value(0.5));
        core.param_edit(3, Edit::End);
        core.load_preset(&PresetId::Factory(usize::from(round))).unwrap();
        core.undo();
        core.pitch_bend(0.5);
        core.release_key(39 + round);
        let count = counted(|| {
            for _ in 0..4 {
                player.receive(&core);
                player.render(&core, &mut l, &mut r);
            }
        });
        assert_eq!(count, 0, "round {round}");
    }
    core.press_key(48, 0.9);
    for preset in core.presets().iter() {
        core.load_preset(&preset.id).unwrap();
        let count = counted(|| {
            player.receive(&core);
            player.render(&core, &mut l, &mut r);
        });
        assert_eq!(count, 0, "{}", preset.name);
    }
    assert!(core.take_peaks()[0] > 0.01, "it played and said so");
    assert_eq!(counted(|| player.reset()), 0);
}
