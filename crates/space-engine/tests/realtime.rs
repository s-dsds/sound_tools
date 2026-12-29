//! Nothing allocates once made: every allocation and every free on the watched thread is counted.

mod common;
use common::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use space_engine::params::PARAMS;
use space_engine::{Settings, Space};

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

    let mut space = Space::new(SR);
    let mut rng = Rng(7);
    let mut x = [pink(512, -10.0, 1), pink(512, -10.0, 2)];
    let before = COUNT.get();
    for round in 0..200 {
        // Switches and choices change too: each takes another path.
        let places = PARAMS.each_ref().map(|_| (0.5 + 0.5 * rng.next()) as f32);
        space.set(&Settings::from_fn(|i| PARAMS[i].spec.from_normalized(places[i])));
        let [l, r] = &mut x;
        space.process(l, r);
        let _ = space.telemetry();
        if round == 150 {
            // It rests, too.
            space.set(&Settings::default().with(space_engine::params::DECAY, 0.15));
            x.iter_mut().for_each(|x| x.fill(0.0));
            (0..200).for_each(|_| {
                let [l, r] = &mut x;
                space.process(l, r);
            });
            space.reset();
        }
    }
    assert_eq!(COUNT.get(), before);
}
