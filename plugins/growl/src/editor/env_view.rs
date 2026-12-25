//! The editor of an envelope: its shape with handles, and the knobs.
//!
//! Times run from half a millisecond to seconds, so the drawing does not go by the clock: every
//! stage is as wide as its knob is far turned.

use super::look::{self, source_color};
use super::{Editor, Tab};
use bass_engine::curve::bend;
use bass_engine::params::{self, env, ENV};
use plugin_kit::Edit;
use ui_kit::{Color, MouseCursor, Pos, Rect, Text, Ui};

/// Share of the width of a stage at its longest. The release starts at a fixed place, a stage
/// before the end; the sustain fills what the others leave, at least a tenth.
const STAGE: f32 = 0.18;
/// Handles are never drawn nearer to each other than this.
const APART: f32 = 13.0;

/// Where the corners are, in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Corners {
    delay: f32,
    attack: f32,
    hold: f32,
    decay: f32,
    release: f32,
    end: f32,
    sustain: f32,
}

/// `at` are the knobs' positions (0..=1) in table order.
fn corners(rect: Rect, at: &[f32; env::COUNT]) -> Corners {
    let unit = |v: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
    let stage = |offset: usize| rect.w * STAGE * unit(at[offset]);
    let delay = rect.x + stage(env::DELAY);
    let attack = delay + stage(env::ATTACK);
    let hold = attack + stage(env::HOLD);
    let decay = hold + stage(env::DECAY);
    let release = rect.right() - rect.w * STAGE;
    Corners { delay, attack, hold, decay, release, end: release + stage(env::RELEASE), sustain: rect.bottom() - rect.h * unit(at[env::SUSTAIN]) }
}

/// What a handle moves: a time, and maybe the sustain with it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Handle {
    at: Pos,
    time: usize,
    sustain: bool,
}

fn handles(rect: Rect, c: &Corners) -> [Handle; 5] {
    let mut all = [
        Handle { at: Pos::new(c.delay, rect.bottom()), time: env::DELAY, sustain: false },
        Handle { at: Pos::new(c.attack, rect.y), time: env::ATTACK, sustain: false },
        Handle { at: Pos::new(c.hold, rect.y), time: env::HOLD, sustain: false },
        Handle { at: Pos::new(c.decay, c.sustain), time: env::DECAY, sustain: true },
        Handle { at: Pos::new(c.end, rect.bottom()), time: env::RELEASE, sustain: false },
    ];
    // Stages of no length put handles on one spot: the later one steps aside.
    for i in 1..all.len() {
        while all[..i].iter().any(|h| h.at.distance(all[i].at) < APART) {
            all[i].at.x += APART * 0.25;
        }
    }
    all
}

/// The line of the whole envelope.
fn outline(rect: Rect, c: &Corners, curve: f32) -> Vec<Pos> {
    let mut line = vec![Pos::new(rect.x, rect.bottom())];
    let mut slope = |from: Pos, to: Pos| {
        for i in 0..=20 {
            let u = i as f32 / 20.0;
            line.push(Pos::new(from.x + (to.x - from.x) * u, from.y + (to.y - from.y) * bend(u, curve)));
        }
    };
    slope(Pos::new(c.delay, rect.bottom()), Pos::new(c.attack, rect.y));
    slope(Pos::new(c.hold, rect.y), Pos::new(c.decay, c.sustain));
    slope(Pos::new(c.release, c.sustain), Pos::new(c.end, rect.bottom()));
    line
}

const KNOBS: [(usize, &str); 7] = [
    (env::DELAY, "Delay"),
    (env::ATTACK, "Attack"),
    (env::HOLD, "Hold"),
    (env::DECAY, "Decay"),
    (env::SUSTAIN, "Sustain"),
    (env::RELEASE, "Release"),
    (env::CURVE, "Curve"),
];

impl Editor {
    pub(super) fn env_view(&mut self, ui: &mut Ui, area: Rect, i: usize) {
        let i = i.min(env::COPIES - 1);
        let first = ENV.at(i, 0);
        let mut rest = area;
        let knobs = rest.take_bottom(64.0);
        rest.take_bottom(6.0);
        self.env_canvas(ui, rest, i);
        self.knob_row(ui, first, knobs.inset_xy(60.0, 0.0), &KNOBS);
    }

    fn env_canvas(&mut self, ui: &mut Ui, area: Rect, i: usize) {
        let t = ui.theme;
        let first = ENV.at(i, 0);
        let source = Tab::Env(i).source();
        let color = source_color(source);
        ui.well(area);
        let rect = area.inset_xy(14.0, 11.0);
        let at: [f32; env::COUNT] = std::array::from_fn(|k| self.live(first + k));
        let c = corners(rect, &at);
        for k in 0..=2 {
            ui.p.hline(rect.x, rect.right(), rect.y + rect.h * k as f32 / 2.0, t.border.alpha(0.7));
        }
        for x in [c.delay, c.attack, c.hold, c.decay, c.release, c.end] {
            ui.p.vline(x, rect.y, rect.bottom(), t.border.alpha(0.6));
        }
        let curve = params::table()[first + env::CURVE].spec.from_normalized(at[env::CURVE]);
        let line = outline(rect, &c, curve);
        look::fill_to(&mut ui.p, &line, rect.bottom(), (rect.y, rect.bottom()), color.alpha(0.3));
        look::glow_line(&mut ui.p, &line, 2.0, color);

        let id = Ui::id("env-handle");
        let handles = handles(rect, &c);
        for (k, h) in handles.iter().enumerate().rev() {
            let it = ui.interact(Ui::id_n(id, k), Rect::new(h.at.x - 8.0, h.at.y - 8.0, 16.0, 16.0));
            let time = first + h.time;
            if it.pressed {
                self.grab(time);
                if h.sustain {
                    self.grab(first + env::SUSTAIN);
                }
            }
            if it.held && !it.pressed {
                let fine = if ui.input.shift { 0.1 } else { 1.0 };
                let slide = |index: usize, by: f32| {
                    if by != 0.0 {
                        let to = (self.core.params.normalized(index) + f64::from(by * fine)).clamp(0.0, 1.0);
                        self.core.param_edit(index, Edit::Value(self.core.params.def(index).from_normalized(to)));
                    }
                };
                slide(time, it.delta.x / (rect.w * STAGE));
                if h.sustain {
                    slide(first + env::SUSTAIN, -it.delta.y / rect.h);
                }
            }
            if it.released {
                self.let_go();
            }
            let lit = it.hovered || it.held;
            ui.p.circle(h.at, if lit { 7.0 } else { 5.6 }, t.well);
            ui.p.circle(h.at, if lit { 5.2 } else { 3.9 }, if lit { Color::WHITE } else { color });
            if lit {
                ui.set_cursor(if h.sustain { MouseCursor::Move } else { MouseCursor::EwResize });
                let text = |o: usize| format!("{} {}", params::table()[first + o].spec.name, self.core.params.def(first + o).text(self.core.params.get(first + o)));
                self.hint = if h.sustain { format!("{}  \u{b7}  {}", text(h.time), text(env::SUSTAIN)) } else { text(h.time) };
            }
        }
        if let Some(level) = self.source_now(source) {
            let y = rect.bottom() - rect.h * level.clamp(0.0, 1.0);
            ui.p.hline(rect.x, rect.right(), y, Color::WHITE.alpha(0.55));
            ui.p.circle(Pos::new(rect.x, y), 3.5, Color::WHITE);
        }
        if i == 0 {
            let note = Rect::new(c.release - 238.0, rect.bottom() - 20.0, 228.0, 14.0);
            ui.p.text_in(note, "Also the loudness of every note", Text::new(10.5, t.text_dim).align(ui_kit::Align::Right));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECT: Rect = Rect::new(10.0, 10.0, 600.0, 120.0);

    #[test]
    fn the_longest_envelope_still_fits_and_the_corners_are_in_order() {
        for at in [[0.0; env::COUNT], [1.0; env::COUNT], [0.5; env::COUNT], [f32::NAN; env::COUNT]] {
            let c = corners(RECT, &at);
            let xs = [RECT.x, c.delay, c.attack, c.hold, c.decay, c.release, c.end];
            assert!(xs.windows(2).all(|w| w[0] <= w[1]), "{c:?}");
            assert!(c.end <= RECT.right() + 0.01);
            assert!(outline(RECT, &c, 0.5).iter().all(|p| p.y >= RECT.y - 0.01 && p.y <= RECT.bottom() + 0.01));
        }
    }

    #[test]
    fn handles_can_always_be_told_apart() {
        for at in [[0.0; env::COUNT], [0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.5]] {
            let all = handles(RECT, &corners(RECT, &at));
            for (i, a) in all.iter().enumerate() {
                for b in &all[i + 1..] {
                    assert!(a.at.distance(b.at) >= APART - 0.01, "{a:?} {b:?}");
                }
            }
        }
    }
}
