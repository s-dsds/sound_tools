//! Twelve pads: the ways of playing a note. The one chosen is outlined, the one in play lit.

use super::widgets;
use super::Editor;
use crate::looks::{family, Family};
use dsp_kit::spec::note_name;
use string_engine::kind::STYLES;
use string_engine::params::{play, PLAY};
use ui_kit::{Color, MouseCursor, Pos, Rect, Text, Ui};

const STYLE: usize = PLAY.at(play::STYLE);

pub(super) fn pad(area: Rect, i: usize) -> Rect {
    area.column(i, STYLES, 5.0)
}

impl Editor {
    pub(super) fn style_pads(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        let chosen = self.core.params.get(STYLE) as usize;
        let playing = self.playing.then_some(usize::from(self.tel.style));
        for (i, style) in self.kind.styles().iter().enumerate() {
            let rect = pad(area, i);
            let it = ui.interact(Ui::id_n(Ui::id("style"), i), rect);
            let color = self.look.family(i);
            let (on, lit) = (chosen == i, playing == Some(i));
            let ground = if lit {
                color
            } else if on {
                t.panel.mix(color, 0.24)
            } else if it.hovered {
                t.control_hover
            } else {
                t.panel
            };
            ui.p.rrect(rect, t.radius + 1.0, ground);
            ui.p.rrect_stroke(rect, t.radius + 1.0, if on { 1.6 } else { 1.0 }, if on { color } else { t.border });
            let text = if lit { widgets::ink_on(color) } else { t.text };
            if !lit {
                ui.p.rrect(Rect::new(rect.x + 8.0, rect.y + 8.0, 4.0, rect.h - 16.0), 2.0, color);
            }
            let name = Rect::new(rect.x + 18.0, rect.y + 4.0, rect.w - 22.0, 16.0);
            widgets::text_in(&mut ui.p, name, style.name, Text { bold: on || lit, ..Text::new(12.5, text) });
            let key = self.kind.style_key() + i as u8;
            let faint = if lit { text.alpha(0.75) } else { t.text_faint };
            ui.p.text(Pos::new(name.x, rect.bottom() - 10.0), &note_name(key), Text::new(9.5, faint));
            sign(
                ui, Pos::new(rect.right() - 13.0, rect.bottom() - 10.0), family(self.kind, i),
                if lit { text.alpha(0.8) } else { color.mix(t.panel, 0.25) },
            );
            if it.hovered {
                ui.set_cursor(MouseCursor::Hand);
            }
            if it.clicked {
                self.core.param_set(STYLE, i as f64);
            }
            self.hover(
                ui, rect,
                &format!("{}  \u{b7}  {}  Hold {} to play it just for a moment.", style.name, style.hint, note_name(key)),
            );
        }
    }
}

/// What a note of this family does, as a tiny drawing: ringing, short, dead, moving, a star.
fn sign(ui: &mut Ui, c: Pos, family: Family, color: Color) {
    let at = |x: f32, y: f32| Pos::new(c.x + x, c.y + y);
    match family {
        Family::Note => ui.p.polygon(&[at(-7.0, -4.0), at(7.0, 0.0), at(-7.0, 4.0)], color),
        Family::Short => ui.p.polygon(&[at(-7.0, -4.0), at(-2.0, -3.0), at(-2.0, 3.0), at(-7.0, 4.0)], color),
        Family::Dead => {
            ui.p.line(at(-6.5, -3.0), at(-0.5, 3.0), 1.5, color);
            ui.p.line(at(-6.5, 3.0), at(-0.5, -3.0), 1.5, color);
        }
        Family::Moving => ui.p.polyline(&[at(-7.0, 3.5), at(-2.0, 2.5), at(2.0, -2.5), at(7.0, -3.5)], 1.6, color),
        Family::Special => {
            for k in 0..4 {
                let a = k as f32 * std::f32::consts::FRAC_PI_4;
                let (x, y) = (a.cos() * 4.4, a.sin() * 4.4);
                ui.p.line(at(-x, -y), at(x, y), 1.2, color);
            }
        }
    }
}
