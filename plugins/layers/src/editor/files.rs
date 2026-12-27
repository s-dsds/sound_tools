//! Choosing a file. Any file will do: what is not audio is read as bytes, in a format chosen here.
//!
//! The browser of `plugin-kit` shows only files with certain endings, so this is one of our own.

use super::{Editor, GAP};
use layers_engine::{Layer, RawFormat, Source};
use plugin_kit::browser::is_audio_file;
use std::path::{Path, PathBuf};
use ui_kit::{Align, Key, MouseCursor, Pos, Rect, Text, Ui};

const ROW: f32 = 22.0;
/// Rates offered for bytes: old sample discs, telephones and machines, and today's.
const RATES: [u32; 10] = [4000, 5512, 8000, 8363, 11_025, 16_000, 22_050, 32_000, 44_100, 48_000];

struct Entry {
    name: String,
    path: PathBuf,
    is_dir: bool,
    is_audio: bool,
    size: u64,
}

pub(super) struct Files {
    dir: PathBuf,
    entries: Vec<Entry>,
    error: Option<String>,
    cursor: Option<usize>,
    /// The layer that gets the file; None for a new one.
    layer: Option<usize>,
    /// Read even audio files as bytes.
    force: bool,
    format: RawFormat,
    /// Play what is highlighted.
    listen: bool,
}

fn home() -> PathBuf {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map_or_else(|| PathBuf::from("/"), PathBuf::from)
}

fn size(bytes: u64) -> String {
    match bytes {
        0..=1023 => format!("{bytes} B"),
        1024..=1_048_575 => format!("{} KB", bytes / 1024),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.0),
    }
}

impl Files {
    /// Opens where the current file is, or else in `dir`, or at home.
    pub(super) fn new(dir: Option<&Path>, layer: Option<usize>, current: Option<&Source>) -> Self {
        let beside = current.and_then(Source::path).and_then(Path::parent).filter(|d| d.is_dir());
        let dir = beside.or(dir).filter(|d| d.is_dir()).map_or_else(home, Path::to_owned);
        let raw = if let Some(Source::File { raw, .. }) = current { *raw } else { None };
        let mut files = Self {
            dir,
            entries: Vec::new(),
            error: None,
            cursor: None,
            layer,
            force: raw.is_some(),
            format: raw.unwrap_or_default(),
            listen: true,
        };
        files.read();
        files.cursor = current.and_then(Source::path).and_then(|p| files.entries.iter().position(|e| e.path == p));
        files
    }

    fn read(&mut self) {
        self.entries.clear();
        self.cursor = None;
        let listing = std::fs::read_dir(&self.dir);
        self.error = listing.as_ref().err().map(|e| format!("Cannot open this folder: {e}"));
        for entry in listing.into_iter().flatten().flatten() {
            let (path, name) = (entry.path(), entry.file_name().to_string_lossy().into_owned());
            // Follows links, as somebody looking for a file expects.
            let Ok(about) = std::fs::metadata(&path) else { continue };
            // Not a device or a pipe, which may never end.
            if !name.starts_with('.') && (about.is_dir() || about.is_file()) {
                self.entries.push(Entry { is_dir: about.is_dir(), is_audio: is_audio_file(&path), size: about.len(), name, path });
            }
        }
        self.entries.sort_by_cached_key(|e| (!e.is_dir, !e.is_audio, e.name.to_lowercase()));
    }

    fn enter(&mut self, dir: PathBuf) {
        self.dir = dir;
        self.read();
    }

    fn source(&self) -> Option<Source> {
        let entry = self.cursor.and_then(|i| self.entries.get(i)).filter(|e| !e.is_dir)?;
        let raw = (self.force || (!entry.is_audio && self.format != RawFormat::default())).then_some(self.format);
        Some(Source::File { path: entry.path.clone(), raw })
    }
}

impl Editor {
    pub(super) fn file_page(&mut self, ui: &mut Ui, area: Rect) {
        let Some(mut files) = self.files.take() else { return };
        let theme = ui.theme;
        ui.panel(area);
        let mut inner = area.inset(12.0);
        let mut bar = inner.take_top(28.0);
        ui.own_keys(&[Key::Escape, Key::Up, Key::Down, Key::Enter]);
        let close = ui.button(Ui::id("files-close"), bar.take_right(64.0), "Close") || ui.input.key(Key::Escape);
        bar.take_right(GAP);
        if ui.button(Ui::id("files-home"), bar.take_right(64.0), "Home") {
            files.enter(home());
        }
        bar.take_right(GAP);
        if ui.button(Ui::id("files-up"), bar.take_right(48.0), "Up") {
            if let Some(parent) = files.dir.parent().map(Path::to_owned) {
                files.enter(parent);
            }
        }
        ui.p.text_in(bar, &files.dir.display().to_string(), Text::new(theme.font, theme.text).bold());
        inner.take_top(GAP);
        let options = inner.take_bottom(58.0);
        inner.take_bottom(GAP);

        let before = files.source();
        let mut take = self.file_list(ui, inner, &mut files);
        take |= raw_options(ui, options, &mut files);
        let source = files.source();
        if source != before {
            match source.clone().filter(|_| files.listen) {
                Some(source) => self.core.preview(source),
                None => self.core.stop_preview(),
            }
        }
        match source.filter(|_| take) {
            Some(source) => {
                self.core.stop_preview();
                match files.layer {
                    // Its settings stay; what counts in frames of the old file goes.
                    Some(i) => self.core.edit_layer(i, |l| {
                        let was = std::mem::replace(l, Layer::new(source));
                        *l = Layer {
                            source: std::mem::take(&mut l.source),
                            start: 0,
                            end: None,
                            main_loop: Default::default(),
                            sustain_loop: Default::default(),
                            slices: Default::default(),
                            ..was
                        };
                    }),
                    None => {
                        self.core.add_layer(Layer::new(source));
                    }
                }
                self.core.set_view(|v| v.folder = Some(files.dir.clone()));
            }
            None if close => self.core.stop_preview(),
            None => self.files = Some(files),
        }
        ui.request_redraw();
    }

    /// The list; true when the highlighted file is taken.
    fn file_list(&mut self, ui: &mut Ui, area: Rect, files: &mut Files) -> bool {
        let theme = ui.theme;
        ui.well(area);
        let view = area.inset(4.0);
        if files.entries.is_empty() {
            let text = files.error.as_deref().unwrap_or("Nothing here");
            ui.p.text_in(view, text, Text::new(theme.font, theme.text_dim).align(Align::Center));
            return false;
        }
        let list = Ui::id("files");
        let mut take = false;
        let mut enter = None;
        let step = i32::from(ui.input.key(Key::Down)) - i32::from(ui.input.key(Key::Up));
        if step != 0 {
            let last = files.entries.len() as i32 - 1;
            files.cursor = Some(files.cursor.map_or(0, |c| (c as i32 + step).clamp(0, last)) as usize);
        }
        let offset = ui.scroll(list, view, files.entries.len() as f32 * ROW);
        if let (true, Some(at)) = (step != 0, files.cursor) {
            let top = at as f32 * ROW;
            ui.set_scroll(list, offset.clamp((top + ROW - view.h).max(0.0), top.max((top + ROW - view.h).max(0.0))));
        }
        let mut pressed = None;
        for (i, entry) in files.entries.iter().enumerate() {
            let row = Rect::new(view.x, view.y + i as f32 * ROW - offset, view.w - 8.0, ROW);
            let visible = row.intersect(&view);
            if visible.h <= 0.0 {
                continue;
            }
            let it = ui.interact(Ui::id_n(list, i), visible);
            if it.hovered {
                ui.set_cursor(MouseCursor::Hand);
            }
            if it.pressed {
                pressed = Some(i);
                take |= it.double && !entry.is_dir;
            }
            if it.clicked && entry.is_dir {
                enter = Some(entry.path.clone());
            }
            let ink = match (entry.is_dir, entry.is_audio) {
                (true, _) => theme.accent,
                (_, true) => theme.text,
                _ => theme.text_dim,
            };
            ui.p.clipped(view, |p| {
                if files.cursor == Some(i) || it.hovered {
                    p.rect(row, if files.cursor == Some(i) { theme.accent.alpha(0.25) } else { theme.control_hover });
                }
                let name = if entry.is_dir { format!("{}/", entry.name) } else { entry.name.clone() };
                p.text(Pos::new(row.x + 8.0, row.y + ROW * 0.5), &name, Text::new(theme.font, ink));
                if !entry.is_dir {
                    let about = if entry.is_audio { size(entry.size) } else { format!("bytes   {}", size(entry.size)) };
                    p.text_in(row.inset_xy(8.0, 0.0), &about, Text::new(theme.font_small, theme.text_faint).align(Align::Right));
                }
            });
        }
        files.cursor = pressed.or(files.cursor);
        if ui.input.key(Key::Enter) {
            match files.cursor.and_then(|i| files.entries.get(i)) {
                Some(entry) if entry.is_dir => enter = Some(entry.path.clone()),
                Some(_) => take = true,
                None => {}
            }
        }
        if let Some(dir) = enter {
            files.enter(dir);
            ui.set_scroll(list, 0.0);
        }
        take
    }
}

/// How bytes are read, and the button that takes the file: true when clicked.
fn raw_options(ui: &mut Ui, mut area: Rect, files: &mut Files) -> bool {
    let theme = ui.theme;
    let mut top = area.take_top(26.0);
    let take = files.source().is_some()
        && ui.button_ex(Ui::id("files-take"), top.take_right(140.0), if files.layer.is_some() { "Use this file" } else { "Add as layer" }, true, theme.accent);
    if ui.button_ex(Ui::id("files-listen"), top.take_left(64.0), "Listen", files.listen, theme.accent2) {
        files.listen = !files.listen;
    }
    top.take_left(GAP);
    if ui.button_ex(Ui::id("files-raw"), top.take_left(170.0), "Read audio files as bytes", files.force, theme.accent) {
        files.force = !files.force;
    }
    area.take_top(6.0);
    let mut row = area;
    let f = &mut files.format;
    ui.p.text_in(row.take_left(42.0), "Bytes", ui.dim_style());
    for (label, on, change) in [
        (if f.sixteen_bit { "16 bit" } else { "8 bit" }, f.sixteen_bit, (|f| f.sixteen_bit = !f.sixteen_bit) as fn(&mut RawFormat)),
        (if f.unsigned { "Unsigned" } else { "Signed" }, f.unsigned, |f| f.unsigned = !f.unsigned),
        (if f.stereo { "Stereo" } else { "Mono" }, f.stereo, |f| f.stereo = !f.stereo),
        (if f.big_endian { "High first" } else { "Low first" }, f.big_endian, |f| f.big_endian = !f.big_endian),
        ("Centred", f.center, |f| f.center = !f.center),
    ] {
        let id = Ui::id_n(Ui::id("raw"), row.x as usize);
        if ui.button_ex(id, row.take_left(74.0), label, on, theme.accent) {
            change(f);
        }
        row.take_left(4.0);
    }
    let names = RATES.map(|r| format!("{r} Hz"));
    let at = RATES.iter().position(|r| *r == f.rate).unwrap_or(3);
    if let Some(i) = ui.dropdown(Ui::id("raw-rate"), row.take_left(92.0), &names.each_ref().map(String::as_str), at) {
        f.rate = RATES[i];
    }
    take
}
