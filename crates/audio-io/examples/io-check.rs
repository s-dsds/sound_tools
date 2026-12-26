//! Tries out the sound card and the MIDI devices of this machine, writing nothing but silence.
//!
//! ```text
//! io-check                      list the devices and the MIDI sources
//! io-check default 5            and run the output on `default` for five seconds
//! io-check default 5 128        with 128 frames per block
//! ```

use audio_io::{output_devices, BlockTime, Error, MidiInput, MidiInputConfig, MidiReceiver, Output, OutputConfig, Source};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Block times written down by the audio thread, in memory that is there beforehand.
struct Log {
    count: AtomicUsize,
    times: Vec<[AtomicU64; 2]>,
}

impl Log {
    fn note(&self, time: &BlockTime) {
        let index = self.count.load(Ordering::Relaxed);
        if let Some([observed, start]) = self.times.get(index) {
            observed.store(time.observed_ns, Ordering::Relaxed);
            start.store(time.start_ns, Ordering::Relaxed);
            self.count.store(index + 1, Ordering::Release);
        }
    }

    /// The observed or the smoothed times, without the first `skip`.
    fn read(&self, which: usize, skip: usize) -> Vec<f64> {
        let times = &self.times[..self.count.load(Ordering::Acquire)];
        let Some(first) = times.first().map(|t| t[which].load(Ordering::Relaxed)) else { return Vec::new() };
        times.iter().skip(skip).map(|t| t[which].load(Ordering::Relaxed) as f64 - first as f64).collect()
    }
}

/// How far the times are from the straight line that fits them best, in microseconds: the root of
/// the mean square, and the furthest.
fn jitter(times: &[f64]) -> (f64, f64) {
    let n = times.len() as f64;
    let (middle, mean) = ((n - 1.0) / 2.0, times.iter().sum::<f64>() / n);
    let (mut up, mut across) = (0.0, 0.0);
    for (i, t) in times.iter().enumerate() {
        up += (i as f64 - middle) * (t - mean);
        across += (i as f64 - middle).powi(2);
    }
    let slope = up / across;
    let off = |(i, t): (usize, &f64)| (t - mean - slope * (i as f64 - middle)).abs() / 1e3;
    let square = times.iter().enumerate().map(|p| off(p).powi(2)).sum::<f64>() / n;
    (square.sqrt(), times.iter().enumerate().map(off).fold(0.0, f64::max))
}

fn show(sources: &[Source]) {
    for source in sources {
        println!("  {:08x}  {}{}", source.id.0, source.name, if source.connected { "" } else { "  (not connected)" });
    }
    if sources.is_empty() {
        println!("  none");
    }
}

/// Prints MIDI events as they come, for this long.
fn listen(midi: &mut Option<(MidiInput, MidiReceiver)>, time: Duration) {
    let end = Instant::now() + time;
    while Instant::now() < end {
        if let Some((_, receiver)) = midi {
            while let Some(event) = receiver.next_event() {
                let [a, b, c] = event.bytes;
                let ago = audio_io::now_ns().saturating_sub(event.time_ns) as f64 / 1e6;
                println!("MIDI {a:02x} {b:02x} {c:02x} from {:08x}, {ago:.2} ms ago", event.source.0);
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn main() -> Result<(), Error> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    println!("Devices:");
    for device in output_devices()? {
        println!("  {:<40} {}", device.name, device.description);
    }
    println!("MIDI sources:");
    let changed = |list: &[Source]| {
        println!("MIDI sources now:");
        show(list);
    };
    let mut midi = match MidiInput::open(MidiInputConfig { name: "io-check".into(), ..MidiInputConfig::default() }, changed) {
        Ok(midi) => Some(midi),
        Err(error) => {
            println!("  {error}");
            None
        }
    };
    if let Some((input, _)) = &midi {
        show(&input.sources());
        println!("  time stamps: {:?}", input.stamping());
    }
    let Some(device) = args.first() else { return Ok(()) };
    let seconds = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(5.0f64).clamp(0.1, 3600.0);
    let mut config = OutputConfig { device: device.clone(), ..OutputConfig::default() };
    if let Some(frames) = args.get(2).and_then(|s| s.parse().ok()) {
        config.period_frames = frames;
    }

    let blocks = (seconds * 48_000.0 / f64::from(config.period_frames.max(1))) as usize * 2 + 100;
    let log = Arc::new(Log { count: AtomicUsize::new(0), times: (0..blocks).map(|_| Default::default()).collect() });
    let theirs = Arc::clone(&log);
    println!("Silence on {device} for {seconds} s, asking for {config:?}");
    // The block comes silent and is left alone.
    let output = Output::start(config, move |block| theirs.note(block.time()))?;
    let got = output.negotiated();
    println!("  negotiated: {got:?}");
    println!("  scheduling: {:?}", output.scheduling());
    listen(&mut midi, Duration::from_secs_f64(seconds));
    let (stats, failure) = (output.stats(), output.failure());
    output.stop();

    println!("  blocks: {}, underruns: {}", stats.blocks, stats.underruns);
    println!("  load of the callback: {:.4} % on average, {:.4} % at most", 100.0 * stats.load.average, 100.0 * stats.load.peak);
    if let Some(failure) = failure {
        println!("  it ended early: {failure}");
    }
    // The first second is left out: the device starts, and the loop finds its rate.
    let skip = (got.sample_rate / got.period_frames) as usize;
    for (which, name) in ["as observed", "smoothed"].into_iter().enumerate() {
        let times = log.read(which, skip);
        if times.len() > 10 {
            let (usual, most) = jitter(&times);
            println!("  jitter of the block start, {name}: {usual:.1} us rms, {most:.1} us at most ({} blocks)", times.len());
        }
    }
    if let Some((_, receiver)) = &midi {
        println!("  MIDI events lost: {}", receiver.dropped());
    }
    Ok(())
}
