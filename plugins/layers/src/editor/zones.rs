//! Which keys and velocities play each layer, over a keyboard to play it with.

use super::parts::color;
use super::{Drag, Editor};
use dsp_kit::spec::note_name;
use layers_engine::{Layer, Telemetry};
use ui_kit::{Align, MouseCursor, Pos, Rect, Text, Ui};

/// How near a side has to be to be taken hold of.
const REACH: f32 = 5.0;

/// The part of a zone in the hand, and the ranges it had.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Grip {
    /// Moves the lowest key, the highest key, the lowest velocity, the highest velocity.
    sides: [bool; 4],
    keys: [u8; 2],
    velocities: [u8; 2],
}

/// The keys that play a layer.
fn keys(layer: &Layer) -> [u8; 2] {
    let s = &layer.slices;
    if s.on && !s.markers.is_empty() {
        let last = (usize::from(s.base_key) + s.markers.len() - 1).min(127) as u8;
        [layer.keys[0].max(s.base_key), layer.keys[1].min(last)]
    } else {
        layer.keys
    }
}

fn zone(map: Rect, layer: &Layer) -> Rect {
    let [lo, hi] = keys(layer).map(f32::from);
    let [soft, loud] = layer.velocities.map(f32::from);
    let (x, y) = (map.w / 128.0, map.h / 127.0);
    Rect::new(map.x + lo * x, map.bottom() - loud * y, ((hi - lo + 1.0) * x).max(2.0), ((loud - soft + 1.0) * y).max(2.0))
}

fn is_black(key: u8) -> bool {
    [1, 3, 6, 8, 10].contains(&(key % 12))
}

impl Editor {
    pub(super) fn zones(&mut self, ui: &mut Ui, mut area: Rect, t: &Telemetry) {
        let keyboard = area.take_bottom(34.0);
        let map = area;
        let theme = ui.theme;
        ui.p.rect(map, theme.well);
        for octave in 0..11 {
            ui.p.vline(map.x + map.w * octave as f32 * 12.0 / 128.0, map.y, map.bottom(), theme.border.alpha(0.5));
        }
        let instrument = self.core.instrument();
        let chosen = self.core.view().layer.min(instrument.layers.len().saturating_sub(1));
        // The chosen one last, on top.
        let order: Vec<usize> = (0..instrument.layers.len()).filter(|i| *i != chosen).chain([chosen]).collect();
        for &i in &order {
            let Some(layer) = instrument.layers.get(i) else { continue };
            let (r, c) = (zone(map, layer), color(i));
            let fade = if layer.mute { 0.3 } else { 1.0 };
            ui.p.rect(r, c.alpha(if i == chosen { 0.30 } else { 0.12 } * fade));
            ui.p.rrect_stroke(r.inset(0.5), 0.0, if i == chosen { 1.5 } else { 1.0 }, c.alpha(if i == chosen { 1.0 } else { 0.5 } * fade));
            if r.w > 40.0 {
                let line = Rect::new(r.x + 6.0, r.y + 3.0 + 13.0 * (i % 6) as f32, r.w - 12.0, 13.0);
                ui.p.clipped(r, |p| p.text_in(line, &layer.label(), Text::new(theme.font_small, c.alpha(fade))));
            }
        }
        let mouse = ui.input.mouse;
        let grip = |i: usize| {
            let layer = instrument.layers.get(i)?;
            let r = zone(map, layer);
            let near = Rect::new(r.x - REACH, r.y - REACH, r.w + 2.0 * REACH, r.h + 2.0 * REACH);
            if !near.contains(mouse) {
                return None;
            }
            let mut sides = [mouse.x < r.x + REACH, mouse.x > r.right() - REACH, mouse.y > r.bottom() - REACH, mouse.y < r.y + REACH];
            if sides == [false; 4] || (sides[0] && sides[1]) {
                sides = [true; 4];
            }
            Some(Grip { sides, keys: layer.keys, velocities: layer.velocities })
        };
        let it = ui.interact(Ui::id("zones"), map);
        if it.hovered && !it.held {
            if let Some(g) = grip(chosen) {
                ui.set_cursor(match g.sides {
                    [true, true, true, true] => MouseCursor::Hand,
                    [false, false, _, _] => MouseCursor::NsResize,
                    _ => MouseCursor::EwResize,
                });
            }
        }
        if it.pressed {
            if let Some((i, g)) = order.iter().rev().find_map(|i| grip(*i).map(|g| (*i, g))) {
                self.core.set_view(|v| v.layer = i);
                self.core.begin_gesture();
                self.drag = Drag::Zone(g);
            }
        } else if let (true, Drag::Zone(g)) = (it.held, self.drag) {
            let by = [it.from_press.x / map.w * 128.0, it.from_press.x / map.w * 128.0, -it.from_press.y / map.h * 127.0, -it.from_press.y / map.h * 127.0];
            let from = [g.keys[0], g.keys[1], g.velocities[0], g.velocities[1]].map(f32::from);
            let limits = [(0.0, 127.0), (0.0, 127.0), (1.0, 127.0), (1.0, 127.0)];
            let mut to: [f32; 4] = std::array::from_fn(|k| if g.sides[k] { from[k] + by[k].round() } else { from[k] });
            // Both ends of a range move together until one of them is at the border.
            for (a, b) in [(0, 1), (2, 3)] {
                if g.sides[a] && g.sides[b] {
                    let over = (to[b] - limits[b].1).max(0.0) + (to[a] - limits[a].0).min(0.0);
                    to[a] -= over;
                    to[b] -= over;
                }
            }
            let to: [u8; 4] = std::array::from_fn(|k| to[k].clamp(limits[k].0, limits[k].1) as u8);
            self.core.edit_layer(chosen, |l| {
                l.keys = [to[0].min(to[1]), to[0].max(to[1])];
                l.velocities = [to[2].min(to[3]), to[2].max(to[3])];
            });
            let text = format!("{} to {}, velocity {} to {}", note_name(to[0]), note_name(to[1]), to[2], to[3]);
            ui.p.text_in(map.inset_xy(8.0, 4.0).take_bottom(16.0), &text, Text::new(theme.font_small, theme.text).align(Align::Right));
        }
        let root = instrument.layers.get(chosen).filter(|l| !l.slices.on).map(|l| l.root);
        self.keyboard(ui, keyboard, t, root);
    }

    fn keyboard(&mut self, ui: &mut Ui, r: Rect, t: &Telemetry, root: Option<u8>) {
        let theme = ui.theme;
        let w = r.w / 128.0;
        ui.p.rect(r, theme.text_dim);
        let held = self.core.pointer_key();
        for key in 0..128u8 {
            let slot = Rect::new(r.x + f32::from(key) * w, r.y, w, r.h);
            let lit = held == Some(key) || (t.voices > 0 && t.last_note.2 > 0 && t.last_note.0 == key);
            if lit {
                ui.p.rect(slot, theme.accent);
            } else if is_black(key) {
                ui.p.rect(Rect::new(slot.x, slot.y, slot.w, slot.h * 0.6), theme.bg);
            } else if key % 12 == 0 || key % 12 == 5 {
                ui.p.vline(slot.x, slot.y, slot.bottom(), theme.bg);
            }
            if key % 12 == 0 {
                let at = Pos::new(slot.x + 3.0, slot.bottom() - 7.0);
                ui.p.text(at, &note_name(key), Text::new(9.0, theme.bg));
            }
            if root == Some(key) {
                ui.p.circle(Pos::new(slot.center().x, slot.y + r.h * 0.42), 3.5, theme.danger);
            }
        }
        let it = ui.interact(Ui::id("keyboard"), r);
        let at = ui.input.mouse;
        let key = (((at.x - r.x) / w).floor().clamp(0.0, 127.0)) as u8;
        if it.hovered || it.held {
            ui.set_cursor(MouseCursor::Hand);
            let label = Rect::new((at.x + 8.0).min(r.right() - 60.0), r.y - 18.0, 60.0, 16.0);
            ui.p.rrect(label, 3.0, theme.panel);
            ui.p.text_in(label, &format!("{} {key}", note_name(key)), Text::new(theme.font_small, theme.text).align(Align::Center));
        }
        if it.held {
            // Lower on the key is louder.
            self.core.press_pointer(key, (0.3 + 0.7 * (at.y - r.y) / r.h).clamp(0.3, 1.0));
        } else if it.released {
            self.core.release_pointer();
        }
        if it.right_pressed && root.is_some() {
            let chosen = self.core.view().layer;
            self.core.edit_layer(chosen, |l| l.root = key);
        }
    }
}
