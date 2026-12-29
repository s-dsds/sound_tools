//! The shaper: one hit as it came and as it leaves, to be pulled at.

use super::{place, Editor, Place, Way, BLOWS};
use strip_engine::params::*;
use strip_engine::Settings;
use ui_kit::{Align, MouseCursor, Pos, Rect, Text, Ui};

const LINE: f32 = 20.0;
/// Levels from the top of the picture to its foot, dB.
const TOP: f32 = 13.0;
const FLOOR: f32 = -36.0;

fn picture(card: Rect) -> Rect {
    let mut r = card.inset(8.0);
    r.take_top(28.0);
    Rect::new(r.x, r.y, r.w, 104.0)
}

pub fn places(card: Rect) -> Vec<Place> {
    let picture = picture(card);
    let line = |n: usize| Rect::new(picture.x, picture.bottom() + 8.0 + n as f32 * (LINE + 3.0), picture.w, LINE);
    vec![
        place(SHAPE_ON, Way::Switch, Rect::new(card.x + 8.0, card.y + 8.0, card.w - 16.0, 22.0), "Shape", BLOWS),
        place(SHAPE_ATTACK, Way::Number, line(0), "Attack", BLOWS),
        place(SHAPE_SUSTAIN, Way::Number, line(1), "Sustain", BLOWS),
        place(SHAPE_FROM, Way::Number, line(2), "From", BLOWS),
        place(SHAPE_MIX, Way::Number, line(3), "Mix", BLOWS),
    ]
}

/// The level of a hit at `t` (0..=1 of the picture), dB: as it came, and as these settings leave it.
fn hit(s: &Settings, t: f32) -> (f32, f32) {
    let dry = -30.0 * t;
    let front = (1.0 - (t - 0.1) / 0.1).clamp(0.0, 1.0);
    let tail = ((t - 0.2) / 0.3).clamp(0.0, 1.0);
    (dry, dry + (front * s.get(SHAPE_ATTACK) as f32 + tail * s.get(SHAPE_SUSTAIN) as f32) * s.get(SHAPE_MIX) as f32)
}

impl Editor {
    pub(super) fn blows(&mut self, ui: &mut Ui, card: Rect) {
        let t = ui.theme;
        let r = picture(card);
        let s = self.settings;
        let on = s.on(SHAPE_ON);
        ui.well(r);
        let color = if on { BLOWS } else { t.text_faint };
        let y = |db: f32| r.y + r.h * ((TOP - db) / (TOP - FLOOR)).clamp(0.0, 1.0);
        ui.p.hline(r.x + 1.0, r.right() - 1.0, y(0.0), t.border.alpha(0.6));
        let points = |shaped: bool| -> Vec<Pos> {
            let at = |i: usize| i as f32 / 48.0;
            let level = |t: f32| if shaped { hit(&s, t).1 } else { hit(&s, t).0 };
            (0..=48).map(|i| Pos::new(r.x + 8.0 + (r.w - 16.0) * at(i), y(level(at(i))))).collect()
        };
        let (dry, shaped) = (points(false), points(true));
        let mut fill = vec![Pos::new(shaped[0].x, r.bottom())];
        fill.extend(&shaped);
        fill.push(Pos::new(shaped[48].x, r.bottom()));
        ui.p.clipped(r, |p| {
            p.polygon(&fill, color.alpha(0.22));
            p.polyline(&dry, 1.0, t.border);
            p.polyline(&shaped, 2.0, color);
        });
        let now = self.telemetry.shape_gain;
        if on && now.abs() > 0.05 {
            let text = Rect::new(r.x, r.y + 3.0, r.w - 6.0, 14.0);
            ui.p.text_in(text, &format!("{now:+.1} dB"), Text::new(t.font_small, t.text).align(Align::Right));
        }
        let it = self.drag(ui, Ui::id("blows"), r, Some((SHAPE_SUSTAIN, r.w * 1.5)), Some((SHAPE_ATTACK, r.h * 1.5)));
        if it.hovered || it.held {
            ui.set_cursor(MouseCursor::Move);
        }
        if it.held && !on && it.from_press.x.abs() + it.from_press.y.abs() > 3.0 {
            self.core.param_set(SHAPE_ON, 1.0);
        }
    }
}
