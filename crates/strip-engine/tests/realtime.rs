//! Nothing allocates once made: every allocation and every free on the watched thread is counted.

mod common;
use common::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use strip_engine::params::PARAMS;
use strip_engine::{Settings, Strip};

struct Counting;

thread_local! {
    static COUNT: Cell<usize> = const { Cell::new(0) };
}

fn note() {
    let _ = COUNT.try_with(|c| c.set(c.get() + 1));
}

// SAFETY: hands everything on to the system's allocator.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note();
        // SAFETY: as the caller promised.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        note();
        // SAFETY: as the caller promised.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

#[test]
fn setting_processing_and_resetting_never_allocate() {
    let before = COUNT.get();
    drop(Box::new([1u8; 64]));
    assert_eq!(COUNT.get(), before + 2, "the counter counts");

    let mut strip = Strip::new(SR);
    let watch = strip.watch();
    let mut rng = Rng(7);
    let mut x = [pink(512, -10.0, 1), pink(512, -10.0, 2)];
    let key = pink(512, -10.0, 3);
    let before = COUNT.get();
    for round in 0..200 {
        // Switches and choices change too: each takes another path.
        let places = PARAMS.each_ref().map(|_| (0.5 + 0.5 * rng.next()) as f32);
        strip.set(&Settings::from_fn(|i| PARAMS[i].spec.from_normalized(places[i])));
        let [l, r] = &mut x;
        // With and without a key, and with one that ends early.
        let part = &key[..[0, 100, 512][round % 3]];
        strip.process(l, r, (round % 4 != 3).then_some([part, part]));
        let _ = strip.telemetry();
        if round == 150 {
            strip.reset();
        }
    }
    assert_eq!(COUNT.get(), before);
    drop(watch);
    assert_eq!(COUNT.get(), before, "the strip still has it");
}
