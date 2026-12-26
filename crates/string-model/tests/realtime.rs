//! Nothing allocates once created: every allocation in this test binary is counted.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use string_model::*;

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
fn playing_setting_and_resetting_never_allocate() {
    const RATE: f64 = 48_000.0;
    let specs: Vec<_> = (0..4).map(|s| StringSpec::for_upright(0, s)).collect();
    let mut rig = Rig::new(&specs, &Support::UPRIGHT, RATE);
    let (mut upright, mut hollow) = (Body::upright(RATE), Body::hollow(RATE));
    let (mut pickup, mut bridge) = ([0.0f32; 300], [0.0f32; 300]);
    let (mut l, mut r, mut piezo) = ([0.0f32; 300], [0.0f32; 300], [0.0f32; 300]);
    let mut idle_seen = false;

    let before = ALLOCATIONS.load(Ordering::SeqCst);
    for round in 0..280usize {
        let x = (round % 11) as f64 / 10.0;
        let string = rig.string(round % 4);
        match round % 17 {
            0..=2 => string.pluck(&Pluck { place: 0.05 + 0.4 * x, strength: x, angle: 3.0 * x - 1.5, tip: Tip::hardness(x), ring_on: x }),
            3 => string.stop(12.0 * x),
            4 => string.hammer(7.0 + 5.0 * x, x),
            5 => string.pull(2.0, x),
            6 => string.slide(14.0 * x, 0.02, 1.0),
            7 => string.strike(&Strike { place: 0.5, strength: x, hard: x }),
            8 => string.touch(round % TOUCHES, Touch::palm(x)),
            9 => string.touch(round % TOUCHES, Touch::NONE),
            10 => string.bow(Some(Bow { place: 0.1, speed: 0.4 * x, press: x, hiss: x })),
            11 => string.bow(None),
            12 => string.bend(4.0 * x - 2.0),
            13 => string.damp(if round % 2 == 0 { Some(0.05) } else { None }),
            14 => string.set(&StringSettings { bright: x, sustain: x, growl: x, fretless: round % 2 == 0, noise: x }),
            15 => string.tune(30.0 + 30.0 * x),
            _ => string.reset(),
        }
        let _ = (string.is_idle(), string.swing(), string.node(3), string.length(), string.stopped_at(), string.sliding());
        rig.set_sympathy(x);
        rig.set_pickup(&PickupSettings { coils: [Coil::at(0.05 + 0.1 * x), Coil::at(0.1)], height: x, tone: x, ..Default::default() });
        upright.set(&BodySettings { size: x, wood: x, air: x, distance: x, near: x });
        if round % 9 == 0 {
            upright.knock(x, 0.8, x);
        }
        let n = 1 + (round * 37) % 300;
        rig.process(&mut pickup[..n], &mut bridge[..n]);
        upright.process(&bridge[..n], &mut l[..n], &mut r[..n], &mut piezo[..n]);
        hollow.process(&bridge[..n], &mut l[..n], &mut r[..n], &mut piezo[..n]);
        if round % 100 == 99 {
            rig.reset();
            upright.reset();
            hollow.reset();
            idle_seen |= rig.is_idle() && upright.is_idle();
        }
    }
    let after = ALLOCATIONS.load(Ordering::SeqCst);
    assert!(idle_seen, "a reset leaves it at rest");
    assert_eq!(after - before, 0, "allocations while playing");
}
