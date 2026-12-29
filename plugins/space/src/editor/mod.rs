//! The window: the space as a picture over time. First reflections as single lines, left up and right down, then
//! the tail in three layers: lows, middles and highs, each as long as it rings. It is pulled longer or shorter
//! where it lies, and the silence before it at its left edge. Everything else is a number under it.

mod picture;

use crate::core::Core;
use dsp_kit::spec::Shape;
use plugin_kit::Edit;
use space_engine::params::*;
use space_engine::{presets, Settings, Telemetry};
use std::sync::Arc;
use ui_kit::{Align, App, Color, Interaction, MenuItem, MouseCursor, Pos, Rect, Text, Ui};

pub const WIDTH: f32 = 860.0;
pub const HEIGHT: f32 = 560.0;

const MARGIN: f32 = 12.0;
const GAP: f32 = 8.0;
const ROW: f32 = 24.0;

/// A colour for each section, the same wherever it shows.
const SPACE: Color = Color::hex(0x5cc8ff);
const LOWS: Color = Color::hex(0xff8f5a);
const HIGHS: Color = Color::hex(0xb58cff);
const NEAR: Color = Color::hex(0xffd27a);
const GATE: Color = Color::hex(0xff5f7a);
const OUT: Color = Color::hex(0x6fe0a0);

/// The parts of the window.
#[derive(Clone, Copy, Debug)]
struct Areas {
    header: Rect,
    kinds: Rect,
    picture: Rect,
    cards: [Rect; 5],
    hint: Rect,
}

fn areas(bounds: Rect) -> Areas {
    let mut area = bounds.inset(MARGIN);
    let header = area.take_top(32.0);
    area.take_top(GAP);
    let hint = area.take_bottom(16.0);
    area.take_bottom(6.0);
    let mut low = area.take_bottom(16.0 + 20.0 + 5.0 * ROW);
    area.take_bottom(GAP);
    let kinds = area.take_top(40.0);
    area.take_top(GAP);
    let w = (low.w - 4.0 * GAP) / 5.0;
    let cards = std::array::from_fn(|_| {
        let card = low.take_left(w);
        low.take_left(GAP);
        card
    });
    Areas { header, kinds, picture: area, cards, hint }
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
    match index {
        space_engine::params::WIDTH | LOW_DECAY => spec.to_normalized(1.0),
        HIGH_CUT | HIGH_DECAY => 1.0,
        EARLY | LATE => spec.to_normalized(0.0),
        _ => 0.0,
    }
}

/// The cards under the picture: name, colour, and what stands in them.
type Card = (&'static str, Color, &'static [(usize, &'static str)]);
const CARDS: [Card; 5] = [
    ("Space", SPACE, &[(DECAY, "Decay"), (SIZE, "Size"), (PRE, "Pre-delay"), (PRE_SYNC, "Pre Sync")]),
    ("Lows", LOWS, &[(LOW_DECAY, "Low Decay"), (LOW_AT, "Low At"), (LOW_CUT, "Low Cut")]),
    ("Highs", HIGHS, &[(HIGH_DECAY, "High Decay"), (HIGH_AT, "High At"), (HIGH_CUT, "High Cut")]),
    ("Balance", NEAR, &[(EARLY, "Early"), (LATE, "Late"), (MOVEMENT, "Movement"), (space_engine::params::WIDTH, "Width")]),
    ("Gate and Output", OUT, &[(GATE_ON, "Gate"), (GATE_TIME, "Gate Time"), (GATE_FALL, "Gate Fall"), (DUCK, "Duck"), (MIX, "Mix")]),
];

/// Everything that is not dragged in the picture, except the four kinds.
fn places(a: &Areas) -> Vec<Place> {
    let mut all = Vec::new();
    for (area, (_, color, list)) in a.cards.iter().zip(CARDS) {
        let mut r = area.inset(8.0);
        r.take_top(20.0);
        for (index, label) in list {
            let way = match PARAMS[*index].spec.shape {
                Shape::Toggle => Way::Switch,
                Shape::Choice(_) => Way::Choice,
                _ => Way::Number,
            };
            let color = if (GATE_ON..=GATE_FALL).contains(index) { GATE } else { color };
            all.push(place(*index, way, r.take_top(ROW).inset_xy(0.0, 1.5), label, color));
        }
    }
    all
}

pub struct Editor {
    core: Arc<Core>,
    telemetry: Telemetry,
    settings: Settings,
    bpm: f64,
    /// Seconds from left to right, kept while something is pulled.
    span: f64,
    /// Where the parameters of a drag stood when it began (0..=1).
    grab: [f64; 2],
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
            bpm: 120.0,
            span: 1.0,
            grab: [0.0; 2],
            hint: String::new(),
            drawn: (u64::MAX, 0, settings),
        }
    }

    fn now(&self) -> (u64, u64, Settings) {
        (self.core.revision(), self.core.transport.bpm().to_bits(), self.core.settings())
    }

    fn refresh(&mut self) {
        self.drawn = self.now();
        self.settings = self.drawn.2;
        self.bpm = self.core.transport.bpm();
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

    /// Drags up to two parameters over `rect`: each is given with the distance that moves it through its whole
    /// range, sideways and upwards. A double click takes them back to where they are by default.
    fn drag(&mut self, ui: &mut Ui, id: u64, rect: Rect, across: Option<(usize, f32)>, up: Option<(usize, f32)>) -> Interaction {
        let it = ui.interact(id, rect);
        let both = [across, up];
        if it.pressed {
            for (grab, way) in self.grab.iter_mut().zip(both) {
                if let Some((index, _)) = way {
                    *grab = self.core.params.normalized(index);
                    self.core.param_edit(index, Edit::Begin);
                    if it.double {
                        self.core.param_edit(index, Edit::Value(self.core.params.def(index).default));
                    }
                }
            }
        } else if it.held && !(it.delta.x == 0.0 && it.delta.y == 0.0) {
            let fine = if ui.input.shift { 0.2 } else { 1.0 };
            for (k, way) in both.into_iter().enumerate() {
                if let Some((index, span)) = way {
                    let moved = if k == 0 { it.delta.x } else { -it.delta.y };
                    // Counted on its own, so that Shift may be pressed on the way.
                    self.grab[k] += f64::from(moved / span * fine);
                    let to = self.core.params.def(index).from_normalized(self.grab[k]);
                    self.core.param_edit(index, Edit::Value(to));
                }
            }
        }
        if it.released {
            both.into_iter().flatten().for_each(|(index, _)| self.core.param_edit(index, Edit::End));
        }
        if let Some((index, _)) = across.or(up).filter(|_| it.hovered || it.held) {
            self.tell(index);
            if let (Some(_), Some((other, _))) = (across, up) {
                let def = self.core.params.def(other);
                let more = format!("   {}: {}", def.name, def.text(self.core.params.get(other)));
                self.hint.push_str(&more);
            }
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
                let it = self.drag(ui, id, p.rect, Some((p.index, 220.0)), None);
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
        ui.p.text_in(rect.take_left(78.0), "SPACE", Text::new(t.font_large, t.text).bold());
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

        // What goes in, what the space gives, and what gate and duck hold back of it.
        let m = self.telemetry;
        let held = if m.gate <= 0.0 { -60.0 } else { space_engine::db(f64::from(m.gate)) as f32 + m.duck };
        for (label, level, color) in [("SPACE", m.wet, SPACE), ("IN", m.input, OUT)] {
            let mut meter = rect.take_right(142.0);
            rect.take_right(12.0);
            let whole = meter;
            ui.p.text_in(meter.take_left(44.0), label, Text::new(t.font_small, t.text_faint).bold());
            let bar = Rect::new(meter.x, meter.y + 13.0, meter.w, 6.0);
            ui.p.rrect(bar, 3.0, t.well);
            let db = space_engine::db(f64::from(level)) as f32;
            let full = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
            if full > 0.0 {
                ui.p.rrect(Rect::new(bar.x, bar.y, bar.w * full, bar.h), 3.0, if db > 0.0 { t.danger } else { color });
            }
            self.hover(ui, whole, "Peaks from -60 to 0 dB: the sound that comes in, and the space alone, before Mix.");
        }
        let text = if held < -0.05 { format!("held {held:.0} dB") } else { String::new() };
        ui.p.text_in(rect.take_right(90.0), &text, Text::new(t.font_small, GATE).align(Align::Right));
    }

    /// The four kinds, large.
    fn kinds(&mut self, ui: &mut Ui, rect: Rect) {
        let now = self.settings.choice(TYPE);
        for (i, name) in KINDS.iter().enumerate() {
            let r = rect.column(i, KINDS.len(), GAP);
            if ui.button_ex(Ui::id_n(Ui::id("kind"), i), r, name, i == now, SPACE) {
                self.core.param_set(TYPE, i as f64);
            }
            if ui.hovers(r) {
                self.tell(TYPE);
            }
        }
    }
}

/// The groups of presets with what is in them.
fn groups() -> Vec<(&'static str, Vec<&'static space_engine::Preset>)> {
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
    let rows = |list: Vec<&space_engine::Preset>| list.iter().map(|p| MenuItem::new(p.name)).collect();
    groups().into_iter().map(|(group, list)| MenuItem::submenu(group, rows(list))).collect()
}

fn picked(path: &[usize]) -> Option<&'static space_engine::Preset> {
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
        self.kinds(ui, a.kinds);
        self.picture(ui, a.picture);
        for (card, (name, color, _)) in a.cards.iter().zip(CARDS) {
            ui.panel(*card);
            let mut r = card.inset(8.0);
            ui.p.text_in(r.take_top(16.0), name, Text::new(t.font_small, color).bold());
        }
        for p in places(&a) {
            self.control(ui, &p);
        }
        let idle = "Drag the numbers and the picture. Shift is finer, a double click goes back.";
        let hint = if self.hint.is_empty() { idle } else { &self.hint };
        ui.p.text_in(a.hint, hint, Text::new(t.font_small, t.text_faint));
    }
}

/// Where one pulls the tail (0) or the silence before it (1), for tests.
pub fn grip(settings: &Settings, which: usize) -> Pos {
    picture::grip(areas(Rect::new(0.0, 0.0, WIDTH, HEIGHT)).picture, settings, which)
}

/// The middle of the button of a kind, for tests.
pub fn kind_button(kind: usize) -> Pos {
    areas(Rect::new(0.0, 0.0, WIDTH, HEIGHT)).kinds.column(kind, KINDS.len(), GAP).center()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_parameter_has_a_place_and_no_two_overlap() {
        let a = areas(Rect::new(0.0, 0.0, WIDTH, HEIGHT));
        let all = places(&a);
        let mut seen = [false; COUNT];
        // The kind has its large buttons.
        seen[TYPE] = true;
        for (i, p) in all.iter().enumerate() {
            seen[p.index] = true;
            let r = p.rect;
            assert!(r.w > 100.0 && r.x >= MARGIN && r.right() <= WIDTH - MARGIN + 0.1 && r.bottom() <= a.hint.y, "{p:?}");
            for q in &all[..i] {
                let both = r.intersect(&q.rect);
                assert!(both.w * both.h <= 0.0, "{p:?} over {q:?}");
            }
        }
        for (i, seen) in seen.iter().enumerate() {
            assert!(seen, "{} has no place", PARAMS[i].spec.name);
        }
        assert!(a.picture.h > 180.0, "{:?}", a.picture);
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
