//! The audio thread never allocates and never frees: whatever a watched thread does of either is counted.

mod common;

use common::fixture::{command, COMMAND, GAIN};
use common::{active, load, Rig, RATE};
use plugin_host::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::Arc;

struct Counting;

thread_local! {
    static WATCHED: Cell<bool> = const { Cell::new(false) };
    /// Per thread, so that tests running side by side do not count each other.
    static COUNT: Cell<usize> = const { Cell::new(0) };
}

fn count() {
    if WATCHED.with(Cell::get) {
        COUNT.with(|count| count.set(count.get() + 1));
    }
}

// SAFETY: passes everything on.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count();
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        count();
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        count();
        unsafe { System.realloc(ptr, layout, size) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

/// Does this as the audio thread and returns how often it allocated or freed.
fn counted(work: impl FnOnce()) -> usize {
    let before = COUNT.with(Cell::get);
    WATCHED.with(|watched| watched.set(true));
    work();
    WATCHED.with(|watched| watched.set(false));
    COUNT.with(Cell::get) - before
}

#[test]
fn the_counter_counts() {
    assert_eq!(counted(|| drop(std::hint::black_box(Box::new(5)))), 2);
}

/// Everything at once: notes for both kinds of note ports, curves, MIDI, a jump of the song.
fn busy_block() -> Vec<Event> {
    let mut events = Vec::new();
    for i in 0..500u32 {
        let (frame, key) = (i * 2, (i % 128) as i16);
        let old = NoteAddress { port: 1, ..NoteAddress::key(key) };
        events.push(Event::param(frame, GAIN, f64::from(i) / 500.0));
        events.push(Event::note_on(frame, key, 0.5));
        events.push(Event::new(frame, EventKind::NoteOn { note: old, velocity: 0.5 }));
        events.push(Event::midi(frame, [0xE0, 0, 64]));
        events.push(Event::note_off(frame, key));
        events.push(Event::new(frame, EventKind::NoteChoke { note: old }));
    }
    events.push(Event::new(700, EventKind::Transport(Transport::at(3.0, 99.0, (7, 8)).playing())));
    events
}

#[test]
fn no_block_allocates_whatever_is_in_it() {
    let (mut plugin, mut rig) = active();
    let calls = Arc::new(AtomicUsize::new(0));
    let waker = calls.clone();
    plugin.set_waker(Box::new(move || {
        waker.fetch_add(1, SeqCst);
    }));
    let events = busy_block();
    (0..3000).for_each(|i| plugin.set_param(GAIN, f64::from(i) / 3000.0).unwrap());
    let blocks = counted(|| {
        // Also the first one, which starts the plugin, and longer ones than agreed on.
        for frames in [64, 512, 1000, 1, 0, 4096] {
            rig.block(frames, &events);
        }
    });
    assert_eq!(blocks, 0);
    assert!(rig.said.lost() > 0, "the list ran over on the way");
    assert!(calls.load(SeqCst) > 0, "the waker was called on the way");
}

#[test]
fn no_wish_of_the_plugin_makes_a_block_allocate() {
    let (_plugin, mut rig) = active();
    use command::*;
    for wish in [TURN, FLOOD, HOLD, RESTART, WANT_PROCESS, WANT_FLUSH, CHATTER, RESIZE_EDITOR, EDITOR_CLOSED, RENAME, LONGER_TAIL] {
        let events = [Event::param(0, COMMAND, wish.into())];
        let all = counted(|| {
            rig.block(64, &events);
        });
        assert_eq!(all, 0, "command {wish}");
    }
}

#[test]
fn neither_missing_buffers_nor_reset_stop_and_flush_allocate() {
    let mut plugin = load();
    let mut rig = Rig::with(plugin.activate(RATE, 256).unwrap(), &[], &[1, 2, 1, 2, 5], 300);
    plugin.set_param(GAIN, 0.5).unwrap();
    let all = counted(|| {
        rig.processor.flush();
        rig.block(300, &[]);
        rig.block(1000, &[]);
        rig.processor.reset();
        rig.processor.stop();
        rig.block(300, &[]);
        rig.processor.wants_process();
    });
    assert_eq!(all, 0);
}

#[test]
fn sorting_and_filling_a_list_does_not_allocate() {
    let mut list = EventList::with_capacity(1000);
    let events = busy_block();
    let all = counted(|| {
        for event in events.iter().rev() {
            list.push(*event);
        }
        list.sort();
        list.clear();
    });
    assert_eq!(all, 0);
}
