//! The window: one picture of the sound. On top what passes, with the equaliser's curve over it to be pulled
//! into shape; below the compressor's curve with the level moving on it, the shape of a hit, the colour, the
//! sides, and the past seconds under the limiter's ceiling. What has no place in a picture is a number to be dragged.

mod blows;
mod dynamics;
mod ends;
mod limit;
mod tone;

use crate::core::Core;
use plugin_kit::Edit;
use std::sync::Arc;
use strip_engine::params::*;
use strip_engine::spectrum::Spectrum;
use strip_engine::{presets, Settings, Telemetry, Watch};
use ui_kit::{Align, App, Color, Interaction, MenuItem, MouseCursor, Pos, Rect, Text, Ui};

pub const WIDTH: f32 = 1136.0;
pub const HEIGHT: f32 = 668.0;

const MARGIN: f32 = 12.0;
const GAP: f32 = 8.0;
const ROW: f32 = 24.0;

/// A colour for each section, the same wherever it shows.
const TONE: Color = Color::hex(0xffb454);
const SQUEEZE: Color = Color::hex(0x5cc8ff);
const BLOWS: Color = Color::hex(0x7ddc8a);
const WARM: Color = Color::hex(0xff7a3d);
const SIDES: Color = Color::hex(0xb58cff);
const LIMIT: Color = Color::hex(0xff5f7a);

/// The parts of the window.
#[derive(Clone, Copy, Debug)]
struct Areas {
    header: Rect,
    tone: Rect,
    comp: Rect,
    blows: Rect,
    colour: Rect,
    stereo: Rect,
    limit: Rect,
    hint: Rect,
}

fn areas(bounds: Rect) -> Areas {
    let mut area = bounds.inset(MARGIN);
    let header = area.take_top(32.0);
    area.take_top(GAP);
    let hint = area.take_bottom(16.0);
    area.take_bottom(6.0);
    let mut low = area.take_bottom(248.0);
    area.take_bottom(GAP);
    let mut next = |w: f32| {
        let r = low.take_left(w);
        low.take_left(GAP);
        r
    };
    let (comp, blows, colour, stereo) = (next(340.0), next(148.0), next(148.0), next(148.0));
    Areas { header, tone: area, comp, blows, colour, stereo, limit: low, hint }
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
        strip_engine::params::WIDTH => spec.to_normalized(1.0),
        _ if spec.min < 0.0 && spec.max > 0.0 => spec.to_normalized(0.0),
        _ => 0.0,
    }
}

/// Everything that is not dragged in a picture. The equaliser's numbers are those of the chosen band.
fn places(a: &Areas, band: usize) -> Vec<Place> {
    let mut all = tone::places(a.tone, band);
    all.extend(dynamics::places(a.comp));
    all.extend(blows::places(a.blows));
    all.extend(ends::places(a.colour, a.stereo));
    all.extend(limit::places(a.limit));
    all
}

pub struct Editor {
    core: Arc<Core>,
    telemetry: Telemetry,
    settings: Settings,
    watch: Option<Arc<Watch>>,
    spectrum: Option<Spectrum>,
    samples: Vec<f32>,
    /// The spectrum as drawn: up at once, down slowly.
    levels: Vec<f32>,
    /// The band of the equaliser last touched.
    band: usize,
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
            watch: None,
            spectrum: None,
            samples: Vec::new(),
            levels: Vec::new(),
            band: 1,
            grab: [0.0; 2],
            hint: String::new(),
            drawn: (u64::MAX, 0, settings),
        }
    }

    fn now(&self) -> (u64, u64, Settings) {
        let written = self.watch.as_ref().map_or(0, |w| w.written());
        (self.core.revision(), written, self.core.settings())
    }

    fn refresh(&mut self) {
        let now = self.now();
        if now.0 != self.drawn.0 {
            self.watch = self.core.watch();
            self.spectrum = self.watch.as_ref().map(|w| Spectrum::new(w.sample_rate()));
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
        ui.p.text_in(rect.take_left(78.0), "STRIP", Text::new(t.font_large, t.text).bold());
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

        // Input and output: loudness, peak.
        let m = self.telemetry;
        for (label, loud, peak) in [("OUT", m.out_loudness, m.out_peak), ("IN", m.in_loudness, m.in_peak)] {
            let mut meter = rect.take_right(196.0);
            rect.take_right(14.0);
            let whole = meter;
            ui.p.text_in(meter.take_left(30.0), label, Text::new(t.font_small, t.text_faint).bold());
            let loud = if loud > -70.0 { format!("{loud:.1} LUFS") } else { "\u{2014} LUFS".to_owned() };
            ui.p.text_in(meter.take_right(74.0), &loud, Text::new(t.font_small, t.text).align(Align::Right));
            for (i, peak) in peak.into_iter().enumerate() {
                let bar = Rect::new(meter.x, meter.y + 9.0 + 8.0 * i as f32, meter.w, 6.0);
                ui.p.rrect(bar, 3.0, t.well);
                let db = strip_engine::db(f64::from(peak)) as f32;
                let full = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
                if full > 0.0 {
                    ui.p.rrect(Rect::new(bar.x, bar.y, bar.w * full, bar.h), 3.0, if db > 0.0 { t.danger } else { t.accent2 });
                }
            }
            self.hover(ui, whole, "Peaks of left and right from -60 to 0 dB, and the loudness of the last three seconds.");
        }
    }
}

/// The groups of presets with what is in them.
fn groups() -> Vec<(&'static str, Vec<&'static strip_engine::Preset>)> {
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
    let rows = |list: Vec<&strip_engine::Preset>| list.iter().map(|p| MenuItem::new(p.name)).collect();
    groups().into_iter().map(|(group, list)| MenuItem::submenu(group, rows(list))).collect()
}

fn picked(path: &[usize]) -> Option<&'static strip_engine::Preset> {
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
        [a.comp, a.blows, a.colour, a.stereo, a.limit].into_iter().for_each(|card| ui.panel(card));
        self.header(ui, a.header);
        self.tone(ui, a.tone);
        self.squeeze(ui, a.comp);
        self.blows(ui, a.blows);
        self.warm(ui, a.colour);
        self.sides(ui, a.stereo);
        self.limiter(ui, a.limit);
        for p in places(&a, self.band) {
            self.control(ui, &p);
        }
        let t = ui.theme;
        let hint = if self.hint.is_empty() { "Drag the points. Shift is finer, a double click goes back." } else { &self.hint };
        ui.p.text_in(a.hint, hint, Text::new(t.font_small, t.text_faint));
    }
}

fn whole_plot() -> Rect {
    tone::plot(areas(Rect::new(0.0, 0.0, WIDTH, HEIGHT)).tone)
}

/// Where the point of a band stands in the window.
pub fn band_point(settings: &Settings, band: usize) -> Pos {
    tone::band_at(whole_plot(), settings, band)
}

/// Where one pulls at the high-pass (0) or the low-pass (1).
pub fn edge_point(settings: &Settings, edge: usize) -> Pos {
    tone::edge_at(whole_plot(), settings, edge)
}

/// Where the point of the tamer stands in the window.
pub fn tamer_point(settings: &Settings) -> Pos {
    tone::tamer_at(whole_plot(), settings)
}

/// Where the ceiling lies in the picture of the limiter.
pub fn ceiling_point(settings: &Settings) -> Pos {
    limit::ceiling_at(areas(Rect::new(0.0, 0.0, WIDTH, HEIGHT)).limit, settings)
}

/// The middle of the square with the compressor's curve.
pub fn squeeze_point() -> Pos {
    dynamics::square(areas(Rect::new(0.0, 0.0, WIDTH, HEIGHT)).comp).center()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_parameter_has_a_place_and_no_two_overlap() {
        let window = Rect::new(0.0, 0.0, WIDTH, HEIGHT);
        let a = areas(window);
        let mut seen = [false; COUNT];
        for band in 0..4 {
            let all = places(&a, band);
            let row = tone::places(a.tone, band).iter().map(|p| p.rect.right()).fold(0.0, f32::max);
            assert!((row - a.tone.right()).abs() < 0.1, "the row under the picture is as wide as it: {row}");
            for (i, p) in all.iter().enumerate() {
                seen[p.index] = true;
                let r = p.rect;
                assert!(r.w > 20.0 && r.x >= MARGIN && r.right() <= WIDTH - MARGIN + 0.1 && r.bottom() <= a.hint.y, "{p:?}");
                for q in &all[..i] {
                    let both = r.intersect(&q.rect);
                    assert!(both.w * both.h <= 0.0, "{p:?} over {q:?}");
                }
            }
        }
        for (i, seen) in seen.iter().enumerate() {
            assert!(seen, "{} has no place", PARAMS[i].spec.name);
        }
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
