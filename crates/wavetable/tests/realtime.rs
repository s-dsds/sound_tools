//! Nothing the oscillator does allocates: every allocation in this test binary is counted.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use wavetable::*;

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
fn starting_and_rendering_with_any_warp_never_allocates() {
    let table = factory("yoi").unwrap();
    let modulator = [0.5f32; 100];
    let (mut l, mut r, mut m) = ([0.0f32; 100], [0.0f32; 100], [0.0f32; 100]);
    let before = ALLOCATIONS.load(Ordering::SeqCst);
    let mut osc = Osc::new(96_000.0);
    for (k, warp) in Warp::ALL.into_iter().enumerate() {
        for fm_mode in [FmMode::Phase, FmMode::Ring, FmMode::Am] {
            let mut target = OscTarget {
                hz: 55.0, pos: 0.0, warp, warp_amount: 0.5, fm_mode, fm: 0.5,
                unison: 1 + (k % 9) as u8, detune: 0.5, spread: 1.0, gain: [0.5; 2],
            };
            osc.start(&target, 0.0, 1.0, k as u32);
            for i in 0..20 {
                target.pos = i as f32 / 20.0;
                target.warp_amount = 1.0 - target.pos;
                osc.render(&table, &target, Some(&modulator), [&mut l, &mut r], &mut m);
            }
        }
    }
    let after = ALLOCATIONS.load(Ordering::SeqCst);
    assert_eq!(after, before, "the oscillator allocated {} times", after - before);
}
