//! The pad editor: the selected pad's name, trick, Chaos flag and one control per parameter of
//! its trick.

use super::{kind_color, Editor, KNOB_H, ROW_H};
use crate::doc::{factory_pad, MAX_NAME};
use glitch_engine::{note_name, Kind, Shape, Spec, PAD_PARAMS};
use ui_kit::{Align, Color, KnobStyle, Rect, Text, Ui};

/// Controls per row; up to [`PAD_PARAMS`] fit in two rows.
const PER_ROW: usize = 6;
const NAME_W: f32 = 190.0;
const KIND_W: f32 = 124.0;
const CHAOS_W: f32 = 168.0;
const RESET_W: f32 = 96.0;

/// What a trick does, in a few words, for the panel's caption.
fn kind_blurb(kind: Kind) -> &'static str {
    match kind {
        Kind::Tape => "Re-reads the last beats from the tape: rolls, stops, stretches.",
        Kind::Pitch => "Shifts the pitch with overlapping grains.",
        Kind::Crush => "Fewer bits and a lower sample rate.",
        Kind::Ring => "Multiplies the sound by a tone: metallic, bell-like.",
        Kind::Comb => "A short feedback delay that rings at a note.",
        Kind::Filter => "A resonant filter that sweeps in time.",
        Kind::Drive => "Saturates the sound, or folds its peaks over.",
        Kind::Gate => "Chops the sound on the beat grid.",
        Kind::Pan => "Throws the sound between left and right.",
        Kind::Delay => "Echoes in time that ring on after release.",
    }
}

/// The parts of the panel.
struct Layout {
    caption: Rect,
    name: Rect,
    kind: Rect,
    chaos: Rect,
    reset: Rect,
    /// Where the parameter controls go.
    grid: Rect,
}

fn layout(area: Rect) -> Layout {
    let mut inner = area.inset(10.0);
    let caption = inner.take_top(16.0);
    inner.take_top(6.0);
    let mut row = inner.take_top(ROW_H);
    let name = row.take_left(NAME_W);
    row.take_left(10.0);
    let kind = row.take_left(KIND_W);
    row.take_left(16.0);
    let chaos = row.take_left(CHAOS_W);
    let reset = row.take_right(RESET_W);
    inner.take_top(12.0);
    Layout { caption, name, kind, chaos, reset, grid: inner }
}

/// Where each of `count` controls goes in `grid`: one row of up to six, or two rows split as
/// evenly as they go, left-aligned on a grid of six columns.
fn cells(grid: Rect, count: usize) -> Vec<Rect> {
    let count = count.min(PAD_PARAMS);
    let rows = if count > PER_ROW { 2 } else { 1 };
    let per_row = count.div_ceil(rows).max(1);
    let w = grid.w / PER_ROW as f32;
    let gap = (grid.h - 2.0 * KNOB_H).clamp(0.0, 10.0);
    (0..count).map(|i| Rect::new(grid.x + (i % per_row) as f32 * w, grid.y + (i / per_row) as f32 * (KNOB_H + gap), w, KNOB_H)).collect()
}

impl Editor {
    pub(super) fn pad_editor(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        let index = self.selected;
        let slot = self.doc.pads[index].clone();
        let kind = slot.pad.kind;
        let hue = kind_color(kind);
        let l = layout(area);
        ui.panel(area);

        // Caption: the pad, its key, what its trick does.
        let mut caption = l.caption;
        let head = format!("PAD {} \u{b7} {}", index + 1, note_name(self.doc.key_of(index)));
        let head_style = Text::new(t.font_small, t.text_faint).bold();
        let head_w = ui.p.text_width(&head, head_style);
        let chip = caption.take_left(10.0).centered(8.0, 8.0);
        ui.p.rrect(chip, 2.0, hue);
        caption.take_left(6.0);
        ui.p.text_in(caption.take_left(head_w + 12.0), &head, head_style);
        ui.p.text_in(caption, kind_blurb(kind), Text::new(t.font_small, t.text_faint).align(Align::Right));

        // Name: every keystroke goes straight into the document.
        let mut name = slot.name.clone();
        ui.text_field(Ui::id("pad-name"), l.name, &mut name, MAX_NAME);
        if name != slot.name {
            self.doc.pads[index].name.clone_from(&name);
            self.core.edit_pad(index, |p| p.name = name);
        }
        self.hover(ui, l.name, "The pad's name, shown on the pad and in the host's piano roll.");

        let names: Vec<&str> = Kind::ALL.iter().map(|k| k.name()).collect();
        if let Some(choice) = ui.dropdown(Ui::id("pad-kind"), l.kind, &names, kind.index()) {
            let new = Kind::ALL[choice.min(Kind::ALL.len() - 1)];
            self.doc.pads[index].set_kind(index, new);
            self.core.edit_pad(index, |p| p.set_kind(index, new));
        }
        self.hover(ui, l.kind, "The pad's trick. Changing it starts the pad over from that trick's default settings.");

        let open = slot.pad.chaos;
        if ui.toggle(Ui::id("pad-chaos"), l.chaos, "Chaos may play this", open, t.accent2) {
            self.doc.pads[index].pad.chaos = !open;
            self.core.edit_pad(index, |p| p.pad.chaos = !open);
        }
        self.hover(ui, l.chaos, "Lets Chaos fire this pad by itself. Off: the pad only plays when you hold it.");

        if ui.button(Ui::id("pad-reset"), l.reset, "Reset pad") {
            self.doc.pads[index] = factory_pad(index);
            self.core.edit_pad(index, |p| *p = factory_pad(index));
        }
        self.hover(ui, l.reset, "Puts this pad back as it came from the factory: trick, settings and name.");

        // One control per parameter of the trick.
        let specs = kind.specs();
        for (i, (spec, cell)) in specs.iter().zip(cells(l.grid, specs.len())).enumerate() {
            let value = self.doc.pads[index].pad.values[i];
            if let Some(new) = self.spec_control(ui, i, spec, value, cell, hue) {
                self.doc.pads[index].pad.values[i] = new;
                self.core.edit_pad(index, |p| p.pad.values[i] = new);
            }
            self.hover(ui, cell, spec.hint);
        }
    }

    /// The control for parameter `i` of the selected pad. Returns its new value if it changed.
    fn spec_control(&mut self, ui: &mut Ui, i: usize, spec: &Spec, value: f32, cell: Rect, color: Color) -> Option<f32> {
        let t = ui.theme;
        let id = Ui::id_n(Ui::id("pad-param"), i);
        let label_style = Text::new(t.font_small, t.text_dim).align(Align::Center);
        let mut body = cell;
        match spec.shape {
            Shape::Choice(labels) => {
                ui.p.text_in(body.take_top(14.0), spec.name, label_style);
                let list = Rect::new(body.x + 4.0, body.y + (body.h - 14.0 - 26.0) * 0.5, body.w - 8.0, 26.0);
                let current = spec.sanitize(value) as usize;
                ui.dropdown(id, list, labels, current).map(|choice| spec.sanitize(choice as f32))
            }
            Shape::Toggle => {
                ui.p.text_in(body.take_top(14.0), spec.name, label_style);
                let on = value >= 0.5;
                let switch = Rect::new(body.x + (body.w - 68.0) * 0.5, body.y + (body.h - 14.0 - ROW_H) * 0.5, 68.0, ROW_H);
                let label = if on { "On" } else { "Off" };
                ui.toggle(id, switch, label, on, color).then_some(if on { 0.0 } else { 1.0 })
            }
            Shape::Linear { .. } | Shape::Log { .. } | Shape::Percent | Shape::LogPercent | Shape::Steps | Shape::Key { .. } => {
                let text = spec.text(value);
                let bipolar = spec.min < 0.0 && spec.max > 0.0;
                let style = KnobStyle { label: spec.name, value_text: &text, bipolar, color };
                let steps = if spec.is_stepped() { (spec.max - spec.min) as u32 } else { 0 };
                let normalized = f64::from(spec.to_normalized(value));
                let default = f64::from(spec.to_normalized(spec.default));
                let slide = self.knob(ui, id, cell, normalized, default, steps, style);
                slide.value.map(|v| spec.from_normalized(v as f32)).filter(|new| *new != value)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::{areas, HEIGHT, WIDTH};

    #[test]
    fn every_trick_fits_without_clipping_or_overlap() {
        let area = areas(Rect::new(0.0, 0.0, WIDTH, HEIGHT)).editor;
        let l = layout(area);
        let inner = area.inset(10.0);
        let row = [l.name, l.kind, l.chaos, l.reset];
        for (n, a) in row.iter().enumerate() {
            assert!(a.x >= inner.x && a.right() <= inner.right() + 0.01, "{a:?}");
            for b in &row[n + 1..] {
                assert!(a.right() <= b.x, "{a:?} {b:?}");
            }
        }
        for count in 0..=PAD_PARAMS {
            let cells = cells(l.grid, count);
            assert_eq!(cells.len(), count);
            for (n, a) in cells.iter().enumerate() {
                assert!(a.x >= inner.x && a.right() <= inner.right() + 0.01, "{count}: {a:?}");
                assert!(a.y >= l.grid.y && a.bottom() <= inner.bottom() + 0.01, "{count}: {a:?} in {inner:?}");
                assert!(a.w >= 96.0, "room for a drop-down list");
                for b in &cells[n + 1..] {
                    let overlap = a.intersect(b);
                    assert!(overlap.w * overlap.h == 0.0, "{count}: {a:?} {b:?}");
                }
            }
        }
        assert_eq!(cells(l.grid, 7).iter().filter(|c| c.y == l.grid.y).count(), 4, "seven split four and three");
        assert_eq!(cells(l.grid, 12).iter().filter(|c| c.y == l.grid.y).count(), 6);
        for kind in Kind::ALL {
            assert!(kind.specs().len() <= PAD_PARAMS);
            assert!(kind_blurb(kind).chars().count() <= 70, "{kind:?}");
        }
    }
}
