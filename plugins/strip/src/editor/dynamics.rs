//! The compressor: its curve as a small square with the level moving on it, and what it holds back.

use super::{place, Editor, Place, Way, SQUEEZE};
use strip_engine::comp::{makeup, Curve};
use strip_engine::params::*;
use ui_kit::{Align, MouseCursor, Pos, Rect, Text, Ui};

/// The square shows levels from here to 0 dB.
const FLOOR: f32 = -60.0;
const LINE: f32 = 20.0;

pub fn square(card: Rect) -> Rect {
    let mut r = card.inset(8.0);
    r.take_top(28.0);
    Rect::new(r.x, r.y, 142.0, 142.0)
}

pub fn places(card: Rect) -> Vec<Place> {
    let mut r = card.inset(8.0);
    let mut head = r.take_top(22.0);
    let c = SQUEEZE;
    let mut out = vec![place(COMP_ON, Way::Switch, head.take_left(104.0), "Compressor", c)];
    head.take_left(8.0);
    out.push(place(ORDER, Way::Choice, head.take_right(92.0), "", c));
    head.take_right(4.0);
    out.push(place(SOURCE, Way::Choice, head, "Hears", c));
    r.take_top(6.0);
    // Under the square.
    let square = square(card);
    let mut under = Rect::new(square.x, square.bottom() + 8.0, square.w + 20.0, r.bottom() - square.bottom() - 8.0);
    out.push(place(THRESHOLD, Way::Number, under.take_top(LINE), "Threshold", c));
    under.take_top(3.0);
    out.push(place(RATIO, Way::Number, under.take_top(LINE), "Ratio", c));
    r.take_left(square.w + 30.0);
    let mut line = || {
        let l = r.take_top(LINE);
        r.take_top(3.0);
        l
    };
    out.push(place(KNEE, Way::Number, line(), "Knee", c));
    out.push(place(ATTACK, Way::Number, line(), "Attack", c));
    let mut with_auto = |index, label, auto| {
        let mut l = line();
        let button = l.take_right(42.0);
        l.take_right(3.0);
        out.push(place(index, Way::Number, l, label, c));
        out.push(place(auto, Way::Switch, button, "Auto", c));
    };
    with_auto(RELEASE, "Release", AUTO_RELEASE);
    with_auto(MAKEUP, "Make-up", AUTO_MAKEUP);
    out.push(place(COMP_MIX, Way::Number, line(), "Mix", c));
    out.push(place(KEY_HP, Way::Number, line(), "Hears from", c));
    out.push(place(DETECT, Way::Choice, line(), "Follows", c));
    out
}

impl Editor {
    pub(super) fn squeeze(&mut self, ui: &mut Ui, card: Rect) {
        let t = ui.theme;
        let r = square(card);
        let s = self.settings;
        let on = s.on(COMP_ON);
        ui.well(r);
        let at = |db: f32| ((db - FLOOR) / -FLOOR).clamp(0.0, 1.0);
        let point = |level: f32, out: f32| Pos::new(r.x + r.w * at(level), r.bottom() - r.h * at(out));
        for db in [-48.0, -36.0, -24.0, -12.0] {
            let p = point(db, db);
            ui.p.vline(p.x, r.y + 1.0, r.bottom() - 1.0, t.border.alpha(0.4));
            ui.p.hline(r.x + 1.0, r.right() - 1.0, p.y, t.border.alpha(0.4));
        }
        ui.p.line(point(FLOOR, FLOOR), point(0.0, 0.0), 1.0, t.border);
        let curve = Curve::of(&s);
        let up = makeup(&s) as f32;
        let out = |level: f32| level - curve.reduction(f64::from(level)) as f32 + up;
        let line: Vec<Pos> = (0..=60).map(|i| FLOOR - FLOOR * i as f32 / 60.0).map(|l| point(l, out(l))).collect();
        let color = if on { SQUEEZE } else { t.text_faint };
        let threshold = point(curve.threshold as f32, FLOOR).x;
        ui.p.vline(threshold, r.y + 1.0, r.bottom() - 1.0, color.alpha(0.5));
        ui.p.polyline(&line, 2.0, color);

        // The level as it is heard, on the curve.
        let m = self.telemetry;
        if on && m.comp_level > FLOOR {
            let here = point(m.comp_level, m.comp_level - m.comp_reduction + up);
            ui.p.vline(here.x, here.y, r.bottom() - 1.0, color.alpha(0.25));
            ui.p.circle(here, 5.0, t.text);
        }

        // Held back, from the top down.
        let bar = Rect::new(r.right() + 8.0, r.y, 12.0, r.h);
        ui.p.rrect(bar, 4.0, t.well);
        let held = (m.comp_reduction / 24.0).clamp(0.0, 1.0);
        if on && held > 0.0 {
            ui.p.rrect(Rect::new(bar.x, bar.y, bar.w, bar.h * held), 4.0, SQUEEZE);
        }
        let text = Rect::new(r.x + 6.0, r.y + 4.0, r.w, 14.0);
        if on && m.comp_reduction > 0.05 {
            ui.p.text_in(text, &format!("-{:.1} dB", m.comp_reduction), Text::new(t.font_small, t.text).align(Align::Left));
        }

        // Threshold sideways; the slope as if one pulled at the end of the line.
        let it = self.drag(ui, Ui::id("squeeze"), r, Some((THRESHOLD, r.w)), Some((RATIO, -r.h)));
        self.wheel(ui, it.hovered && !it.held, KNEE);
        if it.hovered || it.held {
            ui.set_cursor(MouseCursor::Move);
            self.hint.push_str("   Wheel: knee.");
        }
        if it.held && !on && it.from_press.x.abs() + it.from_press.y.abs() > 3.0 {
            self.core.param_set(COMP_ON, 1.0);
        }
        self.hover(ui, bar, "How much the compressor holds back now; the whole bar is 24 dB.");
    }
}
