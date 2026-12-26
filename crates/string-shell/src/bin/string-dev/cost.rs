//! What the window costs while it runs: the time our own code takes for a frame, without the graphics
//! driver, told every four seconds.
//!
//! By the clock on the wall. What Linux tells of the time a thread has run is only brought up to date now
//! and then, and misses much of a short frame. The clock can only say too much: when others run in between.

use std::time::Instant;
use string_shell::editor::Editor;
use ui_kit::{App, Shortcut, Ui};

/// Frames a second of a window in which everything moves.
const FULL: f64 = 30.0;

pub struct Timed {
    editor: Editor,
    /// Off, it is the editor and nothing else.
    on: bool,
    begun: Instant,
    /// Milliseconds of every frame, and the sum of the clocks of the cores in GHz.
    frames: Vec<f64>,
    clocks: f64,
}

/// The clock of the core this thread is on, in GHz; 0 where nobody tells.
fn clock() -> f64 {
    let stat = std::fs::read_to_string("/proc/thread-self/stat").unwrap_or_default();
    let core = stat.rsplit(')').next().and_then(|rest| rest.split_whitespace().nth(36)).unwrap_or("0").to_owned();
    let path = format!("/sys/devices/system/cpu/cpu{core}/cpufreq/scaling_cur_freq");
    std::fs::read_to_string(path).ok().and_then(|khz| khz.trim().parse::<f64>().ok()).unwrap_or(0.0) / 1e6
}

impl Timed {
    pub fn new(editor: Editor, on: bool) -> Self {
        Self { editor, on, begun: Instant::now(), frames: Vec::new(), clocks: 0.0 }
    }

    fn tell(&mut self) {
        let n = self.frames.len() as f64;
        let mean = self.frames.iter().sum::<f64>() / n;
        self.frames.sort_by(f64::total_cmp);
        let middle = self.frames[self.frames.len() / 2];
        println!(
            "{:.0} frames a second at {:.1} GHz; ours: {middle:.2} ms in the middle, {mean:.2} ms on average; at {FULL} frames {:.1} % and {:.1} % of this core",
            n / self.begun.elapsed().as_secs_f64(), self.clocks / n, FULL * middle / 10.0, FULL * mean / 10.0,
        );
        (self.begun, self.clocks) = (Instant::now(), 0.0);
        self.frames.clear();
    }
}

impl App for Timed {
    fn frame(&mut self, ui: &mut Ui) {
        if !self.on {
            return self.editor.frame(ui);
        }
        let before = Instant::now();
        self.editor.frame(ui);
        self.frames.push(before.elapsed().as_secs_f64() * 1e3);
        self.clocks += clock();
        if self.begun.elapsed().as_secs_f64() > 4.0 {
            self.tell();
        }
    }

    fn poll(&mut self) -> bool {
        self.editor.poll()
    }

    fn own_keys(&self) -> &'static [Shortcut] {
        self.editor.own_keys()
    }
}
