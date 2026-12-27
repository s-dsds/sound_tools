//! The plugin's audio thread neither allocates nor frees, whatever the editor does meanwhile.
//! Allocations are counted by thread; the edits happen on another one.

use horns::core::Core;
use horns::processor::Player;
use horns_engine::params::index_of;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

struct Counting;

thread_local! {
    // By thread: the test harness has one of its own, which prints.
    static CALLS: Cell<usize> = const { Cell::new(0) };
}

fn count() {
    CALLS.with(|c| c.set(c.get() + 1));
}

// SAFETY: every call goes on to the system's allocator as it came.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count();
        // SAFETY: the caller keeps the contract of `alloc`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        count();
        // SAFETY: the caller keeps the contract of `dealloc`.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        count();
        // SAFETY: the caller keeps the contract of `realloc`.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

#[test]
fn the_audio_thread_neither_allocates_nor_frees_while_the_sound_is_edited() {
    let core = Core::with_folder(None);
    let mut player = Player::new(&core, 48_000.0);
    let (mut l, mut r) = ([0.0f32; 512], [0.0f32; 512]);
    let presets = core.presets();
    let volume = index_of("volume").unwrap();
    let mut peak = 0.0f32;
    for round in 0..24usize {
        core.press_pointer(52 + round as u8, 0.9);
        match round % 4 {
            0 => core.load_preset(&presets[round % presets.len()].id).unwrap(),
            1 => core.param_set(volume, -6.0 - round as f64),
            2 => drop(core.undo()),
            _ => drop(core.redo()),
        }
        let before = CALLS.with(Cell::get);
        for block in 0..6 {
            player.receive(&core);
            match block {
                1 => player.midi([0x90, 60 + round as u8 % 12, 100]),
                2 => player.midi([0xb0, 64, if round % 2 == 0 { 127 } else { 0 }]),
                3 => player.midi([0xe0, 0, 90]),
                4 => player.midi([0x80, 60 + round as u8 % 12, 0]),
                5 if round % 7 == 6 => player.midi([0xb0, 123, 0]),
                _ => {}
            }
            player.render(&core, &mut l, &mut r);
            peak = l.iter().chain(&r).fold(peak, |m, v| m.max(v.abs()));
        }
        assert_eq!(CALLS.with(Cell::get), before, "round {round}");
        if round % 3 == 0 {
            core.release_pointer();
        }
    }
    core.press_pointer(58, 0.9);
    for preset in presets.iter() {
        core.load_preset(&preset.id).unwrap();
        let before = CALLS.with(Cell::get);
        player.receive(&core);
        player.render(&core, &mut l, &mut r);
        assert_eq!(CALLS.with(Cell::get), before, "{}", preset.name);
    }
    assert!(peak > 0.05, "and it did play: {peak}");
}
