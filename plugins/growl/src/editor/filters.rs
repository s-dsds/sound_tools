//! The two filters: what they let through, drawn live, and their knobs.

use super::look;
use super::response::{self, Shape};
use super::Editor;
use bass_engine::params::{filter, voice, FILTER, VOICE};
use plugin_kit::Edit;
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};

/// Width of the filters' column on the sound page.
pub(super) const WIDTH: f32 = 372.0;
const GAP: f32 = 8.0;
const ROUTING_H: f32 = 28.0;
/// The range of the drawing, in dB.
const RANGE: (f32, f32) = (-42.0, 24.0);
const KNOBS: [(usize, &str); 7] = [
    (filter::CUTOFF, "Cutoff"),
    (filter::RESO, "Reso"),
    (filter::DRIVE, "Drive"),
    (filter::MORPH, "Morph"),
    (filter::KEY, "Key"),
    (filter::MIX, "Mix"),
    (filter::LEVEL, "Level"),
];

pub(super) struct Card {
    area: Rect,
    curve: Rect,
    knobs: Rect,
}

impl Card {
    pub fn knob(&self, i: usize) -> Rect {
        self.knobs.column(i, KNOBS.len(), 0.0)
    }
}

pub(super) struct Layout {
    pub cards: [Card; filter::COPIES],
    routing: Rect,
}

/// Where the filters are on the sound page `page`.
pub(super) fn layout(page: Rect) -> Layout {
    let mut column = page;
    let mut column = column.take_right(WIDTH);
    let routing = column.take_bottom(ROUTING_H);
    column.take_bottom(GAP);
    let cards = std::array::from_fn(|i| {
        let area = column.row(i, filter::COPIES, GAP);
        let mut inner = area.inset(9.0);
        inner.take_top(27.0);
        let knobs = inner.take_bottom(58.0);
        inner.take_bottom(5.0);
        Card { area, curve: inner, knobs }
    });
    Layout { cards, routing }
}

/// A response curve in `rect`; `db` gives the loudness of a frequency.
pub(super) fn response_line(rect: Rect, (low, high): (f32, f32), db: impl Fn(f32) -> f32) -> Vec<Pos> {
    let n = (rect.w / 2.0).clamp(24.0, 200.0) as usize;
    let levels: Vec<f32> = (0..=n).map(|i| (db(response::hz(i as f32 / n as f32)) - low) / (high - low)).collect();
    look::trace(rect, &levels)
}

/// Faint lines at 100 Hz, 1 kHz and 10 kHz.
pub(super) fn decades(ui: &mut Ui, rect: Rect) {
    for hz in [100.0, 1000.0, 10_000.0] {
        ui.p.vline(rect.x + rect.w * response::place(hz), rect.y, rect.bottom(), ui.theme.border.alpha(0.7));
    }
}

impl Editor {
    pub(super) fn filters(&mut self, ui: &mut Ui, page: Rect) {
        let layout = layout(page);
        for (i, card) in layout.cards.iter().enumerate() {
            self.filter_card(ui, card, i);
        }
        self.routing(ui, layout.routing);
    }

    fn filter_card(&mut self, ui: &mut Ui, card: &Card, i: usize) {
        let first = FILTER.at(i, 0);
        let (mut head, _) = self.card(ui, card.area, first + filter::ON, &format!("FILTER {}", i + 1));
        self.choice(ui, first + filter::KIND, head.take_right(124.0).inset_xy(0.0, 1.0));
        self.filter_view(ui, card.curve, first);
        for (k, (offset, label)) in KNOBS.iter().enumerate() {
            self.knob(ui, first + offset, card.knob(k), label);
        }
        self.veil(ui, card.area, first + filter::ON);
    }

    /// Settings of the filter whose parameters start at `first`, as they are now.
    fn filter_shape(&self, first: usize, at: impl Fn(usize) -> f32) -> Shape {
        let value = |offset: usize| bass_engine::params::table()[first + offset].spec.from_normalized(at(first + offset));
        Shape {
            kind: self.core.params.get(first + filter::KIND) as usize,
            cutoff: value(filter::CUTOFF),
            reso: value(filter::RESO),
            morph: value(filter::MORPH),
            mix: value(filter::MIX),
        }
    }

    /// The curve: drag it sideways for the cutoff, up and down for the resonance.
    fn filter_view(&mut self, ui: &mut Ui, area: Rect, first: usize) {
        let (cutoff, reso) = (first + filter::CUTOFF, first + filter::RESO);
        ui.well(area);
        let it = ui.interact(Ui::id_n(Ui::id("filter-view"), first), area);
        if it.pressed {
            self.grab(cutoff);
            self.grab(reso);
        }
        if it.held && !it.pressed {
            let fine = if ui.input.shift { 0.1 } else { 1.0 };
            for (index, by) in [(cutoff, it.delta.x / area.w), (reso, -it.delta.y / 120.0)] {
                if by != 0.0 {
                    let to = (self.core.params.normalized(index) + f64::from(by * fine)).clamp(0.0, 1.0);
                    self.core.param_edit(index, Edit::Value(self.core.params.def(index).from_normalized(to)));
                }
            }
        }
        if it.released {
            self.let_go();
        }
        if it.hovered || it.held {
            ui.set_cursor(MouseCursor::Move);
        }
        let inner = area.inset(3.0);
        decades(ui, inner);
        let zero = inner.bottom() - inner.h * (0.0 - RANGE.0) / (RANGE.1 - RANGE.0);
        ui.p.hline(inner.x, inner.right(), zero, ui.theme.border.alpha(0.7));

        let set = self.filter_shape(first, |i| self.core.params.normalized(i) as f32);
        let now = self.filter_shape(first, |i| self.live(i));
        let moved = [filter::CUTOFF, filter::RESO, filter::MORPH, filter::MIX].iter().any(|o| !self.links[first + o].is_empty());
        let accent = ui.theme.accent;
        if moved && self.playing {
            let line = response_line(inner, RANGE, |hz| response::filter_db(&set, hz));
            ui.p.polyline(&line, 1.2, ui.theme.text_faint.alpha(0.6));
        }
        let line = response_line(inner, RANGE, |hz| response::filter_db(&now, hz));
        look::fill_to(&mut ui.p, &line, inner.bottom(), (inner.y, inner.bottom()), accent.alpha(0.42));
        look::glow_line(&mut ui.p, &line, 1.8, accent.mix(Color::WHITE, 0.35));
        let shown = self.core.params.def(cutoff).text(f64::from(now.cutoff));
        let style = Text::new(10.0, ui.theme.text_dim).align(Align::Right);
        ui.p.text_in(Rect::new(inner.x, inner.y + 1.0, inner.w - 5.0, 12.0), &shown, style);
        if it.held {
            let def = self.core.params.def(reso);
            self.hint = format!("Cutoff {shown}  \u{b7}  Resonance {}", def.text(self.core.params.get(reso)));
        } else {
            self.hover(ui, area, "Drag sideways for the cutoff, up and down for the resonance. Drop a wobble on the Cutoff knob below.");
        }
    }

    /// Side by side, or one into the other.
    fn routing(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        ui.panel(area);
        let mut row = area.inset_xy(10.0, 0.0);
        let series = self.live(VOICE.at(0, voice::ROUTING));
        let style = Text::new(11.0, t.text_dim);
        ui.p.text_in(row.take_left(74.0), "Side by side", style.with_color(t.text.mix(t.text_faint, series)));
        ui.p.text_in(row.take_right(56.0), "1 into 2", style.align(Align::Right).with_color(t.text_faint.mix(t.text, series)));
        self.slider(ui, VOICE.at(0, voice::ROUTING), row.inset_xy(4.0, 4.0));
    }
}

/// `Text` in another colour.
trait WithColor {
    fn with_color(self, color: Color) -> Self;
}
impl WithColor for Text {
    fn with_color(self, color: Color) -> Self {
        Text { color, ..self }
    }
}
