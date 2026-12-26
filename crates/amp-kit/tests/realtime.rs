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
    use amp_kit::*;
    let sr = 48_000.0;
    let mut units: Vec<_> = (0..UNITS).map(|i| one(i, sr).1).collect();
    // Those that change their kind take another path.
    let (mut wah, mut amp, mut cab) = (Wah::new(sr), Amp::new(sr), Cab::new(sr));
    let (mut spring, mut trem, mut switch) = (Spring::new(sr), Trem::new(sr), Switch::new(sr));
    let mut rng = Rng(7);
    let (mut l, mut r) = ([0.0f32; 200], [0.0f32; 200]);
    let before = ALLOCATIONS.load(Ordering::SeqCst);
    for round in 0..60 {
        for u in &mut units {
            u.set(&mut || rng.unit());
            // Both sides alike at first, then not: units with one channel wake their second one there.
            let apart = if round % 20 > 9 { 7 } else { 0 };
            l.iter_mut().enumerate().for_each(|(i, v)| *v = (i % 40) as f32 / 40.0 - 0.5);
            r.iter_mut().enumerate().for_each(|(i, v)| *v = ((i + apart) % 40) as f32 / 40.0 - 0.5);
            u.process(&mut l, &mut r);
            if round == 40 {
                u.reset();
            }
        }
        wah.set(&WahSettings { model: WahModel::from_index(round / 3), ..Default::default() });
        amp.set(&AmpSettings { model: AmpModel::from_index(round / 3 % 9), ..Default::default() });
        cab.set(&CabSettings { kind: CabKind::from_index(round / 3 % 12), ..Default::default() });
        switch.mono(round % 9 > 4, &mut l, |x| wah.process(x));
        amp.process(&mut l);
        let input = l;
        cab.process(&input, &r.clone(), &mut l, &mut r);
        spring.kick(1.0);
        let input = [l, r];
        spring.process([&input[0], &input[1]], [&mut l, &mut r]);
        trem.align(0.25);
        trem.process(&mut l, &mut r);
        let _ = (spring.idle(), wah.peak_hz(), amp.sagging(), cab.curve(440.0, 0));
    }
    let after = ALLOCATIONS.load(Ordering::SeqCst);
    assert_eq!(after, before, "{} allocations", after - before);
}
