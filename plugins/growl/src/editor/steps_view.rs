//! The step sequencer: bars drawn with the mouse.

use super::look::{self, source_color, INK};
use super::Editor;
use bass_engine::params::{seq, SEQ};
use bass_engine::patch::{Steps, SEQ_STEPS};
use bass_engine::Source;
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};

/// Draws a stroke from step `a` to step `b` (index and level each).
fn paint(steps: &mut Steps, a: (usize, f32), b: (usize, f32)) {
    let (lo, hi) = (a.0.min(b.0), a.0.max(b.0));
    for i in lo..=hi {
        let u = if a.0 == b.0 { 1.0 } else { (i as f32 - a.0 as f32) / (b.0 as f32 - a.0 as f32) };
        if let Some(level) = steps.0.get_mut(i) {
            *level = (a.1 + (b.1 - a.1) * u).clamp(0.0, 1.0);
        }
    }
}

/// Makes the pattern `count` steps long; new ones repeat it.
fn resize(steps: &mut Steps, count: usize) {
    let count = count.clamp(1, SEQ_STEPS);
    let old = steps.0.len().max(1);
    if steps.0.is_empty() {
        steps.0.push(0.0);
    }
    for i in steps.0.len()..count {
        steps.0.push(steps.0[i % old]);
    }
    steps.0.truncate(count);
}

/// Ready-made levels at step `i` of `n`.
const PATTERNS: [(&str, fn(usize, usize) -> f32); 7] = [
    ("Ramp up", |i, n| i as f32 / (n - 1).max(1) as f32),
    ("Ramp down", |i, n| 1.0 - i as f32 / (n - 1).max(1) as f32),
    ("On, off", |i, _| if i % 2 == 0 { 1.0 } else { 0.0 }),
    ("Three and three and two", |i, _| if [0, 3, 6].contains(&(i % 8)) { 1.0 } else { 0.15 }),
    ("Falling", |i, _| 1.0 - (i % 4) as f32 * 0.3),
    ("All up", |_, _| 1.0),
    ("All down", |_, _| 0.0),
];

/// The buttons over the bars.
const TOOLS: [(&str, f32, &str); 5] = [
    ("Random", 54.0, "New random levels."),
    ("Reverse", 54.0, "Back to front."),
    ("Flip", 36.0, "Upside down."),
    ("\u{2190}", 26.0, "Moves everything one step earlier."),
    ("\u{2192}", 26.0, "Moves everything one step later."),
];

fn apply(steps: &mut Steps, tool: usize, seed: &mut u64) {
    let s = &mut steps.0;
    match tool {
        0 => {
            for level in s.iter_mut() {
                *seed ^= *seed << 13;
                *seed ^= *seed >> 7;
                *seed ^= *seed << 17;
                *level = ((*seed >> 40) as f32 / (1u64 << 24) as f32 * 20.0).round() / 20.0;
            }
        }
        1 => s.reverse(),
        2 => s.iter_mut().for_each(|v| *v = 1.0 - *v),
        3 if !s.is_empty() => s.rotate_left(1),
        4 if !s.is_empty() => s.rotate_right(1),
        _ => {}
    }
}

impl Editor {
    pub(super) fn steps_view(&mut self, ui: &mut Ui, area: Rect) {
        let first = SEQ.at(0, 0);
        let mut rest = area;
        let mut side = rest.take_right(88.0);
        rest.take_right(12.0);
        self.step_tools(ui, rest.take_top(22.0));
        rest.take_top(6.0);
        self.step_bars(ui, rest);
        self.choice(ui, first + seq::MODE, side.take_top(22.0));
        side.take_top(6.0);
        self.knob(ui, first + seq::RATE, side.row(0, 2, 6.0), "Rate");
        self.knob(ui, first + seq::SMOOTH, side.row(1, 2, 6.0), "Smooth");
    }

    fn step_tools(&mut self, ui: &mut Ui, area: Rect) {
        let mut row = area;
        let id = Ui::id("step-tool");
        let patterns = row.take_left(82.0);
        let menu = Ui::id("step-patterns");
        if look::select_box(ui, menu, patterns, "Patterns") {
            ui.open_menu(menu, patterns, PATTERNS.iter().map(|(name, _)| (*name).to_owned()).collect(), None);
        }
        if let Some((_, level)) = ui.menu_result(menu).and_then(|i| PATTERNS.get(i)) {
            self.change(|p| {
                let n = p.steps.0.len();
                p.steps.0.iter_mut().enumerate().for_each(|(i, v)| *v = level(i, n));
            });
        }
        row.take_left(8.0);
        for (i, (name, w, hint)) in TOOLS.into_iter().enumerate() {
            let rect = row.take_left(w);
            row.take_left(3.0);
            if look::small_button(ui, Ui::id_n(id, i), rect, name, None) {
                let mut seed = self.seed.wrapping_mul(6_364_136_223_846_793_005) | 1;
                self.change(|p| apply(&mut p.steps, i, &mut seed));
                self.seed = seed;
            }
            self.hover(ui, rect, hint);
        }
        let mut count = row.take_right(150.0);
        let t = ui.theme;
        let n = self.doc.steps.0.len();
        let whole = count;
        let more = count.take_right(24.0);
        let number = count.take_right(56.0);
        let less = count.take_right(24.0);
        let mut to = n;
        if look::small_button(ui, Ui::id_n(id, 40), less, "\u{2212}", None) {
            to = n.saturating_sub(1);
        }
        if look::small_button(ui, Ui::id_n(id, 41), more, "+", None) {
            to = n + 1;
        }
        if ui.hovers(whole) && ui.input.wheel.y != 0.0 {
            to = if ui.input.wheel.y > 0.0 { n + 1 } else { n.saturating_sub(1) };
        }
        ui.p.text_in(number, &format!("{n} steps"), Text::new(11.0, t.text).align(Align::Center));
        if to.clamp(1, SEQ_STEPS) != n {
            self.change(|p| resize(&mut p.steps, to));
        }
        self.hover(ui, whole, "How many steps, 1 to 32.");
    }

    fn step_bars(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        let color = source_color(Source::Steps);
        ui.well(area);
        let rect = area.inset_xy(6.0, 6.0);
        let levels = self.doc.steps.0.clone();
        let n = levels.len().max(1);
        let it = ui.interact(Ui::id("steps"), area);
        let mouse = ui.input.mouse;
        let at = ((((mouse.x - rect.x) / rect.w).clamp(0.0, 0.9999) * n as f32) as usize).min(n - 1);
        let level = ((rect.bottom() - mouse.y) / rect.h).clamp(0.0, 1.0);
        if it.pressed {
            self.begin_gesture();
            self.steps_last = Some(at);
            self.change(|p| paint(&mut p.steps, (at, level), (at, level)));
        } else if it.held && it.delta != Pos::default() {
            let before = mouse - it.delta;
            let from = self.steps_last.unwrap_or(at).min(n - 1);
            let old = ((rect.bottom() - before.y) / rect.h).clamp(0.0, 1.0);
            self.change(|p| paint(&mut p.steps, (from, old), (at, level)));
            self.steps_last = Some(at);
        }
        if it.released {
            self.end_gesture();
            self.steps_last = None;
        }
        if it.hovered || it.held {
            ui.set_cursor(MouseCursor::Crosshair);
        }
        for k in 1..4 {
            ui.p.hline(rect.x, rect.right(), rect.y + rect.h * k as f32 / 4.0, t.border.alpha(0.55));
        }
        let gap = if n > 16 { 3.0 } else { 5.0 };
        for (i, level) in self.doc.steps.0.iter().enumerate() {
            let cell = rect.column(i, n, gap);
            let now = self.playing && usize::from(self.tel.seq_step) == i;
            ui.p.rrect(cell, 3.0, if now { Color::WHITE.alpha(0.12) } else { t.panel.alpha(if i % 4 == 0 { 1.0 } else { 0.55 }) });
            let tall = (cell.h * level.clamp(0.0, 1.0)).max(2.0);
            let bar = Rect::new(cell.x, cell.bottom() - tall, cell.w, tall);
            let top = if now { Color::WHITE } else { color };
            ui.p.rrect_gradient(bar, 3.0, top, color.mix(t.well, 0.45));
            if cell.w > 24.0 && it.hovered && at == i {
                let text = format!("{:.0}", level * 100.0);
                let inside = tall > 22.0;
                let y = if inside { bar.y + 9.0 } else { bar.y - 9.0 };
                ui.p.text(Pos::new(cell.center().x, y), &text, Text::new(10.0, if inside { INK } else { t.text }).align(Align::Center));
            }
        }
        if it.held {
            self.hint = format!("Step {}  {:.0} %", at + 1, level * 100.0);
        } else {
            self.hover(ui, area, "Draw the levels with the mouse, across as many steps as you like.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quick_stroke_leaves_no_step_out() {
        let mut s = Steps(vec![0.0; 5]);
        paint(&mut s, (0, 0.0), (4, 1.0));
        assert_eq!(s.0, [0.0, 0.25, 0.5, 0.75, 1.0]);
        paint(&mut s, (3, 1.0), (1, 0.0));
        assert_eq!(s.0, [0.0, 0.0, 0.5, 1.0, 1.0], "leftwards too");
        paint(&mut s, (9, 1.0), (4, 7.0));
        assert_eq!(s.0[4], 1.0, "past the end is no trouble");
    }

    #[test]
    fn a_longer_pattern_repeats_itself_and_the_length_has_limits() {
        let mut s = Steps(vec![0.1, 0.2, 0.3]);
        resize(&mut s, 7);
        assert_eq!(s.0, [0.1, 0.2, 0.3, 0.1, 0.2, 0.3, 0.1]);
        resize(&mut s, 0);
        assert_eq!(s.0, [0.1]);
        resize(&mut s, 999);
        assert_eq!(s.0.len(), SEQ_STEPS);
        let mut empty = Steps(Vec::new());
        resize(&mut empty, 2);
        assert_eq!(empty.0, [0.0, 0.0]);
    }

    #[test]
    fn the_tools_do_what_they_say_for_any_number_of_steps() {
        let mut seed = 77;
        let mut s = Steps(vec![0.0, 0.5, 1.0]);
        apply(&mut s, 3, &mut seed);
        assert_eq!(s.0, [0.5, 1.0, 0.0]);
        apply(&mut s, 4, &mut seed);
        apply(&mut s, 1, &mut seed);
        assert_eq!(s.0, [1.0, 0.5, 0.0]);
        apply(&mut s, 2, &mut seed);
        assert_eq!(s.0, [0.0, 0.5, 1.0]);
        apply(&mut s, 0, &mut seed);
        assert!(s.0.iter().all(|v| (0.0..=1.0).contains(v)));
        for tool in 0..TOOLS.len() + 1 {
            apply(&mut Steps(Vec::new()), tool, &mut seed);
        }
        for (name, level) in PATTERNS {
            for n in 1..=SEQ_STEPS {
                assert!((0..n).all(|i| (0.0..=1.0).contains(&level(i, n))), "{name}");
            }
        }
    }
}
