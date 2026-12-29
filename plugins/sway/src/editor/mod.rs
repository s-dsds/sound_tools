//! The window: the kinds as large buttons, one moving picture for each, four large knobs beside it, and everything
//! else as numbers below. The picture can be pulled: upwards for more depth, sideways for what matters most to the kind.

mod picture;

use crate::core::Core;
use dsp_kit::spec::Shape;
use plugin_kit::Edit;
use std::sync::Arc;
use sway_engine::params::*;
use sway_engine::{presets, Settings, Telemetry};
use ui_kit::{Align, App, Color, Interaction, KnobStyle, MenuItem, MouseCursor, Pos, Rect, Text, Ui};

pub const WIDTH: f32 = 860.0;
pub const HEIGHT: f32 = 520.0;

const MARGIN: f32 = 12.0;
const GAP: f32 = 8.0;
const ROW: f32 = 24.0;

/// A colour for each section, and for each side of the sound, the same wherever it shows.
const MOVE: Color = Color::hex(0x5cc8ff);
const SHAPE: Color = Color::hex(0xb58cff);
const TURN: Color = Color::hex(0xff8f5a);
const PLACE: Color = Color::hex(0xffd27a);
const OUT: Color = Color::hex(0x6fe0a0);
const SIDES: [Color; 2] = [Color::hex(0x5cc8ff), Color::hex(0xff9f6a)];

/// The parts of the window.
#[derive(Clone, Copy, Debug)]
struct Areas {
    header: Rect,
    kinds: Rect,
    picture: Rect,
    knobs: Rect,
    cards: [Rect; 4],
    hint: Rect,
}

fn areas(bounds: Rect) -> Areas {
    let mut area = bounds.inset(MARGIN);
    let header = area.take_top(32.0);
    area.take_top(GAP);
    let hint = area.take_bottom(16.0);
    area.take_bottom(6.0);
    let mut low = area.take_bottom(16.0 + 20.0 + 2.0 * ROW);
    area.take_bottom(GAP);
    let kinds = area.take_top(40.0);
    area.take_top(GAP);
    let knobs = area.take_right(220.0);
    area.take_right(GAP);
    let w = (low.w - 3.0 * GAP) / 4.0;
    let cards = std::array::from_fn(|_| {
        let card = low.take_left(w);
        low.take_left(GAP);
        card
    });
    Areas { header, kinds, picture: area, knobs, cards, hint }
}

/// How a parameter is changed.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    /// Large, to be dragged up and down.
    Knob,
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
    color: Color,
}

/// Where the bar of a number begins (0..=1): at the value that does nothing, if that lies inside its range.
fn rest(index: usize) -> f32 {
    match index {
        TONE => 1.0,
        FEEDBACK | OUTPUT => PARAMS[index].spec.to_normalized(0.0),
        _ => 0.0,
    }
}

const KNOBS: [(usize, Color); 4] = [(RATE, MOVE), (DEPTH, MOVE), (sway_engine::params::WIDTH, PLACE), (MIX, OUT)];
/// The cards under the picture: name, colour, and what stands in them.
type Card = (&'static str, Color, &'static [usize]);
const CARDS: [Card; 4] = [
    ("Speed", MOVE, &[SYNC, ROTOR_SPEED]),
    ("Sweep", SHAPE, &[MIDDLE, FEEDBACK]),
    ("Phaser, Flanger", TURN, &[STAGES, THROUGH_ZERO]),
    ("Tone", PLACE, &[TONE, LOW_KEEP]),
];

/// Everything that is a control, except the kinds.
fn places(a: &Areas) -> Vec<Place> {
    let mut inner = a.knobs.inset(10.0);
    let level = inner.take_bottom(ROW).inset_xy(0.0, 1.5);
    inner.take_bottom(6.0);
    let (w, h) = (0.5 * inner.w, 0.5 * inner.h);
    let mut all: Vec<Place> = KNOBS
        .into_iter()
        .enumerate()
        .map(|(i, (index, color))| {
            let rect = Rect::new(inner.x + w * (i % 2) as f32, inner.y + h * (i / 2) as f32, w, h).inset(4.0);
            Place { index, way: Way::Knob, rect, color }
        })
        .collect();
    all.push(Place { index: OUTPUT, way: Way::Number, rect: level, color: OUT });
    for (area, (_, color, list)) in a.cards.iter().zip(CARDS) {
        let mut r = area.inset(8.0);
        r.take_top(20.0);
        for index in list {
            let way = match PARAMS[*index].spec.shape {
                Shape::Toggle => Way::Switch,
                Shape::Choice(_) => Way::Choice,
                _ => Way::Number,
            };
            all.push(Place { index: *index, way, rect: r.take_top(ROW).inset_xy(0.0, 1.5), color });
        }
    }
    all
}

/// Whether a parameter does anything now.
fn used(s: &Settings, index: usize) -> bool {
    let kind = s.choice(KIND);
    match index {
        RATE => kind != ROTOR && s.choice(SYNC) == 0,
        SYNC => kind != ROTOR,
        ROTOR_SPEED => kind == ROTOR,
        FEEDBACK => kind == PHASER || kind == FLANGER,
        MIDDLE => kind == PHASER || kind == FLANGER && !s.on(THROUGH_ZERO),
        STAGES => kind == PHASER,
        THROUGH_ZERO => kind == FLANGER,
        _ => true,
    }
}

pub struct Editor {
    core: Arc<Core>,
    telemetry: Telemetry,
    settings: Settings,
    /// Where the parameters of a drag stood when it began (0..=1).
    grab: [f64; 2],
    hint: String,
    drawn: (u64, Settings),
}

impl Editor {
    pub fn new(core: Arc<Core>) -> Self {
        let settings = core.settings();
        Self {
            core,
            telemetry: Telemetry::default(),
            settings,
            grab: [0.0; 2],
            hint: String::new(),
            drawn: (u64::MAX, settings),
        }
    }

    fn now(&self) -> (u64, Settings) {
        (self.core.revision(), self.core.settings())
    }

    fn refresh(&mut self) {
        self.drawn = self.now();
        self.settings = self.drawn.1;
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
        let (label, used) = (PARAMS[p.index].spec.name, used(&self.settings, p.index));
        let color = if used { p.color } else { t.text_faint };
        match p.way {
            Way::Knob => {
                let def = self.core.params.def(p.index);
                let text = match self.settings.choice(SYNC) {
                    sync if p.index == RATE && sync > 0 => SYNCS[sync].to_owned(),
                    _ => def.text(value),
                };
                let style = KnobStyle { label, value_text: &text, bipolar: false, color };
                let slide = ui.knob(id, p.rect, self.core.params.normalized(p.index), def.to_normalized(def.default), style);
                if slide.began {
                    self.core.param_edit(p.index, Edit::Begin);
                }
                if let Some(v) = slide.value {
                    self.core.param_edit(p.index, Edit::Value(def.from_normalized(v)));
                }
                if slide.ended {
                    self.core.param_edit(p.index, Edit::End);
                }
            }
            Way::Number => {
                let it = self.drag(ui, id, p.rect, Some((p.index, 220.0)), None);
                self.wheel(ui, it.hovered && !it.held, p.index);
                let lit = it.hovered || it.held;
                ui.p.rrect(p.rect, 5.0, if lit { t.control } else { t.well });
                let whole = p.rect.inset_xy(1.0, 1.0);
                let (from, to) = (rest(p.index), self.core.params.normalized(p.index) as f32);
                let bar = Rect::new(whole.x + whole.w * from.min(to), whole.y, whole.w * (to - from).abs(), whole.h);
                ui.p.rrect(bar, 4.0_f32.min(0.5 * bar.w), color.alpha(if lit { 0.34 } else { 0.22 }));
                if from > 0.0 && from < 1.0 {
                    ui.p.vline(whole.x + whole.w * from, whole.y + 3.0, whole.bottom() - 3.0, color.alpha(0.55));
                }
                let inner = p.rect.inset_xy(7.0, 0.0);
                ui.p.text_in(inner, label, Text::new(t.font_small, if used { t.text_dim } else { t.text_faint }));
                let text = self.core.params.def(p.index).text(self.core.params.get(p.index));
                ui.p.text_in(inner, &text, Text::new(t.font_small, if used { t.text } else { t.text_faint }).align(Align::Right));
                if lit {
                    ui.set_cursor(MouseCursor::EwResize);
                }
            }
            Way::Switch => {
                if ui.button_ex(id, p.rect, label, value >= 0.5, color) {
                    self.core.param_set(p.index, if value >= 0.5 { 0.0 } else { 1.0 });
                }
            }
            Way::Choice => {
                let text = PARAMS[p.index].spec.text(value as f32);
                if ui.button(id, p.rect, &format!("{label}: {text}")) {
                    let last = PARAMS[p.index].spec.max as f64;
                    self.core.param_set(p.index, if value >= last { 0.0 } else { value + 1.0 });
                }
            }
        }
        if !used && matches!(p.way, Way::Switch | Way::Choice) {
            // As far back as the other controls that do nothing for this kind.
            ui.p.rrect(p.rect, 5.0, t.panel.alpha(0.6));
        }
        if ui.hovers(p.rect) {
            self.tell(p.index);
        }
    }

    fn header(&mut self, ui: &mut Ui, mut rect: Rect) {
        let t = ui.theme;
        ui.p.text_in(rect.take_left(78.0), "SWAY", Text::new(t.font_large, t.text).bold());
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

        let m = self.telemetry;
        for (label, level, color) in [("OUT", m.output, OUT), ("IN", m.input, MOVE)] {
            let mut meter = rect.take_right(142.0);
            rect.take_right(12.0);
            let whole = meter;
            ui.p.text_in(meter.take_left(34.0), label, Text::new(t.font_small, t.text_faint).bold());
            let bar = Rect::new(meter.x, meter.y + 13.0, meter.w, 6.0);
            ui.p.rrect(bar, 3.0, t.well);
            let db = sway_engine::db(f64::from(level)) as f32;
            let full = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
            if full > 0.0 {
                ui.p.rrect(Rect::new(bar.x, bar.y, bar.w * full, bar.h), 3.0, if db > 0.0 { t.danger } else { color });
            }
            self.hover(ui, whole, "Peaks from -60 to 0 dB: the sound that comes in, and what goes out.");
        }
    }

    /// The kinds, large.
    fn kinds(&mut self, ui: &mut Ui, rect: Rect) {
        let now = self.settings.choice(KIND);
        for (i, name) in KINDS.iter().enumerate() {
            let r = rect.column(i, KINDS.len(), GAP);
            if ui.button_ex(Ui::id_n(Ui::id("kind"), i), r, name, i == now, MOVE) {
                self.core.param_set(KIND, i as f64);
            }
            if ui.hovers(r) {
                self.tell(KIND);
            }
        }
    }
}

/// The groups of presets with what is in them.
fn groups() -> Vec<(&'static str, Vec<&'static sway_engine::Preset>)> {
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
    let rows = |list: Vec<&sway_engine::Preset>| list.iter().map(|p| MenuItem::new(p.name)).collect();
    groups().into_iter().map(|(group, list)| MenuItem::submenu(group, rows(list))).collect()
}

fn picked(path: &[usize]) -> Option<&'static sway_engine::Preset> {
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
        ui.panel(a.knobs);
        for (card, (name, color, _)) in a.cards.iter().zip(CARDS) {
            ui.panel(*card);
            let mut r = card.inset(8.0);
            ui.p.text_in(r.take_top(16.0), name, Text::new(t.font_small, color).bold());
        }
        for p in places(&a) {
            self.control(ui, &p);
        }
        let idle = "Drag knobs, numbers and the picture. Shift is finer, a double click goes back. Grey: does nothing for this kind.";
        let hint = if self.hint.is_empty() { idle } else { &self.hint };
        ui.p.text_in(a.hint, hint, Text::new(t.font_small, t.text_faint));
    }
}

/// The middle of the picture, for tests.
pub fn picture_middle() -> Pos {
    areas(Rect::new(0.0, 0.0, WIDTH, HEIGHT)).picture.center()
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
        seen[KIND] = true;
        for (i, p) in all.iter().enumerate() {
            seen[p.index] = true;
            let r = p.rect;
            assert!(r.w > 80.0 && r.x >= MARGIN && r.right() <= WIDTH - MARGIN + 0.1 && r.bottom() <= a.hint.y, "{p:?}");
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
