//! The window: on the left what comes and what goes, with the two splits and what each band does to it; on the
//! right the last step under the ceiling, and how loud it is. What has no place in a picture is a number to
//! be dragged.

mod bands;
mod end;

use crate::core::Core;
use finish_engine::params::*;
use finish_engine::{presets, Preset, Settings, Telemetry, Watch};
use plugin_kit::Edit;
use std::sync::Arc;
use strip_engine::spectrum::Spectrum;
use ui_kit::{Align, App, Color, Interaction, MenuItem, MouseCursor, Pos, Rect, Text, Ui};

pub const WIDTH: f32 = 980.0;
pub const HEIGHT: f32 = 640.0;

const MARGIN: f32 = 12.0;
const GAP: f32 = 8.0;

/// A colour for each stage, the same wherever it shows.
const BANDS: Color = Color::hex(0x8fd694);
const BASS: Color = Color::hex(0xb58cff);
const CLIP: Color = Color::hex(0xffb454);
const LIMIT: Color = Color::hex(0xff5f7a);

/// The parts of the window.
#[derive(Clone, Copy, Debug)]
struct Areas {
    header: Rect,
    picture: Rect,
    bands: Rect,
    end: Rect,
    hint: Rect,
}

fn areas(bounds: Rect) -> Areas {
    let mut area = bounds.inset(MARGIN);
    let header = area.take_top(32.0);
    area.take_top(GAP);
    let hint = area.take_bottom(16.0);
    area.take_bottom(6.0);
    let end = area.take_right(300.0);
    area.take_right(GAP);
    let bands = area.take_bottom(228.0);
    area.take_bottom(GAP);
    Areas { header, picture: area, bands, end, hint }
}

/// How a parameter without a picture is changed.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    /// A number to be dragged sideways.
    Number,
    /// On and off.
    Switch,
}

#[derive(Clone, Copy, Debug)]
struct Place {
    index: usize,
    way: Way,
    rect: Rect,
    label: &'static str,
    color: Color,
}

const fn number(index: usize, rect: Rect, label: &'static str, color: Color) -> Place {
    Place { index, way: Way::Number, rect, label, color }
}

const fn switch(index: usize, rect: Rect, label: &'static str, color: Color) -> Place {
    Place { index, way: Way::Switch, rect, label, color }
}

/// Where the bar of a number begins (0..=1): at the value that does nothing, if that lies inside its range.
fn rest(index: usize) -> f32 {
    let spec = &PARAMS[index].spec;
    if finish_engine::params::WIDTH.contains(&index) {
        spec.to_normalized(1.0)
    } else if spec.min < 0.0 && spec.max > 0.0 {
        spec.to_normalized(0.0)
    } else {
        0.0
    }
}

/// Everything that is not dragged in a picture.
fn places(a: &Areas) -> Vec<Place> {
    let mut head = a.header;
    head.take_left(476.0);
    let on = head.take_left(44.0).centered(44.0, 24.0);
    head.take_left(4.0);
    let gain = head.take_left(150.0).centered(150.0, 24.0);
    let mut all = vec![switch(ON, on, "On", LIMIT), number(IN_GAIN, gain, "Input Gain", BANDS)];
    all.extend(bands::places(a.bands));
    all.extend(end::places(a.end));
    all
}

pub struct Editor {
    core: Arc<Core>,
    telemetry: Telemetry,
    settings: Settings,
    watch: Option<Arc<Watch>>,
    spectrum: Option<Spectrum>,
    samples: Vec<f32>,
    /// The spectra of what comes and what goes as drawn: up at once, down slowly.
    levels: [Vec<f32>; 2],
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
            levels: [Vec::new(), Vec::new()],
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
        }
        if ui.hovers(p.rect) {
            self.tell(p.index);
        }
    }

    fn header(&mut self, ui: &mut Ui, mut rect: Rect) {
        let t = ui.theme;
        ui.p.text_in(rect.take_left(86.0), "FINISH", Text::new(t.font_large, t.text).bold());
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
        let button = rect.take_left(236.0).centered(236.0, 26.0);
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

        // What comes in: loudness and peaks. What goes out has its own picture.
        let m = self.telemetry;
        let mut meter = rect.take_right(190.0);
        let whole = meter;
        ui.p.text_in(meter.take_left(24.0), "IN", Text::new(t.font_small, t.text_faint).bold());
        let loud = loud(m.in_loudness);
        ui.p.text_in(meter.take_right(74.0), &loud, Text::new(t.font_small, t.text).align(Align::Right));
        for (i, peak) in m.in_peak.into_iter().enumerate() {
            let bar = Rect::new(meter.x, meter.y + 9.0 + 8.0 * i as f32, meter.w, 6.0);
            ui.p.rrect(bar, 3.0, t.well);
            let db = finish_engine::db(f64::from(peak)) as f32;
            let full = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
            if full > 0.0 {
                ui.p.rrect(Rect::new(bar.x, bar.y, bar.w * full, bar.h), 3.0, if db > 0.0 { t.danger } else { t.accent2 });
            }
        }
        self.hover(ui, whole, "What comes in: peaks from -60 to 0 dB, and the loudness of the last three seconds.");
    }
}

/// Loudness as text.
fn loud(lufs: f32) -> String {
    if lufs > -70.0 { format!("{lufs:.1} LUFS") } else { "\u{2014} LUFS".to_owned() }
}

/// The groups of presets with what is in them.
fn groups() -> Vec<(&'static str, Vec<&'static Preset>)> {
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
    let rows = |list: Vec<&Preset>| list.iter().map(|p| MenuItem::new(p.name)).collect();
    groups().into_iter().map(|(group, list)| MenuItem::submenu(group, rows(list))).collect()
}

fn picked(path: &[usize]) -> Option<&'static Preset> {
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
        [a.bands, a.end].into_iter().for_each(|card| ui.panel(card));
        self.header(ui, a.header);
        self.picture(ui, a.picture);
        self.end(ui, a.end);
        for p in places(&a) {
            self.control(ui, &p);
        }
        let t = ui.theme;
        let hint = if self.hint.is_empty() { "Drag the numbers and the lines. Shift is finer, a double click goes back." } else { &self.hint };
        ui.p.text_in(a.hint, hint, Text::new(t.font_small, t.text_faint));
    }
}

fn whole() -> Areas {
    areas(Rect::new(0.0, 0.0, WIDTH, HEIGHT))
}

/// Where the line of a split (0 low, 1 high) stands in the window.
pub fn split_point(settings: &Settings, split: usize) -> Pos {
    bands::split_at(whole().picture, settings, split)
}

/// The middle of a band in the picture, where one pulls at its level.
pub fn band_point(settings: &Settings, band: usize) -> Pos {
    bands::middle_of(whole().picture, settings, band)
}

/// Where the ceiling (0) and the clipper's height (1) lie in the tall meter.
pub fn line_point(settings: &Settings, line: usize) -> Pos {
    end::line_at(whole().end, settings, line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_parameter_has_a_place_and_no_two_overlap() {
        let a = whole();
        let mut seen = [false; COUNT];
        let all = places(&a);
        for (i, p) in all.iter().enumerate() {
            seen[p.index] = true;
            let r = p.rect;
            assert!(r.w > 20.0 && r.x >= MARGIN && r.right() <= WIDTH - MARGIN + 0.1 && r.bottom() <= a.hint.y, "{p:?}");
            for q in &all[..i] {
                let both = r.intersect(&q.rect);
                assert!(both.w * both.h <= 0.0, "{p:?} over {q:?}");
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
