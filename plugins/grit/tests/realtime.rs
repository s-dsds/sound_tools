//! The audio thread never allocates or frees: each time a watched thread does is counted.

mod common;

use common::*;
use grit::params::{self, DEFS};
use grit_engine::factory_presets;
use plugin_host::*;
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
fn playing_changing_and_holding_never_allocates() {
    let mut plugin = load();
    let mut rig = Rig::new(&mut plugin);
    let [mut left, mut right] = music(LARGEST);
    for (n, preset) in factory_presets().iter().enumerate() {
        let mut events = sets(&preset.settings);
        events.push(Event::note_on(100, 60, 1.0));
        events.push(Event::param(333, DEFS[params::PITCH].id, n as f64 % 12.0 - 6.0));
        let release = [Event::note_off(7, 60), Event::midi(8, [0xb0, 123, 0])];
        let count = counted(|| {
            for block in 0..6 {
                let now = match block {
                    0 => &events[..],
                    4 => &release[..],
                    _ => &[],
                };
                rig.block([&mut left, &mut right], now);
            }
        });
        assert_eq!(count, 0, "{}", preset.name);
    }
    for index in 0..plugin.sounds().len() {
        plugin.load_sound(index).unwrap();
        assert_eq!(counted(|| rig.block([&mut left, &mut right], &[])), 0, "{index}");
    }
}
