//! The last step: a tall meter with the ceiling and the clipper's height as lines, and how loud it is.

use super::{number, switch, Editor, Place, CLIP, LIMIT};
use finish_engine::params::*;
use finish_engine::{db, Settings};
use ui_kit::{MouseCursor, Pos, Rect, Text, Ui};

/// Levels shown, dB.
const TOP: f32 = 12.0;
const FLOOR: f32 = -36.0;
const LINE: f32 = 22.0;
/// More of the time than this should not be cut.
const MUCH: f32 = 0.05;

/// The tall meter, the readings beside it, and the numbers under both.
fn parts(card: Rect) -> (Rect, Rect, Rect) {
    let mut r = card.inset(8.0);
    let under = r.take_bottom(4.0 * LINE + 9.0);
    r.take_bottom(8.0);
    let meter = r.take_left(120.0);
    r.take_left(12.0);
    (meter, r, under)
}

pub fn places(card: Rect) -> Vec<Place> {
    let mut r = parts(card).2;
    let mut row = || {
        let row = r.take_top(LINE);
        r.take_top(3.0);
        row
    };
    let half = |r: Rect, i: usize| r.column(i, 2, 4.0);
    let (first, second, third, fourth) = (row(), row(), row(), row());
    let mut clip = first;
    let clip_on = clip.take_left(62.0);
    clip.take_left(4.0);
    let mut limit = second;
    let limit_on = limit.take_left(62.0);
    limit.take_left(4.0);
    vec![
        switch(CLIP_ON, clip_on, "Clip", CLIP),
        number(CLIP_ABOVE, clip, "Above Ceiling", CLIP),
        switch(LIMIT_ON, limit_on, "Limiter", LIMIT),
        number(DRIVE, limit, "Drive", LIMIT),
        number(CEILING, half(third, 0), "Ceiling", LIMIT),
        number(RELEASE, half(third, 1), "Release", LIMIT),
        number(TARGET, half(fourth, 0), "Target", LIMIT),
        number(OUT_GAIN, half(fourth, 1), "Output", LIMIT),
    ]
}

fn y_of(meter: Rect, db: f32) -> f32 {
    meter.y + meter.h * ((TOP - db) / (TOP - FLOOR)).clamp(0.0, 1.0)
}

/// The ceiling (0) or the height where the clipper cuts (1).
pub fn line_at(card: Rect, s: &Settings, line: usize) -> Pos {
    let meter = parts(card).0;
    let above = if line == 1 { s.get(CLIP_ABOVE) } else { 0.0 };
    Pos::new(meter.center().x, y_of(meter, (s.get(CEILING) + above) as f32))
}

/// How loud it is against what was wanted.
fn against(lufs: f32, target: f32) -> String {
    match lufs - target {
        _ if lufs < -70.0 => String::new(),
        d if d.abs() < 0.25 => "on target".to_owned(),
        d if d < 0.0 => format!("{:.1} LU under", -d),
        d => format!("{d:.1} LU over"),
    }
}

impl Editor {
    pub(super) fn end(&mut self, ui: &mut Ui, card: Rect) {
        let (meter, readings, _) = parts(card);
        self.meter(ui, meter, card);
        self.readings(ui, readings);
    }

    fn meter(&mut self, ui: &mut Ui, r: Rect, card: Rect) {
        let t = ui.theme;
        let (s, m) = (self.settings, self.telemetry);
        ui.well(r);
        let y = |db: f32| y_of(r, db);
        for line in [6.0, 0.0, -6.0, -12.0, -24.0] {
            ui.p.hline(r.x + 1.0, r.right() - 1.0, y(line), t.border.alpha(0.5));
            ui.p.text_in(Rect::new(r.x + 4.0, y(line) + 1.0, 30.0, 11.0), &format!("{line:.0}"), Text::new(9.0, t.text_faint));
        }
        let bar = |from: f32, to: f32, x: f32, w: f32| Rect::new(r.x + x, from, w, (to - from).max(0.0));
        let height = |peak: f32| y(db(f64::from(peak)) as f32);
        // What is pushed in stands behind what comes out.
        ui.p.rect(bar(height(m.pushed), r.bottom(), 30.0, 82.0), t.accent2.alpha(0.22));
        for (i, peak) in m.out_peak.into_iter().enumerate() {
            ui.p.rect(bar(height(peak), r.bottom(), 38.0 + 34.0 * i as f32, 32.0), t.accent2.alpha(0.8));
        }
        ui.p.hline(r.x + 30.0, r.x + 112.0, height(m.true_peak), t.text);
        // What the limiter takes hangs from the top.
        ui.p.rect(bar(r.y, y(TOP - m.reduction), 30.0, 82.0), LIMIT.alpha(0.75));

        let color = |on: usize, color| if s.on(on) { color } else { t.text_faint };
        let (ceiling, cut) = (line_at(card, &s, 0).y, line_at(card, &s, 1).y);
        ui.p.rect(Rect::new(r.x, cut - 1.0, r.w, 2.0), color(CLIP_ON, CLIP).alpha(if s.on(CLIP_ON) { 1.0 } else { 0.35 }));
        ui.p.rect(Rect::new(r.x, ceiling - 1.0, r.w, 2.0), color(LIMIT_ON, LIMIT));

        // Near a line one pulls at it, elsewhere at the drive.
        let way = |index: usize| {
            let spec = &PARAMS[index].spec;
            Some((index, r.h * (spec.max - spec.min) / (TOP - FLOOR)))
        };
        let grip = |y: f32| Rect::new(r.x, y - 6.0, r.w, 12.0);
        let mut hot = false;
        let it = self.drag(ui, Ui::id("ceiling"), grip(ceiling), None, way(CEILING));
        hot |= it.hovered || it.held;
        let it = self.drag(ui, Ui::id("cut"), grip(cut), None, way(CLIP_ABOVE));
        hot |= it.hovered || it.held;
        if it.held && it.from_press.y.abs() > 3.0 && !s.on(CLIP_ON) {
            self.core.param_set(CLIP_ON, 1.0);
        }
        let it = self.drag(ui, Ui::id("drive"), r, None, way(DRIVE));
        hot |= it.hovered || it.held;
        if hot {
            ui.set_cursor(MouseCursor::NsResize);
        }
    }

    fn readings(&mut self, ui: &mut Ui, whole: Rect) {
        let t = ui.theme;
        let (s, m) = (self.settings, self.telemetry);
        let mut r = whole;
        let small = Text::new(t.font_small, t.text_dim);
        let target = s.get(TARGET) as f32;
        let plain = |v: f32| if v > -70.0 { format!("{v:.1}") } else { "\u{2014}".to_owned() };
        for (name, value, hint) in [
            ("LUFS, last 3 s", m.loudness, "The loudness of the last three seconds, against the target."),
            ("LUFS, since play", m.all, "The loudness of everything since the song was started, silence left out. A click here begins anew."),
            ("LUFS, loudest 3 s", m.loudest, "The loudest three seconds since the song was started. A click here begins anew."),
        ] {
            let mut block = r.take_top(66.0);
            self.hover(ui, block, hint);
            ui.p.text_in(block.take_top(15.0), name, small);
            ui.p.text_in(block.take_top(30.0), &plain(value), Text::new(26.0, t.text).bold());
            let color = if value > target + 0.25 { CLIP } else { t.text_faint };
            ui.p.text_in(block.take_top(14.0), &against(value, target), Text::new(t.font_small, color));
        }
        let top = db(f64::from(m.top)) as f32;
        let cut = 100.0 * m.clipped;
        let lines = [
            ("Highest true peak", if m.top > 0.0 { format!("{top:.1} dB") } else { plain(-120.0) }, top > s.get(CEILING) as f32 + 0.05),
            ("Limiter", if s.on(LIMIT_ON) { format!("-{:.1} dB", m.reduction) } else { "off".into() }, false),
            ("Clip works", if s.on(CLIP_ON) { format!("{cut:.1} % of the time") } else { "off".into() }, m.clipped > MUCH),
        ];
        for (name, value, bad) in lines {
            let mut block = r.take_top(32.0);
            ui.p.text_in(block.take_top(14.0), name, small);
            ui.p.text_in(block, &value, Text::new(t.font_small + 1.0, if bad { t.danger } else { t.text }));
        }
        if ui.interact(Ui::id("forget"), whole).pressed {
            self.core.forget();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_loudness_is_compared_in_words() {
        assert_eq!(against(-14.4, -12.0), "2.4 LU under");
        assert_eq!(against(-11.0, -12.0), "1.0 LU over");
        assert_eq!((against(-12.1, -12.0).as_str(), against(-120.0, -12.0).as_str()), ("on target", ""));
    }
}
