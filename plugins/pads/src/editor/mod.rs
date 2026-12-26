//! The editor window.
//!
//! Left: the bank buttons, the sixteen pads of the bank on screen (pad 1 bottom left, as on an
//! MPC) and, under them, the selected pad's own controls. Right: the pad's layers and the
//! selected layer's editor (its source, then how it is shaped); the file browser and the
//! settings open over that side, so the pads stay playable. The top bar carries the kit, undo
//! and the master controls. The line at the bottom explains whatever is under the pointer.
//!
//! Every edit goes through [`Core::edit`]; drags open a gesture so that one drag is one undo
//! step.

mod browser_panel;
mod colors;
mod controls;
mod glyphs;
mod kits;
mod layers;
mod pad_strip;
mod pads;
mod sample_view;
mod settings;
mod shaping;
mod slicing;
mod synth_view;
mod top;

use crate::core::Core;
use crate::doc::{bank_of, Document, SourceDoc};
use crate::params;
use crate::pool::SampleStatus;
use crate::preview::SynthPreview;
use drum_synth::Sound;
use pads_engine::{Telemetry, BANKS, BANK_PADS, LAYERS, PADS};
use plugin_kit::Edit;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use ui_kit::{App, Key, Rect, Shortcut, Text, Ui};

pub use browser_panel::kits_dir;
pub use pads::pad_rect;
pub use slicing::SliceMode;

pub const WIDTH: f32 = 1240.0;
pub const HEIGHT: f32 = 780.0;

const MARGIN: f32 = 12.0;
const GAP: f32 = 10.0;
const HEADER_H: f32 = 64.0;
const HINT_H: f32 = 16.0;
const BANK_ROW_H: f32 = 28.0;
/// Side of the pad grid.
const GRID: f32 = 424.0;
const LAYERS_W: f32 = 290.0;
/// How fast a pad's flash dies away, per second.
const GLOW_FALL: f32 = 6.0;
/// How long a message in the top bar stays, in seconds.
const NOTICE_SECONDS: f64 = 5.0;

const BANK_NAMES: [&str; BANKS] = ["A", "B", "C", "D"];

/// "A1" to "D16".
fn pad_code(pad: usize) -> String {
    format!("{}{}", BANK_NAMES[bank_of(pad)], pad % BANK_PADS + 1)
}

/// The window's regions.
struct Areas {
    header: Rect,
    banks: Rect,
    grid: Rect,
    /// The selected pad's controls, under the grid.
    strip: Rect,
    /// Everything right of the pads: the layers and the layer editor, or a panel over them.
    right: Rect,
    layers: Rect,
    layer: Rect,
    hint: Rect,
}

fn areas(bounds: Rect) -> Areas {
    let mut area = bounds.inset(MARGIN);
    let header = area.take_top(HEADER_H);
    area.take_top(GAP);
    let hint = area.take_bottom(HINT_H);
    area.take_bottom(8.0);
    let mut left = area.take_left(GRID);
    area.take_left(GAP);
    let banks = left.take_top(BANK_ROW_H);
    left.take_top(8.0);
    let grid = left.take_top(GRID);
    left.take_top(GAP);
    let right = area;
    let mut rest = right;
    let layers = rest.take_left(LAYERS_W);
    rest.take_left(GAP);
    Areas { header, banks, grid, strip: left, right, layers, layer: rest, hint }
}

/// Where pad `k` (0..16) of the bank on screen sits in a window of the default size. For tests
/// that drive the window with a pointer.
pub fn default_pad_rect(k: usize) -> Rect {
    pad_rect(areas(Rect::new(0.0, 0.0, WIDTH, HEIGHT)).grid, k)
}

/// What covers the right-hand side.
enum Overlay {
    None,
    Browser(Box<browser_panel::Panel>),
    Settings,
    Kits,
}

/// A file the kit plays, as last looked at.
#[derive(Clone)]
struct FileInfo {
    status: Option<SampleStatus>,
    /// The tempo, if it is a loop of whole bars.
    bpm: Option<f64>,
}

/// A message in the top bar: what went wrong, or what was done.
struct Notice {
    text: String,
    until: f64,
    error: bool,
}

pub struct Editor {
    core: Arc<Core>,
    doc: Arc<Document>,
    revision: Option<u64>,
    /// The files the kit plays, refreshed with the document.
    files: HashMap<PathBuf, FileInfo>,
    sounds: Vec<(&'static str, Sound)>,
    offers: Vec<kits::Offer>,
    telemetry: Telemetry,
    /// Each pad's flash, 0..=1, falling after a hit.
    glow: [f32; PADS],
    /// Each bank's flash, for pads sounding off screen.
    bank_glow: [f32; BANKS],
    /// Output level shown, left and right, falling after peaks; and the glue's reduction.
    level: [f32; 2],
    reduction: f32,
    /// The master parameter values drawn last.
    drawn: [u64; params::CONTROLS.len()],
    /// The last host note looked at.
    followed: u64,
    hint: String,
    overlay: Overlay,
    knobs: controls::Knobs,
    /// The layer slot shown for each pad.
    layer_of: [usize; PADS],
    /// An undo gesture is open (a drag, or typing a name).
    gesture: bool,
    /// A master parameter being dragged: its gesture with the host is open.
    param_drag: Option<usize>,
    press: Option<pads::Press>,
    /// The pad last pressed with the mouse, how hard, and when.
    velocity_flash: Option<(usize, f32, f64)>,
    clipboard: Option<crate::doc::PadDoc>,
    /// The pad the open pad menu belongs to.
    menu_pad: usize,
    /// The kit's name while it is being typed.
    kit_name: Option<String>,
    layer_press: Option<layers::LayerPress>,
    velocity_grab: Option<layers::VelocityGrab>,
    sample: sample_view::SampleView,
    slicing: slicing::Slicing,
    /// The synth drawing shown, which may be of the sound just before the current one.
    preview: Option<Arc<SynthPreview>>,
    synth_drawing: synth_view::Drawing,
    notice: Option<Notice>,
    time: f64,
    /// A pad menu to open on the next frame (development snapshots).
    pending_menu: Option<usize>,
}

impl Editor {
    pub fn new(core: Arc<Core>) -> Self {
        let followed = core.last_note().map_or(0, |n| n.serial);
        Self {
            doc: core.doc(),
            revision: None,
            files: HashMap::new(),
            sounds: drum_synth::factory_sounds(),
            offers: kits::offers(),
            telemetry: Telemetry::default(),
            glow: [0.0; PADS],
            bank_glow: [0.0; BANKS],
            level: [0.0; 2],
            reduction: 0.0,
            drawn: [0; params::CONTROLS.len()],
            followed,
            hint: String::new(),
            overlay: Overlay::None,
            knobs: controls::Knobs::default(),
            layer_of: [0; PADS],
            gesture: false,
            param_drag: None,
            press: None,
            velocity_flash: None,
            clipboard: None,
            menu_pad: 0,
            kit_name: None,
            layer_press: None,
            velocity_grab: None,
            sample: sample_view::SampleView::default(),
            slicing: slicing::Slicing::default(),
            preview: None,
            synth_drawing: synth_view::Drawing::default(),
            notice: None,
            time: 0.0,
            pending_menu: None,
            core,
        }
    }

    // ---- for development snapshots ------------------------------------------------------------

    /// Opens the file browser to add layers to the selected pad.
    pub fn show_browser(&mut self) {
        let pad = self.selected();
        self.open_browser(browser_panel::Purpose::Layers(pad));
    }

    /// Opens the browser to save the kit.
    pub fn show_kit_save(&mut self) {
        self.open_browser(browser_panel::Purpose::Kit(browser_panel::KitAction::Save));
    }

    /// Opens the settings.
    pub fn show_settings(&mut self) {
        self.overlay = Overlay::Settings;
    }

    /// Opens the ready-made kits.
    pub fn show_kits(&mut self) {
        self.overlay = Overlay::Kits;
    }

    /// Shows layer slot `slot` of the selected pad.
    pub fn select_layer(&mut self, slot: usize) {
        let pad = self.selected();
        self.layer_of[pad] = slot.min(LAYERS - 1);
    }

    /// Opens pad `pad`'s menu on the next frame.
    pub fn open_pad_menu(&mut self, pad: usize) {
        self.pending_menu = Some(pad.min(PADS - 1));
    }

    /// Sets how the sample view slices.
    pub fn set_slicing(&mut self, mode: SliceMode) {
        self.slicing.mode = mode;
    }

    /// Shows frames `start..end` of the selected layer's file in the sample view.
    pub fn zoom_sample(&mut self, start: f64, end: f64) {
        self.sample.pin(start, end);
    }

    // ---- shared helpers -----------------------------------------------------------------------

    fn selected(&self) -> usize {
        self.doc.view.selected_pad.min(PADS - 1)
    }

    fn select(&self, pad: usize) {
        if pad != self.selected() {
            self.core.set_view(|view| view.selected_pad = pad.min(PADS - 1));
        }
    }

    /// The slot of the layer shown for `pad`: the one picked last, or the first that plays.
    fn layer_slot(&self, pad: usize) -> Option<usize> {
        let layers = &self.doc.pads[pad].layers;
        let picked = self.layer_of[pad].min(LAYERS - 1);
        if layers[picked].is_some() {
            Some(picked)
        } else {
            layers.iter().position(Option::is_some)
        }
    }

    /// Shows `hint` in the hint line while the pointer is over `rect`.
    fn hover(&mut self, ui: &Ui, rect: Rect, hint: &str) {
        if self.hovering(ui, rect) {
            hint.clone_into(&mut self.hint);
        }
    }

    fn hovering(&self, ui: &Ui, rect: Rect) -> bool {
        ui.input.mouse_in && rect.contains(ui.input.mouse) && !ui.menu_is_open()
    }

    fn notify(&mut self, text: impl Into<String>, error: bool) {
        self.notice = Some(Notice { text: text.into(), until: self.time + NOTICE_SECONDS, error });
    }

    /// Opens an undo gesture: the edits until [`Editor::end_gesture`] make one undo step.
    fn begin_gesture(&mut self) {
        if !self.gesture {
            self.core.begin_gesture();
            self.gesture = true;
        }
    }

    fn end_gesture(&mut self) {
        if self.gesture {
            self.core.end_gesture();
            self.gesture = false;
        }
    }

    /// Applies what a control did: `edit` changes the document to the new value; a drag is one
    /// undo step.
    fn apply(&mut self, change: controls::Change, edit: impl FnOnce(&mut Document, f32)) {
        if change.began {
            self.begin_gesture();
        }
        if let Some(value) = change.value {
            self.core.edit(|doc| edit(doc, value));
        }
        if change.ended {
            self.end_gesture();
        }
    }

    /// A master parameter knob: an automatable host parameter, with its gesture.
    fn param_slide(&mut self, index: usize, slide: ui_kit::Slide) {
        let def = &params::DEFS[index];
        if slide.began {
            self.core.param_edit(index, Edit::Begin);
            self.param_drag = Some(index);
        }
        if let Some(v) = slide.value {
            self.core.param_edit(index, Edit::Value(def.from_normalized(v)));
        }
        if slide.ended {
            self.core.param_edit(index, Edit::End);
            self.param_drag = None;
        }
    }

    fn master_values(&self) -> [u64; params::CONTROLS.len()] {
        params::CONTROLS.map(|i| self.core.params.get(i).to_bits())
    }

    fn file(&self, path: &Path) -> Option<&FileInfo> {
        self.files.get(path)
    }

    // ---- each frame ---------------------------------------------------------------------------

    /// Takes in what happened since the last frame: the document, the files, the meters, the
    /// keyboard.
    fn refresh(&mut self, ui: &Ui) {
        let dt = ui.input.dt.clamp(0.0, 0.5);
        self.time = ui.input.time;
        let revision = self.core.revision();
        if self.revision != Some(revision) {
            self.revision = Some(revision);
            self.doc = self.core.doc();
            let paths: Vec<PathBuf> = self.doc.sample_paths().into_iter().map(Path::to_owned).collect();
            self.files.clear();
            for path in paths {
                let status = self.core.sample_status(&path);
                let bpm = status.as_ref().filter(|s| s.is_ready()).and_then(|_| self.core.guess_bpm(&path));
                self.files.insert(path, FileInfo { status, bpm });
            }
        }
        let meters = self.core.meters();
        self.telemetry = self.core.telemetry.load();
        let fall = (-GLOW_FALL * dt).exp();
        let mut banks = [0.0f32; BANKS];
        for (pad, (glow, level)) in self.glow.iter_mut().zip(meters.pads).enumerate() {
            let lit = if level > 1e-4 { (1.0 + 20.0 * level.log10() / 48.0).clamp(0.2, 1.0) } else { 0.0 };
            *glow = (*glow * fall).max(lit);
            if *glow < 0.01 {
                *glow = 0.0;
            }
            banks[bank_of(pad)] = banks[bank_of(pad)].max(*glow);
        }
        self.bank_glow = banks;
        let meter_fall = (-3.0 * dt).exp();
        for (shown, peak) in self.level.iter_mut().zip(meters.peak) {
            *shown = (*shown * meter_fall).max(peak);
            if *shown < 1e-4 {
                *shown = 0.0;
            }
        }
        self.reduction = (self.reduction * meter_fall).max(meters.glue_reduction);
        if self.reduction < 0.05 {
            self.reduction = 0.0;
        }
        if let Some(note) = self.core.last_note() {
            // Not in the middle of a drag: the control being dragged would vanish under it.
            if note.serial != self.followed && !ui.input.down {
                self.followed = note.serial;
                if self.doc.view.follow_keys && note.pad != self.selected() {
                    self.select(note.pad);
                    self.doc = self.core.doc();
                }
            }
        }
        if self.notice.as_ref().is_some_and(|n| n.until < self.time) {
            self.notice = None;
        }
        self.core.collect_garbage();
    }

    /// Keyboard shortcuts, unless a text field has the keyboard.
    fn shortcuts(&mut self, ui: &mut Ui) {
        if ui.editing_text() || ui.menu_is_open() {
            return;
        }
        let input = ui.input;
        if input.ctrl && input.key(Key::Char('z')) {
            self.end_gesture();
            if input.shift {
                self.core.redo();
            } else {
                self.core.undo();
            }
        } else if input.ctrl && input.key(Key::Char('y')) {
            self.end_gesture();
            self.core.redo();
        }
    }

    fn hint_line(&self, ui: &mut Ui, rect: Rect) {
        const IDLE: &str = "Click a pad to play it (harder toward its top) · drop samples or loops on a pad · right-click a pad for its menu · Ctrl+Z undoes";
        let t = ui.theme;
        let mut rect = rect;
        if let Some(notice) = &self.notice {
            let style = Text::new(t.font_small, if notice.error { t.danger } else { t.accent2 }).bold();
            let shown = controls::fit(&ui.p, &notice.text, style, rect.w * 0.5);
            let w = ui.p.text_width(&shown, style);
            ui.p.text_in(rect.take_right(w + 2.0), &shown, style.align(ui_kit::Align::Right));
            rect.take_right(16.0);
        }
        let text = if self.hint.is_empty() { IDLE } else { &self.hint };
        let shown = controls::fit(&ui.p, text, Text::new(t.font_small, t.text_faint), rect.w);
        ui.p.text_in(rect, &shown, Text::new(t.font_small, t.text_faint));
    }

    /// Whatever moves by itself needs the next frame.
    fn animating(&self) -> bool {
        let flash = self.velocity_flash.is_some_and(|(_, _, at)| self.time - at < pads::FLASH_SECONDS);
        let loading = self.files.values().any(|f| f.status.as_ref().is_none_or(SampleStatus::is_loading));
        flash
            || loading
            || self.glow.iter().any(|g| *g > 0.0)
            || self.level.iter().any(|l| *l > 0.0)
            || self.reduction > 0.0
    }

    /// The right-hand side: a panel over it, or the selected pad's layers.
    fn right_side(&mut self, ui: &mut Ui, a: &Areas) {
        match self.overlay {
            Overlay::Browser(_) => self.browser_panel(ui, a.right),
            Overlay::Settings => self.settings(ui, a.right),
            Overlay::Kits => self.kits_panel(ui, a.right),
            Overlay::None => {
                let pad = self.selected();
                match self.layer_slot(pad) {
                    None => self.invitation(ui, a.right, pad),
                    Some(slot) => {
                        self.layer_list(ui, a.layers, pad, slot);
                        self.layer_editor(ui, a.layer, pad, slot);
                    }
                }
            }
        }
    }

    /// The selected layer: its source, then how it is shaped.
    fn layer_editor(&mut self, ui: &mut Ui, area: Rect, pad: usize, slot: usize) {
        let Some(layer) = self.doc.pads[pad].layers[slot].clone() else { return };
        ui.panel(area);
        let mut inner = area.inset(10.0);
        let title = inner.take_top(24.0);
        self.layer_title(ui, title, pad, slot, &layer);
        inner.take_top(8.0);
        let shaping = inner.take_bottom(shaping::HEIGHT);
        inner.take_bottom(12.0);
        match &layer.source {
            SourceDoc::Synth(sound) => self.synth_view(ui, inner, pad, slot, *sound),
            SourceDoc::Sample { path, start, end } => self.sample_view(ui, inner, pad, slot, path, *start, *end),
        }
        self.shaping(ui, shaping, pad, slot, &layer);
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        // The window is closing in the middle of something: its end will never come.
        self.core.release_pointer();
        self.core.stop_audition();
        self.core.end_gestures();
    }
}

impl App for Editor {
    fn own_keys(&self) -> &'static [Shortcut] {
        Shortcut::UNDO_AND_REDO
    }

    fn poll(&mut self) -> bool {
        let followed = self.core.last_note().map_or(0, |n| n.serial);
        let expired = self.notice.as_ref().is_some_and(|n| n.until < self.time + 0.05);
        self.revision != Some(self.core.revision())
            || self.animating()
            || self.core.telemetry.load().pads.iter().any(|p| *p > 0.0)
            || self.master_values() != self.drawn
            || followed != self.followed
            || expired
    }

    fn frame(&mut self, ui: &mut Ui) {
        self.refresh(ui);
        self.drawn = self.master_values();
        self.hint.clear();
        let a = areas(ui.bounds);
        self.shortcuts(ui);
        self.header(ui, a.header);
        self.banks(ui, a.banks);
        self.pads(ui, a.grid);
        self.pad_strip(ui, a.strip);
        self.right_side(ui, &a);
        self.release_pad(ui);
        self.drag_ghosts(ui);
        if let Some(pad) = self.pending_menu.take() {
            self.open_menu_on(ui, pad, pad_rect(a.grid, pad % BANK_PADS).center());
        }
        self.hint_line(ui, a.hint);
        // Nothing holds the button any more: whatever was being dragged has ended.
        if !ui.input.down && !ui.is_dragging() && !ui.editing_text() {
            self.end_gesture();
            if let Some(index) = self.param_drag.take() {
                self.core.param_edit(index, Edit::End);
            }
        }
        if self.animating() {
            ui.request_redraw();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_regions_fill_the_window_without_overlapping() {
        let bounds = Rect::new(0.0, 0.0, WIDTH, HEIGHT);
        let a = areas(bounds);
        let regions = [a.header, a.banks, a.grid, a.strip, a.layers, a.layer, a.hint];
        for (n, r) in regions.iter().enumerate() {
            assert!(r.x >= MARGIN - 0.01 && r.right() <= WIDTH - MARGIN + 0.01, "{r:?}");
            assert!(r.y >= MARGIN - 0.01 && r.bottom() <= HEIGHT - MARGIN + 0.01, "{r:?}");
            for s in &regions[n + 1..] {
                let overlap = r.intersect(s);
                assert!(overlap.w * overlap.h == 0.0, "{r:?} and {s:?}");
            }
        }
        assert_eq!((a.grid.w, a.grid.h), (GRID, GRID), "the pads are square");
        assert!(a.strip.h >= pad_strip::HEIGHT, "the pad's controls fit under the pads: {}", a.strip.h);
        assert!(a.layer.w >= 460.0, "room for eight controls a row: {}", a.layer.w);
        assert_eq!(a.right.x, a.layers.x);
        assert!((a.right.right() - a.layer.right()).abs() < 0.01);
    }

    #[test]
    fn pads_are_called_by_bank_and_number() {
        assert_eq!(pad_code(0), "A1");
        assert_eq!(pad_code(15), "A16");
        assert_eq!(pad_code(16), "B1");
        assert_eq!(pad_code(63), "D16");
    }
}
