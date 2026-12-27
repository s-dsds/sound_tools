//! What shapes the tone: the filter, drawn as its curve, and the gain, drawn as what the clipper makes
//! of the sound.

use super::parts::{color, Field};
use super::{Drag, Editor, GAP};
use layers_engine::filter::{response, MAX_CUTOFF, MAX_DRIVE, MAX_OCTAVES, MIN_CUTOFF};
use layers_engine::instrument::{MAX_GAIN, MIN_GAIN};
use layers_engine::params::{CUTOFF, FILTER, FILTER_DRIVE, FILTER_ENV, FILTER_KEY, FILTER_VELOCITY, GAIN, RESONANCE};
use layers_engine::shaper::curve;
use layers_engine::{Clip, Filter, FilterKind, Layer};
use plugin_kit::Edit;
use ui_kit::{Align, MouseCursor, Pos, Rect, Text, Ui};

const KINDS: [(FilterKind, &str); 7] = [
    (FilterKind::Off, "Off"), (FilterKind::Low12, "Low 12"), (FilterKind::Low24, "Low 24"), (FilterKind::High12, "High 12"),
    (FilterKind::High24, "High 24"), (FilterKind::Band12, "Band 12"), (FilterKind::Band24, "Band 24"),
];
const CLIPS: [(Clip, &str); 4] = [(Clip::Hard, "Hard clip"), (Clip::Soft, "Soft clip"), (Clip::Fold, "Fold"), (Clip::Off, "No clip")];
/// Decibels at the bottom and the top of the filter's picture.
const FLOOR: f64 = -42.0;
const CEILING: f64 = 30.0;

fn octaves(v: f32) -> String {
    format!("{v:+.1} oct")
}

/// The numbers of a layer's own filter, in the order of [`SHARED`].
const OWN: [Field; 4] = [
    Field { label: "Drive", range: [0.0, MAX_DRIVE], get: |l| own(l).drive, set: |l, v| change(l, |f| f.drive = v), text: |v| format!("{v:.1} dB"), ..Field::PLAIN },
    Field { label: "Env", range: [-MAX_OCTAVES, MAX_OCTAVES], get: |l| own(l).envelope, set: |l, v| change(l, |f| f.envelope = v), text: octaves, ..Field::PLAIN },
    Field { label: "Soft notes", range: [-MAX_OCTAVES, MAX_OCTAVES], get: |l| own(l).velocity, set: |l, v| change(l, |f| f.velocity = v), text: octaves, ..Field::PLAIN },
    Field { label: "Keys", range: [-2.0, 2.0], get: |l| own(l).key, set: |l, v| change(l, |f| f.key = v), ..Field::PLAIN },
];
const SHARED: [usize; 4] = [FILTER_DRIVE, FILTER_ENV, FILTER_VELOCITY, FILTER_KEY];

const GAIN_FIELD: Field = Field {
    label: "Gain",
    range: [MIN_GAIN, MAX_GAIN],
    get: |l| l.gain,
    set: |l, v| l.gain = v,
    text: |v| if v <= MIN_GAIN { "-inf dB".to_owned() } else { format!("{v:+.1} dB") },
    ..Field::PLAIN
};

fn own(layer: &Layer) -> Filter {
    layer.filter.unwrap_or_default()
}

fn change(layer: &mut Layer, change: impl FnOnce(&mut Filter)) {
    if let Some(f) = &mut layer.filter {
        change(f);
    }
}

fn x_of(r: Rect, hz: f32) -> f32 {
    r.x + r.w * (hz / MIN_CUTOFF).ln() / (MAX_CUTOFF / MIN_CUTOFF).ln()
}

fn hz_at(r: Rect, x: f32) -> f32 {
    MIN_CUTOFF * (MAX_CUTOFF / MIN_CUTOFF).powf(((x - r.x) / r.w).clamp(0.0, 1.0))
}

impl Editor {
    pub(super) fn filter(&mut self, ui: &mut Ui, area: Rect, index: usize, layer: &Layer) {
        ui.panel(area);
        let mut inner = area.inset(8.0);
        let mut bar = inner.take_top(22.0);
        inner.take_top(6.0);
        let shared = crate::params::controls(&self.core.params).filter;
        let is_own = layer.filter.is_some();
        if self.own_switch(ui, bar.take_right(82.0), "own-filter", is_own) {
            self.core.edit_layer(index, |l| l.filter = if l.filter.is_some() { None } else { Some(shared) });
        }
        bar.take_right(GAP);
        ui.p.text_in(bar.take_left(40.0), "Filter", ui.dim_style());
        if is_own {
            self.choice(ui, bar, index, own(layer).kind, &KINDS, |l, kind| change(l, |f| f.kind = kind));
        } else {
            self.param_menu(ui, bar, FILTER);
        }
        let numbers = inner.take_bottom(44.0);
        inner.take_bottom(6.0);
        for (k, (field, param)) in OWN.iter().zip(SHARED).enumerate() {
            let r = numbers.row(k / 2, 2, 4.0).column(k % 2, 2, 6.0);
            if is_own {
                self.field(ui, r, index, layer, field);
            } else {
                self.param_bar(ui, r, param, field.label);
            }
        }
        self.filter_picture(ui, inner, index, is_own, layer.filter.unwrap_or(shared));
    }

    /// Sets cutoff and resonance together: the layer's own, or the parameters.
    fn set_filter(&self, index: usize, is_own: bool, cutoff: f32, resonance: f32) {
        if is_own {
            self.core.edit_layer(index, |l| change(l, |f| (f.cutoff, f.resonance) = (cutoff, resonance)));
        } else {
            for (param, v) in [(CUTOFF, cutoff), (RESONANCE, resonance)] {
                self.core.param_edit(param, Edit::Value(self.core.params.def(param).sanitize(f64::from(v))));
            }
        }
    }

    fn filter_picture(&mut self, ui: &mut Ui, area: Rect, index: usize, is_own: bool, f: Filter) {
        let theme = ui.theme;
        ui.p.rect(area, theme.well);
        let r = area.inset_xy(4.0, 4.0);
        for hz in [100.0, 1000.0, 10_000.0] {
            ui.p.vline(x_of(r, hz), r.y, r.bottom(), theme.border.alpha(0.6));
        }
        let y_of = |db: f64| r.bottom() - r.h * ((db - FLOOR) / (CEILING - FLOOR)).clamp(0.0, 1.0) as f32;
        ui.p.hline(r.x, r.right(), y_of(0.0), theme.border.alpha(0.6));
        let line = |cutoff: f32| -> Vec<Pos> {
            (0..=100)
                .map(|i| {
                    let x = r.x + r.w * i as f32 / 100.0;
                    let gain = response(f.kind, f.resonance, f64::from(cutoff), f64::from(hz_at(r, x)));
                    Pos::new(x, y_of(20.0 * gain.max(1e-6).log10()))
                })
                .collect()
        };
        let is_on = f.kind != FilterKind::Off;
        let ink = if is_own { color(index) } else { theme.accent2 };
        if is_on {
            if f.envelope != 0.0 {
                // Where the short envelope opens it to.
                let open = (f.cutoff * f.envelope.exp2()).clamp(MIN_CUTOFF, MAX_CUTOFF);
                ui.p.polyline(&line(open), 1.0, ink.alpha(0.45));
            }
            let mut shape = line(f.cutoff);
            ui.p.polyline(&shape, 2.0, ink);
            shape.extend([Pos::new(r.right(), r.bottom()), Pos::new(r.x, r.bottom())]);
            ui.p.polygon(&shape, ink.alpha(0.14));
        }
        let it = ui.interact(Ui::id("filter-picture"), area);
        if it.hovered || it.held {
            ui.set_cursor(MouseCursor::Move);
        }
        if it.pressed {
            self.drag = Drag::Cutoff;
            self.core.begin_gesture();
            if !is_own {
                [CUTOFF, RESONANCE].into_iter().for_each(|p| self.core.param_edit(p, Edit::Begin));
            }
            if !is_on {
                // Reaching for a filter that is off switches it on.
                if is_own {
                    self.core.edit_layer(index, |l| change(l, |f| f.kind = FilterKind::Low24));
                } else {
                    self.core.param_set(FILTER, 2.0);
                }
            }
        }
        if it.held && (it.delta.x != 0.0 || it.delta.y != 0.0) {
            let fine = if ui.input.shift { 0.1 } else { 1.0 };
            let cutoff = hz_at(r, x_of(r, f.cutoff) + it.delta.x * fine);
            self.set_filter(index, is_own, cutoff, (f.resonance - it.delta.y / r.h * fine).clamp(0.0, 1.0));
        }
        if it.released {
            [CUTOFF, RESONANCE].into_iter().for_each(|p| self.core.param_edit(p, Edit::End));
        }
        let text = if is_on {
            format!("{:.0} Hz   {:.0} %", f.cutoff, f.resonance * 100.0)
        } else {
            "Drag here for a filter".to_owned()
        };
        ui.p.text_in(r.inset_xy(4.0, 2.0).take_top(14.0), &text, Text::new(theme.font_small, theme.text_dim).align(Align::Right));
    }

    /// `peak`: the highest level of the layer's sound.
    pub(super) fn gain(&mut self, ui: &mut Ui, area: Rect, index: usize, layer: &Layer, peak: f32) {
        ui.panel(area);
        let theme = ui.theme;
        let mut inner = area.inset(8.0);
        let mut bar = inner.take_top(22.0);
        inner.take_top(6.0);
        ui.p.text_in(bar.take_left(62.0), "Gain into", ui.dim_style());
        self.choice(ui, bar, index, layer.clip, &CLIPS, |l, c| l.clip = c);
        let numbers = inner.take_bottom(44.0);
        inner.take_bottom(6.0);
        self.field(ui, numbers.row(0, 2, 4.0), index, layer, &GAIN_FIELD);
        self.param_bar(ui, numbers.row(1, 2, 4.0), GAIN, "All layers");

        // The picture: one swing of the sound at its loudest, before (faint) and after the clipper.
        ui.p.rect(inner, theme.well);
        let r = inner.inset_xy(6.0, 6.0);
        let shared = self.core.params.get(GAIN) as f32;
        let db = (layer.gain + shared).min(MAX_GAIN);
        let gain = if layer.gain <= MIN_GAIN { 0.0 } else { 10f32.powf(db / 20.0) * peak };
        let (middle, half) = (r.y + r.h * 0.5, r.h * 0.36);
        for side in [-1.0, 1.0] {
            ui.p.hline(r.x, r.right(), middle + side * half, theme.border);
        }
        let swing = |shape: &dyn Fn(f32) -> f32| -> Vec<Pos> {
            (0..=120)
                .map(|i| {
                    let t = i as f32 / 120.0;
                    let y = shape(gain * (std::f32::consts::TAU * t).sin());
                    Pos::new(r.x + r.w * t, (middle - half * y).clamp(inner.y - 2.0, inner.bottom() + 2.0))
                })
                .collect()
        };
        let (before, after) = (swing(&|v| v), swing(&|v| curve(layer.clip, v)));
        ui.p.clipped(inner, |p| {
            p.polyline(&before, 1.0, theme.text_faint);
            p.polyline(&after, 2.0, if gain > 1.0 && layer.clip != Clip::Off { theme.accent } else { color(index) });
        });
        let it = ui.interact(Ui::id("gain-picture"), inner);
        if it.hovered || it.held {
            ui.set_cursor(MouseCursor::NsResize);
        }
        if it.pressed {
            self.core.begin_gesture();
            if it.double {
                self.core.edit_layer(index, |l| l.gain = 0.0);
            }
        } else if it.held && it.delta.y != 0.0 {
            let by = -it.delta.y * if ui.input.shift { 0.025 } else { 0.25 };
            self.core.edit_layer(index, |l| l.gain += by);
        }
        if it.released {
            self.core.end_gesture();
        }
        let over = 20.0 * gain.max(1e-6).log10();
        let text = if over > 0.05 { format!("{over:.0} dB over") } else { "clean".to_owned() };
        ui.p.text_in(Rect::new(r.x, r.y - 2.0, r.w, 13.0), &text, Text::new(theme.font_small, if over > 0.05 { theme.accent } else { theme.text_dim }).align(Align::Right));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cutoff_is_where_it_is_drawn() {
        let r = Rect::new(20.0, 0.0, 230.0, 100.0);
        for hz in [20.0, 440.0, 5000.0, 20_000.0] {
            assert!((hz_at(r, x_of(r, hz)) / hz - 1.0).abs() < 1e-3);
        }
        assert_eq!((hz_at(r, -100.0), x_of(r, 20.0)), (20.0, 20.0));
    }

    #[test]
    fn a_layers_own_filter_is_changed_and_a_shared_one_is_not_made() {
        let mut l = Layer { filter: Some(Filter::default()), ..Layer::default() };
        for (k, field) in OWN.iter().enumerate() {
            (field.set)(&mut l, 1.0 + k as f32 * 0.25);
            assert_eq!((field.get)(&l), 1.0 + k as f32 * 0.25, "{}", field.label);
        }
        assert_eq!((own(&l).drive, own(&l).envelope, own(&l).velocity, own(&l).key), (1.0, 1.25, 1.5, 1.75));
        let mut plain = Layer::default();
        (OWN[0].set)(&mut plain, 5.0);
        assert!(plain.filter.is_none());
        assert_eq!(KINDS.map(|k| k.0), FilterKind::ALL);
    }
}
