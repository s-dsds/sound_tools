//! What the window costs while it runs: the time its thread spends in our own code, without the graphics
//! driver, told every four seconds. Linux only: elsewhere it tells nothing.

use std::time::Instant;
use string_shell::editor::Editor;
use ui_kit::{App, Shortcut, Ui};

pub struct Timed {
    editor: Editor,
    /// Off, it is the editor and nothing else.
    on: bool,
    begun: Instant,
    frames: u32,
    /// Nanoseconds in our frames, and those times the clock of the core in GHz: billions of cycles.
    ours: u64,
    cycles: f64,
    thread: u64,
}

/// Nanoseconds this thread has run.
fn ran() -> u64 {
    let text = std::fs::read_to_string("/proc/thread-self/schedstat").unwrap_or_default();
    text.split(' ').next().and_then(|n| n.parse().ok()).unwrap_or(0)
}

/// The clock of the core this thread is on, in GHz.
fn clock() -> f64 {
    let stat = std::fs::read_to_string("/proc/thread-self/stat").unwrap_or_default();
    let core = stat.rsplit(')').next().and_then(|rest| rest.split_whitespace().nth(36)).unwrap_or("0").to_owned();
    let path = format!("/sys/devices/system/cpu/cpu{core}/cpufreq/scaling_cur_freq");
    std::fs::read_to_string(path).ok().and_then(|khz| khz.trim().parse::<f64>().ok()).unwrap_or(0.0) / 1e6
}

impl Timed {
    pub fn new(editor: Editor, on: bool) -> Self {
        Self { editor, on, begun: Instant::now(), frames: 0, ours: 0, cycles: 0.0, thread: ran() }
    }
}

impl App for Timed {
    fn frame(&mut self, ui: &mut Ui) {
        if !self.on {
            return self.editor.frame(ui);
        }
        let before = ran();
        self.editor.frame(ui);
        let took = ran() - before;
        self.frames += 1;
        self.ours += took;
        self.cycles += took as f64 * clock();
        let seconds = self.begun.elapsed().as_secs_f64();
        if seconds > 4.0 {
            let of = |ns: f64| 100.0 * ns / (1e9 * seconds);
            println!(
                "{:.0} frames a second, {:.2} ms each of ours at {:.1} GHz: {:.1} % of a core at 4 GHz; the thread with the driver {:.1} % as it is",
                f64::from(self.frames) / seconds, self.ours as f64 / 1e6 / f64::from(self.frames), self.cycles / self.ours.max(1) as f64,
                of(self.cycles / 4.0), of((ran() - self.thread) as f64),
            );
            (self.begun, self.frames, self.ours, self.cycles, self.thread) = (Instant::now(), 0, 0, 0.0, ran());
        }
    }

    fn poll(&mut self) -> bool {
        self.editor.poll()
    }

    fn own_keys(&self) -> &'static [Shortcut] {
        self.editor.own_keys()
    }
}
