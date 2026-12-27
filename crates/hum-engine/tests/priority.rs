//! The threads that help the audio thread run as urgently as it does. Alone in its file: it changes the environment, which is
//! that of the whole process, and looks for threads by their names.

mod common;

use common::*;
use hum_link::Link;
use std::time::{Duration, Instant};

/// Policy, real-time priority and nice level of the thread of this process with this name.
fn urgency(name: &str) -> Option<[String; 3]> {
    let threads = std::fs::read_dir("/proc/self/task").unwrap().flatten().map(|entry| entry.path());
    let mut named = threads.filter(|thread| std::fs::read_to_string(thread.join("comm")).is_ok_and(|own| own.trim() == name));
    let stat = std::fs::read_to_string(named.next()?.join("stat")).ok()?;
    // The third field follows the name, which stands in brackets.
    let fields: Vec<&str> = stat.rsplit_once(") ")?.1.split_whitespace().collect();
    Some([41, 40, 19].map(|number| fields[number - 3].to_owned()))
}

/// This can only fail where the system grants somebody a real-time priority or a nice level below zero (`ulimit -r`,
/// `ulimit -e`). Where it grants neither, all threads are ordinary ones, raised or not, and this shows no more than that
/// they are equal.
#[test]
fn a_worker_of_the_graph_gets_what_the_audio_thread_gets() {
    std::env::set_var("HUM_THREADS", "2");
    let mut engine = engine();
    engine.open_output("null", RATE, 256).expect("the ALSA device `null` is needed for this test and did not open");
    let look = || (urgency("audio-output"), urgency("graph worker 1"));
    // The worker asks when it gets to run for the first time.
    let end = Instant::now() + Duration::from_secs(20);
    while Instant::now() < end && look().0 != look().1 {
        std::thread::sleep(Duration::from_millis(5));
    }
    let (audio, worker) = look();
    println!("policy, real-time priority, nice level: {audio:?}");
    assert!(audio.is_some(), "there is no audio thread");
    assert_eq!(audio, worker);
    std::env::remove_var("HUM_THREADS");
}
