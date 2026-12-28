//! Opens a window, draws some frames, closes it and ends at once, as a host may do with a plugin's window. The program
//! must not end while the window's thread still puts OpenGL away: run it some hundred times in a row, on a hidden
//! display, and every run has to end with code 0.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ui_kit::{open, App, Ui, WindowOptions};

struct Counter(Arc<AtomicU32>);

impl App for Counter {
    fn frame(&mut self, ui: &mut Ui) {
        let area = ui.bounds;
        ui.caption(area.inset(20.0), "OPEN AND CLOSE");
        self.0.fetch_add(1, Ordering::Release);
        ui.request_redraw();
    }
}

fn main() {
    let frames = Arc::new(AtomicU32::new(0));
    let theirs = Arc::clone(&frames);
    let window = open(WindowOptions::default(), None, move |_| Counter(theirs)).expect("cannot open window");
    window.show().expect("cannot show window");
    let begun = Instant::now();
    while frames.load(Ordering::Acquire) < 2 {
        assert!(begun.elapsed() < Duration::from_secs(20), "nothing is drawn");
        std::thread::sleep(Duration::from_millis(1));
    }
    drop(window);
}
