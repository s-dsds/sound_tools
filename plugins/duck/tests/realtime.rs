//! The audio thread never allocates or frees, whatever host and window do meanwhile: each time it does is counted.

use plugin_host::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::path::Path;
use duck_engine::params::*;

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

// SAFETY: everything is handed on to the system's allocator as it came.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note();
        // SAFETY: the caller's promise is passed on.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        note();
        // SAFETY: as above.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

fn counted(work: impl FnOnce()) -> usize {
    let before = EVENTS.with(Cell::get);
    WATCHED.with(|w| w.set(true));
    work();
    WATCHED.with(|w| w.set(false));
    EVENTS.with(Cell::get) - before
}

const LARGEST: usize = 1024;

#[test]
fn processing_never_allocates_while_every_preset_is_loaded_and_every_parameter_moved() {
    assert_eq!(counted(|| drop(std::hint::black_box(Box::new(5)))), 2, "the counter counts");
    let host = Host { name: "tests".into(), vendor: "dsds".into(), url: String::new(), version: "0".into() };
    // SAFETY: the descriptor is the plugin's own static entry point.
    let file = unsafe { PluginFile::linked(&duck::clap_entry, Path::new("/tests/duck.clap")) }.unwrap();
    let mut plugin = file.load(duck::PLUGIN_ID, &host).unwrap();
    let mut processor = plugin.activate(48_000.0, LARGEST).unwrap();
    // Cables of two, one and no channels at the Key input.
    let mut cables = [&[2usize, 2][..], &[2, 1], &[2]].map(|ports| AudioBuffers::new(ports, LARGEST));
    let mut outputs = AudioBuffers::new(&[2], LARGEST);
    let mut said = EventList::with_capacity(4096);
    let transport = Transport::default().playing();
    let (mut time, mut loudest) = (0u64, 0.0f32);
    for round in 0..3 * plugin.sounds().len() {
        let sounds = plugin.sounds().len();
        plugin.load_sound(round % sounds).unwrap();
        plugin.poll();
        let frames = [256, 1, LARGEST, 37, 1000][round % 5];
        let inputs = &mut cables[round % 3];
        for (port, ch) in [(0, 0), (0, 1), (1, 0), (1, 1)].into_iter().take([4, 3, 2][round % 3]) {
            for (i, x) in inputs.channel_mut(port, ch)[..frames].iter_mut().enumerate() {
                *x = 0.5 * ((time as f32 + i as f32) * (0.02 + 0.01 * (port + ch) as f32)).sin();
            }
        }
        let mut events: Vec<Event> = (0..12)
            .map(|i| {
                let p = &PARAMS[(round * 12 + i) % COUNT];
                let value = p.spec.from_normalized((i * 37 % 100) as f32 / 99.0);
                Event::param((i * 13 % frames) as u32, p.id, f64::from(value))
            })
            .collect();
        let note = NoteAddress { port: 0, channel: 0, key: 31, id: -1 };
        events.push(Event::new((round % frames) as u32, EventKind::NoteOn { note, velocity: 0.7 }));
        events.sort_by_key(|e| e.frame);
        let mut block = Block {
            frames,
            steady_time: time,
            transport: &transport,
            inputs: inputs.ports(),
            outputs: outputs.ports_mut(),
            events: &events,
            events_out: &mut said,
        };
        let mut status = Status::Failed;
        let count = counted(|| status = processor.process(&mut block));
        assert_eq!(count, 0, "round {round}");
        assert_ne!(status, Status::Failed);
        said.clear();
        time += frames as u64;
        let out = &outputs.channel(0, 0)[..frames];
        assert!(out.iter().all(|x| x.is_finite()));
        loudest = out.iter().fold(loudest, |m, x| m.max(x.abs()));
    }
    assert!(loudest > 0.1, "it played");
}
