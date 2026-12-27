//! The limiter: the last seconds under its ceiling, and the way out.

use super::{place, Editor, Place, Way, LIMIT};
use strip_engine::db;
use strip_engine::params::*;
use strip_engine::watch::PER_SECOND;
use strip_engine::Settings;
use ui_kit::{Align, MouseCursor, Pos, Rect, Text, Ui};

/// Levels shown, dB.
const TOP: f32 = 9.0;
const FLOOR: f32 = -39.0;
const SECONDS: f64 = 4.0;
const LINE: f32 = 20.0;

fn picture(card: Rect) -> Rect {
    let mut r = card.inset(8.0);
    r.take_top(28.0);
    r.take_bottom(2.0 * LINE + 11.0);
    r
}

pub fn places(card: Rect) -> Vec<Place> {
    let mut r = card.inset(8.0);
    let head = r.take_top(22.0).take_left(84.0);
    let mut under = r.take_bottom(2.0 * LINE + 3.0);
    let (first, second) = (under.take_top(LINE), under.take_bottom(LINE));
    let mut out = second;
    let switch = out.take_left(52.0);
    out.take_left(3.0);
    vec![
        place(LIMIT_ON, Way::Switch, head, "Limiter", LIMIT),
        place(LIMIT_DRIVE, Way::Number, first.column(0, 3, 3.0), "Drive", LIMIT),
        place(CEILING, Way::Number, first.column(1, 3, 3.0), "Ceiling", LIMIT),
        place(LIMIT_RELEASE, Way::Number, first.column(2, 3, 3.0), "Release", LIMIT),
        place(OUT_ON, Way::Switch, switch, "Out", LIMIT),
        place(OUT_GAIN, Way::Number, out, "Output Gain", LIMIT),
    ]
}

fn y_of(picture: Rect, db: f32) -> f32 {
    picture.y + picture.h * ((TOP - db) / (TOP - FLOOR)).clamp(0.0, 1.0)
}

pub fn ceiling_at(card: Rect, s: &Settings) -> Pos {
    let r = picture(card);
    Pos::new(r.center().x, y_of(r, s.get(CEILING) as f32))
}

impl Editor {
    pub(super) fn limiter(&mut self, ui: &mut Ui, card: Rect) {
        let t = ui.theme;
        let r = picture(card);
        let s = self.settings;
        let on = s.on(LIMIT_ON);
        ui.well(r);
        let y = |db: f32| y_of(r, db);
        for line in [0.0, -12.0, -24.0] {
            ui.p.hline(r.x + 1.0, r.right() - 1.0, y(line), t.border.alpha(0.5));
            ui.p.text_in(Rect::new(r.x + 4.0, y(line) + 1.0, 30.0, 11.0), &format!("{line:.0}"), Text::new(9.0, t.text_faint));
        }
        if let Some(watch) = &self.watch {
            let count = (SECONDS * PER_SECOND) as u64;
            let past = watch.past();
            let first = past.saturating_sub(count);
            let x = |i: u64| r.right() - 1.0 - (r.w - 2.0) * (past - i) as f32 / count as f32;
            let (mut level, mut held, mut squeezed) = (vec![], vec![], vec![]);
            for i in first..past {
                let Some(m) = watch.moment(i) else { continue };
                level.push(Pos::new(x(i), y(db(f64::from(m.peak)) as f32)));
                held.push(Pos::new(x(i), y(TOP - m.limit)));
                squeezed.push(Pos::new(x(i), y(TOP - m.comp)));
            }
            if level.len() > 1 {
                let (from, to) = (level[0].x, level[level.len() - 1].x);
                let closed = |mut line: Vec<Pos>, at: f32| {
                    line.insert(0, Pos::new(from, at));
                    line.push(Pos::new(to, at));
                    line
                };
                ui.p.polygon(&closed(level, r.bottom()), t.accent2.alpha(0.35));
                ui.p.polyline(&squeezed, 1.0, super::SQUEEZE.alpha(if s.on(COMP_ON) { 0.8 } else { 0.0 }));
                ui.p.polygon(&closed(held, r.y), LIMIT.alpha(0.75));
            }
        }
        let color = if on { LIMIT } else { t.text_faint };
        let ceiling = y(s.get(CEILING) as f32);
        ui.p.rect(Rect::new(r.x, ceiling - 1.0, r.w, 2.0), color);

        let held = self.telemetry.limit_reduction;
        let mut head = Rect::new(card.x + 100.0, card.y + 8.0, card.w - 108.0, 22.0);
        let held = if held < 0.05 { "0.0 dB".to_owned() } else { format!("-{held:.1} dB") };
        let text = if on { held } else { "off".to_owned() };
        ui.p.text_in(head.take_right(60.0), &text, Text::new(t.font_small, t.text_dim).align(Align::Right));

        // Grabbed near the line it is the ceiling, elsewhere the drive.
        let grip = Rect::new(r.x, ceiling - 8.0, r.w, 16.0);
        let it = self.drag(ui, Ui::id("ceiling"), grip, None, Some((CEILING, r.h * 24.0 / (TOP - FLOOR))));
        let push = self.drag(ui, Ui::id("drive"), r, None, Some((LIMIT_DRIVE, r.h * 24.0 / (TOP - FLOOR))));
        if it.hovered || it.held || push.hovered || push.held {
            ui.set_cursor(MouseCursor::NsResize);
        }
        if (it.held && it.from_press.y.abs() > 3.0 || push.held && push.from_press.y.abs() > 3.0) && !on {
            self.core.param_set(LIMIT_ON, 1.0);
        }
    }
}
