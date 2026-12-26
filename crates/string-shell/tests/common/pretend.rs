//! A pretend user who does one thing per frame in the real editor, while the host does its own.
#![allow(dead_code)]

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use string_shell::core::{Command, Core};
use string_shell::editor::{Editor, Tab, HEIGHT, WIDTH};
use string_shell::looks;
use ui_kit::window::{Act, Snapshot};
use ui_kit::{open, App, Pos, Rect, Ui, WindowOptions};

/// Whether there is a display to open windows on.
pub fn seen() -> bool {
    cfg!(target_os = "linux") && std::env::var_os("DISPLAY").is_some_and(|d| !d.is_empty())
}

/// Runs before each frame, with the number of the act that comes with it.
pub type Host = Box<dyn FnMut(&Core, usize) + Send>;

/// Hears what the audio thread is sent in a frame.
pub type Ear = Box<dyn FnMut(&Core, Vec<Command>) + Send>;

/// The real editor, with the host's turn before every frame and the audio thread's after it.
struct Played {
    editor: Editor,
    core: Arc<Core>,
    frames: usize,
    host: Host,
    ear: Ear,
}

impl App for Played {
    fn frame(&mut self, ui: &mut Ui) {
        self.frames += 1;
        // The first act comes with the third frame.
        if let Some(act) = self.frames.checked_sub(3) {
            (self.host)(&self.core, act);
        }
        self.editor.frame(ui);
        let mut commands = Vec::new();
        self.core.take_commands(&mut commands);
        (self.ear)(&self.core, commands);
    }

    fn poll(&mut self) -> bool {
        true
    }
}

/// Plays `script` on a page over `core`; what the audio thread was sent meanwhile.
pub fn play(core: &Arc<Core>, tab: Tab, script: Vec<Act>, host: impl FnMut(&Core, usize) + Send + 'static) -> Vec<Command> {
    let sent = Arc::new(Mutex::new(Vec::new()));
    let all = Arc::clone(&sent);
    play_to(core, tab, script, host, move |_, commands| all.lock().unwrap().extend(commands));
    let sent = std::mem::take(&mut *sent.lock().unwrap());
    sent
}

/// The same, with something that listens while it is played.
pub fn play_to(
    core: &Arc<Core>, tab: Tab, script: Vec<Act>, host: impl FnMut(&Core, usize) + Send + 'static,
    ear: impl FnMut(&Core, Vec<Command>) + Send + 'static,
) {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let n = COUNT.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("string-shell-script-{}-{n}.png", std::process::id()));
    let options = WindowOptions {
        title: format!("string-shell script {n}"), width: WIDTH, height: HEIGHT,
        // The window closes once the last act is played.
        snapshot: Some(Snapshot { path: path.clone(), frame: 1 }), script, ..WindowOptions::default()
    };
    let window = open(options, None, {
        let core = core.clone();
        move |_| {
            let mut editor = Editor::new(core.clone(), looks::of(core.kind()));
            editor.show(tab);
            Played { editor, core, frames: 0, host: Box::new(host), ear: Box::new(ear) }
        }
    });
    window.expect("a window").run_until_closed().expect("it ran");
    let _ = std::fs::remove_file(path);
}

pub fn nothing(_: &Core, _: usize) {}

/// How many times something can be undone.
pub fn undos(core: &Core) -> usize {
    std::iter::from_fn(|| core.undo().then_some(())).count()
}

/// A click in the middle of something.
pub fn on(rect: Rect) -> [Act; 5] {
    click(rect.center())
}

pub fn click(at: Pos) -> [Act; 5] {
    [Act::Move(at), Act::Press, Act::Wait, Act::Release, Act::Wait]
}
