//! The window: the layers in a list, and of the chosen one its place on the keys, its waveform and
//! what shapes it, all to be dragged on the picture.
//!
//! * [`parts`]: small controls the others share.
//! * [`layers`]: the list, and adding layers.
//! * [`zones`]: key and velocity ranges, and a keyboard to play.
//! * [`wave`]: the waveform with start, end, loops and slices.
//! * [`envelope`]: breakpoint envelopes, and attack to release.
//! * [`tone`]: the filter's curve, and the gain into the clipper.
//! * [`files`]: choosing a file, of any kind.

mod envelope;
mod files;
mod layers;
mod parts;
mod tone;
mod wave;
mod zones;

use crate::core::{Core, Status};
use layers_engine::{presets, Layer, Telemetry};
use std::path::Path;
use std::sync::Arc;
use ui_kit::{Align, App, Key, MenuItem, Rect, Shortcut, Text, Ui};

pub use envelope::Tab;
pub use wave::Tool;

pub const WIDTH: f32 = 1120.0;
pub const HEIGHT: f32 = 720.0;
const GAP: f32 = 8.0;

/// What is in the hand: at most one thing at a time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Drag {
    #[default]
    Nothing,
    Zone(zones::Grip),
    Wave(wave::Handle),
    /// A new range on the waveform, from this frame on.
    Range(f64),
    /// Moving along the zoomed waveform.
    Scroll,
    Envelope(envelope::Handle),
    Adsr(usize),
    Cutoff,
}

pub struct Editor {
    core: Arc<Core>,
    grab: parts::Grab,
    drag: Drag,
    tab: Tab,
    tool: Tool,
    /// Markers and loops go to where the sound crosses zero.
    snap: bool,
    /// The frames shown, of the layer's sound as it was then.
    zoom: Option<(layers_engine::Source, f64, f64)>,
    /// What the envelope's width stands for; it stands still while something is dragged.
    span: f32,
    /// And its height: the values at the bottom and the top.
    reach: [f32; 2],
    files: Option<files::Files>,
    name: String,
    /// How finely transients are found.
    sensitivity: f32,
    seen: (u64, u32, bool),
}

impl Editor {
    pub fn new(core: Arc<Core>) -> Self {
        let name = core.instrument().name.clone();
        Self {
            core,
            grab: parts::Grab::default(),
            drag: Drag::Nothing,
            tab: Tab::Volume,
            tool: Tool::Loop,
            snap: true,
            zoom: None,
            span: 1.0,
            reach: [0.0, 1.0],
            files: None,
            name,
            sensitivity: 0.5,
            seen: (0, 0, false),
        }
    }

    /// Shows an envelope, for the development window.
    pub fn show_tab(&mut self, tab: Tab) {
        self.tab = tab;
    }

    pub fn show_tool(&mut self, tool: Tool) {
        self.tool = tool;
    }

    /// Opens the file browser, in `dir` if there is one: to choose another file for a layer, or for None
    /// a new layer.
    pub fn show_files(&mut self, dir: Option<&Path>, layer: Option<usize>) {
        let folder = self.core.view().folder;
        let instrument = self.core.instrument();
        let current = layer.and_then(|i| instrument.layers.get(i)).map(|l| &l.source);
        self.files = Some(files::Files::new(dir.or(folder.as_deref()), layer, current));
    }

    /// The layer shown and its index; the last one if the chosen one is gone.
    fn chosen(&self) -> Option<(usize, Layer)> {
        let instrument = self.core.instrument();
        let at = self.core.view().layer.min(instrument.layers.len().checked_sub(1)?);
        instrument.layers.get(at).map(|l| (at, l.clone()))
    }

    fn header(&mut self, ui: &mut Ui, mut bar: Rect, t: &Telemetry) {
        let theme = ui.theme;
        ui.p.text_in(bar.take_left(64.0), "LAYERS", Text::new(theme.font, theme.accent).bold());
        let now = self.core.instrument();
        let field = Ui::id("name");
        if !ui.is_editing(field) {
            self.name.clone_from(&now.name);
        }
        if ui.text_field(field, bar.take_left(190.0).inset_xy(0.0, 5.0), &mut self.name, layers_engine::instrument::MAX_NAME) {
            let name = self.name.clone();
            self.core.edit(|i| i.name = name);
        }
        bar.take_left(GAP);
        let menu = Ui::id("presets");
        let anchor = bar.take_left(84.0).inset_xy(0.0, 5.0);
        let all = presets::presets();
        let mut groups: Vec<&str> = all.iter().map(|p| p.group).collect();
        groups.dedup();
        if ui.button(menu, anchor, "Presets") {
            let of = |group: &str| all.iter().filter(|p| p.group == group).map(|p| MenuItem::new(p.name)).collect();
            ui.open_menu_tree(menu, anchor, groups.iter().map(|g| MenuItem::submenu(*g, of(g))).collect());
        }
        if let Some([group, item]) = ui.menu_tree_result(menu).as_deref() {
            if let Some(preset) = all.iter().filter(|p| Some(&p.group) == groups.get(*group)).nth(*item) {
                self.core.take_preset(preset);
                self.files = None;
            }
        }
        bar.take_left(GAP);
        for (label, can) in [("Undo", self.core.can_undo()), ("Redo", self.core.can_redo())] {
            if ui.button_ex(Ui::id(label), bar.take_left(54.0).inset_xy(2.0, 5.0), label, false, theme.accent) && can {
                self.step(label == "Undo");
            }
        }
        // Eight pairs of meters: which output is heard, and how loudly.
        let mut meters = bar.take_right(150.0).inset_xy(0.0, 7.0);
        ui.p.text_in(meters.take_left(42.0), &format!("{} v", t.voices), ui.dim_style());
        for (i, peaks) in t.peaks.iter().enumerate() {
            let slot = meters.column(i, t.peaks.len(), 3.0);
            for (side, peak) in peaks.iter().enumerate() {
                let r = slot.column(side, 2, 1.0);
                // 48 dB of it.
                let at = (1.0 + 20.0 * peak.max(1e-6).log10() / 48.0).clamp(0.0, 1.0);
                ui.p.rect(r, theme.well);
                let color = if *peak > 1.0 { theme.danger } else { theme.accent2 };
                ui.p.rect(Rect::new(r.x, r.bottom() - r.h * at, r.w, r.h * at), color);
            }
        }
        bar.take_right(GAP);
        for (index, label) in [(layers_engine::params::VOLUME, "Volume"), (layers_engine::params::TUNE, "Tune")] {
            self.param_bar(ui, bar.take_right(130.0).inset_xy(0.0, 9.0), index, label);
            bar.take_right(GAP);
        }
    }

    fn step(&mut self, back: bool) {
        self.drag = Drag::Nothing;
        if back {
            self.core.undo();
        } else {
            self.core.redo();
        }
    }

    fn shortcuts(&mut self, ui: &mut Ui) {
        if ui.editing_text() || ui.menu_is_open() || !ui.input.ctrl {
            return;
        }
        if ui.input.key(Key::Char('z')) {
            self.step(!ui.input.shift);
        } else if ui.input.key(Key::Char('y')) {
            self.step(false);
        }
    }
}

impl App for Editor {
    fn own_keys(&self) -> &'static [Shortcut] {
        Shortcut::UNDO_AND_REDO
    }

    fn poll(&mut self) -> bool {
        let t = self.core.telemetry.load();
        // One more frame after the last voice, to take its playhead away.
        let now = (self.core.revision(), t.last_note.2, t.voices > 0);
        let moved = now != self.seen || now.2;
        self.seen = now;
        moved
    }

    fn frame(&mut self, ui: &mut Ui) {
        self.shortcuts(ui);
        let t = self.core.telemetry.load();
        let mut area = ui.bounds.inset_xy(12.0, 8.0);
        self.header(ui, area.take_top(38.0), &t);
        area.take_top(GAP);
        self.layer_list(ui, area.take_left(210.0));
        area.take_left(GAP);
        if self.files.is_some() {
            self.file_page(ui, area);
            return;
        }
        let bottom = area.take_bottom(222.0);
        area.take_bottom(GAP);
        self.zones(ui, area.take_top(136.0), &t);
        area.take_top(GAP);
        let Some((index, layer)) = self.chosen() else {
            ui.well(area);
            let text = Text::new(ui.theme.font_large, ui.theme.text_dim).align(Align::Center);
            ui.p.text_in(area, "Drop a sample here, or any file at all", text);
            self.dropped(ui, area);
            return;
        };
        let status = self.core.status(&layer.source);
        self.waveform(ui, area, index, &layer, &status, &t);
        let mut bottom = bottom;
        let gain = bottom.take_right(190.0);
        bottom.take_right(GAP);
        let filter = bottom.take_right(250.0);
        bottom.take_right(GAP);
        self.envelopes(ui, bottom, index, &layer);
        self.filter(ui, filter, index, &layer);
        let peak = if let Status::Ready(sound) = &status { sound.peak } else { 1.0 };
        self.gain(ui, gain, index, &layer, peak);
        // Whatever was let go of in this frame is one undo step.
        if !ui.is_dragging() && self.drag != Drag::Nothing {
            self.drag = Drag::Nothing;
            self.core.end_gesture();
        }
    }
}
