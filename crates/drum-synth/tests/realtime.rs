//! Nothing a voice does once created allocates: every allocation in this test binary is counted.

use drum_synth::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

struct Counting;

static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::SeqCst);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::SeqCst);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

#[test]
fn starting_rendering_choking_and_releasing_never_allocate() {
    let sounds = factory_sounds();
    let mut voice = Voice::new(48_000.0);
    let (mut l, mut r) = ([0.0f32; 100], [0.0f32; 100]);
    let before = ALLOCATIONS.load(Ordering::SeqCst);
    for (k, (_, s)) in sounds.iter().enumerate() {
        voice.start(s, Hit { velocity: 0.9, vary: 0.5, seed: k as u32, tune: 1.0 });
        for i in 0..50 {
            voice.render(&mut l, &mut r);
            if i == 30 {
                voice.release();
                voice.choke(0.01);
            }
        }
    }
    let after = ALLOCATIONS.load(Ordering::SeqCst);
    assert_eq!(after, before, "the voice allocated {} times", after - before);
}
