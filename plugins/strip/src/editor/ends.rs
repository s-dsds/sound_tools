//! Colour and the sides.

use super::{place, Editor, Place, Way, SIDES, WARM};
use strip_engine::colour::sketch;
use strip_engine::params::*;
use ui_kit::{MouseCursor, Pos, Rect, Ui};

const LINE: f32 = 20.0;

fn picture(card: Rect) -> Rect {
    let mut r = card.inset(8.0);
    r.take_top(28.0);
    Rect::new(r.x, r.y, r.w, 108.0)
}

/// The lines under the picture of a card.
fn lines(card: Rect) -> impl FnMut() -> Rect {
    let picture = picture(card);
    let mut y = picture.bottom() + 8.0;
    move || {
        let r = Rect::new(picture.x, y, picture.w, LINE);
        y += LINE + 3.0;
        r
    }
}

pub fn places(colour: Rect, stereo: Rect) -> Vec<Place> {
    let head = |card: Rect| Rect::new(card.x + 8.0, card.y + 8.0, card.w - 16.0, 22.0);
    let mut line = lines(colour);
    let mut out = vec![
        place(COLOUR_ON, Way::Switch, head(colour), "Colour", WARM),
        place(SHAPE, Way::Choice, line(), "", WARM),
        place(DRIVE, Way::Number, line(), "Drive", WARM),
        place(COLOUR_MIX, Way::Number, line(), "Mix", WARM),
    ];
    let mut line = lines(stereo);
    out.push(place(STEREO_ON, Way::Switch, head(stereo), "Stereo", SIDES));
    out.push(place(WIDTH, Way::Number, line(), "Width", SIDES));
    out.push(place(BALANCE, Way::Number, line(), "Balance", SIDES));
    let mut below = line();
    out.push(place(MONO_ON, Way::Switch, below.take_left(46.0), "Mono", SIDES));
    below.take_left(3.0);
    out.push(place(MONO_FREQ, Way::Number, below, "<", SIDES));
    out
}

impl Editor {
    /// The curve that the wave is bent on, with the untouched one behind it.
    pub(super) fn warm(&mut self, ui: &mut Ui, card: Rect) {
        let t = ui.theme;
        let r = picture(card);
        let s = self.settings;
        let on = s.on(COLOUR_ON);
        ui.well(r);
        ui.p.hline(r.x + 1.0, r.right() - 1.0, r.center().y, t.border.alpha(0.6));
        ui.p.vline(r.center().x, r.y + 1.0, r.bottom() - 1.0, t.border.alpha(0.6));
        let at = |x: f64, y: f64| Pos::new(r.center().x + (x * 0.5) as f32 * r.w, r.center().y - (y * 0.46) as f32 * r.h);
        ui.p.line(at(-1.0, -1.0), at(1.0, 1.0), 1.0, t.border);
        let points: Vec<Pos> = (-40..=40).map(|i| f64::from(i) / 40.0).map(|x| at(x, sketch(&s, x).clamp(-1.0, 1.0))).collect();
        ui.p.polyline(&points, 2.0, if on { WARM } else { t.text_faint });
        let it = self.drag(ui, Ui::id("warm"), r, Some((COLOUR_MIX, r.w * 1.5)), Some((DRIVE, r.h * 1.5)));
        if it.hovered || it.held {
            ui.set_cursor(MouseCursor::Move);
        }
        if it.held && !on && it.from_press.y.abs() > 3.0 {
            self.core.param_set(COLOUR_ON, 1.0);
        }
    }

    /// How far the sound opens: a fan from the listener, closed below the mono frequency.
    pub(super) fn sides(&mut self, ui: &mut Ui, card: Rect) {
        let t = ui.theme;
        let r = picture(card);
        let s = self.settings;
        let on = s.on(STEREO_ON);
        ui.well(r);
        let color = if on { SIDES } else { t.text_faint };
        let foot = Pos::new(r.center().x, r.bottom() - 12.0);
        let reach = r.h - 24.0;
        let (width, balance) = (s.get(WIDTH) as f32, s.get(BALANCE) as f32);
        let open = 0.62 * width;
        let arm = |angle: f32| Pos::new(foot.x + reach * angle.sin() * 0.8, foot.y - reach * angle.cos());
        let mut fan = vec![foot];
        fan.extend((0..=16).map(|i| {
            let side = i as f32 / 8.0 - 1.0;
            let quiet = if side < 0.0 { 1.0 - balance.max(0.0) } else { 1.0 + balance.min(0.0) };
            arm(side * open * quiet)
        }));
        ui.p.polygon(&fan, color.alpha(0.28));
        fan.push(foot);
        ui.p.polyline(&fan, 1.5, color);
        for side in [-0.62, 0.62] {
            ui.p.line(foot, arm(side), 1.0, t.border);
        }
        if s.on(MONO_ON) {
            let much = PARAMS[MONO_FREQ].spec.to_normalized(s.get(MONO_FREQ) as f32);
            let h = 10.0 + 30.0 * much;
            ui.p.rrect(Rect::new(foot.x - 4.0, foot.y - h, 8.0, h + 6.0), 4.0, color);
        }
        let it = self.drag(ui, Ui::id("sides"), r, Some((WIDTH, r.w * 1.4)), None);
        if it.hovered || it.held {
            ui.set_cursor(MouseCursor::EwResize);
        }
    }
}
