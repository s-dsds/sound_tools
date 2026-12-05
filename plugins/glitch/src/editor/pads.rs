//! The 24 pads, two rows of twelve: pads 1-12 on top, 13-24 below, each keyed to the next key
//! up. Pressing a pad plays it and opens it in the pad editor; pads light while they act.

use super::{Editor, INK};
use crate::core::Command;
use glitch_engine::{note_name, Kind, PADS};
use ui_kit::{Align, Color, MouseCursor, Painter, Pos, Rect, Text, Ui};

pub const PAD_H: f32 = 50.0;
pub const PAD_GAP: f32 = 6.0;
const PER_ROW: usize = PADS / 2;
/// Lines of a pad's name.
const NAME_LINE_H: f32 = 13.0;

/// One colour per trick.
pub fn kind_color(kind: Kind) -> Color {
    Color::hex(match kind {
        Kind::Tape => 0xff7a3d,
        Kind::Pitch => 0xc77dff,
        Kind::Crush => 0xff5c93,
        Kind::Ring => 0xffc94a,
        Kind::Comb => 0x8fd95b,
        Kind::Filter => 0x4fa3ff,
        Kind::Drive => 0xff4a4a,
        Kind::Gate => 0xe3e86a,
        Kind::Pan => 0x8c8fff,
        Kind::Delay => 0x5fd0f5,
    })
}

/// Where each pad sits in `area`.
pub fn pad_rects(area: Rect) -> [Rect; PADS] {
    let w = (area.w - PAD_GAP * (PER_ROW - 1) as f32) / PER_ROW as f32;
    std::array::from_fn(|i| {
        let (row, col) = (i / PER_ROW, i % PER_ROW);
        Rect::new(area.x + col as f32 * (w + PAD_GAP), area.y + row as f32 * (PAD_H + PAD_GAP), w, PAD_H)
    })
}

/// `text` broken into at most `max` lines no wider than `width`, the last one cut short with
/// an ellipsis if it does not fit.
pub fn wrap(p: &Painter, text: &str, style: Text, width: f32, max: usize) -> Vec<String> {
    let fits = |s: &str| p.text_width(s, style) <= width;
    let mut lines: Vec<String> = Vec::new();
    let mut words = text.split_whitespace().peekable();
    while let Some(word) = words.next() {
        let mut line = word.to_owned();
        while let Some(next) = words.peek() {
            let longer = format!("{line} {next}");
            if !fits(&longer) {
                break;
            }
            line = longer;
            words.next();
        }
        if lines.len() + 1 == max {
            // The last line takes whatever is left.
            for rest in words.by_ref() {
                line.push(' ');
                line.push_str(rest);
            }
        }
        lines.push(line);
        if lines.len() == max {
            break;
        }
    }
    if let Some(last) = lines.last_mut() {
        if !fits(last) {
            while !last.is_empty() && !fits(&format!("{last}\u{2026}")) {
                last.pop();
            }
            *last = format!("{}\u{2026}", last.trim_end());
        }
    }
    lines
}

impl Editor {
    pub(super) fn pads(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        let chaos_on = self.core.params.get(crate::params::CHAOS) > 0.0;
        for (i, pad) in pad_rects(area).into_iter().enumerate() {
            let slot = &self.doc.pads[i];
            let hue = kind_color(slot.pad.kind);
            let key = self.doc.key_of(i);
            let bit = 1u32 << i;
            let acting = self.telemetry.active & bit != 0 || self.held == Some(i);
            let sounding = self.telemetry.sounding & bit != 0 || self.held == Some(i);
            let by_chaos = self.telemetry.chaos & bit != 0;

            let it = ui.interact(Ui::id_n(Ui::id("pad"), i), pad);
            if it.pressed {
                self.selected = i;
                if let Some(previous) = self.held.replace(i) {
                    self.core.send(Command::PadOff(previous));
                }
                self.core.send(Command::PadOn(i));
            } else if it.right_pressed {
                self.selected = i;
            }
            if it.hovered {
                ui.set_cursor(MouseCursor::Hand);
            }

            // The body.
            if acting {
                let glow = if by_chaos { t.accent2 } else { hue };
                ui.p.shadow(pad, t.radius, 10.0, glow.alpha(0.45));
                ui.p.rrect(pad, t.radius, if sounding { hue } else { hue.mix(t.panel, 0.45) });
                if by_chaos {
                    ui.p.rrect_stroke(pad, t.radius, 2.0, t.accent2);
                }
            } else {
                let top = if it.hovered || it.held { t.control_hover } else { t.control };
                ui.p.rrect_gradient(pad, t.radius, top.mix(hue, 0.10), t.panel.mix(hue, 0.04));
                ui.p.clipped(Rect::new(pad.x, pad.y, pad.w, 3.0), |p| p.rrect(pad, t.radius, hue));
            }
            if self.selected == i {
                let ring = Rect::new(pad.x - 2.5, pad.y - 2.5, pad.w + 5.0, pad.h + 5.0);
                ui.p.rrect_stroke(ring, t.radius + 2.5, 1.5, t.text.alpha(0.9));
            }

            // The name, the key, the number and the Chaos marker.
            let lit = acting && sounding;
            let ink = if lit { INK } else { t.text };
            let small = if lit {
                INK.alpha(0.7)
            } else if acting {
                t.text.alpha(0.6)
            } else {
                t.text_faint
            };
            let style = Text::new(t.font - 1.0, ink).bold().align(Align::Center);
            let lines = wrap(&ui.p, &self.doc.label(i), style, pad.w - 10.0, 2);
            let mid = pad.y + 20.5;
            for (n, line) in lines.iter().enumerate() {
                let y = mid + (n as f32 - (lines.len() - 1) as f32 * 0.5) * NAME_LINE_H;
                ui.p.text(Pos::new(pad.x + pad.w * 0.5, y), line, style);
            }
            let foot = pad.bottom() - 8.0;
            let tag = if by_chaos { "chaos".to_owned() } else { note_name(key) };
            let tag_color = if by_chaos && !lit { t.accent2 } else { small };
            ui.p.text(Pos::new(pad.x + 6.0, foot), &tag, Text::new(t.font_small - 1.0, tag_color));
            ui.p.text(Pos::new(pad.right() - 6.0, foot), &(i + 1).to_string(), Text::new(t.font_small - 1.0, small).align(Align::Right));
            if slot.pad.chaos {
                let color = if lit { INK.alpha(0.6) } else if chaos_on { t.accent2 } else { t.text_faint };
                ui.p.circle(Pos::new(pad.right() - 7.0, pad.y + 9.0), 2.5, color);
            }

            let hint = format!(
                "{} ({}): hold to play it. It also opens below for editing; right-click opens it without playing.",
                self.doc.label(i),
                note_name(key)
            );
            self.hover(ui, pad, &hint);
        }
    }

    /// Releases the pad held with the mouse once the button is up, wherever it was let go.
    pub(super) fn release_pad(&mut self, ui: &Ui) {
        if let Some(pad) = self.held.filter(|_| ui.input.released || !ui.input.down) {
            self.core.send(Command::PadOff(pad));
            self.held = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pads_fill_two_rows_in_reading_order() {
        let area = Rect::new(12.0, 210.0, 956.0, 2.0 * PAD_H + PAD_GAP);
        let rects = pad_rects(area);
        assert_eq!(rects[0].x, area.x);
        assert_eq!(rects[0].y, area.y);
        assert!((rects[11].right() - area.right()).abs() < 0.01, "the top row ends at the right edge");
        assert_eq!(rects[12].x, area.x);
        assert!((rects[23].bottom() - area.bottom()).abs() < 0.01);
        for (n, a) in rects.iter().enumerate() {
            assert!(a.w > 70.0);
            for b in &rects[n + 1..] {
                let overlap = a.intersect(b);
                assert!(overlap.w * overlap.h == 0.0);
            }
        }
        // One colour per trick.
        for (n, a) in Kind::ALL.iter().enumerate() {
            for b in &Kind::ALL[n + 1..] {
                assert_ne!(kind_color(*a), kind_color(*b));
            }
        }
    }
}
