//! The source of a synthesized layer: its drum model and factory sound, a picture of one hit
//! (the waveform above, the spectrum over time below, so tone edits show) and the model's own
//! parameters.
//!
//! The picture is rendered off the window's thread by the core and only when the sound changes;
//! while a new one is on its way the last one stays up.

use super::colors::{layer_color, model_color};
use super::controls::{select_box, spinner, Look, CELL_H};
use super::pads::{model_item, model_rows};
use super::Editor;
use crate::doc::SourceDoc;
use crate::preview::{SynthPreview, BANDS, COLUMNS, STEPS};
use drum_synth::Sound;
use std::sync::Arc;
use ui_kit::{Align, Color, Pos, Rect, Text, Ui};

const ROW_H: f32 = 26.0;
/// Columns of controls, as in the shaping below.
const PER_ROW: usize = 8;
/// Brightness steps the spectrum is drawn in.
const SHADES: f32 = 10.0;

/// The picture of the preview last drawn, kept while neither it nor its place changes.
#[derive(Default)]
pub struct Drawing {
    key: Option<(usize, [u32; 4])>,
    wave: Vec<Pos>,
    /// Runs of one shade in one band: where, and the shade (0..=1).
    cells: Vec<(Rect, f32)>,
}

impl Drawing {
    fn update(&mut self, preview: &Arc<SynthPreview>, wave: Rect, spectrum: Rect) {
        let key = (Arc::as_ptr(preview) as usize, [wave.x.to_bits(), wave.w.to_bits(), wave.h.to_bits(), spectrum.h.to_bits()]);
        if self.key == Some(key) {
            return;
        }
        self.key = Some(key);
        self.wave = wave_outline(&preview.wave, wave);
        self.cells = spectrum_runs(&preview.spectrum, spectrum);
    }
}

/// The outline of a waveform drawn in `rect`: the tops left to right, then the bottoms back.
fn wave_outline(columns: &[[f32; 2]], rect: Rect) -> Vec<Pos> {
    let mid = rect.y + rect.h * 0.5;
    let half = rect.h * 0.46;
    let n = columns.len().max(2);
    let x = |i: usize| rect.x + i as f32 / (n - 1) as f32 * rect.w;
    let mut points: Vec<Pos> = columns.iter().enumerate().map(|(i, [_, hi])| Pos::new(x(i), mid - hi.clamp(-1.0, 1.0) * half - 0.5)).collect();
    points.extend(columns.iter().enumerate().rev().map(|(i, [lo, _])| Pos::new(x(i), mid - lo.clamp(-1.0, 1.0) * half + 0.5)));
    points
}

/// The spectrum as rectangles: in each band (lowest at the bottom), runs of steps of the same
/// shade merged into one, the darkest left out.
fn spectrum_runs(spectrum: &[[f32; BANDS]], rect: Rect) -> Vec<(Rect, f32)> {
    let steps = spectrum.len().max(1);
    let (w, h) = (rect.w / steps as f32, rect.h / BANDS as f32);
    let mut runs = Vec::new();
    for band in 0..BANDS {
        let y = rect.bottom() - (band + 1) as f32 * h;
        let mut s = 0;
        while s < spectrum.len() {
            let shade = (spectrum[s][band] * SHADES).round();
            let mut end = s + 1;
            while end < spectrum.len() && (spectrum[end][band] * SHADES).round() == shade {
                end += 1;
            }
            if shade >= 1.0 {
                runs.push((Rect::new(rect.x + s as f32 * w, y, (end - s) as f32 * w + 0.5, h + 0.5), shade / SHADES));
            }
            s = end;
        }
    }
    runs
}

/// Tick spacing for a picture `span` seconds long.
fn tick_step(span: f32) -> f32 {
    match span {
        s if s <= 0.25 => 0.05,
        s if s <= 0.5 => 0.1,
        s if s <= 1.0 => 0.25,
        _ => 0.5,
    }
}

impl Editor {
    pub(super) fn synth_view(&mut self, ui: &mut Ui, area: Rect, pad: usize, slot: usize, sound: Sound) {
        let mut inner = area;
        let mut row = inner.take_top(ROW_H);

        // The model, and the factory sound it is.
        let model_rect = row.take_left(124.0);
        row.take_left(8.0);
        let preset_rect = row.take_left(190.0);
        let id = Ui::id("synth-model");
        if select_box(ui, id, model_rect, sound.model.name(), model_color(sound.model), false) {
            ui.open_menu_tree(id, model_rect, model_rows().map(|(family, model)| model_item(family, model)).collect());
        }
        if let Some(model) = ui.menu_tree_result(id).as_deref().and_then(|path| model_rows().nth(*path.first()?)?.1) {
            if model != sound.model {
                let fresh = self.sounds.iter().find(|(_, s)| s.model == model).map_or(Sound::new(model), |(_, s)| *s);
                self.set_sound(pad, slot, sound, fresh);
            }
        }
        self.hover(ui, model_rect, "The kind of drum: played ones are models of the drum and of what hits it. Changing it loads that drum's default sound; the layer's own settings below stay.");
        let presets: Vec<(&'static str, Sound)> = self.sounds.iter().filter(|(_, s)| s.model == sound.model).copied().collect();
        let current = presets.iter().position(|(_, s)| *s == sound);
        let text = current.map_or("Edited", |i| presets[i].0);
        let id = Ui::id("synth-preset");
        if select_box(ui, id, preset_rect, text, model_color(sound.model), false) {
            ui.open_menu(id, preset_rect, presets.iter().map(|(n, _)| (*n).to_owned()).collect(), current);
        }
        if let Some(i) = ui.menu_result(id) {
            if let Some((_, preset)) = presets.get(i) {
                self.set_sound(pad, slot, sound, *preset);
            }
        }
        self.hover(ui, preset_rect, "Factory sounds of this drum: pick one to start from. Turning a knob below makes it your own (Edited).");

        // The model's own parameters at the bottom, the picture in between.
        let specs = sound.model.specs();
        let rows = if specs.len() > PER_ROW { 2 } else { 1 };
        let per_row = specs.len().div_ceil(rows).max(1);
        let knobs_h = rows as f32 * CELL_H + (rows - 1) as f32 * 6.0;
        let knobs = inner.take_bottom(knobs_h);
        inner.take_bottom(10.0);
        inner.take_top(8.0);
        self.synth_picture(ui, inner, sound, row);

        let color = layer_color(&crate::doc::LayerDoc::synth(sound));
        // Wider than the shaping's columns when there are few, so long names fit.
        let cell_w = knobs.w / per_row.clamp(5, PER_ROW) as f32;
        for (i, spec) in specs.iter().enumerate() {
            let (r, c) = (i / per_row, i % per_row);
            let cell = Rect::new(knobs.x + c as f32 * cell_w, knobs.y + r as f32 * (CELL_H + 6.0), cell_w, CELL_H);
            let id = Ui::id_n(Ui::id("synth-param"), i);
            let change = self.knobs.spec(ui, id, cell, spec, sound.values[i], Look { label: spec.name, value_text: None, color });
            self.apply(change, |d, v| {
                if let Some(SourceDoc::Synth(s)) = d.layer_mut(pad, slot).map(|l| &mut l.source) {
                    if let Some(spec) = s.model.specs().get(i) {
                        s.values[i] = spec.sanitize(v);
                    }
                }
            });
            if self.hovering(ui, cell) {
                self.hint = format!("{}: {}", spec.name, spec.hint);
            }
        }
    }

    /// Gives the layer `sound` in place of `old`. A pad still named after the old factory sound
    /// takes the new one's name.
    fn set_sound(&mut self, pad: usize, slot: usize, old: Sound, sound: Sound) {
        let old_name = self.sounds.iter().find(|(_, s)| *s == old).map(|(n, _)| *n);
        let new_name = self.sounds.iter().find(|(_, s)| *s == sound).map(|(n, _)| *n);
        self.core.edit(|d| {
            d.set_layer_source(pad, slot, SourceDoc::Synth(sound));
            if let (Some(old), Some(new)) = (old_name, new_name) {
                if d.pads[pad].name == old {
                    d.rename_pad(pad, new);
                }
            }
        });
    }

    /// One hit of `sound`: the waveform above, the spectrum over time below. `info` is where the
    /// hit's length goes.
    fn synth_picture(&mut self, ui: &mut Ui, area: Rect, sound: Sound, info: Rect) {
        let t = ui.theme;
        ui.well(area);
        if let Some(ready) = self.core.synth_preview(&sound) {
            self.preview = Some(ready);
        }
        let shown = self.preview.clone().filter(|p| p.sound.model == sound.model);
        let Some(preview) = shown else {
            spinner(&mut ui.p, area.center(), 8.0, self.time, t.text_dim);
            ui.request_redraw();
            return;
        };
        let stale = preview.sound != sound;
        let inner = area.inset_xy(1.0, 4.0);
        let wave_h = (inner.h * 0.5).round();
        let wave = Rect::new(inner.x, inner.y, inner.w, wave_h);
        let spectrum = Rect::new(inner.x, inner.y + wave_h + 4.0, inner.w, inner.h - wave_h - 4.0);
        self.synth_drawing.update(&preview, wave, spectrum);
        let color = model_color(sound.model);

        // Time grid.
        let step = tick_step(preview.span);
        let mut tick = step;
        while tick < preview.span - 1e-4 {
            let x = inner.x + tick / preview.span * inner.w;
            ui.p.vline(x, inner.y, inner.bottom(), t.border.alpha(0.45));
            ui.p.text(Pos::new(x + 3.0, wave.bottom() - 7.0), &format!("{}", (tick * 1000.0).round() / 1000.0), Text::new(t.font_small - 2.0, t.text_faint));
            tick += step;
        }
        ui.p.hline(inner.x, inner.right(), wave.y + wave.h * 0.5, t.border.alpha(0.6));
        let fade = if stale { 0.5 } else { 1.0 };
        ui.p.polygon(&self.synth_drawing.wave, color.mix(t.text, 0.25).alpha(0.9 * fade));
        for (rect, shade) in &self.synth_drawing.cells {
            let c = color.mix(Color::WHITE, ((shade - 0.6) / 0.4).clamp(0.0, 1.0) * 0.75);
            ui.p.rect(*rect, c.alpha((0.12 + 0.88 * shade) * fade));
        }
        ui.p.hline(inner.x, inner.right(), spectrum.y - 2.0, t.border.alpha(0.8));
        // Where the hit ends.
        let end = inner.x + (preview.seconds / preview.span).min(1.0) * inner.w;
        if end < inner.right() - 2.0 {
            ui.p.vline(end, inner.y, inner.bottom(), t.text_faint.alpha(0.6));
        }
        if stale {
            spinner(&mut ui.p, Pos::new(area.right() - 12.0, area.y + 12.0), 5.0, self.time, t.text_dim);
            ui.request_redraw();
        }
        let length = format!("{:.2} s  \u{b7}  0 to {} s", preview.seconds, preview.span);
        ui.p.text_in(info, &length, Text::new(t.font_small, t.text_faint).align(Align::Right));
        ui.p.text(Pos::new(spectrum.x + 6.0, spectrum.y + 8.0), "10 kHz", Text::new(t.font_small - 2.0, t.text_faint));
        ui.p.text(Pos::new(spectrum.x + 6.0, spectrum.bottom() - 7.0), "40 Hz", Text::new(t.font_small - 2.0, t.text_faint));
        self.hover(ui, area, "One hit at full velocity: the waveform above, the spectrum over time below (low at the bottom). It follows every change.");
        debug_assert!(self.synth_drawing.wave.len() <= 2 * COLUMNS && self.synth_drawing.cells.len() <= STEPS * BANDS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_spectrum_merges_steps_of_one_shade_and_leaves_out_the_dark() {
        let mut spectrum = vec![[0.0f32; BANDS]; 8];
        for step in &mut spectrum[2..6] {
            step[0] = 0.8;
        }
        spectrum[7][BANDS - 1] = 1.0;
        let rect = Rect::new(0.0, 0.0, 80.0, BANDS as f32 * 2.0);
        let runs = spectrum_runs(&spectrum, rect);
        assert_eq!(runs.len(), 2, "{runs:?}");
        let (low, shade) = runs[0];
        assert_eq!((low.x, low.y, shade), (20.0, rect.bottom() - 2.0, 0.8), "the lowest band at the bottom");
        assert!((low.w - 40.5).abs() < 1e-4, "four steps in one");
        assert_eq!((runs[1].0.x, runs[1].0.y), (70.0, 0.0), "the highest at the top");
    }

    #[test]
    fn the_waveform_outline_goes_out_along_the_tops_and_back_along_the_bottoms() {
        let outline = wave_outline(&[[-1.0, 1.0], [0.0, 0.0], [-0.5, 0.5]], Rect::new(0.0, 0.0, 100.0, 100.0));
        assert_eq!(outline.len(), 6);
        assert_eq!(outline[0].x, 0.0);
        assert_eq!(outline[2].x, 100.0);
        assert_eq!(outline[3].x, 100.0, "back from the right");
        assert!(outline[0].y < 10.0 && outline[5].y > 90.0, "full scale reaches the edges");
        assert_eq!(tick_step(0.25), 0.05);
        assert_eq!(tick_step(2.0), 0.5);
    }
}
