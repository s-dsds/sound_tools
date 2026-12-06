//! The file browser, over the right-hand side so the pads stay playable: for adding samples to
//! the selected pad, for replacing a layer's file, and for loading and saving kit files.
//!
//! A click highlights a file and plays it (when Preview is on); a double click or Enter takes
//! it. With several files highlighted, Enter puts one per pad from the selected pad, and
//! Shift+Enter makes them all layers of it.

use super::controls::fit;
use super::{pad_code, Editor, Overlay};
use crate::doc::{clean_name, DropAs, SourceDoc, KIT_EXTENSION};
use plugin_kit::browser::{Browser, BrowserAction};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use ui_kit::{Align, Key, Rect, Text, Ui};

const FOOTER_H: f32 = 46.0;
const NAME_FIELD: &str = "kit-file-name";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KitAction {
    Load,
    Save,
}

/// What the browser was opened for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    /// New layers for this pad (the selected one).
    Layers(usize),
    /// Another file for this layer (pad, slot).
    Replace(usize, usize),
    Kit(KitAction),
}

/// The open browser.
pub struct Panel {
    browser: Browser,
    purpose: Purpose,
    /// Highlighted files play.
    preview: bool,
    /// The folder it opened in (the home folder when the kits folder is not there yet).
    opened_in: PathBuf,
    /// The kit file's name, when saving.
    name: String,
    /// A kit file that exists and is to be overwritten if Save is pressed again.
    overwrite: Option<PathBuf>,
}

impl Panel {
    /// Where a kit is saved: the kits folder (made on the first save) until another folder is
    /// opened.
    fn save_dir(&self) -> PathBuf {
        let dir = self.browser.dir();
        if dir == self.opened_in {
            kits_dir()
        } else {
            dir.to_owned()
        }
    }
}

/// Where kit files go: `$XDG_DATA_HOME/dsds/pads/kits`, or `~/.local/share/dsds/pads/kits`.
pub fn kits_dir() -> PathBuf {
    kits_dir_from(std::env::var_os("XDG_DATA_HOME"), std::env::var_os("HOME"))
}

/// [`kits_dir`] for these values of `XDG_DATA_HOME` and `HOME`. A relative `XDG_DATA_HOME` is
/// ignored, as the specification asks.
pub fn kits_dir_from(xdg: Option<OsString>, home: Option<OsString>) -> PathBuf {
    let data = xdg.map(PathBuf::from).filter(|p| p.is_absolute()).or_else(|| home.map(|h| PathBuf::from(h).join(".local/share")));
    data.unwrap_or_else(std::env::temp_dir).join("dsds/pads/kits")
}

/// The kit file `name` stands for in `dir`: the name made safe for a file name, with the kit
/// extension. None for a name with nothing left.
pub fn kit_file(dir: &Path, name: &str) -> Option<PathBuf> {
    let stem: String = name.trim().chars().map(|c| if c == '/' || c == '\\' || c.is_control() { '-' } else { c }).collect();
    let stem = stem.trim_matches(|c: char| c == '.' || c.is_whitespace());
    (!stem.is_empty()).then(|| dir.join(format!("{stem}.{KIT_EXTENSION}")))
}

/// How several files picked at once are placed: one per pad, unless Shift is held.
pub fn spread(files: usize, shift: bool) -> DropAs {
    if files > 1 && !shift {
        DropAs::Pads
    } else {
        DropAs::Layers
    }
}

impl Editor {
    pub(super) fn open_browser(&mut self, purpose: Purpose) {
        let view = &self.doc.view;
        let browser = match purpose {
            Purpose::Kit(_) => Browser::in_dir(&kits_dir()).with_extensions(&[KIT_EXTENSION]),
            Purpose::Replace(pad, slot) => match self.doc.layer(pad, slot).and_then(|l| l.source.path()) {
                Some(path) if path.parent().is_some_and(Path::is_dir) => Browser::new(Some(path)),
                _ => Browser::in_dir(view.browser_dir.as_deref().or(view.sample_dir.as_deref()).unwrap_or(Path::new(""))),
            },
            Purpose::Layers(_) => Browser::in_dir(view.browser_dir.as_deref().or(view.sample_dir.as_deref()).unwrap_or(Path::new(""))),
        };
        let mut browser = browser;
        browser.pick_on_click = false;
        let opened_in = browser.dir().to_owned();
        let name = if self.doc.kit_name.trim().is_empty() { "My kit".to_owned() } else { self.doc.kit_name.trim().to_owned() };
        if let Overlay::Browser(old) = &self.overlay {
            self.remember_dir(old);
        }
        self.core.stop_audition();
        self.overlay = Overlay::Browser(Box::new(Panel { browser, purpose, preview: true, opened_in, name, overwrite: None }));
    }

    pub(super) fn close_browser(&mut self) {
        if let Overlay::Browser(panel) = std::mem::replace(&mut self.overlay, Overlay::None) {
            self.remember_dir(&panel);
        }
        self.core.stop_audition();
    }

    /// The folder samples were browsed in, for next time.
    fn remember_dir(&self, panel: &Panel) {
        if matches!(panel.purpose, Purpose::Kit(_)) {
            return;
        }
        let dir = panel.browser.dir().to_owned();
        if self.doc.view.browser_dir.as_ref() != Some(&dir) {
            self.core.set_view(|view| view.browser_dir = Some(dir));
        }
    }

    pub(super) fn browser_panel(&mut self, ui: &mut Ui, area: Rect) {
        let Overlay::Browser(mut panel) = std::mem::replace(&mut self.overlay, Overlay::None) else { return };
        // Adding layers follows the pad selected.
        if let Purpose::Layers(pad) = &mut panel.purpose {
            *pad = self.selected();
        }
        let mut rest = area;
        let footer = rest.take_bottom(FOOTER_H);
        rest.take_bottom(8.0);
        // The name field first, so Enter in it saves rather than picking the highlighted file.
        let typed_enter = panel.purpose == Purpose::Kit(KitAction::Save) && ui.editing_text() && ui.input.key(Key::Enter);
        let mut close = false;
        let action = panel.browser.frame(ui, rest);
        close |= self.browser_footer(ui, footer, &mut panel, typed_enter);
        match action {
            BrowserAction::None => {}
            BrowserAction::Close => close = true,
            BrowserAction::Highlight(path) => {
                if panel.purpose == Purpose::Kit(KitAction::Save) {
                    if let Some(stem) = path.file_stem() {
                        panel.name = clean_name(&stem.to_string_lossy());
                        panel.overwrite = None;
                    }
                } else if panel.preview && !matches!(panel.purpose, Purpose::Kit(_)) {
                    self.core.audition(&path);
                }
            }
            BrowserAction::Pick(paths) if !typed_enter => close |= self.take_picked(&mut panel, &paths, ui.input.shift),
            BrowserAction::Pick(_) => {}
        }
        if close {
            self.remember_dir(&panel);
            self.core.stop_audition();
        } else {
            self.overlay = Overlay::Browser(panel);
        }
    }

    /// Does what the browser was opened for with `paths`. True when it is done with.
    fn take_picked(&mut self, panel: &mut Panel, paths: &[PathBuf], shift: bool) -> bool {
        let Some(first) = paths.first() else { return false };
        match panel.purpose {
            Purpose::Layers(pad) => {
                let how = spread(paths.len(), shift);
                let placed = self.core.drop_files(pad, paths, how);
                match (placed, how) {
                    (0, _) => self.notify(format!("Nothing added: {} has no free layer", pad_code(pad)), true),
                    (1, _) => self.notify(format!("Added {} to {}", file_name(first), pad_code(pad)), false),
                    (n, DropAs::Layers) => self.notify(format!("Added {n} layers to {}", pad_code(pad)), false),
                    (n, DropAs::Pads) => self.notify(format!("Put {n} files on {} to {}", pad_code(pad), pad_code((pad + n - 1).min(pads_engine::PADS - 1))), false),
                }
                false
            }
            Purpose::Replace(pad, slot) => {
                self.core.set_layer_source(pad, slot, SourceDoc::file(first.clone()));
                self.notify(format!("{} now plays {}", pad_code(pad), file_name(first)), false);
                true
            }
            Purpose::Kit(KitAction::Load) => match self.core.load_kit(first) {
                Ok(()) => {
                    self.notify(format!("Loaded {} (Undo brings back the kit before)", file_name(first)), false);
                    true
                }
                Err(e) => {
                    self.notify(format!("Cannot load {}: {e}", file_name(first)), true);
                    false
                }
            },
            Purpose::Kit(KitAction::Save) => {
                if let Some(stem) = first.file_stem() {
                    panel.name = clean_name(&stem.to_string_lossy());
                }
                self.save_kit(panel)
            }
        }
    }

    /// Saves the kit under the name typed, asking first before replacing a file. True when
    /// saved.
    fn save_kit(&mut self, panel: &mut Panel) -> bool {
        let dir = panel.save_dir();
        let Some(path) = kit_file(&dir, &panel.name) else {
            self.notify("Type a name for the kit file", true);
            return false;
        };
        if path.exists() && panel.overwrite.as_ref() != Some(&path) {
            panel.overwrite = Some(path);
            self.notify("That kit file exists: press Save again to replace it", true);
            return false;
        }
        let saved = std::fs::create_dir_all(&dir).map_err(crate::core::KitError::Io).and_then(|()| self.core.save_kit(&path));
        match saved {
            Ok(()) => {
                if self.doc.kit_name.trim().is_empty() {
                    let name = clean_name(panel.name.trim());
                    self.core.edit(|d| d.kit_name = name);
                }
                self.notify(format!("Saved {}", path.display()), false);
                true
            }
            Err(e) => {
                self.notify(format!("Cannot save the kit: {e}"), true);
                false
            }
        }
    }

    /// Under the browser: Preview, what picking does, and the buttons that do it. True when the
    /// browser is done with.
    fn browser_footer(&mut self, ui: &mut Ui, area: Rect, panel: &mut Panel, typed_enter: bool) -> bool {
        let t = ui.theme;
        ui.panel(area);
        let mut row = area.inset_xy(12.0, 0.0).centered(area.w - 24.0, 28.0);
        let selected = panel.browser.selected().to_vec();
        let mut done = false;
        let kit = matches!(panel.purpose, Purpose::Kit(_));
        if !kit {
            let preview = row.take_left(92.0);
            if ui.toggle(Ui::id("browser-preview"), preview, "Preview", panel.preview, t.accent2) {
                panel.preview = !panel.preview;
                if !panel.preview {
                    self.core.stop_audition();
                }
            }
            self.hover(ui, preview, "Preview: a file plays when you highlight it.");
            row.take_left(10.0);
        }
        if let Some(dir) = self.doc.view.sample_dir.clone().filter(|d| !kit && d.is_dir() && d != panel.browser.dir()) {
            let go = row.take_left(96.0);
            if ui.button(Ui::id("browser-samples"), go, "Samples") {
                let mut browser = Browser::in_dir(&dir);
                browser.pick_on_click = false;
                panel.browser = browser;
            }
            self.hover(ui, go, "Goes to your sample folder (set in Settings).");
            row.take_left(10.0);
        }
        let mut buttons: Vec<(&str, u8)> = Vec::new();
        let what = match panel.purpose {
            Purpose::Layers(pad) => {
                if selected.len() > 1 {
                    buttons.push(("As layers", 1));
                    buttons.push(("One per pad", 2));
                } else {
                    buttons.push(("Add layer", 1));
                }
                format!("Adding to {} {}", pad_code(pad), self.doc.label(pad))
            }
            Purpose::Replace(pad, slot) => {
                buttons.push(("Replace", 1));
                let n = self.doc.pads[pad].layers[..=slot.min(pads_engine::LAYERS - 1)].iter().flatten().count();
                format!("A new file for layer {n} of {}", pad_code(pad))
            }
            Purpose::Kit(KitAction::Load) => {
                buttons.push(("Load kit", 1));
                "Load a kit: it replaces every pad (Undo brings them back)".to_owned()
            }
            Purpose::Kit(KitAction::Save) => {
                let label = if panel.overwrite.is_some() { "Replace" } else { "Save" };
                buttons.push((label, 3));
                String::new()
            }
        };
        let mut right = row;
        let mut clicked = None;
        for (label, code) in buttons.iter().rev() {
            let w = if *code == 2 { 104.0 } else { 92.0 };
            let rect = right.take_right(w);
            right.take_right(6.0);
            let primary = buttons.last().is_some_and(|(_, c)| c == code);
            let ready = *code == 3 || !selected.is_empty();
            if ui.button_ex(Ui::id_n(Ui::id("browser-do"), usize::from(*code)), rect, label, primary && ready, t.accent) && ready {
                clicked = Some(*code);
            }
        }
        right.take_right(6.0);
        if panel.purpose == Purpose::Kit(KitAction::Save) {
            let label = right.take_left(42.0);
            ui.p.text_in(label, "Name", Text::new(t.font_small, t.text_dim));
            let field = right.take_left((right.w - 4.0).min(260.0));
            let before = panel.name.clone();
            ui.text_field(Ui::id(NAME_FIELD), field, &mut panel.name, crate::doc::MAX_NAME);
            if panel.name != before {
                panel.overwrite = None;
            }
            self.hover(ui, field, &format!("The kit file's name; it is saved in {}. Enter saves.", panel.save_dir().display()));
            right.take_left(10.0);
            let style = Text::new(t.font_small, t.text_faint);
            let shown = fit(&ui.p, &format!("into {}", panel.save_dir().display()), style, right.w);
            ui.p.text_in(right, &shown, style);
            if typed_enter {
                clicked = Some(3);
            }
        } else {
            let style = Text::new(t.font_small, t.text_dim);
            let shown = fit(&ui.p, &what, style, right.w);
            ui.p.text_in(right, &shown, style.align(Align::Right));
        }
        match clicked {
            Some(1) => done = self.take_picked(panel, &selected, true),
            Some(2) => done = self.take_picked(panel, &selected, false),
            Some(3) => done = self.save_kit(panel),
            _ => {}
        }
        if self.hovering(ui, area) && self.hint.is_empty() {
            self.hint = match panel.purpose {
                Purpose::Layers(pad) => format!(
                    "Double-click or Enter adds the file as a layer of {}. Several highlighted (Ctrl or Shift click): Enter puts one per pad from there, Shift+Enter makes them all layers.",
                    pad_code(pad)
                ),
                Purpose::Replace(..) => "Double-click or Enter: the layer plays this file instead, with all its settings.".to_owned(),
                Purpose::Kit(KitAction::Load) => "Double-click or Enter loads the kit file.".to_owned(),
                Purpose::Kit(KitAction::Save) => "Type a name and press Enter or Save; click a kit file to save over it.".to_owned(),
            };
        }
        done
    }
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kits_live_in_the_data_folder_of_the_user() {
        let dir = |xdg: Option<&str>, home: Option<&str>| kits_dir_from(xdg.map(OsString::from), home.map(OsString::from));
        assert_eq!(dir(Some("/data"), Some("/home/u")), PathBuf::from("/data/dsds/pads/kits"));
        assert_eq!(dir(None, Some("/home/u")), PathBuf::from("/home/u/.local/share/dsds/pads/kits"));
        assert_eq!(dir(Some("relative"), Some("/home/u")), PathBuf::from("/home/u/.local/share/dsds/pads/kits"), "a relative one is ignored");
        assert_eq!(dir(Some(""), Some("/home/u")), PathBuf::from("/home/u/.local/share/dsds/pads/kits"));
    }

    #[test]
    fn a_kit_file_is_named_after_the_kit_without_path_separators() {
        let dir = Path::new("/kits");
        assert_eq!(kit_file(dir, " Dusty breaks "), Some(PathBuf::from("/kits/Dusty breaks.padskit")));
        assert_eq!(kit_file(dir, "a/b"), Some(PathBuf::from("/kits/a-b.padskit")));
        assert_eq!(kit_file(dir, "../up"), Some(PathBuf::from("/kits/-up.padskit")), "never leaves the folder");
        assert_eq!(kit_file(dir, " .. "), None);
        assert_eq!(kit_file(dir, ""), None);
    }

    #[test]
    fn several_files_go_one_per_pad_unless_shift_is_held() {
        assert_eq!(spread(3, false), DropAs::Pads);
        assert_eq!(spread(3, true), DropAs::Layers);
        assert_eq!(spread(1, false), DropAs::Layers, "a single file is a layer");
    }
}
