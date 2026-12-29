//! The space over time: what comes back of one click, in dB.

use super::{Editor, HIGHS, LOWS, NEAR, SPACE};
use space_engine::params::*;
use space_engine::picture::{reflections, seconds, wait};
use space_engine::{db, Settings};
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};

/// The quietest level shown, dB.
const FLOOR: f32 = -60.0;
/// Heights of the three layers, Hz.
const LAYERS: [(f64, Color); 3] = [(80.0, LOWS), (1000.0, SPACE), (10_000.0, HIGHS)];
/// What the picture may be wide, seconds.
const SPANS: [f64; 7] = [0.25, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0];

/// How much time the picture shows for these settings.
fn span(s: &Settings, bpm: f64) -> f64 {
    let rings = if s.on(GATE_ON) {
        (s.get(GATE_TIME) + s.get(GATE_FALL)) * 1e-3
    } else {
        LAYERS.map(|l| seconds(s, l.0)).into_iter().fold(0.0, f64::max)
    };
    let end = wait(s, bpm) + rings;
    SPANS.into_iter().find(|span| *span > end * 1.05).unwrap_or(24.0)
}

/// The plot inside the card, without the line of numbers under it.
fn plot(card: Rect) -> Rect {
    let mut r = card.inset(8.0);
    r.take_bottom(14.0);
    r
}

fn x_of(r: Rect, span: f64, at: f64) -> f32 {
    r.x + r.w * (at / span).clamp(0.0, 1.0) as f32
}

pub fn grip(card: Rect, s: &Settings, which: usize) -> Pos {
    let r = plot(card);
    let span = span(s, 120.0);
    let start = wait(s, 120.0);
    let at = if which == 0 { start + 0.5 * s.get(DECAY) } else { start };
    Pos::new(x_of(r, span, at), r.center().y + if which == 0 { 0.0 } else { 0.3 * r.h })
}

/// The gate's share of the sound, `at` seconds after the first reflection.
fn gate(s: &Settings, at: f64) -> f64 {
    if !s.on(GATE_ON) {
        return 1.0;
    }
    let part = ((at - s.get(GATE_TIME) * 1e-3) / (s.get(GATE_FALL) * 1e-3)).clamp(0.0, 1.0);
    0.5 * (1.0 + (std::f64::consts::PI * part).cos())
}

impl Editor {
    pub(super) fn picture(&mut self, ui: &mut Ui, card: Rect) {
        let t = ui.theme;
        ui.well(card);
        let s = self.settings;
        let r = plot(card);
        if !ui.is_dragging() {
            self.span = span(&s, self.bpm);
        }
        let span = self.span;
        let (middle, half) = (r.center().y, 0.5 * r.h);
        let high = |level: f64| half * (1.0 - (db(level) as f32).min(0.0) / FLOOR).clamp(0.0, 1.0);
        let start = wait(&s, self.bpm);
        let x = |at: f64| x_of(r, span, at);

        for i in 0..=8 {
            let at = span * f64::from(i) / 8.0;
            ui.p.vline(x(at), r.y, r.bottom(), t.border.alpha(0.4));
            let label = if span <= 1.0 { format!("{:.0} ms", at * 1000.0) } else { format!("{at:.*} s", if span > 4.0 { 0 } else { 2 }) };
            let align = if i == 8 { Align::Right } else { Align::Left };
            let w = r.w / 8.0;
            let left = if i == 8 { r.right() - w } else { x(at) + 2.0 };
            ui.p.text_in(Rect::new(left, r.bottom() + 1.0, w, 12.0), &label, Text::new(9.0, t.text_faint).align(align));
        }

        // The tail: the longest layer behind, each as far as it rings.
        let late = db_level(s.get(LATE), LATE);
        let mut layers = LAYERS.map(|(hz, color)| (if s.on(GATE_ON) { 4.0 } else { seconds(&s, hz) }, color));
        layers.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (long, color) in layers {
            const STEPS: usize = 96;
            let line: Vec<Pos> = (0..=STEPS)
                .map(|i| {
                    let after = (span - start).max(0.0) * i as f64 / STEPS as f64;
                    // It swells while the lines fill.
                    let swell = (after / 0.03).min(1.0);
                    let level = late * swell * 10f64.powf(-3.0 * after / long) * gate(&s, after);
                    Pos::new(x(start + after), high(level))
                })
                .collect();
            let mut shape: Vec<Pos> = line.iter().map(|p| Pos::new(p.x, middle - p.y)).collect();
            shape.extend(line.iter().rev().map(|p| Pos::new(p.x, middle + p.y)));
            ui.p.polygon(&shape, color.alpha(0.22));
            let edge: Vec<Pos> = line.iter().filter(|p| p.y > 0.5).map(|p| Pos::new(p.x, middle - p.y)).collect();
            if edge.len() > 1 {
                ui.p.polyline(&edge, 1.2, color.alpha(0.9));
            }
        }
        // The first reflections, left up and right down.
        for hit in reflections(&s) {
            let tall = high(hit.level * gate(&s, hit.at));
            let at = x(start + hit.at);
            let (y0, y1) = if hit.side == 0 { (middle - tall, middle) } else { (middle, middle + tall) };
            if tall > 0.5 && at < r.right() {
                ui.p.vline(at, y0, y1, NEAR.alpha(if span > 1.0 { 0.25 } else { 0.5 }));
            }
        }
        ui.p.hline(r.x, r.right(), middle, t.border);
        ui.p.vline(r.x, r.y, r.bottom(), t.text_dim);

        // The silence before it at its edge, the tail everywhere else.
        let edge = Rect::new((x(start) - 6.0).max(r.x), r.y, 12.0, r.h);
        let quiet = self.drag(ui, Ui::id("pre"), edge, Some((PRE, (0.25 / span) as f32 * r.w)), None);
        let first = if s.on(GATE_ON) { (GATE_TIME, 260.0) } else { (DECAY, 420.0) };
        let tail = self.drag(ui, Ui::id("tail"), r, Some(first), None);
        self.wheel(ui, tail.hovered && !tail.held, first.0);
        if quiet.pressed && s.choice(PRE_SYNC) != 0 {
            // Pulled by hand it is free again, from where it stood.
            self.core.param_set(PRE_SYNC, 0.0);
        }
        if quiet.hovered || quiet.held || tail.hovered || tail.held {
            ui.set_cursor(MouseCursor::EwResize);
        }
        if quiet.hovered || quiet.held {
            ui.p.vline(x(start), r.y, r.bottom(), t.text);
        }

        let mut row = r.inset(6.0).take_top(14.0);
        if s.on(GATE_ON) {
            let text = format!("open for {:.0} ms", s.get(GATE_TIME));
            ui.p.text_in(row, &text, Text::new(t.font_small, super::GATE).align(Align::Right));
        } else {
            for (hz, color) in LAYERS.into_iter().rev() {
                let text = format!("{:.2} s", seconds(&s, hz));
                ui.p.text_in(row.take_right(58.0), &text, Text::new(t.font_small, color).align(Align::Right));
            }
        }
    }
}

/// An amplitude; the bottom of the range is silence.
fn db_level(value: f64, index: usize) -> f64 {
    if value <= f64::from(PARAMS[index].spec.min) {
        0.0
    } else {
        space_engine::gain(value)
    }
}
