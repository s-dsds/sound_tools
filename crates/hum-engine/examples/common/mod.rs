//! What the two programs share: making the engine, and saying how a render went.

use hum_engine::{Engine, Plugins};
use hum_link::{Happened, Link, Render, Rendered};
use plugin_host::ChildScan;
use std::io::Write as _;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Has this program look into a plugin file in a process of its own: it is started with this word and the file.
pub const SCAN: &str = "--scan";

/// To be called first. True if this process is such a child, and is done.
pub fn was_scan() -> bool {
    let args: Vec<_> = std::env::args_os().collect();
    let is_scan = args.len() == 3 && args[1] == SCAN;
    if is_scan {
        plugin_host::print_scan(args[2].as_ref());
    }
    is_scan
}

/// An engine for the plugins in these folders and files, or for those that are installed if there are none.
pub fn engine(plugins: Vec<PathBuf>, rate: u32) -> Engine {
    let mut from = Plugins::default();
    if let Ok(program) = std::env::current_exe() {
        from.scan = Some(ChildScan { program, args: vec![SCAN.into()], timeout: Duration::from_secs(20) });
    }
    if !plugins.is_empty() {
        (from.folders, from.files) = plugins.into_iter().partition(|path| path.is_dir());
    }
    Engine::new(from, rate)
}

pub fn render(engine: &mut Engine, what: &Render) -> Result<Rendered, String> {
    let start = Instant::now();
    let mut shown = -1;
    let mut progress = |share: f32| {
        let percent = (100.0 * share) as i32;
        if percent != shown {
            shown = percent;
            eprint!("\r{percent:3} %");
            _ = std::io::stderr().flush();
        }
        true
    };
    let rendered = engine.render(what, &mut progress);
    eprintln!();
    let mut news = Vec::new();
    engine.happened(&mut news);
    for happened in news {
        match happened {
            Happened::MachineFailed { machine, why } => {
                let name = what.song.machine(machine).map_or("a machine", |machine| &machine.name);
                eprintln!("{name}: {why}");
            }
            Happened::SampleFailed { why, .. } | Happened::Message(why) => eprintln!("{why}"),
            _ => {}
        }
    }
    let rendered = rendered?;
    let (seconds, took) = (rendered.frames as f64 / f64::from(rendered.sample_rate), start.elapsed().as_secs_f64());
    println!("length    {:.3} s, {} frames at {} Hz", seconds, rendered.frames, rendered.sample_rate);
    println!("peak      {:.1} dB", 20.0 * f64::from(rendered.peak).max(1e-6).log10());
    println!("loudness  {:.1} LUFS", rendered.loudness);
    println!("took      {took:.2} s, {:.1} times faster than real time", seconds / took);
    Ok(rendered)
}
