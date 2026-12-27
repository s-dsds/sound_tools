//! The editor window.
//!
//! Top to bottom: presets and output; the machines, each as a picture of what it does; the sound in the
//! converter and its spectrum, which are both dragged to change them; the cycles, the hold and what else
//! makes a sound older. The line at the bottom explains whatever is under the pointer.

mod bands;
mod cycle;
mod look;
mod sketch;
mod wave;

use crate::core::Core;
use crate::params::{self, DEFS};
use grit_engine::spectrum::Spectrum;
use grit_engine::{Model, Settings, Telemetry, MODELS, PICTURE};
use look::{Drag, INK};
use sketch::Moment;
use std::sync::Arc;
use std::time::Instant;
use ui_kit::{App, Color, MenuItem, MouseCursor, Pos, Rect, Text, Ui};

pub const WIDTH: f32 = 960.0;
pub const HEIGHT: f32 = 620.0;

const MARGIN: f32 = 12.0;
const GAP: f32 = 8.0;
/// Below this an input counts as silence, and the sketch is shown instead.
const QUIET: f32 = 3e-4;

/// The window's regions.
#[derive(Clone, Copy, Debug)]
pub struct Areas {
    pub header: Rect,
    pub cards: Rect,
    pub wave: Rect,
    pub bands: Rect,
    pub cycles: Rect,
    pub hold: Rect,
    pub age: Rect,
    pub hint: Rect,
}

/// Where everything is in a window of this size. Public for tests that use a pointer.
pub fn areas(bounds: Rect) -> Areas {
    let mut area = bounds.inset(MARGIN);
    let mut top = |h: f32| {
        let part = area.take_top(h);
        area.take_top(GAP);
        part
    };
    let (header, cards, mut pictures) = (top(32.0), top(96.0), top(236.0));
    let hint = area.take_bottom(16.0);
    area.take_bottom(6.0);
    let wave = pictures.take_left(pictures.w * 0.47);
    pictures.take_left(GAP);
    let cycles = area.take_left(376.0);
    area.take_left(GAP);
    let hold = area.take_left(270.0);
    area.take_left(GAP);
    Areas { header, cards, wave, bands: pictures, cycles, hold, age: area, hint }
}

/// One plain sentence about each parameter that has a control of its own, for the hint line.
fn param_hint(index: usize) -> &'static str {
    match index {
        params::SPEED_UP => "Sampled at a higher speed and played lower again: the old way to save memory. More grain, less treble.",
        params::JITTER => "An uneven clock: samples are taken a little late, each by another amount. Adds a rustle that follows the treble.",
        params::NOISE => "Hiss before the converter. All the way down there is none, and silence stays silent.",
        params::GUARD => "The input filter, which keeps out what the rate cannot hold. Off: treble folds back as new tones.",
        params::DULL => "This machine's second filter, 12 dB per octave from 3.3 kHz, switched by software.",
        params::MONO => "Both channels summed before the converter, as a machine with one input takes them.",
        params::WIDTH => "How far apart the channels are. The home computer has its voices hard left and hard right.",
        params::STRETCH => "How long the caught piece takes, its pitch unchanged. 200 %: twice its length.",
        params::MIX => "How much of the machine is heard, and how much of the input. Both are in time with each other.",
        params::LEVEL => "Volume of what comes out of the machine.",
        params::SYNC => "On: held pieces follow the host's tempo. Off: they follow the tempo set here.",
        params::BPM => "Tempo for held pieces while Tempo Sync is off, or when the host reports none.",
        _ => "",
    }
}

const IDLE_HINT: &str = "Choose a machine, then drag its pictures. Any key held repeats the last beat.";

/// Everything that changes the picture without a new moment of sound.
type Watched = [u64; DEFS.len() + 2];

/// A machine as it is, for its card.
struct Card {
    moment: Moment,
    bands: Vec<f32>,
    input: Vec<f32>,
}

pub struct Editor {
    core: Arc<Core>,
    cards: Vec<Card>,
    spectrum: Spectrum,
    /// What the big pictures show: the last moment of sound, or the sketch.
    moment: Moment,
    dry_bands: Vec<f32>,
    wet_bands: Vec<f32>,
    /// Hz from one height to the next.
    bin: f64,
    /// Number of the sound shown last, or the settings the sketch was made with.
    seen: u32,
    sketched: Option<Settings>,
    telemetry: Telemetry,
    drawn: Watched,
    drag: Option<Drag>,
    bar_from: f64,
    ladder_from: f32,
    held_since: Option<Instant>,
    /// Help for whatever is under the pointer, collected while the frame is built.
    hint: String,
}

impl Editor {
    pub fn new(core: Arc<Core>) -> Self {
        let mut spectrum = Spectrum::new(PICTURE);
        let cards = Model::ALL.map(|model| {
            let moment = sketch::moment(Settings { model, ..Settings::default() });
            let (bands, input) = (sketch::heights(&mut spectrum, &moment.steps), sketch::heights(&mut spectrum, &moment.dry));
            Card { moment, bands, input }
        });
        let moment = cards[0].moment.clone();
        Self {
            core,
            cards: cards.into(),
            spectrum,
            moment,
            dry_bands: vec![-120.0; PICTURE / 2 + 1],
            wet_bands: vec![-120.0; PICTURE / 2 + 1],
            bin: sketch::RATE / PICTURE as f64,
            seen: 0,
            sketched: None,
            telemetry: Telemetry { held: -1.0, ..Telemetry::default() },
            drawn: [0; DEFS.len() + 2],
            drag: None,
            bar_from: 0.0,
            ladder_from: 0.0,
            held_since: None,
            hint: String::new(),
        }
    }

    fn watched(&self) -> Watched {
        let mut state = [0; DEFS.len() + 2];
        for (i, slot) in state.iter_mut().enumerate().take(DEFS.len()) {
            *slot = self.core.params.get(i).to_bits();
        }
        state[DEFS.len()] = self.core.transport.bpm().to_bits();
        state[DEFS.len() + 1] = u64::from(self.core.transport.from_host());
        state
    }

    /// Takes a new moment of sound, or makes a sketch where there is none.
    fn look(&mut self) {
        let settings = self.core.settings();
        let number = self.core.picture_number();
        let playing = number != self.seen;
        if playing {
            self.seen = number;
            let picture = self.core.picture.load();
            if picture.dry.iter().any(|x| x.abs() > QUIET) {
                self.moment = Moment { dry: picture.dry.into(), steps: picture.steps.into(), wet: picture.wet.into() };
                self.bin = self.core.sample_rate() / PICTURE as f64;
                self.sketched = None;
                let fresh = [sketch::heights(&mut self.spectrum, &self.moment.dry), sketch::heights(&mut self.spectrum, &self.moment.wet)];
                for (shown, fresh) in [&mut self.dry_bands, &mut self.wet_bands].into_iter().zip(fresh) {
                    // Up at once, down slowly.
                    shown.iter_mut().zip(fresh).for_each(|(s, f)| *s = f.max(*s - 2.5));
                }
                return;
            }
        }
        let quiet = playing || self.sketched.is_some() || self.seen == 0;
        let sound = Settings { hold: false, pitch: 0.0, hold_beats: 1.0, stretch: 1.0, ..settings };
        if quiet && self.sketched != Some(sound) {
            self.moment = sketch::moment(sound);
            self.bin = sketch::RATE / PICTURE as f64;
            self.dry_bands = sketch::heights(&mut self.spectrum, &self.moment.dry);
            self.wet_bands = sketch::heights(&mut self.spectrum, &self.moment.wet);
            self.sketched = Some(sound);
        }
    }

    fn hover(&mut self, ui: &Ui, rect: Rect, hint: &str) {
        if ui.input.mouse_in && rect.contains(ui.input.mouse) && !ui.menu_is_open() {
            hint.clone_into(&mut self.hint);
        }
    }

    // ---- header -------------------------------------------------------------------------------

    fn header(&mut self, ui: &mut Ui, mut rect: Rect, color: Color) {
        let t = ui.theme;
        // Title: a sine that has become steps.
        let logo = rect.take_left(30.0);
        let mid = logo.center().y;
        let mut stairs = Vec::new();
        for (i, h) in [0.0f32, 6.0, 9.0, 6.0, 0.0, -6.0, -9.0, -6.0].into_iter().enumerate() {
            let x = logo.x + i as f32 * 3.0;
            stairs.extend([Pos::new(x, mid - h), Pos::new(x + 3.0, mid - h)]);
        }
        ui.p.polyline(&stairs, 2.0, color);
        ui.p.text_in(rect.take_left(64.0), "GRIT", Text::new(t.font_large, t.text).bold());

        let level = rect.take_right(150.0).centered(150.0, 24.0);
        rect.take_right(GAP);
        let mix = rect.take_right(150.0).centered(150.0, 24.0);
        self.bar(ui, params::LEVEL, level, color);
        self.bar(ui, params::MIX, mix, color);
        rect.take_right(24.0);
        self.presets(ui, rect);
    }

    fn presets(&mut self, ui: &mut Ui, mut rect: Rect) {
        let t = ui.theme;
        let count = self.core.presets.len();
        let now = self.core.preset();
        let id = Ui::id("presets");
        let mut step = 0;
        if ui.button(Ui::id_n(id, 0), rect.take_left(26.0).centered(26.0, 26.0), "\u{2039}") {
            step = count - 1;
        }
        rect.take_left(4.0);
        let field = rect.take_left(rect.w.min(340.0) - 30.0).inset_xy(0.0, 3.0);
        rect.take_left(4.0);
        if ui.button(Ui::id_n(id, 1), rect.take_left(26.0).centered(26.0, 26.0), "\u{203a}") {
            step = 1;
        }
        if step > 0 {
            self.core.load_preset(now.map_or(if step == 1 { 0 } else { count - 1 }, |(i, _)| (i + step) % count));
        }
        let it = ui.interact(id, field);
        ui.p.rrect(field, t.radius, if it.hovered { t.control_hover } else { t.control });
        let name = match now {
            Some((i, changed)) => format!("{}{}", self.core.presets[i].name, if changed { ", changed" } else { "" }),
            None => "Presets".to_owned(),
        };
        ui.p.text_in(field.inset_xy(10.0, 0.0), &name, Text::new(t.font, t.text));
        let c = Pos::new(field.right() - 14.0, field.center().y);
        ui.p.polyline(&[Pos::new(c.x - 4.0, c.y - 2.0), Pos::new(c.x, c.y + 2.0), Pos::new(c.x + 4.0, c.y - 2.0)], 1.5, t.text_dim);
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        self.hover(ui, field, "Presets by use. The arrows go through all of them.");
        let shelves = self.shelves();
        if it.clicked {
            let rows = |shelf: &(&str, Vec<usize>)| {
                shelf.1.iter().map(|i| MenuItem::new(self.core.presets[*i].name).with_swatch(look::color(self.core.presets[*i].settings.model))).collect()
            };
            ui.open_menu_tree(id, field, shelves.iter().map(|shelf| MenuItem::submenu(shelf.0, rows(shelf))).collect());
        }
        if let Some(path) = ui.menu_tree_result(id) {
            if let Some(index) = path.first().and_then(|s| shelves.get(*s)).and_then(|s| s.1.get(*path.get(1)?)) {
                self.core.load_preset(*index);
            }
        }
    }

    /// The groups of presets in the order they first appear, each with the places of its presets.
    fn shelves(&self) -> Vec<(&'static str, Vec<usize>)> {
        let mut shelves: Vec<(&'static str, Vec<usize>)> = Vec::new();
        for (i, preset) in self.core.presets.iter().enumerate() {
            match shelves.iter_mut().find(|shelf| shelf.0 == preset.group) {
                Some(shelf) => shelf.1.push(i),
                None => shelves.push((preset.group, vec![i])),
            }
        }
        shelves
    }

    // ---- machines -----------------------------------------------------------------------------

    fn machine_cards(&mut self, ui: &mut Ui, rect: Rect, chosen: Model) {
        for (i, info) in MODELS.iter().enumerate() {
            let card = rect.column(i, MODELS.len(), GAP);
            let it = ui.interact(Ui::id_n(Ui::id("machine"), i), card);
            let (on, color, t) = (info.model == chosen, look::color(info.model), ui.theme);
            ui.p.rrect(card, t.radius + 2.0, if on { color.mix(t.bg, 0.82) } else if it.hovered { t.control } else { t.panel });
            ui.p.rrect_stroke(card, t.radius + 2.0, if on { 2.0 } else { 1.0 }, if on { color } else { t.border });
            let mut area = card.inset(10.0);
            let mut words = area.take_bottom(15.0);
            let name = Text::new(t.font, if on { color } else { t.text }).bold();
            let w = ui.p.text_width(info.name, name) + 8.0;
            ui.p.text_in(words.take_left(w), info.name, name);
            ui.p.text_in(words, info.what, Text::new(t.font_small, t.text_dim));
            area.take_bottom(6.0);
            let faded = if on || it.hovered { 1.0 } else { 0.7 };
            let mut stairs = area.take_left(area.w * 0.52);
            stairs.take_right(8.0);
            let c = &self.cards[i];
            draw_stairs(ui, stairs, &c.moment, color.alpha(faded));
            let axes = bands::Axes { rect: area };
            let bin = sketch::RATE / PICTURE as f64;
            let line = axes.line(&c.bands, bin);
            let input = axes.line(&c.input, bin);
            let settings = Settings { model: info.model, ..Settings::default() };
            let curve: Vec<Pos> = (0..=(area.w / 3.0) as usize)
                .map(|n| area.x + n as f32 * 3.0)
                .map(|x| Pos::new(x, axes.y(20.0 * (settings.output_gain(axes.hz(x)) as f32).max(1e-6).log10())))
                .collect();
            ui.p.clipped(area, |p| {
                p.polygon(&bands::ground(&line, area.bottom()), color.alpha(0.45 * faded));
                p.polygon(&bands::ground(&input, area.bottom()), t.text.alpha(0.55 * faded));
                p.polyline(&curve, 1.3, t.text.alpha(0.8 * faded));
            });
            ui.p.hline(area.x, area.right(), area.bottom(), t.border);
            if it.hovered {
                ui.set_cursor(MouseCursor::Hand);
            }
            if it.clicked {
                self.core.choose_model(info.model);
            }
            self.hover(ui, card, "What this machine does to a sound: its steps, the mirror images they add, its output filter. Click to use it.");
        }
    }

    // ---- what else makes a sound older --------------------------------------------------------

    fn age(&mut self, ui: &mut Ui, mut rect: Rect, color: Color, model: Model) {
        for index in [params::SPEED_UP, params::JITTER, params::NOISE, params::WIDTH] {
            self.bar(ui, index, rect.take_top(24.0), color);
            rect.take_top(6.0);
        }
        let mut row = rect.take_top(22.0);
        self.switch(ui, params::GUARD, row.take_left(130.0), color);
        self.switch(ui, params::MONO, row, color);
        if model == Model::Micro8 {
            rect.take_top(4.0);
            self.switch(ui, params::DULL, rect.take_top(22.0), color);
        }
    }
}

/// A few periods of the sound in steps, over the input.
fn draw_stairs(ui: &mut Ui, rect: Rect, moment: &Moment, color: Color) {
    const FRAMES: usize = 72;
    let (middle, half) = (rect.center().y, rect.h * 0.5);
    let x = |n: usize| rect.x + n as f32 / FRAMES as f32 * rect.w;
    let y = |v: f32| middle - v.clamp(-1.0, 1.0) * half * 1.2;
    let mut steps: Vec<Pos> = Vec::with_capacity(2 * FRAMES);
    for (n, v) in moment.steps[..=FRAMES].iter().enumerate() {
        if let Some(last) = steps.last().copied().filter(|last| last.y != y(*v)) {
            steps.push(Pos::new(x(n), last.y));
        }
        steps.push(Pos::new(x(n), y(*v)));
    }
    let dry: Vec<Pos> = moment.dry[..=FRAMES].iter().enumerate().map(|(n, v)| Pos::new(x(n), y(*v))).collect();
    let faint = ui.theme.text_faint;
    ui.p.clipped(rect, |p| {
        p.polyline(&dry, 1.0, faint);
        p.polyline(&steps, 1.6, color);
    });
}

impl App for Editor {
    fn poll(&mut self) -> bool {
        // The peaks are different in every block of the same sound; only what is shown counts.
        let shown = |t: &Telemetry| (t.held.to_bits(), t.clipped);
        shown(&self.core.telemetry.load()) != shown(&self.telemetry) || self.core.picture_number() != self.seen || self.watched() != self.drawn
    }

    fn frame(&mut self, ui: &mut Ui) {
        self.telemetry = self.core.telemetry.load();
        self.drawn = self.watched();
        self.look();
        self.hint.clear();
        let model = self.core.settings().model;
        let color = look::color(model);
        let a = areas(ui.bounds);
        self.header(ui, a.header, color);
        self.machine_cards(ui, a.cards, model);
        self.wave(ui, a.wave, color);
        self.bands(ui, a.bands, color);
        self.cycles(ui, a.cycles, color);
        self.holding(ui, a.hold, color);
        self.age(ui, a.age, color, model);
        let hint = if self.hint.is_empty() { IDLE_HINT } else { &self.hint };
        ui.p.text_in(a.hint, hint, Text::new(ui.theme.font_small, ui.theme.text_faint));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_regions_lie_apart_and_inside_the_window() {
        let bounds = Rect::new(0.0, 0.0, WIDTH, HEIGHT);
        let a = areas(bounds);
        let all = [a.header, a.cards, a.wave, a.bands, a.cycles, a.hold, a.age, a.hint];
        for (i, r) in all.iter().enumerate() {
            assert!(r.w > 200.0 && r.x >= MARGIN && r.right() <= WIDTH - MARGIN + 0.01 && r.bottom() <= HEIGHT - MARGIN + 0.01, "{i}: {r:?}");
            for other in &all[i + 1..] {
                let both = r.intersect(other);
                assert!(both.w * both.h == 0.0, "{r:?} and {other:?}");
            }
        }
        assert!(a.age.h >= 4.0 * 30.0 + 48.0 && a.hold.h >= 140.0, "{:?}", a.age);
    }

    #[test]
    fn hints_fit_their_line() {
        for (i, def) in DEFS.iter().enumerate() {
            assert!(param_hint(i).chars().count() <= 130, "{}", def.name);
        }
        for index in [params::SPEED_UP, params::DULL, params::MIX, params::BPM] {
            assert!(!param_hint(index).is_empty());
        }
    }
}
