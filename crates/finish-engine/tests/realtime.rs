//! Nothing allocates once made: every allocation and every free on the watched thread is counted.

mod common;
use common::*;
use finish_engine::params::PARAMS;
use finish_engine::{Finish, Settings};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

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

    let mut finish = Finish::new(SR);
    let watch = finish.watch();
    let mut rng = Rng(7);
    let mut x = [pink(512, -10.0, 1), pink(512, -10.0, 2)];
    let before = COUNT.get();
    for round in 0..200 {
        // Switches and choices change too: each takes another path.
        let places = PARAMS.each_ref().map(|_| (0.5 + 0.5 * rng.next()) as f32);
        finish.set(&Settings::from_fn(|i| PARAMS[i].spec.from_normalized(places[i])));
        let [l, r] = &mut x;
        finish.process(l, r);
        let _ = finish.telemetry();
        if round == 150 {
            finish.reset();
        }
        if round % 40 == 0 {
            finish.forget();
        }
    }
    assert_eq!(COUNT.get(), before);
    drop(watch);
    assert_eq!(COUNT.get(), before, "the effect still has it");
}
