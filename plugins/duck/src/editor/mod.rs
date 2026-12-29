//! The window: both curves large, pulled into shape at their points, over what passed in the last second; below
//! them what starts a duck, and every other number to be dragged.

mod curves;

pub use curves::{Point, POINTS};
use curves::Pull;
use crate::core::Core;
use plugin_kit::Edit;
use std::sync::Arc;
use duck_engine::params::*;
use duck_engine::{presets, Settings, Telemetry, Watch};
use ui_kit::{Align, App, Color, Interaction, MenuItem, MouseCursor, Pos, Rect, Text, Ui};

pub const WIDTH: f32 = 860.0;
pub const HEIGHT: f32 = 560.0;

const MARGIN: f32 = 12.0;
const GAP: f32 = 8.0;
const LINE: f32 = 20.0;

/// A colour for each band, the same wherever it shows, and one for what starts a duck.
const LOW_COLOR: Color = Color::hex(0xffb454);
const HIGH_COLOR: Color = Color::hex(0x5cc8ff);
const WHEN_COLOR: Color = Color::hex(0xb58cff);

/// The parts of the window.
#[derive(Clone, Copy, Debug)]
struct Areas {
    header: Rect,
    curves: Rect,
    /// Trigger, shape, low band, high band.
    cards: [Rect; 4],
    hint: Rect,
}

fn areas(bounds: Rect) -> Areas {
    let mut area = bounds.inset(MARGIN);
    let header = area.take_top(32.0);
    area.take_top(GAP);
    let hint = area.take_bottom(16.0);
    area.take_bottom(6.0);
    let low = area.take_bottom(188.0);
    area.take_bottom(GAP);
    Areas { header, curves: area, cards: [0, 1, 2, 3].map(|i| low.column(i, 4, GAP)), hint }
}

/// How a parameter without a picture is changed.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    /// A number to be dragged sideways.
    Number,
    /// On and off.
    Switch,
    /// One click, the next choice.
    Choice,
}

#[derive(Clone, Copy, Debug)]
struct Place {
    index: usize,
    way: Way,
    rect: Rect,
    label: &'static str,
    color: Color,
}

const fn place(index: usize, way: Way, rect: Rect, label: &'static str, color: Color) -> Place {
    Place { index, way, rect, label, color }
}

/// Where the bar of a number begins (0..=1): at the value that does nothing, if that lies inside its range.
fn rest(index: usize) -> f32 {
    let spec = &PARAMS[index].spec;
    if spec.min < 0.0 && spec.max > 0.0 {
        spec.to_normalized(0.0)
    } else {
        0.0
    }
}

/// The titles of the cards.
const TITLES: [(&str, Color); 4] = [("TRIGGER", WHEN_COLOR), ("SHAPE", WHEN_COLOR), ("LOW BAND", LOW_COLOR), ("HIGH BAND", HIGH_COLOR)];

/// Every parameter as a control, card by card.
fn places(a: &Areas) -> Vec<Place> {
    let mut all = Vec::new();
    let mut card = |k: usize, rows: &[(usize, Way, &'static str)]| {
        let mut r = a.cards[k].inset(8.0);
        r.take_top(15.0);
        for &(index, way, label) in rows {
            all.push(place(index, way, r.take_top(LINE - 1.0), label, TITLES[k].1));
            r.take_top(1.0);
        }
    };
    use Way::{Choice, Number, Switch};
    card(0, &[
        (TRIGGER, Choice, "By"), (EVERY, Choice, "Every"), (SHIFT, Number, "Beat Shift"), (THRESHOLD, Number, "Threshold"),
        (LISTEN_LOW, Number, "Listen Low"), (LISTEN_HIGH, Number, "Listen High"), (WAIT, Number, "Wait"), (BY_LEVEL, Number, "By Level"),
    ]);
    card(1, &[(SPLIT_ON, Switch, "Two Bands"), (SPLIT, Number, "Split"), (FALL, Number, "Fall"), (LENGTHS, Choice, "In"), (MIX, Number, "Mix")]);
    for (k, b) in BANDS.iter().enumerate() {
        card(2 + k, &[
            (b.depth, Number, "Depth"), (b.stay, Number, "Stay"), (b.back, Number, "Back"), (b.bend, Number, "Bend"),
            (b.stay_beats, Number, "Stay in Beats"), (b.back_beats, Number, "Back in Beats"),
        ]);
    }
    all
}

pub struct Editor {
    core: Arc<Core>,
    telemetry: Telemetry,
    settings: Settings,
    watch: Option<Arc<Watch>>,
    /// The point of a curve that is being pulled at.
    pull: Option<Pull>,
    /// Where the parameter of a drag stood when it began (0..=1).
    grab: f64,
    hint: String,
    drawn: (u64, u64, Settings),
}

impl Editor {
    pub fn new(core: Arc<Core>) -> Self {
        let settings = core.settings();
        Self {
            core,
            telemetry: Telemetry::default(),
            settings,
            watch: None,
            pull: None,
            grab: 0.0,
            hint: String::new(),
            drawn: (u64::MAX, 0, settings),
        }
    }

    fn now(&self) -> (u64, u64, Settings) {
        let past = self.watch.as_ref().map_or(0, |w| w.past());
        (self.core.revision(), past, self.core.settings())
    }

    fn refresh(&mut self) {
        if self.core.revision() != self.drawn.0 {
            self.watch = self.core.watch();
        }
        self.drawn = self.now();
        self.settings = self.drawn.2;
        self.telemetry = self.core.telemetry.load();
    }

    fn hover(&mut self, ui: &Ui, rect: Rect, hint: &str) {
        if ui.input.mouse_in && rect.contains(ui.input.mouse) && !ui.is_dragging() {
            hint.clone_into(&mut self.hint);
        }
    }

    /// The hint of a parameter with its name and value.
    fn tell(&mut self, index: usize) {
        let spec = &PARAMS[index].spec;
        self.hint = format!("{}: {}.  {}", spec.name, self.core.params.def(index).text(self.core.params.get(index)), spec.hint);
    }

    /// Drags a parameter sideways; `span` moves it through its whole range. A double click takes it back to where
    /// it is by default.
    fn drag(&mut self, ui: &mut Ui, id: u64, rect: Rect, index: usize, span: f32) -> Interaction {
        let it = ui.interact(id, rect);
        if it.pressed {
            self.grab = self.core.params.normalized(index);
            self.core.param_edit(index, Edit::Begin);
            if it.double {
                self.core.param_edit(index, Edit::Value(self.core.params.def(index).default));
            }
        } else if it.held && it.delta.x != 0.0 {
            let fine = if ui.input.shift { 0.2 } else { 1.0 };
            self.grab += f64::from(it.delta.x / span * fine);
            self.core.param_edit(index, Edit::Value(self.core.params.def(index).from_normalized(self.grab)));
        }
        if it.released {
            self.core.param_edit(index, Edit::End);
        }
        it
    }

    /// The wheel over something nudges a parameter.
    fn wheel(&self, ui: &Ui, over: bool, index: usize) {
        let turn = ui.input.wheel.y;
        if over && turn != 0.0 {
            let to = self.core.params.normalized(index) + f64::from(turn) * if ui.input.shift { 0.005 } else { 0.03 };
            self.core.param_set(index, self.core.params.def(index).from_normalized(to));
        }
    }

    fn control(&mut self, ui: &mut Ui, p: &Place) {
        let t = ui.theme;
        let id = Ui::id_n(Ui::id("param"), p.index);
        let value = self.core.params.get(p.index);
        match p.way {
            Way::Number => {
                let it = self.drag(ui, id, p.rect, p.index, 220.0);
                self.wheel(ui, it.hovered && !it.held, p.index);
                let lit = it.hovered || it.held;
                ui.p.rrect(p.rect, 5.0, if lit { t.control } else { t.well });
                let whole = p.rect.inset_xy(1.0, 1.0);
                let (from, to) = (rest(p.index), self.core.params.normalized(p.index) as f32);
                let bar = Rect::new(whole.x + whole.w * from.min(to), whole.y, whole.w * (to - from).abs(), whole.h);
                ui.p.rrect(bar, 4.0_f32.min(0.5 * bar.w), p.color.alpha(if lit { 0.34 } else { 0.22 }));
                if from > 0.0 {
                    ui.p.vline(whole.x + whole.w * from, whole.y + 3.0, whole.bottom() - 3.0, p.color.alpha(0.55));
                }
                let inner = p.rect.inset_xy(7.0, 0.0);
                ui.p.text_in(inner, p.label, Text::new(t.font_small, t.text_dim));
                let text = self.core.params.def(p.index).text(self.core.params.get(p.index));
                ui.p.text_in(inner, &text, Text::new(t.font_small, t.text).align(Align::Right));
                if lit {
                    ui.set_cursor(MouseCursor::EwResize);
                }
            }
            Way::Switch => {
                if ui.button_ex(id, p.rect, p.label, value >= 0.5, p.color) {
                    self.core.param_set(p.index, if value >= 0.5 { 0.0 } else { 1.0 });
                }
            }
            Way::Choice => {
                let text = PARAMS[p.index].spec.text(value as f32);
                let label = if p.label.is_empty() { text } else { format!("{} {text}", p.label) };
                if ui.button(id, p.rect, &label) {
                    let last = PARAMS[p.index].spec.max as f64;
                    self.core.param_set(p.index, if value >= last { 0.0 } else { value + 1.0 });
                }
            }
        }
        if ui.hovers(p.rect) {
            self.tell(p.index);
        }
    }

    fn header(&mut self, ui: &mut Ui, mut rect: Rect) {
        let t = ui.theme;
        ui.p.text_in(rect.take_left(64.0), "DUCK", Text::new(t.font_large, t.text).bold());
        let step = |by: isize, name: &str| {
            let all = presets();
            let at = all.iter().position(|p| p.name == name).map_or(0, |i| (i as isize + by).rem_euclid(all.len() as isize));
            &all[at as usize]
        };
        let (name, same) = self.core.preset();
        if ui.button(Ui::id("before"), rect.take_left(26.0).centered(26.0, 26.0), "\u{2039}") {
            self.core.load_preset(step(-1, &name));
        }
        rect.take_left(4.0);
        let button = rect.take_left(250.0).centered(250.0, 26.0);
        let id = Ui::id("presets");
        if ui.button(id, button, &if same { name.clone() } else { format!("{name} *") }) {
            ui.open_menu_tree(id, button, preset_menu());
        }
        if let Some(path) = ui.menu_tree_result(id) {
            if let Some(p) = picked(&path) {
                self.core.load_preset(p);
            }
        }
        rect.take_left(4.0);
        if ui.button(Ui::id("after"), rect.take_left(26.0).centered(26.0, 26.0), "\u{203a}") {
            self.core.load_preset(step(1, &name));
        }
        self.hover(ui, button, "Ready-made settings, by what they are for. A star: something has been changed since.");

        // What passes, and what the bands are multiplied with.
        let m = self.telemetry;
        let gains = [("LOW", m.gains[0], LOW_COLOR), ("HIGH", m.gains[1], HIGH_COLOR)];
        let levels = [("OUT", m.out_peak, t.accent2), ("IN", m.in_peak, t.accent2), ("KEY", m.key_peak, t.text_dim)];
        for (label, value, color) in gains.into_iter().rev().chain(levels) {
            let mut meter = rect.take_right(74.0);
            rect.take_right(6.0);
            let whole = meter;
            ui.p.text_in(meter.take_left(34.0), label, Text::new(t.font_small, t.text_faint).bold());
            let bar = Rect::new(meter.x, meter.y + 12.0, meter.w, 8.0);
            ui.p.rrect(bar, 3.0, t.well);
            let is_gain = label == "LOW" || label == "HIGH";
            let db = 20.0 * value.max(1e-6).log10();
            let full = if is_gain { value } else { (db + 60.0) / 60.0 }.clamp(0.0, 1.0);
            if full > 0.0 {
                ui.p.rrect(Rect::new(bar.x, bar.y, bar.w * full, bar.h), 3.0, if !is_gain && db > 0.0 { t.danger } else { color });
            }
            self.hover(ui, whole, match label {
                "KEY" => "What comes in at the Key input: peaks from -60 to 0 dB. Empty: there is no cable. Notes need none.",
                "IN" | "OUT" => "Peaks from -60 to 0 dB.",
                _ => "How far the band is open now.",
            });
        }
    }
}

/// The groups of presets with what is in them.
fn groups() -> Vec<(&'static str, Vec<&'static duck_engine::Preset>)> {
    let mut groups: Vec<(&'static str, Vec<_>)> = Vec::new();
    for p in presets() {
        match groups.last_mut() {
            Some((group, list)) if *group == p.group => list.push(p),
            _ => groups.push((p.group, vec![p])),
        }
    }
    groups
}

fn preset_menu() -> Vec<MenuItem> {
    let rows = |list: Vec<&duck_engine::Preset>| list.iter().map(|p| MenuItem::new(p.name)).collect();
    groups().into_iter().map(|(group, list)| MenuItem::submenu(group, rows(list))).collect()
}

fn picked(path: &[usize]) -> Option<&'static duck_engine::Preset> {
    let [group, row] = path else { return None };
    groups().get(*group)?.1.get(*row).copied()
}

impl App for Editor {
    fn poll(&mut self) -> bool {
        self.now() != self.drawn || self.core.telemetry.load() != self.telemetry
    }

    fn frame(&mut self, ui: &mut Ui) {
        self.refresh();
        self.hint.clear();
        let a = areas(ui.bounds);
        let t = ui.theme;
        self.header(ui, a.header);
        self.curves(ui, a.curves);
        for (card, (title, color)) in a.cards.into_iter().zip(TITLES) {
            ui.panel(card);
            ui.p.text_in(Rect::new(card.x + 9.0, card.y + 6.0, card.w, 13.0), title, Text::new(t.font_small, color).bold());
        }
        for p in places(&a) {
            self.control(ui, &p);
        }
        let hint = if self.hint.is_empty() { "Pull at the points of the curves. A double click goes back." } else { &self.hint };
        ui.p.text_in(a.hint, hint, Text::new(t.font_small, t.text_faint));
    }
}

/// Where a point of a band's curve stands in the window.
pub fn point_at(settings: &Settings, band: usize, point: Point) -> Pos {
    let rect = areas(Rect::new(0.0, 0.0, WIDTH, HEIGHT)).curves.inset_xy(8.0, 1.0);
    curves::Scale::new(rect, settings, 120.0).point(settings, band, point)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_parameter_has_a_place_and_no_two_overlap() {
        let a = areas(Rect::new(0.0, 0.0, WIDTH, HEIGHT));
        let all = places(&a);
        for (i, p) in all.iter().enumerate() {
            let r = p.rect;
            assert!(a.cards.iter().any(|c| r.x > c.x && r.right() < c.right() && r.y > c.y && r.bottom() < c.bottom()), "{p:?}");
            for q in &all[..i] {
                let both = r.intersect(&q.rect);
                assert!(p.index != q.index && both.w * both.h <= 0.0, "{p:?} over {q:?}");
            }
        }
        assert_eq!(all.len(), COUNT);
        assert!(a.curves.h > 250.0);
    }

    #[test]
    fn the_menu_finds_every_preset() {
        let menu = preset_menu();
        let mut count = 0;
        for (g, group) in groups().iter().enumerate() {
            for (r, p) in group.1.iter().enumerate() {
                assert_eq!(picked(&[g, r]).map(|p| p.name), Some(p.name));
                count += 1;
            }
        }
        assert_eq!((count, menu.len()), (presets().len(), groups().len()));
        assert!(picked(&[99, 0]).is_none() && picked(&[0]).is_none());
    }
}
