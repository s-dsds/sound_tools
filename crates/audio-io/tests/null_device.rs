//! The output against ALSA's `null` device, which takes everything at once and plays nothing. No
//! test here may ever open another device.

use audio_io::{output_devices, raise_like_audio, Block, BlockTime, Error, Output, OutputConfig};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

fn null() -> OutputConfig {
    OutputConfig { device: "null".into(), ..OutputConfig::default() }
}

fn start(config: OutputConfig, callback: impl FnMut(&mut Block) + Send + 'static) -> Output {
    Output::start(config, callback).expect("the ALSA device `null` is needed for this test and did not open")
}

fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < end, "still waiting: {what}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn the_list_of_devices_has_names_that_can_be_opened() {
    let devices = output_devices().unwrap();
    assert!(devices.iter().any(|d| d.name == "null"), "ALSA does not list its `null` device: {devices:?}");
    assert!(devices.iter().all(|d| !d.name.is_empty() && !d.description.contains('\n')), "{devices:?}");
}

#[test]
fn the_callback_is_given_silent_blocks_of_the_size_agreed_on() {
    let (sender, blocks) = mpsc::sync_channel::<(usize, usize, bool, BlockTime)>(64);
    let output = start(null(), move |block| {
        let silent = (0..block.channels()).all(|c| block.channel(c).iter().all(|v| *v == 0.0));
        let _ = sender.try_send((block.frames(), block.channels(), silent, *block.time()));
        // Must not come back in the next block.
        block.split().for_each(|channel| channel.fill(0.25));
    });
    let got = output.negotiated();
    assert_eq!((got.sample_rate, got.channels, got.period_frames), (48_000, 2, 256));
    assert!(got.buffer_frames >= 512, "{got:?}");
    let mut last: Option<BlockTime> = None;
    for _ in 0..50 {
        let (frames, channels, silent, time) = blocks.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!((frames, channels, silent), (256, 2, true));
        assert_eq!((time.frames, time.sample_rate), (256, 48_000));
        if let Some(last) = last {
            assert_eq!(time.position, last.position + 256);
            assert!(time.start_ns >= last.start_ns);
        }
        last = Some(time);
    }
    output.stop();
}

#[test]
fn any_thread_can_ask_for_what_the_audio_thread_gets() {
    // Where the system grants nothing both are ordinary threads, and equal for that.
    let output = start(null(), |_| {});
    let other = std::thread::spawn(raise_like_audio).join().unwrap();
    assert_eq!(other, output.scheduling());
}

#[test]
fn other_shapes_are_negotiated_too() {
    let config = OutputConfig { sample_rate: 44_100, channels: 6, period_frames: 100, periods: 3, ..null() };
    let output = start(config, |_| ());
    let got = output.negotiated();
    assert_eq!((got.sample_rate, got.channels, got.period_frames, got.buffer_frames), (44_100, 6, 100, 300));
}

#[test]
fn the_load_is_measured_and_its_peak_can_be_forgotten() {
    // Half of the 5.3 ms of a block, once.
    let mut slow = true;
    let output = start(null(), move |_| {
        if std::mem::take(&mut slow) {
            std::thread::sleep(Duration::from_micros(2_700));
        }
    });
    wait_until("a hundred blocks", || output.stats().blocks > 100);
    let stats = output.stats();
    assert!(stats.load.peak > 0.5 && stats.load.average < stats.load.peak, "{stats:?}");
    assert_eq!(stats.underruns, 0);
    assert!(output.failure().is_none());
    output.reset_peak();
    assert!(output.stats().load.peak < stats.load.peak);
}

#[test]
fn stopping_and_dropping_end_the_thread_and_free_the_callback() {
    struct Freed(Arc<AtomicUsize>);
    impl Drop for Freed {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::Release);
        }
    }
    let freed = Arc::new(AtomicUsize::new(0));
    for round in 1..=6 {
        let (token, called) = (Freed(Arc::clone(&freed)), Arc::new(AtomicBool::new(false)));
        let flag = Arc::clone(&called);
        let output = start(null(), move |_| {
            let _ = &token;
            flag.store(true, Ordering::Release);
        });
        wait_until("the first block", || called.load(Ordering::Acquire));
        if round % 2 == 0 {
            output.stop();
        } else {
            drop(output);
        }
        assert_eq!(freed.load(Ordering::Acquire), round, "the thread has ended by now");
    }
}

#[test]
fn a_callback_that_panics_ends_the_output_and_says_so() {
    let output = start(null(), |_| panic!("on purpose, for this test"));
    wait_until("the output notices", || output.failure().is_some());
    assert_eq!(output.failure(), Some(Error::CallbackPanicked));
}

#[test]
fn requests_that_make_no_sense_and_devices_that_do_not_exist_are_refused() {
    let refused = |config| Output::start(config, |_| ()).err().expect("this should not open");
    assert!(matches!(refused(OutputConfig { channels: 0, ..null() }), Error::Invalid(_)));
    assert!(matches!(refused(OutputConfig { period_frames: 0, ..null() }), Error::Invalid(_)));
    assert!(matches!(refused(OutputConfig { sample_rate: 0, ..null() }), Error::Invalid(_)));
    assert!(matches!(refused(OutputConfig { device: "nu\0ll".into(), ..null() }), Error::Invalid(_)));
    let error = refused(OutputConfig { device: "no-such-device".into(), ..null() });
    assert!(matches!(&error, Error::Device { code, text, .. } if *code > 0 && !text.is_empty()), "{error:?}");
}
