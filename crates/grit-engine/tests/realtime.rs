//! The engine never allocates or frees after it is made.

mod common;

use common::*;
use grit_engine::{factory_presets, Engine};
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

fn watched(work: impl FnOnce()) -> usize {
    let before = EVENTS.with(Cell::get);
    WATCHED.with(|w| w.set(true));
    work();
    WATCHED.with(|w| w.set(false));
    EVENTS.with(Cell::get) - before
}

#[test]
fn the_counter_counts() {
    assert_eq!(watched(|| drop(std::hint::black_box(Box::new([1u8; 64])))), 2);
}

#[test]
fn playing_through_every_preset_allocates_nothing() {
    let mut engine = Engine::new(SR);
    let presets = factory_presets();
    let [mut l, mut r] = music(9_600);
    let count = watched(|| {
        for preset in &presets {
            engine.settings = preset.settings;
            engine.process(&mut l[..4_000], &mut r[..4_000], 170.0);
            engine.note_on(36);
            engine.process(&mut l[4_000..], &mut r[4_000..], 170.0);
            engine.note_off(36);
            std::hint::black_box((engine.telemetry(), engine.picture().number));
        }
        engine.all_notes_off();
        engine.reset();
        engine.process(&mut l, &mut r, 170.0);
    });
    assert_eq!(count, 0);
}
