//! Nothing allocates once created: every allocation in this test binary is counted.

mod common;
use common::*;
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
fn setting_processing_and_resetting_never_allocate() {
    use bass_fx::*;
    let mut units = Unit::all(48_000.0);
    let mut split = Split::new(48_000.0);
    let (mut up, mut down) = (Up2::new(), Down2::new());
    let mut rng = Rng(7);
    let (mut l, mut r) = ([0.0f32; 64], [0.0f32; 64]);
    let before = ALLOCATIONS.load(Ordering::SeqCst);
    for round in 0..40 {
        for (_, u) in &mut units {
            // The kinds change too: that takes another path.
            match u {
                Unit::Filter(_, k) => *k = FilterKind::from_index((*k as usize + round % 2) % FilterKind::ALL.len()),
                Unit::Dist(_, k) => *k = DistKind::from_index((*k as usize + round % 2) % 9),
                Unit::Phaser(_, k) => *k = PhaserKind::from_index((*k as usize + round % 2) % 3),
                _ => {}
            }
            u.set(|| rng.unit());
            l.iter_mut().chain(&mut r).enumerate().for_each(|(i, v)| *v = (i % 40) as f32 / 40.0 - 0.5);
            u.process(&mut l, &mut r);
            if round == 30 {
                u.reset();
            }
        }
        let mut low = [0.0f32; 64];
        split.set(&SplitSettings { freq: 40.0 + round as f32 * 5.0 });
        split.process(&mut l, &mut r, &mut low);
        let (mut a, mut b) = ([0.0f32; 128], [0.0f32; 128]);
        up.process([&l, &r], [&mut a, &mut b]);
        down.process([&a, &b], [&mut l, &mut r]);
    }
    let after = ALLOCATIONS.load(Ordering::SeqCst);
    assert_eq!(after, before, "{} allocations", after - before);
}
