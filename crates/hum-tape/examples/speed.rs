//! How long 32 clips at once take. `cargo run --release -p hum-tape --example speed`

use hum_tape::{tape, Clip, MemorySound, Reading, Sound, Streamer};
use plugin_host::{AudioBuffers, Block, Device, EventList, Transport};
use sample_kit::SampleData;
use std::sync::Arc;
use std::time::{Duration, Instant};

const SR: f64 = 48_000.0;
const SECONDS: usize = 20;
const BLOCK: usize = 256;

fn main() {
    let memory = |rate: f64| -> Arc<dyn Sound> {
        let channel = |k: f32| (0..(rate * 60.0) as usize).map(|i| (i as f32 * k).sin()).collect();
        Arc::new(MemorySound::new(Arc::new(SampleData::new(vec![channel(0.01), channel(0.013)], rate))))
    };
    let path = std::env::args().nth(1);
    println!("32 stereo clips, {SECONDS} s at 48 kHz in blocks of {BLOCK}:");
    for (name, rate, pitch) in [("copied", 48_000.0, 0.0), ("from 44.1 kHz", 44_100.0, 0.0), ("7 semitones up", 48_000.0, 7.0)] {
        measure(name, &memory(rate), pitch);
    }
    // A long WAV file, given on the command line.
    if let Some(path) = path {
        let streamer = Streamer::new(Streamer::DEFAULT_BYTES).expect("no thread");
        let sound = streamer.open_wav(path.as_ref()).expect("cannot read").expect("not a plain WAV file");
        measure("streamed", &(Arc::new(sound) as Arc<dyn Sound>), 0.0);
    }
}

fn measure(name: &str, sound: &Arc<dyn Sound>, pitch: f32) {
    let (mut handle, mut tape) = tape(SR, Reading::Live);
    let clip = |i| Clip { offset: f64::from(i) * 0.5, pitch, ..Clip::new(0.0, 1000.0, sound.clone()) };
    handle.set_clips((0..32).map(clip).collect());
    let mut buffers = AudioBuffers::new(&[2], BLOCK);
    let mut events_out = EventList::with_capacity(1);
    let mut transport = Transport::at(0.0, 120.0, (4, 4));
    let mut run = |frames: usize, transport: &mut Transport| {
        let (mut longest, mut total) = (Duration::ZERO, Duration::ZERO);
        for _ in 0..frames / BLOCK {
            let start = Instant::now();
            tape.process(&mut Block {
                frames: BLOCK,
                steady_time: 0,
                transport,
                inputs: &[],
                outputs: buffers.ports_mut(),
                events: &[],
                events_out: &mut events_out,
            });
            let took = start.elapsed();
            (longest, total) = (longest.max(took), total + took);
            *transport = transport.after(BLOCK, SR);
        }
        (longest, total)
    };
    run(4 * BLOCK, &mut transport);
    std::thread::sleep(Duration::from_millis(300));
    transport.playing = true;
    let (longest, total) = run(SECONDS * SR as usize, &mut transport);
    let part = total.as_secs_f64() / SECONDS as f64 * 100.0;
    println!("  {name:>15}: {part:.2} % of one core, longest block {longest:?}, {} frames missed", handle.missed_frames());
}
