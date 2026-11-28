//! A minimal built-in file browser for picking a sample.

use std::path::{Path, PathBuf};
use ui_kit::{Align, MouseCursor, Pos, Rect, Text, Ui};

const AUDIO_EXTENSIONS: [&str; 7] = ["wav", "wave", "flac", "mp3", "ogg", "aif", "aiff"];
const ROW: f32 = 26.0;

pub fn is_audio_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| AUDIO_EXTENSIONS.iter().any(|a| a.eq_ignore_ascii_case(e)))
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
}

pub enum BrowserAction {
    None,
    Close,
    Pick(PathBuf),
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map_or_else(|| PathBuf::from("/"), PathBuf::from)
}

impl Browser {
    /// Opens in the folder of `current` if there is one, otherwise in the home folder.
    pub fn new(current: Option<&Path>) -> Self {
        let dir = current.and_then(Path::parent).filter(|d| d.is_dir()).map_or_else(home_dir, Path::to_owned);
        let mut browser = Self { dir, entries: Vec::new(), error: None };
        browser.read();
        browser
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn enter(&mut self, dir: PathBuf) {
        self.dir = dir;
        self.read();
    }

    fn read(&mut self) {
        self.entries.clear();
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
            if is_dir || is_audio_file(&path) {
                self.entries.push(Entry { name, path, is_dir });
            }
        }
        self.entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    }

    pub fn frame(&mut self, ui: &mut Ui, rect: Rect) -> BrowserAction {
        let t = ui.theme;
        let mut action = BrowserAction::None;
        ui.panel(rect);
        let mut inner = rect.inset(12.0);
        let mut bar = inner.take_top(28.0);
        if ui.button(Ui::id("browser-close"), bar.take_right(70.0), "Close") || ui.input.key(ui_kit::Key::Escape) {
            action = BrowserAction::Close;
        }
        bar.take_right(8.0);
        if ui.button(Ui::id("browser-home"), bar.take_right(70.0), "Home") {
            self.enter(home_dir());
        }
        bar.take_right(8.0);
        if ui.button(Ui::id("browser-up"), bar.take_right(70.0), "Up") {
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
            ui.p.text_in(view, "No folders or audio files here", Text::new(t.font, t.text_dim).align(Align::Center));
            return action;
        }

        let scroll_id = Ui::id("browser-list");
        let offset = ui.scroll(scroll_id, view, self.entries.len() as f32 * ROW);
        let row_base = Ui::id("browser-row");
        let mut enter = None;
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
            } else if it.clicked {
                action = BrowserAction::Pick(entry.path.clone());
            }
            ui.p.clipped(view, |p| {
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
