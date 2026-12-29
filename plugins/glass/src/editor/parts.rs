//! Everything over the operators: the macros, who bends whom, the voice, the filter, what moves.

use super::look;
use super::Editor;
use glass_engine::algorithm::{self, Algorithm};
use glass_engine::params::{self, op, OPS, SILENT};
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};

/// Height of a slider, and the room under it.
const ROW: f32 = 20.0;
const BETWEEN: f32 = 3.0;

const MACROS: [(usize, &str); 8] = [
    (params::GLASS, "Glass"), (params::BELL, "Bell"), (params::BODY, "Body"), (params::VELOCITY, "Velocity"), (params::ATTACK, "Attack"),
    (params::RELEASE, "Release"), (params::DETUNE, "Detune"), (params::WIDTH, "Width"),
];

/// Where the sliders of the macros are.
pub(super) fn macro_cells(rect: Rect) -> [Rect; MACROS.len()] {
    let inner = rect.inset_xy(8.0, 8.0);
    std::array::from_fn(|n| inner.column(n, MACROS.len(), 6.0))
}

/// Where the operators of an algorithm stand: columns, and rows from the bottom up; and how many of each.
fn places(a: &Algorithm) -> ([(f32, usize); OPS], (f32, usize)) {
    let mut at = [(f32::NAN, 0usize); OPS];
    let mut next = 0.0f32;
    // From the bottom up: a bender stands a row over the highest it bends.
    for from in 0..OPS {
        at[from].1 = a.edges.iter().filter(|(f, _)| *f == from).map(|(_, to)| at[*to].1 + 1).max().unwrap_or(0);
    }
    fn put(a: &Algorithm, n: usize, at: &mut [(f32, usize); OPS], next: &mut f32) {
        let over: Vec<usize> = a.edges.iter().filter(|(from, to)| *to == n && at[*from].0.is_nan()).map(|(from, _)| *from).collect();
        if over.is_empty() {
            at[n].0 = *next;
            *next += 1.0;
            return;
        }
        over.iter().for_each(|from| put(a, *from, at, next));
        at[n].0 = over.iter().map(|from| at[*from].0).sum::<f32>() / over.len() as f32;
    }
    for n in (0..OPS).filter(|n| !a.bends(*n)) {
        put(a, n, &mut at, &mut next);
    }
    // One that bends several stands over the middle of them.
    for from in 0..OPS {
        let bent: Vec<f32> = a.edges.iter().filter(|(f, _)| *f == from).map(|(_, to)| at[*to].0).collect();
        if bent.len() > 1 {
            at[from].0 = bent.iter().sum::<f32>() / bent.len() as f32;
        }
    }
    (at, (next, at.iter().map(|p| p.1).max().unwrap_or(0) + 1))
}

impl Editor {
    pub(super) fn macros(&mut self, ui: &mut Ui, rect: Rect) {
        ui.panel(rect);
        for ((index, label), cell) in MACROS.into_iter().zip(macro_cells(rect)) {
            self.slider(ui, index, cell, label, look::SOUND);
        }
    }

    /// All eight side by side; a click takes one.
    pub(super) fn algorithm_card(&mut self, ui: &mut Ui, rect: Rect) {
        let current = self.get(params::ALGORITHM) as usize;
        let inner = self.card(ui, rect, "Who bends whom", look::HEARD);
        for (n, a) in algorithm::ALL.iter().enumerate() {
            let cell = inner.row(n / 4, 2, 4.0).column(n % 4, 4, 4.0);
            let it = ui.interact(Ui::id_n(Ui::id("algorithm"), n), cell);
            look::plate(ui, cell, it.hovered);
            if n == current {
                ui.p.rrect(cell, 4.0, look::HEARD.alpha(0.2));
            }
            self.diagram(ui, cell.inset_xy(3.0, 5.0), a, n == current);
            if it.hovered {
                ui.set_cursor(MouseCursor::Hand);
                self.hint = format!("{}  \u{b7}  Blue ones are heard, orange ones bend what they point at. Notes that sound keep the old one.", a.name);
            }
            if it.clicked && n != current {
                self.core.param_set(params::ALGORITHM, n as f64);
            }
        }
    }

    fn diagram(&self, ui: &mut Ui, rect: Rect, a: &Algorithm, live: bool) {
        let (at, (columns, rows)) = places(a);
        let (w, h) = ((rect.w / columns).min(20.0), (rect.h / rows as f32).min(17.0));
        let left = rect.center().x - 0.5 * w * columns;
        let bottom = rect.center().y + 0.5 * h * rows as f32;
        let place = |n: usize| Pos::new(left + w * (at[n].0 + 0.5), bottom - h * (at[n].1 as f32 + 0.5));
        let dim = |color: Color| if live { color } else { color.alpha(0.55) };
        for (from, to) in a.edges {
            ui.p.line(place(*from), place(*to), 1.2, dim(ui.theme.text_faint));
        }
        for n in 0..OPS {
            let c = place(n);
            let quiet = live && self.get(params::operator(n) + op::LEVEL) <= SILENT;
            let color = if a.bends(n) { look::BENDS } else { look::HEARD };
            ui.p.rrect(Rect::new(c.x - 6.0, c.y - 6.0, 12.0, 12.0), 3.0, if quiet { ui.theme.control_hover } else { dim(color) });
            let ink = if quiet { ui.theme.text_dim } else { look::INK };
            ui.p.text(c, &(n + 1).to_string(), Text::new(8.5, ink).bold().align(Align::Center));
        }
    }

    fn sliders(&mut self, ui: &mut Ui, mut area: Rect, all: &[(usize, &str)], color: Color) {
        for (index, label) in all {
            self.slider(ui, *index, area.take_top(ROW), label, color);
            area.take_top(BETWEEN);
        }
    }

    pub(super) fn voice_card(&mut self, ui: &mut Ui, rect: Rect) {
        let inner = self.card(ui, rect, "Voice", look::VOICE);
        let mut rows = inner;
        let two = rows.take_top(ROW);
        rows.take_top(BETWEEN);
        self.slider(ui, params::UNISON, two.column(0, 2, BETWEEN), "Unison", look::VOICE);
        self.slider(ui, params::UNISON_DETUNE, two.column(1, 2, BETWEEN), "Apart", look::VOICE);
        self.sliders(ui, rows, &[
            (params::FEEDBACK, "Feedback of 6"), (params::KEY_PAN, "Key Pan"), (params::TUNE, "Tune"), (params::BEND, "Bend Range"),
        ], look::VOICE);
    }

    pub(super) fn filter_card(&mut self, ui: &mut Ui, rect: Rect) {
        let mut inner = self.card(ui, rect, "Filter", look::FILTER);
        self.slider(ui, params::CUTOFF, inner.take_top(ROW), "Cutoff", look::FILTER);
        inner.take_top(BETWEEN);
        self.slider(ui, params::FILTER_ENV, inner.take_top(ROW), "Envelope", look::FILTER);
        inner.take_top(BETWEEN);
        self.sliders(ui, inner.column(0, 2, 4.0), &[
            (params::FILTER_ATTACK, "Attack"), (params::FILTER_DECAY, "Decay"), (params::FILTER_KEY, "Keys"),
        ], look::FILTER);
        self.sliders(ui, inner.column(1, 2, 4.0), &[
            (params::FILTER_SUSTAIN, "Sustain"), (params::FILTER_RELEASE, "Release"), (params::FILTER_VEL, "Velocity"),
        ], look::FILTER);
    }

    pub(super) fn moves_card(&mut self, ui: &mut Ui, rect: Rect) {
        let inner = self.card(ui, rect, "Vibrato and tremolo", look::MOVES);
        self.sliders(ui, inner, &[
            (params::VIBRATO, "Vibrato"), (params::VIBRATO_SPEED, "Speed"), (params::VIBRATO_DELAY, "Delay"), (params::TREMOLO, "Tremolo"),
            (params::TREMOLO_SPEED, "Speed"), (params::TREMOLO_ANGLE, "Angle"),
        ], look::MOVES);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_two_operators_stand_on_the_same_place_and_benders_stand_higher() {
        for a in &algorithm::ALL {
            let (at, (columns, rows)) = places(a);
            for n in 0..OPS {
                assert!(at[n].0 >= 0.0 && at[n].0 <= columns - 1.0 && at[n].1 < rows, "{}: {at:?}", a.name);
                assert!((0..n).all(|m| (at[n].0 - at[m].0).abs() >= 0.5 || at[n].1 != at[m].1), "{}: {at:?}", a.name);
            }
            assert!(a.edges.iter().all(|(from, to)| at[*from].1 > at[*to].1), "{}", a.name);
        }
    }
}
