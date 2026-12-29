//! Nothing allocates once made: every allocation and every free on the watched thread is counted.

mod common;
use common::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use duck_engine::params::PARAMS;
use duck_engine::{Duck, Settings, Song};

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

    let mut duck = Duck::new(SR);
    let watch = duck.watch();
    let mut rng = Rng(7);
    let mut x = [noise(512, -10.0, 1), noise(512, -10.0, 2)];
    let key = noise(512, -10.0, 3);
    let before = COUNT.get();
    for round in 0..200 {
        // Switches and choices change too: each takes another path.
        let places = PARAMS.each_ref().map(|_| (0.5 + 0.5 * rng.next()) as f32);
        duck.set(&Settings::from_fn(|i| PARAMS[i].spec.from_normalized(places[i])));
        if round % 7 == 0 {
            duck.note(rng.next());
        }
        let [l, r] = &mut x;
        // With and without a key, and with one that ends early.
        let part = &key[..[0, 100, 512][round % 3]];
        duck.process(l, r, (round % 4 != 3).then_some([part, part]), &Song { beat: (round % 5 != 4).then_some(round as f64), tempo: 128.0 });
        let _ = duck.telemetry();
        if round == 150 {
            duck.reset();
        }
    }
    assert_eq!(COUNT.get(), before);
    drop(watch);
    assert_eq!(COUNT.get(), before, "the effect still has it");
}
