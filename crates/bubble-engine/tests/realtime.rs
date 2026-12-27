//! The audio thread never allocates or frees: whatever is played, everything was made before.

use bubble_engine::params::*;
use bubble_engine::{factory, Engine};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

struct Counting;

thread_local! {
    static WATCHED: Cell<bool> = const { Cell::new(false) };
    static EVENTS: Cell<usize> = const { Cell::new(0) };
}

fn note() {
    if WATCHED.with(Cell::get) {
        EVENTS.with(|e| e.set(e.get() + 1));
    }
}

// SAFETY: every call goes to the system's allocator unchanged.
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
}

#[global_allocator]
static GLOBAL: Counting = Counting;

fn watched<R>(work: impl FnOnce() -> R) -> usize {
    let before = EVENTS.with(Cell::get);
    WATCHED.with(|w| w.set(true));
    let result = work();
    WATCHED.with(|w| w.set(false));
    let after = EVENTS.with(Cell::get);
    drop(result);
    after - before
}

#[test]
fn the_counter_counts() {
    assert_eq!(watched(|| Box::new(7u64)), 1);
}

#[test]
fn playing_never_allocates_whatever_is_played() {
    let sounds: Vec<_> = factory().iter().map(|p| p.patch.values).collect();
    let mut engine = Engine::new(48_000.0);
    let (mut l, mut r) = (vec![0.0f32; 700], vec![0.0f32; 700]);
    let mut top = 0.0f32;
    let events = watched(|| {
        for (i, values) in sounds.iter().enumerate() {
            engine.values = *values;
            for key in 0..12u8 {
                let key = 30 + (i as u8 * 5) % 40 + 3 * key;
                engine.note_on(key, 0.8);
                engine.process(&mut l, &mut r);
                engine.note_tuning(key, 0.3 * i as f32);
                engine.note_volume(key, 0.7);
                engine.pitch_bend(0.5);
                engine.values[(i + usize::from(key)) % PARAMS] = 0.5;
                engine.process(&mut l, &mut r);
                if key % 2 == 0 {
                    engine.note_off(key);
                }
                top = l.iter().chain(&r).fold(top, |m, v| m.max(v.abs()));
            }
            top = top.max(engine.telemetry().peak[0]);
            match i % 3 {
                0 => engine.all_notes_off(),
                1 => engine.all_off(),
                _ => engine.reset(),
            }
        }
    });
    assert!(top > 0.1);
    assert_eq!(events, 0, "allocations or frees while playing");
}
