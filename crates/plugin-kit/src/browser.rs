//! A minimal built-in file browser: folders and the files of chosen types, in any rectangle of a
//! window.
//!
//! Clicking a folder opens it. Clicking a file either picks it right away (the default) or
//! highlights it, so the caller can preview it; then a double click or Enter picks. Ctrl-click and
//! Shift-click highlight several files, and Up / Down move the highlight.

use std::path::{Path, PathBuf};
use ui_kit::{Align, Key, MouseCursor, Pos, Rect, Text, Ui};

/// The audio formats the sample players accept.
pub const AUDIO_EXTENSIONS: [&str; 7] = ["wav", "wave", "flac", "mp3", "ogg", "aif", "aiff"];
const ROW: f32 = 26.0;
/// Below this width the buttons of the top bar shrink to leave room for the folder name.
const NARROW: f32 = 360.0;

/// Whether `path` ends in one of `extensions` (compared without regard to case).
pub fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| extensions.iter().any(|a| a.eq_ignore_ascii_case(e)))
}

pub fn is_audio_file(path: &Path) -> bool {
    has_extension(path, &AUDIO_EXTENSIONS)
}

struct Entry {
    name: String,
    path: PathBuf,
    is_dir: bool,
}

pub struct Browser {
    dir: PathBuf,
    entries: Vec<Entry>,
    error: Option<String>,
    extensions: Vec<String>,
    /// Highlighted files, in the order they were highlighted.
    selected: Vec<PathBuf>,
    /// The row Up / Down move from and Shift-click extends from.
    cursor: Option<usize>,
    /// The cursor moved by keyboard and the list should scroll to show it.
    reveal: bool,
    /// A click on a file picks it at once. When off, a click only highlights and a double click
    /// or Enter picks.
    pub pick_on_click: bool,
    /// Draw a Close button (and close on Escape).
    pub show_close: bool,
}

/// What the user did in the browser this frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BrowserAction {
    None,
    Close,
    /// A file became the highlighted one (click or arrow keys), for previewing.
    Highlight(PathBuf),
    /// The user chose these files: one, unless several were highlighted.
    Pick(Vec<PathBuf>),
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map_or_else(|| PathBuf::from("/"), PathBuf::from)
}

impl Browser {
    /// Opens in the folder of `current` if there is one, otherwise in the home folder. Shows
    /// audio files.
    pub fn new(current: Option<&Path>) -> Self {
        let dir = current.and_then(Path::parent).filter(|d| d.is_dir()).map_or_else(home_dir, Path::to_owned);
        Self::in_dir(&dir)
    }

    /// Opens in `dir`, or in the home folder when that is not a folder. Shows audio files.
    pub fn in_dir(dir: &Path) -> Self {
        let dir = if dir.is_dir() { dir.to_owned() } else { home_dir() };
        let mut browser = Self {
            dir,
            entries: Vec::new(),
            error: None,
            extensions: AUDIO_EXTENSIONS.iter().map(|e| (*e).to_owned()).collect(),
            selected: Vec::new(),
            cursor: None,
            reveal: false,
            pick_on_click: true,
            show_close: true,
        };
        browser.read();
        browser
    }

    /// Shows files ending in one of `extensions` (without the dot) instead of the audio formats.
    pub fn with_extensions(mut self, extensions: &[&str]) -> Self {
        self.extensions = extensions.iter().map(|e| e.to_ascii_lowercase()).collect();
        self.read();
        self
    }

    /// The folder being shown. Keep it to open the next browser in the same place.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The highlighted files.
    pub fn selected(&self) -> &[PathBuf] {
        &self.selected
    }

    fn enter(&mut self, dir: PathBuf) {
        self.dir = dir;
        self.read();
    }

    fn accepts(&self, path: &Path) -> bool {
        let extensions: Vec<&str> = self.extensions.iter().map(String::as_str).collect();
        has_extension(path, &extensions)
    }

    fn read(&mut self) {
        self.entries.clear();
        self.selected.clear();
        self.cursor = None;
        self.error = None;
        let listing = match std::fs::read_dir(&self.dir) {
            Ok(listing) => listing,
            Err(e) => {
                self.error = Some(format!("Cannot open this folder: {e}"));
                return;
            }
        };
        for entry in listing.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            // `is_dir` follows symlinks, which is what a user browsing expects.
            let is_dir = path.is_dir();
            if is_dir || self.accepts(&path) {
                self.entries.push(Entry { name, path, is_dir });
            }
        }
        self.entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    }

    /// Highlights row `i` the way a click with these modifiers does, and returns the file that
    /// became the highlighted one. Folders are never highlighted.
    fn select(&mut self, i: usize, ctrl: bool, shift: bool) -> Option<PathBuf> {
        let entry = self.entries.get(i)?;
        if entry.is_dir {
            return None;
        }
        let path = entry.path.clone();
        if shift && self.cursor.is_some() {
            let from = self.cursor.unwrap_or(i);
            let (lo, hi) = (from.min(i), from.max(i));
            self.selected = self.entries[lo..=hi].iter().filter(|e| !e.is_dir).map(|e| e.path.clone()).collect();
            // The anchor stays where the range started.
            return Some(path);
        }
        if ctrl {
            match self.selected.iter().position(|p| *p == path) {
                Some(at) => {
                    self.selected.remove(at);
                }
                None => self.selected.push(path.clone()),
            }
        } else {
            self.selected = vec![path.clone()];
        }
        self.cursor = Some(i);
        Some(path)
    }

    /// Moves the highlight `by` rows (Up / Down). Highlights the file it lands on.
    fn step(&mut self, by: isize) -> Option<PathBuf> {
        if self.entries.is_empty() {
            return None;
        }
        let last = self.entries.len() - 1;
        let to = match self.cursor {
            Some(at) => at.saturating_add_signed(by).min(last),
            None if by >= 0 => 0,
            None => last,
        };
        self.cursor = Some(to);
        self.reveal = true;
        self.selected.clear();
        self.select(to, false, false)
    }

    /// Draws the browser in `rect` and says what the user did.
    pub fn frame(&mut self, ui: &mut Ui, rect: Rect) -> BrowserAction {
        let t = ui.theme;
        let mut action = BrowserAction::None;
        ui.panel(rect);
        let mut inner = rect.inset(12.0);
        let mut bar = inner.take_top(28.0);
        let button_w = if rect.w < NARROW { 52.0 } else { 70.0 };
        if self.show_close {
            ui.own_keys(&[Key::Escape]);
            if ui.button(Ui::id("browser-close"), bar.take_right(button_w), "Close") || ui.input.key(Key::Escape) {
                action = BrowserAction::Close;
            }
            bar.take_right(8.0);
        }
        if ui.button(Ui::id("browser-home"), bar.take_right(button_w), "Home") {
            self.enter(home_dir());
        }
        bar.take_right(8.0);
        if ui.button(Ui::id("browser-up"), bar.take_right(button_w), "Up") {
            if let Some(parent) = self.dir.parent().map(Path::to_owned) {
                self.enter(parent);
            }
        }
        bar.take_right(12.0);
        ui.p.text_in(bar, &self.dir.display().to_string(), Text::new(t.font, t.text).bold());

        inner.take_top(8.0);
        let list = inner;
        ui.well(list);
        let view = list.inset(4.0);
        if let Some(error) = &self.error {
            ui.p.text_in(view, error, Text::new(t.font, t.danger).align(Align::Center));
            return action;
        }
        if self.entries.is_empty() {
            let what = if self.extensions.is_empty() { "No folders here".to_owned() } else { "No folders or matching files here".to_owned() };
            ui.p.text_in(view, &what, Text::new(t.font, t.text_dim).align(Align::Center));
            return action;
        }

        let mut enter = None;
        let input = ui.input;
        ui.own_keys(&[Key::Up, Key::Down, Key::Enter]);
        if input.key(Key::Down) {
            if let Some(path) = self.step(1) {
                action = BrowserAction::Highlight(path);
            }
        }
        if input.key(Key::Up) {
            if let Some(path) = self.step(-1) {
                action = BrowserAction::Highlight(path);
            }
        }
        if input.key(Key::Enter) {
            match self.cursor.and_then(|i| self.entries.get(i)) {
                Some(entry) if entry.is_dir => enter = Some(entry.path.clone()),
                _ if !self.selected.is_empty() => action = BrowserAction::Pick(self.selected.clone()),
                _ => {}
            }
        }

        let scroll_id = Ui::id("browser-list");
        let offset = ui.scroll(scroll_id, view, self.entries.len() as f32 * ROW);
        if let (true, Some(at)) = (self.reveal, self.cursor) {
            self.reveal = false;
            let top = at as f32 * ROW;
            if top < offset {
                ui.set_scroll(scroll_id, top);
            } else if top + ROW > offset + view.h {
                ui.set_scroll(scroll_id, top + ROW - view.h);
            }
            ui.request_redraw();
        }
        let row_base = Ui::id("browser-row");
        let (ctrl, shift) = (input.ctrl, input.shift);
        let mut clicked = None;
        for (i, entry) in self.entries.iter().enumerate() {
            let row = Rect::new(view.x, view.y + i as f32 * ROW - offset, view.w - 8.0, ROW);
            let visible = row.intersect(&view);
            if visible.h <= 0.0 {
                continue;
            }
            let it = ui.interact(Ui::id_n(row_base, i), visible);
            if it.hovered {
                ui.set_cursor(MouseCursor::Hand);
            }
            if it.clicked && entry.is_dir {
                enter = Some(entry.path.clone());
            } else if it.clicked || (it.pressed && it.double) {
                clicked = Some((i, it.pressed && it.double));
            }
            let chosen = self.selected.contains(&entry.path);
            ui.p.clipped(view, |p| {
                if chosen {
                    p.rrect(row, t.radius - 2.0, t.accent.alpha(0.25));
                }
                if it.hovered || it.held {
                    p.rrect(row, t.radius - 2.0, t.control_hover);
                }
                let icon = Rect::new(row.x + 8.0, row.y + 7.0, 14.0, 12.0);
                if entry.is_dir {
                    p.rrect(Rect::new(icon.x, icon.y, 7.0, 4.0), 1.5, t.accent.alpha(0.9));
                    p.rrect(Rect::new(icon.x, icon.y + 2.0, icon.w, icon.h - 2.0), 2.0, t.accent.alpha(0.9));
                } else {
                    for (k, h) in [5.0, 11.0, 7.0, 9.0].iter().enumerate() {
                        p.rect(Rect::new(icon.x + k as f32 * 4.0, icon.y + (icon.h - h) * 0.5, 2.0, *h), t.accent2);
                    }
                }
                let color = if entry.is_dir { t.text } else { t.text.mix(t.text_dim, 0.25) };
                p.text(Pos::new(row.x + 32.0, row.y + ROW * 0.5), &entry.name, Text::new(t.font, color));
            });
        }
        if let Some((i, double)) = clicked {
            if double && self.selected.len() == 1 {
                // The first click of the double click already highlighted it.
                action = BrowserAction::Pick(self.selected.clone());
            } else if let Some(path) = self.select(i, ctrl, shift) {
                action = if self.pick_on_click && !ctrl && !shift { BrowserAction::Pick(vec![path]) } else { BrowserAction::Highlight(path) };
            }
        }
        if let Some(dir) = enter {
            self.enter(dir);
            ui.set_scroll(scroll_id, 0.0);
            ui.request_redraw();
        }
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_audio_files_by_extension() {
        assert!(is_audio_file(Path::new("/a/b/Break.FLAC")));
        assert!(is_audio_file(Path::new("loop.wav")));
        assert!(!is_audio_file(Path::new("notes.txt")));
        assert!(!is_audio_file(Path::new("wav")));
    }

    #[test]
    fn the_caller_chooses_which_extensions_show() {
        let dir = std::env::temp_dir().join(format!("plugin-kit-browser-ext-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["kit.json", "a.WAV", "b.txt"] {
            std::fs::write(dir.join(name), b"").unwrap();
        }
        let browser = Browser::in_dir(&dir).with_extensions(&["JSON", "txt"]);
        let names: Vec<&str> = browser.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["b.txt", "kit.json"]);
        assert!(has_extension(Path::new("X.Json"), &["json"]));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn folder_with(names: &[&str], tag: &str) -> (PathBuf, Browser) {
        let dir = std::env::temp_dir().join(format!("plugin-kit-browser-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        for name in names {
            std::fs::write(dir.join(name), b"").unwrap();
        }
        let browser = Browser::in_dir(&dir);
        (dir, browser)
    }

    #[test]
    fn clicks_highlight_one_file_and_ctrl_or_shift_extend_the_highlight() {
        let (dir, mut browser) = folder_with(&["a.wav", "b.wav", "c.wav", "d.wav"], "select");
        // Row 0 is the folder.
        assert_eq!(browser.select(0, false, false), None);
        assert_eq!(browser.select(1, false, false), Some(dir.join("a.wav")));
        assert_eq!(browser.selected(), [dir.join("a.wav")]);
        browser.select(3, true, false);
        assert_eq!(browser.selected(), [dir.join("a.wav"), dir.join("c.wav")]);
        browser.select(3, true, false);
        assert_eq!(browser.selected(), [dir.join("a.wav")]);
        browser.select(4, false, false);
        browser.select(2, false, true);
        assert_eq!(browser.selected(), [dir.join("b.wav"), dir.join("c.wav"), dir.join("d.wav")]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn arrow_keys_walk_the_rows_and_stop_at_the_ends() {
        let (dir, mut browser) = folder_with(&["a.wav", "b.wav"], "steps");
        assert_eq!(browser.step(1), None, "the first row is a folder");
        assert_eq!(browser.step(1), Some(dir.join("a.wav")));
        assert_eq!(browser.step(1), Some(dir.join("b.wav")));
        assert_eq!(browser.step(1), Some(dir.join("b.wav")));
        assert_eq!(browser.selected(), [dir.join("b.wav")]);
        assert_eq!(browser.step(-1), Some(dir.join("a.wav")));
        browser.enter(dir.join("sub"));
        assert!(browser.selected().is_empty() && browser.step(1).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn lists_folders_first_then_audio_files_and_survives_bad_folders() {
        let dir = std::env::temp_dir().join(format!("scratch-browser-test-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        for name in ["b.wav", "A.flac", "skip.txt", ".hidden.wav"] {
            std::fs::write(dir.join(name), b"").unwrap();
        }
        let browser = Browser::new(Some(&dir.join("b.wav")));
        let names: Vec<&str> = browser.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["sub", "A.flac", "b.wav"]);
        std::fs::remove_dir_all(&dir).unwrap();

        let mut browser = Browser::new(None);
        browser.enter(dir);
        assert!(browser.error.is_some() && browser.entries.is_empty());
    }
}
