//! How the selected layer is shaped: every layer parameter, in groups (mix, drive, pitch
//! envelope, filter, sample playback, envelope, velocity) on three rows. The groups that only
//! act on samples are left out for synthesized drums.

use super::colors::layer_color;
use super::controls::{caption, Look, CELL_H};
use super::Editor;
use crate::doc::LayerDoc;
use pads_engine::{layer_index, LAYER_SPECS};
use ui_kit::{Rect, Ui};

const CAPTION_H: f32 = 16.0;
const ROW_GAP: f32 = 6.0;
/// Controls on a full row.
const COLUMNS: usize = 8;
/// Height the groups need.
pub const HEIGHT: f32 = 3.0 * (CAPTION_H + CELL_H) + 2.0 * ROW_GAP;

struct Group {
    title: &'static str,
    samples_only: bool,
    /// Layer parameter keys and their short labels.
    controls: &'static [(&'static str, &'static str)],
}

const GROUPS: [Group; 7] = [
    Group { title: "MIX", samples_only: false, controls: &[("level", "Level"), ("pan", "Pan"), ("tune", "Tune"), ("fine", "Fine"), ("delay", "Delay")] },
    Group { title: "DRIVE", samples_only: false, controls: &[("drive", "Drive")] },
    Group { title: "PITCH ENVELOPE", samples_only: true, controls: &[("pitch_env", "Amount"), ("pitch_decay", "Decay")] },
    Group {
        title: "FILTER",
        samples_only: false,
        controls: &[("filter", "Type"), ("cutoff", "Cutoff"), ("resonance", "Reso"), ("filter_env", "Env"), ("filter_decay", "Env decay")],
    },
    Group { title: "SAMPLE", samples_only: true, controls: &[("reverse", "Reverse"), ("gate", "Gate"), ("release", "Release")] },
    Group { title: "ENVELOPE", samples_only: false, controls: &[("attack", "Attack"), ("hold", "Hold"), ("decay", "Decay"), ("curve", "Curve")] },
    Group { title: "VELOCITY", samples_only: false, controls: &[("vel_lo", "Low"), ("vel_hi", "High"), ("vel_level", "\u{2192} Level"), ("vel_tone", "\u{2192} Tone")] },
];

/// The groups on each row, by index into [`GROUPS`].
const ROWS: [&[usize]; 3] = [&[0, 1, 2], &[3, 4], &[5, 6]];

/// A group's caption and where it goes.
struct Caption {
    group: usize,
    rect: Rect,
}

/// A control and where it goes.
struct Cell {
    /// Index into [`LAYER_SPECS`].
    index: usize,
    label: &'static str,
    rect: Rect,
}

/// Where the captions and controls go in `area`, for a synthesized layer or a sample layer.
fn layout(area: Rect, synth: bool) -> (Vec<Caption>, Vec<Cell>) {
    let column = area.w / COLUMNS as f32;
    let (mut captions, mut cells) = (Vec::new(), Vec::new());
    for (r, groups) in ROWS.iter().enumerate() {
        let y = area.y + r as f32 * (CAPTION_H + CELL_H + ROW_GAP);
        let mut x = area.x;
        for &g in groups.iter() {
            let group = &GROUPS[g];
            if group.samples_only && synth {
                continue;
            }
            let w = group.controls.len() as f32 * column;
            captions.push(Caption { group: g, rect: Rect::new(x + 4.0, y, w - 12.0, CAPTION_H) });
            for (i, (key, label)) in group.controls.iter().enumerate() {
                let Some(index) = layer_index(key) else { continue };
                cells.push(Cell { index, label, rect: Rect::new(x + i as f32 * column, y + CAPTION_H, column, CELL_H) });
            }
            x += w;
        }
    }
    (captions, cells)
}

/// What a control shows instead of its plain value: a decay at its longest lets the sound play
/// out.
fn value_text(key: &str, value: f32) -> Option<&'static str> {
    let index = layer_index(key)?;
    match key {
        "decay" => (value >= LAYER_SPECS[index].max).then_some("plays out"),
        // The full names ("Low-pass") are in the list; the cell is narrow.
        "filter" => ["Off", "Low", "High", "Band"].get(value.max(0.0) as usize).copied(),
        _ => None,
    }
}

impl Editor {
    pub(super) fn shaping(&mut self, ui: &mut Ui, area: Rect, pad: usize, slot: usize, layer: &LayerDoc) {
        let t = ui.theme;
        let synth = layer.source.is_synth();
        let (captions, cells) = layout(area, synth);
        for c in &captions {
            caption(ui, c.rect, GROUPS[c.group].title);
        }
        let color = layer_color(layer);
        let filter_off = layer.get("filter") < 0.5;
        let gate_off = layer.get("gate") < 0.5;
        for cell in &cells {
            let spec = &LAYER_SPECS[cell.index];
            let value = layer.values[cell.index];
            let idle = match spec.key {
                "cutoff" | "resonance" | "filter_env" | "filter_decay" => filter_off,
                "release" => gate_off,
                _ => false,
            };
            let look = Look { label: cell.label, value_text: value_text(spec.key, value), color: if idle { t.text_faint } else { color } };
            let id = Ui::id_n(Ui::id("layer-param"), cell.index);
            let change = self.knobs.spec(ui, id, cell.rect, spec, value, look);
            let index = cell.index;
            self.apply(change, |d, v| {
                if let Some(l) = d.layer_mut(pad, slot) {
                    l.values[index] = LAYER_SPECS[index].sanitize(v);
                }
            });
            if self.hovering(ui, cell.rect) {
                let note = if idle { if spec.key == "release" { " (Gate is off: not used.)" } else { " (The filter is off: not used.)" } } else { "" };
                self.hint = format!("{}: {}{note}", spec.name, spec.hint);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_layer_parameter_has_exactly_one_control_and_none_overflow() {
        let area = Rect::new(0.0, 0.0, 462.0, HEIGHT);
        let (_, cells) = layout(area, false);
        for (index, spec) in LAYER_SPECS.iter().enumerate() {
            assert_eq!(cells.iter().filter(|c| c.index == index).count(), 1, "{}", spec.key);
        }
        for (n, a) in cells.iter().enumerate() {
            assert!(a.rect.x >= area.x - 0.01 && a.rect.right() <= area.right() + 0.01, "{}", a.label);
            assert!(a.rect.bottom() <= area.bottom() + 0.01, "{}", a.label);
            for b in &cells[n + 1..] {
                let overlap = a.rect.intersect(&b.rect);
                assert!(overlap.w * overlap.h == 0.0, "{} and {}", a.label, b.label);
            }
        }
        for row in ROWS {
            assert!(row.iter().map(|&g| GROUPS[g].controls.len()).sum::<usize>() <= COLUMNS);
        }
    }

    #[test]
    fn synthesized_drums_leave_out_what_only_acts_on_samples() {
        let (captions, cells) = layout(Rect::new(0.0, 0.0, 462.0, HEIGHT), true);
        let keys: Vec<&str> = cells.iter().map(|c| LAYER_SPECS[c.index].key).collect();
        for key in ["pitch_env", "pitch_decay", "reverse", "gate", "release"] {
            assert!(!keys.contains(&key), "{key}");
        }
        assert_eq!(keys.len(), LAYER_SPECS.len() - 5);
        assert!(captions.iter().all(|c| !GROUPS[c.group].samples_only));
        assert_eq!(value_text("decay", 10_000.0), Some("plays out"));
        assert_eq!(value_text("decay", 500.0), None);
        assert_eq!(value_text("hold", 1000.0), None);
        assert_eq!(value_text("filter", 2.0), Some("High"));
        let filter = &LAYER_SPECS[layer_index("filter").unwrap()];
        assert_eq!(filter.max, 3.0, "a short name for every filter type");
    }
}
