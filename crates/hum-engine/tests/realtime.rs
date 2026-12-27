//! The audio thread never allocates and never frees, whatever is done to the song meanwhile. What the plugins do inside
//! of themselves is not counted here: their own tests see to that.

mod common;

use audio_io::{midi_queue, Block, BlockTime, MidiEvent, SourceId};
use common::*;
use hum_engine::{Engine, Playback};
use hum_link::{Link, Play};
use hum_song::{Builder, EnvTarget, MachineId, Note, ParamTarget, Point, Shape, Song, TrackSpec, MASTER_TEMPO};
use sample_kit::sample::SampleData;
use std::alloc::{GlobalAlloc, System};
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::Arc;
use std::time::Duration;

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
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        count();
        // SAFETY: as the caller promises.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: std::alloc::Layout) {
        count();
        // SAFETY: as the caller promises.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: std::alloc::Layout, size: usize) -> *mut u8 {
        count();
        // SAFETY: as the caller promises.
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

/// Four plugins, a tape, a value column, an envelope on a cable and one on the tempo, and a loop. The machines returned
/// are a gate and an effect behind it.
fn busy_song(engine: &mut Engine, folder: &Folder) -> (Song, [MachineId; 2]) {
    let mut b = Builder::new("Busy", 170.0);
    let growl = add(engine, &mut b, "com.dsds.growl", "Growl");
    let gate = add_gate(engine, &mut b, "Gate");
    let behind = add(engine, &mut b, FIXTURE, "Behind");
    b.song.connect_audio((gate, HELD), (behind, 0)).unwrap();
    let echo = add(engine, &mut b, "com.dsds.dubwise", "Dubwise");
    let send = b.through(growl, echo);
    let numbers = [b.instrument(growl), b.instrument(gate)];
    let tracks = [TrackSpec::notes("Growl", numbers[0], 2), TrackSpec::notes("Gate", numbers[1], 1).value(behind, GAIN)];
    let text = "00: C-3 .. 7F  G-3 | C-4 .. 40  FF \n 02: === \n 03: C-3 .. .. .. .. R02 | ===  20~ \n 07: ... | E-4  80";
    let pattern = b.pattern("A", 8, &tracks, text);
    (0..4).for_each(|n| _ = b.play(pattern, 2.0 * f64::from(n)));
    let file = folder.file("tone.wav");
    let tone: Vec<f32> = (0..48_000).map(|n| 0.2 * (n as f32 * 0.05).sin()).collect();
    write_wav(&file, &[tone.clone(), tone], 48_000.0);
    let sample = b.sample("Tone", file.to_str().unwrap(), 48_000);
    let lane = b.lane("Tape");
    b.audio(lane, sample, 1.0);
    let tempo = ParamTarget { machine: b.song.master_id(), param: MASTER_TEMPO };
    for target in [EnvTarget::CableGain(send), EnvTarget::Param(tempo)] {
        let envelope = b.song.add_envelope(lane, target).unwrap();
        for (at, value) in [(0.0, 0.3), (4.0, 0.5), (8.0, 0.2)] {
            b.song.add_envelope_point(envelope, Point { at, value, shape: Shape::Line }).unwrap();
        }
    }
    (b.song.loop_on, b.song.loop_start, b.song.loop_end) = (true, 1.0, 7.0);
    (b.build(), [gate, behind])
}

/// An audio thread that plays blocks of all lengths until it is told to stop. Returns the playback and how often it
/// allocated or freed.
fn play(mut playback: Playback, stop: Arc<AtomicBool>, blocks: Arc<AtomicUsize>) -> std::thread::JoinHandle<(Playback, usize)> {
    std::thread::spawn(move || {
        let mut samples = vec![0.0; 4096];
        // Something a thread does once.
        let (left, right) = samples.split_at_mut(1);
        playback.process(left, &mut right[..1]);
        let mut count = 0;
        for length in [64, 512, 1, 300, 2048, 128].into_iter().cycle() {
            if stop.load(SeqCst) {
                return (playback, count);
            }
            let time = BlockTime { position: 0, start_ns: 1 << 40, observed_ns: 1 << 40, frames: length, sample_rate: RATE };
            count += counted(|| playback.fill(&mut Block::new(&mut samples[..2 * length as usize], time)));
            assert!(samples.iter().all(|sample| sample.is_finite()));
            blocks.fetch_add(1, SeqCst);
        }
        unreachable!()
    })
}

#[test]
fn nothing_is_allocated_or_freed_where_the_song_plays_whatever_is_done_to_it() {
    let folder = Folder::new();
    let mut engine = engine();
    let (mut song, [gate, behind]) = busy_song(&mut engine, &folder);
    engine.set_song(&Arc::new(song.clone()));
    let (mut keys, receiver) = midi_queue(256);
    engine.listen(receiver);
    let sound = Arc::new(SampleData::new(vec![vec![0.1; 9_000]], 44_100.0));
    let (stop, blocks) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicUsize::new(0)));
    let thread = play(engine.hand_out().unwrap(), stop.clone(), blocks.clone());
    assert!(engine.hand_out().is_none());
    // Edits as they come, with some blocks between them.
    let meanwhile = |engine: &mut Engine| {
        let start = blocks.load(SeqCst);
        while blocks.load(SeqCst) < start + 12 {
            std::thread::sleep(Duration::from_millis(1));
            news(engine);
        }
    };
    engine.play(Play::Song { from: 0.0 });
    let pattern = song.patterns[0].id;
    let cable = song.cables_out_of(gate).next().unwrap().id;
    for round in 0..6u32 {
        let edit = |pattern: &mut hum_song::Pattern| {
            let hum_song::Column::Notes(notes) = &mut pattern.tracks[0].columns[0] else { unreachable!() };
            notes.cells[5].note = if round % 2 == 0 { Note::Key(40 + round as u8) } else { Note::Empty };
            Ok(())
        };
        song.edit_pattern(pattern, edit).unwrap();
        engine.set_song(&Arc::new(song.clone()));
        meanwhile(&mut engine);
        song.set_param(ParamTarget { machine: gate, param: GAIN }, 0.1 * f64::from(round)).unwrap();
        song.set_cable_gain(cable, 0.1 * round as f32).unwrap();
        // Then the others are late by another amount.
        song.machine_mut(behind).unwrap().bypassed = round % 2 == 0;
        engine.set_song(&Arc::new(song.clone()));
        assert_eq!(engine.latency() as usize, if round % 2 == 0 { LATE } else { 2 * LATE });
        engine.note_on(1, 60, 0.7);
        engine.follow(1 + (round % 2) as u8);
        for bytes in [[0x90, 60, 100], [0x90, 64, 100], [0xA0, 60, 9], [0xB0, 64, 127], [0xE0, 0, 9], [0x80, 60, 0]] {
            assert!(keys.send(MidiEvent { time_ns: 1, source: SourceId(1), bytes }));
        }
        engine.audition(sound.clone(), 100..8_000, round % 2 == 0);
        engine.record_start(hum_link::Point::Master, &folder.file("take.wav")).unwrap();
        meanwhile(&mut engine);
        engine.note_off(1, 60);
        assert!(engine.record_stop().unwrap().frames > 0);
        engine.audition(sound.clone(), 0..50, false);
        engine.set_param(ParamTarget { machine: gate, param: VOICE }, 1.0);
        engine.watch(0, (round % 2 == 0).then_some(hum_link::Point::Master));
        engine.seek(f64::from(round));
        meanwhile(&mut engine);
        // A plugin is taken out of the song that plays and put back in.
        let whole = song.clone();
        song.remove_machine(gate).unwrap();
        engine.set_song(&Arc::new(song.clone()));
        meanwhile(&mut engine);
        song = whole;
        engine.set_song(&Arc::new(song.clone()));
        engine.play(Play::Pattern { pattern, from_row: 0, looped: true });
        meanwhile(&mut engine);
        engine.hush();
        engine.stop();
        engine.play(Play::Song { from: 2.0 });
        meanwhile(&mut engine);
        engine.capture(&mut song.clone());
    }
    assert!(engine.status().running && engine.status().playing);
    stop.store(true, SeqCst);
    let (playback, count) = thread.join().unwrap();
    engine.take_back(playback);
    assert_eq!(count, 0, "allocated or freed on the audio thread");
    assert_eq!(news(&mut engine), []);
}
