//! The audio thread never allocates or frees: whatever a watched thread does of that is counted.

mod common;

use common::*;
use hum_tape::{Clip, Reading, Sound, Streamer};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::{Arc, Weak};
use std::time::Duration;

struct Counting;

thread_local! {
    static WATCHED: Cell<bool> = const { Cell::new(false) };
    /// Per thread, so tests running side by side do not count each other.
    static EVENTS: Cell<usize> = const { Cell::new(0) };
}

fn note() {
    if WATCHED.with(Cell::get) {
        EVENTS.with(|e| e.set(e.get() + 1));
    }
}

// SAFETY: passes everything on to the system's allocator.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note();
        // SAFETY: as asked for.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        note();
        // SAFETY: as asked for.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        note();
        // SAFETY: as asked for.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

/// Runs `work` as the audio thread would, counting what it allocates and frees.
fn audio<R>(work: impl FnOnce() -> R) -> R {
    WATCHED.with(|w| w.set(true));
    let result = work();
    WATCHED.with(|w| w.set(false));
    result
}

fn counted() -> usize {
    EVENTS.with(Cell::get)
}

#[test]
fn the_counter_sees_what_the_watched_thread_allocates_and_frees() {
    let before = counted();
    let boxed = audio(|| Box::new([1u8; 64]));
    assert_eq!(counted(), before + 1);
    audio(|| drop(boxed));
    assert_eq!(counted(), before + 2);
    drop(Box::new(1u64));
    assert_eq!(counted(), before + 2, "other work is not counted");
}

#[test]
fn the_tape_neither_allocates_nor_frees_while_lists_change_and_files_stream() {
    let mut noise = Noise(21);
    let data: Vec<u8> = (0..2_000_000).map(|_| noise.next() as u8).collect();
    let path = file("realtime.wav", &wav(1, 16, 2, 44_100, &data));
    // Far too little memory, so that blocks go round and wishes fail.
    let streamer = Streamer::new(1 << 20).unwrap();
    let mut player = Player::new(Reading::Live);
    for round in 0..200 {
        // New sounds each time: the audio thread must not be the last one to hold the old ones.
        let streamed: Arc<dyn Sound> = Arc::new(streamer.open_wav(&path).unwrap().unwrap());
        let memory = sound(SR, vec![vec![0.5; 5000]]);
        let clips = (0..80).map(|i| Clip {
            offset: f64::from(i) * 0.1,
            pitch: (i % 7) as f32,
            fade_out: 0.1,
            reverse: i % 3 == 0,
            ..Clip::new(f64::from(i % 40) * 0.05, 0.7, if i % 2 == 0 { streamed.clone() } else { memory.clone() })
        });
        player.handle.set_clips(clips.collect());
        let change = match round % 5 {
            0 => Change::Play(f64::from(round % 3)),
            1 => Change::Tempo(100.0 + f64::from(round)),
            2 => Change::Stop,
            3 => Change::Play(0.5),
            _ => Change::Tempo(120.0),
        };
        let at = player.left.len();
        audio(|| {
            player.block(512, &[(at + 100, change)]);
            player.block(700, &[]);
        });
    }
    assert!(player.left.iter().any(|x| x.abs() > 0.1));
    assert!(player.handle.refused_clips() + player.handle.missed_frames() > 0);
    assert_eq!(counted(), 0);
}

#[test]
fn a_sound_that_no_clip_plays_any_more_is_freed_on_the_main_thread() {
    let old = ones(100_000);
    let gone: Weak<dyn Sound> = Arc::downgrade(&old);
    let mut player = Player::playing(vec![Clip::new(0.0, 10.0, old)], 120.0);
    player.block(512, &[]);
    player.handle.set_clips(Vec::new());
    player.block(64, &[]);
    assert_eq!(player.handle.collect(), 0, "it is still fading out");
    assert!(gone.upgrade().is_some());
    player.block(512, &[]);
    assert!(gone.upgrade().is_some(), "not freed by the audio thread");
    assert_eq!(player.handle.collect(), 1);
    assert!(gone.upgrade().is_none());
}

#[test]
fn lists_and_the_streamer_survive_being_dropped_in_any_order() {
    let path = file("order.wav", &wav(1, 16, 2, 44_100, &vec![3; 400_000]));
    for order in 0..3 {
        let streamer = Streamer::new(1 << 20).unwrap();
        let sound: Arc<dyn Sound> = Arc::new(streamer.open_wav(&path).unwrap().unwrap());
        let mut player = Player::playing(vec![Clip::new(0.0, 10.0, sound.clone())], 120.0);
        if order == 0 {
            // The sound keeps the reader going.
            drop(streamer);
            for _ in 0..200 {
                player.block(64, &[]);
                std::thread::sleep(Duration::from_millis(1));
            }
            assert!(player.left.iter().any(|x| *x != 0.0));
        } else if order == 1 {
            player.block(64, &[]);
            player.handle.set_clips(Vec::new());
            drop((sound, player, streamer));
        } else {
            drop((player, streamer, sound));
        }
    }
}
