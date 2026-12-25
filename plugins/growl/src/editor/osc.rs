//! The cards of the sound sources: three oscillators, the sub and the noise.

use super::look::{self, INK};
use super::{Editor, Overlay};
use bass_engine::params::{noise, osc, sub, NOISE, OSC, SUB};
use ui_kit::{Align, Pos, Rect, Text, Ui};

/// Width of the column with the sub and the noise.
pub(super) const SMALL_W: f32 = 146.0;
const PAD: f32 = 9.0;
const HEAD_H: f32 = 22.0;
/// Points across a small drawing.
const POINTS: usize = 96;

/// The wave a sub shape makes, at `x` (0..1) of its cycle, -1..=1.
fn sub_wave(shape: usize, x: f32) -> f32 {
    let x = x.fract();
    match shape {
        1 => 1.0 - 4.0 * (x - 0.5).abs(),
        2 => if x < 0.5 { 1.0 } else { -1.0 },
        3 => 1.0 - 2.0 * x,
        _ => (x * std::f32::consts::TAU).sin(),
    }
}

/// A drawing of noise that stands still: `kind` in table order, `color` -1..=1.
fn noise_wave(kind: usize, color: f32) -> Vec<f32> {
    let mut seed = 0x2545_f491u32;
    let mut low = 0.0;
    (0..POINTS)
        .map(|i| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let white = seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
            let dark = (0.35 - 0.5 * color + if kind == 1 { 0.3 } else { 0.0 }).clamp(0.0, 0.93);
            low = low * dark + white * (1.0 - dark);
            match kind {
                2 => if white.abs() > 0.86 { white } else { 0.0 },
                3 => if low > 0.0 { 0.7 } else { -0.7 },
                4 => 0.45 * ((i as f32 * 0.9).sin() + (i as f32 * 2.3).sin()) * (0.6 + 0.4 * white),
                _ => low * (1.0 + dark),
            }
        })
        .collect()
}

impl Editor {
    /// The frame of a unit: its switch, its name, and the room left. Call [`Editor::veil`] after
    /// drawing the rest.
    pub(super) fn card(&mut self, ui: &mut Ui, area: Rect, on: usize, name: &str) -> (Rect, Rect) {
        ui.panel(area);
        let mut inner = area.inset(PAD);
        let mut head = inner.take_top(HEAD_H);
        let lit = self.power(ui, on, head.take_left(20.0));
        head.take_left(6.0);
        let t = ui.theme;
        let style = Text::new(12.0, if lit { t.text } else { t.text_dim }).bold();
        let w = ui.p.text_width(name, style) + 6.0;
        ui.p.text_in(head.take_left(w), name, style);
        (head, inner)
    }

    /// Dims what is under the head of a card that is switched off.
    pub(super) fn veil(&self, ui: &mut Ui, area: Rect, on: usize) {
        if !self.is_on(on) {
            let mut rect = area.inset(1.0);
            rect.take_top(PAD + HEAD_H);
            ui.p.rrect(rect, ui.theme.radius, ui.theme.panel.alpha(0.62));
        }
    }

    pub(super) fn osc_card(&mut self, ui: &mut Ui, area: Rect, i: usize) {
        let first = OSC.at(i, 0);
        let (mut head, mut inner) = self.card(ui, area, first + osc::ON, &format!("OSC {}", i + 1));
        self.choice(ui, first + osc::ROUTE, head.take_right(80.0).inset_xy(0.0, 1.0));
        inner.take_top(5.0);
        let names = inner.take_top(22.0);
        inner.take_top(4.0);
        let c = inner.take_bottom(54.0);
        let b = inner.take_bottom(54.0);
        inner.take_bottom(6.0);
        let lists = inner.take_bottom(20.0);
        inner.take_bottom(4.0);
        let a = inner.take_bottom(62.0);
        inner.take_bottom(5.0);

        // A wavetable or recording can be dropped anywhere on the card.
        let drop = ui.drop_target(area);
        self.table_row(ui, names, i);
        self.wave_view(ui, inner, i);
        self.knob_row(ui, first, a, &[(osc::POS, "Position"), (osc::WARP, "Warp"), (osc::FM, "FM"), (osc::LEVEL, "Level")]);
        let mut lists = lists;
        self.choice(ui, first + osc::WARP_MODE, lists.take_left(82.0));
        lists.take_left(4.0);
        self.choice(ui, first + osc::FM_MODE, lists.take_left(62.0));
        lists.take_left(4.0);
        self.choice(ui, first + osc::FM_SOURCE, lists);
        self.knob_row(ui, first, b, &[(osc::OCTAVE, "Octave"), (osc::PITCH, "Pitch"), (osc::PAN, "Pan"), (osc::UNISON, "Unison")]);
        self.knob_row(ui, first, c, &[(osc::DETUNE, "Detune"), (osc::SPREAD, "Spread"), (osc::PHASE, "Phase"), (osc::PHASE_RAND, "Random")]);
        self.veil(ui, area, first + osc::ON);

        if drop.hovered {
            let t = ui.theme;
            ui.p.rrect(area, t.radius + 2.0, t.accent.alpha(0.22));
            ui.p.rrect_stroke(area, t.radius + 2.0, 2.0, t.accent);
            let tag = area.centered(170.0, 30.0);
            ui.p.rrect(tag, 6.0, t.accent);
            ui.p.text_in(tag, "Drop to make a wavetable", Text::new(12.0, INK).bold().align(Align::Center));
        }
        if let Some(file) = drop.files.first() {
            self.core.import_table(i, file);
            self.overlay = Overlay::None;
        }
    }

    pub(super) fn sub_card(&mut self, ui: &mut Ui, area: Rect) {
        let first = SUB.at(0, 0);
        let (_, mut inner) = self.card(ui, area, first + sub::ON, "SUB");
        let route = inner.take_bottom(20.0);
        inner.take_bottom(5.0);
        let knobs = inner.take_bottom(56.0);
        inner.take_bottom(3.0);
        let shape = inner.take_bottom(20.0);
        inner.take_bottom(5.0);
        inner.take_top(4.0);
        let kind = self.core.params.get(first + sub::SHAPE) as usize;
        let more = self.live(first + sub::HARMONICS);
        let wave: Vec<f32> = (0..POINTS)
            .map(|i| {
                let v = sub_wave(kind, i as f32 / POINTS as f32 * 2.0) * (1.0 + 2.0 * more);
                0.5 + 0.45 * if more > 0.0 { v.tanh() / (1.0 + 2.0 * more).tanh() } else { v }
            })
            .collect();
        self.small_wave(ui, inner, &wave);
        self.choice(ui, first + sub::SHAPE, shape);
        self.knob_row(ui, first, knobs, &[(sub::LEVEL, "Level"), (sub::OCTAVE, "Octave"), (sub::HARMONICS, "Harm.")]);
        self.choice(ui, first + sub::ROUTE, route);
        self.veil(ui, area, first + sub::ON);
    }

    pub(super) fn noise_card(&mut self, ui: &mut Ui, area: Rect) {
        let first = NOISE.at(0, 0);
        let (_, mut inner) = self.card(ui, area, first + noise::ON, "NOISE");
        let route = inner.take_bottom(20.0);
        inner.take_bottom(5.0);
        let knobs = inner.take_bottom(56.0);
        inner.take_bottom(3.0);
        let kind = inner.take_bottom(20.0);
        inner.take_bottom(5.0);
        inner.take_top(4.0);
        let color = self.live(first + noise::COLOR) * 2.0 - 1.0;
        let wave: Vec<f32> = noise_wave(self.core.params.get(first + noise::KIND) as usize, color).iter().map(|v| 0.5 + 0.5 * v).collect();
        self.small_wave(ui, inner, &wave);
        self.choice(ui, first + noise::KIND, kind);
        self.knob_row(ui, first, knobs, &[(noise::LEVEL, "Level"), (noise::COLOR, "Color"), (noise::PAN, "Pan")]);
        self.choice(ui, first + noise::ROUTE, route);
        self.veil(ui, area, first + noise::ON);
    }

    /// A wave (0..=1) in a well.
    fn small_wave(&self, ui: &mut Ui, area: Rect, wave: &[f32]) {
        ui.well(area);
        let inner = area.inset_xy(5.0, 4.0);
        let line: Vec<Pos> = look::trace(inner, wave);
        ui.p.hline(inner.x, inner.right(), inner.center().y, ui.theme.border);
        let color = ui.theme.accent.mix(ui.theme.text, 0.25);
        ui.p.polyline(&line, 1.4, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bass_engine::params::{noise::KINDS, sub::SHAPES};

    #[test]
    fn the_small_drawings_stay_in_their_frames() {
        for shape in 0..SHAPES.len() + 1 {
            assert!((0..50).all(|i| sub_wave(shape, i as f32 / 20.0).abs() <= 1.0), "{shape}");
        }
        for kind in 0..KINDS.len() + 1 {
            for color in [-1.0, 0.0, 1.0] {
                assert!(noise_wave(kind, color).iter().all(|v| v.is_finite() && v.abs() <= 2.0), "{kind}");
            }
        }
        assert_ne!(noise_wave(0, 0.0), noise_wave(1, 0.0));
    }
}
