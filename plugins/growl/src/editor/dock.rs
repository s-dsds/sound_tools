//! The dock: a tab for every modulation source that has something to set, chips for the ones that
//! come from the playing, what the shown one is connected to, and its editor.

use super::links;
use super::look::{self, source_color, INK};
use super::wiring::Rest;
use super::{Editor, Tab};
use bass_engine::params;
use bass_engine::Source;
use ui_kit::{Align, Color, Rect, Text, Ui};

const PAD: f32 = 8.0;
const TABS_H: f32 = 26.0;
const GAP: f32 = 3.0;
/// Width of the list of connections.
const LIST_W: f32 = 184.0;

/// The sources without settings, with short names.
const CHIPS: [(Source, &str, &str); 7] = [
    (Source::Velocity, "Vel", "Velocity: how hard the key was hit."),
    (Source::Key, "Key", "Key: which note it is, 0 at C2."),
    (Source::ModWheel, "Wheel", "The modulation wheel."),
    (Source::PitchBend, "Bend", "The pitch wheel."),
    (Source::Pressure, "Press", "Pressure on the key (aftertouch)."),
    (Source::Random, "Rand", "A new random value for each note."),
    (Source::Alternate, "Alt", "Off and on, every other note."),
];
const CHIP_W: f32 = 41.0;

fn width(tab: Tab) -> f32 {
    match tab {
        Tab::Wobble => 84.0,
        Tab::Steps | Tab::Chaos => 68.0,
        Tab::Lfo(_) | Tab::Env(_) => 61.0,
    }
}

/// Where a tab is in the dock.
pub(super) fn tab_rect(dock: Rect, tab: Tab) -> Rect {
    let before: f32 = Tab::ALL.iter().take_while(|t| **t != tab).map(|t| width(*t) + GAP).sum();
    Rect::new(dock.x + PAD + before, dock.y + PAD, width(tab), TABS_H)
}

/// How far a source fills its bar: from, to (0..=1).
fn bar(value: f32, bipolar: bool) -> (f32, f32) {
    if bipolar {
        let v = 0.5 + 0.5 * value.clamp(-1.0, 1.0);
        (v.min(0.5), v.max(0.5))
    } else {
        (0.0, value.clamp(0.0, 1.0))
    }
}

impl Editor {
    pub(super) fn dock(&mut self, ui: &mut Ui, area: Rect) {
        ui.panel(area);
        for (i, tab) in Tab::ALL.into_iter().enumerate() {
            self.dock_tab(ui, tab_rect(area, tab), tab, i);
        }
        let mut chips = area.inset(PAD).take_top(TABS_H);
        let mut chips = chips.take_right(CHIPS.len() as f32 * (CHIP_W + GAP) - GAP);
        for (source, name, hint) in CHIPS {
            let rect = chips.take_left(CHIP_W);
            chips.take_left(GAP);
            self.source_chip(ui, rect, source, name, hint);
        }
        let mut body = area.inset(PAD);
        body.take_top(TABS_H + 8.0);
        let list = body.take_right(LIST_W);
        body.take_right(12.0);
        self.connections(ui, list);
        match self.tab {
            Tab::Wobble => self.lane_view(ui, body),
            Tab::Steps => self.steps_view(ui, body),
            Tab::Lfo(i) => self.curve_view(ui, body, i),
            Tab::Env(i) => self.env_view(ui, body, i),
            Tab::Chaos => self.chaos_view(ui, body),
        }
    }

    /// A bar along the bottom of `rect` with the live value of a source.
    pub(super) fn level_bar(&self, ui: &mut Ui, rect: Rect, source: Source, color: Color) {
        let track = Rect::new(rect.x + 5.0, rect.bottom() - 4.0, rect.w - 10.0, 2.0);
        ui.p.rect(track, ui.theme.well.alpha(0.55));
        if let Some(value) = self.source_now(source) {
            let (from, to) = bar(value, source.bipolar());
            ui.p.rect(Rect::new(track.x + track.w * from, track.y, track.w * (to - from), track.h), color);
        }
    }

    fn dock_tab(&mut self, ui: &mut Ui, rect: Rect, tab: Tab, i: usize) {
        let t = ui.theme;
        let source = tab.source();
        let color = source_color(source);
        let on = self.tab == tab;
        let it = self.drag_source(ui, Ui::id_n(Ui::id("dock-tab"), i), rect, source);
        if it.clicked {
            self.tab = tab;
        }
        let fill = if on { color } else if it.hovered { t.control_hover } else { t.control };
        ui.p.rrect(rect, t.radius, fill);
        look::grip(&mut ui.p, ui_kit::Pos::new(rect.x + 9.0, rect.center().y - 1.0), if on { INK.alpha(0.6) } else { t.text_faint });
        let style = Text { bold: on, ..Text::new(11.5, if on { INK } else { color }) };
        let label = Rect::new(rect.x + 15.0, rect.y - 1.0, rect.w - 18.0, rect.h);
        ui.p.text_in(label, source.name(), style.align(Align::Center));
        self.level_bar(ui, rect, source, if on { INK } else { color });
        self.open_when_resting(ui, rect, Rest::Tab(tab));
        self.hover(ui, rect, &format!("{}: click to edit it, drag it onto any knob to modulate that.", source.name()));
    }

    fn source_chip(&mut self, ui: &mut Ui, rect: Rect, source: Source, name: &str, hint: &str) {
        let t = ui.theme;
        let color = source_color(source);
        let it = self.drag_source(ui, Ui::id_n(Ui::id("source-chip"), source.index()), rect, source);
        ui.p.rrect_stroke(rect, t.radius, 1.0, if it.hovered { color } else { t.border.mix(color, 0.3) });
        let label = Rect::new(rect.x, rect.y - 1.0, rect.w, rect.h);
        ui.p.text_in(label, name, Text::new(10.5, color).align(Align::Center));
        self.level_bar(ui, rect, source, color);
        self.hover(ui, rect, &format!("{hint} Drag it onto any knob to modulate that."));
    }

    /// What the shown source moves.
    fn connections(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        let source = self.tab.source();
        ui.p.vline(area.x - 6.0, area.y, area.bottom(), t.border);
        let mut rest = area;
        rest.take_left(4.0);
        look::heading(ui, rest.take_top(14.0), &format!("{} MOVES", source.name().to_uppercase()));
        rest.take_top(4.0);
        let mine: Vec<usize> = (0..self.doc.slots.len()).filter(|&i| self.doc.slots[i].source == source).collect();
        if mine.is_empty() {
            let mut hint = rest.inset_xy(0.0, 24.0);
            for line in ["Nothing yet.", "Drag its tab onto a knob:", "the cutoff is a good start."] {
                ui.p.text_in(hint.take_top(18.0), line, Text::new(11.5, t.text_faint));
            }
            return;
        }
        const ROW: f32 = 31.0;
        let room = (rest.h / ROW) as usize;
        let shown = if mine.len() > room { room - 1 } else { mine.len() };
        for &i in &mine[..shown] {
            self.connection(ui, rest.take_top(ROW), i);
        }
        if mine.len() > shown {
            let text = format!("and {} more on the Matrix page", mine.len() - shown);
            ui.p.text_in(rest.take_top(20.0), &text, Text::new(11.0, t.text_faint));
        }
    }

    fn connection(&mut self, ui: &mut Ui, row: Rect, i: usize) {
        let t = ui.theme;
        let Some(slot) = self.doc.slots.get(i).cloned() else { return };
        let mut top = Rect::new(row.x, row.y, row.w, 15.0);
        let id = Ui::id_n(Ui::id("connection"), i);
        let delete = top.take_right(16.0);
        let it = ui.interact(Ui::id_n(id, 1), delete);
        look::cross(&mut ui.p, delete.center(), if it.hovered { t.danger } else { t.text_faint });
        self.hover(ui, delete, "Removes this connection.");
        let amount = top.take_right(44.0);
        ui.p.text_in(amount, &links::amount_text(slot.amount), Text::new(10.5, t.text_dim).align(Align::Right));
        let name = params::index_of(&slot.target).map_or(slot.target.as_str(), |p| links::target_name(&params::table()[p]));
        look::text_in(&mut ui.p, top, name, Text::new(11.0, if slot.off { t.text_faint } else { t.text }));
        self.amount_bar(ui, Ui::id_n(id, 2), Rect::new(row.x, row.y + 15.0, row.w - 4.0, 11.0), i, false);
        if it.clicked {
            self.touched = None;
            self.change(|p| {
                if i < p.slots.len() {
                    p.slots.remove(i);
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_and_chips_fit_beside_each_other() {
        let dock = Rect::new(0.0, 0.0, 1016.0, 258.0);
        let rects = Tab::ALL.map(|t| tab_rect(dock, t));
        assert!(rects.windows(2).all(|w| w[0].right() < w[1].x));
        let chips = CHIPS.len() as f32 * (CHIP_W + GAP);
        assert!(rects[9].right() + 8.0 <= dock.right() - PAD - chips, "{}", rects[9].right());
    }

    #[test]
    fn a_source_that_goes_both_ways_fills_its_bar_from_the_middle() {
        assert_eq!(bar(0.25, false), (0.0, 0.25));
        assert_eq!(bar(-1.0, true), (0.0, 0.5));
        assert_eq!(bar(0.5, true), (0.5, 0.75));
        assert_eq!(bar(9.0, false), (0.0, 1.0));
    }
}
